#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod app;
mod demo;
mod hall;
mod i18n;
mod icon;
mod ipc;
mod jump_list;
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
    let mut shutdown = false;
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
            "--shutdown" => shutdown = true,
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
        shutdown,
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

    if !config.demo_mode {
        if config.start_minimized
            && !config.shutdown
            && !win_util::lifecycle().is_ok_and(|s| !s.user_shutdown)
        {
            return;
        }
        jump_list::set_process_id();
    }
    let message = if config.shutdown {
        Some(win_util::WM_APP_SHUTDOWN_ALL)
    } else if config.start_minimized {
        None
    } else {
        Some(win_util::WM_APP_WAKE_INSTANCE)
    };
    let _guard = match SingleInstanceGuard::acquire(config.demo_mode, message) {
        Ok(Some(guard)) => guard,
        Ok(None) => return,
        Err(e) => {
            win_util::warning(Default::default(), &e);
            std::process::exit(1);
        }
    };
    if config.shutdown {
        if !config.demo_mode {
            let lang = settings::UiSettings::load().lang;
            if !ipc::shutdown_all(Default::default(), lang) {
                std::process::exit(1);
            }
        }
        return;
    }

    let code = app::run(config);
    if code != 0 {
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_is_explicit() {
        assert!(!parse_args(["vcontrol-ui".into()]).shutdown);
        let cfg = parse_args(["vcontrol-ui".into(), "--shutdown".into()]);
        assert!(cfg.shutdown);
        assert!(!cfg.demo_mode && !cfg.start_minimized);
    }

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
