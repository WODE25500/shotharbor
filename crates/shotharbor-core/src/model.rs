use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const DEFAULT_MODEL_ID: &str = "RuteNL/MobileCLIP2-S3-OpenCLIP-ONNX";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Image,
    Video,
}

#[derive(Debug, Clone)]
pub struct IndexOptions {
    pub interval_seconds: u64,
    pub model_id: String,
}

impl IndexOptions {
    pub fn new(model_id: impl Into<String>, interval_seconds: u64) -> Self {
        Self {
            interval_seconds,
            model_id: model_id.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IndexReport {
    pub assets_discovered: u64,
    pub assets_indexed: u64,
    pub assets_skipped: u64,
    pub segments_indexed: u64,
    pub warnings: Vec<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone)]
pub enum IndexEvent {
    AssetStarted {
        position: usize,
        total: usize,
        path: PathBuf,
    },
    AssetProgress {
        position: usize,
        total: usize,
        path: PathBuf,
        segments_done: usize,
        segments_total: usize,
    },
    AssetFinished {
        position: usize,
        total: usize,
        path: PathBuf,
        kind: AssetKind,
        outcome: IndexAssetOutcome,
        segments: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexAssetOutcome {
    Indexed,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchResult {
    pub score: f32,
    pub asset_path: PathBuf,
    pub kind: AssetKind,
    pub start_ms: u64,
    pub end_ms: u64,
    pub frame_path: PathBuf,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogStats {
    pub assets: u64,
    pub segments: u64,
    pub models: Vec<String>,
}
