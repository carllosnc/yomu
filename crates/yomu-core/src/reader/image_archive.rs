//! Reader for `.cbz` / `.zip` image archives and image folders.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use zip::ZipArchive;

use crate::error::{Result, YomuError};
use crate::library::MediaFormat;
use crate::natural_sort::natural_cmp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageSourceKind {
    Cbz,
    Cbr,
    Cb7,
    Cbt,
    Folder,
}

/// Reads ordered image pages from a `.cbz` archive or an image folder.
#[derive(Debug, Clone)]
pub struct ImageArchiveReader {
    path: PathBuf,
    kind: ImageSourceKind,
    pages: Vec<String>,
    zip_cache: Option<Arc<Mutex<ZipArchive<fs::File>>>>,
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
                zip_cache: None,
            });
        }

        let kind = match MediaFormat::from_path(path) {
            Some(MediaFormat::Cbr) => ImageSourceKind::Cbr,
            Some(MediaFormat::Cb7) => ImageSourceKind::Cb7,
            Some(MediaFormat::Cbt) => ImageSourceKind::Cbt,
            _ => ImageSourceKind::Cbz,
        };

        let (pages, zip_cache) = match kind {
            ImageSourceKind::Cbz => {
                let (p, z) = open_cbz_and_list(path)?;
                (p, Some(Arc::new(Mutex::new(z))))
            }
            ImageSourceKind::Cbr => (list_cbr_pages(path)?, None),
            ImageSourceKind::Cb7 => (list_cb7_pages(path)?, None),
            ImageSourceKind::Cbt => (list_cbt_pages(path)?, None),
            ImageSourceKind::Folder => (Vec::new(), None),
        };
        let mut pages = pages;
        pages.sort_by(|a, b| natural_cmp(a, b));

        Ok(Self {
            path: path.to_path_buf(),
            kind,
            pages,
            zip_cache,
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
            ImageSourceKind::Cbz => match &self.zip_cache {
                Some(cache) => read_cbz_page_cached(cache, name),
                None => read_cbz_page(&self.path, name),
            },
            ImageSourceKind::Cbr => read_cbr_page(&self.path, name),
            ImageSourceKind::Cb7 => read_cb7_page(&self.path, name),
            ImageSourceKind::Cbt => read_cbt_page(&self.path, name),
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

fn open_cbz_and_list(path: &Path) -> Result<(Vec<String>, ZipArchive<fs::File>)> {
    let file = fs::File::open(path)?;
    let archive = ZipArchive::new(file).map_err(|e| YomuError::Archive(e.to_string()))?;
    let mut pages = Vec::new();
    for i in 0..archive.len() {
        let name = archive
            .name_for_index(i)
            .ok_or_else(|| YomuError::Archive(format!("missing archive entry {i}")))?
            .map_err(|e| YomuError::Archive(e.to_string()))?;
        if is_valid_archive_image(&name) {
            pages.push(name.into_owned());
        }
    }
    Ok((pages, archive))
}

fn read_cbz_page_cached(cache: &Mutex<ZipArchive<fs::File>>, name: &str) -> Result<Vec<u8>> {
    let mut archive = cache
        .lock()
        .map_err(|_| YomuError::Archive("zip archive lock poisoned".to_string()))?;
    let mut entry = archive
        .by_name(name)
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_cbz_page(path: &Path, name: &str) -> Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| YomuError::Archive(e.to_string()))?;
    let mut entry = archive
        .by_name(name)
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut buf)?;
    Ok(buf)
}

fn list_cbr_pages(path: &Path) -> Result<Vec<String>> {
    let mut archive = unrar::Archive::new(path)
        .open_for_listing()
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    let mut pages = Vec::new();
    while let Some(header) = archive
        .read_header()
        .map_err(|e| YomuError::Archive(e.to_string()))?
    {
        if header.entry().is_file() {
            let name = header.entry().filename.to_string_lossy().into_owned();
            if is_valid_archive_image(&name) {
                pages.push(name);
            }
        }
        archive = header
            .skip()
            .map_err(|e| YomuError::Archive(e.to_string()))?;
    }
    Ok(pages)
}

fn read_cbr_page(path: &Path, target: &str) -> Result<Vec<u8>> {
    let mut archive = unrar::Archive::new(path)
        .open_for_processing()
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    while let Some(header) = archive
        .read_header()
        .map_err(|e| YomuError::Archive(e.to_string()))?
    {
        let name = header.entry().filename.to_string_lossy().into_owned();
        if header.entry().is_file() && name == target {
            let (data, _) = header
                .read()
                .map_err(|e| YomuError::Archive(e.to_string()))?;
            return Ok(data);
        }
        archive = header
            .skip()
            .map_err(|e| YomuError::Archive(e.to_string()))?;
    }
    Err(YomuError::Archive(format!(
        "entry not found in CBR: {target}"
    )))
}

fn list_cb7_pages(path: &Path) -> Result<Vec<String>> {
    let mut reader = sevenz_rust2::ArchiveReader::open(path, sevenz_rust2::Password::empty())
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    let mut pages = Vec::new();
    reader
        .for_each_entries(|entry, _| {
            if !entry.is_directory() && is_valid_archive_image(&entry.name) {
                pages.push(entry.name().to_string());
            }
            Ok(true)
        })
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    Ok(pages)
}

fn read_cb7_page(path: &Path, target: &str) -> Result<Vec<u8>> {
    let mut reader = sevenz_rust2::ArchiveReader::open(path, sevenz_rust2::Password::empty())
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    let mut result: Option<Vec<u8>> = None;
    reader
        .for_each_entries(|entry, r| {
            if !entry.is_directory() && entry.name() == target {
                let mut buf = Vec::with_capacity(entry.size() as usize);
                r.read_to_end(&mut buf)?;
                result = Some(buf);
                return Ok(false);
            }
            Ok(true)
        })
        .map_err(|e| YomuError::Archive(e.to_string()))?;
    result.ok_or_else(|| YomuError::Archive(format!("entry not found in CB7: {target}")))
}

fn list_cbt_pages(path: &Path) -> Result<Vec<String>> {
    let file = fs::File::open(path)?;
    let mut archive = tar::Archive::new(file);
    let mut pages = Vec::new();
    for entry in archive.entries()? {
        let entry = entry?;
        if entry.header().entry_type().is_file() {
            let name = entry.path()?.to_string_lossy().into_owned();
            if is_valid_archive_image(&name) {
                pages.push(name);
            }
        }
    }
    Ok(pages)
}

fn read_cbt_page(path: &Path, target: &str) -> Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    let mut archive = tar::Archive::new(file);
    for entry in archive.entries()? {
        let mut entry = entry?;
        if entry.header().entry_type().is_file() {
            let name = entry.path()?.to_string_lossy().into_owned();
            if name == target {
                let mut buf = Vec::new();
                entry.read_to_end(&mut buf)?;
                return Ok(buf);
            }
        }
    }
    Err(YomuError::Archive(format!(
        "entry not found in CBT: {target}"
    )))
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

    #[test]
    fn opens_cbt_tar_archive_and_reads_pages() {
        let dir = TempDir::new().expect("tempdir");
        let cbt = dir.path().join("comic.cbt");
        {
            let file = fs::File::create(&cbt).expect("create cbt");
            let mut builder = tar::Builder::new(file);
            for (name, data) in [("2.png", b"p2".as_slice()), ("1.jpg", b"p1".as_slice())] {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder
                    .append_data(&mut header, name, data)
                    .expect("append");
            }
            builder.finish().expect("finish");
        }

        let reader = ImageArchiveReader::open(&cbt).expect("open cbt");
        assert_eq!(reader.page_names(), &["1.jpg", "2.png"]);
        assert_eq!(reader.page_bytes(0).expect("p0"), b"p1");
        assert_eq!(reader.page_bytes(1).expect("p1"), b"p2");
    }

    #[test]
    fn opens_cb7_archive_and_reads_pages() {
        let dir = TempDir::new().expect("tempdir");
        let src = dir.path().join("src");
        fs::create_dir_all(&src).expect("mkdir");
        fs::write(src.join("02.png"), b"p2").expect("w2");
        fs::write(src.join("01.jpg"), b"p1").expect("w1");
        let cb7 = dir.path().join("manga.cb7");
        sevenz_rust2::compress_to_path(&src, &cb7).expect("compress 7z");

        let reader = ImageArchiveReader::open(&cb7).expect("open cb7");
        assert_eq!(reader.page_names(), &["01.jpg", "02.png"]);
        assert_eq!(reader.page_bytes(0).expect("p0"), b"p1");
        assert_eq!(reader.page_bytes(1).expect("p1"), b"p2");
    }

    #[test]
    fn corrupted_cbr_returns_error_without_panic() {
        let dir = TempDir::new().expect("tempdir");
        let cbr = dir.path().join("broken.cbr");
        fs::write(&cbr, b"not a rar archive").expect("write");
        assert!(ImageArchiveReader::open(&cbr).is_err());
    }
}
