use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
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

struct DepRunningGuard;

impl Drop for DepRunningGuard {
    fn drop(&mut self) {
        DEP_RUNNING.store(false, Ordering::SeqCst);
    }
}

const YT_DLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG_ZIP_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
const FFMPEG_SHA256_URL: &str =
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256";
const DENO_URL: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";
const ARIA2_URL: &str =
    "https://github.com/aria2/aria2/releases/download/release-1.37.0/aria2-1.37.0-win-64bit-build1.zip";

#[derive(Debug, Clone, Serialize)]
pub struct DepStatusPayload {
    pub state: String, // "checking", "downloading", "updating", "ready", "warning"
    pub message: String,
    pub missing: Vec<String>,
    pub progress: Option<u8>,
}

fn emit_status(
    app: &AppHandle,
    state: &str,
    message: &str,
    missing: Vec<String>,
    progress: Option<u8>,
) {
    let _ = app.emit(
        "dep-status",
        DepStatusPayload {
            state: state.to_string(),
            message: message.to_string(),
            missing,
            progress,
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

async fn fetch_remote_sha256(url: &str) -> Option<String> {
    let resp = http_client()
        .get(url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    let hash = text.split_whitespace().next()?.trim().to_lowercase();
    if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hash)
    } else {
        None
    }
}

async fn download_to_part(
    app: &AppHandle,
    label: &str,
    url: &str,
    part_path: &Path,
) -> Result<(), String> {
    let resp = http_client()
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP error {}", resp.status()));
    }

    let total_len = resp.content_length();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    let mut file = tokio::fs::File::create(part_path)
        .await
        .map_err(|e| format!("Create part file failed: {e}"))?;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let data = chunk.map_err(|e| format!("Stream error: {e}"))?;
        file.write_all(&data)
            .await
            .map_err(|e| format!("Write error: {e}"))?;
        downloaded += data.len() as u64;

        if let Some(total) = total_len {
            if total > 0 && last_emit.elapsed() >= Duration::from_millis(180) {
                last_emit = Instant::now();
                let pct = ((downloaded as f64 / total as f64) * 100.0).min(100.0) as u8;
                emit_status(
                    app,
                    "downloading",
                    &format!("Downloading {label}... {pct}%"),
                    vec![],
                    Some(pct),
                );
            }
        }
    }
    file.flush()
        .await
        .map_err(|e| format!("Flush error: {e}"))?;
    Ok(())
}

pub fn extract_exes_from_zip(
    zip_path: &Path,
    targets: &[(&str, PathBuf)],
) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("Open zip failed: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {e}"))?;

    let mut found_indices: Vec<(usize, PathBuf, String)> = Vec::new();

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Zip entry read failed: {e}"))?;
        // Zip-Slip protection: reject any entry without a safe enclosed path
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| format!("Unsafe Zip-Slip path detected: {}", entry.name()))?;
        let fname = enclosed.file_name().and_then(|n| n.to_str());
        for (expected_filename, target_exe) in targets {
            if fname == Some(*expected_filename)
                && !found_indices.iter().any(|(_, p, _)| p == target_exe)
            {
                found_indices.push((i, target_exe.clone(), (*expected_filename).to_string()));
            }
        }
    }

    for (expected_filename, _) in targets {
        if !found_indices.iter().any(|(_, _, n)| n == expected_filename) {
            return Err(format!("'{expected_filename}' not found inside archive"));
        }
    }

    for (idx, target_exe, expected_filename) in found_indices {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Failed to read {expected_filename} from zip: {e}"))?;

        let mut staging_os = target_exe.as_os_str().to_os_string();
        staging_os.push(".part");
        let staging = PathBuf::from(staging_os);
        {
            let mut out =
                File::create(&staging).map_err(|e| format!("Create staging failed: {e}"))?;
            io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Extract {expected_filename} failed: {e}"))?;
            out.flush().map_err(|e| format!("Flush failed: {e}"))?;
        }

        if target_exe.exists() {
            let _ = fs::remove_file(&target_exe);
        }
        fs::rename(&staging, &target_exe)
            .map_err(|e| format!("Rename {expected_filename} failed: {e}"))?;
    }
    Ok(())
}

pub fn extract_exe_from_zip(
    zip_path: &Path,
    target_exe: &Path,
    expected_filename: &str,
) -> Result<(), String> {
    extract_exes_from_zip(zip_path, &[(expected_filename, target_exe.to_path_buf())])
}

async fn install_dependency(
    app: &AppHandle,
    name: &str,
    url: &str,
    target_path: &Path,
    zip_exe_name: Option<&'static str>,
) -> Result<(), String> {
    if let Some(parent) = target_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Create bin dir failed: {e}"))?;
    }

    let mut part_os = target_path.as_os_str().to_os_string();
    part_os.push(if zip_exe_name.is_some() {
        ".zip.part"
    } else {
        ".part"
    });
    let part_path = PathBuf::from(part_os);

    let result: Result<(), String> = async {
        download_to_part(app, name, url, &part_path).await?;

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
        let _ = tokio::fs::remove_file(&part_path).await;
    }
    result
}

async fn install_ffmpeg_bundle(app: &AppHandle, bin_dir: &Path) -> Result<(), String> {
    tokio::fs::create_dir_all(bin_dir)
        .await
        .map_err(|e| format!("Create bin dir failed: {e}"))?;

    let part_path = bin_dir.join("ffmpeg-essentials.zip.part");
    let ffmpeg_target = bin_dir.join(exe_name("ffmpeg"));
    let ffprobe_target = bin_dir.join(exe_name("ffprobe"));

    let result: Result<(), String> = async {
        let expected_sha = fetch_remote_sha256(FFMPEG_SHA256_URL).await;
        download_to_part(app, "ffmpeg", FFMPEG_ZIP_URL, &part_path).await?;

        if let Some(expected) = expected_sha {
            let p = part_path.clone();
            let actual = tokio::task::spawn_blocking(move || compute_sha256(&p))
                .await
                .map_err(|e| format!("Hash task failed: {e}"))??;
            if actual != expected {
                return Err(format!(
                    "SHA-256 mismatch for ffmpeg archive: expected {expected}, got {actual}"
                ));
            }
        }

        let p = part_path.clone();
        let ff_name = exe_name("ffmpeg");
        let fp_name = exe_name("ffprobe");
        let f_tgt = ffmpeg_target.clone();
        let p_tgt = ffprobe_target.clone();
        tokio::task::spawn_blocking(move || {
            extract_exes_from_zip(&p, &[(&ff_name, f_tgt), (&fp_name, p_tgt)])
        })
        .await
        .map_err(|e| format!("Extract task failed: {e}"))??;

        let _ = tokio::fs::remove_file(&part_path).await;
        Ok(())
    }
    .await;

    if result.is_err() {
        let _ = tokio::fs::remove_file(&part_path).await;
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
    for name in ["yt-dlp", "ffmpeg", "ffprobe", "deno", "aria2c"] {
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
    let _guard = DepRunningGuard;

    emit_status(&app, "checking", "Checking tools...", vec![], None);

    let bin_dir = get_bin_dir();
    let bin_dir_clone = bin_dir.clone();
    let _ = tokio::task::spawn_blocking(move || migrate_legacy_binaries_if_installed(&bin_dir_clone))
        .await;

    let need_ffmpeg = find_binary("ffmpeg").is_none() || find_binary("ffprobe").is_none();
    let single_specs: Vec<(&'static str, &'static str, PathBuf, Option<&'static str>, bool)> = vec![
        (
            "yt-dlp",
            YT_DLP_URL,
            bin_dir.join(exe_name("yt-dlp")),
            None,
            false,
        ),
        (
            "deno",
            DENO_URL,
            bin_dir.join(exe_name("deno")),
            Some("deno.exe"),
            false,
        ),
        (
            "aria2c",
            ARIA2_URL,
            bin_dir.join(exe_name("aria2c")),
            Some("aria2c.exe"),
            true, // optional turbo downloader
        ),
    ];

    let missing_singles: Vec<_> = single_specs
        .into_iter()
        .filter(|(name, _, _, _, _)| find_binary(name).is_none())
        .collect();

    let mut required_errors = Vec::new();
    let mut optional_failed = false;

    if need_ffmpeg || !missing_singles.is_empty() {
        let mut names: Vec<&str> = missing_singles.iter().map(|s| s.0).collect();
        if need_ffmpeg {
            names.push("ffmpeg");
        }
        emit_status(
            &app,
            "downloading",
            &format!("Downloading {}...", names.join(", ")),
            vec![],
            Some(0),
        );

        let mut join_set = JoinSet::new();

        if need_ffmpeg {
            let app_c = app.clone();
            let dir_c = bin_dir.clone();
            join_set.spawn(async move {
                let res = install_ffmpeg_bundle(&app_c, &dir_c).await;
                ("ffmpeg", false, res)
            });
        }

        for (name, url, target, zip_exe, is_optional) in missing_singles {
            let app_c = app.clone();
            join_set.spawn(async move {
                let res = install_dependency(&app_c, name, url, &target, zip_exe).await;
                (name, is_optional, res)
            });
        }

        while let Some(joined) = join_set.join_next().await {
            match joined {
                Ok((name, is_optional, Err(err))) => {
                    if is_optional {
                        optional_failed = true;
                        eprintln!("[dep_dl] optional {name} failed: {err}");
                    } else {
                        required_errors.push(format!("{name}: {err}"));
                    }
                }
                Err(e) => required_errors.push(format!("Task panic: {e}")),
                Ok((_, _, Ok(()))) => {}
            }
        }
        invalidate_bin_cache();
    }

    let (all_ok, missing) = check_dependencies_present();

    // Update yt-dlp only when no downloads are active to prevent Windows file-lock conflicts
    let mut update_warn: Option<String> = None;
    if all_ok && update_ytdlp && download_mgr.active_count().await == 0 {
        emit_status(&app, "updating", "Updating yt-dlp...", vec![], None);
        let ytdlp = get_ytdlp_path();
        if ytdlp.is_file() {
            let mut cmd = Command::new(&ytdlp);
            cmd.arg("-U").env("PATH", build_isolated_path_env());
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            match cmd.output().await {
                Ok(output) if output.status.success() => {}
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    eprintln!("[dep_dl] yt-dlp -U failed: {stderr}");
                    update_warn = Some("yt-dlp update failed".to_string());
                }
                Err(e) => {
                    eprintln!("[dep_dl] yt-dlp -U spawn error: {e}");
                    update_warn = Some("yt-dlp update error".to_string());
                }
            }
            invalidate_bin_cache();
        }
    }

    if all_ok {
        let ready_msg = if let Some(w) = update_warn {
            format!("Ready ({w})")
        } else if optional_failed || find_binary("aria2c").is_none() {
            "Ready (built-in engine)".to_string()
        } else {
            "Ready".to_string()
        };
        emit_status(&app, "ready", &ready_msg, vec![], None);
    } else {
        let msg = if required_errors.is_empty() {
            format!("Missing: {}", missing.join(", "))
        } else {
            format!("Missing dependencies ({})", required_errors.join("; "))
        };
        emit_status(&app, "warning", &msg, missing, None);
    }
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
