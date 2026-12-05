//! Phira's design system: one set of sizes, in logical pixels (density
//! independent on phones), for every screen.
//!
//! - Spacing comes in steps of 4 ([`S2`] to [`S5`]); radii in two sizes.
//! - Text comes from one type scale ([`Type`]): a phone shows body text at
//!   14 px like any other app, and a large window gets more room rather
//!   than larger letters.
//! - [`metrics`] holds what changes with the window: a short window (a
//!   phone held sideways) gets a slimmer header, tighter margins, and a
//!   narrower tab column. Those are values, not rebuilds: turning the
//!   phone or resizing the window only lays the screens out again.
//! - Controls are at least [`CONTROL`] tall.
use mue_core::prelude::*;
use mue_macroquad::{
    app::viewport::{safe_area, use_viewport},
    node::TextBuilder,
    style::{FontSize, Size, Styleable},
};
use std::rc::Rc;

/// Spacing steps.
pub const S2: f32 = 8.;
pub const S3: f32 = 12.;
pub const S4: f32 = 16.;
pub const S5: f32 = 24.;

/// Corner radii: small parts (chips, pills inside cards), and cards and
/// fields.
pub const R_SMALL: f32 = 6.;
pub const R_MEDIUM: f32 = 10.;

/// The height of buttons, chips, fields' single lines, and segmented
/// choices.
pub const CONTROL: f32 = 36.;

/// What changes with the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// A short window: a phone held sideways, or a small desktop window.
    pub compact: bool,
    pub width: f32,
    pub height: f32,
    /// The header band (back arrow and page title).
    pub header: f32,
    /// The page title's font size.
    pub title: f32,
    /// The back arrow's side.
    pub back: f32,
    /// Space between the window's edges (past notches) and the content.
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    /// Space between panels.
    pub gap: f32,
    /// The vertical tab column's cells.
    pub tab_width: f32,
    pub tab_height: f32,
}

impl Metrics {
    fn of(width: f32, height: f32, inset_left: f32, inset_right: f32, inset_bottom: f32) -> Self {
        let compact = height < 520. || width < 720.;
        let edge = if compact { S3 } else { S5 };
        Self {
            compact,
            width,
            height,
            header: if compact { 52. } else { 84. },
            title: if compact { 24. } else { 40. },
            back: if compact { 36. } else { 44. },
            left: edge.max(inset_left),
            right: edge.max(inset_right),
            bottom: edge.max(inset_bottom),
            gap: if compact { S3 } else { S4 },
            tab_width: if compact { 92. } else { 116. },
            tab_height: if compact { 44. } else { 60. },
        }
    }

    /// Where a page's content starts on the left after the tab column.
    pub fn beside_tabs(&self) -> f32 {
        self.left + self.tab_width + self.gap
    }
}

mue::core::local! {
    static METRICS: ReadSignal<Metrics> = Scope::null().run(|| {
        let viewport = use_viewport();
        let safe = safe_area();
        computed(move |_| {
            let v = viewport.get();
            let s = safe.get();
            Metrics::of(v.width, v.height, s.left, s.right, s.bottom)
        })
    });
}

/// The current window's metrics. Tracked.
pub fn metrics() -> ReadSignal<Metrics> {
    METRICS.with(|m| *m)
}

/// A length that follows the metrics.
pub fn by_metrics(f: impl Fn(&Metrics) -> f32 + 'static) -> Prop<Size> {
    metrics().map(move |m| Size::Px(f(&m))).into()
}

/// The type scale. Sizes are the font size; the line box is about 1.35
/// times that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Type {
    /// Small print under a value: dates, counts.
    Caption,
    /// Running text and most labels.
    Body,
}

impl Type {
    pub fn size(self) -> f32 {
        match self {
            Self::Caption => 12.,
            Self::Body => 14.,
        }
    }
}

/// The line height for text of `size` px.
pub fn line_height(size: f32) -> f32 {
    (size * 1.36).round()
}

/// Text of a step of the type scale.
pub fn text_of(content: impl Into<Prop<Rc<str>>>, step: Type) -> TextBuilder {
    text_px(content, step.size())
}

/// Text at `size` px in the body face, one line, in the page's ink.
pub fn text_px(content: impl Into<Prop<Rc<str>>>, size: f32) -> TextBuilder {
    mue_components::text(content)
        .font_size(FontSize::Px(size))
        .line_height(Size::Px(line_height(size)))
        .color(super::text_color())
        .text_wrap(false)
}
