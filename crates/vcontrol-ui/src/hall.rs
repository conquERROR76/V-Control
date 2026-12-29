//! Local diagnostics. Notifications are OS observations, not raw sensor voltages.
use std::{
    fs::File,
    io::Write,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{HANDLE, HWND},
    System::{
        Power::*,
        SystemServices::{
            GUID_ACDC_POWER_SOURCE, GUID_CONSOLE_DISPLAY_STATE, GUID_LIDSWITCH_STATE_CHANGE,
        },
    },
    UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Observe,
    Cycle,
    Cpu,
}
impl Mode {
    pub const ALL: [Self; 3] = [Self::Observe, Self::Cycle, Self::Cpu];
    pub fn seconds(self) -> u64 {
        match self {
            Self::Observe => 1800,
            Self::Cycle => 600,
            Self::Cpu => 20,
        }
    }
    fn workers(self, t: u64) -> usize {
        if t >= self.seconds() {
            return 0;
        }
        match self {
            Self::Observe => 0,
            Self::Cpu => usize::from(t >= 5),
            Self::Cycle => match t % 60 {
                0..=9 => 0,
                10..=24 => 1,
                25..=44 => 4,
                45..=54 => 2,
                _ => 0,
            },
        }
    }
}
#[derive(Default)]
pub struct Run {
    pub elapsed: u64,
    pub result: &'static str,
    pub closures: u32,
    pub changes: u32,
    pub blackouts: u32,
    pub sleeps: u32,
    pub paired: u32,
    pub last_close: Option<u64>,
    pub no_log: bool,
    pub markers: u32,
    pub estimated: bool,
    pub paused: bool,
    pub workers: usize,
    pub samples: usize,
    pub low: Option<u32>,
    pub high: Option<u32>,
}
#[derive(Default)]
pub struct Diagnostics {
    meter: Option<Meter>,
    hwnd: Option<HWND>,
    pub hotkey: bool,
    pub chrome_failed: bool,
    handles: [Option<HPOWERNOTIFY>; 3],
    pub active: Option<Mode>,
    pub open: Option<bool>,
    display: Option<u32>,
    power: Option<u32>,
    pub runs: [Run; 3],
    pub idle: Vec<u32>,
    pub load: Vec<u32>,
    start: Option<Instant>,
    file: Option<File>,
    cancel: Option<Arc<AtomicBool>>,
    last_close: Option<Instant>,
    last_effect: Option<Instant>,
    pub temps: [Option<u32>; 2],
}
pub fn folder() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("V-Control")
            .join("Hall"),
    )
}
fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
impl Drop for Diagnostics {
    fn drop(&mut self) {
        self.stop();
        for h in self.handles.iter_mut().filter_map(Option::take) {
            unsafe {
                let _ = UnregisterPowerSettingNotification(h);
            }
        }
    }
}
impl Diagnostics {
    pub fn register(&mut self, hwnd: HWND) {
        self.hwnd = Some(hwnd);
        self.handles = [
            GUID_LIDSWITCH_STATE_CHANGE,
            GUID_CONSOLE_DISPLAY_STATE,
            GUID_ACDC_POWER_SOURCE,
        ]
        .map(|guid| {
            unsafe {
                RegisterPowerSettingNotification(HANDLE(hwnd.0), &guid, DEVICE_NOTIFY_WINDOW_HANDLE)
            }
            .ok()
        });
    }
    pub fn registered(&self) -> bool {
        self.handles[0].is_some()
    }
    pub unsafe fn notify(&mut self, p: *const POWERBROADCAST_SETTING) {
        if (*p).DataLength != 4 {
            return;
        }
        let value = std::ptr::addr_of!((*p).Data).cast::<u32>().read_unaligned();
        let guid = (*p).PowerSetting;
        if guid == GUID_LIDSWITCH_STATE_CHANGE && value <= 1 {
            self.lid(value == 1)
        } else if guid == GUID_CONSOLE_DISPLAY_STATE && self.display != Some(value) {
            let changed = self.display.replace(value).is_some();
            if changed && value == 0 {
                self.effect(false)
            }
            self.record("display", None);
        } else if guid == GUID_ACDC_POWER_SOURCE && self.power != Some(value) {
            self.power = Some(value);
            self.record("power", None);
        }
    }
    fn lid(&mut self, open: bool) {
        let old = self.open.replace(open);
        if old == Some(open) {
            return;
        }
        if let Some(m) = self.active {
            let r = &mut self.runs[m as usize];
            if old.is_some() {
                r.changes += 1;
                if !open {
                    r.closures += 1;
                    r.last_close = Some(self.start.unwrap().elapsed().as_secs());
                    if self
                        .last_effect
                        .take()
                        .is_some_and(|i| i.elapsed() <= Duration::from_secs(5))
                    {
                        r.paired += 1;
                    } else {
                        self.last_close = Some(Instant::now());
                    }
                }
            }
            self.record(
                if old.is_none() {
                    "lid_initial"
                } else if open {
                    "lid_open"
                } else {
                    "lid_closed"
                },
                None,
            );
            if !open {
                self.pause_load();
            }
        }
    }
    fn effect(&mut self, sleep: bool) {
        if let Some(m) = self.active {
            let r = &mut self.runs[m as usize];
            if sleep {
                r.sleeps += 1
            } else {
                r.blackouts += 1
            }
            if self
                .last_close
                .take()
                .is_some_and(|i| i.elapsed() <= Duration::from_secs(5))
            {
                r.paired += 1
            } else {
                self.last_effect = Some(Instant::now());
            }
        }
    }
    pub fn suspend(&mut self) {
        self.effect(true);
        self.record("suspend", None);
        self.pause_load();
    }
    pub fn resume(&mut self) {
        self.record("resume", None);
    }
    pub fn pause_load(&mut self) {
        match self.active {
            Some(Mode::Cpu) => self.stop(),
            Some(Mode::Cycle) => {
                self.cancel_load();
                self.runs[1].paused = true;
                self.record("load_stopped", None);
            }
            _ => {}
        }
    }
    fn begin(&mut self, m: Mode) {
        self.stop();
        self.start = Some(Instant::now());
        self.chrome_failed = false;
        self.active = Some(m);
        self.last_close = None;
        self.last_effect = None;
        self.runs[m as usize] = Run {
            result: "running",
            ..Default::default()
        };
        if m == Mode::Cpu {
            self.idle.clear();
            self.load.clear();
        }
    }
    pub fn start(&mut self, m: Mode) {
        self.begin(m);
        self.meter = Meter::new();
        self.runs[m as usize].estimated = self.meter.is_some();
        if let Some(hwnd) = self.hwnd {
            use windows::Win32::UI::Input::KeyboardAndMouse::*;
            self.hotkey = unsafe {
                RegisterHotKey(
                    hwnd,
                    781,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_F8.0 as u32,
                )
            }
            .is_ok();
        }
        self.file = folder().and_then(|dir| {
            std::fs::create_dir_all(&dir).ok()?;
            let mut file =
                File::create_new(dir.join(format!("hall-{}-{m:?}.csv", stamp()))).ok()?;
            writeln!(
                file,
                "unix_ms,elapsed_ms,event,lid_open,display,power,threads,reported_mhz,cpu_c,gpu_c"
            )
            .ok()?;
            Some(file)
        });
        self.runs[m as usize].no_log = self.file.is_none();
        self.record(
            if self.meter.is_some() {
                "start_pdh"
            } else {
                "start_power_info"
            },
            None,
        );
        if self.open == Some(false) && m == Mode::Cycle {
            self.pause_load();
        }
    }
    fn record(&mut self, event: &str, mhz: Option<u32>) {
        let (Some(m), Some(file)) = (self.active, self.file.as_mut()) else {
            return;
        };
        let fmt = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_default();
        let r = &mut self.runs[m as usize];
        let written = writeln!(
            file,
            "{},{},{},{},{},{},{},{},{},{}",
            stamp(),
            self.start.unwrap().elapsed().as_millis(),
            event,
            fmt(self.open.map(u32::from)),
            fmt(self.display),
            fmt(self.power),
            r.workers,
            fmt(mhz),
            fmt(self.temps[0]),
            fmt(self.temps[1])
        );
        if written.is_err() || (event != "sample" && file.sync_data().is_err()) {
            r.no_log = true;
        }
    }
    fn cancel_load(&mut self) {
        if let Some(flag) = self.cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(m) = self.active {
            self.runs[m as usize].workers = 0;
        }
    }
    pub fn stop(&mut self) {
        self.cancel_load();
        self.record("end", None);
        if let Some(m) = self.active.take() {
            self.runs[m as usize].result = "stopped";
        }
        self.file = None;
        self.meter = None;
        if self.hotkey {
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    let _ =
                        windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey(hwnd, 781);
                }
            }
            self.hotkey = false;
        }
    }
    pub fn mark(&mut self) {
        if let Some(m) = self.active {
            self.runs[m as usize].markers += 1;
            self.record("user_blackout", None);
        }
    }
    pub fn chrome(&mut self, lang: crate::i18n::Lang) {
        self.chrome_failed = launch_chrome(lang).is_none();
        self.record(
            if self.chrome_failed {
                "chrome_unavailable"
            } else {
                "chrome_start"
            },
            None,
        );
    }
    pub fn tick(&mut self) {
        let Some(m) = self.active else { return };
        let t = self.start.unwrap().elapsed().as_secs();
        let end = m.seconds();
        let i = m as usize;
        self.runs[i].elapsed = t.min(end);
        if t >= end {
            self.stop();
            self.runs[i].result = if t > end + 1 { "stopped" } else { "done" };
            return;
        }
        let mhz = match &self.meter {
            Some(meter) => meter.read(),
            None => frequency(false),
        };
        self.record("sample", mhz);
        if let Some(v) = mhz {
            let r = &mut self.runs[i];
            r.samples += 1;
            r.low = Some(r.low.unwrap_or(v).min(v));
            r.high = r.high.max(Some(v));
            if m == Mode::Cpu {
                if r.workers > 0 {
                    self.load.push(v)
                } else {
                    self.idle.push(v)
                }
            }
        }
        if m == Mode::Observe || self.runs[i].paused {
            return;
        }
        if self.temps[0].is_some_and(|v| v >= 90) || self.temps[1].is_some_and(|v| v >= 84) {
            self.record("temperature_limit", mhz);
            self.pause_load();
            return;
        }
        let count = m
            .workers(t)
            .min(std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)));
        if count == self.runs[i].workers {
            return;
        }
        self.cancel_load();
        if count == 0 {
            self.record("rest", mhz);
            return;
        }
        if m == Mode::Cpu && self.idle.is_empty() {
            self.stop();
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let boundary = (t + 1..=end)
            .find(|&s| m.workers(s) != m.workers(t))
            .unwrap_or(end);
        let deadline = self.start.unwrap() + Duration::from_secs(boundary);
        for _ in 0..count {
            let flag = cancel.clone();
            let worker = std::thread::Builder::new()
                .name("cpu-sample".into())
                .spawn(move || {
                    let mut x = 1u64;
                    while Instant::now() < deadline && !flag.load(Ordering::Relaxed) {
                        for _ in 0..8192 {
                            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                        }
                        std::hint::black_box(x);
                    }
                });
            if worker.is_err() {
                self.stop();
                return;
            }
            self.runs[i].workers += 1;
        }
        self.record("load", mhz);
    }
}
fn launch_chrome(lang: crate::i18n::Lang) -> Option<()> {
    let exe = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join(r"Google\Chrome\Application\chrome.exe"))
        .find(|p| p.is_file())?;
    let dir = folder()?;
    std::fs::create_dir_all(&dir).ok()?;
    let page = dir.join(format!("chrome-{}.html", stamp()));
    File::create_new(&page)
        .ok()?
        .write_all(
            include_str!("hall-chrome.html")
                .replacen(
                    "<html lang=\"tr\">",
                    &format!(
                        "<html lang=\"{}\" dir=\"{}\">",
                        lang.code().to_ascii_lowercase(),
                        if lang == crate::i18n::Lang::Ar {
                            "rtl"
                        } else {
                            "ltr"
                        }
                    ),
                    1,
                )
                .as_bytes(),
        )
        .ok()?;
    std::process::Command::new(exe)
        .arg("--new-window")
        .arg(page)
        .spawn()
        .ok()?;
    Some(())
}
use windows::Win32::System::Performance::*;
struct Meter {
    query: isize,
    counter: isize,
    base: u32,
}
impl Drop for Meter {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
impl Meter {
    fn new() -> Option<Self> {
        let base = frequency(true)?;
        unsafe {
            let mut query = 0;
            if PdhOpenQueryW(windows::core::PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut m = Self {
                query,
                counter: 0,
                base,
            };
            if PdhAddEnglishCounterW(
                query,
                windows::core::w!(r"\Processor Information(_Total)\% Processor Performance"),
                0,
                &mut m.counter,
            ) != 0
                || PdhCollectQueryData(query) != 0
            {
                return None;
            }
            Some(m)
        }
    }
    fn read(&self) -> Option<u32> {
        unsafe {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            // PDH_FMT_NOCAP100 preserves turbo ratios above nominal.
            if PdhCollectQueryData(self.query) != 0
                || PdhGetFormattedCounterValue(
                    self.counter,
                    PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000),
                    None,
                    &mut v,
                ) != 0
                || v.CStatus > 1
            {
                return None;
            }
            let ratio = v.Anonymous.doubleValue;
            (ratio.is_finite() && ratio > 0. && ratio < 500.)
                .then(|| (self.base as f64 * ratio / 100.).round() as u32)
        }
    }
}
fn frequency(base: bool) -> Option<u32> {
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
        .filter(|v| *v > 0)
        .max()
}
pub fn summary(samples: &[u32]) -> String {
    if samples.is_empty() {
        return "—".into();
    }
    let avg = samples.iter().sum::<u32>() as f64 / samples.len() as f64;
    format!(
        "{:.2} GHz  ({:.2} – {:.2})",
        avg / 1000.,
        *samples.iter().min().unwrap() as f64 / 1000.,
        *samples.iter().max().unwrap() as f64 / 1000.
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lid_edges() {
        let mut d = Diagnostics::default();
        d.begin(Mode::Observe);
        for v in [true, true, false, false, true] {
            d.lid(v)
        }
        assert_eq!((d.runs[0].closures, d.runs[0].changes), (1, 2));
        d.stop();
        d.lid(false);
        assert_eq!(d.runs[0].changes, 2);
    }
    #[test]
    fn cpu_timeout() {
        let mut d = Diagnostics::default();
        d.begin(Mode::Cpu);
        d.start = Some(Instant::now() - Duration::from_secs(20));
        d.tick();
        assert!(d.active.is_none());
        assert_eq!(d.runs[2].result, "done");
    }
    #[test]
    fn correlation_and_suspend() {
        let mut d = Diagnostics::default();
        d.begin(Mode::Cycle);
        d.lid(true);
        d.lid(false);
        d.effect(false);
        d.suspend();
        assert_eq!(d.runs[1].paired, 1);
        assert!(d.runs[1].paused);
        assert_eq!(d.active, Some(Mode::Cycle));
        d.begin(Mode::Observe);
        d.lid(true);
        d.effect(false);
        assert_eq!(d.runs[0].paired, 0);
        d.lid(false);
        assert_eq!(d.runs[0].paired, 1);
    }
    #[test]
    fn missing_lid_and_unrelated_events() {
        let mut d = Diagnostics::default();
        d.begin(Mode::Observe);
        d.lid(false);
        assert_eq!(d.runs[0].closures, 0);
        d.lid(true);
        d.lid(false);
        d.last_close = Some(Instant::now() - Duration::from_secs(7));
        d.effect(false);
        assert_eq!(d.runs[0].paired, 0);
        d.mark();
        assert_eq!(d.runs[0].markers, 1);
        d.begin(Mode::Cpu);
        d.temps = [Some(91), None];
        d.tick();
        assert!(d.active.is_none());
    }
    #[test]
    fn phases() {
        assert_eq!(
            [0, 10, 25, 45, 55, 70, 600].map(|t| Mode::Cycle.workers(t)),
            [0, 1, 4, 2, 0, 1, 0]
        );
        assert_eq!(Mode::Observe.workers(25), 0);
    }
    #[test]
    #[ignore = "20-second real Windows CPU measurement"]
    fn live_frequency() {
        let mut d = Diagnostics::default();
        d.begin(Mode::Cpu);
        d.meter = Meter::new();
        println!("pdh={}", d.meter.is_some());
        while d.active.is_some() {
            std::thread::sleep(Duration::from_millis(500));
            d.tick();
        }
        println!("idle {} load {}", summary(&d.idle), summary(&d.load));
        assert!(!d.idle.is_empty() && !d.load.is_empty());
    }
    #[test]
    fn averages() {
        assert_eq!(summary(&[]), "—");
        assert_eq!(summary(&[1000, 3000]), "2.00 GHz  (1.00 – 3.00)");
    }
}
