//! The component lab: Phira's parts on an endless canvas over Phira's
//! background (or a solid gray), for building mockups of whole pages. The
//! palette adds a part; a drag moves it (snapped to the grid), its box
//! resizes, scales, and turns it, and the inspector edits its text, value,
//! icon, and variant. A drag on empty space selects the parts it covers; the toolbar
//! and the keyboard work on the whole selection. Trying it out lets the
//! controls take presses.

mod canvas;
mod kinds;
mod panels;

use kinds::{Kind, Resize};
use mue_components::Node;
use mue_core::{prelude::*, scope::current_scope};
use mue_macroquad::{math::Vector, node::NodeHandle};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Grid spacing in logical pixels; parts snap to it.
const GRID: f32 = 20.;

/// What the canvas can sit on: Phira's background, or a solid gray of
/// that lightness.
const BACKDROPS: [(&str, Option<f32>); 4] = [("Phira", None), ("Black", Some(0.03)), ("Graphite", Some(0.12)), ("Gray", Some(0.26))];

/// A part on the canvas. Its position is its layout box's top-left corner;
/// it turns and scales about the box's center.
#[derive(Clone, Copy)]
struct Part {
    id: u32,
    kind: Kind,
    node: NodeHandle,
    x: Signal<f32>,
    y: Signal<f32>,
    w: Signal<f32>,
    h: Signal<f32>,
    scale: Signal<f32>,
    /// Degrees clockwise.
    angle: Signal<f32>,
    text: Signal<String>,
    value: Signal<String>,
    icon: Signal<&'static str>,
    variant: Signal<usize>,
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// A part as plain values, for the undo history and the clipboard.
#[derive(Clone)]
struct Spec {
    kind: Kind,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    scale: f32,
    angle: f32,
    text: String,
    value: String,
    icon: &'static str,
    variant: usize,
}

impl Spec {
    fn new(kind: Kind, (x, y): (f32, f32)) -> Self {
        let (text, value) = kind.defaults();
        let (w, h) = kind.size();
        Self { kind, x, y, w, h, scale: 1., angle: 0., text: text.into(), value: value.into(), icon: kind.icon().unwrap_or("none"), variant: 0 }
    }

    fn with(mut self, text: &str, value: &str) -> Self {
        (self.text, self.value) = (text.into(), value.into());
        self
    }

    fn sized(mut self, w: f32, h: f32) -> Self {
        (self.w, self.h) = (w, h);
        self
    }

    fn variant(mut self, variant: usize) -> Self {
        self.variant = variant;
        self
    }
}

impl Part {
    fn spec(&self) -> Spec {
        Spec {
            kind: self.kind,
            x: self.x.get_untracked(),
            y: self.y.get_untracked(),
            w: self.w.get_untracked(),
            h: self.h.get_untracked(),
            scale: self.scale.get_untracked(),
            angle: self.angle.get_untracked(),
            text: self.text.get_clone_untracked(),
            value: self.value.get_clone_untracked(),
            icon: self.icon.get_untracked(),
            variant: self.variant.get_untracked(),
        }
    }

    /// The width and height the part is laid out at.
    fn layout_size(&self) -> (f32, f32) {
        let laid = self.node.rect().map(|r| (r.w, r.h));
        match self.kind.resize() {
            Resize::Both => (self.w.get_untracked(), self.h.get_untracked()),
            Resize::Width => (self.w.get_untracked(), laid.map_or(0., |l| l.1)),
            Resize::Scale => laid.unwrap_or((0., 0.)),
        }
    }
}

/// The lab's state, shared by the canvas, the panels, and the keyboard.
#[derive(Clone, Copy)]
struct Lab {
    parts: Signal<Rc<[Part]>>,
    selected: Signal<Rc<[u32]>>,
    grid: Signal<bool>,
    /// Which of [`BACKDROPS`] the canvas sits on.
    backdrop: Signal<usize>,
    /// The panels hidden, leaving the canvas bare.
    bare: Signal<bool>,
    /// Trying the mockup out: controls take presses and parts stay put.
    trying: Signal<bool>,
    /// Where the canvas's origin sits on the screen.
    pan: Signal<Vector>,
    zoom: Signal<f32>,
    /// The box a drag on empty space is selecting with, on the screen.
    marquee: Signal<Option<(Vector, Vector)>>,
    inspector: NodeHandle,
    world: NodeHandle,
    scope: Scope,
}

mue::core::local! {
    static LAB: Cell<Option<Lab>> = const { Cell::new(None) };
    static UNDO: RefCell<Vec<Vec<Spec>>> = const { RefCell::new(Vec::new()) };
    static REDO: RefCell<Vec<Vec<Spec>>> = const { RefCell::new(Vec::new()) };
    static CLIPBOARD: RefCell<Vec<Spec>> = const { RefCell::new(Vec::new()) };
    static NEXT_ID: Cell<u32> = const { Cell::new(0) };
}

impl Lab {
    fn snap(self, v: f32) -> f32 {
        if self.grid.get_untracked() { (v / GRID).round() * GRID } else { v.round() }
    }

    fn make(self, spec: Spec) -> Part {
        let id = NEXT_ID.with(|n| {
            n.set(n.get() + 1);
            n.get()
        });
        self.scope.run(|| Part {
            id,
            kind: spec.kind,
            node: NodeHandle::new(),
            x: signal(spec.x),
            y: signal(spec.y),
            w: signal(spec.w),
            h: signal(spec.h),
            scale: signal(spec.scale),
            angle: signal(spec.angle),
            text: signal(spec.text),
            value: signal(spec.value),
            icon: signal(spec.icon),
            variant: signal(spec.variant),
        })
    }

    /// Put `specs` on the canvas, over the rest, and select them.
    fn place(self, specs: Vec<Spec>) {
        let added: Vec<Part> = specs.into_iter().map(|s| self.make(s)).collect();
        self.selected.set(added.iter().map(|p| p.id).collect());
        self.parts.update(|parts| *parts = parts.iter().copied().chain(added).collect());
    }

    /// A new part of `kind` in the middle of what the canvas shows, a step
    /// past the last one added so none hides another.
    fn add(self, kind: Kind) {
        self.commit();
        mue::core::local!(static STEP: Cell<f32> = const { Cell::new(0.) });
        let step = STEP.with(|s| {
            s.set((s.get() + 1.) % 8.);
            s.get()
        });
        let (sw, sh) = (macroquad::window::screen_width(), macroquad::window::screen_height());
        let center = (Vector::new(sw, sh) * 0.5 - self.pan.get_untracked()) / self.zoom.get_untracked();
        let (w, h) = kind.size();
        let at = (self.snap(center.x - w * 0.5 + step * GRID), self.snap(center.y - h.max(40.) * 0.5 + step * GRID));
        self.place(vec![Spec::new(kind, at)]);
    }

    fn chosen(self) -> Vec<Part> {
        let selected = self.selected.get_clone();
        self.parts.get_clone().iter().filter(|p| selected.contains(&p.id)).copied().collect()
    }

    fn chosen_untracked(self) -> Vec<Part> {
        let selected = self.selected.get_clone_untracked();
        self.parts.get_clone_untracked().iter().filter(|p| selected.contains(&p.id)).copied().collect()
    }

    fn select_only(self, id: u32) {
        self.selected.set(Rc::from([id]));
    }

    fn toggle(self, id: u32) {
        self.selected.update(|s| {
            *s = if s.contains(&id) { s.iter().copied().filter(|&k| k != id).collect() } else { s.iter().copied().chain([id]).collect() };
        });
    }

    /// Remember the canvas as it is, for Undo.
    fn commit(self) {
        let specs = self.parts.get_clone_untracked().iter().map(Part::spec).collect();
        UNDO.with_borrow_mut(|undo| {
            undo.push(specs);
            if undo.len() > 200 {
                undo.remove(0);
            }
        });
        REDO.with_borrow_mut(Vec::clear);
    }

    fn restore(self, specs: Vec<Spec>) {
        self.selected.set(Rc::from([]));
        self.parts.set(specs.into_iter().map(|s| self.make(s)).collect());
    }

    fn undo(self) {
        if let Some(specs) = UNDO.with_borrow_mut(Vec::pop) {
            REDO.with_borrow_mut(|redo| redo.push(self.parts.get_clone_untracked().iter().map(Part::spec).collect()));
            self.restore(specs);
        }
    }

    fn redo(self) {
        if let Some(specs) = REDO.with_borrow_mut(Vec::pop) {
            UNDO.with_borrow_mut(|undo| undo.push(self.parts.get_clone_untracked().iter().map(Part::spec).collect()));
            self.restore(specs);
        }
    }

    fn delete(self) {
        let selected = self.selected.get_clone_untracked();
        if selected.is_empty() {
            return;
        }
        self.commit();
        self.parts.update(|parts| *parts = parts.iter().filter(|p| !selected.contains(&p.id)).copied().collect());
        self.selected.set(Rc::from([]));
    }

    fn copy(self) {
        let specs: Vec<Spec> = self.chosen_untracked().iter().map(Part::spec).collect();
        if !specs.is_empty() {
            CLIPBOARD.with_borrow_mut(|c| *c = specs);
        }
    }

    /// Paste the clipboard a grid step down and right, so a paste after a
    /// paste walks on.
    fn paste(self) {
        let specs = CLIPBOARD.with_borrow_mut(|c| {
            for spec in c.iter_mut() {
                spec.x += GRID;
                spec.y += GRID;
            }
            c.clone()
        });
        if !specs.is_empty() {
            self.commit();
            self.place(specs);
        }
    }

    fn duplicate(self) {
        self.copy();
        self.paste();
    }

    fn nudge(self, dx: f32, dy: f32) {
        let chosen = self.chosen_untracked();
        if chosen.is_empty() {
            return;
        }
        self.commit();
        for part in chosen {
            part.x.update(|x| *x += dx);
            part.y.update(|y| *y += dy);
        }
    }

    fn turn(self, degrees: f32) {
        let chosen = self.chosen_untracked();
        if chosen.is_empty() {
            return;
        }
        self.commit();
        for part in chosen {
            part.angle.update(|a| *a = (*a + degrees).rem_euclid(360.));
        }
    }

    /// Draw the selection over the rest (`front`), or under it.
    fn restack(self, front: bool) {
        let selected = self.selected.get_clone_untracked();
        if selected.is_empty() {
            return;
        }
        self.commit();
        self.parts.update(|parts| {
            let (picked, rest): (Vec<Part>, Vec<Part>) = parts.iter().partition(|p| selected.contains(&p.id));
            *parts = if front { rest.into_iter().chain(picked).collect() } else { picked.into_iter().chain(rest).collect() };
        });
    }

    fn select_all(self) {
        self.selected.set(self.parts.get_clone_untracked().iter().map(|p| p.id).collect());
    }

    /// Line the selection up on one of its bounds: `axis` 0 for x, 1 for
    /// y; `at` 0 for the near edge, 0.5 for the middle, 1 for the far edge.
    fn align(self, axis: usize, at: f32) {
        let chosen = self.chosen_untracked();
        if chosen.len() < 2 {
            return;
        }
        self.commit();
        let span = |p: &Part| {
            let (w, h) = p.layout_size();
            if axis == 0 { (p.x.get_untracked(), w) } else { (p.y.get_untracked(), h) }
        };
        let low = chosen.iter().map(|p| span(p).0).fold(f32::MAX, f32::min);
        let high = chosen.iter().map(|p| span(p).0 + span(p).1).fold(f32::MIN, f32::max);
        let line = low + (high - low) * at;
        for part in &chosen {
            let (_, size) = span(part);
            let start = line - size * at;
            if axis == 0 { part.x.set(start) } else { part.y.set(start) }
        }
    }

    /// Space the selection evenly between its first and last part along
    /// `axis` (0 for x, 1 for y).
    fn distribute(self, axis: usize) {
        let mut chosen = self.chosen_untracked();
        if chosen.len() < 3 {
            return;
        }
        self.commit();
        let span = |p: &Part| {
            let (w, h) = p.layout_size();
            if axis == 0 { (p.x.get_untracked(), w) } else { (p.y.get_untracked(), h) }
        };
        chosen.sort_by(|a, b| span(a).0.total_cmp(&span(b).0));
        let first = span(&chosen[0]).0;
        let last = chosen.last().map(|p| span(p).0 + span(p).1).unwrap_or(first);
        let total: f32 = chosen.iter().map(|p| span(p).1).sum();
        let gap = (last - first - total) / (chosen.len() - 1) as f32;
        let mut at = first;
        for part in &chosen {
            if axis == 0 { part.x.set(at) } else { part.y.set(at) }
            at += span(part).1 + gap;
        }
    }

    /// Zoom to `zoom`, keeping the canvas point under `screen` in place.
    fn zoom_at(self, zoom: f32, screen: Vector) {
        let zoom = zoom.clamp(0.2, 4.);
        let (old, pan) = (self.zoom.get_untracked(), self.pan.get_untracked());
        self.pan.set(screen - (screen - pan) * (zoom / old));
        self.zoom.set(zoom);
    }

    fn zoom_by(self, factor: f32) {
        let (sw, sh) = (macroquad::window::screen_width(), macroquad::window::screen_height());
        self.zoom_at(self.zoom.get_untracked() * factor, Vector::new(sw, sh) * 0.5);
    }

    fn reset_view(self) {
        self.pan.set(Vector::ZERO);
        self.zoom.set(1.);
    }

    /// Whether a field (in the inspector, or one being tried out) has the
    /// keyboard.
    fn typing(self) -> bool {
        let Some(focused) = mue_macroquad::input::focus::focused() else {
            return false;
        };
        [self.inspector, self.world].iter().any(|h| h.get_untracked().is_some_and(|n| n.contains(focused)))
    }
}

/// The lab's keyboard shortcuts; the scene calls this every frame.
pub fn keys() {
    use macroquad::input::{KeyCode, is_key_down, is_key_pressed};
    let Some(lab) = LAB.get() else {
        return;
    };
    if lab.typing() {
        return;
    }
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) || is_key_down(KeyCode::LeftSuper);
    let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    let step = if shift { GRID } else { 1. };
    let pressed = is_key_pressed;
    if ctrl {
        match () {
            _ if pressed(KeyCode::Z) && shift => lab.redo(),
            _ if pressed(KeyCode::Z) => lab.undo(),
            _ if pressed(KeyCode::Y) => lab.redo(),
            _ if pressed(KeyCode::C) => lab.copy(),
            _ if pressed(KeyCode::X) => {
                lab.copy();
                lab.delete();
            }
            _ if pressed(KeyCode::V) => lab.paste(),
            _ if pressed(KeyCode::D) => lab.duplicate(),
            _ if pressed(KeyCode::A) => lab.select_all(),
            _ if pressed(KeyCode::Equal) || pressed(KeyCode::KpAdd) => lab.zoom_by(1.25),
            _ if pressed(KeyCode::Minus) || pressed(KeyCode::KpSubtract) => lab.zoom_by(0.8),
            _ if pressed(KeyCode::Key0) || pressed(KeyCode::Kp0) => lab.reset_view(),
            _ => {}
        }
        return;
    }
    match () {
        _ if pressed(KeyCode::Delete) || pressed(KeyCode::Backspace) => lab.delete(),
        _ if pressed(KeyCode::Escape) => lab.selected.set(Rc::from([])),
        _ if pressed(KeyCode::Left) => lab.nudge(-step, 0.),
        _ if pressed(KeyCode::Right) => lab.nudge(step, 0.),
        _ if pressed(KeyCode::Up) => lab.nudge(0., -step),
        _ if pressed(KeyCode::Down) => lab.nudge(0., step),
        _ if pressed(KeyCode::RightBracket) => lab.restack(true),
        _ if pressed(KeyCode::LeftBracket) => lab.restack(false),
        _ if pressed(KeyCode::R) => lab.turn(if shift { -15. } else { 15. }),
        _ if pressed(KeyCode::G) => lab.grid.toggle(),
        _ if pressed(KeyCode::T) => lab.trying.toggle(),
        _ if pressed(KeyCode::H) => lab.bare.toggle(),
        _ => {}
    }
}

/// The parts the lab opens with: a Studio page built from them, and next
/// to it levels and difficulty bars past the usual range.
fn starting_parts() -> Vec<Spec> {
    use Kind::*;
    let at = |kind: Kind, x: f32, y: f32| Spec::new(kind, (x, y));
    let mut specs = vec![
        at(Title, 240., 40.).with("Studio", ""),
        at(Button, 760., 44.).with("Upload chart", ""),
        at(Button, 620., 44.).with("Log in", "").variant(1),
        at(Panel, 240., 110.).sized(380., 420.),
        at(Tabs, 260., 124.),
        at(Field, 260., 170.).with("Search my charts", "").sized(340., 48.),
        at(StudioCard, 260., 236.).sized(340., 170.),
        at(Pill, 260., 424.).with("Unstable", "").variant(2),
        at(Pill, 350., 424.).with("Reviewing", "").variant(5),
        at(Figure, 260., 456.).with("Plays", "67.5k"),
        at(Figure, 380., 456.).with("Rating", "4.6"),
        at(Panel, 640., 110.).sized(320., 420.).variant(3),
        at(Cover, 640., 110.).with("", "0.6").sized(320., 160.),
        at(Title, 660., 124.).with("Aurora Line", "").variant(1),
        at(Level, 660., 174.),
        at(Bar, 660., 300.).sized(280., 7.),
        at(Votes, 660., 330.).with("Stable", "2/1"),
        at(Text, 660., 400.).with("Stable once three reviewers agree; one objection sends it back.", "").variant(1).sized(280., 0.),
        at(Button, 660., 470.).with("Approve", "").variant(1),
        at(Button, 800., 470.).with("Reject", "").variant(2),
    ];
    specs[1].icon = "upload";
    specs[2].icon = "user-check";
    specs[18].icon = "check";
    specs[19].icon = "close";
    let x = 1080.;
    specs.push(at(Title, x, 40.).with("Extremes", "").variant(1));
    for (k, (level, d)) in [("EZ Lv.4", "4.5"), ("HD Lv.9", "9.5"), ("IN Lv.14", "14.6"), ("AT Lv.20", "20.3"), ("SP Lv.72", "72"), ("EZ Lv.96", "96.4")].into_iter().enumerate() {
        specs.push(at(Level, x, 100. + k as f32 * 40.).with(level, d));
    }
    for (k, d) in ["1", "9.5", "14.6", "18", "20.3", "72", "96.4"].into_iter().enumerate() {
        specs.push(at(Bar, x, 360. + k as f32 * 30.).with("", d).sized(300., 7.));
    }
    // Clear of the back button and the hint above.
    for spec in &mut specs {
        spec.y += 60.;
    }
    specs
}

pub fn view() -> Node {
    let lab = Lab {
        parts: signal(Rc::from([])),
        selected: signal(Rc::from([])),
        grid: signal(true),
        backdrop: signal(0),
        bare: signal(false),
        trying: signal(false),
        pan: signal(Vector::ZERO),
        zoom: signal(1.),
        marquee: signal(None),
        inspector: NodeHandle::new(),
        world: NodeHandle::new(),
        scope: current_scope(),
    };
    LAB.set(Some(lab));
    UNDO.with_borrow_mut(Vec::clear);
    REDO.with_borrow_mut(Vec::clear);
    on_cleanup(|| LAB.set(None));
    lab.place(starting_parts());
    lab.selected.set(Rc::from([]));
    mue_macroquad::input::back::use_back_handler(true, || super::super::request(|ctx| super::super::pop(ctx, None)));
    canvas::view(lab)
}

