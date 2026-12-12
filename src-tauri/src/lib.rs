mod config;
mod dep_dl;
mod downloader;
mod paths;
mod playlist;

use config::AppConfig;
use downloader::{DownloadManager, DownloadRequest};
use playlist::{PlaylistInfo, VideoMeta};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WindowEvent};

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub portable: bool,
    pub data_dir: String,
    pub bin_dir: String,
    pub dependencies_ready: bool,
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    let (ready, _) = paths::check_dependencies_present();
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        portable: paths::is_portable_mode(),
        data_dir: paths::get_data_dir().to_string_lossy().to_string(),
        bin_dir: paths::get_bin_dir().to_string_lossy().to_string(),
        dependencies_ready: ready,
    }
}

#[tauri::command]
fn get_config() -> AppConfig {
    config::load_config()
}

#[tauri::command]
fn save_config(cfg: AppConfig) -> Result<(), String> {
    config::save_config(&cfg)
}

#[tauri::command]
async fn setup_dependencies(
    app: AppHandle,
    state: State<'_, DownloadManager>,
    update_ytdlp: bool,
) -> Result<(), String> {
    let mgr = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        dep_dl::run_dependency_setup(app, update_ytdlp, mgr).await;
    });
    Ok(())
}

#[tauri::command]
async fn fetch_video_meta(url: String) -> Option<VideoMeta> {
    playlist::fetch_video_meta(url).await
}

#[tauri::command]
fn clean_url(raw: String) -> String {
    playlist::clean_and_extract_url(&raw)
}

#[tauri::command]
fn check_is_playlist(raw: String) -> bool {
    playlist::is_playlist_url(&raw)
}

#[tauri::command]
async fn fetch_playlist(url: String) -> Result<PlaylistInfo, String> {
    playlist::fetch_playlist_info(url).await
}

#[tauri::command]
async fn start_download(
    app: AppHandle,
    state: State<'_, DownloadManager>,
    req: DownloadRequest,
    cfg: AppConfig,
) -> Result<(), String> {
    state.spawn_download(app, req, cfg);
    Ok(())
}

#[tauri::command]
async fn pause_download(state: State<'_, DownloadManager>, id: u64) -> Result<(), String> {
    state.pause_download(id).await
}

#[tauri::command]
async fn stop_download(state: State<'_, DownloadManager>, id: u64) -> Result<(), String> {
    state.stop_download(id).await
}

#[tauri::command]
async fn stop_all_downloads(state: State<'_, DownloadManager>) -> Result<(), String> {
    state.stop_all().await;
    Ok(())
}

#[derive(Serialize)]
pub struct UpdateInfo {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub download_url: String,
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim()
            .trim_start_matches('v')
            .split('.')
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect()
    };
    let l = parse(latest);
    let c = parse(current);
    let len = l.len().max(c.len());
    for i in 0..len {
        let lv = *l.get(i).unwrap_or(&0);
        let cv = *c.get(i).unwrap_or(&0);
        if lv != cv {
            return lv > cv;
        }
    }
    false
}

#[tauri::command]
async fn check_app_update() -> Option<UpdateInfo> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let resp = paths::http_client()
        .get("https://api.github.com/repos/harshverma-25/yt-video-downloader/releases/latest")
        .timeout(std::time::Duration::from_secs(6))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let tag = json.get("tag_name")?.as_str()?.trim_start_matches('v').to_string();
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/harshverma-25/yt-video-downloader/releases/latest")
        .to_string();

    let installer_url = json
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|a| {
                let name = a.get("name")?.as_str()?;
                if name.ends_with("Setup.exe") {
                    a.get("browser_download_url")?.as_str().map(String::from)
                } else {
                    None
                }
            })
        })
        .unwrap_or(html_url);

    Some(UpdateInfo {
        has_update: is_newer_version(&tag, &current),
        current_version: current,
        latest_version: tag,
        download_url: installer_url,
    })
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Invalid URL".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn()
            .map_err(|e| format!("Failed to open URL: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open URL: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open URL: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        std::fs::create_dir_all(p).map_err(|e| format!("Failed to create folder: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open Explorer: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open Finder: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open file manager: {e}"))?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(DownloadManager::default())
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_config,
            save_config,
            setup_dependencies,
            clean_url,
            check_is_playlist,
            fetch_playlist,
            fetch_video_meta,
            start_download,
            pause_download,
            stop_download,
            stop_all_downloads,
            open_folder,
            check_app_update,
            open_url,
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let mgr = window.state::<DownloadManager>().inner().clone();
                tauri::async_runtime::block_on(mgr.stop_all());
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running YT Video Downloader");
}

