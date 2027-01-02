//! Non-intrusive, read-only GitHub Releases update checker using native WinHTTP.
//! Never downloads or runs installers; only checks `releases/latest` and opens
//! the release page in the user's browser if requested.

use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

use crate::win_util::to_wide_null;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE_URL: &str = "https://github.com/conquERROR76/V-Control/releases/latest";

const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/conquERROR76/V-Control/releases/latest";
const MAX_RESPONSE_BYTES: usize = 64 * 1024;
const TIMEOUT_MS: i32 = 5_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate {
        latest: String,
    },
    Available {
        latest: String,
        url: String,
    },
    Failed(String),
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Spawns a background check against GitHub's `releases/latest` API.
pub fn spawn_check() -> Receiver<UpdateState> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("vcontrol-update-check".into())
        .spawn(move || {
            let result = match fetch_latest_release_json() {
                Ok(body) => parse_release_response(&body, CURRENT_VERSION),
                Err(e) => UpdateState::Failed(e),
            };
            let _ = tx.send(result);
        });
    rx
}

fn fetch_latest_release_json() -> Result<String, String> {
    let agent = to_wide_null(&format!("V-Control/{CURRENT_VERSION}"));
    let session = unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return Err("WinHttpOpen failed".into());
    }
    let _session = WinHttpHandle(session);

    let _ = unsafe { WinHttpSetTimeouts(session, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS) };

    let host = to_wide_null(API_HOST);
    let connect = unsafe { WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0) };
    if connect.is_null() {
        return Err("WinHttpConnect failed".into());
    }
    let _connect = WinHttpHandle(connect);

    let verb = to_wide_null("GET");
    let path = to_wide_null(API_PATH);
    let request = unsafe {
        WinHttpOpenRequest(
            connect,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if request.is_null() {
        return Err("WinHttpOpenRequest failed".into());
    }
    let _request = WinHttpHandle(request);

    let headers = to_wide_null("Accept: application/vnd.github+json\r\n");
    unsafe {
        WinHttpSendRequest(
            request,
            Some(&headers[..headers.len() - 1]),
            None,
            0,
            0,
            0,
        )
        .map_err(|_| "Network request failed".to_string())?;
        WinHttpReceiveResponse(request, std::ptr::null_mut())
            .map_err(|_| "No response from GitHub".to_string())?;
    }

    let mut status_code: u32 = 0;
    let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
    let _ = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast::<c_void>()),
            &mut status_len,
            std::ptr::null_mut(),
        )
    };
    if status_code != 200 {
        return Err(format!("HTTP {status_code}"));
    }

    let mut out = Vec::with_capacity(4096);
    loop {
        let mut avail: u32 = 0;
        unsafe {
            WinHttpQueryDataAvailable(request, &mut avail)
                .map_err(|_| "Read error".to_string())?;
        }
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(4096);
        if out.len() + to_read > MAX_RESPONSE_BYTES {
            break;
        }
        let start = out.len();
        out.resize(start + to_read, 0);
        let mut read: u32 = 0;
        unsafe {
            WinHttpReadData(
                request,
                out[start..].as_mut_ptr().cast::<c_void>(),
                to_read as u32,
                &mut read,
            )
            .map_err(|_| "Read error".to_string())?;
        }
        out.truncate(start + read as usize);
        if read == 0 {
            break;
        }
    }

    String::from_utf8(out).map_err(|_| "Invalid UTF-8 response".into())
}

pub fn parse_release_response(body: &str, current: &str) -> UpdateState {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
        return UpdateState::Failed("Invalid JSON".into());
    };
    let Some(tag) = val.get("tag_name").and_then(|v| v.as_str()) else {
        return UpdateState::Failed("Missing tag_name".into());
    };
    let latest = tag.trim().to_string();
    let url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();

    if is_newer_version(current, &latest) {
        UpdateState::Available { latest, url }
    } else {
        UpdateState::UpToDate { latest }
    }
}

fn parse_semver_tuple(s: &str) -> Option<(u32, u32, u32)> {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let main = clean.split('-').next().unwrap_or(clean);
    let mut parts = main.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("0.0.5", "v0.0.6"));
        assert!(is_newer_version("0.0.9", "v0.0.10"));
        assert!(!is_newer_version("0.0.10", "v0.0.9"));
        assert!(is_newer_version("0.0.5", "v0.1.0"));
        assert!(is_newer_version("0.0.5", "1.0.0"));
        assert!(!is_newer_version("0.0.5", "v0.0.5"));
        assert!(!is_newer_version("0.0.5", "v0.0.4"));
        assert!(!is_newer_version("0.0.5", "invalid"));
    }

    #[test]
    fn parse_release_response_detects_update() {
        let json = r#"{"tag_name":"v0.0.6","html_url":"https://github.com/conquERROR76/V-Control/releases/tag/v0.0.6"}"#;
        assert_eq!(
            parse_release_response(json, "0.0.5"),
            UpdateState::Available {
                latest: "v0.0.6".into(),
                url: "https://github.com/conquERROR76/V-Control/releases/tag/v0.0.6".into()
            }
        );
        assert_eq!(
            parse_release_response(json, "0.0.6"),
            UpdateState::UpToDate {
                latest: "v0.0.6".into()
            }
        );
    }

    #[test]
    fn parse_release_rejects_untrusted_url() {
        let json = r#"{"tag_name":"v9.9.9","html_url":"https://evil.example/payload"}"#;
        assert_eq!(
            parse_release_response(json, "0.0.5"),
            UpdateState::Available {
                latest: "v9.9.9".into(),
                url: RELEASES_PAGE_URL.into()
            }
        );
    }
}
