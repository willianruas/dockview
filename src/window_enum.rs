//! Monitor enumeration, filtered window enumeration, icon extraction, and safe focus bypass.

use std::mem::size_of;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_MENU,
};
use windows::Win32::UI::Shell::{
    SHGetFileInfoW, ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, EnumWindows, GetClassLongPtrW,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
    SendMessageTimeoutW, SetForegroundWindow, ShowWindow, ASFW_ANY, GCLP_HICON, GCLP_HICONSM,
    GWL_EXSTYLE, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2, SMTO_ABORTIFHUNG, SW_MINIMIZE,
    SW_RESTORE, SW_SHOWNORMAL, WM_CLOSE, WM_GETICON, WS_EX_TOOLWINDOW,
};

const MONITORINFOF_PRIMARY: u32 = 1;

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    #[allow(dead_code)]
    pub hmonitor: isize,
    pub device_name: String,
    pub rc_monitor: RECT,
    #[allow(dead_code)]
    pub rc_work: RECT,
    pub is_primary: bool,
    pub dpi_x: u32,
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    #[allow(dead_code)]
    pub is_minimized: bool,
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorInfo>);

    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo).as_bool() {
        let len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..len]);

        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        let _ = GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);

        list.push(MonitorInfo {
            hmonitor: hmonitor.0 as isize,
            device_name,
            rc_monitor: info.monitorInfo.rcMonitor,
            rc_work: info.monitorInfo.rcWork,
            is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
            dpi_x: dpi_x.max(96),
        });
    }

    BOOL(1)
}

pub fn enum_monitors() -> Vec<MonitorInfo> {
    let mut list: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_monitor_proc),
            LPARAM(&mut list as *mut Vec<MonitorInfo> as isize),
        );
    }
    list.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.device_name.cmp(&b.device_name))
    });
    list
}

pub fn find_monitor_or_primary(device_name: Option<&str>) -> Option<MonitorInfo> {
    let monitors = enum_monitors();
    if let Some(target) = device_name {
        if let Some(found) = monitors.iter().find(|m| m.device_name == target) {
            return Some(found.clone());
        }
    }
    monitors
        .iter()
        .find(|m| m.is_primary)
        .cloned()
        .or_else(|| monitors.into_iter().next())
}

pub fn get_window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

pub fn get_window_icon(hwnd: HWND) -> Option<HICON> {
    unsafe {
        for kind in [ICON_SMALL2, ICON_SMALL, ICON_BIG] {
            let mut result: usize = 0;
            let ok = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                40,
                Some(&mut result),
            );
            if ok.0 != 0 && result != 0 {
                return Some(HICON(result as *mut core::ffi::c_void));
            }
        }
        let sm = GetClassLongPtrW(hwnd, GCLP_HICONSM);
        if sm != 0 {
            return Some(HICON(sm as *mut core::ffi::c_void));
        }
        let big = GetClassLongPtrW(hwnd, GCLP_HICON);
        if big != 0 {
            return Some(HICON(big as *mut core::ffi::c_void));
        }
    }
    None
}

struct EnumWindowsCtx {
    self_hwnd: HWND,
    self_pid: u32,
    windows: Vec<WindowInfo>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumWindowsCtx);

    if hwnd == ctx.self_hwnd || !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == ctx.self_pid {
        return BOOL(1);
    }

    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return BOOL(1);
    }

    let title_len = GetWindowTextLengthW(hwnd);
    if title_len <= 0 {
        return BOOL(1);
    }

    // Filter cloaked UWP / other virtual desktop windows.
    let mut cloaked: u32 = 0;
    let res = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut core::ffi::c_void,
        size_of::<u32>() as u32,
    );
    if res.is_ok() && cloaked != 0 {
        return BOOL(1);
    }

    let title = get_window_title(hwnd);
    if title.trim().is_empty() {
        return BOOL(1);
    }

    ctx.windows.push(WindowInfo {
        hwnd: hwnd.0 as isize,
        title,
        is_minimized: IsIconic(hwnd).as_bool(),
    });

    BOOL(1)
}

pub fn list_eligible_windows(self_hwnd: HWND) -> Vec<WindowInfo> {
    let mut ctx = EnumWindowsCtx {
        self_hwnd,
        self_pid: unsafe { GetCurrentProcessId() },
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_proc),
            LPARAM(&mut ctx as *mut EnumWindowsCtx as isize),
        );
    }
    ctx.windows
        .sort_by_key(|w| w.title.to_lowercase());
    ctx.windows
}

/// Restores (if minimized) and brings `target_hwnd` to the foreground using
/// the safe `AttachThreadInput` + `VK_MENU` fallback sequence.
/// Returns `false` if the target window no longer exists.
pub fn focus_window(target_hwnd: HWND) -> bool {
    unsafe {
        if !IsWindow(target_hwnd).as_bool() {
            return false;
        }

        if IsIconic(target_hwnd).as_bool() {
            let _ = ShowWindow(target_hwnd, SW_RESTORE);
        }

        let _ = AllowSetForegroundWindow(ASFW_ANY);

        let fg_hwnd = GetForegroundWindow();
        let current_thread = GetCurrentThreadId();
        let fg_thread = if fg_hwnd.0 as isize != 0 {
            GetWindowThreadProcessId(fg_hwnd, None)
        } else {
            0
        };

        let attached = if fg_thread != 0 && fg_thread != current_thread {
            AttachThreadInput(current_thread, fg_thread, true).as_bool()
        } else {
            false
        };

        let _ = BringWindowToTop(target_hwnd);
        let mut ok = SetForegroundWindow(target_hwnd).as_bool();

        if attached {
            let _ = AttachThreadInput(current_thread, fg_thread, false);
        }

        if !ok {
            // Single fallback: synthesize a null Alt (VK_MENU) tap to satisfy Windows focus lock.
            let inputs = [
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_MENU,
                            ..Default::default()
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_MENU,
                            dwFlags: KEYEVENTF_KEYUP,
                            ..Default::default()
                        },
                    },
                },
            ];
            let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
            ok = SetForegroundWindow(target_hwnd).as_bool();
        }

        ok || GetForegroundWindow() == target_hwnd
    }
}

pub fn minimize_window(target_hwnd: HWND) -> bool {
    unsafe {
        if !IsWindow(target_hwnd).as_bool() {
            return false;
        }
        let _ = ShowWindow(target_hwnd, SW_MINIMIZE);
        true
    }
}

/// Gracefully requests a window to close via `WM_CLOSE`.
pub fn close_window(target_hwnd: HWND) -> bool {
    unsafe {
        if !IsWindow(target_hwnd).as_bool() {
            return false;
        }
        PostMessageW(target_hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
    }
}

/// Opens an executable or shortcut via `ShellExecuteW`.
pub fn launch_app(path: &str) {
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0);
    unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

/// Extracts the shell icon for an executable or shortcut (caller owns the returned `HICON`).
pub fn extract_file_icon(path: &str) -> Option<HICON> {
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0);
    let mut sfi = SHFILEINFOW::default();
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut sfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res != 0 && !sfi.hIcon.is_invalid() && sfi.hIcon.0 as isize != 0 {
        Some(sfi.hIcon)
    } else {
        None
    }
}

/// Opens a native Windows file picker filtered to executables and shortcuts.
pub fn pick_executable_file(owner: HWND, filter_str: &str) -> Option<String> {
    let mut file_buf = vec![0u16; 1024];
    // Double-null terminated filter string.
    let filter: Vec<u16> = filter_str.encode_utf16().collect();

    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }

    let len = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    let path = String::from_utf16_lossy(&file_buf[..len]);
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

pub fn is_window_alive(hwnd_raw: isize) -> bool {
    unsafe { IsWindow(HWND(hwnd_raw as *mut core::ffi::c_void)).as_bool() }
}

pub fn is_window_minimized(hwnd_raw: isize) -> bool {
    unsafe { IsIconic(HWND(hwnd_raw as *mut core::ffi::c_void)).as_bool() }
}

pub fn foreground_window_raw() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Computes the clean visible source rectangle inside a DWM thumbnail surface `(src_w, src_h)`
/// by trimming Windows' invisible drop-shadow borders (`GetWindowRect` vs `DWMWA_EXTENDED_FRAME_BOUNDS`).
pub fn compute_visible_source_rect(hwnd_raw: isize, src_w: i32, src_h: i32) -> RECT {
    let full = RECT {
        left: 0,
        top: 0,
        right: src_w.max(1),
        bottom: src_h.max(1),
    };
    if src_w <= 0 || src_h <= 0 {
        return full;
    }

    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return full;
        }
        let mut wr = RECT::default();
        if GetWindowRect(hwnd, &mut wr).is_err() {
            return full;
        }
        let mut ef = RECT::default();
        let ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut ef as *mut RECT as *mut core::ffi::c_void,
            size_of::<RECT>() as u32,
        )
        .is_ok();
        if !ok {
            return full;
        }

        let wr_w = wr.right - wr.left;
        let wr_h = wr.bottom - wr.top;
        // Guard against DPI-virtualization scale mismatch between GetWindowRect and DWM surface.
        if wr_w <= 0 || wr_h <= 0 {
            return full;
        }
        let scale_x = (src_w as f64) / (wr_w as f64);
        let scale_y = (src_h as f64) / (wr_h as f64);

        let pad_l = (((ef.left - wr.left).max(0) as f64) * scale_x).round() as i32;
        let pad_t = (((ef.top - wr.top).max(0) as f64) * scale_y).round() as i32;
        let pad_r = (((wr.right - ef.right).max(0) as f64) * scale_x).round() as i32;
        let pad_b = (((wr.bottom - ef.bottom).max(0) as f64) * scale_y).round() as i32;

        let max_pad_x = src_w / 6;
        let max_pad_y = src_h / 6;
        let left = pad_l.clamp(0, max_pad_x);
        let top = pad_t.clamp(0, max_pad_y);
        let right = (src_w - pad_r.clamp(0, max_pad_x)).max(left + 1);
        let bottom = (src_h - pad_b.clamp(0, max_pad_y)).max(top + 1);

        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
}
