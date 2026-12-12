use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;

use crate::paths::{get_config_path, get_default_download_dir};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub current_preset: usize,
    pub current_quality: usize,
    pub path: String,
    pub global_args: String,
    pub update_ytdlp: bool,
    pub max_concurrent: usize,
    pub no_playlist_single: bool,
    pub embed_thumbnail: bool,
    pub embed_subs: bool,
    pub embed_chapters: bool,
    pub sponsorblock: bool,
    #[serde(default = "default_true")]
    pub use_aria2c: bool,
    #[serde(default = "default_true")]
    pub force_ipv4: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            current_preset: 0,
            current_quality: 0,
            path: get_default_download_dir().to_string_lossy().to_string(),
            global_args: String::new(),
            update_ytdlp: true,
            max_concurrent: 2,
            no_playlist_single: true,
            embed_thumbnail: false,
            embed_subs: false,
            embed_chapters: false,
            sponsorblock: false,
            use_aria2c: true,
            force_ipv4: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub general: GeneralConfig,
    pub presets: BTreeMap<String, String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut presets = BTreeMap::new();
        presets.insert(
            "best".to_string(),
            "-f bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b".to_string(),
        );
        presets.insert(
            "mp4".to_string(),
            "-f bv*[vcodec^=avc]+ba[ext=m4a]/b".to_string(),
        );
        presets.insert(
            "mp3".to_string(),
            "--extract-audio --audio-format mp3 --audio-quality 0".to_string(),
        );
        Self {
            general: GeneralConfig::default(),
            presets,
        }
    }
}

pub fn load_config() -> AppConfig {
    let path = get_config_path();
    if let Ok(contents) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = toml::from_str::<AppConfig>(&contents) {
            if cfg.presets.is_empty() {
                cfg.presets = AppConfig::default().presets;
            }
            if cfg.general.path.trim().is_empty() {
                cfg.general.path = get_default_download_dir().to_string_lossy().to_string();
            }
            if cfg.general.max_concurrent == 0 {
                cfg.general.max_concurrent = 3;
            }
            return cfg;
        }
    }
    let default_cfg = AppConfig::default();
    let _ = save_config(&default_cfg);
    default_cfg
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = get_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let toml_str =
        toml::to_string_pretty(cfg).map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(&path, toml_str).map_err(|e| format!("Failed to write config: {e}"))
}

