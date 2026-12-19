use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::paths::{build_isolated_path_env, get_ytdlp_path, http_client};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub index: usize,
    pub id: String,
    pub title: String,
    pub duration: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistInfo {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoMeta {
    pub title: String,
    pub author: String,
    pub thumbnail_url: String,
}

static META_CACHE: OnceLock<Mutex<HashMap<String, VideoMeta>>> = OnceLock::new();

async fn fetch_oembed_meta(url: &str) -> Option<VideoMeta> {
    let resp = http_client()
        .get("https://www.youtube.com/oembed")
        .timeout(Duration::from_secs(4))
        .query(&[("url", url), ("format", "json")])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    let json: Value = serde_json::from_slice(&bytes).ok()?;
    Some(VideoMeta {
        title: json.get("title")?.as_str()?.to_string(),
        author: json
            .get("author_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        thumbnail_url: json
            .get("thumbnail_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

async fn fetch_ytdlp_meta(url: &str) -> Option<VideoMeta> {
    let ytdlp = get_ytdlp_path();
    if !ytdlp.is_file() {
        return None;
    }
    let mut cmd = Command::new(&ytdlp);
    cmd.args([
        "--dump-single-json",
        "--no-playlist",
        "--no-warnings",
        "--skip-download",
        "--socket-timeout",
        "10",
        "--",
        url,
    ])
    .env("PATH", build_isolated_path_env())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = tokio::time::timeout(Duration::from_secs(12), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let json: Value = serde_json::from_slice(&output.stdout).ok()?;
    Some(VideoMeta {
        title: json.get("title")?.as_str()?.to_string(),
        author: json
            .get("uploader")
            .or_else(|| json.get("channel"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        thumbnail_url: json
            .get("thumbnail")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

pub async fn fetch_video_meta(raw_url: String) -> Option<VideoMeta> {
    let url = clean_and_extract_url(&raw_url);
    if url.is_empty() {
        return None;
    }

    let cache = META_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().await.get(&url).cloned() {
        return Some(hit);
    }

    let lower = url.to_lowercase();
    let is_yt = lower.contains("youtube.com") || lower.contains("youtu.be");
    let meta = if is_yt {
        match fetch_oembed_meta(&url).await {
            Some(m) => Some(m),
            None => fetch_ytdlp_meta(&url).await,
        }
    } else {
        fetch_ytdlp_meta(&url).await
    };

    if let Some(ref m) = meta {
        let mut guard = cache.lock().await;
        if guard.len() >= 200 {
            guard.clear();
        }
        guard.insert(url, m.clone());
    }
    meta
}

pub fn clean_and_extract_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches(|c| c == '\'' || c == '"' || c == '`');
    if trimmed.is_empty() {
        return String::new();
    }
    for token in trimmed.split_whitespace() {
        let clean = token.trim_matches(|c| {
            matches!(
                c,
                '\'' | '"' | '`' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '.'
            )
        });
        if clean.starts_with("http://") || clean.starts_with("https://") {
            return clean.to_string();
        }
    }
    trimmed.to_string()
}

pub fn is_playlist_url(raw: &str) -> bool {
    let cleaned = clean_and_extract_url(raw).to_lowercase();
    if cleaned.is_empty() {
        return false;
    }
    cleaned.contains("list=") || cleaned.contains("/playlist")
}

fn format_duration(seconds: Option<f64>) -> String {
    let Some(secs) = seconds else {
        return "--:--".to_string();
    };
    if secs < 0.0 || secs.is_nan() {
        return "--:--".to_string();
    }
    let total = secs as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub async fn fetch_playlist_info(raw_url: String) -> Result<PlaylistInfo, String> {
    let url = clean_and_extract_url(&raw_url);
    if url.is_empty() {
        return Err("Please enter a valid YouTube playlist URL.".to_string());
    }

    let ytdlp = get_ytdlp_path();
    if !ytdlp.is_file() {
        return Err(format!(
            "yt-dlp executable not found at {}. Please wait for dependencies to finish downloading.",
            ytdlp.display()
        ));
    }

    let mut cmd = Command::new(&ytdlp);
    cmd.args([
        "--flat-playlist",
        "-J",
        "--no-warnings",
        "--socket-timeout",
        "25",
        "--",
        &url,
    ])
    .env("PATH", build_isolated_path_env())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = tokio::time::timeout(Duration::from_secs(45), cmd.output())
        .await
        .map_err(|_| "Playlist fetch timed out after 45s. Please try again.".to_string())?
        .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Failed to fetch playlist information.".to_string()
        } else {
            stderr
        });
    }

    let json: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse playlist JSON: {e}"))?;

    let playlist_title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("YouTube Playlist")
        .to_string();

    let raw_entries = json
        .get("entries")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut entries = Vec::with_capacity(raw_entries.len());
    for (idx, item) in raw_entries.into_iter().enumerate() {
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled Video")
            .to_string();
        let duration = format_duration(item.get("duration").and_then(|v| v.as_f64()));
        let video_url = item
            .get("url")
            .and_then(|v| v.as_str())
            .map(|u| {
                if u.starts_with("http://") || u.starts_with("https://") {
                    u.to_string()
                } else {
                    format!("https://www.youtube.com/watch?v={u}")
                }
            })
            .unwrap_or_else(|| {
                if !id.is_empty() {
                    format!("https://www.youtube.com/watch?v={id}")
                } else {
                    url.clone()
                }
            });

        entries.push(PlaylistEntry {
            index: idx + 1,
            id,
            title,
            duration,
            url: video_url,
        });
    }

    Ok(PlaylistInfo {
        title: playlist_title,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_and_extract_url() {
        let messy = r#"2026-11-24 INFO: ['https://www.youtube.com/playlist?list=PL12345']"#;
        assert_eq!(
            clean_and_extract_url(messy),
            "https://www.youtube.com/playlist?list=PL12345"
        );
        assert!(is_playlist_url(messy));
    }
}

