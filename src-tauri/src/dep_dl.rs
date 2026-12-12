use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::task::JoinSet;

use crate::downloader::DownloadManager;
use crate::paths::{
    build_isolated_path_env, check_dependencies_present, exe_name, find_binary, get_bin_dir,
    get_legacy_app_data_dir, get_ytdlp_path, http_client, invalidate_bin_cache, is_portable_mode,
};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

static DEP_RUNNING: AtomicBool = AtomicBool::new(false);

const YT_DLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG_URL: &str = "https://github.com/imageio/imageio-binaries/raw/183aef992339cc5a463528c75dd298db15fd346f/ffmpeg/ffmpeg-win64-v4.1.exe";
const FFPROBE_URL: &str = "https://github.com/imageio/imageio-binaries/raw/183aef992339cc5a463528c75dd298db15fd346f/ffmpeg/ffprobe-win64-v4.1.exe";
const DENO_URL: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";
const ARIA2_URL: &str =
    "https://github.com/aria2/aria2/releases/download/release-1.37.0/aria2-1.37.0-win-64bit-build1.zip";

const FFMPEG_SHA256: &str = "62b2b2c72d7b8cb23a57c750a1a4380c0e6104dd4a2f121bd5bf21281287f88f";
const FFPROBE_SHA256: &str = "6ed1b84b3ad0c93d20350ace17661f1e862e26fdb4f9a5a3457d40e4da6355da";

#[derive(Debug, Clone, Serialize)]
pub struct DepStatusPayload {
    pub state: String, // "checking", "downloading", "updating", "ready", "warning"
    pub message: String,
    pub missing: Vec<String>,
}

fn emit_status(app: &AppHandle, state: &str, message: &str, missing: Vec<String>) {
    let _ = app.emit(
        "dep-status",
        DepStatusPayload {
            state: state.to_string(),
            message: message.to_string(),
            missing,
        },
    );
}

pub fn compute_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Failed to open for hashing: {e}"))?;
    let mut hasher = Sha256::new();
    io::copy(&mut file, &mut hasher).map_err(|e| format!("Failed to hash file: {e}"))?;
    let bytes = hasher.finalize();
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

async fn download_to_part(url: &str, part_path: &Path) -> Result<(), String> {
    let resp = http_client()
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP error {}", resp.status()));
    }

    let mut file = tokio::fs::File::create(part_path)
        .await
        .map_err(|e| format!("Create part file failed: {e}"))?;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let data = chunk.map_err(|e| format!("Stream error: {e}"))?;
        file.write_all(&data)
            .await
            .map_err(|e| format!("Write error: {e}"))?;
    }
    file.flush()
        .await
        .map_err(|e| format!("Flush error: {e}"))?;
    Ok(())
}

pub fn extract_exe_from_zip(
    zip_path: &Path,
    target_exe: &Path,
    expected_filename: &str,
) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("Open zip failed: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {e}"))?;

    let mut found_index = None;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Zip entry read failed: {e}"))?;
        // Zip-Slip protection: reject any entry without a safe enclosed path
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| format!("Unsafe Zip-Slip path detected: {}", entry.name()))?;
        if enclosed.file_name().and_then(|n| n.to_str()) == Some(expected_filename) {
            found_index = Some(i);
            break;
        }
    }

    let idx = found_index.ok_or_else(|| format!("'{expected_filename}' not found inside archive"))?;
    let mut entry = archive
        .by_index(idx)
        .map_err(|e| format!("Failed to read {expected_filename} from zip: {e}"))?;

    let staging = target_exe.with_extension("exe.part");
    {
        let mut out = File::create(&staging).map_err(|e| format!("Create staging failed: {e}"))?;
        io::copy(&mut entry, &mut out)
            .map_err(|e| format!("Extract {expected_filename} failed: {e}"))?;
        out.flush().map_err(|e| format!("Flush failed: {e}"))?;
    }

    if target_exe.exists() {
        let _ = fs::remove_file(target_exe);
    }
    fs::rename(&staging, target_exe)
        .map_err(|e| format!("Rename {expected_filename} failed: {e}"))?;
    Ok(())
}

async fn install_dependency(
    name: &str,
    url: &str,
    target_path: &Path,
    expected_sha256: Option<&str>,
    zip_exe_name: Option<&'static str>,
) -> Result<(), String> {
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create bin dir failed: {e}"))?;
    }

    let part_path = if zip_exe_name.is_some() {
        target_path.with_extension("zip.part")
    } else {
        target_path.with_extension("exe.part")
    };

    let result: Result<(), String> = async {
        download_to_part(url, &part_path).await?;

        if let Some(expected) = expected_sha256 {
            let p = part_path.clone();
            let actual = tokio::task::spawn_blocking(move || compute_sha256(&p))
                .await
                .map_err(|e| format!("Hash task failed: {e}"))??;
            if actual != expected {
                return Err(format!(
                    "SHA-256 mismatch for {name}: expected {expected}, got {actual}"
                ));
            }
        }

        if let Some(expected_exe) = zip_exe_name {
            let p = part_path.clone();
            let t = target_path.to_path_buf();
            tokio::task::spawn_blocking(move || extract_exe_from_zip(&p, &t, expected_exe))
                .await
                .map_err(|e| format!("Extract task failed: {e}"))??;
            let _ = tokio::fs::remove_file(&part_path).await;
        } else {
            if target_path.exists() {
                let _ = tokio::fs::remove_file(target_path).await;
            }
            tokio::fs::rename(&part_path, target_path)
                .await
                .map_err(|e| format!("Atomic install failed for {name}: {e}"))?;
        }
        Ok(())
    }
    .await;

    if result.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    result
}

fn migrate_legacy_binaries_if_installed(bin_dir: &Path) {
    if is_portable_mode() {
        return;
    }
    let legacy_bin = get_legacy_app_data_dir().join("bin");
    if !legacy_bin.is_dir() {
        return;
    }
    for name in ["yt-dlp", "ffmpeg", "ffprobe", "deno"] {
        let exe = exe_name(name);
        let src = legacy_bin.join(&exe);
        let dst = bin_dir.join(&exe);
        if src.is_file() && !dst.is_file() && find_binary(name).is_none() {
            let _ = fs::create_dir_all(bin_dir);
            let _ = fs::copy(&src, &dst);
        }
    }
}

pub async fn run_dependency_setup(
    app: AppHandle,
    update_ytdlp: bool,
    download_mgr: DownloadManager,
) {
    if DEP_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    emit_status(&app, "checking", "Checking tools...", vec![]);

    let bin_dir = get_bin_dir();
    migrate_legacy_binaries_if_installed(&bin_dir);

    let specs: Vec<(&str, &str, PathBuf, Option<&str>, Option<&'static str>)> = vec![
        ("yt-dlp", YT_DLP_URL, bin_dir.join(exe_name("yt-dlp")), None, None),
        (
            "ffmpeg",
            FFMPEG_URL,
            bin_dir.join(exe_name("ffmpeg")),
            Some(FFMPEG_SHA256),
            None,
        ),
        (
            "ffprobe",
            FFPROBE_URL,
            bin_dir.join(exe_name("ffprobe")),
            Some(FFPROBE_SHA256),
            None,
        ),
        (
            "deno",
            DENO_URL,
            bin_dir.join(exe_name("deno")),
            None,
            Some("deno.exe"),
        ),
        (
            "aria2c",
            ARIA2_URL,
            bin_dir.join(exe_name("aria2c")),
            None,
            Some("aria2c.exe"),
        ),
    ];

    let missing_specs: Vec<(
        &'static str,
        &'static str,
        PathBuf,
        Option<&'static str>,
        Option<&'static str>,
    )> = specs
        .into_iter()
        .filter(|(name, _, _, _, _)| find_binary(name).is_none())
        .collect();

    let mut errors = Vec::new();
    if !missing_specs.is_empty() {
        let names: Vec<&str> = missing_specs.iter().map(|s| s.0).collect();
        emit_status(
            &app,
            "downloading",
            &format!("Downloading {}...", names.join(", ")),
            vec![],
        );

        let mut join_set = JoinSet::new();
        for (name, url, target, sha, zip_exe) in missing_specs {
            join_set.spawn(async move {
                let res = install_dependency(name, url, &target, sha, zip_exe).await;
                (name, res)
            });
        }

        while let Some(joined) = join_set.join_next().await {
            match joined {
                Ok((name, Err(err))) => errors.push(format!("{name}: {err}")),
                Err(e) => errors.push(format!("Task panic: {e}")),
                Ok((_, Ok(()))) => {}
            }
        }
        invalidate_bin_cache();
    }

    let (all_ok, missing) = check_dependencies_present();

    // Check active downloads right before updating yt-dlp to prevent Windows file-lock conflicts
    if all_ok && update_ytdlp && download_mgr.active_count().await == 0 {
        emit_status(&app, "updating", "Updating yt-dlp...", vec![]);
        let ytdlp = get_ytdlp_path();
        if ytdlp.is_file() {
            let mut cmd = Command::new(&ytdlp);
            cmd.arg("-U").env("PATH", build_isolated_path_env());
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.output().await;
            invalidate_bin_cache();
        }
    }

    if all_ok {
        emit_status(&app, "ready", "Ready", vec![]);
    } else {
        let msg = if errors.is_empty() {
            format!("Missing: {}", missing.join(", "))
        } else {
            format!("Missing dependencies ({})", errors.join("; "))
        };
        emit_status(&app, "warning", &msg, missing);
    }

    DEP_RUNNING.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zip::write::SimpleFileOptions;

    #[test]
    fn test_zip_slip_rejected() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ytvd_zip_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("evil.zip");
        let target = dir.join("deno.exe");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            zw.start_file("../../evil.exe", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }

        let res = extract_exe_from_zip(&zip_path, &target, "deno.exe");
        assert!(res.is_err());
        assert!(!target.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_valid_deno_zip_extraction() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ytvd_zip_ok_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("deno.zip");
        let target = dir.join("deno.exe");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            zw.start_file("deno.exe", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"MZ-deno-binary").unwrap();
            zw.finish().unwrap();
        }

        let res = extract_exe_from_zip(&zip_path, &target, "deno.exe");
        assert!(res.is_ok());
        assert_eq!(fs::read(&target).unwrap(), b"MZ-deno-binary");
        let _ = fs::remove_dir_all(&dir);
    }
}

