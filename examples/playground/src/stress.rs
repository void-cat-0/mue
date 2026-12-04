//! Stress tests: scenes that push one part of the pipeline hard, with a
//! size picker, so the HUD shows how each part scales.
//!
//! Only the chosen scene is mounted; "Off" unmounts it, so the rest of the
//! playground is not measured with a stress scene in the background.

use super::controls::*;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    BoxShadows,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, Transform, TransformOp},
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Off,
    Rows,
    Spinners,
    Shadows,
    Fanout,
    Paragraphs,
}

/// Whether a scene animates every frame (the rest stay idle once built).
const SCENES: [(&str, Scene); 6] = [
    ("Off", Scene::Off),
    ("Rows", Scene::Rows),
    ("Spinners", Scene::Spinners),
    ("Shadows", Scene::Shadows),
    ("Signal fan-out", Scene::Fanout),
    ("Paragraphs", Scene::Paragraphs),
];

fn swatch(index: usize) -> Brush {
    const HUES: [Color; 6] = [
        Color::from_rgba(59, 130, 246, 255),
        Color::from_rgba(16, 185, 129, 255),
        Color::from_rgba(245, 158, 11, 255),
        Color::from_rgba(239, 68, 68, 255),
        Color::from_rgba(168, 85, 247, 255),
        Color::from_rgba(20, 184, 166, 255),
    ];
    Brush::Solid(HUES[index % HUES.len()])
}

/// A list of rows, five nodes each: many nodes that sit still.
fn rows(count: usize) -> Node {
    let rows = (0..count)
        .map(|i| {
            hstack()
                .style(style! {
                    width: 100%; min-width: 0px;
                    gap: 10px;
                    padding: 6px 4px;
                    align-items: center;
                    border-bottom-width: 1px;
                    border-color: {border()};
                })
                .children((
                    flexbox().style(style! {
                        flex: none; width: 10px; height: 10px; border-radius: 5px;
                        background: {swatch(i)};
                    }),
                    text(Rc::<str>::from(format!("Row {i}"))).style(style! {
                        flex: none; width: 72px; color: {foreground()};
                    }),
                    text("Some secondary text that may be cut off").style(style! {
                        flex: 1; min-width: 0px; color: {muted()}; text-wrap: {false};
                    }),
                    badge(Rc::<str>::from(format!("{}", i % 97))),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    stack()
        .style(style! { width: 100%; min-width: 0px; gap: 0px; })
        .children(rows)
        .into_node()
}

/// Boxes that rotate every frame: a transform per box, no relayout.
fn spinners(count: usize) -> Node {
    let angle = signal(0f32);
    let boxes = (0..count)
        .map(|i| {
            let phase = i as f32 * 0.37;
            flexbox()
                .style(style! {
                    flex: none; width: 22px; height: 22px;
                    border-radius: 4px;
                    background: {swatch(i)};
                    transform: {angle.map(move |angle| Transform(vec![TransformOp::Rotate(angle + phase)]))};
                })
                .into_node()
        })
        .collect::<Vec<_>>();
    wrap()
        .style(style! { width: 100%; min-width: 0px; gap: 8px; })
        .on_update(move |dt: &f32| angle.update(|angle| *angle += *dt * 2.))
        .children(boxes)
        .into_node()
}

/// Cards with soft shadows and rounded borders.
fn shadows(count: usize) -> Node {
    let cards = (0..count)
        .map(|i| {
            flexbox()
                .style(style! {
                    flex: none; width: 96px; height: 64px;
                    border-radius: 10px;
                    border-width: 1px;
                    border-color: {border()};
                    background: {panel_brush()};
                    align-items: center; justify-content: center;
                })
                .box_shadow(BoxShadows::elevation((i % 4) as f32 * 4. + 2.))
                .children(text(Rc::<str>::from(format!("{i}"))).style(style! {
                    color: {foreground()};
                }))
                .into_node()
        })
        .collect::<Vec<_>>();
    wrap()
        .style(style! { width: 100%; min-width: 0px; gap: 14px; padding: 8px; })
        .children(cards)
        .into_node()
}

/// One signal changing every frame, read by every label: reactive fan-out,
/// text reshaping, and relayout on every frame.
fn fanout(count: usize) -> Node {
    let tick = signal(0u32);
    let labels = (0..count)
        .map(|i| {
            text(tick.map(move |tick| Rc::<str>::from(format!("{:>4}", (tick as usize + i) % 1000))))
                .style(style! {
                    flex: none; width: 40px;
                    font-family: monospace;
                    color: {foreground()};
                })
                .into_node()
        })
        .collect::<Vec<_>>();
    wrap()
        .style(style! { width: 100%; min-width: 0px; gap: 4px; })
        .on_update(move |_: &f32| tick.update(|tick| *tick = tick.wrapping_add(1)))
        .children(labels)
        .into_node()
}

const PARAGRAPH: &str = "mue lays out text with cosmic-text: bidirectional runs, \
    fallback fonts, and line breaking. 混合中文与 English 的段落也会正确换行，\
    标点挤压与行首行尾规则同样适用。Emoji and rare scripts fall back to other fonts.";

/// Wrapped paragraphs in a box whose width breathes: every frame re-wraps
/// all of them.
fn paragraphs(count: usize, breathe: bool) -> Node {
    let time = signal(0f32);
    let width = time.map(move |t| {
        if breathe { Size::Percent(70. + 30. * (t * 1.5).sin().abs()) } else { Size::Percent(100.) }
    });
    let paragraphs = (0..count)
        .map(|_| {
            text(PARAGRAPH)
                .style(style! { width: 100%; min-width: 0px; color: {foreground()}; })
                .into_node()
        })
        .collect::<Vec<_>>();
    stack()
        .style(style! { width: {width}; min-width: 0px; gap: 10px; })
        .on_update(move |dt: &f32| {
            if breathe {
                time.update(|t| *t += *dt)
            }
        })
        .children(paragraphs)
        .into_node()
}

mue::core::local! {
    static SELECTED: (Signal<Scene>, Signal<usize>) =
        Scope::null().run(|| (signal(Scene::Off), signal(1usize)));
}

/// Pick a stress scene by its label and a size (0 small to 3 huge), as the
/// pickers do; used by benchmarks.
pub fn select(name: &str, size: usize) {
    let scene = SCENES.iter().find(|(label, _)| *label == name).map_or(Scene::Off, |(_, scene)| *scene);
    SELECTED.with(|(selected, chosen)| {
        selected.set(scene);
        chosen.set(size.min(3));
    });
}

/// The stress test cards for the Performance page.
pub fn cards() -> Node {
    let (scene, size) = SELECTED.with(|selected| *selected);
    let breathe = signal(true);
    // Huge: about 100,000 nodes for the node-heavy scenes.
    let counts = |scene: Scene| -> [usize; 4] {
        match scene {
            Scene::Off => [0; 4],
            Scene::Rows => [200, 1000, 3000, 20000],
            Scene::Spinners => [100, 500, 2000, 20000],
            Scene::Shadows => [24, 120, 400, 2000],
            Scene::Fanout => [100, 500, 2000, 10000],
            Scene::Paragraphs => [10, 50, 150, 600],
        }
    };
    let label = computed(move |_| {
        let n = counts(scene.get())[size.get()];
        Rc::<str>::from(if n == 0 { "Nothing mounted".to_string() } else { format!("{n} items mounted") })
    });
    let content = keyed(computed(move |_| (scene.get(), size.get(), breathe.get())), move |&(scene, size, breathe)| {
        let n = counts(scene)[size];
        match scene {
            Scene::Off => flexbox().into_node(),
            Scene::Rows => rows(n),
            Scene::Spinners => spinners(n),
            Scene::Shadows => shadows(n),
            Scene::Fanout => fanout(n),
            Scene::Paragraphs => paragraphs(n, breathe),
        }
    });
    card(
        "Stress tests",
        (
            field("Scene", picker(SCENES.to_vec(), scene)),
            field("Size", picker(vec![("Small", 0), ("Medium", 1), ("Large", 2), ("Huge", 3)], size)),
            switch()
                .checked(breathe)
                .label("Paragraphs: re-wrap every frame")
                .size(mue_components::system::ControlSize::Sm),
            mono(label),
            hint(
                "Rows: many still nodes (layout once, then draw). Spinners: a transform per \
                 node every frame. Shadows: blurred shadow textures. Signal fan-out: one \
                 signal read by every label, re-shaped and laid out every frame. Paragraphs: \
                 mixed-script wrapping in a box whose width changes every frame. Turn the HUD \
                 on and scroll.",
            ),
            stack()
                .style(style! { width: 100%; min-width: 0px; gap: 0px; })
                .children(content),
        ),
    )
}
