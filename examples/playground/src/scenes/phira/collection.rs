//! A chart collection, laid out like an osu! beatmap pack or a playlist: a
//! banner with the cover, name, owner, description, and the actions (Like,
//! Play, Shuffle, Copy link); a panel of what the collection holds (levels,
//! difficulties, your completion, and its charters); and its charts as the
//! library's cards or as rows, searched, filtered, and sorted in place.
//!
//! Collections come from the Phira API (`/collection/{id}`), read once and
//! kept for the scene; the browse page's cards load them too, so opening
//! one is instant. Likes stay on this device, as do your own collections
//! and their changes (see `collection_edit.rs`).
use super::data::{self, ApiChart, Chart, Clear, class_color, cover_stops, difficulty_color};
use super::i18n::{d, t, tf};
use super::library::{Show, chart_tile};
use super::net::{self, Load};
use super::widgets::{avatar, caption, card, chip, clear_strip, cover, fade_scroll, icon, icon_button, level_pill, notice, panel, rank_badge, skeleton};
use super::{Page, animate_for, block, bold, cubic_out, digits, ink, label, now, paper, progress, shade, shell};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::{NodeHandle, when},
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{FontSize, Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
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
    /// What to bring back once the page is popped (the event page it was
    /// opened from).
    static RETURN: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::default();
}

fn target() -> Signal<Option<i32>> {
    TARGET.with(|t| *t)
}

pub fn liked_map() -> Signal<Rc<HashMap<i32, bool>>> {
    LIKED.with(|l| *l)
}

#[path = "collection_edit.rs"]
mod edit;
pub use edit::{create_sheet, is_deleted, mine, register_icons};

/// Forget what a previous visit opened, liked, and made.
pub fn reset() {
    edit::reset();
    target().set(None);
    liked_map().set(Rc::new(HashMap::new()));
    RETURN.with_borrow_mut(|r| *r = None);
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
    let slot = Scope::null().run(|| signal(Load::Loading));
    DETAILS.with_borrow_mut(|details| details.insert(id, slot));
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

/// Show collection `id`'s page, and run `back` once it is popped.
pub fn open_then(id: i32, back: impl FnOnce() + 'static) {
    RETURN.with_borrow_mut(|r| *r = Some(Box::new(back)));
    open(id);
    // A page still moving in keeps the collection from opening.
    if shell().stack.get_clone_untracked().last() != Some(&Page::Collection)
        && let Some(back) = RETURN.with_borrow_mut(Option::take)
    {
        back();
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
/// first four charts, or a gradient of its own hue while neither is known.
pub fn art(info: &Summary, collection: Signal<Load<Rc<Collection>>>) -> Node {
    let hue = (info.id.unsigned_abs() * 47 % 360) as f32;
    let [a, b, c] = cover_stops(hue);
    let base = flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; overflow: hidden; })
        .background(linear_gradient((0.1, 0.), (0.9, 1.), [ColorStop::new(0., a), ColorStop::new(0.5, b), ColorStop::new(1., c)]));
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

/// Two cards stacked behind a cover, showing `peek` px above it (the
/// nearer one half that): solid, a step darker each, so a collection
/// reads as several charts at a glance. Fills its parent, under the cover
/// placed `peek` below its top.
pub fn sheets(peek: f32) -> Node {
    let sheet = |inset: f32, top: f32, color: Color| {
        flexbox()
            .style(style! { position: absolute; pointer-events: none; border-radius: {Size::Px(7.)}; })
            .style(style! { left: {Size::Px(inset)}; right: {Size::Px(inset)}; top: {Size::Px(top)}; })
            .height(Size::Px(34.))
            .background(Brush::Solid(color))
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .children((
            sheet(peek * 1.5, 0., Color::from_rgba(52, 58, 72, 255)),
            sheet(peek * 0.75, peek * 0.5, Color::from_rgba(84, 92, 110, 255)),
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
        .style(style! { gap: {Size::Px(height * 0.14)}; padding: {(Size::Px(height * 0.32), Size::Px(0.))}; })
        .height(Size::Px(height))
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
const CLASSES: [&str; 5] = ["EZ", "HD", "IN", "AT", "SP"];
/// Cards built at a time; more as the list nears its end.
const BATCH: usize = 24;
/// The side panel's width, and the narrowest a chart card gets.
const SIDE_W: f32 = 280.;
const CELL_W: f32 = 241.;

/// The chart panel's state.
#[derive(Clone, Copy)]
struct View {
    query: Signal<String>,
    order: Signal<Order>,
    reversed: Signal<bool>,
    classes: [Signal<bool>; 5],
    not_played: Signal<bool>,
    /// 0 grid, 1 rows.
    mode: Signal<usize>,
    /// When the list last changed, for the cards' rise.
    shown: Signal<f32>,
    /// How many of the list are built.
    limit: Signal<usize>,
    /// Cards in a row: as many as fit, widening to fill it.
    columns: ReadSignal<usize>,
    /// Whether your collection's charts are being arranged.
    arranging: Signal<bool>,
}

impl View {
    fn new() -> Self {
        Self {
            query: signal(String::new()),
            order: signal(Order::Collection),
            reversed: signal(false),
            classes: std::array::from_fn(|_| signal(false)),
            not_played: signal(false),
            mode: signal(0),
            shown: signal(now()),
            limit: signal(BATCH),
            arranging: signal(false),
            columns: {
                let viewport = mue_macroquad::app::viewport::use_viewport();
                let fit = Fit::now();
                computed(move |_| {
                    let v = viewport.get();
                    let beside = fit.get().charts_left() + 34. + 9.;
                    ((v.width - beside) / CELL_W).floor().max(1.) as usize
                })
            },
        }
    }

    fn descending(self) -> bool {
        self.order.get().falls() != self.reversed.get()
    }

    fn passes(self, item: &Item) -> bool {
        let chart = &item.chart;
        let query = self.query.get_clone().to_lowercase();
        let text = query.is_empty()
            || chart.name.to_lowercase().contains(&query)
            || chart.composer.to_lowercase().contains(&query)
            || chart.charter.to_lowercase().contains(&query);
        let picked: Vec<bool> = self.classes.iter().map(|c| c.get()).collect();
        let class_ok = !picked.iter().any(|on| *on) || CLASSES.iter().position(|c| **c == *chart.class).is_some_and(|k| picked[k]);
        text && class_ok && (!self.not_played.get() || data::best(chart.id).is_none())
    }

    fn clear(self) {
        self.query.set(String::new());
        for class in self.classes {
            class.set(false);
        }
        self.not_played.set(false);
    }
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
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(3.), Size::Px(3.), Size::Px(3.), Size::Px(10.))}; })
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
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
            .gap(Size::Px(4.))
            .children((icon(name, 13., paper(0.6)), label(text, 19.).color(paper(0.75))))
    };
    let mut meta: Vec<Node> = vec![
        owner_row.into_node(),
        fact(
            "layers",
            tf("demo", "chart-count", move || {
                let mut args = mue_i18n::FluentArgs::new();
                args.set("count", count.get().unwrap_or(0) as i64);
                args
            }),
        )
        .opacity(count.map(|c| if c.is_some() { 1. } else { 0. }))
        .style(style! { transition: 200ms ease-out; })
        .into_node(),
        fact("clock", Prop::Static(data::day(&info.updated))).into_node(),
    ];
    if !info.public {
        meta.push(fact("lock", d("private")).into_node());
    }
    let fit = Fit::now();
    let slim = fit.map(|f| f.slim);
    let mut lines: Vec<Node> = vec![
        bold(info.name.as_str(), 43.)
            .font_size(slim.map(|s| FontSize::Px(if s { 31. } else { 43. } / 1.275)))
            .line_height(slim.map(|s| Size::Px(if s { 31. } else { 43. })))
            .style(style! { text-overflow: ellipsis; })
            .into_node(),
    ];
    // The description's first line; tapping it opens the whole of it.
    if let Some(text) = info.description.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        lines.push(super::widgets::text_line(info.name.as_str().into(), "layers", text.into()));
    }
    // A slim banner leaves out the owner, count, and date.
    lines.push(
        flexbox()
            .style(style! { flex-direction: row; align-items: center; margin-top: {Size::Px(4.)}; })
            .style(style! { display: {slim.map(|s| if s { Display::None } else { Display::Flex })}; })
            .gap(Size::Px(13.))
            .children(meta)
            .into_node(),
    );
    // Play and Shuffle grow the song screen out of their own button.
    let play_handle = NodeHandle::new();
    let shuffle_handle = NodeHandle::new();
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
        }
    };
    let can_play = list.map(|l| l.is_some_and(|l| l.iter().any(|item| !item.hidden)));
    // Play starts at the first chart, Shuffle in a random order; both are
    // named, side by side, the main action filled.
    let action = |handle: NodeHandle, name: &'static str, text: Prop<Rc<str>>, filled: bool| {
        let fg = if filled { super::chosen_text() } else { paper(1.) };
        card()
            .node_handle(handle)
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; transition: 160ms ease-out; })
            .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(17.), Size::Px(0.))}; })
            .height(Size::Px(42.))
            .background(if filled { paper(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.14)) })
            .opacity(can_play.map(|on| if on { 1. } else { 0.4 }))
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
    // one row, Play last.
    let actions = flexbox()
        .style(style! { align-items: flex-end; flex-shrink: 0; })
        .style(style! { flex-direction: {slim.map(|s| if s { FlexDirection::RowReverse } else { FlexDirection::Column })}; })
        .gap(Size::Px(9.))
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((shuffle, start)),
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children(buttons),
        ));
    flexbox()
        .style(style! { position: absolute; overflow: hidden; border-radius: {Size::Px(7.)}; })
        .style(style! { left: {Size::Px(34.)}; right: {Size::Px(34.)}; top: {Size::Px(84.)}; height: {fit.map(|f| Size::Px(f.banner_h()))}; })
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
                .style(style! { position: absolute; inset: 0px; flex-direction: row; align-items: center; })
                .style(style! { gap: {slim.map(|s| Size::Px(if s { 14. } else { 20. }))}; padding: {(slim.map(|s| Size::Px(if s { 12. } else { 20. })), Size::Px(0.))}; })
                .children((
                    // The cover, as a stack; a slim banner shows the cover
                    // alone.
                    flexbox()
                        .style(style! { position: relative; flex-shrink: 0; })
                        .width(slim.map(|s| Size::Px(if s { 64. } else { 112. })))
                        .height(slim.map(|s| Size::Px(if s { 64. } else { 112. + COVER_PEEK })))
                        .children((
                            flexbox().style(style! { position: absolute; inset: 0px; }).opacity(slim.map(|s| if s { 0. } else { 1. })).children(sheets(COVER_PEEK)),
                            flexbox()
                                .style(style! { position: absolute; inset: 0px; overflow: hidden; box-shadow: 0px 2px 10px rgba(0, 0, 0, 0.5); })
                                .style(style! { top: {slim.map(|s| Size::Px(if s { 0. } else { COVER_PEEK }))}; })
                                .radius(Size::Px(7.))
                                .children(art(&info, collection)),
                        )),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(6.)).children(lines),
                    actions,
                )),
        ))
        .into_node()
}

/// The banner's height, and how far the cover's stack shows above it.
const BANNER_H: f32 = 168.;
const COVER_PEEK: f32 = 13.;

/// How the page fits its window. On a short one (a phone held sideways)
/// the banner is slim, its actions in one row, so the charts keep most of
/// the height; on a narrow one the summary panel gives its room to them.
/// These are values: a resize lays the page out again, it is not rebuilt.
#[derive(Clone, Copy, PartialEq)]
struct Fit {
    slim: bool,
    side: bool,
}

impl Fit {
    fn now() -> ReadSignal<Fit> {
        let viewport = mue_macroquad::app::viewport::use_viewport();
        viewport.map(|v| Fit { slim: v.height < 560., side: v.width >= 1000. })
    }

    fn banner_h(self) -> f32 {
        if self.slim { 88. } else { BANNER_H }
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

/// A section of the side panel: a caption over its content.
fn section(title: Prop<Rc<str>>, content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; })
        .gap(Size::Px(8.))
        .children((caption(title), flexbox().style(style! { flex-direction: column; }).gap(Size::Px(6.)).children(content)))
        .into_node()
}

/// A bar split in proportion to `parts`, with a legend under it.
fn split_bar(parts: Vec<(Rc<str>, Color, usize)>) -> Node {
    let bar = flexbox()
        .style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; width: 100%; })
        .height(Size::Px(9.))
        .background(ink(0.08))
        .children(
            parts
                .iter()
                .filter(|(_, _, n)| *n > 0)
                .map(|(_, color, n)| flexbox().style(style! { flex-grow: {*n as f32}; flex-basis: 0px; }).background(Brush::Solid(*color)).into_node())
                .collect::<Vec<_>>(),
        );
    let legend = flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; })
        .style(style! { column-gap: {Size::Px(8.)}; row-gap: {Size::Px(3.)}; })
        .children(
            parts
                .into_iter()
                .map(|(name, color, n)| {
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; })
                        .gap(Size::Px(3.))
                        .opacity(if n == 0 { 0.4 } else { 1. })
                        .children((
                            flexbox().style(style! { border-radius: 999px; flex-shrink: 0; }).width(Size::Px(8.)).height(Size::Px(8.)).background(Brush::Solid(color)),
                            label(name, 16.).color(ink(0.7)),
                            digits(Rc::<str>::from(n.to_string()), 16.),
                        ))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        );
    flexbox().style(style! { flex-direction: column; }).gap(Size::Px(6.)).children((bar.into_node(), legend.into_node())).into_node()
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
        .style(style! { flex-direction: row; align-items: flex-end; width: 100%; })
        .gap(Size::Px(2.))
        .height(Size::Px(73.))
        .children(
            (lo..=hi)
                .zip(counts)
                .map(|(level, n)| {
                    flexbox()
                        .style(style! { flex: 1; min-width: 0px; flex-direction: column; align-items: center; justify-content: flex-end; height: 100%; })
                        .gap(Size::Px(2.))
                        .children((
                            flexbox()
                                .style(style! { width: 100%; })
                                .height(Size::Percent(4. + 70. * n as f32 / most as f32))
                                .radius(Size::Px(4.))
                                .background(if n == 0 { ink(0.06) } else { Brush::Solid(difficulty_color(level as f32 + 0.5)) }),
                            label(Rc::<str>::from(if (level - lo) % every.max(1) == 0 { level.to_string() } else { String::new() }), 14.).color(ink(0.5)),
                        ))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node()
}

/// What the collection holds: its levels, difficulties, and your
/// completion. The banner already gives the chart count.
fn summary_panel(collection: Signal<Load<Rc<Collection>>>, id: i32) -> Node {
    let fit = Fit::now();
    let body = keyed(collection, move |state| match state {
        Load::Loading => flexbox()
            .style(style! { flex-direction: column; padding: {(Size::Px(17.),)}; gap: {Size::Px(17.)}; })
            .children((
                flexbox().style(style! { flex-direction: row; }).gap(Size::Px(11.)).children((skeleton(None, 39.), skeleton(None, 39.), skeleton(None, 39.))),
                skeleton(Some(78.), 11.),
                skeleton(None, 9.),
                skeleton(Some(78.), 11.),
                skeleton(None, 73.),
            ))
            .into_node(),
        Load::Failed(error) => flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: {Size::Px(11.)}; })
            .children((
                notice("refresh", error.clone()),
                super::text_button(d("try-again"), 22., true)
                    .style(style! { padding: {(Size::Px(17.), Size::Px(7.))}; })
                    .on_activate(move || retry(id)),
            ))
            .into_node(),
        Load::Ready(collection) => summary_body(collection.clone()),
    });
    panel()
        .style(style! { position: absolute; overflow: hidden; })
        .style(style! { left: {Size::Px(34.)}; width: {Size::Px(SIDE_W)}; top: {fit.map(|f| Size::Px(f.panels_top()))}; bottom: {Size::Px(17.)}; })
        .style(style! { display: {fit.map(|f| if f.side { Display::Flex } else { Display::None })}; })
        .children(body)
        .into_node()
}

fn summary_body(collection: Rc<Collection>) -> Node {
    let charts = collection.charts.clone();
    let levels: Vec<(Rc<str>, Color, usize)> = CLASSES
        .iter()
        .map(|class| (Rc::from(*class), class_color(class), charts.iter().filter(|item| &*item.chart.class == *class).count()))
        .collect();
    // Completion follows plays made meanwhile.
    let completion = {
        let charts = charts.clone();
        keyed(
            computed(move |_| {
                let mut counts = [0usize; 4];
                for item in charts.iter() {
                    let k = match data::best(item.chart.id).map(|best| Clear::of(&best)) {
                        Some(Clear::AllPerfect) => 0,
                        Some(Clear::FullCombo) => 1,
                        Some(Clear::Played) => 2,
                        None => 3,
                    };
                    counts[k] += 1;
                }
                counts
            }),
            |counts| {
                split_bar(vec![
                    (Rc::from("AP"), Clear::AllPerfect.color(), counts[0]),
                    (Rc::from("FC"), Clear::FullCombo.color(), counts[1]),
                    (Rc::from("Clear"), Color::new(0.75, 0.77, 0.8, 1.), counts[2]),
                    (super::i18n::now("demo", "not-played"), Color::new(0.5, 0.5, 0.55, 0.35), counts[3]),
                ])
            },
        )
    };
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(17.), Size::Px(17.), Size::Px(22.), Size::Px(17.))}; gap: {Size::Px(19.)}; })
                .children((
                    section(d("level-spread"), split_bar(levels)),
                    section(d("difficulty-spread"), histogram(&charts)),
                    section(d("completion"), completion),
                )),
        )
        .into_node()
}

/// An order pill: the chosen one white with its direction; choosing it
/// again reverses it.
fn order_pill(view: View, order: Order) -> Node {
    let current = view.order.map(move |o| o == order);
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(3.)}; padding: {(Size::Px(9.), Size::Px(0.))}; })
        .height(Size::Px(28.))
        .background(current.map(|on| if on { ink(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.07)) }))
        .on_activate(move || {
            if view.order.get_untracked() == order {
                view.reversed.toggle();
            } else {
                view.order.set(order);
                view.reversed.set(false);
            }
        })
        .children((
            label(order.text(), 19.).color(current.map(|on| if on { super::on_accent() } else { ink(0.85) })),
            keyed(computed(move |_| current.get().then(|| view.descending())), |state| match state {
                Some(down) => icon(if *down { "arrow-down" } else { "arrow-up" }, 12., super::on_accent()),
                None => flexbox().into_node(),
            }),
        ))
        .into_node()
}

/// Grid or rows: two icons in a pill, the chosen one white.
fn mode_switch(mode: Signal<usize>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; border-radius: 999px; })
        .style(style! { padding: {(Size::Px(2.),)}; gap: {Size::Px(2.)}; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.07)))
        .children(
            ["grid", "list"]
                .into_iter()
                .enumerate()
                .map(|(k, name)| {
                    let on = mode.map(move |m| m == k);
                    card()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; transition: 160ms ease-out; })
                        .width(Size::Px(28.))
                        .height(Size::Px(24.))
                        .background(on.map(|on| if on { ink(1.) } else { shade(0.) }))
                        .on_activate(move || mode.set(k))
                        .children(icon(name, 13., on.map(|on| if on { super::on_accent() } else { ink(0.8) })))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node()
}

/// `builder` faded and inert while `on` is false.
fn quiet(on: ReadSignal<bool>, builder: FlexboxBuilder) -> FlexboxBuilder {
    builder
        .style(style! { transition: 200ms ease-out; })
        .opacity(on.map(|on| if on { 1. } else { 0.3 }))
        .pointer_events(on.map(|on| if on { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None }))
}

/// The rise of the card at `index`: 0.06 units and a fade, 40 ms after the
/// one before it.
fn rise(view: View, index: usize) -> ReadSignal<(f32, f32)> {
    computed(move |_| {
        let e = cubic_out(progress(view.shown.get() + index.min(12) as f32 * 0.04, 0.7));
        (34. * (1. - e), e)
    })
}

fn risen(builder: FlexboxBuilder, motion: ReadSignal<(f32, f32)>) -> FlexboxBuilder {
    builder.style(style! {
        opacity: {motion.map(|(_, alpha)| alpha)};
        transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))]))};
    })
}

/// A hidden chart's mark.
fn hidden_mark() -> Node {
    flexbox()
        .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; pointer-events: none; })
        .style(style! { left: {Size::Px(11.)}; bottom: {Size::Px(48.)}; gap: {Size::Px(3.)}; padding: {(Size::Px(7.), Size::Px(0.))}; })
        .height(Size::Px(17.))
        .background(super::dim(0.6))
        .children(label(d("hidden-chart"), 14.).color(paper(0.85)))
        .into_node()
}

/// A chart as the library's card, in a grid cell.
fn grid_cell(view: View, show: Show, item: Item, index: usize) -> Node {
    let hidden = item.hidden;
    let mut cell = risen(cell_box(view), rise(view, index));
    let tile = flexbox()
        .style(style! { position: relative; width: 100%; height: 100%; })
        .opacity(if hidden { 0.55 } else { 1. })
        .children(chart_tile(item.chart.clone(), show));
    cell = cell.children((tile.into_node(), if hidden { hidden_mark() } else { flexbox().into_node() }));
    cell.into_node()
}

/// A chart as a row: its place, cover, name, level, credits, rating, and
/// your best.
fn row(view: View, item: Item, index: usize) -> Node {
    let handle = NodeHandle::new();
    let chart = item.chart.clone();
    let open = chart.clone();
    let id = chart.id;
    let mine = computed(move |_| data::best(id));
    risen(flexbox(), rise(view, index))
        .style(style! { flex-shrink: 0; width: 100%; })
        .children(
            card()
                .node_handle(handle)
                .style(style! { flex-direction: row; align-items: center; width: 100%; border-radius: {Size::Px(7.)}; overflow: hidden; })
                .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(7.), Size::Px(9.), Size::Px(7.), Size::Px(6.))}; })
                .opacity({
                    let dim = if item.hidden { 0.55 } else { 1. };
                    super::song::card_opacity(id).map(move |o| o * dim)
                })
                .on_activate(move || {
                    if let Some(rect) = handle.rect() {
                        super::song::open(open.clone(), rect);
                    }
                })
                .children((
                    clear_strip(id, 3.),
                    digits(Rc::<str>::from(format!("{}", item.place + 1)), 18.).color(ink(0.45)).width(Size::Px(22.)),
                    flexbox()
                        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                        .width(Size::Px(73.))
                        .height(Size::Px(41.))
                        .children(cover(&chart, false)),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children((
                        bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                            level_pill(&chart, 14., true),
                            label(chart.composer.clone(), 16.).color(ink(0.55)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }),
                            icon("pencil", 11., ink(0.4)),
                            label(chart.charter.clone(), 16.).color(ink(0.55)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }),
                        )),
                    )),
                    flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; }).gap(Size::Px(3.)).children((
                        super::glyph(&super::icons().star, 12., Brush::Solid(Color::from_rgba(0xFF, 0xD5, 0x6A, 255))),
                        label(Rc::<str>::from(chart.rating.map_or("–".to_string(), |r| format!("{r:.1}"))), 16.).color(ink(0.8)),
                    )),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; justify-content: flex-end; flex-shrink: 0; })
                        .gap(Size::Px(4.))
                        .width(Size::Px(95.))
                        .children(keyed(mine, |mine| match mine {
                            Some(best) => flexbox()
                                .style(style! { flex-direction: row; align-items: center; })
                                .gap(Size::Px(4.))
                                .children((
                                    rank_badge(best.grade(), 22.),
                                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).children((
                                        digits(Rc::<str>::from(format!("{:07}", best.score)), 19.),
                                        label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 14.).color(ink(0.6)),
                                    )),
                                ))
                                .into_node(),
                            None => label(d("not-played"), 16.).color(ink(0.35)).into_node(),
                        })),
                )),
        )
        .into_node()
}

/// A grid cell: a column's width, a chart card's shape.
fn cell_box(view: View) -> FlexboxBuilder {
    flexbox()
        .style(style! { padding: {(Size::Px(7.),)}; flex-shrink: 0; })
        .width(view.columns.map(|n| Size::Percent(100. / n as f32)))
        .aspect_ratio(Some(CELL_W / 162.))
}

/// The skeleton of a card cell.
fn skeleton_cell(view: View) -> Node {
    cell_box(view)
        .children(
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
                .radius(Size::Px(4.))
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children(
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: {Size::Px(3.)}; })
                        .style(style! { left: {Size::Px(10.)}; right: {Size::Px(7.)}; bottom: {Size::Px(8.)}; })
                        .children((skeleton(Some(67.), 11.), skeleton(Some(123.), 18.), skeleton(Some(95.), 11.))),
                ),
        )
        .into_node()
}

/// One of the two views (grid or rows) of the list: built the first time
/// it shows, then kept; it slides and cross-fades with the other.
fn mode_layer(view: View, which: usize, switched: Signal<(f32, usize, usize)>, build: impl Fn() -> Node + 'static) -> Node {
    let visited = signal(view.mode.get_untracked() == which);
    watch(*view.mode, move |mode| {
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
        } else if which == view.mode.get() {
            (0., 1.)
        } else {
            (0., 0.)
        }
    });
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dx, _)| Transform(vec![TransformOp::Translate(Size::Px(dx), Size::Px(0.))]))};
            display: {motion.map(|(_, alpha)| if alpha > 0. { Display::Flex } else { Display::None })};
        })
        .children(keyed(visited, move |&on| if on { build() } else { flexbox().into_node() }))
        .into_node()
}

/// The charts: search, sort, filters, and the grid or rows.
/// The heights of the charts panel's toolbar (padding 11 and 7 around the
/// 34 px search) and of its filters (padding 3 and 4 around 31 px chips).
const TOOLBAR_H: f32 = 52.;
const FILTERS_H: f32 = 38.;

fn charts_panel(id: i32, collection: Signal<Load<Rc<Collection>>>, view: View) -> Node {
    let fit = Fit::now();
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let charts = collection.map(|c| c.ready().map(|c| c.charts.clone()));
    let owned = computed(move |_| match collection.get_clone() {
        Load::Ready(c) => edit::owns(&c.info),
        _ => summary(id).is_some_and(|s| edit::owns(&s)),
    });
    let arranging = view.arranging;
    let browsing = arranging.map(|on| !on);
    let none_at_all = charts.map(|c| c.as_ref().is_some_and(|c| c.is_empty()));
    let list = computed(move |_| charts.get_clone().map(|charts| listed(view, &charts)));
    // A changed list rises in again, from its first cards.
    watch(list, move |_| {
        view.shown.set(now());
        view.limit.set(BATCH);
        animate_for(0.7 + 0.04 * 12.);
    });
    let switched = signal((-10_f32, view.mode.get_untracked(), view.mode.get_untracked()));
    {
        let previous = Rc::new(std::cell::Cell::new(view.mode.get_untracked()));
        watch(*view.mode, move |mode| {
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
    let show = Show::new();
    let grid = move || {
        fade_scroll()
            .style(style! { position: absolute; inset: 0px; })
            .on_reach_end(500., more)
            .children(
                flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(Size::Px(4.),)}; }).children(map_keyed(
                    shown.map(|s| Rc::<[(usize, Item)]>::from(s)),
                    |(index, item)| (*index, item.chart.id),
                    move |(index, item)| grid_cell(view, show, item.clone(), *index),
                )),
            )
            .into_node()
    };
    let rows = move || {
        fade_scroll()
            .style(style! { position: absolute; inset: 0px; })
            .on_reach_end(500., more)
            .children(
                flexbox().style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(6.),)}; gap: {Size::Px(2.)}; }).children(map_keyed(
                    shown.map(|s| Rc::<[(usize, Item)]>::from(s)),
                    |(index, item)| (*index, item.chart.id),
                    move |(index, item)| row(view, item.clone(), *index),
                )),
            )
            .into_node()
    };
    let loading = collection.map(|c| matches!(c, Load::Loading));
    let is_empty = computed(move |_| list.get_clone().is_some_and(|l| l.is_empty()));
    let count = computed(move |_| list.get_clone().map(|l| l.len()));
    // The banner gives the chart count; this one shows only while a search
    // or filter narrows the list.
    let narrowed = computed(move |_| {
        let total = collection.get_clone().ready().map(|c| c.charts.len());
        count.get().is_some_and(|n| Some(n) != total)
    });
    let search = flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(8.), Size::Px(0.))}; })
        .width(Size::Px(190.))
        .height(Size::Px(34.))
        .background(ink(0.07))
        .children((
            icon("search", 15., ink(0.6)),
            input()
                .model(view.query)
                .placeholder(d("search"))
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {ink(1.)}; })
                .style(style! { font-size: {FontSize::Px(14.)}; }),
            when(view.query.map(|q| !q.is_empty()), move || card().on_activate(move || view.query.set(String::new())).children(icon("close", 12., ink(0.7)))),
        ));
    let toolbar = flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(11.), Size::Px(11.), Size::Px(7.), Size::Px(11.))}; })
        .children((
            quiet(browsing, flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((
                search.into_node(),
                flexbox().style(style! { flex: 1; }).into_node(),
                flexbox()
                    .style(style! { flex-direction: row; })
                    .gap(Size::Px(4.))
                    .children(ORDERS.iter().map(|&o| order_pill(view, o)).collect::<Vec<_>>())
                    .into_node(),
                mode_switch(view.mode),
            ))),
            presence(owned, move || edit::arrange_toggle(arranging))
                .animation(PresenceAnimation::fade().scale(0.9))
                .transition(mue_macroquad::motion::transition::Transition::ease_out(0.2)),
        ));
    let filters = quiet(browsing, flexbox())
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(11.), Size::Px(3.), Size::Px(4.), Size::Px(11.))}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; })
                .gap(Size::Px(4.))
                .children(CLASSES.iter().enumerate().map(|(k, class)| chip(*class, view.classes[k], Some(class_color(class)))).collect::<Vec<_>>())
                .into_node(),
            chip(d("not-played"), view.not_played, None),
            flexbox().style(style! { flex: 1; }).into_node(),
            label(
                tf("demo", "chart-count", move || {
                    let mut args = mue_i18n::FluentArgs::new();
                    args.set("count", count.get().unwrap_or(0) as i64);
                    args
                }),
                16.,
            )
            .color(ink(0.55))
            .opacity(narrowed.map(|on| if on { 1. } else { 0. }))
            .style(style! { transition: 200ms ease-out; })
            .into_node(),
        ));
    panel()
        .style(style! { position: absolute; overflow: hidden; })
        .style(style! { left: {fit.map(|f| Size::Px(f.charts_left()))}; right: {Size::Px(34.)}; top: {fit.map(|f| Size::Px(f.panels_top()))}; bottom: {Size::Px(17.)}; })
        .children((
            // The toolbar over the filters; on a slim banner's window, the
            // two side by side in one row that scrolls sideways, so the
            // charts keep the height.
            scroll_area()
                .axis(ScrollAxis::Horizontal)
                .options(ScrollOptions { axis: ScrollAxis::Horizontal, touch: true, scrollbars: false, fade_edges: 28., ..Default::default() })
                .style(style! { flex-shrink: 0; width: 100%; })
                // A sideways scroller takes no height from its content.
                .height(fit.map(|f| Size::Px(if f.slim { TOOLBAR_H } else { TOOLBAR_H + FILTERS_H })))
                .content_style(style! {
                    flex-direction: {fit.map(|f| if f.slim { FlexDirection::Row } else { FlexDirection::Column })};
                    align-items: {fit.map(|f| Some(if f.slim { AlignItems::Center } else { AlignItems::Stretch }))};
                    // A percentage has nothing to resolve against here: the
                    // panel's own width.
                    width: {computed(move |_| {
                        let f = fit.get();
                        if f.slim { Size::Auto } else { Size::Px(viewport.get().width - f.charts_left() - 34.) }
                    })};
                })
                .children((toolbar, filters)),
            flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children((
                quiet(browsing, flexbox().style(style! { position: absolute; inset: 0px; })).opacity(browsing.map(|on| if on { 1. } else { 0. })).children((
                    mode_layer(view, 0, switched, grid),
                    mode_layer(view, 1, switched, rows),
                )),
                presence(arranging, move || edit::arrange_list(id))
                    .animation(PresenceAnimation::fade().slide(0., 12.))
                    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
                    .style(style! { position: absolute; inset: 0px; }),
                flexbox()
                    .style(style! {
                        position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; align-content: flex-start; overflow: hidden;
                        padding: {(Size::Px(4.),)};
                        display: {loading.map(|l| if l { Display::Flex } else { Display::None })};
                    })
                    .children((0..6).map(|_| skeleton_cell(view)).collect::<Vec<_>>()),
                presence(computed(move |_| is_empty.get() && !none_at_all.get() && browsing.get()), move || {
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: {Size::Px(11.)}; })
                        .children((
                            notice("search", t("common", "list-empty")),
                            super::text_button(d("clear-filters"), 22., true)
                                .style(style! { padding: {(Size::Px(17.), Size::Px(7.))}; })
                                .on_activate(move || view.clear()),
                        ))
                })
                .animation(PresenceAnimation::fade())
                .style(style! { position: absolute; inset: 0px; }),
                presence(none_at_all, || {
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                        .children(notice("layers", t("common", "list-empty")))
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
        .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; })
        .style(style! { left: {Size::Px(34.)}; right: {Size::Px(34.)}; top: {Size::Px(84.)}; height: {Fit::now().map(|f| Size::Px(f.banner_h()))}; gap: {Size::Px(20.)}; padding: {(Size::Px(20.), Size::Px(0.))}; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
        .children((
            flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).children((
                flexbox().height(Size::Px(COVER_PEEK)),
                skeleton(Some(112.), 112.),
            )),
            flexbox().style(style! { flex-direction: column; }).gap(Size::Px(9.)).children((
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
    let view = View::new();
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
        ))
        .into_node()
}

pub fn view() -> Node {
    edit::register_icons();
    let target = target();
    // Back to what opened the page (an event's page), once it is popped.
    watch(*shell().stack, move |stack| {
        if !stack.get_clone().contains(&Page::Collection)
            && let Some(back) = RETURN.with_borrow_mut(Option::take)
        {
            back();
        }
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(computed(move |_| (target.get(), RETRY.with(|r| r.get()))), |(id, _)| match id {
            Some(id) => body(*id),
            None => flexbox().into_node(),
        }))
        .into_node()
}
