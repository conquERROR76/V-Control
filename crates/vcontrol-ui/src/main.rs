#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod app;
mod demo;
mod hall;
mod i18n;
mod icon;
mod ipc;
mod lab;
mod layout;
mod omen_key;
mod power_tools;
mod render;
mod settings;
mod state;
mod theme;
mod tray;
mod update;
mod win_util;

use app::LaunchConfig;
use i18n::Lang;
use settings::{TrayMode, TrayTempDisplay};
use state::{FanModeTab, Page};
use win_util::SingleInstanceGuard;

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> LaunchConfig {
    let mut demo_mode = false;
    let mut start_minimized = false;
    let mut initial_lang = None;
    let mut initial_page = None;
    let mut initial_tray_mode = None;
    let mut initial_tray_temp = None;
    let mut initial_fan_tab = None;
    let mut demo_override = false;
    let mut demo_locked = false;

    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--demo" => demo_mode = true,
            "--minimized" | "--tray" => start_minimized = true,
            "--demo-override" => demo_override = true,
            "--demo-locked" => demo_locked = true,
            "--lang" => {
                if let Some(val) = iter.next() {
                    initial_lang = Lang::ALL
                        .into_iter()
                        .find(|l| val.eq_ignore_ascii_case(l.code()));
                }
            }
            "--page" => {
                if let Some(val) = iter.next() {
                    initial_page = Page::from_cli(&val);
                }
            }
            "--tray-mode" => {
                if let Some(val) = iter.next() {
                    if val.eq_ignore_ascii_case("two") {
                        initial_tray_mode = Some(TrayMode::TwoFans);
                    } else if val.eq_ignore_ascii_case("single") {
                        initial_tray_mode = Some(TrayMode::SingleLogo);
                    }
                }
            }
            "--tray-temp" => {
                if let Some(val) = iter.next() {
                    if val.eq_ignore_ascii_case("cpu") {
                        initial_tray_temp = Some(TrayTempDisplay::Cpu);
                    } else if val.eq_ignore_ascii_case("gpu") {
                        initial_tray_temp = Some(TrayTempDisplay::Gpu);
                    } else if val.eq_ignore_ascii_case("off") {
                        initial_tray_temp = Some(TrayTempDisplay::Off);
                    }
                }
            }
            "--fan-mode" => {
                if let Some(val) = iter.next() {
                    initial_fan_tab = match val.to_ascii_lowercase().as_str() {
                        "auto" => Some(FanModeTab::Auto),
                        "max" => Some(FanModeTab::Max),
                        "manual" => Some(FanModeTab::Manual),
                        "curve" => Some(FanModeTab::Curve),
                        _ => None,
                    };
                }
            }
            _ => {}
        }
    }

    LaunchConfig {
        demo_mode,
        start_minimized,
        initial_lang,
        initial_page,
        initial_tray_mode,
        initial_tray_temp,
        initial_fan_tab,
        demo_override,
        demo_locked,
    }
}

fn main() {
    let config = parse_args(std::env::args());

    // Enforce single instance (wakes existing window if already running).
    let Some(_guard) = SingleInstanceGuard::acquire(config.demo_mode) else {
        return;
    };

    let code = app::run(config);
    if code != 0 {
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_flag_parsing() {
        let cfg = parse_args(["vcontrol-ui".into()]);
        assert!(!cfg.demo_mode);
        assert!(!cfg.start_minimized);
        assert_eq!(cfg.initial_lang, None);
        for lang in Lang::ALL {
            let cfg = parse_args([
                "vcontrol-ui".into(),
                "--lang".into(),
                lang.code().to_ascii_lowercase(),
            ]);
            assert_eq!(cfg.initial_lang, Some(lang));
        }
        assert_eq!(cfg.initial_page, None);

        let cfg = parse_args([
            "vcontrol-ui".into(),
            "--demo".into(),
            "--minimized".into(),
            "--lang".into(),
            "en".into(),
            "--page".into(),
            "fans".into(),
            "--tray-mode".into(),
            "two".into(),
            "--tray-temp".into(),
            "cpu".into(),
            "--fan-mode".into(),
            "curve".into(),
            "--demo-override".into(),
        ]);
        assert!(cfg.demo_mode);
        assert!(cfg.start_minimized);
        assert_eq!(cfg.initial_lang, Some(Lang::En));
        assert_eq!(cfg.initial_page, Some(Page::Fans));
        assert_eq!(cfg.initial_tray_mode, Some(TrayMode::TwoFans));
        assert_eq!(cfg.initial_tray_temp, Some(TrayTempDisplay::Cpu));
        assert_eq!(cfg.initial_fan_tab, Some(FanModeTab::Curve));
        assert!(cfg.demo_override);
    }
}
