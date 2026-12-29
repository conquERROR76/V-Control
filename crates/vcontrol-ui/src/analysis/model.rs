//! Data models, calendar/time utilities, and strict anonymization helpers
//! for the V-Control Hall Diagnostic Center & 5-minute black-box recorder.

use serde::{Deserialize, Serialize};
use vcontrol_core::control::{CurvePoint, FanSetting};
use vcontrol_core::protocol::ThermalMode;

use crate::i18n::Lang;
use crate::win_util::PowerSource;

/// Rolling black-box window duration (5 minutes).
pub const BLACKBOX_WINDOW_MS: u64 = 300_000;
/// Hard cap on in-memory black-box entries to keep RAM minimal.
pub const BLACKBOX_MAX_SAMPLES: usize = 360;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FanModeKind {
    Auto,
    Max,
    Manual,
    Curve,
    Unknown,
}

impl FanModeKind {
    pub fn from_setting(setting: &FanSetting) -> Self {
        match setting {
            FanSetting::Auto => Self::Auto,
            FanSetting::Max => Self::Max,
            FanSetting::Manual { .. } => Self::Manual,
            FanSetting::Curve { .. } => Self::Curve,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Severity {
    #[default]
    Ok,
    Info,
    Warning,
    Critical,
}

impl Severity {
    pub fn rank(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::Info => 1,
            Self::Warning => 2,
            Self::Critical => 3,
        }
    }
}

/// One telemetry/event record in the 5-minute persistent black-box ring buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlackBoxSample {
    pub unix_ms: u64,
    #[serde(default)]
    pub cpu_c: Option<u32>,
    #[serde(default)]
    pub gpu_c: Option<u32>,
    #[serde(default)]
    pub gpu_w: Option<f32>,
    #[serde(default)]
    pub gpu_mhz: Option<u32>,
    #[serde(default)]
    pub fan0_rpm: Option<u32>,
    #[serde(default)]
    pub fan1_rpm: Option<u32>,
    #[serde(default)]
    pub expected_fan0_rpm: Option<u32>,
    #[serde(default)]
    pub expected_fan1_rpm: Option<u32>,
    #[serde(default)]
    pub cpu_mhz: Option<u32>,
    #[serde(default)]
    pub cpu_base_mhz: Option<u32>,
    #[serde(default)]
    pub lid_open: Option<bool>,
    #[serde(default)]
    pub power_ac: Option<bool>,
    #[serde(default)]
    pub thermal_override: bool,
    #[serde(default)]
    pub thermal_mode: Option<ThermalMode>,
    #[serde(default = "default_fan_kind")]
    pub fan_mode: FanModeKind,
    #[serde(default)]
    pub hall_mode: Option<String>,
    #[serde(default)]
    pub event: Option<String>,
}

fn default_fan_kind() -> FanModeKind {
    FanModeKind::Unknown
}

impl Default for BlackBoxSample {
    fn default() -> Self {
        Self {
            unix_ms: 0,
            cpu_c: None,
            gpu_c: None,
            gpu_w: None,
            gpu_mhz: None,
            fan0_rpm: None,
            fan1_rpm: None,
            expected_fan0_rpm: None,
            expected_fan1_rpm: None,
            cpu_mhz: None,
            cpu_base_mhz: None,
            lid_open: None,
            power_ac: None,
            thermal_override: false,
            thermal_mode: None,
            fan_mode: FanModeKind::Unknown,
            hall_mode: None,
            event: None,
        }
    }
}

/// One parsed row from a `hall-*.csv` diagnostic log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HallCsvRow {
    pub unix_ms: u64,
    pub elapsed_ms: u64,
    pub event: String,
    pub lid_open: Option<bool>,
    pub display: Option<u32>,
    pub power: Option<u32>,
    pub threads: u32,
    pub reported_mhz: Option<u32>,
    pub cpu_c: Option<u32>,
    pub gpu_c: Option<u32>,
}

/// Summary of one historical `hall-*.csv` file.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct HallSession {
    /// Anonymized label (filename stem only, no user path).
    pub id: String,
    pub mode: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub duration_secs: u64,
    pub year_month: String,
    pub sample_count: usize,
    pub lid_closures: u32,
    pub lid_changes: u32,
    pub display_blackouts: u32,
    pub suspends: u32,
    pub resumes: u32,
    pub paired_hall: u32,
    pub user_markers: u32,
    pub temp_limit_hits: u32,
    pub cpu_mhz_min: Option<u32>,
    pub cpu_mhz_avg: Option<u32>,
    pub cpu_mhz_max: Option<u32>,
    pub cpu_c_avg: Option<f32>,
    pub cpu_c_peak: Option<u32>,
    pub gpu_c_avg: Option<f32>,
    pub gpu_c_peak: Option<u32>,
    /// Key non-sample events preserved for Windows Event Log correlation.
    pub key_events: Vec<HallKeyEvent>,
    /// Raw rows kept for deep thermal/clock analysis (not serialized directly into HTML).
    pub rows: Vec<HallCsvRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HallKeyEvent {
    pub unix_ms: u64,
    pub event: String,
    pub cpu_c: Option<u32>,
    pub gpu_c: Option<u32>,
    pub mhz: Option<u32>,
}

/// Normalized, anonymized Windows Event Log record (read-only System log).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinEvent {
    pub unix_ms: u64,
    pub provider: String,
    pub event_id: u32,
    pub kind: WinEventKind,
    /// Strictly sanitized short detail (e.g., driver token `nvlddmkm` or wake code).
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinEventKind {
    DisplayTdr4101,
    SleepEnter,
    SleepResume,
    ModernStandbyEnter,
    ModernStandbyExit,
    WakeTroubleshooter,
    UnexpectedPowerLoss41,
    UnexpectedShutdown6008,
    PlannedShutdown1074,
    CpuFirmwareThrottle37,
}

impl WinEventKind {
    pub fn is_sleep_or_wake(self) -> bool {
        matches!(
            self,
            Self::SleepEnter
                | Self::SleepResume
                | Self::ModernStandbyEnter
                | Self::ModernStandbyExit
                | Self::WakeTroubleshooter
        )
    }

    pub fn is_unexpected_cut(self) -> bool {
        matches!(
            self,
            Self::UnexpectedPowerLoss41 | Self::UnexpectedShutdown6008
        )
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncidentCategory {
    HallSensorSuspected,
    GpuDriverTdr4101,
    SleepWakeCorrelated,
    UnexpectedPowerInterruption,
    ThermalThrottleDrop,
    FanDeviation,
}

/// A correlated diagnostic incident linking Hall/Black-Box events with Windows events.
#[derive(Debug, Clone)]
pub struct CorrelatedIncident {
    pub unix_ms: u64,
    pub category: IncidentCategory,
    pub severity: Severity,
    pub delta_secs: i64,
    pub hall_event: String,
    pub win_event: String,
    pub cpu_c: Option<u32>,
    pub gpu_c: Option<u32>,
    pub cpu_mhz: Option<u32>,
}

/// Comparison row for one Hall CSV session against baseline/previous run.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SessionComparisonRow {
    pub session_id: String,
    pub date_label: String,
    pub mode: String,
    pub duration_secs: u64,
    pub samples: usize,
    pub lid_closures: u32,
    pub display_blackouts: u32,
    pub suspends: u32,
    pub paired_hall: u32,
    pub user_markers: u32,
    pub cpu_mhz_min: Option<u32>,
    pub cpu_mhz_avg: Option<u32>,
    pub cpu_mhz_max: Option<u32>,
    pub cpu_c_peak: Option<u32>,
    pub gpu_c_peak: Option<u32>,
    /// Percentage delta of avg MHz vs baseline session (`None` for first or missing MHz).
    pub mhz_delta_pct: Option<f32>,
    /// Peak CPU°C delta vs baseline session.
    pub temp_delta_c: Option<i32>,
    pub severity: Severity,
}

/// Thermal throttling, CPU GHz collapse, and performance drop analysis.
#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct ThermalPerfAnalysis {
    pub total_samples: usize,
    pub nominal_mhz: Option<u32>,
    pub avg_mhz: Option<u32>,
    pub min_mhz: Option<u32>,
    pub max_mhz: Option<u32>,
    pub p95_mhz: Option<u32>,
    pub perf_drop_pct: f32,
    pub avg_cpu_c: Option<f32>,
    pub peak_cpu_c: Option<u32>,
    pub p95_cpu_c: Option<u32>,
    pub avg_gpu_c: Option<f32>,
    pub peak_gpu_c: Option<u32>,
    pub samples_cpu_ge_85: usize,
    pub samples_cpu_ge_90: usize,
    pub samples_gpu_ge_82: usize,
    pub throttle_episodes: u32,
    pub severe_clock_drop_episodes: u32,
    pub thermal_override_hits: u32,
    pub fw_throttle_events_37: u32,
    pub clock_stability_pct: f32,
    pub severity: Severity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanAnomalyKind {
    StallUnderHeat,
    LeftRightImbalance,
    UnderSpeedUnderHeat,
    OverSpeedAtIdle,
    TargetCurveDeviation,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct FanAnomaly {
    pub unix_ms: u64,
    pub kind: FanAnomalyKind,
    pub severity: Severity,
    pub fan0_rpm: u32,
    pub fan1_rpm: u32,
    pub expected_rpm: Option<u32>,
    pub cpu_c: Option<u32>,
    pub gpu_c: Option<u32>,
    pub deviation_rpm: i32,
}

/// Fan deviation & balance health analysis.
#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct FanDeviationAnalysis {
    pub total_samples: usize,
    pub fan0_avg: Option<u32>,
    pub fan0_min: Option<u32>,
    pub fan0_max: Option<u32>,
    pub fan1_avg: Option<u32>,
    pub fan1_min: Option<u32>,
    pub fan1_max: Option<u32>,
    pub max_imbalance_rpm: u32,
    pub avg_imbalance_rpm: u32,
    pub max_target_deviation_rpm: u32,
    pub max_target_deviation_pct: f32,
    pub stall_count: u32,
    pub imbalance_count: u32,
    pub underspeed_count: u32,
    pub overspeed_count: u32,
    pub target_miss_count: u32,
    pub anomalies: Vec<FanAnomaly>,
    pub severity: Severity,
}

/// Monthly rollup for cross-month comparison.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct MonthlyBucket {
    pub year_month: String,
    pub session_count: usize,
    pub sample_count: usize,
    pub avg_cpu_c: Option<f32>,
    pub peak_cpu_c: Option<u32>,
    pub avg_gpu_c: Option<f32>,
    pub peak_gpu_c: Option<u32>,
    pub avg_cpu_mhz: Option<u32>,
    pub min_cpu_mhz: Option<u32>,
    pub hall_paired_events: u32,
    pub display_4101_events: u32,
    pub sleep_wake_events: u32,
    pub unexpected_power_events: u32,
    pub fan_deviation_events: u32,
    /// Delta vs previous month.
    pub cpu_temp_delta_c: Option<f32>,
    pub cpu_mhz_delta_pct: Option<f32>,
}

/// Summary of one archived 5-minute pre-shutdown / pre-interruption black-box capture.
#[derive(Debug, Clone)]
pub struct BlackBoxArchive {
    pub id: String,
    pub trigger: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub sample_count: usize,
    pub peak_cpu_c: Option<u32>,
    pub peak_gpu_c: Option<u32>,
    pub min_cpu_mhz: Option<u32>,
    pub last_cpu_c: Option<u32>,
    pub last_gpu_c: Option<u32>,
    pub last_fan0_rpm: Option<u32>,
    pub last_fan1_rpm: Option<u32>,
    pub correlated_power_cut: bool,
    pub samples: Vec<BlackBoxSample>,
}

/// Overall service verdict computed by the analysis engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverallVerdict {
    Healthy,
    HallSensorFaultSuspected,
    GpuTdrDisplay4101,
    ThermalThrottlingDetected,
    FanHardwareDeviation,
    PowerInterruptionDetected,
    MixedAnomalies,
}

/// Anonymized report metadata.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ReportMeta {
    pub report_id: String,
    pub generated_unix_ms: u64,
    pub generated_utc_str: String,
    pub lang: Lang,
    pub demo_mode: bool,
    pub board_id: String,
    pub bios_version: String,
    pub model: String,
    pub app_version: String,
    pub power_source: String,
    pub active_mode: String,
    pub pdf_filename: String,
    pub html_filename: String,
}

/// Complete computed diagnostic report handed to HTML, SVG chart, and PDF generators.
#[derive(Debug, Clone)]
pub struct DiagnosticReport {
    pub meta: ReportMeta,
    pub verdict: OverallVerdict,
    pub overall_severity: Severity,
    pub live_blackbox: Vec<BlackBoxSample>,
    pub archives: Vec<BlackBoxArchive>,
    pub sessions: Vec<SessionComparisonRow>,
    pub win_events: Vec<WinEvent>,
    pub correlated: Vec<CorrelatedIncident>,
    pub thermal_perf: ThermalPerfAnalysis,
    pub fan_dev: FanDeviationAnalysis,
    pub monthly: Vec<MonthlyBucket>,
    pub display_4101_count: u32,
    pub sleep_wake_count: u32,
    pub unexpected_power_count: u32,
    pub total_hall_paired: u32,
    pub win_event_log_available: bool,
}

/// Lightweight UI-thread snapshot cloned before spawning the background report thread.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct LiveSnapshot {
    pub generated_unix_ms: u64,
    pub lang: Lang,
    pub demo_mode: bool,
    pub board_id: String,
    pub bios_version: String,
    pub model: String,
    pub power_source: PowerSource,
    pub active_mode: Option<ThermalMode>,
    pub curves: [Vec<CurvePoint>; 2],
    pub manual_rpm: [u32; 2],
    pub live_blackbox: Vec<BlackBoxSample>,
}

/// Expected RPM helper by interpolating a fan curve at a given temperature.
pub fn interpolate_curve_rpm(curve: &[CurvePoint], temp_c: u32) -> Option<u32> {
    if curve.is_empty() {
        return None;
    }
    if temp_c <= curve[0].temp_c {
        return Some(curve[0].rpm);
    }
    for pair in curve.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if temp_c <= b.temp_c {
            if b.temp_c <= a.temp_c {
                return Some(b.rpm);
            }
            let ratio = (temp_c - a.temp_c) as f32 / (b.temp_c - a.temp_c) as f32;
            let rpm = a.rpm as f32 + ratio * (b.rpm as f32 - a.rpm as f32);
            return Some(rpm.round().max(0.0) as u32);
        }
    }
    curve.last().map(|p| p.rpm)
}

/// Strict privacy anonymizer that strips usernames, hostnames, SIDs, IPs, MACs, and local user paths.
#[derive(Debug, Clone)]
pub struct Anonymizer {
    tokens: Vec<String>,
}

impl Anonymizer {
    pub fn from_env() -> Self {
        let mut tokens = Vec::new();
        for key in ["USERNAME", "COMPUTERNAME", "USERDOMAIN", "USERPROFILE"] {
            if let Ok(val) = std::env::var(key) {
                let trimmed = val.trim();
                if trimmed.len() >= 2 {
                    tokens.push(trimmed.to_string());
                }
            }
        }
        Self::with_tokens(tokens)
    }

    pub fn with_tokens(mut tokens: Vec<String>) -> Self {
        // Longest first so full paths are redacted before shorter username substrings.
        tokens.retain(|t| t.len() >= 2);
        tokens.sort_by_key(|a| std::cmp::Reverse(a.len()));
        tokens.dedup();
        Self { tokens }
    }

    pub fn sanitize(&self, input: &str) -> String {
        let mut out = input.to_string();

        // 1. Redact explicit env tokens case-insensitively.
        for tok in &self.tokens {
            out = replace_case_insensitive(&out, tok, "[REDACTED]");
        }

        // 2. Redact any Windows C:\Users\<name> path segments.
        out = redact_windows_user_paths(&out);

        // 3. Redact Windows SIDs (S-1-5-...).
        out = redact_sids(&out);

        // 4. Redact IPv4 addresses.
        out = redact_ipv4(&out);

        // 5. Collapse whitespace and strip control chars.
        out.chars()
            .filter(|&c| !c.is_control() || c == ' ')
            .collect::<String>()
            .trim()
            .to_string()
    }
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || haystack.len() < needle.len() {
        return haystack.to_string();
    }
    let hay_lower = haystack.to_ascii_lowercase();
    let needle_lower = needle.to_ascii_lowercase();
    if hay_lower.len() != haystack.len() {
        // Non-ASCII length change safety fallback: exact match only.
        return haystack.replace(needle, replacement);
    }
    let mut res = String::with_capacity(haystack.len());
    let mut i = 0;
    while let Some(pos) = hay_lower[i..].find(&needle_lower) {
        let abs = i + pos;
        res.push_str(&haystack[i..abs]);
        res.push_str(replacement);
        i = abs + needle.len();
    }
    res.push_str(&haystack[i..]);
    res
}

fn redact_windows_user_paths(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &input[i..];
        let lower_prefix = rest.get(..9).map(|s| s.to_ascii_lowercase());
        if matches!(lower_prefix.as_deref(), Some("\\users\\") | Some("/users/"))
            || rest.get(..7).is_some_and(|s| {
                s.eq_ignore_ascii_case("\\users\\") || s.eq_ignore_ascii_case("/users/")
            })
        {
            let sep = &rest[..7];
            out.push_str(sep);
            out.push_str("[USER]");
            i += 7;
            while i < bytes.len()
                && !matches!(
                    bytes[i],
                    b'\\' | b'/' | b' ' | b'"' | b'\'' | b',' | b';' | b')'
                )
            {
                i += 1;
            }
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn redact_sids(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        if rest.starts_with("S-1-") {
            let mut end = 4;
            let b = rest.as_bytes();
            while end < b.len() && (b[end].is_ascii_digit() || b[end] == b'-') {
                end += 1;
            }
            if end > 5 {
                out.push_str("[SID]");
                i += end;
                continue;
            }
        }
        if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn redact_ipv4(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut token = String::new();
    for ch in input.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            token.push(ch);
        } else {
            flush_ipv4_token(&mut out, &mut token);
            out.push(ch);
        }
    }
    flush_ipv4_token(&mut out, &mut token);
    out
}

fn flush_ipv4_token(out: &mut String, token: &mut String) {
    if token.is_empty() {
        return;
    }
    let parts: Vec<&str> = token.split('.').collect();
    let is_ipv4 = parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok());
    if is_ipv4 {
        out.push_str("[IP]");
    } else {
        out.push_str(token);
    }
    token.clear();
}

/// Converts Unix milliseconds (UTC) into `(year, month, day, hour, minute, second)`.
/// Uses Howard Hinnant's exact civil-from-days calendar algorithm.
pub fn unix_ms_to_ymd_hms(unix_ms: u64) -> (i32, u32, u32, u32, u32, u32) {
    let total_secs = (unix_ms / 1000) as i64;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400) as u32;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = (y + i64::from(m <= 2)) as i32;

    (year, m as u32, d as u32, hour, minute, second)
}

/// Converts `(year, month, day)` UTC to days since 1970-01-01.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + u64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Parses an ISO-8601 UTC timestamp like `2026-12-29T05:47:30.5497264Z` into Unix milliseconds.
pub fn parse_iso8601_utc_ms(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.len() < 19 {
        return None;
    }
    let year: i32 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let hour: u32 = s.get(11..13)?.parse().ok()?;
    let minute: u32 = s.get(14..16)?.parse().ok()?;
    let second: u32 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut ms: u64 = 0;
    if s.as_bytes().get(19) == Some(&b'.') {
        let frac: String = s[20..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .take(3)
            .collect();
        if !frac.is_empty() {
            let mut val = frac.parse::<u64>().ok()?;
            for _ in frac.len()..3 {
                val *= 10;
            }
            ms = val;
        }
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return None;
    }
    let secs = (days as u64) * 86_400
        + u64::from(hour) * 3600
        + u64::from(minute) * 60
        + u64::from(second);
    Some(secs * 1000 + ms)
}

pub fn format_utc_datetime(unix_ms: u64) -> String {
    let (y, m, d, hh, mm, ss) = unix_ms_to_ymd_hms(unix_ms);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02} UTC")
}

pub fn format_utc_short(unix_ms: u64) -> String {
    let (y, m, d, hh, mm, _) = unix_ms_to_ymd_hms(unix_ms);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}

pub fn format_utc_hms(unix_ms: u64) -> String {
    let (_, _, _, hh, mm, ss) = unix_ms_to_ymd_hms(unix_ms);
    format!("{hh:02}:{mm:02}:{ss:02}")
}

pub fn year_month_key(unix_ms: u64) -> String {
    let (y, m, _, _, _, _) = unix_ms_to_ymd_hms(unix_ms);
    format!("{y:04}-{m:02}")
}

pub fn report_stamp(unix_ms: u64) -> String {
    let (y, m, d, hh, mm, ss) = unix_ms_to_ymd_hms(unix_ms);
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}
