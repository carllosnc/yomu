//! Background page source abstraction for image archives and PDFs.

use std::path::Path;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use yomu_core::{ImageArchiveReader, MediaFormat, PdfReader, Result};

#[derive(Clone)]
pub(super) enum PageSource {
    Archive(Arc<ImageArchiveReader>),
    Pdf(Arc<PdfReader>),
}

impl PageSource {
    pub(super) fn open(path: &Path, format: MediaFormat) -> Result<Self> {
        if format == MediaFormat::Pdf {
            PdfReader::open(path).map(|r| Self::Pdf(Arc::new(r)))
        } else {
            ImageArchiveReader::open(path).map(|r| Self::Archive(Arc::new(r)))
        }
    }

    pub(super) fn page_count(&self) -> usize {
        match self {
            Self::Archive(r) => r.page_count(),
            Self::Pdf(r) => r.page_count(),
        }
    }

    pub(super) fn decode_page(&self, index: usize) -> Option<Arc<RenderImage>> {
        let mut rgba = match self {
            Self::Archive(reader) => {
                let bytes = reader.page_bytes(index).ok()?;
                image::load_from_memory(&bytes).ok()?.into_rgba8()
            }
            Self::Pdf(reader) => {
                let page = reader.render_page_rgba(index, 2.0).ok()?;
                RgbaImage::from_raw(page.width, page.height, page.rgba)?
            }
        };
        for px_bytes in rgba.as_chunks_mut::<4>().0 {
            px_bytes.swap(0, 2);
        }
        Some(Arc::new(RenderImage::new(smallvec![Frame::new(rgba)])))
    }
}
