//! Pure-Rust PDF rasterizer backed by `hayro`.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

use crate::error::{Result, YomuError};
use crate::reader::pdf_links::{PdfLink, extract_page_links};
use crate::reader::pdf_text::{PdfTextPage, extract_page_image_rects, extract_page_text};

/// A rasterized PDF page in RGBA8 format.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedPage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Raw RGBA8 pixel buffer (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
    /// Normalized `[x0, y0, x1, y1]` rects of embedded raster images on the page.
    pub image_rects: Vec<[f32; 4]>,
}

/// Reads and rasterizes pages from a `.pdf` file.
pub struct PdfReader {
    pdf: Pdf,
    page_count: usize,
}

impl PdfReader {
    /// Opens and parses a `.pdf` file from disk.
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let pdf = Pdf::new(Arc::new(bytes))
            .map_err(|err| YomuError::Parse(format!("failed to parse PDF: {err:?}")))?;
        let page_count = pdf.pages().len();
        Ok(Self { pdf, page_count })
    }

    /// Total number of pages in the PDF.
    pub fn page_count(&self) -> usize {
        self.page_count
    }

    /// Rasterizes the 0-based `index` page at `scale` into an RGBA8 [`RenderedPage`].
    pub fn render_page_rgba(&self, index: usize, scale: f32) -> Result<RenderedPage> {
        let page = self.pdf.pages().get(index).ok_or_else(|| {
            YomuError::InvalidState(format!(
                "PDF page index {index} out of bounds ({})",
                self.page_count
            ))
        })?;
        let cache = RenderCache::new();
        let interpreter_settings = InterpreterSettings::default();
        let render_settings = RenderSettings::default();
        let pixmap_settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        };
        let pixmap = render(
            page,
            &cache,
            &interpreter_settings,
            &render_settings,
            &pixmap_settings,
        );
        let width = u32::from(pixmap.width());
        let height = u32::from(pixmap.height());
        let rgba = pixmap.data_as_u8_slice().to_vec();
        let image_rects = extract_page_image_rects(page);
        Ok(RenderedPage {
            width,
            height,
            rgba,
            image_rects,
        })
    }

    /// Extracts selectable text glyph boxes for the 0-based `index` page.
    pub fn extract_text(&self, index: usize) -> Result<PdfTextPage> {
        let page = self.pdf.pages().get(index).ok_or_else(|| {
            YomuError::InvalidState(format!(
                "PDF page index {index} out of bounds ({})",
                self.page_count
            ))
        })?;
        extract_page_text(page)
    }

    /// Extracts clickable link annotations for the 0-based `index` page.
    pub fn extract_links(&self, index: usize) -> Result<Vec<PdfLink>> {
        extract_page_links(&self.pdf, index)
    }

    /// Rasterizes the first page as a cover image, if the PDF has at least one page.
    pub fn cover_rgba(&self) -> Result<Option<RenderedPage>> {
        if self.page_count == 0 {
            return Ok(None);
        }
        self.render_page_rgba(0, 1.0).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn minimal_pdf_bytes() -> Vec<u8> {
        let mut pdf = Vec::new();
        let header = b"%PDF-1.4\n";
        pdf.extend_from_slice(header);

        let obj1 = b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
        let obj2 = b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n";
        let obj3 = b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 150] >>\nendobj\n";

        let o1 = pdf.len();
        pdf.extend_from_slice(obj1);
        let o2 = pdf.len();
        pdf.extend_from_slice(obj2);
        let o3 = pdf.len();
        pdf.extend_from_slice(obj3);

        let xref_pos = pdf.len();
        let xref = format!(
            "xref\n0 4\n0000000000 65535 f \n{o1:010} 00000 n \n{o2:010} 00000 n \n{o3:010} 00000 n \n"
        );
        pdf.extend_from_slice(xref.as_bytes());
        let trailer = format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n");
        pdf.extend_from_slice(trailer.as_bytes());
        pdf
    }

    #[test]
    fn renders_minimal_pdf_page_and_cover() {
        let dir = TempDir::new().expect("tempdir");
        let pdf_path = dir.path().join("sample.pdf");
        fs::write(&pdf_path, minimal_pdf_bytes()).expect("write pdf");

        let reader = PdfReader::open(&pdf_path).expect("open pdf");
        assert_eq!(reader.page_count(), 1);

        let page = reader.render_page_rgba(0, 1.0).expect("render page 0");
        assert!(page.width >= 100);
        assert!(page.height >= 150);
        assert_eq!(page.rgba.len(), (page.width * page.height * 4) as usize);
        assert_eq!(&page.rgba[0..4], &[255, 255, 255, 255]);

        let cover = reader.cover_rgba().expect("cover").expect("has cover");
        assert_eq!(cover.width, page.width);
    }

    #[test]
    fn corrupted_pdf_returns_error_without_panic() {
        let dir = TempDir::new().expect("tempdir");
        let bad = dir.path().join("broken.pdf");
        fs::write(&bad, b"not a pdf").expect("write");
        assert!(PdfReader::open(&bad).is_err());
    }
}
