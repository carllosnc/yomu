//! Heuristic comic/manga panel detection for guided panel-by-panel navigation.

/// Normalized `[0.0, 1.0]` bounding rectangle of a detected comic panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelRect {
    /// Left edge as a fraction of page width (`0.0..=1.0`).
    pub x: f32,
    /// Top edge as a fraction of page height (`0.0..=1.0`).
    pub y: f32,
    /// Width as a fraction of page width (`0.0..=1.0`).
    pub width: f32,
    /// Height as a fraction of page height (`0.0..=1.0`).
    pub height: f32,
}

#[derive(Clone, Copy)]
struct GridRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

/// Detects panel bounding boxes on an RGBA comic/manga page in reading order.
///
/// Uses recursive X-Y projection cuts over uniform white or black gutters.
/// Returns normalized `[0.0, 1.0]` rectangles ordered top-to-bottom and
/// left-to-right (or right-to-left when `rtl` is `true`).
#[must_use]
pub fn detect_panels(width: u32, height: u32, rgba: &[u8], rtl: bool) -> Vec<PanelRect> {
    if width < 16 || height < 16 || rgba.len() < (width as usize) * (height as usize) * 4 {
        return Vec::new();
    }

    let step = (width.max(height) / 360).max(1) as usize;
    let w = width as usize;
    let h = height as usize;
    let sw = w.div_ceil(step);
    let sh = h.div_ceil(step);

    let mut luma = Vec::with_capacity(sw * sh);
    for sy in 0..sh {
        let py = (sy * step).min(h - 1);
        for sx in 0..sw {
            let px = (sx * step).min(w - 1);
            let idx = (py * w + px) * 4;
            let r = u32::from(rgba[idx]);
            let g = u32::from(rgba[idx + 1]);
            let b = u32::from(rgba[idx + 2]);
            luma.push(((77 * r + 150 * g + 29 * b) >> 8) as u8);
        }
    }

    let root = GridRect {
        x0: 0,
        y0: 0,
        x1: sw,
        y1: sh,
    };
    let mut out = Vec::new();
    split_region(&luma, sw, sh, root, rtl, 0, &mut out);
    out
}

fn is_row_gutter(luma: &[u8], sw: usize, y: usize, x0: usize, x1: usize) -> bool {
    let len = x1.saturating_sub(x0);
    if len == 0 {
        return false;
    }
    let row = &luma[y * sw + x0..y * sw + x1];
    let mut white = 0usize;
    let mut black = 0usize;
    for &v in row {
        if v >= 232 {
            white += 1;
        } else if v <= 26 {
            black += 1;
        }
    }
    let threshold = (len * 97).div_ceil(100);
    white >= threshold || black >= threshold
}

fn is_col_gutter(luma: &[u8], sw: usize, x: usize, y0: usize, y1: usize) -> bool {
    let len = y1.saturating_sub(y0);
    if len == 0 {
        return false;
    }
    let mut white = 0usize;
    let mut black = 0usize;
    for y in y0..y1 {
        let v = luma[y * sw + x];
        if v >= 232 {
            white += 1;
        } else if v <= 26 {
            black += 1;
        }
    }
    let threshold = (len * 97).div_ceil(100);
    white >= threshold || black >= threshold
}

fn trim_margins(luma: &[u8], sw: usize, mut r: GridRect) -> GridRect {
    while r.y0 < r.y1 && is_row_gutter(luma, sw, r.y0, r.x0, r.x1) {
        r.y0 += 1;
    }
    while r.y1 > r.y0 && is_row_gutter(luma, sw, r.y1 - 1, r.x0, r.x1) {
        r.y1 -= 1;
    }
    while r.x0 < r.x1 && is_col_gutter(luma, sw, r.x0, r.y0, r.y1) {
        r.x0 += 1;
    }
    while r.x1 > r.x0 && is_col_gutter(luma, sw, r.x1 - 1, r.y0, r.y1) {
        r.x1 -= 1;
    }
    r
}

fn collect_bands(
    flags: &[bool],
    start: usize,
    min_gutter: usize,
    min_band: usize,
) -> Vec<(usize, usize)> {
    let mut bands = Vec::new();
    let mut cur_start: Option<usize> = None;
    let mut gutter_run = 0usize;

    for (offset, &is_gutter) in flags.iter().enumerate() {
        let pos = start + offset;
        if is_gutter {
            gutter_run += 1;
            if gutter_run >= min_gutter
                && let Some(bs) = cur_start
            {
                let be = pos + 1 - gutter_run;
                if be > bs && be - bs >= min_band {
                    bands.push((bs, be));
                    cur_start = None;
                }
            }
        } else {
            gutter_run = 0;
            if cur_start.is_none() {
                cur_start = Some(pos);
            }
        }
    }
    if let Some(bs) = cur_start {
        let be = start + flags.len();
        if be > bs && be - bs >= min_band {
            bands.push((bs, be));
        }
    }
    bands
}

fn split_region(
    luma: &[u8],
    sw: usize,
    sh: usize,
    raw: GridRect,
    rtl: bool,
    depth: usize,
    out: &mut Vec<PanelRect>,
) {
    let r = trim_margins(luma, sw, raw);
    let min_w = ((sw as f32 * 0.08).round() as usize).max(4);
    let min_h = ((sh as f32 * 0.08).round() as usize).max(4);
    if r.x1.saturating_sub(r.x0) < min_w || r.y1.saturating_sub(r.y0) < min_h {
        return;
    }

    if depth < 5 {
        let row_flags: Vec<bool> = (r.y0..r.y1)
            .map(|y| is_row_gutter(luma, sw, y, r.x0, r.x1))
            .collect();
        let y_bands = collect_bands(&row_flags, r.y0, 2, min_h);
        if y_bands.len() > 1 {
            for (y0, y1) in y_bands {
                split_region(
                    luma,
                    sw,
                    sh,
                    GridRect {
                        x0: r.x0,
                        y0,
                        x1: r.x1,
                        y1,
                    },
                    rtl,
                    depth + 1,
                    out,
                );
            }
            return;
        }

        let col_flags: Vec<bool> = (r.x0..r.x1)
            .map(|x| is_col_gutter(luma, sw, x, r.y0, r.y1))
            .collect();
        let x_bands = collect_bands(&col_flags, r.x0, 2, min_w);
        if x_bands.len() > 1 {
            let iter: Box<dyn Iterator<Item = (usize, usize)>> = if rtl {
                Box::new(x_bands.into_iter().rev())
            } else {
                Box::new(x_bands.into_iter())
            };
            for (x0, x1) in iter {
                split_region(
                    luma,
                    sw,
                    sh,
                    GridRect {
                        x0,
                        y0: r.y0,
                        x1,
                        y1: r.y1,
                    },
                    rtl,
                    depth + 1,
                    out,
                );
            }
            return;
        }
    }

    out.push(PanelRect {
        x: r.x0 as f32 / sw as f32,
        y: r.y0 as f32 / sh as f32,
        width: (r.x1 - r.x0) as f32 / sw as f32,
        height: (r.y1 - r.y0) as f32 / sh as f32,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill_rect(
        buf: &mut [u8],
        w: usize,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        rgba: [u8; 4],
    ) {
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = (y * w + x) * 4;
                buf[idx..idx + 4].copy_from_slice(&rgba);
            }
        }
    }

    #[test]
    fn detects_2x2_grid_in_ltr_and_rtl_order() {
        let (w, h) = (200usize, 300usize);
        let mut rgba = vec![255u8; w * h * 4];
        let dark = [40, 60, 120, 255];
        fill_rect(&mut rgba, w, 12, 16, 92, 140, dark);
        fill_rect(&mut rgba, w, 108, 16, 188, 140, dark);
        fill_rect(&mut rgba, w, 12, 160, 92, 284, dark);
        fill_rect(&mut rgba, w, 108, 160, 188, 284, dark);

        let ltr = detect_panels(w as u32, h as u32, &rgba, false);
        assert_eq!(ltr.len(), 4);
        assert!(ltr[0].x < ltr[1].x);
        assert!(ltr[0].y < ltr[2].y);

        let rtl = detect_panels(w as u32, h as u32, &rgba, true);
        assert_eq!(rtl.len(), 4);
        assert!(rtl[0].x > rtl[1].x);
        assert!(rtl[0].y < rtl[2].y);
    }

    #[test]
    fn detects_staggered_panels_with_black_gutters() {
        let (w, h) = (200usize, 300usize);
        let mut rgba = vec![0u8; w * h * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let art = [180, 140, 100, 255];
        // Top wide panel + bottom 2 panels
        fill_rect(&mut rgba, w, 10, 12, 190, 130, art);
        fill_rect(&mut rgba, w, 10, 150, 90, 285, art);
        fill_rect(&mut rgba, w, 110, 150, 190, 285, art);

        let panels = detect_panels(w as u32, h as u32, &rgba, false);
        assert_eq!(panels.len(), 3);
        assert!(panels[0].width > 0.75);
        assert!(panels[1].x < panels[2].x);
    }

    #[test]
    fn full_bleed_page_returns_single_panel() {
        let (w, h) = (120usize, 160usize);
        let mut rgba = vec![128u8; w * h * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let panels = detect_panels(w as u32, h as u32, &rgba, false);
        assert_eq!(panels.len(), 1);
    }
}
