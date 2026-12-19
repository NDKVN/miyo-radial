use crate::actions::to_wide_null;
use crate::config::{AppConfig, LauncherApp};
use crate::hooks;
use crate::radial::{force_foreground, get_theme_palette, parse_hex_color};
use crate::sound;
use crate::toast::{apply_layered_gdip_bitmap, argb, get_dpi_scale_at, PIXEL_FORMAT_32BPP_PARGB};
use std::cell::RefCell;
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Graphics::GdiPlus::{
    FillModeWinding, GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromHICON, GdipCreateBitmapFromScan0,
    GdipCreateFont, GdipCreateFontFamilyFromName, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily, GdipDeleteGraphics,
    GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDisposeImage, GdipDrawImageRectI, GdipDrawLine,
    GdipDrawPath, GdipDrawString, GdipFillEllipse, GdipFillPath, GdipGetImageGraphicsContext, GdipGraphicsClear,
    GdipSetInterpolationMode, GdipSetSmoothingMode, GdipSetStringFormatAlign, GdipSetStringFormatFlags,
    GdipSetStringFormatLineAlign, GdipSetStringFormatTrimming, GdipSetTextRenderingHint, GpBitmap, GpBrush,
    GpFont, GpFontFamily, GpGraphics, GpPath, GpPen, GpSolidFill, GpStringFormat,
    InterpolationModeHighQualityBicubic, RectF, SmoothingModeAntiAlias, StringAlignmentCenter,
    StringAlignmentFar, StringAlignmentNear, StringFormatFlagsNoWrap, StringTrimmingEllipsisCharacter,
    TextRenderingHintAntiAliasGridFit, UnitPixel,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_ESCAPE, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::{ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, GetCursorPos, KillTimer, PostMessageW, RegisterClassW,
    SetTimer, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW, HICON, HWND_TOPMOST, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_APP_LAUNCH_APP: u32 = WM_APP + 115;
const ANIM_TIMER_ID: usize = 2;

const COLS_MAX: usize = 4;
const CARD_W: f64 = 116.0;
const CARD_H: f64 = 100.0;
const GAP: f64 = 12.0;
const PAD_X: f64 = 22.0;
const PAD_TOP: f64 = 64.0;
const PAD_BOTTOM: f64 = 22.0;
const SHADOW_MARGIN: f64 = 12.0;

#[derive(Clone)]
struct LauncherSnapshot {
    hwnd_raw: isize,
    theme_name: String,
    apps: Vec<LauncherApp>,
    icon_ptrs: Vec<isize>,
    hovered_idx: i32,
    scale: f64,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    open_progress: f32,
}

struct PendingHide {
    hwnd_raw: isize,
    kill_timer: bool,
    hide_window: bool,
}

struct PendingLaunch {
    ctrl_raw: isize,
    enable_sounds: bool,
    hide: PendingHide,
}

struct LauncherState {
    hwnd: HWND,
    controller_hwnd: HWND,
    config: AppConfig,
    apps: Vec<LauncherApp>,
    icon_cache: Vec<*mut GpBitmap>,
    icons_loaded: bool,
    hovered_idx: i32,
    visible: bool,
    shown_at: Instant,
    scale: f64,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    open_progress: f32,
    timer_running: bool,
    pending_app: Option<LauncherApp>,
}

impl LauncherState {
    fn cols(&self) -> usize {
        self.apps.len().clamp(1, COLS_MAX)
    }

    fn rows(&self) -> usize {
        let cols = self.cols();
        ((self.apps.len() + cols - 1) / cols).max(1)
    }

    fn snapshot(&self) -> LauncherSnapshot {
        LauncherSnapshot {
            hwnd_raw: self.hwnd.0 as isize,
            theme_name: self.config.theme.clone(),
            apps: self.apps.clone(),
            icon_ptrs: self.icon_cache.iter().map(|&p| p as isize).collect(),
            hovered_idx: self.hovered_idx,
            scale: self.scale,
            left: self.left,
            top: self.top,
            width: self.width,
            height: self.height,
            open_progress: self.open_progress,
        }
    }

    fn prepare_hide(&mut self) -> PendingHide {
        let kill_timer = self.timer_running;
        self.timer_running = false;
        let hide_window = self.visible;
        self.visible = false;
        self.hovered_idx = -1;
        PendingHide {
            hwnd_raw: self.hwnd.0 as isize,
            kill_timer,
            hide_window,
        }
    }

    fn prepare_launch(&mut self, idx: usize) -> Option<PendingLaunch> {
        if idx >= self.apps.len() {
            return None;
        }
        self.pending_app = Some(self.apps[idx].clone());
        let enable_sounds = self.config.enable_sounds;
        let ctrl_raw = self.controller_hwnd.0 as isize;
        let hide = self.prepare_hide();
        Some(PendingLaunch {
            ctrl_raw,
            enable_sounds,
            hide,
        })
    }

    fn clear_icons(&mut self) {
        unsafe {
            for ptr in self.icon_cache.drain(..) {
                if !ptr.is_null() {
                    let _ = GdipDisposeImage(ptr as *mut _);
                }
            }
        }
        self.icons_loaded = false;
    }

    fn ensure_icons_loaded(&mut self) {
        if self.icons_loaded {
            return;
        }
        self.clear_icons();
        for app in &self.apps {
            let icon_src = if !app.icon_path.trim().is_empty() {
                app.icon_path.trim()
            } else {
                app.path.trim()
            };
            let bmp = unsafe { extract_app_icon_bitmap(icon_src) };
            self.icon_cache.push(bmp);
        }
        self.icons_loaded = true;
    }
}

thread_local! {
    static LAUNCHER_STATE: RefCell<Option<LauncherState>> = const { RefCell::new(None) };
}

pub fn init_launcher_window(controller_hwnd: HWND, cfg: &AppConfig) -> HWND {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls_name = to_wide_null("MiyoLauncherLayered");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(launcher_wndproc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let hwnd = CreateWindowExW(
            ex,
            PCWSTR(cls_name.as_ptr()),
            PCWSTR(to_wide_null("Miyo Launcher").as_ptr()),
            WS_POPUP,
            0,
            0,
            560,
            420,
            None,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();

        let st = LauncherState {
            hwnd,
            controller_hwnd,
            config: cfg.clone(),
            apps: cfg.launcher_apps.clone(),
            icon_cache: Vec::new(),
            icons_loaded: false,
            hovered_idx: -1,
            visible: false,
            shown_at: Instant::now(),
            scale: 1.0,
            left: 0,
            top: 0,
            width: 560,
            height: 420,
            open_progress: 1.0,
            timer_running: false,
            pending_app: None,
        };

        LAUNCHER_STATE.with(|cell| {
            *cell.borrow_mut() = Some(st);
        });
        hooks::set_launcher_state(hwnd, false);
        hwnd
    }
}

pub fn update_config(cfg: &AppConfig) {
    let snap = LAUNCHER_STATE.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        let st = guard.as_mut()?;
        let apps_changed = st.apps.len() != cfg.launcher_apps.len()
            || st
                .apps
                .iter()
                .zip(cfg.launcher_apps.iter())
                .any(|(a, b)| a.path != b.path || a.icon_path != b.icon_path || a.name != b.name);
        st.config = cfg.clone();
        if apps_changed {
            st.apps = cfg.launcher_apps.clone();
            st.clear_icons();
        }
        if st.visible {
            st.ensure_icons_loaded();
            Some(st.snapshot())
        } else {
            None
        }
    });
    if let Some(s) = snap {
        render_snapshot(&s);
    }
}

pub fn toggle() {
    let is_vis = LAUNCHER_STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.visible))
            .unwrap_or(false)
    });
    if is_vis {
        hide();
    } else {
        show();
    }
}

pub fn show() {
    let mut cur = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut cur);
    }
    let scale = get_dpi_scale_at(cur.x, cur.y);

    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let hmon = MonitorFromPoint(cur, MONITOR_DEFAULTTONEAREST);
        if !hmon.0.is_null() {
            let _ = GetMonitorInfoW(hmon, &mut mi);
        }
    }

    let prep = LAUNCHER_STATE.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        let st = guard.as_mut()?;
        if st.apps.is_empty() {
            return None;
        }
        st.ensure_icons_loaded();

        let cols = st.cols();
        let rows = st.rows();
        let panel_w = PAD_X * 2.0 + cols as f64 * CARD_W + (cols.saturating_sub(1)) as f64 * GAP;
        let panel_h = PAD_TOP + rows as f64 * CARD_H + (rows.saturating_sub(1)) as f64 * GAP + PAD_BOTTOM;
        let total_w = ((panel_w + SHADOW_MARGIN * 2.0) * scale).round() as i32;
        let total_h = ((panel_h + SHADOW_MARGIN * 2.0) * scale).round() as i32;

        let work_w = mi.rcWork.right - mi.rcWork.left;
        let work_h = mi.rcWork.bottom - mi.rcWork.top;
        let left = if work_w > 0 {
            mi.rcWork.left + (work_w - total_w) / 2
        } else {
            cur.x - total_w / 2
        };
        let top = if work_h > 0 {
            mi.rcWork.top + (work_h - total_h) / 2
        } else {
            cur.y - total_h / 2
        };

        st.scale = scale;
        st.left = left;
        st.top = top;
        st.width = total_w;
        st.height = total_h;
        st.hovered_idx = 0; // Highlight first card for instant Enter launch
        st.shown_at = Instant::now();
        st.open_progress = 0.35;
        st.visible = true;
        let need_timer = !st.timer_running;
        st.timer_running = true;

        Some((
            st.hwnd.0 as isize,
            left,
            top,
            total_w,
            total_h,
            st.config.enable_sounds,
            need_timer,
            st.snapshot(),
        ))
    });

    let Some((hwnd_raw, left, top, w, h, enable_sounds, need_timer, snap)) = prep else {
        return;
    };
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);

    hooks::set_launcher_state(hwnd, true);
    let m = (SHADOW_MARGIN * scale).round() as i32;
    hooks::set_launcher_bounds(left + m, top + m, left + w - m, top + h - m);

    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, left, top, w, h, SWP_NOACTIVATE);
        render_snapshot(&snap);
        let _ = ShowWindow(hwnd, SW_SHOW);
        force_foreground(hwnd);
    }

    sound::play_open(enable_sounds);

    if need_timer {
        let still_vis = LAUNCHER_STATE.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|s| s.visible))
                .unwrap_or(false)
        });
        unsafe {
            if still_vis {
                SetTimer(hwnd, ANIM_TIMER_ID, 16, None);
            } else {
                let _ = KillTimer(hwnd, ANIM_TIMER_ID);
                LAUNCHER_STATE.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(st) = g.as_mut() {
                            st.timer_running = false;
                        }
                    }
                });
            }
        }
    }
}

pub fn hide() {
    let pending = LAUNCHER_STATE.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        let st = guard.as_mut()?;
        Some(st.prepare_hide())
    });
    if let Some(p) = pending {
        apply_hide(&p);
    }
}

pub fn take_pending_app() -> Option<LauncherApp> {
    LAUNCHER_STATE.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        let st = guard.as_mut()?;
        st.pending_app.take()
    })
}

pub fn render_self_test(cfg: &AppConfig) {
    let snap = LAUNCHER_STATE.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        let st = guard.as_mut()?;
        st.config = cfg.clone();
        st.apps = cfg.launcher_apps.clone();
        st.ensure_icons_loaded();
        let cols = st.cols();
        let rows = st.rows();
        let panel_w = PAD_X * 2.0 + cols as f64 * CARD_W + (cols.saturating_sub(1)) as f64 * GAP;
        let panel_h = PAD_TOP + rows as f64 * CARD_H + (rows.saturating_sub(1)) as f64 * GAP + PAD_BOTTOM;
        st.scale = 1.0;
        st.width = (panel_w + SHADOW_MARGIN * 2.0).round() as i32;
        st.height = (panel_h + SHADOW_MARGIN * 2.0).round() as i32;
        st.open_progress = 1.0;
        st.hovered_idx = 0;
        Some(st.snapshot())
    });
    if let Some(s) = snap {
        render_snapshot(&s);
    }
}

pub fn cleanup() {
    LAUNCHER_STATE.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            if let Some(st) = g.as_mut() {
                st.clear_icons();
            }
        }
    });
}

fn apply_hide(p: &PendingHide) {
    let hwnd = HWND(p.hwnd_raw as *mut std::ffi::c_void);
    hooks::set_launcher_state(hwnd, false);
    unsafe {
        if p.kill_timer {
            let _ = KillTimer(hwnd, ANIM_TIMER_ID);
        }
        if p.hide_window {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn apply_launch(l: &PendingLaunch) {
    apply_hide(&l.hide);
    sound::play_select(l.enable_sounds);
    let ctrl = HWND(l.ctrl_raw as *mut std::ffi::c_void);
    unsafe {
        let _ = PostMessageW(ctrl, WM_APP_LAUNCH_APP, WPARAM(0), LPARAM(0));
    }
}

unsafe fn extract_app_icon_bitmap(path_str: &str) -> *mut GpBitmap {
    if path_str.is_empty() {
        return std::ptr::null_mut();
    }
    let wide = to_wide_null(path_str);
    let mut hicon = HICON::default();

    // 1) Try ExtractIconExW for crisp executable icon
    let mut large_arr = [HICON::default(); 1];
    let count = ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(large_arr.as_mut_ptr()), None, 1);
    if count > 0 && !large_arr[0].0.is_null() {
        hicon = large_arr[0];
    }

    // 2) Fallback to SHGetFileInfoW (handles UWP aliases like wt.exe, .lnk, etc.)
    if hicon.0.is_null() {
        let mut shfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res != 0 && !shfi.hIcon.0.is_null() {
            hicon = shfi.hIcon;
        }
    }

    if hicon.0.is_null() {
        return std::ptr::null_mut();
    }

    let mut raw_bmp: *mut GpBitmap = std::ptr::null_mut();
    let mut cloned: *mut GpBitmap = std::ptr::null_mut();
    if GdipCreateBitmapFromHICON(hicon, &mut raw_bmp) == windows::Win32::Graphics::GdiPlus::Ok && !raw_bmp.is_null() {
        // Clone into an owned 48x48 PARGB bitmap so we can immediately DestroyIcon safely
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(48, 48, 0, PIXEL_FORMAT_32BPP_PARGB, None, &mut cloned)
            == windows::Win32::Graphics::GdiPlus::Ok
            && !cloned.is_null()
        {
            if GdipGetImageGraphicsContext(cloned as *mut _, &mut g) == windows::Win32::Graphics::GdiPlus::Ok
                && !g.is_null()
            {
                let _ = GdipGraphicsClear(g, 0);
                let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                let _ = GdipDrawImageRectI(g, raw_bmp as *mut _, 0, 0, 48, 48);
                let _ = GdipDeleteGraphics(g);
            }
        }
        let _ = GdipDisposeImage(raw_bmp as *mut _);
    }
    let _ = DestroyIcon(hicon);
    cloned
}

fn hit_test_card(st: &LauncherState, local_x: i32, local_y: i32) -> i32 {
    let s = st.scale;
    let cols = st.cols();
    let mx = local_x as f64 - SHADOW_MARGIN * s;
    let my = local_y as f64 - SHADOW_MARGIN * s;
    for i in 0..st.apps.len() {
        let col = i % cols;
        let row = i / cols;
        let x0 = (PAD_X + col as f64 * (CARD_W + GAP)) * s;
        let y0 = (PAD_TOP + row as f64 * (CARD_H + GAP)) * s;
        let x1 = x0 + CARD_W * s;
        let y1 = y0 + CARD_H * s;
        if mx >= x0 && mx <= x1 && my >= y0 && my <= y1 {
            return i as i32;
        }
    }
    -1
}

unsafe fn add_round_rect(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let d = r * 2.0;
    let _ = GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    let _ = GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    let _ = GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    let _ = GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    let _ = GdipClosePathFigure(path);
}

fn render_snapshot(st: &LauncherSnapshot) {
    let hwnd = HWND(st.hwnd_raw as *mut std::ffi::c_void);
    if hwnd.0.is_null() || st.width <= 0 || st.height <= 0 {
        return;
    }
    let s = st.scale;
    let theme = get_theme_palette(&st.theme_name);
    let t = st.open_progress as f64;
    let ease = if t >= 1.0 { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
    let master_alpha = (255.0 * (t * 1.35).min(1.0)).clamp(0.0, 255.0) as u8;
    let lift_y = ((1.0 - ease) * 14.0 * s) as f32;

    let cols = st.apps.len().clamp(1, COLS_MAX);
    let rows = ((st.apps.len() + cols - 1) / cols).max(1);
    let panel_x = (SHADOW_MARGIN * s) as f32;
    let panel_y = (SHADOW_MARGIN * s) as f32 + lift_y;
    let panel_w = ((PAD_X * 2.0 + cols as f64 * CARD_W + (cols.saturating_sub(1)) as f64 * GAP) * s) as f32;
    let panel_h = ((PAD_TOP + rows as f64 * CARD_H + (rows.saturating_sub(1)) as f64 * GAP + PAD_BOTTOM) * s) as f32;

    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(st.width, st.height, 0, PIXEL_FORMAT_32BPP_PARGB, None, &mut bmp)
            != windows::Win32::Graphics::GdiPlus::Ok
        {
            return;
        }
        if GdipGetImageGraphicsContext(bmp as *mut _, &mut g) != windows::Win32::Graphics::GdiPlus::Ok {
            let _ = GdipDisposeImage(bmp as *mut _);
            return;
        }

        let _ = GdipGraphicsClear(g, 0);
        let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let _ = GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);

        // Soft outer panel shadow
        for (pad, alpha) in [(6.0f32, 18u8), (3.0f32, 32u8)] {
            let mut sp: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeWinding, &mut sp);
            if !sp.is_null() {
                add_round_rect(
                    sp,
                    panel_x - pad * s as f32,
                    panel_y - pad * s as f32 + 3.0 * s as f32,
                    panel_w + pad * 2.0 * s as f32,
                    panel_h + pad * 2.0 * s as f32,
                    (18.0 + pad) * s as f32,
                );
                let mut sb: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(argb(if theme.is_light { alpha / 2 } else { alpha }, 0, 0, 0), &mut sb);
                if !sb.is_null() {
                    let _ = GdipFillPath(g, sb as *mut GpBrush, sp);
                    let _ = GdipDeleteBrush(sb as *mut GpBrush);
                }
                let _ = GdipDeletePath(sp);
            }
        }

        // Main panel surface
        let mut panel_path: *mut GpPath = std::ptr::null_mut();
        let _ = GdipCreatePath(FillModeWinding, &mut panel_path);
        if !panel_path.is_null() {
            add_round_rect(panel_path, panel_x, panel_y, panel_w, panel_h, 18.0 * s as f32);
            let (_, cbg) = theme.center_bg;
            let mut pfill: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(argb(242, cbg.r, cbg.g, cbg.b), &mut pfill);
            if !pfill.is_null() {
                let _ = GdipFillPath(g, pfill as *mut GpBrush, panel_path);
                let _ = GdipDeleteBrush(pfill as *mut GpBrush);
            }

            let mut pborder: *mut GpPen = std::ptr::null_mut();
            let _ = GdipCreatePen1(
                argb(120, theme.radar_color.r, theme.radar_color.g, theme.radar_color.b),
                1.4 * s as f32,
                UnitPixel,
                &mut pborder,
            );
            if !pborder.is_null() {
                let _ = GdipDrawPath(g, pborder, panel_path);
                let _ = GdipDeletePen(pborder);
            }
            let _ = GdipDeletePath(panel_path);
        }

        let ui_name = to_wide_null("Segoe UI");
        let mdl2_name = to_wide_null("Segoe MDL2 Assets");
        let mut fam_ui: *mut GpFontFamily = std::ptr::null_mut();
        let mut fam_icon: *mut GpFontFamily = std::ptr::null_mut();
        let _ = GdipCreateFontFamilyFromName(PCWSTR(ui_name.as_ptr()), std::ptr::null_mut(), &mut fam_ui);
        let _ = GdipCreateFontFamilyFromName(PCWSTR(mdl2_name.as_ptr()), std::ptr::null_mut(), &mut fam_icon);

        let mut f_title: *mut GpFont = std::ptr::null_mut();
        let mut f_hint: *mut GpFont = std::ptr::null_mut();
        let mut f_label: *mut GpFont = std::ptr::null_mut();
        let mut f_badge: *mut GpFont = std::ptr::null_mut();
        let mut f_glyph: *mut GpFont = std::ptr::null_mut();
        if !fam_ui.is_null() {
            let _ = GdipCreateFont(fam_ui, 15.5 * s as f32, 1, UnitPixel, &mut f_title);
            let _ = GdipCreateFont(fam_ui, 10.5 * s as f32, 0, UnitPixel, &mut f_hint);
            let _ = GdipCreateFont(fam_ui, 11.5 * s as f32, 1, UnitPixel, &mut f_label);
            let _ = GdipCreateFont(fam_ui, 9.5 * s as f32, 1, UnitPixel, &mut f_badge);
        }
        if !fam_icon.is_null() {
            let _ = GdipCreateFont(fam_icon, 26.0 * s as f32, 0, UnitPixel, &mut f_glyph);
        }

        let mut sf_left: *mut GpStringFormat = std::ptr::null_mut();
        let mut sf_right: *mut GpStringFormat = std::ptr::null_mut();
        let mut sf_center: *mut GpStringFormat = std::ptr::null_mut();
        let _ = GdipCreateStringFormat(0, 0, &mut sf_left);
        let _ = GdipSetStringFormatAlign(sf_left, StringAlignmentNear);
        let _ = GdipSetStringFormatLineAlign(sf_left, StringAlignmentCenter);

        let _ = GdipCreateStringFormat(0, 0, &mut sf_right);
        let _ = GdipSetStringFormatAlign(sf_right, StringAlignmentFar);
        let _ = GdipSetStringFormatLineAlign(sf_right, StringAlignmentCenter);

        let _ = GdipCreateStringFormat(0, 0, &mut sf_center);
        let _ = GdipSetStringFormatAlign(sf_center, StringAlignmentCenter);
        let _ = GdipSetStringFormatLineAlign(sf_center, StringAlignmentCenter);
        let _ = GdipSetStringFormatTrimming(sf_center, StringTrimmingEllipsisCharacter);
        let _ = GdipSetStringFormatFlags(sf_center, StringFormatFlagsNoWrap.0);

        // Header dot + title + shortcut hint
        let mut dot_b: *mut GpSolidFill = std::ptr::null_mut();
        let _ = GdipCreateSolidFill(
            argb(255, theme.radar_color.r, theme.radar_color.g, theme.radar_color.b),
            &mut dot_b,
        );
        if !dot_b.is_null() {
            let _ = GdipFillEllipse(
                g,
                dot_b as *mut GpBrush,
                panel_x + (PAD_X * s) as f32,
                panel_y + (22.0 * s) as f32,
                (9.0 * s) as f32,
                (9.0 * s) as f32,
            );
            let _ = GdipDeleteBrush(dot_b as *mut GpBrush);
        }

        if !f_title.is_null() {
            let tw: Vec<u16> = "Miyo Launcher".encode_utf16().collect();
            let mut tb: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(argb(255, theme.title_text.r, theme.title_text.g, theme.title_text.b), &mut tb);
            if !tb.is_null() {
                let rect = RectF {
                    X: panel_x + ((PAD_X + 16.0) * s) as f32,
                    Y: panel_y + (12.0 * s) as f32,
                    Width: (200.0 * s) as f32,
                    Height: (28.0 * s) as f32,
                };
                let _ = GdipDrawString(g, PCWSTR(tw.as_ptr()), tw.len() as i32, f_title, &rect, sf_left, tb as *mut GpBrush);
                let _ = GdipDeleteBrush(tb as *mut GpBrush);
            }
        }

        if !f_hint.is_null() {
            let hw: Vec<u16> = "Ctrl + Alt×2  •  Phím 1–9  •  Esc đóng".encode_utf16().collect();
            let mut hb: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(argb(200, theme.sub_text.r, theme.sub_text.g, theme.sub_text.b), &mut hb);
            if !hb.is_null() {
                let rect = RectF {
                    X: panel_x + (200.0 * s) as f32,
                    Y: panel_y + (13.0 * s) as f32,
                    Width: panel_w - ((200.0 + PAD_X) * s) as f32,
                    Height: (26.0 * s) as f32,
                };
                let _ = GdipDrawString(g, PCWSTR(hw.as_ptr()), hw.len() as i32, f_hint, &rect, sf_right, hb as *mut GpBrush);
                let _ = GdipDeleteBrush(hb as *mut GpBrush);
            }
        }

        // Header divider
        let mut div_pen: *mut GpPen = std::ptr::null_mut();
        let _ = GdipCreatePen1(
            argb(
                if theme.is_light { 45 } else { 38 },
                theme.default_stroke.1.r,
                theme.default_stroke.1.g,
                theme.default_stroke.1.b,
            ),
            1.0 * s as f32,
            UnitPixel,
            &mut div_pen,
        );
        if !div_pen.is_null() {
            let _ = GdipDrawLine(
                g,
                div_pen,
                panel_x + (PAD_X * s) as f32,
                panel_y + (49.0 * s) as f32,
                panel_x + panel_w - (PAD_X * s) as f32,
                panel_y + (49.0 * s) as f32,
            );
            let _ = GdipDeletePen(div_pen);
        }

        // App grid cards
        for (i, app) in st.apps.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let is_hov = i as i32 == st.hovered_idx;
            let card_x = panel_x + ((PAD_X + col as f64 * (CARD_W + GAP)) * s) as f32;
            let card_y = panel_y + ((PAD_TOP + row as f64 * (CARD_H + GAP)) * s) as f32
                - if is_hov { (2.5 * s) as f32 } else { 0.0 };
            let cw = (CARD_W * s) as f32;
            let ch = (CARD_H * s) as f32;

            let accent = if st.theme_name.eq_ignore_ascii_case("CyberNeon") {
                parse_hex_color(&app.accent_color, theme.accents[i % 4])
            } else {
                theme.accents[i % 4]
            };

            let mut cpath: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeWinding, &mut cpath);
            if !cpath.is_null() {
                add_round_rect(cpath, card_x, card_y, cw, ch, 13.0 * s as f32);

                if is_hov {
                    let mut glow: *mut GpPen = std::ptr::null_mut();
                    let _ = GdipCreatePen1(argb(72, accent.r, accent.g, accent.b), 4.5 * s as f32, UnitPixel, &mut glow);
                    if !glow.is_null() {
                        let _ = GdipDrawPath(g, glow, cpath);
                        let _ = GdipDeletePen(glow);
                    }
                }

                let fill_argb = if is_hov {
                    if theme.is_light {
                        argb(245, accent.r / 8 + 220, accent.g / 8 + 224, accent.b / 8 + 230)
                    } else {
                        let (_, sbg) = theme.slice_bg;
                        argb(
                            245,
                            (sbg.r as u16 + (accent.r as u16) / 5).min(255) as u8,
                            (sbg.g as u16 + (accent.g as u16) / 5).min(255) as u8,
                            (sbg.b as u16 + (accent.b as u16) / 5).min(255) as u8,
                        )
                    }
                } else if theme.is_light {
                    argb(220, 0xEE, 0xF2, 0xF7)
                } else {
                    let (_, sbg) = theme.slice_bg;
                    argb(215, sbg.r, sbg.g, sbg.b)
                };

                let mut cf: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(fill_argb, &mut cf);
                if !cf.is_null() {
                    let _ = GdipFillPath(g, cf as *mut GpBrush, cpath);
                    let _ = GdipDeleteBrush(cf as *mut GpBrush);
                }

                let border_argb = if is_hov {
                    argb(245, accent.r, accent.g, accent.b)
                } else {
                    argb(
                        if theme.is_light { 50 } else { 42 },
                        theme.default_stroke.1.r,
                        theme.default_stroke.1.g,
                        theme.default_stroke.1.b,
                    )
                };
                let mut cb: *mut GpPen = std::ptr::null_mut();
                let _ = GdipCreatePen1(border_argb, (if is_hov { 1.8 } else { 1.0 }) * s as f32, UnitPixel, &mut cb);
                if !cb.is_null() {
                    let _ = GdipDrawPath(g, cb, cpath);
                    let _ = GdipDeletePen(cb);
                }
                let _ = GdipDeletePath(cpath);
            }

            // Shortcut badge (1..9, 0 for #10)
            if i < 10 && !f_badge.is_null() {
                let badge = if i == 9 { "0".to_string() } else { format!("{}", i + 1) };
                let bw: Vec<u16> = badge.encode_utf16().collect();
                let b_color = if is_hov {
                    argb(255, accent.r, accent.g, accent.b)
                } else {
                    argb(140, theme.sub_text.r, theme.sub_text.g, theme.sub_text.b)
                };
                let mut bb: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(b_color, &mut bb);
                if !bb.is_null() {
                    let br = RectF {
                        X: card_x + cw - (22.0 * s) as f32,
                        Y: card_y + (6.0 * s) as f32,
                        Width: (16.0 * s) as f32,
                        Height: (16.0 * s) as f32,
                    };
                    let _ = GdipDrawString(g, PCWSTR(bw.as_ptr()), bw.len() as i32, f_badge, &br, sf_center, bb as *mut GpBrush);
                    let _ = GdipDeleteBrush(bb as *mut GpBrush);
                }
            }

            // Real extracted icon or fallback MDL2 glyph
            let icon_size = (40.0 * s).round() as i32;
            let icon_x = (card_x + (cw - icon_size as f32) / 2.0).round() as i32;
            let icon_y = (card_y + (18.0 * s) as f32).round() as i32;
            let icon_ptr = st.icon_ptrs.get(i).copied().unwrap_or(0);
            if icon_ptr != 0 {
                let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                let _ = GdipDrawImageRectI(g, icon_ptr as *mut _, icon_x, icon_y, icon_size, icon_size);
            } else if !f_glyph.is_null() {
                let glyph = if app.fallback_glyph.is_empty() {
                    "\u{E71D}"
                } else {
                    &app.fallback_glyph
                };
                let gw: Vec<u16> = glyph.encode_utf16().collect();
                let mut gb: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(argb(255, accent.r, accent.g, accent.b), &mut gb);
                if !gb.is_null() {
                    let gr = RectF {
                        X: icon_x as f32,
                        Y: icon_y as f32,
                        Width: icon_size as f32,
                        Height: icon_size as f32,
                    };
                    let _ = GdipDrawString(g, PCWSTR(gw.as_ptr()), gw.len() as i32, f_glyph, &gr, sf_center, gb as *mut GpBrush);
                    let _ = GdipDeleteBrush(gb as *mut GpBrush);
                }
            }

            // App label
            if !f_label.is_null() {
                let lw: Vec<u16> = app.name.encode_utf16().collect();
                let mut lb: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(argb(255, theme.title_text.r, theme.title_text.g, theme.title_text.b), &mut lb);
                if !lb.is_null() {
                    let lr = RectF {
                        X: card_x + (6.0 * s) as f32,
                        Y: card_y + (66.0 * s) as f32,
                        Width: cw - (12.0 * s) as f32,
                        Height: (22.0 * s) as f32,
                    };
                    let _ = GdipDrawString(g, PCWSTR(lw.as_ptr()), lw.len() as i32, f_label, &lr, sf_center, lb as *mut GpBrush);
                    let _ = GdipDeleteBrush(lb as *mut GpBrush);
                }
            }
        }

        if !sf_left.is_null() {
            let _ = GdipDeleteStringFormat(sf_left);
        }
        if !sf_right.is_null() {
            let _ = GdipDeleteStringFormat(sf_right);
        }
        if !sf_center.is_null() {
            let _ = GdipDeleteStringFormat(sf_center);
        }
        if !f_title.is_null() {
            let _ = GdipDeleteFont(f_title);
        }
        if !f_hint.is_null() {
            let _ = GdipDeleteFont(f_hint);
        }
        if !f_label.is_null() {
            let _ = GdipDeleteFont(f_label);
        }
        if !f_badge.is_null() {
            let _ = GdipDeleteFont(f_badge);
        }
        if !f_glyph.is_null() {
            let _ = GdipDeleteFont(f_glyph);
        }
        if !fam_ui.is_null() {
            let _ = GdipDeleteFontFamily(fam_ui);
        }
        if !fam_icon.is_null() {
            let _ = GdipDeleteFontFamily(fam_icon);
        }

        apply_layered_gdip_bitmap(hwnd, bmp, st.left, st.top, st.width, st.height, master_alpha);
        let _ = GdipDeleteGraphics(g);
        let _ = GdipDisposeImage(bmp as *mut _);
    }
}

unsafe extern "system" fn launcher_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SYSKEYDOWN | WM_SYSKEYUP => {
            if wparam.0 as u16 == VK_MENU.0 {
                return LRESULT(0);
            }
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                hide();
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
                let launch = LAUNCHER_STATE.with(|cell| {
                    let mut g = cell.try_borrow_mut().ok()?;
                    let st = g.as_mut()?;
                    if !st.visible || st.hovered_idx < 0 {
                        return None;
                    }
                    st.prepare_launch(st.hovered_idx as usize)
                });
                if let Some(l) = launch {
                    apply_launch(&l);
                }
                return LRESULT(0);
            }
            if (vk >= b'1' as u16 && vk <= b'9' as u16) || vk == b'0' as u16 {
                let idx = if vk == b'0' as u16 { 9usize } else { (vk - b'1' as u16) as usize };
                let launch = LAUNCHER_STATE.with(|cell| {
                    let mut g = cell.try_borrow_mut().ok()?;
                    let st = g.as_mut()?;
                    if !st.visible {
                        return None;
                    }
                    st.prepare_launch(idx)
                });
                if let Some(l) = launch {
                    apply_launch(&l);
                }
                return LRESULT(0);
            }
            if vk == VK_LEFT.0 || vk == VK_RIGHT.0 || vk == VK_UP.0 || vk == VK_DOWN.0 {
                let upd = LAUNCHER_STATE.with(|cell| {
                    let mut g = cell.try_borrow_mut().ok()?;
                    let st = g.as_mut()?;
                    if !st.visible || st.apps.is_empty() {
                        return None;
                    }
                    let len = st.apps.len() as i32;
                    let cols = st.cols() as i32;
                    let cur = if st.hovered_idx < 0 { 0 } else { st.hovered_idx };
                    let next = match vk {
                        x if x == VK_LEFT.0 => (cur - 1 + len) % len,
                        x if x == VK_RIGHT.0 => (cur + 1) % len,
                        x if x == VK_UP.0 => {
                            if cur - cols >= 0 { cur - cols } else { cur }
                        }
                        _ => {
                            if cur + cols < len { cur + cols } else { cur }
                        }
                    };
                    if next != st.hovered_idx {
                        st.hovered_idx = next;
                        return Some((st.config.enable_sounds, st.snapshot()));
                    }
                    None
                });
                if let Some((snd, snap)) = upd {
                    sound::play_hover(snd);
                    render_snapshot(&snap);
                }
                return LRESULT(0);
            }
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let should_hide = LAUNCHER_STATE.with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|st| st.visible && st.shown_at.elapsed().as_millis() >= 250))
                        .unwrap_or(false)
                });
                if should_hide {
                    hide();
                }
                return LRESULT(0);
            }
        }
        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let upd = LAUNCHER_STATE.with(|cell| {
                let mut g = cell.try_borrow_mut().ok()?;
                let st = g.as_mut()?;
                if !st.visible {
                    return None;
                }
                let hit = hit_test_card(st, lx, ly);
                if hit != st.hovered_idx {
                    st.hovered_idx = hit;
                    return Some((hit >= 0, st.config.enable_sounds, st.snapshot()));
                }
                None
            });
            if let Some((play, snd, snap)) = upd {
                if play {
                    sound::play_hover(snd);
                }
                render_snapshot(&snap);
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let launch = LAUNCHER_STATE.with(|cell| {
                let mut g = cell.try_borrow_mut().ok()?;
                let st = g.as_mut()?;
                if !st.visible {
                    return None;
                }
                let hit = hit_test_card(st, lx, ly);
                if hit >= 0 {
                    st.prepare_launch(hit as usize)
                } else {
                    None
                }
            });
            if let Some(l) = launch {
                apply_launch(&l);
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            hide();
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == ANIM_TIMER_ID => {
            enum TimerOut {
                None,
                Kill,
                Render(LauncherSnapshot),
            }
            let out = LAUNCHER_STATE.with(|cell| {
                let Ok(mut g) = cell.try_borrow_mut() else {
                    return TimerOut::None;
                };
                let Some(st) = g.as_mut() else {
                    return TimerOut::Kill;
                };
                if !st.visible {
                    st.timer_running = false;
                    return TimerOut::Kill;
                }
                if st.open_progress < 1.0 {
                    st.open_progress = (st.open_progress + 0.16).min(1.0);
                    TimerOut::Render(st.snapshot())
                } else {
                    st.timer_running = false;
                    TimerOut::Kill
                }
            });
            match out {
                TimerOut::Render(s) => render_snapshot(&s),
                TimerOut::Kill => {
                    let _ = KillTimer(hwnd, ANIM_TIMER_ID);
                }
                TimerOut::None => {}
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
