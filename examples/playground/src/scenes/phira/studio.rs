//! Studio, the creator center, with a side for each role, switched at the
//! top right (osu!'s beatmap pages and phira-web's dashboards in one place):
//!
//! - **Mapper** (phira-web's My Charts): your charts with their review
//!   state, plays, and rating, and upload slots. The chosen one's card
//!   carries what you can do (Edit, Stabilize, Hide); under it, why a
//!   version was sent back, its history on a timeline (versions and review
//!   votes with the reviewers' comments), and its versions. A chart
//!   uploaded here starts as a Draft, kept on this device until it is
//!   submitted for review; it does not join the library. Edit opens the
//!   chart's page ([`edit`]); uploading runs the whole flow (slots, rules,
//!   file, fields) without sending anything ([`upload`]). Swiping a row
//!   left shows Delete; every delete asks first.
//! - **Reviewer** (审核, phira-web's review queue and review card) for new
//!   charts and edits, and **Board** (评议) for stable requests: see
//!   [`review`]. The demo shows sample queues to everyone.
//!
//! In a narrow window each side shows its list, and a chart's page slides
//! in over it when picked ([`split`]).
//!
//! Signed in, the Mapper side shows your charts (`/me/charts`,
//! `/chart/{id}/versions`, and `/chart/{id}/stabilize-status`); signed out,
//! sample charts show the same screen. Slots, the stable vote's deadline,
//! and co-authors are samples either way.
mod edit;
mod review;
mod upload;

pub use edit::view as edit_view;
pub(super) use edit::{save_note, save_pill, unsaved_guard};

use super::data::{self, ApiChart, Chart, MyChart, Page as ApiPage, Stability, Version, local_charts};
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{Picker, action_when, card, cover, cover_glass, coverage, fade_scroll, follower, icon, level_pill, main_action, notice, panel, segmented, skeleton, split, stat, state_action};
use super::{Page, block, bold, cubic_out, ink, label, now, paper, progress, shade};
use super::super::super::icons::ico;
use mue_components::{system::Palette, *};
use super::timeline::{TimelineBuilder, TimelineItem, timeline, timeline_item};
use mue_core::prelude::*;
use mue_i18n::FluentArgs;
use mue_macroquad::{
    input::hit_test::PointerEvents,
    node::NodeHandle,
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt, Transform, TransformOp, px, values::Display},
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

/// A pill's tint: light on the dark page and on art or dark chrome (in
/// either theme), deep on the light page.
fn tint(palette: Palette, on_art: bool) -> Color {
    let light_page = !on_art && !super::dark_chrome() && super::theme::mode() == super::theme::Mode::Light;
    palette.shade(if light_page { 700 } else { 300 })
}

/// A small tinted label: a state, a kind, a tag.
pub(super) fn pill(text: impl Into<Prop<Rc<str>>>, palette: Palette) -> Node {
    pill_on(text, palette, false)
}

/// A [`pill`], tinted for art when `on_art`.
pub(super) fn pill_on(text: impl Into<Prop<Rc<str>>>, palette: Palette, on_art: bool) -> Node {
    let color = tint(palette, on_art);
    flexbox()
        .style(style! { align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: 0px 7px; height: 19px; })
        .background(Brush::Solid(Color { a: 0.18, ..color }))
        .children(bold(text, 16.).color(Brush::Solid(color)).line_height(19.))
        .into_node()
}

/// A [`pill`] led by an icon: a chart's state or division, tinted for art
/// when `on_art`.
fn tag_on(name: &'static str, text: impl Into<Prop<Rc<str>>>, palette: Palette, on_art: bool) -> Node {
    let color = tint(palette, on_art);
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: 4px; padding: 0px 7px 0px 6px; height: 19px; })
        .background(Brush::Solid(Color { a: 0.18, ..color }))
        .children((icon(name, 12., Brush::Solid(color)), bold(text, 16.).color(Brush::Solid(color)).line_height(19.)))
        .into_node()
}

/// A row of an icon and a short line.
pub(super) fn icon_line(name: &str, text: impl Into<Prop<Rc<str>>>, tint: Brush) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 6px; })
        .children((icon(name, 15., tint.clone()), label(text, 19.).color(tint).text_wrap(true).style(style! { flex: 1; min-width: 0px; })))
        .into_node()
}

/// Text tabs over what they switch: the chosen label in full ink, the others
/// muted, and a short bar under the chosen one that slides (and stretches)
/// to the next as the choice changes. The first label starts at the left
/// edge, aligned with the content below.
pub(super) fn tabs(selected: Signal<usize>, labels: Vec<Prop<Rc<str>>>) -> Node {
    let row = NodeHandle::new();
    let handles: Rc<[NodeHandle]> = labels.iter().map(|_| NodeHandle::new()).collect();
    let (x, w, update, place) = follower(row, handles.clone(), selected.map(|k| Some(k)));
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
                .style(style! { align-items: center; flex-shrink: 0; border-radius: 4px; })
                .style(style! { padding: 6px 0px; })
                .on_activate(move || selected.set(k))
                .children(bold(name, 19.).opacity(covered.map(|c| 0.45 + 0.55 * c)))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .node_handle(row)
        .style(style! { position: relative; flex-direction: row; align-items: center; flex-shrink: 0; gap: 18px; })
        .on_update(update)
        .children((
            cells,
            flexbox()
                .style(style! { position: absolute; bottom: 0px; border-radius: 999px; pointer-events: none; height: 3px; })
                .background(ink(1.))
                .inset_left(computed(move |_| px(x.get())))
                .width(computed(move |_| px(w.get()))),
        ))
        .into_node()
}

/// The panes of a [`switcher`]: the old one slides out sideways and fades
/// while the new one comes in from the other side (0.4 s). With `flow`, the
/// chosen pane takes its height in the layout (for panes inside a list);
/// otherwise every pane fills the parent. A pane is built the first time
/// it shows, then kept.
pub(super) fn slides(selected: Signal<usize>, count: usize, flow: bool, content: impl Fn(usize) -> Node + 'static) -> Node {
    let content = Rc::new(content);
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
                    transform: {motion.map(|(dx, _, _)| Transform(vec![TransformOp::Translate(px(dx), px(0.))]))};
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
            let seen = computed(move |before: Option<&bool>| before.copied().unwrap_or(false) || motion.get().1 > 0.);
            let content = content.clone();
            pane.children(keyed(seen, move |&on| if on { content(index) } else { flexbox().into_node() })).into_node()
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

/// A round placeholder avatar with a name's first letter.
pub(super) fn initial(name: &str, radius: f32) -> Node {
    let letter: Rc<str> = name.chars().next().map_or("?".into(), |c| c.to_uppercase().to_string().into());
    let hue = name.bytes().fold(0_u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    flexbox()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .width(radius * 2.)
        .height(radius * 2.)
        .background(Brush::Solid(super::hsl(hue as f32, 0.35, 0.42, 1.)))
        .children(bold(letter, radius * 1.76).color(super::paper(0.95)).line_height(radius * 2.))
        .into_node()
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
    /// The chart's info as edited here.
    info: Signal<Rc<Chart>>,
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
            info: signal(data::edited(seed.chart.clone())),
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
        !matches!(self.review.get_clone().as_ref(), "published" | "draft")
    }

    /// Whether the chart is a draft kept on this device. Tracked.
    fn is_draft(&self) -> bool {
        self.review.get_clone().as_ref() == "draft"
    }

    fn is_draft_untracked(&self) -> bool {
        self.review.get_clone_untracked().as_ref() == "draft"
    }
}

/// A review state's icon, name, and color.
fn review_state(state: &str) -> (&'static str, Prop<Rc<str>>, Palette) {
    match state {
        "awaiting_first_review" => ("clock", d("state-in-review"), Palette::Yellow),
        "awaiting_collaborators" => ("user-plus", d("state-coauthors"), Palette::Purple),
        "has_pending_edit" => ("pencil", d("state-edit-review"), Palette::Blue),
        "rejected_edit" => ("close", d("state-edit-rejected"), Palette::Red),
        "draft" => ("file", d("state-draft"), Palette::Gray),
        _ => ("check", d("state-published"), Palette::Green),
    }
}

/// A stable chart's division: Ranked or Loved.
fn division(ranked: bool) -> (&'static str, Prop<Rc<str>>, Palette) {
    if ranked { ("medal", t("common", "chart-ranked"), Palette::Cyan) } else { ("heart", d("loved"), Palette::Pink) }
}

/// A chart's tags: its review state while one is open, and its division
/// once stable (a stable chart with nothing open shows only the division).
/// In a row (`stacked`) they stand one over the other at its end, with
/// the co-authors' state put shortly. Otherwise they sit on the chart's
/// art, and are tinted for it.
fn tags(entry: &Entry, stacked: bool) -> Node {
    let (stable, ranked) = (entry.seed.stable, entry.seed.ranked);
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .children(keyed(entry.review, move |state| {
            let mut tags = Vec::new();
            if state.as_ref() != "published" || !stable {
                let (name, text, palette) = review_state(state);
                let text = if stacked && state.as_ref() == "awaiting_collaborators" { d("coauthors") } else { text };
                tags.push(tag_on(name, text, palette, !stacked));
            }
            if stable {
                let (name, text, palette) = division(ranked);
                tags.push(tag_on(name, text, palette, !stacked));
            }
            let list = flexbox().style(style! { align-items: flex-end; gap: 4px; });
            if stacked { list.style(style! { flex-direction: column; }) } else { list.style(style! { flex-direction: row; }) }.children(tags).into_node()
        }))
        .into_node()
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

/// A local chart sent to the drafts: kept on this device, never reviewed.
fn draft_seed(chart: Rc<Chart>) -> Seed {
    Seed {
        chart,
        review: "draft".into(),
        deny_reason: None,
        plays: 0,
        hidden: false,
        stable: false,
        ranked: false,
        stable_request: false,
        coauthors: Rc::from([]),
        versions: Some(Rc::from([])),
        days_left: None,
        stable_votes: (0, 0),
        sample: true,
    }
}

/// The local charts sent to the drafts, newest first. Tracked.
fn drafted_seeds() -> Vec<Seed> {
    let local = local_charts();
    data::drafted().get_clone().iter().rev().filter_map(|id| local.iter().find(|c| c.id == *id).cloned()).map(draft_seed).collect()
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

fn row(entry: Entry, pick: Picker, actions: Actions) -> Node {
    let id = entry.id();
    let info = entry.info;
    swipe_delete(
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; width: 100%; })
            .children(keyed(info, move |_| {
                let entry = entry.clone();
                super::on_art_chrome(move || row_body(entry, pick))
            })),
        move || actions.ask_delete(id),
    )
}

/// `content` that slides left under a swipe to show Delete behind it,
/// which `ask` then confirms. A short swipe springs back.
fn swipe_delete(content: impl IntoNode + 'static, ask: impl Fn() + 'static) -> Node {
    const REVEAL: f32 = 92.;
    let offset = super::Anim::new(0.);
    let from = Rc::new(Cell::new(0_f32));
    let x = computed(move |_| offset.get());
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; width: 100%; overflow: hidden; border-radius: 7px; })
        .children((
            card()
                .style(style! { position: absolute; right: 0px; top: 0px; bottom: 0px; flex-direction: column; align-items: center; justify-content: center; gap: 2px; border-radius: 7px; })
                .width(REVEAL)
                .background(solid(red(), 0.9))
                .opacity(x.map(|x| (-x / (REVEAL * 0.6)).clamp(0., 1.)))
                .on_activate(move || {
                    offset.go(0., 0.25);
                    ask();
                })
                .children((icon("trash", 17., paper(1.)), label(d("delete"), 16.).color(paper(1.)))),
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .transform_list(x.map(|x| Transform(vec![TransformOp::Translate(px(x), px(0.))])))
                .on_pan_x(move |event: &mue_macroquad::input::gesture::PanEvent| {
                    use mue_macroquad::input::gesture::GesturePhase;
                    match event.phase {
                        GesturePhase::Start => {
                            from.set(offset.target());
                            offset.go((from.get() + event.translation.x).clamp(-REVEAL * 1.25, 0.), 0.);
                        }
                        GesturePhase::Update => offset.go((from.get() + event.translation.x).clamp(-REVEAL * 1.25, 0.), 0.),
                        GesturePhase::End | GesturePhase::Cancel => {
                            let open = untracked(|| offset.get()) < -REVEAL * 0.5;
                            offset.go(if open { -REVEAL } else { 0. }, 0.25);
                        }
                    }
                })
                .children(content),
        ))
        .into_node()
}

fn row_body(entry: Entry, pick: Picker) -> Node {
    let id = entry.id();
    let chart = entry.info.get_clone_untracked();
    let rating: Rc<str> = chart.rating.map_or("–".into(), |r| format!("{r:.1}").into());
    pick.row(id, (
        // Frosted, as the library's rows are.
        cover_glass(&chart),
        flexbox()
            .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 73px; height: 41px; })
            .children(cover(&chart, false)),
        flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 3px; overflow: hidden; }).children((
            bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children((
                level_pill(&chart, 14., false),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 2px; }).children((
                    icon("play", 11., ink(0.5)),
                    label(data::compact(entry.seed.plays), 16.).color(ink(0.55)),
                )),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 2px; }).children((
                    icon("star", 11., ink(0.5)),
                    label(rating, 16.).color(ink(0.55)),
                )),
            )),
        )),
        tags(&entry, true),
    ))
    .style(style! { flex-direction: row; align-items: center; overflow: hidden; })
    .style(style! { gap: 9px; padding: 7px 7px; })
    .into_node()
}

/// The history of a chart: versions and review votes, newest first.
fn history(entry: &Entry, votes: Signal<Load<Stability>>) -> Node {
    let line = |t: TimelineBuilder| t.palette(Palette::Gray).line_color(ink(0.14)).inline().style(style! { color: #ffffff; });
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
                if seed.review.as_ref() == "draft" {
                    let mut items = vec![timeline_item(d("tl-drafted")).description(seed.chart.updated.clone()).indicator(ico("file"))];
                    if review.as_ref() != "draft" {
                        items.push(uploaded(1, data::today().into()));
                        items.push(timeline_item(d("tl-waiting")).description(votes(0)).indicator(ico("clock")).palette(Palette::Yellow));
                    }
                    items.reverse();
                    return line(timeline()).items(items).into_node();
                }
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
                    .style(style! { flex-direction: column; gap: 11px; })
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

/// The versions of a chart, newest first, a line each; the current one
/// lighter.
fn versions(entry: &Entry) -> Node {
    let reason = entry.seed.deny_reason.clone();
    flexbox()
        .style(style! { flex-direction: column; width: 100%; })
        .children(keyed(entry.versions, move |versions| match versions {
            Load::Loading => flexbox()
                .style(style! { flex-direction: column; gap: 4px; })
                .children((skeleton(None, 37.), skeleton(None, 37.)))
                .into_node(),
            Load::Failed(error) => notice("refresh", error.clone()),
            Load::Ready(list) if list.is_empty() => notice("file", d("state-draft")),
            Load::Ready(list) => {
                let rows = list
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(n, v)| {
                        let (state, palette) = version_state(&v.status);
                        let line = flexbox()
                            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 8px; height: 37px; })
                            .children((
                                icon(if v.current { "check" } else { "layers" }, 15., ink(if v.current { 0.9 } else { 0.55 })),
                                bold(tf1("tl-version", "n", n as i64 + 1), 19.).style(style! { flex-shrink: 0; }),
                                label(v.created.clone(), 16.).color(ink(0.5)).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                                pill(state, palette),
                            ));
                        // Why a version was sent back, under it.
                        let why: Node = if v.status.as_ref() == "rejected" {
                            let text = match &reason {
                                Some(reason) => label(reason.clone(), 17.).color(solid(red(), 1.)),
                                None => label(d("deny-in-inbox"), 17.).color(ink(0.6)),
                            };
                            flexbox()
                                .style(style! { flex-direction: row; align-items: flex-start; gap: 6px; padding: 0px 0px 9px 23px; })
                                .children((icon("alert", 13., solid(red(), 1.)), text.text_wrap(true).style(style! { flex: 1; min-width: 0px; })))
                                .into_node()
                        } else {
                            flexbox().into_node()
                        };
                        flexbox()
                            .style(style! { flex-direction: column; flex-shrink: 0; border-radius: 7px; padding: 0px 8px; })
                            .background(ink(if v.current { 0.08 } else { 0.035 }))
                            .children((line, why))
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                flexbox().style(style! { flex-direction: column; width: 100%; gap: 4px; }).children(rows).into_node()
            }
        }))
        .into_node()
}

/// A callout with an icon in a tint: why a version was sent back, who has
/// not confirmed.
fn callout(name: &'static str, color: Color, title: Prop<Rc<str>>, body: Node) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: flex-start; flex-shrink: 0; border-radius: 7px; })
        .style(style! { gap: 8px; padding: 10px 9px; })
        .background(solid(color, 0.12))
        .children((
            icon(name, 17., solid(color, 1.)),
            flexbox()
                .style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 3px; })
                .children((bold(title, 19.).color(solid(color, 1.)), body)),
        ))
        .into_node()
}

/// The gap between the parts of a detail pane.
pub(super) const SECTION_GAP: f32 = 18.;

/// A figure on a cover: a muted name over the value in score digits.
pub(super) fn figure(name: impl Into<Prop<Rc<str>>>, value: impl Into<Prop<Rc<str>>>) -> Node {
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; gap: 2px; })
        .children((label(name, 16.).color(paper(0.7)), super::bold(value, 22.).color(paper(1.))))
        .into_node()
}

/// A chart's card at the top of a detail pane: the cover, darkened toward
/// the bottom, with `top` (its tags) at the top and the name over `bottom`
/// at the bottom; it opens the chart's song screen, growing from it.
pub(super) fn chart_card(chart: &Rc<Chart>, top: Node, bottom: Node) -> Node {
    let handle = mue_macroquad::node::NodeHandle::new();
    let open_chart = chart.clone();
    card()
        .node_handle(handle)
        .style(style! { position: relative; overflow: hidden; flex-direction: column; justify-content: space-between; flex-shrink: 0; border-radius: 7px; })
        .style(style! { gap: 22px; padding: 13px; min-height: 160px; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::song::open(open_chart.clone(), rect);
            }
        })
        .children((
            cover(chart, true),
            // Darkened as a library card is, so the song screen's art meets
            // it as dark as it is.
            flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).background(super::widgets::card_shade()),
            flexbox().style(style! { position: relative; flex-direction: row; align-items: center; flex-wrap: wrap; gap: 6px; pointer-events: box-none; }).children(top),
            flexbox().style(style! { position: relative; flex-direction: column; gap: 9px; pointer-events: box-none; }).children((
                bold(chart.name.clone(), 29.).color(paper(1.)).style(style! { text-overflow: ellipsis; }),
                bottom,
            )),
        ))
        .into_node()
}

fn detail(entry: Entry, actions: Actions) -> Node {
    entry.fetch_versions();
    let seed = entry.seed.clone();
    let id = entry.id();
    let votes: Signal<Load<Stability>> = if seed.sample {
        signal(Load::Ready(Stability::default()))
    } else {
        net::fetch(&format!("/chart/{}/stabilize-status", id))
    };
    let review = entry.review;
    // A stable vote, for a Community chart that is not stable and not
    // voting yet.
    let e = entry.clone();
    let can_request = computed(move |_| !e.is_draft() && stage(&e) == (2, false));
    // What you can do, on the card: Edit leads.
    let buttons = {
        let (edit_entry, request_entry, hide_entry) = (entry.clone(), entry.clone(), entry.clone());
        let hidden = entry.hidden;
        move || {
            let (edit_entry, request_entry, hide_entry) = (edit_entry.clone(), request_entry.clone(), hide_entry.clone());
            super::on_art_chrome(move || {
                flexbox()
                    .style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 6px; })
                    .children((
                        main_action("pencil", t("chart_info", "edit-chart"), true, move || actions.edit(edit_entry.clone())),
                        action_when("arrow-up", t("song", "stabilize"), can_request, move || {
                            request_entry.stable_request.set(true);
                            super::note(format!("{} · {}", super::i18n::now("song", "stabilize-requested"), super::i18n::now("demo", "not-sent")));
                        }),
                        mue_macroquad::node::when(computed(move |_| data::drafted().get_clone().contains(&id)), move || {
                            super::widgets::action("download", d("send-to-local"), move || {
                                data::drafted().update(|list| list.retain(|d| *d != id));
                                super::note_done(super::i18n::now("demo", "sent-to-local").to_string());
                            })
                        }),
                        state_action(
                            hidden.map(|hidden| if hidden { "eye" } else { "eye-off" }),
                            pick(vec![d("hide-from-library"), d("show-in-library")], move || usize::from(hidden.get())),
                            move || {
                                hide_entry.hidden.update(|h| *h = !*h);
                                let not_sent = super::i18n::now("demo", "not-sent");
                                super::note(if hide_entry.hidden.get_untracked() { format!("{} · {not_sent}", super::i18n::now("demo", "hidden-short")) } else { not_sent.to_string() });
                            },
                        ),
                    ))
                    .into_node()
            })
        }
    };
    // The card, with the chart's numbers and the actions on it; built
    // again when the chart is edited.
    let card_entry = entry.clone();
    let header = keyed(entry.info, move |chart| {
        let entry = card_entry.clone();
        let seed = entry.seed.clone();
        chart_card(
            chart,
            flexbox()
                .style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; width: 100%; gap: 6px; })
                .children((
                    tags(&entry, false),
                    level_pill(chart, 16., true),
                    presence(entry.hidden, || pill_on(d("hidden-short"), Palette::Gray, true)).animation(PresenceAnimation::fade()),
                    flexbox().style(style! { flex: 1; }),
                    // When it last changed.
                    flexbox().style(style! { flex-direction: row; align-items: center; gap: 4px; }).children((
                        icon("clock", 13., paper(0.7)),
                        label(chart.updated.clone(), 16.).color(paper(0.8)),
                    )),
                ))
                .into_node(),
            flexbox()
                .style(style! { flex-direction: row; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; pointer-events: box-none; })
                .style(style! { column-gap: 22px; row-gap: 11px; })
                .children((
                    flexbox().style(style! { flex-direction: row; column-gap: 22px; pointer-events: none; }).children((
                        figure(d("plays"), data::compact(seed.plays)),
                        figure(t("song", "info-rating"), Rc::<str>::from(chart.rating.map_or("–".to_string(), |r| format!("{r:.2}")))),
                        figure(d("votes"), Rc::<str>::from(chart.votes.to_string())),
                    )),
                    buttons(),
                ))
                .into_node(),
        )
    });
    // Why it was sent back, and who has not confirmed.
    let rejected = review.map(|r| r.as_ref() == "rejected_edit");
    let reason = seed.deny_reason.clone();
    let rejection = presence(rejected, move || {
        callout(
            "alert",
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
                    .style(style! { flex-direction: row; align-items: center; gap: 6px; })
                    .children((
                        initial(name, 8.),
                        label(name.clone(), 19.).style(style! { flex: 1; }),
                        icon(if *confirmed { "check" } else { "clock" }, 13., if *confirmed { solid(green(), 1.) } else { ink(0.55) }),
                    ))
                    .into_node()
            })
            .collect::<Vec<_>>();
        callout("user-plus", Color::from_rgba(0xC4, 0x9A, 0xFF, 255), d("coauthors"), flexbox().style(style! { flex-direction: column; gap: 4px; }).children(rows).into_node())
    })
    .collapse(true)
    .animation(PresenceAnimation::fade());
    // History or versions, taking the height left.
    let tab = signal(0_usize);
    let pages = {
        let entry = entry.clone();
        slides(tab, 2, true, move |i| if i == 0 { history(&entry, votes) } else { versions(&entry) })
    };
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; width: 100%; })
        .style(style! { gap: {SECTION_GAP}; })
        .children((
            flexbox().style(style! { flex-direction: column; flex-shrink: 0; width: 100%; }).children(header),
            rejection,
            coauthor_box,
            flexbox().style(style! { flex-direction: column; flex: 1; min-height: 0px; width: 100%; gap: 9px; }).children((
                tabs(tab, vec![d("history"), d("versions")]),
                fade_scroll()
                    .style(style! { flex: 1; min-height: 0px; width: 100%; })
                    .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: 0px 0px 13px 0px; }).children(pages)),
            )),
        ))
        .into_node()
}

/// What the Mapper side does to its list: open the upload flow for a new
/// chart or a new version.
#[derive(Clone, Copy)]
struct Actions {
    upload: Signal<Option<upload::Target>>,
    entries: Signal<Rc<[Entry]>>,
    chosen: Signal<Option<i32>>,
    /// The chart a delete is being asked about.
    deleting: Signal<Option<i32>>,
}

impl Actions {
    fn update(self, entry: Entry) {
        self.upload.set(Some(upload::Target::Version(entry)));
    }

    /// Open the chart's page.
    fn edit(self, entry: Entry) {
        edit::open(entry, self);
    }

    /// Ask whether to delete chart `id`.
    fn ask_delete(self, id: i32) {
        self.deleting.set(Some(id));
    }

    /// Delete chart `id`: it leaves the list (and its page, if open).
    fn delete(self, id: i32) {
        self.entries.update(|list| *list = list.iter().filter(|e| e.id() != id).cloned().collect());
        if self.chosen.get_untracked() == Some(id) {
            self.chosen.set(self.entries.get_clone_untracked().first().map(|e| e.id()));
        }
        let s = super::shell();
        if s.stack.get_clone_untracked().last() == Some(&Page::ChartEdit) {
            s.pop();
        }
        super::note(format!("{} · {}", super::i18n::now("demo", "chart-deleted"), super::i18n::now("demo", "not-sent")));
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
    let initial = untracked(drafted_seeds);
    let entries = signal(initial.into_iter().chain(seeds.iter().cloned()).map(Entry::new).collect::<Rc<[Entry]>>());
    // Local charts come and go from the drafts while Studio is built.
    watch(computed(|_| data::drafted().get_clone()), move |_| {
        let drafted = untracked(drafted_seeds);
        let ids: Vec<i32> = drafted.iter().map(|s| s.chart.id).collect();
        entries.update(|list| {
            let kept = list.iter().filter(|e| !(e.seed.sample && e.is_draft_untracked()) || ids.contains(&e.id()));
            let known: Vec<i32> = list.iter().map(Entry::id).collect();
            let added = drafted.into_iter().filter(|s| !known.contains(&s.chart.id)).map(Entry::new);
            *list = added.chain(kept.cloned()).collect();
        });
    });
    let pick = Picker::new(seeds.first().map(|s| s.chart.id));
    let chosen = pick.chosen;
    let upload_target = signal(None::<upload::Target>);
    let deleting = signal(None::<i32>);
    let actions = Actions { upload: upload_target, entries, chosen, deleting };
    let filter = signal(0_usize);
    let shown = computed(move |_| {
        let f = filter.get();
        entries
            .get_clone()
            .iter()
            .filter(|e| match f {
                1 => e.is_draft(),
                2 => e.in_review(),
                3 => !e.in_review() && !e.is_draft(),
                _ => true,
            })
            .cloned()
            .collect::<Rc<[Entry]>>()
    });
    let list = transition_group(shown, |e: &Entry| e.id(), move |e| row(e.clone(), pick, actions))
        .animation(PresenceAnimation::fade().slide(0., 8.))
        .animate_height(true)
        .style(style! { flex-direction: column; width: 100%; gap: 3px; });
    let detail_view = pick.page(move |id| match id.and_then(|id| entries.get_clone_untracked().iter().find(|e| e.id() == id).cloned()) {
        Some(entry) => detail(entry, actions),
        None => notice("upload", t("common", "list-empty")),
    });
    // Totals over your charts.
    let totals = computed(move |_| {
        let all = entries.get_clone();
        let plays: u64 = all.iter().map(|e| e.seed.plays).sum();
        let rated: Vec<f32> = all.iter().filter_map(|e| e.seed.chart.rating).collect();
        let rating = if rated.is_empty() { None } else { Some(rated.iter().sum::<f32>() / rated.len() as f32) };
        (plays, rating, slots(&all))
    });
    // The numbers, in line with the actions, at the end of their row.
    let overview = flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 13px; margin-left: auto; })
        .children((
            stat(d("plays"), totals.map(|t| data::compact(t.0)), 19.),
            stat(t("song", "info-rating"), totals.map(|t| Rc::<str>::from(t.1.map_or("–".to_string(), |r| format!("{r:.2}")))), 19.),
            stat(d("studio-slots"), totals.map(|t| Rc::<str>::from(format!("{}/{}", t.2.0, t.2.1))), 19.),
        ))
        .into_node();
    let open_upload = move || upload_target.set(Some(upload::Target::New));
    // The panel's actions lead it; signed out, the charts are samples
    // and Login sits beside Upload.
    let mut buttons = vec![main_action("upload", d("upload-chart"), true, open_upload)];
    if !signed_in {
        buttons.push(super::widgets::icon_button("user-check", 36., super::login::open));
    }
    buttons.push(overview);
    let header = flexbox().style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; flex-shrink: 0; column-gap: 7px; row-gap: 9px; }).children(buttons).into_node();
    // A new chart joins the list on top; a new version waits for review.
    let uploaded = move |done: upload::Done| match done {
        upload::Done::New(seed) => {
            let id = seed.chart.id;
            filter.set(0);
            let entry = Entry::new(seed);
            entries.update(|list| *list = std::iter::once(entry).chain(list.iter().cloned()).collect());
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
    let slot_state = computed(move |_| totals.get().2);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            split(
                Page::Studio,
                1,
                392.,
                || role().get() == 0,
                pick,
                panel().style(style! { padding: 9px 11px; gap: 9px; }).children((
                    // Aligned with the rows' content below.
                    flexbox()
                        .style(style! { flex-direction: column; flex-shrink: 0; })
                        .style(style! { gap: 11px; padding: 7px 0px; })
                        .children((header, tabs(filter, vec![d("filter-all"), d("state-draft"), d("state-in-review"), d("state-published")]))),
                    fade_scroll()
                        .style(style! { flex: 1; min-height: 0px; width: 100%; })
                        .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(list)),
                )),
                panel().style(style! { padding: 13px 13px; }).children(detail_view),
            ),
            upload::dialog(upload_target, slot_state, uploaded),
            super::widgets::confirm_delete(
                deleting.map(|d| d.is_some()),
                d("chart-delete-title"),
                d("chart-delete-note"),
                move || deleting.set(None),
                move || {
                    if let Some(id) = deleting.get_untracked() {
                        actions.delete(id);
                    }
                },
            ),
        ))
        .into_node()
}

/// The Mapper side: sample charts signed out, yours signed in. An expired
/// session shows the samples with Login, as signed out; another failure,
/// what went wrong and Try again.
fn mapper_side() -> Node {
    let me = data::store().me;
    let retry = signal(0_u32);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(computed(move |_| me.get_clone().map(|m| (m.id, retry.get()))), move |id| match id {
            None => mapper(samples().into(), false),
            Some(_) => {
                let charts = mine();
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                    .children(keyed(charts, move |charts| match charts {
                        Load::Ready(seeds) => mapper(seeds.clone(), true),
                        Load::Loading => flexbox()
                            .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                            .children(spinner().style(style! { color: #ffffff; }))
                            .into_node(),
                        Load::Failed(error) if error.starts_with("HTTP 401") => mapper(samples().into(), false),
                        Load::Failed(error) => flexbox()
                            .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: 11px; })
                            .children((
                                notice("alert", error.clone()),
                                super::text_button(d("try-again"), 22., true)
                                    .style(style! { padding: 7px 17px; })
                                    .on_activate(move || retry.update(|r| *r += 1)),
                            ))
                            .into_node(),
                    }))
                    .into_node()
            }
        }))
        .into_node()
}

mue::core::local! {
    /// The side on show: 0 Mapper, 1 Reviewer, 2 Board.
    static ROLE: Signal<usize> = Scope::null().run(|| signal(0));
}

fn role() -> Signal<usize> {
    ROLE.with(|role| *role)
}

pub fn view() -> Node {
    let role = role();
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            slides(role, 3, false, |i| if i == 0 { mapper_side() } else { review::view(i == 2) }),
            block(
                Page::Studio,
                0,
                flexbox()
                    .style(style! { position: absolute; flex-direction: row; align-items: center; })
                    .style(style! { right: 34px; top: 27px; height: 45px; })
                    // On the panels' dark glass, as the rest of the page.
                    .children(
                        flexbox()
                            .style(style! { flex-direction: row; border-radius: 999px; })
                            .background(shade(0.4))
                            .children(segmented(vec![(d("studio-mapper"), 0), (d("studio-reviewer"), 1), (d("board"), 2)], role, 19.)),
                    ),
            ),
        ))
        .into_node()
}
