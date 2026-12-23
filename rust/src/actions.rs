use crate::config::{exe_dir, log_line, safe_tail, SliceConfig};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const CF_UNICODETEXT_ID: u32 = 13;

const EMBEDDED_PDF_TO_WORD_PY: &str = include_str!("../../scripts/pdf_to_word.py");
const EMBEDDED_IMAGE_TO_PDF_PY: &str = include_str!("../../scripts/image_to_pdf.py");

static CACHED_PYTHON: OnceLock<String> = OnceLock::new();

pub type ToastFn = fn(&str, u32);

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn resolve_smart_right_slice(default_slice: &SliceConfig, target_path: &str, smart_enabled: bool) -> SliceConfig {
    if !smart_enabled || target_path.is_empty() {
        return default_slice.clone();
    }

    let p = Path::new(target_path);
    if p.is_dir() {
        return SliceConfig {
            direction: "Right".to_string(),
            label: "Terminal".to_string(),
            icon: "\u{E756}".to_string(),
            action: "open_terminal".to_string(),
            command: String::new(),
            accent_color: "#A78BFA".to_string(),
        };
    }

    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "pdf" => SliceConfig {
            direction: "Right".to_string(),
            label: "PDF \u{2192} Word".to_string(),
            icon: "\u{E8A5}".to_string(),
            action: "pdf_to_word".to_string(),
            command: String::new(),
            accent_color: "#60A5FA".to_string(),
        },
        "zip" => SliceConfig {
            direction: "Right".to_string(),
            label: "Giải nén".to_string(),
            icon: "\u{E8B7}".to_string(),
            action: "extract_zip".to_string(),
            command: String::new(),
            accent_color: "#34D399".to_string(),
        },
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => SliceConfig {
            direction: "Right".to_string(),
            label: "Ảnh \u{2192} PDF".to_string(),
            icon: "\u{EB9F}".to_string(),
            action: "image_to_pdf".to_string(),
            command: String::new(),
            accent_color: "#F472B6".to_string(),
        },
        "txt" | "py" | "cs" | "rs" | "toml" | "js" | "ts" | "jsx" | "tsx" | "json" | "html" | "css" | "md"
        | "xml" | "csv" | "log" | "svg" | "yaml" | "yml" | "ini" | "bat" | "ps1" | "sh" | "c" | "cpp" | "h"
        | "java" | "go" => SliceConfig {
            direction: "Right".to_string(),
            label: "VS Code".to_string(),
            icon: "\u{E943}".to_string(),
            action: "open_vscode".to_string(),
            command: String::new(),
            accent_color: "#38BDF8".to_string(),
        },
        "htm" | "url" => SliceConfig {
            direction: "Right".to_string(),
            label: "Trình duyệt".to_string(),
            icon: "\u{E774}".to_string(),
            action: "open_default".to_string(),
            command: String::new(),
            accent_color: "#38BDF8".to_string(),
        },
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "mp4" | "mkv" | "avi" | "mov" | "webm" => SliceConfig {
            direction: "Right".to_string(),
            label: "Phát ngay".to_string(),
            icon: "\u{E768}".to_string(),
            action: "open_default".to_string(),
            command: String::new(),
            accent_color: "#F472B6".to_string(),
        },
        "exe" | "msi" | "lnk" => SliceConfig {
            direction: "Right".to_string(),
            label: "Mở nhanh".to_string(),
            icon: "\u{E768}".to_string(),
            action: "open_default".to_string(),
            command: String::new(),
            accent_color: "#34D399".to_string(),
        },
        "docx" | "doc" | "xlsx" | "xls" | "pptx" | "ppt" => SliceConfig {
            direction: "Right".to_string(),
            label: "Nhân bản".to_string(),
            icon: "\u{E8C8}".to_string(),
            action: "duplicate_file".to_string(),
            command: String::new(),
            accent_color: "#FB923C".to_string(),
        },
        _ => default_slice.clone(),
    }
}

pub fn execute_action(slice: &SliceConfig, target_path: &str, show_toasts: bool, notify: ToastFn) {
    if target_path.is_empty() {
        return;
    }
    let action = slice.action.trim().to_ascii_lowercase();
    let file_name = Path::new(target_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(target_path)
        .to_string();

    let toast = move |msg: &str, ms: u32| {
        if show_toasts {
            notify(msg, ms);
        }
    };

    match action.as_str() {
        "copy_path" => {
            if let Err(e) = copy_to_clipboard(target_path) {
                toast(&format!("Lỗi copy: {}", e), 2600);
            } else {
                toast(&format!("Đã copy đường dẫn: {}", file_name), 2000);
            }
        }
        "copy_filename" => {
            if let Err(e) = copy_to_clipboard(&file_name) {
                toast(&format!("Lỗi copy: {}", e), 2600);
            } else {
                toast(&format!("Đã copy tên: {}", file_name), 2000);
            }
        }
        "open_default" => {
            open_default(target_path);
            toast(&format!("Đang mở: {}", file_name), 2000);
        }
        "reveal_folder" => {
            reveal_in_explorer(target_path);
            toast("Đã mở thư mục chứa file", 2000);
        }
        "open_vscode" => {
            open_in_vscode(target_path);
            toast("Đang mở bằng VS Code...", 2000);
        }
        "open_terminal" => {
            open_terminal(target_path);
            toast("Đã mở Terminal", 2000);
        }
        "properties" => {
            show_properties(target_path);
        }
        "compress_zip" => {
            let p = target_path.to_string();
            toast(&format!("Đang nén ZIP: {}...", file_name), 10000);
            spawn_guarded("compress_zip", toast, move || match create_zip_archive(&p) {
                Ok(out) => {
                    let out_name = Path::new(&out).file_name().and_then(|n| n.to_str()).unwrap_or("archive.zip");
                    toast(&format!("Đã nén xong: {}", out_name), 2600);
                }
                Err(e) => toast(&format!("Lỗi nén ZIP: {}", e), 3200),
            });
        }
        "extract_zip" => {
            let p = target_path.to_string();
            toast(&format!("Đang giải nén: {}...", file_name), 10000);
            spawn_guarded("extract_zip", toast, move || match extract_zip_archive(&p) {
                Ok(out) => {
                    let out_name = Path::new(&out).file_name().and_then(|n| n.to_str()).unwrap_or("extracted");
                    toast(&format!("Đã giải nén vào: {}", out_name), 3000);
                }
                Err(e) => toast(&format!("Lỗi giải nén: {}", e), 3200),
            });
        }
        "duplicate_file" => {
            let p = target_path.to_string();
            spawn_guarded("duplicate_file", toast, move || match duplicate_file(&p) {
                Ok(out) => {
                    let out_name = Path::new(&out).file_name().and_then(|n| n.to_str()).unwrap_or("copy");
                    toast(&format!("Đã nhân bản: {}", out_name), 2600);
                }
                Err(e) => toast(&format!("Lỗi nhân bản: {}", e), 3000),
            });
        }
        "pdf_to_word" => {
            let is_pdf = Path::new(target_path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false);
            if !is_pdf || !Path::new(target_path).is_file() {
                toast("Chỉ hỗ trợ chuyển file .pdf sang Word!", 2600);
                return;
            }
            let p = target_path.to_string();
            toast(&format!("Đang chuyển PDF → Word: {}...", file_name), 15000);
            spawn_guarded("pdf_to_word", toast, move || match convert_pdf_to_word(&p) {
                Ok(out) => {
                    let out_name = Path::new(&out).file_name().and_then(|n| n.to_str()).unwrap_or("output.docx");
                    toast(&format!("Đã chuyển xong: {}", out_name), 3200);
                }
                Err(e) => {
                    log_line(&format!("ConvertPdfToWord error: {}", e));
                    toast(&format!("Lỗi chuyển PDF → Word: {}", e), 3500);
                }
            });
        }
        "image_to_pdf" => {
            let p = target_path.to_string();
            toast(&format!("Đang chuyển Ảnh → PDF: {}...", file_name), 10000);
            spawn_guarded("image_to_pdf", toast, move || match convert_image_to_pdf(&p) {
                Ok(out) => {
                    let out_name = Path::new(&out).file_name().and_then(|n| n.to_str()).unwrap_or("output.pdf");
                    toast(&format!("Đã tạo PDF: {}", out_name), 3000);
                }
                Err(e) => {
                    log_line(&format!("ConvertImageToPdf error: {}", e));
                    toast(&format!("Lỗi chuyển Ảnh → PDF: {}", e), 3500);
                }
            });
        }
        "custom_command" if !slice.command.is_empty() => {
            let dir = if Path::new(target_path).is_dir() {
                target_path.to_string()
            } else {
                Path::new(target_path)
                    .parent()
                    .and_then(|d| d.to_str())
                    .unwrap_or("")
                    .to_string()
            };
            let cmd_str = slice
                .command
                .replace("{path}", target_path)
                .replace("{dir}", &dir)
                .replace("{name}", &file_name);
            let _ = Command::new("cmd.exe")
                .args(["/c", &cmd_str])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
            toast("Đã chạy lệnh tùy chỉnh", 2000);
        }
        _ => {}
    }
}

fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let wide = to_wide_null(text);
    let byte_len = wide.len() * 2;
    unsafe {
        OpenClipboard(None).map_err(|e| format!("{}", e))?;
        let _ = EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len).map_err(|e| {
            let _ = CloseClipboard();
            format!("{}", e)
        })?;
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return Err("GlobalLock failed".to_string());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, byte_len);
        let _ = GlobalUnlock(hmem);
        let res = SetClipboardData(CF_UNICODETEXT_ID, HANDLE(hmem.0));
        let _ = CloseClipboard();
        res.map_err(|e| format!("{}", e))?;
    }
    Ok(())
}

fn open_in_vscode(target_path: &str) {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let prog = std::env::var("ProgramFiles").unwrap_or_default();
    let c1 = Path::new(&local).join(r"Programs\Microsoft VS Code\Code.exe");
    let c2 = Path::new(&prog).join(r"Microsoft VS Code\Code.exe");
    if c1.exists() {
        let _ = Command::new(c1).arg(target_path).spawn();
        return;
    }
    if c2.exists() {
        let _ = Command::new(c2).arg(target_path).spawn();
        return;
    }
    let _ = Command::new("cmd.exe")
        .args(["/c", "code", target_path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn open_terminal(target_path: &str) {
    let p = Path::new(target_path);
    let dir = if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(|d| d.to_path_buf()).unwrap_or_else(exe_dir)
    };
    let dir_str = dir.to_string_lossy().to_string();
    if Command::new("wt.exe").args(["-d", &dir_str]).spawn().is_err() {
        let _ = Command::new("powershell.exe").current_dir(dir).spawn();
    }
}

fn show_properties(target_path: &str) {
    let verb = to_wide_null("properties");
    let file = to_wide_null(target_path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOW.0,
        ..Default::default()
    };
    unsafe {
        let _ = ShellExecuteExW(&mut info);
    }
}

fn open_default(target_path: &str) {
    let verb = to_wide_null("open");
    let file = to_wide_null(target_path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOW.0,
        ..Default::default()
    };
    unsafe {
        let _ = ShellExecuteExW(&mut info);
    }
}

fn reveal_in_explorer(target_path: &str) {
    let _ = Command::new("explorer.exe")
        .arg(format!("/select,\"{}\"", target_path))
        .spawn();
}

pub fn launch_app(name: &str, path: &str, args: &str, show_toasts: bool, notify: ToastFn) {
    let trimmed_path = path.trim();
    if trimmed_path.is_empty() {
        if show_toasts {
            notify(&format!("Chưa cấu hình đường dẫn cho {}", name), 2600);
        }
        return;
    }

    let trimmed_args = args.trim();
    let res = if trimmed_args.is_empty() {
        let verb = to_wide_null("open");
        let file = to_wide_null(trimmed_path);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            nShow: SW_SHOW.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut info) }.map_err(|e| format!("{}", e))
    } else {
        let verb = to_wide_null("open");
        let file = to_wide_null(trimmed_path);
        let params = to_wide_null(trimmed_args);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_SHOW.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut info) }.map_err(|e| format!("{}", e))
    };

    match res {
        Ok(()) => {
            if show_toasts {
                notify(&format!("Đang mở {}...", name), 1800);
            }
        }
        Err(e) => {
            log_line(&format!("launch_app failed for {} ({}): {}", name, trimmed_path, e));
            if show_toasts {
                notify(&format!("Không mở được {}: {}", name, e), 3000);
            }
        }
    }
}

pub fn create_zip_archive(target_path: &str) -> Result<String, String> {
    let src = Path::new(target_path);
    if !src.exists() {
        return Err("Không tìm thấy file hoặc thư mục.".to_string());
    }
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let base_name = if src.is_dir() {
        src.file_name().and_then(|n| n.to_str()).unwrap_or("archive")
    } else {
        src.file_stem().and_then(|n| n.to_str()).unwrap_or("archive")
    };

    let mut out_zip = parent.join(format!("{}.zip", base_name));
    let mut idx = 2usize;
    while out_zip.exists() {
        out_zip = parent.join(format!("{} ({}).zip", base_name, idx));
        idx += 1;
    }

    let file = File::create(&out_zip).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    if src.is_file() {
        let name = src.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        let mut f = File::open(src).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        zip.write_all(&buf).map_err(|e| e.to_string())?;
    } else {
        let root_name = src.file_name().and_then(|n| n.to_str()).unwrap_or("folder");
        add_dir_to_zip(&mut zip, src, src, root_name, opts)?;
    }

    zip.finish().map_err(|e| e.to_string())?;
    Ok(out_zip.to_string_lossy().to_string())
}

fn add_dir_to_zip(
    zip: &mut ZipWriter<File>,
    root: &Path,
    cur: &Path,
    prefix: &str,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    let entries = fs::read_dir(cur).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let rel = path.strip_prefix(root).map_err(|e| e.to_string())?;
        let zip_name = format!("{}/{}", prefix, rel.to_string_lossy().replace('\\', "/"));
        if path.is_dir() {
            let _ = zip.add_directory(&zip_name, opts);
            add_dir_to_zip(zip, root, &path, prefix, opts)?;
        } else {
            zip.start_file(&zip_name, opts).map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            zip.write_all(&buf).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn extract_zip_archive(zip_path: &str) -> Result<String, String> {
    let src = Path::new(zip_path);
    if !src.is_file() {
        return Err("Không tìm thấy file ZIP.".to_string());
    }
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let base_name = src.file_stem().and_then(|n| n.to_str()).unwrap_or("extracted");

    let mut out_dir = parent.join(base_name);
    let mut idx = 2usize;
    while out_dir.exists() {
        out_dir = parent.join(format!("{} ({})", base_name, idx));
        idx += 1;
    }
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;

    let f = File::open(src).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let out_path = out_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(p) = out_path.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut out_f = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_f).map_err(|e| e.to_string())?;
        }
    }
    Ok(out_dir.to_string_lossy().to_string())
}

pub fn duplicate_file(src_path: &str) -> Result<String, String> {
    let src = Path::new(src_path);
    if !src.is_file() {
        return Err("Không tìm thấy file.".to_string());
    }
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let stem = src.file_stem().and_then(|n| n.to_str()).unwrap_or("file");
    let ext = src.extension().and_then(|e| e.to_str()).map(|e| format!(".{}", e)).unwrap_or_default();

    let mut dest = parent.join(format!("{} - Copy{}", stem, ext));
    let mut idx = 2usize;
    while dest.exists() {
        dest = parent.join(format!("{} - Copy ({}){}", stem, idx, ext));
        idx += 1;
    }
    fs::copy(src, &dest).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().to_string())
}

fn resolve_python_exe() -> &'static str {
    CACHED_PYTHON
        .get_or_init(|| {
            let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
            let candidates = [
                Path::new(&local).join(r"Python\pythoncore-3.14-64\python.exe"),
                Path::new(&local).join(r"Programs\Python\Python314\python.exe"),
                Path::new(&local).join(r"Programs\Python\Python313\python.exe"),
                Path::new(&local).join(r"Programs\Python\Python312\python.exe"),
            ];
            for c in &candidates {
                if c.exists() {
                    return c.to_string_lossy().to_string();
                }
            }
            if let Ok(out) = Command::new("py.exe")
                .args(["-c", "import sys; print(sys.executable)"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path.is_empty() && Path::new(&path).exists() {
                    return path;
                }
            }
            if let Ok(out) = Command::new("python.exe")
                .args(["-c", "import sys; print(sys.executable)"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path.is_empty()
                    && !path.to_ascii_lowercase().ends_with(r"windowsapps\python.exe")
                    && Path::new(&path).exists()
                {
                    return path;
                }
            }
            "python.exe".to_string()
        })
        .as_str()
}

fn ensure_script_path(file_name: &str, embedded_src: &str) -> Result<PathBuf, String> {
    let local = exe_dir().join("scripts").join(file_name);
    if local.is_file() {
        return Ok(local);
    }

    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let cache_dir = if !local_app.is_empty() {
        Path::new(&local_app).join("MiyoRadial").join("scripts")
    } else {
        std::env::temp_dir().join("MiyoRadial").join("scripts")
    };
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Không tạo được thư mục tạm cho script: {}", e))?;

    let out = cache_dir.join(file_name);
    let needs_write = match fs::read_to_string(&out) {
        Ok(existing) => existing != embedded_src,
        Err(_) => true,
    };
    if needs_write {
        fs::write(&out, embedded_src)
            .map_err(|e| format!("Không giải nén được script {}: {}", file_name, e))?;
    }
    Ok(out)
}

pub fn convert_pdf_to_word(pdf_path: &str) -> Result<String, String> {
    let src = Path::new(pdf_path);
    if !src.is_file() {
        return Err("Không tìm thấy file PDF.".to_string());
    }
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let base_name = src.file_stem().and_then(|n| n.to_str()).unwrap_or("converted");
    let mut out_docx = dir.join(format!("{}.docx", base_name));
    let mut idx = 2usize;
    while out_docx.exists() {
        out_docx = dir.join(format!("{} ({}).docx", base_name, idx));
        idx += 1;
    }

    let script = ensure_script_path("pdf_to_word.py", EMBEDDED_PDF_TO_WORD_PY)?;

    run_python_script(&script, pdf_path, &out_docx)?;
    Ok(out_docx.to_string_lossy().to_string())
}

pub fn convert_image_to_pdf(image_path: &str) -> Result<String, String> {
    let src = Path::new(image_path);
    if !src.is_file() {
        return Err("Không tìm thấy file ảnh.".to_string());
    }
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let base_name = src.file_stem().and_then(|n| n.to_str()).unwrap_or("image");
    let mut out_pdf = dir.join(format!("{}.pdf", base_name));
    let mut idx = 2usize;
    while out_pdf.exists() {
        out_pdf = dir.join(format!("{} ({}).pdf", base_name, idx));
        idx += 1;
    }

    let script = ensure_script_path("image_to_pdf.py", EMBEDDED_IMAGE_TO_PDF_PY)?;

    run_python_script(&script, image_path, &out_pdf)?;
    Ok(out_pdf.to_string_lossy().to_string())
}

fn spawn_guarded<F, T>(label: &'static str, toast: T, f: F)
where
    F: FnOnce() + Send + 'static + std::panic::UnwindSafe,
    T: Fn(&str, u32) + Send + 'static,
{
    std::thread::spawn(move || {
        if let Err(payload) = std::panic::catch_unwind(f) {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic".to_string()
            };
            log_line(&format!("Worker panic in {}: {}", label, msg));
            toast("Có lỗi nội bộ xảy ra, xem miyo.log để biết chi tiết.", 3200);
        }
    });
}

fn run_python_script(script: &PathBuf, input_path: &str, output_path: &PathBuf) -> Result<(), String> {
    let py = resolve_python_exe();
    let out_str = output_path.to_string_lossy().to_string();
    let script_str = script.to_string_lossy().to_string();
    let mut child = Command::new(py)
        .args(["-O", "-W", "ignore", &script_str, input_path, &out_str])
        .env("PYTHONIOENCODING", "utf-8")
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "Chưa cài Python trên máy này (cần Python + pdf2docx/Pillow cho tính năng PDF/Ảnh).".to_string()
            } else {
                format!("Không thể chạy Python: {}", e)
            }
        })?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        if let Some(mut s) = stdout_pipe {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
        }
    });
    let err_handle = std::thread::spawn(move || -> String {
        if let Some(mut s) = stderr_pipe {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).trim().to_string()
        } else {
            String::new()
        }
    });

    let start = std::time::Instant::now();
    let timeout = std::time::Duration::from_secs(180);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_handle.join();
                    let _ = err_handle.join();
                    return Err("Quá thời gian xử lý (180 giây).".to_string());
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("Lỗi theo dõi tiến trình: {}", e));
            }
        }
    };

    let _ = out_handle.join();
    let err = err_handle.join().unwrap_or_default();

    if !status.success() || !output_path.exists() {
        return Err(if err.is_empty() {
            "Chuyển đổi thất bại.".to_string()
        } else {
            safe_tail(&err, 200)
        });
    }
    Ok(())
}
