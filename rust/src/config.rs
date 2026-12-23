use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use windows::Win32::System::SystemInformation::GetLocalTime;

static LOG_LOCK: Mutex<()> = Mutex::new(());
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SliceConfig {
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub action: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default)]
    pub accent_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LauncherApp {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub args: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon_path: String,
    #[serde(default)]
    pub fallback_glyph: String,
    #[serde(default)]
    pub accent_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppConfig {
    #[serde(default = "default_trigger")]
    pub trigger_mode: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fn_vk_code: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fn_scan_code: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub fn_detected: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub first_run_done: bool,
    #[serde(default)]
    pub auto_start_configured: bool,
    #[serde(default = "default_true")]
    pub show_toasts: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub enable_sounds: bool,
    #[serde(default = "default_true")]
    pub smart_context_slice: bool,
    #[serde(default = "default_true")]
    pub enable_launcher: bool,
    #[serde(default = "default_launcher_apps")]
    pub launcher_apps: Vec<LauncherApp>,
    #[serde(default)]
    pub slices: Vec<SliceConfig>,
}

fn default_trigger() -> String {
    "AltLeftClick".to_string()
}

fn default_theme() -> String {
    "CyberNeon".to_string()
}

fn default_true() -> bool {
    true
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_true(v: &bool) -> bool {
    *v
}

impl AppConfig {
    pub fn active_launcher_apps(&self) -> Vec<LauncherApp> {
        self.launcher_apps
            .iter()
            .filter(|app| {
                let p = app.path.trim();
                if p.is_empty() {
                    return false;
                }
                if p.contains('\\') || p.contains('/') {
                    return Path::new(p).exists();
                }
                true
            })
            .cloned()
            .collect()
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            trigger_mode: default_trigger(),
            fn_vk_code: 0,
            fn_scan_code: 0,
            fn_detected: false,
            first_run_done: true,
            auto_start_configured: false,
            show_toasts: true,
            theme: default_theme(),
            enable_sounds: true,
            smart_context_slice: true,
            enable_launcher: true,
            launcher_apps: default_launcher_apps(),
            slices: default_slices(),
        }
    }
}

fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.exists()).cloned()
}

fn find_latest_discord_exe(local_app: &str) -> Option<PathBuf> {
    let dir = Path::new(local_app).join("Discord");
    let mut best: Option<(String, PathBuf)> = None;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("app-") {
                let candidate = entry.path().join("Discord.exe");
                if candidate.exists() {
                    if best.as_ref().map(|(bn, _)| name > *bn).unwrap_or(true) {
                        best = Some((name, candidate));
                    }
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn push_if_found(
    apps: &mut Vec<LauncherApp>,
    name: &str,
    candidates: &[PathBuf],
    args: &str,
    icon_override: Option<PathBuf>,
    glyph: &str,
    accent: &str,
) {
    if let Some(p) = first_existing(candidates) {
        let path_str = p.to_string_lossy().to_string();
        let icon_str = icon_override
            .map(|ip| ip.to_string_lossy().to_string())
            .unwrap_or_else(|| path_str.clone());
        apps.push(LauncherApp {
            name: name.to_string(),
            path: path_str,
            args: args.to_string(),
            icon_path: icon_str,
            fallback_glyph: glyph.to_string(),
            accent_color: accent.to_string(),
        });
    }
}

pub fn default_launcher_apps() -> Vec<LauncherApp> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let roaming = std::env::var("APPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_default();
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();

    let mut apps = Vec::new();

    push_if_found(
        &mut apps,
        "VS Code",
        &[
            Path::new(&local).join(r"Programs\Microsoft VS Code\Code.exe"),
            Path::new(&pf).join(r"Microsoft VS Code\Code.exe"),
        ],
        "",
        None,
        "\u{E943}",
        "#38BDF8",
    );
    push_if_found(
        &mut apps,
        "Antigravity",
        &[Path::new(&local).join(r"Programs\Antigravity\Antigravity.exe")],
        "",
        None,
        "\u{E99A}",
        "#A78BFA",
    );
    push_if_found(
        &mut apps,
        "Chrome",
        &[
            Path::new(&pf).join(r"Google\Chrome\Application\chrome.exe"),
            Path::new(&pf86).join(r"Google\Chrome\Application\chrome.exe"),
            Path::new(&local).join(r"Google\Chrome\Application\chrome.exe"),
        ],
        "",
        None,
        "\u{E774}",
        "#FBBF24",
    );
    push_if_found(
        &mut apps,
        "Edge",
        &[
            Path::new(&pf86).join(r"Microsoft\Edge\Application\msedge.exe"),
            Path::new(&pf).join(r"Microsoft\Edge\Application\msedge.exe"),
        ],
        "",
        None,
        "\u{EB41}",
        "#60A5FA",
    );
    push_if_found(
        &mut apps,
        "Terminal",
        &[
            Path::new(&local).join(r"Microsoft\WindowsApps\wt.exe"),
            PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
        ],
        "",
        None,
        "\u{E756}",
        "#94A3B8",
    );
    push_if_found(
        &mut apps,
        "Explorer",
        &[PathBuf::from(r"C:\Windows\explorer.exe")],
        "",
        None,
        "\u{E8B7}",
        "#F59E0B",
    );
    push_if_found(
        &mut apps,
        "Zalo",
        &[Path::new(&local).join(r"Programs\Zalo\Zalo.exe")],
        "",
        None,
        "\u{E8BD}",
        "#3B82F6",
    );
    let discord_icon = find_latest_discord_exe(&local);
    push_if_found(
        &mut apps,
        "Discord",
        &[Path::new(&local).join(r"Discord\Update.exe")],
        "--processStart Discord.exe",
        discord_icon,
        "\u{E8BD}",
        "#818CF8",
    );
    push_if_found(
        &mut apps,
        "Telegram",
        &[Path::new(&roaming).join(r"Telegram Desktop\Telegram.exe")],
        "",
        None,
        "\u{E724}",
        "#38BDF8",
    );
    push_if_found(
        &mut apps,
        "Word",
        &[
            Path::new(&pf).join(r"Microsoft Office\root\Office16\WINWORD.EXE"),
            Path::new(&pf86).join(r"Microsoft Office\root\Office16\WINWORD.EXE"),
        ],
        "",
        None,
        "\u{E8A5}",
        "#2563EB",
    );
    push_if_found(
        &mut apps,
        "Excel",
        &[
            Path::new(&pf).join(r"Microsoft Office\root\Office16\EXCEL.EXE"),
            Path::new(&pf86).join(r"Microsoft Office\root\Office16\EXCEL.EXE"),
        ],
        "",
        None,
        "\u{E9F9}",
        "#10B981",
    );
    push_if_found(
        &mut apps,
        "PowerPoint",
        &[
            Path::new(&pf).join(r"Microsoft Office\root\Office16\POWERPNT.EXE"),
            Path::new(&pf86).join(r"Microsoft Office\root\Office16\POWERPNT.EXE"),
        ],
        "",
        None,
        "\u{E8A1}",
        "#F97316",
    );

    if apps.len() < 4 {
        push_if_found(
            &mut apps,
            "Notepad",
            &[PathBuf::from(r"C:\Windows\System32\notepad.exe")],
            "",
            None,
            "\u{E70B}",
            "#64748B",
        );
        push_if_found(
            &mut apps,
            "Task Manager",
            &[PathBuf::from(r"C:\Windows\System32\Taskmgr.exe")],
            "",
            None,
            "\u{E9D9}",
            "#22C55E",
        );
    }

    apps
}

pub fn default_slices() -> Vec<SliceConfig> {
    vec![
        SliceConfig {
            direction: "Top".to_string(),
            label: "Copy Path".to_string(),
            icon: "\u{E8C8}".to_string(),
            action: "copy_path".to_string(),
            command: String::new(),
            accent_color: "#38BDF8".to_string(),
        },
        SliceConfig {
            direction: "Right".to_string(),
            label: "PDF \u{2192} Word".to_string(),
            icon: "\u{E8A5}".to_string(),
            action: "pdf_to_word".to_string(),
            command: String::new(),
            accent_color: "#60A5FA".to_string(),
        },
        SliceConfig {
            direction: "Bottom".to_string(),
            label: "Nén ZIP".to_string(),
            icon: "\u{E8DE}".to_string(),
            action: "compress_zip".to_string(),
            command: String::new(),
            accent_color: "#34D399".to_string(),
        },
        SliceConfig {
            direction: "Left".to_string(),
            label: "Thuộc tính".to_string(),
            icon: "\u{E946}".to_string(),
            action: "properties".to_string(),
            command: String::new(),
            accent_color: "#FBBF24".to_string(),
        },
    ]
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    DATA_DIR
        .get_or_init(|| {
            let dir = exe_dir();
            let cfg_file = dir.join("config.json");
            if cfg_file.is_file() && OpenOptions::new().append(true).open(&cfg_file).is_ok() {
                return dir;
            }
            let probe = dir.join(format!(".miyo_probe_{}", std::process::id()));
            if OpenOptions::new().create_new(true).write(true).open(&probe).is_ok() {
                let _ = fs::remove_file(&probe);
                return dir;
            }
            let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
            let fallback = if !local.is_empty() {
                Path::new(&local).join("MiyoRadial")
            } else {
                std::env::temp_dir().join("MiyoRadial")
            };
            let _ = fs::create_dir_all(&fallback);
            fallback
        })
        .clone()
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn log_path() -> PathBuf {
    data_dir().join("miyo.log")
}

pub fn init_log() {
    let p = log_path();
    if let Ok(meta) = fs::metadata(&p) {
        if meta.len() > 65536 {
            let _ = fs::write(&p, "");
        }
    }
}

pub fn safe_tail(s: &str, max_chars: usize) -> String {
    let total = s.chars().count();
    if total <= max_chars {
        return s.to_string();
    }
    s.chars().skip(total - max_chars).collect()
}

pub fn log_line(msg: &str) {
    let _guard = LOG_LOCK.lock();
    let st = unsafe { GetLocalTime() };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(f, "[{:02}:{:02}:{:02}] [Rust] {}", st.wHour, st.wMinute, st.wSecond, msg);
    }
}

pub fn load_config() -> AppConfig {
    let p = config_path();
    if !p.exists() {
        let cfg = AppConfig::default();
        save_config(&cfg);
        return cfg;
    }
    match fs::read_to_string(&p) {
        Ok(raw) => {
            let trimmed = raw.trim_start_matches('\u{FEFF}');
            match serde_json::from_str::<AppConfig>(trimmed) {
                Ok(mut cfg) => {
                    if cfg.trigger_mode.is_empty() {
                        cfg.trigger_mode = default_trigger();
                    }
                    if cfg.theme.is_empty() {
                        cfg.theme = default_theme();
                    }
                    if cfg.slices.is_empty() {
                        cfg.slices = default_slices();
                    }
                    if cfg.launcher_apps.is_empty() {
                        cfg.launcher_apps = default_launcher_apps();
                    }
                    if cfg.trigger_mode != "FnLeftClick" && cfg.fn_vk_code == 9 {
                        cfg.fn_vk_code = 0;
                        cfg.fn_scan_code = 0;
                        cfg.fn_detected = false;
                    }
                    cfg
                }
                Err(_) => AppConfig::default(),
            }
        }
        Err(_) => AppConfig::default(),
    }
}

pub fn save_config(cfg: &AppConfig) {
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_path(), json);
    }
}

pub fn trigger_display_name(mode: &str) -> &'static str {
    match mode {
        "FnLeftClick" => "Fn + Click trái",
        "AltRightClick" => "Alt + Click phải",
        "CtrlAltLeftClick" => "Ctrl+Alt + Click trái",
        "TildeLeftClick" => "~ + Click trái",
        "MiddleClick" => "Click chuột giữa",
        "XButton1Click" => "Nút hông X1",
        _ => "Alt + Click trái",
    }
}
