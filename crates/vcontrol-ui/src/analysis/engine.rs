//! Pure diagnostic analytics engine:
//! - Past Hall CSV session comparison
//! - Windows Display 4101 & sleep/wake/power-cut event correlation
//! - Temperature, CPU GHz & performance drop analysis
//! - Fan deviation & cooling imbalance detection
//! - Monthly rollup & trend comparison

use std::collections::BTreeMap;

use crate::win_util::PowerSource;

use super::model::{
    format_utc_datetime, format_utc_short, report_stamp, year_month_key, Anonymizer,
    BlackBoxArchive, BlackBoxSample, CorrelatedIncident, DiagnosticReport, FanAnomaly,
    FanAnomalyKind, FanDeviationAnalysis, FanModeKind, HallSession, IncidentCategory, LiveSnapshot,
    MonthlyBucket, OverallVerdict, ReportMeta, SessionComparisonRow, Severity, ThermalPerfAnalysis,
    WinEvent, WinEventKind,
};

/// Correlation windows (milliseconds).
const WINDOW_DISPLAY_4101_MS: i64 = 15_000;
const WINDOW_SLEEP_WAKE_MS: i64 = 30_000;
const WINDOW_POWER_CUT_ARCHIVE_MS: i64 = 300_000;

/// Runs the full diagnostic pipeline and returns a complete, anonymized `DiagnosticReport`.
#[allow(clippy::too_many_arguments)]
pub fn analyze(
    snapshot: &LiveSnapshot,
    sessions: &[HallSession],
    archives_in: &[BlackBoxArchive],
    win_events: &[WinEvent],
    win_event_log_available: bool,
    anonymizer: &Anonymizer,
    html_filename: String,
    pdf_filename: String,
) -> DiagnosticReport {
    let mut archives = archives_in.to_vec();
    let session_rows = compare_sessions(sessions);
    let correlated = correlate_events(sessions, &snapshot.live_blackbox, &mut archives, win_events);
    let thermal_perf =
        analyze_thermal_perf(sessions, &snapshot.live_blackbox, &archives, win_events);
    let fan_dev = analyze_fan_deviation(&snapshot.live_blackbox, &archives);
    let monthly = build_monthly_comparison(
        sessions,
        &snapshot.live_blackbox,
        &archives,
        win_events,
        &fan_dev,
    );

    let display_4101_count = win_events
        .iter()
        .filter(|e| e.kind == WinEventKind::DisplayTdr4101)
        .count() as u32;
    let sleep_wake_count = win_events
        .iter()
        .filter(|e| e.kind.is_sleep_or_wake())
        .count() as u32;
    let unexpected_power_count = win_events
        .iter()
        .filter(|e| e.kind.is_unexpected_cut())
        .count() as u32;
    let total_hall_paired: u32 = sessions.iter().map(|s| s.paired_hall).sum();

    let (verdict, overall_severity) = compute_verdict(
        total_hall_paired,
        display_4101_count,
        unexpected_power_count,
        &correlated,
        &thermal_perf,
        &fan_dev,
    );

    let power_str = match snapshot.power_source {
        PowerSource::Ac => "AC".to_string(),
        PowerSource::Battery(Some(pct)) => format!("Battery ({pct}%)"),
        PowerSource::Battery(None) => "Battery".to_string(),
        PowerSource::Unknown => "Unknown".to_string(),
    };
    let mode_str = snapshot
        .active_mode
        .map(|m| format!("{m:?}"))
        .unwrap_or_else(|| "Auto".into());

    let stamp = report_stamp(snapshot.generated_unix_ms);
    let meta = ReportMeta {
        report_id: format!("VC-DIAG-{stamp}"),
        generated_unix_ms: snapshot.generated_unix_ms,
        generated_utc_str: format_utc_datetime(snapshot.generated_unix_ms),
        lang: snapshot.lang,
        demo_mode: snapshot.demo_mode,
        board_id: fallback_anon(anonymizer.sanitize(&snapshot.board_id), "N/A"),
        bios_version: fallback_anon(anonymizer.sanitize(&snapshot.bios_version), "N/A"),
        model: fallback_anon(anonymizer.sanitize(&snapshot.model), "HP Laptop"),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        power_source: power_str,
        active_mode: mode_str,
        pdf_filename,
        html_filename,
    };

    DiagnosticReport {
        meta,
        verdict,
        overall_severity,
        live_blackbox: snapshot.live_blackbox.clone(),
        archives,
        sessions: session_rows,
        win_events: win_events.to_vec(),
        correlated,
        thermal_perf,
        fan_dev,
        monthly,
        display_4101_count,
        sleep_wake_count,
        unexpected_power_count,
        total_hall_paired,
        win_event_log_available,
    }
}

fn fallback_anon(s: String, default: &str) -> String {
    if s.is_empty() {
        default.to_string()
    } else {
        s
    }
}

/// Compares all historical Hall CSV sessions against the earliest baseline session.
pub fn compare_sessions(sessions: &[HallSession]) -> Vec<SessionComparisonRow> {
    if sessions.is_empty() {
        return Vec::new();
    }
    let baseline_mhz = sessions.iter().find_map(|s| s.cpu_mhz_avg);
    let baseline_temp = sessions.iter().find_map(|s| s.cpu_c_peak);

    sessions
        .iter()
        .enumerate()
        .map(|(idx, s)| {
            let mhz_delta_pct = if idx == 0 {
                None
            } else {
                match (baseline_mhz, s.cpu_mhz_avg) {
                    (Some(b), Some(cur)) if b > 0 => {
                        Some(((cur as f32 - b as f32) / b as f32) * 100.0)
                    }
                    _ => None,
                }
            };
            let temp_delta_c = if idx == 0 {
                None
            } else {
                match (baseline_temp, s.cpu_c_peak) {
                    (Some(b), Some(cur)) => Some(cur as i32 - b as i32),
                    _ => None,
                }
            };
            let severity = if s.paired_hall > 0 {
                Severity::Critical
            } else if s.display_blackouts > 0
                || s.user_markers > 0
                || s.temp_limit_hits > 0
                || mhz_delta_pct.is_some_and(|d| d <= -20.0)
                || s.cpu_c_peak.is_some_and(|c| c >= 92)
            {
                Severity::Warning
            } else {
                Severity::Ok
            };

            SessionComparisonRow {
                session_id: s.id.clone(),
                date_label: format_utc_short(s.start_ms),
                mode: s.mode.clone(),
                duration_secs: s.duration_secs,
                samples: s.sample_count,
                lid_closures: s.lid_closures,
                display_blackouts: s.display_blackouts,
                suspends: s.suspends,
                paired_hall: s.paired_hall,
                user_markers: s.user_markers,
                cpu_mhz_min: s.cpu_mhz_min,
                cpu_mhz_avg: s.cpu_mhz_avg,
                cpu_mhz_max: s.cpu_mhz_max,
                cpu_c_peak: s.cpu_c_peak,
                gpu_c_peak: s.gpu_c_peak,
                mhz_delta_pct,
                temp_delta_c,
                severity,
            }
        })
        .collect()
}

/// Correlates Hall CSV events, live black-box events, and pre-interruption archives
/// against Windows Display 4101, sleep/wake, and unexpected power-loss events.
pub fn correlate_events(
    sessions: &[HallSession],
    live_blackbox: &[BlackBoxSample],
    archives: &mut [BlackBoxArchive],
    win_events: &[WinEvent],
) -> Vec<CorrelatedIncident> {
    let mut incidents = Vec::new();

    // Collect all notable Hall / Black-Box events.
    struct LocalEvent {
        unix_ms: u64,
        name: String,
        cpu_c: Option<u32>,
        gpu_c: Option<u32>,
        mhz: Option<u32>,
    }

    let mut local_events: Vec<LocalEvent> = Vec::new();
    for s in sessions {
        for ev in &s.key_events {
            local_events.push(LocalEvent {
                unix_ms: ev.unix_ms,
                name: ev.event.clone(),
                cpu_c: ev.cpu_c,
                gpu_c: ev.gpu_c,
                mhz: ev.mhz,
            });
        }
    }
    for sample in live_blackbox {
        if let Some(ev) = &sample.event {
            local_events.push(LocalEvent {
                unix_ms: sample.unix_ms,
                name: ev.clone(),
                cpu_c: sample.cpu_c,
                gpu_c: sample.gpu_c,
                mhz: sample.cpu_mhz,
            });
        }
    }

    // 1. Match each local Hall/Black-Box event against Windows Display 4101 and Sleep/Wake logs.
    for lev in &local_events {
        let is_blackout_or_lid = matches!(
            lev.name.as_str(),
            "user_blackout" | "display_off" | "lid_closed" | "suspend" | "resume" | "blackout"
        );
        if !is_blackout_or_lid {
            continue;
        }

        // Check Display 4101 within ±15s.
        let matched_4101 = win_events
            .iter()
            .filter(|w| w.kind == WinEventKind::DisplayTdr4101)
            .min_by_key(|w| (w.unix_ms as i64 - lev.unix_ms as i64).abs())
            .filter(|w| (w.unix_ms as i64 - lev.unix_ms as i64).abs() <= WINDOW_DISPLAY_4101_MS);

        if let Some(w) = matched_4101 {
            let delta = (w.unix_ms as i64 - lev.unix_ms as i64) / 1000;
            incidents.push(CorrelatedIncident {
                unix_ms: lev.unix_ms,
                category: IncidentCategory::GpuDriverTdr4101,
                severity: Severity::Critical,
                delta_secs: delta,
                hall_event: lev.name.clone(),
                win_event: format!("Display 4101 ({})", w.detail),
                cpu_c: lev.cpu_c,
                gpu_c: lev.gpu_c,
                cpu_mhz: lev.mhz,
            });
            continue;
        }

        // Check Sleep / Wake within ±30s.
        let matched_sleep = win_events
            .iter()
            .filter(|w| w.kind.is_sleep_or_wake())
            .min_by_key(|w| (w.unix_ms as i64 - lev.unix_ms as i64).abs())
            .filter(|w| (w.unix_ms as i64 - lev.unix_ms as i64).abs() <= WINDOW_SLEEP_WAKE_MS);

        if let Some(w) = matched_sleep {
            let delta = (w.unix_ms as i64 - lev.unix_ms as i64) / 1000;
            let cat = if lev.name == "lid_closed" || lev.name == "user_blackout" {
                IncidentCategory::HallSensorSuspected
            } else {
                IncidentCategory::SleepWakeCorrelated
            };
            incidents.push(CorrelatedIncident {
                unix_ms: lev.unix_ms,
                category: cat,
                severity: if cat == IncidentCategory::HallSensorSuspected {
                    Severity::Critical
                } else {
                    Severity::Warning
                },
                delta_secs: delta,
                hall_event: lev.name.clone(),
                win_event: format!("{} #{}", w.provider, w.event_id),
                cpu_c: lev.cpu_c,
                gpu_c: lev.gpu_c,
                cpu_mhz: lev.mhz,
            });
        } else if lev.name == "lid_closed" || lev.name == "user_blackout" {
            // Unexplained blackout / lid closure with NO Display 4101 -> strong Hall indicator.
            incidents.push(CorrelatedIncident {
                unix_ms: lev.unix_ms,
                category: IncidentCategory::HallSensorSuspected,
                severity: Severity::Warning,
                delta_secs: 0,
                hall_event: lev.name.clone(),
                win_event: "No Display 4101".into(),
                cpu_c: lev.cpu_c,
                gpu_c: lev.gpu_c,
                cpu_mhz: lev.mhz,
            });
        }
    }

    // 2. Match pre-interruption black-box archives against Kernel-Power 41 / EventLog 6008.
    for arch in archives.iter_mut() {
        let matched_cut = win_events
            .iter()
            .filter(|w| w.kind.is_unexpected_cut())
            .min_by_key(|w| (w.unix_ms as i64 - arch.end_ms as i64).abs())
            .filter(|w| {
                let d = w.unix_ms as i64 - arch.end_ms as i64;
                (-60_000..=WINDOW_POWER_CUT_ARCHIVE_MS).contains(&d)
            });
        if let Some(w) = matched_cut {
            arch.correlated_power_cut = true;
            incidents.push(CorrelatedIncident {
                unix_ms: arch.end_ms,
                category: IncidentCategory::UnexpectedPowerInterruption,
                severity: Severity::Critical,
                delta_secs: (w.unix_ms as i64 - arch.end_ms as i64) / 1000,
                hall_event: format!("blackbox:{}", arch.trigger),
                win_event: format!("{} #{}", w.provider, w.event_id),
                cpu_c: arch.last_cpu_c.or(arch.peak_cpu_c),
                gpu_c: arch.last_gpu_c.or(arch.peak_gpu_c),
                cpu_mhz: arch.min_cpu_mhz,
            });
        }
    }

    // 3. Also surface standalone Display 4101 events even if Hall monitor was not running.
    for w in win_events
        .iter()
        .filter(|w| w.kind == WinEventKind::DisplayTdr4101)
    {
        let already = incidents.iter().any(|i| {
            i.category == IncidentCategory::GpuDriverTdr4101
                && (i.unix_ms as i64 - w.unix_ms as i64).abs() <= WINDOW_DISPLAY_4101_MS
        });
        if !already {
            incidents.push(CorrelatedIncident {
                unix_ms: w.unix_ms,
                category: IncidentCategory::GpuDriverTdr4101,
                severity: Severity::Warning,
                delta_secs: 0,
                hall_event: "—".into(),
                win_event: format!("Display 4101 ({})", w.detail),
                cpu_c: None,
                gpu_c: None,
                cpu_mhz: None,
            });
        }
    }

    incidents.sort_by_key(|i| i.unix_ms);
    incidents
}

/// Analyzes temperatures, CPU GHz stability, thermal throttling, and performance drops.
pub fn analyze_thermal_perf(
    sessions: &[HallSession],
    live_blackbox: &[BlackBoxSample],
    archives: &[BlackBoxArchive],
    win_events: &[WinEvent],
) -> ThermalPerfAnalysis {
    let mut cpu_temps: Vec<u32> = Vec::new();
    let mut gpu_temps: Vec<u32> = Vec::new();
    let mut mhz_vals: Vec<u32> = Vec::new();
    let mut base_mhz_max: Option<u32> = None;

    let mut samples_cpu_ge_85 = 0usize;
    let mut samples_cpu_ge_90 = 0usize;
    let mut samples_gpu_ge_82 = 0usize;
    let mut thermal_override_hits = 0u32;

    // Unified chronological points: (cpu_c, gpu_c, mhz, under_load_or_active, override)
    type PerfPoint = (Option<u32>, Option<u32>, Option<u32>, bool, bool);
    let mut points: Vec<PerfPoint> = Vec::new();

    for s in sessions {
        for r in &s.rows {
            points.push((r.cpu_c, r.gpu_c, r.reported_mhz, r.threads > 0, false));
        }
    }
    for arch in archives {
        for s in &arch.samples {
            if let Some(b) = s.cpu_base_mhz {
                base_mhz_max = Some(base_mhz_max.map_or(b, |c| c.max(b)));
            }
            points.push((s.cpu_c, s.gpu_c, s.cpu_mhz, false, s.thermal_override));
        }
    }
    for s in live_blackbox {
        if let Some(b) = s.cpu_base_mhz {
            base_mhz_max = Some(base_mhz_max.map_or(b, |c| c.max(b)));
        }
        points.push((s.cpu_c, s.gpu_c, s.cpu_mhz, false, s.thermal_override));
    }

    for &(cpu, gpu, mhz, _, ov) in &points {
        if let Some(c) = cpu {
            cpu_temps.push(c);
            if c >= 85 {
                samples_cpu_ge_85 += 1;
            }
            if c >= 90 {
                samples_cpu_ge_90 += 1;
            }
        }
        if let Some(g) = gpu {
            gpu_temps.push(g);
            if g >= 82 {
                samples_gpu_ge_82 += 1;
            }
        }
        if let Some(m) = mhz {
            if m > 0 {
                mhz_vals.push(m);
            }
        }
        if ov {
            thermal_override_hits += 1;
        }
    }

    let fw_throttle_events_37 = win_events
        .iter()
        .filter(|e| e.kind == WinEventKind::CpuFirmwareThrottle37)
        .count() as u32;

    let avg_cpu_c = avg_u32_f32(&cpu_temps);
    let peak_cpu_c = cpu_temps.iter().copied().max();
    let p95_cpu_c = percentile_u32(&cpu_temps, 95);

    let avg_gpu_c = avg_u32_f32(&gpu_temps);
    let peak_gpu_c = gpu_temps.iter().copied().max();

    let avg_mhz = avg_u32(&mhz_vals);
    let min_mhz = mhz_vals.iter().copied().min();
    let max_mhz = mhz_vals.iter().copied().max();
    let p95_mhz = percentile_u32(&mhz_vals, 95);

    let nominal_mhz = base_mhz_max.or(p95_mhz).or(max_mhz);
    let perf_drop_pct = match (nominal_mhz, min_mhz) {
        (Some(nom), Some(min_v)) if nom > 0 && nom > min_v => {
            ((nom - min_v) as f32 / nom as f32) * 100.0
        }
        _ => 0.0,
    };

    // Detect contiguous thermal throttling & severe clock drop episodes.
    let mut throttle_episodes = 0u32;
    let mut severe_clock_drop_episodes = 0u32;
    let mut in_throttle = false;
    let mut in_severe_drop = false;

    let throttle_floor = nominal_mhz.map(|n| (n as f32 * 0.78) as u32);
    let severe_floor = nominal_mhz.map(|n| ((n as f32 * 0.48) as u32).max(1000));

    for &(cpu, gpu, mhz, under_load, ov) in &points {
        let hot = cpu.is_some_and(|c| c >= 88) || gpu.is_some_and(|g| g >= 82);
        let clock_depressed = match (mhz, throttle_floor) {
            (Some(m), Some(fl)) => m < fl,
            _ => false,
        };
        let is_throttling = ov || (hot && clock_depressed);
        if is_throttling && !in_throttle {
            throttle_episodes += 1;
        }
        in_throttle = is_throttling;

        let is_severe = match (mhz, severe_floor) {
            (Some(m), Some(fl)) => m > 0 && m < fl && (hot || under_load),
            _ => false,
        };
        if is_severe && !in_severe_drop {
            severe_clock_drop_episodes += 1;
        }
        in_severe_drop = is_severe;
    }

    // Clock stability score (0..100%) based on coefficient of variation.
    let clock_stability_pct = if mhz_vals.len() >= 2 {
        let mean = mhz_vals.iter().map(|&v| v as f64).sum::<f64>() / mhz_vals.len() as f64;
        if mean > 0.0 {
            let var = mhz_vals
                .iter()
                .map(|&v| {
                    let d = v as f64 - mean;
                    d * d
                })
                .sum::<f64>()
                / mhz_vals.len() as f64;
            let cv = var.sqrt() / mean;
            ((1.0 - cv).clamp(0.0, 1.0) * 100.0) as f32
        } else {
            100.0
        }
    } else {
        100.0
    };

    let severity = if severe_clock_drop_episodes > 0
        || thermal_override_hits > 0
        || samples_cpu_ge_90 >= 5
        || peak_cpu_c.is_some_and(|c| c >= 96)
    {
        Severity::Critical
    } else if throttle_episodes > 0
        || fw_throttle_events_37 > 0
        || perf_drop_pct >= 30.0
        || samples_cpu_ge_85 >= 10
    {
        Severity::Warning
    } else {
        Severity::Ok
    };

    ThermalPerfAnalysis {
        total_samples: points.len(),
        nominal_mhz,
        avg_mhz,
        min_mhz,
        max_mhz,
        p95_mhz,
        perf_drop_pct,
        avg_cpu_c,
        peak_cpu_c,
        p95_cpu_c,
        avg_gpu_c,
        peak_gpu_c,
        samples_cpu_ge_85,
        samples_cpu_ge_90,
        samples_gpu_ge_82,
        throttle_episodes,
        severe_clock_drop_episodes,
        thermal_override_hits,
        fw_throttle_events_37,
        clock_stability_pct,
        severity,
    }
}

/// Analyzes Left/Right fan balance, stall under heat, and expected-RPM curve deviations.
pub fn analyze_fan_deviation(
    live_blackbox: &[BlackBoxSample],
    archives: &[BlackBoxArchive],
) -> FanDeviationAnalysis {
    let mut fan0_vals = Vec::new();
    let mut fan1_vals = Vec::new();
    let mut imb_sum: u64 = 0;
    let mut imb_cnt: u64 = 0;
    let mut max_imbalance_rpm = 0u32;
    let mut max_target_deviation_rpm = 0u32;
    let mut max_target_deviation_pct = 0.0f32;

    let mut stall_count = 0u32;
    let mut imbalance_count = 0u32;
    let mut underspeed_count = 0u32;
    let mut overspeed_count = 0u32;
    let mut target_miss_count = 0u32;
    let mut anomalies = Vec::new();

    let all_samples = archives
        .iter()
        .flat_map(|a| a.samples.iter())
        .chain(live_blackbox.iter());

    let mut total_samples = 0usize;

    for s in all_samples {
        let (Some(f0), Some(f1)) = (s.fan0_rpm, s.fan1_rpm) else {
            continue;
        };
        total_samples += 1;
        fan0_vals.push(f0);
        fan1_vals.push(f1);

        let imb = f0.abs_diff(f1);
        imb_sum += u64::from(imb);
        imb_cnt += 1;
        max_imbalance_rpm = max_imbalance_rpm.max(imb);

        let hot_cpu = s.cpu_c.is_some_and(|c| c >= 65);
        let hot_gpu = s.gpu_c.is_some_and(|g| g >= 60);
        let very_hot = s.cpu_c.is_some_and(|c| c >= 85) || s.gpu_c.is_some_and(|g| g >= 80);
        let cool_idle = s.cpu_c.is_some_and(|c| c <= 45) && s.gpu_c.is_none_or(|g| g <= 45);

        // 1. Fan stall (0 RPM) while thermal sensor is warm.
        if (f0 == 0 || f1 == 0) && (hot_cpu || hot_gpu) {
            stall_count += 1;
            push_fan_anomaly(
                &mut anomalies,
                FanAnomaly {
                    unix_ms: s.unix_ms,
                    kind: FanAnomalyKind::StallUnderHeat,
                    severity: Severity::Critical,
                    fan0_rpm: f0,
                    fan1_rpm: f1,
                    expected_rpm: s.expected_fan0_rpm.or(s.expected_fan1_rpm),
                    cpu_c: s.cpu_c,
                    gpu_c: s.gpu_c,
                    deviation_rpm: -(f0.max(f1) as i32),
                },
            );
            continue;
        }

        // 2. Left/Right fan imbalance (> 700 RPM spread when fans are spinning).
        if imb >= 700 && f0.max(f1) >= 1800 {
            imbalance_count += 1;
            push_fan_anomaly(
                &mut anomalies,
                FanAnomaly {
                    unix_ms: s.unix_ms,
                    kind: FanAnomalyKind::LeftRightImbalance,
                    severity: if imb >= 1200 {
                        Severity::Critical
                    } else {
                        Severity::Warning
                    },
                    fan0_rpm: f0,
                    fan1_rpm: f1,
                    expected_rpm: None,
                    cpu_c: s.cpu_c,
                    gpu_c: s.gpu_c,
                    deviation_rpm: f0 as i32 - f1 as i32,
                },
            );
        }

        // 3. Expected target RPM deviation (Manual, Curve, or Max).
        if let Some(exp) = s.expected_fan0_rpm.or(s.expected_fan1_rpm) {
            if exp >= 1500 {
                let actual = if s.expected_fan0_rpm.is_some() {
                    f0
                } else {
                    f1
                };
                let diff = actual.abs_diff(exp);
                let pct = (diff as f32 / exp as f32) * 100.0;
                if diff > max_target_deviation_rpm {
                    max_target_deviation_rpm = diff;
                    max_target_deviation_pct = pct;
                }
                if diff >= 500 && pct >= 18.0 {
                    target_miss_count += 1;
                    push_fan_anomaly(
                        &mut anomalies,
                        FanAnomaly {
                            unix_ms: s.unix_ms,
                            kind: FanAnomalyKind::TargetCurveDeviation,
                            severity: if pct >= 35.0 {
                                Severity::Critical
                            } else {
                                Severity::Warning
                            },
                            fan0_rpm: f0,
                            fan1_rpm: f1,
                            expected_rpm: Some(exp),
                            cpu_c: s.cpu_c,
                            gpu_c: s.gpu_c,
                            deviation_rpm: actual as i32 - exp as i32,
                        },
                    );
                }
            }
        }

        // 4. Under-speed under high temperature.
        if very_hot && f0.min(f1) < 2200 {
            underspeed_count += 1;
            push_fan_anomaly(
                &mut anomalies,
                FanAnomaly {
                    unix_ms: s.unix_ms,
                    kind: FanAnomalyKind::UnderSpeedUnderHeat,
                    severity: Severity::Warning,
                    fan0_rpm: f0,
                    fan1_rpm: f1,
                    expected_rpm: Some(3600),
                    cpu_c: s.cpu_c,
                    gpu_c: s.gpu_c,
                    deviation_rpm: f0.min(f1) as i32 - 3600,
                },
            );
        }

        // 5. Over-speed at cool idle in Auto mode.
        if cool_idle && s.fan_mode == FanModeKind::Auto && f0.max(f1) >= 4400 {
            overspeed_count += 1;
            push_fan_anomaly(
                &mut anomalies,
                FanAnomaly {
                    unix_ms: s.unix_ms,
                    kind: FanAnomalyKind::OverSpeedAtIdle,
                    severity: Severity::Info,
                    fan0_rpm: f0,
                    fan1_rpm: f1,
                    expected_rpm: Some(2200),
                    cpu_c: s.cpu_c,
                    gpu_c: s.gpu_c,
                    deviation_rpm: f0.max(f1) as i32 - 2200,
                },
            );
        }
    }

    let severity =
        if stall_count > 0 || max_imbalance_rpm >= 1400 || max_target_deviation_pct >= 35.0 {
            Severity::Critical
        } else if imbalance_count > 0 || underspeed_count > 0 || target_miss_count > 0 {
            Severity::Warning
        } else {
            Severity::Ok
        };

    FanDeviationAnalysis {
        total_samples,
        fan0_avg: avg_u32(&fan0_vals),
        fan0_min: fan0_vals.iter().copied().min(),
        fan0_max: fan0_vals.iter().copied().max(),
        fan1_avg: avg_u32(&fan1_vals),
        fan1_min: fan1_vals.iter().copied().min(),
        fan1_max: fan1_vals.iter().copied().max(),
        max_imbalance_rpm,
        avg_imbalance_rpm: imb_sum.checked_div(imb_cnt).unwrap_or(0) as u32,
        max_target_deviation_rpm,
        max_target_deviation_pct,
        stall_count,
        imbalance_count,
        underspeed_count,
        overspeed_count,
        target_miss_count,
        anomalies,
        severity,
    }
}

fn push_fan_anomaly(list: &mut Vec<FanAnomaly>, item: FanAnomaly) {
    // Keep top 40 most recent/distinct anomalies to keep reports concise.
    if list.len() < 40 {
        list.push(item);
    }
}

/// Aggregates telemetry, Hall sessions, Windows events, and fan anomalies by `YYYY-MM`.
pub fn build_monthly_comparison(
    sessions: &[HallSession],
    live_blackbox: &[BlackBoxSample],
    archives: &[BlackBoxArchive],
    win_events: &[WinEvent],
    fan_dev: &FanDeviationAnalysis,
) -> Vec<MonthlyBucket> {
    #[derive(Default)]
    struct Acc {
        sessions: usize,
        samples: usize,
        cpu_sum: u64,
        cpu_cnt: u64,
        cpu_peak: Option<u32>,
        gpu_sum: u64,
        gpu_cnt: u64,
        gpu_peak: Option<u32>,
        mhz_sum: u64,
        mhz_cnt: u64,
        mhz_min: Option<u32>,
        hall_paired: u32,
        display_4101: u32,
        sleep_wake: u32,
        power_cuts: u32,
        fan_anoms: u32,
    }

    let mut map: BTreeMap<String, Acc> = BTreeMap::new();

    for s in sessions {
        let acc = map.entry(s.year_month.clone()).or_default();
        acc.sessions += 1;
        acc.hall_paired += s.paired_hall;
        for r in &s.rows {
            acc.samples += 1;
            if let Some(c) = r.cpu_c {
                acc.cpu_sum += u64::from(c);
                acc.cpu_cnt += 1;
                acc.cpu_peak = Some(acc.cpu_peak.map_or(c, |p| p.max(c)));
            }
            if let Some(g) = r.gpu_c {
                acc.gpu_sum += u64::from(g);
                acc.gpu_cnt += 1;
                acc.gpu_peak = Some(acc.gpu_peak.map_or(g, |p| p.max(g)));
            }
            if let Some(m) = r.reported_mhz {
                if m > 0 {
                    acc.mhz_sum += u64::from(m);
                    acc.mhz_cnt += 1;
                    acc.mhz_min = Some(acc.mhz_min.map_or(m, |p| p.min(m)));
                }
            }
        }
    }

    for sample in archives
        .iter()
        .flat_map(|a| a.samples.iter())
        .chain(live_blackbox.iter())
    {
        if sample.unix_ms == 0 {
            continue;
        }
        let ym = year_month_key(sample.unix_ms);
        let acc = map.entry(ym).or_default();
        acc.samples += 1;
        if let Some(c) = sample.cpu_c {
            acc.cpu_sum += u64::from(c);
            acc.cpu_cnt += 1;
            acc.cpu_peak = Some(acc.cpu_peak.map_or(c, |p| p.max(c)));
        }
        if let Some(g) = sample.gpu_c {
            acc.gpu_sum += u64::from(g);
            acc.gpu_cnt += 1;
            acc.gpu_peak = Some(acc.gpu_peak.map_or(g, |p| p.max(g)));
        }
        if let Some(m) = sample.cpu_mhz {
            if m > 0 {
                acc.mhz_sum += u64::from(m);
                acc.mhz_cnt += 1;
                acc.mhz_min = Some(acc.mhz_min.map_or(m, |p| p.min(m)));
            }
        }
    }

    for ev in win_events {
        let ym = year_month_key(ev.unix_ms);
        let acc = map.entry(ym).or_default();
        if ev.kind == WinEventKind::DisplayTdr4101 {
            acc.display_4101 += 1;
        } else if ev.kind.is_sleep_or_wake() {
            acc.sleep_wake += 1;
        } else if ev.kind.is_unexpected_cut() {
            acc.power_cuts += 1;
        }
    }

    for anom in &fan_dev.anomalies {
        if anom.unix_ms > 0 {
            let ym = year_month_key(anom.unix_ms);
            map.entry(ym).or_default().fan_anoms += 1;
        }
    }

    let mut out = Vec::with_capacity(map.len());
    let mut prev_cpu_avg: Option<f32> = None;
    let mut prev_mhz_avg: Option<u32> = None;

    for (ym, acc) in map {
        let avg_cpu_c = (acc.cpu_cnt > 0).then(|| acc.cpu_sum as f32 / acc.cpu_cnt as f32);
        let avg_gpu_c = (acc.gpu_cnt > 0).then(|| acc.gpu_sum as f32 / acc.gpu_cnt as f32);
        let avg_cpu_mhz = (acc.mhz_cnt > 0).then(|| (acc.mhz_sum / acc.mhz_cnt) as u32);

        let cpu_temp_delta_c = match (prev_cpu_avg, avg_cpu_c) {
            (Some(p), Some(c)) => Some(c - p),
            _ => None,
        };
        let cpu_mhz_delta_pct = match (prev_mhz_avg, avg_cpu_mhz) {
            (Some(p), Some(c)) if p > 0 => Some(((c as f32 - p as f32) / p as f32) * 100.0),
            _ => None,
        };

        if avg_cpu_c.is_some() {
            prev_cpu_avg = avg_cpu_c;
        }
        if avg_cpu_mhz.is_some() {
            prev_mhz_avg = avg_cpu_mhz;
        }

        out.push(MonthlyBucket {
            year_month: ym,
            session_count: acc.sessions,
            sample_count: acc.samples,
            avg_cpu_c,
            peak_cpu_c: acc.cpu_peak,
            avg_gpu_c,
            peak_gpu_c: acc.gpu_peak,
            avg_cpu_mhz,
            min_cpu_mhz: acc.mhz_min,
            hall_paired_events: acc.hall_paired,
            display_4101_events: acc.display_4101,
            sleep_wake_events: acc.sleep_wake,
            unexpected_power_events: acc.power_cuts,
            fan_deviation_events: acc.fan_anoms,
            cpu_temp_delta_c,
            cpu_mhz_delta_pct,
        });
    }
    out
}

fn compute_verdict(
    total_hall_paired: u32,
    display_4101_count: u32,
    unexpected_power_count: u32,
    correlated: &[CorrelatedIncident],
    thermal_perf: &ThermalPerfAnalysis,
    fan_dev: &FanDeviationAnalysis,
) -> (OverallVerdict, Severity) {
    let hall_flag = total_hall_paired > 0
        || correlated
            .iter()
            .any(|i| i.category == IncidentCategory::HallSensorSuspected);
    let tdr_flag = display_4101_count > 0
        || correlated
            .iter()
            .any(|i| i.category == IncidentCategory::GpuDriverTdr4101);
    let thermal_flag = thermal_perf.severity.rank() >= Severity::Warning.rank();
    let fan_flag = fan_dev.severity.rank() >= Severity::Warning.rank();
    let power_flag = unexpected_power_count > 0
        || correlated
            .iter()
            .any(|i| i.category == IncidentCategory::UnexpectedPowerInterruption);

    let active_flags = [hall_flag, tdr_flag, thermal_flag, fan_flag, power_flag]
        .into_iter()
        .filter(|&b| b)
        .count();

    let verdict = match active_flags {
        0 => OverallVerdict::Healthy,
        1 => {
            if hall_flag {
                OverallVerdict::HallSensorFaultSuspected
            } else if tdr_flag {
                OverallVerdict::GpuTdrDisplay4101
            } else if fan_flag {
                OverallVerdict::FanHardwareDeviation
            } else if power_flag {
                OverallVerdict::PowerInterruptionDetected
            } else {
                OverallVerdict::ThermalThrottlingDetected
            }
        }
        _ => OverallVerdict::MixedAnomalies,
    };

    let mut sev = Severity::Ok;
    if hall_flag
        || power_flag
        || thermal_perf.severity == Severity::Critical
        || fan_dev.severity == Severity::Critical
    {
        sev = Severity::Critical;
    } else if active_flags > 0 {
        sev = Severity::Warning;
    }
    (verdict, sev)
}

fn avg_u32(vals: &[u32]) -> Option<u32> {
    if vals.is_empty() {
        return None;
    }
    let sum: u64 = vals.iter().map(|&v| u64::from(v)).sum();
    Some((sum / vals.len() as u64) as u32)
}

fn avg_u32_f32(vals: &[u32]) -> Option<f32> {
    if vals.is_empty() {
        return None;
    }
    let sum: u64 = vals.iter().map(|&v| u64::from(v)).sum();
    Some(sum as f32 / vals.len() as f32)
}

fn percentile_u32(vals: &[u32], pct: usize) -> Option<u32> {
    if vals.is_empty() {
        return None;
    }
    let mut sorted = vals.to_vec();
    sorted.sort_unstable();
    let idx = ((sorted.len() - 1) * pct) / 100;
    Some(sorted[idx])
}
