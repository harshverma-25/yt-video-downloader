use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::config::AppConfig;
use crate::paths::{build_isolated_path_env, get_ffmpeg_dir, get_ytdlp_path};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadRequest {
    pub id: u64,
    pub link: String,
    pub path: String,
    pub preset: String,
    pub quality: String,
    pub is_single_tab: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgressEvent {
    pub id: u64,
    pub status: String,
    pub size: String,
    pub progress: String,
    pub speed: String,
    pub eta: String,
    pub title: String,
    pub error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StopReason {
    None,
    Paused,
    Cancelled,
}

struct ActiveJob {
    pid: Option<u32>,
    stop_reason: StopReason,
}

#[derive(Clone, Default)]
pub struct DownloadManager {
    jobs: Arc<Mutex<HashMap<u64, ActiveJob>>>,
}

impl DownloadManager {
    pub async fn active_count(&self) -> usize {
        self.jobs.lock().await.len()
    }

    pub async fn pause_download(&self, id: u64) -> Result<(), String> {
        self.halt_download(id, StopReason::Paused).await
    }

    pub async fn stop_download(&self, id: u64) -> Result<(), String> {
        self.halt_download(id, StopReason::Cancelled).await
    }

    async fn halt_download(&self, id: u64, reason: StopReason) -> Result<(), String> {
        let pid = {
            let mut guard = self.jobs.lock().await;
            if let Some(job) = guard.get_mut(&id) {
                job.stop_reason = reason;
                job.pid
            } else {
                None
            }
        };

        if let Some(pid) = pid {
            kill_process_tree(pid).await;
        }
        Ok(())
    }

    pub async fn stop_all(&self) {
        let pids: Vec<u32> = {
            let mut guard = self.jobs.lock().await;
            let mut list = Vec::new();
            for job in guard.values_mut() {
                job.stop_reason = StopReason::Cancelled;
                if let Some(pid) = job.pid {
                    list.push(pid);
                }
            }
            list
        };
        for pid in pids {
            kill_process_tree(pid).await;
        }
    }

    pub fn spawn_download(&self, app: AppHandle, req: DownloadRequest, cfg: AppConfig) {
        let jobs = self.jobs.clone();
        tauri::async_runtime::spawn(async move {
            run_download_task(app, jobs, req, cfg).await;
        });
    }
}

async fn kill_process_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status().await;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .await;
    }
}

fn split_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quote: Option<char> = None;

    for ch in raw.chars() {
        match (in_quote, ch) {
            (Some(q), c) if c == q => in_quote = None,
            (Some(_), c) => current.push(c),
            (None, '"' | '\'') => in_quote = Some(ch),
            (None, c) if c.is_whitespace() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            (None, c) => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn build_ytdlp_args(req: &DownloadRequest, cfg: &AppConfig) -> Vec<String> {
    let mut args = vec![
        "--newline".to_string(),
        "--continue".to_string(),
        "--no-simulate".to_string(),
        "--progress".to_string(),
        "--progress-template".to_string(),
        "%(progress.status)s__SEP__%(progress._total_bytes_estimate_str)s__SEP__%(progress._percent_str)s__SEP__%(progress._speed_str)s__SEP__%(progress._eta_str)s__SEP__%(info.title)s".to_string(),
        "-N".to_string(),
        "8".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
        "--buffer-size".to_string(),
        "1024k".to_string(),
        "--http-chunk-size".to_string(),
        "10M".to_string(),
        "--no-mtime".to_string(),
    ];

    if req.is_single_tab && cfg.general.no_playlist_single {
        args.push("--no-playlist".to_string());
    }

    if let Some(ffmpeg_dir) = get_ffmpeg_dir() {
        args.push("--ffmpeg-location".to_string());
        args.push(ffmpeg_dir.to_string_lossy().to_string());
    }

    args.push("-P".to_string());
    args.push(req.path.clone());

    let preset_str = cfg
        .presets
        .get(&req.preset)
        .map(String::as_str)
        .unwrap_or("");
    let preset_args = split_args(preset_str);
    let is_audio = preset_args
        .iter()
        .any(|a| a == "--extract-audio" || a == "-x");
    args.extend(preset_args);

    if !is_audio && !req.quality.is_empty() && req.quality != "Best" && req.quality != "N/A" {
        if let Some(height) = req.quality.split('p').next() {
            let trimmed = height.trim();
            if !trimmed.is_empty() {
                args.push("-S".to_string());
                args.push(format!("res:{trimmed}"));
            }
        }
    }

    if !cfg.general.global_args.trim().is_empty() {
        args.extend(split_args(&cfg.general.global_args));
    }

    if cfg.general.embed_thumbnail {
        args.push("--embed-thumbnail".to_string());
    }
    if cfg.general.embed_subs {
        args.push("--write-subs".to_string());
        args.push("--embed-subs".to_string());
    }
    if cfg.general.embed_chapters {
        args.push("--embed-chapters".to_string());
    }
    if cfg.general.sponsorblock {
        args.push("--sponsorblock-remove".to_string());
        args.push("default".to_string());
    }

    args.push("--".to_string());
    args.push(req.link.clone());
    args
}

fn emit_progress(app: &AppHandle, ev: DownloadProgressEvent) {
    let _ = app.emit("download-progress", ev);
}

async fn run_download_task(
    app: AppHandle,
    jobs: Arc<Mutex<HashMap<u64, ActiveJob>>>,
    req: DownloadRequest,
    cfg: AppConfig,
) {
    let dest = PathBuf::from(&req.path);
    if let Err(e) = fs::create_dir_all(&dest) {
        emit_progress(
            &app,
            DownloadProgressEvent {
                id: req.id,
                status: "ERROR".to_string(),
                size: "-".to_string(),
                progress: "0%".to_string(),
                speed: "-".to_string(),
                eta: "-".to_string(),
                title: req.link.clone(),
                error: Some(format!("Cannot create folder '{}': {e}", req.path)),
            },
        );
        return;
    }

    let ytdlp = get_ytdlp_path();
    if !ytdlp.is_file() {
        emit_progress(
            &app,
            DownloadProgressEvent {
                id: req.id,
                status: "ERROR".to_string(),
                size: "-".to_string(),
                progress: "0%".to_string(),
                speed: "-".to_string(),
                eta: "-".to_string(),
                title: req.link.clone(),
                error: Some("yt-dlp binary not found. Wait for setup to finish.".to_string()),
            },
        );
        return;
    }

    let args = build_ytdlp_args(&req, &cfg);
    let mut cmd = Command::new(&ytdlp);
    cmd.args(&args)
        .env("PATH", build_isolated_path_env())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            emit_progress(
                &app,
                DownloadProgressEvent {
                    id: req.id,
                    status: "ERROR".to_string(),
                    size: "-".to_string(),
                    progress: "0%".to_string(),
                    speed: "-".to_string(),
                    eta: "-".to_string(),
                    title: req.link.clone(),
                    error: Some(format!("Failed to start yt-dlp: {e}")),
                },
            );
            return;
        }
    };

    {
        let mut guard = jobs.lock().await;
        guard.insert(
            req.id,
            ActiveJob {
                pid: child.id(),
                stop_reason: StopReason::None,
            },
        );
    }

    emit_progress(
        &app,
        DownloadProgressEvent {
            id: req.id,
            status: "Resolving".to_string(),
            size: "-".to_string(),
            progress: "0%".to_string(),
            speed: "Connecting...".to_string(),
            eta: "-".to_string(),
            title: req.link.clone(),
            error: None,
        },
    );

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let tail_logs: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::with_capacity(50)));

    let stderr_logs = tail_logs.clone();
    let stderr_handle = tokio::spawn(async move {
        if let Some(err) = stderr {
            let mut reader = BufReader::new(err).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let mut logs = stderr_logs.lock().await;
                if logs.len() >= 50 {
                    logs.pop_front();
                }
                logs.push_back(line);
            }
        }
    });

    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_title = req.link.clone();
    let mut last_size = "-".to_string();
    let mut last_progress = "0%".to_string();

    if let Some(out) = stdout {
        let mut reader = BufReader::new(out).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if line.contains("__SEP__") {
                let parts: Vec<&str> = line.split("__SEP__").collect();
                if parts.len() >= 6 {
                    let raw_status = parts[0].trim();
                    let size = clean_field(parts[1], &last_size);
                    let progress = clean_field(parts[2], &last_progress);
                    let speed = clean_field(parts[3], "-");
                    let eta = clean_field(parts[4], "-");
                    let title = clean_field(parts[5], &last_title);

                    if size != "-" {
                        last_size = size.clone();
                    }
                    if raw_status == "finished" {
                        last_progress = "0%".to_string();
                    } else if progress != "0%" {
                        last_progress = progress.clone();
                    }
                    if !title.is_empty() && title != "NA" {
                        last_title = title.clone();
                    }

                    let status = match raw_status {
                        "downloading" => "Downloading",
                        "finished" => "Processing",
                        _ => "Downloading",
                    };

                    if last_emit.elapsed() >= Duration::from_millis(120) || raw_status == "finished"
                    {
                        last_emit = Instant::now();
                        emit_progress(
                            &app,
                            DownloadProgressEvent {
                                id: req.id,
                                status: status.to_string(),
                                size,
                                progress,
                                speed,
                                eta,
                                title: last_title.clone(),
                                error: None,
                            },
                        );
                    }
                    continue;
                }
            }

            if line.contains("[ExtractAudio]") || line.contains("[Merger]") {
                emit_progress(
                    &app,
                    DownloadProgressEvent {
                        id: req.id,
                        status: "Converting".to_string(),
                        size: last_size.clone(),
                        progress: "100%".to_string(),
                        speed: "-".to_string(),
                        eta: "00:00".to_string(),
                        title: last_title.clone(),
                        error: None,
                    },
                );
            } else {
                let mut logs = tail_logs.lock().await;
                if logs.len() >= 50 {
                    logs.pop_front();
                }
                logs.push_back(line);
            }
        }
    }

    let _ = stderr_handle.await;
    let status = child.wait().await;

    let stop_reason = {
        let mut guard = jobs.lock().await;
        guard
            .remove(&req.id)
            .map(|j| j.stop_reason)
            .unwrap_or(StopReason::None)
    };

    if stop_reason == StopReason::Paused {
        emit_progress(
            &app,
            DownloadProgressEvent {
                id: req.id,
                status: "Paused".to_string(),
                size: last_size,
                progress: last_progress,
                speed: "-".to_string(),
                eta: "-".to_string(),
                title: last_title,
                error: None,
            },
        );
    } else if stop_reason == StopReason::Cancelled {
        emit_progress(
            &app,
            DownloadProgressEvent {
                id: req.id,
                status: "Cancelled".to_string(),
                size: last_size,
                progress: "0%".to_string(),
                speed: "-".to_string(),
                eta: "-".to_string(),
                title: last_title,
                error: None,
            },
        );
    } else if matches!(status, Ok(s) if s.success()) {
        emit_progress(
            &app,
            DownloadProgressEvent {
                id: req.id,
                status: "Finished".to_string(),
                size: last_size,
                progress: "100%".to_string(),
                speed: "-".to_string(),
                eta: "00:00".to_string(),
                title: last_title,
                error: None,
            },
        );
    } else {
        let logs = tail_logs.lock().await;
        let err_msg = logs
            .iter()
            .rev()
            .find(|l| l.contains("ERROR:"))
            .cloned()
            .or_else(|| logs.back().cloned())
            .unwrap_or_else(|| "Download failed with non-zero exit code".to_string());
        emit_progress(
            &app,
            DownloadProgressEvent {
                id: req.id,
                status: "ERROR".to_string(),
                size: last_size,
                progress: "0%".to_string(),
                speed: "-".to_string(),
                eta: "-".to_string(),
                title: last_title,
                error: Some(err_msg),
            },
        );
    }
}

fn clean_field(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "NA" || trimmed == "N/A" {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

