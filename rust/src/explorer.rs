use crate::config::log_line;
use std::path::{Path, PathBuf};
use windows::core::{Interface, BSTR, GUID, PWSTR, VARIANT};
use windows::Win32::Foundation::{HWND, MAX_PATH, POINT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider, CLSCTX_INPROC_SERVER,
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern, TreeScope_Children,
    UIA_AutomationIdPropertyId, UIA_DataItemControlTypeId, UIA_ListItemControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_PublicDesktop, IFolderView, IPersistFolder2, IShellBrowser, IShellWindows,
    IWebBrowser2, SHGetKnownFolderPath, SHGetPathFromIDListW, SID_STopLevelBrowser, ShellWindows,
    KNOWN_FOLDER_FLAG,
};
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetClassNameW, GetParent, GA_ROOT};

pub fn get_class_name(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

pub fn is_explorer_file_view(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let cls = get_class_name(hwnd);
    if cls != "DirectUIHWND" && cls != "SysListView32" {
        return false;
    }

    let mut has_def_view = false;
    let mut cur = hwnd;
    for _ in 0..3 {
        cur = unsafe { GetParent(cur) }.unwrap_or_default();
        if cur.0.is_null() {
            break;
        }
        if get_class_name(cur) == "SHELLDLL_DefView" {
            has_def_view = true;
            break;
        }
    }
    if !has_def_view {
        return false;
    }

    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let root_cls = get_class_name(root);
    matches!(
        root_cls.as_str(),
        "CabinetWClass" | "ExploreWClass" | "Progman" | "WorkerW"
    )
}

pub fn warmup() {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        if let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            if let Ok(root) = uia.GetRootElement() {
                let _ = root.CurrentClassName();
            }
        }
        let _ = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_LOCAL_SERVER);
        if did_init {
            CoUninitialize();
        }
    }
    log_line("Warmup completed");
}

pub fn resolve_file_at_point(phys_x: i32, phys_y: i32, clicked_hwnd: HWND) -> Option<String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let res = resolve_inner(phys_x, phys_y, clicked_hwnd);
        if did_init {
            CoUninitialize();
        }
        res
    }
}

unsafe fn resolve_inner(phys_x: i32, phys_y: i32, clicked_hwnd: HWND) -> Option<String> {
    let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let el = uia.ElementFromPoint(POINT { x: phys_x, y: phys_y }).ok()?;
    let list_item = find_list_item_ancestor(&uia, el)?;

    let mut item_name = list_item
        .CurrentName()
        .map(|b| b.to_string())
        .unwrap_or_default();
    if item_name.is_empty() {
        item_name = get_child_text(&uia, &list_item, "System.ItemNameDisplay").unwrap_or_default();
    }

    if !item_name.is_empty() {
        let root_hwnd = GetAncestor(clicked_hwnd, GA_ROOT);
        let root_cls = get_class_name(root_hwnd);
        if root_cls == "Progman" || root_cls == "WorkerW" {
            if let Some(found) = resolve_on_desktop(&item_name) {
                return Some(found);
            }
        } else if root_cls == "CabinetWClass" || root_cls == "ExploreWClass" {
            if let Some(found) = resolve_in_explorer(root_hwnd, clicked_hwnd, &item_name) {
                return Some(found);
            }
        }
    }

    if let Some(item_path) = get_child_text(&uia, &list_item, "System.ItemPathDisplay") {
        if !item_path.is_empty() && Path::new(&item_path).exists() {
            return Some(item_path);
        }
    }

    None
}

unsafe fn find_list_item_ancestor(uia: &IUIAutomation, el: IUIAutomationElement) -> Option<IUIAutomationElement> {
    let walker = uia.ControlViewWalker().ok()?;
    let mut cur = Some(el);
    for _ in 0..8 {
        let node = cur?;
        if let Ok(ct) = node.CurrentControlType() {
            if ct == UIA_ListItemControlTypeId || ct == UIA_DataItemControlTypeId {
                return Some(node);
            }
        }
        cur = walker.GetParentElement(&node).ok();
    }
    None
}

unsafe fn get_child_text(uia: &IUIAutomation, parent: &IUIAutomationElement, auto_id: &str) -> Option<String> {
    let val = VARIANT::from(BSTR::from(auto_id));
    let cond = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &val).ok()?;
    let child = parent.FindFirst(TreeScope_Children, &cond).ok()?;
    if let Ok(unk) = child.GetCurrentPattern(UIA_ValuePatternId) {
        if let Ok(vp) = unk.cast::<IUIAutomationValuePattern>() {
            if let Ok(v) = vp.CurrentValue() {
                let s = v.to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }
    child.CurrentName().ok().map(|b| b.to_string())
}

unsafe fn known_folder_path(folder_id: &GUID) -> Option<PathBuf> {
    let raw: PWSTR = SHGetKnownFolderPath(folder_id, KNOWN_FOLDER_FLAG(0), None).ok()?;
    if raw.0.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *raw.0.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(raw.0, len));
    CoTaskMemFree(Some(raw.0 as *const _));
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn resolve_on_desktop(item_name: &str) -> Option<String> {
    // Handles OneDrive-redirected Desktop (e.g. C:\Users\<user>\OneDrive\Desktop) directly!
    if let Some(desktop) = unsafe { known_folder_path(&FOLDERID_Desktop) } {
        if let Some(f) = match_in_directory(&desktop, item_name) {
            return Some(f);
        }
    }
    if let Some(pub_desktop) = unsafe { known_folder_path(&FOLDERID_PublicDesktop) } {
        if let Some(f) = match_in_directory(&pub_desktop, item_name) {
            return Some(f);
        }
    }
    let user_profile = std::env::var("USERPROFILE").unwrap_or_default();
    let user_desktop = Path::new(&user_profile).join("Desktop");
    if let Some(f) = match_in_directory(&user_desktop, item_name) {
        return Some(f);
    }
    if let Ok(onedrive) = std::env::var("OneDrive") {
        let od_desktop = Path::new(&onedrive).join("Desktop");
        if let Some(f) = match_in_directory(&od_desktop, item_name) {
            return Some(f);
        }
    }
    let pub_desktop = PathBuf::from(r"C:\Users\Public\Desktop");
    match_in_directory(&pub_desktop, item_name)
}

unsafe fn resolve_in_explorer(root_hwnd: HWND, clicked_hwnd: HWND, item_name: &str) -> Option<String> {
    let clicked_tab = find_ancestor_by_class(clicked_hwnd, "ShellTabWindowClass");
    let shell_windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
    let count = shell_windows.Count().ok()?;

    let mut fallback_folder: Option<PathBuf> = None;

    for i in 0..count {
        let var_idx = VARIANT::from(i);
        let Ok(disp) = shell_windows.Item(&var_idx) else {
            continue;
        };
        let Ok(wb) = disp.cast::<IWebBrowser2>() else {
            continue;
        };
        let Ok(hwnd_val) = wb.HWND() else {
            continue;
        };
        let win_hwnd = HWND(hwnd_val.0 as *mut std::ffi::c_void);
        if win_hwnd != root_hwnd {
            continue;
        }

        let Ok(sp) = wb.cast::<IServiceProvider>() else {
            continue;
        };
        let Ok(browser) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser as *const GUID) else {
            continue;
        };

        let mut is_exact = clicked_tab.0.is_null();
        if !clicked_tab.0.is_null() {
            if let Ok(tab_hwnd) = browser.GetWindow() {
                if tab_hwnd == clicked_tab {
                    is_exact = true;
                }
            }
        }

        if let Some(folder_path) = get_folder_path_from_browser(&browser) {
            if is_exact {
                if let Some(found) = match_in_directory(&folder_path, item_name) {
                    return Some(found);
                }
            } else if fallback_folder.is_none() {
                fallback_folder = Some(folder_path);
            }
        }
    }

    if let Some(dir) = fallback_folder {
        return match_in_directory(&dir, item_name);
    }
    None
}

unsafe fn get_folder_path_from_browser(browser: &IShellBrowser) -> Option<PathBuf> {
    let view = browser.QueryActiveShellView().ok()?;
    let fv: IFolderView = view.cast().ok()?;
    let pf: IPersistFolder2 = fv.GetFolder().ok()?;
    let pidl: *mut ITEMIDLIST = pf.GetCurFolder().ok()?;
    if pidl.is_null() {
        return None;
    }
    let mut buf = [0u16; MAX_PATH as usize];
    let ok = SHGetPathFromIDListW(pidl, &mut buf).as_bool();
    CoTaskMemFree(Some(pidl as *const _));
    if !ok {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path_str = String::from_utf16_lossy(&buf[..end]);
    if path_str.is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

unsafe fn find_ancestor_by_class(hwnd: HWND, target: &str) -> HWND {
    let mut cur = hwnd;
    for _ in 0..10 {
        if cur.0.is_null() {
            break;
        }
        if get_class_name(cur) == target {
            return cur;
        }
        cur = GetParent(cur).unwrap_or_default();
    }
    HWND::default()
}

fn match_in_directory(dir: &Path, item_name: &str) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    let exact = dir.join(item_name);
    if exact.exists() {
        return Some(exact.to_string_lossy().to_string());
    }
    let lnk = dir.join(format!("{}.lnk", item_name));
    if lnk.exists() {
        return Some(lnk.to_string_lossy().to_string());
    }
    let url = dir.join(format!("{}.url", item_name));
    if url.exists() {
        return Some(url.to_string_lossy().to_string());
    }

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                if stem.eq_ignore_ascii_case(item_name) {
                    return Some(path.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}
