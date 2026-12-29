//! Offline, zero-dependency inline SVG chart generators for HTML and PDF reports.
//! Uses the bykyo dark-mode palette with high-contrast strokes that also print cleanly.

use std::fmt::Write as _;

use crate::i18n::Lang;

use super::i18n;
use super::model::{
    format_utc_hms, BlackBoxSample, FanDeviationAnalysis, MonthlyBucket, SessionComparisonRow,
};

const W: f32 = 860.0;
const H: f32 = 240.0;
const PAD_L: f32 = 52.0;
const PAD_R: f32 = 52.0;
const PAD_T: f32 = 34.0;
const PAD_B: f32 = 36.0;

pub fn svg_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn empty_svg(title: &str, msg: &str) -> String {
    format!(
        r##"<svg class="chart" viewBox="0 0 {W} 140" xmlns="http://www.w3.org/2000/svg" role="img">
<rect x="0" y="0" width="{W}" height="140" rx="10" fill="#141419" stroke="#282832"/>
<text x="20" y="30" fill="#F5F5F7" font-size="13" font-weight="600">{t}</text>
<text x="430" y="84" text-anchor="middle" fill="#A1A1AA" font-size="13">{m}</text>
</svg>"##,
        t = svg_escape(title),
        m = svg_escape(msg)
    )
}

/// 5-Minute Black-Box multi-series SVG chart: CPU °C, GPU °C, CPU GHz (right axis), and event markers.
pub fn render_blackbox_chart(samples: &[BlackBoxSample], lang: Lang) -> String {
    let s = i18n::strings(lang);
    if samples.is_empty() {
        return empty_svg(s.chart_blackbox_title, s.chart_no_data);
    }

    let plot_w = W - PAD_L - PAD_R;
    let plot_h = H - PAD_T - PAD_B;
    let n = samples.len();
    let x_for = |i: usize| -> f32 {
        if n <= 1 {
            PAD_L + plot_w * 0.5
        } else {
            PAD_L + (i as f32 / (n - 1) as f32) * plot_w
        }
    };
    let y_temp = |c: f32| -> f32 {
        let clamped = c.clamp(20.0, 105.0);
        PAD_T + plot_h * (1.0 - (clamped - 20.0) / 85.0)
    };
    let max_ghz = samples
        .iter()
        .filter_map(|p| p.cpu_mhz.map(|m| m as f32 / 1000.0))
        .fold(5.0f32, f32::max)
        .ceil()
        .max(4.0);
    let y_ghz = |g: f32| -> f32 {
        let clamped = g.clamp(0.0, max_ghz);
        PAD_T + plot_h * (1.0 - clamped / max_ghz)
    };

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg class="chart" viewBox="0 0 {W} {H}" xmlns="http://www.w3.org/2000/svg" role="img">
<rect x="0" y="0" width="{W}" height="{H}" rx="10" fill="#141419" stroke="#282832"/>
<text x="16" y="21" fill="#F5F5F7" font-size="12.5" font-weight="600">{title}</text>"##,
        title = svg_escape(s.chart_blackbox_title)
    );

    // Thermal warning zone (>= 88 °C)
    let warn_y = y_temp(88.0);
    let _ = write!(
        svg,
        r##"<rect x="{PAD_L:.1}" y="{PAD_T:.1}" width="{plot_w:.1}" height="{:.1}" fill="#F87171" fill-opacity="0.08"/>"##,
        (warn_y - PAD_T).max(0.0)
    );

    // Horizontal gridlines (30, 50, 70, 90 °C) + right-axis GHz labels
    for &t in &[30.0f32, 50.0, 70.0, 90.0] {
        let y = y_temp(t);
        let _ = write!(
            svg,
            r##"<line x1="{PAD_L:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#262630" stroke-width="1"/>
<text x="{:.1}" y="{:.1}" text-anchor="end" fill="#A1A1AA" font-size="10">{t:.0}°C</text>"##,
            PAD_L + plot_w,
            PAD_L - 6.0,
            y + 3.5
        );
    }
    for step in 0..=4 {
        let g = (max_ghz / 4.0) * step as f32;
        let y = y_ghz(g);
        let _ = write!(
            svg,
            r##"<text x="{:.1}" y="{:.1}" text-anchor="start" fill="#60A5FA" font-size="10">{g:.1}G</text>"##,
            PAD_L + plot_w + 6.0,
            y + 3.5
        );
    }

    // Event marker vertical lines
    for (i, sample) in samples.iter().enumerate() {
        if let Some(ev) = &sample.event {
            let x = x_for(i);
            let _ = write!(
                svg,
                r##"<line x1="{x:.1}" y1="{PAD_T:.1}" x2="{x:.1}" y2="{:.1}" stroke="#F59E0B" stroke-width="1.2" stroke-dasharray="3,3"/>
<text x="{:.1}" y="{:.1}" fill="#F59E0B" font-size="9">{}</text>"##,
                PAD_T + plot_h,
                (x + 3.0).min(W - PAD_R - 44.0),
                PAD_T + 11.0,
                svg_escape(ev)
            );
        }
    }

    // Build polylines
    let mut cpu_pts = String::new();
    let mut gpu_pts = String::new();
    let mut ghz_pts = String::new();
    for (i, p) in samples.iter().enumerate() {
        let x = x_for(i);
        if let Some(c) = p.cpu_c {
            let _ = write!(cpu_pts, "{x:.1},{:.1} ", y_temp(c as f32));
        }
        if let Some(g) = p.gpu_c {
            let _ = write!(gpu_pts, "{x:.1},{:.1} ", y_temp(g as f32));
        }
        if let Some(m) = p.cpu_mhz {
            let _ = write!(ghz_pts, "{x:.1},{:.1} ", y_ghz(m as f32 / 1000.0));
        }
    }

    if !gpu_pts.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#34D399" stroke-width="2" points="{gpu_pts}"/>"##
        );
    }
    if !ghz_pts.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#60A5FA" stroke-width="1.8" stroke-dasharray="5,3" points="{ghz_pts}"/>"##
        );
    }
    if !cpu_pts.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#FFDD00" stroke-width="2.3" points="{cpu_pts}"/>"##
        );
    }

    // X-axis start / mid / end UTC timestamps
    let labels = [0usize, n / 2, n - 1];
    for &idx in &labels {
        let x = x_for(idx);
        let anchor = if idx == 0 {
            "start"
        } else if idx == n - 1 {
            "end"
        } else {
            "middle"
        };
        let _ = write!(
            svg,
            r##"<text x="{x:.1}" y="{:.1}" text-anchor="{anchor}" fill="#A1A1AA" font-size="10">{}</text>"##,
            H - 12.0,
            format_utc_hms(samples[idx].unix_ms)
        );
    }

    // Legend top-right
    let _ = write!(
        svg,
        r##"<g font-size="10.5" fill="#D4D4DC">
<rect x="500" y="12" width="10" height="3" fill="#FFDD00"/><text x="514" y="17">{l_cpu}</text>
<rect x="585" y="12" width="10" height="3" fill="#34D399"/><text x="599" y="17">{l_gpu}</text>
<rect x="670" y="12" width="10" height="3" fill="#60A5FA"/><text x="684" y="17">{l_ghz}</text>
<rect x="758" y="12" width="10" height="3" fill="#F59E0B"/><text x="772" y="17">{l_ev}</text>
</g></svg>"##,
        l_cpu = svg_escape(s.legend_cpu_c),
        l_gpu = svg_escape(s.legend_gpu_c),
        l_ghz = svg_escape(s.legend_cpu_ghz),
        l_ev = svg_escape(s.legend_events),
    );
    svg
}

/// Fan RPM & expected-curve deviation SVG chart.
pub fn render_fan_chart(
    samples: &[BlackBoxSample],
    fan_dev: &FanDeviationAnalysis,
    lang: Lang,
) -> String {
    let s = i18n::strings(lang);
    let fan_points: Vec<&BlackBoxSample> = samples
        .iter()
        .filter(|p| p.fan0_rpm.is_some() || p.fan1_rpm.is_some())
        .collect();
    if fan_points.is_empty() {
        return empty_svg(s.chart_fan_title, s.chart_no_data);
    }

    let plot_w = W - PAD_L - PAD_R;
    let plot_h = H - PAD_T - PAD_B;
    let n = fan_points.len();
    let max_rpm = fan_points
        .iter()
        .flat_map(|p| [p.fan0_rpm, p.fan1_rpm, p.expected_fan0_rpm])
        .flatten()
        .max()
        .unwrap_or(5500)
        .max(4000) as f32;
    let ceil_rpm = ((max_rpm / 1000.0).ceil() * 1000.0).max(5000.0);

    let x_for = |i: usize| -> f32 {
        if n <= 1 {
            PAD_L + plot_w * 0.5
        } else {
            PAD_L + (i as f32 / (n - 1) as f32) * plot_w
        }
    };
    let y_rpm = |rpm: f32| -> f32 {
        let clamped = rpm.clamp(0.0, ceil_rpm);
        PAD_T + plot_h * (1.0 - clamped / ceil_rpm)
    };

    let mut svg = String::with_capacity(3072);
    let _ = write!(
        svg,
        r##"<svg class="chart" viewBox="0 0 {W} {H}" xmlns="http://www.w3.org/2000/svg" role="img">
<rect x="0" y="0" width="{W}" height="{H}" rx="10" fill="#141419" stroke="#282832"/>
<text x="16" y="21" fill="#F5F5F7" font-size="12.5" font-weight="600">{title}</text>"##,
        title = svg_escape(s.chart_fan_title)
    );

    for step in 0..=4 {
        let rpm = (ceil_rpm / 4.0) * step as f32;
        let y = y_rpm(rpm);
        let _ = write!(
            svg,
            r##"<line x1="{PAD_L:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#262630" stroke-width="1"/>
<text x="{:.1}" y="{:.1}" text-anchor="end" fill="#A1A1AA" font-size="10">{rpm:.0}</text>"##,
            PAD_L + plot_w,
            PAD_L - 6.0,
            y + 3.5
        );
    }

    let mut f0_pts = String::new();
    let mut f1_pts = String::new();
    let mut exp_pts = String::new();
    for (i, p) in fan_points.iter().enumerate() {
        let x = x_for(i);
        if let Some(r) = p.fan0_rpm {
            let _ = write!(f0_pts, "{x:.1},{:.1} ", y_rpm(r as f32));
        }
        if let Some(r) = p.fan1_rpm {
            let _ = write!(f1_pts, "{x:.1},{:.1} ", y_rpm(r as f32));
        }
        if let Some(r) = p.expected_fan0_rpm.or(p.expected_fan1_rpm) {
            let _ = write!(exp_pts, "{x:.1},{:.1} ", y_rpm(r as f32));
        }
    }

    if !exp_pts.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#A1A1AA" stroke-width="1.5" stroke-dasharray="4,4" points="{exp_pts}"/>"##
        );
    }
    if !f1_pts.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#38BDF8" stroke-width="2" points="{f1_pts}"/>"##
        );
    }
    if !f0_pts.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#FFDD00" stroke-width="2.2" points="{f0_pts}"/>"##
        );
    }

    // Highlight anomaly points in red
    for anom in &fan_dev.anomalies {
        if let Some((idx, _)) = fan_points
            .iter()
            .enumerate()
            .find(|(_, p)| p.unix_ms == anom.unix_ms)
        {
            let x = x_for(idx);
            let y = y_rpm(anom.fan0_rpm.min(anom.fan1_rpm) as f32);
            let _ = write!(
                svg,
                r##"<circle cx="{x:.1}" cy="{y:.1}" r="4.2" fill="#F87171" stroke="#0D0D0F" stroke-width="1"/>"##
            );
        }
    }

    let _ = write!(
        svg,
        r##"<text x="{PAD_L:.1}" y="{:.1}" fill="#A1A1AA" font-size="10">{}</text>
<text x="{:.1}" y="{:.1}" text-anchor="end" fill="#A1A1AA" font-size="10">{}</text>
<g font-size="10.5" fill="#D4D4DC">
<rect x="520" y="12" width="10" height="3" fill="#FFDD00"/><text x="534" y="17">{l1}</text>
<rect x="630" y="12" width="10" height="3" fill="#38BDF8"/><text x="644" y="17">{l2}</text>
<rect x="740" y="12" width="10" height="3" fill="#A1A1AA"/><text x="754" y="17">{le}</text>
</g></svg>"##,
        H - 12.0,
        format_utc_hms(fan_points[0].unix_ms),
        PAD_L + plot_w,
        H - 12.0,
        format_utc_hms(fan_points[n - 1].unix_ms),
        l1 = svg_escape(s.legend_fan1),
        l2 = svg_escape(s.legend_fan2),
        le = svg_escape(s.legend_expected),
    );
    svg
}

/// Past Hall CSV session comparison grouped bar + line SVG chart.
pub fn render_sessions_chart(sessions: &[SessionComparisonRow], lang: Lang) -> String {
    let s = i18n::strings(lang);
    if sessions.is_empty() {
        return empty_svg(s.chart_sessions_title, s.chart_no_data);
    }

    let shown = if sessions.len() > 14 {
        &sessions[sessions.len() - 14..]
    } else {
        sessions
    };
    let n = shown.len();
    let plot_w = W - PAD_L - PAD_R;
    let plot_h = H - PAD_T - PAD_B;
    let slot_w = plot_w / n as f32;
    let bar_w = (slot_w * 0.42).clamp(10.0, 34.0);

    let mut svg = String::with_capacity(3072);
    let _ = write!(
        svg,
        r##"<svg class="chart" viewBox="0 0 {W} {H}" xmlns="http://www.w3.org/2000/svg" role="img">
<rect x="0" y="0" width="{W}" height="{H}" rx="10" fill="#141419" stroke="#282832"/>
<text x="16" y="21" fill="#F5F5F7" font-size="12.5" font-weight="600">{title}</text>"##,
        title = svg_escape(s.chart_sessions_title)
    );

    let y_temp = |c: f32| PAD_T + plot_h * (1.0 - (c.clamp(0.0, 105.0) / 105.0));
    let y_ghz = |g: f32| PAD_T + plot_h * (1.0 - (g.clamp(0.0, 6.0) / 6.0));

    for &t in &[25.0f32, 50.0, 75.0, 100.0] {
        let y = y_temp(t);
        let _ = write!(
            svg,
            r##"<line x1="{PAD_L:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#262630"/>
<text x="{:.1}" y="{:.1}" text-anchor="end" fill="#A1A1AA" font-size="10">{t:.0}°C</text>"##,
            PAD_L + plot_w,
            PAD_L - 6.0,
            y + 3.5
        );
    }

    let mut ghz_line = String::new();
    for (i, row) in shown.iter().enumerate() {
        let cx = PAD_L + slot_w * (i as f32 + 0.5);
        let temp = row.cpu_c_peak.unwrap_or(0) as f32;
        let bar_y = y_temp(temp);
        let bar_h = (PAD_T + plot_h - bar_y).max(2.0);
        let fill = if row.paired_hall > 0 {
            "#F87171"
        } else if temp >= 90.0 {
            "#F59E0B"
        } else {
            "#FFDD00"
        };
        let _ = write!(
            svg,
            r##"<rect x="{:.1}" y="{bar_y:.1}" width="{bar_w:.1}" height="{bar_h:.1}" rx="3" fill="{fill}" fill-opacity="0.82"/>"##,
            cx - bar_w * 0.5
        );

        if let Some(mhz) = row.cpu_mhz_avg {
            let gy = y_ghz(mhz as f32 / 1000.0);
            let _ = write!(ghz_line, "{cx:.1},{gy:.1} ");
            let _ = write!(
                svg,
                r##"<circle cx="{cx:.1}" cy="{gy:.1}" r="3.5" fill="#60A5FA" stroke="#0D0D0F" stroke-width="1"/>"##
            );
        }

        let short_lbl = row.date_label.get(5..10).unwrap_or(&row.mode);
        let _ = write!(
            svg,
            r##"<text x="{cx:.1}" y="{:.1}" text-anchor="middle" fill="#A1A1AA" font-size="9.5">{}</text>"##,
            H - 12.0,
            svg_escape(short_lbl)
        );
    }

    if !ghz_line.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#60A5FA" stroke-width="2" points="{ghz_line}"/>"##
        );
    }

    let _ = write!(
        svg,
        r##"<g font-size="10.5" fill="#D4D4DC">
<rect x="610" y="12" width="10" height="8" rx="2" fill="#FFDD00"/><text x="624" y="19">{lc}</text>
<rect x="705" y="12" width="10" height="3" fill="#60A5FA"/><text x="719" y="17">{lg}</text>
<rect x="790" y="12" width="10" height="8" rx="2" fill="#F87171"/><text x="804" y="19">Hall</text>
</g></svg>"##,
        lc = svg_escape(s.legend_cpu_c),
        lg = svg_escape(s.legend_cpu_ghz),
    );
    svg
}

/// Monthly comparison trend SVG chart across `YYYY-MM` buckets.
pub fn render_monthly_chart(months: &[MonthlyBucket], lang: Lang) -> String {
    let s = i18n::strings(lang);
    if months.is_empty() {
        return empty_svg(s.chart_monthly_title, s.chart_no_data);
    }

    let shown = if months.len() > 12 {
        &months[months.len() - 12..]
    } else {
        months
    };
    let n = shown.len();
    let plot_w = W - PAD_L - PAD_R;
    let plot_h = H - PAD_T - PAD_B;
    let slot_w = plot_w / n as f32;
    let bar_w = (slot_w * 0.28).clamp(8.0, 26.0);

    let y_temp = |c: f32| PAD_T + plot_h * (1.0 - (c.clamp(0.0, 105.0) / 105.0));
    let max_inc = shown
        .iter()
        .map(|m| {
            m.hall_paired_events
                + m.display_4101_events
                + m.unexpected_power_events
                + m.fan_deviation_events
        })
        .max()
        .unwrap_or(5)
        .max(5) as f32;
    let y_inc = |v: f32| PAD_T + plot_h * (1.0 - (v.clamp(0.0, max_inc) / max_inc));

    let mut svg = String::with_capacity(3072);
    let _ = write!(
        svg,
        r##"<svg class="chart" viewBox="0 0 {W} {H}" xmlns="http://www.w3.org/2000/svg" role="img">
<rect x="0" y="0" width="{W}" height="{H}" rx="10" fill="#141419" stroke="#282832"/>
<text x="16" y="21" fill="#F5F5F7" font-size="12.5" font-weight="600">{title}</text>"##,
        title = svg_escape(s.chart_monthly_title)
    );

    for &t in &[25.0f32, 50.0, 75.0, 100.0] {
        let y = y_temp(t);
        let _ = write!(
            svg,
            r##"<line x1="{PAD_L:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#262630"/>
<text x="{:.1}" y="{:.1}" text-anchor="end" fill="#A1A1AA" font-size="10">{t:.0}°C</text>"##,
            PAD_L + plot_w,
            PAD_L - 6.0,
            y + 3.5
        );
    }

    let mut inc_pts = String::new();
    for (i, m) in shown.iter().enumerate() {
        let cx = PAD_L + slot_w * (i as f32 + 0.5);
        let cpu = m.avg_cpu_c.unwrap_or(0.0);
        let gpu = m.avg_gpu_c.unwrap_or(0.0);
        let cy = y_temp(cpu);
        let gy = y_temp(gpu);

        let _ = write!(
            svg,
            r##"<rect x="{:.1}" y="{cy:.1}" width="{bar_w:.1}" height="{:.1}" rx="2.5" fill="#FFDD00" fill-opacity="0.88"/>
<rect x="{:.1}" y="{gy:.1}" width="{bar_w:.1}" height="{:.1}" rx="2.5" fill="#34D399" fill-opacity="0.78"/>"##,
            cx - bar_w - 2.0,
            (PAD_T + plot_h - cy).max(2.0),
            cx + 2.0,
            (PAD_T + plot_h - gy).max(2.0)
        );

        let inc = (m.hall_paired_events
            + m.display_4101_events
            + m.unexpected_power_events
            + m.fan_deviation_events) as f32;
        let iy = y_inc(inc);
        let _ = write!(inc_pts, "{cx:.1},{iy:.1} ");
        let _ = write!(
            svg,
            r##"<circle cx="{cx:.1}" cy="{iy:.1}" r="3.5" fill="#F87171" stroke="#0D0D0F" stroke-width="1"/>
<text x="{cx:.1}" y="{:.1}" text-anchor="middle" fill="#A1A1AA" font-size="10">{}</text>"##,
            H - 12.0,
            svg_escape(&m.year_month)
        );
    }

    if !inc_pts.is_empty() {
        let _ = write!(
            svg,
            r##"<polyline fill="none" stroke="#F87171" stroke-width="2" points="{inc_pts}"/>"##
        );
    }

    let _ = write!(
        svg,
        r##"<g font-size="10.5" fill="#D4D4DC">
<rect x="570" y="12" width="10" height="8" rx="2" fill="#FFDD00"/><text x="584" y="19">{lc}</text>
<rect x="665" y="12" width="10" height="8" rx="2" fill="#34D399"/><text x="679" y="19">{lg}</text>
<rect x="760" y="12" width="10" height="3" fill="#F87171"/><text x="774" y="17">{li}</text>
</g></svg>"##,
        lc = svg_escape(s.legend_cpu_c),
        lg = svg_escape(s.legend_gpu_c),
        li = svg_escape(s.legend_incidents),
    );
    svg
}
