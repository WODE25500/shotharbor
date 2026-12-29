use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use walkdir::WalkDir;

use crate::error::{Result, ShotHarborError};
use crate::model::AssetKind;

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff", "gif"];
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mov", "mkv", "avi", "webm", "m4v", "mts", "m2ts"];

#[derive(Debug, Clone)]
pub(crate) struct MediaInfo {
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Deserialize)]
struct ProbeOutput {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    format: ProbeFormat,
}

#[derive(Debug, Deserialize)]
struct ProbeStream {
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct ProbeFormat {
    duration: Option<String>,
}

pub(crate) fn collect_media_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut files = BTreeSet::new();
    for path in paths {
        let symlink_metadata = fs::symlink_metadata(path)
            .map_err(|error| ShotHarborError::io("inspect path", path, error))?;
        if symlink_metadata.file_type().is_symlink() {
            return Err(ShotHarborError::UnsupportedEntry(path.clone()));
        }
        let canonical = dunce::canonicalize(path)
            .map_err(|error| ShotHarborError::io("canonicalize path", path, error))?;
        let metadata = fs::metadata(&canonical)
            .map_err(|error| ShotHarborError::io("read metadata", &canonical, error))?;
        if metadata.is_file() {
            if media_kind(&canonical).is_some() {
                files.insert(canonical);
            }
            continue;
        }
        if !metadata.is_dir() {
            return Err(ShotHarborError::UnsupportedEntry(path.clone()));
        }
        for entry in WalkDir::new(&canonical).follow_links(false) {
            let entry = entry.map_err(|error| {
                let entry_path = error.path().unwrap_or(path).to_path_buf();
                let io_error = error
                    .into_io_error()
                    .unwrap_or_else(|| std::io::Error::other("walk error"));
                ShotHarborError::io("walk media directory", entry_path, io_error)
            })?;
            let file_type = entry.file_type();
            if file_type.is_symlink() {
                return Err(ShotHarborError::UnsupportedEntry(
                    entry.path().to_path_buf(),
                ));
            }
            if !file_type.is_file() && !file_type.is_dir() {
                return Err(ShotHarborError::UnsupportedEntry(
                    entry.path().to_path_buf(),
                ));
            }
            if file_type.is_file() && media_kind(entry.path()).is_some() {
                files.insert(entry.path().to_path_buf());
            }
        }
    }
    Ok(files.into_iter().collect())
}

pub(crate) fn media_kind(path: &Path) -> Option<AssetKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if IMAGE_EXTENSIONS.contains(&extension.as_str()) {
        Some(AssetKind::Image)
    } else if VIDEO_EXTENSIONS.contains(&extension.as_str()) {
        Some(AssetKind::Video)
    } else {
        None
    }
}

pub(crate) fn probe_media(path: &Path, kind: AssetKind) -> Result<MediaInfo> {
    match kind {
        AssetKind::Image => {
            let image = image::open(path).map_err(|error| {
                ShotHarborError::Model(format!("cannot decode {}: {error}", path.display()))
            })?;
            Ok(MediaInfo {
                duration_ms: 0,
                width: image.width(),
                height: image.height(),
            })
        }
        AssetKind::Video => probe_video(path),
    }
}

fn probe_video(path: &Path) -> Result<MediaInfo> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "format=duration:stream=width,height",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ShotHarborError::FfmpegUnavailable("ffprobe".to_owned())
            } else {
                ShotHarborError::io("run ffprobe", path, error)
            }
        })?;
    if !output.status.success() {
        return Err(ShotHarborError::FfmpegFailed {
            program: "ffprobe",
            path: path.to_path_buf(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    let parsed: ProbeOutput =
        serde_json::from_slice(&output.stdout).map_err(|error| ShotHarborError::ProbeParse {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    let duration_seconds = parsed
        .format
        .duration
        .as_deref()
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap_or(0.0);
    let stream = parsed.streams.first();
    Ok(MediaInfo {
        duration_ms: (duration_seconds * 1000.0).round() as u64,
        width: stream.and_then(|value| value.width).unwrap_or(0),
        height: stream.and_then(|value| value.height).unwrap_or(0),
    })
}

pub(crate) fn extract_frame(video: &Path, timestamp_ms: u64, output: &Path) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| ShotHarborError::io("create frame directory", parent, error))?;
    }
    let timestamp = format!("{:.3}", timestamp_ms as f64 / 1000.0);
    let result = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-ss", &timestamp, "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-q:v", "2"])
        .arg(output)
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ShotHarborError::FfmpegUnavailable("ffmpeg".to_owned())
            } else {
                ShotHarborError::io("run ffmpeg", video, error)
            }
        })?;
    if !result.status.success() {
        return Err(ShotHarborError::FfmpegFailed {
            program: "ffmpeg",
            path: video.to_path_buf(),
            message: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        });
    }
    Ok(())
}

pub(crate) fn segment_bounds(duration_ms: u64, interval_seconds: u64) -> Vec<(u64, u64)> {
    let interval_ms = interval_seconds.saturating_mul(1000).max(1);
    if duration_ms == 0 {
        return vec![(0, 0)];
    }
    let mut segments = Vec::new();
    let mut start = 0_u64;
    while start < duration_ms {
        let end = start.saturating_add(interval_ms).min(duration_ms);
        segments.push((start, end));
        start = end;
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::segment_bounds;

    #[test]
    fn splits_duration_into_time_windows() {
        assert_eq!(segment_bounds(0, 4), vec![(0, 0)]);
        assert_eq!(
            segment_bounds(10_000, 4),
            vec![(0, 4_000), (4_000, 8_000), (8_000, 10_000)]
        );
        assert_eq!(segment_bounds(8_000, 4), vec![(0, 4_000), (4_000, 8_000)]);
    }
}
