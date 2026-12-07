//! Disk-backed cover thumbnail cache generated in background tasks.

use std::fs;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use sha2::{Digest, Sha256};
use tracing::warn;
use yomu_core::{ImageArchiveReader, MediaFormat, TextBookReader};

const THUMB_MAX_WIDTH: u32 = 320;
const THUMB_MAX_HEIGHT: u32 = 480;

/// Manages cached PNG cover thumbnails under the OS cache directory.
#[derive(Debug, Clone)]
pub struct CoverCache {
    dir: PathBuf,
}

impl CoverCache {
    /// Creates a cache targeting the OS standard cache directory (`yomu/covers`).
    pub fn default_location() -> Self {
        let base = dirs::cache_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::at_dir(base.join("yomu").join("covers"))
    }

    /// Creates a cache rooted at `dir` (useful for tests).
    pub fn at_dir(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Returns the deterministic PNG thumbnail path for `item_key`.
    pub fn cached_path(&self, item_key: &str) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(item_key.as_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        self.dir.join(format!("{hex}.png"))
    }

    /// Returns the cached thumbnail path if present, or extracts and resizes the cover.
    pub fn get_or_generate(
        &self,
        item_key: &str,
        item_path: &Path,
        format: MediaFormat,
    ) -> Option<PathBuf> {
        let out_path = self.cached_path(item_key);
        if out_path.exists() {
            return Some(out_path);
        }

        let cover_bytes = match format {
            MediaFormat::Cbz | MediaFormat::ImageFolder => ImageArchiveReader::open(item_path)
                .ok()
                .and_then(|r| r.cover_bytes().ok().flatten()),
            MediaFormat::Epub => TextBookReader::open(item_path)
                .ok()
                .and_then(|r| r.cover_bytes().ok().flatten()),
            MediaFormat::Txt | MediaFormat::Md => None,
        }?;

        let decoded = match image::load_from_memory(&cover_bytes) {
            Ok(img) => img,
            Err(err) => {
                warn!(path = %item_path.display(), error = %err, "Failed to decode cover image");
                return None;
            }
        };

        let resized = decoded.resize(THUMB_MAX_WIDTH, THUMB_MAX_HEIGHT, FilterType::Triangle);
        if let Err(err) = fs::create_dir_all(&self.dir) {
            warn!(dir = %self.dir.display(), error = %err, "Failed to create cover cache dir");
            return None;
        }

        if let Err(err) = resized.save_with_format(&out_path, image::ImageFormat::Png) {
            warn!(path = %out_path.display(), error = %err, "Failed to write cover thumbnail");
            return None;
        }

        Some(out_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::fs;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn generates_and_reuses_png_thumbnail_for_cbz() {
        let dir = TempDir::new().expect("tempdir");
        let cache = CoverCache::at_dir(dir.path().join("cache"));
        let cbz = dir.path().join("test.cbz");

        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(400, 600);
        let mut png_bytes = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        )
        .expect("encode png");

        let file = fs::File::create(&cbz).expect("create cbz");
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file("01.png", SimpleFileOptions::default())
            .expect("start");
        zip.write_all(&png_bytes).expect("write");
        zip.finish().expect("finish");

        let key = "test.cbz";
        let thumb = cache
            .get_or_generate(key, &cbz, MediaFormat::Cbz)
            .expect("thumbnail generated");
        assert!(thumb.exists());
        assert_eq!(thumb, cache.cached_path(key));

        let dims = image::image_dimensions(&thumb).expect("read dims");
        assert!(dims.0 <= 320);
    }
}
