//! Studio, the creator center, with a side for each role, switched at the
//! top right (osu!'s beatmap pages and phira-web's dashboards in one place):
//!
//! - **Mapper** (phira-web's My Charts): your charts with their review
//!   state, plays, and rating, upload slots, and for the chosen one where it
//!   stands on the status ladder (uploaded, Community, the stable vote,
//!   Ranked or Loved), why a version was sent back, its history on a
//!   timeline (versions and review votes with the reviewers' comments), and
//!   its versions. Uploading a chart or a new version runs the whole flow
//!   (slots, rules, file, fields) without sending anything ([`upload`]).
//! - **Reviewer** (phira-web's review queue and review card): see
//!   [`review`]. The demo shows a sample queue to everyone.
//!
//! Signed in, the Mapper side shows your charts (`/me/charts`,
//! `/chart/{id}/versions`, and `/chart/{id}/stabilize-status`); signed out,
//! sample charts show the same screen. Slots, the stable vote's deadline,
//! and co-authors are samples either way.
mod review;
mod upload;

use super::data::{self, ApiChart, Chart, MyChart, Page as ApiPage, Stability, Version, local_charts};
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{card, caption, cover, fade_scroll, icon, level_pill, notice, panel, skeleton, stat};
use super::{Anim, Page, block, bold, cubic_out, ink, label, now, on_accent, progress, shade};
use super::super::super::icons::ico;
use mue_components::{system::Palette, *};
use super::timeline::{TimelineBuilder, TimelineItem, timeline, timeline_item};
use mue_core::prelude::*;
use mue_i18n::FluentArgs;
use mue_macroquad::{
    input::hit_test::PointerEvents,
    node::NodeHandle,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};
use std::{cell::Cell, rc::Rc};

// Shared parts of both sides.

pub(super) fn green() -> Color {
    Color::from_rgba(0x6B, 0xD6, 0x8A, 255)
}

pub(super) fn red() -> Color {
    Color::from_rgba(0xFF, 0x7A, 0x7A, 255)
}

pub(super) fn amber() -> Color {
    Color::from_rgba(0xFF, 0xC8, 0x5C, 255)
}

pub(super) fn solid(color: Color, alpha: f32) -> Brush {
    Brush::Solid(Color { a: alpha, ..color })
}

/// A message with one argument, following the language.
pub(super) fn tf1(key: &'static str, name: &'static str, value: impl Into<ArgValue>) -> Prop<Rc<str>> {
    let value = value.into();
    tf("demo", key, move || {
        let mut args = FluentArgs::new();
        match &value {
            ArgValue::Text(text) => args.set(name, text.to_string()),
            ArgValue::Number(n) => args.set(name, *n),
        }
        args
    })
}

/// A message with a number that follows `value` (tracked).
pub(super) fn tf_live(key: &'static str, name: &'static str, value: impl Fn() -> i64 + 'static) -> Prop<Rc<str>> {
    tf("demo", key, move || {
        let mut args = FluentArgs::new();
        args.set(name, value());
        args
    })
}

/// One of `options`, following `index` (tracked). Messages are bound
/// outside, as a binding cannot be made inside a computed value.
pub(super) fn pick(options: Vec<Prop<Rc<str>>>, index: impl Fn() -> usize + 'static) -> ReadSignal<Rc<str>> {
    computed(move |_| options[index().min(options.len() - 1)].get_clone())
}

/// A message with two arguments.
pub(super) fn tf2(key: &'static str, a: (&'static str, ArgValue), b: (&'static str, ArgValue)) -> Prop<Rc<str>> {
    tf("demo", key, move || {
        let mut args = FluentArgs::new();
        for (name, value) in [&a, &b] {
            match value {
                ArgValue::Text(text) => args.set(*name, text.to_string()),
                ArgValue::Number(n) => args.set(*name, *n),
            }
        }
        args
    })
}

#[derive(Clone)]
pub(super) enum ArgValue {
    Text(Rc<str>),
    Number(i64),
}

impl From<&str> for ArgValue {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<Rc<str>> for ArgValue {
    fn from(text: Rc<str>) -> Self {
        Self::Text(text)
    }
}

impl From<i64> for ArgValue {
    fn from(n: i64) -> Self {
        Self::Number(n)
    }
}

/// A small tinted label: a state, a kind, a tag.
pub(super) fn pill(text: impl Into<Prop<Rc<str>>>, palette: Palette) -> Node {
    // Light tints read on the dark page, deep ones on the light page.
    let color = palette.shade(if super::theme::mode() == super::theme::Mode::Light { 700 } else { 300 });
    flexbox()
        .style(style! { align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(7.), Size::Px(0.))}; })
        .height(Size::Px(19.))
        .background(Brush::Solid(Color { a: 0.18, ..color }))
        .children(bold(text, 16.).color(Brush::Solid(color)).line_height(Size::Px(19.)))
        .into_node()
}

/// A row of an icon and a short line.
pub(super) fn icon_line(name: &str, text: impl Into<Prop<Rc<str>>>, tint: Brush) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(Size::Px(6.))
        .children((icon(name, 15., tint.clone()), label(text, 19.).color(tint).text_wrap(true).style(style! { flex: 1; min-width: 0px; })))
        .into_node()
}

/// A secondary pill button with an icon.
pub(super) fn action(name: &'static str, text: impl Into<Prop<Rc<str>>>, enabled: impl Into<Prop<bool>>, act: impl Fn() + 'static) -> Node {
    let enabled: Prop<bool> = enabled.into();
    let on = enabled.clone();
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(10.), Size::Px(0.))}; })
        .height(Size::Px(31.))
        .background(ink(0.08))
        .opacity(enabled.map(|on| if on { 1. } else { 0.4 }))
        .on_activate(move || {
            if on.get_untracked() {
                act();
            }
        })
        .children((icon(name, 13., ink(0.9)), label(text, 19.).color(ink(0.9))))
        .into_node()
}

/// The white pill of a page's main action, with an icon.
pub(super) fn main_action(name: &'static str, text: impl Into<Prop<Rc<str>>>, act: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(10.), Size::Px(0.))}; })
        .height(Size::Px(31.))
        .background(ink(1.))
        .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
        .on_activate(act)
        .children((icon(name, 13., on_accent()), label(text, 19.).color(on_accent())))
        .into_node()
}

/// A bar or highlight that follows the chosen one of `handles` (laid out
/// in `row`): it slides there in 0.3 s when the choice changes, and jumps
/// when the layout moves them (the first layout, a new window size). The
/// position and width, in pixels from the row's left, and an update to run
/// every frame.
fn follower(row: NodeHandle, handles: Rc<[NodeHandle]>, selected: Signal<usize>) -> (Anim, Anim, impl Fn(&f32) + 'static, impl Fn(usize) -> Option<(f32, f32)> + Clone + 'static) {
    let x = Anim::new(0.);
    let w = Anim::new(0.);
    let place = move |k: usize| -> Option<(f32, f32)> {
        let (r, b) = (row.rect()?, handles.get(k)?.rect()?);
        // Not laid out yet.
        (b.w > 0.5).then_some((b.x - r.x, b.w))
    };
    let target = Rc::new(Cell::new(None::<(f32, f32)>));
    {
        let (place, target) = (place.clone(), target.clone());
        watch(*selected, move |selected| {
            let Some(to) = place(selected.get()) else { return };
            let time = if target.get().is_some() { 0.3 } else { 0. };
            x.go(to.0, time);
            w.go(to.1, time);
            target.set(Some(to));
        });
    }
    let update = {
        let place = place.clone();
        move |_: &f32| {
            let Some(to) = place(selected.get_untracked()) else { return };
            if target.get().is_none_or(|(tx, tw)| (tx - to.0).abs() > 0.5 || (tw - to.1).abs() > 0.5) {
                x.go(to.0, 0.);
                w.go(to.1, 0.);
                target.set(Some(to));
            }
        }
    };
    (x, w, update, place)
}

/// How much of the span `(px, pw)` the span `(hx, hw)` covers, 0 to 1.
fn coverage((px, pw): (f32, f32), hx: f32, hw: f32) -> f32 {
    ((px + pw).min(hx + hw) - px.max(hx)).max(0.) / pw.max(1.)
}

/// A choice among `labels`: a compact pill sized to its labels, the white
/// highlight sliding to the chosen one and each label darkening as the
/// highlight covers it.
pub(super) fn switcher(selected: Signal<usize>, labels: Vec<Prop<Rc<str>>>, size: f32) -> Node {
    let row = NodeHandle::new();
    let handles: Rc<[NodeHandle]> = labels.iter().map(|_| NodeHandle::new()).collect();
    let (x, w, update, place) = follower(row, handles.clone(), selected);
    let cells = labels
        .into_iter()
        .enumerate()
        .map(|(k, name)| {
            let place = place.clone();
            let covered = computed(move |_| {
                let (hx, hw) = (x.get(), w.get());
                place(k).map_or(if selected.get() == k { 1. } else { 0. }, |p| coverage(p, hx, hw))
            });
            let tint = covered.map(|c| {
                let (a, b) = (on_accent(), ink(0.8));
                match (a, b) {
                    (Brush::Solid(a), Brush::Solid(b)) => {
                        let mix = |p: f32, q: f32| q + (p - q) * c;
                        Brush::Solid(Color::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a)))
                    }
                    (a, b) => if c > 0.5 { a } else { b },
                }
            });
            super::widgets::card()
                .node_handle(handles[k])
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
                .style(style! { padding: {(Size::Px(size * 0.5625), Size::Px(0.))}; })
                .height(Size::Px(size * 1.375))
                .on_activate(move || selected.set(k))
                .children(label(name, size).color(tint))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .node_handle(row)
        .style(style! { position: relative; flex-direction: row; flex-shrink: 0; align-self: flex-start; border-radius: 999px; })
        .style(style! { padding: {(Size::Px(2.),)}; gap: {Size::Px(2.)}; })
        .background(ink(0.07))
        .on_update(update)
        .children((
            flexbox()
                .style(style! { position: absolute; border-radius: 999px; pointer-events: none; })
                .style(style! { top: {Size::Px(2.)}; bottom: {Size::Px(2.)}; box-shadow: 0px 1px 4px rgba(0, 0, 0, 0.3); })
                .background(ink(1.))
                .opacity(computed(move |_| if w.get() > 0. { 1. } else { 0. }))
                .inset_left(computed(move |_| Size::Px(x.get())))
                .width(computed(move |_| Size::Px(w.get()))),
            cells,
        ))
        .into_node()
}

/// Text tabs over what they switch: the chosen label in full ink, the others
/// muted, and a short bar under the chosen one that slides (and stretches)
/// to the next as the choice changes. The first label starts at the left
/// edge, aligned with the content below.
pub(super) fn tabs(selected: Signal<usize>, labels: Vec<Prop<Rc<str>>>) -> Node {
    let row = NodeHandle::new();
    let handles: Rc<[NodeHandle]> = labels.iter().map(|_| NodeHandle::new()).collect();
    let (x, w, update, place) = follower(row, handles.clone(), selected);
    let cells = labels
        .into_iter()
        .enumerate()
        .map(|(k, name)| {
            let place = place.clone();
            let covered = computed(move |_| {
                let (hx, hw) = (x.get(), w.get());
                place(k).map_or(if selected.get() == k { 1. } else { 0. }, |p| coverage(p, hx, hw))
            });
            super::widgets::card()
                .node_handle(handles[k])
                .style(style! { align-items: center; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                .style(style! { padding: {(Size::Px(0.), Size::Px(6.))}; })
                .on_activate(move || selected.set(k))
                .children(bold(name, 19.).opacity(covered.map(|c| 0.45 + 0.55 * c)))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .node_handle(row)
        .style(style! { position: relative; flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(Size::Px(18.))
        .on_update(update)
        .children((
            cells,
            flexbox()
                .style(style! { position: absolute; bottom: 0px; border-radius: 999px; pointer-events: none; })
                .height(Size::Px(3.))
                .background(ink(1.))
                .inset_left(computed(move |_| Size::Px(x.get())))
                .width(computed(move |_| Size::Px(w.get()))),
        ))
        .into_node()
}

/// The panes of a [`switcher`]: the old one slides out sideways and fades
/// while the new one comes in from the other side (0.4 s). With `flow`, the
/// chosen pane takes its height in the layout (for panes inside a list);
/// otherwise every pane fills the parent.
pub(super) fn slides(selected: Signal<usize>, count: usize, flow: bool, content: impl Fn(usize) -> Node) -> Node {
    let initial = selected.get_untracked();
    let previous = Rc::new(Cell::new(initial));
    let switched = signal((-10_f32, initial, initial));
    watch(*selected, move |selected| {
        let to = selected.get();
        let from = previous.replace(to);
        if from != to {
            switched.set((now(), from, to));
            super::animate_for(0.45);
        }
    });
    let panes = (0..count)
        .map(|index| {
            // (offset, opacity, chosen)
            let motion = computed(move |_| {
                let (start, from, to) = switched.get();
                let p = cubic_out(progress(start, 0.4));
                let sign = if to > from { 1. } else { -1. };
                if index == to {
                    (34. * (1. - p) * sign, p, true)
                } else if index == from && p < 1. {
                    (-34. * p * sign, 1. - p, false)
                } else {
                    (0., 0., false)
                }
            });
            let pane = flexbox()
                .style(style! {
                    flex-direction: column;
                    opacity: {motion.map(|(_, alpha, _)| alpha)};
                    transform: {motion.map(|(dx, _, _)| Transform(vec![TransformOp::Translate(Size::Px(dx), Size::Px(0.))]))};
                    display: {motion.map(|(_, alpha, _)| if alpha > 0. { Display::Flex } else { Display::None })};
                    pointer-events: {motion.map(|(_, _, on)| if on { PointerEvents::BoxNone } else { PointerEvents::None })};
                });
            let pane = if flow {
                pane.style(style! {
                    width: 100%; left: 0px; top: 0px;
                    position: {motion.map(|(_, _, on)| if on { mue_macroquad::style::values::Position::Relative } else { mue_macroquad::style::values::Position::Absolute })};
                })
            } else {
                pane.style(style! { position: absolute; inset: 0px; })
            };
            pane.children(content(index)).into_node()
        })
        .collect::<Vec<_>>();
    let frame = flexbox().style(style! { position: relative; flex-direction: column; });
    if flow {
        frame.style(style! { width: 100%; flex-shrink: 0; })
    } else {
        frame.style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
    }
    .children(panes)
    .into_node()
}

/// `build(key)` in a layer that fills the parent; when `key` changes, the
/// new layer rises in while the old one fades out (0.32 s).
pub(super) fn crossfade<K: Clone + PartialEq + 'static>(key: ReadSignal<K>, build: impl Fn(&K) -> Node + 'static) -> Node {
    let slots = [signal(Some(key.get_clone_untracked())), signal(None::<K>)];
    let front = signal(0_usize);
    let started = signal(-10_f32);
    watch(key, move |key| {
        let key = key.get_clone();
        let f = front.get_untracked();
        if slots[f].get_clone_untracked().as_ref() == Some(&key) {
            return;
        }
        let next = 1 - f;
        batch(|| {
            slots[next].set(Some(key));
            front.set(next);
            started.set(now());
        });
        super::animate_for(0.4);
    });
    let build = Rc::new(build);
    let layers = (0..2)
        .map(|i| {
            let motion = computed(move |_| {
                let p = cubic_out(progress(started.get(), 0.32));
                if front.get() == i { (13. * (1. - p), p, true) } else { (0., 1. - p, false) }
            });
            let content = computed(move |_| if motion.get().1 > 0. { slots[i].get_clone() } else { None });
            let build = build.clone();
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px; flex-direction: column;
                    opacity: {motion.map(|(_, alpha, _)| alpha)};
                    transform: {motion.map(|(dy, _, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))]))};
                    display: {motion.map(|(_, alpha, _)| if alpha > 0. { Display::Flex } else { Display::None })};
                    pointer-events: {motion.map(|(_, _, on)| if on { PointerEvents::BoxNone } else { PointerEvents::None })};
                })
                .children(keyed(content, move |key| match key {
                    Some(key) => build(key),
                    None => flexbox().into_node(),
                }))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox().style(style! { position: relative; flex: 1; min-height: 0px; width: 100%; }).children(layers).into_node()
}

/// A round placeholder avatar with a name's first letter.
pub(super) fn initial(name: &str, radius: f32) -> Node {
    let letter: Rc<str> = name.chars().next().map_or("?".into(), |c| c.to_uppercase().to_string().into());
    let hue = name.bytes().fold(0_u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    flexbox()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .width(Size::Px(radius * 2.))
        .height(Size::Px(radius * 2.))
        .background(Brush::Solid(super::hsl(hue as f32, 0.35, 0.42, 1.)))
        .children(bold(letter, radius * 1.76).color(super::paper(0.95)).line_height(Size::Px(radius * 2.)))
        .into_node()
}

/// Icons of the Studio, drawn like the playground's.
fn register_icons() {
    const ICONS: [(&str, &str); 11] = [
        ("studio-shield", r#"<path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/>"#),
        ("studio-copy", r#"<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/>"#),
        ("studio-ban", r#"<circle cx="12" cy="12" r="8.5"/><path d="M6 6l12 12"/>"#),
        ("studio-wave", r#"<path d="M3 12h1.5M7 8v8M11 5v14M15 9v6M19 11v2"/>"#),
        ("studio-file", r#"<path d="M14 3H7a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V7z"/><path d="M14 3v4h4M9 13h6M9 17h4"/>"#),
        ("studio-eye", r#"<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>"#),
        ("studio-eye-off", r#"<path d="M4 4l16 16M10 5.8a9 9 0 0 1 2-.3c6 0 9.5 6.5 9.5 6.5a17 17 0 0 1-2.6 3.4M6.6 7.6A17 17 0 0 0 2.5 12S6 18.5 12 18.5a9.6 9.6 0 0 0 4.3-1"/>"#),
        ("studio-alert", r#"<path d="M12 4l9 16H3z"/><path d="M12 10v4M12 17v.5"/>"#),
        ("studio-layers", r#"<path d="M12 4l9 5-9 5-9-5z"/><path d="M3 14l9 5 9-5"/>"#),
        ("studio-inbox", r#"<path d="M3 13l3-8h12l3 8v6H3z"/><path d="M3 13h5l1 2h6l1-2h5"/>"#),
        ("studio-sort", r#"<path d="M7 5v14M4 16l3 3 3-3M17 19V5M14 8l3-3 3 3"/>"#),
    ];
    for (name, body) in ICONS {
        let svg = format!(
            r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
        );
        if let Ok(document) = SvgDocument::parse(&svg) {
            register_icon(name, document);
        }
    }
}

// The Mapper side.

/// A version of a chart, as the Versions list shows it.
#[derive(Clone, PartialEq)]
pub(super) struct VersionRow {
    id: i32,
    created: Rc<str>,
    /// phira-web's `VersionStatus`.
    status: Rc<str>,
    current: bool,
}

/// A chart of yours as loaded: what Studio shows of it.
#[derive(Clone, PartialEq)]
pub(super) struct Seed {
    chart: Rc<Chart>,
    /// phira-web's `ReviewState`.
    review: Rc<str>,
    deny_reason: Option<Rc<str>>,
    plays: u64,
    hidden: bool,
    stable: bool,
    ranked: bool,
    stable_request: bool,
    /// Co-authors and whether each has confirmed.
    coauthors: Rc<[(Rc<str>, bool)]>,
    /// The versions, known up front for samples.
    versions: Option<Rc<[VersionRow]>>,
    /// The stable vote's days left (samples).
    days_left: Option<i64>,
    /// Approvals and denials in the stable vote (samples).
    stable_votes: (u32, u32),
    sample: bool,
}

/// A chart on the Mapper side, with what the demo can change about it.
#[derive(Clone)]
pub(super) struct Entry {
    seed: Rc<Seed>,
    review: Signal<Rc<str>>,
    hidden: Signal<bool>,
    stable_request: Signal<bool>,
    versions: Signal<Load<Rc<[VersionRow]>>>,
    fetched: Rc<Cell<bool>>,
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.seed.chart.id == other.seed.chart.id
    }
}

impl Entry {
    fn new(seed: Seed) -> Self {
        let versions = match &seed.versions {
            Some(versions) => Load::Ready(versions.clone()),
            None => Load::Loading,
        };
        Self {
            review: signal(seed.review.clone()),
            hidden: signal(seed.hidden),
            stable_request: signal(seed.stable_request),
            versions: signal(versions),
            fetched: Rc::new(Cell::new(seed.versions.is_some())),
            seed: Rc::new(seed),
        }
    }

    fn id(&self) -> i32 {
        self.seed.chart.id
    }

    /// Load the versions, once.
    fn fetch_versions(&self) {
        if self.fetched.replace(true) {
            return;
        }
        let versions = self.versions;
        net::get(&format!("/chart/{}/versions", self.id()), move |result: Result<Vec<Version>, String>| {
            let _ = versions.try_set(match result {
                Ok(list) => Load::Ready(
                    list.iter()
                        .map(|v| VersionRow { id: v.id, created: data::day(&v.created), status: v.status.as_str().into(), current: v.is_published })
                        .collect(),
                ),
                Err(error) => Load::Failed(error.into()),
            });
        });
    }

    /// Whether the chart waits for a decision (a first review, an edit, or
    /// co-authors), or was sent back. Tracked.
    fn in_review(&self) -> bool {
        self.review.get_clone().as_ref() != "published"
    }
}

/// A review state's name and color.
fn review_state(state: &str) -> (Prop<Rc<str>>, Palette) {
    match state {
        "awaiting_first_review" => (d("state-in-review"), Palette::Yellow),
        "awaiting_collaborators" => (d("state-coauthors"), Palette::Purple),
        "has_pending_edit" => (d("state-edit-review"), Palette::Blue),
        "rejected_edit" => (d("state-edit-rejected"), Palette::Red),
        _ => (d("state-published"), Palette::Green),
    }
}

/// A version status's name and color.
fn version_state(status: &str) -> (Prop<Rc<str>>, Palette) {
    match status {
        "published" => (d("vs-published"), Palette::Green),
        "pending" => (d("vs-pending"), Palette::Yellow),
        "rejected" => (d("vs-rejected"), Palette::Red),
        "awaitingCollaborators" => (d("vs-coauthors"), Palette::Purple),
        "yanked" => (d("vs-yanked"), Palette::Gray),
        _ => (d("vs-superseded"), Palette::Gray),
    }
}

fn version_row(id: i32, day: &str, status: &str, current: bool) -> VersionRow {
    VersionRow { id, created: day.into(), status: status.into(), current }
}

/// Sample charts for signed-out visitors.
fn samples() -> Vec<Seed> {
    let states = ["published", "awaiting_first_review", "has_pending_edit", "rejected_edit", "published", "awaiting_collaborators"];
    let versions: [&[VersionRow]; 6] = [
        &[version_row(4102, "2026-09-02", "superseded", false), version_row(4388, "2026-09-20", "published", true)],
        &[version_row(5120, "2026-11-28", "pending", false)],
        &[version_row(3610, "2026-08-14", "published", true), version_row(5077, "2026-11-25", "pending", false)],
        &[version_row(2954, "2026-07-30", "published", true), version_row(4901, "2026-10-11", "rejected", false)],
        &[
            version_row(1880, "2026-05-02", "superseded", false),
            version_row(2213, "2026-06-10", "superseded", false),
            version_row(2766, "2026-07-21", "published", true),
        ],
        &[version_row(5133, "2026-11-30", "awaitingCollaborators", false)],
    ];
    local_charts()
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, chart)| Seed {
            chart: chart.clone(),
            review: states[i].into(),
            deny_reason: (states[i] == "rejected_edit").then(|| Rc::from("The offset drifts after the bridge.")),
            plays: (data::noise(i as u32 * 17) * 20_000.) as u64,
            hidden: false,
            stable: matches!(i, 0 | 3),
            ranked: i == 0,
            stable_request: i == 2,
            coauthors: if i == 5 { Rc::from([(Rc::from("kiri"), false), (Rc::from("hexa"), true)]) } else { Rc::from([]) },
            versions: Some(versions[i].iter().cloned().collect()),
            days_left: (i == 2).then_some(12),
            stable_votes: if i == 2 { (2, 0) } else { (0, 0) },
            sample: true,
        })
        .collect()
}

/// Your charts, with their illustrations from a multi-get.
fn mine() -> Signal<Load<Rc<[Seed]>>> {
    let state = signal(Load::Loading);
    net::get("/me/charts?pageNum=50", move |result: Result<ApiPage<MyChart>, String>| {
        let mine = match result {
            Ok(page) => page.results,
            Err(error) => {
                let _ = state.try_set(Load::Failed(error.into()));
                return;
            }
        };
        let ids = mine.iter().map(|c| c.id).collect::<Vec<_>>();
        data::charts_by_id(ids, move |_| {
            let seeds: Rc<[Seed]> = mine
                .iter()
                .map(|c| {
                    let chart = data::known_chart(c.id).unwrap_or_else(|| {
                        Rc::new(Chart::from_api(&ApiChart {
                            id: c.id,
                            name: c.name.clone(),
                            level: c.level.clone(),
                            difficulty: c.difficulty,
                            charter: c.charter.clone(),
                            composer: c.composer.clone(),
                            illustrator: c.illustrator.clone(),
                            description: None,
                            ranked: c.ranked,
                            reviewed: c.review_state == "published",
                            stable: c.stable,
                            illustration: String::new(),
                            uploader: 0,
                            tags: Vec::new(),
                            rating: c.rating,
                            rating_count: Some(c.rating_count),
                            updated: c.updated.clone(),
                        }))
                    });
                    Seed {
                        chart,
                        review: c.review_state.as_str().into(),
                        deny_reason: c.deny_reason.as_deref().map(Rc::from),
                        plays: c.play_count,
                        hidden: c.hidden,
                        stable: c.stable,
                        ranked: c.ranked,
                        stable_request: c.stable_request,
                        coauthors: Rc::from([]),
                        versions: None,
                        days_left: None,
                        stable_votes: (0, 0),
                        sample: false,
                    }
                })
                .collect();
            let _ = state.try_set(Load::Ready(seeds));
        });
    });
    state
}

/// How far a chart got on the status ladder: uploaded, Community (the
/// first review), the stable vote, then Ranked or Loved. The number of
/// steps done, and whether the next one is under way. Tracked.
fn stage(entry: &Entry) -> (usize, bool) {
    let review = entry.review.get_clone();
    let first_done = !matches!(review.as_ref(), "awaiting_first_review" | "awaiting_collaborators");
    if !first_done {
        (1, true)
    } else if entry.seed.stable {
        (4, false)
    } else if entry.stable_request.get() {
        (2, true)
    } else {
        (2, false)
    }
}

/// The ladder, small, for a row: four segments.
fn mini_ladder(entry: &Entry) -> Node {
    let entry = entry.clone();
    let stage = computed(move |_| stage(&entry));
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(Size::Px(2.))
        .children(
            (0..4)
                .map(|i| {
                    flexbox()
                        .style(style! { border-radius: 999px; transition: 200ms ease-out; })
                        .width(Size::Px(12.))
                        .height(Size::Px(4.))
                        .background(stage.map(move |(done, going)| {
                            if i < done {
                                ink(0.85)
                            } else if i == done && going {
                                solid(amber(), 0.8)
                            } else {
                                ink(0.14)
                            }
                        }))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node()
}

/// The ladder for the chosen chart, with the stable vote's tally while it
/// runs. `votes` is the tally from the server, for your own charts.
fn ladder(entry: &Entry, votes: ReadSignal<Option<(u32, u32)>>) -> Node {
    let e = entry.clone();
    let stage = computed(move |_| stage(&e));
    let ranked = entry.seed.ranked;
    let step = move |i: usize, name: &'static str, text: Prop<Rc<str>>| {
        let done = stage.map(move |(done, _)| i < done);
        let going = stage.map(move |(done, going)| i == done && going);
        let ring = computed(move |_| if going.get() { solid(amber(), 0.9) } else { ink(0.) });
        flexbox()
            .style(style! { flex-direction: column; align-items: center; flex-shrink: 0; })
            .gap(Size::Px(4.))
            .width(Size::Px(73.))
            .children((
                flexbox()
                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; transition: 220ms ease-out; })
                    .width(Size::Px(26.))
                    .height(Size::Px(26.))
                    .background(done.map(|on| if on { ink(1.) } else { ink(0.1) }))
                    .outline(Size::Px(2.), ring, Size::Px(-2.))
                    .children(icon(name, 13., done.map(|on| if on { on_accent() } else { ink(0.5) }))),
                label(text, 16.).color(done.map(|on| if on { ink(0.95) } else { ink(0.55) })).style(style! { text-align: center; }),
            ))
            .into_node()
    };
    let link = move |i: usize| {
        flexbox()
            .style(style! { flex: 1; min-width: 0px; transition: 220ms ease-out; })
            .style(style! { margin-top: {Size::Px(12.)}; })
            .height(Size::Px(2.))
            .background(stage.map(move |(done, _)| if i < done { ink(0.6) } else { ink(0.14) }))
            .into_node()
    };
    // The last step names both ends, the reached one lit.
    let end = |text: Prop<Rc<str>>, lit: bool| {
        let lit = stage.map(move |(done, _)| done >= 4 && lit);
        flexbox()
            .style(style! { align-items: center; border-radius: 999px; flex-shrink: 0; transition: 220ms ease-out; })
            .style(style! { padding: {(Size::Px(6.), Size::Px(0.))}; })
            .height(Size::Px(18.))
            .background(lit.map(|on| if on { ink(1.) } else { ink(0.08) }))
            .children(bold(text, 14.).line_height(Size::Px(18.)).color(lit.map(|on| if on { on_accent() } else { ink(0.5) })))
            .into_node()
    };
    let last = flexbox()
        .style(style! { flex-direction: column; align-items: center; flex-shrink: 0; })
        .gap(Size::Px(4.))
        .children((
            flexbox()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; transition: 220ms ease-out; })
                .width(Size::Px(26.))
                .height(Size::Px(26.))
                .background(stage.map(|(done, _)| if done >= 4 { ink(1.) } else { ink(0.1) }))
                .children(icon("star", 13., stage.map(|(done, _)| if done >= 4 { on_accent() } else { ink(0.5) }))),
            flexbox().style(style! { flex-direction: row; }).gap(Size::Px(3.)).children((end(t("common", "chart-ranked"), ranked), end(d("loved"), !ranked))),
        ))
        .into_node();
    let row = flexbox().style(style! { flex-direction: row; align-items: flex-start; width: 100%; flex-shrink: 0; }).children((
        step(0, "upload", d("ladder-uploaded")),
        link(0),
        step(1, "user-check", d("ladder-community")),
        link(1),
        step(2, "check", d("ladder-stable")),
        link(2),
        last,
    ));
    // The tally: approvals, denials, and the days left.
    let e = entry.clone();
    let voting = computed(move |_| e.stable_request.get() && !e.seed.stable);
    let (sample_votes, days_left) = (entry.seed.stable_votes, entry.seed.days_left);
    let sample = entry.seed.sample;
    let tally = presence(voting, move || {
        let counts = computed(move |_| if sample { Some(sample_votes) } else { votes.get() });
        let dots = move |count: ReadSignal<u32>, color: Color| {
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(Size::Px(3.))
                .children(
                    (0..3_u32)
                        .map(|i| {
                            flexbox()
                                .style(style! { border-radius: 999px; transition: 200ms ease-out; })
                                .width(Size::Px(8.))
                                .height(Size::Px(8.))
                                .background(count.map(move |n| if i < n { solid(color, 1.) } else { ink(0.14) }))
                                .into_node()
                        })
                        .collect::<Vec<_>>(),
                )
                .into_node()
        };
        let approvals = counts.map(|c| c.map_or(0, |c| c.0));
        let denials = counts.map(|c| c.map_or(0, |c| c.1));
        let mut parts = vec![
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((icon("check", 13., solid(green(), 1.)), dots(approvals, green()))).into_node(),
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((icon("close", 13., solid(red(), 1.)), dots(denials, red()))).into_node(),
        ];
        if let Some(days) = days_left {
            parts.push(icon_line("clock", tf1("days-left", "n", days), ink(0.65)));
        }
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; border-radius: {Size::Px(7.)}; })
            .style(style! { gap: {Size::Px(17.)}; padding: {(Size::Px(8.), Size::Px(10.))}; margin-top: {Size::Px(7.)}; })
            .background(ink(0.05))
            .children(parts)
    })
    .collapse(true)
    .animation(PresenceAnimation::fade())
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24));
    flexbox().style(style! { flex-direction: column; width: 100%; flex-shrink: 0; }).children((row, tally)).into_node()
}

fn row(entry: Entry, chosen: Signal<Option<i32>>) -> Node {
    let id = entry.id();
    let on = chosen.map(move |c| c == Some(id));
    let chart = entry.seed.chart.clone();
    let state = entry.review;
    let rating: Rc<str> = chart.rating.map_or("–".into(), |r| format!("{r:.1}").into());
    card()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(7.), Size::Px(7.))}; })
        .background(on.map(|on| if on { ink(0.1) } else { shade(0.) }))
        .on_activate(move || chosen.set(Some(id)))
        .children((
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                .width(Size::Px(73.))
                .height(Size::Px(41.))
                .children(cover(&chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                    keyed(state, |state| {
                        let (text, palette) = review_state(state);
                        pill(text, palette)
                    }),
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(2.)).children((
                        icon("play", 11., ink(0.5)),
                        label(data::compact(entry.seed.plays), 16.).color(ink(0.55)),
                    )),
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(2.)).children((
                        icon("star", 11., ink(0.5)),
                        label(rating, 16.).color(ink(0.55)),
                    )),
                )),
            )),
            mini_ladder(&entry),
        ))
        .into_node()
}

/// The history of a chart: versions and review votes, newest first.
fn history(entry: &Entry, votes: Signal<Load<Stability>>) -> Node {
    let line = |t: TimelineBuilder| t.palette(Palette::Gray).line_color(ink(0.14)).style(style! { color: #ffffff; });
    if entry.seed.sample {
        // The sample's story as loaded, then what this session uploaded.
        let seed = entry.seed.clone();
        let (review, versions) = (entry.review, entry.versions);
        let known = seed.versions.as_ref().map_or(0, |v| v.len());
        let state = computed(move |_| (review.get_clone(), versions.get_clone().ready().map_or(0, |v| v.len())));
        return flexbox()
            .style(style! { flex-direction: column; })
            .children(keyed(state, move |(review, count)| {
                let uploaded = |n: i64, day: Rc<str>| timeline_item(tf1("tl-uploaded", "n", n)).description(day).indicator(ico("upload"));
                let approved = |who: &'static str, day: &'static str| {
                    timeline_item(tf1("tl-approved", "who", who)).description(day).indicator(ico("check")).palette(Palette::Green)
                };
                let votes = |n: i64| tf2("tl-votes", ("n", n.into()), ("total", 3.into()));
                let first_day: Rc<str> = seed.versions.as_ref().and_then(|v| v.first().map(|v| v.created.clone())).unwrap_or_else(|| "2026-09-02".into());
                let mut items = vec![uploaded(1, first_day)];
                match seed.review.as_ref() {
                    "awaiting_first_review" => items.push(
                        timeline_item(d("tl-waiting")).description(votes(if seed.plays == 0 { 0 } else { 2 })).indicator(ico("clock")).palette(Palette::Yellow),
                    ),
                    "rejected_edit" | "has_pending_edit" => {
                        items.push(approved("tamsin", "2026-09-05"));
                        items.push(timeline_item(d("tl-published")).description("2026-09-06").indicator(ico("star")).palette(Palette::Green));
                        items.push(uploaded(2, "2026-10-11".into()));
                        if seed.review.as_ref() == "rejected_edit" {
                            items.push(
                                timeline_item(tf1("tl-denied", "who", "q.e.d."))
                                    .description("2026-10-14")
                                    .indicator(ico("close"))
                                    .palette(Palette::Red)
                                    .body(label(seed.deny_reason.clone().unwrap_or_default(), 19.).text_wrap(true).color(ink(0.8))),
                            );
                        } else {
                            items.push(timeline_item(d("state-edit-review")).description(votes(1)).indicator(ico("clock")).palette(Palette::Blue));
                        }
                    }
                    "awaiting_collaborators" => items.push(
                        timeline_item(d("tl-coauthors"))
                            .description(tf1("tl-unconfirmed", "who", "kiri"))
                            .indicator(ico("user-plus"))
                            .palette(Palette::Purple),
                    ),
                    _ => {
                        items.push(approved("fennel", "2026-09-03"));
                        items.push(approved("gale", "2026-09-04"));
                        items.push(timeline_item(d("tl-published")).description("2026-09-04").indicator(ico("star")).palette(Palette::Green));
                    }
                }
                // Versions uploaded since.
                let before = if matches!(seed.review.as_ref(), "rejected_edit" | "has_pending_edit") { 2 } else { known.max(1) };
                for n in known..*count {
                    items.push(uploaded((before + n - known + 1) as i64, data::today().into()));
                }
                if *count > known && review.as_ref() == "has_pending_edit" {
                    items.push(timeline_item(d("state-edit-review")).description(votes(0)).indicator(ico("clock")).palette(Palette::Blue));
                }
                items.reverse();
                line(timeline()).items(items).into_node()
            }))
            .into_node();
    }
    let versions = entry.versions;
    flexbox()
        .style(style! { flex-direction: column; })
        .children(keyed(computed(move |_| (versions.get_clone(), votes.get_clone())), move |(versions, votes)| {
            if matches!(versions, Load::Loading) || matches!(votes, Load::Loading) {
                return flexbox()
                    .style(style! { flex-direction: column; })
                    .gap(Size::Px(11.))
                    .children((skeleton(Some(280.), 17.), skeleton(Some(224.), 17.), skeleton(Some(252.), 17.)))
                    .into_node();
            }
            // (time, item) pairs, sorted newest first.
            let mut events: Vec<(Rc<str>, TimelineItem)> = Vec::new();
            if let Load::Ready(versions) = versions {
                for (n, v) in versions.iter().enumerate() {
                    let (state, palette) = version_state(&v.status);
                    events.push((
                        v.created.clone(),
                        timeline_item(tf1("tl-version", "n", n as i64 + 1)).description(state).indicator(ico("upload")).palette(palette),
                    ));
                }
            }
            if let Load::Ready(votes) = votes {
                for vote in &votes.history {
                    let who: Rc<str> = vote.reviewer_name.as_deref().unwrap_or("?").into();
                    let (key, name, palette) = match vote.approve {
                        Some(true) => ("tl-approved", "check", Palette::Green),
                        Some(false) => ("tl-denied", "close", Palette::Red),
                        None => ("tl-comment", "pencil", Palette::Gray),
                    };
                    let mut item = timeline_item(tf1(key, "who", who)).description(data::day(&vote.time)).indicator(ico(name)).palette(palette);
                    if let Some(comment) = vote.comment.as_deref().filter(|c| !c.trim().is_empty()) {
                        item = item.body(label(comment.trim(), 19.).text_wrap(true).color(ink(0.8)));
                    }
                    events.push((data::day(&vote.time), item));
                }
            }
            if events.is_empty() {
                return notice("clock", t("common", "list-empty"));
            }
            events.sort_by(|a, b| b.0.cmp(&a.0));
            line(timeline()).items(events.into_iter().map(|(_, item)| item)).into_node()
        }))
        .into_node()
}

/// The versions of a chart, newest first.
fn versions(entry: &Entry) -> Node {
    flexbox()
        .style(style! { flex-direction: column; width: 100%; })
        .children(keyed(entry.versions, |versions| match versions {
            Load::Loading => flexbox()
                .style(style! { flex-direction: column; })
                .gap(Size::Px(9.))
                .children((skeleton(None, 34.), skeleton(None, 34.)))
                .into_node(),
            Load::Failed(error) => notice("refresh", error.clone()),
            Load::Ready(list) => {
                let count = list.len();
                let rows = list
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(n, v)| {
                        let (state, palette) = version_state(&v.status);
                        let mut tags = vec![pill(state, palette)];
                        if v.current {
                            tags.push(pill(d("version-current"), Palette::Gray));
                        }
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
                            .style(style! { gap: {Size::Px(8.)}; padding: {(Size::Px(8.), Size::Px(9.))}; })
                            .background(ink(if n + 1 == count { 0.07 } else { 0.035 }))
                            .children((
                                icon("studio-layers", 17., ink(0.6)),
                                flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(2.)).children((
                                    bold(tf1("tl-version", "n", n as i64 + 1), 19.),
                                    label(Rc::<str>::from(format!("#{} · {}", v.id, v.created)), 16.).color(ink(0.5)),
                                )),
                                flexbox().style(style! { flex-direction: row; }).gap(Size::Px(4.)).children(tags),
                            ))
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(4.)).children(rows).into_node()
            }
        }))
        .into_node()
}

/// A callout with an icon in a tint: why a version was sent back, who has
/// not confirmed.
fn callout(name: &'static str, color: Color, title: Prop<Rc<str>>, body: Node) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: flex-start; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
        .style(style! { gap: {Size::Px(8.)}; padding: {(Size::Px(9.), Size::Px(10.))}; })
        .background(solid(color, 0.12))
        .children((
            icon(name, 17., solid(color, 1.)),
            flexbox()
                .style(style! { flex-direction: column; flex: 1; min-width: 0px; })
                .gap(Size::Px(3.))
                .children((bold(title, 19.).color(solid(color, 1.)), body)),
        ))
        .into_node()
}

/// A part of a detail pane: its caption (or tabs) over its content, closer
/// to each other than to the parts around them.
pub(super) fn section(head: impl IntoNode, content: impl IntoNode) -> Node {
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
        .gap(Size::Px(7.))
        .children((head.into_node(), content.into_node()))
        .into_node()
}

/// The gap between the parts of a detail pane.
pub(super) const SECTION_GAP: f32 = 18.;

fn detail(entry: Entry, actions: Actions) -> Node {
    entry.fetch_versions();
    let chart = entry.seed.chart.clone();
    let seed = entry.seed.clone();
    let votes: Signal<Load<Stability>> = if seed.sample {
        signal(Load::Ready(Stability::default()))
    } else {
        net::fetch(&format!("/chart/{}/stabilize-status", chart.id))
    };
    let tally = computed(move |_| match votes.get_clone() {
        Load::Ready(s) => Some((
            s.history.iter().filter(|v| v.approve == Some(true)).count() as u32,
            s.history.iter().filter(|v| v.approve == Some(false)).count() as u32,
        )),
        _ => None,
    });
    let review = entry.review;
    // The cover opens the chart's song screen, growing from it.
    let handle = mue_macroquad::node::NodeHandle::new();
    let open_chart = chart.clone();
    let header = card()
        .node_handle(handle)
        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::song::open(open_chart.clone(), rect);
            }
        })
        .height(Size::Px(123.))
        .children((
            cover(&chart, true),
            flexbox().style(style! { position: absolute; inset: 0px; background: {shade(0.45)}; }),
            flexbox()
                .style(style! { position: absolute; flex-direction: column; })
                .style(style! { left: {Size::Px(13.)}; bottom: {Size::Px(11.)}; right: {Size::Px(13.)}; gap: {Size::Px(4.)}; })
                .children((
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((
                        keyed(review, |state| {
                            let (text, palette) = review_state(state);
                            pill(text, palette)
                        }),
                        level_pill(&chart, 16., true),
                        presence(entry.hidden, || pill(d("hidden-short"), Palette::Gray)).animation(PresenceAnimation::fade()),
                    )),
                    bold(chart.name.clone(), 36.).style(style! { text-overflow: ellipsis; }),
                )),
        ))
        .into_node();
    // On a narrow panel the stats wrap instead of running out of it.
    let stats = flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; flex-shrink: 0; })
        .style(style! { column-gap: {Size::Px(28.)}; row-gap: {Size::Px(9.)}; })
        .children((
            stat(d("plays"), data::compact(seed.plays), 25.),
            stat(t("song", "info-rating"), Rc::<str>::from(chart.rating.map_or("–".to_string(), |r| format!("{r:.2}"))), 25.),
            stat(d("votes"), Rc::<str>::from(chart.votes.to_string()), 25.),
            stat(d("updated"), chart.updated.clone(), 25.),
        ))
        .into_node();
    // Uploading needs the chart out of a first review; a stable vote, a
    // Community chart that is not stable and not voting yet.
    let e = entry.clone();
    let can_update = computed(move |_| !matches!(e.review.get_clone().as_ref(), "awaiting_first_review" | "awaiting_collaborators" | "has_pending_edit"));
    let e = entry.clone();
    let can_request = computed(move |_| stage(&e) == (2, false));
    let buttons = {
        let (update_entry, request_entry, hide_entry) = (entry.clone(), entry.clone(), entry.clone());
        let hidden = entry.hidden;
        flexbox().style(style! { flex-direction: row; flex-wrap: wrap; flex-shrink: 0; }).gap(Size::Px(6.)).children((
            action("upload", d("upload-version"), can_update, move || actions.update(update_entry.clone())),
            action("arrow-up", t("song", "stabilize"), can_request, move || {
                request_entry.stable_request.set(true);
                super::note(format!("{} · {}", super::i18n::now("song", "stabilize-requested"), super::i18n::now("demo", "not-sent")));
            }),
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
                .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(10.), Size::Px(0.))}; })
                .height(Size::Px(31.))
                .background(ink(0.08))
                .on_activate(move || {
                    hide_entry.hidden.update(|h| *h = !*h);
                    let not_sent = super::i18n::now("demo", "not-sent");
                    super::note(if hide_entry.hidden.get_untracked() { format!("{} · {not_sent}", super::i18n::now("demo", "hidden-short")) } else { not_sent.to_string() });
                })
                .children((
                    keyed(hidden, |hidden| icon(if *hidden { "studio-eye" } else { "studio-eye-off" }, 13., ink(0.9))),
                    keyed(hidden, |hidden| label(if *hidden { d("show-in-library") } else { d("hide-from-library") }, 19.).color(ink(0.9)).into_node()),
                )),
        ))
    };
    // Why it was sent back, and who has not confirmed.
    let rejected = review.map(|r| r.as_ref() == "rejected_edit");
    let reason = seed.deny_reason.clone();
    let rejection = presence(rejected, move || {
        callout(
            "studio-alert",
            red(),
            d("deny-reason"),
            match &reason {
                Some(reason) => label(reason.clone(), 19.).text_wrap(true).color(ink(0.85)).into_node(),
                None => label(d("deny-in-inbox"), 19.).text_wrap(true).color(ink(0.65)).into_node(),
            },
        )
    })
    .collapse(true)
    .animation(PresenceAnimation::fade());
    let waiting = review.map(|r| r.as_ref() == "awaiting_collaborators");
    let coauthors = seed.coauthors.clone();
    let coauthor_box = presence(waiting, move || {
        let rows = coauthors
            .iter()
            .map(|(name, confirmed)| {
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; })
                    .gap(Size::Px(6.))
                    .children((
                        initial(name, 8.),
                        label(name.clone(), 19.).style(style! { flex: 1; }),
                        icon(if *confirmed { "check" } else { "clock" }, 13., if *confirmed { solid(green(), 1.) } else { ink(0.55) }),
                    ))
                    .into_node()
            })
            .collect::<Vec<_>>();
        callout("user-plus", Color::from_rgba(0xC4, 0x9A, 0xFF, 255), d("coauthors"), flexbox().style(style! { flex-direction: column; }).gap(Size::Px(4.)).children(rows).into_node())
    })
    .collapse(true)
    .animation(PresenceAnimation::fade());
    // History or versions.
    let tab = signal(0_usize);
    let pages = {
        let entry = entry.clone();
        slides(tab, 2, true, move |i| if i == 0 { history(&entry, votes) } else { versions(&entry) })
    };
    // The cover with its numbers and actions under it, as one part.
    let top = flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
        .gap(Size::Px(9.))
        .children((header, stats, buttons.into_node()))
        .into_node();
    let sections: Vec<Node> = vec![
        top,
        rejection.into_node(),
        coauthor_box.into_node(),
        section(caption(d("progress")), ladder(&entry, tally)),
        section(tabs(tab, vec![d("history"), d("versions")]), pages),
    ];
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: {Size::Px(SECTION_GAP)}; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(17.), Size::Px(0.))}; })
                .children(sections),
        )
        .into_node()
}

/// What the Mapper side does to its list: open the upload flow for a new
/// chart or a new version.
#[derive(Clone, Copy)]
struct Actions {
    upload: Signal<Option<upload::Target>>,
}

impl Actions {
    fn update(self, entry: Entry) {
        self.upload.set(Some(upload::Target::Version(entry)));
    }
}

/// Slots: three to start, two more for each stable chart (the review
/// board's proposal gives Loved charts slots too). Charts not yet stable
/// use one each.
fn slots(entries: &[Entry]) -> (usize, usize) {
    let stable = entries.iter().filter(|e| e.seed.stable).count();
    (entries.len() - stable, 3 + 2 * stable)
}

fn mapper(seeds: Rc<[Seed]>, signed_in: bool) -> Node {
    let entries = signal(seeds.iter().cloned().map(Entry::new).collect::<Rc<[Entry]>>());
    let chosen = signal(seeds.first().map(|s| s.chart.id));
    let upload_target = signal(None::<upload::Target>);
    let actions = Actions { upload: upload_target };
    let filter = signal(0_usize);
    let shown = computed(move |_| {
        let f = filter.get();
        entries
            .get_clone()
            .iter()
            .filter(|e| match f {
                1 => e.in_review(),
                2 => !e.in_review(),
                _ => true,
            })
            .cloned()
            .collect::<Rc<[Entry]>>()
    });
    let list = transition_group(shown, |e: &Entry| e.id(), move |e| row(e.clone(), chosen))
        .animation(PresenceAnimation::fade().slide(0., 8.))
        .animate_height(true)
        .style(style! { flex-direction: column; width: 100%; })
        .gap(Size::Px(3.));
    let detail_view = crossfade(*chosen, move |id| match id.and_then(|id| entries.get_clone_untracked().iter().find(|e| e.id() == id).cloned()) {
        Some(entry) => detail(entry, actions),
        None => notice("upload", t("common", "list-empty")),
    });
    // Totals over your charts.
    let totals = computed(move |_| {
        let all = entries.get_clone();
        let plays: u64 = all.iter().map(|e| e.seed.plays).sum();
        let rated: Vec<f32> = all.iter().filter_map(|e| e.seed.chart.rating).collect();
        let rating = if rated.is_empty() { None } else { Some(rated.iter().sum::<f32>() / rated.len() as f32) };
        (all.len(), plays, rating, slots(&all))
    });
    let slot_fraction = Anim::new(untracked(|| {
        let (used, total) = totals.get().3;
        used as f32 / total.max(1) as f32
    }));
    watch(totals, move |totals| {
        let (_, _, _, (used, total)) = totals.get();
        slot_fraction.go(used as f32 / total.max(1) as f32, 0.5);
    });
    let overview = flexbox()
        .style(style! { flex-direction: row; align-items: flex-end; flex-shrink: 0; })
        .gap(Size::Px(22.))
        .children((
            stat(d("studio-charts"), totals.map(|t| Rc::<str>::from(t.0.to_string())), 22.),
            stat(d("plays"), totals.map(|t| data::compact(t.1)), 22.),
            stat(t("song", "info-rating"), totals.map(|t| Rc::<str>::from(t.2.map_or("–".to_string(), |r| format!("{r:.2}")))), 22.),
            flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(3.)).children((
                stat(d("studio-slots"), totals.map(|t| Rc::<str>::from(format!("{}/{}", t.3.0, t.3.1))), 22.),
                flexbox()
                    .style(style! { position: relative; border-radius: 999px; overflow: hidden; width: 100%; })
                    .height(Size::Px(4.))
                    .background(ink(0.12))
                    .children(
                        flexbox()
                            .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; border-radius: 999px; })
                            .width(computed(move |_| Size::Percent(slot_fraction.get() * 100.)))
                            .background(ink(0.85)),
                    ),
            )),
        ))
        .into_node();
    let open_upload = move || upload_target.set(Some(upload::Target::New));
    let header: Node = if signed_in {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
            .gap(Size::Px(7.))
            .children((caption(d("studio-mine")).style(style! { flex: 1; }), main_action("upload", d("upload-chart"), open_upload)))
            .into_node()
    } else {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
            .gap(Size::Px(7.))
            .children((
                caption(d("sample-charts")).style(style! { flex: 1; }),
                action("user-check", t("login", "login"), true, super::login::open),
                main_action("upload", d("upload-chart"), open_upload),
            ))
            .into_node()
    };
    // A new chart joins the list on top; a new version waits for review.
    let uploaded = move |done: upload::Done| match done {
        upload::Done::New(seed) => {
            let id = seed.chart.id;
            let entry = Entry::new(seed);
            entries.update(|list| *list = std::iter::once(entry).chain(list.iter().cloned()).collect());
            filter.set(0);
            chosen.set(Some(id));
        }
        upload::Done::Version(entry) => {
            entry.review.set("has_pending_edit".into());
            entry.versions.update(|versions| {
                if let Load::Ready(list) = versions {
                    let next = list.iter().map(|v| v.id).max().unwrap_or(0) + 1;
                    *list = list.iter().cloned().chain(std::iter::once(VersionRow { id: next, created: data::today().into(), status: "pending".into(), current: false })).collect();
                }
            });
        }
    };
    let slot_state = computed(move |_| totals.get().3);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(
                Page::Studio,
                1,
                panel()
                    .style(style! { position: absolute; })
                    .style(style! { left: {Size::Px(34.)}; top: {Size::Px(90.)}; bottom: {Size::Px(17.)}; width: {Size::Px(437.)}; padding: {(Size::Px(11.), Size::Px(9.))}; gap: {Size::Px(9.)}; })
                    .children((
                        // Aligned with the rows' content below.
                        flexbox()
                            .style(style! { flex-direction: column; flex-shrink: 0; })
                            .style(style! { gap: {Size::Px(11.)}; padding: {(Size::Px(0.), Size::Px(7.))}; })
                            .children((header, overview, tabs(filter, vec![d("filter-all"), d("state-in-review"), d("state-published")]))),
                        fade_scroll()
                            .style(style! { flex: 1; min-height: 0px; width: 100%; })
                            .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(list)),
                    )),
            ),
            block(
                Page::Studio,
                2,
                panel()
                    .style(style! { position: absolute; })
                    .style(style! { left: {Size::Px(493.)}; right: {Size::Px(34.)}; top: {Size::Px(90.)}; bottom: {Size::Px(17.)}; padding: {(Size::Px(13.), Size::Px(13.))}; })
                    .children(detail_view),
            ),
            upload::dialog(upload_target, slot_state, uploaded),
        ))
        .into_node()
}

/// The Mapper side: sample charts signed out, yours signed in.
fn mapper_side() -> Node {
    let me = data::store().me;
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(me.map(|me| me.map(|m| m.id)), |id| match id {
            None => mapper(samples().into(), false),
            Some(_) => {
                let charts = mine();
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                    .children(keyed(charts, |charts| match charts {
                        Load::Ready(seeds) => mapper(seeds.clone(), true),
                        Load::Loading => flexbox()
                            .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                            .children(spinner().style(style! { color: #ffffff; }))
                            .into_node(),
                        Load::Failed(error) => flexbox()
                            .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                            .children(notice("refresh", error.clone()))
                            .into_node(),
                    }))
                    .into_node()
            }
        }))
        .into_node()
}

mue::core::local! {
    /// The side on show: 0 Mapper, 1 Reviewer.
    static ROLE: Signal<usize> = Scope::null().run(|| signal(0));
}

fn role() -> Signal<usize> {
    ROLE.with(|role| *role)
}

pub fn view() -> Node {
    register_icons();
    let role = role();
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            slides(role, 2, false, |i| if i == 0 { mapper_side() } else { review::view() }),
            block(
                Page::Studio,
                0,
                flexbox()
                    .style(style! { position: absolute; flex-direction: row; align-items: center; })
                    .style(style! { right: {Size::Px(34.)}; top: {Size::Px(27.)}; })
                    .height(Size::Px(45.))
                    .children(switcher(role, vec![d("studio-mapper"), d("studio-reviewer")], 19.)),
            ),
        ))
        .into_node()
}
