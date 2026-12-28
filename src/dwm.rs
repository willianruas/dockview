//! Safe RAII wrapper for DWM Thumbnail API and Windows 11 dark mode attributes.

use std::mem::size_of;

use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmSetWindowAttribute,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWMSBT_MAINWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_RECTSOURCE, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};

/// RAII handle for a live DWM thumbnail registration.
pub struct DwmThumbnail {
    handle: isize,
}

impl DwmThumbnail {
    pub fn register(dest_hwnd: HWND, src_hwnd: HWND) -> windows::core::Result<Self> {
        let handle = unsafe { DwmRegisterThumbnail(dest_hwnd, src_hwnd)? };
        Ok(Self { handle })
    }

    pub fn query_source_size(&self) -> Option<(i32, i32)> {
        if self.handle == 0 {
            return None;
        }
        let size = unsafe { DwmQueryThumbnailSourceSize(self.handle).ok()? };
        if size.cx > 0 && size.cy > 0 {
            Some((size.cx, size.cy))
        } else {
            None
        }
    }

    pub fn update(
        &self,
        dest_rect: RECT,
        src_rect: Option<RECT>,
        opacity: u8,
        visible: bool,
    ) -> windows::core::Result<()> {
        if self.handle == 0 {
            return Ok(());
        }
        let mut flags = DWM_TNP_RECTDESTINATION
            | DWM_TNP_VISIBLE
            | DWM_TNP_SOURCECLIENTAREAONLY
            | DWM_TNP_OPACITY;
        let rc_source = if let Some(sr) = src_rect {
            flags |= DWM_TNP_RECTSOURCE;
            sr
        } else {
            RECT::default()
        };
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: flags,
            rcDestination: dest_rect,
            rcSource: rc_source,
            opacity,
            fVisible: BOOL(if visible { 1 } else { 0 }),
            // FALSE avoids WebView2/WinUI3/Electron (New Teams, New Outlook) client-area
            // offset and cropping bugs; invisible DWM shadow margins are trimmed via `rcSource`.
            fSourceClientAreaOnly: BOOL(0),
        };
        unsafe { DwmUpdateThumbnailProperties(self.handle, &props) }
    }
}

impl Drop for DwmThumbnail {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = DwmUnregisterThumbnail(self.handle);
            }
            self.handle = 0;
        }
    }
}

pub fn apply_window_dark_mode(hwnd: HWND) {
    let dark: i32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            size_of::<i32>() as u32,
        );
    }
}

/// Attempts to enable Windows 11 Mica backdrop; silently falls back on Windows 10.
pub fn try_apply_backdrop(hwnd: HWND) {
    let backdrop = DWMSBT_MAINWINDOW.0;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const i32 as *const core::ffi::c_void,
            size_of::<i32>() as u32,
        );
    }
}

/// Disables rounded corners so the docked AppBar sits flush against the monitor edge.
pub fn try_disable_rounding(hwnd: HWND) {
    let pref = DWMWCP_DONOTROUND.0;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const i32 as *const core::ffi::c_void,
            size_of::<i32>() as u32,
        );
    }
}
