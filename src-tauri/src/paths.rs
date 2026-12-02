use std::env;
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
const EXE_EXT: &str = ".exe";
#[cfg(not(target_os = "windows"))]
const EXE_EXT: &str = "";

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
    let filename = exe_name(base);
    for dir in get_bin_dirs() {
        let candidate = dir.join(&filename);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn get_ytdlp_path() -> PathBuf {
    find_binary("yt-dlp").unwrap_or_else(|| get_bin_dir().join(exe_name("yt-dlp")))
}

pub fn get_ffmpeg_dir() -> Option<PathBuf> {
    find_binary("ffmpeg").and_then(|p| p.parent().map(|d| d.to_path_buf()))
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
    let bin_paths: Vec<String> = get_bin_dirs()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    let existing = env::var("PATH").unwrap_or_default();
    if existing.is_empty() {
        bin_paths.join(";")
    } else {
        let sep = if cfg!(windows) { ";" } else { ":" };
        format!("{}{sep}{existing}", bin_paths.join(sep))
    }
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

