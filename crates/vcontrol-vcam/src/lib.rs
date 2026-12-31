//! V-Control Mirror — Ultra-lightweight on-demand Windows 11 Media Foundation Virtual Camera DLL.
//!
//! - 0% CPU when idle: the physical webcam is ONLY opened when an application starts streaming
//!   from "V-Control Mirror", and is immediately released when the application stops.
//! - Minimal active CPU: horizontally mirrors each raw NV12 / YUY2 / RGB32 frame in-place
//!   without re-encoding or copying.

pub mod mirror;

#[cfg(windows)]
mod vcam {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
    use std::sync::Mutex;

    use windows::core::{
        implement, w, ComObject, Interface, Weak, GUID, HRESULT, PCWSTR, PROPVARIANT, PWSTR,
    };
    use windows::Win32::Foundation::{
        BOOL, CLASS_E_CLASSNOTAVAILABLE, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_POINTER,
        HINSTANCE, HMODULE, MAX_PATH, S_FALSE, S_OK,
    };
    use windows::Win32::Media::KernelStreaming::{IKsControl, IKsControl_Impl, KSIDENTIFIER};
    use windows::Win32::Media::MediaFoundation::{
        IMF2DBuffer, IMFActivate, IMFActivate_Impl, IMFAttributes, IMFAttributes_Impl,
        IMFAsyncCallback, IMFAsyncResult, IMFGetService, IMFGetService_Impl, IMFMediaEvent,
        IMFMediaEventGenerator_Impl, IMFMediaEventQueue, IMFMediaSource, IMFMediaSourceEx,
        IMFMediaSourceEx_Impl, IMFMediaSource_Impl, IMFMediaStream, IMFMediaStream_Impl,
        IMFMediaType, IMFPresentationDescriptor, IMFSourceReader, IMFStreamDescriptor,
        MFCreateAttributes, MFCreateEventQueue, MFCreateMediaType, MFCreatePresentationDescriptor,
        MFCreateSourceReaderFromMediaSource, MFCreateStreamDescriptor, MFEnumDeviceSources,
        MFMediaType_Video, MFSampleExtension_Token, MFShutdown, MFStartup, MFVideoFormat_NV12,
        MFVideoFormat_RGB32, MFVideoFormat_YUY2, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
        MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        MF_E_SHUTDOWN, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
        MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
        MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION,
    };
    use windows::Win32::System::Com::{
        IClassFactory, IClassFactory_Impl, CoTaskMemFree,
    };
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE,
        KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

    use crate::mirror;

    /// CLSID for V-Control Mirror Media Source: `{7A3E91C4-4D2B-4F8A-9E61-5C8B2D4E7F01}`
    pub const CLSID_VCONTROL_MIRROR: GUID =
        GUID::from_u128(0x7a3e91c4_4d2b_4f8a_9e61_5c8b2d4e7f01);
    pub const CLSID_VCONTROL_MIRROR_STR: &str = "{7A3E91C4-4D2B-4F8A-9E61-5C8B2D4E7F01}";
    pub const FRIENDLY_NAME: &str = "V-Control Mirror";

    // FrameServer stream attributes
    const MF_DEVICESTREAM_STREAM_ID: GUID =
        GUID::from_u128(0x11bd5120_d124_446b_88e6_17060257fff9);
    const MF_DEVICESTREAM_STREAM_CATEGORY: GUID =
        GUID::from_u128(0x2939e7b8_a62e_4579_b674_d4073dfabbba);
    const MF_DEVICESTREAM_FRAMESERVER_SHARED: GUID =
        GUID::from_u128(0x1cb378e9_b279_41d4_af97_34a243e68320);
    const MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES: GUID =
        GUID::from_u128(0x17145fd1_1b2b_423c_8001_2b6833ed3588);
    const PINNAME_VIDEO_CAPTURE: GUID =
        GUID::from_u128(0xfb6c4281_0353_11d1_905f_0000c0cc16ba);

    // Media Event type constants (from mfobjects.h)
    const ME_NEW_STREAM: u32 = 212;
    const ME_SOURCE_STARTED: u32 = 204;
    const ME_SOURCE_STOPPED: u32 = 206;
    const ME_STREAM_STARTED: u32 = 214;
    const ME_STREAM_STOPPED: u32 = 216;
    const ME_MEDIA_SAMPLE: u32 = 220;

    // MFVideoInterlace_Progressive = 2
    const MF_VIDEO_INTERLACE_PROGRESSIVE: u32 = 2;
    // MFSOURCESTREAM_FIRST = 0
    const STREAM_ID: u32 = 0;

    static MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);
    static SERVER_LOCKS: AtomicI32 = AtomicI32::new(0);

    #[no_mangle]
    pub extern "system" fn DllMain(
        hinst: HINSTANCE,
        reason: u32,
        _reserved: *mut c_void,
    ) -> BOOL {
        if reason == DLL_PROCESS_ATTACH {
            MODULE_HANDLE.store(hinst.0 as usize, Ordering::Relaxed);
        }
        BOOL(1)
    }

    #[no_mangle]
    pub extern "system" fn DllCanUnloadNow() -> HRESULT {
        if SERVER_LOCKS.load(Ordering::Acquire) == 0 {
            S_OK
        } else {
            S_FALSE
        }
    }

    #[no_mangle]
    pub unsafe extern "system" fn DllGetClassObject(
        rclsid: *const GUID,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if ppv.is_null() {
            return E_POINTER;
        }
        *ppv = std::ptr::null_mut();
        if rclsid.is_null() || riid.is_null() {
            return E_INVALIDARG;
        }
        if *rclsid != CLSID_VCONTROL_MIRROR {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = MirrorClassFactory.into();
        factory.query(riid, ppv)
    }

    #[no_mangle]
    pub unsafe extern "system" fn DllRegisterServer() -> HRESULT {
        let hmod = HMODULE(MODULE_HANDLE.load(Ordering::Acquire) as *mut c_void);
        let mut path_buf = [0u16; MAX_PATH as usize];
        let len = GetModuleFileNameW(hmod, &mut path_buf) as usize;
        if len == 0 {
            return HRESULT(-2147467259); // E_FAIL
        }

        let subkey = to_wide(&format!(
            "SOFTWARE\\Classes\\CLSID\\{CLSID_VCONTROL_MIRROR_STR}\\InprocServer32"
        ));
        let mut hkey = HKEY::default();
        let err = RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if err.is_err() {
            return err.to_hresult();
        }

        let dll_bytes = std::slice::from_raw_parts(
            path_buf.as_ptr() as *const u8,
            (len + 1) * 2,
        );
        let _ = RegSetValueExW(hkey, PCWSTR::null(), 0, REG_SZ, Some(dll_bytes));

        let both = to_wide("Both");
        let both_bytes =
            std::slice::from_raw_parts(both.as_ptr() as *const u8, both.len() * 2);
        let _ = RegSetValueExW(hkey, w!("ThreadingModel"), 0, REG_SZ, Some(both_bytes));
        let _ = RegCloseKey(hkey);
        S_OK
    }

    #[no_mangle]
    pub unsafe extern "system" fn DllUnregisterServer() -> HRESULT {
        let subkey = to_wide(&format!(
            "SOFTWARE\\Classes\\CLSID\\{CLSID_VCONTROL_MIRROR_STR}"
        ));
        let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(subkey.as_ptr()));
        S_OK
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn pack_u64(hi: u32, lo: u32) -> u64 {
        ((hi as u64) << 32) | (lo as u64)
    }

    // ── IClassFactory ────────────────────────────────────────────────────────

    #[implement(IClassFactory)]
    struct MirrorClassFactory;

    impl IClassFactory_Impl for MirrorClassFactory_Impl {
        fn CreateInstance(
            &self,
            punkouter: Option<&windows::core::IUnknown>,
            riid: *const GUID,
            ppvobject: *mut *mut c_void,
        ) -> windows::core::Result<()> {
            if ppvobject.is_null() {
                return Err(E_POINTER.into());
            }
            unsafe { *ppvobject = std::ptr::null_mut() };
            if punkouter.is_some() {
                return Err(windows::Win32::Foundation::CLASS_E_NOAGGREGATION.into());
            }
            let activate: IMFActivate = MirrorActivate::new()?.into();
            unsafe { activate.query(riid, ppvobject).ok() }
        }

        fn LockServer(&self, flock: BOOL) -> windows::core::Result<()> {
            if flock.as_bool() {
                SERVER_LOCKS.fetch_add(1, Ordering::Relaxed);
            } else {
                SERVER_LOCKS.fetch_sub(1, Ordering::Relaxed);
            }
            Ok(())
        }
    }

    // ── IMFActivate ──────────────────────────────────────────────────────────

    #[implement(IMFActivate)]
    struct MirrorActivate {
        attrs: IMFAttributes,
        source: Mutex<Option<IMFMediaSourceEx>>,
    }

    impl MirrorActivate {
        fn new() -> windows::core::Result<Self> {
            let mut attrs = None;
            unsafe { MFCreateAttributes(&mut attrs, 4)? };
            Ok(Self {
                attrs: attrs.unwrap(),
                source: Mutex::new(None),
            })
        }
    }

    impl IMFAttributes_Impl for MirrorActivate_Impl {
        fn GetItem(&self, guidkey: *const GUID, pvalue: *mut PROPVARIANT) -> windows::core::Result<()> {
            unsafe { self.attrs.GetItem(guidkey, if pvalue.is_null() { None } else { Some(pvalue) }) }
        }
        fn GetItemType(&self, guidkey: *const GUID) -> windows::core::Result<windows::Win32::Media::MediaFoundation::MF_ATTRIBUTE_TYPE> {
            unsafe { self.attrs.GetItemType(guidkey) }
        }
        fn CompareItem(&self, guidkey: *const GUID, value: *const PROPVARIANT) -> windows::core::Result<BOOL> {
            unsafe { self.attrs.CompareItem(guidkey, value) }
        }
        fn Compare(&self, ptheirs: Option<&IMFAttributes>, matchtype: windows::Win32::Media::MediaFoundation::MF_ATTRIBUTES_MATCH_TYPE) -> windows::core::Result<BOOL> {
            unsafe { self.attrs.Compare(ptheirs, matchtype) }
        }
        fn GetUINT32(&self, guidkey: *const GUID) -> windows::core::Result<u32> {
            unsafe { self.attrs.GetUINT32(guidkey) }
        }
        fn GetUINT64(&self, guidkey: *const GUID) -> windows::core::Result<u64> {
            unsafe { self.attrs.GetUINT64(guidkey) }
        }
        fn GetDouble(&self, guidkey: *const GUID) -> windows::core::Result<f64> {
            unsafe { self.attrs.GetDouble(guidkey) }
        }
        fn GetGUID(&self, guidkey: *const GUID) -> windows::core::Result<GUID> {
            unsafe { self.attrs.GetGUID(guidkey) }
        }
        fn GetStringLength(&self, guidkey: *const GUID) -> windows::core::Result<u32> {
            unsafe { self.attrs.GetStringLength(guidkey) }
        }
        fn GetString(&self, guidkey: *const GUID, pwszvalue: PWSTR, cchbufsize: u32, pcchlength: *mut u32) -> windows::core::Result<()> {
            unsafe {
                let slice = if pwszvalue.is_null() {
                    &mut []
                } else {
                    std::slice::from_raw_parts_mut(pwszvalue.0, cchbufsize as usize)
                };
                self.attrs.GetString(
                    guidkey,
                    slice,
                    if pcchlength.is_null() { None } else { Some(pcchlength) },
                )
            }
        }
        fn GetAllocatedString(&self, guidkey: *const GUID, ppwszvalue: *mut PWSTR, pcchlength: *mut u32) -> windows::core::Result<()> {
            unsafe { self.attrs.GetAllocatedString(guidkey, ppwszvalue, pcchlength) }
        }
        fn GetBlobSize(&self, guidkey: *const GUID) -> windows::core::Result<u32> {
            unsafe { self.attrs.GetBlobSize(guidkey) }
        }
        fn GetBlob(&self, guidkey: *const GUID, pbuf: *mut u8, cbbufsize: u32, pcbblobsize: *mut u32) -> windows::core::Result<()> {
            unsafe {
                let slice = if pbuf.is_null() {
                    &mut []
                } else {
                    std::slice::from_raw_parts_mut(pbuf, cbbufsize as usize)
                };
                self.attrs.GetBlob(
                    guidkey,
                    slice,
                    if pcbblobsize.is_null() { None } else { Some(pcbblobsize) },
                )
            }
        }
        fn GetAllocatedBlob(&self, guidkey: *const GUID, ppbuf: *mut *mut u8, pcbsize: *mut u32) -> windows::core::Result<()> {
            unsafe { self.attrs.GetAllocatedBlob(guidkey, ppbuf, pcbsize) }
        }
        fn GetUnknown(&self, guidkey: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> windows::core::Result<()> {
            unsafe {
                let unk: windows::core::IUnknown = self.attrs.GetUnknown(guidkey)?;
                unk.query(riid, ppv).ok()
            }
        }
        fn SetItem(&self, guidkey: *const GUID, value: *const PROPVARIANT) -> windows::core::Result<()> {
            unsafe { self.attrs.SetItem(guidkey, value) }
        }
        fn DeleteItem(&self, guidkey: *const GUID) -> windows::core::Result<()> {
            unsafe { self.attrs.DeleteItem(guidkey) }
        }
        fn DeleteAllItems(&self) -> windows::core::Result<()> {
            unsafe { self.attrs.DeleteAllItems() }
        }
        fn SetUINT32(&self, guidkey: *const GUID, unvalue: u32) -> windows::core::Result<()> {
            unsafe { self.attrs.SetUINT32(guidkey, unvalue) }
        }
        fn SetUINT64(&self, guidkey: *const GUID, unvalue: u64) -> windows::core::Result<()> {
            unsafe { self.attrs.SetUINT64(guidkey, unvalue) }
        }
        fn SetDouble(&self, guidkey: *const GUID, fvalue: f64) -> windows::core::Result<()> {
            unsafe { self.attrs.SetDouble(guidkey, fvalue) }
        }
        fn SetGUID(&self, guidkey: *const GUID, guidvalue: *const GUID) -> windows::core::Result<()> {
            unsafe { self.attrs.SetGUID(guidkey, guidvalue) }
        }
        fn SetString(&self, guidkey: *const GUID, wszvalue: &PCWSTR) -> windows::core::Result<()> {
            unsafe { self.attrs.SetString(guidkey, *wszvalue) }
        }
        fn SetBlob(&self, guidkey: *const GUID, pbuf: *const u8, cbbufsize: u32) -> windows::core::Result<()> {
            unsafe {
                let slice = if pbuf.is_null() {
                    &[]
                } else {
                    std::slice::from_raw_parts(pbuf, cbbufsize as usize)
                };
                self.attrs.SetBlob(guidkey, slice)
            }
        }
        fn SetUnknown(&self, guidkey: *const GUID, punknown: Option<&windows::core::IUnknown>) -> windows::core::Result<()> {
            unsafe { self.attrs.SetUnknown(guidkey, punknown) }
        }
        fn LockStore(&self) -> windows::core::Result<()> {
            unsafe { self.attrs.LockStore() }
        }
        fn UnlockStore(&self) -> windows::core::Result<()> {
            unsafe { self.attrs.UnlockStore() }
        }
        fn GetCount(&self) -> windows::core::Result<u32> {
            unsafe { self.attrs.GetCount() }
        }
        fn GetItemByIndex(&self, unindex: u32, pguidkey: *mut GUID, pvalue: *mut PROPVARIANT) -> windows::core::Result<()> {
            unsafe {
                self.attrs.GetItemByIndex(
                    unindex,
                    pguidkey,
                    if pvalue.is_null() { None } else { Some(pvalue) },
                )
            }
        }
        fn CopyAllItems(&self, pdest: Option<&IMFAttributes>) -> windows::core::Result<()> {
            unsafe { self.attrs.CopyAllItems(pdest) }
        }
    }

    impl IMFActivate_Impl for MirrorActivate_Impl {
        fn ActivateObject(&self, riid: *const GUID, ppv: *mut *mut c_void) -> windows::core::Result<()> {
            if ppv.is_null() {
                return Err(E_POINTER.into());
            }
            unsafe { *ppv = std::ptr::null_mut() };
            let mut cached = self.source.lock().unwrap();
            if let Some(src) = cached.as_ref() {
                return unsafe { src.query(riid, ppv).ok() };
            }
            let src: IMFMediaSourceEx = MirrorMediaSource::new()?.into();
            unsafe { src.query(riid, ppv).ok()? };
            *cached = Some(src);
            Ok(())
        }

        fn ShutdownObject(&self) -> windows::core::Result<()> {
            let source = self.source.lock().unwrap().take();
            if let Some(source) = source {
                unsafe { source.Shutdown()? };
            }
            Ok(())
        }

        fn DetachObject(&self) -> windows::core::Result<()> {
            let source = self.source.lock().unwrap().take();
            drop(source);
            Ok(())
        }
    }

    // ── Physical Camera Reader (opened ONLY while streaming!) ────────────────

    #[derive(Clone, Copy)]
    enum PixelFmt {
        Nv12,
        Yuy2,
        Rgb32,
    }

    #[derive(Clone)]
    struct ActiveReader {
        reader: IMFSourceReader,
        source: IMFMediaSource,
        width: usize,
        height: usize,
        stride: usize,
        fmt: PixelFmt,
    }

    fn open_physical_camera(
        target_w: u32,
        target_h: u32,
        target_fps: u32,
    ) -> windows::core::Result<ActiveReader> {
        unsafe {
            let mut enum_attrs = None;
            MFCreateAttributes(&mut enum_attrs, 1)?;
            let enum_attrs = enum_attrs.unwrap();
            enum_attrs.SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )?;

            let mut devices: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count = 0u32;
            MFEnumDeviceSources(&enum_attrs, &mut devices, &mut count)?;
            if devices.is_null() {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }

            let slice = std::slice::from_raw_parts_mut(devices, count as usize);
            let mut chosen_source: Option<IMFMediaSource> = None;

            for dev in slice.iter().flatten() {
                // Skip our own virtual camera to avoid recursion
                let mut name_ptr = PWSTR::null();
                let mut name_len = 0u32;
                let mut is_self = false;
                if dev
                    .GetAllocatedString(
                        &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
                        &mut name_ptr,
                        &mut name_len,
                    )
                    .is_ok()
                    && !name_ptr.is_null()
                {
                    let name = name_ptr.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(name_ptr.0 as *const c_void));
                    if name.eq_ignore_ascii_case(FRIENDLY_NAME) || name.contains("V-Control") {
                        is_self = true;
                    }
                }
                if is_self {
                    continue;
                }
                if let Ok(src) = dev.ActivateObject::<IMFMediaSource>() {
                    chosen_source = Some(src);
                    break;
                }
            }
            // The array owns one COM reference per slot, including skipped
            // devices and entries after the selected source.
            std::ptr::drop_in_place(slice);
            CoTaskMemFree(Some(devices as *const c_void));

            let source = chosen_source.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, None)?;

            // Request NV12 first (zero-copy friendly for FrameServer), fallback to YUY2 / RGB32
            let mut selected_fmt = PixelFmt::Nv12;
            let try_formats = [
                (MFVideoFormat_NV12, PixelFmt::Nv12),
                (MFVideoFormat_YUY2, PixelFmt::Yuy2),
                (MFVideoFormat_RGB32, PixelFmt::Rgb32),
            ];
            for (sub, fmt) in try_formats {
                let mt = MFCreateMediaType()?;
                mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                mt.SetGUID(&MF_MT_SUBTYPE, &sub)?;
                let _ = mt.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(target_w, target_h));
                let _ = mt.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(target_fps, 1));
                if reader
                    .SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &mt)
                    .is_ok()
                {
                    selected_fmt = fmt;
                    break;
                }
            }

            let cur = reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)?;
            let packed = cur.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(pack_u64(target_w, target_h));
            let width = (packed >> 32) as usize;
            let height = (packed & 0xFFFF_FFFF) as usize;
            let default_stride = cur
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|v| (v as i32).unsigned_abs() as usize)
                .unwrap_or(match selected_fmt {
                    PixelFmt::Nv12 => width,
                    PixelFmt::Yuy2 => width * 2,
                    PixelFmt::Rgb32 => width * 4,
                });

            Ok(ActiveReader {
                reader,
                source,
                width,
                height,
                stride: default_stride,
                fmt: selected_fmt,
            })
        }
    }

    // ── IMFMediaSourceEx + IMFMediaStream ────────────────────────────────────

    struct SourceInner {
        shutdown: bool,
        pd: IMFPresentationDescriptor,
        source_attrs: IMFAttributes,
        stream: Option<ComObject<MirrorMediaStream>>,
        stream_state: std::sync::Arc<Mutex<StreamInner>>,
    }

    impl SourceInner {
        fn stream_for(&mut self, source: IMFMediaSource) -> windows::core::Result<IMFMediaStream> {
            if let Some(stream) = &self.stream {
                return Ok(stream.to_interface());
            }
            let stream = ComObject::new(MirrorMediaStream::new(source, self.stream_state.clone())?);
            let interface = stream.to_interface();
            self.stream = Some(stream);
            Ok(interface)
        }
    }

    struct StreamInner {
        shutdown: bool,
        started: bool,
        sd: IMFStreamDescriptor,
        attrs: IMFAttributes,
        reader: Option<ActiveReader>,
        width: u32,
        height: u32,
        fps: u32,
    }

    fn build_nv12_type(w: u32, h: u32, fps: u32) -> windows::core::Result<IMFMediaType> {
        unsafe {
            let mt = MFCreateMediaType()?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            mt.SetUINT32(&MF_MT_INTERLACE_MODE, MF_VIDEO_INTERLACE_PROGRESSIVE)?;
            mt.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(w, h))?;
            mt.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))?;
            mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))?;
            mt.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
            Ok(mt)
        }
    }

    // One successful startup per source, including all reader reopenings.
    // Drop runs on constructor errors as well as final COM release.
    struct MfRuntime;
    impl Drop for MfRuntime {
        fn drop(&mut self) {
            unsafe { let _ = MFShutdown(); }
        }
    }

    #[implement(IMFMediaSourceEx, IMFGetService, IKsControl)]
    struct MirrorMediaSource {
        events: IMFMediaEventQueue,
        inner: Mutex<SourceInner>,
        _runtime: MfRuntime, // drop after the event queue and source state
    }

    impl MirrorMediaSource {
        fn new() -> windows::core::Result<Self> {
            unsafe {
                MFStartup(MF_VERSION, 0)?;
                let runtime = MfRuntime;
                let events = MFCreateEventQueue()?;

                let w = 1280u32;
                let h = 720u32;
                let fps = 30u32;
                let mt = build_nv12_type(w, h, fps)?;
                let sd = MFCreateStreamDescriptor(STREAM_ID, &[Some(mt.clone())])?;
                let handler = sd.GetMediaTypeHandler()?;
                handler.SetCurrentMediaType(&mt)?;

                let mut stream_attrs = None;
                MFCreateAttributes(&mut stream_attrs, 4)?;
                let stream_attrs = stream_attrs.unwrap();
                stream_attrs.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, STREAM_ID)?;
                stream_attrs.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
                stream_attrs.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
                stream_attrs.SetUINT32(&MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, 1)?;

                let pd = MFCreatePresentationDescriptor(Some(&[Some(sd.clone())]))?;
                pd.SelectStream(0)?;

                let mut source_attrs = None;
                MFCreateAttributes(&mut source_attrs, 2)?;
                let source_attrs = source_attrs.unwrap();

                #[allow(clippy::arc_with_non_send_sync)]
                let stream_state = std::sync::Arc::new(Mutex::new(StreamInner {
                    shutdown: false,
                    started: false,
                    sd,
                    attrs: stream_attrs,
                    reader: None,
                    width: w,
                    height: h,
                    fps,
                }));

                Ok(Self {
                    events,
                    _runtime: runtime,
                    inner: Mutex::new(SourceInner {
                        shutdown: false,
                        pd,
                        source_attrs,
                        stream: None,
                        stream_state,
                    }),
                })
            }
        }
    }

    impl IMFMediaEventGenerator_Impl for MirrorMediaSource_Impl {
        fn GetEvent(
            &self,
            dwflags: windows::Win32::Media::MediaFoundation::MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS,
        ) -> windows::core::Result<IMFMediaEvent> {
            unsafe { self.events.GetEvent(dwflags.0) }
        }
        fn BeginGetEvent(
            &self,
            pcallback: Option<&IMFAsyncCallback>,
            punkstate: Option<&windows::core::IUnknown>,
        ) -> windows::core::Result<()> {
            unsafe { self.events.BeginGetEvent(pcallback, punkstate) }
        }
        fn EndGetEvent(
            &self,
            presult: Option<&IMFAsyncResult>,
        ) -> windows::core::Result<IMFMediaEvent> {
            unsafe { self.events.EndGetEvent(presult) }
        }
        fn QueueEvent(
            &self,
            met: u32,
            guidextendedtype: *const GUID,
            hrstatus: HRESULT,
            pvvalue: *const PROPVARIANT,
        ) -> windows::core::Result<()> {
            unsafe {
                self.events
                    .QueueEventParamVar(met, guidextendedtype, hrstatus, pvvalue)
            }
        }
    }

    impl IMFMediaSource_Impl for MirrorMediaSource_Impl {
        fn GetCharacteristics(&self) -> windows::core::Result<u32> {
            // MFMEDIASOURCE_IS_LIVE = 0x1
            Ok(0x1)
        }

        fn CreatePresentationDescriptor(&self) -> windows::core::Result<IMFPresentationDescriptor> {
            let guard = self.inner.lock().unwrap();
            if guard.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }
            unsafe { guard.pd.Clone() }
        }

        fn Start(
            &self,
            _ppresentationdescriptor: Option<&IMFPresentationDescriptor>,
            _pguidtimeformat: *const GUID,
            pvarstartposition: *const PROPVARIANT,
        ) -> windows::core::Result<()> {
            let mut guard = self.inner.lock().unwrap();
            if guard.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }

            let stream_iface = guard.stream_for(unsafe { self.cast()? })?;

            // Open the physical camera ONLY now (on-demand!)
            {
                let mut st = guard.stream_state.lock().unwrap();
                if st.reader.is_none() {
                    if let Ok(r) = open_physical_camera(st.width, st.height, st.fps) {
                        st.reader = Some(r);
                    }
                }
                st.started = true;
            }

            unsafe {
                self.events.QueueEventParamUnk(
                    ME_NEW_STREAM,
                    &GUID::zeroed(),
                    S_OK,
                    &stream_iface,
                )?;
                let var = if pvarstartposition.is_null() {
                    PROPVARIANT::default()
                } else {
                    (*pvarstartposition).clone()
                };
                self.events
                    .QueueEventParamVar(ME_SOURCE_STARTED, &GUID::zeroed(), S_OK, &var)?;
                stream_iface.QueueEvent(ME_STREAM_STARTED, &GUID::zeroed(), S_OK, &var)?;
            }
            Ok(())
        }

        fn Stop(&self) -> windows::core::Result<()> {
            let guard = self.inner.lock().unwrap();
            if guard.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }
            let reader = {
                let mut st = guard.stream_state.lock().unwrap();
                st.started = false;
                st.reader.take()
            };
            let result = unsafe {
                if let Some(s) = &guard.stream {
                    let _ = s.events.QueueEventParamVar(
                        ME_STREAM_STOPPED, &GUID::zeroed(), S_OK, std::ptr::null(),
                    );
                }
                self.events.QueueEventParamVar(
                    ME_SOURCE_STOPPED,
                    &GUID::zeroed(),
                    S_OK,
                    std::ptr::null(),
                )
            };
            drop(guard);
            // Interrupt a synchronous read without holding either state lock.
            if let Some(reader) = reader {
                unsafe { let _ = reader.source.Shutdown(); }
            }
            result
        }

        fn Pause(&self) -> windows::core::Result<()> {
            Err(windows::Win32::Foundation::E_NOTIMPL.into())
        }

        fn Shutdown(&self) -> windows::core::Result<()> {
            let mut guard = self.inner.lock().unwrap();
            if guard.shutdown {
                return Ok(());
            }
            guard.shutdown = true;
            let reader = {
                let mut st = guard.stream_state.lock().unwrap();
                st.shutdown = true;
                st.started = false;
                st.reader.take()
            };
            let stream = guard.stream.take();
            drop(guard);
            unsafe {
                if let Some(stream) = stream {
                    let _ = stream.events.Shutdown();
                }
                let _ = self.events.Shutdown();
                if let Some(reader) = reader {
                    let _ = reader.source.Shutdown();
                }
            }
            Ok(())
        }
    }

    impl IMFMediaSourceEx_Impl for MirrorMediaSource_Impl {
        fn GetSourceAttributes(&self) -> windows::core::Result<IMFAttributes> {
            let guard = self.inner.lock().unwrap();
            Ok(guard.source_attrs.clone())
        }

        fn GetStreamAttributes(&self, dwstreamidentifier: u32) -> windows::core::Result<IMFAttributes> {
            if dwstreamidentifier != STREAM_ID {
                return Err(E_INVALIDARG.into());
            }
            let guard = self.inner.lock().unwrap();
            let st = guard.stream_state.lock().unwrap();
            Ok(st.attrs.clone())
        }

        fn SetD3DManager(&self, _pmanager: Option<&windows::core::IUnknown>) -> windows::core::Result<()> {
            Ok(())
        }
    }

    impl IMFGetService_Impl for MirrorMediaSource_Impl {
        fn GetService(
            &self,
            _guidservice: *const GUID,
            _riid: *const GUID,
            ppvobject: *mut *mut c_void,
        ) -> windows::core::Result<()> {
            if !ppvobject.is_null() {
                unsafe { *ppvobject = std::ptr::null_mut() };
            }
            Err(E_NOINTERFACE.into())
        }
    }

    impl IKsControl_Impl for MirrorMediaSource_Impl {
        fn KsProperty(
            &self,
            _property: *const KSIDENTIFIER,
            _propertylength: u32,
            _propertydata: *mut c_void,
            _datalength: u32,
            bytesreturned: *mut u32,
        ) -> windows::core::Result<()> {
            if !bytesreturned.is_null() {
                unsafe { *bytesreturned = 0 };
            }
            Err(E_NOTIMPL.into())
        }

        fn KsMethod(
            &self,
            _method: *const KSIDENTIFIER,
            _methodlength: u32,
            _methoddata: *mut c_void,
            _datalength: u32,
            bytesreturned: *mut u32,
        ) -> windows::core::Result<()> {
            if !bytesreturned.is_null() {
                unsafe { *bytesreturned = 0 };
            }
            Err(E_NOTIMPL.into())
        }

        fn KsEvent(
            &self,
            _event: *const KSIDENTIFIER,
            _eventlength: u32,
            _eventdata: *mut c_void,
            _datalength: u32,
            bytesreturned: *mut u32,
        ) -> windows::core::Result<()> {
            if !bytesreturned.is_null() {
                unsafe { *bytesreturned = 0 };
            }
            Err(E_NOTIMPL.into())
        }
    }

    // ── IMFMediaStream ───────────────────────────────────────────────────────

    #[implement(IMFMediaStream, IKsControl)]
    struct MirrorMediaStream {
        source: Weak<IMFMediaSource>,
        events: IMFMediaEventQueue,
        state: std::sync::Arc<Mutex<StreamInner>>,
        read_lock: Mutex<()>,
    }

    impl MirrorMediaStream {
        fn new(
            source: IMFMediaSource,
            state: std::sync::Arc<Mutex<StreamInner>>,
        ) -> windows::core::Result<Self> {
            let events = unsafe { MFCreateEventQueue()? };
            Ok(Self {
                source: source.downgrade()?,
                events,
                state,
                read_lock: Mutex::new(()),
            })
        }
    }

    impl IMFMediaEventGenerator_Impl for MirrorMediaStream_Impl {
        fn GetEvent(
            &self,
            dwflags: windows::Win32::Media::MediaFoundation::MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS,
        ) -> windows::core::Result<IMFMediaEvent> {
            unsafe { self.events.GetEvent(dwflags.0) }
        }
        fn BeginGetEvent(
            &self,
            pcallback: Option<&IMFAsyncCallback>,
            punkstate: Option<&windows::core::IUnknown>,
        ) -> windows::core::Result<()> {
            unsafe { self.events.BeginGetEvent(pcallback, punkstate) }
        }
        fn EndGetEvent(
            &self,
            presult: Option<&IMFAsyncResult>,
        ) -> windows::core::Result<IMFMediaEvent> {
            unsafe { self.events.EndGetEvent(presult) }
        }
        fn QueueEvent(
            &self,
            met: u32,
            guidextendedtype: *const GUID,
            hrstatus: HRESULT,
            pvvalue: *const PROPVARIANT,
        ) -> windows::core::Result<()> {
            unsafe {
                self.events
                    .QueueEventParamVar(met, guidextendedtype, hrstatus, pvvalue)
            }
        }
    }

    impl IMFMediaStream_Impl for MirrorMediaStream_Impl {
        fn GetMediaSource(&self) -> windows::core::Result<IMFMediaSource> {
            if self.state.lock().unwrap().shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }
            self.source.upgrade().ok_or_else(|| MF_E_SHUTDOWN.into())
        }

        fn GetStreamDescriptor(&self) -> windows::core::Result<IMFStreamDescriptor> {
            let st = self.state.lock().unwrap();
            if st.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }
            Ok(st.sd.clone())
        }

        fn RequestSample(
            &self,
            ptoken: Option<&windows::core::IUnknown>,
        ) -> windows::core::Result<()> {
            // Keep MF alive until the locally retained reader and sample are gone.
            let _source = self.GetMediaSource()?;
            // Serialize reads only. Stop and Shutdown must never wait on this lock.
            let _read = self.read_lock.lock().unwrap();
            let active = {
                let st = self.state.lock().unwrap();
                if st.shutdown {
                    return Err(MF_E_SHUTDOWN.into());
                }
                st.reader.clone().ok_or(windows::Win32::Foundation::E_FAIL)?
            };

            unsafe {
                let mut stream_idx = 0u32;
                let mut flags = 0u32;
                let mut timestamp = 0i64;
                let mut sample = None;
                active.reader.ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    Some(&mut stream_idx),
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )?;

                if let Some(sample) = sample {
                    // Mirror pixel buffer in-place (0 allocations!)
                    if let Ok(buf) = sample.ConvertToContiguousBuffer() {
                        if let Ok(buf2d) = buf.cast::<IMF2DBuffer>() {
                            let mut scan0 = std::ptr::null_mut();
                            let mut pitch = 0i32;
                            if buf2d.Lock2D(&mut scan0, &mut pitch).is_ok() && !scan0.is_null() {
                                let stride = pitch.unsigned_abs() as usize;
                                let total_len = match active.fmt {
                                    PixelFmt::Nv12 => stride * (active.height + active.height / 2),
                                    PixelFmt::Yuy2 | PixelFmt::Rgb32 => stride * active.height,
                                };
                                let slice = std::slice::from_raw_parts_mut(scan0, total_len);
                                match active.fmt {
                                    PixelFmt::Nv12 => mirror::mirror_nv12_inplace(
                                        slice,
                                        active.width,
                                        active.height,
                                        stride,
                                    ),
                                    PixelFmt::Yuy2 => mirror::mirror_yuy2_inplace(
                                        slice,
                                        active.width,
                                        active.height,
                                        stride,
                                    ),
                                    PixelFmt::Rgb32 => mirror::mirror_rgb32_inplace(
                                        slice,
                                        active.width,
                                        active.height,
                                        stride,
                                    ),
                                }
                                let _ = buf2d.Unlock2D();
                            }
                        } else {
                            let mut ptr = std::ptr::null_mut();
                            let mut cur_len = 0u32;
                            if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() && !ptr.is_null() {
                                let slice = std::slice::from_raw_parts_mut(ptr, cur_len as usize);
                                match active.fmt {
                                    PixelFmt::Nv12 => mirror::mirror_nv12_inplace(
                                        slice,
                                        active.width,
                                        active.height,
                                        active.stride,
                                    ),
                                    PixelFmt::Yuy2 => mirror::mirror_yuy2_inplace(
                                        slice,
                                        active.width,
                                        active.height,
                                        active.stride,
                                    ),
                                    PixelFmt::Rgb32 => mirror::mirror_rgb32_inplace(
                                        slice,
                                        active.width,
                                        active.height,
                                        active.stride,
                                    ),
                                }
                                let _ = buf.Unlock();
                            }
                        }
                    }

                    if let Some(tok) = ptoken {
                        let _ = sample.SetUnknown(&MFSampleExtension_Token, tok);
                    }
                    // Stop may have closed or replaced the camera during ReadSample.
                    let st = self.state.lock().unwrap();
                    if st.shutdown {
                        return Err(MF_E_SHUTDOWN.into());
                    }
                    if !st.started
                        || st.reader.as_ref().map(|r| r.reader.as_raw()) != Some(active.reader.as_raw())
                    {
                        return Ok(());
                    }
                    self.events.QueueEventParamUnk(
                        ME_MEDIA_SAMPLE,
                        &GUID::zeroed(),
                        S_OK,
                        &sample,
                    )?;
                }
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::Media::MediaFoundation::MF_EVENT_FLAG_NO_WAIT;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }

        #[test]
        fn shutdown_object_releases_source_even_with_a_live_stream() -> windows::core::Result<()> {
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                let _apartment = Apartment;
                let activation: IMFActivate = MirrorActivate::new()?.into();
                let source: IMFMediaSource = activation.ActivateObject()?;
                assert_eq!(activation.ActivateObject::<IMFMediaSource>()?, source);
                let weak = source.downgrade()?;
                // Exercise the real COM stream without opening a physical camera.
                let stream = source.cast_object::<MirrorMediaSource>()?
                    .inner.lock().unwrap().stream_for(source.clone())?;
                assert_eq!(stream.GetMediaSource()?, source);
                let object = stream.cast_object::<MirrorMediaStream>()?;
                let read = object.read_lock.lock().unwrap();
                source.Stop()?;
                activation.ShutdownObject()?;
                drop(read);
                assert_eq!(stream.GetMediaSource().unwrap_err().code(), MF_E_SHUTDOWN);
                assert_eq!(stream.RequestSample(None).unwrap_err().code(), MF_E_SHUTDOWN);
                assert_eq!(stream.GetEvent(MF_EVENT_FLAG_NO_WAIT).unwrap_err().code(), MF_E_SHUTDOWN);
                drop(source);
                assert!(weak.upgrade().is_none());
                activation.ShutdownObject()?;
            }
            Ok(())
        }

        #[test]
        fn detached_source_is_owned_by_the_caller() -> windows::core::Result<()> {
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                let _apartment = Apartment;
                let activation: IMFActivate = MirrorActivate::new()?.into();
                let source: IMFMediaSource = activation.ActivateObject()?;
                activation.DetachObject()?;
                let next: IMFMediaSource = activation.ActivateObject()?;
                assert_ne!(source, next);
                activation.ShutdownObject()?;
                source.CreatePresentationDescriptor()?;
                source.Shutdown()?;
            }
            Ok(())
        }
    }

    impl IKsControl_Impl for MirrorMediaStream_Impl {
        fn KsProperty(
            &self,
            _property: *const KSIDENTIFIER,
            _propertylength: u32,
            _propertydata: *mut c_void,
            _datalength: u32,
            bytesreturned: *mut u32,
        ) -> windows::core::Result<()> {
            if !bytesreturned.is_null() {
                unsafe { *bytesreturned = 0 };
            }
            Err(E_NOTIMPL.into())
        }

        fn KsMethod(
            &self,
            _method: *const KSIDENTIFIER,
            _methodlength: u32,
            _methoddata: *mut c_void,
            _datalength: u32,
            bytesreturned: *mut u32,
        ) -> windows::core::Result<()> {
            if !bytesreturned.is_null() {
                unsafe { *bytesreturned = 0 };
            }
            Err(E_NOTIMPL.into())
        }

        fn KsEvent(
            &self,
            _event: *const KSIDENTIFIER,
            _eventlength: u32,
            _eventdata: *mut c_void,
            _datalength: u32,
            bytesreturned: *mut u32,
        ) -> windows::core::Result<()> {
            if !bytesreturned.is_null() {
                unsafe { *bytesreturned = 0 };
            }
            Err(E_NOTIMPL.into())
        }
    }
}
