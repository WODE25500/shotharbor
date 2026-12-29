#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};

use base64::Engine as _;
use directories::BaseDirs;
use serde::Serialize;
use shotharbor_core::{
    Catalog, ClipEmbedder, DEFAULT_MODEL_ID, IndexAssetOutcome, IndexEvent, IndexOptions,
    SearchResult,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

struct LoadedModel {
    model_id: String,
    embedder: ClipEmbedder,
}

struct AppState {
    catalog: Mutex<Catalog>,
    model: Mutex<Option<LoadedModel>>,
    model_dir: Option<PathBuf>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiStats {
    assets: u64,
    segments: u64,
    models: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiSearchResult {
    score: f32,
    asset_path: String,
    file_name: String,
    kind: String,
    start_ms: u64,
    end_ms: u64,
    frame_data_url: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiIndexReport {
    assets_discovered: u64,
    assets_indexed: u64,
    assets_skipped: u64,
    segments_indexed: u64,
    elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiIndexProgress {
    total: usize,
    completed: usize,
    current_path: Option<String>,
    current_segment: usize,
    current_segment_total: usize,
    segments_indexed: u64,
    skipped: u64,
    failed: u64,
}

#[tauri::command]
async fn get_stats(state: State<'_, AppState>) -> Result<UiStats, String> {
    let stats = state.catalog.lock().await.stats().map_err(error_text)?;
    Ok(UiStats {
        assets: stats.assets,
        segments: stats.segments,
        models: stats.models,
    })
}

#[tauri::command]
async fn index_paths(
    paths: Vec<PathBuf>,
    interval: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UiIndexReport, String> {
    let model_id = DEFAULT_MODEL_ID.to_owned();
    let mut model_guard = state.model.lock().await;
    ensure_model(&mut model_guard, &model_id, state.model_dir.as_deref()).await?;
    let embedder = &model_guard
        .as_ref()
        .ok_or_else(|| "model was not loaded".to_owned())?
        .embedder;
    let options = IndexOptions::new(model_id, interval);
    let mut completed = 0_usize;
    let mut segments_indexed = 0_u64;
    let mut skipped = 0_u64;
    let mut failed = 0_u64;
    let mut total = 0_usize;
    let report = state
        .catalog
        .lock()
        .await
        .index_paths(&paths, &options, embedder, |event| match event {
            IndexEvent::AssetStarted {
                position: _,
                total: event_total,
                path,
            } => {
                total = event_total;
                emit_index_progress(
                    &app,
                    UiIndexProgress {
                        total,
                        completed,
                        current_path: Some(path.to_string_lossy().into_owned()),
                        current_segment: 0,
                        current_segment_total: 0,
                        segments_indexed,
                        skipped,
                        failed,
                    },
                );
            }
            IndexEvent::AssetProgress {
                position: _,
                total: event_total,
                path,
                segments_done,
                segments_total,
            } => {
                total = event_total;
                emit_index_progress(
                    &app,
                    UiIndexProgress {
                        total,
                        completed,
                        current_path: Some(path.to_string_lossy().into_owned()),
                        current_segment: segments_done,
                        current_segment_total: segments_total,
                        segments_indexed,
                        skipped,
                        failed,
                    },
                );
            }
            IndexEvent::AssetFinished {
                position: _,
                total: event_total,
                path: _,
                kind: _,
                outcome,
                segments,
            } => {
                total = event_total;
                completed += 1;
                match outcome {
                    IndexAssetOutcome::Indexed => segments_indexed += segments as u64,
                    IndexAssetOutcome::Skipped => skipped += 1,
                    IndexAssetOutcome::Failed => failed += 1,
                }
                emit_index_progress(
                    &app,
                    UiIndexProgress {
                        total,
                        completed,
                        current_path: None,
                        current_segment: 0,
                        current_segment_total: 0,
                        segments_indexed,
                        skipped,
                        failed,
                    },
                );
            }
        })
        .map_err(error_text)?;
    Ok(UiIndexReport {
        assets_discovered: report.assets_discovered,
        assets_indexed: report.assets_indexed,
        assets_skipped: report.assets_skipped,
        segments_indexed: report.segments_indexed,
        elapsed_ms: report.elapsed_ms,
    })
}

fn emit_index_progress(app: &AppHandle, progress: UiIndexProgress) {
    let _ = app.emit("index-progress", progress);
}

#[tauri::command]
async fn search(
    query: String,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<UiSearchResult>, String> {
    let model_id = {
        let catalog = state.catalog.lock().await;
        let models = catalog.models().map_err(error_text)?;
        match models.as_slice() {
            [model] => model.clone(),
            [] => return Ok(Vec::new()),
            _ => models
                .first()
                .cloned()
                .ok_or_else(|| "catalog contains no models".to_owned())?,
        }
    };
    let mut model_guard = state.model.lock().await;
    ensure_model(&mut model_guard, &model_id, state.model_dir.as_deref()).await?;
    let embedder = &model_guard
        .as_ref()
        .ok_or_else(|| "model was not loaded".to_owned())?
        .embedder;
    let results = state
        .catalog
        .lock()
        .await
        .search(&query, &model_id, embedder, limit.min(100))
        .map_err(error_text)?;
    Ok(results.into_iter().map(to_ui_result).collect())
}

#[tauri::command]
async fn open_asset(path: String, state: State<'_, AppState>) -> Result<(), String> {
    let asset_path = PathBuf::from(&path);
    let is_indexed = state
        .catalog
        .lock()
        .await
        .contains_asset(&asset_path)
        .map_err(error_text)?;
    if !is_indexed {
        return Err("asset is not present in the catalog".to_owned());
    }
    open::that(asset_path).map_err(|error| error.to_string())
}

async fn ensure_model(
    guard: &mut Option<LoadedModel>,
    model_id: &str,
    model_dir: Option<&Path>,
) -> Result<(), String> {
    if guard
        .as_ref()
        .is_some_and(|loaded| loaded.model_id == model_id)
    {
        return Ok(());
    }
    let embedder = match model_dir {
        Some(directory) => ClipEmbedder::from_local_dir(directory, model_id),
        None => ClipEmbedder::from_hf(model_id).await,
    }
    .map_err(error_text)?;
    *guard = Some(LoadedModel {
        model_id: model_id.to_owned(),
        embedder,
    });
    Ok(())
}

fn to_ui_result(result: SearchResult) -> UiSearchResult {
    let file_name = result
        .asset_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| result.asset_path.display().to_string());
    let frame_data_url = image_data_url(&result.frame_path);
    UiSearchResult {
        score: result.score,
        asset_path: result.asset_path.to_string_lossy().into_owned(),
        file_name,
        kind: format!("{:?}", result.kind).to_lowercase(),
        start_ms: result.start_ms,
        end_ms: result.end_ms,
        frame_data_url,
    }
}

fn image_data_url(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > 20 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let mime = match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/jpeg",
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn error_text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let base_directory = BaseDirs::new()
                .map(|directories| directories.data_local_dir().join("ShotHarbor"))
                .unwrap_or_else(|| PathBuf::from(".shotharbor"));
            let catalog = Catalog::open(
                &base_directory.join("catalog.db"),
                &base_directory.join("frames"),
            )?;
            let model_dir = std::env::var_os("SHOTHARBOR_MODEL_DIR")
                .map(PathBuf::from)
                .or_else(|| {
                    let candidate = base_directory.join("models").join(DEFAULT_MODEL_ID);
                    candidate.is_dir().then_some(candidate)
                });
            app.manage(AppState {
                catalog: Mutex::new(catalog),
                model: Mutex::new(None),
                model_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_stats,
            index_paths,
            search,
            open_asset
        ])
        .run(tauri::generate_context!())
        .expect("failed to run ShotHarbor desktop application");
}
