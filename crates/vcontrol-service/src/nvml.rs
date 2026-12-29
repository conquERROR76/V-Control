//! Dynamic NVML loader (`%SystemRoot%\System32\nvml.dll`).
//!
//! - Loaded strictly from `System32` (`LOAD_LIBRARY_SEARCH_SYSTEM32`) to avoid DLL hijacking.
//! - Absent DLL or unsupported GPU returns `None` cleanly.
//! - Rate-limited with a cache TTL so rapid status polling does not wake a sleeping dGPU
//!   more often than needed (and never polled in the background when no client asks).

use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{PCSTR, w};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

type NvmlReturn = u32;
type NvmlDevice = *mut c_void;

const NVML_SUCCESS: NvmlReturn = 0;
const NVML_TEMPERATURE_GPU: u32 = 0;

/// Minimum interval between live NVML queries to avoid waking a sleeping Optimus/RTD3 dGPU.
const MIN_POLL_INTERVAL: Duration = Duration::from_secs(5);

type FnNvmlInit = unsafe extern "C" fn() -> NvmlReturn;
type FnNvmlShutdown = unsafe extern "C" fn() -> NvmlReturn;
type FnNvmlDeviceGetCount = unsafe extern "C" fn(*mut u32) -> NvmlReturn;
type FnNvmlDeviceGetHandleByIndex = unsafe extern "C" fn(u32, *mut NvmlDevice) -> NvmlReturn;
type FnNvmlDeviceGetTemperature = unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> NvmlReturn;
type FnNvmlDeviceGetPowerUsage = unsafe extern "C" fn(NvmlDevice, *mut u32) -> NvmlReturn;

#[derive(Debug, Clone, Copy, Default)]
pub struct GpuReading {
    pub available: bool,
    pub temp_c: Option<u32>,
    pub power_w: Option<f32>,
    pub graphics_mhz:Option<u32>,
}

struct NvmlLib {
    module: HMODULE,
    shutdown: FnNvmlShutdown,
    get_count: FnNvmlDeviceGetCount,
    get_handle: FnNvmlDeviceGetHandleByIndex,
    get_temp: FnNvmlDeviceGetTemperature,
    get_power: FnNvmlDeviceGetPowerUsage,
    get_clock:Option<FnNvmlDeviceGetTemperature>,
}

// SAFETY: NVML function pointers are process-global and serialized behind a `Mutex`.
unsafe impl Send for NvmlLib {}

impl NvmlLib {
    fn load() -> Option<Self> {
        // SAFETY: Loading `nvml.dll` strictly from System32.
        let module = unsafe {
            LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?
        };

        unsafe {
            let init_ptr = GetProcAddress(module, PCSTR(c"nvmlInit_v2".as_ptr().cast()))
                .or_else(|| GetProcAddress(module, PCSTR(c"nvmlInit".as_ptr().cast())));
            let shutdown_ptr = GetProcAddress(module, PCSTR(c"nvmlShutdown".as_ptr().cast()));
            let count_ptr =
                GetProcAddress(module, PCSTR(c"nvmlDeviceGetCount_v2".as_ptr().cast()))
                    .or_else(|| GetProcAddress(module, PCSTR(c"nvmlDeviceGetCount".as_ptr().cast())));
            let handle_ptr = GetProcAddress(
                module,
                PCSTR(c"nvmlDeviceGetHandleByIndex_v2".as_ptr().cast()),
            )
            .or_else(|| {
                GetProcAddress(
                    module,
                    PCSTR(c"nvmlDeviceGetHandleByIndex".as_ptr().cast()),
                )
            });
            let temp_ptr = GetProcAddress(
                module,
                PCSTR(c"nvmlDeviceGetTemperature".as_ptr().cast()),
            );
            let power_ptr = GetProcAddress(
                module,
                PCSTR(c"nvmlDeviceGetPowerUsage".as_ptr().cast()),
            );

            let (Some(init), Some(shutdown), Some(get_count), Some(get_handle), Some(get_temp), Some(get_power)) =
                (init_ptr, shutdown_ptr, count_ptr, handle_ptr, temp_ptr, power_ptr)
            else {
                let _ = FreeLibrary(module);
                return None;
            };

            type RawProc = unsafe extern "system" fn() -> isize;
            let init: FnNvmlInit = std::mem::transmute::<RawProc, FnNvmlInit>(init);
            if init() != NVML_SUCCESS {
                let _ = FreeLibrary(module);
                return None;
            }

            Some(Self {
                module,
                shutdown: std::mem::transmute::<RawProc, FnNvmlShutdown>(shutdown),
                get_count: std::mem::transmute::<RawProc, FnNvmlDeviceGetCount>(get_count),
                get_handle: std::mem::transmute::<RawProc, FnNvmlDeviceGetHandleByIndex>(get_handle),
                get_temp: std::mem::transmute::<RawProc, FnNvmlDeviceGetTemperature>(get_temp),
                get_clock:GetProcAddress(module,PCSTR(c"nvmlDeviceGetClockInfo".as_ptr().cast())).map(|p|std::mem::transmute::<RawProc,FnNvmlDeviceGetTemperature>(p)),
                get_power: std::mem::transmute::<RawProc, FnNvmlDeviceGetPowerUsage>(get_power),
            })
        }
    }

    fn read_once(&self) -> GpuReading {
        unsafe {
            let mut count: u32 = 0;
            if (self.get_count)(&mut count) != NVML_SUCCESS || count == 0 {
                return GpuReading::default();
            }

            let mut dev: NvmlDevice = std::ptr::null_mut();
            if (self.get_handle)(0, &mut dev) != NVML_SUCCESS || dev.is_null() {
                return GpuReading {
                    available: true,
                    temp_c: None,
                    power_w: None,graphics_mhz:None,
                };
            }

            let mut temp: u32 = 0;
            let temp_c = if (self.get_temp)(dev, NVML_TEMPERATURE_GPU, &mut temp) == NVML_SUCCESS {
                Some(temp)
            } else {
                None
            };

            let mut power_mw: u32 = 0;
            let power_w = if (self.get_power)(dev, &mut power_mw) == NVML_SUCCESS {
                Some((power_mw as f32) / 1000.0)
            } else {
                None
            };

            GpuReading {
                available: true,
                temp_c,
                graphics_mhz:self.get_clock.and_then(|read|{let mut mhz=0; (read(dev,0,&mut mhz)==NVML_SUCCESS && mhz>0).then_some(mhz)}),
                power_w,
            }
        }
    }
}

impl Drop for NvmlLib {
    fn drop(&mut self) {
        // SAFETY: `self.module` is a live handle loaded via `LoadLibraryExW` and initialized via `nvmlInit`.
        unsafe {
            let _ = (self.shutdown)();
            let _ = FreeLibrary(self.module);
        }
    }
}

struct NvmlState {
    initialized: bool,
    lib: Option<NvmlLib>,
    last_read: Option<(Instant, GpuReading)>,
}

pub struct NvmlMonitor {
    state: Mutex<NvmlState>,
    min_poll_interval: Duration,
}

impl NvmlMonitor {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(NvmlState {
                initialized: false,
                lib: None,
                last_read: None,
            }),
            min_poll_interval: MIN_POLL_INTERVAL,
        }
    }

    /// Reads GPU temperature and power on demand, returning a cached reading if
    /// polled within `min_poll_interval` so a sleeping dGPU is not woken unnecessarily.
    pub fn read(&self, force_refresh: bool) -> GpuReading {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(_) => return GpuReading::default(),
        };

        if !force_refresh {
            if let Some((ts, cached)) = guard.last_read {
                if ts.elapsed() < self.min_poll_interval {
                    return cached;
                }
            }
        }

        if !guard.initialized {
            guard.initialized = true;
            guard.lib = NvmlLib::load();
        }

        let reading = match guard.lib.as_ref() {
            Some(lib) => lib.read_once(),
            None => GpuReading::default(),
        };

        guard.last_read = Some((Instant::now(), reading));
        reading
    }
}
