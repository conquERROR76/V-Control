//! Hardware control contract: fans, profiles, GPU power, keyboard, MUX.
use serde::{Deserialize, Serialize};

/// Lowest manual speed ever written. Zero is never sent to the firmware.
pub const MIN_MANUAL_RPM: u32 = 2000;
/// Upper clamp when the BIOS fan table does not give one.
pub const MAX_MANUAL_RPM: u32 = 6100;
/// Above these, manual and curve settings are overridden with maximum speed.
pub const CPU_OVERRIDE_C: u32 = 90;
pub const GPU_OVERRIDE_C: u32 = 84;

/// Fan index 0 is shown as the left fan and 1 as the right one; the UI can swap them.
pub const FAN_COUNT: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub temp_c: u32,
    pub rpm: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FanSetting {
    #[default]
    Auto,
    Max,
    Manual {
        rpm: [u32; FAN_COUNT],
    },
    /// One curve per fan, driven by the hotter of CPU and GPU.
    Curve {
        points: [Vec<CurvePoint>; FAN_COUNT],
    },
}

impl FanSetting {
    /// Rejects anything outside the safe range instead of clamping silently.
    pub fn validate(&self) -> Result<(), String> {
        let rpm_ok = |r: u32| (MIN_MANUAL_RPM..=MAX_MANUAL_RPM).contains(&r);
        match self {
            FanSetting::Auto | FanSetting::Max => Ok(()),
            FanSetting::Manual { rpm } if rpm.iter().all(|r| rpm_ok(*r)) => Ok(()),
            FanSetting::Manual { .. } => {
                Err(format!("RPM must be {MIN_MANUAL_RPM}..={MAX_MANUAL_RPM}"))
            }
            FanSetting::Curve { points } => {
                for curve in points {
                    let ok = (2..=10).contains(&curve.len())
                        && curve.iter().all(|p| p.temp_c <= 100 && rpm_ok(p.rpm))
                        && curve
                            .windows(2)
                            .all(|w| w[0].temp_c < w[1].temp_c && w[0].rpm <= w[1].rpm);
                    if !ok {
                        return Err(
                            "curve needs 2-10 points, rising temperature, non-falling RPM".into(),
                        );
                    }
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuPower {
    Base,
    /// Custom TGP.
    Extra,
    /// Custom TGP plus PPAB (Dynamic Boost).
    Boost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MuxMode {
    Hybrid,
    Discrete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Keyboard {
    pub on: bool,
    /// RGB per zone; single-zone keyboards use the first.
    pub zones: [[u8; 3]; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub thermal: crate::protocol::ThermalMode,
    pub fans: FanSetting,
    pub gpu_power: Option<GpuPower>,
}

/// Write features. Each is verified per board and BIOS before use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Feature {
    Thermal,
    Fan,
    GpuPower,
    Keyboard,
    Mux,
}

impl Feature {
    pub const ALL: &'static [Feature] = &[
        Feature::Thermal,
        Feature::Fan,
        Feature::GpuPower,
        Feature::Keyboard,
        Feature::Mux,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Feature::Thermal => "Thermal",
            Feature::Fan => "Fan",
            Feature::GpuPower => "GpuPower",
            Feature::Keyboard => "Keyboard",
            Feature::Mux => "Mux",
        }
    }
}

/// Linearly interpolates a single fan curve at `temp_c`.
pub fn evaluate_single_curve(points: &[CurvePoint], temp_c: u32) -> u32 {
    if points.is_empty() {
        return MAX_MANUAL_RPM;
    }
    if temp_c <= points[0].temp_c {
        return points[0].rpm;
    }
    let last = &points[points.len() - 1];
    if temp_c >= last.temp_c {
        return last.rpm;
    }
    for w in points.windows(2) {
        let p0 = w[0];
        let p1 = w[1];
        if temp_c >= p0.temp_c && temp_c <= p1.temp_c {
            let dt = p1.temp_c.saturating_sub(p0.temp_c);
            if dt == 0 {
                return p1.rpm;
            }
            let dr = p1.rpm.saturating_sub(p0.rpm);
            let frac_num = u64::from(temp_c - p0.temp_c) * u64::from(dr);
            return p0.rpm + (frac_num / u64::from(dt)) as u32;
        }
    }
    last.rpm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_rpm_and_falling_curves_are_rejected() {
        assert!(FanSetting::Manual { rpm: [0, 3000] }.validate().is_err());
        assert!(FanSetting::Manual { rpm: [2500, 4000] }.validate().is_ok());
        let p = |temp_c, rpm| CurvePoint { temp_c, rpm };
        let falling = vec![p(50, 4000), p(80, 3000)];
        assert!(FanSetting::Curve {
            points: [falling.clone(), falling]
        }
        .validate()
        .is_err());
    }
}

