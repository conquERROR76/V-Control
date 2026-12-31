//! Temporary AC-only Lid-Close Protection with verified crash-safe rollback.
//!
//! CRITICAL SAFETY CONTRACT:
//! The Windows AC lid-close power setting (`GUID_LIDCLOSE_ACTION`) is NEVER modified unless ALL
//! prerequisites succeed FIRST:
//! 1. Device is currently on AC power (`PowerSource::Ac`).
//! 2. Thermal override is NOT active.
//! 3. User gives explicit confirmation after reading the safety/thermal warning and time limit.
//! 4. Original AC lid-close action is read successfully (and is not already "Do nothing").
//! 5. Rollback journal (`%LOCALAPPDATA%\V-Control\lid-rollback.json`) is persisted and fsynced.
//! 6. An independent crash-guardian watcher process is launched, alive, AND completes the
//!    `ARMED:<nonce>` handshake — guaranteeing rollback even if `vcontrol-ui` crashes or is killed.
//!
//! Automatic restoration triggers:
//! - User toggles protection off (`action(5)`)
//! - Power switches to battery (`tick()` AND guardian watcher)
//! - Time limit expires (default 30 min, enforced by both `tick()` AND guardian watcher)
//! - Thermal override triggers (`tick()`)
//! - Normal app exit (`Drop`)
//! - Unexpected crash / kill (guardian watcher wakes immediately via `WaitForSingleObject`)
//! - Hard power cut / BSOD (stale journal recovered on next startup's first `tick()`)

use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::state::AppState;
use crate::win_util::PowerSource;

use super::l10n;

/// Maximum duration for temporary lid-close protection (30 minutes).
pub const MAX_LID_PROTECTION_SECS: u64 = 30 * 60;
/// Windows lid action value for "Do nothing".
pub const LID_ACTION_DO_NOTHING: u32 = 0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LidRollbackJournal {
    pub armed: bool,
    pub scheme_guid: String,
    pub orig_ac_action: u32,
    pub pid: u32,
    pub nonce: u64,
    pub deadline_unix_s: u64,
}

pub trait LidBackend {
    fn read_active_ac_lid_action(&self) -> Result<(String, u32), String>;
    fn write_ac_lid_action(&self, scheme_guid: &str, action: u32) -> Result<(), String>;
    fn persist_journal(&self, journal: &LidRollbackJournal) -> Result<(), String>;
    fn load_journal(&self) -> Option<LidRollbackJournal>;
    fn is_process_alive(&self, pid: u32) -> bool;
    /// Spawns and verifies the crash-safe watcher BEFORE any lid setting is written.
    fn arm_crash_guardian(
        &self,
        scheme_guid: &str,
        orig_ac_action: u32,
        timeout_secs: u64,
        nonce: u64,
    ) -> Result<(), String>;
    fn disarm_crash_guardian(&self, nonce: u64);
    fn confirm_user(&self, title: &str, body: &str) -> bool;
    fn show_notice(&self, title: &str, body: &str, warn: bool);
}

#[derive(Default)]
pub struct WinLidBackend;

#[derive(Debug, Clone)]
struct ArmedSession {
    scheme_guid: String,
    orig_ac_action: u32,
    nonce: u64,
    deadline: Instant,
    demo_mode: bool,
}

#[derive(Default)]
pub struct LidGuard {
    session: Option<ArmedSession>,
    recovery_checked: bool,
}

impl LidGuard {
    pub fn is_enabled(&self) -> bool {
        self.session.is_some()
    }

    pub fn tick(&mut self, state: &AppState, power: PowerSource) {
        self.tick_with(state, power, Instant::now(), &WinLidBackend);
    }

    pub fn toggle(&mut self, state: &AppState) {
        self.toggle_with(state, Instant::now(), &WinLidBackend);
    }

    pub fn restore_and_disarm(&mut self) {
        self.restore_and_disarm_with(&WinLidBackend);
    }

    pub fn tick_with<B: LidBackend>(
        &mut self,
        state: &AppState,
        power: PowerSource,
        now: Instant,
        backend: &B,
    ) {
        if !self.recovery_checked && !state.demo_mode {
            self.recovery_checked = true;
            recover_stale_journal(backend);
        }

        let Some(sess) = self.session.as_ref() else {
            return;
        };

        let on_ac = matches!(power, PowerSource::Ac);
        let expired = now >= sess.deadline;
        let overheating = state.thermal_override_active();

        if !on_ac || expired || overheating {
            self.restore_and_disarm_with(backend);
        }
    }

    pub fn toggle_with<B: LidBackend>(&mut self, state: &AppState, now: Instant, backend: &B) {
        if self.session.is_some() {
            self.restore_and_disarm_with(backend);
            return;
        }

        let lang = state.lang();
        let title = l10n::lid_title(lang);

        // Gate 1: AC-only
        if !matches!(state.power_source, PowerSource::Ac) {
            backend.show_notice(title, l10n::lid_ac_only_error(lang), true);
            return;
        }

        // Gate 2: Refuse while thermal override is active
        if state.thermal_override_active() {
            backend.show_notice(title, l10n::lid_thermal_error(lang), true);
            return;
        }

        // Gate 3: Explicit confirmation & warning with strict time limit
        let minutes = MAX_LID_PROTECTION_SECS / 60;
        let confirm_body = l10n::lid_confirm_body(lang, minutes);
        if !backend.confirm_user(title, &confirm_body) {
            return;
        }

        // Demo mode: simulate without writing to Windows or spawning guardian
        if state.demo_mode {
            self.session = Some(ArmedSession {
                scheme_guid: "00000000-0000-0000-0000-000000000000".into(),
                orig_ac_action: 1,
                nonce: unix_now_ms(),
                deadline: now + Duration::from_secs(MAX_LID_PROTECTION_SECS),
                demo_mode: true,
            });
            return;
        }

        // Gate 4: Read original AC lid action FIRST
        let (scheme_guid, orig_ac_action) = match backend.read_active_ac_lid_action() {
            Ok(pair) => pair,
            Err(err) => {
                backend.show_notice(title, &l10n::lid_guard_failed(lang, &err), true);
                return;
            }
        };

        if !is_safe_guid_str(&scheme_guid) || orig_ac_action > 3 {
            backend.show_notice(
                title,
                &l10n::lid_guard_failed(lang, "invalid power scheme or lid action"),
                true,
            );
            return;
        }

        if orig_ac_action == LID_ACTION_DO_NOTHING {
            backend.show_notice(title, l10n::lid_already_do_nothing(lang), false);
            return;
        }

        // Gate 5: Persist and fsync rollback journal BEFORE touching lid setting
        let nonce = unix_now_ms();
        let journal = LidRollbackJournal {
            armed: true,
            scheme_guid: scheme_guid.clone(),
            orig_ac_action,
            pid: std::process::id(),
            nonce,
            deadline_unix_s: unix_now_secs().saturating_add(MAX_LID_PROTECTION_SECS),
        };
        if let Err(err) = backend.persist_journal(&journal) {
            backend.show_notice(title, &l10n::lid_guard_failed(lang, &err), true);
            return;
        }

        // Gate 6: Arm & verify independent crash-guardian watcher BEFORE modifying lid setting
        if let Err(err) =
            backend.arm_crash_guardian(&scheme_guid, orig_ac_action, MAX_LID_PROTECTION_SECS, nonce)
        {
            let mut disarmed = journal;
            disarmed.armed = false;
            let _ = backend.persist_journal(&disarmed);
            backend.show_notice(title, &l10n::lid_guard_failed(lang, &err), true);
            return;
        }

        // All rollback guards verified! Now apply temporary AC lid action = Do nothing (0).
        if let Err(err) = backend.write_ac_lid_action(&scheme_guid, LID_ACTION_DO_NOTHING) {
            backend.disarm_crash_guardian(nonce);
            let mut disarmed = journal;
            disarmed.armed = false;
            let _ = backend.persist_journal(&disarmed);
            backend.show_notice(title, &l10n::lid_guard_failed(lang, &err), true);
            return;
        }

        self.session = Some(ArmedSession {
            scheme_guid,
            orig_ac_action,
            nonce,
            deadline: now + Duration::from_secs(MAX_LID_PROTECTION_SECS),
            demo_mode: false,
        });
    }

    pub fn restore_and_disarm_with<B: LidBackend>(&mut self, backend: &B) {
        let Some(sess) = self.session.take() else {
            return;
        };
        if sess.demo_mode {
            return;
        }

        let restored = backend
            .write_ac_lid_action(&sess.scheme_guid, sess.orig_ac_action)
            .and_then(|_| backend.read_active_ac_lid_action())
            .and_then(|(scheme, action)| {
                if scheme.eq_ignore_ascii_case(&sess.scheme_guid) && action == sess.orig_ac_action {
                    Ok(())
                } else {
                    Err("lid action readback mismatch".into())
                }
            });
        if let Err(err) = restored {
            // Preserve the journal and independent crash guardian for recovery.
            eprintln!("V-Control lid restore failed: {err}");
            self.session = Some(sess);
            return;
        }
        backend.disarm_crash_guardian(sess.nonce);
        let disarmed = LidRollbackJournal {
            armed: false,
            scheme_guid: sess.scheme_guid,
            orig_ac_action: sess.orig_ac_action,
            pid: std::process::id(),
            nonce: sess.nonce,
            deadline_unix_s: 0,
        };
        let _ = backend.persist_journal(&disarmed);
    }
}

impl Drop for LidGuard {
    fn drop(&mut self) {
        self.restore_and_disarm();
    }
}

pub fn recover_stale_journal<B: LidBackend>(backend: &B) -> bool {
    let Some(mut journal) = backend.load_journal() else {
        return false;
    };
    if !journal.armed || !is_safe_guid_str(&journal.scheme_guid) || journal.orig_ac_action > 3 {
        return false;
    }
    let expired = unix_now_secs() >= journal.deadline_unix_s;
    let owner_dead = journal.pid != std::process::id() && !backend.is_process_alive(journal.pid);
    if owner_dead || expired {
        let _ = backend.write_ac_lid_action(&journal.scheme_guid, journal.orig_ac_action);
        backend.disarm_crash_guardian(journal.nonce);
        journal.armed = false;
        let _ = backend.persist_journal(&journal);
        return true;
    }
    false
}

/// Validates a canonical hyphenated GUID (`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`)
/// so no untrusted string can ever be interpolated into `powercfg` or guardian args.
pub fn is_safe_guid_str(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn state_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("V-Control"))
}

fn journal_path() -> Option<PathBuf> {
    Some(state_dir()?.join("lid-rollback.json"))
}

fn guardian_state_path() -> Option<PathBuf> {
    Some(state_dir()?.join("lid-guard.state"))
}

#[cfg(windows)]
mod win_lid {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, LocalFree, ERROR_SUCCESS, HLOCAL, HWND, STILL_ACTIVE,
    };
    use windows::Win32::System::Power::{
        PowerGetActiveScheme, PowerReadACValueIndex, PowerSetActiveScheme, PowerWriteACValueIndex,
    };
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK,
        MB_SETFOREGROUND, MB_YESNO,
    };

    const GUID_SYSTEM_BUTTON_SUBGROUP: GUID =
        GUID::from_u128(0x4f97_1e89_eebd_4455_a8de_9e59_040e_7347);
    const GUID_LIDCLOSE_ACTION: GUID =
        GUID::from_u128(0x5ca8_3367_6e45_459f_a27b_476b_1d01_c936);

    fn format_guid(g: GUID) -> String {
        format!(
            "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            g.data1,
            g.data2,
            g.data3,
            g.data4[0],
            g.data4[1],
            g.data4[2],
            g.data4[3],
            g.data4[4],
            g.data4[5],
            g.data4[6],
            g.data4[7],
        )
    }

    fn parse_guid(s: &str) -> Result<GUID, String> {
        if !is_safe_guid_str(s) {
            return Err("invalid guid".into());
        }
        let d1 = u32::from_str_radix(&s[0..8], 16).map_err(|_| "guid d1")?;
        let d2 = u16::from_str_radix(&s[9..13], 16).map_err(|_| "guid d2")?;
        let d3 = u16::from_str_radix(&s[14..18], 16).map_err(|_| "guid d3")?;
        let mut d4 = [0u8; 8];
        d4[0] = u8::from_str_radix(&s[19..21], 16).map_err(|_| "guid d4")?;
        d4[1] = u8::from_str_radix(&s[21..23], 16).map_err(|_| "guid d4")?;
        for i in 0..6 {
            let off = 24 + i * 2;
            d4[2 + i] = u8::from_str_radix(&s[off..off + 2], 16).map_err(|_| "guid d4")?;
        }
        Ok(GUID {
            data1: d1,
            data2: d2,
            data3: d3,
            data4: d4,
        })
    }

    fn write_synced(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all: {e}"))?;
        }
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .map_err(|e| format!("open {}: {e}", path.display()))?;
        f.write_all(bytes).map_err(|e| format!("write: {e}"))?;
        f.sync_all().map_err(|e| format!("sync_all: {e}"))?;
        Ok(())
    }

    impl LidBackend for WinLidBackend {
        fn read_active_ac_lid_action(&self) -> Result<(String, u32), String> {
            unsafe {
                let mut scheme_ptr: *mut GUID = std::ptr::null_mut();
                let rc = PowerGetActiveScheme(None, &mut scheme_ptr);
                if rc != ERROR_SUCCESS || scheme_ptr.is_null() {
                    return Err(format!("PowerGetActiveScheme failed ({})", rc.0));
                }
                let scheme = *scheme_ptr;
                let _ = LocalFree(HLOCAL(scheme_ptr.cast()));

                let mut val = 0u32;
                let rd = PowerReadACValueIndex(
                    None,
                    Some(&scheme),
                    Some(&GUID_SYSTEM_BUTTON_SUBGROUP),
                    Some(&GUID_LIDCLOSE_ACTION),
                    &mut val,
                );
                if rd != ERROR_SUCCESS {
                    return Err(format!("PowerReadACValueIndex failed ({})", rd.0));
                }
                Ok((format_guid(scheme), val))
            }
        }

        fn write_ac_lid_action(&self, scheme_guid: &str, action: u32) -> Result<(), String> {
            let scheme = parse_guid(scheme_guid)?;
            unsafe {
                let wr = PowerWriteACValueIndex(
                    None,
                    &scheme,
                    Some(&GUID_SYSTEM_BUTTON_SUBGROUP),
                    Some(&GUID_LIDCLOSE_ACTION),
                    action,
                );
                if wr != ERROR_SUCCESS {
                    return Err(format!("PowerWriteACValueIndex failed ({})", wr.0));
                }
                let act = PowerSetActiveScheme(None, Some(&scheme));
                if act != ERROR_SUCCESS {
                    return Err(format!("PowerSetActiveScheme failed ({})", act.0));
                }
                Ok(())
            }
        }

        fn persist_journal(&self, journal: &LidRollbackJournal) -> Result<(), String> {
            let path = journal_path().ok_or_else(|| "LOCALAPPDATA unavailable".to_string())?;
            let json = serde_json::to_vec_pretty(journal).map_err(|e| e.to_string())?;
            write_synced(&path, &json)
        }

        fn load_journal(&self) -> Option<LidRollbackJournal> {
            let path = journal_path()?;
            let bytes = std::fs::read(path).ok()?;
            serde_json::from_slice(&bytes).ok()
        }

        fn is_process_alive(&self, pid: u32) -> bool {
            unsafe {
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                    return false;
                };
                let mut code = 0u32;
                let alive =
                    GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
                let _ = CloseHandle(h);
                alive
            }
        }

        fn arm_crash_guardian(
            &self,
            scheme_guid: &str,
            orig_ac_action: u32,
            timeout_secs: u64,
            nonce: u64,
        ) -> Result<(), String> {
            if !is_safe_guid_str(scheme_guid) || orig_ac_action > 3 {
                return Err("invalid guardian parameters".into());
            }
            let state_path =
                guardian_state_path().ok_or_else(|| "LOCALAPPDATA unavailable".to_string())?;
            let j_path = journal_path().ok_or_else(|| "LOCALAPPDATA unavailable".to_string())?;

            let arming_token = format!("ARMING:{nonce}");
            let armed_token = format!("ARMED:{nonce}");
            let disarmed_token = format!("DISARMED:{nonce}");
            write_synced(&state_path, arming_token.as_bytes())?;

            // Independent watcher process: confirms ARMED handshake, then blocks on parent PID
            // exit/crash, battery switch, or timeout, restoring AC lid action via powercfg.
            let script = r#"
param($ParentPid, $Scheme, $OrigAction, $TimeoutSec, $Nonce, $StateFile, $JournalFile)
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class VcGuardNative {
    [StructLayout(LayoutKind.Sequential)]
    public struct SYSTEM_POWER_STATUS {
        public byte ACLineStatus;
        public byte BatteryFlag;
        public byte BatteryLifePercent;
        public byte SystemStatusFlag;
        public uint BatteryLifeTime;
        public uint BatteryFullLifeTime;
    }
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern uint WaitForSingleObject(IntPtr handle, uint ms);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool GetSystemPowerStatus(out SYSTEM_POWER_STATUS sps);
}
"@
$hProc = [VcGuardNative]::OpenProcess(0x00100000, $false, [uint32]$ParentPid)
if ($hProc -eq [IntPtr]::Zero) { exit 2 }
[System.IO.File]::WriteAllText($StateFile, "ARMED:$Nonce")
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$disarmed = $false
while ($true) {
    if (Test-Path $StateFile) {
        $txt = [System.IO.File]::ReadAllText($StateFile).Trim()
        if ($txt -eq "DISARMED:$Nonce") { $disarmed = $true; break }
    }
    $w = [VcGuardNative]::WaitForSingleObject($hProc, 1000)
    if ($w -eq 0) { break }
    $sps = New-Object VcGuardNative+SYSTEM_POWER_STATUS
    if ([VcGuardNative]::GetSystemPowerStatus([ref]$sps)) {
        if ($sps.ACLineStatus -ne 1) { break }
    }
    if ($sw.Elapsed.TotalSeconds -ge [double]$TimeoutSec) { break }
}
[void][VcGuardNative]::CloseHandle($hProc)
if (-not $disarmed) {
    & powercfg.exe /setacvalueindex $Scheme 4f971e89-eebd-4455-a8de-9e59040e7347 5ca83367-6e45-459f-a27b-476b1d01c936 $OrigAction | Out-Null
    & powercfg.exe /setactive $Scheme | Out-Null
    [System.IO.File]::WriteAllText($StateFile, "RESTORED:$Nonce")
    $json = '{"armed":false,"scheme_guid":"' + $Scheme + '","orig_ac_action":' + $OrigAction + ',"pid":' + $ParentPid + ',"nonce":' + $Nonce + ',"deadline_unix_s":0}'
    [System.IO.File]::WriteAllText($JournalFile, $json)
}
"#;

            let ps_exe = std::env::var_os("SystemRoot")
                .map(|r| {
                    PathBuf::from(r)
                        .join("System32")
                        .join("WindowsPowerShell")
                        .join("v1.0")
                        .join("powershell.exe")
                })
                .filter(|p| p.is_file())
                .unwrap_or_else(|| PathBuf::from("powershell.exe"));

            let mut child = Command::new(ps_exe)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    &format!("& {{ {script} }} @args"),
                    "--",
                    &std::process::id().to_string(),
                    scheme_guid,
                    &orig_ac_action.to_string(),
                    &timeout_secs.to_string(),
                    &nonce.to_string(),
                    &state_path.to_string_lossy(),
                    &j_path.to_string_lossy(),
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .spawn()
                .map_err(|e| format!("guardian spawn failed: {e}"))?;

            // Wait up to 4 seconds for the guardian to compile & write ARMED:<nonce>
            // while remaining alive. If it fails or dies early, ABORT before touching lid!
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(4) {
                if let Ok(Some(status)) = child.try_wait() {
                    return Err(format!("guardian exited prematurely ({status})"));
                }
                if let Ok(txt) = std::fs::read_to_string(&state_path) {
                    if txt.trim() == armed_token {
                        return Ok(());
                    }
                }
                std::thread::sleep(Duration::from_millis(75));
            }

            let _ = write_synced(&state_path, disarmed_token.as_bytes());
            let _ = child.kill();
            let _ = child.wait();
            Err("guardian handshake timed out".into())
        }

        fn disarm_crash_guardian(&self, nonce: u64) {
            if let Some(path) = guardian_state_path() {
                let _ = write_synced(&path, format!("DISARMED:{nonce}").as_bytes());
            }
        }

        fn confirm_user(&self, title: &str, body: &str) -> bool {
            let t = crate::win_util::to_wide_null(title);
            let b = crate::win_util::to_wide_null(body);
            unsafe {
                MessageBoxW(
                    HWND::default(),
                    PCWSTR(b.as_ptr()),
                    PCWSTR(t.as_ptr()),
                    MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND,
                ) == IDYES
            }
        }

        fn show_notice(&self, title: &str, body: &str, warn: bool) {
            let t = crate::win_util::to_wide_null(title);
            let b = crate::win_util::to_wide_null(body);
            let flags = MB_OK
                | MB_SETFOREGROUND
                | if warn {
                    MB_ICONWARNING
                } else {
                    MB_ICONINFORMATION
                };
            unsafe {
                let _ = MessageBoxW(
                    HWND::default(),
                    PCWSTR(b.as_ptr()),
                    PCWSTR(t.as_ptr()),
                    flags,
                );
            }
        }
    }
}

#[cfg(not(windows))]
impl LidBackend for WinLidBackend {
    fn read_active_ac_lid_action(&self) -> Result<(String, u32), String> {
        Err("non-windows".into())
    }
    fn write_ac_lid_action(&self, _s: &str, _a: u32) -> Result<(), String> {
        Err("non-windows".into())
    }
    fn persist_journal(&self, _j: &LidRollbackJournal) -> Result<(), String> {
        Err("non-windows".into())
    }
    fn load_journal(&self) -> Option<LidRollbackJournal> {
        None
    }
    fn is_process_alive(&self, _pid: u32) -> bool {
        false
    }
    fn arm_crash_guardian(&self, _s: &str, _a: u32, _t: u64, _n: u64) -> Result<(), String> {
        Err("non-windows".into())
    }
    fn disarm_crash_guardian(&self, _n: u64) {}
    fn confirm_user(&self, _t: &str, _b: &str) -> bool {
        false
    }
    fn show_notice(&self, _t: &str, _b: &str, _w: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::UiSettings;
    use std::cell::{Cell, RefCell};
    use vcontrol_core::protocol::Status;

    struct MockLidBackend {
        scheme: String,
        ac_action: Cell<u32>,
        writes: RefCell<Vec<u32>>,
        journal: RefCell<Option<LidRollbackJournal>>,
        fail_journal: Cell<bool>,
        fail_guardian: Cell<bool>,
        guardian_armed: Cell<bool>,
        guardian_disarms: Cell<u32>,
        user_confirms: Cell<bool>,
        notices: RefCell<Vec<String>>,
        alive_pid: Cell<Option<u32>>,
    }

    impl MockLidBackend {
        fn new(orig_action: u32) -> Self {
            Self {
                scheme: "381b4222-f694-41f0-9685-ff5bb260df2e".into(),
                ac_action: Cell::new(orig_action),
                writes: RefCell::new(Vec::new()),
                journal: RefCell::new(None),
                fail_journal: Cell::new(false),
                fail_guardian: Cell::new(false),
                guardian_armed: Cell::new(false),
                guardian_disarms: Cell::new(0),
                user_confirms: Cell::new(true),
                notices: RefCell::new(Vec::new()),
                alive_pid: Cell::new(None),
            }
        }
    }

    impl LidBackend for MockLidBackend {
        fn read_active_ac_lid_action(&self) -> Result<(String, u32), String> {
            Ok((self.scheme.clone(), self.ac_action.get()))
        }
        fn write_ac_lid_action(&self, _s: &str, action: u32) -> Result<(), String> {
            self.ac_action.set(action);
            self.writes.borrow_mut().push(action);
            Ok(())
        }
        fn persist_journal(&self, journal: &LidRollbackJournal) -> Result<(), String> {
            if self.fail_journal.get() {
                return Err("disk error".into());
            }
            *self.journal.borrow_mut() = Some(journal.clone());
            Ok(())
        }
        fn load_journal(&self) -> Option<LidRollbackJournal> {
            self.journal.borrow().clone()
        }
        fn is_process_alive(&self, pid: u32) -> bool {
            self.alive_pid.get() == Some(pid)
        }
        fn arm_crash_guardian(&self, _s: &str, _a: u32, _t: u64, _n: u64) -> Result<(), String> {
            if self.fail_guardian.get() {
                return Err("guardian unavailable".into());
            }
            self.guardian_armed.set(true);
            Ok(())
        }
        fn disarm_crash_guardian(&self, _n: u64) {
            self.guardian_armed.set(false);
            self.guardian_disarms.set(self.guardian_disarms.get() + 1);
        }
        fn confirm_user(&self, _t: &str, _b: &str) -> bool {
            self.user_confirms.get()
        }
        fn show_notice(&self, _t: &str, body: &str, _w: bool) {
            self.notices.borrow_mut().push(body.to_string());
        }
    }

    #[test]
    fn refuses_on_battery_or_cancel_or_failed_rollback_guard_without_writing_lid() {
        let mut st = AppState::new(false, UiSettings::default(), false);
        let backend = MockLidBackend::new(1);
        let mut guard = LidGuard::default();
        let t0 = Instant::now();

        // 1) Refuses on battery
        st.power_source = PowerSource::Battery(Some(80));
        guard.toggle_with(&st, t0, &backend);
        assert!(!guard.is_enabled());
        assert!(backend.writes.borrow().is_empty());

        // 2) Refuses when user declines confirmation
        st.power_source = PowerSource::Ac;
        backend.user_confirms.set(false);
        guard.toggle_with(&st, t0, &backend);
        assert!(!guard.is_enabled());
        assert!(backend.writes.borrow().is_empty());

        // 3) Refuses if journal persistence fails -> NEVER writes lid setting!
        backend.user_confirms.set(true);
        backend.fail_journal.set(true);
        guard.toggle_with(&st, t0, &backend);
        assert!(!guard.is_enabled());
        assert!(backend.writes.borrow().is_empty());

        // 4) Refuses if crash guardian fails handshake -> NEVER writes lid setting!
        backend.fail_journal.set(false);
        backend.fail_guardian.set(true);
        guard.toggle_with(&st, t0, &backend);
        assert!(!guard.is_enabled());
        assert!(backend.writes.borrow().is_empty());
        assert!(backend.journal.borrow().as_ref().is_some_and(|j| !j.armed));
    }

    #[test]
    fn failed_lid_readback_preserves_guardian_and_journal_until_verified() {
        let mut state = AppState::new(false, UiSettings::default(), false);
        state.power_source = PowerSource::Ac;
        let mut backend = MockLidBackend::new(1);
        let mut guard = LidGuard::default();
        guard.toggle_with(&state, Instant::now(), &backend);
        let original = std::mem::take(&mut backend.scheme);
        guard.restore_and_disarm_with(&backend);
        assert!(guard.is_enabled());
        assert!(backend.guardian_armed.get());
        assert!(backend.load_journal().unwrap().armed);
        backend.scheme = original;
        guard.restore_and_disarm_with(&backend);
        assert!(!guard.is_enabled());
        assert!(!backend.guardian_armed.get());
        assert!(!backend.load_journal().unwrap().armed);
    }

    #[test]
    fn arms_when_all_guards_verified_and_restores_on_battery_timeout_and_thermal() {
        let mut st = AppState::new(false, UiSettings::default(), false);
        st.power_source = PowerSource::Ac;
        let backend = MockLidBackend::new(1); // Sleep
        let mut guard = LidGuard::default();
        let t0 = Instant::now();

        guard.toggle_with(&st, t0, &backend);
        assert!(guard.is_enabled());
        assert_eq!(backend.ac_action.get(), 0); // Do nothing
        assert!(backend.guardian_armed.get());

        // Battery switch -> immediate restore
        guard.tick_with(
            &st,
            PowerSource::Battery(Some(99)),
            t0 + Duration::from_secs(5),
            &backend,
        );
        assert!(!guard.is_enabled());
        assert_eq!(backend.ac_action.get(), 1); // Restored to Sleep
        assert!(!backend.guardian_armed.get());

        // Re-arm and test time-limit auto-restore
        guard.toggle_with(&st, t0, &backend);
        assert!(guard.is_enabled());
        guard.tick_with(
            &st,
            PowerSource::Ac,
            t0 + Duration::from_secs(MAX_LID_PROTECTION_SECS),
            &backend,
        );
        assert!(!guard.is_enabled());
        assert_eq!(backend.ac_action.get(), 1);

        // Re-arm and test thermal override auto-restore
        guard.toggle_with(&st, t0, &backend);
        assert!(guard.is_enabled());
        let status = Status {
            thermal_override: true,
            ..Status::default()
        };
        st.status = Some(status);
        guard.tick_with(&st, PowerSource::Ac, t0 + Duration::from_secs(10), &backend);
        assert!(!guard.is_enabled());
        assert_eq!(backend.ac_action.get(), 1);
    }

    #[test]
    fn recovers_stale_journal_after_hard_crash() {
        let backend = MockLidBackend::new(0);
        *backend.journal.borrow_mut() = Some(LidRollbackJournal {
            armed: true,
            scheme_guid: "381b4222-f694-41f0-9685-ff5bb260df2e".into(),
            orig_ac_action: 1,
            pid: 999_999,
            nonce: 42,
            deadline_unix_s: unix_now_secs() + 600,
        });
        assert!(recover_stale_journal(&backend));
        assert_eq!(backend.ac_action.get(), 1);
        assert!(!backend.journal.borrow().as_ref().unwrap().armed);
    }

    #[test]
    fn guid_validator_rejects_injection() {
        assert!(is_safe_guid_str("381b4222-f694-41f0-9685-ff5bb260df2e"));
        assert!(!is_safe_guid_str(
            "381b4222-f694-41f0-9685-ff5bb260df2e; calc"
        ));
        assert!(!is_safe_guid_str("not-a-guid"));
    }
}
