//! Library domain models and OS-folder-as-categories scanner.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::natural_sort::natural_cmp;

/// Supported media file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaFormat {
    /// Comic Book ZIP archive (`.cbz` or `.zip`).
    Cbz,
    /// Comic Book RAR archive (`.cbr` or `.rar`).
    Cbr,
    /// Comic Book 7z archive (`.cb7` or `.7z`).
    Cb7,
    /// Comic Book TAR archive (`.cbt` or `.tar`).
    Cbt,
    /// Directory containing image files directly.
    ImageFolder,
    /// PDF document (`.pdf`).
    Pdf,
    /// EPUB e-book (`.epub`).
    Epub,
    /// Mobipocket e-book (`.mobi`).
    Mobi,
    /// Plain text file (`.txt`).
    Txt,
    /// Markdown file (`.md`).
    Md,
}

impl MediaFormat {
    /// Detects a supported file format from its extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "cbz" | "zip" => Some(Self::Cbz),
            "cbr" | "rar" => Some(Self::Cbr),
            "cb7" | "7z" => Some(Self::Cb7),
            "cbt" | "tar" => Some(Self::Cbt),
            "pdf" => Some(Self::Pdf),
            "epub" => Some(Self::Epub),
            "mobi" => Some(Self::Mobi),
            "txt" => Some(Self::Txt),
            "md" | "markdown" => Some(Self::Md),
            _ => None,
        }
    }

    /// Returns the coarse [`MediaKind`] for this format.
    pub fn kind(self) -> MediaKind {
        match self {
            Self::Cbz | Self::Cbr | Self::Cb7 | Self::Cbt | Self::ImageFolder | Self::Pdf => {
                MediaKind::Comic
            }
            Self::Epub | Self::Mobi | Self::Txt | Self::Md => MediaKind::Book,
        }
    }

    /// Returns true if the path has a supported comic/manga image extension.
    pub fn is_supported_image(path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"
        )
    }
}

/// High-level media category determining which reader engine to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    /// Page-based image media (comics and manga).
    Comic,
    /// Reflowable text media (books).
    Book,
}

/// A readable item discovered in a library root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryItem {
    /// Stable identifier (relative path from root or canonical string).
    pub id: String,
    /// Human-readable display title.
    pub title: String,
    /// Full path on disk.
    pub path: PathBuf,
    /// Detected media format.
    pub format: MediaFormat,
    /// High-level media kind.
    pub kind: MediaKind,
}

/// A category node mirroring an OS folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryNode {
    /// Folder name.
    pub name: String,
    /// Folder path on disk.
    pub path: PathBuf,
    /// Nested category folders.
    pub subcategories: Vec<CategoryNode>,
    /// Readable items directly inside this folder.
    pub items: Vec<LibraryItem>,
}

/// Root library tree scanned from configured OS directories.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryTree {
    /// Top-level category nodes (one per configured library root).
    pub roots: Vec<CategoryNode>,
}

/// Walks configured OS folders and builds a [`LibraryTree`].
pub struct LibraryScanner;

impl LibraryScanner {
    /// Scans all provided root directories into a [`LibraryTree`].
    pub fn scan(roots: &[PathBuf]) -> Result<LibraryTree> {
        let mut nodes = Vec::new();
        for root in roots {
            if let Some(node) = Self::scan_one(root)? {
                nodes.push(node);
            }
        }
        Ok(LibraryTree { roots: nodes })
    }

    /// Scans a single root directory into a [`CategoryNode`], returning `None` if it is not a directory.
    pub fn scan_one(root: &Path) -> Result<Option<CategoryNode>> {
        if !root.is_dir() {
            return Ok(None);
        }
        let (node, _) = scan_category_inner(root, root)?;
        Ok(Some(node))
    }
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.starts_with('.'))
}

fn is_ignored_dir(path: &Path) -> bool {
    if is_hidden(path) {
        return true;
    }
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("node_modules"))
    {
        return true;
    }
    path.join("CACHEDIR.TAG").is_file()
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.display().to_string())
}

fn item_title(path: &Path, format: MediaFormat) -> String {
    match format {
        MediaFormat::ImageFolder => display_name(path),
        _ => path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| display_name(path)),
    }
}

fn make_item_id(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn scan_category_inner(root: &Path, dir: &Path) -> Result<(CategoryNode, bool)> {
    let mut subcategories = Vec::new();
    let mut items = Vec::new();
    let mut has_image = false;

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if is_ignored_dir(&path) {
                    continue;
                }
                let (sub_node, sub_has_image) = scan_category_inner(root, &path)?;
                if sub_node.subcategories.is_empty() && sub_node.items.is_empty() && sub_has_image {
                    items.push(LibraryItem {
                        id: make_item_id(root, &path),
                        title: item_title(&path, MediaFormat::ImageFolder),
                        path,
                        format: MediaFormat::ImageFolder,
                        kind: MediaKind::Comic,
                    });
                } else {
                    subcategories.push(sub_node);
                }
            } else if !is_hidden(&path) {
                if let Some(format) = MediaFormat::from_path(&path) {
                    items.push(LibraryItem {
                        id: make_item_id(root, &path),
                        title: item_title(&path, format),
                        path,
                        format,
                        kind: format.kind(),
                    });
                } else if MediaFormat::is_supported_image(&path) {
                    has_image = true;
                }
            }
        }
    }

    subcategories.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    items.sort_by(|a, b| natural_cmp(&a.title, &b.title));

    Ok((
        CategoryNode {
            name: display_name(dir),
            path: dir.to_path_buf(),
            subcategories,
            items,
        },
        has_image,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn scanner_mirrors_os_folders_and_classifies_formats() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("Mangas/One Piece")).expect("mkdir");
        fs::create_dir_all(root.join("Books")).expect("mkdir");
        fs::write(root.join("Mangas/One Piece/Vol 01.cbz"), b"zip").expect("write");
        fs::write(root.join("Books/Duna.epub"), b"epub").expect("write");

        let tree = LibraryScanner::scan(&[root.to_path_buf()]).expect("scan");
        assert_eq!(tree.roots.len(), 1);
        let root_node = &tree.roots[0];
        assert_eq!(root_node.subcategories.len(), 2);
        assert_eq!(root_node.subcategories[0].name, "Books");
        assert_eq!(
            root_node.subcategories[0].items[0].format,
            MediaFormat::Epub
        );
        assert_eq!(root_node.subcategories[1].name, "Mangas");
        assert_eq!(
            root_node.subcategories[1].subcategories[0].name,
            "One Piece"
        );
        assert_eq!(
            root_node.subcategories[1].subcategories[0].items[0].format,
            MediaFormat::Cbz
        );
    }

    #[test]
    fn scanner_treats_mixed_folder_with_cover_and_subdirs_as_category() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("Series/Ch 01")).expect("mkdir");
        fs::write(root.join("Series/cover.jpg"), b"img").expect("write");
        fs::write(root.join("Series/Ch 01/01.png"), b"img").expect("write");

        let tree = LibraryScanner::scan(&[root.to_path_buf()]).expect("scan");
        let series = &tree.roots[0].subcategories[0];
        assert_eq!(series.name, "Series");
        assert_eq!(series.items.len(), 1);
        assert_eq!(series.items[0].title, "Ch 01");
        assert_eq!(series.items[0].format, MediaFormat::ImageFolder);
    }

    #[test]
    fn scanner_ignores_hidden_and_unsupported_files() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join(".hidden")).expect("mkdir");
        fs::write(root.join(".DS_Store"), b"x").expect("write");
        fs::write(root.join("notes.docx"), b"x").expect("write");
        fs::write(root.join(".hidden/secret.cbz"), b"x").expect("write");

        let tree = LibraryScanner::scan(&[root.to_path_buf()]).expect("scan");
        assert!(tree.roots[0].subcategories.is_empty());
        assert!(tree.roots[0].items.is_empty());
    }

    #[test]
    fn scanner_recognizes_cbr_cb7_cbt_and_pdf() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::write(root.join("a.cbr"), b"rar").expect("write");
        fs::write(root.join("b.cb7"), b"7z").expect("write");
        fs::write(root.join("c.cbt"), b"tar").expect("write");
        fs::write(root.join("d.pdf"), b"pdf").expect("write");

        let tree = LibraryScanner::scan(&[root.to_path_buf()]).expect("scan");
        let formats: Vec<MediaFormat> = tree.roots[0].items.iter().map(|i| i.format).collect();
        assert_eq!(
            formats,
            vec![
                MediaFormat::Cbr,
                MediaFormat::Cb7,
                MediaFormat::Cbt,
                MediaFormat::Pdf
            ]
        );
    }

    #[test]
    fn from_path_recognizes_mobi_as_book() {
        let format = MediaFormat::from_path(Path::new("book.mobi"));
        assert_eq!(format, Some(MediaFormat::Mobi));
        assert_eq!(format.map(MediaFormat::kind), Some(MediaKind::Book));
    }
}
