//! Scripting CLI client communicating with `VControlSvc` over `\\.\pipe\vcontrol-ipc`.
//!
//! Subcommands:
//! - `status [--json]`
//! - `set-fans auto | max | <rpm> | <rpm0> <rpm1> | curve <t:rpm,...> [<t:rpm,...>]`
//! - `profile <auto|performance|max> | --file <path> | --json <json>`
//! - `set-gpu-power <base|extra|boost>`
//! - `set-mux <hybrid|discrete>`
//! - `set-keyboard <on|off> [RRGGBB ...]`

use vcontrol_core::control::{
    CurvePoint, FAN_COUNT, FanSetting, GpuPower, Keyboard, MuxMode, Profile,
};
use vcontrol_core::protocol::{self, Request, Response, Status, ThermalMode};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, GENERIC_READ,
    GENERIC_WRITE, GetLastError, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
};
use windows::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows::Win32::Security::{
    CreateWellKnownSid, EqualSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_MAX_SID_SIZE, WinBuiltinAdministratorsSid, WinLocalSystemSid,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_NONE, OPEN_EXISTING, ReadFile, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::Pipes::WaitNamedPipeW;

use crate::security::to_wide_null;

const CONNECT_TIMEOUT_MS: u32 = 2_000;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

pub fn run_status_cli(args: &[String]) -> Result<(), String> {
    let as_json = args.iter().any(|a| a == "--json");
    match send_pipe_request(&Request::GetStatus)? {
        Response::Status(st) => {
            if as_json {
                let s = serde_json::to_string_pretty(&st)
                    .map_err(|e| format!("failed to serialize status: {e}"))?;
                println!("{s}");
            } else {
                print_human_status(&st);
            }
            Ok(())
        }
        Response::Error { code, message } => Err(format!("{code:?}: {message}")),
        other => Err(format!("unexpected response: {other:?}")),
    }
}

pub fn run_set_fans_cli(args: &[String]) -> Result<(), String> {
    let setting = parse_set_fans_args(args)?;
    setting.validate()?;
    match send_pipe_request(&Request::SetFans { setting })? {
        Response::Ok => {
            println!("OK");
            Ok(())
        }
        Response::Error { code, message } => Err(format!("{code:?}: {message}")),
        other => Err(format!("unexpected response: {other:?}")),
    }
}

pub fn run_profile_cli(args: &[String]) -> Result<(), String> {
    let profile = parse_profile_args(args)?;
    profile.fans.validate()?;
    match send_pipe_request(&Request::ApplyProfile { profile })? {
        Response::Ok => {
            println!("OK");
            Ok(())
        }
        Response::Error { code, message } => Err(format!("{code:?}: {message}")),
        other => Err(format!("unexpected response: {other:?}")),
    }
}

pub fn run_set_gpu_power_cli(args: &[String]) -> Result<(), String> {
    let level = parse_gpu_power_args(args)?;
    match send_pipe_request(&Request::SetGpuPower { level })? {
        Response::Ok => {
            println!("OK");
            Ok(())
        }
        Response::Error { code, message } => Err(format!("{code:?}: {message}")),
        other => Err(format!("unexpected response: {other:?}")),
    }
}

pub fn run_set_mux_cli(args: &[String]) -> Result<(), String> {
    let mode = parse_mux_args(args)?;
    match send_pipe_request(&Request::SetMuxMode { mode })? {
        Response::Ok => {
            println!("OK (reboot required for MUX mode change to take effect)");
            Ok(())
        }
        Response::Error { code, message } => Err(format!("{code:?}: {message}")),
        other => Err(format!("unexpected response: {other:?}")),
    }
}

pub fn run_set_keyboard_cli(args: &[String]) -> Result<(), String> {
    let keyboard = parse_keyboard_args(args)?;
    match send_pipe_request(&Request::SetKeyboard { keyboard })? {
        Response::Ok => {
            println!("OK");
            Ok(())
        }
        Response::Error { code, message } => Err(format!("{code:?}: {message}")),
        other => Err(format!("unexpected response: {other:?}")),
    }
}

pub fn parse_set_fans_args(args: &[String]) -> Result<FanSetting, String> {
    let Some(first) = args.first() else {
        return Err(
            "usage: set-fans <auto|max|RPM|RPM0 RPM1|curve T:RPM,T:RPM,... [T:RPM,...]>".into(),
        );
    };
    match first.to_ascii_lowercase().as_str() {
        "auto" => Ok(FanSetting::Auto),
        "max" => Ok(FanSetting::Max),
        "curve" => {
            let spec0 = args
                .get(1)
                .ok_or_else(|| "usage: set-fans curve <T:RPM,T:RPM,...> [T:RPM,...]".to_string())?;
            let c0 = parse_curve_spec(spec0)?;
            let c1 = match args.get(2) {
                Some(spec1) => parse_curve_spec(spec1)?,
                None => c0.clone(),
            };
            Ok(FanSetting::Curve { points: [c0, c1] })
        }
        _ => {
            let r0 = first
                .parse::<u32>()
                .map_err(|_| format!("invalid RPM or mode '{first}'"))?;
            let r1 = match args.get(1) {
                Some(s) => s.parse::<u32>().map_err(|_| format!("invalid fan 1 RPM '{s}'"))?,
                None => r0,
            };
            let mut rpm = [0u32; FAN_COUNT];
            rpm[0] = r0;
            rpm[1] = r1;
            Ok(FanSetting::Manual { rpm })
        }
    }
}

pub fn parse_curve_spec(spec: &str) -> Result<Vec<CurvePoint>, String> {
    let mut points = Vec::new();
    for pair in spec.split(',') {
        let trimmed = pair.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (t_str, r_str) = trimmed
            .split_once(':')
            .ok_or_else(|| format!("invalid curve point '{trimmed}', expected TEMP:RPM"))?;
        let temp_c = t_str
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("invalid temperature '{t_str}'"))?;
        let rpm = r_str
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("invalid RPM '{r_str}'"))?;
        points.push(CurvePoint { temp_c, rpm });
    }
    Ok(points)
}

pub fn parse_profile_args(args: &[String]) -> Result<Profile, String> {
    let Some(first) = args.first() else {
        return Err(
            "usage: profile <auto|performance|max|--file PATH|--json JSON>".into(),
        );
    };
    match first.to_ascii_lowercase().as_str() {
        "auto" => Ok(Profile {
            name: "Auto".into(),
            thermal: ThermalMode::Auto,
            fans: FanSetting::Auto,
            gpu_power: None,
        }),
        "performance" => Ok(Profile {
            name: "Performance".into(),
            thermal: ThermalMode::Performance,
            fans: FanSetting::Auto,
            gpu_power: None,
        }),
        "max" => Ok(Profile {
            name: "Max".into(),
            thermal: ThermalMode::Max,
            fans: FanSetting::Max,
            gpu_power: None,
        }),
        "--file" => {
            let path = args
                .get(1)
                .ok_or_else(|| "missing path after --file".to_string())?;
            let content = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read profile file '{path}': {e}"))?;
            serde_json::from_str::<Profile>(&content)
                .map_err(|e| format!("invalid profile JSON in '{path}': {e}"))
        }
        "--json" => {
            let raw = args
                .get(1)
                .ok_or_else(|| "missing JSON string after --json".to_string())?;
            serde_json::from_str::<Profile>(raw)
                .map_err(|e| format!("invalid profile JSON: {e}"))
        }
        other => Err(format!(
            "unknown profile '{other}' (expected auto, performance, max, --file, or --json)"
        )),
    }
}

pub fn parse_gpu_power_args(args: &[String]) -> Result<GpuPower, String> {
    let Some(first) = args.first() else {
        return Err("usage: set-gpu-power <base|extra|boost>".into());
    };
    match first.to_ascii_lowercase().as_str() {
        "base" => Ok(GpuPower::Base),
        "extra" => Ok(GpuPower::Extra),
        "boost" => Ok(GpuPower::Boost),
        other => Err(format!("invalid GPU power level '{other}' (expected base|extra|boost)")),
    }
}

pub fn parse_mux_args(args: &[String]) -> Result<MuxMode, String> {
    let Some(first) = args.first() else {
        return Err("usage: set-mux <hybrid|discrete>".into());
    };
    match first.to_ascii_lowercase().as_str() {
        "hybrid" => Ok(MuxMode::Hybrid),
        "discrete" => Ok(MuxMode::Discrete),
        other => Err(format!("invalid MUX mode '{other}' (expected hybrid|discrete)")),
    }
}

pub fn parse_keyboard_args(args: &[String]) -> Result<Keyboard, String> {
    let Some(first) = args.first() else {
        return Err("usage: set-keyboard <on|off> [RRGGBB ...]".into());
    };
    let on = match first.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" => true,
        "off" | "0" | "false" => false,
        other => return Err(format!("invalid keyboard state '{other}' (expected on|off)")),
    };
    let mut zones = [[0xFF, 0xDD, 0x00]; 4];
    if args.len() == 2 {
        let rgb = parse_hex_rgb(&args[1])?;
        zones = [rgb; 4];
    } else if args.len() > 2 {
        for (i, hex) in args[1..].iter().take(4).enumerate() {
            zones[i] = parse_hex_rgb(hex)?;
        }
    }
    Ok(Keyboard { on, zones })
}

pub fn parse_hex_rgb(input: &str) -> Result<[u8; 3], String> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 {
        return Err(format!("invalid RGB hex '{input}', expected RRGGBB"));
    }
    let r = u8::from_str_radix(&s[0..2], 16).map_err(|_| format!("invalid hex '{input}'"))?;
    let g = u8::from_str_radix(&s[2..4], 16).map_err(|_| format!("invalid hex '{input}'"))?;
    let b = u8::from_str_radix(&s[4..6], 16).map_err(|_| format!("invalid hex '{input}'"))?;
    Ok([r, g, b])
}

fn print_human_status(st: &Status) {
    println!(
        "Device : {} (Board {} / BIOS {})",
        st.model, st.board_id, st.bios_version
    );
    let feat_list: Vec<&str> = st.features.iter().map(|f| f.as_str()).collect();
    println!(
        "Access : {} (features: [{}])",
        if st.read_only { "read-only" } else { "verified" },
        feat_list.join(", ")
    );
    println!(
        "Thermal: mode={:?}, fans={:?}, override={}",
        st.mode, st.fans, st.thermal_override
    );
    println!(
        "Sensors: fans={:?} RPM, CPU={:?} C, GPU={:?} C ({:?} W)",
        st.fan_rpm, st.cpu_temp_c, st.gpu_temp_c, st.gpu_power_w
    );
    println!(
        "Extras : gpu_power={:?}, mux={:?}, keyboard={:?}",
        st.gpu_power_level,
        st.mux,
        st.keyboard.map(|k| k.on)
    );
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub fn send_pipe_request(request: &impl serde::Serialize) -> Result<Response, String> {
    let mut payload =
        serde_json::to_vec(request).map_err(|e| format!("failed to serialize request: {e}"))?;
    payload.push(b'\n');
    if payload.len() > protocol::MAX_REQUEST_BYTES {
        return Err(format!(
            "request exceeds MAX_REQUEST_BYTES ({})",
            protocol::MAX_REQUEST_BYTES
        ));
    }

    let wide = to_wide_null(protocol::PIPE_NAME);
    unsafe {
        let waited = WaitNamedPipeW(PCWSTR(wide.as_ptr()), CONNECT_TIMEOUT_MS);
        if !waited.as_bool() {
            let err = GetLastError();
            if err == ERROR_FILE_NOT_FOUND || err == ERROR_PIPE_BUSY {
                return Err(format!(
                    "VControlSvc pipe {} unavailable (Win32 error {}); is VControlSvc running?",
                    protocol::PIPE_NAME,
                    err.0
                ));
            }
        }
    }

    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            HANDLE::default(),
        )
    }
    .map_err(|e| format!("failed to open {}: {e}", protocol::PIPE_NAME))?;

    if handle == INVALID_HANDLE_VALUE {
        return Err("CreateFileW returned INVALID_HANDLE_VALUE".into());
    }
    let handle = OwnedHandle(handle);

    verify_pipe_owner(handle.0)?;

    let mut offset = 0usize;
    while offset < payload.len() {
        let mut written = 0u32;
        unsafe {
            WriteFile(handle.0, Some(&payload[offset..]), Some(&mut written), None)
                .map_err(|e| format!("pipe write failed: {e}"))?;
        }
        if written == 0 {
            return Err("pipe write transferred 0 bytes".into());
        }
        offset += written as usize;
    }

    let mut out = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    loop {
        let mut read = 0u32;
        let res = unsafe { ReadFile(handle.0, Some(&mut chunk), Some(&mut read), None) };
        if let Err(e) = res {
            let code = unsafe { GetLastError() };
            if code == ERROR_BROKEN_PIPE {
                break;
            }
            return Err(format!("pipe read failed: {e}"));
        }
        if read == 0 {
            break;
        }
        let slice = &chunk[..read as usize];
        if let Some(pos) = slice.iter().position(|&b| b == b'\n') {
            out.extend_from_slice(&slice[..pos]);
            break;
        }
        if out.len() + slice.len() > MAX_RESPONSE_BYTES {
            return Err("service response exceeded 1 MB".into());
        }
        out.extend_from_slice(slice);
    }

    if out.last() == Some(&b'\r') {
        out.pop();
    }
    serde_json::from_slice::<Response>(&out)
        .map_err(|e| format!("invalid JSON response from service: {e}"))
}

fn verify_pipe_owner(pipe: HANDLE) -> Result<(), String> {
    let mut owner_sid = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    let status = unsafe {
        GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner_sid),
            None,
            None,
            None,
            Some(&mut sd),
        )
    };
    if status.0 != 0 {
        return Err(format!(
            "failed to query pipe owner SID (error {})",
            status.0
        ));
    }
    struct SdGuard(PSECURITY_DESCRIPTOR);
    impl Drop for SdGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                unsafe {
                    let _ = LocalFree(HLOCAL(self.0.0));
                }
            }
        }
    }
    let _guard = SdGuard(sd);

    if owner_sid.0.is_null() {
        return Err("pipe security descriptor has no owner SID".into());
    }
    if matches_well_known(owner_sid, WinLocalSystemSid)
        || matches_well_known(owner_sid, WinBuiltinAdministratorsSid)
    {
        Ok(())
    } else {
        Err("refusing pipe connection: server is not owned by SYSTEM or Administrators".into())
    }
}

fn matches_well_known(
    sid: PSID,
    kind: windows::Win32::Security::WELL_KNOWN_SID_TYPE,
) -> bool {
    let mut buf = [0u8; SECURITY_MAX_SID_SIZE as usize];
    let mut size = buf.len() as u32;
    let target = PSID(buf.as_mut_ptr().cast());
    unsafe {
        CreateWellKnownSid(kind, PSID::default(), target, &mut size).is_ok()
            && EqualSid(sid, target).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_set_fans_modes_and_curves() {
        assert_eq!(
            parse_set_fans_args(&["auto".into()]).unwrap(),
            FanSetting::Auto
        );
        assert_eq!(
            parse_set_fans_args(&["max".into()]).unwrap(),
            FanSetting::Max
        );
        assert_eq!(
            parse_set_fans_args(&["3200".into()]).unwrap(),
            FanSetting::Manual { rpm: [3200, 3200] }
        );
        assert_eq!(
            parse_set_fans_args(&["3000".into(), "3600".into()]).unwrap(),
            FanSetting::Manual { rpm: [3000, 3600] }
        );

        let curve =
            parse_set_fans_args(&["curve".into(), "45:2200,75:4800".into()]).unwrap();
        assert!(curve.validate().is_ok());
        assert_eq!(
            curve,
            FanSetting::Curve {
                points: [
                    vec![
                        CurvePoint { temp_c: 45, rpm: 2200 },
                        CurvePoint { temp_c: 75, rpm: 4800 }
                    ],
                    vec![
                        CurvePoint { temp_c: 45, rpm: 2200 },
                        CurvePoint { temp_c: 75, rpm: 4800 }
                    ]
                ]
            }
        );
    }

    #[test]
    fn parses_profile_presets_and_json() {
        let p = parse_profile_args(&["performance".into()]).unwrap();
        assert_eq!(p.thermal, ThermalMode::Performance);
        assert_eq!(p.fans, FanSetting::Auto);

        let raw = r#"{"name":"Quiet","thermal":"Auto","fans":{"Manual":{"rpm":[2400,2600]}},"gpu_power":"Base"}"#;
        let parsed = parse_profile_args(&["--json".into(), raw.into()]).unwrap();
        assert_eq!(parsed.name, "Quiet");
        assert_eq!(parsed.gpu_power, Some(GpuPower::Base));
        assert!(parsed.fans.validate().is_ok());
    }

    #[test]
    fn parses_keyboard_and_mux_args() {
        let kb = parse_keyboard_args(&["on".into(), "#FFDD00".into()]).unwrap();
        assert!(kb.on);
        assert_eq!(kb.zones, [[0xFF, 0xDD, 0x00]; 4]);

        assert_eq!(
            parse_mux_args(&["discrete".into()]).unwrap(),
            MuxMode::Discrete
        );
        assert_eq!(
            parse_gpu_power_args(&["boost".into()]).unwrap(),
            GpuPower::Boost
        );
    }
}
