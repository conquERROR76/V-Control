//! Security helpers: SDDL ACLs, Program Files path checks, DriverStore path
//! verification, and embedded + catalog Authenticode signature verification.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, HWND, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::Cryptography::Catalog::{
    CATALOG_INFO, CryptCATAdminAcquireContext, CryptCATAdminAcquireContext2,
    CryptCATAdminCalcHashFromFileHandle, CryptCATAdminCalcHashFromFileHandle2,
    CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseCatalogContext,
    CryptCATAdminReleaseContext, CryptCATCatalogInfoFromContext,
};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_CATALOG_INFO, WINTRUST_DATA, WINTRUST_DATA_0,
    WINTRUST_DATA_UICONTEXT, WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_CATALOG,
    WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    WinVerifyTrust,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_ELEVATION, TOKEN_QUERY,
    TokenElevation,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_SHARE_DELETE,
    FILE_SHARE_READ, OPEN_EXISTING,
};

/// Named Windows Event signaled by the service when the OMEN key is pressed.
/// Session 0 service creates it; unprivileged UI opens it with `SYNCHRONIZE`.
pub const OMEN_KEY_EVENT_NAME: &str = r"Global\VControlOmenKeyEvent";

/// Named pipe DACL:
/// - Deny Network (`NU`) full access
/// - Allow LocalSystem (`SY`) full access
/// - Allow Built-in Administrators (`BA`) full access
/// - Allow Interactive Users (`IU`) read/write (`GRGW`)
pub const PIPE_SDDL: &str = "D:(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)";

/// OMEN key event DACL:
/// - Deny Network (`NU`) full access
/// - Allow LocalSystem (`SY`) full access
/// - Allow Built-in Administrators (`BA`) full access
/// - Allow Interactive Users (`IU`) `SYNCHRONIZE` (`0x00100000`) ONLY so they
///   can wait on the auto-reset event without being able to forge `SetEvent`.
pub const OMEN_EVENT_SDDL: &str = "D:(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100000;;;IU)";

/// Admin-only directory DACL (protected, inherited to children):
/// - LocalSystem (`SY`) full control
/// - Built-in Administrators (`BA`) full control
pub const ADMIN_DIR_SDDL: &str = "D:P(A;OICI;GA;;;SY)(A;OICI;GA;;;BA)";

/// Windows Service DACL for `VControlSvc` and `VControlWatchdog`:
/// - LocalSystem (`SY`): full service control
/// - Built-in Administrators (`BA`): full control
/// - Interactive Users (`IU`): query config/status + `RP` (`SERVICE_START`) ONLY so
///   the unprivileged UI can silently start a stopped service without UAC, while
///   stopping, deleting, or reconfiguring remains strictly Administrator/SYSTEM-only.
/// - Service Logon (`SU`): standard query access
pub const SERVICE_DACL_SDDL: &str =
    "D:(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPLOCRRC;;;IU)(A;;CCLCSWLOCRRC;;;SU)";

/// RAII wrapper around a security descriptor allocated by Windows (`LocalFree`).
pub struct OwnedSecurityDescriptor {
    raw: PSECURITY_DESCRIPTOR,
}

impl OwnedSecurityDescriptor {
    pub fn from_sddl(sddl: &str) -> Result<Self, String> {
        let wide = to_wide_null(sddl);
        let mut raw = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `wide` is NUL-terminated and `raw` receives a valid LocalAlloc pointer on success.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide.as_ptr()),
                SDDL_REVISION_1,
                &mut raw,
                None,
            )
            .map_err(|e| format!("ConvertStringSecurityDescriptorToSecurityDescriptorW failed: {e}"))?;
        }
        Ok(Self { raw })
    }

    pub fn as_security_attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.raw.0,
            bInheritHandle: false.into(),
        }
    }

    pub fn raw(&self) -> PSECURITY_DESCRIPTOR {
        self.raw
    }
}

/// Applies `SERVICE_DACL_SDDL` to an installed Windows service so Interactive Users
/// can query and start it silently without UAC, while stop/delete/config stay admin-only.
pub fn apply_service_start_dacl(service_name: &str) -> Result<(), String> {
    use windows::Win32::Security::DACL_SECURITY_INFORMATION;
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, SetServiceObjectSecurity,
        SC_MANAGER_CONNECT,
    };
    const WRITE_DAC_ACCESS: u32 = 0x0004_0000;

    let sd = OwnedSecurityDescriptor::from_sddl(SERVICE_DACL_SDDL)?;
    let wide_name = to_wide_null(service_name);

    // SAFETY: Handles are validated and closed before returning; `sd` outlives `SetServiceObjectSecurity`.
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
            .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
        let svc_res = OpenServiceW(scm, PCWSTR(wide_name.as_ptr()), WRITE_DAC_ACCESS);
        let svc = match svc_res {
            Ok(h) => h,
            Err(e) => {
                let _ = CloseServiceHandle(scm);
                return Err(format!("OpenServiceW({service_name}, WRITE_DAC) failed: {e}"));
            }
        };
        let sec_res = SetServiceObjectSecurity(svc, DACL_SECURITY_INFORMATION, sd.raw());
        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
        sec_res.map_err(|e| format!("SetServiceObjectSecurity({service_name}) failed: {e}"))
    }
}

impl Drop for OwnedSecurityDescriptor {
    fn drop(&mut self) {
        if !self.raw.0.is_null() {
            // SAFETY: `self.raw.0` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
            unsafe {
                let _ = LocalFree(HLOCAL(self.raw.0));
            }
            self.raw = PSECURITY_DESCRIPTOR::default();
        }
    }
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn path_to_wide_null(p: &Path) -> Vec<u16> {
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Ensures a directory exists with an admin-only DACL (`SYSTEM` + `Administrators`).
pub fn ensure_admin_dir(dir: &Path) -> Result<(), String> {
    if let Some(parent) = dir.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create parent dir {}: {e}", parent.display()))?;
        }
    }
    let sd = OwnedSecurityDescriptor::from_sddl(ADMIN_DIR_SDDL)?;
    let sa = sd.as_security_attributes();
    let wide = path_to_wide_null(dir);
    // SAFETY: `wide` is NUL-terminated and `sa` points to a valid security descriptor.
    let res = unsafe { CreateDirectoryW(PCWSTR(wide.as_ptr()), Some(&sa)) };
    match res {
        Ok(()) => Ok(()),
        Err(e) => {
            // ERROR_ALREADY_EXISTS = 183
            if e.code().0 as u32 == 0x800700B7 || dir.is_dir() {
                Ok(())
            } else {
                Err(format!("CreateDirectoryW({}) failed: {e}", dir.display()))
            }
        }
    }
}

/// Takes ownership for Administrators and re-applies the admin-only DACL.
/// Refuses junctions and symlinks. Requires elevation.
pub fn lock_admin_dir(dir: &Path) -> Result<(), String> {
    use std::os::windows::fs::MetadataExt;
    const REPARSE_POINT: u32 = 0x400;
    let meta = std::fs::symlink_metadata(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if meta.file_attributes() & REPARSE_POINT != 0 {
        return Err(format!("{} is a reparse point; remove it first", dir.display()));
    }
    let sd = OwnedSecurityDescriptor::from_sddl(&format!("O:BA{ADMIN_DIR_SDDL}"))?;
    let sa = sd.as_security_attributes();
    let wide = path_to_wide_null(dir);
    // SAFETY: `wide` is NUL-terminated and the descriptor outlives the call.
    let ok = unsafe {
        windows::Win32::Security::SetFileSecurityW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Security::OWNER_SECURITY_INFORMATION
                | windows::Win32::Security::DACL_SECURITY_INFORMATION
                | windows::Win32::Security::PROTECTED_DACL_SECURITY_INFORMATION,
            windows::Win32::Security::PSECURITY_DESCRIPTOR(sa.lpSecurityDescriptor),
        )
    };
    if ok.as_bool() {
        Ok(())
    } else {
        Err(format!("SetFileSecurityW({}) failed", dir.display()))
    }
}

/// Verifies that an install target directory is inside `%ProgramFiles%` and
/// does not point to a user-writable location.
pub fn validate_program_files_dir(target: &Path) -> Result<(), String> {
    let program_files = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));

    if !path_has_prefix_case_insensitive(target, &program_files) {
        return Err(format!(
            "service install directory {} must be under Program Files ({})",
            target.display(),
            program_files.display()
        ));
    }

    for component in target.components() {
        if matches!(component, Component::ParentDir) {
            return Err("install path must not contain '..'".into());
        }
    }

    Ok(())
}

/// Extracts the executable path from a Windows service `lpBinaryPathName` string
/// (handles quotes, trailing arguments, and `%SystemRoot%` / `%windir%` expansion).
pub fn extract_executable_path(raw_command_line: &str) -> Option<PathBuf> {
    let trimmed = raw_command_line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let raw_exe = if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        rest[..end].to_string()
    } else if let Some(idx) = trimmed.to_ascii_lowercase().find(".exe") {
        trimmed[..idx + 4].to_string()
    } else {
        trimmed.split_whitespace().next()?.to_string()
    };

    let expanded = expand_system_root(&raw_exe);
    if expanded.is_empty() {
        None
    } else {
        Some(PathBuf::from(expanded))
    }
}

fn expand_system_root(input: &str) -> String {
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let lower = input.to_ascii_lowercase();
    if lower.starts_with("%systemroot%") {
        format!("{sys_root}{}", &input["%systemroot%".len()..])
    } else if lower.starts_with("%windir%") {
        format!("{sys_root}{}", &input["%windir%".len()..])
    } else if lower.starts_with(r"\systemroot\") {
        format!("{sys_root}{}", &input[r"\systemroot".len()..])
    } else {
        input.to_string()
    }
}

/// Checks whether a relative path inside `DriverStore\FileRepository` belongs to
/// an `hp*` package directory and ends with an `.exe` file without traversal.
pub fn is_hp_driverstore_relative(rel: &Path) -> bool {
    let mut comps = rel.components();
    let first = match comps.next() {
        Some(Component::Normal(c)) => c.to_string_lossy().to_ascii_lowercase(),
        _ => return false,
    };
    if !first.starts_with("hp") {
        return false;
    }

    let mut has_file = false;
    for c in comps {
        match c {
            Component::Normal(_) => has_file = true,
            _ => return false,
        }
    }
    if !has_file {
        return false;
    }

    rel.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

/// Verifies that `binary_path` resolves (after canonicalization, eliminating symlinks
/// and `..`) under `<SystemRoot>\System32\DriverStore\FileRepository\hp*`.
pub fn is_hp_driverstore_binary(raw_binary_path: &str) -> Option<PathBuf> {
    let exe_path = extract_executable_path(raw_binary_path)?;
    let canon_exe = std::fs::canonicalize(&exe_path).ok()?;
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let repo_dir = PathBuf::from(&sys_root)
        .join("System32")
        .join("DriverStore")
        .join("FileRepository");
    let canon_repo = std::fs::canonicalize(&repo_dir).ok()?;

    let rel = strip_prefix_case_insensitive(&canon_exe, &canon_repo)?;
    if is_hp_driverstore_relative(&rel) {
        Some(canon_exe)
    } else {
        None
    }
}

fn strip_prefix_case_insensitive(path: &Path, prefix: &Path) -> Option<PathBuf> {
    let path_comps: Vec<_> = path.components().collect();
    let prefix_comps: Vec<_> = prefix.components().collect();
    if path_comps.len() <= prefix_comps.len() {
        return None;
    }
    for (p, pre) in path_comps.iter().zip(prefix_comps.iter()) {
        if !p
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&pre.as_os_str().to_string_lossy())
        {
            return None;
        }
    }
    let mut rel = PathBuf::new();
    for c in &path_comps[prefix_comps.len()..] {
        rel.push(c.as_os_str());
    }
    Some(rel)
}

fn path_has_prefix_case_insensitive(path: &Path, prefix: &Path) -> bool {
    let path_comps: Vec<_> = path.components().collect();
    let prefix_comps: Vec<_> = prefix.components().collect();
    if path_comps.len() < prefix_comps.len() {
        return false;
    }
    path_comps
        .iter()
        .zip(prefix_comps.iter())
        .all(|(p, pre)| {
            p.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&pre.as_os_str().to_string_lossy())
        })
}

/// Verifies that an HP service binary both resides under
/// `System32\DriverStore\FileRepository\hp*` AND has a valid Authenticode
/// signature (embedded OR Windows catalog-signed).
pub fn verify_hp_service_binary(raw_binary_path: &str) -> bool {
    let Some(canon_exe) = is_hp_driverstore_binary(raw_binary_path) else {
        return false;
    };
    verify_authenticode_or_catalog(&canon_exe)
}

/// Checks embedded Authenticode first; if unsigned embedded, checks Windows
/// catalog signatures (SHA-256 then SHA-1) via `CryptCATAdmin*` + `WinVerifyTrust`.
pub fn verify_authenticode_or_catalog(path: &Path) -> bool {
    // Strip extended-length prefix `\\?\` if present, because some catalog/WinVerifyTrust
    // paths behave more consistently with standard Win32 paths.
    let display_str = path.to_string_lossy();
    let clean_str = display_str.strip_prefix(r"\\?\").unwrap_or(&display_str);
    let clean_path = Path::new(clean_str);

    if verify_embedded_authenticode(clean_path) {
        return true;
    }
    if verify_catalog_signature(clean_path, true) {
        return true;
    }
    verify_catalog_signature(clean_path, false)
}

fn verify_embedded_authenticode(path: &Path) -> bool {
    let wide_path = path_to_wide_null(path);
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide_path.as_ptr()),
        hFile: HANDLE::default(),
        pgKnownSubject: std::ptr::null_mut(),
    };

    let mut data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        dwUIContext: WINTRUST_DATA_UICONTEXT(0),
        ..Default::default()
    };

    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: All pointers in `data` point to live stack variables for the duration of the calls.
    unsafe {
        let status = WinVerifyTrust(
            HWND(INVALID_HANDLE_VALUE.0),
            &mut action,
            std::ptr::addr_of_mut!(data).cast(),
        );
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        let _ = WinVerifyTrust(
            HWND(INVALID_HANDLE_VALUE.0),
            &mut action,
            std::ptr::addr_of_mut!(data).cast(),
        );
        status == 0
    }
}

fn verify_catalog_signature(path: &Path, use_sha256: bool) -> bool {
    let wide_path = path_to_wide_null(path);
    // SAFETY: `wide_path` is NUL-terminated; returned handle is closed before returning.
    let file_handle = match unsafe {
        CreateFileW(
            PCWSTR(wide_path.as_ptr()),
            FILE_GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            HANDLE::default(),
        )
    } {
        Ok(h) => h,
        Err(_) => return false,
    };

    let verified = unsafe { verify_catalog_for_handle(file_handle, &wide_path, use_sha256) };
    // SAFETY: `file_handle` is valid and owned here.
    unsafe {
        let _ = CloseHandle(file_handle);
    }
    verified
}

unsafe fn verify_catalog_for_handle(
    file_handle: HANDLE,
    wide_member_path: &[u16],
    use_sha256: bool,
) -> bool {
    let mut cat_admin: isize = 0;
    let acquired = if use_sha256 {
        let sha256 = to_wide_null("SHA256");
        CryptCATAdminAcquireContext2(
            &mut cat_admin,
            None,
            PCWSTR(sha256.as_ptr()),
            None,
            0,
        )
        .is_ok()
    } else {
        CryptCATAdminAcquireContext(&mut cat_admin, None, 0).is_ok()
    };
    if !acquired || cat_admin == 0 {
        return false;
    }

    let mut hash_len: u32 = 0;
    let size_ok = if use_sha256 {
        CryptCATAdminCalcHashFromFileHandle2(cat_admin, file_handle, &mut hash_len, None, 0).is_ok()
    } else {
        CryptCATAdminCalcHashFromFileHandle(file_handle, &mut hash_len, None, 0).as_bool()
    };
    if !size_ok || hash_len == 0 || hash_len > 128 {
        let _ = CryptCATAdminReleaseContext(cat_admin, 0);
        return false;
    }

    let mut hash = vec![0u8; hash_len as usize];
    let hash_ok = if use_sha256 {
        CryptCATAdminCalcHashFromFileHandle2(
            cat_admin,
            file_handle,
            &mut hash_len,
            Some(hash.as_mut_ptr()),
            0,
        )
        .is_ok()
    } else {
        CryptCATAdminCalcHashFromFileHandle(
            file_handle,
            &mut hash_len,
            Some(hash.as_mut_ptr()),
            0,
        )
        .as_bool()
    };
    if !hash_ok {
        let _ = CryptCATAdminReleaseContext(cat_admin, 0);
        return false;
    }
    hash.truncate(hash_len as usize);

    let tag_hex: String = hash.iter().map(|b| format!("{b:02X}")).collect();
    let wide_tag = to_wide_null(&tag_hex);

    let mut prev_cat: isize = 0;
    let mut found_valid = false;
    loop {
        let cat_info =
            CryptCATAdminEnumCatalogFromHash(cat_admin, &hash, 0, Some(&mut prev_cat));
        if cat_info == 0 {
            break;
        }

        let mut ci = CATALOG_INFO {
            cbStruct: std::mem::size_of::<CATALOG_INFO>() as u32,
            wszCatalogFile: [0u16; 260],
        };
        if CryptCATCatalogInfoFromContext(cat_info, &mut ci, 0).is_ok() {
            let mut wci = WINTRUST_CATALOG_INFO {
                cbStruct: std::mem::size_of::<WINTRUST_CATALOG_INFO>() as u32,
                dwCatalogVersion: 0,
                pcwszCatalogFilePath: PCWSTR(ci.wszCatalogFile.as_ptr()),
                pcwszMemberTag: PCWSTR(wide_tag.as_ptr()),
                pcwszMemberFilePath: PCWSTR(wide_member_path.as_ptr()),
                hMemberFile: file_handle,
                pbCalculatedFileHash: hash.as_mut_ptr(),
                cbCalculatedFileHash: hash.len() as u32,
                pcCatalogContext: std::ptr::null_mut(),
                hCatAdmin: cat_admin,
            };

            let mut data = WINTRUST_DATA {
                cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
                dwUIChoice: WTD_UI_NONE,
                fdwRevocationChecks: WTD_REVOKE_NONE,
                dwUnionChoice: WTD_CHOICE_CATALOG,
                Anonymous: WINTRUST_DATA_0 {
                    pCatalog: &mut wci,
                },
                dwStateAction: WTD_STATEACTION_VERIFY,
                dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
                dwUIContext: WINTRUST_DATA_UICONTEXT(0),
                ..Default::default()
            };

            let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
            let status = WinVerifyTrust(
                HWND(INVALID_HANDLE_VALUE.0),
                &mut action,
                std::ptr::addr_of_mut!(data).cast(),
            );
            data.dwStateAction = WTD_STATEACTION_CLOSE;
            let _ = WinVerifyTrust(
                HWND(INVALID_HANDLE_VALUE.0),
                &mut action,
                std::ptr::addr_of_mut!(data).cast(),
            );

            if status == 0 {
                found_valid = true;
                let _ = CryptCATAdminReleaseCatalogContext(cat_admin, cat_info, 0);
                break;
            }
        }
        prev_cat = cat_info;
    }

    if !found_valid && prev_cat != 0 {
        let _ = CryptCATAdminReleaseCatalogContext(cat_admin, prev_cat, 0);
    }
    let _ = CryptCATAdminReleaseContext(cat_admin, 0);
    found_valid
}

/// Returns `true` if the current process token is elevated (Administrator or LocalSystem).
pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::addr_of_mut!(elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Converts a NUL-terminated UTF-16 buffer to a Rust `String`.
pub fn pwstr_to_string(ptr: PWSTR) -> String {
    if ptr.0.is_null() {
        return String::new();
    }
    // SAFETY: Caller passes a valid NUL-terminated UTF-16 string pointer.
    unsafe { ptr.to_string().unwrap_or_default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_exe_handles_quotes_and_args() {
        assert_eq!(
            extract_executable_path(r#""C:\Windows\System32\DriverStore\FileRepository\hp.inf\App.exe" --run"#),
            Some(PathBuf::from(
                r"C:\Windows\System32\DriverStore\FileRepository\hp.inf\App.exe"
            ))
        );
        assert_eq!(
            extract_executable_path(r"C:\Windows\System32\DriverStore\FileRepository\hp.inf\OmenCap.exe -k"),
            Some(PathBuf::from(
                r"C:\Windows\System32\DriverStore\FileRepository\hp.inf\OmenCap.exe"
            ))
        );
        assert_eq!(extract_executable_path("   "), None);
    }

    #[test]
    fn driverstore_relative_validation() {
        assert!(is_hp_driverstore_relative(Path::new(
            r"hpcustomcapcomp.inf_amd64_1234\x64\AppHelperCap.exe"
        )));
        assert!(is_hp_driverstore_relative(Path::new(
            r"HPOMENCUSTOMCAPCOMP.INF_amd64_abcd\x64\OmenCap\OmenCap.exe"
        )));
        // Non-HP package rejected
        assert!(!is_hp_driverstore_relative(Path::new(
            r"nv_dispig.inf_amd64_1234\nvcontainer.exe"
        )));
        // Traversal rejected
        assert!(!is_hp_driverstore_relative(Path::new(
            r"hpcustom.inf\..\..\svchost.exe"
        )));
        // Non-exe rejected
        assert!(!is_hp_driverstore_relative(Path::new(
            r"hpcustom.inf\x64\helper.dll"
        )));
        // Direct file without hp* package dir rejected
        assert!(!is_hp_driverstore_relative(Path::new(r"hp.exe")));
    }

    #[test]
    fn program_files_validation() {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        assert!(validate_program_files_dir(&PathBuf::from(&pf).join("V-Control")).is_ok());
        assert!(validate_program_files_dir(Path::new(r"C:\Users\Public\V-Control")).is_err());
        assert!(validate_program_files_dir(Path::new(r"C:\Program Files\..\Temp\V-Control")).is_err());
    }

    #[test]
    fn sddl_strings_parse_validly() {
        assert!(OwnedSecurityDescriptor::from_sddl(PIPE_SDDL).is_ok());
        assert!(OwnedSecurityDescriptor::from_sddl(OMEN_EVENT_SDDL).is_ok());
        assert!(OwnedSecurityDescriptor::from_sddl(ADMIN_DIR_SDDL).is_ok());
        assert!(OwnedSecurityDescriptor::from_sddl(SERVICE_DACL_SDDL).is_ok());
    }
}
