use crate::supervisor::DaemonSupervisor;
use std::ptr;
use std::sync::{Arc, OnceLock};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PostQuitMessage, RegisterClassW,
    TranslateMessage, WM_POWERBROADCAST, WM_TIMER, WNDCLASSW, SetTimer,
};

static POWER_SUPERVISOR: OnceLock<Arc<DaemonSupervisor>> = OnceLock::new();

unsafe extern "system" fn power_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_POWERBROADCAST => {
            if let Some(sup) = POWER_SUPERVISOR.get() {
                match wparam as u32 {
                    PBT_APMSUSPEND => {
                        tracing::info!("Windows suspend detected: shutting down device lighting");
                        sup.on_suspend();
                    }
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                        tracing::info!("Windows resume detected: restoring device lighting");
                        sup.on_resume();
                    }
                    _ => {}
                }
            }
            1
        }
        WM_TIMER => {
            if let Some(sup) = POWER_SUPERVISOR.get() {
                if !sup.is_running() {
                    unsafe {
                        PostQuitMessage(0);
                    }
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn generate_tray_icon() -> Icon {
    let size = 16u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 7.0 {
                let hue = ((x + y) as f32 / 30.0).rem_euclid(1.0);
                let c = rrgb_core::effects::hsv_to_rgb(hue, 0.9, 1.0);
                rgba.extend_from_slice(&[c.r, c.g, c.b, 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    Icon::from_rgba(rgba, size, size).expect("valid 16x16 tray icon")
}

fn launch_ui_binary() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let ui_exe = dir.join("rrgb-ui.exe");
            if ui_exe.exists() {
                let _ = std::process::Command::new(ui_exe).spawn();
                return;
            }
        }
    }
    let _ = std::process::Command::new("rrgb-ui.exe").spawn();
}

/// Runs the Windows tray icon + power-event message loop on the main thread until quit.
pub fn run_tray_and_power_loop(supervisor: Arc<DaemonSupervisor>) {
    let _ = POWER_SUPERVISOR.set(Arc::clone(&supervisor));

    let menu = Menu::new();
    let item_open = MenuItem::new("Open RRGB", true, None);
    let item_pause = MenuItem::new("Pause / Resume Lighting", true, None);
    let item_reload = MenuItem::new("Rescan Devices", true, None);
    let item_quit = MenuItem::new("Quit RRGB", true, None);
    let _ = menu.append(&item_open);
    let _ = menu.append(&item_pause);
    let _ = menu.append(&item_reload);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_quit);

    let _tray = TrayIconBuilder::new()
        .with_tooltip("RRGB Daemon")
        .with_menu(Box::new(menu))
        .with_icon(generate_tray_icon())
        .build();

    let open_id = item_open.id().clone();
    let pause_id = item_pause.id().clone();
    let reload_id = item_reload.id().clone();
    let quit_id = item_quit.id().clone();

    let class_name: Vec<u16> = "RrgbPowerWindow\0".encode_utf16().collect();
    let hwnd = unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(power_wnd_proc),
            hInstance: hinst,
            lpszClassName: class_name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        );
        SetTimer(hwnd, 1, 250, None);
        hwnd
    };

    let menu_rx = MenuEvent::receiver();
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);

            while let Ok(ev) = menu_rx.try_recv() {
                if ev.id == open_id {
                    launch_ui_binary();
                } else if ev.id == pause_id {
                    supervisor.toggle_paused();
                } else if ev.id == reload_id {
                    supervisor.stop_all_workers(false);
                    supervisor.sync_devices();
                } else if ev.id == quit_id {
                    supervisor.request_shutdown();
                    PostQuitMessage(0);
                }
            }
        }
        if !hwnd.is_null() {
            DestroyWindow(hwnd);
        }
    }
}
