//! Read-only data collectors: Hall CSV parser, 5-minute black-box JSONL archive loader,
//! Windows System Event Log reader (`wevtutil`), and read-only CPU frequency meter.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::model::{
    parse_iso8601_utc_ms, year_month_key, Anonymizer, BlackBoxArchive, BlackBoxSample, HallCsvRow,
    HallKeyEvent, HallSession, WinEvent, WinEventKind,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Read-only CPU clock meter using Windows PDH (`% Processor Performance`) and
/// `CallNtPowerInformation(ProcessorInformation)` (zero hardware writes).
pub struct CpuMeter {
    #[cfg(windows)]
    query: isize,
    #[cfg(windows)]
    counter: isize,
    base_mhz: u32,
}

#[cfg(windows)]
impl Drop for CpuMeter {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                windows::Win32::System::Performance::PdhCloseQuery(self.query);
            }
        }
    }
}

impl CpuMeter {
    pub fn new() -> Option<Self> {
        #[cfg(windows)]
        {
            use windows::Win32::System::Performance::*;
            let base_mhz = query_nt_frequency(true).unwrap_or(0);
            unsafe {
                let mut query = 0;
                if PdhOpenQueryW(windows::core::PCWSTR::null(), 0, &mut query) != 0 {
                    return (base_mhz > 0).then_some(Self {
                        query: 0,
                        counter: 0,
                        base_mhz,
                    });
                }
                let mut counter = 0;
                if PdhAddEnglishCounterW(
                    query,
                    windows::core::w!(r"\Processor Information(_Total)\% Processor Performance"),
                    0,
                    &mut counter,
                ) != 0
                    || PdhCollectQueryData(query) != 0
                {
                    PdhCloseQuery(query);
                    return (base_mhz > 0).then_some(Self {
                        query: 0,
                        counter: 0,
                        base_mhz,
                    });
                }
                Some(Self {
                    query,
                    counter,
                    base_mhz,
                })
            }
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    /// Returns `(current_mhz, base_mhz)`.
    pub fn read(&self) -> (Option<u32>, Option<u32>) {
        let base = (self.base_mhz > 0).then_some(self.base_mhz);
        #[cfg(windows)]
        {
            use windows::Win32::System::Performance::*;
            if self.query != 0 && self.base_mhz > 0 {
                unsafe {
                    let mut val = PDH_FMT_COUNTERVALUE::default();
                    // PDH_FMT_NOCAP100 (0x8000) preserves turbo ratios above 100%.
                    if PdhCollectQueryData(self.query) == 0
                        && PdhGetFormattedCounterValue(
                            self.counter,
                            PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000),
                            None,
                            &mut val,
                        ) == 0
                        && val.CStatus <= 1
                    {
                        let ratio = val.Anonymous.doubleValue;
                        if ratio.is_finite() && ratio > 0.0 && ratio < 500.0 {
                            let mhz = (self.base_mhz as f64 * ratio / 100.0).round() as u32;
                            return (Some(mhz), base);
                        }
                    }
                }
            }
            (query_nt_frequency(false), base)
        }
        #[cfg(not(windows))]
        {
            (None, base)
        }
    }
}

#[cfg(windows)]
fn query_nt_frequency(base: bool) -> Option<u32> {
    use windows::Win32::System::Power::{
        CallNtPowerInformation, ProcessorInformation, PROCESSOR_POWER_INFORMATION,
    };
    let mut values = [PROCESSOR_POWER_INFORMATION::default(); 64];
    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            None,
            0,
            Some(values.as_mut_ptr().cast()),
            std::mem::size_of_val(&values) as u32,
        )
    };
    if status.is_err() {
        return None;
    }
    values
        .iter()
        .map(|v| if base { v.MaxMhz } else { v.CurrentMhz })
        .filter(|&v| v > 0)
        .max()
}

/// Loads all historical `hall-*.csv` files from the Hall directory (strictly read-only).
pub fn load_hall_sessions(hall_dir: &Path) -> Vec<HallSession> {
    let Ok(entries) = fs::read_dir(hall_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("hall-") && n.ends_with(".csv"))
        })
        .collect();
    paths.sort();

    let mut sessions = Vec::new();
    for path in paths {
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        // Guard against pathological giant files (> 16 MB).
        if meta.len() > 16 * 1024 * 1024 {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("hall-session");
        if let Some(session) = parse_hall_csv(stem, &text) {
            sessions.push(session);
        }
    }
    sessions.sort_by_key(|s| s.start_ms);
    sessions
}

/// Pure parser for a single `hall-<stamp>-<Mode>.csv` file.
/// Tolerates truncated trailing lines caused by sudden power loss.
pub fn parse_hall_csv(stem: &str, text: &str) -> Option<HallSession> {
    let mut rows = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || (idx == 0 && line.starts_with("unix_ms,")) {
            continue;
        }
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() < 10 {
            continue;
        }
        let Ok(unix_ms) = parts[0].trim().parse::<u64>() else {
            continue;
        };
        let elapsed_ms = parts[1].trim().parse::<u64>().unwrap_or(0);
        let event = parts[2].trim().to_string();
        let lid_open = match parts[3].trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        };
        let display = parts[4].trim().parse::<u32>().ok();
        let power = parts[5].trim().parse::<u32>().ok();
        let threads = parts[6].trim().parse::<u32>().unwrap_or(0);
        let reported_mhz = parts[7].trim().parse::<u32>().ok();
        let cpu_c = parts[8].trim().parse::<u32>().ok();
        let gpu_c = parts[9].trim().parse::<u32>().ok();
        rows.push(HallCsvRow {
            unix_ms,
            elapsed_ms,
            event,
            lid_open,
            display,
            power,
            threads,
            reported_mhz,
            cpu_c,
            gpu_c,
        });
    }

    if rows.is_empty() {
        return None;
    }

    let mode = extract_mode_from_stem(stem);
    let start_ms = rows.first().map(|r| r.unix_ms).unwrap_or(0);
    let end_ms = rows.last().map(|r| r.unix_ms).unwrap_or(start_ms);
    let duration_secs = rows
        .last()
        .map(|r| r.elapsed_ms / 1000)
        .unwrap_or_else(|| end_ms.saturating_sub(start_ms) / 1000);

    let mut sample_count = 0usize;
    let mut lid_closures = 0u32;
    let mut lid_changes = 0u32;
    let mut display_blackouts = 0u32;
    let mut suspends = 0u32;
    let mut resumes = 0u32;
    let mut paired_hall = 0u32;
    let mut user_markers = 0u32;
    let mut temp_limit_hits = 0u32;

    let mut last_close_ms: Option<u64> = None;
    let mut last_effect_ms: Option<u64> = None;
    let mut prev_display: Option<u32> = None;

    let mut mhz_sum: u64 = 0;
    let mut mhz_cnt: u64 = 0;
    let mut mhz_min: Option<u32> = None;
    let mut mhz_max: Option<u32> = None;

    let mut cpu_sum: u64 = 0;
    let mut cpu_cnt: u64 = 0;
    let mut cpu_peak: Option<u32> = None;

    let mut gpu_sum: u64 = 0;
    let mut gpu_cnt: u64 = 0;
    let mut gpu_peak: Option<u32> = None;

    let mut key_events = Vec::new();

    for r in &rows {
        if let Some(m) = r.reported_mhz {
            mhz_sum += u64::from(m);
            mhz_cnt += 1;
            mhz_min = Some(mhz_min.map_or(m, |cur| cur.min(m)));
            mhz_max = Some(mhz_max.map_or(m, |cur| cur.max(m)));
        }
        if let Some(c) = r.cpu_c {
            cpu_sum += u64::from(c);
            cpu_cnt += 1;
            cpu_peak = Some(cpu_peak.map_or(c, |cur| cur.max(c)));
        }
        if let Some(g) = r.gpu_c {
            gpu_sum += u64::from(g);
            gpu_cnt += 1;
            gpu_peak = Some(gpu_peak.map_or(g, |cur| cur.max(g)));
        }

        match r.event.as_str() {
            "sample" => {
                sample_count += 1;
            }
            "lid_closed" => {
                lid_closures += 1;
                lid_changes += 1;
                if last_effect_ms
                    .take()
                    .is_some_and(|t| r.unix_ms.saturating_sub(t) <= 5_000)
                {
                    paired_hall += 1;
                } else {
                    last_close_ms = Some(r.unix_ms);
                }
                key_events.push(HallKeyEvent {
                    unix_ms: r.unix_ms,
                    event: r.event.clone(),
                    cpu_c: r.cpu_c,
                    gpu_c: r.gpu_c,
                    mhz: r.reported_mhz,
                });
            }
            "lid_open" => {
                lid_changes += 1;
                key_events.push(HallKeyEvent {
                    unix_ms: r.unix_ms,
                    event: r.event.clone(),
                    cpu_c: r.cpu_c,
                    gpu_c: r.gpu_c,
                    mhz: r.reported_mhz,
                });
            }
            "display" => {
                let became_off = r.display == Some(0) && prev_display.is_some_and(|d| d != 0);
                if became_off || (r.display == Some(0) && prev_display.is_none()) {
                    display_blackouts += 1;
                    if last_close_ms
                        .take()
                        .is_some_and(|t| r.unix_ms.saturating_sub(t) <= 5_000)
                    {
                        paired_hall += 1;
                    } else {
                        last_effect_ms = Some(r.unix_ms);
                    }
                    key_events.push(HallKeyEvent {
                        unix_ms: r.unix_ms,
                        event: "display_off".into(),
                        cpu_c: r.cpu_c,
                        gpu_c: r.gpu_c,
                        mhz: r.reported_mhz,
                    });
                }
            }
            "suspend" => {
                suspends += 1;
                if last_close_ms
                    .take()
                    .is_some_and(|t| r.unix_ms.saturating_sub(t) <= 5_000)
                {
                    paired_hall += 1;
                } else {
                    last_effect_ms = Some(r.unix_ms);
                }
                key_events.push(HallKeyEvent {
                    unix_ms: r.unix_ms,
                    event: r.event.clone(),
                    cpu_c: r.cpu_c,
                    gpu_c: r.gpu_c,
                    mhz: r.reported_mhz,
                });
            }
            "resume" => {
                resumes += 1;
                key_events.push(HallKeyEvent {
                    unix_ms: r.unix_ms,
                    event: r.event.clone(),
                    cpu_c: r.cpu_c,
                    gpu_c: r.gpu_c,
                    mhz: r.reported_mhz,
                });
            }
            "user_blackout" => {
                user_markers += 1;
                key_events.push(HallKeyEvent {
                    unix_ms: r.unix_ms,
                    event: r.event.clone(),
                    cpu_c: r.cpu_c,
                    gpu_c: r.gpu_c,
                    mhz: r.reported_mhz,
                });
            }
            "temperature_limit" => {
                temp_limit_hits += 1;
                key_events.push(HallKeyEvent {
                    unix_ms: r.unix_ms,
                    event: r.event.clone(),
                    cpu_c: r.cpu_c,
                    gpu_c: r.gpu_c,
                    mhz: r.reported_mhz,
                });
            }
            _ => {}
        }
        if r.display.is_some() {
            prev_display = r.display;
        }
    }

    Some(HallSession {
        id: stem.to_string(),
        mode,
        start_ms,
        end_ms,
        duration_secs,
        year_month: year_month_key(start_ms),
        sample_count,
        lid_closures,
        lid_changes,
        display_blackouts,
        suspends,
        resumes,
        paired_hall,
        user_markers,
        temp_limit_hits,
        cpu_mhz_min: mhz_min,
        cpu_mhz_avg: (mhz_cnt > 0).then(|| (mhz_sum / mhz_cnt) as u32),
        cpu_mhz_max: mhz_max,
        cpu_c_avg: (cpu_cnt > 0).then(|| cpu_sum as f32 / cpu_cnt as f32),
        cpu_c_peak: cpu_peak,
        gpu_c_avg: (gpu_cnt > 0).then(|| gpu_sum as f32 / gpu_cnt as f32),
        gpu_c_peak: gpu_peak,
        key_events,
        rows,
    })
}

fn extract_mode_from_stem(stem: &str) -> String {
    let lower = stem.to_ascii_lowercase();
    if lower.ends_with("-observe") {
        "Observe".into()
    } else if lower.ends_with("-cycle") {
        "Cycle".into()
    } else if lower.ends_with("-cpu") {
        "Cpu".into()
    } else {
        stem.rsplit('-').next().unwrap_or("Hall").to_string()
    }
}

/// Parses newline-delimited JSON black-box samples, skipping any partial/corrupt lines.
pub fn parse_blackbox_jsonl(text: &str) -> Vec<BlackBoxSample> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Ok(sample) = serde_json::from_str::<BlackBoxSample>(trimmed) {
            if sample.unix_ms > 0 {
                out.push(sample);
            }
        }
    }
    out
}

/// Loads all saved pre-shutdown / pre-interruption black-box archives from `<analysis_dir>/archives`.
pub fn load_blackbox_archives(archives_dir: &Path) -> Vec<BlackBoxArchive> {
    let Ok(entries) = fs::read_dir(archives_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
        })
        .collect();
    paths.sort();

    let mut archives = Vec::new();
    for path in paths {
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > 4 * 1024 * 1024 {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let samples = parse_blackbox_jsonl(&text);
        if samples.is_empty() {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("blackbox")
            .to_string();
        let trigger = extract_archive_trigger(&stem, &samples);
        archives.push(summarize_archive(stem, trigger, samples));
    }
    archives.sort_by_key(|a| a.end_ms);
    archives
}

pub fn summarize_archive(
    id: String,
    trigger: String,
    samples: Vec<BlackBoxSample>,
) -> BlackBoxArchive {
    let start_ms = samples.first().map(|s| s.unix_ms).unwrap_or(0);
    let end_ms = samples.last().map(|s| s.unix_ms).unwrap_or(start_ms);
    let peak_cpu_c = samples.iter().filter_map(|s| s.cpu_c).max();
    let peak_gpu_c = samples.iter().filter_map(|s| s.gpu_c).max();
    let min_cpu_mhz = samples.iter().filter_map(|s| s.cpu_mhz).min();
    let last = samples.last();
    BlackBoxArchive {
        id,
        trigger,
        start_ms,
        end_ms,
        sample_count: samples.len(),
        peak_cpu_c,
        peak_gpu_c,
        min_cpu_mhz,
        last_cpu_c: last.and_then(|s| s.cpu_c),
        last_gpu_c: last.and_then(|s| s.gpu_c),
        last_fan0_rpm: last.and_then(|s| s.fan0_rpm),
        last_fan1_rpm: last.and_then(|s| s.fan1_rpm),
        correlated_power_cut: false,
        samples,
    }
}

fn extract_archive_trigger(stem: &str, samples: &[BlackBoxSample]) -> String {
    // Filename format: blackbox-<unix_ms>-<trigger>
    let parts: Vec<&str> = stem.splitn(3, '-').collect();
    if parts.len() == 3 && !parts[2].is_empty() {
        return parts[2].to_string();
    }
    samples
        .iter()
        .rev()
        .find_map(|s| s.event.clone())
        .unwrap_or_else(|| "archive".into())
}

/// Read-only Windows Event Log query via `wevtutil.exe` (no elevation required for System log).
/// Returns `(events, query_succeeded)`.
pub fn query_windows_events(anonymizer: &Anonymizer) -> (Vec<WinEvent>, bool) {
    #[cfg(not(windows))]
    {
        let _ = anonymizer;
        (Vec::new(), false)
    }

    #[cfg(windows)]
    {
        let xpath = "*[System[\
            (Provider[@Name='Display'] and EventID=4101) or \
            (Provider[@Name='Microsoft-Windows-Kernel-Power'] and (EventID=41 or EventID=42 or EventID=107 or EventID=109 or EventID=506 or EventID=507)) or \
            (Provider[@Name='Microsoft-Windows-Power-Troubleshooter'] and EventID=1) or \
            (Provider[@Name='EventLog'] and EventID=6008) or \
            (Provider[@Name='User32'] and EventID=1074) or \
            (Provider[@Name='Microsoft-Windows-Kernel-Processor-Power'] and EventID=37)\
        ]]";

        let mut cmd = Command::new("wevtutil.exe");
        cmd.args([
            "qe",
            "System",
            &format!("/q:{xpath}"),
            "/c:240",
            "/rd:true",
            "/f:xml",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);

        let Ok(mut child) = cmd.spawn() else {
            return (Vec::new(), false);
        };

        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return (Vec::new(), false);
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(_) => return (Vec::new(), false),
            }
        }

        let Ok(output) = child.wait_with_output() else {
            return (Vec::new(), false);
        };
        if !output.status.success() {
            return (Vec::new(), false);
        }
        let xml = String::from_utf8_lossy(&output.stdout);
        let events = parse_wevtutil_xml(&xml, anonymizer);
        (events, true)
    }
}

/// Pure XML parser for `wevtutil qe System /f:xml` output.
/// Strictly extracts only safe, anonymized telemetry fields (never `<Computer>`, SIDs, or raw paths).
pub fn parse_wevtutil_xml(xml: &str, anonymizer: &Anonymizer) -> Vec<WinEvent> {
    let mut events = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel_start) = xml[cursor..].find("<Event") {
        let start = cursor + rel_start;
        let Some(rel_end) = xml[start..].find("</Event>") else {
            break;
        };
        let end = start + rel_end + "</Event>".len();
        let block = &xml[start..end];
        cursor = end;

        if let Some(ev) = parse_single_event_block(block, anonymizer) {
            events.push(ev);
        }
    }
    events.sort_by_key(|e| e.unix_ms);
    events
}

fn parse_single_event_block(block: &str, anonymizer: &Anonymizer) -> Option<WinEvent> {
    let provider = extract_attr(block, "<Provider", "Name")?;
    let event_id_str = extract_tag_text(block, "EventID")?;
    let event_id: u32 = event_id_str.trim().parse().ok()?;
    let system_time = extract_attr(block, "<TimeCreated", "SystemTime")?;
    let unix_ms = parse_iso8601_utc_ms(&system_time)?;

    let kind = classify_win_event(&provider, event_id)?;
    let raw_detail = extract_safe_event_detail(block, kind);
    let detail = anonymizer.sanitize(&raw_detail);

    Some(WinEvent {
        unix_ms,
        provider,
        event_id,
        kind,
        detail,
    })
}

fn classify_win_event(provider: &str, event_id: u32) -> Option<WinEventKind> {
    match (provider, event_id) {
        ("Display", 4101) => Some(WinEventKind::DisplayTdr4101),
        ("Microsoft-Windows-Kernel-Power", 42) => Some(WinEventKind::SleepEnter),
        ("Microsoft-Windows-Kernel-Power", 107) => Some(WinEventKind::SleepResume),
        ("Microsoft-Windows-Kernel-Power", 506) => Some(WinEventKind::ModernStandbyEnter),
        ("Microsoft-Windows-Kernel-Power", 507) => Some(WinEventKind::ModernStandbyExit),
        ("Microsoft-Windows-Kernel-Power", 41) => Some(WinEventKind::UnexpectedPowerLoss41),
        ("Microsoft-Windows-Kernel-Power", 109) => Some(WinEventKind::PlannedShutdown1074),
        ("Microsoft-Windows-Power-Troubleshooter", 1) => Some(WinEventKind::WakeTroubleshooter),
        ("EventLog", 6008) => Some(WinEventKind::UnexpectedShutdown6008),
        ("User32", 1074) => Some(WinEventKind::PlannedShutdown1074),
        ("Microsoft-Windows-Kernel-Processor-Power", 37) => {
            Some(WinEventKind::CpuFirmwareThrottle37)
        }
        _ => None,
    }
}

fn extract_safe_event_detail(block: &str, kind: WinEventKind) -> String {
    match kind {
        WinEventKind::DisplayTdr4101 => {
            // EventData first <Data> holds the GPU driver name (e.g., nvlddmkm, amdkmdag, igfx).
            if let Some(driver) = extract_first_data_value(block) {
                let clean: String = driver
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == '.')
                    .take(32)
                    .collect();
                if !clean.is_empty() {
                    return format!("driver={clean}");
                }
            }
            "TDR recovery".into()
        }
        WinEventKind::SleepEnter => {
            if let Some(reason) = extract_named_data(block, "Reason") {
                return format!("reason={reason}");
            }
            "sleep".into()
        }
        WinEventKind::WakeTroubleshooter => {
            let src = extract_named_data(block, "WakeSourceType").unwrap_or_default();
            let txt = extract_named_data(block, "WakeSourceText").unwrap_or_default();
            let clean_txt: String = txt
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
                .take(40)
                .collect();
            if !clean_txt.is_empty() {
                format!("wake={clean_txt}")
            } else if !src.is_empty() {
                format!("wake_type={src}")
            } else {
                "wake".into()
            }
        }
        WinEventKind::UnexpectedPowerLoss41 => {
            let code = extract_named_data(block, "BugcheckCode").unwrap_or_else(|| "0".into());
            format!("bugcheck={code}")
        }
        WinEventKind::ModernStandbyEnter | WinEventKind::ModernStandbyExit => {
            if let Some(r) = extract_named_data(block, "Reason") {
                return format!("reason={r}");
            }
            "modern_standby".into()
        }
        WinEventKind::CpuFirmwareThrottle37 => {
            if let Some(pct) = extract_named_data(block, "Percent") {
                return format!("limit={pct}%");
            }
            "firmware_limit".into()
        }
        WinEventKind::SleepResume => "resume".into(),
        WinEventKind::UnexpectedShutdown6008 => "unclean_shutdown".into(),
        WinEventKind::PlannedShutdown1074 => "planned_shutdown".into(),
    }
}

fn extract_attr(block: &str, tag_prefix: &str, attr_name: &str) -> Option<String> {
    let tag_start = block.find(tag_prefix)?;
    let tag_end = block[tag_start..].find('>')? + tag_start;
    let tag = &block[tag_start..tag_end];
    for quote in ['\'', '"'] {
        let pattern = format!("{attr_name}={quote}");
        if let Some(pos) = tag.find(&pattern) {
            let val_start = pos + pattern.len();
            if let Some(rel_end) = tag[val_start..].find(quote) {
                return Some(tag[val_start..val_start + rel_end].to_string());
            }
        }
    }
    None
}

fn extract_tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start_tag = block.find(&open)?;
    let gt = block[start_tag..].find('>')? + start_tag + 1;
    let end = block[gt..].find(&close)? + gt;
    Some(block[gt..end].to_string())
}

fn extract_named_data(block: &str, name: &str) -> Option<String> {
    for quote in ['\'', '"'] {
        let needle = format!("<Data Name={quote}{name}{quote}>");
        if let Some(pos) = block.find(&needle) {
            let val_start = pos + needle.len();
            if let Some(rel_end) = block[val_start..].find("</Data>") {
                return Some(block[val_start..val_start + rel_end].trim().to_string());
            }
        }
    }
    None
}

fn extract_first_data_value(block: &str) -> Option<String> {
    let ed_start = block.find("<EventData")?;
    let rest = &block[ed_start..];
    let d_start = rest.find("<Data")?;
    let gt = rest[d_start..].find('>')? + d_start + 1;
    let end = rest[gt..].find("</Data>")? + gt;
    Some(rest[gt..end].trim().to_string())
}
