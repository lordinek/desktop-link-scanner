use serde_json::{Value, json};
use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("DesktopLinkScanner");
    let _ = std::fs::create_dir_all(&d);
    d
}

#[derive(Clone)]
pub struct Config {
    pub mode: String, // "hover" | "hotkey" | "both"
    pub hotkey: String,
    pub hover_ms: u64,
    pub threshold: u64,
    pub hide_ms: u64,
    pub compact: bool,
    pub api_key: String,
    raw: Value,
}

impl Config {
    pub fn load() -> Config {
        let raw: Value = std::fs::read_to_string(data_dir().join("config.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({}));
        let s = |k: &str, d: &str| raw.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string();
        let n = |k: &str, d: u64| raw.get(k).and_then(|v| v.as_u64()).unwrap_or(d);
        let mode = match s("mode", "both").as_str() {
            "ikisi" => "both".to_string(),
            "tus" => "hotkey".to_string(),
            m => m.to_string(),
        };
        Config {
            mode,
            hotkey: s("hotkey", "ctrl+alt+l"),
            hover_ms: n("hover_ms", 700),
            threshold: n("threshold", 2),
            hide_ms: n("hide_ms", 6000),
            compact: raw.get("compact").and_then(|v| v.as_bool()).unwrap_or(false),
            api_key: s("api_key", "").trim().to_string(),
            raw,
        }
    }

    pub fn save(&self) {
        let mut v = self.raw.clone();
        v["mode"] = json!(self.mode);
        v["hotkey"] = json!(self.hotkey);
        v["compact"] = json!(self.compact);
        v["api_key"] = json!(self.api_key);
        let _ = std::fs::write(data_dir().join("config.json"), serde_json::to_string_pretty(&v).unwrap_or_default());
    }
}
