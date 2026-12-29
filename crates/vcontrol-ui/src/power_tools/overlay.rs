//! Click-through Win32 game HUD overlay (ZERO DLL injection).
//!
//! - Uses `WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`
//!   so mouse clicks pass through cleanly and focus is never stolen from games.
//! - Displays real FPS ONLY when PresentMon (if installed & permitted) or read-only RTSS shared
//!   memory (`RTSSSharedMemoryV2`) provides actual frame timings — NEVER fabricates FPS.
//! - Displays RAM usage, CPU/GPU temperatures, Fan L/R RPM, GPU/battery power (W), and active
//!   warnings (thermal override / AC battery drain).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::i18n::Lang;
use crate::state::AppState;

use super::battery::BatterySnapshot;
use super::l10n;

#[derive(Debug, Clone)]
pub struct OverlayData {
    pub lang: Lang,
    pub fps: Option<f32>,
    pub ram_used_gb: Option<f32>,
    pub ram_total_gb: Option<f32>,
    pub ram_pct: Option<u32>,
    pub cpu_temp_c: Option<u32>,
    pub gpu_temp_c: Option<u32>,
    pub fan_l_rpm: Option<u32>,
    pub fan_r_rpm: Option<u32>,
    pub gpu_power_w: Option<f32>,
    pub battery_rate_w: Option<f64>,
    pub thermal_override: bool,
    pub ac_drain_warning: bool,
}

impl Default for OverlayData {
    fn default() -> Self {
        Self {
            lang: Lang::Tr,
            fps: None,
            ram_used_gb: None,
            ram_total_gb: None,
            ram_pct: None,
            cpu_temp_c: None,
            gpu_temp_c: None,
            fan_l_rpm: None,
            fan_r_rpm: None,
            gpu_power_w: None,
            battery_rate_w: None,
            thermal_override: false,
            ac_drain_warning: false,
        }
    }
}

pub fn format_overlay_lines(d: &OverlayData) -> Vec<(String, String, bool)> {
    let l = d.lang;
    let mut rows = Vec::with_capacity(8);

    let fps_val = match d.fps {
        Some(f) if f.is_finite() && f > 0.5 => format!("{:.0}", f.round()),
        _ => "—".into(),
    };
    rows.push((l10n::overlay_fps(l).into(), fps_val, false));

    let ram_val = match (d.ram_used_gb, d.ram_total_gb, d.ram_pct) {
        (Some(u), Some(t), Some(p)) => format!("{u:.1}/{t:.0} GB ({p}%)"),
        (Some(u), Some(t), None) => format!("{u:.1}/{t:.0} GB"),
        _ => "—".into(),
    };
    rows.push((l10n::overlay_ram(l).into(), ram_val, false));

    let cpu_val = d
        .cpu_temp_c
        .map(|t| format!("{t} °C"))
        .unwrap_or_else(|| "—".into());
    rows.push((
        l10n::overlay_cpu(l).into(),
        cpu_val,
        d.cpu_temp_c.is_some_and(|t| t >= 90),
    ));

    let gpu_val = d
        .gpu_temp_c
        .map(|t| format!("{t} °C"))
        .unwrap_or_else(|| "—".into());
    rows.push((
        l10n::overlay_gpu(l).into(),
        gpu_val,
        d.gpu_temp_c.is_some_and(|t| t >= 84),
    ));

    let fan_val = match (d.fan_l_rpm, d.fan_r_rpm) {
        (Some(a), Some(b)) => format!("{a} / {b} RPM"),
        (Some(a), None) => format!("{a} RPM"),
        (None, Some(b)) => format!("{b} RPM"),
        (None, None) => "—".into(),
    };
    rows.push((l10n::overlay_fan(l).into(), fan_val, false));

    let pwr_val = match (d.gpu_power_w, d.battery_rate_w) {
        (Some(g), Some(b)) if b.abs() >= 0.5 => format!("GPU {g:.0}W · BAT {b:+.0}W"),
        (Some(g), _) => format!("GPU {g:.1} W"),
        (None, Some(b)) if b.abs() >= 0.5 => format!("BAT {b:+.1} W"),
        _ => "—".into(),
    };
    rows.push((l10n::overlay_pwr(l).into(), pwr_val, false));

    if d.thermal_override {
        rows.push((l10n::overlay_thermal_warn(l).into(), String::new(), true));
    }
    if d.ac_drain_warning {
        rows.push((l10n::overlay_ac_drain(l).into(), String::new(), true));
    }

    rows
}

#[derive(Default)]
pub struct OverlayController {
    active: bool,
    stop_flag: Option<Arc<AtomicBool>>,
    shared: Option<Arc<Mutex<OverlayData>>>,
    fps_shared: Option<Arc<Mutex<FpsReading>>>,
    win_thread: Option<JoinHandle<()>>,
    fps_thread: Option<JoinHandle<()>>,
    #[cfg(windows)]
    hwnd_slot: Option<Arc<Mutex<isize>>>,
}

#[derive(Debug, Default, Clone)]
struct FpsReading {
    fps: Option<f32>,
    updated: Option<Instant>,
}

impl OverlayController {
    pub fn is_enabled(&self) -> bool {
        self.active
    }

    pub fn toggle(&mut self, state: &AppState, bat: &BatterySnapshot, ac_drain: bool) {
        if self.active {
            self.stop();
        } else {
            self.start(state, bat, ac_drain);
        }
    }

    pub fn update(&mut self, state: &AppState, bat: &BatterySnapshot, ac_drain: bool) {
        if !self.active {
            return;
        }
        let snapshot = build_overlay_data(state, bat, ac_drain, self.current_fps());
        if let Some(shared) = &self.shared {
            if let Ok(mut g) = shared.lock() {
                *g = snapshot;
            }
        }
        #[cfg(windows)]
        self.post_repaint();
    }

    fn current_fps(&self) -> Option<f32> {
        // Prefer live PresentMon stream if fresh (< 2.5s old)
        if let Some(fps_shared) = &self.fps_shared {
            if let Ok(g) = fps_shared.lock() {
                if let (Some(fps), Some(ts)) = (g.fps, g.updated) {
                    if ts.elapsed() < Duration::from_millis(2_500) {
                        return Some(fps);
                    }
                }
            }
        }
        // Fallback: read-only RTSS shared memory if RTSS is already running (zero injection)
        read_rtss_foreground_fps()
    }

    fn start(&mut self, state: &AppState, bat: &BatterySnapshot, ac_drain: bool) {
        let stop = Arc::new(AtomicBool::new(false));
        let initial = build_overlay_data(state, bat, ac_drain, None);
        let shared = Arc::new(Mutex::new(initial));
        let fps_shared = Arc::new(Mutex::new(FpsReading::default()));

        // Start PresentMon reader thread ONLY if PresentMon binary is installed (never fabricates FPS).
        let fps_thread = if !state.demo_mode {
            find_presentmon_exe().and_then(|exe| {
                let stop_c = stop.clone();
                let fps_c = fps_shared.clone();
                std::thread::Builder::new()
                    .name("vcontrol-presentmon".into())
                    .spawn(move || presentmon_worker(exe, stop_c, fps_c))
                    .ok()
            })
        } else {
            None
        };

        #[cfg(windows)]
        let hwnd_slot = Arc::new(Mutex::new(0isize));

        #[cfg(windows)]
        let win_thread = {
            let stop_c = stop.clone();
            let shared_c = shared.clone();
            let fps_c = fps_shared.clone();
            let hwnd_c = hwnd_slot.clone();
            std::thread::Builder::new()
                .name("vcontrol-overlay".into())
                .spawn(move || run_overlay_window(stop_c, shared_c, fps_c, hwnd_c))
                .ok()
        };

        #[cfg(not(windows))]
        let win_thread = None;

        self.active = true;
        self.stop_flag = Some(stop);
        self.shared = Some(shared);
        self.fps_shared = Some(fps_shared);
        self.win_thread = win_thread;
        self.fps_thread = fps_thread;
        #[cfg(windows)]
        {
            self.hwnd_slot = Some(hwnd_slot);
        }
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        #[cfg(windows)]
        if let Some(slot) = self.hwnd_slot.take() {
            if let Ok(raw) = slot.lock() {
                if *raw != 0 {
                    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
                    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
                    unsafe {
                        let _ = PostMessageW(
                            HWND(*raw as *mut std::ffi::c_void),
                            WM_CLOSE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
        }
        if let Some(t) = self.win_thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.fps_thread.take() {
            let _ = t.join();
        }
        self.shared = None;
        self.fps_shared = None;
        self.active = false;
    }

    #[cfg(windows)]
    fn post_repaint(&self) {
        if let Some(slot) = &self.hwnd_slot {
            if let Ok(raw) = slot.lock() {
                if *raw != 0 {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::Graphics::Gdi::InvalidateRect;
                    unsafe {
                        let _ = InvalidateRect(HWND(*raw as *mut std::ffi::c_void), None, false);
                    }
                }
            }
        }
    }
}

impl Drop for OverlayController {
    fn drop(&mut self) {
        self.stop();
    }
}

fn build_overlay_data(
    state: &AppState,
    bat: &BatterySnapshot,
    ac_drain: bool,
    fps: Option<f32>,
) -> OverlayData {
    let (ram_used_gb, ram_total_gb, ram_pct) = query_system_ram();
    OverlayData {
        lang: state.lang(),
        fps,
        ram_used_gb,
        ram_total_gb,
        ram_pct,
        cpu_temp_c: state.status.as_ref().and_then(|s| s.cpu_temp_c),
        gpu_temp_c: state.status.as_ref().and_then(|s| s.gpu_temp_c),
        fan_l_rpm: state.visual_fan_rpm(0),
        fan_r_rpm: state.visual_fan_rpm(1),
        gpu_power_w: state.status.as_ref().and_then(|s| s.gpu_power_w),
        battery_rate_w: bat.rate_w,
        thermal_override: state.thermal_override_active(),
        ac_drain_warning: ac_drain,
    }
}

#[cfg(windows)]
fn query_system_ram() -> (Option<f32>, Option<f32>, Option<u32>) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut ms = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut ms).is_ok() && ms.ullTotalPhys > 0 {
            let total_gb = ms.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let used_gb =
                ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys) as f64 / (1024.0 * 1024.0 * 1024.0);
            (
                Some(used_gb as f32),
                Some(total_gb as f32),
                Some(ms.dwMemoryLoad),
            )
        } else {
            (None, None, None)
        }
    }
}

#[cfg(not(windows))]
fn query_system_ram() -> (Option<f32>, Option<f32>, Option<u32>) {
    (None, None, None)
}

/// Searches standard locations and PATH for a locally installed PresentMon console executable.
fn find_presentmon_exe() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("PresentMon.exe"));
            candidates.push(dir.join("PresentMonConsoleApplication.exe"));
        }
    }
    for env_key in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(env_key) {
            let p = PathBuf::from(base);
            candidates.push(p.join("V-Control").join("PresentMon.exe"));
            candidates.push(p.join("Intel").join("PresentMon").join("PresentMon.exe"));
            candidates.push(
                p.join("Intel")
                    .join("PresentMon")
                    .join("PresentMonConsoleApplication.exe"),
            );
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join("PresentMon.exe"));
            candidates.push(dir.join("PresentMonConsoleApplication.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[derive(Debug, Clone, Copy)]
pub struct PresentMonColumns {
    pub pid_col: Option<usize>,
    pub ms_between_presents_col: usize,
}

/// Parses a PresentMon 1.x or 2.x CSV header to locate PID and frame-time columns.
pub fn parse_presentmon_header(header: &str) -> Option<PresentMonColumns> {
    let cols: Vec<&str> = header.split(',').map(|s| s.trim()).collect();
    let ms_col = cols.iter().position(|c| {
        c.eq_ignore_ascii_case("MsBetweenPresents")
            || c.eq_ignore_ascii_case("FrameTime")
            || c.eq_ignore_ascii_case("msBetweenPresents")
    })?;
    let pid_col = cols
        .iter()
        .position(|c| c.eq_ignore_ascii_case("ProcessID") || c.eq_ignore_ascii_case("ProcessId"));
    Some(PresentMonColumns {
        pid_col,
        ms_between_presents_col: ms_col,
    })
}

/// Parses one PresentMon CSV data row into `(optional_pid, frame_time_ms)`.
pub fn parse_presentmon_row(line: &str, cols: PresentMonColumns) -> Option<(Option<u32>, f32)> {
    let fields: Vec<&str> = line.split(',').collect();
    let ms: f32 = fields
        .get(cols.ms_between_presents_col)?
        .trim()
        .parse()
        .ok()?;
    if !ms.is_finite() || ms <= 0.1 || ms > 10_000.0 {
        return None;
    }
    let pid = cols
        .pid_col
        .and_then(|idx| fields.get(idx))
        .and_then(|s| s.trim().parse::<u32>().ok());
    Some((pid, ms))
}

/// Computes rolling average FPS from recent frame-time samples (in ms).
pub fn fps_from_frametimes(samples_ms: &VecDeque<(Instant, f32)>) -> Option<f32> {
    if samples_ms.is_empty() {
        return None;
    }
    let sum: f64 = samples_ms.iter().map(|(_, ms)| *ms as f64).sum();
    let avg_ms = sum / samples_ms.len() as f64;
    if avg_ms > 0.1 {
        Some((1000.0 / avg_ms) as f32)
    } else {
        None
    }
}

fn presentmon_worker(exe: PathBuf, stop: Arc<AtomicBool>, fps_out: Arc<Mutex<FpsReading>>) {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;

    let mut cmd = Command::new(&exe);
    cmd.args(["--output_stdout", "--stop_existing_session", "--no_top"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let Ok(mut child) = cmd.spawn() else {
        return;
    };

    let Some(stdout) = child.stdout.take() else {
        kill_child(&mut child);
        return;
    };

    // Killer watcher thread ensures child is terminated promptly when `stop` becomes true,
    // even if `read_line` is blocking.
    let stop_k = stop.clone();
    let child_pid = child.id();
    let _ = std::thread::Builder::new()
        .name("vcontrol-presentmon-kill".into())
        .spawn(move || {
            while !stop_k.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(150));
            }
            terminate_pid(child_pid);
        });

    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let mut cols: Option<PresentMonColumns> = None;
    let mut window: VecDeque<(Instant, f32)> = VecDeque::with_capacity(240);

    while !stop.load(Ordering::Acquire) {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if cols.is_none() {
            cols = parse_presentmon_header(trimmed);
            continue;
        }
        let Some(c) = cols else { continue };
        let Some((row_pid, ms)) = parse_presentmon_row(trimmed, c) else {
            continue;
        };

        let fg_pid = foreground_pid();
        if let (Some(rp), Some(fp)) = (row_pid, fg_pid) {
            if rp != fp {
                continue;
            }
        }

        let now = Instant::now();
        window.push_back((now, ms));
        while window
            .front()
            .is_some_and(|(ts, _)| now.saturating_duration_since(*ts) > Duration::from_secs(1))
        {
            window.pop_front();
        }
        if let Some(fps) = fps_from_frametimes(&window) {
            if let Ok(mut g) = fps_out.lock() {
                g.fps = Some(fps);
                g.updated = Some(now);
            }
        }
    }

    kill_child(&mut child);
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(windows)]
fn terminate_pid(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 0);
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
fn terminate_pid(_pid: u32) {}

#[cfg(windows)]
fn foreground_pid() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        (pid != 0).then_some(pid)
    }
}

#[cfg(not(windows))]
fn foreground_pid() -> Option<u32> {
    None
}

/// Strictly read-only inspection of `RTSSSharedMemoryV2` if RivaTuner Statistics Server is
/// already running on the user's system. Performs ZERO injection and returns `None` if absent.
#[cfg(windows)]
fn read_rtss_foreground_fps() -> Option<f32> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Memory::{
        MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ,
    };

    let fg = foreground_pid()?;
    let name = crate::win_util::to_wide_null("RTSSSharedMemoryV2");

    unsafe {
        let handle = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(name.as_ptr())).ok()?;
        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0);
        if view.Value.is_null() {
            let _ = CloseHandle(handle);
            return None;
        }

        let fps = (|| -> Option<f32> {
            let base = view.Value as *const u8;
            // RTSS_SHARED_MEMORY header: dwSignature(0), dwVersion(4), dwAppEntrySize(8),
            // dwAppArrOffset(12), dwAppArrSize(16)
            let sig = (base as *const u32).read_unaligned();
            if sig != 0x5254_5353 {
                // 'RTSS'
                return None;
            }
            let entry_size = (base.add(8) as *const u32).read_unaligned() as usize;
            let arr_offset = (base.add(12) as *const u32).read_unaligned() as usize;
            let arr_size = (base.add(16) as *const u32).read_unaligned() as usize;
            if entry_size < 280 || arr_size == 0 || arr_size > 256 {
                return None;
            }

            // In RTSS_SHARED_MEMORY_APP_ENTRY:
            // offset 0: dwProcessID (u32)
            // offset 4: szName ([u8; 260])
            // offset 264: dwFlags (u32)
            // offset 268: dwTime0 (u32)
            // offset 272: dwTime1 (u32)
            // offset 276: dwFrames (u32)
            // offset 280: dwFrameTime (u32, microseconds)
            for i in 0..arr_size {
                let entry = base.add(arr_offset + i * entry_size);
                let pid = (entry as *const u32).read_unaligned();
                if pid != fg {
                    continue;
                }
                let time0 = (entry.add(268) as *const u32).read_unaligned();
                let time1 = (entry.add(272) as *const u32).read_unaligned();
                let frames = (entry.add(276) as *const u32).read_unaligned();
                let dt = time1.wrapping_sub(time0);
                if dt > 0 && dt < 5_000 && frames > 0 {
                    let val = (frames as f32) * 1000.0 / (dt as f32);
                    if val.is_finite() && val > 0.5 && val < 2000.0 {
                        return Some(val);
                    }
                }
                if entry_size >= 284 {
                    let frame_us = (entry.add(280) as *const u32).read_unaligned();
                    if (500..=2_000_000).contains(&frame_us) {
                        return Some(1_000_000.0 / frame_us as f32);
                    }
                }
            }
            None
        })();

        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(handle);
        fps
    }
}

#[cfg(not(windows))]
fn read_rtss_foreground_fps() -> Option<f32> {
    None
}

#[cfg(windows)]
fn run_overlay_window(
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<OverlayData>>,
    fps_shared: Arc<Mutex<FpsReading>>,
    hwnd_slot: Arc<Mutex<isize>>,
) {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
        CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect,
        InvalidateRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
        CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
        DT_SINGLELINE, DT_VCENTER, FF_SWISS, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        GetWindowLongPtrW, KillTimer, PostQuitMessage, RegisterClassExW,
        SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        TranslateMessage, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, LWA_ALPHA, MSG,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY,
        WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSEXW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_POPUP,
    };

    const OVERLAY_CLASS: &str = "VControlOverlayHudClass";
    const OVERLAY_W: i32 = 248;
    const OVERLAY_H: i32 = 202;
    const TIMER_ID: usize = 901;
    const HTTRANSPARENT: isize = -1;
    const MA_NOACTIVATE: isize = 3;

    struct OverlayCtx {
        shared: Arc<Mutex<OverlayData>>,
        fps_shared: Arc<Mutex<FpsReading>>,
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
            WM_ERASEBKGND => LRESULT(1),
            WM_TIMER => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const OverlayCtx;
                if !ptr.is_null() {
                    let ctx = &*ptr;
                    let fresh_fps = ctx
                        .fps_shared
                        .lock()
                        .ok()
                        .and_then(|g| {
                            g.updated
                                .filter(|t| t.elapsed() < Duration::from_millis(2_500))
                                .and(g.fps)
                        })
                        .or_else(read_rtss_foreground_fps);
                    let (u, t, p) = query_system_ram();
                    if let Ok(mut d) = ctx.shared.lock() {
                        d.fps = fresh_fps;
                        d.ram_used_gb = u;
                        d.ram_total_gb = t;
                        d.ram_pct = p;
                    }
                }
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                let _ = InvalidateRect(hwnd, None, false);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const OverlayCtx;
                let data = if !ptr.is_null() {
                    (*ptr).shared.lock().map(|g| g.clone()).unwrap_or_default()
                } else {
                    OverlayData::default()
                };

                let mem_dc = CreateCompatibleDC(hdc);
                let bmp = CreateCompatibleBitmap(hdc, OVERLAY_W, OVERLAY_H);
                let old_bmp = SelectObject(mem_dc, bmp);

                let bg_brush = CreateSolidBrush(COLORREF(crate::theme::BG.to_colorref()));
                let border_brush = CreateSolidBrush(COLORREF(crate::theme::BORDER.to_colorref()));
                let accent_brush = CreateSolidBrush(COLORREF(crate::theme::ACCENT.to_colorref()));

                let full = RECT {
                    left: 0,
                    top: 0,
                    right: OVERLAY_W,
                    bottom: OVERLAY_H,
                };
                FillRect(mem_dc, &full, bg_brush);
                FrameRect(mem_dc, &full, border_brush);

                let top_bar = RECT {
                    left: 1,
                    top: 1,
                    right: OVERLAY_W - 1,
                    bottom: 4,
                };
                FillRect(mem_dc, &top_bar, accent_brush);

                let face = crate::win_util::to_wide_null(crate::theme::FONT_FAMILY);
                let hdr_font = CreateFontW(
                    -13,
                    0,
                    0,
                    0,
                    700,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                    PCWSTR(face.as_ptr()),
                );
                let row_font = CreateFontW(
                    -13,
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                    PCWSTR(face.as_ptr()),
                );

                SetBkMode(mem_dc, TRANSPARENT);
                let old_font = SelectObject(mem_dc, hdr_font);
                SetTextColor(mem_dc, COLORREF(crate::theme::ACCENT.to_colorref()));
                let mut hdr_rc = RECT {
                    left: 10,
                    top: 7,
                    right: OVERLAY_W - 10,
                    bottom: 24,
                };
                let mut hdr_txt = crate::win_util::to_wide_null(l10n::overlay_hdr(data.lang));
                hdr_txt.pop();
                DrawTextW(
                    mem_dc,
                    &mut hdr_txt,
                    &mut hdr_rc,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );

                SelectObject(mem_dc, row_font);
                let rows = format_overlay_lines(&data);
                let mut y = 28;
                for (k, v, warn) in rows {
                    if y + 20 > OVERLAY_H - 4 {
                        break;
                    }
                    let mut left_rc = RECT {
                        left: 10,
                        top: y,
                        right: if v.is_empty() { OVERLAY_W - 10 } else { 86 },
                        bottom: y + 20,
                    };
                    let mut right_rc = RECT {
                        left: 86,
                        top: y,
                        right: OVERLAY_W - 10,
                        bottom: y + 20,
                    };
                    let k_color = if warn {
                        crate::theme::DANGER.to_colorref()
                    } else {
                        crate::theme::TEXT_MUTED.to_colorref()
                    };
                    SetTextColor(mem_dc, COLORREF(k_color));
                    let mut kw = crate::win_util::to_wide_null(&k);
                    kw.pop();
                    DrawTextW(
                        mem_dc,
                        &mut kw,
                        &mut left_rc,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                    );

                    if !v.is_empty() {
                        let v_color = if warn {
                            crate::theme::DANGER.to_colorref()
                        } else {
                            crate::theme::TEXT.to_colorref()
                        };
                        SetTextColor(mem_dc, COLORREF(v_color));
                        let mut vw = crate::win_util::to_wide_null(&v);
                        vw.pop();
                        DrawTextW(
                            mem_dc,
                            &mut vw,
                            &mut right_rc,
                            DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                        );
                    }
                    y += 21;
                }

                let _ = BitBlt(hdc, 0, 0, OVERLAY_W, OVERLAY_H, mem_dc, 0, 0, SRCCOPY);

                SelectObject(mem_dc, old_font);
                SelectObject(mem_dc, old_bmp);
                let _ = DeleteObject(hdr_font);
                let _ = DeleteObject(row_font);
                let _ = DeleteObject(bg_brush);
                let _ = DeleteObject(border_brush);
                let _ = DeleteObject(accent_brush);
                let _ = DeleteObject(bmp);
                let _ = DeleteDC(mem_dc);

                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = KillTimer(hwnd, TIMER_ID);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe {
        let Ok(hinstance) = GetModuleHandleW(PCWSTR::null()) else {
            return;
        };
        let class_w = crate::win_util::to_wide_null(OVERLAY_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let title_w = crate::win_util::to_wide_null("V-Control HUD");
        let ex_style =
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

        let Ok(hwnd) = CreateWindowExW(
            ex_style,
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_POPUP,
            16,
            16,
            OVERLAY_W,
            OVERLAY_H,
            None,
            None,
            hinstance,
            None,
        ) else {
            return;
        };

        let ctx = Box::new(OverlayCtx { shared, fps_shared });
        let ctx_ptr = Box::into_raw(ctx);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);

        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 222, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(hwnd, TIMER_ID, 1_000, None);

        if let Ok(mut slot) = hwnd_slot.lock() {
            *slot = hwnd.0 as isize;
        }
        if stop.load(Ordering::Acquire) {
            let _ = DestroyWindow(hwnd);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if let Ok(mut slot) = hwnd_slot.lock() {
            *slot = 0;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(ctx_ptr as *mut c_void as *mut OverlayCtx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_presentmon_1x_and_2x_csv_without_fabrication() {
        let hdr = "Application,ProcessID,SwapChainAddress,Runtime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,Dropped,TimeInSeconds,MsBetweenPresents,MsBetweenDisplayChange";
        let cols = parse_presentmon_header(hdr).expect("header parsed");
        assert_eq!(cols.pid_col, Some(1));
        assert_eq!(cols.ms_between_presents_col, 10);

        let row = "game.exe,4321,0x0,DXGI,0,0,1,Hardware: Independent Flip,0,1.23,8.0,8.0";
        let (pid, ms) = parse_presentmon_row(row, cols).expect("row parsed");
        assert_eq!(pid, Some(4321));
        assert!((ms - 8.0).abs() < 0.01);

        let mut w = VecDeque::new();
        let now = Instant::now();
        w.push_back((now, 8.0));
        w.push_back((now, 8.0));
        assert!((fps_from_frametimes(&w).unwrap() - 125.0).abs() < 0.1);
        assert!(fps_from_frametimes(&VecDeque::new()).is_none());
    }

    #[test]
    fn overlay_formats_honest_missing_fps_and_metrics_all_languages() {
        for lang in Lang::ALL {
            let d = OverlayData {
                lang,
                fps: None,
                ram_used_gb: Some(10.5),
                ram_total_gb: Some(16.0),
                ram_pct: Some(66),
                cpu_temp_c: Some(72),
                gpu_temp_c: Some(68),
                fan_l_rpm: Some(3200),
                fan_r_rpm: Some(3400),
                gpu_power_w: Some(75.0),
                battery_rate_w: Some(-12.0),
                thermal_override: true,
                ac_drain_warning: true,
            };
            let rows = format_overlay_lines(&d);
            // FPS must be honest "—" when unavailable
            assert_eq!(rows[0].1, "—");
            assert!(rows.iter().any(|(_, v, _)| v.contains("3200 / 3400 RPM")));
            assert!(rows.iter().any(|(k, _, w)| *w && k.contains('!')));
        }
    }
}
