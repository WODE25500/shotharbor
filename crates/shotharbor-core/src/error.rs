use std::io;
use std::path::PathBuf;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, ShotHarborError>;

#[derive(Debug, Error)]
pub enum ShotHarborError {
    #[error("at least one media path is required")]
    NoPaths,

    #[error("interval must be greater than zero seconds")]
    InvalidInterval,

    #[error("query must not be empty")]
    EmptyQuery,

    #[error("filesystem operation `{operation}` failed for {path}: {source}")]
    Io {
        operation: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("catalog operation failed: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("unsupported schema version {0}")]
    UnsupportedSchema(i32),

    #[error("unsupported or non-regular media entry: {0}")]
    UnsupportedEntry(PathBuf),

    #[error("FFmpeg or FFprobe is not available on PATH: {0}")]
    FfmpegUnavailable(String),

    #[error("{program} failed for {path}: {message}")]
    FfmpegFailed {
        program: &'static str,
        path: PathBuf,
        message: String,
    },

    #[error("cannot parse FFprobe output for {path}: {message}")]
    ProbeParse { path: PathBuf, message: String },

    #[error("model inference failed: {0}")]
    Model(String),

    #[error("embedding has invalid shape or length")]
    InvalidEmbedding,

    #[error("catalog contains multiple models; pass --model explicitly: {0}")]
    AmbiguousModel(String),

    #[error("model not found in catalog: {0}")]
    ModelNotFound(String),
}

impl ShotHarborError {
    pub(crate) fn io(operation: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            operation,
            path: path.into(),
            source,
        }
    }
}
