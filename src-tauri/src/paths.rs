use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

#[cfg(target_os = "windows")]
const EXE_EXT: &str = ".exe";
#[cfg(not(target_os = "windows"))]
const EXE_EXT: &str = "";

static SHARED_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static BIN_CACHE: OnceLock<RwLock<HashMap<String, Option<PathBuf>>>> = OnceLock::new();
static PATH_ENV_CACHE: OnceLock<RwLock<Option<String>>> = OnceLock::new();

pub fn http_client() -> &'static reqwest::Client {
    SHARED_HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(300))
            .user_agent(concat!("YT-Video-Downloader/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("failed to build shared HTTP client")
    })
}

pub fn invalidate_bin_cache() {
    if let Some(lock) = BIN_CACHE.get() {
        if let Ok(mut map) = lock.write() {
            map.clear();
        }
    }
    if let Some(lock) = PATH_ENV_CACHE.get() {
        if let Ok(mut cached) = lock.write() {
            *cached = None;
        }
    }
}

pub fn get_app_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn is_portable_mode_in(app_dir: &Path) -> bool {
    app_dir.join("portable.txt").is_file()
}

pub fn is_portable_mode() -> bool {
    is_portable_mode_in(&get_app_dir())
}

pub fn get_local_app_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("yt-video-downloader")
}

pub fn get_legacy_app_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("yt-dlp-gui")
}

pub fn get_data_dir() -> PathBuf {
    let app_dir = get_app_dir();
    if is_portable_mode_in(&app_dir) {
        app_dir.join("data")
    } else {
        get_local_app_data_dir()
    }
}

pub fn get_bin_dir() -> PathBuf {
    get_data_dir().join("bin")
}

/// Strictly isolated binary search directories based on portable vs installed mode.
pub fn get_bin_dirs_for(app_dir: &Path, local_data: &Path, legacy_data: &Path) -> Vec<PathBuf> {
    if is_portable_mode_in(app_dir) {
        let data = app_dir.join("data");
        vec![data.join("bin"), data]
    } else {
        vec![
            local_data.join("bin"),
            local_data.to_path_buf(),
            legacy_data.join("bin"),
            legacy_data.to_path_buf(),
        ]
    }
}

pub fn get_bin_dirs() -> Vec<PathBuf> {
    get_bin_dirs_for(
        &get_app_dir(),
        &get_local_app_data_dir(),
        &get_legacy_app_data_dir(),
    )
}

pub fn exe_name(base: &str) -> String {
    format!("{base}{EXE_EXT}")
}

pub fn find_binary(base: &str) -> Option<PathBuf> {
    let cache = BIN_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = cache.read() {
        if let Some(hit) = guard.get(base) {
            return hit.clone();
        }
    }

    let filename = exe_name(base);
    let found = get_bin_dirs()
        .into_iter()
        .map(|dir| dir.join(&filename))
        .find(|candidate| candidate.is_file());

    if let Ok(mut guard) = cache.write() {
        guard.insert(base.to_string(), found.clone());
    }
    found
}

pub fn get_ytdlp_path() -> PathBuf {
    find_binary("yt-dlp").unwrap_or_else(|| get_bin_dir().join(exe_name("yt-dlp")))
}

pub fn get_ffmpeg_dir() -> Option<PathBuf> {
    find_binary("ffmpeg").and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

pub fn get_aria2c_path() -> Option<PathBuf> {
    find_binary("aria2c")
}

pub fn check_dependencies_present() -> (bool, Vec<String>) {
    let required = ["yt-dlp", "ffmpeg", "ffprobe", "deno"];
    let mut missing = Vec::new();
    for dep in required {
        if find_binary(dep).is_none() {
            missing.push(exe_name(dep));
        }
    }
    (missing.is_empty(), missing)
}

pub fn get_config_path() -> PathBuf {
    get_data_dir().join("config.toml")
}

pub fn get_default_download_dir() -> PathBuf {
    dirs::download_dir().unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Downloads")
    })
}

pub fn build_isolated_path_env() -> String {
    let cache = PATH_ENV_CACHE.get_or_init(|| RwLock::new(None));
    if let Ok(guard) = cache.read() {
        if let Some(ref val) = *guard {
            return val.clone();
        }
    }

    let bin_paths: Vec<String> = get_bin_dirs()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    let existing = env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    let built = if existing.is_empty() {
        bin_paths.join(sep)
    } else {
        format!("{}{sep}{existing}", bin_paths.join(sep))
    };

    if let Ok(mut guard) = cache.write() {
        *guard = Some(built.clone());
    }
    built
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("ytvd_test_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_portable_mode_requires_marker_file() {
        let dir = temp_test_dir("portable_marker");
        assert!(!is_portable_mode_in(&dir));

        // Creating a data/ folder alone must NOT enable portable mode
        fs::create_dir_all(dir.join("data")).unwrap();
        assert!(!is_portable_mode_in(&dir));

        // Creating a directory named portable.txt must NOT enable portable mode
        fs::create_dir_all(dir.join("portable.txt")).unwrap();
        assert!(!is_portable_mode_in(&dir));
        fs::remove_dir_all(dir.join("portable.txt")).unwrap();

        // Creating an actual portable.txt file DOES enable portable mode
        fs::write(dir.join("portable.txt"), "").unwrap();
        assert!(is_portable_mode_in(&dir));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_bin_dirs_isolation() {
        let app_dir = temp_test_dir("isolation_app");
        let local_data = temp_test_dir("isolation_local");
        let legacy_data = temp_test_dir("isolation_legacy");

        // Installed mode: only local_data & legacy_data
        let installed_dirs = get_bin_dirs_for(&app_dir, &local_data, &legacy_data);
        assert!(installed_dirs.iter().all(|d| !d.starts_with(&app_dir)));

        // Portable mode: only app_dir/data
        fs::write(app_dir.join("portable.txt"), "").unwrap();
        let portable_dirs = get_bin_dirs_for(&app_dir, &local_data, &legacy_data);
        assert!(portable_dirs.iter().all(|d| d.starts_with(&app_dir)));
        assert!(portable_dirs.iter().all(|d| !d.starts_with(&local_data)));

        let _ = fs::remove_dir_all(&app_dir);
        let _ = fs::remove_dir_all(&local_data);
        let _ = fs::remove_dir_all(&legacy_data);
    }
}

