//! PDF text geometry extraction and selection helpers.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{BezPath, Point, Rect, Shape};

use crate::error::Result;

/// A single positioned glyph bounding box in normalized `[0.0, 1.0]` page coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfGlyphBox {
    /// Decoded Unicode text for this glyph (usually 1 char).
    pub text: String,
    /// Normalized left coordinate (`0.0..=1.0`).
    pub x: f32,
    /// Normalized top coordinate (`0.0..=1.0`).
    pub y: f32,
    /// Normalized width (`0.0..=1.0`).
    pub width: f32,
    /// Normalized height (`0.0..=1.0`).
    pub height: f32,
}

/// Extracted selectable glyphs for a single PDF page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PdfTextPage {
    /// Positioned glyphs in reading/draw order.
    pub glyphs: Vec<PdfGlyphBox>,
}

impl PdfTextPage {
    /// Selects glyph indices whose centers fall within the drag range `(start -> end)`
    /// in normalized `[0.0, 1.0]` page coordinates, ordered in reading order.
    pub fn select_range(&self, start: (f32, f32), end: (f32, f32)) -> Vec<usize> {
        let same_line = (start.1 - end.1).abs() < 0.02;
        let (a, b) = if same_line {
            if start.0 <= end.0 {
                (start, end)
            } else {
                (end, start)
            }
        } else if start.1 <= end.1 {
            (start, end)
        } else {
            (end, start)
        };

        let mut selected = Vec::new();
        for (idx, g) in self.glyphs.iter().enumerate() {
            let cx = g.x + g.width * 0.5;
            let cy = g.y + g.height * 0.5;
            let hit = if same_line {
                let min_y = a.1.min(b.1) - 0.015;
                let max_y = a.1.max(b.1) + 0.015;
                cy >= min_y && cy <= max_y && cx >= a.0 && cx <= b.0
            } else {
                let on_first = (cy - a.1).abs() < 0.015 && cx >= a.0;
                let on_last = (cy - b.1).abs() < 0.015 && cx <= b.0;
                let in_middle = cy >= a.1 + 0.015 && cy <= b.1 - 0.015;
                on_first || on_last || in_middle
            };
            if hit {
                selected.push(idx);
            }
        }
        selected
    }

    /// Joins the selected glyphs into a string, inserting spaces and newlines at gaps.
    pub fn selected_string(&self, indices: &[usize]) -> String {
        let mut out = String::new();
        let mut prev: Option<&PdfGlyphBox> = None;
        let mut line_h: f32 = 0.0;
        for &idx in indices {
            let Some(g) = self.glyphs.get(idx) else {
                continue;
            };
            if let Some(p) = prev {
                line_h = line_h.max(p.height).max(g.height).max(0.01);
                let p_cy = p.y + p.height * 0.5;
                let g_cy = g.y + g.height * 0.5;
                let line_jump = (g_cy - p_cy).abs() > line_h * 0.75 || g.x + g.width * 0.5 < p.x;
                if line_jump {
                    out.push('\n');
                    line_h = g.height;
                } else {
                    let gap = g.x - (p.x + p.width);
                    if gap > line_h * 0.40 {
                        out.push(' ');
                    }
                }
            } else {
                line_h = g.height;
            }
            out.push_str(&g.text);
            prev = Some(g);
        }
        out
    }
}

pub(crate) fn extract_page_text(page: &Page<'_>) -> Result<PdfTextPage> {
    let (page_w, page_h) = page.render_dimensions();
    if page_w <= 0.0 || page_h <= 0.0 {
        return Ok(PdfTextPage::default());
    }

    let transform = page.initial_transform(true).to_kurbo();
    let target = Rect::new(0.0, 0.0, page_w as f64, page_h as f64);
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(
        transform,
        target,
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut collector = TextCollector {
        page_w: page_w as f64,
        page_h: page_h as f64,
        glyphs: Vec::new(),
    };
    interpret_page(page, &mut ctx, &mut collector);

    Ok(PdfTextPage {
        glyphs: collector.glyphs,
    })
}

struct TextCollector {
    page_w: f64,
    page_h: f64,
    glyphs: Vec<PdfGlyphBox>,
}

impl<'a> Device<'a> for TextCollector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'a>,
        props: DrawProps<'a>,
        _draw_mode: &DrawMode,
    ) {
        for glyph in glyph_run.glyphs() {
            let Some(unicode) = glyph.as_unicode() else {
                continue;
            };
            let text = match unicode {
                BfString::Char(c) => c.to_string(),
                BfString::String(s) => s,
            };
            if text.trim().is_empty() {
                continue;
            }
            let t = props.transform * glyph.transform();
            let (rect, adv) = match &**glyph {
                Glyph::Outline(o) => {
                    let bbox = o.outline().bounding_box();
                    let rect = if bbox.width() <= 0.0 || bbox.height() <= 0.0 {
                        Rect::new(0.0, -700.0, 500.0, 100.0)
                    } else {
                        bbox
                    };
                    (rect, o.advance_width())
                }
                Glyph::Type3(g) => {
                    let adv = g.advance_width().unwrap_or(500.0);
                    (Rect::new(0.0, -700.0, f64::from(adv), 100.0), Some(adv))
                }
            };
            let mapped = t.transform_rect_bbox(rect);
            let adv_w = adv
                .map(|a| {
                    let p0 = t * Point::ZERO;
                    let p1 = t * Point::new(f64::from(a), 0.0);
                    (p1.x - p0.x).abs() / self.page_w
                })
                .unwrap_or(0.0);
            let x = (mapped.x0 / self.page_w).clamp(0.0, 1.0) as f32;
            let y = (mapped.y0 / self.page_h).clamp(0.0, 1.0) as f32;
            let ink_w = (mapped.x1 - mapped.x0).abs() / self.page_w;
            let w = ink_w.max(adv_w).clamp(0.002, 1.0) as f32;
            let h = ((mapped.y1 - mapped.y0).abs() / self.page_h).clamp(0.005, 1.0) as f32;

            self.glyphs.push(PdfGlyphBox {
                text,
                x,
                y,
                width: w,
                height: h,
            });
        }
    }
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

pub(crate) fn extract_page_image_rects(page: &Page<'_>) -> Vec<[f32; 4]> {
    let (page_w, page_h) = page.render_dimensions();
    if page_w <= 0.0 || page_h <= 0.0 {
        return Vec::new();
    }
    let transform = page.initial_transform(true).to_kurbo();
    let target = Rect::new(0.0, 0.0, page_w as f64, page_h as f64);
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(
        transform,
        target,
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut collector = ImageRectCollector {
        page_w: page_w as f64,
        page_h: page_h as f64,
        rects: Vec::new(),
    };
    interpret_page(page, &mut ctx, &mut collector);
    collector.rects
}

struct ImageRectCollector {
    page_w: f64,
    page_h: f64,
    rects: Vec<[f32; 4]>,
}

impl<'a> Device<'a> for ImageRectCollector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        if matches!(image, Image::Raster(_)) {
            let local = Rect::new(0.0, 0.0, image.width() as f64, image.height() as f64);
            let bbox = props.transform.transform_rect_bbox(local);
            let x0 = (bbox.x0 / self.page_w).clamp(0.0, 1.0) as f32;
            let y0 = (bbox.y0 / self.page_h).clamp(0.0, 1.0) as f32;
            let x1 = (bbox.x1 / self.page_w).clamp(0.0, 1.0) as f32;
            let y1 = (bbox.y1 / self.page_h).clamp(0.0, 1.0) as f32;
            if x1 > x0 && y1 > y0 {
                self.rects.push([x0, y0, x1, y1]);
            }
        }
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::PdfReader;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn select_range_and_selected_string_handles_lines_and_spaces() {
        let page = PdfTextPage {
            glyphs: vec![
                PdfGlyphBox {
                    text: "H".into(),
                    x: 0.10,
                    y: 0.10,
                    width: 0.02,
                    height: 0.03,
                },
                PdfGlyphBox {
                    text: "i".into(),
                    x: 0.12,
                    y: 0.10,
                    width: 0.01,
                    height: 0.03,
                },
                PdfGlyphBox {
                    text: "!".into(),
                    x: 0.16,
                    y: 0.10,
                    width: 0.01,
                    height: 0.03,
                },
                PdfGlyphBox {
                    text: "O".into(),
                    x: 0.10,
                    y: 0.20,
                    width: 0.02,
                    height: 0.03,
                },
                PdfGlyphBox {
                    text: "K".into(),
                    x: 0.12,
                    y: 0.20,
                    width: 0.02,
                    height: 0.03,
                },
            ],
        };

        let indices = page.select_range((0.09, 0.11), (0.17, 0.21));
        assert_eq!(indices, vec![0, 1, 2, 3, 4]);
        assert_eq!(page.selected_string(&indices), "Hi !\nOK");
    }

    #[test]
    fn selected_string_does_not_split_narrow_or_ascender_glyphs() {
        // Reproduce "co bri r,\nta n to" where 'i'/'l'/'t' have narrow ink boxes
        // and ascenders shift ink-top y relative to 'o'/'a'.
        let glyphs = vec![
            // "cobrir," on baseline y=0.12
            PdfGlyphBox {
                text: "c".into(),
                x: 0.100,
                y: 0.108,
                width: 0.010,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "o".into(),
                x: 0.112,
                y: 0.108,
                width: 0.010,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "b".into(),
                x: 0.124,
                y: 0.100,
                width: 0.010,
                height: 0.020,
            },
            PdfGlyphBox {
                text: "r".into(),
                x: 0.136,
                y: 0.108,
                width: 0.007,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "i".into(),
                x: 0.145,
                y: 0.100,
                width: 0.003,
                height: 0.020,
            },
            PdfGlyphBox {
                text: "r".into(),
                x: 0.155,
                y: 0.108,
                width: 0.007,
                height: 0.012,
            },
            PdfGlyphBox {
                text: ",".into(),
                x: 0.164,
                y: 0.116,
                width: 0.004,
                height: 0.008,
            },
            // "tanto melhor" on baseline y=0.16
            PdfGlyphBox {
                text: "t".into(),
                x: 0.100,
                y: 0.142,
                width: 0.006,
                height: 0.018,
            },
            PdfGlyphBox {
                text: "a".into(),
                x: 0.111,
                y: 0.148,
                width: 0.010,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "n".into(),
                x: 0.123,
                y: 0.148,
                width: 0.010,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "t".into(),
                x: 0.135,
                y: 0.142,
                width: 0.006,
                height: 0.018,
            },
            PdfGlyphBox {
                text: "o".into(),
                x: 0.146,
                y: 0.148,
                width: 0.010,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "m".into(),
                x: 0.168,
                y: 0.148,
                width: 0.015,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "e".into(),
                x: 0.185,
                y: 0.148,
                width: 0.010,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "l".into(),
                x: 0.197,
                y: 0.140,
                width: 0.003,
                height: 0.020,
            },
            PdfGlyphBox {
                text: "h".into(),
                x: 0.207,
                y: 0.140,
                width: 0.010,
                height: 0.020,
            },
            PdfGlyphBox {
                text: "o".into(),
                x: 0.219,
                y: 0.148,
                width: 0.010,
                height: 0.012,
            },
            PdfGlyphBox {
                text: "r".into(),
                x: 0.231,
                y: 0.148,
                width: 0.007,
                height: 0.012,
            },
        ];
        let page = PdfTextPage { glyphs };
        let all: Vec<usize> = (0..page.glyphs.len()).collect();
        assert_eq!(page.selected_string(&all), "cobrir,\ntanto melhor");
    }

    #[test]
    fn extracts_text_glyphs_from_pdf_with_text_operator() {
        let stream = b"BT /F1 14 Tf 20 100 Td (Hello) Tj ET";
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let o1 = pdf.len();
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        let o2 = pdf.len();
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        let o3 = pdf.len();
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n",
        );
        let o4 = pdf.len();
        pdf.extend_from_slice(
            b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
        );
        let o5 = pdf.len();
        pdf.extend_from_slice(
            format!("5 0 obj\n<< /Length {} >>\nstream\n", stream.len()).as_bytes(),
        );
        pdf.extend_from_slice(stream);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        let xref_pos = pdf.len();
        pdf.extend_from_slice(
            format!(
                "xref\n0 6\n0000000000 65535 f \n{o1:010} 00000 n \n{o2:010} 00000 n \n{o3:010} 00000 n \n{o4:010} 00000 n \n{o5:010} 00000 n \ntrailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
            )
            .as_bytes(),
        );

        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("text.pdf");
        fs::write(&path, pdf).expect("write");

        let reader = PdfReader::open(&path).expect("open");
        let text_page = reader.extract_text(0).expect("extract_text");
        let extracted: String = text_page.glyphs.iter().map(|g| g.text.as_str()).collect();
        assert_eq!(extracted, "Hello");
    }
}
