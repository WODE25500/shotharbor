use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};

use crate::embedding::EmbeddingProvider;
use crate::error::{Result, ShotHarborError};
use crate::media::{
    collect_media_files, extract_video_frames, media_kind, probe_media, segment_bounds,
};
use crate::model::{
    AssetKind, CatalogStats, IndexAssetOutcome, IndexEvent, IndexOptions, IndexReport, SearchResult,
};

const SCHEMA_VERSION: i32 = 1;
const SCHEMA: &str = r#"
CREATE TABLE assets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    indexed_at INTEGER NOT NULL
);

CREATE TABLE segments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    frame_path TEXT NOT NULL,
    embedding BLOB NOT NULL,
    embedding_dim INTEGER NOT NULL,
    model_id TEXT NOT NULL,
    UNIQUE(asset_id, ordinal)
);

CREATE INDEX segments_model_idx ON segments(model_id);
CREATE INDEX segments_asset_idx ON segments(asset_id);
"#;

#[derive(Debug)]
struct PreparedSegment {
    ordinal: usize,
    start_ms: u64,
    end_ms: u64,
    frame_path: PathBuf,
    embedding: Vec<f32>,
}

#[derive(Debug)]
struct PreparedAsset {
    path: PathBuf,
    kind: AssetKind,
    size_bytes: u64,
    modified_at: i64,
    duration_ms: u64,
    width: u32,
    height: u32,
    model_id: String,
    segments: Vec<PreparedSegment>,
}

struct AssetInput<'a> {
    path: &'a Path,
    kind: AssetKind,
    size_bytes: u64,
    modified_at: i64,
}

struct PreparationContext<'a, F> {
    options: &'a IndexOptions,
    embedder: &'a dyn EmbeddingProvider,
    progress: &'a mut F,
    position: usize,
    total: usize,
}

pub struct Catalog {
    connection: Connection,
    frame_root: PathBuf,
}

impl Catalog {
    pub fn open(path: &Path, frame_root: &Path) -> Result<Self> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .map_err(|error| ShotHarborError::io("create catalog directory", parent, error))?;
        }
        fs::create_dir_all(frame_root)
            .map_err(|error| ShotHarborError::io("create frame cache", frame_root, error))?;
        let frame_root = dunce::canonicalize(frame_root)
            .map_err(|error| ShotHarborError::io("canonicalize frame cache", frame_root, error))?;
        let connection = Connection::open(path)?;
        configure(&connection)?;
        migrate(&connection)?;
        Ok(Self {
            connection,
            frame_root,
        })
    }

    pub fn index_paths<F>(
        &mut self,
        paths: &[PathBuf],
        options: &IndexOptions,
        embedder: &dyn EmbeddingProvider,
        mut progress: F,
    ) -> Result<IndexReport>
    where
        F: FnMut(IndexEvent),
    {
        if paths.is_empty() {
            return Err(ShotHarborError::NoPaths);
        }
        if options.interval_seconds == 0 {
            return Err(ShotHarborError::InvalidInterval);
        }
        if embedder.model_id() != options.model_id {
            return Err(ShotHarborError::Model(format!(
                "embedder model {} does not match requested model {}",
                embedder.model_id(),
                options.model_id
            )));
        }
        let started = Instant::now();
        let files: Vec<PathBuf> = collect_media_files(paths)?
            .into_iter()
            .filter(|path| !path.starts_with(&self.frame_root))
            .collect();
        let mut report = IndexReport {
            assets_discovered: files.len() as u64,
            assets_indexed: 0,
            assets_skipped: 0,
            segments_indexed: 0,
            warnings: Vec::new(),
            elapsed_ms: 0,
        };

        for (position, path) in files.iter().enumerate() {
            let position = position + 1;
            let total = files.len();
            progress(IndexEvent::AssetStarted {
                position,
                total,
                path: path.clone(),
            });
            let kind = media_kind(path)
                .ok_or_else(|| ShotHarborError::UnsupportedEntry(path.to_path_buf()))?;
            let metadata = fs::metadata(path)
                .map_err(|error| ShotHarborError::io("read media metadata", path, error))?;
            let size_bytes = metadata.len();
            let modified_at = metadata
                .modified()
                .ok()
                .and_then(system_time_to_unix)
                .unwrap_or_default();

            if self.is_unchanged(path, size_bytes, modified_at, &options.model_id)? {
                report.assets_skipped += 1;
                progress(IndexEvent::AssetFinished {
                    position,
                    total,
                    path: path.clone(),
                    kind,
                    outcome: IndexAssetOutcome::Skipped,
                    segments: 0,
                });
                continue;
            }

            let mut preparation = PreparationContext {
                options,
                embedder,
                progress: &mut progress,
                position,
                total,
            };
            match self.prepare_asset(
                AssetInput {
                    path,
                    kind,
                    size_bytes,
                    modified_at,
                },
                &mut preparation,
            ) {
                Ok(asset) => {
                    let segment_count = asset.segments.len();
                    self.store_asset(asset)?;
                    report.assets_indexed += 1;
                    report.segments_indexed += segment_count as u64;
                    progress(IndexEvent::AssetFinished {
                        position,
                        total,
                        path: path.clone(),
                        kind,
                        outcome: IndexAssetOutcome::Indexed,
                        segments: segment_count,
                    });
                }
                Err(error) => {
                    report.warnings.push(format!("{}: {error}", path.display()));
                    progress(IndexEvent::AssetFinished {
                        position,
                        total,
                        path: path.clone(),
                        kind,
                        outcome: IndexAssetOutcome::Failed,
                        segments: 0,
                    });
                }
            }
        }
        report.elapsed_ms = elapsed_millis(started);
        Ok(report)
    }

    pub fn search(
        &self,
        query: &str,
        model_id: &str,
        embedder: &dyn EmbeddingProvider,
        limit: usize,
    ) -> Result<Vec<SearchResult>> {
        let query = query.trim();
        if query.is_empty() {
            return Err(ShotHarborError::EmptyQuery);
        }
        if limit == 0 {
            return Ok(Vec::new());
        }
        if embedder.model_id() != model_id {
            return Err(ShotHarborError::Model(format!(
                "embedder model {} does not match catalog model {model_id}",
                embedder.model_id()
            )));
        }

        let query_embedding = normalize(embedder.embed_text(query)?);
        let mut statement = self.connection.prepare(
            r#"
            SELECT s.start_ms, s.end_ms, s.frame_path, s.embedding,
                   s.embedding_dim, s.model_id, a.path, a.kind
            FROM segments s
            JOIN assets a ON a.id = s.asset_id
            WHERE s.model_id = ?1
            "#,
        )?;
        let rows = statement.query_map(params![model_id], |row| {
            Ok((
                row.get::<_, i64>(0)?.max(0) as u64,
                row.get::<_, i64>(1)?.max(0) as u64,
                PathBuf::from(row.get::<_, String>(2)?),
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, i64>(4)?.max(0) as usize,
                row.get::<_, String>(5)?,
                PathBuf::from(row.get::<_, String>(6)?),
                row.get::<_, String>(7)?,
            ))
        })?;

        let mut results = Vec::new();
        let mut found_segment = false;
        let mut found_comparable_embedding = false;
        for row in rows {
            found_segment = true;
            let (start_ms, end_ms, frame_path, bytes, dimension, model_id, asset_path, kind) = row?;
            let embedding = decode_embedding(&bytes, dimension)?;
            if embedding.len() != query_embedding.len() {
                continue;
            }
            found_comparable_embedding = true;
            let score = dot(&normalize(embedding), &query_embedding);
            results.push(SearchResult {
                score,
                asset_path,
                kind: parse_kind(&kind)?,
                start_ms,
                end_ms,
                frame_path,
                model_id,
            });
        }
        if !found_segment {
            return Err(ShotHarborError::ModelNotFound(model_id.to_owned()));
        }
        if !found_comparable_embedding {
            return Err(ShotHarborError::InvalidEmbedding);
        }
        results.sort_by(|left, right| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        results.truncate(limit);
        Ok(results)
    }

    pub fn models(&self) -> Result<Vec<String>> {
        let mut statement = self
            .connection
            .prepare("SELECT DISTINCT model_id FROM segments ORDER BY model_id")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn stats(&self) -> Result<CatalogStats> {
        let assets = count(&self.connection, "assets")?;
        let segments = count(&self.connection, "segments")?;
        Ok(CatalogStats {
            assets,
            segments,
            models: self.models()?,
        })
    }

    pub fn contains_asset(&self, path: &Path) -> Result<bool> {
        let exists: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM assets WHERE path = ?1)",
            params![path.to_string_lossy().as_ref()],
            |row| row.get(0),
        )?;
        Ok(exists)
    }

    fn is_unchanged(
        &self,
        path: &Path,
        size_bytes: u64,
        modified_at: i64,
        model_id: &str,
    ) -> Result<bool> {
        let path_text = path.to_string_lossy();
        let count: i64 = self.connection.query_row(
            r#"
            SELECT COUNT(s.id)
            FROM assets a
            LEFT JOIN segments s ON s.asset_id = a.id AND s.model_id = ?4
            WHERE a.path = ?1 AND a.size_bytes = ?2 AND a.modified_at = ?3
            "#,
            params![path_text.as_ref(), size_bytes as i64, modified_at, model_id],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    fn prepare_asset<F>(
        &self,
        input: AssetInput<'_>,
        context: &mut PreparationContext<'_, F>,
    ) -> Result<PreparedAsset>
    where
        F: FnMut(IndexEvent),
    {
        let path = input.path;
        let info = probe_media(path, input.kind)?;
        let mut segments = Vec::new();
        match input.kind {
            AssetKind::Image => {
                let image = image::open(path).map_err(|error| {
                    ShotHarborError::Model(format!(
                        "cannot decode image {}: {error}",
                        path.display()
                    ))
                })?;
                segments.push(PreparedSegment {
                    ordinal: 0,
                    start_ms: 0,
                    end_ms: 0,
                    frame_path: path.to_path_buf(),
                    embedding: context.embedder.embed_image(&image)?,
                });
                (context.progress)(IndexEvent::AssetProgress {
                    position: context.position,
                    total: context.total,
                    path: path.to_path_buf(),
                    segments_done: 1,
                    segments_total: 1,
                });
            }
            AssetKind::Video => {
                let mut bounds = segment_bounds(info.duration_ms, context.options.interval_seconds);
                let frame_directory = self.frame_directory(path);
                let mut frames =
                    extract_video_frames(path, context.options.interval_seconds, &frame_directory)?;
                frames.truncate(bounds.len());
                bounds.truncate(frames.len());
                let segments_total = frames.len();
                for (ordinal, (frame_path, (start_ms, end_ms))) in
                    frames.into_iter().zip(bounds).enumerate()
                {
                    let image = image::open(&frame_path).map_err(|error| {
                        ShotHarborError::Model(format!(
                            "cannot decode extracted frame {}: {error}",
                            frame_path.display()
                        ))
                    })?;
                    segments.push(PreparedSegment {
                        ordinal,
                        start_ms,
                        end_ms,
                        frame_path,
                        embedding: context.embedder.embed_image(&image)?,
                    });
                    (context.progress)(IndexEvent::AssetProgress {
                        position: context.position,
                        total: context.total,
                        path: path.to_path_buf(),
                        segments_done: ordinal + 1,
                        segments_total,
                    });
                }
            }
        }
        Ok(PreparedAsset {
            path: path.to_path_buf(),
            kind: input.kind,
            size_bytes: input.size_bytes,
            modified_at: input.modified_at,
            duration_ms: info.duration_ms,
            width: info.width,
            height: info.height,
            model_id: context.options.model_id.clone(),
            segments,
        })
    }

    fn frame_directory(&self, path: &Path) -> PathBuf {
        let key = blake3::hash(path.to_string_lossy().as_bytes()).to_hex();
        self.frame_root.join(&key.to_string()[..16])
    }

    fn store_asset(&mut self, asset: PreparedAsset) -> Result<()> {
        let transaction = self.connection.transaction()?;
        let now = unix_timestamp();
        let asset_id: i64 = transaction.query_row(
            r#"
            INSERT INTO assets (
                path, kind, size_bytes, modified_at, duration_ms,
                width, height, indexed_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(path) DO UPDATE SET
                kind = excluded.kind,
                size_bytes = excluded.size_bytes,
                modified_at = excluded.modified_at,
                duration_ms = excluded.duration_ms,
                width = excluded.width,
                height = excluded.height,
                indexed_at = excluded.indexed_at
            RETURNING id
            "#,
            params![
                asset.path.to_string_lossy(),
                kind_text(&asset.kind),
                asset.size_bytes.min(i64::MAX as u64) as i64,
                asset.modified_at,
                asset.duration_ms.min(i64::MAX as u64) as i64,
                asset.width,
                asset.height,
                now
            ],
            |row| row.get(0),
        )?;
        transaction.execute(
            "DELETE FROM segments WHERE asset_id = ?1",
            params![asset_id],
        )?;
        for segment in asset.segments {
            let bytes = encode_embedding(&segment.embedding);
            transaction.execute(
                r#"
                INSERT INTO segments (
                    asset_id, ordinal, start_ms, end_ms, frame_path,
                    embedding, embedding_dim, model_id
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                "#,
                params![
                    asset_id,
                    segment.ordinal as i64,
                    segment.start_ms.min(i64::MAX as u64) as i64,
                    segment.end_ms.min(i64::MAX as u64) as i64,
                    segment.frame_path.to_string_lossy(),
                    bytes,
                    segment.embedding.len() as i64,
                    asset.model_id
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

fn configure(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        r#"
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;
        "#,
    )?;
    Ok(())
}

fn migrate(connection: &Connection) -> Result<()> {
    let version: i32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(ShotHarborError::UnsupportedSchema(version));
    }
    if version == 0 {
        connection.execute_batch(SCHEMA)?;
        connection.execute_batch("PRAGMA user_version = 1;")?;
    }
    Ok(())
}

fn count(connection: &Connection, table: &str) -> Result<u64> {
    let query = match table {
        "assets" => "SELECT COUNT(*) FROM assets",
        "segments" => "SELECT COUNT(*) FROM segments",
        _ => return Err(ShotHarborError::Database(rusqlite::Error::InvalidQuery)),
    };
    let value: i64 = connection.query_row(query, [], |row| row.get(0))?;
    Ok(value.max(0) as u64)
}

fn kind_text(kind: &AssetKind) -> &'static str {
    match kind {
        AssetKind::Image => "image",
        AssetKind::Video => "video",
    }
}

fn parse_kind(value: &str) -> Result<AssetKind> {
    match value {
        "image" => Ok(AssetKind::Image),
        "video" => Ok(AssetKind::Video),
        other => Err(ShotHarborError::Database(
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                std::io::Error::other(format!("unknown asset kind {other}")).into(),
            ),
        )),
    }
}

fn encode_embedding(embedding: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(embedding.len() * 4);
    for value in embedding {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn decode_embedding(bytes: &[u8], dimension: usize) -> Result<Vec<f32>> {
    if bytes.len() != dimension.saturating_mul(4) {
        return Err(ShotHarborError::InvalidEmbedding);
    }
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect())
}

fn normalize(mut vector: Vec<f32>) -> Vec<f32> {
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut vector {
            *value /= norm;
        }
    }
    vector
}

fn dot(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .zip(right)
        .map(|(left, right)| left * right)
        .sum()
}

fn unix_timestamp() -> i64 {
    system_time_to_unix(SystemTime::now()).unwrap_or_default()
}

fn system_time_to_unix(time: SystemTime) -> Option<i64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_secs()).ok())
}

fn elapsed_millis(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use image::{DynamicImage, GenericImageView, Rgb, RgbImage};
    use tempfile::tempdir;

    use super::Catalog;
    use crate::embedding::EmbeddingProvider;
    use crate::error::Result;
    use crate::model::{AssetKind, IndexOptions};

    const TEST_MODEL: &str = "test/color-model";

    struct ColorEmbedder;

    impl EmbeddingProvider for ColorEmbedder {
        fn model_id(&self) -> &str {
            TEST_MODEL
        }

        fn embed_image(&self, image: &DynamicImage) -> Result<Vec<f32>> {
            let (width, height) = image.dimensions();
            let mut sums = [0_f64; 3];
            let mut count = 0_f64;
            for y in 0..height {
                for x in 0..width {
                    let pixel = image.get_pixel(x, y);
                    sums[0] += f64::from(pixel[0]);
                    sums[1] += f64::from(pixel[1]);
                    sums[2] += f64::from(pixel[2]);
                    count += 1.0;
                }
            }
            Ok(sums
                .into_iter()
                .map(|sum| (sum / count / 255.0) as f32)
                .collect())
        }

        fn embed_text(&self, text: &str) -> Result<Vec<f32>> {
            let query = text.to_lowercase();
            if query.contains("blue") {
                Ok(vec![0.0, 0.0, 1.0])
            } else if query.contains("red") {
                Ok(vec![1.0, 0.0, 0.0])
            } else {
                Ok(vec![0.5, 0.5, 0.5])
            }
        }
    }

    fn write_solid_image(path: &Path, color: [u8; 3]) {
        let image = RgbImage::from_pixel(32, 32, Rgb(color));
        image.save(path).expect("save image fixture");
    }

    #[test]
    fn indexes_images_and_ranks_semantic_results() {
        let workspace = tempdir().expect("temporary workspace");
        let media = workspace.path().join("media");
        fs::create_dir_all(&media).expect("create media directory");
        let blue = media.join("blue.png");
        let red = media.join("red.png");
        write_solid_image(&blue, [0, 0, 255]);
        write_solid_image(&red, [255, 0, 0]);

        let catalog_path = workspace.path().join("catalog.db");
        let frame_root = workspace.path().join("frames");
        let mut catalog = Catalog::open(&catalog_path, &frame_root).expect("open catalog");
        let options = IndexOptions::new(TEST_MODEL, 4);
        let report = catalog
            .index_paths(
                std::slice::from_ref(&media),
                &options,
                &ColorEmbedder,
                |_| {},
            )
            .expect("index images");
        assert_eq!(report.assets_discovered, 2);
        assert_eq!(report.assets_indexed, 2);
        assert_eq!(report.segments_indexed, 2);
        assert!(report.warnings.is_empty());

        let blue_results = catalog
            .search("blue shot", TEST_MODEL, &ColorEmbedder, 10)
            .expect("search blue");
        assert_eq!(blue_results.len(), 2);
        assert!(blue_results[0].asset_path.ends_with("blue.png"));
        assert!(blue_results[0].score > blue_results[1].score);
        assert_eq!(blue_results[0].kind, AssetKind::Image);

        let red_results = catalog
            .search("red shot", TEST_MODEL, &ColorEmbedder, 1)
            .expect("search red");
        assert_eq!(red_results.len(), 1);
        assert!(red_results[0].asset_path.ends_with("red.png"));

        let second_report = catalog
            .index_paths(
                std::slice::from_ref(&media),
                &options,
                &ColorEmbedder,
                |_| {},
            )
            .expect("reindex unchanged images");
        assert_eq!(second_report.assets_skipped, 2);
        assert_eq!(second_report.assets_indexed, 0);
    }

    #[test]
    fn stats_report_catalog_coverage() {
        let workspace = tempdir().expect("temporary workspace");
        let media = workspace.path().join("media");
        fs::create_dir_all(&media).expect("create media directory");
        write_solid_image(&media.join("blue.png"), [0, 0, 255]);
        let catalog_path = workspace.path().join("catalog.db");
        let mut catalog =
            Catalog::open(&catalog_path, &workspace.path().join("frames")).expect("open catalog");
        catalog
            .index_paths(
                std::slice::from_ref(&media),
                &IndexOptions::new(TEST_MODEL, 4),
                &ColorEmbedder,
                |_| {},
            )
            .expect("index image");

        let stats = catalog.stats().expect("read stats");
        assert_eq!(stats.assets, 1);
        assert_eq!(stats.segments, 1);
        assert_eq!(stats.models, vec![TEST_MODEL.to_owned()]);
    }
}
