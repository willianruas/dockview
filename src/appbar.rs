//! Safe RAII wrapper for `SHAppBarMessage` (Zero Ghost-Space).

use std::mem::size_of;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW, WM_APP,
};

use crate::config::DockEdge;

pub const WM_APPBAR_CALLBACK: u32 = WM_APP + 100;

/// Global HWND tracked exclusively so the panic hook can release the AppBar
/// reservation even during an unexpected crash.
pub static GLOBAL_APPBAR_HWND: AtomicIsize = AtomicIsize::new(0);

fn edge_to_u32(edge: DockEdge) -> u32 {
    match edge {
        DockEdge::Left => ABE_LEFT,
        DockEdge::Right => ABE_RIGHT,
    }
}

fn make_appbar_data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: WM_APPBAR_CALLBACK,
        ..Default::default()
    }
}

/// Emergency release invoked by `std::panic::set_hook`.
pub fn emergency_remove_appbar() {
    let raw = GLOBAL_APPBAR_HWND.swap(0, Ordering::SeqCst);
    if raw != 0 {
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        let mut abd = make_appbar_data(hwnd);
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
    }
}

pub struct AppBarGuard {
    hwnd: HWND,
    edge: DockEdge,
    registered: bool,
    current_rect: RECT,
}

impl AppBarGuard {
    pub fn new(hwnd: HWND, edge: DockEdge) -> Self {
        Self {
            hwnd,
            edge,
            registered: false,
            current_rect: RECT::default(),
        }
    }

    pub fn set_edge(&mut self, edge: DockEdge, monitor_rect: RECT, width_px: i32) -> RECT {
        self.edge = edge;
        if self.registered {
            self.set_pos(monitor_rect, width_px)
        } else {
            self.register(monitor_rect, width_px)
        }
    }

    /// Registers the window as an AppBar if not already registered, then queries
    /// and sets its reserved desktop rectangle.
    pub fn register(&mut self, monitor_rect: RECT, width_px: i32) -> RECT {
        if !self.registered {
            let mut abd = make_appbar_data(self.hwnd);
            let res = unsafe { SHAppBarMessage(ABM_NEW, &mut abd) };
            if res != 0 {
                self.registered = true;
                GLOBAL_APPBAR_HWND.store(self.hwnd.0 as isize, Ordering::SeqCst);
            }
        }
        self.set_pos(monitor_rect, width_px)
    }

    /// Executes `ABM_QUERYPOS` -> adjusts width preserving the shell-returned edge
    /// -> executes `ABM_SETPOS` -> moves the window via `SetWindowPos`.
    pub fn set_pos(&mut self, monitor_rect: RECT, width_px: i32) -> RECT {
        let mut abd = make_appbar_data(self.hwnd);
        abd.uEdge = edge_to_u32(self.edge);
        abd.rc = monitor_rect;

        match self.edge {
            DockEdge::Right => abd.rc.left = abd.rc.right - width_px,
            DockEdge::Left => abd.rc.right = abd.rc.left + width_px,
        }

        if self.registered {
            unsafe {
                SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            }
            // Classic AppBar rule: re-apply desired width anchored on the edge returned by the shell.
            match self.edge {
                DockEdge::Right => abd.rc.left = abd.rc.right - width_px,
                DockEdge::Left => abd.rc.right = abd.rc.left + width_px,
            }
            unsafe {
                SHAppBarMessage(ABM_SETPOS, &mut abd);
            }
        }

        let w = (abd.rc.right - abd.rc.left).max(1);
        let h = (abd.rc.bottom - abd.rc.top).max(1);

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOP,
                abd.rc.left,
                abd.rc.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }

        self.current_rect = abd.rc;
        abd.rc
    }

    /// Idempotently unregisters the AppBar and restores the full desktop work area.
    pub fn remove(&mut self) {
        if self.registered {
            let mut abd = make_appbar_data(self.hwnd);
            abd.lParam = LPARAM(0);
            unsafe {
                SHAppBarMessage(ABM_REMOVE, &mut abd);
            }
            self.registered = false;
            let raw = self.hwnd.0 as isize;
            let _ =
                GLOBAL_APPBAR_HWND.compare_exchange(raw, 0, Ordering::SeqCst, Ordering::SeqCst);
        }
    }
}

impl Drop for AppBarGuard {
    fn drop(&mut self) {
        self.remove();
    }
}
