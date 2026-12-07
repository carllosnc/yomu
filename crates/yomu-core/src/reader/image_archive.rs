//! Reader for `.cbz` / `.zip` image archives and image folders.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use crate::error::{Result, YomuError};
use crate::library::MediaFormat;
use crate::natural_sort::natural_cmp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageSourceKind {
    Cbz,
    Folder,
}

/// Reads ordered image pages from a `.cbz` archive or an image folder.
#[derive(Debug, Clone)]
pub struct ImageArchiveReader {
    path: PathBuf,
    kind: ImageSourceKind,
    pages: Vec<String>,
}

impl ImageArchiveReader {
    /// Opens a `.cbz` archive or image folder and indexes its pages.
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_dir() {
            let mut pages = Vec::new();
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let entry_path = entry.path();
                if entry_path.is_file()
                    && MediaFormat::is_supported_image(&entry_path)
                    && let Some(name) = entry_path.file_name().and_then(|n| n.to_str())
                    && !name.starts_with('.')
                {
                    pages.push(name.to_string());
                }
            }
            pages.sort_by(|a, b| natural_cmp(a, b));
            return Ok(Self {
                path: path.to_path_buf(),
                kind: ImageSourceKind::Folder,
                pages,
            });
        }

        let file = fs::File::open(path)?;
        let archive = ZipArchive::new(file).map_err(|e| YomuError::Archive(e.to_string()))?;
        let mut pages = Vec::new();
        for i in 0..archive.len() {
            let name = archive
                .name_for_index(i)
                .ok_or_else(|| YomuError::Archive(format!("missing archive entry {i}")))?;
            if is_valid_archive_image(name) {
                pages.push(name.to_string());
            }
        }
        pages.sort_by(|a, b| natural_cmp(a, b));

        Ok(Self {
            path: path.to_path_buf(),
            kind: ImageSourceKind::Cbz,
            pages,
        })
    }

    /// Total number of indexed image pages.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Ordered page names (or relative paths inside the archive).
    pub fn page_names(&self) -> &[String] {
        &self.pages
    }

    /// Reads raw image bytes for the given 0-based page index.
    pub fn page_bytes(&self, index: usize) -> Result<Vec<u8>> {
        let name = self.pages.get(index).ok_or_else(|| {
            YomuError::InvalidState(format!(
                "page index {index} out of bounds ({})",
                self.pages.len()
            ))
        })?;

        match self.kind {
            ImageSourceKind::Folder => Ok(fs::read(self.path.join(name))?),
            ImageSourceKind::Cbz => {
                let file = fs::File::open(&self.path)?;
                let mut archive =
                    ZipArchive::new(file).map_err(|e| YomuError::Archive(e.to_string()))?;
                let mut entry = archive
                    .by_name(name)
                    .map_err(|e| YomuError::Archive(e.to_string()))?;
                let mut buf = Vec::with_capacity(entry.size() as usize);
                entry.read_to_end(&mut buf)?;
                Ok(buf)
            }
        }
    }

    /// Reads raw image bytes for the cover (first page), if any.
    pub fn cover_bytes(&self) -> Result<Option<Vec<u8>>> {
        if self.pages.is_empty() {
            return Ok(None);
        }
        self.page_bytes(0).map(Some)
    }
}

fn is_valid_archive_image(name: &str) -> bool {
    if name.ends_with('/') {
        return false;
    }
    let has_ignored_segment = name
        .split(['/', '\\'])
        .any(|seg| seg == "__MACOSX" || seg.starts_with('.'));
    if has_ignored_segment {
        return false;
    }
    MediaFormat::is_supported_image(Path::new(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    fn create_test_cbz(path: &Path, entries: &[(&str, &[u8])]) {
        let file = fs::File::create(path).expect("create cbz");
        let mut zip = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        for (name, bytes) in entries {
            zip.start_file(*name, opts).expect("start file");
            zip.write_all(bytes).expect("write");
        }
        zip.finish().expect("finish");
    }

    #[test]
    fn opens_cbz_ignores_macosx_and_xml_and_sorts_naturally() {
        let dir = TempDir::new().expect("tempdir");
        let cbz = dir.path().join("manga.cbz");
        create_test_cbz(
            &cbz,
            &[
                ("__MACOSX/._01.png", b"junk"),
                ("ComicInfo.xml", b"<xml/>"),
                ("10.png", b"p10"),
                ("2.png", b"p2"),
                ("1.jpg", b"p1"),
            ],
        );

        let reader = ImageArchiveReader::open(&cbz).expect("open cbz");
        assert_eq!(reader.page_count(), 3);
        assert_eq!(reader.page_names(), &["1.jpg", "2.png", "10.png"]);
        assert_eq!(reader.cover_bytes().expect("cover"), Some(b"p1".to_vec()));
        assert_eq!(reader.page_bytes(2).expect("page 2"), b"p10");
    }

    #[test]
    fn opens_image_folder_and_reads_pages() {
        let dir = TempDir::new().expect("tempdir");
        let folder = dir.path().join("ch1");
        fs::create_dir_all(&folder).expect("mkdir");
        fs::write(folder.join("02.webp"), b"w2").expect("write");
        fs::write(folder.join("01.png"), b"p1").expect("write");
        fs::write(folder.join("notes.txt"), b"ignore").expect("write");

        let reader = ImageArchiveReader::open(&folder).expect("open folder");
        assert_eq!(reader.page_count(), 2);
        assert_eq!(reader.page_names(), &["01.png", "02.webp"]);
        assert_eq!(reader.page_bytes(0).expect("page 0"), b"p1");
    }

    #[test]
    fn corrupted_cbz_returns_error_without_panic() {
        let dir = TempDir::new().expect("tempdir");
        let cbz = dir.path().join("broken.cbz");
        fs::write(&cbz, b"not a zip archive").expect("write");

        let res = ImageArchiveReader::open(&cbz);
        assert!(res.is_err());
    }
}
