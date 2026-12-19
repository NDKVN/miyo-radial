use crate::config::AppConfig;
use crate::explorer::is_explorer_file_view;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_MENU, VK_OEM_3, VK_RCONTROL, VK_RMENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetAncestor, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WindowFromPoint,
    GA_ROOT, HHOOK, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

pub const WM_APP_TRIGGER_PRESSED: u32 = WM_APP + 101;
pub const WM_APP_TRIGGER_RELEASED: u32 = WM_APP + 102;
pub const WM_APP_CLICKED_OUTSIDE: u32 = WM_APP + 103;
pub const WM_APP_TOGGLE_LAUNCHER: u32 = WM_APP + 104;
pub const WM_APP_LAUNCHER_OUTSIDE: u32 = WM_APP + 105;

static CONTROLLER_HWND: AtomicIsize = AtomicIsize::new(0);
static MENU_HWND: AtomicIsize = AtomicIsize::new(0);
static MENU_VISIBLE: AtomicBool = AtomicBool::new(false);
static MENU_CX: AtomicI32 = AtomicI32::new(0);
static MENU_CY: AtomicI32 = AtomicI32::new(0);
static MENU_HIT_RADIUS: AtomicI32 = AtomicI32::new(160);

static LAUNCHER_HWND: AtomicIsize = AtomicIsize::new(0);
static LAUNCHER_VISIBLE: AtomicBool = AtomicBool::new(false);
static LAUNCHER_LEFT: AtomicI32 = AtomicI32::new(0);
static LAUNCHER_TOP: AtomicI32 = AtomicI32::new(0);
static LAUNCHER_RIGHT: AtomicI32 = AtomicI32::new(0);
static LAUNCHER_BOTTOM: AtomicI32 = AtomicI32::new(0);
static LAUNCHER_ENABLED: AtomicBool = AtomicBool::new(true);

static SWALLOWED_DOWN: AtomicBool = AtomicBool::new(false);
static SWALLOWED_DOWN_TICK: AtomicU64 = AtomicU64::new(0);
static FN_HELD: AtomicBool = AtomicBool::new(false);

// Ctrl + double-tap Alt state (ignores auto-repeat and intervening keys/clicks)
static ALT_HELD: AtomicBool = AtomicBool::new(false);
static ALT_TAP_COUNT: AtomicU8 = AtomicU8::new(0);
static LAST_ALT_DOWN_TICK: AtomicU64 = AtomicU64::new(0);
static ALT_DIRTY: AtomicBool = AtomicBool::new(false);

static TRIGGER_MODE_CODE: AtomicU32 = AtomicU32::new(0); // 0=AltLeft,1=FnLeft,2=AltRight,3=CtrlAltLeft,4=TildeLeft,5=Middle,6=X1
static FN_VK_CODE: AtomicU32 = AtomicU32::new(0);
static FN_SCAN_CODE: AtomicU32 = AtomicU32::new(0);

static mut MOUSE_HOOK: HHOOK = HHOOK(std::ptr::null_mut());
static mut KEYBOARD_HOOK: HHOOK = HHOOK(std::ptr::null_mut());

fn encode_mode(mode: &str) -> u32 {
    match mode {
        "FnLeftClick" => 1,
        "AltRightClick" => 2,
        "CtrlAltLeftClick" => 3,
        "TildeLeftClick" => 4,
        "MiddleClick" => 5,
        "XButton1Click" => 6,
        _ => 0,
    }
}

pub fn set_menu_state(menu_hwnd: HWND, visible: bool) {
    MENU_HWND.store(menu_hwnd.0 as isize, Ordering::Relaxed);
    MENU_VISIBLE.store(visible, Ordering::Relaxed);
}

pub fn set_menu_bounds(cx: i32, cy: i32, radius: i32) {
    MENU_CX.store(cx, Ordering::Relaxed);
    MENU_CY.store(cy, Ordering::Relaxed);
    MENU_HIT_RADIUS.store(radius, Ordering::Relaxed);
}

pub fn set_launcher_state(hwnd: HWND, visible: bool) {
    LAUNCHER_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
    LAUNCHER_VISIBLE.store(visible, Ordering::Relaxed);
}

pub fn set_launcher_bounds(left: i32, top: i32, right: i32, bottom: i32) {
    LAUNCHER_LEFT.store(left, Ordering::Relaxed);
    LAUNCHER_TOP.store(top, Ordering::Relaxed);
    LAUNCHER_RIGHT.store(right, Ordering::Relaxed);
    LAUNCHER_BOTTOM.store(bottom, Ordering::Relaxed);
}

#[inline]
fn reset_alt_tap() {
    ALT_TAP_COUNT.store(0, Ordering::Relaxed);
    ALT_DIRTY.store(false, Ordering::Relaxed);
}

pub fn reinstall(controller_hwnd: HWND, cfg: &AppConfig) -> bool {
    uninstall();
    SWALLOWED_DOWN.store(false, Ordering::Relaxed);
    FN_HELD.store(false, Ordering::Relaxed);
    ALT_HELD.store(false, Ordering::Relaxed);
    reset_alt_tap();
    install(controller_hwnd, cfg)
}

pub fn update_config(cfg: &AppConfig) {
    TRIGGER_MODE_CODE.store(encode_mode(&cfg.trigger_mode), Ordering::Relaxed);
    FN_VK_CODE.store(cfg.fn_vk_code, Ordering::Relaxed);
    FN_SCAN_CODE.store(cfg.fn_scan_code, Ordering::Relaxed);
    LAUNCHER_ENABLED.store(cfg.enable_launcher, Ordering::Relaxed);
    refresh_keyboard_hook();
}

pub fn install(controller_hwnd: HWND, cfg: &AppConfig) -> bool {
    CONTROLLER_HWND.store(controller_hwnd.0 as isize, Ordering::Relaxed);
    update_config(cfg);
    unsafe {
        let hmod = GetModuleHandleW(None).unwrap_or_default();
        MOUSE_HOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), hmod, 0).unwrap_or_default();
        !MOUSE_HOOK.0.is_null()
    }
}

pub fn uninstall() {
    unsafe {
        if !MOUSE_HOOK.0.is_null() {
            let _ = UnhookWindowsHookEx(MOUSE_HOOK);
            MOUSE_HOOK = HHOOK(std::ptr::null_mut());
        }
        if !KEYBOARD_HOOK.0.is_null() {
            let _ = UnhookWindowsHookEx(KEYBOARD_HOOK);
            KEYBOARD_HOOK = HHOOK(std::ptr::null_mut());
        }
    }
}

fn refresh_keyboard_hook() {
    let need_kb = TRIGGER_MODE_CODE.load(Ordering::Relaxed) == 1 || LAUNCHER_ENABLED.load(Ordering::Relaxed);
    unsafe {
        if need_kb && KEYBOARD_HOOK.0.is_null() {
            let hmod = GetModuleHandleW(None).unwrap_or_default();
            KEYBOARD_HOOK = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), hmod, 0).unwrap_or_default();
        } else if !need_kb && !KEYBOARD_HOOK.0.is_null() {
            let _ = UnhookWindowsHookEx(KEYBOARD_HOOK);
            KEYBOARD_HOOK = HHOOK(std::ptr::null_mut());
            FN_HELD.store(false, Ordering::Relaxed);
            ALT_HELD.store(false, Ordering::Relaxed);
            reset_alt_tap();
        }
    }
}

#[inline]
fn pack_xy(x: i32, y: i32) -> WPARAM {
    let packed = ((y as u16 as usize) << 16) | (x as u16 as usize);
    WPARAM(packed)
}

#[inline]
pub fn unpack_xy(wparam: WPARAM) -> (i32, i32) {
    let v = wparam.0 as u32;
    let x = (v & 0xFFFF) as i16 as i32;
    let y = ((v >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

unsafe extern "system" fn keyboard_hook_proc(ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if ncode >= 0 {
        let msg = wparam.0 as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if is_down || is_up {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let vk = kb.vkCode as u16;

            // 1) Optional Fn key tracking when TriggerMode == FnLeftClick
            let fn_vk = FN_VK_CODE.load(Ordering::Relaxed);
            let fn_sc = FN_SCAN_CODE.load(Ordering::Relaxed);
            if (fn_vk != 0 && kb.vkCode == fn_vk) || (fn_sc != 0 && kb.scanCode == fn_sc) {
                FN_HELD.store(is_down, Ordering::Relaxed);
            }

            // 2) Ctrl held + Alt tapped twice -> Quick App Launcher
            if LAUNCHER_ENABLED.load(Ordering::Relaxed) {
                let is_ctrl = vk == VK_CONTROL.0 || vk == VK_LCONTROL.0 || vk == VK_RCONTROL.0;
                let is_alt = vk == VK_MENU.0 || vk == VK_LMENU.0 || vk == VK_RMENU.0;

                if is_ctrl {
                    if is_up {
                        reset_alt_tap();
                    }
                } else if is_alt {
                    if is_up {
                        ALT_HELD.store(false, Ordering::Relaxed);
                    } else {
                        // Ignore auto-repeat WM_SYSKEYDOWN while Alt stays held down
                        let was_held = ALT_HELD.swap(true, Ordering::Relaxed);
                        if !was_held {
                            let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                            if ctrl_down && !ALT_DIRTY.load(Ordering::Relaxed) {
                                let now = GetTickCount64();
                                let prev = LAST_ALT_DOWN_TICK.load(Ordering::Relaxed);
                                let count = ALT_TAP_COUNT.load(Ordering::Relaxed);
                                if count == 1 && now.saturating_sub(prev) <= 450 && now.saturating_sub(prev) >= 35 {
                                    reset_alt_tap();
                                    let ctrl = HWND(CONTROLLER_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
                                    let _ = PostMessageW(ctrl, WM_APP_TOGGLE_LAUNCHER, WPARAM(0), LPARAM(0));
                                } else {
                                    ALT_TAP_COUNT.store(1, Ordering::Relaxed);
                                    LAST_ALT_DOWN_TICK.store(now, Ordering::Relaxed);
                                    ALT_DIRTY.store(false, Ordering::Relaxed);
                                }
                            } else {
                                reset_alt_tap();
                            }
                        }
                    }
                } else if is_down {
                    // Any intervening key (e.g., Ctrl+Alt+Del, Ctrl+Alt+Tab, Ctrl+Alt+T) cancels Alt double-tap
                    if ALT_TAP_COUNT.load(Ordering::Relaxed) > 0 || ALT_HELD.load(Ordering::Relaxed) {
                        ALT_DIRTY.store(true, Ordering::Relaxed);
                        ALT_TAP_COUNT.store(0, Ordering::Relaxed);
                    }
                }
            }
        }
    }
    CallNextHookEx(KEYBOARD_HOOK, ncode, wparam, lparam)
}

unsafe extern "system" fn mouse_hook_proc(ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if ncode >= 0 {
        let msg = wparam.0 as u32;

        // Zero-CPU fast path on mouse move
        if msg == WM_MOUSEMOVE {
            return CallNextHookEx(MOUSE_HOOK, ncode, wparam, lparam);
        }

        // Any mouse click cancels an in-progress Ctrl + Alt double-tap sequence
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
            reset_alt_tap();
        }

        // Dismiss Quick App Launcher when clicking outside its rectangle
        if LAUNCHER_VISIBLE.load(Ordering::Relaxed) && (msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN) {
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let inside = ms.pt.x >= LAUNCHER_LEFT.load(Ordering::Relaxed)
                && ms.pt.x <= LAUNCHER_RIGHT.load(Ordering::Relaxed)
                && ms.pt.y >= LAUNCHER_TOP.load(Ordering::Relaxed)
                && ms.pt.y <= LAUNCHER_BOTTOM.load(Ordering::Relaxed);
            if !inside {
                let root = GetAncestor(WindowFromPoint(ms.pt), GA_ROOT);
                let l_hwnd = HWND(LAUNCHER_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
                if !l_hwnd.0.is_null() && root != l_hwnd {
                    let ctrl = HWND(CONTROLLER_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
                    let _ = PostMessageW(ctrl, WM_APP_LAUNCHER_OUTSIDE, WPARAM(0), LPARAM(0));
                }
            }
            return CallNextHookEx(MOUSE_HOOK, ncode, wparam, lparam);
        }

        let mode = TRIGGER_MODE_CODE.load(Ordering::Relaxed);
        let menu_visible = MENU_VISIBLE.load(Ordering::Relaxed);

        // Self-heal SWALLOWED_DOWN if a mouse-up was lost (e.g., UAC/sleep/window switch)
        if SWALLOWED_DOWN.load(Ordering::Relaxed) {
            let now = GetTickCount64();
            let started = SWALLOWED_DOWN_TICK.load(Ordering::Relaxed);
            if now.saturating_sub(started) > 4000 {
                SWALLOWED_DOWN.store(false, Ordering::Relaxed);
            }
        }

        if !menu_visible {
            if SWALLOWED_DOWN.load(Ordering::Relaxed) && is_trigger_up(mode, msg) {
                SWALLOWED_DOWN.store(false, Ordering::Relaxed);
                return LRESULT(1);
            }

            if !is_trigger_down(mode, msg) || !is_modifier_active(mode) {
                return CallNextHookEx(MOUSE_HOOK, ncode, wparam, lparam);
            }

            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            if mode == 6 {
                let xbtn = (ms.mouseData >> 16) & 0xFFFF;
                if xbtn != 1 {
                    return CallNextHookEx(MOUSE_HOOK, ncode, wparam, lparam);
                }
            }

            let hwnd = WindowFromPoint(ms.pt);
            if is_explorer_file_view(hwnd) {
                SWALLOWED_DOWN.store(true, Ordering::Relaxed);
                SWALLOWED_DOWN_TICK.store(GetTickCount64(), Ordering::Relaxed);
                let ctrl = HWND(CONTROLLER_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
                let _ = PostMessageW(ctrl, WM_APP_TRIGGER_PRESSED, pack_xy(ms.pt.x, ms.pt.y), LPARAM(hwnd.0 as isize));
                return LRESULT(1);
            }
        } else if SWALLOWED_DOWN.load(Ordering::Relaxed) && is_trigger_up(mode, msg) {
            SWALLOWED_DOWN.store(false, Ordering::Relaxed);
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let ctrl = HWND(CONTROLLER_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
            let _ = PostMessageW(ctrl, WM_APP_TRIGGER_RELEASED, pack_xy(ms.pt.x, ms.pt.y), LPARAM(0));
            return LRESULT(1);
        } else if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN {
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let dx = (ms.pt.x - MENU_CX.load(Ordering::Relaxed)) as i64;
            let dy = (ms.pt.y - MENU_CY.load(Ordering::Relaxed)) as i64;
            let r = MENU_HIT_RADIUS.load(Ordering::Relaxed) as i64;
            if dx * dx + dy * dy > r * r {
                let root = GetAncestor(WindowFromPoint(ms.pt), GA_ROOT);
                let menu_hwnd = HWND(MENU_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
                if !menu_hwnd.0.is_null() && root != menu_hwnd {
                    let ctrl = HWND(CONTROLLER_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
                    let _ = PostMessageW(ctrl, WM_APP_CLICKED_OUTSIDE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    CallNextHookEx(MOUSE_HOOK, ncode, wparam, lparam)
}

#[inline]
fn is_trigger_down(mode: u32, msg: u32) -> bool {
    match mode {
        2 => msg == WM_RBUTTONDOWN,
        5 => msg == WM_MBUTTONDOWN,
        6 => msg == WM_XBUTTONDOWN,
        _ => msg == WM_LBUTTONDOWN,
    }
}

#[inline]
fn is_trigger_up(mode: u32, msg: u32) -> bool {
    match mode {
        2 => msg == WM_RBUTTONUP,
        5 => msg == WM_MBUTTONUP,
        6 => msg == WM_XBUTTONUP,
        _ => msg == WM_LBUTTONUP,
    }
}

#[inline]
unsafe fn is_modifier_active(mode: u32) -> bool {
    match mode {
        1 => FN_HELD.load(Ordering::Relaxed),
        0 | 2 => (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0,
        3 => {
            ((GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0)
                && ((GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0)
        }
        4 => (GetAsyncKeyState(VK_OEM_3.0 as i32) as u16 & 0x8000) != 0,
        5 | 6 => true,
        _ => false,
    }
}
