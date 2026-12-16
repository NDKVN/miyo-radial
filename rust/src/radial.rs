use crate::actions::{resolve_smart_right_slice, to_wide_null};
use crate::config::{AppConfig, SliceConfig};
use crate::hooks;
use crate::sound;
use crate::toast::{apply_layered_gdip_bitmap, argb, get_dpi_scale_at, PIXEL_FORMAT_32BPP_PARGB};
use std::cell::RefCell;
use std::f64::consts::PI;
use std::path::Path;
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Graphics::GdiPlus::{
    FillModeWinding, GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipCreateStringFormat,
    GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDeleteStringFormat, GdipDisposeImage, GdipDrawArc, GdipDrawEllipse, GdipDrawPath, GdipDrawString,
    GdipFillEllipse, GdipFillPath, GdipGetImageGraphicsContext, GdipGraphicsClear, GdipSetPenEndCap,
    GdipSetPenLineJoin, GdipSetPenStartCap, GdipSetSmoothingMode, GdipSetStringFormatAlign,
    GdipSetStringFormatFlags, GdipSetStringFormatLineAlign, GdipSetStringFormatTrimming,
    GdipSetTextRenderingHint, GpBitmap, GpBrush, GpFont, GpFontFamily, GpGraphics, GpPath, GpPen, GpSolidFill,
    GpStringFormat, LineCapRound, LineJoinRound, RectF, SmoothingModeAntiAlias, StringAlignmentCenter,
    StringFormatFlagsNoWrap, StringTrimmingEllipsisCharacter, TextRenderingHintAntiAliasGridFit, UnitPixel,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, GetForegroundWindow, GetWindowThreadProcessId, KillTimer,
    PostMessageW, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    HWND_TOPMOST, SWP_NOACTIVATE, SW_HIDE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_KEYDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

pub const WM_APP_EXECUTE_ACTION: u32 = WM_APP + 110;
const BASE_SIZE: f64 = 350.0;
const BASE_CENTER: f64 = 175.0;
const BASE_CENTER_R: f64 = 41.0;
const BASE_INNER_R: f64 = 55.0;
const BASE_OUTER_R: f64 = 134.0;
const BASE_HOVER_POP: f64 = 9.0;
const ANIM_TIMER_ID: usize = 1;

#[derive(Clone, Copy)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

impl Rgb {
    const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

struct ThemePalette {
    slice_bg: (u8, Rgb),
    center_bg: (u8, Rgb),
    default_stroke: (u8, Rgb),
    title_text: Rgb,
    sub_text: Rgb,
    radar_color: Rgb,
    accents: [Rgb; 4],
    is_light: bool,
}

#[derive(Clone)]
struct SliceSlot {
    config: SliceConfig,
    direction: &'static str,
    start_deg: f64,
    end_deg: f64,
    mid_deg: f64,
    accent: Rgb,
}

struct RadialState {
    hwnd: HWND,
    controller_hwnd: HWND,
    config: AppConfig,
    target_path: String,
    file_badge: String,
    target_is_pdf: bool,
    slots: Vec<SliceSlot>,
    hovered_idx: i32,
    center_hovered: bool,
    visible: bool,
    shown_at: Instant,
    scale: f64,
    left: i32,
    top: i32,
    open_progress: f32,
    pop_progress: [f32; 4],
    pointer_visible: bool,
    pointer_angle_deg: f32,
    target_angle_deg: f32,
    timer_running: bool,
    last_chosen_slice: Option<SliceConfig>,
    last_chosen_path: String,
}

thread_local! {
    static RADIAL_STATE: RefCell<Option<RadialState>> = const { RefCell::new(None) };
}

pub fn init_radial_window(controller_hwnd: HWND, cfg: &AppConfig) -> HWND {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls_name = to_wide_null("MiyoRadialLayered");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(radial_wndproc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let hwnd = CreateWindowExW(
            ex,
            PCWSTR(cls_name.as_ptr()),
            PCWSTR(to_wide_null("MiyoRadial").as_ptr()),
            WS_POPUP,
            0,
            0,
            350,
            350,
            None,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();

        let mut st = RadialState {
            hwnd,
            controller_hwnd,
            config: cfg.clone(),
            target_path: String::new(),
            file_badge: String::new(),
            target_is_pdf: false,
            slots: Vec::new(),
            hovered_idx: -1,
            center_hovered: false,
            visible: false,
            shown_at: Instant::now(),
            scale: 1.0,
            left: 0,
            top: 0,
            open_progress: 1.0,
            pop_progress: [0.0; 4],
            pointer_visible: false,
            pointer_angle_deg: -90.0,
            target_angle_deg: -90.0,
            timer_running: false,
            last_chosen_slice: None,
            last_chosen_path: String::new(),
        };
        rebuild_slots(&mut st);

        RADIAL_STATE.with(|cell| {
            *cell.borrow_mut() = Some(st);
        });
        hooks::set_menu_state(hwnd, false);
        hwnd
    }
}

pub fn update_config(cfg: &AppConfig) {
    RADIAL_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.config = cfg.clone();
            rebuild_slots(st);
            if st.visible {
                render_and_present(st);
            }
        }
    });
}

pub fn render_self_test_themes(cfg: &AppConfig) {
    let themes = ["CyberNeon", "SakuraGlow", "MatrixHacker", "FrostedLight"];
    RADIAL_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            for t in themes {
                st.config = cfg.clone();
                st.config.theme = t.to_string();
                rebuild_slots(st);
                render_and_present(st);
            }
            st.config = cfg.clone();
            rebuild_slots(st);
        }
    });
}

pub fn show_at(phys_x: i32, phys_y: i32, target_path: &str) {
    RADIAL_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(st) = guard.as_mut() else {
            return;
        };
        st.target_path = target_path.to_string();
        st.target_is_pdf = Path::new(target_path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        st.file_badge = format_file_badge(target_path);
        st.shown_at = Instant::now();
        st.hovered_idx = -1;
        st.center_hovered = false;
        st.pointer_visible = false;
        st.open_progress = 0.25;
        st.pop_progress = [0.0; 4];

        rebuild_slots(st);

        st.scale = get_dpi_scale_at(phys_x, phys_y);
        let px_size = (BASE_SIZE * st.scale).round() as i32;
        let mut left = phys_x - px_size / 2;
        let mut top = phys_y - px_size / 2;

        unsafe {
            let hmon = MonitorFromPoint(POINT { x: phys_x, y: phys_y }, MONITOR_DEFAULTTONEAREST);
            if !hmon.0.is_null() {
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    let min_x = mi.rcWork.left;
                    let min_y = mi.rcWork.top;
                    let max_x = mi.rcWork.right - px_size;
                    let max_y = mi.rcWork.bottom - px_size;
                    left = left.clamp(min_x, max_x.max(min_x));
                    top = top.clamp(min_y, max_y.max(min_y));
                }
            }
            st.left = left;
            st.top = top;
            let _ = SetWindowPos(st.hwnd, HWND_TOPMOST, left, top, px_size, px_size, SWP_NOACTIVATE);
            st.visible = true;
            hooks::set_menu_state(st.hwnd, true);
            hooks::set_menu_bounds(
                left + px_size / 2,
                top + px_size / 2,
                ((BASE_OUTER_R + 24.0) * st.scale).round() as i32,
            );

            render_and_present(st);
            let _ = ShowWindow(st.hwnd, SW_SHOW);
            force_foreground(st.hwnd);
        }

        sound::play_open(st.config.enable_sounds);
        start_anim_if_needed(st);
    });
}

pub fn hide_menu() {
    RADIAL_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            hide_menu_inner(st);
        }
    });
}

pub fn handle_external_release(phys_x: i32, phys_y: i32) {
    RADIAL_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(st) = guard.as_mut() else {
            return;
        };
        if !st.visible || st.shown_at.elapsed().as_millis() < 220 {
            return;
        }
        let lx = phys_x - st.left;
        let ly = phys_y - st.top;
        update_hover_from_point(st, lx, ly);
        if st.hovered_idx >= 0 && (st.hovered_idx as usize) < st.slots.len() {
            execute_hovered_slice(st);
        } else if st.center_hovered {
            hide_menu_inner(st);
        }
    });
}

pub fn take_pending_action() -> Option<(SliceConfig, String)> {
    RADIAL_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let st = guard.as_mut()?;
        let slice = st.last_chosen_slice.take()?;
        let path = std::mem::take(&mut st.last_chosen_path);
        Some((slice, path))
    })
}

fn hide_menu_inner(st: &mut RadialState) {
    if st.timer_running {
        unsafe {
            let _ = KillTimer(st.hwnd, ANIM_TIMER_ID);
        }
        st.timer_running = false;
    }
    if st.visible {
        unsafe {
            let _ = ShowWindow(st.hwnd, SW_HIDE);
        }
        st.visible = false;
    }
    st.hovered_idx = -1;
    st.center_hovered = false;
    st.pointer_visible = false;
    hooks::set_menu_state(st.hwnd, false);
}

fn start_anim_if_needed(st: &mut RadialState) {
    if !st.timer_running {
        unsafe {
            SetTimer(st.hwnd, ANIM_TIMER_ID, 16, None);
        }
        st.timer_running = true;
    }
}

unsafe fn force_foreground(hwnd: HWND) {
    let fg = GetForegroundWindow();
    let cur_tid = GetCurrentThreadId();
    let fg_tid = if !fg.0.is_null() {
        GetWindowThreadProcessId(fg, None)
    } else {
        0
    };
    let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
    let _ = BringWindowToTop(hwnd);
    let _ = SetForegroundWindow(hwnd);
    if attached {
        let _ = AttachThreadInput(cur_tid, fg_tid, false);
    }
}

fn execute_hovered_slice(st: &mut RadialState) {
    let idx = st.hovered_idx;
    if idx < 0 || (idx as usize) >= st.slots.len() {
        return;
    }
    let chosen = st.slots[idx as usize].config.clone();
    let path = st.target_path.clone();
    let sounds = st.config.enable_sounds;
    let ctrl = st.controller_hwnd;
    st.last_chosen_slice = Some(chosen);
    st.last_chosen_path = path;
    hide_menu_inner(st);
    sound::play_select(sounds);
    unsafe {
        let _ = PostMessageW(ctrl, WM_APP_EXECUTE_ACTION, WPARAM(0), LPARAM(0));
    }
}

fn get_theme_palette(theme: &str) -> ThemePalette {
    if theme.eq_ignore_ascii_case("SakuraGlow") {
        return ThemePalette {
            slice_bg: (236, Rgb::new(0x24, 0x16, 0x28)),
            center_bg: (242, Rgb::new(0x1C, 0x10, 0x20)),
            default_stroke: (80, Rgb::new(0xF9, 0xA8, 0xD4)),
            title_text: Rgb::new(0xFF, 0xF1, 0xF7),
            sub_text: Rgb::new(0xF9, 0xA8, 0xD4),
            radar_color: Rgb::new(0xF4, 0x72, 0xB6),
            accents: [
                Rgb::new(0xF4, 0x72, 0xB6),
                Rgb::new(0xC0, 0x84, 0xFC),
                Rgb::new(0xFB, 0x71, 0x85),
                Rgb::new(0x5E, 0xEA, 0xD4),
            ],
            is_light: false,
        };
    }
    if theme.eq_ignore_ascii_case("MatrixHacker") {
        return ThemePalette {
            slice_bg: (238, Rgb::new(0x0C, 0x17, 0x10)),
            center_bg: (244, Rgb::new(0x08, 0x11, 0x0B)),
            default_stroke: (85, Rgb::new(0x22, 0xC5, 0x5E)),
            title_text: Rgb::new(0xDC, 0xFC, 0xE7),
            sub_text: Rgb::new(0x4A, 0xDE, 0x80),
            radar_color: Rgb::new(0x22, 0xC5, 0x5E),
            accents: [
                Rgb::new(0x22, 0xC5, 0x5E),
                Rgb::new(0x4A, 0xDE, 0x80),
                Rgb::new(0x10, 0xB9, 0x81),
                Rgb::new(0xA3, 0xE6, 0x35),
            ],
            is_light: false,
        };
    }
    if theme.eq_ignore_ascii_case("FrostedLight") {
        return ThemePalette {
            slice_bg: (242, Rgb::new(0xF4, 0xF7, 0xFB)),
            center_bg: (248, Rgb::new(0xFF, 0xFF, 0xFF)),
            default_stroke: (95, Rgb::new(0x94, 0xA3, 0xB8)),
            title_text: Rgb::new(0x0F, 0x17, 0x2A),
            sub_text: Rgb::new(0x47, 0x55, 0x69),
            radar_color: Rgb::new(0x02, 0x84, 0xC7),
            accents: [
                Rgb::new(0x02, 0x84, 0xC7),
                Rgb::new(0x4F, 0x46, 0xE5),
                Rgb::new(0x05, 0x96, 0x69),
                Rgb::new(0xD9, 0x77, 0x06),
            ],
            is_light: true,
        };
    }

    ThemePalette {
        slice_bg: (236, Rgb::new(0x1B, 0x1F, 0x2B)),
        center_bg: (242, Rgb::new(0x16, 0x19, 0x22)),
        default_stroke: (72, Rgb::new(0xFF, 0xFF, 0xFF)),
        title_text: Rgb::new(255, 255, 255),
        sub_text: Rgb::new(0xCB, 0xD5, 0xE1),
        radar_color: Rgb::new(0x38, 0xBD, 0xF8),
        accents: [
            Rgb::new(0x38, 0xBD, 0xF8),
            Rgb::new(0x60, 0xA5, 0xFA),
            Rgb::new(0x34, 0xD3, 0x99),
            Rgb::new(0xFB, 0xBF, 0x24),
        ],
        is_light: false,
    }
}

fn rebuild_slots(st: &mut RadialState) {
    st.slots.clear();
    let theme = get_theme_palette(&st.config.theme);
    let defs = [
        ("Top", -127.0, -53.0, -90.0, 0usize),
        ("Right", -37.0, 37.0, 0.0, 1usize),
        ("Bottom", 53.0, 127.0, 90.0, 2usize),
        ("Left", 143.0, 217.0, 180.0, 3usize),
    ];

    for (dir, s_deg, e_deg, m_deg, idx) in defs {
        let mut cfg = st
            .config
            .slices
            .iter()
            .find(|s| s.direction.eq_ignore_ascii_case(dir))
            .cloned()
            .unwrap_or_else(|| SliceConfig {
                direction: dir.to_string(),
                label: dir.to_string(),
                icon: "\u{E946}".to_string(),
                action: "properties".to_string(),
                command: String::new(),
                accent_color: "#38BDF8".to_string(),
            });

        if dir == "Right" {
            cfg = resolve_smart_right_slice(&cfg, &st.target_path, st.config.smart_context_slice);
        }

        let fallback = theme.accents[idx % 4];
        let accent = if st.config.theme.eq_ignore_ascii_case("CyberNeon") {
            parse_hex_color(&cfg.accent_color, fallback)
        } else {
            fallback
        };

        st.slots.push(SliceSlot {
            config: cfg,
            direction: dir,
            start_deg: s_deg,
            end_deg: e_deg,
            mid_deg: m_deg,
            accent,
        });
    }
}

fn parse_hex_color(hex: &str, fallback: Rgb) -> Rgb {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Rgb::new(r, g, b);
        }
    }
    fallback
}

fn format_file_badge(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let p = Path::new(path);
    if p.is_dir() {
        return "Thư mục".to_string();
    }
    if let Ok(meta) = std::fs::metadata(p) {
        let b = meta.len();
        if b < 1024 {
            return format!("{} B", b);
        }
        if b < 1024 * 1024 {
            return format!("{:.1} KB", b as f64 / 1024.0);
        }
        if b < 1024 * 1024 * 1024 {
            return format!("{:.1} MB", b as f64 / (1024.0 * 1024.0));
        }
        return format!("{:.2} GB", b as f64 / (1024.0 * 1024.0 * 1024.0));
    }
    String::new()
}

fn is_angle_in_range(deg: f64, start_deg: f64, end_deg: f64) -> bool {
    let mut norm = deg;
    while norm < start_deg {
        norm += 360.0;
    }
    while norm >= start_deg + 360.0 {
        norm -= 360.0;
    }
    norm <= end_deg
}

fn normalize_angle_delta(mut delta: f32) -> f32 {
    while delta > 180.0 {
        delta -= 360.0;
    }
    while delta < -180.0 {
        delta += 360.0;
    }
    delta
}

fn update_hover_from_point(st: &mut RadialState, local_x: i32, local_y: i32) {
    let s = st.scale;
    let cx = BASE_CENTER * s;
    let cy = BASE_CENTER * s;
    let dx = local_x as f64 - cx;
    let dy = local_y as f64 - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    let angle = (dy.atan2(dx) * 180.0 / PI) as f32;

    if dist > 8.0 * s {
        if !st.pointer_visible {
            st.pointer_visible = true;
            st.pointer_angle_deg = angle;
        }
        st.target_angle_deg = angle;
    }

    let mut new_hovered = -1i32;
    let mut new_center = false;
    if dist <= BASE_CENTER_R * s {
        new_center = true;
    } else if dist >= (BASE_INNER_R - 6.0) * s && dist <= (BASE_OUTER_R + 20.0) * s {
        for (i, slot) in st.slots.iter().enumerate() {
            if is_angle_in_range(angle as f64, slot.start_deg, slot.end_deg) {
                new_hovered = i as i32;
                break;
            }
        }
    }

    if new_hovered != st.hovered_idx {
        if new_hovered >= 0 {
            sound::play_hover(st.config.enable_sounds);
        }
        st.hovered_idx = new_hovered;
        st.center_hovered = new_center;
        start_anim_if_needed(st);
        render_and_present(st);
    } else if new_center != st.center_hovered {
        st.center_hovered = new_center;
        render_and_present(st);
    } else if st.pointer_visible && normalize_angle_delta(st.target_angle_deg - st.pointer_angle_deg).abs() > 1.0 {
        start_anim_if_needed(st);
    }
}

unsafe fn build_wedge_path(cx: f64, cy: f64, r_in: f64, r_out: f64, start_deg: f64, end_deg: f64) -> *mut GpPath {
    let mut path: *mut GpPath = std::ptr::null_mut();
    let _ = GdipCreatePath(FillModeWinding, &mut path);
    if !path.is_null() {
        let sweep = (end_deg - start_deg) as f32;
        let out_d = (r_out * 2.0) as f32;
        let in_d = (r_in * 2.0) as f32;
        let _ = GdipAddPathArc(path, (cx - r_out) as f32, (cy - r_out) as f32, out_d, out_d, start_deg as f32, sweep);
        let _ = GdipAddPathArc(path, (cx - r_in) as f32, (cy - r_in) as f32, in_d, in_d, end_deg as f32, -sweep);
        let _ = GdipClosePathFigure(path);
    }
    path
}

fn render_and_present(st: &RadialState) {
    let s = st.scale;
    let px_size = (BASE_SIZE * s).round() as i32;
    let theme = get_theme_palette(&st.config.theme);

    let t = st.open_progress as f64;
    let spring = if t >= 1.0 {
        1.0
    } else {
        1.0 - (1.0 - t).powi(3) + (t * PI).sin() * 0.045
    };
    let anim_scale = 0.72 + 0.28 * spring;
    let es = s * anim_scale;
    let master_alpha = (255.0 * (t * 1.4).min(1.0)).clamp(0.0, 255.0) as u8;

    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(px_size, px_size, 0, PIXEL_FORMAT_32BPP_PARGB, None, &mut bmp)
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

        let cx = BASE_CENTER * s;
        let cy = BASE_CENTER * s;
        let r_in = BASE_INNER_R * es;
        let r_out = BASE_OUTER_R * es;
        let r_center = BASE_CENTER_R * es;

        let mdl2_name = to_wide_null("Segoe MDL2 Assets");
        let ui_name = to_wide_null("Segoe UI");
        let mut fam_icon: *mut GpFontFamily = std::ptr::null_mut();
        let mut fam_ui: *mut GpFontFamily = std::ptr::null_mut();
        let _ = GdipCreateFontFamilyFromName(PCWSTR(mdl2_name.as_ptr()), std::ptr::null_mut(), &mut fam_icon);
        let _ = GdipCreateFontFamilyFromName(PCWSTR(ui_name.as_ptr()), std::ptr::null_mut(), &mut fam_ui);

        let mut font_icon: *mut GpFont = std::ptr::null_mut();
        let mut font_label: *mut GpFont = std::ptr::null_mut();
        let mut font_title: *mut GpFont = std::ptr::null_mut();
        let mut font_sub: *mut GpFont = std::ptr::null_mut();
        if !fam_icon.is_null() {
            let _ = GdipCreateFont(fam_icon, (16.5 * es) as f32, 0, UnitPixel, &mut font_icon);
        }
        if !fam_ui.is_null() {
            let _ = GdipCreateFont(fam_ui, (11.5 * es) as f32, 1, UnitPixel, &mut font_label);
            let _ = GdipCreateFont(fam_ui, (11.5 * es) as f32, 1, UnitPixel, &mut font_title);
            let _ = GdipCreateFont(fam_ui, (9.5 * es) as f32, 0, UnitPixel, &mut font_sub);
        }

        let mut sf_center: *mut GpStringFormat = std::ptr::null_mut();
        let mut sf_ellip: *mut GpStringFormat = std::ptr::null_mut();
        let _ = GdipCreateStringFormat(0, 0, &mut sf_center);
        let _ = GdipSetStringFormatAlign(sf_center, StringAlignmentCenter);
        let _ = GdipSetStringFormatLineAlign(sf_center, StringAlignmentCenter);

        let _ = GdipCreateStringFormat(0, 0, &mut sf_ellip);
        let _ = GdipSetStringFormatAlign(sf_ellip, StringAlignmentCenter);
        let _ = GdipSetStringFormatLineAlign(sf_ellip, StringAlignmentCenter);
        let _ = GdipSetStringFormatTrimming(sf_ellip, StringTrimmingEllipsisCharacter);
        let _ = GdipSetStringFormatFlags(sf_ellip, StringFormatFlagsNoWrap.0);

        for (i, slot) in st.slots.iter().enumerate() {
            let pop_t = st.pop_progress[i];
            let is_hovered = i as i32 == st.hovered_idx;
            let is_pdf_act = slot.config.action.eq_ignore_ascii_case("pdf_to_word");
            let alpha_mul = if is_pdf_act && !st.target_is_pdf { 0.52 } else { 1.0 };

            let pop_dist = BASE_HOVER_POP * es * pop_t as f64;
            let mid_rad = slot.mid_deg * PI / 180.0;
            let scx = cx + pop_dist * mid_rad.cos();
            let scy = cy + pop_dist * mid_rad.sin();

            let shadow_path = build_wedge_path(scx, scy + 2.5 * es, r_in, r_out + 1.5 * es, slot.start_deg, slot.end_deg);
            if !shadow_path.is_null() {
                let sa = ((if theme.is_light { 36.0 } else { 60.0 }) * alpha_mul) as u8;
                let mut sb: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(argb(sa, 0, 0, 0), &mut sb);
                if !sb.is_null() {
                    let _ = GdipFillPath(g, sb as *mut GpBrush, shadow_path);
                    let _ = GdipDeleteBrush(sb as *mut GpBrush);
                }
                let _ = GdipDeletePath(shadow_path);
            }

            let path = build_wedge_path(scx, scy, r_in, r_out, slot.start_deg, slot.end_deg);
            if !path.is_null() {
                if pop_t > 0.05 {
                    let ga = (65.0 * pop_t as f64 * alpha_mul) as u8;
                    let mut gp: *mut GpPen = std::ptr::null_mut();
                    let _ = GdipCreatePen1(
                        argb(ga, slot.accent.r, slot.accent.g, slot.accent.b),
                        (5.5 * es) as f32,
                        UnitPixel,
                        &mut gp,
                    );
                    if !gp.is_null() {
                        let _ = GdipSetPenLineJoin(gp, LineJoinRound);
                        let _ = GdipDrawPath(g, gp, path);
                        let _ = GdipDeletePen(gp);
                    }
                }

                let (base_a, base_rgb) = theme.slice_bg;
                let (fa, fr, fg, fb) = if pop_t > 0.01 {
                    let r = if theme.is_light {
                        (base_rgb.r as f32 - 18.0 * pop_t).max(0.0) as u8
                    } else {
                        (base_rgb.r as f32 + (slot.accent.r as f32 / 4.5) * pop_t).min(255.0) as u8
                    };
                    let gr = if theme.is_light {
                        (base_rgb.g as f32 - 12.0 * pop_t).max(0.0) as u8
                    } else {
                        (base_rgb.g as f32 + (slot.accent.g as f32 / 4.5) * pop_t).min(255.0) as u8
                    };
                    let b = if theme.is_light {
                        (base_rgb.b as f32 - 6.0 * pop_t).max(0.0) as u8
                    } else {
                        (base_rgb.b as f32 + (slot.accent.b as f32 / 4.5) * pop_t).min(255.0) as u8
                    };
                    let a = ((base_a as f32 + 10.0 * pop_t).min(248.0) as f64 * alpha_mul) as u8;
                    (a, r, gr, b)
                } else {
                    ((base_a as f64 * alpha_mul) as u8, base_rgb.r, base_rgb.g, base_rgb.b)
                };

                let mut fb_brush: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(argb(fa, fr, fg, fb), &mut fb_brush);
                if !fb_brush.is_null() {
                    let _ = GdipFillPath(g, fb_brush as *mut GpBrush, path);
                    let _ = GdipDeleteBrush(fb_brush as *mut GpBrush);
                }

                let (sa, sr, sg, sb_c) = if is_hovered {
                    ((255.0 * alpha_mul) as u8, slot.accent.r, slot.accent.g, slot.accent.b)
                } else {
                    (
                        (theme.default_stroke.0 as f64 * alpha_mul) as u8,
                        theme.default_stroke.1.r,
                        theme.default_stroke.1.g,
                        theme.default_stroke.1.b,
                    )
                };
                let mut sp: *mut GpPen = std::ptr::null_mut();
                let _ = GdipCreatePen1(
                    argb(sa, sr, sg, sb_c),
                    ((1.4 + 0.7 * pop_t as f64) * es) as f32,
                    UnitPixel,
                    &mut sp,
                );
                if !sp.is_null() {
                    let _ = GdipDrawPath(g, sp, path);
                    let _ = GdipDeletePen(sp);
                }
                let _ = GdipDeletePath(path);
            }

            let mid_r = (r_in + r_out) / 2.0;
            let lx = (scx + mid_r * mid_rad.cos()) as f32;
            let ly = (scy + mid_r * mid_rad.sin()) as f32;

            let icon_txt = if slot.config.icon.is_empty() {
                "\u{E946}"
            } else {
                &slot.config.icon
            };
            let label_txt = if slot.config.label.is_empty() {
                slot.direction
            } else {
                &slot.config.label
            };

            if !font_icon.is_null() {
                let icon_w: Vec<u16> = icon_txt.encode_utf16().collect();
                let mut ib: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(
                    argb((255.0 * alpha_mul) as u8, slot.accent.r, slot.accent.g, slot.accent.b),
                    &mut ib,
                );
                if !ib.is_null() {
                    let r_ic = RectF {
                        X: lx - (24.0 * es) as f32,
                        Y: ly - (22.0 * es) as f32,
                        Width: (48.0 * es) as f32,
                        Height: (24.0 * es) as f32,
                    };
                    let _ = GdipDrawString(
                        g,
                        PCWSTR(icon_w.as_ptr()),
                        icon_w.len() as i32,
                        font_icon,
                        &r_ic,
                        sf_center,
                        ib as *mut GpBrush,
                    );
                    let _ = GdipDeleteBrush(ib as *mut GpBrush);
                }
            }

            if !font_label.is_null() {
                let lbl_w: Vec<u16> = label_txt.encode_utf16().collect();
                let mut lb: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(
                    argb((255.0 * alpha_mul) as u8, theme.title_text.r, theme.title_text.g, theme.title_text.b),
                    &mut lb,
                );
                if !lb.is_null() {
                    let r_lb = RectF {
                        X: lx - (38.0 * es) as f32,
                        Y: ly + (1.0 * es) as f32,
                        Width: (76.0 * es) as f32,
                        Height: (20.0 * es) as f32,
                    };
                    let _ = GdipDrawString(
                        g,
                        PCWSTR(lbl_w.as_ptr()),
                        lbl_w.len() as i32,
                        font_label,
                        &r_lb,
                        sf_center,
                        lb as *mut GpBrush,
                    );
                    let _ = GdipDeleteBrush(lb as *mut GpBrush);
                }
            }
        }

        // Center shadow + center circle
        let mut cs_brush: *mut GpSolidFill = std::ptr::null_mut();
        let _ = GdipCreateSolidFill(argb(if theme.is_light { 45 } else { 80 }, 0, 0, 0), &mut cs_brush);
        if !cs_brush.is_null() {
            let _ = GdipFillEllipse(
                g,
                cs_brush as *mut GpBrush,
                (cx - r_center - 1.0 * es) as f32,
                (cy - r_center + 2.0 * es) as f32,
                (r_center * 2.0 + 2.0 * es) as f32,
                (r_center * 2.0 + 2.0 * es) as f32,
            );
            let _ = GdipDeleteBrush(cs_brush as *mut GpBrush);
        }

        let mut cf_brush: *mut GpSolidFill = std::ptr::null_mut();
        let _ = GdipCreateSolidFill(
            argb(theme.center_bg.0, theme.center_bg.1.r, theme.center_bg.1.g, theme.center_bg.1.b),
            &mut cf_brush,
        );
        if !cf_brush.is_null() {
            let _ = GdipFillEllipse(
                g,
                cf_brush as *mut GpBrush,
                (cx - r_center) as f32,
                (cy - r_center) as f32,
                (r_center * 2.0) as f32,
                (r_center * 2.0) as f32,
            );
            let _ = GdipDeleteBrush(cf_brush as *mut GpBrush);
        }

        let c_stroke_argb = if st.center_hovered {
            argb(0xC0, 0xF8, 0x71, 0x71)
        } else {
            argb(
                theme.default_stroke.0,
                theme.default_stroke.1.r,
                theme.default_stroke.1.g,
                theme.default_stroke.1.b,
            )
        };
        let mut cp_pen: *mut GpPen = std::ptr::null_mut();
        let _ = GdipCreatePen1(c_stroke_argb, (1.5 * es) as f32, UnitPixel, &mut cp_pen);
        if !cp_pen.is_null() {
            let _ = GdipDrawEllipse(
                g,
                cp_pen,
                (cx - r_center) as f32,
                (cy - r_center) as f32,
                (r_center * 2.0) as f32,
                (r_center * 2.0) as f32,
            );
            let _ = GdipDeletePen(cp_pen);
        }

        // 42° HUD radar arc around center circle
        if st.pointer_visible && !st.center_hovered {
            let radar_r = (r_center + 4.5 * es) as f32;
            let rx = (cx as f32) - radar_r;
            let ry = (cy as f32) - radar_r;
            let rd = radar_r * 2.0;

            let mut rg: *mut GpPen = std::ptr::null_mut();
            let _ = GdipCreatePen1(
                argb(70, theme.radar_color.r, theme.radar_color.g, theme.radar_color.b),
                (4.5 * es) as f32,
                UnitPixel,
                &mut rg,
            );
            if !rg.is_null() {
                let _ = GdipSetPenStartCap(rg, LineCapRound);
                let _ = GdipSetPenEndCap(rg, LineCapRound);
                let _ = GdipDrawArc(g, rg, rx, ry, rd, rd, st.pointer_angle_deg - 21.0, 42.0);
                let _ = GdipDeletePen(rg);
            }

            let mut rc: *mut GpPen = std::ptr::null_mut();
            let _ = GdipCreatePen1(
                argb(235, theme.radar_color.r, theme.radar_color.g, theme.radar_color.b),
                (2.0 * es) as f32,
                UnitPixel,
                &mut rc,
            );
            if !rc.is_null() {
                let _ = GdipSetPenStartCap(rc, LineCapRound);
                let _ = GdipSetPenEndCap(rc, LineCapRound);
                let _ = GdipDrawArc(g, rc, rx, ry, rd, rd, st.pointer_angle_deg - 21.0, 42.0);
                let _ = GdipDeletePen(rc);
            }
        }

        // Center text
        let title_str = if st.hovered_idx >= 0 && (st.hovered_idx as usize) < st.slots.len() {
            st.slots[st.hovered_idx as usize].config.label.clone()
        } else if st.target_path.is_empty() {
            "Demo File".to_string()
        } else {
            Path::new(&st.target_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&st.target_path)
                .to_string()
        };

        let sub_str = if st.center_hovered {
            "✕ Đóng"
        } else if st.hovered_idx >= 0 && (st.hovered_idx as usize) < st.slots.len() {
            let act = &st.slots[st.hovered_idx as usize].config.action;
            if act.eq_ignore_ascii_case("pdf_to_word") {
                if st.target_is_pdf {
                    "Chuyển sang .docx"
                } else {
                    "Chỉ dùng cho .pdf"
                }
            } else {
                "Click để chạy"
            }
        } else if !st.file_badge.is_empty() {
            &st.file_badge
        } else {
            "Chọn lệnh"
        };

        if !font_title.is_null() {
            let tw: Vec<u16> = title_str.encode_utf16().collect();
            let mut tb: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(argb(255, theme.title_text.r, theme.title_text.g, theme.title_text.b), &mut tb);
            if !tb.is_null() {
                let rect = RectF {
                    X: (cx - r_center + 6.0 * es) as f32,
                    Y: (cy - 16.0 * es) as f32,
                    Width: (r_center * 2.0 - 12.0 * es) as f32,
                    Height: (16.0 * es) as f32,
                };
                let _ = GdipDrawString(
                    g,
                    PCWSTR(tw.as_ptr()),
                    tw.len() as i32,
                    font_title,
                    &rect,
                    sf_ellip,
                    tb as *mut GpBrush,
                );
                let _ = GdipDeleteBrush(tb as *mut GpBrush);
            }
        }

        if !font_sub.is_null() {
            let sw: Vec<u16> = sub_str.encode_utf16().collect();
            let mut sb: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(argb(220, theme.sub_text.r, theme.sub_text.g, theme.sub_text.b), &mut sb);
            if !sb.is_null() {
                let rect = RectF {
                    X: (cx - r_center + 6.0 * es) as f32,
                    Y: (cy + 1.0 * es) as f32,
                    Width: (r_center * 2.0 - 12.0 * es) as f32,
                    Height: (14.0 * es) as f32,
                };
                let _ = GdipDrawString(
                    g,
                    PCWSTR(sw.as_ptr()),
                    sw.len() as i32,
                    font_sub,
                    &rect,
                    sf_ellip,
                    sb as *mut GpBrush,
                );
                let _ = GdipDeleteBrush(sb as *mut GpBrush);
            }
        }

        if !sf_center.is_null() {
            let _ = GdipDeleteStringFormat(sf_center);
        }
        if !sf_ellip.is_null() {
            let _ = GdipDeleteStringFormat(sf_ellip);
        }
        if !font_icon.is_null() {
            let _ = GdipDeleteFont(font_icon);
        }
        if !font_label.is_null() {
            let _ = GdipDeleteFont(font_label);
        }
        if !font_title.is_null() {
            let _ = GdipDeleteFont(font_title);
        }
        if !font_sub.is_null() {
            let _ = GdipDeleteFont(font_sub);
        }
        if !fam_icon.is_null() {
            let _ = GdipDeleteFontFamily(fam_icon);
        }
        if !fam_ui.is_null() {
            let _ = GdipDeleteFontFamily(fam_ui);
        }

        apply_layered_gdip_bitmap(st.hwnd, bmp, st.left, st.top, px_size, px_size, master_alpha);
        let _ = GdipDeleteGraphics(g);
        let _ = GdipDisposeImage(bmp as *mut _);
    }
}

unsafe extern "system" fn radial_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SYSKEYDOWN | WM_SYSKEYUP => {
            if wparam.0 as u16 == VK_MENU.0 {
                return LRESULT(0);
            }
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                hide_menu();
                return LRESULT(0);
            }
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let should_hide = RADIAL_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|st| st.shown_at.elapsed().as_millis() >= 300)
                        .unwrap_or(false)
                });
                if should_hide {
                    hide_menu();
                }
                return LRESULT(0);
            }
        }
        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            RADIAL_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    update_hover_from_point(st, lx, ly);
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            RADIAL_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    update_hover_from_point(st, lx, ly);
                    if st.hovered_idx >= 0 && (st.hovered_idx as usize) < st.slots.len() {
                        execute_hovered_slice(st);
                    } else {
                        hide_menu_inner(st);
                    }
                }
            });
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            hide_menu();
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == ANIM_TIMER_ID => {
            RADIAL_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if !st.visible {
                        let _ = KillTimer(hwnd, ANIM_TIMER_ID);
                        st.timer_running = false;
                        return;
                    }
                    let mut dirty = false;
                    if st.open_progress < 1.0 {
                        st.open_progress = (st.open_progress + 0.14).min(1.0);
                        dirty = true;
                    }
                    for i in 0..4 {
                        let target = if i as i32 == st.hovered_idx { 1.0 } else { 0.0 };
                        let diff = target - st.pop_progress[i];
                        if diff.abs() > 0.015 {
                            st.pop_progress[i] += diff * 0.34;
                            dirty = true;
                        } else if st.pop_progress[i] != target {
                            st.pop_progress[i] = target;
                            dirty = true;
                        }
                    }
                    if st.pointer_visible {
                        let adiff = normalize_angle_delta(st.target_angle_deg - st.pointer_angle_deg);
                        if adiff.abs() > 0.8 {
                            st.pointer_angle_deg += adiff * 0.35;
                            dirty = true;
                        } else if st.pointer_angle_deg != st.target_angle_deg {
                            st.pointer_angle_deg = st.target_angle_deg;
                            dirty = true;
                        }
                    }
                    if dirty {
                        render_and_present(st);
                    } else {
                        let _ = KillTimer(hwnd, ANIM_TIMER_ID);
                        st.timer_running = false;
                    }
                }
            });
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
