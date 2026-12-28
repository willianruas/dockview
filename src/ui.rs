//! Native Win32 UI: MainWindow (AppBar host), HeaderBar, SplitterHandle,
//! ScrollContainer, isolated SlotWindows with top-level DWM thumbnails,
//! centered add-window button, auto-hide edge reveal, and System Tray.

use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW,
    EndPaint, FillRect, InvalidateRect, LineTo, MoveToEx, Rectangle, RoundRect, SelectObject, SetBkMode,
    SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE,
    FW_NORMAL, FW_SEMIBOLD, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, ABN_POSCHANGED, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, DrawIconEx, GetClientRect, GetCursorPos, GetMessageW,
    GetParent, GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, LoadImageW, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TrackPopupMenu, TranslateMessage, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, DI_NORMAL,
    GWLP_USERDATA, HICON, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_SIZEWE, IDYES,
    IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, LWA_ALPHA, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK,
    MB_YESNO, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
    TPM_BOTTOMALIGN, TPM_CENTERALIGN, TPM_LEFTALIGN, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TPM_TOPALIGN,
    WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ENDSESSION, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SIZE, WM_TIMER, WNDCLASSEXW,
    WS_CHILD, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};

use crate::appbar::{AppBarGuard, WM_APPBAR_CALLBACK};
use crate::config::{
    config_path, save_config, DockConfig, DockEdge, Language, PinnedApp,
    DEFAULT_MIN_THUMB_LOGICAL_H, DEFAULT_OPACITY_PERCENT, DEFAULT_WIDTH_LOGICAL_PX,
};
use crate::dwm::{self, DwmThumbnail};
use crate::i18n::{tr, Strings};
use crate::layout::{compute_layout, LayoutInput, SlotRect};
use crate::registry;
use crate::updater::{self, UpdateCheckResult, CURRENT_VERSION};
use crate::window_enum::{
    close_window, compute_visible_source_rect, enum_monitors, extract_file_icon,
    find_monitor_or_primary, focus_window, foreground_window_raw, get_window_icon,
    get_window_title, is_window_alive, is_window_minimized, launch_app, list_eligible_windows,
    minimize_window, pick_executable_file, MonitorInfo, WindowInfo,
};

const WM_TRAYICON: u32 = WM_APP + 101;
const WM_UPDATE_CHECK_DONE: u32 = WM_APP + 102;
const WM_UPDATE_DOWNLOAD_DONE: u32 = WM_APP + 103;
const TRAY_ICON_ID: u32 = 1;
const TIMER_SYNC_ID: usize = 1;
const SYNC_INTERVAL_NORMAL_MS: u32 = 500;
const SYNC_INTERVAL_AUTOHIDE_MS: u32 = 150;
const OPACITY_NORMAL: u8 = 255;
const OPACITY_MINIMIZED: u8 = 95;

const IDM_TOGGLE_VISIBLE: usize = 1001;
const IDM_TOGGLE_AUTOHIDE: usize = 1002;
const IDM_EDGE_RIGHT: usize = 1003;
const IDM_EDGE_LEFT: usize = 1004;
const IDM_EXIT: usize = 1005;
const IDM_ADD_ALL_WINDOWS: usize = 1010;
const IDM_CLEAR_ALL_WINDOWS: usize = 1011;
const IDM_APP_OPEN: usize = 1020;
const IDM_APP_REMOVE: usize = 1021;
const IDM_TOGGLE_TOPMOST: usize = 1030;
const IDM_OPACITY_100: usize = 1031;
const IDM_OPACITY_92: usize = 1032;
const IDM_OPACITY_82: usize = 1033;
const IDM_THUMB_90: usize = 1034;
const IDM_THUMB_130: usize = 1035;
const IDM_THUMB_180: usize = 1036;
const IDM_TOGGLE_AUTOSTART: usize = 1040;
const IDM_TOGGLE_EXPLORER_MENU: usize = 1041;
const IDM_OPEN_CONFIG_DIR: usize = 1042;
const IDM_RESET_DEFAULTS: usize = 1043;
const IDM_TOGGLE_TITLES: usize = 1044;
const IDM_LANG_PT: usize = 1045;
const IDM_LANG_EN: usize = 1046;
const IDM_SLOT_REMOVE: usize = 1047;
const IDM_SLOT_CLOSE_SOURCE: usize = 1048;
const IDM_CHECK_UPDATES_NOW: usize = 1049;
const IDM_TOGGLE_AUTO_UPDATES: usize = 1050;
const IDM_MONITOR_BASE: usize = 2000;
const IDM_PICK_WINDOW_BASE: usize = 3000;

const HEADER_LOGICAL_H: i32 = 40;
const SPLITTER_LOGICAL_W: i32 = 6;
const PADDING_LOGICAL: i32 = 8;
const GAP_LOGICAL: i32 = 8;
const SLOT_HEADER_LOGICAL_H: i32 = 22;
const SCROLL_STEP_LOGICAL: i32 = 48;
const ADD_BTN_LOGICAL_W: i32 = 168;
const ADD_BTN_LOGICAL_H: i32 = 34;
const ADD_BTN_AREA_LOGICAL_H: i32 = 54;
const APP_TILE_LOGICAL: i32 = 34;
const APP_GAP_LOGICAL: i32 = 6;
const APP_PAD_LOGICAL: i32 = 8;
const DRAG_THRESHOLD_LOGICAL: i32 = 6;
const AUTOHIDE_STRIP_LOGICAL_W: i32 = 5;
const AUTOHIDE_GRACE_PX: i32 = 12;
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(16);

// Colors (COLORREF is 0x00BBGGRR)
const COLOR_BG_BASE: COLORREF = COLORREF(0x001B1818); // #18181B
const COLOR_BG_HEADER: COLORREF = COLORREF(0x00231F1F); // #1F1F23
const COLOR_BG_SLOT_IDLE: COLORREF = COLORREF(0x00242020); // #202024
const COLOR_BG_SLOT_HOVER: COLORREF = COLORREF(0x00302A2A); // #2A2A30
const COLOR_BORDER_SUBTLE: COLORREF = COLORREF(0x002A2727); // #27272A
const COLOR_BORDER_SPLITTER: COLORREF = COLORREF(0x00463F3F); // #3F3F46
const COLOR_ACCENT_ACTIVE: COLORREF = COLORREF(0x00F6823B); // #3B82F6
const COLOR_TEXT_PRIMARY: COLORREF = COLORREF(0x00F5F4F4); // #F4F4F5
const COLOR_TEXT_MUTED: COLORREF = COLORREF(0x00AAA1A1); // #A1A1AA
const COLOR_DANGER_HOVER: COLORREF = COLORREF(0x004444EF); // #EF4444

fn scale_dpi(logical_px: i32, dpi: u32) -> i32 {
    ((logical_px as i64) * (dpi as i64) / 96).max(1) as i32
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn create_ui_font(dpi: u32, pt_size: i32, semibold: bool) -> HFONT {
    let height = -scale_dpi(pt_size, dpi);
    let weight = if semibold { FW_SEMIBOLD.0 } else { FW_NORMAL.0 };
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Segoe UI"),
        )
    }
}

struct FontSet {
    title: HFONT,
    body: HFONT,
    small: HFONT,
}

impl FontSet {
    fn new(dpi: u32) -> Self {
        Self {
            title: create_ui_font(dpi, 13, true),
            body: create_ui_font(dpi, 12, false),
            small: create_ui_font(dpi, 11, false),
        }
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        unsafe {
            for f in [self.title, self.body, self.small] {
                if !f.is_invalid() {
                    let _ = DeleteObject(f);
                }
            }
        }
    }
}

fn append_menu_str(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS,
    id: usize,
    text: &str,
) {
    let wide = to_wide_null(text);
    unsafe {
        let _ = AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr()));
    }
}

struct TrayIcon {
    hwnd: HWND,
    added: bool,
    hicon: HICON,
    tooltip: String,
}

impl TrayIcon {
    fn new(hwnd: HWND, hinstance: HINSTANCE, tooltip: &str) -> Self {
        let hicon = unsafe {
            #[allow(clippy::manual_dangling_ptr)]
            let res_id = PCWSTR(1 as *const u16);
            LoadImageW(
                hinstance,
                res_id,
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            )
            .map(|h| HICON(h.0))
            .unwrap_or_default()
        };

        let mut tray = Self {
            hwnd,
            added: false,
            hicon,
            tooltip: tooltip.to_string(),
        };
        tray.add();
        tray
    }

    fn make_nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: self.hicon,
            ..Default::default()
        };
        let tip: Vec<u16> = self.tooltip.encode_utf16().collect();
        let copy_len = tip.len().min(nid.szTip.len() - 1);
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        nid
    }

    fn add(&mut self) {
        let nid = self.make_nid();
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        self.added = ok;
    }

    fn update_tooltip(&mut self, tooltip: &str) {
        self.tooltip = tooltip.to_string();
        if self.added {
            let nid = self.make_nid();
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
    }

    fn readd(&mut self) {
        self.added = false;
        self.add();
    }

    fn remove(&mut self) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_ICON_ID,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}

struct PinnedSlot {
    src_hwnd: isize,
    slot_hwnd: HWND,
    /// Registered on the TOP-LEVEL `MainWindow` (required by Windows DWM API).
    thumb: DwmThumbnail,
    title: String,
    icon: Option<HICON>,
    source_size: (i32, i32),
    last_rect: Option<SlotRect>,
    is_minimized: bool,
    is_active: bool,
    hovered: bool,
    close_hovered: bool,
}

impl Drop for PinnedSlot {
    fn drop(&mut self) {
        unsafe {
            if !self.slot_hwnd.is_invalid() && self.slot_hwnd.0 as isize != 0 {
                let _ = DestroyWindow(self.slot_hwnd);
            }
        }
    }
}

struct AppEntry {
    app: PinnedApp,
    icon: Option<HICON>,
}

impl Drop for AppEntry {
    fn drop(&mut self) {
        if let Some(ico) = self.icon.take() {
            unsafe {
                let _ = DestroyIcon(ico);
            }
        }
    }
}

struct AppState {
    hinstance: HINSTANCE,
    hwnd: HWND,
    header_hwnd: HWND,
    splitter_hwnd: HWND,
    scroll_hwnd: HWND,
    apps_hwnd: HWND,
    appbar: AppBarGuard,
    tray: TrayIcon,
    fonts: FontSet,
    config: DockConfig,
    visible: bool,
    /// When `config.auto_hide == true`, tracks whether the dock is currently collapsed to the thin edge strip.
    auto_hidden: bool,
    menu_open: bool,
    current_dpi: u32,
    current_monitor: Option<MonitorInfo>,
    monitors_menu_cache: Vec<String>,
    picker_menu_cache: Vec<WindowInfo>,
    slots: Vec<PinnedSlot>,
    app_entries: Vec<AppEntry>,
    app_hover_index: Option<usize>, // usize::MAX represents the "+" add-app tile
    app_menu_target: Option<usize>,
    slot_menu_target: Option<HWND>,
    dragging_slot_hwnd: Option<HWND>,
    drag_start_y: i32,
    drag_moved: bool,
    scroll_offset: i32,
    max_scroll: i32,
    wm_taskbar_created: u32,
    close_btn_hovered: bool,
    autohide_btn_hovered: bool,
    settings_btn_hovered: bool,
    add_btn_hovered: bool,
    splitter_hovered: bool,
    splitter_dragging: bool,
    last_resize_apply: Option<Instant>,
    cleaned_up: bool,
}

impl AppState {
    fn s(&self) -> &'static Strings {
        tr(self.config.language)
    }

    fn physical_width(&self) -> i32 {
        scale_dpi(self.config.width_logical_px, self.current_dpi)
    }

    fn header_height(&self) -> i32 {
        scale_dpi(HEADER_LOGICAL_H, self.current_dpi)
    }

    fn splitter_width(&self) -> i32 {
        scale_dpi(SPLITTER_LOGICAL_W, self.current_dpi)
    }

    fn slot_header_height(&self) -> i32 {
        if self.config.show_window_titles {
            scale_dpi(SLOT_HEADER_LOGICAL_H, self.current_dpi)
        } else {
            0
        }
    }

    fn content_x_offset(&self) -> i32 {
        match self.config.edge {
            DockEdge::Right => self.splitter_width(),
            DockEdge::Left => 0,
        }
    }

    fn monitor_logical_width(&self) -> i32 {
        self.current_monitor
            .as_ref()
            .map(|m| {
                ((m.rc_monitor.right - m.rc_monitor.left) as f64 * 96.0 / (self.current_dpi as f64))
                    .round() as i32
            })
            .unwrap_or(1920)
    }

    fn restart_timer(&self) {
        if !self.visible {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_SYNC_ID);
            }
            return;
        }
        let interval = if self.config.auto_hide {
            SYNC_INTERVAL_AUTOHIDE_MS
        } else {
            SYNC_INTERVAL_NORMAL_MS
        };
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_SYNC_ID, interval, None);
        }
    }

    /// Top-right close ("×") button rectangle inside `HeaderBar`.
    fn header_close_rect(&self) -> RECT {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.header_hwnd, &mut rc);
        }
        let h = rc.bottom - rc.top;
        let btn_w = scale_dpi(34, self.current_dpi);
        RECT {
            left: (rc.right - btn_w).max(0),
            top: 0,
            right: rc.right,
            bottom: (h - 1).max(0),
        }
    }

    /// Auto-hide toggle button rectangle placed immediately left of the close button.
    fn header_autohide_rect(&self) -> RECT {
        let close_rc = self.header_close_rect();
        let btn_w = scale_dpi(30, self.current_dpi);
        RECT {
            left: (close_rc.left - btn_w).max(0),
            top: 0,
            right: close_rc.left,
            bottom: close_rc.bottom,
        }
    }

    /// Settings gear ("⚙") button rectangle placed immediately left of the auto-hide button.
    fn header_settings_rect(&self) -> RECT {
        let ah_rc = self.header_autohide_rect();
        let btn_w = scale_dpi(30, self.current_dpi);
        RECT {
            left: (ah_rc.left - btn_w).max(0),
            top: 0,
            right: ah_rc.left,
            bottom: ah_rc.bottom,
        }
    }

    /// Centered "+ Adicionar janela" button rectangle inside `ScrollContainer`.
    fn center_add_button_rect(&self) -> RECT {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.scroll_hwnd, &mut rc);
        }
        let cw = (rc.right - rc.left).max(1);
        let ch = (rc.bottom - rc.top).max(1);
        let btn_w = scale_dpi(ADD_BTN_LOGICAL_W, self.current_dpi).min((cw - scale_dpi(20, self.current_dpi)).max(80));
        let btn_h = scale_dpi(ADD_BTN_LOGICAL_H, self.current_dpi);
        let left = ((cw - btn_w) / 2).max(0);

        let top = if self.slots.is_empty() {
            // Centered directly in the middle of the dock when empty.
            ((ch - btn_h) / 2).max(scale_dpi(12, self.current_dpi))
        } else {
            // Positioned cleanly in the bottom reserved strip of ScrollContainer,
            // never overlapped by any slot or DWM thumbnail.
            let area_h = scale_dpi(ADD_BTN_AREA_LOGICAL_H, self.current_dpi);
            (ch - area_h + ((area_h - btn_h) / 2)).max(0)
        };

        RECT {
            left,
            top,
            right: left + btn_w,
            bottom: top + btn_h,
        }
    }

    fn slot_close_rect(&self, slot_hwnd: HWND) -> RECT {
        if !self.config.show_window_titles {
            return RECT::default();
        }
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(slot_hwnd, &mut rc);
        }
        let hdr_h = self.slot_header_height();
        let btn_w = scale_dpi(22, self.current_dpi);
        RECT {
            left: (rc.right - btn_w).max(0),
            top: 0,
            right: rc.right,
            bottom: hdr_h,
        }
    }

    /// Updates a single slot's DWM thumbnail in **top-level `MainWindow` client coordinates**,
    /// clipping cleanly to the `ScrollContainer` viewport above the bottom `+ Adicionar janela` bar.
    fn update_slot_thumbnail(&self, slot: &PinnedSlot) {
        let Some(rect) = slot.last_rect else {
            return;
        };

        if !self.visible || self.auto_hidden {
            let _ = slot.thumb.update(RECT::default(), None, 0, false);
            return;
        }

        let mut main_rc = RECT::default();
        let mut scroll_rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut main_rc);
            let _ = GetClientRect(self.scroll_hwnd, &mut scroll_rc);
        }

        let hdr_h = self.header_height();
        let content_x = self.content_x_offset();
        let add_area_h = scale_dpi(ADD_BTN_AREA_LOGICAL_H, self.current_dpi);
        let clip_top = hdr_h;
        let clip_bottom = (hdr_h + (scroll_rc.bottom - scroll_rc.top) - add_area_h).max(clip_top);

        let dest_left = content_x + rect.slot_x + rect.thumb_x;
        let dest_right = dest_left + rect.thumb_w;
        let dest_top = hdr_h + rect.slot_y + rect.thumb_y;
        let dest_bottom = dest_top + rect.thumb_h;

        let opacity = if slot.is_minimized {
            OPACITY_MINIMIZED
        } else {
            OPACITY_NORMAL
        };

        if dest_bottom <= clip_top || dest_top >= clip_bottom || rect.thumb_w <= 0 || rect.thumb_h <= 0 {
            let _ = slot.thumb.update(RECT::default(), None, opacity, false);
            return;
        }

        let vis_top = dest_top.max(clip_top);
        let vis_bottom = dest_bottom.min(clip_bottom);

        let (sw, sh) = slot.source_size;
        let base_src = compute_visible_source_rect(slot.src_hwnd, sw, sh);
        let base_h = (base_src.bottom - base_src.top).max(1);

        let src_rect = if vis_top > dest_top || vis_bottom < dest_bottom {
            let h_f = rect.thumb_h as f64;
            let top_frac = (vis_top - dest_top) as f64 / h_f;
            let bot_frac = (vis_bottom - dest_top) as f64 / h_f;
            Some(RECT {
                left: base_src.left,
                top: base_src.top + (top_frac * base_h as f64).round() as i32,
                right: base_src.right,
                bottom: base_src.top + (bot_frac * base_h as f64).round() as i32,
            })
        } else {
            Some(base_src)
        };

        let dest = RECT {
            left: dest_left,
            top: vis_top,
            right: dest_right,
            bottom: vis_bottom,
        };
        let _ = slot.thumb.update(dest, src_rect, opacity, true);
    }

    fn hide_all_thumbnails(&self) {
        for slot in &self.slots {
            let _ = slot.thumb.update(RECT::default(), None, 0, false);
        }
    }

    fn apps_bar_height(&self, content_w: i32) -> i32 {
        let tile = scale_dpi(APP_TILE_LOGICAL, self.current_dpi);
        let gap = scale_dpi(APP_GAP_LOGICAL, self.current_dpi);
        let pad = scale_dpi(APP_PAD_LOGICAL, self.current_dpi);
        let total_tiles = self.app_entries.len() + 1; // +1 for "+" tile
        let usable_w = (content_w - 2 * pad).max(tile);
        let cols = ((usable_w + gap) / (tile + gap)).max(1) as usize;
        let rows = total_tiles.div_ceil(cols).max(1) as i32;
        pad * 2 + rows * tile + (rows - 1) * gap
    }

    /// Computes tile rectangles inside `apps_hwnd` client area: `(app_rects, add_rect)`.
    fn apps_tile_rects(&self) -> (Vec<RECT>, RECT) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.apps_hwnd, &mut rc);
        }
        let cw = (rc.right - rc.left).max(1);
        let tile = scale_dpi(APP_TILE_LOGICAL, self.current_dpi);
        let gap = scale_dpi(APP_GAP_LOGICAL, self.current_dpi);
        let pad = scale_dpi(APP_PAD_LOGICAL, self.current_dpi);
        let usable_w = (cw - 2 * pad).max(tile);
        let cols = ((usable_w + gap) / (tile + gap)).max(1) as usize;

        let mut app_rects = Vec::with_capacity(self.app_entries.len());
        let total = self.app_entries.len() + 1;
        let mut add_rect = RECT::default();

        for idx in 0..total {
            let row = (idx / cols) as i32;
            let col = (idx % cols) as i32;
            let left = pad + col * (tile + gap);
            let top = pad + row * (tile + gap);
            let r = RECT {
                left,
                top,
                right: left + tile,
                bottom: top + tile,
            };
            if idx < self.app_entries.len() {
                app_rects.push(r);
            } else {
                add_rect = r;
            }
        }

        (app_rects, add_rect)
    }

    fn sync_apps_to_config(&mut self) {
        self.config.pinned_apps = self.app_entries.iter().map(|e| e.app.clone()).collect();
        save_config(&self.config);
    }

    fn add_pinned_app_dialog(&mut self) {
        let filter = self.s().file_filter;
        self.menu_open = true;
        let picked = pick_executable_file(self.hwnd, filter);
        self.menu_open = false;

        let Some(path) = picked else {
            return;
        };

        let lower = path.to_lowercase();
        if self
            .app_entries
            .iter()
            .any(|e| e.app.path.to_lowercase() == lower)
        {
            return;
        }

        let name = std::path::Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("App")
            .to_string();
        let icon = extract_file_icon(&path);
        self.app_entries.push(AppEntry {
            app: PinnedApp { name, path },
            icon,
        });
        self.sync_apps_to_config();
        self.layout_children();
        unsafe {
            let _ = InvalidateRect(self.apps_hwnd, None, true);
        }
    }

    fn remove_pinned_app(&mut self, index: usize) {
        if index < self.app_entries.len() {
            self.app_entries.remove(index);
            self.app_hover_index = None;
            self.sync_apps_to_config();
            self.layout_children();
            unsafe {
                let _ = InvalidateRect(self.apps_hwnd, None, true);
            }
        }
    }

    fn show_app_context_menu(&mut self, index: usize) {
        if index >= self.app_entries.len() {
            return;
        }
        self.app_menu_target = Some(index);
        let s = self.s();
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            append_menu_str(menu, MF_STRING, IDM_APP_OPEN, s.app_open);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            append_menu_str(menu, MF_STRING, IDM_APP_REMOVE, s.app_remove);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            self.menu_open = true;
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            self.menu_open = false;
            let _ = DestroyMenu(menu);
        }
    }

    fn layout_children(&mut self) {
        if self.auto_hidden {
            unsafe {
                let _ = ShowWindow(self.header_hwnd, SW_HIDE);
                let _ = ShowWindow(self.splitter_hwnd, SW_HIDE);
                let _ = ShowWindow(self.scroll_hwnd, SW_HIDE);
                let _ = ShowWindow(self.apps_hwnd, SW_HIDE);
            }
            self.hide_all_thumbnails();
            return;
        }

        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let client_w = (rc.right - rc.left).max(1);
        let client_h = (rc.bottom - rc.top).max(1);
        let split_w = self.splitter_width();
        let hdr_h = self.header_height();

        let (split_x, content_x) = match self.config.edge {
            DockEdge::Right => (0, split_w),
            DockEdge::Left => ((client_w - split_w).max(0), 0),
        };
        let content_w = (client_w - split_w).max(1);
        let apps_h = self
            .apps_bar_height(content_w)
            .min((client_h - hdr_h - scale_dpi(80, self.current_dpi)).max(scale_dpi(44, self.current_dpi)));
        let scroll_h = (client_h - hdr_h - apps_h).max(1);

        unsafe {
            let _ = ShowWindow(self.header_hwnd, SW_SHOW);
            let _ = ShowWindow(self.splitter_hwnd, SW_SHOW);
            let _ = ShowWindow(self.scroll_hwnd, SW_SHOW);
            let _ = ShowWindow(self.apps_hwnd, SW_SHOW);
            let _ = SetWindowPos(
                self.splitter_hwnd,
                HWND::default(),
                split_x,
                0,
                split_w,
                client_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = SetWindowPos(
                self.header_hwnd,
                HWND::default(),
                content_x,
                0,
                content_w,
                hdr_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = SetWindowPos(
                self.scroll_hwnd,
                HWND::default(),
                content_x,
                hdr_h,
                content_w,
                scroll_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = SetWindowPos(
                self.apps_hwnd,
                HWND::default(),
                content_x,
                hdr_h + scroll_h,
                content_w,
                apps_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = InvalidateRect(self.apps_hwnd, None, false);
        }

        self.relayout_slots();
    }

    fn relayout_slots(&mut self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.scroll_hwnd, &mut rc);
        }
        let container_w = (rc.right - rc.left).max(1);
        let raw_h = (rc.bottom - rc.top).max(1);
        let add_area_h = scale_dpi(ADD_BTN_AREA_LOGICAL_H, self.current_dpi);
        let slots_viewport_h = if self.slots.is_empty() {
            raw_h
        } else {
            (raw_h - add_area_h).max(1)
        };

        let input = LayoutInput {
            container_width: container_w,
            container_height: slots_viewport_h,
            padding: scale_dpi(PADDING_LOGICAL, self.current_dpi),
            gap: scale_dpi(GAP_LOGICAL, self.current_dpi),
            slot_header_h: self.slot_header_height(),
            min_thumb_h: scale_dpi(self.config.min_thumb_logical_h, self.current_dpi),
            scroll_offset: self.scroll_offset,
        };

        let sizes: Vec<(i32, i32)> = self
            .slots
            .iter()
            .map(|s| {
                let (sw, sh) = s.source_size;
                let vis = compute_visible_source_rect(s.src_hwnd, sw, sh);
                (
                    (vis.right - vis.left).max(1),
                    (vis.bottom - vis.top).max(1),
                )
            })
            .collect();
        let out = compute_layout(&input, &sizes);
        self.scroll_offset = out.effective_scroll;
        self.max_scroll = out.max_scroll;

        for (slot, rect) in self.slots.iter_mut().zip(out.slots.iter()) {
            slot.last_rect = Some(*rect);
            let slot_bottom = rect.slot_y + rect.slot_h;
            let visible = !self.auto_hidden && slot_bottom > 0 && rect.slot_y < slots_viewport_h;
            let clamped_h = if visible && slot_bottom > slots_viewport_h {
                (slots_viewport_h - rect.slot_y).max(1)
            } else {
                rect.slot_h
            };

            unsafe {
                let _ = SetWindowPos(
                    slot.slot_hwnd,
                    HWND::default(),
                    rect.slot_x,
                    rect.slot_y,
                    rect.slot_w,
                    clamped_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = ShowWindow(slot.slot_hwnd, if visible { SW_SHOW } else { SW_HIDE });
                let _ = InvalidateRect(slot.slot_hwnd, None, false);
            }
        }

        for slot in &self.slots {
            self.update_slot_thumbnail(slot);
        }

        unsafe {
            let _ = InvalidateRect(self.header_hwnd, None, false);
            let _ = InvalidateRect(self.scroll_hwnd, None, false);
        }
    }

    fn position_window_autohide(&self, mon_rect: RECT, width_px: i32) {
        let x = match self.config.edge {
            DockEdge::Right => mon_rect.right - width_px,
            DockEdge::Left => mon_rect.left,
        };
        let h = (mon_rect.bottom - mon_rect.top).max(1);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                mon_rect.top,
                width_px.max(1),
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn apply_opacity(&self) {
        let alpha = ((self.config.opacity_percent.clamp(60, 100) as u32) * 255 / 100) as u8;
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
        }
    }

    fn apply_zorder_and_opacity(&self) {
        self.apply_opacity();
        let insert_after = if self.config.auto_hide || self.config.always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn apply_layout_to_monitor(&mut self) {
        let Some(mon) = find_monitor_or_primary(self.config.monitor_device.as_deref()) else {
            return;
        };
        if self.current_dpi != mon.dpi_x {
            self.current_dpi = mon.dpi_x;
            self.fonts = FontSet::new(self.current_dpi);
        }
        let mon_logical_w = ((mon.rc_monitor.right - mon.rc_monitor.left) as f64 * 96.0
            / (mon.dpi_x as f64))
            .round() as i32;
        self.config.clamp_width_logical(mon_logical_w);
        let width_px = self.physical_width();
        let mon_rect = mon.rc_monitor;
        self.current_monitor = Some(mon);

        if !self.visible {
            return;
        }

        if self.config.auto_hide {
            self.appbar.remove();
            let w = if self.auto_hidden {
                scale_dpi(AUTOHIDE_STRIP_LOGICAL_W, self.current_dpi)
            } else {
                width_px
            };
            self.position_window_autohide(mon_rect, w);
        } else {
            self.auto_hidden = false;
            self.appbar.set_edge(self.config.edge, mon_rect, width_px);
        }

        self.apply_zorder_and_opacity();
        self.layout_children();
        self.restart_timer();
    }

    fn set_always_on_top(&mut self, enabled: bool) {
        if self.config.always_on_top != enabled {
            self.config.always_on_top = enabled;
            save_config(&self.config);
            self.apply_zorder_and_opacity();
        }
    }

    fn set_opacity_percent(&mut self, percent: u8) {
        let clamped = percent.clamp(60, 100);
        if self.config.opacity_percent != clamped {
            self.config.opacity_percent = clamped;
            save_config(&self.config);
            self.apply_opacity();
        }
    }

    fn set_min_thumb_logical_h(&mut self, h: i32) {
        let clamped = h.clamp(60, 260);
        if self.config.min_thumb_logical_h != clamped {
            self.config.min_thumb_logical_h = clamped;
            save_config(&self.config);
            self.relayout_slots();
        }
    }

    fn show_msg_box(
        &self,
        text: &str,
        title: &str,
        flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE,
    ) -> windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_RESULT {
        let wtext = to_wide_null(text);
        let wtitle = to_wide_null(title);
        unsafe {
            MessageBoxW(
                self.hwnd,
                PCWSTR(wtext.as_ptr()),
                PCWSTR(wtitle.as_ptr()),
                flags,
            )
        }
    }

    fn spawn_update_check(&self, silent: bool, delay_ms: u64) {
        let hwnd_raw = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            if delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(delay_ms));
            }
            let res = updater::check_latest_release();
            let payload = Box::into_raw(Box::new((silent, res))) as isize;
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut core::ffi::c_void),
                    WM_UPDATE_CHECK_DONE,
                    WPARAM(0),
                    LPARAM(payload),
                );
            }
        });
    }

    fn spawn_update_download(&self, download_url: String, html_url: String) {
        let hwnd_raw = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let res = updater::download_and_replace_self(&download_url);
            let payload = Box::into_raw(Box::new((html_url, res))) as isize;
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut core::ffi::c_void),
                    WM_UPDATE_DOWNLOAD_DONE,
                    WPARAM(0),
                    LPARAM(payload),
                );
            }
        });
    }

    fn set_auto_check_updates(&mut self, enabled: bool) {
        if self.config.auto_check_updates != enabled {
            self.config.auto_check_updates = enabled;
            save_config(&self.config);
        }
    }

    fn open_config_folder(&self) {
        if let Some(dir) = config_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
            let _ = std::fs::create_dir_all(&dir);
            launch_app(&dir.to_string_lossy());
        }
    }

    fn set_show_window_titles(&mut self, show: bool) {
        if self.config.show_window_titles != show {
            self.config.show_window_titles = show;
            save_config(&self.config);
            self.relayout_slots();
        }
    }

    fn set_language(&mut self, lang: Language) {
        if self.config.language != lang {
            self.config.language = lang;
            save_config(&self.config);
            self.tray.update_tooltip(tr(lang).tray_tooltip);
            unsafe {
                let _ = InvalidateRect(self.header_hwnd, None, true);
                let _ = InvalidateRect(self.scroll_hwnd, None, true);
                for slot in &self.slots {
                    let _ = InvalidateRect(slot.slot_hwnd, None, true);
                }
            }
        }
    }

    fn show_slot_context_menu(&mut self, slot_hwnd: HWND) {
        self.slot_menu_target = Some(slot_hwnd);
        let s = self.s();
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            append_menu_str(menu, MF_STRING, IDM_SLOT_REMOVE, s.slot_remove);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            append_menu_str(menu, MF_STRING, IDM_SLOT_CLOSE_SOURCE, s.slot_close_source);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            self.menu_open = true;
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            self.menu_open = false;
            let _ = DestroyMenu(menu);
        }
    }

    fn reset_visual_defaults(&mut self) {
        self.config.edge = DockEdge::Right;
        self.config.width_logical_px = DEFAULT_WIDTH_LOGICAL_PX;
        self.config.auto_hide = false;
        self.config.always_on_top = false;
        self.config.opacity_percent = DEFAULT_OPACITY_PERCENT;
        self.config.min_thumb_logical_h = DEFAULT_MIN_THUMB_LOGICAL_H;
        self.config.show_window_titles = true;
        self.auto_hidden = false;
        save_config(&self.config);
        self.apply_layout_to_monitor();
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, true);
            let _ = InvalidateRect(self.header_hwnd, None, true);
        }
    }

    fn show_settings_menu(&mut self) {
        let s = self.s();
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };

            // 1. Side submenu
            if let Ok(side_menu) = CreatePopupMenu() {
                let right_flags = MF_STRING
                    | if self.config.edge == DockEdge::Right {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                let left_flags = MF_STRING
                    | if self.config.edge == DockEdge::Left {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                append_menu_str(side_menu, right_flags, IDM_EDGE_RIGHT, s.side_right);
                append_menu_str(side_menu, left_flags, IDM_EDGE_LEFT, s.side_left);
                append_menu_str(menu, MF_POPUP, side_menu.0 as usize, s.side_bar_menu);
            }

            // 2. Monitor submenu
            let monitors = enum_monitors();
            self.monitors_menu_cache = monitors.iter().map(|m| m.device_name.clone()).collect();
            let active_device = self
                .current_monitor
                .as_ref()
                .map(|m| m.device_name.as_str());
            if let Ok(mon_menu) = CreatePopupMenu() {
                for (idx, mon) in monitors.iter().enumerate() {
                    let label = if mon.is_primary {
                        format!(
                            "Monitor {} ({}, {}%)",
                            idx + 1,
                            s.monitor_primary_fmt_label,
                            mon.dpi_x * 100 / 96
                        )
                    } else {
                        format!("Monitor {} ({}%)", idx + 1, mon.dpi_x * 100 / 96)
                    };
                    let flags = MF_STRING
                        | if active_device == Some(mon.device_name.as_str()) {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                    append_menu_str(mon_menu, flags, IDM_MONITOR_BASE + idx, &label);
                }
                append_menu_str(menu, MF_POPUP, mon_menu.0 as usize, s.monitor_menu);
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

            // 3. Behavior & display toggles
            let titles_flags = MF_STRING
                | if self.config.show_window_titles {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append_menu_str(menu, titles_flags, IDM_TOGGLE_TITLES, s.show_window_titles);

            let ah_flags = MF_STRING
                | if self.config.auto_hide {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append_menu_str(menu, ah_flags, IDM_TOGGLE_AUTOHIDE, s.auto_hide_short);

            let top_flags = MF_STRING
                | if self.config.always_on_top {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append_menu_str(menu, top_flags, IDM_TOGGLE_TOPMOST, s.always_on_top);

            // 4. Opacity submenu
            if let Ok(op_menu) = CreatePopupMenu() {
                for (id, pct, label) in [
                    (IDM_OPACITY_100, 100u8, s.opacity_100),
                    (IDM_OPACITY_92, 92u8, s.opacity_92),
                    (IDM_OPACITY_82, 82u8, s.opacity_82),
                ] {
                    let flags = MF_STRING
                        | if self.config.opacity_percent == pct {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                    append_menu_str(op_menu, flags, id, label);
                }
                append_menu_str(menu, MF_POPUP, op_menu.0 as usize, s.opacity_menu);
            }

            // 5. Thumbnail density submenu
            if let Ok(th_menu) = CreatePopupMenu() {
                for (id, h, label) in [
                    (IDM_THUMB_90, 90i32, s.thumb_90),
                    (IDM_THUMB_130, 130i32, s.thumb_130),
                    (IDM_THUMB_180, 180i32, s.thumb_180),
                ] {
                    let flags = MF_STRING
                        | if self.config.min_thumb_logical_h == h {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                    append_menu_str(th_menu, flags, id, label);
                }
                append_menu_str(menu, MF_POPUP, th_menu.0 as usize, s.thumb_size_menu);
            }

            // 6. Language submenu
            if let Ok(lang_menu) = CreatePopupMenu() {
                let pt_flags = MF_STRING
                    | if self.config.language == Language::Pt {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                let en_flags = MF_STRING
                    | if self.config.language == Language::En {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                append_menu_str(lang_menu, pt_flags, IDM_LANG_PT, s.lang_pt);
                append_menu_str(lang_menu, en_flags, IDM_LANG_EN, s.lang_en);
                append_menu_str(menu, MF_POPUP, lang_menu.0 as usize, s.language_menu);
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

            // 7. Windows integration (HKCU, zero admin)
            let autostart_flags = MF_STRING
                | if registry::is_autostart_enabled() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append_menu_str(
                menu,
                autostart_flags,
                IDM_TOGGLE_AUTOSTART,
                s.start_with_windows,
            );

            let explorer_flags = MF_STRING
                | if registry::is_explorer_menu_enabled() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append_menu_str(
                menu,
                explorer_flags,
                IDM_TOGGLE_EXPLORER_MENU,
                s.add_explorer_menu,
            );

            // 8. Updates
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            append_menu_str(menu, MF_STRING, IDM_CHECK_UPDATES_NOW, s.check_updates_now);
            let auto_upd_flags = MF_STRING
                | if self.config.auto_check_updates {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append_menu_str(
                menu,
                auto_upd_flags,
                IDM_TOGGLE_AUTO_UPDATES,
                s.auto_check_updates,
            );

            // 9. Utility actions
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            append_menu_str(menu, MF_STRING, IDM_OPEN_CONFIG_DIR, s.open_config_dir);
            append_menu_str(menu, MF_STRING, IDM_RESET_DEFAULTS, s.reset_defaults);

            let gear_rc = self.header_settings_rect();
            let mut pt = POINT {
                x: gear_rc.right,
                y: gear_rc.bottom + 2,
            };
            let _ = ClientToScreen(self.header_hwnd, &mut pt);
            self.menu_open = true;
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_RIGHTALIGN | TPM_TOPALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            self.menu_open = false;
            let _ = DestroyMenu(menu);
        }
    }

    fn set_auto_hide(&mut self, enabled: bool) {
        if self.config.auto_hide != enabled {
            self.config.auto_hide = enabled;
            // Start collapsed when turning auto-hide on so the user sees it immediately working.
            self.auto_hidden = enabled;
            save_config(&self.config);
            self.apply_layout_to_monitor();
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, true);
                let _ = InvalidateRect(self.header_hwnd, None, true);
            }
        }
    }

    fn expand_from_autohide(&mut self) {
        if self.config.auto_hide && self.auto_hidden {
            self.auto_hidden = false;
            if let Some(mon) = self.current_monitor.as_ref() {
                self.position_window_autohide(mon.rc_monitor, self.physical_width());
            }
            self.layout_children();
            self.sync_slots_lifecycle();
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, true);
            }
        }
    }

    fn collapse_to_autohide(&mut self) {
        if self.config.auto_hide && !self.auto_hidden && !self.menu_open && !self.splitter_dragging {
            self.auto_hidden = true;
            self.hide_all_thumbnails();
            if let Some(mon) = self.current_monitor.as_ref() {
                let strip_w = scale_dpi(AUTOHIDE_STRIP_LOGICAL_W, self.current_dpi);
                self.position_window_autohide(mon.rc_monitor, strip_w);
            }
            self.layout_children();
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, true);
            }
        }
    }

    fn check_autohide_hover(&mut self) {
        if !self.visible || !self.config.auto_hide || self.menu_open || self.splitter_dragging {
            return;
        }
        let mut pt = POINT::default();
        let mut wr = RECT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }

        if self.auto_hidden {
            // Small generous hit band along the collapsed edge strip.
            let inside_strip = match self.config.edge {
                DockEdge::Right => pt.x >= wr.left - 3 && pt.x <= wr.right + 2,
                DockEdge::Left => pt.x >= wr.left - 2 && pt.x <= wr.right + 3,
            } && pt.y >= wr.top
                && pt.y <= wr.bottom;
            if inside_strip {
                self.expand_from_autohide();
            }
        } else {
            let inside = pt.x >= wr.left - AUTOHIDE_GRACE_PX
                && pt.x <= wr.right + AUTOHIDE_GRACE_PX
                && pt.y >= wr.top - AUTOHIDE_GRACE_PX
                && pt.y <= wr.bottom + AUTOHIDE_GRACE_PX;
            if !inside {
                self.collapse_to_autohide();
            }
        }
    }

    fn apply_resize_from_cursor(&mut self, force: bool) {
        let Some(mon) = self.current_monitor.as_ref() else {
            return;
        };
        if !force {
            if let Some(last) = self.last_resize_apply {
                if last.elapsed() < RESIZE_DEBOUNCE {
                    return;
                }
            }
        }

        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }

        let new_phys_w = match self.config.edge {
            DockEdge::Right => mon.rc_monitor.right - pt.x,
            DockEdge::Left => pt.x - mon.rc_monitor.left,
        };
        let new_logical_w = (new_phys_w as f64 * 96.0 / (self.current_dpi as f64)).round() as i32;
        let old_logical_w = self.config.width_logical_px;
        self.config.width_logical_px = new_logical_w;
        self.config
            .clamp_width_logical(self.monitor_logical_width());

        if force || self.config.width_logical_px != old_logical_w {
            let mon_rect = mon.rc_monitor;
            let width_px = self.physical_width();
            if self.config.auto_hide {
                self.position_window_autohide(mon_rect, width_px);
            } else {
                self.appbar.set_pos(mon_rect, width_px);
            }
            self.layout_children();
            self.last_resize_apply = Some(Instant::now());
        }
    }

    fn finish_resize(&mut self) {
        if self.splitter_dragging {
            self.splitter_dragging = false;
            self.apply_resize_from_cursor(true);
            save_config(&self.config);
            unsafe {
                let _ = InvalidateRect(self.splitter_hwnd, None, false);
            }
        }
    }

    fn add_all_eligible_windows(&mut self) {
        let windows = list_eligible_windows(self.hwnd);
        let mut added = false;
        for win in windows {
            if !self.slots.iter().any(|s| s.src_hwnd == win.hwnd) {
                self.toggle_pin_window_no_relayout(win.hwnd);
                added = true;
            }
        }
        if added {
            self.relayout_slots();
        }
    }

    fn clear_all_windows(&mut self) {
        if !self.slots.is_empty() {
            self.slots.clear();
            self.scroll_offset = 0;
            self.relayout_slots();
        }
    }

    fn toggle_pin_window_no_relayout(&mut self, target_raw: isize) -> bool {
        let target_hwnd = HWND(target_raw as *mut core::ffi::c_void);
        if !is_window_alive(target_raw) {
            return false;
        }

        let title = get_window_title(target_hwnd);
        let icon = get_window_icon(target_hwnd);

        // CRITICAL: Register thumbnail on TOP-LEVEL `self.hwnd` (Win32 DWM rejects WS_CHILD).
        let Ok(thumb) = DwmThumbnail::register(self.hwnd, target_hwnd) else {
            return false;
        };

        let slot_hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("DockView_Slot"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                0,
                0,
                100,
                100,
                self.scroll_hwnd,
                None,
                self.hinstance,
                None,
            )
        };
        let Ok(slot_hwnd) = slot_hwnd else {
            return false;
        };

        let source_size = thumb.query_source_size().unwrap_or((1920, 1080));
        let is_minimized = is_window_minimized(target_raw);
        let is_active = foreground_window_raw() == target_raw;

        self.slots.push(PinnedSlot {
            src_hwnd: target_raw,
            slot_hwnd,
            thumb,
            title,
            icon,
            source_size,
            last_rect: None,
            is_minimized,
            is_active,
            hovered: false,
            close_hovered: false,
        });
        true
    }

    fn toggle_pin_window(&mut self, target_raw: isize) {
        if let Some(pos) = self.slots.iter().position(|s| s.src_hwnd == target_raw) {
            self.slots.remove(pos);
            self.relayout_slots();
            return;
        }

        if self.toggle_pin_window_no_relayout(target_raw) {
            self.relayout_slots();
        }
    }

    fn close_slot_source_by_hwnd(&mut self, slot_hwnd: HWND) {
        let Some(pos) = self.slots.iter().position(|s| s.slot_hwnd == slot_hwnd) else {
            return;
        };
        let src_raw = self.slots[pos].src_hwnd;
        let target_hwnd = HWND(src_raw as *mut core::ffi::c_void);
        if !close_window(target_hwnd) {
            self.slots.remove(pos);
            self.relayout_slots();
        }
    }

    fn handle_slot_drag_move(&mut self, dragged_hwnd: HWND, screen_y: i32) {
        if self.dragging_slot_hwnd != Some(dragged_hwnd) {
            return;
        }
        let threshold = scale_dpi(DRAG_THRESHOLD_LOGICAL, self.current_dpi);
        if !self.drag_moved && (screen_y - self.drag_start_y).abs() < threshold {
            return;
        }
        self.drag_moved = true;

        let Some(drag_idx) = self.slots.iter().position(|s| s.slot_hwnd == dragged_hwnd) else {
            return;
        };

        let mut scroll_rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.scroll_hwnd, &mut scroll_rect);
        }
        let local_y = screen_y - scroll_rect.top;

        // Live swap when cursor crosses another slot's vertical midpoint.
        for idx in 0..self.slots.len() {
            if idx == drag_idx {
                continue;
            }
            if let Some(r) = self.slots[idx].last_rect {
                let mid = r.slot_y + r.slot_h / 2;
                let crossed = (drag_idx < idx && local_y > mid) || (drag_idx > idx && local_y < mid);
                if crossed {
                    let moved = self.slots.remove(drag_idx);
                    self.slots.insert(idx, moved);
                    self.relayout_slots();
                    break;
                }
            }
        }
    }

    fn remove_slot_by_hwnd(&mut self, slot_hwnd: HWND) {
        if let Some(pos) = self.slots.iter().position(|s| s.slot_hwnd == slot_hwnd) {
            self.slots.remove(pos);
            self.relayout_slots();
        }
    }

    fn sync_slots_lifecycle(&mut self) {
        if !self.visible || self.auto_hidden || self.slots.is_empty() {
            return;
        }

        let fg_raw = foreground_window_raw();
        let mut layout_dirty = false;
        let mut to_update_thumbs: Vec<usize> = Vec::new();
        let mut i = 0;

        while i < self.slots.len() {
            let src_raw = self.slots[i].src_hwnd;
            if !is_window_alive(src_raw) {
                self.slots.remove(i);
                layout_dirty = true;
                continue;
            }

            let slot = &mut self.slots[i];
            let mut needs_repaint = false;

            let minimized = is_window_minimized(src_raw);
            if minimized != slot.is_minimized {
                slot.is_minimized = minimized;
                to_update_thumbs.push(i);
                needs_repaint = true;
            }

            let active = fg_raw == src_raw;
            if active != slot.is_active {
                slot.is_active = active;
                needs_repaint = true;
            }

            if let Some(new_size) = slot.thumb.query_source_size() {
                if new_size != slot.source_size {
                    slot.source_size = new_size;
                    layout_dirty = true;
                }
            }

            let new_title = get_window_title(HWND(src_raw as *mut core::ffi::c_void));
            if !new_title.is_empty() && new_title != slot.title {
                slot.title = new_title;
                needs_repaint = true;
            }

            if needs_repaint {
                unsafe {
                    let _ = InvalidateRect(slot.slot_hwnd, None, false);
                }
            }

            i += 1;
        }

        if layout_dirty {
            self.relayout_slots();
        } else {
            for idx in to_update_thumbs {
                if let Some(slot) = self.slots.get(idx) {
                    self.update_slot_thumbnail(slot);
                }
            }
        }
    }

    fn focus_slot_by_hwnd(&mut self, slot_hwnd: HWND) {
        let Some(pos) = self.slots.iter().position(|s| s.slot_hwnd == slot_hwnd) else {
            return;
        };
        let src_raw = self.slots[pos].src_hwnd;
        if !is_window_alive(src_raw) {
            self.slots.remove(pos);
            self.relayout_slots();
            return;
        }
        let target_hwnd = HWND(src_raw as *mut core::ffi::c_void);
        let was_active = self.slots[pos].is_active || foreground_window_raw() == src_raw;
        let minimized_now = is_window_minimized(src_raw);

        // If the window is already active (in focus) and not minimized, toggle it to minimized.
        if was_active && !minimized_now {
            if minimize_window(target_hwnd) {
                let slot = &mut self.slots[pos];
                slot.is_minimized = true;
                slot.is_active = false;
                unsafe {
                    let _ = InvalidateRect(slot.slot_hwnd, None, false);
                }
                if let Some(slot) = self.slots.get(pos) {
                    self.update_slot_thumbnail(slot);
                }
            }
            return;
        }

        if focus_window(target_hwnd) {
            let mut changed_indices = Vec::new();
            for (idx, slot) in self.slots.iter_mut().enumerate() {
                let active = slot.src_hwnd == src_raw;
                let changed = slot.is_active != active || (active && slot.is_minimized);
                slot.is_active = active;
                if active {
                    slot.is_minimized = false;
                }
                if changed {
                    changed_indices.push(idx);
                    unsafe {
                        let _ = InvalidateRect(slot.slot_hwnd, None, false);
                    }
                }
            }
            for idx in changed_indices {
                if let Some(slot) = self.slots.get(idx) {
                    self.update_slot_thumbnail(slot);
                }
            }
        }
    }

    fn show_window_picker(&mut self, screen_pt: POINT) {
        let windows = list_eligible_windows(self.hwnd);
        self.picker_menu_cache = windows.clone();
        let s = self.s();

        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };

            if windows.is_empty() {
                append_menu_str(menu, MF_STRING | MF_GRAYED, 0, s.no_eligible_windows);
            } else {
                append_menu_str(menu, MF_STRING, IDM_ADD_ALL_WINDOWS, s.add_all_windows);
                if !self.slots.is_empty() {
                    append_menu_str(menu, MF_STRING, IDM_CLEAR_ALL_WINDOWS, s.clear_all_windows);
                }
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

                for (idx, win) in windows.iter().enumerate() {
                    let is_pinned = self.slots.iter().any(|s| s.src_hwnd == win.hwnd);
                    let display_title = if win.title.chars().count() > 52 {
                        let truncated: String = win.title.chars().take(49).collect();
                        format!("{truncated}...")
                    } else {
                        win.title.clone()
                    };
                    let wide = to_wide_null(&display_title);
                    let flags = MF_STRING | if is_pinned { MF_CHECKED } else { MF_UNCHECKED };
                    let _ = AppendMenuW(
                        menu,
                        flags,
                        IDM_PICK_WINDOW_BASE + idx,
                        PCWSTR(wide.as_ptr()),
                    );
                }
            }

            self.menu_open = true;
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_CENTERALIGN | TPM_TOPALIGN | TPM_RIGHTBUTTON,
                screen_pt.x,
                screen_pt.y,
                0,
                self.hwnd,
                None,
            );
            self.menu_open = false;
            let _ = DestroyMenu(menu);
        }
    }

    fn toggle_visibility(&mut self) {
        if self.visible {
            self.visible = false;
            self.hide_all_thumbnails();
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_SYNC_ID);
            }
            self.appbar.remove();
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        } else {
            self.visible = true;
            self.auto_hidden = false;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            self.apply_layout_to_monitor();
            self.sync_slots_lifecycle();
        }
    }

    fn set_edge(&mut self, edge: DockEdge) {
        if self.config.edge != edge {
            self.config.edge = edge;
            self.apply_layout_to_monitor();
            save_config(&self.config);
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, true);
                let _ = InvalidateRect(self.splitter_hwnd, None, true);
            }
        }
    }

    fn set_monitor(&mut self, device_name: String) {
        self.config.monitor_device = Some(device_name);
        self.apply_layout_to_monitor();
        save_config(&self.config);
    }

    fn show_tray_menu(&mut self) {
        let s = self.s();
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };

            let toggle_text = if self.visible {
                s.hide_sidebar
            } else {
                s.show_sidebar
            };
            append_menu_str(menu, MF_STRING, IDM_TOGGLE_VISIBLE, toggle_text);

            let ah_flags = MF_STRING
                | if self.config.auto_hide {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append_menu_str(menu, ah_flags, IDM_TOGGLE_AUTOHIDE, s.auto_hide_tray);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

            if let Ok(side_menu) = CreatePopupMenu() {
                let right_flags = MF_STRING
                    | if self.config.edge == DockEdge::Right {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                let left_flags = MF_STRING
                    | if self.config.edge == DockEdge::Left {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                append_menu_str(side_menu, right_flags, IDM_EDGE_RIGHT, s.side_right);
                append_menu_str(side_menu, left_flags, IDM_EDGE_LEFT, s.side_left);
                append_menu_str(menu, MF_POPUP, side_menu.0 as usize, s.side_menu);
            }

            let monitors = enum_monitors();
            self.monitors_menu_cache = monitors.iter().map(|m| m.device_name.clone()).collect();
            let active_device = self
                .current_monitor
                .as_ref()
                .map(|m| m.device_name.as_str());

            if let Ok(mon_menu) = CreatePopupMenu() {
                for (idx, mon) in monitors.iter().enumerate() {
                    let label = if mon.is_primary {
                        format!(
                            "Monitor {} ({}, {}%)",
                            idx + 1,
                            s.monitor_primary_fmt_label,
                            mon.dpi_x * 100 / 96
                        )
                    } else {
                        format!("Monitor {} ({}%)", idx + 1, mon.dpi_x * 100 / 96)
                    };
                    let flags = MF_STRING
                        | if active_device == Some(mon.device_name.as_str()) {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                    append_menu_str(mon_menu, flags, IDM_MONITOR_BASE + idx, &label);
                }
                append_menu_str(menu, MF_POPUP, mon_menu.0 as usize, s.monitor_menu);
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            append_menu_str(menu, MF_STRING, IDM_EXIT, s.exit_app);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            self.menu_open = true;
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            self.menu_open = false;
            let _ = DestroyMenu(menu);
        }
    }

    fn cleanup(&mut self) {
        if !self.cleaned_up {
            self.cleaned_up = true;
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_SYNC_ID);
            }
            self.slots.clear();
            self.appbar.remove();
            self.tray.remove();
        }
    }
}

fn point_in_rect(rc: RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn lparam_x(lp: LPARAM) -> i32 {
    (lp.0 & 0xFFFF) as i16 as i32
}

fn lparam_y(lp: LPARAM) -> i32 {
    ((lp.0 >> 16) & 0xFFFF) as i16 as i32
}

unsafe fn get_state<'a>(hwnd: HWND) -> Option<&'a mut AppState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe extern "system" fn header_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = GetParent(hwnd).unwrap_or_default();
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);

            let bg = CreateSolidBrush(COLOR_BG_HEADER);
            FillRect(hdc, &rc, bg);
            let _ = DeleteObject(bg);

            // Bottom 1px divider
            let pen = CreatePen(PS_SOLID, 1, COLOR_BORDER_SUBTLE);
            let old_pen = SelectObject(hdc, pen);
            let _ = MoveToEx(hdc, 0, (rc.bottom - 1).max(0), None);
            let _ = LineTo(hdc, rc.right, (rc.bottom - 1).max(0));
            SelectObject(hdc, old_pen);
            let _ = DeleteObject(pen);

            if let Some(state) = get_state(parent) {
                SetBkMode(hdc, TRANSPARENT);
                let old_font = SelectObject(hdc, state.fonts.title);

                let close_rc = state.header_close_rect();
                let ah_rc = state.header_autohide_rect();
                let gear_rc = state.header_settings_rect();

                // Title "DockView (N)"
                SetTextColor(hdc, COLOR_TEXT_PRIMARY);
                let pad_l = scale_dpi(12, state.current_dpi);
                let mut title_rc = RECT {
                    left: pad_l,
                    top: 0,
                    right: (gear_rc.left - scale_dpi(6, state.current_dpi)).max(pad_l),
                    bottom: rc.bottom,
                };
                let label = format!("DockView  ({})", state.slots.len());
                let mut wide = to_wide(&label);
                let _ = DrawTextW(
                    hdc,
                    &mut wide,
                    &mut title_rc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );

                // Settings gear button ("⚙", left of auto-hide)
                if state.settings_btn_hovered {
                    let hover_bg = CreateSolidBrush(COLOR_BORDER_SUBTLE);
                    FillRect(hdc, &gear_rc, hover_bg);
                    let _ = DeleteObject(hover_bg);
                }
                SetTextColor(
                    hdc,
                    if state.settings_btn_hovered {
                        COLOR_TEXT_PRIMARY
                    } else {
                        COLOR_TEXT_MUTED
                    },
                );
                let mut gear_text = to_wide("\u{2699}");
                let mut gear_draw = gear_rc;
                let _ = DrawTextW(
                    hdc,
                    &mut gear_text,
                    &mut gear_draw,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );

                // Auto-hide toggle button (next to close)
                if state.autohide_btn_hovered {
                    let hover_bg = CreateSolidBrush(COLOR_BORDER_SUBTLE);
                    FillRect(hdc, &ah_rc, hover_bg);
                    let _ = DeleteObject(hover_bg);
                }
                SetTextColor(
                    hdc,
                    if state.config.auto_hide {
                        COLOR_ACCENT_ACTIVE
                    } else {
                        COLOR_TEXT_MUTED
                    },
                );
                let ah_glyph_str = match (state.config.auto_hide, state.config.edge) {
                    (true, _) => "\u{25AA}", // subtle active dot/square when auto-hide enabled
                    (false, DockEdge::Right) => "\u{00BB}", // » hide to right
                    (false, DockEdge::Left) => "\u{00AB}",  // « hide to left
                };
                let mut ah_text = to_wide(ah_glyph_str);
                let mut ah_draw = ah_rc;
                let _ = DrawTextW(
                    hdc,
                    &mut ah_text,
                    &mut ah_draw,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );

                // Top-right Close ("×") button
                if state.close_btn_hovered {
                    let danger_bg = CreateSolidBrush(COLOR_DANGER_HOVER);
                    FillRect(hdc, &close_rc, danger_bg);
                    let _ = DeleteObject(danger_bg);
                }
                SetTextColor(
                    hdc,
                    if state.close_btn_hovered {
                        COLOR_TEXT_PRIMARY
                    } else {
                        COLOR_TEXT_MUTED
                    },
                );
                let mut close_text = to_wide("\u{00D7}");
                let mut close_draw = close_rc;
                let _ = DrawTextW(
                    hdc,
                    &mut close_text,
                    &mut close_draw,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );

                SelectObject(hdc, old_font);
            }

            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if let Some(state) = get_state(parent) {
                let x = lparam_x(lparam);
                let y = lparam_y(lparam);
                let over_close = point_in_rect(state.header_close_rect(), x, y);
                let over_ah = point_in_rect(state.header_autohide_rect(), x, y);
                let over_gear = point_in_rect(state.header_settings_rect(), x, y);
                if over_close != state.close_btn_hovered
                    || over_ah != state.autohide_btn_hovered
                    || over_gear != state.settings_btn_hovered
                {
                    state.close_btn_hovered = over_close;
                    state.autohide_btn_hovered = over_ah;
                    state.settings_btn_hovered = over_gear;
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            if let Some(state) = get_state(parent) {
                if state.close_btn_hovered
                    || state.autohide_btn_hovered
                    || state.settings_btn_hovered
                {
                    state.close_btn_hovered = false;
                    state.autohide_btn_hovered = false;
                    state.settings_btn_hovered = false;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if let Some(state) = get_state(parent) {
                let x = lparam_x(lparam);
                let y = lparam_y(lparam);
                if point_in_rect(state.header_close_rect(), x, y) {
                    state.cleanup();
                    let _ = DestroyWindow(parent);
                } else if point_in_rect(state.header_autohide_rect(), x, y) {
                    let next = !state.config.auto_hide;
                    state.set_auto_hide(next);
                } else if point_in_rect(state.header_settings_rect(), x, y) {
                    state.show_settings_menu();
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn splitter_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = GetParent(hwnd).unwrap_or_default();
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);

            let bg_brush = CreateSolidBrush(COLOR_BG_BASE);
            FillRect(hdc, &rc, bg_brush);
            let _ = DeleteObject(bg_brush);

            let (line_color, line_w, edge) = if let Some(state) = get_state(parent) {
                if state.splitter_dragging {
                    (COLOR_ACCENT_ACTIVE, 2, state.config.edge)
                } else if state.splitter_hovered {
                    (COLOR_BORDER_SPLITTER, 2, state.config.edge)
                } else {
                    (COLOR_BORDER_SUBTLE, 1, state.config.edge)
                }
            } else {
                (COLOR_BORDER_SUBTLE, 1, DockEdge::Right)
            };

            let pen = CreatePen(PS_SOLID, line_w, line_color);
            let old_pen = SelectObject(hdc, pen);
            let x = match edge {
                DockEdge::Right => 0,
                DockEdge::Left => (rc.right - 1).max(0),
            };
            let _ = MoveToEx(hdc, x, rc.top, None);
            let _ = LineTo(hdc, x, rc.bottom);
            SelectObject(hdc, old_pen);
            let _ = DeleteObject(pen);

            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if let Some(state) = get_state(parent) {
                if state.splitter_dragging {
                    state.apply_resize_from_cursor(false);
                } else if !state.splitter_hovered {
                    state.splitter_hovered = true;
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            if let Some(state) = get_state(parent) {
                if state.splitter_hovered {
                    state.splitter_hovered = false;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            if let Some(state) = get_state(parent) {
                state.splitter_dragging = true;
                state.last_resize_apply = None;
                let _ = SetCapture(hwnd);
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if let Some(state) = get_state(parent) {
                state.finish_resize();
            }
            let _ = ReleaseCapture();
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            if let Some(state) = get_state(parent) {
                state.finish_resize();
            }
            return LRESULT(0);
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn scroll_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = GetParent(hwnd).unwrap_or_default();
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);

            let bg_brush = CreateSolidBrush(COLOR_BG_BASE);
            FillRect(hdc, &rc, bg_brush);
            let _ = DeleteObject(bg_brush);

            if let Some(state) = get_state(parent) {
                SetBkMode(hdc, TRANSPARENT);
                let btn_rc = state.center_add_button_rect();

                // Subtitle above the centered button when no windows are pinned.
                if state.slots.is_empty() {
                    let pad = scale_dpi(16, state.current_dpi);
                    let old_font = SelectObject(hdc, state.fonts.body);
                    SetTextColor(hdc, COLOR_TEXT_MUTED);
                    let mut line1_rc = RECT {
                        left: pad,
                        top: (btn_rc.top - scale_dpi(30, state.current_dpi)).max(0),
                        right: (rc.right - pad).max(pad),
                        bottom: (btn_rc.top - scale_dpi(8, state.current_dpi)).max(0),
                    };
                    let mut line1 = to_wide(state.s().empty_title);
                    let _ = DrawTextW(
                        hdc,
                        &mut line1,
                        &mut line1_rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    SelectObject(hdc, old_font);
                } else {
                    // Subtle top separator for the bottom centered "+ Adicionar janela" bar.
                    let area_top = (rc.bottom - scale_dpi(ADD_BTN_AREA_LOGICAL_H, state.current_dpi)).max(0);
                    let sep_pen = CreatePen(PS_SOLID, 1, COLOR_BORDER_SUBTLE);
                    let old_pen = SelectObject(hdc, sep_pen);
                    let _ = MoveToEx(hdc, 0, area_top, None);
                    let _ = LineTo(hdc, rc.right, area_top);
                    SelectObject(hdc, old_pen);
                    let _ = DeleteObject(sep_pen);
                }

                // Centered "+ Adicionar janela" button
                let btn_bg_color = if state.add_btn_hovered {
                    COLOR_BG_SLOT_HOVER
                } else {
                    COLOR_BG_HEADER
                };
                let btn_border_color = if state.add_btn_hovered {
                    COLOR_ACCENT_ACTIVE
                } else {
                    COLOR_BORDER_SPLITTER
                };
                let btn_brush = CreateSolidBrush(btn_bg_color);
                let btn_pen = CreatePen(PS_SOLID, 1, btn_border_color);
                let old_brush = SelectObject(hdc, btn_brush);
                let old_pen = SelectObject(hdc, btn_pen);
                let r = scale_dpi(12, state.current_dpi);
                let _ = RoundRect(hdc, btn_rc.left, btn_rc.top, btn_rc.right, btn_rc.bottom, r, r);
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                let _ = DeleteObject(btn_brush);
                let _ = DeleteObject(btn_pen);

                let old_font = SelectObject(hdc, state.fonts.body);
                SetTextColor(hdc, COLOR_TEXT_PRIMARY);
                let mut text_rc = btn_rc;
                let mut btn_text = to_wide(state.s().add_window_btn);
                let _ = DrawTextW(
                    hdc,
                    &mut btn_text,
                    &mut text_rc,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                SelectObject(hdc, old_font);
            }

            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if let Some(state) = get_state(parent) {
                let over = point_in_rect(
                    state.center_add_button_rect(),
                    lparam_x(lparam),
                    lparam_y(lparam),
                );
                if over != state.add_btn_hovered {
                    state.add_btn_hovered = over;
                    if over {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            if let Some(state) = get_state(parent) {
                if state.add_btn_hovered {
                    state.add_btn_hovered = false;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if let Some(state) = get_state(parent) {
                let btn_rc = state.center_add_button_rect();
                if point_in_rect(btn_rc, lparam_x(lparam), lparam_y(lparam)) {
                    let mut pt = POINT {
                        x: (btn_rc.left + btn_rc.right) / 2,
                        y: btn_rc.bottom + 4,
                    };
                    let _ = ClientToScreen(hwnd, &mut pt);
                    state.show_window_picker(pt);
                }
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            if let Some(state) = get_state(parent) {
                state.show_tray_menu();
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            if let Some(state) = get_state(parent) {
                if state.max_scroll > 0 {
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let step = scale_dpi(SCROLL_STEP_LOGICAL, state.current_dpi);
                    let next = if delta > 0 {
                        state.scroll_offset - step
                    } else {
                        state.scroll_offset + step
                    };
                    state.scroll_offset = next.clamp(0, state.max_scroll);
                    state.relayout_slots();
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn slot_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let scroll_hwnd = GetParent(hwnd).unwrap_or_default();
    let main_hwnd = GetParent(scroll_hwnd).unwrap_or_default();

    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);

            if let Some(state) = get_state(main_hwnd) {
                if let Some(slot) = state.slots.iter().find(|s| s.slot_hwnd == hwnd) {
                    let hdr_h = state.slot_header_height();

                    let bg_color = COLOR_BG_SLOT_IDLE;
                    let (border_color, border_w) = if slot.is_active {
                        (COLOR_ACCENT_ACTIVE, 2)
                    } else if slot.hovered {
                        (COLOR_BORDER_SPLITTER, 1)
                    } else {
                        (COLOR_BORDER_SUBTLE, 1)
                    };
                    let brush = CreateSolidBrush(bg_color);
                    let pen = CreatePen(PS_SOLID, border_w, border_color);
                    let old_brush = SelectObject(hdc, brush);
                    let old_pen = SelectObject(hdc, pen);
                    let _ = Rectangle(hdc, rc.left, rc.top, rc.right, rc.bottom);
                    SelectObject(hdc, old_brush);
                    SelectObject(hdc, old_pen);
                    let _ = DeleteObject(brush);
                    let _ = DeleteObject(pen);

                    if hdr_h > 0 {
                        let hdr_inset = if slot.is_active { 2 } else { 1 };
                        let hdr_rc = RECT {
                            left: hdr_inset,
                            top: hdr_inset,
                            right: (rc.right - hdr_inset).max(hdr_inset),
                            bottom: hdr_h,
                        };
                        let hdr_bg = CreateSolidBrush(if slot.hovered {
                            COLOR_BG_SLOT_HOVER
                        } else {
                            COLOR_BG_HEADER
                        });
                        FillRect(hdc, &hdr_rc, hdr_bg);
                        let _ = DeleteObject(hdr_bg);

                        let mut text_left = scale_dpi(6, state.current_dpi);
                        if let Some(icon) = slot.icon {
                            let ico_size = scale_dpi(14, state.current_dpi);
                            let ico_y = ((hdr_h - ico_size) / 2).max(1);
                            let _ = DrawIconEx(
                                hdc,
                                text_left,
                                ico_y,
                                icon,
                                ico_size,
                                ico_size,
                                0,
                                None,
                                DI_NORMAL,
                            );
                            text_left += ico_size + scale_dpi(5, state.current_dpi);
                        }

                        let close_rc = state.slot_close_rect(hwnd);
                        if slot.close_hovered {
                            let danger_bg = CreateSolidBrush(COLOR_DANGER_HOVER);
                            let fill_rc = RECT {
                                left: close_rc.left,
                                top: hdr_inset,
                                right: (close_rc.right - hdr_inset).max(close_rc.left),
                                bottom: hdr_h,
                            };
                            FillRect(hdc, &fill_rc, danger_bg);
                            let _ = DeleteObject(danger_bg);
                        }

                        SetBkMode(hdc, TRANSPARENT);
                        let old_font = SelectObject(hdc, state.fonts.small);

                        let mut title_right =
                            (close_rc.left - scale_dpi(4, state.current_dpi)).max(text_left);
                        if slot.is_minimized {
                            let badge_w = scale_dpi(62, state.current_dpi);
                            let badge_left = (close_rc.left
                                - badge_w
                                - scale_dpi(2, state.current_dpi))
                            .max(text_left);
                            let mut badge_rc = RECT {
                                left: badge_left,
                                top: 0,
                                right: (close_rc.left - scale_dpi(2, state.current_dpi))
                                    .max(badge_left),
                                bottom: hdr_h,
                            };
                            SetTextColor(hdc, COLOR_TEXT_MUTED);
                            let mut badge_text = to_wide(state.s().minimized_badge);
                            let _ = DrawTextW(
                                hdc,
                                &mut badge_text,
                                &mut badge_rc,
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                            title_right =
                                (badge_left - scale_dpi(4, state.current_dpi)).max(text_left);
                        }

                        SetTextColor(hdc, COLOR_TEXT_PRIMARY);
                        let mut title_rc = RECT {
                            left: text_left,
                            top: 0,
                            right: title_right,
                            bottom: hdr_h,
                        };
                        let mut wide_title = to_wide(&slot.title);
                        let _ = DrawTextW(
                            hdc,
                            &mut wide_title,
                            &mut title_rc,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                        );

                        SetTextColor(
                            hdc,
                            if slot.close_hovered || slot.hovered {
                                COLOR_TEXT_PRIMARY
                            } else {
                                COLOR_TEXT_MUTED
                            },
                        );
                        let mut close_text_rc = close_rc;
                        let mut close_glyph = to_wide("\u{00D7}");
                        let _ = DrawTextW(
                            hdc,
                            &mut close_glyph,
                            &mut close_text_rc,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );

                        SelectObject(hdc, old_font);
                    }
                }
            }

            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if let Some(state) = get_state(main_hwnd) {
                if state.dragging_slot_hwnd == Some(hwnd) {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    state.handle_slot_drag_move(hwnd, pt.y);
                    return LRESULT(0);
                }
                let close_rc = state.slot_close_rect(hwnd);
                let over_close = point_in_rect(close_rc, lparam_x(lparam), lparam_y(lparam));
                if let Some(slot) = state.slots.iter_mut().find(|s| s.slot_hwnd == hwnd) {
                    let changed = !slot.hovered || slot.close_hovered != over_close;
                    if !slot.hovered {
                        slot.hovered = true;
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    slot.close_hovered = over_close;
                    if changed {
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            if let Some(state) = get_state(main_hwnd) {
                if state.dragging_slot_hwnd.is_none() {
                    if let Some(slot) = state.slots.iter_mut().find(|s| s.slot_hwnd == hwnd) {
                        if slot.hovered || slot.close_hovered {
                            slot.hovered = false;
                            slot.close_hovered = false;
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                    }
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            if let Some(state) = get_state(main_hwnd) {
                let close_rc = state.slot_close_rect(hwnd);
                if !point_in_rect(close_rc, lparam_x(lparam), lparam_y(lparam)) {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    state.dragging_slot_hwnd = Some(hwnd);
                    state.drag_start_y = pt.y;
                    state.drag_moved = false;
                    let _ = SetCapture(hwnd);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if let Some(state) = get_state(main_hwnd) {
                let was_dragging = state.dragging_slot_hwnd == Some(hwnd);
                let did_move = state.drag_moved;
                if was_dragging {
                    state.dragging_slot_hwnd = None;
                    state.drag_moved = false;
                    let _ = ReleaseCapture();
                }

                if did_move {
                    return LRESULT(0);
                }

                let close_rc = state.slot_close_rect(hwnd);
                if point_in_rect(close_rc, lparam_x(lparam), lparam_y(lparam)) {
                    state.remove_slot_by_hwnd(hwnd);
                } else {
                    state.focus_slot_by_hwnd(hwnd);
                }
            }
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            if let Some(state) = get_state(main_hwnd) {
                if state.dragging_slot_hwnd == Some(hwnd) {
                    state.dragging_slot_hwnd = None;
                    state.drag_moved = false;
                }
            }
            return LRESULT(0);
        }
        WM_MBUTTONUP => {
            if let Some(state) = get_state(main_hwnd) {
                state.close_slot_source_by_hwnd(hwnd);
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            if let Some(state) = get_state(main_hwnd) {
                state.show_slot_context_menu(hwnd);
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            if let Some(state) = get_state(main_hwnd) {
                if state.max_scroll > 0 {
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let step = scale_dpi(SCROLL_STEP_LOGICAL, state.current_dpi);
                    let next = if delta > 0 {
                        state.scroll_offset - step
                    } else {
                        state.scroll_offset + step
                    };
                    state.scroll_offset = next.clamp(0, state.max_scroll);
                    state.relayout_slots();
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn apps_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = GetParent(hwnd).unwrap_or_default();
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);

            let bg = CreateSolidBrush(COLOR_BG_HEADER);
            FillRect(hdc, &rc, bg);
            let _ = DeleteObject(bg);

            // Top 1px divider separating AppsBar from ScrollContainer.
            let sep_pen = CreatePen(PS_SOLID, 1, COLOR_BORDER_SUBTLE);
            let old_pen = SelectObject(hdc, sep_pen);
            let _ = MoveToEx(hdc, 0, 0, None);
            let _ = LineTo(hdc, rc.right, 0);
            SelectObject(hdc, old_pen);
            let _ = DeleteObject(sep_pen);

            if let Some(state) = get_state(parent) {
                let (app_rects, add_rect) = state.apps_tile_rects();
                let r = scale_dpi(8, state.current_dpi);

                // Pinned app icon tiles
                for (idx, tile_rc) in app_rects.iter().enumerate() {
                    let hovered = state.app_hover_index == Some(idx);
                    if hovered {
                        let br = CreateSolidBrush(COLOR_BG_SLOT_HOVER);
                        let pn = CreatePen(PS_SOLID, 1, COLOR_ACCENT_ACTIVE);
                        let ob = SelectObject(hdc, br);
                        let op = SelectObject(hdc, pn);
                        let _ = RoundRect(
                            hdc,
                            tile_rc.left,
                            tile_rc.top,
                            tile_rc.right,
                            tile_rc.bottom,
                            r,
                            r,
                        );
                        SelectObject(hdc, ob);
                        SelectObject(hdc, op);
                        let _ = DeleteObject(br);
                        let _ = DeleteObject(pn);
                    }

                    if let Some(entry) = state.app_entries.get(idx) {
                        if let Some(ico) = entry.icon {
                            let ico_sz = scale_dpi(22, state.current_dpi);
                            let ix = tile_rc.left + ((tile_rc.right - tile_rc.left - ico_sz) / 2);
                            let iy = tile_rc.top + ((tile_rc.bottom - tile_rc.top - ico_sz) / 2);
                            let _ = DrawIconEx(hdc, ix, iy, ico, ico_sz, ico_sz, 0, None, DI_NORMAL);
                        } else {
                            // Fallback initial letter if no icon could be extracted.
                            SetBkMode(hdc, TRANSPARENT);
                            SetTextColor(hdc, COLOR_TEXT_PRIMARY);
                            let of = SelectObject(hdc, state.fonts.small);
                            let ch = entry.app.name.chars().next().unwrap_or('A').to_uppercase().to_string();
                            let mut wch = to_wide(&ch);
                            let mut tr = *tile_rc;
                            let _ = DrawTextW(
                                hdc,
                                &mut wch,
                                &mut tr,
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                            );
                            SelectObject(hdc, of);
                        }
                    }
                }

                // Trailing "+" add-app tile
                let add_hovered = state.app_hover_index == Some(usize::MAX);
                let add_br = CreateSolidBrush(if add_hovered {
                    COLOR_BG_SLOT_HOVER
                } else {
                    COLOR_BG_BASE
                });
                let add_pn = CreatePen(
                    PS_SOLID,
                    1,
                    if add_hovered {
                        COLOR_ACCENT_ACTIVE
                    } else {
                        COLOR_BORDER_SPLITTER
                    },
                );
                let ob = SelectObject(hdc, add_br);
                let op = SelectObject(hdc, add_pn);
                let _ = RoundRect(
                    hdc,
                    add_rect.left,
                    add_rect.top,
                    add_rect.right,
                    add_rect.bottom,
                    r,
                    r,
                );
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(add_br);
                let _ = DeleteObject(add_pn);

                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(
                    hdc,
                    if add_hovered {
                        COLOR_TEXT_PRIMARY
                    } else {
                        COLOR_TEXT_MUTED
                    },
                );
                let of = SelectObject(hdc, state.fonts.title);
                let mut plus = to_wide("+");
                let mut pr = add_rect;
                let _ = DrawTextW(
                    hdc,
                    &mut plus,
                    &mut pr,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                SelectObject(hdc, of);
            }

            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if let Some(state) = get_state(parent) {
                let x = lparam_x(lparam);
                let y = lparam_y(lparam);
                let (app_rects, add_rect) = state.apps_tile_rects();
                let mut next = None;
                for (idx, r) in app_rects.iter().enumerate() {
                    if point_in_rect(*r, x, y) {
                        next = Some(idx);
                        break;
                    }
                }
                if next.is_none() && point_in_rect(add_rect, x, y) {
                    next = Some(usize::MAX);
                }
                if next != state.app_hover_index {
                    state.app_hover_index = next;
                    if next.is_some() {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            if let Some(state) = get_state(parent) {
                if state.app_hover_index.is_some() {
                    state.app_hover_index = None;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if let Some(state) = get_state(parent) {
                let x = lparam_x(lparam);
                let y = lparam_y(lparam);
                let (app_rects, add_rect) = state.apps_tile_rects();
                for (idx, r) in app_rects.iter().enumerate() {
                    if point_in_rect(*r, x, y) {
                        if let Some(entry) = state.app_entries.get(idx) {
                            launch_app(&entry.app.path);
                        }
                        return LRESULT(0);
                    }
                }
                if point_in_rect(add_rect, x, y) {
                    state.add_pinned_app_dialog();
                }
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            if let Some(state) = get_state(parent) {
                let x = lparam_x(lparam);
                let y = lparam_y(lparam);
                let (app_rects, _) = state.apps_tile_rects();
                for (idx, r) in app_rects.iter().enumerate() {
                    if point_in_rect(*r, x, y) {
                        state.show_app_context_menu(idx);
                        return LRESULT(0);
                    }
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    if let Some(state) = get_state(hwnd) {
        if state.wm_taskbar_created != 0 && msg == state.wm_taskbar_created {
            state.tray.readd();
            return LRESULT(0);
        }

        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);

                if state.auto_hidden {
                    // Subtle accent edge strip indicating where to hover to reveal the dock.
                    let strip_brush = CreateSolidBrush(COLOR_ACCENT_ACTIVE);
                    FillRect(hdc, &rc, strip_brush);
                    let _ = DeleteObject(strip_brush);
                } else {
                    let bg_brush = CreateSolidBrush(COLOR_BG_BASE);
                    FillRect(hdc, &rc, bg_brush);
                    let _ = DeleteObject(bg_brush);
                }

                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if state.config.auto_hide && state.auto_hidden {
                    state.expand_from_autohide();
                }
                return LRESULT(0);
            }
            WM_SIZE => {
                state.layout_children();
                return LRESULT(0);
            }
            WM_TIMER => {
                if wparam.0 == TIMER_SYNC_ID {
                    state.check_autohide_hover();
                    state.sync_slots_lifecycle();
                }
                return LRESULT(0);
            }
            WM_APPBAR_CALLBACK => {
                if wparam.0 as u32 == ABN_POSCHANGED && state.visible && !state.config.auto_hide {
                    state.apply_layout_to_monitor();
        if state.config.auto_check_updates {
            state.spawn_update_check(true, 2000);
        }
                }
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE => {
                if state.visible {
                    state.apply_layout_to_monitor();
        if state.config.auto_check_updates {
            state.spawn_update_check(true, 2000);
        }
                }
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                if new_dpi >= 96 {
                    state.current_dpi = new_dpi;
                    state.fonts = FontSet::new(new_dpi);
                }
                if state.visible {
                    state.apply_layout_to_monitor();
        if state.config.auto_check_updates {
            state.spawn_update_check(true, 2000);
        }
                }
                return LRESULT(0);
            }
            WM_TRAYICON => {
                match lparam.0 as u32 {
                    WM_LBUTTONUP => state.toggle_visibility(),
                    WM_RBUTTONUP => state.show_tray_menu(),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_UPDATE_CHECK_DONE => {
                if lparam.0 != 0 {
                    let (silent, res) = *Box::from_raw(lparam.0 as *mut (bool, UpdateCheckResult));
                    let s = state.s();
                    match res {
                        UpdateCheckResult::UpdateAvailable(rel) => {
                            let msg = s
                                .update_available_fmt
                                .replace("{latest}", &rel.tag_name)
                                .replace("{current}", CURRENT_VERSION);
                            state.menu_open = true;
                            let ans = state.show_msg_box(
                                &msg,
                                s.update_title,
                                MB_YESNO | MB_ICONINFORMATION,
                            );
                            state.menu_open = false;
                            if ans == IDYES {
                                if let Some(url) = rel.exe_download_url {
                                    state.spawn_update_download(url, rel.html_url);
                                } else {
                                    launch_app(&rel.html_url);
                                }
                            }
                        }
                        UpdateCheckResult::UpToDate => {
                            if !silent {
                                let msg = format!(
                                    "{} (v{}).",
                                    s.update_up_to_date_prefix, CURRENT_VERSION
                                );
                                state.menu_open = true;
                                state.show_msg_box(
                                    &msg,
                                    s.update_title,
                                    MB_OK | MB_ICONINFORMATION,
                                );
                                state.menu_open = false;
                            }
                        }
                        UpdateCheckResult::Error => {
                            if !silent {
                                state.menu_open = true;
                                state.show_msg_box(
                                    s.update_check_failed,
                                    s.update_title,
                                    MB_OK | MB_ICONWARNING,
                                );
                                state.menu_open = false;
                            }
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_UPDATE_DOWNLOAD_DONE => {
                if lparam.0 != 0 {
                    let (html_url, res) =
                        *Box::from_raw(lparam.0 as *mut (String, Result<std::path::PathBuf, ()>));
                    match res {
                        Ok(new_exe) => {
                            state.cleanup();
                            let _ = updater::launch_updated_exe(&new_exe);
                            let _ = DestroyWindow(hwnd);
                        }
                        Err(()) => {
                            let s = state.s();
                            state.menu_open = true;
                            state.show_msg_box(
                                s.update_install_failed,
                                s.update_title,
                                MB_OK | MB_ICONWARNING,
                            );
                            state.menu_open = false;
                            launch_app(&html_url);
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                match cmd {
                    IDM_TOGGLE_VISIBLE => state.toggle_visibility(),
                    IDM_TOGGLE_AUTOHIDE => {
                        let next = !state.config.auto_hide;
                        state.set_auto_hide(next);
                    }
                    IDM_EDGE_RIGHT => state.set_edge(DockEdge::Right),
                    IDM_EDGE_LEFT => state.set_edge(DockEdge::Left),
                    IDM_ADD_ALL_WINDOWS => state.add_all_eligible_windows(),
                    IDM_CLEAR_ALL_WINDOWS => state.clear_all_windows(),
                    IDM_APP_OPEN => {
                        if let Some(idx) = state.app_menu_target.take() {
                            if let Some(entry) = state.app_entries.get(idx) {
                                launch_app(&entry.app.path);
                            }
                        }
                    }
                    IDM_APP_REMOVE => {
                        if let Some(idx) = state.app_menu_target.take() {
                            state.remove_pinned_app(idx);
                        }
                    }
                    IDM_TOGGLE_TOPMOST => {
                        let next = !state.config.always_on_top;
                        state.set_always_on_top(next);
                    }
                    IDM_OPACITY_100 => state.set_opacity_percent(100),
                    IDM_OPACITY_92 => state.set_opacity_percent(92),
                    IDM_OPACITY_82 => state.set_opacity_percent(82),
                    IDM_THUMB_90 => state.set_min_thumb_logical_h(90),
                    IDM_THUMB_130 => state.set_min_thumb_logical_h(130),
                    IDM_THUMB_180 => state.set_min_thumb_logical_h(180),
                    IDM_TOGGLE_AUTOSTART => {
                        let next = !registry::is_autostart_enabled();
                        let _ = registry::set_autostart_enabled(next);
                    }
                    IDM_TOGGLE_EXPLORER_MENU => {
                        let next = !registry::is_explorer_menu_enabled();
                        let _ = registry::set_explorer_menu_enabled(next);
                    }
                    IDM_OPEN_CONFIG_DIR => state.open_config_folder(),
                    IDM_RESET_DEFAULTS => state.reset_visual_defaults(),
                    IDM_TOGGLE_TITLES => {
                        let next = !state.config.show_window_titles;
                        state.set_show_window_titles(next);
                    }
                    IDM_LANG_PT => state.set_language(Language::Pt),
                    IDM_LANG_EN => state.set_language(Language::En),
                    IDM_SLOT_REMOVE => {
                        if let Some(sh) = state.slot_menu_target.take() {
                            state.remove_slot_by_hwnd(sh);
                        }
                    }
                    IDM_SLOT_CLOSE_SOURCE => {
                        if let Some(sh) = state.slot_menu_target.take() {
                            state.close_slot_source_by_hwnd(sh);
                        }
                    }
                    IDM_CHECK_UPDATES_NOW => state.spawn_update_check(false, 0),
                    IDM_TOGGLE_AUTO_UPDATES => {
                        let next = !state.config.auto_check_updates;
                        state.set_auto_check_updates(next);
                    }
                    IDM_EXIT => {
                        state.cleanup();
                        let _ = DestroyWindow(hwnd);
                    }
                    id if id >= IDM_PICK_WINDOW_BASE => {
                        let idx = id - IDM_PICK_WINDOW_BASE;
                        if let Some(win) = state.picker_menu_cache.get(idx).cloned() {
                            state.toggle_pin_window(win.hwnd);
                        }
                    }
                    id if id >= IDM_MONITOR_BASE => {
                        let idx = id - IDM_MONITOR_BASE;
                        if let Some(dev) = state.monitors_menu_cache.get(idx).cloned() {
                            state.set_monitor(dev);
                        }
                    }
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_QUERYENDSESSION => return LRESULT(1),
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    state.cleanup();
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                state.cleanup();
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            WM_DESTROY => {
                state.cleanup();
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn run(config: DockConfig) -> windows::core::Result<()> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let arrow = LoadCursorW(None, IDC_ARROW)?;
        let size_we = LoadCursorW(None, IDC_SIZEWE)?;
        let hand = LoadCursorW(None, IDC_HAND)?;

        let register = |name: PCWSTR, proc: _, cursor| {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(proc),
                hInstance: hinstance,
                hCursor: cursor,
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassExW(&wc);
        };

        register(w!("DockView_MainWindow"), main_wnd_proc, arrow);
        register(w!("DockView_HeaderBar"), header_wnd_proc, arrow);
        register(w!("DockView_Splitter"), splitter_wnd_proc, size_we);
        register(w!("DockView_ScrollContainer"), scroll_wnd_proc, arrow);
        register(w!("DockView_Slot"), slot_wnd_proc, hand);
        register(w!("DockView_AppsBar"), apps_wnd_proc, hand);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            w!("DockView_MainWindow"),
            w!("DockView"),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            config.width_logical_px,
            600,
            None,
            None,
            hinstance,
            None,
        )?;

        let header_hwnd = CreateWindowExW(
            Default::default(),
            w!("DockView_HeaderBar"),
            w!(""),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            config.width_logical_px,
            HEADER_LOGICAL_H,
            hwnd,
            None,
            hinstance,
            None,
        )?;

        let splitter_hwnd = CreateWindowExW(
            Default::default(),
            w!("DockView_Splitter"),
            w!(""),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            SPLITTER_LOGICAL_W,
            600,
            hwnd,
            None,
            hinstance,
            None,
        )?;

        let scroll_hwnd = CreateWindowExW(
            Default::default(),
            w!("DockView_ScrollContainer"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            0,
            HEADER_LOGICAL_H,
            config.width_logical_px,
            510,
            hwnd,
            None,
            hinstance,
            None,
        )?;

        let apps_hwnd = CreateWindowExW(
            Default::default(),
            w!("DockView_AppsBar"),
            w!(""),
            WS_CHILD | WS_VISIBLE,
            0,
            550,
            config.width_logical_px,
            50,
            hwnd,
            None,
            hinstance,
            None,
        )?;

        dwm::apply_window_dark_mode(hwnd);
        dwm::try_apply_backdrop(hwnd);
        dwm::try_disable_rounding(hwnd);

        let wm_taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let appbar = AppBarGuard::new(hwnd, config.edge);
        let tray = TrayIcon::new(hwnd, hinstance, tr(config.language).tray_tooltip);

        let app_entries: Vec<AppEntry> = config
            .pinned_apps
            .iter()
            .map(|app| AppEntry {
                app: app.clone(),
                icon: extract_file_icon(&app.path),
            })
            .collect();

        let mut state = Box::new(AppState {
            hinstance,
            hwnd,
            header_hwnd,
            splitter_hwnd,
            scroll_hwnd,
            apps_hwnd,
            appbar,
            tray,
            fonts: FontSet::new(96),
            auto_hidden: false,
            menu_open: false,
            config,
            visible: true,
            current_dpi: 96,
            current_monitor: None,
            monitors_menu_cache: Vec::new(),
            picker_menu_cache: Vec::new(),
            slots: Vec::new(),
            app_entries,
            app_hover_index: None,
            app_menu_target: None,
            slot_menu_target: None,
            dragging_slot_hwnd: None,
            drag_start_y: 0,
            drag_moved: false,
            scroll_offset: 0,
            max_scroll: 0,
            wm_taskbar_created,
            close_btn_hovered: false,
            autohide_btn_hovered: false,
            settings_btn_hovered: false,
            add_btn_hovered: false,
            splitter_hovered: false,
            splitter_dragging: false,
            last_resize_apply: None,
            cleaned_up: false,
        });

        let state_ptr: *mut AppState = &mut *state;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        state.apply_layout_to_monitor();
        if state.config.auto_check_updates {
            state.spawn_update_check(true, 2000);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        state.cleanup();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }

    Ok(())
}
