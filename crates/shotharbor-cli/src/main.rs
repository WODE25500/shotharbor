use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use directories::BaseDirs;
use shotharbor_core::{
    Catalog, ClipEmbedder, DEFAULT_MODEL_ID, IndexEvent, IndexOptions, ShotHarborError,
};

#[derive(Debug, Parser)]
#[command(
    name = "shotharbor",
    version,
    about = "Local semantic search for image and video shots"
)]
struct Cli {
    /// SQLite catalog path. Defaults to the system local data directory.
    #[arg(long, global = true)]
    catalog: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Index local image and video files.
    Index {
        #[arg(required = true)]
        paths: Vec<PathBuf>,

        /// Video segment length in seconds.
        #[arg(long, default_value_t = 4)]
        interval: u64,

        /// OpenCLIP-compatible model ID to use.
        #[arg(long, default_value = DEFAULT_MODEL_ID)]
        model: String,

        /// Load a converted model from this local directory instead of Hugging Face.
        #[arg(long)]
        model_dir: Option<PathBuf>,

        #[arg(long)]
        json: bool,
    },

    /// Search indexed shots with a natural-language query.
    Search {
        query: String,

        #[arg(short, long, default_value_t = 20)]
        limit: usize,

        /// Model ID; inferred when the catalog contains exactly one model.
        #[arg(long)]
        model: Option<String>,

        #[arg(long)]
        model_dir: Option<PathBuf>,

        #[arg(long)]
        json: bool,
    },

    /// Show catalog coverage and model information.
    Stats {
        #[arg(long)]
        json: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let catalog_path = cli.catalog.unwrap_or_else(default_catalog_path);
    let frame_root = frame_root_for(&catalog_path);
    let mut catalog = Catalog::open(&catalog_path, &frame_root)
        .with_context(|| format!("cannot open ShotHarbor catalog {}", catalog_path.display()))?;

    match cli.command {
        Command::Index {
            paths,
            interval,
            model,
            model_dir,
            json,
        } => {
            let embedder = load_embedder(&model, model_dir.as_deref()).await?;
            let options = IndexOptions::new(model, interval);
            let report = catalog.index_paths(&paths, &options, &embedder, |event| {
                if json {
                    return;
                }
                match event {
                    IndexEvent::AssetStarted {
                        position,
                        total,
                        path,
                    } => println!("[{position}/{total}] {}", path.display()),
                    IndexEvent::AssetProgress { .. } => {}
                    IndexEvent::AssetFinished { path, segments, .. } => {
                        println!("  indexed {segments} segment(s): {}", path.display())
                    }
                }
            })?;

            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Assets discovered: {}", report.assets_discovered);
                println!("Assets indexed: {}", report.assets_indexed);
                println!("Assets skipped: {}", report.assets_skipped);
                println!("Segments indexed: {}", report.segments_indexed);
                println!("Elapsed: {} ms", report.elapsed_ms);
                if !report.warnings.is_empty() {
                    println!("Warnings: {}", report.warnings.len());
                    for warning in &report.warnings {
                        println!("  - {warning}");
                    }
                }
            }
        }
        Command::Search {
            query,
            limit,
            model,
            model_dir,
            json,
        } => {
            let model_id = resolve_search_model(&catalog, model)?;
            let embedder = load_embedder(&model_id, model_dir.as_deref()).await?;
            let results = catalog.search(&query, &model_id, &embedder, limit)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&results)?);
            } else if results.is_empty() {
                println!("No matching shots.");
            } else {
                for (position, result) in results.iter().enumerate() {
                    println!(
                        "{:>2}. score {:.4} | {} - {}",
                        position + 1,
                        result.score,
                        format_time(result.start_ms),
                        format_time(result.end_ms)
                    );
                    println!("    {}", result.asset_path.display());
                    println!("    frame: {}", result.frame_path.display());
                }
            }
        }
        Command::Stats { json } => {
            let stats = catalog.stats()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&stats)?);
            } else {
                println!("Assets: {}", stats.assets);
                println!("Segments: {}", stats.segments);
                if stats.models.is_empty() {
                    println!("Models: none");
                } else {
                    println!("Models: {}", stats.models.join(", "));
                }
            }
        }
    }
    Ok(())
}

async fn load_embedder(model_id: &str, model_dir: Option<&Path>) -> Result<ClipEmbedder> {
    match model_dir {
        Some(directory) => ClipEmbedder::from_local_dir(directory, model_id)
            .with_context(|| format!("cannot load local model from {}", directory.display())),
        None => ClipEmbedder::from_hf(model_id)
            .await
            .with_context(|| format!("cannot load model {model_id} from Hugging Face")),
    }
}

fn resolve_search_model(catalog: &Catalog, explicit: Option<String>) -> Result<String> {
    if let Some(model) = explicit {
        return Ok(model);
    }
    let models = catalog.models()?;
    match models.as_slice() {
        [model] => Ok(model.clone()),
        [] => Err(anyhow!(ShotHarborError::ModelNotFound(
            "catalog has no indexed models".to_owned()
        ))),
        _ => Err(anyhow!(ShotHarborError::AmbiguousModel(models.join(", ")))),
    }
}

fn default_catalog_path() -> PathBuf {
    BaseDirs::new()
        .map(|directories| {
            directories
                .data_local_dir()
                .join("ShotHarbor")
                .join("catalog.db")
        })
        .unwrap_or_else(|| PathBuf::from("shotharbor.db"))
}

fn frame_root_for(catalog_path: &Path) -> PathBuf {
    catalog_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("frames")
}

fn format_time(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    let remainder = milliseconds % 1000;
    format!("{:02}:{:02}.{:03}", seconds / 60, seconds % 60, remainder)
}
