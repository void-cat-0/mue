//! Shared parts of the Phira screens: level, state, and grade badges, the
//! rating, stat tiles, filter chips, rippling cards, skeletons, and
//! edge-fading lists. Sizes are in Phira units (`u`, half the window width)
//! and Phira text sizes.
use super::data::{Chart, Grade, State, class_color, difficulty_color};
use super::{black, bold, chosen_text, digits, label, u, white};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt},
};
use std::rc::Rc;

/// Black or white text, whichever reads on `background`.
fn on(background: Color) -> Brush {
    let luma = 0.299 * background.r + 0.587 * background.g + 0.114 * background.b;
    if luma > 0.55 { Brush::Solid(Color::new(0.08, 0.08, 0.1, 1.)) } else { white(1.) }
}

/// "IN Lv.14" on its class color, optionally followed by the difficulty
/// ("14.6") on the difficulty scale's color.
pub fn level_pill(chart: &Chart, size: f32, with_difficulty: bool) -> Node {
    let class = class_color(chart.class);
    let segment = |text: Rc<str>, color: Color| {
        flexbox()
            .style(style! { align-items: center; justify-content: center; })
            .style(style! { padding: {(u(size * 0.04), mue_macroquad::style::Size::Px(0.))}; })
            .background(Brush::Solid(color))
            .children(bold(text, size).color(on(color)))
            .into_node()
    };
    let mut parts = vec![segment(super::level_text(chart), class)];
    if with_difficulty {
        let scale = difficulty_color(chart.difficulty);
        parts.push(segment(Rc::from(format!("{:.1}", chart.difficulty)), scale));
    }
    flexbox()
        .style(style! { flex-direction: row; overflow: hidden; flex-shrink: 0; border-radius: 999px; })
        .height(u(size * 0.075))
        .children(parts)
        .into_node()
}

/// A chart's review state: Ranked in the chosen style, the others outlined.
pub fn state_badge(state: State, size: f32) -> Node {
    let (background, foreground, outline) = match state {
        State::Ranked => (white(1.), chosen_text(), None),
        State::Special => (black(0.35), white(1.), Some(Color::from_rgba(0xB4, 0x6C, 0xF0, 255))),
        State::Unstable => (black(0.35), white(0.8), Some(Color::new(1., 1., 1., 0.55))),
        State::Unreviewed => (black(0.35), white(0.6), Some(Color::new(1., 1., 1., 0.3))),
    };
    let mut badge = flexbox()
        .style(style! { align-items: center; flex-shrink: 0; border-radius: 999px; })
        .style(style! { padding: {(u(size * 0.028), mue_macroquad::style::Size::Px(0.))}; })
        .height(u(size * 0.075))
        .background(background);
    if let Some(color) = outline {
        badge = badge.outline(mue_macroquad::style::Size::Px(1.), Brush::Solid(color), mue_macroquad::style::Size::Px(-1.));
    }
    badge.children(bold(state.label(), size * 0.92).color(foreground)).into_node()
}

/// A grade glyph on a square tinted with its color.
pub fn grade_badge(grade: Grade, side: f32) -> Node {
    let color = grade.color();
    flexbox()
        .style(style! { align-items: center; justify-content: center; flex-shrink: 0; })
        .width(u(side))
        .height(u(side))
        .radius(u(side * 0.22))
        .background(Brush::Solid(Color::new(color.r, color.g, color.b, 0.22)))
        .outline(mue_macroquad::style::Size::Px(1.), Brush::Solid(Color::new(color.r, color.g, color.b, 0.7)), mue_macroquad::style::Size::Px(-1.))
        .children(bold(grade.glyph(), side * 8.).color(Brush::Solid(color)))
        .into_node()
}

/// "★ 4.6" and optionally "(1.3k)".
pub fn rating(chart: &Chart, size: f32, votes: bool) -> Node {
    let mut row: Vec<Node> = vec![
        label("★", size).color(Brush::Solid(Color::from_rgba(0xFF, 0xD5, 0x6A, 255))).into_node(),
        label(Rc::<str>::from(format!("{:.1}", chart.rating)), size).color(white(0.85)).into_node(),
    ];
    if votes {
        row.push(label(Rc::<str>::from(format!("({})", super::data::compact(chart.votes))), size).color(white(0.5)).into_node());
    }
    flexbox()
        .style(style! { flex-direction: row; align-items: center; gap: {u(0.006)}; flex-shrink: 0; })
        .children(row)
        .into_node()
}

/// A small uppercase label above a value.
pub fn stat(caption: &'static str, value: impl Into<Prop<Rc<str>>>, size: f32) -> Node {
    flexbox()
        .style(style! { flex-direction: column; gap: {u(0.004)}; min-width: 0px; })
        .children((
            label(caption, 0.32).letter_spacing(u(0.003)).color(white(0.55)),
            digits(value, size),
        ))
        .into_node()
}

/// A 40 %-black panel, Phira's surface.
pub fn panel() -> FlexboxBuilder {
    flexbox().style(style! {
        flex-direction: column;
        border-radius: {u(0.01)};
        background: {black(0.4)};
    })
}

/// A pressable surface that ripples and shrinks a little, as Phira's
/// buttons do.
pub fn card() -> RippleSurface {
    ripple_surface().ripple_color(white(1.)).style(style! {
        transition: 160ms ease-out;
        pressed { transform: scale(0.97); }
    })
}

/// A toggle chip: dark when off, the white chosen style when on.
pub fn chip(text: impl Into<Prop<Rc<str>>>, on: Signal<bool>, dot: Option<Color>) -> Node {
    let mut row: Vec<Node> = Vec::new();
    if let Some(color) = dot {
        row.push(
            flexbox()
                .style(style! { border-radius: 999px; flex-shrink: 0; })
                .width(u(0.014))
                .height(u(0.014))
                .background(Brush::Solid(color))
                .into_node(),
        );
    }
    row.push(label(text, 0.42).color(on.map(|on| if on { chosen_text() } else { white(0.78) })).into_node());
    card()
        .style(style! {
            flex-direction: row; align-items: center; flex-shrink: 0;
            border-radius: 999px;
            background: {on.map(|on| if on { white(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.07)) })};
        })
        .style(style! { gap: {u(0.008)}; padding: {(u(0.018), mue_macroquad::style::Size::Px(0.))}; })
        .height(u(0.055))
        .on_activate(move || on.toggle())
        .children(row)
        .into_node()
}

/// A loading placeholder of the given size in units, with a shimmer.
pub fn skeleton(width: Option<f32>, height: f32) -> Node {
    let mut block = flexbox()
        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; })
        .radius(u(0.008))
        .height(u(height))
        .background(Brush::Solid(Color::new(1., 1., 1., 0.06)));
    block = match width {
        Some(width) => block.width(u(width)),
        None => block.style(style! { width: 100%; }),
    };
    block.children(shimmer().color(Color::new(1., 1., 1., 0.12))).into_node()
}

/// A vertical list that fades its edges where more lies beyond.
pub fn fade_scroll() -> ScrollAreaBuilder {
    scroll_area().options(ScrollOptions { touch: true, scrollbars: false, fade_edges: 28., ..Default::default() })
}

/// A white-ringed avatar with the player's initial (the demo has no
/// avatar images).
pub fn avatar(name: &str, radius: f32) -> Node {
    let hue = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    let initial: Rc<str> = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into();
    flexbox()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: 999px;
            border-width: {(u(0.004),)};
            border-color: {white(1.)};
        })
        .width(u(radius * 2.))
        .height(u(radius * 2.))
        .background(Brush::Solid(super::hsl(hue as f32, 0.45, 0.42, 1.)))
        .children(bold(initial, radius * 11.))
        .into_node()
}
