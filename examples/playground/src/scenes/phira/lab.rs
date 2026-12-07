//! The component lab: Phira's parts on a grid over Phira's background, for
//! screenshots and quick iteration. The palette adds a part, a drag moves
//! it (snapped to the grid), and the inspector edits its text, so a part can
//! be tried with any level, count, or label.

use super::data::{self, Chart, State};
use super::widgets::{action, caption, danger_action, field, main_action, panel, stat, state_badge, switch, tally};
use super::{bold, ink, label, paper};
use mue_components::*;
use mue_core::{prelude::*, scope::current_scope};
use mue_macroquad::{
    input::{
        gesture::{GesturePhase, PanEvent},
        pointer::PointerAction,
        text_input::TextInputKind,
    },
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt, px},
};
use std::{cell::Cell, rc::Rc};

/// Grid spacing in logical pixels; parts snap to it.
const GRID: f32 = 20.;

thread_local! {
    /// When the last press on a part began, so the canvas under it can tell
    /// that press from one on empty space.
    static PART_PRESS: Cell<f32> = const { Cell::new(-1.) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Level,
    Rks,
    State,
    Button,
    Tally,
    Stat,
    Title,
    Card,
}

impl Kind {
    const ALL: [Kind; 8] = [Kind::Level, Kind::Rks, Kind::State, Kind::Button, Kind::Tally, Kind::Stat, Kind::Title, Kind::Card];

    fn name(self) -> &'static str {
        match self {
            Kind::Level => "Level",
            Kind::Rks => "RKS",
            Kind::State => "State",
            Kind::Button => "Button",
            Kind::Tally => "Votes",
            Kind::Stat => "Figure",
            Kind::Title => "Title",
            Kind::Card => "Card",
        }
    }

    /// The text and the value a new part starts with.
    fn defaults(self) -> (&'static str, &'static str) {
        match self {
            Kind::Level => ("IN Lv.14", "14.6"),
            Kind::Rks => ("", "15.32"),
            Kind::State => ("Ranked", ""),
            Kind::Button => ("Upload chart", "main"),
            Kind::Tally => ("For", "3/1"),
            Kind::Stat => ("Plays", "67.5k"),
            Kind::Title => ("Studio", ""),
            Kind::Card => ("Aurora Line", "IN Lv.14"),
        }
    }

    /// What the inspector calls the value, or None when the part has none.
    fn value_hint(self) -> Option<&'static str> {
        match self {
            Kind::Level => Some("Difficulty"),
            Kind::Rks => Some("RKS"),
            Kind::Button => Some("main, plain, or danger"),
            Kind::Tally => Some("For/against"),
            Kind::Stat => Some("Value"),
            Kind::Card => Some("Level"),
            Kind::State | Kind::Title => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Part {
    id: u32,
    kind: Kind,
    x: Signal<f32>,
    y: Signal<f32>,
    text: Signal<String>,
    value: Signal<String>,
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// The lab's state, shared by the palette, the canvas, and the inspector.
#[derive(Clone, Copy)]
struct Lab {
    parts: Signal<Rc<[Part]>>,
    selected: Signal<Option<u32>>,
    grid: Signal<bool>,
    scope: Scope,
}

impl Lab {
    fn add(self, kind: Kind, at: (f32, f32), text: String, value: String) {
        thread_local!(static NEXT: Cell<u32> = const { Cell::new(0) });
        let id = NEXT.with(|n| {
            n.set(n.get() + 1);
            n.get()
        });
        let part = self.scope.run(|| Part { id, kind, x: signal(at.0), y: signal(at.1), text: signal(text), value: signal(value) });
        self.parts.update(|parts| *parts = parts.iter().copied().chain([part]).collect());
        self.selected.set(Some(id));
    }

    fn chosen(self) -> Option<Part> {
        let id = self.selected.get()?;
        self.parts.get_clone().iter().find(|p| p.id == id).copied()
    }

    fn remove(self, id: u32) {
        self.parts.update(|parts| *parts = parts.iter().filter(|p| p.id != id).copied().collect());
        self.selected.set(None);
    }

    /// Draw `id` last, over the others.
    fn raise(self, id: u32) {
        self.parts.update(|parts| {
            let (picked, rest): (Vec<Part>, Vec<Part>) = parts.iter().partition(|p| p.id == id);
            *parts = rest.into_iter().chain(picked).collect();
        });
    }
}

fn snap(v: f32) -> f32 {
    (v / GRID).round() * GRID
}

/// A chart like the first sample, with `level` ("IN Lv.14") and
/// `difficulty`, and `name` when given.
fn chart_with(level: &str, difficulty: f32, name: Option<&str>) -> Rc<Chart> {
    let mut chart = (*data::local_charts()[0]).clone();
    let mut words = level.split_whitespace();
    let first = words.next().unwrap_or_default();
    let rest = words.collect::<Vec<_>>().join(" ");
    if rest.is_empty() {
        (chart.class, chart.level) = ("".into(), first.into());
    } else {
        (chart.class, chart.level) = (first.into(), rest.into());
    }
    chart.difficulty = difficulty;
    if let Some(name) = name {
        chart.name = name.into();
    }
    Rc::new(chart)
}

fn dots(count: usize, color: Color) -> ReadSignal<Vec<Color>> {
    *signal(vec![color; count])
}

/// What `kind` draws for `text` and `value`.
fn build(kind: Kind, text: &str, value: &str) -> Node {
    let number = |v: &str| v.trim().parse::<f32>().unwrap_or(0.);
    match kind {
        Kind::Level => super::widgets::level_pill(&chart_with(text, number(value), None), 21., true),
        Kind::Rks => super::ranking::rks_pill(number(value), 21.),
        Kind::State => {
            let state = match text.trim().to_ascii_lowercase().as_str() {
                "ranked" => State::Ranked,
                "special" => State::Special,
                "unstable" => State::Unstable,
                _ => State::Unreviewed,
            };
            state_badge(state, 19.)
        }
        Kind::Button => {
            let text: Rc<str> = text.into();
            match value.trim() {
                "plain" => action("pencil", text, || {}),
                "danger" => danger_action("trash", text, || {}),
                _ => main_action("upload", text, true, || {}),
            }
        }
        Kind::Tally => {
            let mut counts = value.split('/').map(|n| n.trim().parse::<usize>().unwrap_or(0));
            let (yes, no) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
            let green = Color::from_rgba(0x5F, 0xD0, 0x8A, 255);
            let red = Color::from_rgba(0xF0, 0x5A, 0x5A, 255);
            let name: Rc<str> = text.into();
            flexbox().style(style! { width: 320px; }).children(tally((name.into(), dots(yes, green)), (Rc::<str>::from("Reject").into(), dots(no, red)), 3)).into_node()
        }
        Kind::Stat => stat(Rc::<str>::from(text), Rc::<str>::from(value), 22.),
        Kind::Title => bold(Rc::<str>::from(text), 40.).into_node(),
        Kind::Card => {
            let chart = chart_with(value, 14.6, Some(text));
            flexbox()
                .style(style! { width: 220px; height: 140px; })
                .children(super::library::chart_tile(chart, super::library::Show::new(), None))
                .into_node()
        }
    }
}

/// A part where it sits on the canvas: a press selects it, a drag moves it.
fn placed(part: Part, lab: Lab) -> Node {
    let from = Rc::new(Cell::new((0_f32, 0_f32)));
    let chosen = lab.selected.map(move |s| s == Some(part.id));
    let content = computed(move |_| (part.text.get_clone(), part.value.get_clone()));
    flexbox()
        .style(style! { position: absolute; })
        .inset_left(part.x)
        .inset_top(part.y)
        .on_pointer_event(move |event| {
            if event.action() == PointerAction::Down {
                PART_PRESS.set(event.time());
                lab.selected.set(Some(part.id));
            }
        })
        .on_pan(move |event: &PanEvent| match event.phase {
            GesturePhase::Start => {
                from.set((part.x.get_untracked(), part.y.get_untracked()));
                lab.raise(part.id);
            }
            GesturePhase::Update | GesturePhase::End => {
                let (x, y) = from.get();
                part.x.set(snap(x + event.translation.x));
                part.y.set(snap(y + event.translation.y));
            }
            GesturePhase::Cancel => {}
        })
        .children((
            keyed(content, move |(text, value)| build(part.kind, text, value)),
            // The selection frame, outside the part so it never moves it.
            flexbox()
                .style(style! { position: absolute; inset: -5px; border-radius: 6px; pointer-events: none; transition: 160ms ease-out; })
                .outline(px(1.5), paper(0.75), px(0.))
                .opacity(chosen.map(|on| if on { 1. } else { 0. })),
        ))
        .into_node()
}

/// Lines every [`GRID`] px over a canvas up to 3840 × 2160.
fn grid_lines(shown: Signal<bool>) -> Node {
    let (w, h) = (3840_f32, 2160_f32);
    let mut path = String::new();
    for i in 0..=(w / GRID) as usize {
        path.push_str(&format!("M{} 0V{h}", i as f32 * GRID));
    }
    for i in 0..=(h / GRID) as usize {
        path.push_str(&format!("M0 {}H{w}", i as f32 * GRID));
    }
    mue_macroquad::node::path(mue_macroquad::paint::path::PathData::parse(&path).expect("a valid path"))
        .view_box(mue_macroquad::math::Rect::new(0., 0., w, h))
        .stroke(Brush::Solid(Color::new(1., 1., 1., 0.06)))
        .stroke_width(1.)
        .style(style! { position: absolute; left: 0px; top: 0px; pointer-events: none; transition: 200ms ease-out; })
        .width(w)
        .height(h)
        .opacity(shown.map(|on| if on { 1. } else { 0. }))
        .into_node()
}

fn palette(lab: Lab) -> Node {
    let add = move |kind: Kind| {
        // Each new part a step down and right of the last, so none hides
        // another.
        let n = lab.parts.get_clone_untracked().len() as f32;
        let (text, value) = kind.defaults();
        lab.add(kind, (snap(260. + n * 20.), snap(120. + (n * 40.) % 360.)), text.into(), value.into());
    };
    panel()
        .style(style! { position: absolute; left: 17px; top: 84px; width: 190px; padding: 11px; gap: 7px; })
        .children((
            caption("Add"),
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; gap: 6px; }).children(Kind::ALL.iter().map(|&kind| action("plus", kind.name(), move || add(kind))).collect::<Vec<_>>()),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; justify-content: space-between; margin-top: 6px; })
                .children((label("Grid", 19.), switch(lab.grid))),
            danger_action("trash", "Clear", move || {
                lab.parts.set(Rc::from([]));
                lab.selected.set(None);
            }),
        ))
        .into_node()
}

/// Fields for the chosen part's text and value, and Duplicate and Delete.
fn inspector(lab: Lab) -> Node {
    let chosen = computed(move |_| lab.chosen());
    flexbox()
        .style(style! { position: absolute; right: 17px; top: 84px; width: 260px; pointer-events: box-none; })
        .children(keyed(chosen, move |part| {
            let Some(part) = *part else {
                return flexbox().into_node();
            };
            let mut rows: Vec<Node> = vec![caption(part.kind.name()).into_node(), field(part.text, "Text", TextInputKind::Text)];
            if let Some(hint) = part.kind.value_hint() {
                rows.push(field(part.value, hint, TextInputKind::Text));
            }
            rows.push(
                flexbox()
                    .style(style! { flex-direction: row; gap: 6px; margin-top: 4px; })
                    .children((
                        action("copy", "Duplicate", move || {
                            let at = (part.x.get_untracked() + GRID, part.y.get_untracked() + GRID);
                            lab.add(part.kind, at, part.text.get_clone_untracked(), part.value.get_clone_untracked());
                        }),
                        danger_action("trash", "Delete", move || lab.remove(part.id)),
                    ))
                    .into_node(),
            );
            panel().style(style! { padding: 11px; gap: 7px; }).children(rows).into_node()
        }))
        .into_node()
}

pub fn view() -> Node {
    let lab = Lab { parts: signal(Rc::from([])), selected: signal(None), grid: signal(true), scope: current_scope() };
    // A few parts to start from, among them levels past the usual range.
    for (kind, at, text, value) in [
        (Kind::Title, (260., 100.), "Component lab", ""),
        (Kind::Level, (260., 180.), "IN Lv.14", "14.6"),
        (Kind::Level, (260., 220.), "AT Lv.20", "20.3"),
        (Kind::Level, (260., 260.), "SP Lv.72", "72"),
        (Kind::Level, (260., 300.), "EZ Lv.96", "96.4"),
        (Kind::Rks, (480., 180.), "", "15.32"),
        (Kind::State, (480., 220.), "Special", ""),
        (Kind::Button, (480., 260.), "Upload chart", "main"),
        (Kind::Tally, (260., 360.), "For", "2/1"),
        (Kind::Card, (700., 180.), "Aurora Line", "IN Lv.14"),
    ] {
        lab.add(kind, at, text.into(), value.into());
    }
    lab.selected.set(None);
    mue_macroquad::input::back::use_back_handler(true, || super::super::request(|ctx| super::super::pop(ctx, None)));
    flexbox()
        .style(style! { width: 100%; height: 100%; })
        .children(mue_macroquad::inherit::provide_foreground(computed(|_| ink(1.)), move || {
            flexbox()
                .style(style! { position: absolute; inset: 0px; overflow: hidden; })
                .children((
                    super::background(),
                    grid_lines(lab.grid),
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; })
                        .on_pointer_event(move |event| {
                            // A press reaches the part under it first; one that
                            // reached none lets go of the selection.
                            if event.action() == PointerAction::Down && PART_PRESS.get() != event.time() {
                                lab.selected.set(None);
                            }
                        })
                        .children(map_keyed(lab.parts, |p: &Part| p.id, move |p| placed(*p, lab))),
                    palette(lab),
                    inspector(lab),
                    flexbox()
                        .style(style! { position: absolute; left: 17px; top: 22px; width: 45px; height: 45px; })
                        .on_activate(|| super::super::request(|ctx| super::super::pop(ctx, None)))
                        .children(super::glyph(&super::icons().back, 45., ink(1.))),
                    label("Drag a part to move it; it snaps to the grid. Press it to edit its text.", 17.)
                        .color(paper(0.55))
                        .style(style! { position: absolute; left: 80px; top: 36px; }),
                ))
                .into_node()
        }).into_node())
        .into_node()
}
