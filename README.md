# ShotHarbor

English | [简体中文](README.zh-CN.md)

[![CI](https://github.com/WODE25500/shotharbor/actions/workflows/ci.yml/badge.svg)](https://github.com/WODE25500/shotharbor/actions/workflows/ci.yml)

**Find the shot. Not just the file.**

ShotHarbor is a local-first semantic search engine for image and video media
libraries. It splits videos into searchable time segments, embeds representative
keyframes with CLIP, and returns matching files with exact time ranges through
both a Tauri desktop interface and a CLI.

This project targets VJs, video editors, event production teams, and creators
with large local media collections. The current preview includes a Rust core,
CLI, and bilingual Tauri desktop search interface.

## Features

- Recursively index common image and video formats without following links.
- Split videos into configurable time windows and extract representative frames.
- Embed keyframes and text queries locally with MobileCLIP2 through ONNX Runtime.
- Store assets, segment ranges, frame paths, and vectors in local SQLite.
- Rank media segments with cosine similarity.
- Return direct file paths and start/end timestamps, not only a matching image.
- Model selection is explicit, so catalogs never silently mix embedding spaces.
- Switch the desktop interface between English and Simplified Chinese at runtime.
- Choose folders, inspect thumbnail results, and open indexed originals from the UI.
- Track indexing with live asset counts, current filename, segment progress, and a progress bar.
- Batch-extract video frames in one FFmpeg process per video without console windows.

## Requirements

- End users running a release binary do not need Rust.
- Rust 1.95 or newer only when building from source.
- `ffmpeg` and `ffprobe` available on `PATH`.
- Network access on first model use unless a local model directory is supplied.

The default model is `RuteNL/MobileCLIP2-S3-OpenCLIP-ONNX`. Model weights are
downloaded and cached by the inference library, not stored in this repository.
For offline or mirrored environments, pass `--model-dir` with a directory
containing the converted ONNX model files.

## Download

Windows desktop and CLI packages are available from
[GitHub Releases](https://github.com/WODE25500/shotharbor/releases). Keep
`DirectML.dll` beside `shotharbor-desktop.exe`. Model weights are downloaded on
first use.

## Build

```powershell
cargo build --release -p shotharbor-cli
cargo build --release -p shotharbor-desktop
```

## Use

Launch the desktop interface:

```powershell
.\target\release\shotharbor-desktop.exe
```

Use **Add folders** to build the local index, then describe the shot you want.
The language button in the sidebar switches immediately between English and
Chinese.

Index one or more files or directories:

```powershell
.\target\release\shotharbor.exe index "E:\Media" --interval 4
```

Search the local catalog:

```powershell
.\target\release\shotharbor.exe search "blue stage lights, slow motion"
```

Return JSON for a future UI or integration:

```powershell
.\target\release\shotharbor.exe search "crowd cheering" --json
```

Inspect catalog coverage:

```powershell
.\target\release\shotharbor.exe stats
```

The Windows build links ONNX Runtime into the executable and ships
`DirectML.dll` beside it. Keep both files together when moving a release build.

## Current limitations

- Videos are segmented into fixed time windows; scene-boundary detection is planned.
- Search uses exact local cosine ranking. A vector index and million-segment benchmarks are future work.
- The default MobileCLIP model is strongest for English semantic queries.
- GIFs and animated images are indexed as still images in this milestone.
- The CLI has no batch model-download progress UI yet.
- The desktop UI currently opens the original file at the beginning instead of
  seeking directly to the matched timestamp.
- RustSec reports the transitive `paste` macro as unmaintained; it currently has
  no known vulnerability and comes through the tokenizer and image dependency
  trees.

## Privacy

- Media is analyzed locally; no files are uploaded by ShotHarbor.
- The first model run may contact Hugging Face to download model files.
- The SQLite catalog and extracted frames contain local paths and media content.
  Do not publish the catalog or frame cache.

See [SECURITY.md](SECURITY.md) for vulnerability reporting.

