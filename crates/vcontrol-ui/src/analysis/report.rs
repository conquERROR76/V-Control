//! Anonymized HTML Diagnostic Center report builder and automatic local PDF
//! technical service report generator (Chromium/Edge headless with pure-Rust PDF 1.4 fallback).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::i18n::{URL_BUY_ME_A_COFFEE, URL_GITHUB_ISSUES};

use super::charts::{
    render_blackbox_chart, render_fan_chart, render_monthly_chart, render_sessions_chart,
    svg_escape,
};
use super::i18n::{
    self, fan_anomaly_label, incident_category_label, is_rtl, severity_label, verdict_guidance,
    verdict_title, win_event_label,
};
use super::model::{
    format_utc_datetime, format_utc_hms, format_utc_short, DiagnosticReport, Severity,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn esc(s: &str) -> String {
    svg_escape(s)
}

fn sev_class(sev: Severity) -> &'static str {
    match sev {
        Severity::Ok => "sev-ok",
        Severity::Info => "sev-info",
        Severity::Warning => "sev-warn",
        Severity::Critical => "sev-crit",
    }
}

fn fmt_opt_u32(v: Option<u32>, suffix: &str) -> String {
    v.map(|n| format!("{n}{suffix}"))
        .unwrap_or_else(|| "—".into())
}

fn fmt_opt_ghz(mhz: Option<u32>) -> String {
    mhz.map(|m| format!("{:.2}", m as f32 / 1000.0))
        .unwrap_or_else(|| "—".into())
}

/// Builds a completely self-contained, anonymized, offline HTML technical service report.
pub fn build_html(report: &DiagnosticReport) -> String {
    let lang = report.meta.lang;
    let s = i18n::strings(lang);
    let dir = if is_rtl(lang) { "rtl" } else { "ltr" };
    let lang_attr = lang.code().to_ascii_lowercase();

    let chart_bb = render_blackbox_chart(&report.live_blackbox, lang);
    let chart_fan = render_fan_chart(&report.live_blackbox, &report.fan_dev, lang);
    let chart_sess = render_sessions_chart(&report.sessions, lang);
    let chart_month = render_monthly_chart(&report.monthly, lang);

    let mut html = String::with_capacity(32 * 1024);
    let _ = write!(
        html,
        r#"<!doctype html>
<html lang="{lang_attr}" dir="{dir}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:;">
<title>{title}</title>
<style>
:root{{
  --bg:#0D0D0F;--card:#18181D;--surf:#202028;--border:#282832;
  --text:#F5F5F7;--muted:#A1A1AA;--accent:#FFDD00;--accent-t:#0D0D0F;
  --ok:#34D399;--ok-bg:#122921;--warn:#F59E0B;--warn-bg:#2B2110;
  --crit:#F87171;--crit-bg:#2B1619;--info:#60A5FA;--info-bg:#132135;
}}
*{{box-sizing:border-box}}
body{{margin:0;background:var(--bg);color:var(--text);font:14px/1.55 "Segoe UI",system-ui,-apple-system,sans-serif;padding:24px}}
.wrap{{max-width:1080px;margin:0 auto}}
header{{background:var(--card);border:1px solid var(--border);border-top:3px solid var(--accent);border-radius:14px;padding:22px 26px;margin-bottom:18px}}
.top-row{{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:12px}}
.brand{{display:inline-flex;align-items:center;gap:10px;font-size:22px;font-weight:800;letter-spacing:-.02em}}
.brand span{{color:var(--accent)}}
.badges{{display:flex;flex-wrap:wrap;gap:8px}}
.badge{{display:inline-flex;align-items:center;padding:4px 10px;border-radius:999px;font-size:11px;font-weight:700;letter-spacing:.03em;border:1px solid var(--border);background:var(--surf);color:var(--text)}}
.badge-accent{{background:var(--accent);color:var(--accent-t);border-color:var(--accent)}}
.badge-ok{{background:var(--ok-bg);color:var(--ok);border-color:#1f4f3f}}
h1{{margin:10px 0 4px;font-size:22px;letter-spacing:-.02em}}
.sub{{margin:0;color:var(--muted);font-size:13.5px}}
.privacy{{margin-top:12px;padding:10px 14px;border-radius:10px;background:var(--ok-bg);border:1px solid #1f4f3f;color:#d1fae5;font-size:12.5px}}
.demo-banner{{margin-top:10px;padding:9px 14px;border-radius:10px;background:var(--warn-bg);border:1px solid #593f14;color:#fde68a;font-size:12.5px}}
.pdf-bar{{margin-top:12px;display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:10px;padding:10px 14px;border-radius:10px;background:var(--surf);border:1px solid var(--border)}}
.btn{{display:inline-block;padding:8px 14px;border-radius:8px;font-weight:700;font-size:12.5px;text-decoration:none;background:var(--accent);color:var(--accent-t)}}
.btn-sec{{background:var(--surf);color:var(--text);border:1px solid var(--border)}}
.meta-grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(145px,1fr));gap:10px;margin-top:16px}}
.meta-item{{background:var(--bg);border:1px solid var(--border);border-radius:10px;padding:9px 12px}}
.meta-item small{{display:block;color:var(--muted);font-size:11px}}
.meta-item strong{{font-size:13px;font-weight:600;word-break:break-word}}
.kpi-grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(195px,1fr));gap:12px;margin-bottom:18px}}
.kpi{{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:14px 16px}}
.kpi small{{display:block;color:var(--muted);font-size:11.5px;margin-bottom:4px}}
.kpi .val{{font-size:21px;font-weight:800;letter-spacing:-.02em}}
section{{background:var(--card);border:1px solid var(--border);border-radius:14px;padding:18px 22px;margin-bottom:18px;page-break-inside:avoid}}
section h2{{margin:0 0 12px;font-size:16px;color:var(--accent);letter-spacing:-.01em}}
section h3{{margin:16px 0 8px;font-size:14px;color:var(--text)}}
.verdict-box{{padding:14px 16px;border-radius:12px;border:1px solid var(--border)}}
.verdict-box h3{{margin:0 0 6px;font-size:16px}}
.verdict-box p{{margin:0;color:var(--text);opacity:.92}}
.sev-ok{{background:var(--ok-bg);color:var(--ok);border-color:#1f4f3f}}
.sev-info{{background:var(--info-bg);color:var(--info);border-color:#1e3a5f}}
.sev-warn{{background:var(--warn-bg);color:var(--warn);border-color:#593f14}}
.sev-crit{{background:var(--crit-bg);color:var(--crit);border-color:#612228}}
.pill{{display:inline-block;padding:2px 8px;border-radius:999px;font-size:11px;font-weight:700;border:1px solid transparent}}
.stat-grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(175px,1fr));gap:10px;margin:10px 0 14px}}
.stat{{background:var(--bg);border:1px solid var(--border);border-radius:10px;padding:10px 12px}}
.stat small{{display:block;color:var(--muted);font-size:11px}}
.stat strong{{font-size:15px;font-weight:700}}
.chart{{width:100%;height:auto;display:block;margin:10px 0 14px}}
.table-wrap{{overflow-x:auto}}
table{{width:100%;border-collapse:collapse;font-size:12.5px;margin-top:8px}}
th,td{{padding:8px 10px;border-bottom:1px solid var(--border);text-align:start;white-space:nowrap}}
th{{color:var(--muted);font-weight:600;background:#141419;font-size:11.5px;text-transform:uppercase;letter-spacing:.03em}}
tr:hover td{{background:#1c1c23}}
.empty{{padding:14px;border-radius:10px;background:var(--bg);border:1px dashed var(--border);color:var(--muted);font-size:13px}}
.mono{{font-family:Consolas,"Cascadia Mono",monospace}}
footer{{margin-top:20px;padding:16px 20px;background:var(--card);border:1px solid var(--border);border-radius:14px;display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:12px;color:var(--muted);font-size:12.5px}}
.footer-links{{display:flex;flex-wrap:wrap;gap:8px}}
@media print{{
  body{{background:#fff;color:#111;padding:0;font-size:11.5px}}
  header,section,footer,.kpi{{background:#fff;border-color:#d4d4d8;box-shadow:none}}
  .meta-item,.stat,.empty{{background:#fafafa;border-color:#e4e4e7}}
  th{{background:#f4f4f5;color:#27272a}}
  td{{border-color:#e4e4e7;color:#111}}
  section h2{{color:#111;border-bottom:2px solid #FFDD00;padding-bottom:4px}}
  .pdf-bar,.footer-links{{display:none}}
  .privacy{{background:#ecfdf5;color:#065f46;border-color:#a7f3d0}}
  .sev-ok{{background:#ecfdf5;color:#065f46;border-color:#6ee7b7}}
  .sev-warn{{background:#fffbeb;color:#92400e;border-color:#fcd34d}}
  .sev-crit{{background:#fef2f2;color:#991b1b;border-color:#fca5a5}}
  .sev-info{{background:#eff6ff;color:#1e40af;border-color:#93c5fd}}
}}
</style>
</head>
<body>
<div class="wrap">
<header>
  <div class="top-row">
    <div class="brand"><svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 100 100" aria-hidden="true"><path fill="none" stroke='#F5F6FA' stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round" d="M61.27 4.78A46.6 46.6 0 0 1 94.79 62.84"/><path fill="none" stroke='#F5F6FA' stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round" d="M83.52 82.37A46.6 46.6 0 0 1 16.48 82.37"/><path fill="none" stroke='#F5F6FA' stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round" d="M5.21 62.84A46.6 46.6 0 0 1 38.73 4.78"/><g transform="translate(9 9) scale(0.82)"><g transform="rotate(-9 50 50)"><path fill='#F5F6FA' d="M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z"/></g><g transform="rotate(51 50 50)"><path fill='#F5F6FA' d="M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z"/></g><g transform="rotate(111 50 50)"><path fill='#F5F6FA' d="M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z"/></g><g transform="rotate(171 50 50)"><path fill='#F5F6FA' d="M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z"/></g><g transform="rotate(231 50 50)"><path fill='#F5F6FA' d="M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z"/></g><g transform="rotate(291 50 50)"><path fill='#F5F6FA' d="M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z"/></g></g><g transform="translate(32 34) scale(0.36)"><path fill='#FFDD00' d="M0 25H33L50 42L67 25H100L50 75Z"/></g></svg>V-Control<span>.</span></div>
    <div class="badges">
      <span class="badge badge-accent">{svc_badge}</span>
      <span class="badge badge-ok">{anon_badge}</span>
      <span class="badge">v{ver}</span>
    </div>
  </div>
  <h1>{title}</h1>
  <p class="sub">{sub}</p>
  <div class="privacy">{anon_note}</div>"#,
        title = esc(s.doc_title),
        svc_badge = esc(s.service_badge),
        anon_badge = esc(s.anon_badge),
        ver = esc(&report.meta.app_version),
        sub = esc(s.subtitle),
        anon_note = esc(s.anon_note),
    );

    if report.meta.demo_mode {
        let _ = write!(
            html,
            r#"<div class="demo-banner">{}</div>"#,
            esc(s.demo_notice)
        );
    }

    let _ = write!(
        html,
        r#"<div class="pdf-bar">
    <div><strong>{pdf_lbl}</strong> <span class="mono">{pdf_name}</span> &middot; <span style="color:var(--muted)">{print_hint}</span></div>
    <a class="btn" href="{pdf_href}">{open_pdf}</a>
  </div>
  <div class="meta-grid">
    <div class="meta-item"><small>{m_id}</small><strong class="mono">{v_id}</strong></div>
    <div class="meta-item"><small>{m_gen}</small><strong class="mono">{v_gen}</strong></div>
    <div class="meta-item"><small>{m_mod}</small><strong>{v_mod}</strong></div>
    <div class="meta-item"><small>{m_brd}</small><strong class="mono">{v_brd}</strong></div>
    <div class="meta-item"><small>{m_bios}</small><strong class="mono">{v_bios}</strong></div>
    <div class="meta-item"><small>{m_pwr}</small><strong>{v_pwr}</strong></div>
    <div class="meta-item"><small>{m_mode}</small><strong>{v_mode}</strong></div>
  </div>
</header>"#,
        pdf_lbl = esc(s.pdf_ready_label),
        pdf_name = esc(&report.meta.pdf_filename),
        print_hint = esc(s.print_hint),
        pdf_href = esc(&report.meta.pdf_filename),
        open_pdf = esc(s.open_pdf_btn),
        m_id = esc(s.meta_report_id),
        v_id = esc(&report.meta.report_id),
        m_gen = esc(s.meta_generated),
        v_gen = esc(&report.meta.generated_utc_str),
        m_mod = esc(s.meta_model),
        v_mod = esc(&report.meta.model),
        m_brd = esc(s.meta_board),
        v_brd = esc(&report.meta.board_id),
        m_bios = esc(s.meta_bios),
        v_bios = esc(&report.meta.bios_version),
        m_pwr = esc(s.meta_power),
        v_pwr = esc(&report.meta.power_source),
        m_mode = esc(s.meta_mode),
        v_mode = esc(&report.meta.active_mode),
    );

    // KPI grid
    let peak_cpu_str = fmt_opt_u32(report.thermal_perf.peak_cpu_c, "°C");
    let peak_gpu_str = fmt_opt_u32(report.thermal_perf.peak_gpu_c, "°C");
    let fan_anom_total = report.fan_dev.stall_count
        + report.fan_dev.imbalance_count
        + report.fan_dev.underspeed_count
        + report.fan_dev.target_miss_count;

    let _ = write!(
        html,
        r#"<div class="kpi-grid">
  <div class="kpi"><small>{k_verd}</small><div class="val"><span class="pill {v_cls}">{v_sev}</span></div></div>
  <div class="kpi"><small>{k_hall}</small><div class="val">{v_hall}</div></div>
  <div class="kpi"><small>{k_4101}</small><div class="val">{v_4101}</div></div>
  <div class="kpi"><small>{k_sw}</small><div class="val">{v_sw}</div></div>
  <div class="kpi"><small>{k_cut}</small><div class="val">{v_cut}</div></div>
  <div class="kpi"><small>{k_temp}</small><div class="val">{v_tcpu} / {v_tgpu}</div></div>
  <div class="kpi"><small>{k_drop}</small><div class="val">{v_drop:.1}%</div></div>
  <div class="kpi"><small>{k_fan}</small><div class="val">{v_fan}</div></div>
</div>"#,
        k_verd = esc(s.kpi_verdict),
        v_cls = sev_class(report.overall_severity),
        v_sev = esc(severity_label(lang, report.overall_severity)),
        k_hall = esc(s.kpi_hall_paired),
        v_hall = report.total_hall_paired,
        k_4101 = esc(s.kpi_display_4101),
        v_4101 = report.display_4101_count,
        k_sw = esc(s.kpi_sleep_wake),
        v_sw = report.sleep_wake_count,
        k_cut = esc(s.kpi_power_cuts),
        v_cut = report.unexpected_power_count,
        k_temp = esc(s.kpi_peak_temp),
        v_tcpu = esc(&peak_cpu_str),
        v_tgpu = esc(&peak_gpu_str),
        k_drop = esc(s.kpi_perf_drop),
        v_drop = report.thermal_perf.perf_drop_pct,
        k_fan = esc(s.kpi_fan_dev),
        v_fan = fan_anom_total,
    );

    // Section 1: Verdict & Correlated Matrix
    let _ = write!(
        html,
        r#"<section>
  <h2>{sec_v}</h2>
  <div class="verdict-box {v_cls}">
    <h3>{v_title}</h3>
    <p>{v_guid}</p>
  </div>
  <h3>{sec_corr}</h3>"#,
        sec_v = esc(s.sec_verdict),
        v_cls = sev_class(report.overall_severity),
        v_title = esc(verdict_title(lang, report.verdict)),
        v_guid = esc(verdict_guidance(lang, report.verdict)),
        sec_corr = esc(s.sec_correlated),
    );
    if report.correlated.is_empty() {
        let _ = write!(
            html,
            r#"<div class="empty">{}</div>"#,
            esc(s.empty_correlated)
        );
    } else {
        let _ = write!(
            html,
            r#"<div class="table-wrap"><table><thead><tr><th>{c1}</th><th>{c2}</th><th>{c3}</th><th>{c4}</th><th>{c5}</th><th>{c6}</th><th>{c7}</th></tr></thead><tbody>"#,
            c1 = esc(s.col_time),
            c2 = esc(s.col_category),
            c3 = esc(s.col_hall_event),
            c4 = esc(s.col_win_event),
            c5 = esc(s.col_offset),
            c6 = esc(s.col_telemetry),
            c7 = esc(s.col_status),
        );
        for inc in report.correlated.iter().rev().take(40) {
            let tele = format!(
                "CPU {} / GPU {} / {} GHz",
                fmt_opt_u32(inc.cpu_c, "°C"),
                fmt_opt_u32(inc.gpu_c, "°C"),
                fmt_opt_ghz(inc.cpu_mhz)
            );
            let _ = write!(
                html,
                r#"<tr><td class="mono">{t}</td><td>{cat}</td><td class="mono">{he}</td><td class="mono">{we}</td><td class="mono">{off:+}s</td><td class="mono">{tele}</td><td><span class="pill {sc}">{sl}</span></td></tr>"#,
                t = esc(&format_utc_datetime(inc.unix_ms)),
                cat = esc(incident_category_label(lang, inc.category)),
                he = esc(&inc.hall_event),
                we = esc(&inc.win_event),
                off = inc.delta_secs,
                tele = esc(&tele),
                sc = sev_class(inc.severity),
                sl = esc(severity_label(lang, inc.severity)),
            );
        }
        html.push_str("</tbody></table></div>");
    }
    html.push_str("</section>");

    // Section 2: 5-Minute Black-Box & Archives
    let _ = write!(
        html,
        r#"<section>
  <h2>{sec_bb}</h2>
  <p class="sub">{desc}</p>
  {chart_bb}
  <h3>{sec_arch}</h3>"#,
        sec_bb = esc(s.sec_blackbox),
        desc = esc(s.sec_blackbox_desc),
        sec_arch = esc(s.sec_archives),
    );
    if report.archives.is_empty() {
        let _ = write!(
            html,
            r#"<div class="empty">{}</div>"#,
            esc(s.empty_archives)
        );
    } else {
        let _ = write!(
            html,
            r#"<div class="table-wrap"><table><thead><tr><th>{c1}</th><th>{c2}</th><th>{c3}</th><th>{c4}</th><th>{c5}</th><th>{c6}</th></tr></thead><tbody>"#,
            c1 = esc(s.col_archive),
            c2 = esc(s.col_trigger),
            c3 = esc(s.col_window),
            c4 = esc(s.col_samples),
            c5 = esc(s.col_last_state),
            c6 = esc(s.col_power_match),
        );
        for arch in report.archives.iter().rev().take(20) {
            let win = format!(
                "{} – {}",
                format_utc_short(arch.start_ms),
                format_utc_hms(arch.end_ms)
            );
            let last_state = format!(
                "CPU {} / GPU {} / min {} GHz / Fan {}/{}",
                fmt_opt_u32(arch.last_cpu_c.or(arch.peak_cpu_c), "°C"),
                fmt_opt_u32(arch.last_gpu_c.or(arch.peak_gpu_c), "°C"),
                fmt_opt_ghz(arch.min_cpu_mhz),
                fmt_opt_u32(arch.last_fan0_rpm, ""),
                fmt_opt_u32(arch.last_fan1_rpm, ""),
            );
            let (pm_cls, pm_txt) = if arch.correlated_power_cut {
                ("sev-crit", s.yes)
            } else {
                ("sev-ok", s.no)
            };
            let _ = write!(
                html,
                r#"<tr><td class="mono">{id}</td><td class="mono">{tr}</td><td class="mono">{win}</td><td>{cnt}</td><td class="mono">{ls}</td><td><span class="pill {pm_cls}">{pm_txt}</span></td></tr>"#,
                id = esc(&arch.id),
                tr = esc(&arch.trigger),
                win = esc(&win),
                cnt = arch.sample_count,
                ls = esc(&last_state),
                pm_txt = esc(pm_txt),
            );
        }
        html.push_str("</tbody></table></div>");
    }
    html.push_str("</section>");

    // Section 3: Thermal, CPU GHz & Performance Drop Analysis
    let tp = &report.thermal_perf;
    let _ = write!(
        html,
        r#"<section>
  <h2>{sec_tp}</h2>
  <div class="stat-grid">
    <div class="stat"><small>{l1}</small><strong class="mono">{v1} / {v1b} GHz</strong></div>
    <div class="stat"><small>{l2}</small><strong class="mono">{v2} / {v2b} GHz</strong></div>
    <div class="stat"><small>{l3}</small><strong class="mono">{v3:.1}%</strong></div>
    <div class="stat"><small>{l4}</small><strong class="mono">{v4}</strong></div>
    <div class="stat"><small>{l5}</small><strong class="mono">{v5}</strong></div>
    <div class="stat"><small>{l6}</small><strong class="mono">{v6}</strong></div>
    <div class="stat"><small>{l7}</small><strong class="mono">{v7a} / {v7b}</strong></div>
    <div class="stat"><small>{l8}</small><strong class="mono">{v8}</strong></div>
  </div>
</section>"#,
        sec_tp = esc(s.sec_thermal_perf),
        l1 = esc(s.lbl_nominal_ghz),
        v1 = fmt_opt_ghz(tp.nominal_mhz),
        v1b = fmt_opt_ghz(tp.p95_mhz),
        l2 = esc(s.lbl_avg_min_ghz),
        v2 = fmt_opt_ghz(tp.avg_mhz),
        v2b = fmt_opt_ghz(tp.min_mhz),
        l3 = esc(s.lbl_clock_stability),
        v3 = tp.clock_stability_pct,
        l4 = esc(s.lbl_throttle_episodes),
        v4 = tp.throttle_episodes,
        l5 = esc(s.lbl_severe_drops),
        v5 = tp.severe_clock_drop_episodes,
        l6 = esc(s.lbl_override_hits),
        v6 = tp.thermal_override_hits,
        l7 = esc(s.lbl_hot_samples),
        v7a = tp.samples_cpu_ge_85,
        v7b = tp.samples_cpu_ge_90,
        l8 = esc(s.lbl_fw_limit_37),
        v8 = tp.fw_throttle_events_37,
    );

    // Section 4: Fan Deviation Analysis
    let fd = &report.fan_dev;
    let _ = write!(
        html,
        r#"<section>
  <h2>{sec_fd}</h2>
  <div class="stat-grid">
    <div class="stat"><small>{l1}</small><strong class="mono">{f0a} ({f0min}–{f0max})</strong></div>
    <div class="stat"><small>{l2}</small><strong class="mono">{f1a} ({f1min}–{f1max})</strong></div>
    <div class="stat"><small>{l3}</small><strong class="mono">{imb} RPM</strong></div>
    <div class="stat"><small>{l4}</small><strong class="mono">{tdev} RPM ({tpct:.1}%)</strong></div>
    <div class="stat"><small>{l5}</small><strong class="mono">{st}</strong></div>
    <div class="stat"><small>{l6}</small><strong class="mono">{us}</strong></div>
    <div class="stat"><small>{l7}</small><strong class="mono">{os}</strong></div>
  </div>
  {chart_fan}"#,
        sec_fd = esc(s.sec_fan_dev),
        l1 = esc(s.lbl_fan1_stats),
        f0a = fmt_opt_u32(fd.fan0_avg, ""),
        f0min = fmt_opt_u32(fd.fan0_min, ""),
        f0max = fmt_opt_u32(fd.fan0_max, ""),
        l2 = esc(s.lbl_fan2_stats),
        f1a = fmt_opt_u32(fd.fan1_avg, ""),
        f1min = fmt_opt_u32(fd.fan1_min, ""),
        f1max = fmt_opt_u32(fd.fan1_max, ""),
        l3 = esc(s.lbl_max_imbalance),
        imb = fd.max_imbalance_rpm,
        l4 = esc(s.lbl_target_dev),
        tdev = fd.max_target_deviation_rpm,
        tpct = fd.max_target_deviation_pct,
        l5 = esc(s.lbl_stalls),
        st = fd.stall_count,
        l6 = esc(s.lbl_underspeed),
        us = fd.underspeed_count,
        l7 = esc(s.lbl_overspeed),
        os = fd.overspeed_count,
    );
    if fd.anomalies.is_empty() {
        let _ = write!(
            html,
            r#"<div class="empty">{}</div>"#,
            esc(s.empty_fan_anom)
        );
    } else {
        let _ = write!(
            html,
            r#"<div class="table-wrap"><table><thead><tr><th>{c1}</th><th>{c2}</th><th>Fan 1 / 2</th><th>{c3}</th><th>{c4}</th><th>{c5}</th></tr></thead><tbody>"#,
            c1 = esc(s.col_time),
            c2 = esc(s.col_category),
            c3 = esc(s.col_delta),
            c4 = esc(s.col_telemetry),
            c5 = esc(s.col_status),
        );
        for a in fd.anomalies.iter().rev().take(20) {
            let _ = write!(
                html,
                r#"<tr><td class="mono">{t}</td><td>{k}</td><td class="mono">{f0} / {f1} RPM</td><td class="mono">{d:+} RPM</td><td class="mono">CPU {c} / GPU {g}</td><td><span class="pill {sc}">{sl}</span></td></tr>"#,
                t = esc(&format_utc_hms(a.unix_ms)),
                k = esc(fan_anomaly_label(lang, a.kind)),
                f0 = a.fan0_rpm,
                f1 = a.fan1_rpm,
                d = a.deviation_rpm,
                c = fmt_opt_u32(a.cpu_c, "°C"),
                g = fmt_opt_u32(a.gpu_c, "°C"),
                sc = sev_class(a.severity),
                sl = esc(severity_label(lang, a.severity)),
            );
        }
        html.push_str("</tbody></table></div>");
    }
    html.push_str("</section>");

    // Section 5: Past Hall CSV Session Comparison
    let _ = write!(
        html,
        r#"<section>
  <h2>{sec_csv}</h2>
  {chart_sess}"#,
        sec_csv = esc(s.sec_hall_csv)
    );
    if report.sessions.is_empty() {
        let _ = write!(
            html,
            r#"<div class="empty">{}</div>"#,
            esc(s.empty_sessions)
        );
    } else {
        let _ = write!(
            html,
            r#"<div class="table-wrap"><table><thead><tr><th>{c1}</th><th>{c2}</th><th>{c3}</th><th>{c4}</th><th>{c5}</th><th>{c6}</th><th>{c7}</th><th>{c8}</th><th>{c9}</th><th>{c10}</th><th>{c11}</th><th>{c12}</th></tr></thead><tbody>"#,
            c1 = esc(s.col_date),
            c2 = esc(s.col_mode),
            c3 = esc(s.col_duration),
            c4 = esc(s.col_samples),
            c5 = esc(s.col_lid),
            c6 = esc(s.col_blackout),
            c7 = esc(s.col_sleep),
            c8 = esc(s.col_paired),
            c9 = esc(s.col_ghz_avg_min),
            c10 = esc(s.col_temp_peak),
            c11 = esc(s.col_delta),
            c12 = esc(s.col_status),
        );
        for row in report.sessions.iter().rev().take(30) {
            let delta = match (row.mhz_delta_pct, row.temp_delta_c) {
                (Some(m), Some(t)) => format!("{m:+.1}% / {t:+}°C"),
                (Some(m), None) => format!("{m:+.1}%"),
                (None, Some(t)) => format!("{t:+}°C"),
                (None, None) => "Baseline".into(),
            };
            let _ = write!(
                html,
                r#"<tr><td class="mono">{dt}</td><td>{md}</td><td class="mono">{du}s</td><td>{sm}</td><td>{ld}</td><td>{bk}</td><td>{slp}</td><td><strong>{pr}</strong></td><td class="mono">{ga} / {gm}</td><td class="mono">{tc} / {tg}</td><td class="mono">{dl}</td><td><span class="pill {sc}">{sl}</span></td></tr>"#,
                dt = esc(&row.date_label),
                md = esc(&row.mode),
                du = row.duration_secs,
                sm = row.samples,
                ld = row.lid_closures,
                bk = row.display_blackouts,
                slp = row.suspends,
                pr = row.paired_hall,
                ga = fmt_opt_ghz(row.cpu_mhz_avg),
                gm = fmt_opt_ghz(row.cpu_mhz_min),
                tc = fmt_opt_u32(row.cpu_c_peak, "°"),
                tg = fmt_opt_u32(row.gpu_c_peak, "°"),
                dl = esc(&delta),
                sc = sev_class(row.severity),
                sl = esc(severity_label(lang, row.severity)),
            );
        }
        html.push_str("</tbody></table></div>");
    }
    html.push_str("</section>");

    // Section 6: Monthly Comparison
    let _ = write!(
        html,
        r#"<section>
  <h2>{sec_mo}</h2>
  {chart_month}"#,
        sec_mo = esc(s.sec_monthly)
    );
    if report.monthly.is_empty() {
        let _ = write!(html, r#"<div class="empty">{}</div>"#, esc(s.empty_monthly));
    } else {
        let _ = write!(
            html,
            r#"<div class="table-wrap"><table><thead><tr><th>{c1}</th><th>{c2}</th><th>{c3}</th><th>{c4}</th><th>{c5}</th><th>{c6}</th><th>{c7}</th><th>{c8}</th><th>{c9}</th><th>{c10}</th></tr></thead><tbody>"#,
            c1 = esc(s.col_month),
            c2 = esc(s.col_sessions_cnt),
            c3 = esc(s.col_samples),
            c4 = esc(s.col_cpu_avg_peak),
            c5 = esc(s.col_gpu_avg_peak),
            c6 = esc(s.col_cpu_ghz),
            c7 = esc(s.col_paired),
            c8 = esc(s.col_4101),
            c9 = esc(s.col_power_cut),
            c10 = esc(s.col_fan_anom),
        );
        for m in report.monthly.iter().rev() {
            let cpu_ap = format!(
                "{} / {}",
                m.avg_cpu_c
                    .map(|v| format!("{v:.1}°C"))
                    .unwrap_or_else(|| "—".into()),
                fmt_opt_u32(m.peak_cpu_c, "°C")
            );
            let gpu_ap = format!(
                "{} / {}",
                m.avg_gpu_c
                    .map(|v| format!("{v:.1}°C"))
                    .unwrap_or_else(|| "—".into()),
                fmt_opt_u32(m.peak_gpu_c, "°C")
            );
            let delta_tag = m
                .cpu_temp_delta_c
                .map(|d| format!(" ({d:+.1}°)"))
                .unwrap_or_default();
            let _ = write!(
                html,
                r#"<tr><td class="mono"><strong>{ym}</strong></td><td>{sc}</td><td>{sm}</td><td class="mono">{cap}{dt}</td><td class="mono">{gap}</td><td class="mono">{ga} / {gm}</td><td>{hp}</td><td>{d4}</td><td>{pc}</td><td>{fa}</td></tr>"#,
                ym = esc(&m.year_month),
                sc = m.session_count,
                sm = m.sample_count,
                cap = esc(&cpu_ap),
                dt = esc(&delta_tag),
                gap = esc(&gpu_ap),
                ga = fmt_opt_ghz(m.avg_cpu_mhz),
                gm = fmt_opt_ghz(m.min_cpu_mhz),
                hp = m.hall_paired_events,
                d4 = m.display_4101_events,
                pc = m.unexpected_power_events,
                fa = m.fan_deviation_events,
            );
        }
        html.push_str("</tbody></table></div>");
    }
    html.push_str("</section>");

    // Section 7: Windows Event Log (Display 4101 & Sleep/Wake/Power)
    let _ = write!(html, r#"<section><h2>{}</h2>"#, esc(s.sec_win_events));
    if !report.win_event_log_available {
        let _ = write!(
            html,
            r#"<div class="empty">{}</div>"#,
            esc(s.win_log_unavailable)
        );
    } else if report.win_events.is_empty() {
        let _ = write!(
            html,
            r#"<div class="empty">{}</div>"#,
            esc(s.empty_win_events)
        );
    } else {
        let _ = write!(
            html,
            r#"<div class="table-wrap"><table><thead><tr><th>{c1}</th><th>{c2}</th><th>{c3}</th><th>{c4}</th><th>{c5}</th></tr></thead><tbody>"#,
            c1 = esc(s.col_time),
            c2 = esc(s.col_provider),
            c3 = esc(s.col_event_id),
            c4 = esc(s.col_event_type),
            c5 = esc(s.col_detail),
        );
        for ev in report.win_events.iter().rev().take(40) {
            let _ = write!(
                html,
                r#"<tr><td class="mono">{t}</td><td class="mono">{p}</td><td class="mono">{id}</td><td>{ty}</td><td class="mono">{dt}</td></tr>"#,
                t = esc(&format_utc_datetime(ev.unix_ms)),
                p = esc(&ev.provider),
                id = ev.event_id,
                ty = esc(win_event_label(lang, ev.kind)),
                dt = esc(&ev.detail),
            );
        }
        html.push_str("</tbody></table></div>");
    }
    html.push_str("</section>");

    // Footer with standard bykyo links
    let _ = write!(
        html,
        r#"<footer>
  <div>{note}</div>
  <div class="footer-links">
    <a class="btn" href="{bmc}" rel="noopener noreferrer">{bmc_lbl}</a>
    <a class="btn btn-sec" href="{gh}" rel="noopener noreferrer">{gh_lbl}</a>
  </div>
</footer>
</div></body></html>"#,
        note = esc(s.footer_note),
        bmc = URL_BUY_ME_A_COFFEE,
        bmc_lbl = esc(s.btn_coffee),
        gh = URL_GITHUB_ISSUES,
        gh_lbl = esc(s.btn_feedback),
    );
    html
}

/// Automatically renders a local PDF technical service report from `html_path` to `pdf_path`.
/// Uses local Edge/Chrome headless when available for full Unicode + SVG fidelity, and
/// transparently falls back to the built-in pure-Rust PDF 1.4 generator so PDF output is guaranteed.
pub fn generate_pdf(html_path: &Path, pdf_path: &Path, report: &DiagnosticReport) -> bool {
    if try_browser_headless_pdf(html_path, pdf_path) {
        return true;
    }
    let pdf_bytes = build_fallback_pdf(report);
    fs::write(pdf_path, pdf_bytes).is_ok()
}

fn find_headless_browser() -> Option<PathBuf> {
    let candidates = [
        (
            "ProgramFiles(x86)",
            r"Microsoft\Edge\Application\msedge.exe",
        ),
        ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
        ("LOCALAPPDATA", r"Microsoft\Edge\Application\msedge.exe"),
        ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
        ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
        ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
    ];
    for (env_key, rel) in candidates {
        if let Some(base) = std::env::var_os(env_key) {
            let p = PathBuf::from(base).join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn try_browser_headless_pdf(html_path: &Path, pdf_path: &Path) -> bool {
    #[cfg(not(windows))]
    {
        let _ = (html_path, pdf_path);
        return false;
    }

    #[cfg(windows)]
    {
        let Some(browser) = find_headless_browser() else {
            return false;
        };
        let mut cmd = Command::new(browser);
        cmd.args([
            "--headless=new",
            "--disable-gpu",
            "--no-pdf-header-footer",
            "--disable-extensions",
            "--disable-sync",
            "--disable-background-networking",
            &format!("--print-to-pdf={}", pdf_path.display()),
        ])
        .arg(html_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);

        let Ok(mut child) = cmd.spawn() else {
            return false;
        };

        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return status.success() && fs::metadata(pdf_path).is_ok_and(|m| m.len() > 256);
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(80));
                }
                Err(_) => return false,
            }
        }
    }
}

/// Built-in pure-Rust PDF 1.4 technical service report generator (zero dependencies, always succeeds).
/// Produces a clean A4 service sheet with vector header banner, KPI tiles, thermal/fan mini-charts,
/// and structured diagnostic tables.
pub fn build_fallback_pdf(report: &DiagnosticReport) -> Vec<u8> {
    let lang = report.meta.lang;
    let s = i18n::strings(lang);

    let mut content = String::with_capacity(8192);
    // Page geometry: A4 = 595 x 842 pt
    // Dark bykyo header banner
    content.push_str("0.051 0.051 0.059 rg 0 770 595 72 re f\n");
    // Yellow accent bar
    content.push_str("1.0 0.867 0.0 rg 0 766 595 4 re f\n");

    pdf_text(
        &mut content,
        36.0,
        814.0,
        18.0,
        true,
        (1.0, 0.867, 0.0),
        "V-Control.  |  TECHNICAL SERVICE REPORT",
    );
    pdf_text(
        &mut content,
        36.0,
        794.0,
        10.0,
        false,
        (0.96, 0.96, 0.97),
        &format!(
            "ID: {}   |   {}   |   ANONYMIZED & LOCAL",
            report.meta.report_id, report.meta.generated_utc_str
        ),
    );
    pdf_text(
        &mut content,
        36.0,
        779.0,
        9.0,
        false,
        (0.75, 0.75, 0.80),
        &format!(
            "Model: {}  |  Board: {}  |  BIOS: {}  |  Power: {}  |  Mode: {}",
            report.meta.model,
            report.meta.board_id,
            report.meta.bios_version,
            report.meta.power_source,
            report.meta.active_mode
        ),
    );

    let mut y = 744.0f32;
    // Verdict box
    let (vr, vg, vb) = match report.overall_severity {
        Severity::Ok => (0.09, 0.55, 0.36),
        Severity::Info => (0.15, 0.39, 0.75),
        Severity::Warning => (0.78, 0.45, 0.04),
        Severity::Critical => (0.78, 0.16, 0.18),
    };
    let _ = writeln!(
        content,
        "{vr:.3} {vg:.3} {vb:.3} RG 1.2 w 36 {:.1} 523 44 re S",
        y - 34.0
    );
    pdf_text(
        &mut content,
        44.0,
        y - 10.0,
        11.5,
        true,
        (vr, vg, vb),
        &format!(
            "[{}] {}",
            severity_label(lang, report.overall_severity),
            verdict_title(lang, report.verdict)
        ),
    );
    pdf_text(
        &mut content,
        44.0,
        y - 25.0,
        8.5,
        false,
        (0.18, 0.18, 0.22),
        &truncate_ascii(verdict_guidance(lang, report.verdict), 108),
    );
    y -= 54.0;

    // KPI Row
    let kpis = [
        ("Hall Paired", report.total_hall_paired.to_string()),
        ("Display 4101", report.display_4101_count.to_string()),
        ("Sleep/Wake", report.sleep_wake_count.to_string()),
        ("Power Cuts", report.unexpected_power_count.to_string()),
        (
            "Peak CPU/GPU",
            format!(
                "{}/{}",
                fmt_opt_u32(report.thermal_perf.peak_cpu_c, "C"),
                fmt_opt_u32(report.thermal_perf.peak_gpu_c, "C")
            ),
        ),
        (
            "CPU GHz Drop",
            format!("{:.1}%", report.thermal_perf.perf_drop_pct),
        ),
    ];
    for (idx, (k, v)) in kpis.iter().enumerate() {
        let bx = 36.0 + idx as f32 * 88.5;
        let _ = writeln!(
            content,
            "0.95 0.95 0.96 rg {bx:.1} {:.1} 83 36 re f",
            y - 30.0
        );
        pdf_text(
            &mut content,
            bx + 6.0,
            y - 8.0,
            7.5,
            false,
            (0.35, 0.35, 0.40),
            k,
        );
        pdf_text(
            &mut content,
            bx + 6.0,
            y - 22.0,
            10.5,
            true,
            (0.07, 0.07, 0.09),
            v,
        );
    }
    y -= 50.0;

    // Section: Thermal & Performance + Fan Summary
    pdf_text(
        &mut content,
        36.0,
        y,
        11.0,
        true,
        (0.07, 0.07, 0.09),
        "1. Thermal, CPU GHz & Fan Deviation Summary",
    );
    y -= 14.0;
    let tp = &report.thermal_perf;
    let fd = &report.fan_dev;
    let summary_lines = [
        format!(
            "CPU GHz: Nominal {} | Avg {} | Min {} | Stability {:.1}% | Throttles: {} | Severe drops: {} | FW-37: {}",
            fmt_opt_ghz(tp.nominal_mhz),
            fmt_opt_ghz(tp.avg_mhz),
            fmt_opt_ghz(tp.min_mhz),
            tp.clock_stability_pct,
            tp.throttle_episodes,
            tp.severe_clock_drop_episodes,
            tp.fw_throttle_events_37
        ),
        format!(
            "Thermal: CPU Peak {} (Avg {}) | GPU Peak {} (Avg {}) | >=85C: {} | >=90C: {} | Overrides: {}",
            fmt_opt_u32(tp.peak_cpu_c, "C"),
            tp.avg_cpu_c.map(|v| format!("{v:.1}C")).unwrap_or_else(|| "-".into()),
            fmt_opt_u32(tp.peak_gpu_c, "C"),
            tp.avg_gpu_c.map(|v| format!("{v:.1}C")).unwrap_or_else(|| "-".into()),
            tp.samples_cpu_ge_85,
            tp.samples_cpu_ge_90,
            tp.thermal_override_hits
        ),
        format!(
            "Fans: F1 avg {} ({}-{}) | F2 avg {} ({}-{}) | Max L/R Diff: {} RPM | Target Dev: {:.1}% | Stalls: {} | Under: {}",
            fmt_opt_u32(fd.fan0_avg, ""),
            fmt_opt_u32(fd.fan0_min, ""),
            fmt_opt_u32(fd.fan0_max, ""),
            fmt_opt_u32(fd.fan1_avg, ""),
            fmt_opt_u32(fd.fan1_min, ""),
            fmt_opt_u32(fd.fan1_max, ""),
            fd.max_imbalance_rpm,
            fd.max_target_deviation_pct,
            fd.stall_count,
            fd.underspeed_count
        ),
    ];
    for line in &summary_lines {
        pdf_text(&mut content, 36.0, y, 8.5, false, (0.15, 0.15, 0.18), line);
        y -= 13.0;
    }

    // Mini vector chart of 5-minute black-box CPU temperature
    y -= 6.0;
    let chart_h = 72.0f32;
    let chart_y = y - chart_h;
    let _ = writeln!(
        content,
        "0.96 0.96 0.97 rg 36 {chart_y:.1} 523 {chart_h:.1} re f 0.80 0.80 0.84 RG 0.6 w 36 {chart_y:.1} 523 {chart_h:.1} re S"
    );
    pdf_text(
        &mut content,
        42.0,
        y - 10.0,
        8.0,
        true,
        (0.20, 0.20, 0.25),
        "5-Min Black-Box CPU Temp (C) & Fan Trace",
    );
    if report.live_blackbox.len() >= 2 {
        let n = report.live_blackbox.len();
        let mut first = true;
        content.push_str("0.85 0.55 0.0 RG 1.4 w ");
        for (i, p) in report.live_blackbox.iter().enumerate() {
            if let Some(c) = p.cpu_c {
                let px = 44.0 + (i as f32 / (n - 1) as f32) * 505.0;
                let py = chart_y + 8.0 + ((c.clamp(20, 105) - 20) as f32 / 85.0) * (chart_h - 24.0);
                if first {
                    let _ = write!(content, "{px:.1} {py:.1} m ");
                    first = false;
                } else {
                    let _ = write!(content, "{px:.1} {py:.1} l ");
                }
            }
        }
        if !first {
            content.push_str("S\n");
        }
    } else {
        pdf_text(
            &mut content,
            230.0,
            chart_y + 30.0,
            8.5,
            false,
            (0.45, 0.45, 0.50),
            "(Collecting live black-box samples)",
        );
    }
    y = chart_y - 18.0;

    // Section 2: Correlated Incidents
    pdf_text(
        &mut content,
        36.0,
        y,
        11.0,
        true,
        (0.07, 0.07, 0.09),
        "2. Correlated Hall / Display 4101 / Power Incidents",
    );
    y -= 14.0;
    if report.correlated.is_empty() {
        pdf_text(
            &mut content,
            36.0,
            y,
            8.5,
            false,
            (0.35, 0.35, 0.40),
            "No correlated anomalies detected.",
        );
        y -= 14.0;
    } else {
        for inc in report.correlated.iter().rev().take(10) {
            if y < 180.0 {
                break;
            }
            let line = format!(
                "{} | {:?} | Hall: {} <-> Win: {} ({:+}s) | CPU {} GPU {}",
                format_utc_short(inc.unix_ms),
                inc.category,
                inc.hall_event,
                inc.win_event,
                inc.delta_secs,
                fmt_opt_u32(inc.cpu_c, "C"),
                fmt_opt_u32(inc.gpu_c, "C")
            );
            pdf_text(
                &mut content,
                36.0,
                y,
                8.0,
                false,
                (0.15, 0.15, 0.18),
                &truncate_ascii(&line, 110),
            );
            y -= 12.0;
        }
    }
    y -= 8.0;

    // Section 3: Past Hall CSV Sessions
    if y > 130.0 {
        pdf_text(
            &mut content,
            36.0,
            y,
            11.0,
            true,
            (0.07, 0.07, 0.09),
            "3. Past Hall CSV Session Comparison",
        );
        y -= 14.0;
        if report.sessions.is_empty() {
            pdf_text(
                &mut content,
                36.0,
                y,
                8.5,
                false,
                (0.35, 0.35, 0.40),
                "No historical Hall CSV sessions found.",
            );
            y -= 14.0;
        } else {
            for row in report.sessions.iter().rev().take(8) {
                if y < 110.0 {
                    break;
                }
                let line = format!(
                    "{} | {:<7} | {:>4}s | Lid:{} Blk:{} Slp:{} Pair:{} | GHz:{}/{} | Peak:{}/{}",
                    row.date_label,
                    row.mode,
                    row.duration_secs,
                    row.lid_closures,
                    row.display_blackouts,
                    row.suspends,
                    row.paired_hall,
                    fmt_opt_ghz(row.cpu_mhz_avg),
                    fmt_opt_ghz(row.cpu_mhz_min),
                    fmt_opt_u32(row.cpu_c_peak, "C"),
                    fmt_opt_u32(row.gpu_c_peak, "C")
                );
                pdf_text(
                    &mut content,
                    36.0,
                    y,
                    8.0,
                    false,
                    (0.15, 0.15, 0.18),
                    &truncate_ascii(&line, 110),
                );
                y -= 12.0;
            }
        }
        y -= 8.0;
    }

    // Section 4: Monthly Comparison
    if y > 85.0 {
        pdf_text(
            &mut content,
            36.0,
            y,
            11.0,
            true,
            (0.07, 0.07, 0.09),
            "4. Monthly Comparison",
        );
        y -= 14.0;
        for m in report.monthly.iter().rev().take(6) {
            if y < 56.0 {
                break;
            }
            let line = format!(
                "{} | Sess:{} | Samples:{} | CPU Peak:{} | GHz:{} | Hall:{} | 4101:{} | PowerCut:{} | FanDev:{}",
                m.year_month,
                m.session_count,
                m.sample_count,
                fmt_opt_u32(m.peak_cpu_c, "C"),
                fmt_opt_ghz(m.avg_cpu_mhz),
                m.hall_paired_events,
                m.display_4101_events,
                m.unexpected_power_events,
                m.fan_deviation_events
            );
            pdf_text(
                &mut content,
                36.0,
                y,
                8.0,
                false,
                (0.15, 0.15, 0.18),
                &truncate_ascii(&line, 110),
            );
            y -= 12.0;
        }
    }

    // Footer
    content.push_str("0.85 0.85 0.88 RG 0.5 w 36 42 m 559 42 l S\n");
    pdf_text(
        &mut content,
        36.0,
        28.0,
        7.5,
        false,
        (0.40, 0.40, 0.45),
        &format!(
            "{} | {} | {}",
            truncate_ascii(s.footer_note, 60),
            URL_BUY_ME_A_COFFEE,
            URL_GITHUB_ISSUES
        ),
    );

    assemble_single_page_pdf(content.as_bytes())
}

fn pdf_text(
    out: &mut String,
    x: f32,
    y: f32,
    size: f32,
    bold: bool,
    rgb: (f32, f32, f32),
    text: &str,
) {
    let font = if bold { "/F2" } else { "/F1" };
    let safe = pdf_escape_ascii(text);
    let _ = writeln!(
        out,
        "BT {font} {size:.1} Tf {:.3} {:.3} {:.3} rg {x:.1} {y:.1} Td ({safe}) Tj ET",
        rgb.0, rgb.1, rgb.2
    );
}

fn truncate_ascii(s: &str, max_chars: usize) -> String {
    let translit = to_pdf_ascii(s);
    if translit.chars().count() <= max_chars {
        translit
    } else {
        let mut out: String = translit.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

/// Transliterates common Turkish/German/punctuation characters cleanly for standard Type1 Helvetica.
fn to_pdf_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'ğ' => out.push('g'),
            'Ğ' => out.push('G'),
            'ü' => out.push('u'),
            'Ü' => out.push('U'),
            'ş' => out.push('s'),
            'Ş' => out.push('S'),
            'ı' => out.push('i'),
            'İ' => out.push('I'),
            'ö' => out.push('o'),
            'Ö' => out.push('O'),
            'ç' => out.push('c'),
            'Ç' => out.push('C'),
            'ä' => out.push('a'),
            'Ä' => out.push('A'),
            'ß' => out.push_str("ss"),
            '°' => out.push(' '),
            '—' | '–' => out.push('-'),
            '·' => out.push('|'),
            '≥' => out.push_str(">="),
            '↔' => out.push_str("<->"),
            c if c.is_ascii() && !c.is_control() => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

fn pdf_escape_ascii(s: &str) -> String {
    let ascii = to_pdf_ascii(s);
    let mut out = String::with_capacity(ascii.len());
    for ch in ascii.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c => out.push(c),
        }
    }
    out
}

fn assemble_single_page_pdf(stream: &[u8]) -> Vec<u8> {
    let mut pdf = Vec::with_capacity(stream.len() + 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = [0usize; 7];

    offsets[1] = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets[2] = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    offsets[3] = pdf.len();
    pdf.extend_from_slice(
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>\nendobj\n",
    );

    offsets[4] = pdf.len();
    pdf.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );

    offsets[5] = pdf.len();
    pdf.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>\nendobj\n",
    );

    offsets[6] = pdf.len();
    let header = format!("6 0 obj\n<< /Length {} >>\nstream\n", stream.len());
    pdf.extend_from_slice(header.as_bytes());
    pdf.extend_from_slice(stream);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    let xref_pos = pdf.len();
    pdf.extend_from_slice(b"xref\n0 7\n0000000000 65535 f \n");
    for &off in &offsets[1..] {
        let entry = format!("{off:010} 00000 n \n");
        pdf.extend_from_slice(entry.as_bytes());
    }
    let trailer = format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n");
    pdf.extend_from_slice(trailer.as_bytes());
    pdf
}
