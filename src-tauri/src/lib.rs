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
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let mgr = window.state::<DownloadManager>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    mgr.stop_all().await;
                });
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running YT Video Downloader");
}

