//! Shared BIOS handback. Callers must authorize the live board and BIOS first.
use std::time::Duration;

use crate::control::FAN_COUNT;

/// A successful call requires an explicit zero firmware return code.
pub trait HandbackBackend: Send + Sync {
    fn handback_call(&self, opcode: u32, payload: [u8; 4]) -> Result<Vec<u8>, String>;
}

fn read_rpm(hw: &impl HandbackBackend) -> Result<[u32; FAN_COUNT], String> {
    let levels = hw.handback_call(0x2d, [0; 4])?;
    let levels = levels
        .get(..FAN_COUNT)
        .ok_or("missing fan telemetry (0x2D)")?;
    if levels.iter().any(|&level| level > 100) || levels.iter().all(|&level| level == 0) {
        return Err("invalid or stalled fan telemetry (0x2D)".into());
    }
    Ok(std::array::from_fn(|i| u32::from(levels[i]) * 100))
}

fn attempt(
    hw: &impl HandbackBackend,
    last_target: Option<[u32; FAN_COUNT]>,
    sleep: &impl Fn(Duration),
) -> Result<(), String> {
    let disable = hw.handback_call(0x27, [0; 4]);
    if let Err(err) = &disable {
        eprintln!("Max Fan off failed ({err}), continuing BIOS handback");
    }
    sleep(Duration::from_millis(250));

    let design = hw.handback_call(0x28, [0; 4])?;
    let version = *design
        .get(3)
        .ok_or("missing thermal policy version (0x28)")?;
    let auto = if version == 0 {
        [1, 0, 0, 0]
    } else {
        [0xff, 0x30, 1, 0]
    };
    hw.handback_call(0x1a, auto)?;

    // Read fresh data after the write. The software fan control capability
    // (0x28 byte 4) is not an indication of a currently active manual override.
    let max = hw.handback_call(0x26, [0; 4])?;
    if max.first() != Some(&0) {
        return Err("Max Fan still active or unreadable (0x26)".into());
    }
    let policy = hw.handback_call(0x28, [0; 4])?;
    if policy.get(3) != Some(&version) || !matches!(policy.first(), Some(0 | 0x30)) {
        return Err("thermal mode not Auto or invalid policy readback (0x28)".into());
    }
    // 0x2D reports speed, not a manual-mode bit. Allow a fan to coast away
    // from its target, but never let the other channel hide a stuck override.
    let first = read_rpm(hw)?;
    if let Some(target) = last_target {
        let near = |i: usize| target[i] >= 2500 && first[i].abs_diff(target[i]) <= 450;
        if (0..FAN_COUNT).any(near) {
            sleep(Duration::from_millis(250));
            let second = read_rpm(hw)?;
            if (0..FAN_COUNT).any(|i| near(i) && first[i] == second[i]) {
                return Err("fan readback still matches manual targets (0x2D)".into());
            }
        }
    }
    disable.map(|_| ())
}

pub fn restore_auto_verified(
    hw: &impl HandbackBackend,
    last_target: Option<[u32; FAN_COUNT]>,
    sleep: impl Fn(Duration),
) -> Result<(), String> {
    for attempt_no in 1..=3 {
        match attempt(hw, last_target, &sleep) {
            Ok(()) => return Ok(()),
            Err(err) if attempt_no == 3 => {
                return Err(format!(
                    "BIOS Auto verification failed after 3 attempts: {err}"
                ));
            }
            Err(err) => {
                eprintln!("BIOS Auto attempt {attempt_no} failed: {err}");
                sleep(Duration::from_millis(300));
            }
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Firmware {
        samples: [[u8; FAN_COUNT]; 2],
        reads: AtomicUsize,
    }

    impl HandbackBackend for Firmware {
        fn handback_call(&self, opcode: u32, _: [u8; 4]) -> Result<Vec<u8>, String> {
            match opcode {
                0x27 | 0x1a => Ok(vec![]),
                0x26 => Ok(vec![0]),
                0x28 => Ok(vec![0x30, 0, 0, 1]),
                0x2d => Ok(self.samples[self.reads.fetch_add(1, Ordering::Relaxed) % 2].to_vec()),
                _ => panic!("unexpected opcode {opcode}"),
            }
        }
    }

    #[test]
    fn either_channel_stuck_near_manual_target_fails_all_attempts() {
        for levels in [[35, 40], [35, 22], [20, 37]] {
            let hw = Firmware {
                samples: [levels; 2],
                reads: AtomicUsize::new(0),
            };
            assert!(restore_auto_verified(&hw, Some([3500, 4100]), |_| {}).is_err());
            assert_eq!(hw.reads.load(Ordering::Relaxed), 6);
        }
    }

    #[test]
    fn both_fans_stalled_is_not_a_verified_handback() {
        let hw = Firmware {
            samples: [[0, 0]; 2],
            reads: AtomicUsize::new(0),
        };
        assert!(restore_auto_verified(&hw, None, |_| {}).is_err());
        assert_eq!(hw.reads.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn bios_auto_can_coast_away_from_manual_targets() {
        let hw = Firmware {
            samples: [[35, 40], [28, 30]],
            reads: AtomicUsize::new(0),
        };
        restore_auto_verified(&hw, Some([3500, 4100]), |_| {}).unwrap();
        assert_eq!(hw.reads.load(Ordering::Relaxed), 2);
    }
}
