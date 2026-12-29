//! Hall Diagnostic Center, 5-minute persistent black-box recorder,
//! historical Hall CSV & monthly comparator, Windows Display 4101 / power event correlator,
//! and anonymized local HTML + automatic PDF technical service report generator.

mod charts;
mod collect;
mod engine;
mod i18n;
mod model;
mod report;

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use vcontrol_core::control::FanSetting;

use crate::state::AppState;
use crate::win_util::PowerSource;

use collect::CpuMeter;
use model::{
    interpolate_curve_rpm, report_stamp, Anonymizer, BlackBoxSample, FanModeKind, LiveSnapshot,
    BLACKBOX_MAX_SAMPLES, BLACKBOX_WINDOW_MS,
};

const LIVE_FILE_NAME: &str = "blackbox-live.jsonl";
const CLEAN_EXIT_MARKER: &str = "# clean_exit";
const FLUSH_INTERVAL_MS: u64 = 10_000;

/// Persistent 5-minute black-box recorder and background technical report launcher.
///
/// UI integration:
/// - Call `tick(&mut self, state)` every 2–3 seconds.
/// - Call `event(&mut self, name)` on power transitions, lid/display notifications, or user marks.
/// - Call `report(&self, state)` from the Report button to build and open anonymized HTML + PDF reports in the background.
#[derive(Default)]
pub struct Recorder {
    initialized: bool,
    meter: Option<CpuMeter>,
    ring: VecDeque<BlackBoxSample>,
    last_sample: Option<BlackBoxSample>,
    last_flush_ms: u64,
    generating: Arc<AtomicBool>,
    #[cfg(test)]
    override_dir: Option<PathBuf>,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if !self.ring.is_empty() {
            let _ = self.persist_live(true);
        }
    }
}

impl Recorder {
    /// Records one live telemetry sample (intended to be called every 2–3 seconds from the UI).
    pub fn tick(&mut self, state: &AppState) {
        self.ensure_initialized();
        let now = now_unix_ms();
        let sample = self.build_sample(state, now, None);
        let urgent = sample.thermal_override
            || sample.cpu_c.is_some_and(|c| c >= 90)
            || sample.gpu_c.is_some_and(|g| g >= 84)
            || (sample.fan0_rpm == Some(0) && sample.cpu_c.is_some_and(|c| c >= 65))
            || (sample.fan1_rpm == Some(0) && sample.gpu_c.is_some_and(|g| g >= 60));

        self.push_sample(sample);
        if urgent || now.saturating_sub(self.last_flush_ms) >= FLUSH_INTERVAL_MS {
            let _ = self.persist_live(false);
            self.last_flush_ms = now;
        }
    }

    /// Records a power, lid, display, shutdown, or user marker event immediately.
    /// Automatically archives the rolling 5-minute black-box before shutdown/interruption events.
    pub fn event(&mut self, name: &str) {
        self.ensure_initialized();
        let now = now_unix_ms();
        let clean = sanitize_event_name(name);
        let mut sample = self.last_sample.clone().unwrap_or_default();
        sample.unix_ms = now;
        sample.event = Some(clean.clone());
        self.push_sample(sample);

        let _ = self.persist_live(false);
        self.last_flush_ms = now;

        if is_archive_trigger(&clean) {
            let _ = self.write_archive(&clean, now);
        }
    }

    /// Generates an anonymized HTML report + automatic local PDF technical service report
    /// on a background thread and opens the report when ready.
    pub fn report(&self, state: &AppState) {
        if self
            .generating
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let now = now_unix_ms();
        let mut live_blackbox: Vec<BlackBoxSample> = self.ring.iter().cloned().collect();
        if live_blackbox.is_empty() {
            // Seed at least the current instant if Report is clicked before the first tick.
            live_blackbox.push(build_instant_sample(state, now, None));
        }

        let (board_id, bios_version, model, active_mode) = match &state.status {
            Some(st) => (
                st.board_id.clone(),
                st.bios_version.clone(),
                st.model.clone(),
                st.mode,
            ),
            None => (String::new(), String::new(), String::new(), None),
        };

        let snapshot = LiveSnapshot {
            generated_unix_ms: now,
            lang: state.lang(),
            demo_mode: state.demo_mode,
            board_id,
            bios_version,
            model,
            power_source: state.power_source,
            active_mode,
            curves: state.curves.clone(),
            manual_rpm: state.manual_rpm,
            live_blackbox,
        };

        let hall_dir = self.hall_dir();
        let analysis_dir = self.analysis_dir();
        let flag = Arc::clone(&self.generating);

        let spawned = std::thread::Builder::new()
            .name("hall-analysis-report".into())
            .spawn(move || {
                struct ResetGuard(Arc<AtomicBool>);
                impl Drop for ResetGuard {
                    fn drop(&mut self) {
                        self.0.store(false, Ordering::SeqCst);
                    }
                }
                let _guard = ResetGuard(flag);
                generate_and_open_report(snapshot, hall_dir, analysis_dir);
            });

        if spawned.is_err() {
            self.generating.store(false, Ordering::SeqCst);
        }
    }

    fn ensure_initialized(&mut self) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.meter = CpuMeter::new();
        self.recover_unclean_blackbox();
    }

    fn hall_dir(&self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(dir) = &self.override_dir {
            return Some(dir.clone());
        }
        crate::hall::folder()
    }

    fn analysis_dir(&self) -> Option<PathBuf> {
        self.hall_dir().map(|d| d.join("Analysis"))
    }

    fn build_sample(&self, state: &AppState, now_ms: u64, event: Option<String>) -> BlackBoxSample {
        let mut s = build_instant_sample(state, now_ms, event);
        if let Some(meter) = &self.meter {
            let (cur, base) = meter.read();
            s.cpu_mhz = cur;
            s.cpu_base_mhz = base;
        }
        s
    }

    fn push_sample(&mut self, sample: BlackBoxSample) {
        let cutoff = sample.unix_ms.saturating_sub(BLACKBOX_WINDOW_MS);
        while let Some(front) = self.ring.front() {
            if front.unix_ms < cutoff || self.ring.len() >= BLACKBOX_MAX_SAMPLES {
                self.ring.pop_front();
            } else {
                break;
            }
        }
        self.last_sample = Some(sample.clone());
        self.ring.push_back(sample);
    }

    /// Checks whether a previous `blackbox-live.jsonl` ended without a clean-exit marker
    /// (indicating power loss, BSOD, or hard freeze) and archives it before overwriting.
    fn recover_unclean_blackbox(&self) {
        let Some(dir) = self.analysis_dir() else {
            return;
        };
        let live_path = dir.join(LIVE_FILE_NAME);
        let Ok(text) = fs::read_to_string(&live_path) else {
            return;
        };
        let ended_cleanly = text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| l.trim() == CLEAN_EXIT_MARKER);
        if ended_cleanly {
            return;
        }
        let samples = collect::parse_blackbox_jsonl(&text);
        if samples.is_empty() {
            return;
        }
        let stamp_ms = samples
            .last()
            .map(|s| s.unix_ms)
            .unwrap_or_else(now_unix_ms);
        let archives_dir = dir.join("archives");
        if fs::create_dir_all(&archives_dir).is_err() {
            return;
        }
        let archive_path = archives_dir.join(format!("blackbox-{stamp_ms}-pre_interruption.jsonl"));
        if let Ok(mut file) = File::create_new(&archive_path) {
            for sample in &samples {
                if let Ok(line) = serde_json::to_string(sample) {
                    let _ = writeln!(file, "{line}");
                }
            }
            let _ = file.sync_data();
        }
    }

    fn persist_live(&self, clean_exit: bool) -> std::io::Result<()> {
        let Some(dir) = self.analysis_dir() else {
            return Ok(());
        };
        fs::create_dir_all(&dir)?;
        let path = dir.join(LIVE_FILE_NAME);
        let mut buf = String::with_capacity(self.ring.len() * 160 + 32);
        for sample in &self.ring {
            if let Ok(line) = serde_json::to_string(sample) {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        if clean_exit {
            buf.push_str(CLEAN_EXIT_MARKER);
            buf.push('\n');
        }
        fs::write(path, buf)
    }

    fn write_archive(&self, trigger: &str, now_ms: u64) -> std::io::Result<PathBuf> {
        let Some(dir) = self.analysis_dir() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "analysis dir unavailable",
            ));
        };
        let archives_dir = dir.join("archives");
        fs::create_dir_all(&archives_dir)?;
        let mut attempt = 0u32;
        loop {
            let suffix = if attempt == 0 {
                String::new()
            } else {
                format!("-{attempt}")
            };
            let path = archives_dir.join(format!("blackbox-{now_ms}-{trigger}{suffix}.jsonl"));
            match File::create_new(&path) {
                Ok(mut file) => {
                    for sample in &self.ring {
                        if let Ok(line) = serde_json::to_string(sample) {
                            writeln!(file, "{line}")?;
                        }
                    }
                    let _ = file.sync_data();
                    return Ok(path);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 32 => {
                    attempt += 1;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

fn build_instant_sample(state: &AppState, now_ms: u64, event: Option<String>) -> BlackBoxSample {
    let cpu_c = state
        .status
        .as_ref()
        .and_then(|st| st.cpu_temp_c)
        .or(state.hall.temps[0]);
    let gpu_c = state
        .status
        .as_ref()
        .and_then(|st| st.gpu_temp_c)
        .or(state.hall.temps[1]);
    let gpu_w = state.status.as_ref().and_then(|st| st.gpu_power_w);
    let gpu_mhz = state.status.as_ref().and_then(|st| st.gpu_mhz);

    let (fan0_rpm, fan1_rpm) = match &state.status {
        Some(st) => {
            let hw0 = state.visual_to_hw_fan(0);
            let hw1 = state.visual_to_hw_fan(1);
            (st.fan_rpm.get(hw0).copied(), st.fan_rpm.get(hw1).copied())
        }
        None => (None, None),
    };

    let (fan_mode, expected_fan0_rpm, expected_fan1_rpm) = match &state.status {
        Some(st) => {
            let kind = FanModeKind::from_setting(&st.fans);
            let (e0, e1) = match &st.fans {
                FanSetting::Manual { rpm } => {
                    let hw0 = state.visual_to_hw_fan(0);
                    let hw1 = state.visual_to_hw_fan(1);
                    (Some(rpm[hw0]), Some(rpm[hw1]))
                }
                FanSetting::Curve { points } => {
                    let hw0 = state.visual_to_hw_fan(0);
                    let hw1 = state.visual_to_hw_fan(1);
                    let t0 = cpu_c.or(gpu_c);
                    let t1 = gpu_c.or(cpu_c);
                    (
                        t0.and_then(|t| interpolate_curve_rpm(&points[hw0], t)),
                        t1.and_then(|t| interpolate_curve_rpm(&points[hw1], t)),
                    )
                }
                FanSetting::Max => (Some(5600), Some(5600)),
                FanSetting::Auto => (None, None),
            };
            (kind, e0, e1)
        }
        None => (FanModeKind::Unknown, None, None),
    };

    let power_ac = match state.power_source {
        PowerSource::Ac => Some(true),
        PowerSource::Battery(_) => Some(false),
        PowerSource::Unknown => None,
    };

    BlackBoxSample {
        unix_ms: now_ms,
        cpu_c,
        gpu_c,
        gpu_w,
        gpu_mhz,
        fan0_rpm,
        fan1_rpm,
        expected_fan0_rpm,
        expected_fan1_rpm,
        cpu_mhz: None,
        cpu_base_mhz: None,
        lid_open: state.hall.open,
        power_ac,
        thermal_override: state.thermal_override_active(),
        thermal_mode: state.status.as_ref().and_then(|st| st.mode),
        fan_mode,
        hall_mode: state.hall.active.map(|m| format!("{m:?}")),
        event,
    }
}

fn generate_and_open_report(
    snapshot: LiveSnapshot,
    hall_dir: Option<PathBuf>,
    analysis_dir: Option<PathBuf>,
) {
    let anonymizer = Anonymizer::from_env();
    let sessions = hall_dir
        .as_deref()
        .map(collect::load_hall_sessions)
        .unwrap_or_default();
    let archives = analysis_dir
        .as_deref()
        .map(|d| collect::load_blackbox_archives(&d.join("archives")))
        .unwrap_or_default();
    let (win_events, win_log_ok) = collect::query_windows_events(&anonymizer);

    let stamp = report_stamp(snapshot.generated_unix_ms);
    let html_filename = format!("vcontrol-report-{stamp}.html");
    let pdf_filename = format!("vcontrol-report-{stamp}.pdf");

    let diagnostic = engine::analyze(
        &snapshot,
        &sessions,
        &archives,
        &win_events,
        win_log_ok,
        &anonymizer,
        html_filename.clone(),
        pdf_filename.clone(),
    );

    let Some(reports_dir) = analysis_dir.or(hall_dir).map(|d| d.join("Reports")) else {
        return;
    };
    if fs::create_dir_all(&reports_dir).is_err() {
        return;
    }

    let html_path = reports_dir.join(&html_filename);
    let pdf_path = reports_dir.join(&pdf_filename);

    let html = report::build_html(&diagnostic);
    if fs::write(&html_path, html.as_bytes()).is_err() {
        return;
    }

    // Generate the local automatic PDF technical service report (Edge/Chrome headless or built-in PDF 1.4).
    let _ = report::generate_pdf(&html_path, &pdf_path, &diagnostic);

    // Open the generated anonymized report locally.
    open_local_file(&html_path);
}

fn open_local_file(path: &Path) {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let verb = crate::win_util::to_wide_null("open");
        let target = crate::win_util::to_wide_null(&path.to_string_lossy());
        unsafe {
            let _ = ShellExecuteW(
                HWND::default(),
                PCWSTR(verb.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

fn sanitize_event_name(name: &str) -> String {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if clean.is_empty() {
        "event".into()
    } else {
        clean
    }
}

fn is_archive_trigger(clean_name: &str) -> bool {
    const TRIGGERS: &[&str] = &[
        "suspend",
        "sleep",
        "shutdown",
        "endsession",
        "queryendsession",
        "hibernate",
        "blackout",
        "lid_closed",
        "display_off",
        "power",
        "crash",
        "mark",
        "override",
        "cut",
    ];
    TRIGGERS.iter().any(|t| clean_name.contains(t))
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use crate::settings::UiSettings;
    use vcontrol_core::protocol::{Status, ThermalMode};

    fn make_temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vcontrol-analysis-test-{tag}-{}-{}",
            std::process::id(),
            now_unix_ms()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn make_sample(
        unix_ms: u64,
        cpu_c: u32,
        gpu_c: u32,
        cpu_mhz: u32,
        fan0: u32,
        fan1: u32,
    ) -> BlackBoxSample {
        BlackBoxSample {
            unix_ms,
            cpu_c: Some(cpu_c),
            gpu_c: Some(gpu_c),
            gpu_w: Some(45.0),
            gpu_mhz: Some(2100),
            fan0_rpm: Some(fan0),
            fan1_rpm: Some(fan1),
            expected_fan0_rpm: Some(3600),
            expected_fan1_rpm: Some(3600),
            cpu_mhz: Some(cpu_mhz),
            cpu_base_mhz: Some(3200),
            lid_open: Some(true),
            power_ac: Some(true),
            thermal_override: false,
            thermal_mode: Some(ThermalMode::Performance),
            fan_mode: FanModeKind::Curve,
            hall_mode: None,
            event: None,
        }
    }

    #[test]
    fn anonymizer_strips_sensitive_data() {
        let anon = Anonymizer::with_tokens(vec![
            "TestUser".into(),
            "DESKTOP-TEST01".into(),
            r"C:\Users\TestUser".into(),
        ]);
        let raw = r"Host DESKTOP-TEST01 user C:\Users\TestUser\Desktop\log.txt SID S-1-5-21-1234-5678 IP 192.168.1.42 by TestUser";
        let clean = anon.sanitize(raw);
        assert!(!clean.contains("TestUser"));
        assert!(!clean.contains("DESKTOP-TEST01"));
        assert!(!clean.contains("S-1-5-21"));
        assert!(!clean.contains("192.168.1.42"));
    }

    #[test]
    fn calendar_and_iso8601_roundtrip() {
        let ms = model::parse_iso8601_utc_ms("2026-12-29T05:47:30.5497264Z").unwrap();
        assert_eq!(model::year_month_key(ms), "2026-12");
        assert_eq!(model::format_utc_datetime(ms), "2026-12-29 05:47:30 UTC");
        let leap = model::parse_iso8601_utc_ms("2024-02-29T23:59:59.000Z").unwrap();
        assert_eq!(model::format_utc_datetime(leap), "2024-02-29 23:59:59 UTC");
    }

    #[test]
    fn hall_csv_parsing_and_session_comparison() {
        let csv1 = "\
unix_ms,elapsed_ms,event,lid_open,display,power,threads,reported_mhz,cpu_c,gpu_c
1760000000000,0,start_pdh,1,1,1,0,3400,62,48
1760000010000,10000,sample,1,1,1,2,3300,70,55
1760000020000,20000,sample,1,1,1,4,3200,74,58
1760000030000,30000,end,1,1,1,0,3200,72,56
";
        let csv2 = "\
unix_ms,elapsed_ms,event,lid_open,display,power,threads,reported_mhz,cpu_c,gpu_c
1763000000000,0,start_pdh,1,1,1,0,3100,78,60
1763000010000,10000,sample,1,1,1,4,1900,93,81
1763000012000,12000,lid_closed,0,1,1,4,1800,94,82
1763000014000,14000,display,0,0,1,0,1800,94,82
1763000015000,15000,suspend,0,0,1,0,,92,80
1763000016000,TRUNCATED_LINE_AFTER_CRASH
";
        let s1 = collect::parse_hall_csv("hall-1760000000000-Cycle", csv1).unwrap();
        let s2 = collect::parse_hall_csv("hall-1763000000000-Cycle", csv2).unwrap();
        assert_eq!(s1.paired_hall, 0);
        assert_eq!(s2.lid_closures, 1);
        assert_eq!(s2.display_blackouts, 1);
        assert_eq!(s2.suspends, 1);
        assert_eq!(s2.paired_hall, 1);

        let rows = engine::compare_sessions(&[s1, s2]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].severity, model::Severity::Ok);
        assert_eq!(rows[1].severity, model::Severity::Critical);
        assert!(rows[1].mhz_delta_pct.unwrap() < -25.0);
        assert!(rows[1].temp_delta_c.unwrap() >= 18);
    }

    #[test]
    fn wevtutil_xml_parsing_and_correlation() {
        let xml = r#"
<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Display'/><EventID>4101</EventID><TimeCreated SystemTime='2026-12-20T10:00:05.000Z'/><Computer>SECRET-PC</Computer><Security UserID='S-1-5-21-999'/></System><EventData><Data>nvlddmkm</Data></EventData></Event>
<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Microsoft-Windows-Kernel-Power'/><EventID>42</EventID><TimeCreated SystemTime='2026-12-20T10:05:02.000Z'/><Computer>SECRET-PC</Computer></System><EventData><Data Name='Reason'>7</Data></EventData></Event>
<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Microsoft-Windows-Kernel-Power'/><EventID>41</EventID><TimeCreated SystemTime='2026-12-20T10:15:30.000Z'/><Computer>SECRET-PC</Computer></System><EventData><Data Name='BugcheckCode'>0</Data></EventData></Event>
"#;
        let anon = Anonymizer::with_tokens(vec!["SECRET-PC".into()]);
        let events = collect::parse_wevtutil_xml(xml, &anon);
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].kind, model::WinEventKind::DisplayTdr4101);
        assert_eq!(events[0].detail, "driver=nvlddmkm");
        assert!(!events[0].detail.contains("SECRET-PC"));

        let t_4101 = events[0].unix_ms;
        let t_sleep = events[1].unix_ms;
        let t_cut = events[2].unix_ms;

        let live = vec![
            BlackBoxSample {
                unix_ms: t_4101 - 2_000,
                cpu_c: Some(82),
                gpu_c: Some(79),
                cpu_mhz: Some(2900),
                event: Some("user_blackout".into()),
                ..Default::default()
            },
            BlackBoxSample {
                unix_ms: t_sleep - 3_000,
                cpu_c: Some(89),
                gpu_c: Some(75),
                cpu_mhz: Some(2100),
                event: Some("lid_closed".into()),
                ..Default::default()
            },
        ];

        let mut archives = vec![collect::summarize_archive(
            "blackbox-cut".into(),
            "pre_interruption".into(),
            vec![make_sample(t_cut - 20_000, 94, 83, 1400, 3200, 3200)],
        )];

        let correlated = engine::correlate_events(&[], &live, &mut archives, &events);
        assert!(correlated
            .iter()
            .any(|i| i.category == model::IncidentCategory::GpuDriverTdr4101));
        assert!(correlated
            .iter()
            .any(|i| i.category == model::IncidentCategory::HallSensorSuspected));
        assert!(correlated
            .iter()
            .any(|i| i.category == model::IncidentCategory::UnexpectedPowerInterruption));
        assert!(archives[0].correlated_power_cut);
    }

    #[test]
    fn thermal_perf_and_fan_deviation_and_monthly_analysis() {
        let m1 = model::parse_iso8601_utc_ms("2026-11-15T12:00:00Z").unwrap();
        let m2 = model::parse_iso8601_utc_ms("2026-12-15T12:00:00Z").unwrap();

        let samples = vec![
            make_sample(m1, 68, 55, 3400, 3500, 3550),
            make_sample(m1 + 3_000, 72, 58, 3350, 3600, 3620),
            // Month 2: thermal throttle + severe clock drop + fan stall + L/R imbalance
            make_sample(m2, 92, 83, 1300, 0, 4200),
            make_sample(m2 + 3_000, 91, 82, 1400, 2100, 4300),
        ];

        let tp = engine::analyze_thermal_perf(&[], &samples, &[], &[]);
        assert!(tp.throttle_episodes >= 1);
        assert!(tp.severe_clock_drop_episodes >= 1);
        assert!(tp.perf_drop_pct > 50.0);
        assert_eq!(tp.severity, model::Severity::Critical);

        let fd = engine::analyze_fan_deviation(&samples, &[]);
        assert_eq!(fd.stall_count, 1);
        assert!(fd.imbalance_count >= 1);
        assert_eq!(fd.severity, model::Severity::Critical);

        let monthly = engine::build_monthly_comparison(&[], &samples, &[], &[], &fd);
        assert_eq!(monthly.len(), 2);
        assert_eq!(monthly[0].year_month, "2026-11");
        assert_eq!(monthly[1].year_month, "2026-12");
        assert!(monthly[1].cpu_temp_delta_c.unwrap() > 15.0);
        assert!(monthly[1].cpu_mhz_delta_pct.unwrap() < -40.0);
    }

    #[test]
    fn blackbox_5min_ring_persistence_and_unclean_recovery() {
        let dir = make_temp_test_dir("blackbox");
        let mut rec = Recorder::default();
        rec.override_dir = Some(dir.clone());

        let mut app = AppState::new(true, UiSettings::default(), false);
        app.status = Some(Status {
            board_id: "8BD4".into(),
            bios_version: "F.24".into(),
            model: "HP Victus 16".into(),
            cpu_temp_c: Some(74),
            gpu_temp_c: Some(61),
            fan_rpm: vec![3400, 3450],
            mode: Some(ThermalMode::Auto),
            ..Default::default()
        });

        rec.tick(&app);
        rec.event("suspend");
        assert_eq!(rec.ring.len(), 2);

        // Verify archive was created on suspend trigger
        let archives = collect::load_blackbox_archives(&dir.join("Analysis").join("archives"));
        assert_eq!(archives.len(), 1);
        assert_eq!(archives[0].trigger, "suspend");

        // Simulate unclean crash: overwrite live file without clean_exit marker and create new Recorder
        let live_path = dir.join("Analysis").join(LIVE_FILE_NAME);
        let sample_json =
            serde_json::to_string(&make_sample(1_765_000_000_000, 95, 84, 1500, 3000, 3000))
                .unwrap();
        fs::write(&live_path, format!("{sample_json}\n")).unwrap();

        let mut rec2 = Recorder::default();
        rec2.override_dir = Some(dir.clone());
        rec2.tick(&app);
        let archives_after =
            collect::load_blackbox_archives(&dir.join("Analysis").join("archives"));
        assert!(archives_after
            .iter()
            .any(|a| a.trigger == "pre_interruption"));

        // Verify 5-minute window pruning (> 300_000 ms old dropped)
        rec2.ring.clear();
        rec2.push_sample(make_sample(1_000_000, 60, 50, 3000, 2400, 2400));
        rec2.push_sample(make_sample(1_350_000, 70, 55, 3100, 2600, 2600));
        assert_eq!(rec2.ring.len(), 1);
        assert_eq!(rec2.ring[0].unix_ms, 1_350_000);
    }

    #[test]
    fn html_and_fallback_pdf_all_five_languages() {
        let base_ms = model::parse_iso8601_utc_ms("2026-12-29T08:00:00Z").unwrap();
        let samples = vec![
            make_sample(base_ms, 70, 58, 3400, 3400, 3450),
            make_sample(base_ms + 3_000, 89, 80, 2100, 3500, 4400),
        ];
        let anon = Anonymizer::with_tokens(vec!["TestUser".into()]);

        for lang in Lang::ALL {
            let snap = LiveSnapshot {
                generated_unix_ms: base_ms + 5_000,
                lang,
                demo_mode: false,
                board_id: "8BD4".into(),
                bios_version: "F.24".into(),
                model: "HP Victus 16".into(),
                power_source: PowerSource::Ac,
                active_mode: Some(ThermalMode::Performance),
                curves: [vec![], vec![]],
                manual_rpm: [3200, 3200],
                live_blackbox: samples.clone(),
            };
            let diag = engine::analyze(
                &snap,
                &[],
                &[],
                &[],
                true,
                &anon,
                "report.html".into(),
                "report.pdf".into(),
            );
            let html = report::build_html(&diag);
            assert!(html.contains("<svg class=\"chart\""));
            assert!(html.contains("buymeacoffee.com/bykyo"));
            assert!(html.contains("github.com/conquERROR76/V-Control/issues"));
            assert!(html.contains("default-src 'none'"));
            if lang == Lang::Ar {
                assert!(html.contains("dir=\"rtl\""));
            } else {
                assert!(html.contains("dir=\"ltr\""));
            }
            assert!(!html.contains("TestUser"));

            let pdf = report::build_fallback_pdf(&diag);
            assert!(pdf.starts_with(b"%PDF-1.4\n"));
            let pdf_str = String::from_utf8_lossy(&pdf);
            assert!(pdf_str.contains("xref"));
            assert!(pdf_str.contains("%%EOF"));
        }
    }
}
