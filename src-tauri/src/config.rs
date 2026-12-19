use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;

use std::path::Path;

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
            max_concurrent: 10,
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

pub fn load_config_from(path: &Path) -> AppConfig {
    if path.is_file() {
        match fs::read_to_string(path) {
            Ok(contents) => match toml::from_str::<AppConfig>(&contents) {
                Ok(mut cfg) => {
                    if cfg.presets.is_empty() {
                        cfg.presets = AppConfig::default().presets;
                    }
                    if cfg.general.path.trim().is_empty() {
                        cfg.general.path =
                            get_default_download_dir().to_string_lossy().to_string();
                    }
                    if cfg.general.max_concurrent == 0 {
                        cfg.general.max_concurrent = 10;
                    }
                    return cfg;
                }
                Err(_) => {
                    // Preserve user's broken config before falling back to defaults
                    let backup = path.with_extension("toml.bak");
                    let _ = fs::copy(path, &backup);
                    return AppConfig::default();
                }
            },
            Err(_) => {
                return AppConfig::default();
            }
        }
    }
    let default_cfg = AppConfig::default();
    let _ = save_config_to(path, &default_cfg);
    default_cfg
}

pub fn save_config_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let toml_str =
        toml::to_string_pretty(cfg).map_err(|e| format!("Failed to serialize config: {e}"))?;
    let tmp_path = path.with_extension("toml.tmp");
    fs::write(&tmp_path, toml_str).map_err(|e| format!("Failed to write temp config: {e}"))?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to finalize config write: {e}"));
    }
    Ok(())
}

pub fn load_config() -> AppConfig {
    load_config_from(&get_config_path())
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    save_config_to(&get_config_path(), cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_config_roundtrip_and_backup_on_corrupt() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ytvd_cfg_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.toml");

        let mut cfg = AppConfig::default();
        cfg.general.max_concurrent = 5;
        save_config_to(&cfg_path, &cfg).unwrap();
        let loaded = load_config_from(&cfg_path);
        assert_eq!(loaded.general.max_concurrent, 5);

        // Corrupt file must be backed up and NOT overwritten
        fs::write(&cfg_path, "not valid = [ toml").unwrap();
        let fallback = load_config_from(&cfg_path);
        assert_eq!(fallback.general.max_concurrent, 10);
        assert!(cfg_path.with_extension("toml.bak").is_file());
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), "not valid = [ toml");

        let _ = fs::remove_dir_all(&dir);
    }
}

