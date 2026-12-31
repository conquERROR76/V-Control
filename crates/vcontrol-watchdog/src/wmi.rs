//! Minimal WMI client for `vcontrol-watchdog`.
//! Reads hardware `BoardID` and `BIOS` version directly (never trusts heartbeat
//! alone for board allow-list checks) and executes only the safe Auto handback
//! opcodes (`0x27 {0}` and `0x1A {1}`) on a dedicated worker thread with timeout.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows::core::{BSTR, IUnknown, Interface, VARIANT};
use windows::Win32::Foundation::RPC_E_TOO_LATE;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoInitializeSecurity, CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{
    InitVariantFromBuffer, VariantGetElementCount, VariantToBuffer, VariantToUInt32,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE, WbemLocator,
};

use vcontrol_core::handback::HandbackBackend;
use vcontrol_core::wmi_lock::WmiLock;

const WMI_TIMEOUT: Duration = Duration::from_secs(3);
const HP_CMD_GROUP_THERMAL: i32 = 0x20008;
const OPCODE_FORBIDDEN_SET_FAN_LEVEL: u32 = 0x2E;

enum Cmd {
    ReadBoardBios(mpsc::Sender<Result<(String, String), String>>),
    BiosCall {
        opcode: u32,
        payload: Vec<u8>,
        reply: mpsc::Sender<Result<Vec<u8>, String>>,
    },
    Shutdown,
}

#[derive(Clone)]
pub struct WatchdogWmi {
    tx: mpsc::Sender<Cmd>,
}

impl WatchdogWmi {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("vcontrol-wd-wmi".into())
            .spawn(move || worker_loop(rx))
            .expect("failed to spawn watchdog WMI thread");
        Self { tx }
    }

    pub fn read_board_and_bios(&self) -> Result<(String, String), String> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Cmd::ReadBoardBios(tx))
            .map_err(|_| "watchdog WMI worker closed".to_string())?;
        rx.recv_timeout(WMI_TIMEOUT)
            .map_err(|_| "watchdog WMI board/BIOS query timed out".to_string())?
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(Cmd::Shutdown);
    }
}

impl HandbackBackend for WatchdogWmi {
    fn handback_call(&self, opcode: u32, payload: [u8; 4]) -> Result<Vec<u8>, String> {
        match (opcode, payload) {
            (0x1a, [1, 0, 0, 0] | [0xff, 0x30, 1, 0])
            | (0x26 | 0x27 | 0x28 | 0x2d, [0, 0, 0, 0]) => {}
            _ => return Err(format!("forbidden watchdog command 0x{opcode:02X}")),
        }
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Cmd::BiosCall {
                opcode,
                payload: payload.to_vec(),
                reply: tx,
            })
            .map_err(|_| "watchdog WMI worker closed".to_string())?;
        rx.recv_timeout(WMI_TIMEOUT)
            .map_err(|_| format!("watchdog WMI call 0x{opcode:02X} timed out"))?
    }

}

fn worker_loop(rx: mpsc::Receiver<Cmd>) {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    if com_ok {
        unsafe {
            let res = CoInitializeSecurity(
                None,
                -1,
                None,
                None,
                RPC_C_AUTHN_LEVEL_DEFAULT,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
                None,
            );
            if let Err(e) = res {
                if e.code() != RPC_E_TOO_LATE {
                    // Proxy blanket is set per connection.
                }
            }
        }
    }

    let cimv2 = connect_wmi(r"root\cimv2").ok();
    let root_wmi = connect_wmi(r"root\wmi").ok();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::ReadBoardBios(reply) => {
                let res = match cimv2.as_ref() {
                    Some(svc) => read_board_bios_inner(svc),
                    None => Err("failed to connect to root\\cimv2".into()),
                };
                let _ = reply.send(res);
            }
            Cmd::BiosCall {
                opcode,
                payload,
                reply,
            } => {
                let res = if opcode == OPCODE_FORBIDDEN_SET_FAN_LEVEL {
                    Err("opcode 0x2E is forbidden".into())
                } else {
                    match root_wmi.as_ref() {
                        Some(svc) => WmiLock::acquire()
                            .and_then(|_lock| exec_hpq_bios_call(svc, opcode, &payload)),
                        None => Err("failed to connect to root\\wmi".into()),
                    }
                };
                let _ = reply.send(res);
            }
            Cmd::Shutdown => break,
        }
    }

    drop(root_wmi);
    drop(cimv2);
    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
}

fn connect_wmi(namespace: &str) -> Result<IWbemServices, String> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance(WbemLocator) failed: {e}"))?;
        let services = locator
            .ConnectServer(
                &BSTR::from(namespace),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(|e| format!("ConnectServer({namespace}) failed: {e}"))?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| format!("CoSetProxyBlanket({namespace}) failed: {e}"))?;
        Ok(services)
    }
}

fn query_prop(svc: &IWbemServices, wql: &str, prop: &str) -> Result<String, String> {
    unsafe {
        let enumerator = svc
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(wql),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .map_err(|e| format!("ExecQuery({wql}) failed: {e}"))?;
        let mut objs = [None];
        let mut returned = 0u32;
        enumerator
            .Next(WBEM_INFINITE, &mut objs, &mut returned)
            .ok()
            .map_err(|e| format!("Next({wql}) failed: {e}"))?;
        let Some(obj) = objs[0].take() else {
            return Ok(String::new());
        };
        let wide: Vec<u16> = prop.encode_utf16().chain(std::iter::once(0)).collect();
        let mut val = VARIANT::default();
        obj.Get(windows::core::PCWSTR(wide.as_ptr()), 0, &mut val, None, None)
            .map_err(|e| format!("Get({prop}) failed: {e}"))?;
        Ok(BSTR::try_from(&val)
            .map(|b| b.to_string())
            .unwrap_or_default()
            .trim()
            .to_string())
    }
}

fn read_board_bios_inner(cimv2: &IWbemServices) -> Result<(String, String), String> {
    let board_id = query_prop(cimv2, "SELECT Product FROM Win32_BaseBoard", "Product")?;
    let bios_version = query_prop(
        cimv2,
        "SELECT SMBIOSBIOSVersion FROM Win32_BIOS",
        "SMBIOSBIOSVersion",
    )?;
    Ok((board_id, bios_version))
}

fn exec_hpq_bios_call(svc: &IWbemServices, opcode: u32, payload: &[u8]) -> Result<Vec<u8>, String> {
    if opcode == OPCODE_FORBIDDEN_SET_FAN_LEVEL {
        return Err("opcode 0x2E is forbidden".into());
    }

    unsafe {
        let enumerator = svc
            .CreateInstanceEnum(
                &BSTR::from("hpqBIntM"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .map_err(|e| format!("CreateInstanceEnum(hpqBIntM) failed: {e}"))?;
        let mut objs = [None];
        let mut returned = 0u32;
        enumerator
            .Next(2000, &mut objs, &mut returned)
            .ok()
            .map_err(|e| format!("hpqBIntM Next failed: {e}"))?;
        let inst = objs[0]
            .take()
            .ok_or_else(|| "no hpqBIntM instance found".to_string())?;

        let mut path_var = VARIANT::default();
        inst.Get(windows::core::w!("__PATH"), 0, &mut path_var, None, None)
            .map_err(|e| format!("Get(__PATH) failed: {e}"))?;
        let inst_path = BSTR::try_from(&path_var).map_err(|e| format!("__PATH BSTR: {e}"))?;

        let mut class_obj: Option<IWbemClassObject> = None;
        svc.GetObject(
            &BSTR::from("hpqBIntM"),
            Default::default(),
            None,
            Some(&mut class_obj),
            None,
        )
        .map_err(|e| format!("GetObject(hpqBIntM) failed: {e}"))?;
        let class_obj = class_obj.ok_or_else(|| "hpqBIntM missing".to_string())?;

        let mut in_sig: Option<IWbemClassObject> = None;
        class_obj
            .GetMethod(windows::core::w!("hpqBIOSInt128"), 0, &mut in_sig, std::ptr::null_mut())
            .map_err(|e| format!("GetMethod(hpqBIOSInt128) failed: {e}"))?;
        let in_params = in_sig
            .ok_or_else(|| "in_sig missing".to_string())?
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance(in_params) failed: {e}"))?;

        let mut data_in_class: Option<IWbemClassObject> = None;
        svc.GetObject(
            &BSTR::from("hpqBDataIn"),
            Default::default(),
            None,
            Some(&mut data_in_class),
            None,
        )
        .map_err(|e| format!("GetObject(hpqBDataIn) failed: {e}"))?;
        let data_in = data_in_class
            .ok_or_else(|| "hpqBDataIn missing".to_string())?
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance(hpqBDataIn) failed: {e}"))?;

        let sign = InitVariantFromBuffer(b"SECU".as_ptr().cast(), 4)
            .map_err(|e| format!("InitVariantFromBuffer(Sign) failed: {e}"))?;
        data_in
            .Put(windows::core::w!("Sign"), 0, &sign, 0)
            .map_err(|e| format!("Put(Sign) failed: {e}"))?;
        let cmd_var = VARIANT::from(HP_CMD_GROUP_THERMAL);
        data_in
            .Put(windows::core::w!("Command"), 0, &cmd_var, 0)
            .map_err(|e| format!("Put(Command) failed: {e}"))?;
        let type_var = VARIANT::from(opcode as i32);
        data_in
            .Put(windows::core::w!("CommandType"), 0, &type_var, 0)
            .map_err(|e| format!("Put(CommandType) failed: {e}"))?;
        let size_var = VARIANT::from(payload.len() as i32);
        data_in
            .Put(windows::core::w!("Size"), 0, &size_var, 0)
            .map_err(|e| format!("Put(Size) failed: {e}"))?;
        let data_var = InitVariantFromBuffer(payload.as_ptr().cast(), payload.len() as u32)
            .map_err(|e| format!("InitVariantFromBuffer(hpqBData) failed: {e}"))?;
        data_in
            .Put(windows::core::w!("hpqBData"), 0, &data_var, 0)
            .map_err(|e| format!("Put(hpqBData) failed: {e}"))?;

        let unk: IUnknown = data_in.cast().map_err(|e| format!("cast IUnknown: {e}"))?;
        let in_data_var = VARIANT::from(unk);
        in_params
            .Put(windows::core::w!("InData"), 0, &in_data_var, 0)
            .map_err(|e| format!("Put(InData) failed: {e}"))?;

        let mut out_params: Option<IWbemClassObject> = None;
        svc.ExecMethod(
            &inst_path,
            &BSTR::from("hpqBIOSInt128"),
            Default::default(),
            None,
            &in_params,
            Some(&mut out_params),
            None,
        )
        .map_err(|e| format!("ExecMethod(0x{opcode:02X}) failed: {e}"))?;

        let out = out_params.ok_or("missing WMI output")?;
        let mut out_var = VARIANT::default();
        out.Get(windows::core::w!("OutData"), 0, &mut out_var, None, None)
            .map_err(|e| format!("Get(OutData): {e}"))?;
        let obj: IWbemClassObject = IUnknown::try_from(&out_var)
            .and_then(|unk| unk.cast())
            .map_err(|e| format!("invalid OutData: {e}"))?;
        let mut rc = VARIANT::default();
        obj.Get(windows::core::w!("rwReturnCode"), 0, &mut rc, None, None)
            .map_err(|e| format!("Get(rwReturnCode): {e}"))?;
        check_return_code(opcode, &rc)?;
        if matches!(opcode, 0x27 | 0x1a) {
            return Ok(vec![]);
        }
        let mut bytes = VARIANT::default();
        obj.Get(windows::core::w!("Data"), 0, &mut bytes, None, None)
            .map_err(|e| format!("Get(Data): {e}"))?;
        let count = VariantGetElementCount(&bytes);
        if !(1..=4096).contains(&count) {
            return Err(format!("invalid WMI data length {count}"));
        }
        let mut data = vec![0; count as usize];
        VariantToBuffer(&bytes, data.as_mut_ptr().cast(), count)
            .map_err(|e| format!("invalid WMI data: {e}"))?;
        Ok(data)
    }
}

fn check_return_code(opcode: u32, rc: &VARIANT) -> Result<(), String> {
    // Reject empty, null, string or boolean values before COM can coerce
    // them into a numeric zero. WMI integers arrive as signed/unsigned variants.
    use windows::Win32::System::Variant::{VARENUM, VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4};
    let kind = VARENUM(unsafe { rc.as_raw().Anonymous.Anonymous.vt });
    if !matches!(kind, VT_I2 | VT_I4 | VT_UI1 | VT_UI2 | VT_UI4) {
        return Err("missing rwReturnCode".into());
    }
    let code = unsafe { VariantToUInt32(rc) }.map_err(|e| format!("invalid rwReturnCode: {e}"))?;
    if code != 0 {
        return Err(format!("WMI 0x{opcode:02X} returned code {code}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_success_is_accepted() {
        assert!(check_return_code(0x1a, &VARIANT::default()).is_err());
        assert!(check_return_code(0x1a, &VARIANT::from("bad")).is_err());
        assert!(check_return_code(0x1a, &VARIANT::from(false)).is_err());
        assert!(check_return_code(0x1a, &VARIANT::from(1u32)).is_err());
        assert!(check_return_code(0x1a, &VARIANT::from(0u32)).is_ok());
    }
}
