use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, point};
use image::{Rgba, RgbaImage};

use super::{FONT_TIERS, QUOTE_LINE_HEIGHT_RATIO};

pub(crate) fn layout_quote_lines(
    font: &FontRef<'_>,
    text: &str,
    max_width: f32,
    max_height: f32,
) -> (f32, Vec<String>) {
    for &size in &FONT_TIERS {
        let line_h = size * QUOTE_LINE_HEIGHT_RATIO;
        let max_lines = (max_height / line_h).floor().max(1.0) as usize;
        let wrapped = wrap_text(font, size, text, max_width);
        if wrapped.len() <= max_lines {
            return (size, wrapped);
        }
    }

    let smallest = FONT_TIERS[FONT_TIERS.len() - 1];
    let max_lines = (max_height / (smallest * QUOTE_LINE_HEIGHT_RATIO))
        .floor()
        .max(1.0) as usize;
    let lines = wrap_and_truncate(font, smallest, text, max_width, max_lines);
    (smallest, lines)
}

pub(crate) fn wrap_and_truncate(
    font: &FontRef<'_>,
    size: f32,
    text: &str,
    max_width: f32,
    max_lines: usize,
) -> Vec<String> {
    let mut lines = wrap_text(font, size, text, max_width);
    if lines.len() <= max_lines {
        return lines;
    }

    lines.truncate(max_lines);
    if let Some(last) = lines.last_mut() {
        let mut candidate = last.trim_end().to_string();
        while !candidate.is_empty()
            && measure_text(font, size, &format!("{candidate}...")) > max_width
        {
            candidate.pop();
        }
        let clean = candidate.trim_end();
        *last = if clean.is_empty() {
            "...".to_string()
        } else {
            format!("{clean}...")
        };
    }
    lines
}

fn wrap_text(font: &FontRef<'_>, size: f32, text: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut need_blank_line = false;

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            if !lines.is_empty() {
                need_blank_line = true;
            }
            continue;
        }

        if need_blank_line {
            lines.push(String::new());
            need_blank_line = false;
        }

        for word in trimmed.split_whitespace() {
            if current.is_empty() {
                push_word_with_char_fallback(font, size, word, max_width, &mut current, &mut lines);
            } else {
                let candidate = format!("{current} {word}");
                if measure_text(font, size, &candidate) <= max_width {
                    current = candidate;
                } else {
                    lines.push(std::mem::take(&mut current));
                    push_word_with_char_fallback(
                        font,
                        size,
                        word,
                        max_width,
                        &mut current,
                        &mut lines,
                    );
                }
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn push_word_with_char_fallback(
    font: &FontRef<'_>,
    size: f32,
    word: &str,
    max_width: f32,
    current: &mut String,
    lines: &mut Vec<String>,
) {
    if measure_text(font, size, word) <= max_width {
        *current = word.to_string();
        return;
    }

    for ch in word.chars() {
        let mut next = current.clone();
        next.push(ch);
        if !current.is_empty() && measure_text(font, size, &next) > max_width {
            lines.push(std::mem::take(current));
        }
        current.push(ch);
    }
}

pub(crate) fn measure_text(font: &FontRef<'_>, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    let mut width = 0.0_f32;
    let mut prev: Option<GlyphId> = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(prev_gid) = prev {
            width += scaled.kern(prev_gid, gid);
        }
        width += scaled.h_advance(gid);
        prev = Some(gid);
    }
    width
}

pub(crate) fn draw_text_line(
    img: &mut RgbaImage,
    font: &FontRef<'_>,
    size: f32,
    text: &str,
    x: f32,
    baseline_y: f32,
    color: [u8; 4],
) {
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let mut cursor_x = x;
    let mut prev: Option<GlyphId> = None;
    let img_w = img.width() as i32;
    let img_h = img.height() as i32;

    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(prev_gid) = prev {
            cursor_x += scaled.kern(prev_gid, gid);
        }
        let glyph = gid.with_scale_and_position(scale, point(cursor_x, baseline_y));
        cursor_x += scaled.h_advance(gid);
        prev = Some(gid);

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let base_x = bounds.min.x as i32;
            let base_y = bounds.min.y as i32;
            outlined.draw(|gx, gy, coverage| {
                let px = base_x + gx as i32;
                let py = base_y + gy as i32;
                if px >= 0 && px < img_w && py >= 0 && py < img_h {
                    blend_pixel(img, px as u32, py as u32, color, coverage);
                }
            });
        }
    }
}

pub(crate) fn fill_vertical_gradient(img: &mut RgbaImage, top: [u8; 4], bottom: [u8; 4]) {
    let height = img.height().max(1);
    let denom = (height - 1).max(1) as f32;
    for y in 0..height {
        let t = y as f32 / denom;
        let pixel = Rgba([
            lerp_u8(top[0], bottom[0], t),
            lerp_u8(top[1], bottom[1], t),
            lerp_u8(top[2], bottom[2], t),
            lerp_u8(top[3], bottom[3], t),
        ]);
        for x in 0..img.width() {
            img.put_pixel(x, y, pixel);
        }
    }
}

pub(crate) fn draw_rounded_rect(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [u8; 4],
) {
    draw_rounded_sdf(img, x, y, w, h, radius, color, |dist| {
        (0.5 - dist).clamp(0.0, 1.0)
    });
}

pub(crate) fn draw_rounded_border(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [u8; 4],
) {
    draw_rounded_sdf(img, x, y, w, h, radius, color, |dist| {
        (1.0 - (dist + 0.5).abs()).clamp(0.0, 1.0)
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_sdf(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [u8; 4],
    coverage_fn: impl Fn(f32) -> f32,
) {
    let min_x = (x.floor() as i32 - 2).max(0) as u32;
    let min_y = (y.floor() as i32 - 2).max(0) as u32;
    let max_x = ((x + w).ceil() as i32 + 2).min(img.width() as i32) as u32;
    let max_y = ((y + h).ceil() as i32 + 2).min(img.height() as i32) as u32;

    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let hw = w * 0.5;
    let hh = h * 0.5;
    let r = radius.min(hw).min(hh);

    for py in min_y..max_y {
        for px in min_x..max_x {
            let dx = (px as f32 + 0.5 - cx).abs() - (hw - r);
            let dy = (py as f32 + 0.5 - cy).abs() - (hh - r);
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            let cov = coverage_fn(dist);
            if cov > 0.0 {
                blend_pixel(img, px, py, color, cov);
            }
        }
    }
}

fn blend_pixel(img: &mut RgbaImage, x: u32, y: u32, src: [u8; 4], coverage: f32) {
    let alpha = ((src[3] as f32 / 255.0) * coverage).clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let dst = img.get_pixel(x, y).0;
    let inv = 1.0 - alpha;
    let out = Rgba([
        (src[0] as f32 * alpha + dst[0] as f32 * inv).round() as u8,
        (src[1] as f32 * alpha + dst[1] as f32 * inv).round() as u8,
        (src[2] as f32 * alpha + dst[2] as f32 * inv).round() as u8,
        (255.0 * (alpha + (dst[3] as f32 / 255.0) * inv)).round() as u8,
    ]);
    img.put_pixel(x, y, out);
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}
