//! Optional power-source automation:
//! - Display refresh rate: 60 Hz on Battery, maximum supported Hz on AC.
//! - CPU Turbo Boost (`PERFBOOSTMODE`): Disabled (0) on Battery, restored/Aggressive on AC.
//!
//! Safety invariants:
//! - Pauses automatically while any Hall diagnostic test is running (`state.hall.active.is_some()`).
//! - Captures original baseline BEFORE first change and restores on disable or `Drop` (exit).
//! - Display refresh changes are tested with `CDS_TEST` first and applied dynamically without
//!   `CDS_UPDATEREGISTRY`.
//! - Never modifies real OS settings when `state.demo_mode` is `true`.

use crate::state::AppState;
use crate::win_util::PowerSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayModeInfo {
    pub width: u32,
    pub height: u32,
    pub bpp: u32,
    pub hz: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoostSnapshot {
    pub scheme_guid: [u8; 16],
    pub ac_index: u32,
    pub dc_index: u32,
}

pub trait DisplayBackend {
    fn current_mode(&self) -> Option<DisplayModeInfo>;
    fn supported_hz(&self, width: u32, height: u32, bpp: u32) -> Vec<u32>;
    fn set_hz(&self, mode: DisplayModeInfo, target_hz: u32) -> Result<(), String>;
}

pub trait BoostBackend {
    fn read_active_boost(&self) -> Option<BoostSnapshot>;
    fn write_ac_boost(&self, scheme_guid: [u8; 16], index: u32) -> Result<(), String>;
    fn write_dc_boost(&self, scheme_guid: [u8; 16], index: u32) -> Result<(), String>;
}

#[derive(Default)]
pub struct WinDisplayBackend;

#[derive(Default)]
pub struct WinBoostBackend;

/// Picks the desired refresh rate from available modes for the current power source.
pub fn choose_target_hz(supported: &[u32], on_ac: bool) -> Option<u32> {
    if supported.is_empty() {
        return None;
    }
    if on_ac {
        supported.iter().copied().max()
    } else if supported.contains(&60) {
        Some(60)
    } else {
        supported
            .iter()
            .copied()
            .filter(|&hz| (48..=60).contains(&hz))
            .min()
    }
}

/// Picks target AC and DC `PERFBOOSTMODE` indices.
/// Windows `PERFBOOSTMODE`: 0 = Disabled, 1 = Enabled, 2 = Aggressive.
pub fn choose_boost_target(orig: BoostSnapshot, on_ac: bool) -> (bool, u32) {
    if on_ac {
        let ac_val = if orig.ac_index == 0 { 2 } else { orig.ac_index };
        (true, ac_val)
    } else {
        (false, 0)
    }
}

#[derive(Default)]
pub struct AutomationState {
    hz_enabled: bool,
    hz_demo: bool,
    hz_original: Option<DisplayModeInfo>,
    hz_last_applied: Option<u32>,

    boost_enabled: bool,
    boost_demo: bool,
    boost_original: Option<BoostSnapshot>,
    boost_last_on_ac: Option<bool>,
}

impl AutomationState {
    pub fn hz_enabled(&self) -> bool {
        self.hz_enabled
    }

    pub fn boost_enabled(&self) -> bool {
        self.boost_enabled
    }

    pub fn toggle_hz(&mut self, state: &AppState) {
        self.toggle_hz_with(state, &WinDisplayBackend);
    }

    pub fn toggle_cpu_boost(&mut self, state: &AppState) {
        self.toggle_cpu_boost_with(state, &WinBoostBackend);
    }

    pub fn tick(&mut self, state: &AppState, power: PowerSource) {
        self.tick_with(state, power, &WinDisplayBackend, &WinBoostBackend);
    }

    pub fn restore_all(&mut self) {
        self.restore_hz_with(&WinDisplayBackend);
        self.restore_boost_with(&WinBoostBackend);
    }

    pub fn toggle_hz_with<D: DisplayBackend>(&mut self, state: &AppState, display: &D) {
        if self.hz_enabled {
            self.hz_enabled = false;
            self.restore_hz_with(display);
            self.hz_demo = false;
        } else {
            self.hz_enabled = true;
            self.hz_demo = state.demo_mode;
            if state.hall.active.is_none() {
                self.apply_hz_with(state.demo_mode, state.power_source, display);
            }
        }
    }

    pub fn toggle_cpu_boost_with<B: BoostBackend>(&mut self, state: &AppState, boost: &B) {
        if self.boost_enabled {
            self.boost_enabled = false;
            self.restore_boost_with(boost);
            self.boost_demo = false;
        } else {
            self.boost_enabled = true;
            self.boost_demo = state.demo_mode;
            if state.hall.active.is_none() {
                self.apply_boost_with(state.demo_mode, state.power_source, boost);
            }
        }
    }

    pub fn tick_with<D: DisplayBackend, B: BoostBackend>(
        &mut self,
        state: &AppState,
        power: PowerSource,
        display: &D,
        boost: &B,
    ) {
        // Strictly pause both automations while any Hall diagnostic test is running
        // (avoids display flickers during Observe/Cycle and CPU frequency distortion during Cpu).
        if state.hall.active.is_some() {
            return;
        }
        if self.hz_enabled {
            self.apply_hz_with(state.demo_mode, power, display);
        }
        if self.boost_enabled {
            self.apply_boost_with(state.demo_mode, power, boost);
        }
    }

    fn apply_hz_with<D: DisplayBackend>(
        &mut self,
        demo_mode: bool,
        power: PowerSource,
        display: &D,
    ) {
        let on_ac = match power {
            PowerSource::Ac => true,
            PowerSource::Battery(_) => false,
            PowerSource::Unknown => return,
        };
        if demo_mode {
            self.hz_last_applied = Some(if on_ac { 144 } else { 60 });
            return;
        }

        let Some(cur) = display.current_mode() else {
            return;
        };
        if self.hz_original.is_none() {
            self.hz_original = Some(cur);
        }
        let supported = display.supported_hz(cur.width, cur.height, cur.bpp);
        let Some(target_hz) = choose_target_hz(&supported, on_ac) else {
            return;
        };
        if cur.hz == target_hz || self.hz_last_applied == Some(target_hz) {
            self.hz_last_applied = Some(cur.hz);
            return;
        }
        if display.set_hz(cur, target_hz).is_ok() {
            self.hz_last_applied = Some(target_hz);
        }
    }

    fn restore_hz_with<D: DisplayBackend>(&mut self, display: &D) {
        let orig = self.hz_original.take();
        let last = self.hz_last_applied.take();
        if self.hz_demo {
            return;
        }
        if let Some(orig_mode) = orig {
            if last != Some(orig_mode.hz) {
                if let Some(cur) = display.current_mode() {
                    if cur.hz != orig_mode.hz {
                        let _ = display.set_hz(cur, orig_mode.hz);
                    }
                }
            }
        }
    }

    fn apply_boost_with<B: BoostBackend>(
        &mut self,
        demo_mode: bool,
        power: PowerSource,
        boost: &B,
    ) {
        let on_ac = match power {
            PowerSource::Ac => true,
            PowerSource::Battery(_) => false,
            PowerSource::Unknown => return,
        };
        if self.boost_last_on_ac == Some(on_ac) {
            return;
        }
        if demo_mode {
            self.boost_last_on_ac = Some(on_ac);
            return;
        }

        if self.boost_original.is_none() {
            let Some(snap) = boost.read_active_boost() else {
                return;
            };
            self.boost_original = Some(snap);
        }
        let Some(orig) = self.boost_original else {
            return;
        };
        let (is_ac, target_idx) = choose_boost_target(orig, on_ac);
        let res = if is_ac {
            boost.write_ac_boost(orig.scheme_guid, target_idx)
        } else {
            boost.write_dc_boost(orig.scheme_guid, target_idx)
        };
        if res.is_ok() {
            self.boost_last_on_ac = Some(on_ac);
        }
    }

    fn restore_boost_with<B: BoostBackend>(&mut self, boost: &B) {
        let orig = self.boost_original.take();
        self.boost_last_on_ac = None;
        if self.boost_demo {
            return;
        }
        if let Some(snap) = orig {
            let _ = boost.write_ac_boost(snap.scheme_guid, snap.ac_index);
            let _ = boost.write_dc_boost(snap.scheme_guid, snap.dc_index);
        }
    }
}

impl Drop for AutomationState {
    fn drop(&mut self) {
        self.restore_all();
    }
}

#[cfg(windows)]
impl DisplayBackend for WinDisplayBackend {
    fn current_mode(&self) -> Option<DisplayModeInfo> {
        use windows::core::PCWSTR;
        use windows::Win32::Graphics::Gdi::{
            EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
        };

        unsafe {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool()
                && dm.dmPelsWidth > 0
                && dm.dmPelsHeight > 0
                && dm.dmDisplayFrequency > 0
            {
                Some(DisplayModeInfo {
                    width: dm.dmPelsWidth,
                    height: dm.dmPelsHeight,
                    bpp: dm.dmBitsPerPel,
                    hz: dm.dmDisplayFrequency,
                })
            } else {
                None
            }
        }
    }

    fn supported_hz(&self, width: u32, height: u32, bpp: u32) -> Vec<u32> {
        use windows::core::PCWSTR;
        use windows::Win32::Graphics::Gdi::{
            EnumDisplaySettingsW, DEVMODEW, ENUM_DISPLAY_SETTINGS_MODE,
        };

        let mut list = Vec::new();
        unsafe {
            let mut idx = 0u32;
            loop {
                let mut dm = DEVMODEW {
                    dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                    ..Default::default()
                };
                if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_DISPLAY_SETTINGS_MODE(idx), &mut dm)
                    .as_bool()
                {
                    break;
                }
                idx += 1;
                if dm.dmPelsWidth == width
                    && dm.dmPelsHeight == height
                    && dm.dmBitsPerPel == bpp
                    && dm.dmDisplayFrequency >= 40
                    && !list.contains(&dm.dmDisplayFrequency)
                {
                    list.push(dm.dmDisplayFrequency);
                }
            }
        }
        list.sort_unstable();
        list
    }

    fn set_hz(&self, mode: DisplayModeInfo, target_hz: u32) -> Result<(), String> {
        use windows::core::PCWSTR;
        use windows::Win32::Graphics::Gdi::{
            ChangeDisplaySettingsExW, EnumDisplaySettingsW, CDS_TEST, CDS_TYPE, DEVMODEW,
            DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS,
        };

        unsafe {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if !EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
                return Err("EnumDisplaySettingsW failed".into());
            }
            if dm.dmPelsWidth != mode.width || dm.dmPelsHeight != mode.height {
                return Err("Display resolution changed".into());
            }
            dm.dmDisplayFrequency = target_hz;
            dm.dmFields = DM_DISPLAYFREQUENCY;

            // Validate before applying; apply dynamically without CDS_UPDATEREGISTRY.
            let test_rc = ChangeDisplaySettingsExW(PCWSTR::null(), Some(&dm), None, CDS_TEST, None);
            if test_rc != DISP_CHANGE_SUCCESSFUL {
                return Err(format!("CDS_TEST rejected {target_hz} Hz ({})", test_rc.0));
            }
            let apply_rc =
                ChangeDisplaySettingsExW(PCWSTR::null(), Some(&dm), None, CDS_TYPE(0), None);
            if apply_rc == DISP_CHANGE_SUCCESSFUL {
                Ok(())
            } else {
                Err(format!("ChangeDisplaySettingsExW failed ({})", apply_rc.0))
            }
        }
    }
}

#[cfg(not(windows))]
impl DisplayBackend for WinDisplayBackend {
    fn current_mode(&self) -> Option<DisplayModeInfo> {
        None
    }
    fn supported_hz(&self, _w: u32, _h: u32, _b: u32) -> Vec<u32> {
        Vec::new()
    }
    fn set_hz(&self, _mode: DisplayModeInfo, _target_hz: u32) -> Result<(), String> {
        Err("non-windows".into())
    }
}

#[cfg(windows)]
mod win_boost {
    use super::*;
    use windows::core::GUID;
    use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL};
    use windows::Win32::System::Power::{
        PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex, PowerSetActiveScheme,
        PowerWriteACValueIndex, PowerWriteDCValueIndex,
    };

    const GUID_PROCESSOR_SUBGROUP: GUID =
        GUID::from_u128(0x5453_3251_82be_4824_96c1_47b6_0b74_0d00);
    const GUID_PERFBOOSTMODE: GUID =
        GUID::from_u128(0xbe33_7238_0d82_4146_a960_4f37_49d4_70c7);

    pub fn guid_to_bytes(g: GUID) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[0..4].copy_from_slice(&g.data1.to_le_bytes());
        out[4..6].copy_from_slice(&g.data2.to_le_bytes());
        out[6..8].copy_from_slice(&g.data3.to_le_bytes());
        out[8..16].copy_from_slice(&g.data4);
        out
    }

    pub fn bytes_to_guid(b: [u8; 16]) -> GUID {
        GUID {
            data1: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            data2: u16::from_le_bytes([b[4], b[5]]),
            data3: u16::from_le_bytes([b[6], b[7]]),
            data4: [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
        }
    }

    impl BoostBackend for WinBoostBackend {
        fn read_active_boost(&self) -> Option<BoostSnapshot> {
            unsafe {
                let mut scheme_ptr: *mut GUID = std::ptr::null_mut();
                if PowerGetActiveScheme(None, &mut scheme_ptr) != ERROR_SUCCESS
                    || scheme_ptr.is_null()
                {
                    return None;
                }
                let scheme = *scheme_ptr;
                let _ = LocalFree(HLOCAL(scheme_ptr.cast()));

                let mut ac_idx = 0u32;
                let mut dc_idx = 0u32;
                let ac_ok = PowerReadACValueIndex(
                    None,
                    Some(&scheme),
                    Some(&GUID_PROCESSOR_SUBGROUP),
                    Some(&GUID_PERFBOOSTMODE),
                    &mut ac_idx,
                ) == ERROR_SUCCESS;
                let dc_ok = PowerReadDCValueIndex(
                    None,
                    Some(&scheme),
                    Some(&GUID_PROCESSOR_SUBGROUP),
                    Some(&GUID_PERFBOOSTMODE),
                    &mut dc_idx,
                ) == ERROR_SUCCESS.0;

                if ac_ok && dc_ok {
                    Some(BoostSnapshot {
                        scheme_guid: guid_to_bytes(scheme),
                        ac_index: ac_idx,
                        dc_index: dc_idx,
                    })
                } else {
                    None
                }
            }
        }

        fn write_ac_boost(&self, scheme_guid: [u8; 16], index: u32) -> Result<(), String> {
            let scheme = bytes_to_guid(scheme_guid);
            unsafe {
                let wr = PowerWriteACValueIndex(
                    None,
                    &scheme,
                    Some(&GUID_PROCESSOR_SUBGROUP),
                    Some(&GUID_PERFBOOSTMODE),
                    index,
                );
                if wr != ERROR_SUCCESS {
                    return Err(format!("PowerWriteACValueIndex failed ({})", wr.0));
                }
                let act = PowerSetActiveScheme(None, Some(&scheme));
                if act == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err(format!("PowerSetActiveScheme failed ({})", act.0))
                }
            }
        }

        fn write_dc_boost(&self, scheme_guid: [u8; 16], index: u32) -> Result<(), String> {
            let scheme = bytes_to_guid(scheme_guid);
            unsafe {
                let wr = PowerWriteDCValueIndex(
                    None,
                    &scheme,
                    Some(&GUID_PROCESSOR_SUBGROUP),
                    Some(&GUID_PERFBOOSTMODE),
                    index,
                );
                if wr != ERROR_SUCCESS.0 {
                    return Err(format!("PowerWriteDCValueIndex failed ({wr})"));
                }
                let act = PowerSetActiveScheme(None, Some(&scheme));
                if act == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err(format!("PowerSetActiveScheme failed ({})", act.0))
                }
            }
        }
    }
}

#[cfg(not(windows))]
impl BoostBackend for WinBoostBackend {
    fn read_active_boost(&self) -> Option<BoostSnapshot> {
        None
    }
    fn write_ac_boost(&self, _s: [u8; 16], _i: u32) -> Result<(), String> {
        Err("non-windows".into())
    }
    fn write_dc_boost(&self, _s: [u8; 16], _i: u32) -> Result<(), String> {
        Err("non-windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::UiSettings;
    use std::cell::RefCell;

    struct MockDisplay {
        cur: RefCell<DisplayModeInfo>,
        supported: Vec<u32>,
        writes: RefCell<Vec<u32>>,
    }

    impl DisplayBackend for MockDisplay {
        fn current_mode(&self) -> Option<DisplayModeInfo> {
            Some(*self.cur.borrow())
        }
        fn supported_hz(&self, _w: u32, _h: u32, _b: u32) -> Vec<u32> {
            self.supported.clone()
        }
        fn set_hz(&self, _mode: DisplayModeInfo, target_hz: u32) -> Result<(), String> {
            self.cur.borrow_mut().hz = target_hz;
            self.writes.borrow_mut().push(target_hz);
            Ok(())
        }
    }

    struct MockBoost {
        snap: RefCell<BoostSnapshot>,
        ac_writes: RefCell<Vec<u32>>,
        dc_writes: RefCell<Vec<u32>>,
    }

    impl BoostBackend for MockBoost {
        fn read_active_boost(&self) -> Option<BoostSnapshot> {
            Some(*self.snap.borrow())
        }
        fn write_ac_boost(&self, _s: [u8; 16], index: u32) -> Result<(), String> {
            self.snap.borrow_mut().ac_index = index;
            self.ac_writes.borrow_mut().push(index);
            Ok(())
        }
        fn write_dc_boost(&self, _s: [u8; 16], index: u32) -> Result<(), String> {
            self.snap.borrow_mut().dc_index = index;
            self.dc_writes.borrow_mut().push(index);
            Ok(())
        }
    }

    #[test]
    fn hz_and_boost_switch_pause_during_hall_and_restore_on_disable() {
        let mut st = AppState::new(false, UiSettings::default(), false);
        st.power_source = PowerSource::Ac;

        let disp = MockDisplay {
            cur: RefCell::new(DisplayModeInfo {
                width: 1920,
                height: 1080,
                bpp: 32,
                hz: 144,
            }),
            supported: vec![60, 144, 165],
            writes: RefCell::new(Vec::new()),
        };
        let boost = MockBoost {
            snap: RefCell::new(BoostSnapshot {
                scheme_guid: [7; 16],
                ac_index: 2,
                dc_index: 2,
            }),
            ac_writes: RefCell::new(Vec::new()),
            dc_writes: RefCell::new(Vec::new()),
        };

        let mut auto = AutomationState::default();
        auto.toggle_hz_with(&st, &disp);
        auto.toggle_cpu_boost_with(&st, &boost);
        assert!(auto.hz_enabled());
        assert!(auto.boost_enabled());
        // On AC: switches 144 -> max 165 Hz
        assert_eq!(disp.cur.borrow().hz, 165);

        // Start Hall test -> MUST pause both automations on power switch
        st.hall.active = Some(crate::hall::Mode::Cpu);
        auto.tick_with(&st, PowerSource::Battery(Some(70)), &disp, &boost);
        assert_eq!(disp.cur.borrow().hz, 165);
        assert!(boost.dc_writes.borrow().is_empty());

        // End Hall test -> applies battery 60 Hz & CPU boost disabled (0)
        st.hall.active = None;
        auto.tick_with(&st, PowerSource::Battery(Some(69)), &disp, &boost);
        assert_eq!(disp.cur.borrow().hz, 60);
        assert_eq!(boost.snap.borrow().dc_index, 0);

        // Disable -> restores original 144 Hz and original AC=2 / DC=2
        auto.toggle_hz_with(&st, &disp);
        auto.toggle_cpu_boost_with(&st, &boost);
        assert!(!auto.hz_enabled());
        assert!(!auto.boost_enabled());
        assert_eq!(disp.cur.borrow().hz, 144);
        assert_eq!(boost.snap.borrow().ac_index, 2);
        assert_eq!(boost.snap.borrow().dc_index, 2);
    }

    #[test]
    fn demo_mode_never_writes_to_backends() {
        let mut st = AppState::new(true, UiSettings::default(), false);
        st.power_source = PowerSource::Battery(Some(80));
        let disp = MockDisplay {
            cur: RefCell::new(DisplayModeInfo {
                width: 1920,
                height: 1080,
                bpp: 32,
                hz: 144,
            }),
            supported: vec![60, 144],
            writes: RefCell::new(Vec::new()),
        };
        let boost = MockBoost {
            snap: RefCell::new(BoostSnapshot {
                scheme_guid: [1; 16],
                ac_index: 2,
                dc_index: 2,
            }),
            ac_writes: RefCell::new(Vec::new()),
            dc_writes: RefCell::new(Vec::new()),
        };
        let mut auto = AutomationState::default();
        auto.toggle_hz_with(&st, &disp);
        auto.toggle_cpu_boost_with(&st, &boost);
        auto.tick_with(&st, PowerSource::Ac, &disp, &boost);
        auto.toggle_hz_with(&st, &disp);
        auto.toggle_cpu_boost_with(&st, &boost);
        assert!(disp.writes.borrow().is_empty());
        assert!(boost.ac_writes.borrow().is_empty());
        assert!(boost.dc_writes.borrow().is_empty());
    }
}
