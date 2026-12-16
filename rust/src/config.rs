use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use windows::Win32::System::SystemInformation::GetLocalTime;

static LOG_LOCK: Mutex<()> = Mutex::new(());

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
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub accent_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppConfig {
    #[serde(default = "default_trigger")]
    pub trigger_mode: String,
    #[serde(default)]
    pub fn_vk_code: u32,
    #[serde(default)]
    pub fn_scan_code: u32,
    #[serde(default)]
    pub fn_detected: bool,
    #[serde(default = "default_true")]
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
            slices: default_slices(),
        }
    }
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

pub fn config_path() -> PathBuf {
    exe_dir().join("config.json")
}

pub fn log_path() -> PathBuf {
    exe_dir().join("miyo.log")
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
