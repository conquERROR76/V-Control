use super::*;
use crate::lab;
use std::time::{Duration, Instant};
impl AppWindow {
    pub(super) fn lab_action(&mut self, id: usize) {
        if self.state.busy || (self.state.demo_mode && !matches!(id, 0..=4 | 9 | 11 | 28)) {
            return;
        }
        let s = &mut self.state;
        let t = i18n::strings(s.lang());
        let res = (|| -> Result<(), String> {
            match id {
                0..=5 => {
                    self.tools.action(id, s);
                    s.switches[id] = self.tools.enabled(id);
                }
                28 => {
                    self.tools.action(6, s);
                    s.switches[6] = self.tools.enabled(6);
                }
                6 => self.recorder.report(s),
                7 | 8 => {
                    if s.hall.active.is_some()
                        || s.status.as_ref().is_some_and(|st| {
                            st.thermal_override
                                || !matches!(st.fans, FanSetting::Auto)
                                || matches!(
                                    st.mode,
                                    Some(ThermalMode::Performance | ThermalMode::Max)
                                )
                        })
                    {
                        return Err("Stop Hall / BIOS Auto".into());
                    }
                    if !lab::wizard(id == 8, s.lang()) {
                        return Err("UAC / vcontrol-service.exe".into());
                    }
                }
                9 => {
                    let st = s.status.as_ref().ok_or(t.offline_title)?;
                    let mut text = format!(
                        "{} · {} / BIOS {}\n\n",
                        st.model, st.board_id, st.bios_version
                    );
                    for f in Feature::ALL {
                        text.push_str(&format!(
                            "{}    {}\n",
                            i18n::feature_name(*f, s.lang()),
                            if st.features.contains(f) {
                                t.feature_verified
                            } else {
                                t.feature_locked
                            }
                        ));
                    }
                    let title = to_wide_null(&lab::label(s, id));
                    let body = to_wide_null(&text);
                    unsafe {
                        use windows::Win32::UI::WindowsAndMessaging::*;
                        MessageBoxW(
                            self.hwnd,
                            PCWSTR(body.as_ptr()),
                            PCWSTR(title.as_ptr()),
                            MB_OK,
                        );
                    }
                }
                10 | 11 | 13 => lab::export(s, id)?,
                12 => {
                    let ps = s.all_profiles();
                    let pos = ps
                        .iter()
                        .position(|p| p.name == lab::selected(s))
                        .unwrap_or(0);
                    s.settings.lab.selected = ps[(pos + 1) % ps.len()].name.clone();
                }
                14 => {
                    if let Some(path) = lab::pick_file(self.hwnd, false) {
                        lab::import(s, path)?;
                        s.set_toast_key(ToastKind::Success, ToastKey::ProfileSaved);
                    }
                }
                27=>{std::process::Command::new("explorer.exe").arg(lab::dir()?).spawn().map_err(|e|e.to_string())?;}
                25 => {
                    let mut p = s.find_profile(&lab::selected(s)).ok_or("Profile")?;
                    p.name = lab::unique(s, &format!("{} CPU", p.name));
                    p.gpu_power = None;
                    s.settings.lab.selected = p.name.clone();
                    s.settings.custom_profiles.push(p);
                    s.set_toast_key(ToastKind::Success, ToastKey::ProfileSaved);
                }
                26 => {
                    let body = s
                        .settings
                        .lab
                        .rules
                        .iter()
                        .map(|(path, name)| {
                            format!(
                                "{} → {}",
                                path.rsplit('\\').next().unwrap_or(path),
                                i18n::profile_label(name, s.lang())
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    let title = to_wide_null(&lab::label(s, id));
                    let body = to_wide_null(if body.is_empty() { "—" } else { &body });
                    unsafe {
                        use windows::Win32::UI::WindowsAndMessaging::*;
                        MessageBoxW(
                            self.hwnd,
                            PCWSTR(body.as_ptr()),
                            PCWSTR(title.as_ptr()),
                            MB_OK,
                        );
                    }
                }
                15 => {
                    if let Some(path) = lab::pick_file(self.hwnd, true) {
                        let key = path.to_string_lossy().to_lowercase();
                        if !key.ends_with(".exe") {
                            return Err("EXE".into());
                        }
                        let profile = lab::selected(s);
                        let value = if s.settings.lab.rules.get(&key) == Some(&profile) {
                            s.settings.lab.rules.remove(&key);
                            t.setting_disabled.into()
                        } else {
                            s.settings.lab.rules.insert(key, profile.clone());
                            profile
                        };
                        s.set_toast_raw(
                            ToastKind::Info,
                            format!(
                                "{} → {}",
                                path.file_name().unwrap_or_default().to_string_lossy(),
                                value
                            ),
                        );
                    }
                }
                _ => {
                    let c = &mut s.settings.lab;
                    match id {
                        16 => c.auto = !c.auto,
                        17 => c.night = (c.night + 1) % 5,
                        18 => c.single = (c.single + 1) % 5,
                        19 => c.double = (c.double + 1) % 5,
                        20 => c.thermal = !c.thermal,
                        21 => c.timeout = (c.timeout + 1) % 5,
                        22 => c.keep = !c.keep,
                        23 => c.battery = !c.battery,
                        24 => c.hold = (c.hold + 1) % 5,
                        _ => {}
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = res {
            s.set_toast_raw(ToastKind::Error, e);
        }
        if !self.state.demo_mode {
            self.persist_settings();
        }
        self.invalidate();
    }
    pub(super) fn omen_action(&mut self, n: u8) {
        self.automation.waiting = 0;
        let held = n >= 3
            && self
                .automation
                .pressed
                .take()
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(1100));
        let cfg = &self.state.settings.lab;
        let code = if held && cfg.hold != 0 {
            cfg.hold
        } else if n >= 2 && cfg.double != 0 {
            cfg.double
        } else if cfg.single != 0 {
            cfg.single
        } else {
            match self.state.settings.omen_key_action {
                crate::settings::OmenKeyAction::ToggleWindow => 0,
                crate::settings::OmenKeyAction::CycleProfile => 1,
                crate::settings::OmenKeyAction::LaunchCustom => 5,
            }
        };
        match code {
            1 => {
                let list: Vec<_> = self
                    .state
                    .all_profiles()
                    .into_iter()
                    .filter(|p| self.state.can_apply_profile(p))
                    .collect();
                if !list.is_empty() {
                    let next = list
                        .iter()
                        .position(|p| Some(&p.name) == self.state.active_profile.as_ref())
                        .map_or(0, |i| (i + 1) % list.len());
                    self.apply_profile_by_name(&list[next].name);
                } else {
                    self.show_from_tray();
                    self.dispatch_action(ActionId::SelectPage(Page::Profiles));
                }
            }
            2 => self.dispatch_action(ActionId::SetThermalMode(ThermalMode::Max)),
            3 => self.dispatch_action(ActionId::SetThermalMode(ThermalMode::Auto)),
            4 => {
                self.show_from_tray();
                self.dispatch_action(ActionId::SelectPage(Page::Lab));
            }
            5 => {
                let target = self.state.settings.omen_key_target.clone();
                if target.trim().is_empty() {
                    self.toggle_visibility();
                } else if let Err(err) = lab::launch_custom_target(&target) {
                    self.state.set_toast_raw(ToastKind::Error, err);
                    self.invalidate();
                }
            }
            _ => self.toggle_visibility(),
        }
    }
    pub(super) fn lab_tick(&mut self) {
        self.recorder.tick(&self.state);
        self.tools.tick(&self.state);
        self.state.switches = std::array::from_fn(|i| self.tools.enabled(i));
        if let Some(st) = &self.state.status {
            if !self.automation.checked && !st.board_id.is_empty() && !st.bios_version.is_empty() {
                let c = &mut self.state.settings.lab;
                self.state.bios_changed =
                    c.board == st.board_id && !c.bios.is_empty() && c.bios != st.bios_version;
                c.board = st.board_id.clone();
                c.bios = st.bios_version.clone();
                self.automation.checked = true;
                self.persist_settings();
                if self.state.bios_changed {
                    self.state
                        .set_toast_raw(ToastKind::Warning, lab::summary(&self.state));
                }
            }
        }
        if self.state.busy || self.state.hall.active.is_some() || !self.state.is_service_and_telemetry_ready() {
            return;
        }
        let cfg = &self.state.settings.lab;
        let is_night = lab::night(cfg.night);
        let desired = if is_night {
            Some("Quiet".to_owned())
        } else if cfg.auto {
            lab::foreground().and_then(|x| cfg.rules.get(&x).cloned())
        } else {
            None
        };
        if desired != self.automation.candidate {
            self.automation.candidate = desired;
        } else if desired != self.automation.last {
            let entering = self.automation.last.is_none();
            let target = if let Some(name) = &desired {
                if entering {
                    self.automation.previous = self.state.active_profile.clone();
                }
                Some(name.clone())
            } else if self.state.settings.auto_switch_power {
                Some(if matches!(self.state.power_source, PowerSource::Ac) {
                    self.state.settings.ac_profile_name.clone()
                } else {
                    self.state.settings.battery_profile_name.clone()
                })
            } else {
                self.automation.previous.take()
            };
            let leaving = self.automation.last.is_some() && desired.is_none();
            let applied = self.automation.last.as_ref() == self.state.active_profile.as_ref();
            self.automation.last = desired.clone();
            if !leaving || applied {
                if let Some(name) = target {
                    if self
                        .state
                        .find_profile(&name)
                        .is_some_and(|p| self.state.can_apply_profile(&p))
                    {
                        self.apply_profile_by_name(&name);
                    } else {
                        self.state.set_toast_raw(
                            ToastKind::Warning,
                            format!(
                                "{} · {}",
                                name,
                                i18n::strings(self.state.lang()).feature_locked
                            ),
                        );
                        self.automation.last = desired.clone();
                    }
                } else if leaving {
                    self.dispatch_action(ActionId::SetThermalMode(ThermalMode::Auto));
                }
            }
        }
        if self.state.busy || !self.state.feature_writable(Feature::Keyboard) {
            return;
        }
        let Some(k) = self.state.status.as_ref().and_then(|s| s.keyboard) else {
            return;
        };
        let cfg = &self.state.settings.lab;
        let active = cfg.keep || cfg.battery || cfg.thermal || cfg.timeout != 0 || is_night;
        let a = &mut self.automation;
        if !active && a.original.is_none() {
            return;
        }
        let original = *a.original.get_or_insert(k);
        let next = lab::lighting(&self.state, original);
        let age = a.sent_at.map_or(Duration::MAX, |t| t.elapsed());
        if age < Duration::from_secs(5) {
            return;
        }
        if (next != k && (a.sent != Some(next) || age >= Duration::from_secs(30)))
            || (cfg.keep && next.on && age >= Duration::from_secs(25))
        {
            a.sent = Some(next);
            a.sent_at = Some(Instant::now());
            self.state.busy = true;
            self.ipc.send(IpcCommand::RunAction {
                tag: ActionTag::SetKeyboard,
                request: Request::SetKeyboard { keyboard: next },
            });
        }
        if !active && k == original {
            a.original = None;
            a.sent = None;
        }
    }
}
