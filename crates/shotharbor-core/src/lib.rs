mod catalog;
mod embedding;
mod error;
mod media;
mod model;

pub use catalog::Catalog;
#[cfg(feature = "clip")]
pub use embedding::ClipEmbedder;
pub use embedding::EmbeddingProvider;
pub use error::{Result, ShotHarborError};
pub use model::{
    AssetKind, CatalogStats, DEFAULT_MODEL_ID, IndexAssetOutcome, IndexEvent, IndexOptions,
    IndexReport, SearchResult,
};
