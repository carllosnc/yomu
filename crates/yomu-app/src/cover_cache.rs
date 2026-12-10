//! Disk-backed cover thumbnail cache generated in background tasks.

use std::fs;
use std::path::{Path, PathBuf};

use image::DynamicImage;
use image::imageops::FilterType;
use sha2::{Digest, Sha256};
use tracing::warn;
use yomu_core::{ImageArchiveReader, MediaFormat, PdfReader, TextBookReader};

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
        hasher.update(b"v2:");
        hasher.update(item_key.as_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        self.dir.join(format!("{hex}.png"))
    }

    /// Removes cached thumbnail and page count files for `item_key`, if present.
    pub fn invalidate(&self, item_key: &str) {
        let thumb_path = self.cached_path(item_key);
        let pages_path = thumb_path.with_extension("pages");
        let _ = fs::remove_file(thumb_path);
        let _ = fs::remove_file(pages_path);
    }

    /// Returns the cached page count for `item_key`, if already stored on disk.
    pub fn cached_page_count(&self, item_key: &str) -> Option<usize> {
        let path = self.cached_path(item_key).with_extension("pages");
        fs::read_to_string(path).ok()?.trim().parse().ok()
    }

    /// Returns the cached thumbnail path if present, or extracts and resizes the cover.
    #[cfg(test)]
    pub fn get_or_generate(
        &self,
        item_key: &str,
        item_path: &Path,
        format: MediaFormat,
    ) -> Option<PathBuf> {
        self.load_or_generate_metadata(item_key, item_path, format)
            .0
    }

    /// Loads or generates both cover thumbnail and page count in a single file open.
    pub fn load_or_generate_metadata(
        &self,
        item_key: &str,
        item_path: &Path,
        format: MediaFormat,
    ) -> (Option<PathBuf>, Option<usize>) {
        let out_path = self.cached_path(item_key);
        let has_cover = out_path.exists();
        let is_paged = is_paged_format(format);
        let cached_count = if is_paged {
            self.cached_page_count(item_key)
        } else {
            None
        };

        if has_cover && (!is_paged || cached_count.is_some()) {
            return (Some(out_path), cached_count);
        }

        let need_cover = !has_cover;
        let need_count = is_paged && cached_count.is_none();

        let (decoded_cover, fetched_count) = match format {
            MediaFormat::Pdf => match PdfReader::open(item_path) {
                Ok(reader) => {
                    let count = need_count.then(|| reader.page_count());
                    let img = if need_cover {
                        reader
                            .cover_rgba()
                            .ok()
                            .flatten()
                            .and_then(|p| image::RgbaImage::from_raw(p.width, p.height, p.rgba))
                            .map(DynamicImage::ImageRgba8)
                    } else {
                        None
                    };
                    (img, count)
                }
                Err(_) => (None, None),
            },
            MediaFormat::Cbz
            | MediaFormat::Cbr
            | MediaFormat::Cb7
            | MediaFormat::Cbt
            | MediaFormat::ImageFolder => match ImageArchiveReader::open(item_path) {
                Ok(reader) => {
                    let count = need_count.then(|| reader.page_count());
                    let img = if need_cover {
                        reader
                            .cover_bytes()
                            .ok()
                            .flatten()
                            .and_then(|bytes| decode_cover_bytes(&bytes, item_path))
                    } else {
                        None
                    };
                    (img, count)
                }
                Err(_) => (None, None),
            },
            MediaFormat::Epub | MediaFormat::Mobi => {
                let img = if need_cover {
                    TextBookReader::open(item_path)
                        .ok()
                        .and_then(|r| r.cover_bytes().ok().flatten())
                        .and_then(|bytes| decode_cover_bytes(&bytes, item_path))
                } else {
                    None
                };
                (img, None)
            }
            MediaFormat::Txt | MediaFormat::Md => (None, None),
        };

        let final_count = cached_count.or_else(|| {
            if let Some(count) = fetched_count {
                if fs::create_dir_all(&self.dir).is_ok() {
                    let path = out_path.with_extension("pages");
                    let _ = fs::write(path, count.to_string());
                }
                Some(count)
            } else {
                None
            }
        });

        let final_cover = if has_cover {
            Some(out_path)
        } else if let Some(decoded) = decoded_cover {
            self.save_cover_image(&out_path, decoded)
        } else {
            None
        };

        (final_cover, final_count)
    }

    fn save_cover_image(&self, out_path: &Path, decoded: DynamicImage) -> Option<PathBuf> {
        let resized = decoded.resize(THUMB_MAX_WIDTH, THUMB_MAX_HEIGHT, FilterType::Triangle);
        if let Err(err) = fs::create_dir_all(&self.dir) {
            warn!(dir = %self.dir.display(), error = %err, "Failed to create cover cache dir");
            return None;
        }
        if let Err(err) = resized.save_with_format(out_path, image::ImageFormat::Png) {
            warn!(path = %out_path.display(), error = %err, "Failed to write cover thumbnail");
            return None;
        }
        Some(out_path.to_path_buf())
    }
}

fn is_paged_format(format: MediaFormat) -> bool {
    matches!(
        format,
        MediaFormat::Pdf
            | MediaFormat::Cbz
            | MediaFormat::Cbr
            | MediaFormat::Cb7
            | MediaFormat::Cbt
            | MediaFormat::ImageFolder
    )
}

fn decode_cover_bytes(bytes: &[u8], item_path: &Path) -> Option<DynamicImage> {
    match image::load_from_memory(bytes) {
        Ok(img) => Some(img),
        Err(err) => {
            warn!(path = %item_path.display(), error = %err, "Failed to decode cover image");
            None
        }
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

        fs::write(thumb.with_extension("pages"), "5").expect("write pages");
        cache.invalidate(key);
        assert!(!thumb.exists());
        assert!(cache.cached_page_count(key).is_none());
    }

    #[test]
    fn generates_png_thumbnail_for_pdf() {
        let dir = TempDir::new().expect("tempdir");
        let cache = CoverCache::at_dir(dir.path().join("cache"));
        let pdf_path = dir.path().join("doc.pdf");

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let o1 = pdf.len();
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        let o2 = pdf.len();
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        let o3 = pdf.len();
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 120 180] >>\nendobj\n",
        );
        let xref_pos = pdf.len();
        pdf.extend_from_slice(
            format!(
                "xref\n0 4\n0000000000 65535 f \n{o1:010} 00000 n \n{o2:010} 00000 n \n{o3:010} 00000 n \ntrailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
            )
            .as_bytes(),
        );
        fs::write(&pdf_path, pdf).expect("write pdf");

        let thumb = cache
            .get_or_generate("doc.pdf", &pdf_path, MediaFormat::Pdf)
            .expect("pdf thumbnail generated");
        assert!(thumb.exists());
    }
}
