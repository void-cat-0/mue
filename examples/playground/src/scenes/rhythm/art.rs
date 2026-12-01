//! Procedural cover art: each song's hue and index pick a gradient and a few
//! shapes, so the library looks varied without image assets.
use super::{SONGS, hsl, noise, white};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::node::when;
use mue_macroquad::{
    node::{circle, regular_polygon, star},
    paint::shader::{ColorStop, linear_gradient},
    style::{Size, Styleable},
};

/// The gradient behind a song's art.
fn gradient(song: usize) -> mue_macroquad::paint::shader::Brush {
    let hue = SONGS[song].hue;
    let turn = noise(song as u32 * 31) * 0.6;
    linear_gradient(
        (turn, 0.),
        (1. - turn, 1.),
        [
            ColorStop::new(0., hsl(hue, 0.7, 0.55, 1.)),
            ColorStop::new(0.55, hsl(hue + 35., 0.65, 0.35, 1.)),
            ColorStop::new(1., hsl(hue + 70., 0.6, 0.18, 1.)),
        ],
    )
}

/// A square thumbnail: only the gradient and its initial, so a long list
/// needs no clipping (each clip is a draw call).
pub fn thumb(song: usize, size: f32) -> Node {
    let initial: std::rc::Rc<str> = SONGS[song].title[..1].into();
    flexbox()
        .style(style! {
            width: {Size::Rem(size)};
            height: {Size::Rem(size)};
            flex-shrink: 0;
            border-radius: 0.5rem;
            align-items: center;
            justify-content: center;
        })
        .background(gradient(song))
        .children(text(initial).style(style! {
            font-size: {mue_macroquad::style::FontSize::Rem(size * 0.45)};
            font-weight: 800;
            color: {white(0.85)};
        }))
        .into_node()
}

/// Full cover art that follows `song`: a gradient with decorative shapes,
/// clipped to rounded corners.
pub fn cover(song: impl Into<Prop<usize>> + Clone + 'static) -> Node {
    let song: Prop<usize> = song.into();
    let background = song.map(gradient);
    // Three layouts, chosen by the song's index.
    let pick = song.map(|song| song % 3);
    let shown = move |layout: usize| pick.map(move |pick| pick == layout);
    let shape = |builder: mue_macroquad::node::PathBuilder| {
        builder.style(style! { position: absolute; })
    };
    let layer = || flexbox().style(style! { position: absolute; inset: 0px; });
    flexbox()
        .style(style! {
            width: 100%;
            aspect-ratio: 1;
            border-radius: 1rem;
            overflow: hidden;
            position: relative;
            flex-shrink: 0;
        })
        .background(background)
        .children((
            // Layout 0: a big sun and a smaller moon.
            when(shown(0), move || {
                layer().children((
                    shape(circle().fill(white(0.22))).style(style! {
                        left: 18%; top: 14%; width: 58%; height: 58%;
                    }),
                    shape(circle().fill(white(0.12))).style(style! {
                        left: 62%; top: 58%; width: 26%; height: 26%;
                    }),
                ))
            }),
            // Layout 1: stacked hexagons.
            when(shown(1), move || {
                layer().children((
                    shape(regular_polygon(6).fill(white(0.16))).style(style! {
                        left: 8%; top: 30%; width: 50%; height: 50%;
                    }),
                    shape(regular_polygon(6).fill(white(0.1))).style(style! {
                        left: 40%; top: 10%; width: 46%; height: 46%;
                    }),
                    shape(regular_polygon(6).stroke(white(0.35)).stroke_width(2.)).style(style! {
                        left: 44%; top: 50%; width: 30%; height: 30%;
                    }),
                ))
            }),
            // Layout 2: a star over rings.
            when(shown(2), move || {
                layer().children((
                    shape(circle().stroke(white(0.18)).stroke_width(10.)).style(style! {
                        left: 10%; top: 10%; width: 80%; height: 80%;
                    }),
                    shape(circle().stroke(white(0.12)).stroke_width(4.)).style(style! {
                        left: 26%; top: 26%; width: 48%; height: 48%;
                    }),
                    shape(star(5, 0.45).fill(white(0.5))).style(style! {
                        left: 36%; top: 36%; width: 28%; height: 28%;
                    }),
                ))
            }),
        ))
        .into_node()
}
