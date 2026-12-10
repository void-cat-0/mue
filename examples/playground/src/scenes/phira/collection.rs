//! A chart collection, laid out like a playlist: a
//! banner with the cover, name, owner, description, and the actions (Like,
//! Play, Shuffle, Copy link); a panel of what the collection holds (how
//! many you have played, its average difficulty, and how its difficulties
//! spread); and its charts as the library's cards or as rows, searched,
//! filtered, and sorted in place. In your own collection the cards behave
//! as in the library's own order: holding one picks it (taps then pick
//! more) for the batch actions, and in the collection's order the picked
//! cards follow the finger while the others make room.
//!
//! Collections come from the Phira API (`/collection/{id}`), read once and
//! kept for the scene; the browse page's cards load them too, so opening
//! one is instant. Likes stay on this device, as do your own collections
//! and their changes (see `collection_edit.rs`).
use super::data::{self, ApiChart, Chart, difficulty_color};
use super::i18n::{d, t};
use super::library::{Browse, Cards, Opener, ROW_H, Show, chart_tile, filter_button, filter_sections, order_pill, order_pills, quick_filters, search_field};
use super::net::{self, Load};
use super::widgets::{avatar, caption, card, cover, fade_scroll, icon, icon_button, notice, panel, skeleton};
use super::{Page, animate_for, block, bold, cubic_out, ink, label, now, paper, progress, shell};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::gesture::{DragEvent, GesturePhase},
    math::Rect,
    node::{NodeHandle, when},
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Styleable, StyleableExt, Transform, TransformOp, percent, px, values::Display},
};
use serde::Deserialize;
use taffy::{AlignItems, FlexDirection};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

// Data.

/// A collection as `/collection` lists it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Summary {
    pub id: i32,
    pub owner: i32,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default = "public")]
    pub public: bool,
    #[serde(default)]
    pub likes: i64,
    /// The chart whose cover stands for the collection, picked here.
    #[serde(skip)]
    pub cover_chart: Option<i32>,
}

fn public() -> bool {
    true
}

#[derive(Deserialize)]
struct Entry {
    #[serde(flatten)]
    chart: ApiChart,
    #[serde(default)]
    hidden: bool,
}

#[derive(Deserialize)]
struct Detail {
    #[serde(flatten)]
    summary: Summary,
    #[serde(default)]
    charts: Vec<Entry>,
}

/// One chart of a collection, at its place in the owner's order.
#[derive(Clone, PartialEq)]
pub struct Item {
    pub chart: Rc<Chart>,
    pub hidden: bool,
    pub place: usize,
}

/// A collection with its charts.
#[derive(Clone, PartialEq)]
pub struct Collection {
    pub info: Rc<Summary>,
    pub charts: Rc<[Item]>,
}

mue::core::local! {
    static DETAILS: RefCell<HashMap<i32, Signal<Load<Rc<Collection>>>>> = RefCell::default();
    static SUMMARIES: RefCell<HashMap<i32, Rc<Summary>>> = RefCell::default();
    /// Likes changed here (never sent): collection id to liked.
    static LIKED: Signal<Rc<HashMap<i32, bool>>> = Scope::null().run(|| signal(Rc::new(HashMap::new())));
    /// The collection on the detail page.
    static TARGET: Signal<Option<i32>> = Scope::null().run(|| signal(None));
    /// Bumped by Try again.
    static RETRY: Signal<u32> = Scope::null().run(|| signal(0));
}

fn target() -> Signal<Option<i32>> {
    TARGET.with(|t| *t)
}

pub fn liked_map() -> Signal<Rc<HashMap<i32, bool>>> {
    LIKED.with(|l| *l)
}

#[path = "collection_edit.rs"]
mod edit;
pub use edit::{create_sheet, edit_view, is_deleted, mine};

/// Forget what a previous visit opened, liked, and made.
pub fn reset() {
    edit::reset();
    DETAILS.with_borrow_mut(HashMap::clear);
    SUMMARIES.with_borrow_mut(HashMap::clear);
    target().set(None);
    liked_map().set(Rc::new(HashMap::new()));
}

/// Keep a listed collection, so its page can show it before it loads.
pub fn remember(summary: Rc<Summary>) {
    SUMMARIES.with_borrow_mut(|known| known.insert(summary.id, summary));
}

pub fn summary(id: i32) -> Option<Rc<Summary>> {
    SUMMARIES.with_borrow(|known| known.get(&id).cloned())
}

/// Collection `id` with its charts, loaded once and kept for the scene.
pub fn detail(id: i32) -> Signal<Load<Rc<Collection>>> {
    if let Some(found) = DETAILS.with_borrow(|details| details.get(&id).copied()) {
        return found;
    }
    let owner = net::cache_scope();
    let slot = owner.run(|| signal(Load::Loading));
    DETAILS.with_borrow_mut(|details| details.insert(id, slot));
    // The slot outlives the page that asked first, and so must its request.
    net::for_scope(owner, || {
        net::get(&format!("/collection/{id}"), move |result: Result<Detail, String>| {
            slot.set(match result {
                Ok(detail) => {
                    let info = Rc::new(detail.summary);
                    remember(info.clone());
                    let charts: Rc<[Item]> = detail
                        .charts
                        .iter()
                        .enumerate()
                        .map(|(place, entry)| Item { chart: Rc::new(Chart::from_api(&entry.chart)), hidden: entry.hidden, place })
                        .collect();
                    data::remember(charts.iter().map(|item| item.chart.clone()));
                    Load::Ready(Rc::new(Collection { info, charts }))
                }
                Err(error) => Load::Failed(error.into()),
            });
        })
    });
    slot
}

/// Load collection `id` again after a failure: its page is built again.
fn retry(id: i32) {
    DETAILS.with_borrow_mut(|details| details.remove(&id));
    RETRY.with(|r| r.update(|n| *n += 1));
}

/// Whether the player likes collection `id`. Tracked.
pub fn liked(id: i32) -> bool {
    liked_map().get_clone().get(&id).copied().unwrap_or(false)
}

/// The like count with the player's like.
pub fn likes(info: &Summary) -> i64 {
    info.likes + i64::from(liked(info.id))
}

pub fn toggle_like(id: i32) {
    let next = !untracked(|| liked(id));
    liked_map().update(|map| {
        Rc::make_mut(map).insert(id, next);
    });
}

/// Show collection `id`'s page.
pub fn open(id: i32) {
    super::song::suspend();
    target().set(Some(id));
    let s = shell();
    if s.stack.get_clone_untracked().last() != Some(&Page::Collection) {
        s.push(Page::Collection);
    }
}

// Shared parts.

/// The owner's name: "You" for a collection made here signed out.
pub fn owner_name(owner: i32, size: f32) -> mue_macroquad::node::TextBuilder {
    if owner <= 0 { label(d("you"), size) } else { super::widgets::player_name(owner, size) }
}

/// The owner's avatar.
pub fn owner_avatar(owner: i32, radius: f32) -> Node {
    if owner <= 0 {
        return avatar(None, radius);
    }
    let user = data::user(owner);
    flexbox()
        .style(style! { flex-shrink: 0; })
        .children(keyed(user.map(|u| u.ready().and_then(|u| u.avatar.clone())), move |picture| avatar(picture.as_deref().map(Rc::from), radius)))
        .into_node()
}

/// A collection's art filling its parent: its cover, or the covers of its
/// first four charts, over the card's plain face while neither is known
/// (a made-up hue would flash by as a list scrolls in).
pub fn art(info: &Summary, collection: Signal<Load<Rc<Collection>>>) -> Node {
    let base = flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; overflow: hidden; });
    if let Some(picked) = info.cover_chart {
        let chart = collection.map(move |c| c.ready().and_then(|c| c.charts.iter().find(|item| item.chart.id == picked).map(|item| item.chart.clone())));
        return base
            .children(keyed(chart, |chart| match chart {
                Some(chart) => cover(chart, false),
                None => flexbox().into_node(),
            }))
            .into_node();
    }
    if let Some(url) = info.cover.clone() {
        let texture = net::thumbnail(&url);
        return base
            .children(keyed(texture, |texture| match texture {
                Some(texture) => image(texture.clone())
                    .object_cover()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .into_node(),
                None => flexbox().into_node(),
            }))
            .into_node();
    }
    let firsts = collection.map(|c| c.ready().map(|c| c.charts.iter().take(4).map(|item| item.chart.clone()).collect::<Vec<_>>()));
    base.children(keyed(firsts, |charts| match charts {
        Some(charts) if charts.len() >= 4 => flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; })
            .children(
                charts
                    .iter()
                    .map(|chart| {
                        flexbox()
                            .style(style! { position: relative; width: 50%; height: 50%; overflow: hidden; })
                            .children(cover(chart, false))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            )
            .into_node(),
        Some(charts) if !charts.is_empty() => cover(&charts[0], false),
        _ => flexbox().into_node(),
    }))
    .into_node()
}

/// A collection card's colors in the theme in use: the face under its
/// art, and the far and near cards of the stack behind it. Solid, so the
/// stack never shows through itself; dark slate on the dark theme, pale
/// steel on the light one.
pub fn stack_colors() -> [Color; 3] {
    match untracked(super::theme::mode) {
        super::theme::Mode::Dark => [Color::from_rgba(30, 36, 48, 255), Color::from_rgba(52, 58, 72, 255), Color::from_rgba(84, 92, 110, 255)],
        super::theme::Mode::Light => [Color::from_rgba(226, 232, 242, 255), Color::from_rgba(200, 210, 228, 255), Color::from_rgba(176, 188, 212, 255)],
    }
}

/// Cards stacked behind a cover, showing `peek` px above it (the nearer
/// one half that): solid, a step darker each, so a collection reads as
/// several charts at a glance. As many as the charts beyond the first
/// (`charts`, once known), two at most; each fades in or out as the count
/// changes. Fills its parent, under the cover placed `peek` below its top.
pub fn sheets(peek: f32, charts: ReadSignal<Option<usize>>) -> Node {
    let sheet = |inset: f32, top: f32, color: Color, needs: usize| {
        flexbox()
            .style(style! { position: absolute; pointer-events: none; border-radius: 7px; transition: 200ms ease-out; })
            .style(style! { left: {inset}; right: {inset}; top: {top}; height: 34px; })
            .background(Brush::Solid(color))
            .opacity(charts.map(move |n| if n.is_some_and(|n| n >= needs) { 1. } else { 0. }))
            .into_node()
    };
    let [_, far, near] = stack_colors();
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .children((
            sheet(peek * 1.5, 0., far, 3),
            sheet(peek * 0.75, peek * 0.5, near, 2),
        ))
        .into_node()
}

/// Like: a heart and the count; the heart pops when liked.
pub fn like_button(info: Rc<Summary>, height: f32) -> Node {
    let id = info.id;
    let on = computed(move |_| liked(id));
    let count = computed({
        let info = info.clone();
        move |_| Rc::<str>::from(data::compact(likes(&info).max(0) as u64).to_string())
    });
    let popped = signal(-10_f32);
    let scale = computed(move |_| {
        let p = progress(popped.get(), 0.35);
        1. + 0.35 * (p * std::f32::consts::PI).sin()
    });
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .style(style! { gap: {px(height * 0.14)}; padding: {(px(height * 0.32), px(0.))}; })
        .height(height)
        .background(on.map(|on| if on { Brush::Solid(Color::from_rgba(0xE8, 0x4A, 0x6F, 255)) } else { Brush::Solid(Color::new(1., 1., 1., 0.14)) }))
        .on_activate(move || {
            toggle_like(id);
            if untracked(|| liked(id)) {
                popped.set(now());
                animate_for(0.4);
            }
        })
        .children((
            flexbox()
                .style(style! { flex-shrink: 0; })
                .transform(scale.map(|s| Transform(vec![TransformOp::Scale(s, s)])))
                .children(keyed(on, move |&on| icon(if on { "heart" } else { "heart-line" }, height * 0.42, paper(1.)))),
            label(count, height * 0.504).color(paper(1.)),
        ))
        .into_node()
}

// The page.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    Collection,
    Difficulty,
    Rating,
    Name,
}

impl Order {
    fn text(self) -> Prop<Rc<str>> {
        match self {
            Self::Collection => d("order-collection"),
            Self::Difficulty => t("chart_order", "difficulty"),
            Self::Rating => t("chart_order", "rating"),
            Self::Name => t("chart_order", "name"),
        }
    }

    /// Whether the order runs high to low unless reversed.
    fn falls(self) -> bool {
        matches!(self, Self::Difficulty | Self::Rating)
    }
}

const ORDERS: [Order; 4] = [Order::Collection, Order::Difficulty, Order::Rating, Order::Name];
/// Cards built at a time; more as the list nears its end.
const BATCH: usize = 24;
/// The side panel's width, and the narrowest a chart card gets.
const SIDE_W: f32 = 280.;
const CELL_W: f32 = 241.;

/// The chart panel's state: the library's browser (search, filters,
/// display) and the collection's own order.
#[derive(Clone, Copy)]
struct View {
    browse: Browse,
    order: Signal<Order>,
    reversed: Signal<bool>,
    /// When the list last changed, for the cards' rise.
    shown: Signal<f32>,
    /// How many of the list are built.
    limit: Signal<usize>,
    /// The list's inner width, and the cards in a row: as many as fit,
    /// widening to fill it. In px, as a percent would not resolve inside
    /// the cards' transition wrappers.
    grid: ReadSignal<(f32, usize)>,
    /// Whether the collection is yours: its charts can then be picked
    /// (long press a card) and, in the collection's order, dragged into a
    /// new place.
    owned: ReadSignal<bool>,
    /// The charts picked for a batch action.
    picked: Signal<Vec<i32>>,
    /// The charts being dragged to a new place.
    drag: Signal<Option<Drag>>,
}

/// A drag in your collection's order, as the library's: the charts lifted
/// (the picked ones), the card held (drawn under the finger) and the view
/// it was lifted from (0 grid, 1 rows), where on it the finger holds it,
/// its size, and the pointer, in screen px.
#[derive(Clone, PartialEq)]
struct Drag {
    ids: Rc<[i32]>,
    held: Rc<Chart>,
    layer: usize,
    grab: (f32, f32),
    size: (f32, f32),
    at: (f32, f32),
    /// When it was dropped: the card then settles into its new place.
    dropped: Option<f32>,
}

/// How long a dropped card takes to settle into its place: as long as the
/// others take to move.
const SETTLE: f32 = 0.32;

mue::core::local! {
    /// Each chart card by view (0 grid, 1 rows) and chart: where a drag
    /// drops, and where the held card settles.
    static TILES: RefCell<Vec<(usize, i32, NodeHandle)>> = const { RefCell::new(Vec::new()) };
}

/// Where chart `id`'s card in view `layer` is now, in window px.
fn tile_rect(layer: usize, id: i32) -> Option<Rect> {
    TILES.with_borrow(|tiles| tiles.iter().find(|(l, other, _)| *l == layer && *other == id).and_then(|(_, _, tile)| tile.rect()))
}

impl View {
    fn new(owned: ReadSignal<bool>) -> Self {
        Self {
            browse: Browse::new(),
            order: signal(Order::Collection),
            reversed: signal(false),
            shown: signal(now()),
            limit: signal(BATCH),
            owned,
            picked: signal(Vec::new()),
            drag: signal(None),
            grid: {
                let viewport = mue_macroquad::app::viewport::use_viewport();
                let fit = Fit::now();
                let open = side_progress();
                computed(move |_| {
                    let v = viewport.get();
                    let fit = fit.get();
                    // The panel's margins and the list's padding. The
                    // columns are the toggle's outcome at once; the width
                    // follows the panel as it slides, so the cards grow or
                    // shrink with it.
                    let target = v.width - fit.charts_left() - 34. - 8.;
                    let inner = v.width - (34. + (SIDE_W + 17.) * open.get()) - 34. - 8.;
                    // Two abreast at least, as the library's grid, so a
                    // phone's cards are not one huge column; beside the
                    // summary panel, smaller, so more of them show.
                    let cell = if fit.side { CELL_W * 0.8 } else { CELL_W };
                    (inner, (target / cell).floor().max(2.) as usize)
                })
            },
        }
    }

    fn descending(self) -> bool {
        self.order.get().falls() != self.reversed.get()
    }

    /// Back to how a first visit opens: nothing picked or filtered, in the
    /// collection's order, as cards, the summary panel open.
    fn reset(self) {
        self.picked.set(Vec::new());
        self.drag.set(None);
        self.browse.clear();
        self.browse.query.set(String::new());
        self.browse.panel_open.set(false);
        self.browse.show.layout().set(0);
        self.order.set(Order::Collection);
        self.reversed.set(false);
        side_open().set(true);
    }

    fn passes(self, item: &Item) -> bool {
        self.browse.finds(&item.chart) && self.browse.passes(&item.chart)
    }

    /// Choose `order`; choosing it again reverses it.
    fn choose(self, order: Order) {
        if self.order.get_untracked() == order {
            self.reversed.toggle();
        } else {
            self.order.set(order);
            self.reversed.set(false);
        }
    }

    fn mode(self) -> Signal<usize> {
        self.browse.show.layout()
    }

    /// Whether charts are being picked for a batch action. Tracked.
    fn picking(self) -> bool {
        !self.picked.get_clone().is_empty()
    }

    fn toggle_pick(self, id: i32) {
        self.picked.update(|picked| match picked.iter().position(|p| *p == id) {
            Some(at) => {
                picked.remove(at);
            }
            None => picked.push(id),
        });
    }

    /// Whether held cards can be dragged into a new place: your
    /// collection, in its own order. Tracked.
    fn arrangeable(self) -> bool {
        self.owned.get() && self.order.get() == Order::Collection && !self.reversed.get()
    }
}

/// Place the dragged charts of collection `id` at `at` (screen px), as the
/// library does: before the card under it, or after it past its middle;
/// on no card, beside the nearest. Runs as the drag moves, so the others
/// make room live.
fn place_at(id: i32, list: &[Item], layer: usize, ids: &[i32], at: (f32, f32)) {
    let cells: Vec<(i32, Rect)> =
        list.iter().filter(|item| !ids.contains(&item.chart.id)).filter_map(|item| tile_rect(layer, item.chart.id).map(|rect| (item.chart.id, rect))).collect();
    let distance = |r: &Rect| {
        let (cx, cy) = (r.x + r.w / 2., r.y + r.h / 2.);
        (cx - at.0).powi(2) + ((cy - at.1) * 2.).powi(2)
    };
    let Some((target, rect)) = cells.iter().min_by(|a, b| distance(&a.1).total_cmp(&distance(&b.1))) else { return };
    // Past the card's middle: across in the grid, down in rows.
    let after = if layer == 1 { at.1 > rect.y + rect.h / 2. } else { at.0 > rect.x + rect.w / 2. };
    edit::place(id, ids, *target, after);
}

/// The charts that pass the filters, in the chosen order. Tracked.
fn listed(view: View, charts: &[Item]) -> Rc<[Item]> {
    {
        let mut list: Vec<Item> = charts.iter().filter(|item| view.passes(item)).cloned().collect();
        match view.order.get() {
            Order::Collection => list.sort_by_key(|item| item.place),
            Order::Difficulty => list.sort_by(|a, b| a.chart.difficulty.total_cmp(&b.chart.difficulty)),
            Order::Rating => list.sort_by(|a, b| a.chart.rating.unwrap_or(0.).total_cmp(&b.chart.rating.unwrap_or(0.))),
            Order::Name => list.sort_by(|a, b| a.chart.name.to_lowercase().cmp(&b.chart.name.to_lowercase())),
        }
        if view.descending() {
            list.reverse();
        }
        list.into()
    }
}

/// The banner: the art, the cover stack, the name, the owner, the
/// description, and the actions.
fn banner(info: Rc<Summary>, collection: Signal<Load<Rc<Collection>>>, list: ReadSignal<Option<Rc<[Item]>>>) -> Node {
    super::on_art(move || banner_body(info, collection, list))
}

fn banner_body(info: Rc<Summary>, collection: Signal<Load<Rc<Collection>>>, list: ReadSignal<Option<Rc<[Item]>>>) -> Node {
    let id = info.id;
    let owner = info.owner;
    let owner_row = card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: 6px; padding: 3px 10px 3px 3px; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.12)))
        .on_activate(move || {
            if owner > 0 {
                super::profile::open(owner);
            }
        })
        .children((owner_avatar(owner, 10.), owner_name(owner, 19.).color(paper(0.9))));
    let count = collection.map(|c| c.ready().map(|c| c.charts.len()));
    let fact = |name: &'static str, text: Prop<Rc<str>>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 4px; })
            .children((icon(name, 13., paper(0.6)), label(text, 19.).color(paper(0.75))))
    };
    let mut meta: Vec<Node> = vec![owner_row.into_node(), fact("clock", updated(&info)).into_node()];
    if !info.public {
        meta.push(fact("lock", d("private")).into_node());
    }
    let fit = Fit::now();
    let slim = fit.map(|f| f.slim);
    let stack = fit.map(|f| f.stack);
    let small = fit.map(|f| f.slim || f.stack);
    let mut lines: Vec<Node> = vec![
        bold(info.name.as_str(), 43.)
            .font_size(small.map(|s| if s { 31. } else { 43. } / 1.275))
            .line_height(small.map(|s| px(if s { 31. } else { 43. })))
            .style(style! { text-overflow: ellipsis; })
            .into_node(),
    ];
    // The description's first line; tapping it opens the whole of it.
    if let Some(text) = info.description.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        lines.push(super::widgets::text_line(info.name.as_str().into(), "library-big", text.into()));
    }
    // Who keeps it, and when it last changed.
    lines.push(
        flexbox()
            .style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; })
            .style(style! { column-gap: 13px; row-gap: 4px; })
            .children(meta)
            .into_node(),
    );
    // Play and Shuffle grow the song screen out of their own button, which
    // then gives way to it: hidden once the screen has faded in over it,
    // and easing back once the screen has shrunk away, so the screen's
    // square corners never show over the round button.
    let play_handle = NodeHandle::new();
    let shuffle_handle = NodeHandle::new();
    // Which button opened the screen (Shuffle or not), and when.
    let launch: Signal<Option<(bool, f32)>> = signal(None);
    watch(*shell().song, move |song| {
        if song.get().is_none() {
            launch.set(None);
        }
    });
    let given_way = move |shuffle: bool| {
        computed(move |_| match launch.get() {
            Some((which, opened)) if which == shuffle && progress(opened, SONG_TRANSIT) >= 0.3 => 0.,
            _ => 1.,
        })
    };
    // The song screen then swipes through the collection, in its order or
    // shuffled.
    let play = move |shuffle: bool, handle: NodeHandle| {
        let Some(list) = list.get_clone_untracked() else { return };
        let mut charts: Vec<Rc<data::Chart>> = list.iter().filter(|item| !item.hidden).map(|item| item.chart.clone()).collect();
        if charts.is_empty() {
            return;
        }
        if shuffle {
            let seed = (now() * 1000.) as u32;
            for k in (1..charts.len()).rev() {
                let j = (data::noise(seed.wrapping_add(k as u32)) * (k + 1) as f32) as usize % (k + 1);
                charts.swap(k, j);
            }
        }
        if let Some(rect) = handle.rect() {
            let charts: Rc<[Rc<data::Chart>]> = charts.into();
            super::song::open_in(charts[0].clone(), rect, super::song::Playlist { charts, locate: Rc::new(|_| None) });
            if !untracked(super::song::closed) {
                launch.set(Some((shuffle, now())));
            }
        }
    };
    let can_play = list.map(|l| l.is_some_and(|l| l.iter().any(|item| !item.hidden)));
    // Play starts at the first chart, Shuffle in a random order; both are
    // named, side by side, the main action filled.
    let action = |handle: NodeHandle, name: &'static str, text: Prop<Rc<str>>, filled: bool| {
        let fg = if filled { super::chosen_text() } else { paper(1.) };
        let shown = given_way(!filled);
        card()
            .node_handle(handle)
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; transition: 240ms ease-out; })
            .style(style! { gap: 7px; padding: 0px 17px; height: 42px; })
            .background(if filled { paper(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.14)) })
            .opacity(computed(move |_| shown.get() * if can_play.get() { 1. } else { 0.4 }))
            .ripple_color(Brush::Solid(if filled { Color::new(0.2, 0.2, 0.2, 1.) } else { Color::new(1., 1., 1., 0.3) }))
            .children((icon(name, 17., fg.clone()), bold(text, 22.).color(fg)))
    };
    let shuffle = action(shuffle_handle, "shuffle", d("shuffle"), false).on_activate(move || play(true, shuffle_handle));
    let start = action(play_handle, "play", t("home", "play"), true).on_activate(move || play(false, play_handle));
    let mut buttons: Vec<Node> = vec![
        like_button(info.clone(), 36.),
        icon_button("link", 36., move || {
            macroquad::miniquad::window::clipboard_set(&format!("https://phira.moe/collection/{id}"));
            super::note(super::i18n::now("demo", "link-copied"));
        }),
    ];
    buttons.extend(edit::banner_actions(info.clone()));
    // Shuffle and Play over the smaller buttons; on a slim banner, all in
    // one row, Play last; on a narrow one, that row under the rest, Shuffle
    // and Play at its end.
    let actions = flexbox()
        .style(style! { align-items: {small.map(|s| Some(if s { AlignItems::Center } else { AlignItems::FlexEnd }))}; flex-shrink: 0; })
        .style(style! { justify-content: space-between; })
        .style(style! { flex-direction: {small.map(|s| if s { FlexDirection::RowReverse } else { FlexDirection::Column })}; gap: 9px; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children((shuffle, start)),
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children(buttons),
        ));
    flexbox()
        .style(style! { position: absolute; overflow: hidden; border-radius: 7px; })
        .style(style! { left: 34px; right: 34px; top: 84px; height: {fit.map(|f| px(f.banner_h()))}; })
        .background(Brush::Solid(Color::from_rgba(30, 36, 48, 255)))
        .children((
            art(&info, collection),
            flexbox().style(style! { position: absolute; inset: 0px; }).background(linear_gradient(
                (0., 0.5),
                (1., 0.5),
                [
                    ColorStop::new(0., Color::new(0.04, 0.05, 0.07, 0.94)),
                    ColorStop::new(0.55, Color::new(0.04, 0.05, 0.07, 0.8)),
                    ColorStop::new(1., Color::new(0.04, 0.05, 0.07, 0.5)),
                ],
            )),
            flexbox()
                .style(style! { position: absolute; inset: 0px; justify-content: center; })
                .style(style! { flex-direction: {stack.map(|s| if s { FlexDirection::Column } else { FlexDirection::Row })}; })
                .style(style! { align-items: {stack.map(|s| Some(if s { AlignItems::Stretch } else { AlignItems::Center }))}; })
                .style(style! { gap: {slim.map(|s| px(if s { 14. } else { 20. }))}; padding: {(slim.map(|s| px(if s { 12. } else { 20. })), px(0.))}; })
                .children((
                    flexbox()
                        .style(style! { flex: 1; min-width: 0px; flex-direction: row; align-items: center; })
                        .style(style! { flex-grow: {stack.map(|s| if s { 0. } else { 1. })}; })
                        .style(style! { gap: {slim.map(|s| px(if s { 14. } else { 20. }))}; })
                        .children((
                    // The cover, as a stack; a slim banner shows the cover
                    // alone.
                    flexbox()
                        .style(style! { position: relative; flex-shrink: 0; })
                        .width(fit.map(|f| px(f.cover())))
                        .height(fit.map(|f| px(f.cover() + if f.slim { 0. } else { COVER_PEEK })))
                        .children((
                            flexbox().style(style! { position: absolute; inset: 0px; }).opacity(slim.map(|s| if s { 0. } else { 1. })).children(sheets(COVER_PEEK, count)),
                            flexbox()
                                .style(style! { position: absolute; inset: 0px; overflow: hidden; box-shadow: 0px 2px 10px rgba(0, 0, 0, 0.5); })
                                .style(style! { top: {slim.map(|s| px(if s { 0. } else { COVER_PEEK }))}; })
                                .radius(7.)
                                .children(art(&info, collection)),
                        )),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: {slim.map(|s| px(if s { 4. } else { 6. }))}; }).children(lines),
                    )),
                    actions,
                )),
        ))
        .into_node()
}

/// "Updated 3 days ago".
fn updated(info: &Summary) -> Prop<Rc<str>> {
    let when = data::ago(&info.updated).to_string();
    super::i18n::tf("demo", "coll-updated", move || {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("when", when.clone());
        args
    })
}

/// How long the song screen takes to grow or shrink (`song.rs` keeps it
/// private).
const SONG_TRANSIT: f32 = 0.4;

/// The banner's height, and how far the cover's stack shows above it.
const BANNER_H: f32 = 168.;
const COVER_PEEK: f32 = 13.;

/// How the page fits its window. On a short one (a phone held sideways)
/// the banner is slim, its actions in one row, so the charts keep most of
/// the height; on a narrow one the summary panel gives its room to them,
/// and narrower still (a phone held upright) the banner stacks its actions
/// under the rest.
/// These are values: a resize lays the page out again, it is not rebuilt.
#[derive(Clone, Copy, PartialEq)]
struct Fit {
    slim: bool,
    side: bool,
    stack: bool,
}

impl Fit {
    fn now() -> ReadSignal<Fit> {
        let viewport = mue_macroquad::app::viewport::use_viewport();
        let open = side_open();
        computed(move |_| Fit { slim: true, side: viewport.get().width >= 1000. && open.get(), stack: false })
    }

    fn banner_h(self) -> f32 {
        if self.slim {
            104.
        } else if self.stack {
            236.
        } else {
            BANNER_H
        }
    }

    /// The cover's side.
    fn cover(self) -> f32 {
        if self.slim {
            78.
        } else if self.stack {
            88.
        } else {
            112.
        }
    }

    /// Where the panels under the banner start.
    fn panels_top(self) -> f32 {
        84. + self.banner_h() + if self.slim { 11. } else { 17. }
    }

    /// Where the charts panel starts: beside the summary, or in its place.
    fn charts_left(self) -> f32 {
        if self.side { 34. + SIDE_W + 17. } else { 34. }
    }
}

mue::core::local! {
    /// Whether the summary panel shows beside the charts (when the window
    /// has room for it); the toggle at the charts' top left flips it.
    static SIDE_OPEN: Signal<bool> = Scope::null().run(|| signal(true));
}

fn side_open() -> Signal<bool> {
    SIDE_OPEN.with(|s| *s)
}

/// Whether the window has room for the summary panel beside the charts.
fn has_side() -> ReadSignal<bool> {
    mue_macroquad::app::viewport::use_viewport().map(|v| v.width >= 1000.)
}

/// How far the summary panel is open, easing as it is toggled.
fn side_progress() -> ReadSignal<f32> {
    let fit = Fit::now();
    let open = super::Anim::new(if fit.get_untracked().side { 1. } else { 0. });
    watch(fit, move |fit| open.go(if fit.get().side { 1. } else { 0. }, 0.3));
    computed(move |_| open.get())
}

/// The difficulty histogram: one bar per whole difficulty, on its color.
fn histogram(charts: &[Item]) -> Node {
    let levels: Vec<i32> = charts.iter().map(|item| item.chart.difficulty.floor() as i32).collect();
    let (Some(&lo), Some(&hi)) = (levels.iter().min(), levels.iter().max()) else { return flexbox().into_node() };
    let (lo, hi) = (lo.max(0), hi.max(lo.max(0)));
    let counts: Vec<usize> = (lo..=hi).map(|l| levels.iter().filter(|&&x| x == l).count()).collect();
    let most = counts.iter().copied().max().unwrap_or(1).max(1);
    // Every whole difficulty gets a bar; labels thin out on a wide range.
    let every = (counts.len() as i32 + 9) / 10;
    flexbox()
        .style(style! { flex-direction: row; align-items: flex-end; width: 100%; gap: 2px; flex: 1; min-height: 73px; max-height: 260px; })
        .children(
            (lo..=hi)
                .zip(counts)
                .map(|(level, n)| {
                    flexbox()
                        .style(style! { flex: 1; min-width: 0px; flex-direction: column; align-items: center; justify-content: flex-end; height: 100%; gap: 2px; })
                        .children((
                            flexbox()
                                .style(style! { width: 100%; })
                                .height(percent(4. + 70. * n as f32 / most as f32))
                                .radius(4.)
                                .background(if n == 0 { ink(0.06) } else { Brush::Solid(difficulty_color(level as f32 + 0.5)) }),
                            label(Rc::<str>::from(if (level - lo) % every.max(1) == 0 { level.to_string() } else { String::new() }), 16.).color(ink(0.5)),
                        ))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node()
}

/// What the collection holds, in figures: how many of its charts you have
/// played and how hard they are on average, then how its difficulties
/// spread.
fn summary_panel(collection: Signal<Load<Rc<Collection>>>, id: i32) -> Node {
    let fit = Fit::now();
    let body = keyed(collection, move |state| match state {
        Load::Loading => flexbox()
            .style(style! { flex-direction: column; padding: 17px; gap: 19px; })
            .children((
                flexbox().style(style! { flex-direction: row; gap: 13px; }).children((
                    flexbox().style(style! { flex: 1; flex-direction: column; gap: 4px; }).children((skeleton(Some(56.), 13.), skeleton(Some(84.), 30.))),
                    flexbox().style(style! { flex: 1; flex-direction: column; gap: 4px; }).children((skeleton(Some(56.), 13.), skeleton(Some(56.), 30.))),
                )),
                flexbox().style(style! { flex-direction: column; gap: 8px; }).children((skeleton(Some(67.), 13.), skeleton(None, 73.))),
            ))
            .into_node(),
        Load::Failed(error) => flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: 11px; })
            .children((
                notice("refresh", error.clone()),
                super::text_button(d("try-again"), 22., true)
                    .style(style! { padding: 7px 17px; })
                    .on_activate(move || retry(id)),
            ))
            .into_node(),
        Load::Ready(collection) => summary_body(collection.clone()),
    });
    let open = side_progress();
    panel()
        .style(style! { position: absolute; overflow: hidden; })
        .style(style! { left: 34px; width: {SIDE_W}; top: {fit.map(|f| px(f.panels_top()))}; bottom: 17px; })
        .style(style! { display: {computed(move |_| if open.get() > 0. && has_side().get() { Display::Flex } else { Display::None })}; })
        .opacity(open)
        .transform_list(open.map(|e| Transform(vec![TransformOp::Translate(px(-24. * (1. - e)), px(0.))])))
        .children(body)
        .into_node()
}

/// A figure: a caption over its value.
fn figure(name: Prop<Rc<str>>, value: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 2px; })
        .children((caption(name), flexbox().style(style! { flex-direction: row; align-items: flex-end; }).children(value)))
        .into_node()
}

fn summary_body(collection: Rc<Collection>) -> Node {
    let charts = collection.charts.clone();
    let total = charts.len();
    // Played follows plays made meanwhile.
    let played = {
        let charts = charts.clone();
        computed(move |_| Rc::<str>::from(charts.iter().filter(|item| data::best(item.chart.id).is_some()).count().to_string()))
    };
    // How the charts stand: all perfect, full combo, cleared. Follows
    // plays made meanwhile.
    let clears = {
        let charts = charts.clone();
        computed(move |_| {
            let mut counts = [0_usize; 3];
            for item in charts.iter() {
                if let Some(best) = data::best(item.chart.id) {
                    counts[match data::Clear::of(&best) {
                        data::Clear::AllPerfect => 0,
                        data::Clear::FullCombo => 1,
                        data::Clear::Played => 2,
                    }] += 1;
                }
            }
            counts
        })
    };
    let average = charts.iter().map(|item| item.chart.difficulty).sum::<f32>() / total.max(1) as f32;
    let average: Rc<str> = if total == 0 { "-".into() } else { format!("{average:.1}").into() };
    // The spread takes the height left, so a tall panel is not half empty.
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; padding: 17px 17px 19px 17px; gap: 19px; })
        .children((
            flexbox().style(style! { flex-direction: column; flex-shrink: 0; gap: 9px; }).children((
                flexbox().style(style! { flex-direction: row; gap: 13px; }).children((
                    figure(d("coll-played"), (
                        bold(played, 30.),
                        bold(Rc::<str>::from(format!("/{total}")), 19.).color(ink(0.5)).style(style! { margin-bottom: 3px; }),
                    )),
                    figure(d("avg-difficulty"), bold(average, 30.)),
                )),
                completion(clears, total),
            )),
            flexbox()
                .style(style! { flex: 1; min-height: 110px; flex-direction: column; gap: 8px; })
                .children((caption(d("difficulty-spread")), flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; justify-content: flex-end; }).children(histogram(&charts)))),
        ))
        .into_node()
}

/// How far you are through the collection: one bar in parts, all perfect,
/// full combo, then cleared, growing in as it opens and as plays come in;
/// under it each part's count by its color, then what is not played yet.
fn completion(clears: ReadSignal<[usize; 3]>, total: usize) -> Node {
    let colors = [
        Brush::Solid(data::Clear::AllPerfect.color()),
        Brush::Solid(data::Clear::FullCombo.color()),
        ink(0.5),
    ];
    // Each part's share, eased: from nothing on opening.
    let shares: [super::Anim; 3] = std::array::from_fn(|_| super::Anim::new(0.));
    let share = move |counts: [usize; 3], i: usize| counts[i] as f32 / total.max(1) as f32;
    for (i, anim) in shares.iter().enumerate() {
        anim.go(share(clears.get_untracked(), i), 0.6);
    }
    watch(clears, move |counts| {
        let counts = counts.get();
        for (i, anim) in shares.iter().enumerate() {
            anim.go(share(counts, i), 0.4);
        }
    });
    let bar = flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; overflow: hidden; width: 100%; height: 8px; border-radius: 999px; gap: 2px; })
        .background(ink(0.08))
        .children(
            (0..3)
                .map(|i| {
                    let anim = shares[i];
                    flexbox()
                        .style(style! { flex-shrink: 0; height: 100%; })
                        .width(computed(move |_| percent(100. * anim.get())))
                        .background(colors[i].clone())
                        .into_node()
                })
                .collect::<Vec<_>>(),
        );
    let key = |dot: Brush, name: Prop<Rc<str>>, count: ReadSignal<Rc<str>>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 5px; })
            .children((
                flexbox().style(style! { border-radius: 999px; flex-shrink: 0; width: 8px; height: 8px; }).background(dot),
                label(name, 17.).color(ink(0.6)),
                label(count, 19.),
            ))
            .into_node()
    };
    let count = move |i: usize| clears.map(move |c| Rc::<str>::from(c[i].to_string()));
    let unplayed = clears.map(move |c| Rc::<str>::from(total.saturating_sub(c.iter().sum()).to_string()));
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; width: 100%; gap: 9px; })
        .children((
            bar,
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; column-gap: 13px; row-gap: 4px; }).children((
                key(colors[0].clone(), Rc::<str>::from("AP").into(), count(0)),
                key(colors[1].clone(), Rc::<str>::from("FC").into(), count(1)),
                key(colors[2].clone(), d("coll-clear"), count(2)),
                key(ink(0.25), d("not-played"), unplayed),
            )),
        ))
        .into_node()
}

/// The filter panel: the collection's orders, then the library's
/// filters and display.
fn filter_panel(view: View) -> Node {
    let orders = order_pills(
        ORDERS
            .iter()
            .map(|&order| {
                let current = view.order.map(move |o| o == order);
                let down = computed(move |_| current.get().then(|| view.descending()));
                order_pill(order.text(), current, down, move || view.choose(order))
            })
            .collect(),
    );
    filter_sections(view.browse, orders, move || view.browse.clear())
}

/// The search and the filter button at the top right, as the library's.
fn tools(view: View) -> Node {
    let active = computed(move |_| view.browse.active());
    flexbox()
        .style(style! { position: absolute; flex-direction: row; })
        .style(style! { right: 17px; top: 20px; gap: 11px; })
        .children((search_field(view.browse.query, 61.), filter_button(view.browse.panel_open, active, move || filter_panel(view))))
        .into_node()
}

/// The rise of chart `id`'s card: 0.06 units and a fade, 40 ms after the
/// one before it, in the list's order when it is shown (cards are kept as
/// the list changes, so the order may have changed since one was made).
fn rise(view: View, list: ReadSignal<Option<Rc<[Item]>>>, id: i32, index: usize) -> ReadSignal<(f32, f32)> {
    computed(move |_| {
        let shown = view.shown.get();
        let index = untracked(|| list.get_clone().and_then(|l| l.iter().position(|item| item.chart.id == id))).unwrap_or(index);
        let e = cubic_out(progress(shown + index.min(12) as f32 * 0.04, 0.7));
        (34. * (1. - e), e)
    })
}

fn risen(builder: FlexboxBuilder, motion: ReadSignal<(f32, f32)>) -> FlexboxBuilder {
    builder.style(style! {
        opacity: {motion.map(|(_, alpha)| alpha)};
        transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(px(0.), px(dy))]))};
    })
}

/// A hidden chart's mark: over the name on a card, over the small cover
/// on a row.
fn hidden_mark(rows: bool) -> Node {
    flexbox()
        .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; pointer-events: none; })
        .style(style! { left: {px(if rows { 12. } else { 11. })}; bottom: {px(if rows { 7. } else { 48. })}; gap: 3px; padding: 0px 7px; height: 17px; })
        .background(super::dim(0.6))
        .children(label(d("hidden-chart"), 16.).color(paper(0.85)))
        .into_node()
}

/// While picking, as on the library's cards: every card dims a little and
/// shows a thin ring; a picked card lights up again, its white edge
/// thickens as its corners round off (with the card's own, `radius`), and
/// the ring fills with a check. All of it eases.
fn pick_mark(picking: ReadSignal<bool>, picked: ReadSignal<bool>, radius: ReadSignal<mue_macroquad::style::Size>) -> Node {
    let on = super::Anim::new(0.);
    let full = super::Anim::new(0.);
    watch(picking, move |p| on.go(if p.get() { 1. } else { 0. }, 0.22));
    watch(picked, move |p| full.go(if p.get() { 1. } else { 0. }, 0.22));
    let shown = computed(move |_| on.get());
    let fill = computed(move |_| full.get());
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .style(style! { border-radius: {radius}; })
        .outline(fill.map(|f| px(3.5 * f)), paper(0.95), px(-1.))
        .background(fill.map(move |f| Brush::Solid(Color::new(0., 0., 0., 0.35 * (1. - f)))))
        .opacity(shown)
        .children(
            flexbox()
                .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                .style(style! { left: 8px; top: 6px; width: 21px; height: 21px; })
                .background(fill.map(|f| paper(0.95 * f)))
                .outline(px(1.), paper(0.8), px(-1.))
                .children(icon("check", 11., fill.map(|f| Brush::Solid(Color::new(0.16, 0.17, 0.2, f))))),
        )
        .into_node()
}

/// A chart of collection `id` as the library's card or row (view `layer`:
/// 0 grid, 1 rows) in `cell`, risen in; hidden ones dimmed and marked. A
/// tap opens the song screen, paging through the list (`open`). In your
/// collection it behaves as a card in the library's own order: holding it
/// picks it, taps then pick or unpick, and in the collection's order the
/// picked cards follow the finger, the others making room, and settle
/// where it lifts.
#[allow(clippy::too_many_arguments)]
fn chart_cell(view: View, id: i32, layer: usize, list: ReadSignal<Option<Rc<[Item]>>>, cell: FlexboxBuilder, show: Show, item: Item, index: usize, cards: &Cards, open: Opener) -> Node {
    let hidden = item.hidden;
    let rows = layer == 1;
    let chart_id = item.chart.id;
    let tile = cards.handle(chart_id);
    TILES.with_borrow_mut(|tiles| {
        tiles.retain(|(l, other, _)| (*l, *other) != (layer, chart_id));
        tiles.push((layer, chart_id, tile));
    });
    let picking = computed(move |_| view.picking());
    let picked = computed(move |_| view.picked.get_clone().contains(&chart_id));
    // Picked, the card shrinks the slightest bit and its corners round off
    // with the white edge (see pick_mark).
    let round = super::Anim::new(0.);
    watch(picked, move |p| round.go(if p.get() { 1. } else { 0. }, 0.22));
    let radius = computed(move |_| px(if rows { 7. } else { 4. } + 6. * round.get()));
    // A lifted card leaves a faint place behind; the drag layer draws it
    // under the finger.
    let lifted = computed(move |_| view.drag.get_clone().is_some_and(|drag| drag.ids.contains(&chart_id)));
    let lift = super::Anim::new(0.);
    watch(lifted, move |on| lift.go(if on.get() { 1. } else { 0. }, 0.2));
    let rising = rise(view, list, chart_id, index);
    let motion = computed(move |_| {
        let (dy, alpha) = rising.get();
        (dy, alpha * (1. - 0.7 * lift.get()))
    });
    let held = item.chart.clone();
    let opened = item.chart.clone();
    // The card takes the taps and holds itself (a hold on a card would not
    // reach a node around it), the tile in it only draws.
    let face = card()
        .node_handle(tile)
        .style(style! { position: relative; width: 100%; height: 100%; overflow: hidden; border-radius: {radius}; })
        .opacity(if hidden { 0.55 } else { 1. })
        // While picking, a tap picks or unpicks instead of opening.
        .on_activate(move || {
            if untracked(|| view.picking()) {
                view.toggle_pick(chart_id);
            } else if let Some(rect) = tile.rect() {
                open(opened.clone(), rect);
            }
        })
        .on_drag(move |event: &DragEvent| {
            if !view.owned.get_untracked() {
                return;
            }
            let at = (event.position.x, event.position.y);
            match event.phase {
                GesturePhase::Start => {
                    if !picked.get_untracked() {
                        view.toggle_pick(chart_id);
                    }
                    if untracked(|| view.arrangeable())
                        && let Some(rect) = tile.rect()
                    {
                        let ids: Rc<[i32]> = view.picked.get_clone_untracked().into();
                        let grab = (at.0 - rect.x, at.1 - rect.y);
                        view.drag.set(Some(Drag { ids, held: held.clone(), layer, grab, size: (rect.w, rect.h), at, dropped: None }));
                    }
                }
                GesturePhase::Update => {
                    view.drag.update(|drag| {
                        if let Some(drag) = drag {
                            drag.at = at;
                        }
                    });
                    // The others make room as the finger moves.
                    if let Some(drag) = view.drag.get_clone_untracked().filter(|drag| drag.dropped.is_none())
                        && let Some(list) = list.get_clone_untracked()
                    {
                        place_at(id, &list, layer, &drag.ids, at);
                    }
                }
                GesturePhase::End => {
                    if view.drag.get_clone_untracked().is_some() {
                        if event.translation.length() > 12. {
                            view.picked.set(Vec::new());
                        }
                        // The card settles into its (new) place, then the
                        // list shows it again.
                        let dropped = now();
                        view.drag.update(|drag| {
                            if let Some(drag) = drag {
                                drag.dropped = Some(dropped);
                            }
                        });
                        animate_for(SETTLE);
                        // Unless another drag has started since.
                        mue_macroquad::app::runtime::set_timeout(SETTLE, move || {
                            if view.drag.try_get_clone_untracked().flatten().is_some_and(|drag| drag.dropped == Some(dropped)) {
                                view.drag.set(None);
                            }
                        });
                    }
                }
                GesturePhase::Cancel => view.drag.set(None),
            }
        })
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .children(chart_tile(item.chart.clone(), show, None)),
            pick_mark(picking, picked, radius),
        ));
    // Picked, the card shrinks the slightest bit.
    let shrunk = flexbox()
        .style(style! { position: relative; width: 100%; height: 100%; })
        .transform_list(computed(move |_| {
            let s = 1. - 0.02 * round.get();
            Transform(vec![TransformOp::Scale(s, s)])
        }))
        .children(face);
    risen(cell, motion).children((shrunk.into_node(), if hidden { hidden_mark(rows) } else { flexbox().into_node() })).into_node()
}

/// The card being dragged, under the finger, a little larger and lifted
/// with a shadow; with more picked, a count on it. Once dropped, it eases
/// into its new place.
fn drag_layer(view: View) -> Node {
    let layer = NodeHandle::new();
    let ghost = keyed(computed(move |_| view.drag.get_clone().map(|drag| (drag.held.clone(), drag.ids.len(), drag.size, drag.layer))), move |held| {
        let Some((chart, count, (w, h), from)) = held.clone() else { return flexbox().into_node() };
        let id = chart.id;
        let settled = computed(move |_| view.drag.get_clone().and_then(|drag| drag.dropped).map_or(0., |at| cubic_out(progress(at, SETTLE))));
        let place = computed(move |_| {
            let origin = layer.rect().map_or((0., 0.), |r| (r.x, r.y));
            let Some(drag) = view.drag.get_clone() else { return (0., 0.) };
            let held = (drag.at.0 - drag.grab.0, drag.at.1 - drag.grab.1);
            let (x, y) = match tile_rect(from, id) {
                Some(home) => {
                    let e = settled.get();
                    (held.0 + (home.x - held.0) * e, held.1 + (home.y - held.1) * e)
                }
                None => held,
            };
            (x - origin.0, y - origin.1)
        });
        let lift = super::Anim::new(0.);
        lift.go(1., 0.18);
        let s = computed(move |_| 1. + 0.04 * lift.get() * (1. - settled.get()));
        flexbox()
            .style(style! { position: absolute; box-shadow: 0px 8px 24px rgba(0, 0, 0, 0.55); })
            .opacity(settled.map(|e| 1. - 0.15 * e))
            .radius(10.)
            .width(w)
            .height(h)
            .inset_left(place.map(|(x, _)| px(x)))
            .inset_top(place.map(|(_, y)| px(y)))
            .transform_list(s.map(|s| Transform(vec![TransformOp::Scale(s, s)])))
            .children((
                chart_tile(chart, view.browse.show.with_layout(from), None),
                when(computed(move |_| count > 1), move || {
                    flexbox()
                        .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                        .style(style! { right: -8px; top: -8px; padding: 0px 8px; height: 26px; })
                        .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
                        .children(bold(Rc::<str>::from(count.to_string()), 19.))
                }),
            ))
            .into_node()
    });
    flexbox()
        .node_handle(layer)
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .children(ghost)
        .into_node()
}

/// A row's cell: the width, a library row's height.
fn row_box(view: View) -> FlexboxBuilder {
    flexbox().style(style! { padding: 7px; flex-shrink: 0; }).width(view.grid.map(|(inner, _)| px(inner))).height(ROW_H)
}

/// A grid cell: a column's width, a chart card's shape.
fn cell_box(view: View) -> FlexboxBuilder {
    flexbox()
        .style(style! { padding: 7px; flex-shrink: 0; })
        // A hair narrower, or the f32 sum of a row can overflow and wrap.
        .width(view.grid.map(|(inner, n)| px(inner / n as f32 - 0.01)))
        .height(view.grid.map(|(inner, n)| px(inner / n as f32 * 162. / CELL_W)))
}

/// The skeleton of a card cell.
fn skeleton_cell(view: View) -> Node {
    cell_box(view)
        .children(
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
                .radius(4.)
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children(
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: 3px; })
                        .style(style! { left: 10px; right: 7px; bottom: 8px; })
                        .children((skeleton(Some(67.), 11.), skeleton(Some(123.), 18.), skeleton(Some(95.), 11.))),
                ),
        )
        .into_node()
}

/// One of the two views (grid or rows) of the list: built the first time
/// it shows, then kept; it slides and cross-fades with the other.
fn mode_layer(view: View, which: usize, switched: Signal<(f32, usize, usize)>, build: impl Fn() -> Node + 'static) -> Node {
    let visited = signal(view.mode().get_untracked() == which);
    watch(*view.mode(), move |mode| {
        if mode.get() == which {
            visited.set(true);
        }
    });
    let motion = computed(move |_| {
        let (start, from, to) = switched.get();
        let p = cubic_out(progress(start, 0.4));
        let sign = if to > from { 1. } else { -1. };
        if which == to {
            (34. * (1. - p) * sign, p)
        } else if which == from && p < 1. {
            (-34. * p * sign, 1. - p)
        } else if which == view.mode().get() {
            (0., 1.)
        } else {
            (0., 0.)
        }
    });
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dx, _)| Transform(vec![TransformOp::Translate(px(dx), px(0.))]))};
            display: {motion.map(|(_, alpha)| if alpha > 0. { Display::Flex } else { Display::None })};
        })
        .children(keyed(visited, move |&on| if on { build() } else { flexbox().into_node() }))
        .into_node()
}

/// The row over the charts, as the library's: the quick filters and the
/// grid or rows switch, or, while picking charts, the batch actions; the
/// two cross-fade as picking starts and ends.
fn chart_header(view: View, id: i32, list: ReadSignal<Option<Rc<[Item]>>>) -> Node {
    let picking = computed(move |_| view.picking());
    let mode = super::Anim::new(0.);
    watch(picking, move |p| mode.go(if p.get() { 1. } else { 0. }, 0.26));
    let to_bar = computed(move |_| mode.get());
    let filters = flexbox()
        .style(style! { position: absolute; left: 0px; right: 0px; top: 0px; flex-direction: column; justify-content: center; })
        .style(style! { padding-left: 13px; padding-right: 13px; padding-top: 9px; height: 56px; })
        .opacity(to_bar.map(|m| 1. - m))
        .transform_list(to_bar.map(|m| Transform(vec![TransformOp::Translate(px(0.), px(-17. * m))])))
        .style(style! { pointer-events: {picking.map(|p| if p { mue_macroquad::input::hit_test::PointerEvents::None } else { mue_macroquad::input::hit_test::PointerEvents::BoxNone })}; })
        .children(quick_filters(view.browse, side_toggle()));
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; overflow: hidden; width: 100%; height: 56px; })
        .children((filters, batch_bar(view, id, list, picking, to_bar)))
        .into_node()
}

/// Shows or hides the summary panel, where the window has room for it.
fn side_toggle() -> Node {
    let open = side_open();
    flexbox()
        .style(style! { flex-direction: row; padding-right: 7px; })
        .style(style! { display: {has_side().map(|h| if h { Display::Flex } else { Display::None })}; })
        .children(
            card()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; width: 31px; height: 31px; })
                .background(computed(move |_| if open.get() { ink(0.14) } else { ink(0.06) }))
                .on_activate(move || open.update(|o| *o = !*o))
                .children(keyed(open.map(|o| o.then_some(())), |shown| {
                    icon(if shown.is_some() { "panel-left-close" } else { "panel-left-open" }, 16., ink(0.9))
                })),
        )
        .into_node()
}

/// While picking: how many are picked, Select all, and taking them out of
/// the collection.
fn batch_bar(view: View, id: i32, list: ReadSignal<Option<Rc<[Item]>>>, picking: ReadSignal<bool>, to_bar: ReadSignal<f32>) -> Node {
    let count = computed(move |_| view.picked.get_clone().len());
    let button = |name: &'static str, text: Prop<Rc<str>>, tint: Option<Color>, run: Box<dyn Fn()>| {
        let ink_color = tint.map_or(ink(0.92), Brush::Solid);
        card()
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
            .style(style! { gap: 4px; padding-left: 9px; padding-right: 10px; height: 31px; })
            .background(tint.map_or(Brush::Solid(Color::new(1., 1., 1., 0.07)), |c| Brush::Solid(Color { a: 0.16, ..c })))
            .on_activate(move || run())
            .children((icon(name, 13., ink_color.clone()), label(text, 19.).color(ink_color)))
            .into_node()
    };
    // The actions come in one after another from the right as picking
    // starts, and leave the same way.
    let changed = signal(-10_f32);
    watch(picking, move |_| {
        changed.set(now());
        animate_for(0.6);
    });
    let stagger = move |index: usize, node: Node| -> Node {
        let p = computed(move |_| {
            let e = cubic_out(progress(changed.get() + index as f32 * 0.03, 0.24));
            if picking.get() { e } else { 1. - e }
        });
        flexbox()
            .style(style! { flex-direction: row; flex-shrink: 0; })
            .opacity(p)
            .transform_list(p.map(|p| Transform(vec![TransformOp::Translate(px(17. * (1. - p)), px(0.))])))
            .children(node)
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; left: 0px; right: 0px; top: 0px; flex-direction: row; align-items: center; })
        .style(style! { padding-left: 9px; padding-right: 13px; padding-top: 9px; gap: 6px; height: 56px; })
        .opacity(to_bar)
        .transform_list(to_bar.map(|m| Transform(vec![TransformOp::Translate(px(0.), px(17. * (1. - m)))])))
        .style(style! { pointer-events: {picking.map(|p| if p { mue_macroquad::input::hit_test::PointerEvents::BoxNone } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
        .children((
            card()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; width: 31px; height: 31px; })
                .on_activate(move || view.picked.set(Vec::new()))
                .children(icon("close", 15., ink(0.9))),
            bold(count.map(|n| Rc::<str>::from(n.max(1).to_string())), 22.),
            label(d("picked"), 19.).color(ink(0.65)),
            flexbox().style(style! { flex: 1; }),
            stagger(0, button("check", d("pick-all"), None, Box::new(move || {
                let all: Vec<i32> = list.get_clone_untracked().map_or_else(Vec::new, |l| l.iter().map(|item| item.chart.id).collect());
                view.picked.set(all);
            }))),
            stagger(1, button("close", d("coll-remove"), Some(Color::from_rgba(0xFF, 0x7A, 0x7A, 255)), Box::new(move || {
                let picked = view.picked.get_clone_untracked();
                edit::remove(id, &picked);
                view.picked.set(Vec::new());
            }))),
        ))
        .into_node()
}

/// The charts: the quick filters (or the batch actions), and the grid or
/// rows.
fn charts_panel(id: i32, collection: Signal<Load<Rc<Collection>>>, view: View) -> Node {
    let fit = Fit::now();
    let charts = collection.map(|c| c.ready().map(|c| c.charts.clone()));
    let none_at_all = charts.map(|c| c.as_ref().is_some_and(|c| c.is_empty()));
    let list = computed(move |_| charts.get_clone().map(|charts| listed(view, &charts)));
    // A changed list rises in again, from its first cards; not while cards
    // are dragged or picked, when the list changes under the finger.
    watch(list, move |_| {
        if view.drag.get_clone_untracked().is_some() || !view.picked.get_clone_untracked().is_empty() {
            return;
        }
        view.shown.set(now());
        view.limit.set(BATCH);
        animate_for(0.7 + 0.04 * 12.);
    });
    // Picks are for your own collection's charts that are still in it.
    watch(view.owned, move |owned| {
        if !owned.get() {
            view.picked.set(Vec::new());
        }
    });
    let mode = view.mode();
    let switched = signal((-10_f32, mode.get_untracked(), mode.get_untracked()));
    {
        let previous = Rc::new(std::cell::Cell::new(mode.get_untracked()));
        watch(*mode, move |mode| {
            let to = mode.get();
            let from = previous.replace(to);
            if from != to {
                switched.set((now(), from, to));
                animate_for(0.45);
            }
        });
    }
    let shown = computed(move |_| {
        let limit = view.limit.get();
        list.get_clone().map_or_else(Vec::new, |list| list.iter().take(limit).cloned().enumerate().collect::<Vec<_>>())
    });
    let more = move || {
        let total = list.get_clone_untracked().map_or(0, |l| l.len());
        if view.limit.get_untracked() < total {
            view.limit.update(|l| *l += BATCH);
        }
    };
    // Each view (grid, rows) keeps its own layout while the other shows,
    // and knows where its cards are.
    let layer = move |layout: usize| {
        let show = view.browse.show.with_layout(layout);
        let cards = Cards::default();
        let open: Opener = {
            let cards = cards.clone();
            Rc::new(move |chart, from| {
                let charts: Rc<[Rc<Chart>]> = list.get_clone_untracked().map_or_else(|| Rc::from([]), |l| l.iter().map(|i| i.chart.clone()).collect());
                super::song::open_in(chart, from, cards.playlist(charts));
            })
        };
        move || {
            let (cards, open) = (cards.clone(), open.clone());
            // Cards a removal takes away fade out while the rest slide into
            // their new places, as they do while one is dragged.
            fade_scroll()
                .style(style! { position: absolute; inset: 0px; })
                .on_reach_end(500., more)
                .children(
                    transition_group(shown.map(|s| Rc::<[(usize, Item)]>::from(s)), |(_, item)| item.chart.id, move |(index, item)| {
                        let cell = if layout == 1 { row_box(view) } else { cell_box(view) };
                        chart_cell(view, id, layout, list, cell, show, item.clone(), *index, &cards, open.clone())
                    })
                    .animation(PresenceAnimation::fade().scale(0.92))
                    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
                    .move_transition(mue_macroquad::motion::transition::Transition::ease_out(SETTLE))
                    .animate_height(false)
                    .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: 4px; }),
                )
                .into_node()
        }
    };
    let loading = collection.map(|c| matches!(c, Load::Loading));
    let is_empty = computed(move |_| list.get_clone().is_some_and(|l| l.is_empty()));
    let open = side_progress();
    panel()
        .style(style! { position: absolute; overflow: hidden; })
        .style(style! { left: {open.map(|e| px(34. + (SIDE_W + 17.) * e))}; right: 34px; top: {fit.map(|f| px(f.panels_top()))}; bottom: 17px; })
        .children((
            chart_header(view, id, list),
            flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children((
                mode_layer(view, 0, switched, layer(0)),
                mode_layer(view, 1, switched, layer(1)),
                flexbox()
                    .style(style! {
                        position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; align-content: flex-start; overflow: hidden;
                        padding: 4px;
                        display: {loading.map(|l| if l { Display::Flex } else { Display::None })};
                    })
                    .children((0..6).map(|_| skeleton_cell(view)).collect::<Vec<_>>()),
                presence(computed(move |_| is_empty.get() && !none_at_all.get()), move || {
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: 11px; })
                        .children((
                            notice("search", t("common", "list-empty")),
                            super::text_button(d("clear-filters"), 22., true)
                                .style(style! { padding: 7px 17px; })
                                .on_activate(move || view.browse.clear()),
                        ))
                })
                .animation(PresenceAnimation::fade())
                .style(style! { position: absolute; inset: 0px; }),
                presence(none_at_all, || {
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                        .children(notice("library-big", t("common", "list-empty")))
                })
                .animation(PresenceAnimation::fade())
                .style(style! { position: absolute; inset: 0px; }),
            )),
        ))
        .into_node()
}

/// The banner while the collection is not known yet.
fn banner_skeleton() -> Node {
    flexbox()
        .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 7px; })
        .style(style! { left: 34px; right: 34px; top: 84px; height: {Fit::now().map(|f| px(f.banner_h()))}; gap: 20px; padding: 0px 20px; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
        .children((
            flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).children((
                flexbox().height(COVER_PEEK),
                skeleton(Some(112.), 112.),
            )),
            flexbox().style(style! { flex-direction: column; gap: 9px; }).children((
                skeleton(Some(202.), 34.),
                skeleton(Some(134.), 15.),
                skeleton(Some(168.), 22.),
            )),
        ))
        .into_node()
}

fn body(id: i32) -> Node {
    let collection = detail(id);
    let known = summary(id);
    let info = computed(move |_| match collection.get_clone() {
        Load::Ready(c) => Some(c.info.clone()),
        _ => known.clone(),
    });
    let owned = computed(move |_| match collection.get_clone() {
        Load::Ready(c) => edit::owns(&c.info),
        _ => summary(id).is_some_and(|s| edit::owns(&s)),
    });
    let view = View::new(owned);
    // Leaving the page drops what was picked, filtered and toggled: the
    // next visit starts as the first did.
    let s = shell();
    let on_stack = computed(move |_| s.stack.get_clone().contains(&Page::Collection));
    watch(on_stack, move |on| {
        if !on.get() {
            view.reset();
        }
    });
    let list = computed(move |_| collection.get_clone().ready().map(|c| listed(view, &c.charts)));
    // Built again when the collection is edited here.
    let header = keyed(info, move |info| match info {
        Some(info) => banner(info.clone(), collection, list),
        None => banner_skeleton(),
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Collection, 0, flexbox().style(style! { position: absolute; inset: 0px; pointer-events: box-none; }).children(header)),
            block(Page::Collection, 1, summary_panel(collection, id)),
            block(Page::Collection, 2, charts_panel(id, collection, view)),
            block(Page::Collection, 3, tools(view)),
            drag_layer(view),
        ))
        .into_node()
}

pub fn view() -> Node {
    let target = target();
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(computed(move |_| (target.get(), RETRY.with(|r| r.get()))), |(id, _)| match id {
            Some(id) => body(*id),
            None => flexbox().into_node(),
        }))
        .into_node()
}
