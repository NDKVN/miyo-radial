use crate::actions::to_wide_null;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, HBITMAP, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Graphics::GdiPlus::{
    FillModeWinding, GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreateHBITMAPFromBitmap, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily, GdipDeleteGraphics,
    GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDisposeImage, GdipDrawPath, GdipDrawString,
    GdipFillPath, GdipGetImageGraphicsContext, GdipGraphicsClear, GdipMeasureString, GdipSetSmoothingMode,
    GdipSetTextRenderingHint, GpBitmap, GpBrush, GpFont, GpFontFamily, GpGraphics, GpPath, GpPen, GpSolidFill,
    GpStringFormat, RectF, SmoothingModeAntiAlias, TextRenderingHintAntiAliasGridFit, UnitPixel,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, KillTimer, PostMessageW, RegisterClassW, SetTimer, ShowWindow,
    UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_APP, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

pub const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E200B;
pub const WM_APP_SHOW_TOAST: u32 = WM_APP + 125;

static TOAST_HWND: AtomicIsize = AtomicIsize::new(0);
static CONTROLLER_HWND: AtomicIsize = AtomicIsize::new(0);
static TOAST_LIGHT_THEME: AtomicBool = AtomicBool::new(false);
const TOAST_TIMER_ID: usize = 77;

thread_local! {
    static GDIP_FONTS: RefCell<(*mut GpFontFamily, *mut GpFontFamily)> =
        const { RefCell::new((std::ptr::null_mut(), std::ptr::null_mut())) };
}

pub fn set_light_theme(is_light: bool) {
    TOAST_LIGHT_THEME.store(is_light, Ordering::Relaxed);
}

pub unsafe fn ui_font_family() -> *mut GpFontFamily {
    let cached = GDIP_FONTS.with(|cell| cell.borrow().0);
    if !cached.is_null() {
        return cached;
    }
    let name = to_wide_null("Segoe UI");
    let mut fam: *mut GpFontFamily = std::ptr::null_mut();
    let _ = GdipCreateFontFamilyFromName(PCWSTR(name.as_ptr()), std::ptr::null_mut(), &mut fam);
    if !fam.is_null() {
        GDIP_FONTS.with(|cell| {
            cell.borrow_mut().0 = fam;
        });
    }
    fam
}

pub unsafe fn icon_font_family() -> *mut GpFontFamily {
    let cached = GDIP_FONTS.with(|cell| cell.borrow().1);
    if !cached.is_null() {
        return cached;
    }
    let name = to_wide_null("Segoe MDL2 Assets");
    let mut fam: *mut GpFontFamily = std::ptr::null_mut();
    let _ = GdipCreateFontFamilyFromName(PCWSTR(name.as_ptr()), std::ptr::null_mut(), &mut fam);
    if !fam.is_null() {
        GDIP_FONTS.with(|cell| {
            cell.borrow_mut().1 = fam;
        });
    }
    fam
}

pub fn cleanup_gdip_cache() {
    GDIP_FONTS.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            unsafe {
                if !g.0.is_null() {
                    let _ = GdipDeleteFontFamily(g.0);
                    g.0 = std::ptr::null_mut();
                }
                if !g.1.is_null() {
                    let _ = GdipDeleteFontFamily(g.1);
                    g.1 = std::ptr::null_mut();
                }
            }
        }
    });
}

#[inline]
pub fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

pub fn get_dpi_scale_at(phys_x: i32, phys_y: i32) -> f64 {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: phys_x, y: phys_y }, MONITOR_DEFAULTTONEAREST);
        if !hmon.0.is_null() {
            let mut dx = 96u32;
            let mut dy = 96u32;
            if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx > 0 {
                return dx as f64 / 96.0;
            }
        }
    }
    1.0
}

pub unsafe fn apply_layered_gdip_bitmap(hwnd: HWND, bmp: *mut GpBitmap, left: i32, top: i32, w: i32, h: i32, opacity: u8) {
    let mut hbitmap = HBITMAP::default();
    if GdipCreateHBITMAPFromBitmap(bmp, &mut hbitmap, 0) != windows::Win32::Graphics::GdiPlus::Ok || hbitmap.0.is_null() {
        return;
    }

    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(screen_dc);
    let old_obj = SelectObject(mem_dc, hbitmap);

    let dst_pt = POINT { x: left, y: top };
    let size = SIZE { cx: w, cy: h };
    let src_pt = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: opacity,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };

    let _ = UpdateLayeredWindow(
        hwnd,
        screen_dc,
        Some(&dst_pt),
        Some(&size),
        mem_dc,
        Some(&src_pt),
        windows::Win32::Foundation::COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );

    SelectObject(mem_dc, old_obj);
    let _ = DeleteObject(hbitmap);
    let _ = DeleteDC(mem_dc);
    ReleaseDC(None, screen_dc);
}

pub fn init_toast_window(controller_hwnd: HWND) {
    CONTROLLER_HWND.store(controller_hwnd.0 as isize, Ordering::Relaxed);
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cls_name = to_wide_null("MiyoToastLayered");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(toast_wndproc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex,
            PCWSTR(cls_name.as_ptr()),
            PCWSTR(to_wide_null("").as_ptr()),
            WS_POPUP,
            0,
            0,
            100,
            40,
            None,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        TOAST_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
    }
}

pub fn show_toast(msg: &str, duration_ms: u32) {
    let ctrl_val = CONTROLLER_HWND.load(Ordering::Relaxed);
    if ctrl_val == 0 {
        return;
    }
    let ctrl = HWND(ctrl_val as *mut std::ffi::c_void);
    let boxed = Box::into_raw(Box::new((msg.to_string(), duration_ms)));
    unsafe {
        if PostMessageW(ctrl, WM_APP_SHOW_TOAST, WPARAM(0), LPARAM(boxed as isize)).is_err() {
            drop(Box::from_raw(boxed));
        }
    }
}

pub fn handle_show_toast_on_ui(lparam: LPARAM) {
    if lparam.0 == 0 {
        return;
    }
    let (msg, duration_ms) = unsafe { *Box::from_raw(lparam.0 as *mut (String, u32)) };
    show_toast_on_ui(&msg, duration_ms);
}

pub fn show_toast_on_ui(msg: &str, duration_ms: u32) {
    let hwnd_val = TOAST_HWND.load(Ordering::Relaxed);
    if hwnd_val == 0 {
        return;
    }
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    unsafe {
        let _ = KillTimer(hwnd, TOAST_TIMER_ID);
        render_toast(hwnd, msg);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let dur = if duration_ms == 0 { 2000 } else { duration_ms };
        SetTimer(hwnd, TOAST_TIMER_ID, dur, None);
    }
}

pub fn render_self_test_toast() {
    let hwnd_val = TOAST_HWND.load(Ordering::Relaxed);
    if hwnd_val == 0 {
        return;
    }
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    unsafe {
        render_toast(hwnd, "Self-test tiếng Việt ✓");
    }
}

unsafe fn render_toast(hwnd: HWND, msg: &str) {
    let mut cur = POINT::default();
    let _ = GetCursorPos(&mut cur);
    let hmon = MonitorFromPoint(cur, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let _ = GetMonitorInfoW(hmon, &mut mi);
    let scale = get_dpi_scale_at(mi.rcWork.right - 10, mi.rcWork.bottom - 10) as f32;

    let max_w = (360.0 * scale).round();
    let pad_x = (14.0 * scale).round();
    let pad_y = (9.0 * scale).round();
    let is_light = TOAST_LIGHT_THEME.load(Ordering::Relaxed);

    let family = ui_font_family();
    let mut font: *mut GpFont = std::ptr::null_mut();
    if !family.is_null() {
        let _ = GdipCreateFont(family, 12.0 * scale, 0, UnitPixel, &mut font);
    }
    let mut sf: *mut GpStringFormat = std::ptr::null_mut();
    let _ = GdipCreateStringFormat(0, 0, &mut sf);

    let msg_w: Vec<u16> = msg.encode_utf16().collect();
    let mut width = (140.0 * scale).round() as i32;
    let mut height = (38.0 * scale).round() as i32;

    // Measure text on a 1x1 scratch bitmap
    let mut tmp_bmp: *mut GpBitmap = std::ptr::null_mut();
    let mut tmp_g: *mut GpGraphics = std::ptr::null_mut();
    if GdipCreateBitmapFromScan0(1, 1, 0, PIXEL_FORMAT_32BPP_PARGB, None, &mut tmp_bmp) == windows::Win32::Graphics::GdiPlus::Ok {
        if GdipGetImageGraphicsContext(tmp_bmp as *mut _, &mut tmp_g) == windows::Win32::Graphics::GdiPlus::Ok && !font.is_null() {
            let layout = RectF {
                X: 0.0,
                Y: 0.0,
                Width: max_w - pad_x * 2.0,
                Height: 400.0 * scale,
            };
            let mut bound = RectF::default();
            let _ = GdipMeasureString(
                tmp_g,
                PCWSTR(msg_w.as_ptr()),
                msg_w.len() as i32,
                font,
                &layout,
                sf,
                &mut bound,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            width = ((bound.Width.ceil() + pad_x * 2.0) as i32).max((120.0 * scale) as i32);
            height = ((bound.Height.ceil() + pad_y * 2.0) as i32).max((36.0 * scale) as i32);
        }
    }
    if !tmp_g.is_null() {
        let _ = GdipDeleteGraphics(tmp_g);
    }
    if !tmp_bmp.is_null() {
        let _ = GdipDisposeImage(tmp_bmp as *mut _);
    }

    let left = mi.rcWork.right - width - (20.0 * scale).round() as i32;
    let top = mi.rcWork.bottom - height - (20.0 * scale).round() as i32;

    let mut bmp: *mut GpBitmap = std::ptr::null_mut();
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    if GdipCreateBitmapFromScan0(width, height, 0, PIXEL_FORMAT_32BPP_PARGB, None, &mut bmp) == windows::Win32::Graphics::GdiPlus::Ok {
        if GdipGetImageGraphicsContext(bmp as *mut _, &mut g) == windows::Win32::Graphics::GdiPlus::Ok {
            let _ = GdipGraphicsClear(g, 0);
            let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let _ = GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);

            let rad = 11.0 * scale;
            let d = rad * 2.0;
            let mut path: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeWinding, &mut path);
            if !path.is_null() {
                let w_f = width as f32 - 2.0;
                let h_f = height as f32 - 2.0;
                let _ = GdipAddPathArc(path, 1.0, 1.0, d, d, 180.0, 90.0);
                let _ = GdipAddPathArc(path, 1.0 + w_f - d, 1.0, d, d, 270.0, 90.0);
                let _ = GdipAddPathArc(path, 1.0 + w_f - d, 1.0 + h_f - d, d, d, 0.0, 90.0);
                let _ = GdipAddPathArc(path, 1.0, 1.0 + h_f - d, d, d, 90.0, 90.0);
                let _ = GdipClosePathFigure(path);

                let bg_argb = if is_light {
                    argb(0xF5, 0xFF, 0xFF, 0xFF)
                } else {
                    argb(0xEA, 0x1A, 0x1D, 0x24)
                };
                let mut bg: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(bg_argb, &mut bg);
                if !bg.is_null() {
                    let _ = GdipFillPath(g, bg as *mut GpBrush, path);
                    let _ = GdipDeleteBrush(bg as *mut GpBrush);
                }

                let border_argb = if is_light {
                    argb(0x24, 0x0F, 0x17, 0x2A)
                } else {
                    argb(0x26, 255, 255, 255)
                };
                let mut pen: *mut GpPen = std::ptr::null_mut();
                let _ = GdipCreatePen1(border_argb, 1.0 * scale, UnitPixel, &mut pen);
                if !pen.is_null() {
                    let _ = GdipDrawPath(g, pen, path);
                    let _ = GdipDeletePen(pen);
                }
                let _ = GdipDeletePath(path);
            }

            if !font.is_null() {
                let text_argb = if is_light {
                    argb(255, 0x0F, 0x17, 0x2A)
                } else {
                    argb(255, 0xF8, 0xFA, 0xFC)
                };
                let mut tb: *mut GpSolidFill = std::ptr::null_mut();
                let _ = GdipCreateSolidFill(text_argb, &mut tb);
                if !tb.is_null() {
                    let rect = RectF {
                        X: pad_x,
                        Y: pad_y,
                        Width: width as f32 - pad_x * 2.0,
                        Height: height as f32 - pad_y * 2.0,
                    };
                    let _ = GdipDrawString(
                        g,
                        PCWSTR(msg_w.as_ptr()),
                        msg_w.len() as i32,
                        font,
                        &rect,
                        sf,
                        tb as *mut GpBrush,
                    );
                    let _ = GdipDeleteBrush(tb as *mut GpBrush);
                }
            }

            apply_layered_gdip_bitmap(hwnd, bmp, left, top, width, height, 255);
            let _ = GdipDeleteGraphics(g);
        }
        let _ = GdipDisposeImage(bmp as *mut _);
    }

    if !sf.is_null() {
        let _ = GdipDeleteStringFormat(sf);
    }
    if !font.is_null() {
        let _ = GdipDeleteFont(font);
    }
}

unsafe extern "system" fn toast_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_TIMER && wparam.0 == TOAST_TIMER_ID {
        let _ = KillTimer(hwnd, TOAST_TIMER_ID);
        let _ = ShowWindow(hwnd, SW_HIDE);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
