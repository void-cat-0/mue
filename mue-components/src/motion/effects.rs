//! Light effects: a [`glow`] around a surface, a [`pulsing_glow`] that
//! breathes, and a [`shimmer`] band that sweeps across its parent (loading
//! placeholders, a highlighted card, a "new" badge).
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_macroquad::paint::color::Color;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let accent = Color::from_rgba(255, 184, 77, 255);
//! let _card = flexbox()
//!     .style(style! { border-radius: 1rem; overflow: hidden; })
//!     .box_shadow(glow(accent, 1.))
//!     .children(shimmer());
//! # });
//! ```

use std::f32::consts::TAU;

use mue_core::prelude::*;
use mue_macroquad::{
    node::{BuildNode, Node, NodeContext, flexbox::use_container},
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
        shadow::{BoxShadow, BoxShadows},
    },
    style::{Size, Style, Styleable, StyleableExt},
};

/// A colored halo around a surface: a tight bright layer over a wide soft
/// one. `strength` scales both (1 is a clear glow, 0.5 a subtle one).
pub fn glow(color: Color, strength: f32) -> BoxShadows {
    let strength = strength.max(0.);
    let layer = |blur: f32, alpha: f32| {
        BoxShadow::new(0., 0., blur * strength.sqrt().max(0.1), Color::new(color.r, color.g, color.b, (alpha * strength).min(1.)))
    };
    BoxShadows::from(vec![layer(8., 0.55), layer(28., 0.35)])
}

/// A [`glow`] that breathes in and out once every `period` seconds.
pub fn pulsing_glow(color: Color, period: f32) -> Prop<BoxShadows> {
    let time = crate::composables::use_time();
    let period = period.max(0.1);
    time.map(move |t| {
        let phase = (t * TAU / period).sin() * 0.5 + 0.5;
        glow(color, 0.45 + 0.55 * phase)
    })
    .into()
}

/// Builder returned by [`shimmer`].
pub struct ShimmerBuilder {
    color: Color,
    period: f32,
    width: f32,
    style: Style,
}

/// A band of light that sweeps diagonally across its parent every 1.6 s.
/// It fills the parent (absolutely positioned) and takes no input; give the
/// parent `overflow: hidden` and corner radii to keep it inside the shape.
pub fn shimmer() -> ShimmerBuilder {
    ShimmerBuilder {
        color: Color::new(1., 1., 1., 0.18),
        period: 1.6,
        width: 0.35,
        style: Style::new(),
    }
}

impl ShimmerBuilder {
    /// The band's brightest color (translucent white by default).
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Seconds per sweep, including the pause between two.
    pub fn period(mut self, seconds: f32) -> Self {
        self.period = seconds.max(0.2);
        self
    }

    /// The band's width as a fraction of the parent's (0.35 by default).
    pub fn band(mut self, fraction: f32) -> Self {
        self.width = fraction.clamp(0.05, 1.);
        self
    }
}

impl Styleable for ShimmerBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for ShimmerBuilder {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self { color, period, width, style } = self;
        let time = crate::composables::use_time();
        let clear = Color::new(color.r, color.g, color.b, 0.);
        // The band crosses in 70 % of the period and rests for the rest.
        let background = time.map(move |t| {
            let p = (t / period).fract() / 0.7;
            let center = -width + p * (1. + 2. * width);
            let brush: Brush = linear_gradient(
                (center - width, -0.2),
                (center + width, 0.2),
                [ColorStop::new(0., clear), ColorStop::new(0.5, color), ColorStop::new(1., clear)],
            );
            brush
        });
        ctx.push_style(style);
        ctx.finish(
            Style::new()
                .absolute()
                .inset((Size::Px(0.),))
                .background(background),
            use_container,
        )
    }
}
