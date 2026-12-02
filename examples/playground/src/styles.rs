use super::controls::*;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::color::Color,
    paint::shader::Brush,
    style::{Styleable, Transform, TransformOp},
};
use std::f32::consts::TAU;

const PAGE: &str = "Style declarations";

mue::core::local! {
    static ANIMATION_TIME: Signal<f32> = Scope::null().run(|| signal(0.));
}

pub fn update_animation_time(time: f32) {
    ANIMATION_TIME.with(|value| value.set(time));
}

/// Seconds since start, updated once per frame (tracked).
pub fn animation_time() -> ReadSignal<f32> {
    ANIMATION_TIME.with(|time| **time)
}

// Separate construction frames keep the style builders' debug temporaries
// from exhausting the default Windows main-thread stack.
fn lengths_card() -> Node {
    let tile = |label: &'static str, style: mue_macroquad::style::Style| {
        center()
            .style(style! {
                flex-basis: 30%;
                flex-grow: 1;
                min-width: 8.75rem;
                min-height: 5rem;
                border-radius: {mue_components::system::radius::MD};
                border-width: 1px;
                border-color: {border()};
                background: {raised()};
            })
            .style(style)
            .children(text(label).style(style! {
                font-size: 0.8125rem; line-height: 1.1875rem;
                font-family: monospace;
                text-align: center;
                color: {foreground()};
            }))
            .into_node()
    };
    card(
        "Lengths",
        row((
            tile("padding: 12px 20px;", style! { padding: 12px 20px; }),
            tile("width: 45%;", style! { width: 45%; flex-grow: 0; }),
            tile("padding: 1.5rem;", style! { padding: 1.5rem; }),
            tile("height: 4rem;", style! { height: 4rem; min-height: 0px; }),
        )),
    )
}

fn paint_card() -> Node {
    let swatch = |code: &'static str, style: mue_macroquad::style::Style| {
        stack()
            .style(style! {
                flex-basis: 30%;
                flex-grow: 1;
                min-width: 11.25rem;
                gap: 0.625rem;
                align-items: center;
            })
            .children((
                flexbox()
                    .style(style! {
                        width: 7.5rem; height: 4.5rem;
                        background: {ACCENT_B};
                    })
                    .style(style),
                text(code).style(style! {
                    width: 100%;
                    font-size: 0.75rem; line-height: 1.0625rem;
                    font-family: monospace;
                    text-align: center;
                    color: {muted()};
                }),
            ))
            .into_node()
    };
    card(
        "Paint declarations",
        row((
            swatch(
                "border: 3px solid #ffd36e;\nborder-radius: 18px 4px;",
                style! { border: 3px solid #ffd36e; border-radius: 18px 4px; },
            ),
            swatch(
                "border-radius: 24px;\ncorner-shape: squircle;",
                style! { border-radius: 24px; corner-shape: squircle; },
            ),
            swatch(
                "outline: 2px #7fd1a8;\noutline-offset: 4px;",
                style! { border-radius: 12px; outline: 2px #7fd1a8; outline-offset: 4px; },
            ),
            swatch(
                "box-shadow: 0 10px 24px\n  rgba(0, 0, 0, 0.45);",
                style! { border-radius: 12px; box-shadow: 0 10px 24px rgba(0, 0, 0, 0.45); },
            ),
            swatch(
                "box-shadow: 0 0 22px 2px\n  rgba(124, 92, 255, 0.9);",
                style! { border-radius: 12px; box-shadow: 0 0 22px 2px rgba(124, 92, 255, 0.9); },
            ),
            swatch(
                "opacity: 40%;\ntransform: rotate(-6deg);",
                style! { border-radius: 12px; opacity: 40%; transform: rotate(-6deg); },
            ),
        )),
    )
}

fn reactive_card() -> Node {
    let (active, control) = option_switch("Accent", false);
    card(
        "Reactive declarations",
        (
            control,
            stack()
                .style(style! {
                    width: 100%; min-width: 0px;
                    padding: 1.5rem 1.25rem;
                    gap: 0.5rem;
                    border-radius: {super::responsive::ui(active.select(28., 14.))};
                    background: {active.map(|on| Brush::Solid(if on { CORAL } else { ACCENT_B }))};
                    transform: {computed(move |_| Transform(vec![TransformOp::Rotate(
                        if active.get() { 0.035 } else { 0. },
                    )]))};
                    transition: 420ms spring 0.35;
                })
                .children((
                    heading(active.select("Reactive styles", "Static structure")).style(
                        style! {
                            font-size: 1.375rem; line-height: 1.875rem;
                            color: #131720;
                        },
                    ),
                    text("background: {active.map(..)};\ntransform: {computed(..)};\ntransition: 420ms spring 0.35;")
                        .style(style! {
                            font-size: 0.8125rem; line-height: 1.1875rem;
                            font-family: monospace;
                            color: #131720;
                        }),
                )),
        ),
    )
}

fn text_card() -> Node {
    card(
        "Text declarations",
        text("font-weight: 600; font-family: monospace;\ntext-decoration: underline; line-height: 1.5;")
            .style(style! {
                width: 100%;
                padding: 1.25rem 1rem;
                border-radius: {mue_components::system::radius::MD};
                background: {raised()};
                color: {CORAL};
                font-size: 0.9375rem;
                font-weight: 600;
                font-family: monospace;
                text-decoration: underline;
                line-height: 1.5;
            }),
    )
}

fn transform_card() -> Node {
    let (spin, control) = option_switch("Animate", true);
    let time = animation_time();
    card(
        "3D transforms",
        (
            control,
            center()
                .style(style! { width: 100%; height: 13.75rem; })
                .children(
                    center()
                        .style(style! {
                            width: 60%;
                            height: 8.75rem;
                            border-radius: {mue_components::system::radius::LG};
                            transform: {computed(move |_| {
                                let t = if spin.get() { time.get() } else { 0. };
                                Transform(vec![
                                    TransformOp::Perspective(900.),
                                    TransformOp::RotateX((t * TAU * 0.07).sin() * 0.35),
                                    TransformOp::RotateY((t * TAU * 0.11).sin() * 0.45),
                                    TransformOp::Rotate((t * TAU * 0.05).sin() * 0.12),
                                    TransformOp::TranslateZ(8.),
                                ])
                            })};
                        })
                        .background(accent_gradient())
                        .box_shadow(mue_macroquad::BoxShadow::new(0., 12., 32., Color::new(0., 0., 0., 0.3)))
                        .children(text("perspective(900px) rotateX rotateY").style(
                            style! {
                                font-size: 0.9375rem; line-height: 1.375rem;
                                color: #ffffff;
                            },
                        )),
                ),
        ),
    )
}

pub fn page() -> Node {
    page_body(
        (
            lengths_card(),
            paint_card(),
            reactive_card(),
            text_card(),
            transform_card(),
            checklist(
                PAGE,
                &[
                    "Literal lengths stay fixed, design units follow the zoom",
                    "Corner shapes, outlines, and shadows match their declarations",
                    "Accent animates color, radius, and rotation together",
                    "The 3D card rotates in perspective without tearing",
                ],
            ),
        ),
    )
}
