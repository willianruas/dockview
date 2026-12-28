#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appbar;
mod config;
mod dwm;
mod i18n;
mod layout;
mod registry;
mod ui;
mod updater;
mod window_enum;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

struct MutexGuard(HANDLE);

impl Drop for MutexGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn acquire_single_instance() -> Option<MutexGuard> {
    unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\DockView_SingleInstance_Mutex")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(MutexGuard(handle))
    }
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        appbar::emergency_remove_appbar();
        default_hook(info);
    }));
}

fn main() {
    // 1. Defensive PerMonitorV2 DPI awareness (complements assets/app.manifest).
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // 2. Prevent duplicate instances from competing for AppBar space.
    // When relaunched by the self-updater (`--relaunch`), wait briefly for the previous process to exit.
    let is_relaunch = std::env::args().any(|a| a == "--relaunch");
    let mut instance_guard = acquire_single_instance();
    if instance_guard.is_none() && is_relaunch {
        for _ in 0..25 {
            std::thread::sleep(std::time::Duration::from_millis(120));
            instance_guard = acquire_single_instance();
            if instance_guard.is_some() {
                break;
            }
        }
    }
    let Some(_instance_guard) = instance_guard else {
        return;
    };

    // 2b. Clean up any leftover `.old` executable from a previous auto-update.
    updater::cleanup_old_binary();

    // 3. Zero Ghost-Space panic hook.
    install_panic_hook();

    // 4. Load persisted configuration and run native Win32 sidebar.
    let cfg = config::load_config();
    if let Err(err) = ui::run(cfg) {
        appbar::emergency_remove_appbar();
        eprintln!("DockView error: {err}");
    }
}
