#![windows_subsystem = "windows"]

mod actions;
mod config;
mod explorer;
mod hooks;
mod launcher;
mod radial;
mod sound;
mod toast;

use crate::actions::to_wide_null;
use crate::config::{
    config_path, data_dir, init_log, load_config, log_line, safe_tail, save_config, trigger_display_name, AppConfig,
};
use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipCreateHICONFromBitmap, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush,
    GdipDeleteGraphics, GdipDeletePen, GdipDisposeImage, GdipDrawArc, GdipFillEllipse, GdipGetImageGraphicsContext,
    GdipGraphicsClear, GdipSetSmoothingMode, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBitmap, GpBrush,
    GpGraphics, GpPen, GpSolidFill, SmoothingModeAntiAlias, UnitPixel,
};
use crate::toast::PIXEL_FORMAT_32BPP_PARGB;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY_CURRENT_USER, KEY_READ,
    KEY_WRITE, REG_SZ,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwareness, PROCESS_PER_MONITOR_DPI_AWARE};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON, MB_ICONINFORMATION,
    MB_OK, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SM_CXSCREEN, SM_CYSCREEN,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_POWERBROADCAST,
    WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_APP_SHOW_RESOLVED: u32 = WM_APP + 120;
const PBT_APMRESUMESUSPEND_CODE: usize = 0x07;
const PBT_APMRESUMEAUTOMATIC_CODE: usize = 0x12;

const CMD_DEMO: u32 = 1001;
const CMD_OPEN_LAUNCHER: u32 = 1002;
const CMD_THEME_CYBER: u32 = 1010;
const CMD_THEME_SAKURA: u32 = 1011;
const CMD_THEME_MATRIX: u32 = 1012;
const CMD_THEME_LIGHT: u32 = 1013;
const CMD_SMART_SLICE: u32 = 1020;
const CMD_SOUNDS: u32 = 1021;
const CMD_ENABLE_LAUNCHER: u32 = 1022;
const CMD_OPEN_CONFIG: u32 = 1030;
const CMD_RELOAD_CONFIG: u32 = 1031;
const CMD_STARTUP: u32 = 1032;
const CMD_REINSTALL_HOOKS: u32 = 1033;
const CMD_EXIT: u32 = 1099;

const STARTUP_REG_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const STARTUP_APP_NAME: &str = "MiyoRadial";

static RESOLVING: AtomicBool = AtomicBool::new(false);
static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

struct ResolveGuard;
impl Drop for ResolveGuard {
    fn drop(&mut self) {
        RESOLVING.store(false, Ordering::Release);
    }
}

struct AppState {
    config: AppConfig,
    tray_icon: HICON,
}

thread_local! {
    static APP_STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn notify_toast(msg: &str, ms: u32) {
    toast::show_toast(msg, ms);
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        log_line(&format!("PANIC: {}", info));
    }));

    unsafe {
        let _ = SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE);
    }

    let args: Vec<String> = std::env::args().collect();
    let is_self_test = args.iter().any(|a| a.eq_ignore_ascii_case("--self-test"));
    let silent_start = args.iter().any(|a| a.eq_ignore_ascii_case("--silent"));

    let mut gdip_token = 0usize;
    let gdip_in = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    unsafe {
        let _ = GdiplusStartup(&mut gdip_token, &gdip_in, std::ptr::null_mut());
    }

    if is_self_test {
        let code = run_self_test();
        unsafe {
            if gdip_token != 0 {
                GdiplusShutdown(gdip_token);
            }
        }
        std::process::exit(code);
    }

    let mutex_name = to_wide_null("MiyoRadialMenu_SingleInstance");
    let _mutex = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let txt = to_wide_null("Miyo Radial đang chạy ở khay hệ thống (góc dưới bên phải màn hình).");
        let cap = to_wide_null("Miyo Radial");
        unsafe {
            MessageBoxW(None, PCWSTR(txt.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONINFORMATION);
            if gdip_token != 0 {
                GdiplusShutdown(gdip_token);
            }
        }
        return;
    }

    init_log();
    let mut cfg = load_config();
    toast::set_light_theme(cfg.theme.eq_ignore_ascii_case("FrostedLight"));
    log_line(&format!("MiyoRadial starting. TriggerMode={}", cfg.trigger_mode));

    if !cfg.auto_start_configured || is_startup_enabled() {
        set_startup_enabled(true);
        if !cfg.auto_start_configured {
            cfg.auto_start_configured = true;
            save_config(&cfg);
        }
    }

    let tb_msg = unsafe { RegisterWindowMessageW(PCWSTR(to_wide_null("TaskbarCreated").as_ptr())) };
    WM_TASKBAR_CREATED.store(tb_msg, Ordering::Relaxed);

    let ctrl_hwnd = create_controller_window();
    toast::init_toast_window(ctrl_hwnd);
    let _radial_hwnd = radial::init_radial_window(ctrl_hwnd, &cfg);
    let _launcher_hwnd = launcher::init_launcher_window(ctrl_hwnd, &cfg);
    let tray_icon = unsafe { create_tray_icon() };

    APP_STATE.with(|cell| {
        *cell.borrow_mut() = Some(AppState {
            config: cfg.clone(),
            tray_icon,
        });
    });

    add_tray_icon(ctrl_hwnd, tray_icon, &cfg);

    let hooks_ok = hooks::install(ctrl_hwnd, &cfg);
    log_line(&format!(
        "HooksInstalled={} LauncherEnabled={} LauncherApps={}",
        hooks_ok,
        cfg.enable_launcher,
        cfg.launcher_apps.len()
    ));

    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(400));
        explorer::warmup();
    });

    if !silent_start && cfg.show_toasts {
        toast::show_toast(
            &format!(
                "Miyo Radial ({} • Ctrl+Alt×2)",
                trigger_display_name(&cfg.trigger_mode)
            ),
            2200,
        );
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    hooks::uninstall();
    radial::cleanup();
    launcher::cleanup();
    toast::cleanup_gdip_cache();
    remove_tray_icon(ctrl_hwnd);
    unsafe {
        if !tray_icon.0.is_null() {
            let _ = DestroyIcon(tray_icon);
        }
        if gdip_token != 0 {
            GdiplusShutdown(gdip_token);
        }
    }
}

fn create_controller_window() -> HWND {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls_name = to_wide_null("MiyoRadialController");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(controller_wndproc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        CreateWindowExW(
            Default::default(),
            PCWSTR(cls_name.as_ptr()),
            PCWSTR(to_wide_null("MiyoRadialController").as_ptr()),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )
        .unwrap_or_default()
    }
}

unsafe fn create_tray_icon() -> HICON {
    let mut bmp: *mut GpBitmap = std::ptr::null_mut();
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    let mut hicon = HICON::default();
    if GdipCreateBitmapFromScan0(32, 32, 0, PIXEL_FORMAT_32BPP_PARGB, None, &mut bmp)
        == windows::Win32::Graphics::GdiPlus::Ok
    {
        if GdipGetImageGraphicsContext(bmp as *mut _, &mut g) == windows::Win32::Graphics::GdiPlus::Ok {
            let _ = GdipGraphicsClear(g, 0);
            let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);

            let mut pen: *mut GpPen = std::ptr::null_mut();
            let _ = GdipCreatePen1(toast::argb(255, 56, 189, 248), 5.0, UnitPixel, &mut pen);
            if !pen.is_null() {
                for start in [-125.0f32, -35.0, 55.0, 145.0] {
                    let _ = GdipDrawArc(g, pen, 4.0, 4.0, 24.0, 24.0, start, 70.0);
                }
                let _ = GdipDeletePen(pen);
            }

            let mut brush: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(toast::argb(255, 255, 255, 255), &mut brush);
            if !brush.is_null() {
                let _ = GdipFillEllipse(g, brush as *mut GpBrush, 12.0, 12.0, 8.0, 8.0);
                let _ = GdipDeleteBrush(brush as *mut GpBrush);
            }
            let _ = GdipDeleteGraphics(g);
        }
        let _ = GdipCreateHICONFromBitmap(bmp, &mut hicon);
        let _ = GdipDisposeImage(bmp as *mut _);
    }
    hicon
}

fn fill_tip(tip: &mut [u16; 128], text: &str) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let n = wide.len().min(127);
    tip[..n].copy_from_slice(&wide[..n]);
    tip[n] = 0;
}

fn add_tray_icon(hwnd: HWND, icon: HICON, cfg: &AppConfig) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: icon,
        ..Default::default()
    };
    fill_tip(&mut nid.szTip, &format!("Miyo Radial ({})", trigger_display_name(&cfg.trigger_mode)));
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn update_tray_tip(hwnd: HWND, cfg: &AppConfig) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_TIP,
        ..Default::default()
    };
    fill_tip(&mut nid.szTip, &format!("Miyo Radial ({})", trigger_display_name(&cfg.trigger_mode)));
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let cfg = APP_STATE
        .with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.config.clone())))
        .unwrap_or_default();
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let Ok(theme_menu) = CreatePopupMenu() else {
        let _ = DestroyMenu(menu);
        return;
    };
    let Ok(opts_menu) = CreatePopupMenu() else {
        let _ = DestroyMenu(theme_menu);
        let _ = DestroyMenu(menu);
        return;
    };

    let themes = [
        (CMD_THEME_CYBER, "Midnight Slate", "CyberNeon"),
        (CMD_THEME_LIGHT, "Frosted Light", "FrostedLight"),
        (CMD_THEME_SAKURA, "Soft Sakura", "SakuraGlow"),
        (CMD_THEME_MATRIX, "Deep Emerald", "MatrixHacker"),
    ];
    for (id, label, key) in themes {
        let flag = if cfg.theme.eq_ignore_ascii_case(key) {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let _ = AppendMenuW(theme_menu, flag, id as usize, PCWSTR(to_wide_null(label).as_ptr()));
    }

    let launcher_flag = MF_STRING | if cfg.enable_launcher { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(
        opts_menu,
        launcher_flag,
        CMD_ENABLE_LAUNCHER as usize,
        PCWSTR(to_wide_null("Bảng ứng dụng nhanh (Ctrl + Alt×2)").as_ptr()),
    );
    let smart_flag = MF_STRING | if cfg.smart_context_slice { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(
        opts_menu,
        smart_flag,
        CMD_SMART_SLICE as usize,
        PCWSTR(to_wide_null("Ô thông minh theo loại file").as_ptr()),
    );
    let snd_flag = MF_STRING | if cfg.enable_sounds { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(
        opts_menu,
        snd_flag,
        CMD_SOUNDS as usize,
        PCWSTR(to_wide_null("Âm thanh hiệu ứng").as_ptr()),
    );
    let _ = AppendMenuW(opts_menu, MF_SEPARATOR, 0, None);
    let start_flag = MF_STRING | if is_startup_enabled() { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(
        opts_menu,
        start_flag,
        CMD_STARTUP as usize,
        PCWSTR(to_wide_null("Khởi động cùng Windows").as_ptr()),
    );
    let _ = AppendMenuW(
        opts_menu,
        MF_STRING,
        CMD_REINSTALL_HOOKS as usize,
        PCWSTR(to_wide_null("Khởi động lại Hook").as_ptr()),
    );

    let _ = AppendMenuW(
        menu,
        MF_STRING,
        CMD_OPEN_LAUNCHER as usize,
        PCWSTR(to_wide_null("Bảng ứng dụng (Ctrl + Alt×2)").as_ptr()),
    );
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        CMD_DEMO as usize,
        PCWSTR(to_wide_null("Xem thử Radial Menu").as_ptr()),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(
        menu,
        MF_POPUP,
        theme_menu.0 as usize,
        PCWSTR(to_wide_null("Giao diện").as_ptr()),
    );
    let _ = AppendMenuW(
        menu,
        MF_POPUP,
        opts_menu.0 as usize,
        PCWSTR(to_wide_null("Tùy chọn").as_ptr()),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        CMD_OPEN_CONFIG as usize,
        PCWSTR(to_wide_null("Mở cấu hình (config.json)").as_ptr()),
    );
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        CMD_RELOAD_CONFIG as usize,
        PCWSTR(to_wide_null("Tải lại cấu hình").as_ptr()),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT as usize, PCWSTR(to_wide_null("Thoát").as_ptr()));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
}

fn show_demo_radial() {
    unsafe {
        let cx = GetSystemMetrics(SM_CXSCREEN) / 2;
        let cy = GetSystemMetrics(SM_CYSCREEN) / 2;
        let cfg_p = config_path();
        if !cfg_p.exists() {
            let cfg = APP_STATE
                .with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.config.clone())))
                .unwrap_or_default();
            save_config(&cfg);
        }
        radial::show_at(cx, cy, &cfg_p.to_string_lossy());
    }
}

fn is_startup_enabled() -> bool {
    unsafe {
        let sub = to_wide_null(STARTUP_REG_KEY);
        let name = to_wide_null(STARTUP_APP_NAME);
        let mut hkey = Default::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let exists = RegQueryValueExW(hkey, PCWSTR(name.as_ptr()), None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

fn set_startup_enabled(enable: bool) {
    unsafe {
        let sub = to_wide_null(STARTUP_REG_KEY);
        let name = to_wide_null(STARTUP_APP_NAME);
        let mut hkey = Default::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_WRITE, &mut hkey).is_err() {
            return;
        }
        if enable {
            if let Ok(exe) = std::env::current_exe() {
                let val = format!("\"{}\" --silent", exe.to_string_lossy());
                let val_w = to_wide_null(&val);
                let bytes = std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2);
                let _ = RegSetValueExW(hkey, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(name.as_ptr()));
        }
        let _ = RegCloseKey(hkey);
    }
}

unsafe extern "system" fn controller_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let tb_msg = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
    if tb_msg != 0 && msg == tb_msg {
        let snap = APP_STATE.with(|c| {
            c.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|st| (st.tray_icon, st.config.clone())))
        });
        if let Some((icon, cfg)) = snap {
            add_tray_icon(hwnd, icon, &cfg);
            log_line("Tray icon restored after TaskbarCreated");
        }
        return LRESULT(0);
    }

    match msg {
        WM_POWERBROADCAST => {
            if wparam.0 == PBT_APMRESUMEAUTOMATIC_CODE || wparam.0 == PBT_APMRESUMESUSPEND_CODE {
                let cfg_opt = APP_STATE.with(|c| {
                    c.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|st| st.config.clone()))
                });
                if let Some(cfg) = cfg_opt {
                    let ok = hooks::reinstall(hwnd, &cfg);
                    log_line(&format!("Hooks reinstalled after sleep resume: {}", ok));
                }
            }
            return LRESULT(0);
        }
        toast::WM_APP_SHOW_TOAST => {
            toast::handle_show_toast_on_ui(lparam);
            return LRESULT(0);
        }
        hooks::WM_APP_TOGGLE_LAUNCHER => {
            radial::hide_menu();
            launcher::toggle();
            return LRESULT(0);
        }
        hooks::WM_APP_LAUNCHER_OUTSIDE => {
            launcher::hide();
            return LRESULT(0);
        }
        launcher::WM_APP_LAUNCH_APP => {
            if let Some(app) = launcher::take_pending_app() {
                let show_toasts = APP_STATE
                    .with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.config.show_toasts)))
                    .unwrap_or(true);
                log_line(&format!("LaunchApp: {} -> {}", app.name, app.path));
                actions::launch_app(&app.name, &app.path, &app.args, show_toasts, notify_toast);
            }
            return LRESULT(0);
        }
        hooks::WM_APP_TRIGGER_PRESSED => {
            if RESOLVING
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_err()
            {
                return LRESULT(0);
            }
            let (px, py) = hooks::unpack_xy(wparam);
            let clicked_hwnd_raw = lparam.0;
            let ctrl_raw = hwnd.0 as isize;
            std::thread::spawn(move || {
                let _guard = ResolveGuard;
                let clicked_hwnd = HWND(clicked_hwnd_raw as *mut std::ffi::c_void);
                let ctrl_hwnd = HWND(ctrl_raw as *mut std::ffi::c_void);
                let res = std::panic::catch_unwind(|| explorer::resolve_file_at_point(px, py, clicked_hwnd));
                if let Ok(Some(resolved)) = res {
                    log_line(&format!("ResolvedPath={}", resolved));
                    let boxed = Box::into_raw(Box::new((px, py, resolved)));
                    if PostMessageW(ctrl_hwnd, WM_APP_SHOW_RESOLVED, WPARAM(0), LPARAM(boxed as isize)).is_err() {
                        drop(Box::from_raw(boxed));
                    }
                }
            });
            return LRESULT(0);
        }
        WM_APP_SHOW_RESOLVED => {
            let ptr = lparam.0 as *mut (i32, i32, String);
            if !ptr.is_null() {
                let (px, py, path) = *Box::from_raw(ptr);
                radial::show_at(px, py, &path);
            }
            return LRESULT(0);
        }
        hooks::WM_APP_TRIGGER_RELEASED => {
            let (px, py) = hooks::unpack_xy(wparam);
            radial::handle_external_release(px, py);
            return LRESULT(0);
        }
        hooks::WM_APP_CLICKED_OUTSIDE => {
            radial::hide_menu();
            return LRESULT(0);
        }
        radial::WM_APP_EXECUTE_ACTION => {
            if let Some((slice, path)) = radial::take_pending_action() {
                let show_toasts = APP_STATE
                    .with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.config.show_toasts)))
                    .unwrap_or(true);
                log_line(&format!("ActionSelected: {} -> {}", slice.action, path));
                actions::execute_action(&slice, &path, show_toasts, notify_toast);
            }
            return LRESULT(0);
        }
        WM_TRAY_ICON => {
            let ev = lparam.0 as u32;
            if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
                return LRESULT(0);
            }
            if ev == WM_LBUTTONDBLCLK {
                show_demo_radial();
                return LRESULT(0);
            }
        }
        WM_COMMAND => {
            let cmd = (wparam.0 & 0xFFFF) as u32;
            match cmd {
                CMD_OPEN_LAUNCHER => {
                    radial::hide_menu();
                    launcher::show();
                }
                CMD_DEMO => {
                    launcher::hide();
                    show_demo_radial();
                }
                CMD_THEME_CYBER | CMD_THEME_SAKURA | CMD_THEME_MATRIX | CMD_THEME_LIGHT => {
                    let (key, label) = match cmd {
                        CMD_THEME_SAKURA => ("SakuraGlow", "Soft Sakura"),
                        CMD_THEME_MATRIX => ("MatrixHacker", "Deep Emerald"),
                        CMD_THEME_LIGHT => ("FrostedLight", "Frosted Light"),
                        _ => ("CyberNeon", "Midnight Slate"),
                    };
                    let updated = APP_STATE.with(|c| {
                        let mut g = c.try_borrow_mut().ok()?;
                        let st = g.as_mut()?;
                        st.config.theme = key.to_string();
                        Some(st.config.clone())
                    });
                    if let Some(cfg) = updated {
                        save_config(&cfg);
                        toast::set_light_theme(cfg.theme.eq_ignore_ascii_case("FrostedLight"));
                        radial::update_config(&cfg);
                        launcher::update_config(&cfg);
                        sound::play_select(cfg.enable_sounds);
                        if cfg.show_toasts {
                            toast::show_toast(&format!("Giao diện: {}", label), 2000);
                        }
                    }
                }
                CMD_ENABLE_LAUNCHER => {
                    let updated = APP_STATE.with(|c| {
                        let mut g = c.try_borrow_mut().ok()?;
                        let st = g.as_mut()?;
                        st.config.enable_launcher = !st.config.enable_launcher;
                        Some(st.config.clone())
                    });
                    if let Some(cfg) = updated {
                        save_config(&cfg);
                        hooks::update_config(&cfg);
                        if !cfg.enable_launcher {
                            launcher::hide();
                        }
                        if cfg.show_toasts {
                            toast::show_toast(
                                if cfg.enable_launcher {
                                    "Đã bật Launcher (Ctrl + Alt×2)"
                                } else {
                                    "Đã tắt Launcher"
                                },
                                2000,
                            );
                        }
                    }
                }
                CMD_SMART_SLICE => {
                    let updated = APP_STATE.with(|c| {
                        let mut g = c.try_borrow_mut().ok()?;
                        let st = g.as_mut()?;
                        st.config.smart_context_slice = !st.config.smart_context_slice;
                        Some(st.config.clone())
                    });
                    if let Some(cfg) = updated {
                        save_config(&cfg);
                        radial::update_config(&cfg);
                        if cfg.show_toasts {
                            toast::show_toast(
                                if cfg.smart_context_slice {
                                    "Đã bật Ô thông minh theo loại file"
                                } else {
                                    "Đã tắt Ô thông minh"
                                },
                                2000,
                            );
                        }
                    }
                }
                CMD_SOUNDS => {
                    let updated = APP_STATE.with(|c| {
                        let mut g = c.try_borrow_mut().ok()?;
                        let st = g.as_mut()?;
                        st.config.enable_sounds = !st.config.enable_sounds;
                        Some(st.config.clone())
                    });
                    if let Some(cfg) = updated {
                        save_config(&cfg);
                        if cfg.enable_sounds {
                            sound::play_select(true);
                        }
                        if cfg.show_toasts {
                            toast::show_toast(
                                if cfg.enable_sounds {
                                    "Đã bật âm thanh hiệu ứng"
                                } else {
                                    "Đã tắt âm thanh hiệu ứng"
                                },
                                2000,
                            );
                        }
                    }
                }
                CMD_OPEN_CONFIG => {
                    let p = config_path();
                    let cfg_opt = APP_STATE.with(|c| {
                        c.try_borrow().ok().and_then(|g| g.as_ref().map(|st| st.config.clone()))
                    });
                    if let Some(cfg) = cfg_opt {
                        if !p.exists() {
                            save_config(&cfg);
                        }
                    }
                    let _ = Command::new("notepad.exe").arg(p).spawn();
                }
                CMD_RELOAD_CONFIG => {
                    let new_cfg = load_config();
                    APP_STATE.with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut() {
                            if let Some(st) = g.as_mut() {
                                st.config = new_cfg.clone();
                            }
                        }
                    });
                    toast::set_light_theme(new_cfg.theme.eq_ignore_ascii_case("FrostedLight"));
                    hooks::update_config(&new_cfg);
                    radial::update_config(&new_cfg);
                    launcher::update_config(&new_cfg);
                    update_tray_tip(hwnd, &new_cfg);
                    if new_cfg.show_toasts {
                        toast::show_toast("Đã tải lại config.json", 2000);
                    }
                }
                CMD_REINSTALL_HOOKS => {
                    let cfg_opt = APP_STATE.with(|c| {
                        c.try_borrow().ok().and_then(|g| g.as_ref().map(|st| st.config.clone()))
                    });
                    if let Some(cfg) = cfg_opt {
                        let ok = hooks::reinstall(hwnd, &cfg);
                        log_line(&format!("Manual hook reinstall: {}", ok));
                        if cfg.show_toasts {
                            toast::show_toast(
                                if ok {
                                    "Đã khởi động lại Hook thành công!"
                                } else {
                                    "Lỗi khởi động lại Hook!"
                                },
                                2200,
                            );
                        }
                    }
                }
                CMD_STARTUP => {
                    let next = !is_startup_enabled();
                    set_startup_enabled(next);
                    let show = APP_STATE
                        .with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.config.show_toasts)))
                        .unwrap_or(true);
                    if show {
                        toast::show_toast(
                            if next {
                                "Đã bật khởi động cùng Windows"
                            } else {
                                "Đã tắt khởi động cùng Windows"
                            },
                            2000,
                        );
                    }
                }
                CMD_EXIT => {
                    PostQuitMessage(0);
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn run_self_test() -> i32 {
    let log_p = data_dir().join("self_test.log");
    match run_self_test_inner() {
        Ok(()) => {
            let _ = fs::write(&log_p, "SELF_TEST_OK");
            0
        }
        Err(e) => {
            let _ = fs::write(&log_p, format!("SELF_TEST_FAIL: {}", e));
            1
        }
    }
}

fn run_self_test_inner() -> Result<(), String> {
    let cfg = load_config();
    if cfg.slices.len() != 4 {
        return Err("Config slices count != 4".to_string());
    }
    save_config(&cfg);

    sound::play_hover(false);
    let ctrl = create_controller_window();
    toast::init_toast_window(ctrl);
    toast::set_light_theme(false);
    toast::render_self_test_toast();
    toast::set_light_theme(true);
    toast::render_self_test_toast();
    toast::set_light_theme(cfg.theme.eq_ignore_ascii_case("FrostedLight"));
    let _r = radial::init_radial_window(ctrl, &cfg);
    radial::render_self_test_themes(&cfg);
    let _l = launcher::init_launcher_window(ctrl, &cfg);
    launcher::render_self_test(&cfg);
    radial::cleanup();
    launcher::cleanup();
    toast::cleanup_gdip_cache();

    // Verify smart right slice routing (including .htm and .mp3 regression cases from miyo.log)
    let def_right = cfg.slices.iter().find(|s| s.direction == "Right").ok_or("Missing Right slice")?;
    let htm = actions::resolve_smart_right_slice(def_right, r"C:\tmp\test.htm", true);
    if htm.action != "open_default" {
        return Err(format!("Expected open_default for .htm, got {}", htm.action));
    }
    let mp3 = actions::resolve_smart_right_slice(def_right, r"C:\tmp\song.mp3", true);
    if mp3.action != "open_default" {
        return Err(format!("Expected open_default for .mp3, got {}", mp3.action));
    }
    let pdf = actions::resolve_smart_right_slice(def_right, r"C:\tmp\doc.pdf", true);
    if pdf.action != "pdf_to_word" {
        return Err(format!("Expected pdf_to_word for .pdf, got {}", pdf.action));
    }

    // Verify launcher default app detection found active apps
    if cfg.active_launcher_apps().is_empty() {
        return Err("active_launcher_apps should not be empty".to_string());
    }

    // Verify safe UTF-8 truncation with Vietnamese multi-byte characters
    let vn = "Lỗi chuyển đổi tiếng Việt có dấu ✓✓✓";
    let tailed = safe_tail(vn, 10);
    if tailed.is_empty() {
        return Err("safe_tail failed".to_string());
    }

    let temp_dir = std::env::temp_dir().join(format!("MiyoRustTest_{}", std::process::id()));
    fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;
    let sample = temp_dir.join("sample.txt");
    fs::write(&sample, "Miyo Radial Rust Self Test").map_err(|e| e.to_string())?;
    let sample_str = sample.to_string_lossy().to_string();

    let zip_path = actions::create_zip_archive(&sample_str)?;
    if !Path::new(&zip_path).exists() {
        return Err("Zip not created".to_string());
    }
    let ext_dir = actions::extract_zip_archive(&zip_path)?;
    if !Path::new(&ext_dir).is_dir() {
        return Err("Extracted dir not created".to_string());
    }
    let dup = actions::duplicate_file(&sample_str)?;
    if !Path::new(&dup).exists() {
        return Err("Duplicate not created".to_string());
    }

    // Minimal valid 1-page PDF for pdf2docx verification
    let pdf_path = temp_dir.join("sample.pdf");
    write_minimal_pdf(&pdf_path)?;
    let docx_path = actions::convert_pdf_to_word(&pdf_path.to_string_lossy())?;
    let docx_bytes = fs::read(&docx_path).map_err(|e| e.to_string())?;
    if docx_bytes.len() < 1000 || docx_bytes[0] != 0x50 || docx_bytes[1] != 0x4B {
        return Err("Converted .docx is invalid".to_string());
    }

    let _ = fs::remove_dir_all(&temp_dir);
    Ok(())
}

fn write_minimal_pdf(path: &Path) -> Result<(), String> {
    let o1 = "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
    let o2 = "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n";
    let o3 = "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n";
    let stream = "BT /F1 18 Tf 72 720 Td (Hello Miyo Rust) Tj ET\n";
    let o4 = format!("4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n", stream.len(), stream);
    let o5 = "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n";

    let mut s = String::from("%PDF-1.4\n");
    let off1 = s.len();
    s.push_str(o1);
    let off2 = s.len();
    s.push_str(o2);
    let off3 = s.len();
    s.push_str(o3);
    let off4 = s.len();
    s.push_str(&o4);
    let off5 = s.len();
    s.push_str(o5);
    let xref_off = s.len();
    s.push_str(&format!(
        "xref\n0 6\n0000000000 65535 f \n{:010} 00000 n \n{:010} 00000 n \n{:010} 00000 n \n{:010} 00000 n \n{:010} 00000 n \ntrailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        off1, off2, off3, off4, off5, xref_off
    ));
    fs::write(path, s.as_bytes()).map_err(|e| e.to_string())
}
