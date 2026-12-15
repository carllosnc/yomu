//! Smooth easing animations for [`ImageReaderView`](super::reader_image::ImageReaderView).

use std::time::{Duration, Instant};

use gpui::{ScrollHandle, Task, px};
use yomu_core::ZoomMode;

pub(super) const ANIM_TICK_MS: u64 = 16;
const ZOOM_ANIM_DURATION: Duration = Duration::from_millis(140);
#[allow(dead_code)]
const SLIDE_ANIM_DURATION: Duration = Duration::from_millis(160);
const SCROLL_ANIM_DURATION: Duration = Duration::from_millis(140);
const SIDEBAR_ANIM_DURATION: Duration = Duration::from_millis(180);

pub(super) fn ease_out_cubic(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    1.0 - (1.0 - clamped).powi(3)
}

#[derive(Clone, Copy)]
pub(super) struct ZoomAnim {
    from: f32,
    to: f32,
    started_at: Instant,
}

impl ZoomAnim {
    pub(super) fn new(from: f32, to: f32) -> Self {
        Self {
            from,
            to,
            started_at: Instant::now(),
        }
    }

    pub(super) fn value_at(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / ZOOM_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        (self.from + (self.to - self.from) * eased, t >= 1.0)
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(super) struct SlideAnim {
    direction: f32,
    started_at: Instant,
}

#[cfg(test)]
impl SlideAnim {
    pub(super) fn new(direction: f32) -> Self {
        Self {
            direction,
            started_at: Instant::now(),
        }
    }

    pub(super) fn offset_at(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / SLIDE_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        (self.direction * 36.0 * (1.0 - eased), t >= 1.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct ScrollAnim {
    from_x: f32,
    to_x: f32,
    track_x: bool,
    from_y: f32,
    pub(super) to_y: f32,
    started_at: Instant,
}

impl ScrollAnim {
    pub(super) fn new(from_y: f32, to_y: f32) -> Self {
        Self {
            from_x: 0.0,
            to_x: 0.0,
            track_x: false,
            from_y,
            to_y,
            started_at: Instant::now(),
        }
    }

    pub(super) fn new_xy(from: (f32, f32), to: (f32, f32)) -> Self {
        Self {
            from_x: from.0,
            to_x: to.0,
            track_x: true,
            from_y: from.1,
            to_y: to.1,
            started_at: Instant::now(),
        }
    }

    pub(super) fn value_at(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / SCROLL_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        (self.from_y + (self.to_y - self.from_y) * eased, t >= 1.0)
    }

    pub(super) fn xy_at(&self, now: Instant) -> ((f32, f32), bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / SCROLL_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        let x = self.from_x + (self.to_x - self.from_x) * eased;
        let y = self.from_y + (self.to_y - self.from_y) * eased;
        ((x, y), t >= 1.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct SidebarAnim {
    from_w: f32,
    to_w: f32,
    started_at: Instant,
}

impl SidebarAnim {
    pub(super) fn new(from_w: f32, to_w: f32) -> Self {
        Self {
            from_w,
            to_w,
            started_at: Instant::now(),
        }
    }

    pub(super) fn value_at(&self, now: Instant) -> (f32, bool) {
        let elapsed = now.saturating_duration_since(self.started_at);
        let t = (elapsed.as_secs_f32() / SIDEBAR_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        (self.from_w + (self.to_w - self.from_w) * eased, t >= 1.0)
    }
}

#[derive(Default)]
pub(super) struct ReaderAnims {
    pub(super) zoom: Option<ZoomAnim>,
    pub(super) slide: Option<SlideAnim>,
    pub(super) scroll: Option<ScrollAnim>,
    pub(super) sidebar_scroll: Option<ScrollAnim>,
    pub(super) sidebar: Option<SidebarAnim>,
    pub(super) task: Option<Task<()>>,
}

impl ReaderAnims {
    pub(super) fn is_active(&self) -> bool {
        self.zoom.is_some()
            || self.slide.is_some()
            || self.scroll.is_some()
            || self.sidebar_scroll.is_some()
            || self.sidebar.is_some()
    }

    pub(super) fn eval_zoom(&mut self, base: ZoomMode, now: Instant) -> ZoomMode {
        match self.zoom {
            Some(anim) => {
                let (val, done) = anim.value_at(now);
                if done {
                    self.zoom = None;
                }
                ZoomMode::Custom(val)
            }
            None => base,
        }
    }

    #[cfg(test)]
    pub(super) fn eval_slide(&mut self, now: Instant) -> f32 {
        match self.slide {
            Some(anim) => {
                let (offset, done) = anim.offset_at(now);
                if done {
                    self.slide = None;
                }
                offset
            }
            None => 0.0,
        }
    }

    pub(super) fn eval_scroll(&mut self, handle: &ScrollHandle, now: Instant) {
        eval_scroll_slot(&mut self.scroll, handle, now);
    }

    pub(super) fn eval_sidebar_scroll(&mut self, handle: &ScrollHandle, now: Instant) {
        eval_scroll_slot(&mut self.sidebar_scroll, handle, now);
    }

    pub(super) fn eval_sidebar(&mut self, open: bool, target_w: f32, now: Instant) -> f32 {
        match self.sidebar {
            Some(anim) => {
                let (w, done) = anim.value_at(now);
                if done {
                    self.sidebar = None;
                }
                w
            }
            None => {
                if open {
                    target_w
                } else {
                    0.0
                }
            }
        }
    }
}

fn eval_scroll_slot(slot: &mut Option<ScrollAnim>, handle: &ScrollHandle, now: Instant) {
    if let Some(anim) = *slot {
        let ((x, y), done) = anim.xy_at(now);
        let mut offset = handle.offset();
        if anim.track_x {
            offset.x = px(x);
        }
        offset.y = px(y);
        handle.set_offset(offset);
        if done {
            *slot = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_and_slide_animations_ease_to_target() {
        let t0 = Instant::now();
        let zoom = ZoomAnim {
            from: 1.0,
            to: 1.5,
            started_at: t0,
        };
        let (v0, done0) = zoom.value_at(t0);
        assert!((v0 - 1.0).abs() < 1e-4 && !done0);
        let (v1, done1) = zoom.value_at(t0 + ZOOM_ANIM_DURATION);
        assert!((v1 - 1.5).abs() < 1e-4 && done1);

        let slide = SlideAnim {
            direction: 1.0,
            started_at: t0,
        };
        let (s0, sdone0) = slide.offset_at(t0);
        assert!((s0 - 36.0).abs() < 1e-3 && !sdone0);
        let (s1, sdone1) = slide.offset_at(t0 + SLIDE_ANIM_DURATION);
        assert!(s1.abs() < 1e-4 && sdone1);

        let scroll = ScrollAnim::new(0.0, -72.0);
        let scroll = ScrollAnim {
            started_at: t0,
            ..scroll
        };
        let (y0, ydone0) = scroll.value_at(t0);
        assert!(y0.abs() < 1e-4 && !ydone0);
        let (y1, ydone1) = scroll.value_at(t0 + SCROLL_ANIM_DURATION);
        assert!((y1 - (-72.0)).abs() < 1e-4 && ydone1);
    }
}
