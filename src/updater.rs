//! Native WinHTTP GitHub Releases updater & safe in-place self-updater (zero external HTTP crates).

use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde::Deserialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    URL_COMPONENTS, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/willianruas/dockview/releases/latest";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub html_url: String,
    pub exe_download_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    UpToDate,
    UpdateAvailable(ReleaseInfo),
    Error,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// Parses `"v0.5.0"` or `"0.5.0-beta"` into `(major, minor, patch)`.
pub fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` if `latest` is strictly newer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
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

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// Performs an HTTPS GET via Windows WinHTTP (automatically follows GitHub redirects).
fn winhttp_get_bytes(url: &str, max_bytes: usize) -> Option<Vec<u8>> {
    unsafe {
        let wide_url = to_wide_null(url);
        let mut host_buf = vec![0u16; 256];
        let mut path_buf = vec![0u16; 2048];
        let mut comps = URL_COMPONENTS {
            dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
            lpszHostName: windows::core::PWSTR(host_buf.as_mut_ptr()),
            dwHostNameLength: host_buf.len() as u32,
            lpszUrlPath: windows::core::PWSTR(path_buf.as_mut_ptr()),
            dwUrlPathLength: path_buf.len() as u32,
            ..Default::default()
        };

        if WinHttpCrackUrl(&wide_url[..wide_url.len() - 1], 0, &mut comps).is_err() {
            return None;
        }

        let host_len = comps.dwHostNameLength as usize;
        host_buf.truncate(host_len);
        host_buf.push(0);

        let path_len = comps.dwUrlPathLength as usize;
        path_buf.truncate(path_len);
        path_buf.push(0);

        let ua = to_wide_null(&format!("DockView/{CURRENT_VERSION}"));
        let session = WinHttpHandle(WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            None,
            None,
            0,
        ));
        if session.0.is_null() {
            return None;
        }

        let connect = WinHttpHandle(WinHttpConnect(
            session.0,
            PCWSTR(host_buf.as_ptr()),
            comps.nPort,
            0,
        ));
        if connect.0.is_null() {
            return None;
        }

        let flags = if comps.nScheme
            == windows::Win32::Networking::WinHttp::WINHTTP_INTERNET_SCHEME(2)
        {
            WINHTTP_FLAG_SECURE
        } else {
            windows::Win32::Networking::WinHttp::WINHTTP_OPEN_REQUEST_FLAGS(0)
        };

        let request = WinHttpHandle(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            PCWSTR(path_buf.as_ptr()),
            None,
            None,
            std::ptr::null(),
            flags,
        ));
        if request.0.is_null() {
            return None;
        }

        let headers = w!("Accept: application/vnd.github+json\r\n");
        if WinHttpSendRequest(request.0, Some(headers.as_wide()), None, 0, 0, 0).is_err() {
            return None;
        }

        if WinHttpReceiveResponse(request.0, std::ptr::null_mut()).is_err() {
            return None;
        }

        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request.0, &mut avail).is_err() || avail == 0 {
                break;
            }
            if out.len().saturating_add(avail as usize) > max_bytes {
                return None;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(
                request.0,
                chunk.as_mut_ptr() as *mut c_void,
                avail,
                &mut read,
            )
            .is_err()
                || read == 0
            {
                break;
            }
            out.extend_from_slice(&chunk[..read as usize]);
        }

        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }
}

/// Checks GitHub's latest release API synchronously (call from a background thread).
pub fn check_latest_release() -> UpdateCheckResult {
    let Some(bytes) = winhttp_get_bytes(LATEST_RELEASE_URL, 256 * 1024) else {
        return UpdateCheckResult::Error;
    };
    let Ok(rel) = serde_json::from_slice::<GhRelease>(&bytes) else {
        return UpdateCheckResult::Error;
    };

    if is_newer_version(CURRENT_VERSION, &rel.tag_name) {
        let exe_download_url = rel
            .assets
            .into_iter()
            .find(|a| a.name.eq_ignore_ascii_case("dockview.exe"))
            .map(|a| a.browser_download_url);

        UpdateCheckResult::UpdateAvailable(ReleaseInfo {
            tag_name: rel.tag_name,
            html_url: rel.html_url,
            exe_download_url,
        })
    } else {
        UpdateCheckResult::UpToDate
    }
}

fn old_exe_path(current: &std::path::Path) -> PathBuf {
    let mut name = current.as_os_str().to_os_string();
    name.push(".old");
    PathBuf::from(name)
}

fn new_exe_path(current: &std::path::Path) -> PathBuf {
    let mut name = current.as_os_str().to_os_string();
    name.push(".new");
    PathBuf::from(name)
}

/// Removes any leftover `dockview.exe.old` from a previous self-update.
pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe_path(&exe);
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

/// Downloads the new `dockview.exe`, atomically swaps it with the running binary
/// (via `.old` rename on Windows), and spawns the updated process.
pub fn download_and_replace_self(download_url: &str) -> Result<PathBuf, ()> {
    let current_exe = std::env::current_exe().map_err(|_| ())?;
    let bytes = winhttp_get_bytes(download_url, 15 * 1024 * 1024).ok_or(())?;

    // Basic PE header sanity check ("MZ" + reasonable binary size > 50 KB).
    if bytes.len() < 50 * 1024 || &bytes[..2] != b"MZ" {
        return Err(());
    }

    let tmp_new = new_exe_path(&current_exe);
    let tmp_old = old_exe_path(&current_exe);

    fs::write(&tmp_new, &bytes).map_err(|_| ())?;
    let _ = fs::remove_file(&tmp_old);

    if fs::rename(&current_exe, &tmp_old).is_err() {
        let _ = fs::remove_file(&tmp_new);
        return Err(());
    }

    if fs::rename(&tmp_new, &current_exe).is_err() {
        // Roll back immediately so the user never loses their binary.
        let _ = fs::rename(&tmp_old, &current_exe);
        let _ = fs::remove_file(&tmp_new);
        return Err(());
    }

    Ok(current_exe)
}

/// Spawns the newly updated executable with `--relaunch` so it waits briefly for our mutex to release.
pub fn launch_updated_exe(exe_path: &std::path::Path) -> bool {
    Command::new(exe_path).arg("--relaunch").spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_semver_tags() {
        assert_eq!(parse_semver("0.5.0"), Some((0, 5, 0)));
        assert_eq!(parse_semver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_semver("V2.10.4-rc1"), Some((2, 10, 4)));
        assert_eq!(parse_semver("invalid"), None);
    }

    #[test]
    fn compares_versions_accurately() {
        assert!(is_newer_version("0.4.0", "v0.5.0"));
        assert!(is_newer_version("0.5.0", "v1.0.0"));
        assert!(!is_newer_version("0.5.0", "v0.5.0"));
        assert!(!is_newer_version("0.5.0", "v0.4.9"));
        assert!(!is_newer_version("0.5.0", "not-a-version"));
    }
}
