//! On-demand RTX / discrete NVIDIA GPU process inspector.
//!
//! - Strictly invoked ONLY on user action (`action(1)`), NEVER polled in `tick()`.
//! - Loads `%SystemRoot%\System32\nvml.dll` with `LOAD_LIBRARY_SEARCH_SYSTEM32`, queries running
//!   graphics + compute processes, resolves executable names, and immediately shuts down & unloads
//!   NVML so a sleeping Optimus/RTD3 dGPU is never kept awake.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::i18n::Lang;

use super::l10n;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuProcessEntry {
    pub pid: u32,
    pub name: String,
    pub used_vram_bytes: Option<u64>,
    pub graphics: bool,
    pub compute: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuProcessReport {
    pub gpu_name: String,
    pub power_state: Option<u32>,
    pub processes: Vec<GpuProcessEntry>,
}

impl GpuProcessReport {
    pub fn demo() -> Self {
        Self {
            gpu_name: "NVIDIA GeForce RTX 4060 Laptop GPU (Demo)".into(),
            power_state: Some(0),
            processes: vec![
                GpuProcessEntry {
                    pid: 12480,
                    name: "Cyberpunk2077.exe".into(),
                    used_vram_bytes: Some(4_820 * 1024 * 1024),
                    graphics: true,
                    compute: false,
                },
                GpuProcessEntry {
                    pid: 2412,
                    name: "obs64.exe".into(),
                    used_vram_bytes: Some(380 * 1024 * 1024),
                    graphics: true,
                    compute: true,
                },
            ],
        }
    }
}

static GPU_POPUP_OPEN: AtomicBool = AtomicBool::new(false);

pub fn show_report(demo_mode: bool, lang: Lang) {
    if GPU_POPUP_OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let title = l10n::gpu_procs_title(lang).to_string();
    let _ = std::thread::Builder::new()
        .name("vcontrol-gpu-procs".into())
        .spawn(move || {
            let report = if demo_mode {
                Some(GpuProcessReport::demo())
            } else {
                query_rtx_processes()
            };
            let body = format_report(report.as_ref(), demo_mode, lang);
            show_message_box(&title, &body);
            GPU_POPUP_OPEN.store(false, Ordering::Release);
        });
}

pub fn format_report(report: Option<&GpuProcessReport>, demo_mode: bool, lang: Lang) -> String {
    let mut out = String::new();
    if demo_mode {
        out.push_str(l10n::demo_note(lang));
        out.push_str("\n\n");
    }

    let Some(rep) = report else {
        out.push_str(l10n::gpu_procs_unavailable(lang));
        return out;
    };

    out.push_str(&format!(
        "{}: {}\n",
        l10n::gpu_procs_header_gpu(lang),
        rep.gpu_name
    ));
    if let Some(pstate) = rep.power_state {
        out.push_str(&format!(
            "{}: P{pstate}\n",
            l10n::gpu_procs_header_pstate(lang)
        ));
    }
    out.push('\n');

    if rep.processes.is_empty() {
        out.push_str(l10n::gpu_procs_empty(lang));
    } else {
        for p in &rep.processes {
            let kind = match (p.graphics, p.compute) {
                (true, true) => "G+C",
                (true, false) => "G",
                (false, true) => "C",
                (false, false) => "—",
            };
            let mem = match p.used_vram_bytes {
                Some(b) if b > 0 => format!("{} MB", b / (1024 * 1024)),
                _ => "—".into(),
            };
            out.push_str(&format!(
                "• {} (PID {})  [{}]  VRAM: {}\n",
                p.name, p.pid, kind, mem
            ));
        }
    }

    out.push('\n');
    out.push_str(l10n::gpu_procs_on_demand_note(lang));
    out
}

pub fn merge_process_lists(
    graphics: &[(u32, Option<u64>)],
    compute: &[(u32, Option<u64>)],
    mut resolve_name: impl FnMut(u32) -> String,
) -> Vec<GpuProcessEntry> {
    let mut map: BTreeMap<u32, GpuProcessEntry> = BTreeMap::new();

    for &(pid, mem) in graphics {
        let entry = map.entry(pid).or_insert_with(|| GpuProcessEntry {
            pid,
            name: resolve_name(pid),
            used_vram_bytes: mem,
            graphics: false,
            compute: false,
        });
        entry.graphics = true;
        if let Some(m) = mem {
            entry.used_vram_bytes = Some(entry.used_vram_bytes.map_or(m, |cur| cur.max(m)));
        }
    }

    for &(pid, mem) in compute {
        let entry = map.entry(pid).or_insert_with(|| GpuProcessEntry {
            pid,
            name: resolve_name(pid),
            used_vram_bytes: mem,
            graphics: false,
            compute: false,
        });
        entry.compute = true;
        if let Some(m) = mem {
            entry.used_vram_bytes = Some(entry.used_vram_bytes.map_or(m, |cur| cur.max(m)));
        }
    }

    let mut list: Vec<GpuProcessEntry> = map.into_values().collect();
    list.sort_by(|a, b| {
        b.used_vram_bytes
            .unwrap_or(0)
            .cmp(&a.used_vram_bytes.unwrap_or(0))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.pid.cmp(&b.pid))
    });
    list
}

#[cfg(windows)]
fn show_message_box(title: &str, body: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND,
    };

    let t = crate::win_util::to_wide_null(title);
    let b = crate::win_util::to_wide_null(body);
    unsafe {
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(b.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}

#[cfg(not(windows))]
fn show_message_box(_title: &str, _body: &str) {}

#[cfg(windows)]
pub fn query_rtx_processes() -> Option<GpuProcessReport> {
    use std::ffi::{c_char, c_void};
    use windows::core::{w, PCSTR};
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    type NvmlReturn = u32;
    type NvmlDevice = *mut c_void;
    type RawProc = unsafe extern "system" fn() -> isize;

    const NVML_SUCCESS: NvmlReturn = 0;
    const NVML_ERROR_INSUFFICIENT_SIZE: NvmlReturn = 7;
    const NVML_VALUE_NOT_AVAILABLE: u64 = u64::MAX;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct NvmlProcessInfoV1 {
        pid: u32,
        used_gpu_memory: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct NvmlProcessInfoV2 {
        pid: u32,
        used_gpu_memory: u64,
        gpu_instance_id: u32,
        compute_instance_id: u32,
    }

    type FnInit = unsafe extern "C" fn() -> NvmlReturn;
    type FnShutdown = unsafe extern "C" fn() -> NvmlReturn;
    type FnGetCount = unsafe extern "C" fn(*mut u32) -> NvmlReturn;
    type FnGetHandle = unsafe extern "C" fn(u32, *mut NvmlDevice) -> NvmlReturn;
    type FnGetName = unsafe extern "C" fn(NvmlDevice, *mut c_char, u32) -> NvmlReturn;
    type FnGetPState = unsafe extern "C" fn(NvmlDevice, *mut u32) -> NvmlReturn;
    type FnGetProcsV1 =
        unsafe extern "C" fn(NvmlDevice, *mut u32, *mut NvmlProcessInfoV1) -> NvmlReturn;
    type FnGetProcsV2 =
        unsafe extern "C" fn(NvmlDevice, *mut u32, *mut NvmlProcessInfoV2) -> NvmlReturn;

    unsafe {
        let module = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;

        let init_ptr = GetProcAddress(module, PCSTR(c"nvmlInit_v2".as_ptr().cast()))
            .or_else(|| GetProcAddress(module, PCSTR(c"nvmlInit".as_ptr().cast())));
        let shutdown_ptr = GetProcAddress(module, PCSTR(c"nvmlShutdown".as_ptr().cast()));
        let count_ptr = GetProcAddress(module, PCSTR(c"nvmlDeviceGetCount_v2".as_ptr().cast()))
            .or_else(|| GetProcAddress(module, PCSTR(c"nvmlDeviceGetCount".as_ptr().cast())));
        let handle_ptr = GetProcAddress(
            module,
            PCSTR(c"nvmlDeviceGetHandleByIndex_v2".as_ptr().cast()),
        )
        .or_else(|| GetProcAddress(module, PCSTR(c"nvmlDeviceGetHandleByIndex".as_ptr().cast())));

        let (Some(init_p), Some(shutdown_p), Some(count_p), Some(handle_p)) =
            (init_ptr, shutdown_ptr, count_ptr, handle_ptr)
        else {
            let _ = FreeLibrary(module);
            return None;
        };

        let init: FnInit = std::mem::transmute::<RawProc, FnInit>(init_p);
        let shutdown: FnShutdown = std::mem::transmute::<RawProc, FnShutdown>(shutdown_p);
        if init() != NVML_SUCCESS {
            let _ = FreeLibrary(module);
            return None;
        }

        let result = (|| -> Option<GpuProcessReport> {
            let get_count: FnGetCount = std::mem::transmute::<RawProc, FnGetCount>(count_p);
            let get_handle: FnGetHandle = std::mem::transmute::<RawProc, FnGetHandle>(handle_p);

            let mut count = 0u32;
            if get_count(&mut count) != NVML_SUCCESS || count == 0 {
                return None;
            }
            let mut dev: NvmlDevice = std::ptr::null_mut();
            if get_handle(0, &mut dev) != NVML_SUCCESS || dev.is_null() {
                return None;
            }

            let gpu_name = if let Some(p) =
                GetProcAddress(module, PCSTR(c"nvmlDeviceGetName".as_ptr().cast()))
            {
                let f: FnGetName = std::mem::transmute::<RawProc, FnGetName>(p);
                let mut buf = [0u8; 96];
                if f(dev, buf.as_mut_ptr().cast(), buf.len() as u32) == NVML_SUCCESS {
                    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    String::from_utf8_lossy(&buf[..len]).trim().to_string()
                } else {
                    "NVIDIA GPU".into()
                }
            } else {
                "NVIDIA GPU".into()
            };

            let power_state = if let Some(p) =
                GetProcAddress(module, PCSTR(c"nvmlDeviceGetPowerState".as_ptr().cast()))
            {
                let f: FnGetPState = std::mem::transmute::<RawProc, FnGetPState>(p);
                let mut ps = 0u32;
                (f(dev, &mut ps) == NVML_SUCCESS).then_some(ps)
            } else {
                None
            };

            let query_list = |v3: &std::ffi::CStr,
                              v2: &std::ffi::CStr,
                              v1: &std::ffi::CStr|
             -> Vec<(u32, Option<u64>)> {
                if let Some(p) = GetProcAddress(module, PCSTR(v3.as_ptr().cast()))
                    .or_else(|| GetProcAddress(module, PCSTR(v2.as_ptr().cast())))
                {
                    let f: FnGetProcsV2 = std::mem::transmute::<RawProc, FnGetProcsV2>(p);
                    let mut n = 0u32;
                    let rc = f(dev, &mut n, std::ptr::null_mut());
                    if (rc == NVML_ERROR_INSUFFICIENT_SIZE || rc == NVML_SUCCESS) && n > 0 {
                        let mut cap = n.saturating_add(8).min(256);
                        let mut infos = vec![NvmlProcessInfoV2::default(); cap as usize];
                        if f(dev, &mut cap, infos.as_mut_ptr()) == NVML_SUCCESS {
                            return infos[..(cap as usize).min(infos.len())]
                                .iter()
                                .map(|i| {
                                    let mem = (i.used_gpu_memory != NVML_VALUE_NOT_AVAILABLE
                                        && i.used_gpu_memory > 0)
                                        .then_some(i.used_gpu_memory);
                                    (i.pid, mem)
                                })
                                .collect();
                        }
                    }
                    return Vec::new();
                }

                if let Some(p) = GetProcAddress(module, PCSTR(v1.as_ptr().cast())) {
                    let f: FnGetProcsV1 = std::mem::transmute::<RawProc, FnGetProcsV1>(p);
                    let mut n = 0u32;
                    let rc = f(dev, &mut n, std::ptr::null_mut());
                    if (rc == NVML_ERROR_INSUFFICIENT_SIZE || rc == NVML_SUCCESS) && n > 0 {
                        let mut cap = n.saturating_add(8).min(256);
                        let mut infos = vec![NvmlProcessInfoV1::default(); cap as usize];
                        if f(dev, &mut cap, infos.as_mut_ptr()) == NVML_SUCCESS {
                            return infos[..(cap as usize).min(infos.len())]
                                .iter()
                                .map(|i| {
                                    let mem = (i.used_gpu_memory != NVML_VALUE_NOT_AVAILABLE
                                        && i.used_gpu_memory > 0)
                                        .then_some(i.used_gpu_memory);
                                    (i.pid, mem)
                                })
                                .collect();
                        }
                    }
                }
                Vec::new()
            };

            let gfx = query_list(
                c"nvmlDeviceGetGraphicsRunningProcesses_v3",
                c"nvmlDeviceGetGraphicsRunningProcesses_v2",
                c"nvmlDeviceGetGraphicsRunningProcesses",
            );
            let cmp = query_list(
                c"nvmlDeviceGetComputeRunningProcesses_v3",
                c"nvmlDeviceGetComputeRunningProcesses_v2",
                c"nvmlDeviceGetComputeRunningProcesses",
            );

            let processes = merge_process_lists(&gfx, &cmp, resolve_process_name);
            Some(GpuProcessReport {
                gpu_name,
                power_state,
                processes,
            })
        })();

        let _ = shutdown();
        let _ = FreeLibrary(module);
        result
    }
}

#[cfg(windows)]
fn resolve_process_name(pid: u32) -> String {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return format!("PID {pid}");
        };
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            if let Some(base) = std::path::Path::new(&full)
                .file_name()
                .and_then(|s| s.to_str())
            {
                return base.to_string();
            }
        }
        format!("PID {pid}")
    }
}

#[cfg(not(windows))]
pub fn query_rtx_processes() -> Option<GpuProcessReport> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_and_sorts_graphics_and_compute_processes() {
        let gfx = vec![(100, Some(200 * 1024 * 1024)), (200, None)];
        let cmp = vec![
            (100, Some(500 * 1024 * 1024)),
            (300, Some(100 * 1024 * 1024)),
        ];
        let list = merge_process_lists(&gfx, &cmp, |pid| format!("proc_{pid}.exe"));
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].pid, 100);
        assert!(list[0].graphics && list[0].compute);
        assert_eq!(list[0].used_vram_bytes, Some(500 * 1024 * 1024));
        assert_eq!(list[1].pid, 300);
        assert_eq!(list[2].pid, 200);
        assert_eq!(list[2].used_vram_bytes, None);
    }

    #[test]
    fn report_formats_for_all_languages() {
        let rep = GpuProcessReport::demo();
        for lang in Lang::ALL {
            let text = format_report(Some(&rep), false, lang);
            assert!(text.contains("Cyberpunk2077.exe"));
            assert!(text.contains("P0"));
            let empty_text = format_report(None, false, lang);
            assert!(!empty_text.is_empty());
        }
    }
}
