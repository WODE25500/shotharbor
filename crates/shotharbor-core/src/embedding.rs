#[cfg(feature = "clip")]
use std::path::Path;

use image::DynamicImage;
#[cfg(feature = "clip")]
use open_clip_inference::Clip;

use crate::error::Result;
#[cfg(feature = "clip")]
use crate::error::ShotHarborError;

pub trait EmbeddingProvider {
    fn model_id(&self) -> &str;
    fn embed_image(&self, image: &DynamicImage) -> Result<Vec<f32>>;
    fn embed_text(&self, text: &str) -> Result<Vec<f32>>;
}

#[cfg(feature = "clip")]
pub struct ClipEmbedder {
    clip: Clip,
    model_id: String,
}

#[cfg(feature = "clip")]
impl ClipEmbedder {
    pub async fn from_hf(model_id: &str) -> Result<Self> {
        let clip = Clip::from_hf(model_id)
            .build()
            .await
            .map_err(|error| ShotHarborError::Model(error.to_string()))?;
        Ok(Self {
            clip,
            model_id: model_id.to_owned(),
        })
    }

    pub fn from_local_dir(model_dir: &Path, model_id: &str) -> Result<Self> {
        let clip = Clip::from_local_dir(model_dir)
            .build()
            .map_err(|error| ShotHarborError::Model(error.to_string()))?;
        Ok(Self {
            clip,
            model_id: model_id.to_owned(),
        })
    }
}

#[cfg(feature = "clip")]
impl EmbeddingProvider for ClipEmbedder {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn embed_image(&self, image: &DynamicImage) -> Result<Vec<f32>> {
        self.clip
            .vision
            .embed_image(image)
            .map(|embedding| embedding.iter().copied().collect())
            .map_err(|error| ShotHarborError::Model(error.to_string()))
    }

    fn embed_text(&self, text: &str) -> Result<Vec<f32>> {
        self.clip
            .text
            .embed_text(text)
            .map(|embedding| embedding.iter().copied().collect())
            .map_err(|error| ShotHarborError::Model(error.to_string()))
    }
}
