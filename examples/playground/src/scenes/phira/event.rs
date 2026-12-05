//! Events: Phira's list of events, and an event's page, which the server
//! writes in Phira's layout language (see [`super::uml`]) and the demo
//! draws with mue nodes placed again every frame.
use super::i18n::t;
use super::net::{self, Load};
use super::uml::{self, Doc, Frame, Item, Placed, Var};
use super::widgets::{card, fade_scroll, notice, skeleton_fill};
use super::{Page, animate_for, block, bold, cubic_out, dim, icons, label, now, on_art, paper, progress, quart_out};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    math::Rect,
    node::NodeHandle,
    paint::{color::Color, shader::Brush},
    style::{FontSize, Size, Styleable, StyleableExt, values::Display},
};
use serde::Deserialize;
use std::rc::Rc;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Event {
    pub id: i32,
    pub name: String,
    pub illustration: String,
    pub time_start: String,
    pub time_end: String,
    pub locked: bool,
}

/// How long the card takes to grow into the page, or the page to shrink
/// back into it.
const TRANSIT: f32 = 0.4;
/// How long the page takes to fade out toward a collection, or back in.
const FADE: f32 = 0.3;

/// How the open page is moving.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Motion {
    /// Growing from its card, then open.
    Grow,
    /// Shrinking back into its card; gone after.
    Shrink,
    /// Fading out under a collection's page, kept as it was.
    Leave,
    /// Fading back in once that page is popped.
    Return,
}

/// The open event page: the event, its card's rect (window pixels), and
/// how and since when it moves.
#[derive(Clone, PartialEq)]
struct Open {
    event: Rc<Event>,
    from: Rect,
    start: f32,
    motion: Motion,
}

mue::core::local! {
    /// The event whose page is open.
    static OPEN: Signal<Option<Open>> = Scope::null().run(|| signal(None));
}

fn state() -> Signal<Option<Open>> {
    OPEN.with(|o| *o)
}

/// Grow `event`'s card from `from` (window pixels) into its page.
pub fn open(event: Rc<Event>, from: Rect) {
    if state().get_clone_untracked().is_some() {
        return;
    }
    state().set(Some(Open { event, from, start: now(), motion: Motion::Grow }));
    animate_for(TRANSIT + 0.7);
}

/// Shrink an open event page back into its card; false when none is open
/// (or it waits under a collection's page, which Back pops first).
pub fn close() -> bool {
    let Some(open) = state().get_clone_untracked() else { return false };
    match open.motion {
        Motion::Leave => false,
        Motion::Shrink => true,
        Motion::Grow | Motion::Return => {
            state().set(Some(Open { start: now(), motion: Motion::Shrink, ..open }));
            animate_for(TRANSIT + 0.1);
            true
        }
    }
}

/// The opacity of `event`'s card: it gives way to the growing art (which
/// lies over it) once that has faded in, and is whole again before the
/// shrinking art fades out, so the two never show through each other.
fn card_opacity(event: i32) -> ReadSignal<f32> {
    let open = state();
    computed(move |_| match open.get_clone() {
        Some(open) if open.event.id == event => {
            let x = progress(open.start, TRANSIT);
            match open.motion {
                Motion::Grow if x < 0.3 => 1.,
                Motion::Shrink => ((x - 0.35) / 0.2).clamp(0., 1.),
                _ => 0.,
            }
        }
        _ => 1.,
    })
}

/// Not started, ongoing, or ended, from the event's dates.
fn status(event: &Event) -> Prop<Rc<str>> {
    let today = super::data::today();
    let day = |time: &str| time.get(..10).unwrap_or("").to_string();
    if today < day(&event.time_start) {
        t("event", "btn-not-started")
    } else if today > day(&event.time_end) {
        t("event", "btn-ended")
    } else {
        t("event", "btn-ongoing")
    }
}

fn event_card(event: Rc<Event>) -> Node {
    let open_event = event.clone();
    let texture = net::image(&event.illustration, 800);
    let handle = NodeHandle::new();
    let opacity = card_opacity(event.id);
    on_art(move || {
        card()
            .node_handle(handle)
            .style(style! { flex-direction: column; justify-content: flex-end; border-radius: {Size::Px(7.)}; overflow: hidden; })
            .opacity(opacity)
            .style(style! { padding: {(Size::Px(12.), Size::Px(10.))}; gap: {Size::Px(3.)}; })
            .width(card_size().map(|(w, _)| Size::Px(w)))
            .height(card_size().map(|(_, h)| Size::Px(h)))
            .background(Brush::Solid(Color::from_rgba(40, 46, 58, 255)))
            .on_activate(move || {
                if let Some(rect) = handle.rect() {
                    open(open_event.clone(), rect);
                }
            })
            .children((
                keyed(texture, |texture| match texture {
                    Some(texture) => image(texture.clone())
                        .object_cover()
                        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                        .into_node(),
                    None => flexbox().into_node(),
                }),
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .background(mue_macroquad::paint::shader::linear_gradient(
                        (0.5, 0.3),
                        (0.5, 1.),
                        [
                            mue_macroquad::paint::shader::ColorStop::new(0., Color::new(0., 0., 0., 0.)),
                            mue_macroquad::paint::shader::ColorStop::new(1., Color::new(0., 0., 0., 0.85)),
                        ],
                    )),
                flexbox()
                    .style(style! { position: absolute; border-radius: 999px; padding: {(Size::Px(8.), Size::Px(2.))}; })
                    .style(style! { right: {Size::Px(9.)}; top: {Size::Px(9.)}; })
                    .background(dim(0.55))
                    .children(label(status(&event), 16.)),
                bold(Rc::<str>::from(event.name.as_str()), 27.).style(style! { text-overflow: ellipsis; }),
                label(
                    Rc::<str>::from(format!(
                        "{} – {}",
                        event.time_start.get(..10).unwrap_or(""),
                        event.time_end.get(..10).unwrap_or("")
                    )),
                    16.,
                )
                .color(paper(0.7)),
            ))
            .into_node()
    })
}

/// The events page: Phira's events, newest first.
/// The gap between event cards, and their usual size.
const GAP: f32 = 17.;
const CARD: (f32, f32) = (448., 252.);

/// An event card's size: the list's width split into the column count
/// nearest to cards of the usual width, so the row is filled with no gap
/// at its end; the height keeps the art's shape.
fn card_size() -> ReadSignal<(f32, f32)> {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    viewport.map(|v| {
        // The list's margins (67 px left, 34 px right) and its padding.
        let inner = v.width - 67. - 34. - 12.;
        let columns = ((inner + GAP) / (CARD.0 + GAP)).round().max(1.);
        let w = (inner - GAP * (columns - 1.)) / columns;
        (w, w * CARD.1 / CARD.0)
    })
}

pub fn view() -> Node {
    let events: Signal<Load<super::data::Page<Event>>> = net::fetch("/event?page=1&pageNum=24");
    let body = keyed(events, |events| match events {
        Load::Loading => flexbox()
            .style(style! { flex-direction: row; flex-wrap: wrap; gap: {Size::Px(GAP)}; padding: {(Size::Px(6.),)}; })
            .children((0..6).map(|_| flexbox().width(card_size().map(|(w, _)| Size::Px(w))).height(card_size().map(|(_, h)| Size::Px(h))).style(style! { position: relative; }).children(skeleton_fill()).into_node()).collect::<Vec<_>>())
            .into_node(),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(page) if page.results.is_empty() => notice("star", t("common", "list-empty")),
        Load::Ready(page) => fade_scroll()
            .style(style! { position: absolute; inset: 0px; })
            .children(
                flexbox()
                    .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: {Size::Px(GAP)}; padding: {(Size::Px(6.), Size::Px(6.), Size::Px(28.), Size::Px(6.))}; })
                    .children(page.results.iter().map(|event| event_card(Rc::new(event.clone()))).collect::<Vec<_>>()),
            )
            .into_node(),
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(block(
            Page::Event,
            0,
            flexbox()
                .style(style! { position: absolute; left: {Size::Px(67.)}; right: {Size::Px(34.)}; top: {Size::Px(95.)}; bottom: {Size::Px(0.)}; })
                .children(body),
        ))
        .into_node()
}

// An event's page.

/// A length on an event page, in Phira units of a page always 2 wide:
/// Phira lays event pages out by the window's width, even on a short
/// window where [`u`] takes its units from the height.
fn pu(value: f32) -> Size {
    Size::Vw(value * 50.)
}

/// One page unit in pixels.
fn unit(viewport: mue_macroquad::app::viewport::Viewport) -> f32 {
    (viewport.width / 2.).max(1.)
}

/// Phira's text at `size` on an event page (line box 0.08·size units).
fn page_text(content: impl Into<Prop<Rc<str>>>, size: f32) -> mue_macroquad::node::TextBuilder {
    label(content, size).font_size(FontSize::Vw(0.08 * size / 1.362 * 50.)).line_height(pu(0.08 * size))
}

/// The hook for a collection on an event page: its collection page. The
/// event's page fades out over it, kept as it was (scrolled where it was),
/// and fades back in once that page is popped.
fn open_collection(cid: i32) {
    let Some(open) = state().get_clone_untracked().filter(|o| matches!(o.motion, Motion::Grow | Motion::Return)) else { return };
    state().set(Some(Open { start: now(), motion: Motion::Leave, ..open.clone() }));
    animate_for(FADE + 0.1);
    super::collection::open_then(cid, move || {
        let Some(left) = state().get_clone_untracked().filter(|o| o.motion == Motion::Leave && o.event.id == open.event.id) else { return };
        // From as far as it had faded.
        let gone = progress(left.start, FADE);
        state().set(Some(Open { start: now() - FADE * (1. - gone), motion: Motion::Return, ..left }));
        animate_for(FADE + 0.1);
    });
}

/// What an event page's button does: `exit`, `join`, or `open:<url>`.
fn act(action: &str) {
    match action {
        "exit" => {
            close();
        }
        "join" => join(),
        other => {
            let what = other.strip_prefix("open:").unwrap_or(other);
            super::note(format!("{what} · {}", super::i18n::now("demo", "not-sent")));
        }
    }
}

/// Joining (or, once joined, the leaderboard) is not sent from the demo.
fn join() {
    super::note(format!("{} · {}", super::i18n::now("event", "btn-join"), super::i18n::now("demo", "not-sent")));
}

/// The signed-in player's place in an event (`/event/{id}/status`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Status {
    joined: bool,
    rank: Option<i32>,
}

/// A collection as `/collection/{id}` sends it, with its charts.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Collection {
    charts: Vec<super::data::ApiChart>,
}

/// The cell padding of Phira's chart grid.
const CHART_PADDING: f32 = 0.013;

/// One chart of a collection, as Phira's chart grid draws it: its
/// illustration darkened toward the bottom, its level on a slate tag at the
/// top right, and its name at the bottom left. Text sizes follow the cell
/// width, read once.
fn chart_cell(cid: i32, chart: &super::data::ApiChart, scale: f32) -> Node {
    let mut level = chart.level.clone();
    if !level.contains("Lv.") {
        level = format!("{level} Lv.{}", chart.difficulty as i32);
    }
    let texture = net::thumbnail(&chart.illustration);
    let (level_size, name_size) = (0.52 * scale, 0.6 * scale);
    card()
        .style(style! { position: absolute; overflow: hidden; })
        .inset_left(pu(CHART_PADDING))
        .inset_right(pu(CHART_PADDING))
        .inset_top(pu(CHART_PADDING))
        .inset_bottom(pu(CHART_PADDING))
        .radius(pu(0.005))
        .background(dim(1.))
        .on_activate(move || open_collection(cid))
        .children((
            keyed(texture, |texture| match texture {
                Some(texture) => image(texture.clone())
                    .object_cover()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .into_node(),
                None => flexbox().into_node(),
            }),
            flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).background(
                mue_macroquad::paint::shader::linear_gradient(
                    (0.5, 0.),
                    (0.5, 1.),
                    [
                        mue_macroquad::paint::shader::ColorStop::new(0., Color::new(0., 0., 0., 0.4)),
                        mue_macroquad::paint::shader::ColorStop::new(1., Color::new(0., 0., 0., 0.8)),
                    ],
                ),
            ),
            // The tag reaches from 0.008 above the text's ascent to its
            // baseline plus 0.008.
            flexbox()
                .style(style! { position: absolute; pointer-events: none; overflow: visible; })
                .inset_right(pu(0.008))
                .inset_top(pu(0.008))
                .style(style! { padding: {(pu(0.008),)}; })
                .height(pu(0.08 * level_size * (1. - uml::DESCENT) + 0.016))
                .radius(pu(0.01))
                .background(super::slate(0.7))
                .children(page_text(Rc::<str>::from(level), level_size).style(style! { text-overflow: ellipsis; min-width: 0px; })),
            page_text(Rc::<str>::from(chart.name.as_str()), name_size)
                .style(style! { position: absolute; text-overflow: ellipsis; pointer-events: none; })
                .inset_left(pu(0.01))
                .inset_right(pu(0.))
                .inset_bottom(pu(0.02 - 0.08 * name_size * uml::DESCENT)),
        ))
        .into_node()
}

/// A `col` element: Phira's chart grid of a collection in its rectangle,
/// `rn` charts a row, rows `rh` tall, scrolling inside when they do not
/// fit. Only the rows in view are built.
fn collection(cid: i32, columns: usize, placed: ReadSignal<Placed>) -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let load: Signal<Load<Collection>> = net::fetch(&format!("/collection/{cid}"));
    let first = placed.get_untracked();
    let cell = first.rect[2] / columns as f32;
    let scale = if cell > 0. { ((cell - 2. * CHART_PADDING) / cell).max(0.) } else { 1. };
    let row_height = placed.map(|p| p.extra.max(0.001));
    let grid = keyed(load, move |load| match load {
        Load::Loading => flexbox()
            .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
            .children(spinner().color(paper(1.)))
            .into_node(),
        Load::Failed(error) => {
            log_failure(cid, error);
            flexbox().into_node()
        }
        Load::Ready(found) if found.charts.is_empty() => flexbox()
            .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
            .children(page_text(t("common", "list-empty"), 1.))
            .into_node(),
        Load::Ready(found) => {
            let charts: Rc<[super::data::ApiChart]> = found.charts.clone().into();
            let inner = signal(mue_macroquad::math::Vector::ZERO);
            let rows = charts.len().div_ceil(columns);
            // The charts of the rows in view.
            let shown = computed(move |_| {
                let k = unit(viewport.get());
                let p = placed.get();
                let rh = p.extra.max(0.001) * k;
                let top = inner.get().y.max(0.);
                let from = (top / rh).floor() as usize;
                let to = (((top + p.rect[3] * k) / rh).ceil() as usize).min(rows);
                Rc::from((from * columns..(to * columns).min(charts.len())).collect::<Vec<usize>>())
            });
            let charts_for_cells = found.charts.clone();
            scroll_area()
                .options(ScrollOptions { touch: true, scrollbars: false, chain: true, ..Default::default() })
                .offset(inner)
                .style(style! { position: absolute; inset: 0px; })
                .children(
                    flexbox()
                        .style(style! { position: relative; width: 100%; flex-shrink: 0; })
                        .height(row_height.map(move |rh| pu(rh * rows as f32)))
                        .children(map_keyed(
                            shown.map(|s: Rc<[usize]>| s),
                            |k| *k,
                            move |&k| {
                                let (row, column) = (k / columns, k % columns);
                                flexbox()
                                    .style(style! { position: absolute; })
                                    .inset_left(Size::Percent(100. * column as f32 / columns as f32))
                                    .width(Size::Percent(100. / columns as f32))
                                    .inset_top(row_height.map(move |rh| pu(rh * row as f32)))
                                    .height(row_height.map(pu))
                                    .children(chart_cell(cid, &charts_for_cells[k], scale))
                                    .into_node()
                            },
                        )),
                )
                .into_node()
        }
    });
    flexbox().style(style! { position: absolute; inset: 0px; }).children(grid).into_node()
}

/// A collection that did not load stays empty, as in Phira (which keeps
/// loading); debug builds say why.
fn log_failure(cid: i32, error: &str) {
    #[cfg(debug_assertions)]
    eprintln!("event page: collection {cid}: {error}");
    let _ = (cid, error);
}

/// One element of a page, drawn as a node that follows its frame.
fn element(k: usize, doc: &Doc, frame: ReadSignal<Rc<Frame>>, measured: Signal<Vec<Option<[f32; 2]>>>, buttons: Signal<Vec<Var>>) -> Option<Node> {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let item = &doc.items[k];
    let count = doc.items.len();
    let placed = frame.map(move |f| f.placed.get(k).copied().unwrap_or_default());
    let shown = placed.map(|p| if p.visible { Display::Flex } else { Display::None });
    let left = placed.map(|p| pu(p.rect[0]));
    let top = placed.map(|p| pu(p.rect[1]));
    let width = placed.map(|p| pu(p.rect[2]));
    let height = placed.map(|p| pu(p.rect[3]));
    let alpha = placed.map(|p| p.alpha);
    // A rotation or mirror, as a matrix around the node's center: the
    // page's map (around its origin, in units) moved to that center.
    let transformed = doc.turned[k] || placed.get_untracked().matrix.is_some();
    let positioned = move |node: FlexboxBuilder| {
        let node = node.style(style! { position: absolute; display: {shown}; }).inset_left(left).inset_top(top).opacity(alpha);
        if !transformed {
            return node;
        }
        node.transform(computed(move |_| {
            let p = placed.get();
            let Some(m) = p.matrix else { return mue_macroquad::math::Matrix::IDENTITY };
            let k = unit(viewport.get());
            let center = [p.rect[0] + p.rect[2] / 2., p.rect[1] + p.rect[3] / 2.];
            let [x, y] = uml::apply(m, center);
            mue_macroquad::math::Matrix::from_cols_array(&[m[0], m[1], 0., m[2], m[3], 0., (x - center[0]) * k, (y - center[1]) * k, 1.])
        }))
    };
    let sized = move |node: FlexboxBuilder| positioned(node).width(width).height(height);
    let color_of = |config: &uml::Config| {
        let [r, g, b, a] = uml::str_of(config, "c").map_or([1., 1., 1., 1.], uml::color);
        Brush::Solid(Color::new(r, g, b, a))
    };
    Some(match item {
        Item::Text(config, text) => {
            let handle = NodeHandle::new();
            let multiline = uml::bool_of(config, "ml").unwrap_or(false);
            let limited = placed.get_untracked().max_width.is_some();
            let size = placed.map(|p| if p.size > 0. { p.size } else { 1. });
            // Phira wraps multiline text at its maximum width and cuts a
            // single line there with an ellipsis; without one, only line
            // breaks break lines.
            let words = label(text.clone(), 45.)
                .node_handle(handle)
                .font_size(size.map(|s| FontSize::Vw(0.08 * s / 1.362 * 50.)))
                .line_height(size.map(|s| pu(0.08 * s)))
                .color(color_of(config))
                .text_wrap(multiline && limited)
                .style(if limited && multiline {
                    style! { flex-shrink: 1; min-width: 0px; }
                } else if limited {
                    style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }
                } else {
                    style! { flex-shrink: 0; }
                });
            // Its size, in units, for the next frame's rectangle (its
            // bounds move with every scroll; only a new size is written).
            let size = computed(move |_| {
                let r = handle.get()?.rect()?.get();
                let px = unit(viewport.get());
                Some([r.w / px, r.h / px])
            });
            watch(size, move |size| {
                let size = size.get();
                if size.is_some() {
                    measured.update(|m| {
                        m.resize(count, None);
                        m[k] = size;
                    });
                }
            });
            positioned(flexbox())
                .style(style! { flex-direction: row; align-items: flex-start; pointer-events: none; })
                .width(placed.map(|p| p.max_width.map_or(Size::Auto, |w| pu(w.max(0.)))))
                .children(words)
                .into_node()
        }
        Item::Image(config) => {
            let url = uml::str_of(config, "url").unwrap_or("").to_string();
            let fit = uml::str_of(config, "t").unwrap_or("cropCenter").to_string();
            let texture = net::image(&url, 2048);
            let tint = color_of(config);
            sized(flexbox())
                .style(style! { pointer-events: none; })
                .children(keyed(texture, move |texture| match texture {
                    Some(texture) => {
                        let picture = image(texture.clone()).color(tint.clone()).style(style! { width: 100%; height: 100%; });
                        match fit.as_str() {
                            "fit" => picture.object_fill(),
                            "inside" => picture.object_contain(),
                            _ => picture.object_cover(),
                        }
                        .into_node()
                    }
                    None => flexbox().into_node(),
                }))
                .into_node()
        }
        Item::Rect(config) => sized(flexbox())
            .style(style! { pointer-events: none; })
            .radius(placed.map(|p| pu(p.extra.max(0.))))
            .background(color_of(config))
            .into_node(),
        Item::Button(config) => {
            let action = uml::str_of(config, "action").map(str::to_string);
            // Phira asks the elements in order: the first button wins.
            sized(flexbox())
                .z_index((count - k) as i32)
                .on_activate(move || {
                    buttons.update(|buttons| {
                        buttons.resize(count, Var::BUTTON);
                        if let Var::Button { last, count, .. } = &mut buttons[k] {
                            *last = mue_macroquad::app::runtime::get_time();
                            *count += 1.;
                        }
                    });
                    if let Some(action) = &action {
                        act(action);
                    }
                })
                .into_node()
        }
        Item::Collection(config) => {
            let cid = uml::int_of(config, "cid").unwrap_or(0);
            let columns = uml::int_of(config, "rn").unwrap_or(4).max(1) as usize;
            sized(flexbox()).children(collection(cid, columns, placed)).into_node()
        }
        _ => return None,
    })
}

/// Where the page's art is, from the card's rect to the window: the rect,
/// how far it has grown (0 to 1), and how much of the art shows over the
/// card (it fades in over the card early in the grow, and back out into it
/// late in the shrink). None once a shrink has ended.
fn art_geometry(open: &Open, window: Rect) -> Option<(Rect, f32, f32)> {
    let x = progress(open.start, TRANSIT);
    let (p, share) = match open.motion {
        Motion::Grow => (quart_out(x), (x / 0.3).clamp(0., 1.)),
        Motion::Shrink if x >= 1. => return None,
        Motion::Shrink => ((1. - x).powi(4), (1. - (x - 0.55) / 0.45).clamp(0., 1.)),
        Motion::Leave | Motion::Return => (1., 1.),
    };
    let lerp = |a: f32, b: f32| a + (b - a) * p;
    let from = open.from;
    Some((Rect::new(lerp(from.x, window.x), lerp(from.y, window.y), lerp(from.w, window.w), lerp(from.h, window.h)), p, share))
}

/// An event's page over everything, with its UML drawn below a first
/// screen that carries its name. It grows from its card: the art first,
/// then the page fades in over it; closing, the page fades out quickly and
/// the art shrinks back into the card.
pub fn page_view() -> Node {
    // A page the scene's last visit left open is gone.
    state().set(None);
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let open = state();
    let geometry = computed(move |_| {
        let open = open.get_clone()?;
        let v = viewport.get();
        art_geometry(&open, Rect::new(0., 0., v.width, v.height))
    });
    // Clear the state once the shrink has ended.
    watch(geometry, move |geometry| {
        if geometry.get().is_none() && open.get_clone_untracked().is_some_and(|o| o.motion == Motion::Shrink) {
            open.set(None);
        }
    });
    // The whole page fades out toward a collection's page and back in.
    let whole = computed(move |_| match open.get_clone() {
        Some(o) if o.motion == Motion::Leave => 1. - cubic_out(progress(o.start, FADE)),
        Some(o) if o.motion == Motion::Return => cubic_out(progress(o.start, FADE)),
        _ => 1.,
    });
    // What lies over the art rises in once it has grown, and fades out
    // quickly as it shrinks.
    let content = computed(move |_| match open.get_clone() {
        Some(o) if o.motion == Motion::Grow => cubic_out(progress(o.start + TRANSIT * 0.6, 0.3)),
        Some(o) if o.motion == Motion::Shrink => 1. - cubic_out(progress(o.start, TRANSIT * 0.5)),
        _ => 1.,
    });
    let live = computed(move |_| open.get_clone().is_some() && whole.get() > 0.);
    let interactive = open.map(|o| o.is_some_and(|o| matches!(o.motion, Motion::Grow | Motion::Return)));
    let key = open.map(|o| o.map(|o| o.event.id));
    flexbox()
        .style(style! { position: absolute; inset: 0px; display: {live.map(|on| if on { Display::Flex } else { Display::None })}; })
        .style(style! { pointer-events: {interactive.map(|on| if on { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
        .opacity(whole)
        .children(keyed(key, move |key| {
            let Some(_) = key else { return flexbox().into_node() };
            let Some(open) = open.get_clone_untracked() else { return flexbox().into_node() };
            on_art(move || detail(open.event, geometry, content, live))
        }))
        .into_node()
}

/// The page's UML, drawn as nodes that follow its frames.
fn layout(doc: Rc<Doc>, offset: ReadSignal<f32>, joined: ReadSignal<f32>, live: ReadSignal<bool>) -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    // Phira's `t` is its clock since launch; button presses read it too.
    let base = mue_macroquad::app::runtime::get_time();
    let time = if doc.reads_time { Some(use_time()) } else { None };
    let reads_offset = doc.reads_offset;
    // The clock stands still while the page waits hidden under a
    // collection's page: nothing there moves or is laid out again.
    let last = Rc::new(std::cell::Cell::new(base));
    let inputs = move || {
        let v = viewport.get();
        let t = if live.get() { time.map_or_else(mue_macroquad::app::runtime::get_time, |time| base + time.get()) } else { last.get() };
        last.set(t);
        let o = if reads_offset { offset.get() } else { 0. };
        [("t", t), ("o", o), ("top", v.height / v.width.max(1.)), ("joined", joined.get())]
    };
    let mut globals = untracked(|| uml::globals(&doc, &inputs()));
    let measured: Signal<Vec<Option<[f32; 2]>>> = signal(Vec::new());
    let buttons: Signal<Vec<Var>> = signal(Vec::new());
    let frame = {
        let doc = doc.clone();
        computed(move |_| {
            let inputs = inputs();
            let frame = uml::frame(&doc, &mut globals, &inputs, &measured.get_clone(), &buttons.get_clone());
            #[cfg(debug_assertions)]
            for (k, error) in &frame.errors {
                eprintln!("event page: element {k}: {error}");
            }
            Rc::new(frame)
        })
    };
    let header = viewport.map(|v| 2. * v.height / v.width.max(1.));
    let nodes: Vec<Node> = (0..doc.items.len()).filter_map(|k| element(k, &doc, frame, measured, buttons)).collect();
    // The content: Phira's first screen, the page, and a little more.
    flexbox()
        .style(style! { position: relative; width: 100%; flex-shrink: 0; })
        .height(computed(move |_| pu(header.get() + frame.get_clone().bottom.max(0.) + 0.02)))
        .children(
            flexbox()
                .style(style! { position: absolute; left: 0px; width: 100%; height: 0px; })
                .inset_top(header.map(pu))
                .children(nodes),
        )
        .into_node()
}

fn detail(event: Rc<Event>, geometry: ReadSignal<Option<(Rect, f32, f32)>>, content: ReadSignal<f32>, live: ReadSignal<bool>) -> Node {
    let doc: Signal<Load<Rc<Doc>>> = signal(Load::Loading);
    net::get_text(&format!("/event/{}/uml?version=0.6.7", event.id), move |text| {
        let parsed = text.and_then(|text| uml::parse(&text));
        if let Err(error) = &parsed {
            super::note_error(format!("{}: {error}", super::i18n::now("event", "load-failed")));
        }
        let _ = doc.try_set(match parsed {
            Ok(parsed) => Load::Ready(Rc::new(parsed)),
            Err(error) => Load::Failed(error.into()),
        });
    });
    // Signed in, the player's status; -1 until it is known, as in Phira.
    let status: Signal<Load<Status>> = if net::token().is_some() {
        net::fetch(&format!("/event/{}/status", event.id))
    } else {
        signal(Load::Failed("".into()))
    };
    let joined = status.map(|s| match s {
        Load::Ready(s) => f32::from(u8::from(s.joined)),
        _ => -1.,
    });
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let scroll = signal(mue_macroquad::math::Vector::ZERO);
    let offset = computed(move |_| scroll.get().y / unit(viewport.get()));
    let time = use_time();
    // Toward the page, the back arrow and join button fade out and the
    // artwork darkens.
    let chrome = offset.map(|o| 1. - (o / 0.4).clamp(0., 1.));
    let scrolled = signal(false);
    watch(offset, move |o| {
        if o.get().abs() > 1e-3 {
            scrolled.set(true);
        }
    });
    let background = net::image(&event.illustration, 1600);
    let header = viewport.map(|v| 2. * v.height / v.width.max(1.));
    let page = keyed(doc, move |doc| match doc {
        Load::Ready(doc) => layout(doc.clone(), offset, joined, live),
        // Phira's loading wheel, under the name.
        Load::Loading => flexbox()
            .style(style! { position: absolute; left: 0px; width: 100%; align-items: center; })
            .inset_top(header.map(|h| pu(h + 0.06)))
            .children(spinner().color(paper(1.)))
            .into_node(),
        Load::Failed(_) => flexbox().into_node(),
    });
    let content_height = keyed(doc, move |doc| match doc {
        Load::Ready(_) => flexbox().into_node(),
        _ => flexbox().style(style! { width: 1px; flex-shrink: 0; }).height(header.map(|h| pu(h + 0.22))).into_node(),
    });
    // Phira's back arrow, under the page (its artwork may cover it); its
    // touch area is above.
    let arrow = flexbox()
        .style(style! { position: absolute; pointer-events: none; })
        .inset_left(pu(0.03))
        .inset_top(pu(0.04))
        .width(pu(0.08))
        .height(pu(0.08))
        .opacity(chrome)
        .children(image(icons().back.clone()).object_contain().style(style! { width: 100%; height: 100%; }));
    let back = flexbox()
        .style(style! { position: absolute; })
        .style(style! { pointer-events: {offset.map(|o| if o < 0.3 { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
        .inset_left(pu(0.03))
        .inset_top(pu(0.04))
        .width(pu(0.08))
        .height(pu(0.08))
        .on_activate(|| {
            close();
        });
    // "Scroll down for more...", pulsing from 2 s on until the page moves.
    let hint_alpha = computed(move |_| {
        if scrolled.get() || !live.get() {
            return 0.;
        }
        let elapsed = time.get();
        if elapsed < 2. { 0. } else { (((elapsed - 2.) * 1.5 - std::f32::consts::FRAC_PI_2).sin() + 1.) / 2. }
    });
    let hint = flexbox()
        .style(style! { position: absolute; left: 0px; width: 100%; justify-content: center; pointer-events: none; })
        .inset_bottom(pu(0.03 - 0.08 * 0.4 * uml::DESCENT))
        .opacity(hint_alpha)
        .children(page_text(t("event", "scroll-down-for-more"), 0.4));
    // The art, in the rect it grows through; the card's smaller picture
    // stands in until the large one has loaded.
    let small = net::image(&event.illustration, 800);
    let picture = computed(move |_| background.get_clone().or_else(|| small.get_clone()));
    let part = move |f: fn(Rect) -> f32| geometry.map(move |g| Size::Px(g.map_or(0., |(r, _, _)| f(r))));
    let art = flexbox()
        .style(style! {
            position: absolute; overflow: hidden; pointer-events: none;
            border-radius: {geometry.map(|g| Size::Px(7. * (1. - g.map_or(1., |(_, p, _)| p))))};
        })
        .inset_left(part(|r| r.x))
        .inset_top(part(|r| r.y))
        .width(part(|r| r.w))
        .height(part(|r| r.h))
        .opacity(geometry.map(|g| g.map_or(0., |(_, _, share)| share)))
        .background(Brush::Solid(Color::new(0.05, 0.06, 0.09, 1.)))
        .children((
            keyed(picture, |texture| match texture {
                Some(texture) => image(texture.clone()).object_cover().style(style! { position: absolute; inset: 0px; }).into_node(),
                None => flexbox().into_node(),
            }),
            flexbox().style(style! { position: absolute; inset: 0px; }).background(dim(0.4)),
        ));
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            art,
            flexbox().style(style! { position: absolute; inset: 0px; }).opacity(content).children((
                arrow,
                flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).background(Brush::Solid(Color::BLACK)).opacity(offset.map(|o| (o / 0.3).clamp(0., 1.) * 0.7)),
                scroll_area()
                    .options(ScrollOptions { touch: true, scrollbars: false, ..Default::default() })
                    .offset(scroll)
                    .style(style! { position: absolute; inset: 0px; })
                    .children(
                        flexbox().style(style! { position: relative; width: 100%; flex-direction: column; }).children((
                            // The name sits on the first screen's bottom, its
                            // baseline 0.05 above it.
                            page_text(Rc::<str>::from(event.name.as_str()), 1.5)
                                .style(style! { position: absolute; })
                                .inset_left(pu(0.05))
                                .inset_top(header.map(|h| pu(h - 0.05 - 0.12 * (1. - uml::DESCENT)))),
                            content_height,
                            page,
                        )),
                    ),
                join_button(&event, status, chrome),
                hint,
                back,
            )),
        ))
        .into_node()
}

/// Phira's join button at the bottom right: a wheel until the status is
/// known, then Join, Not Started, Ended, or (joined and running) the
/// player's rank. Signed out, the demo offers Join.
fn join_button(event: &Event, status: Signal<Load<Status>>, chrome: ReadSignal<f32>) -> Node {
    let today = super::data::today();
    let day = |time: &str| time.get(..10).unwrap_or("").to_string();
    let (before, after) = (today < day(&event.time_start), today > day(&event.time_end));
    let content = keyed(status, move |status| {
        let pill = |background: Brush, child: Node| {
            flexbox()
                .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; flex-direction: row; })
                .radius(pu(0.005))
                .background(background)
                .gap(pu(0.01))
                .children(child)
                .into_node()
        };
        let words = |key: &'static str| page_text(t("event", key), 0.8).into_node();
        match status {
            Load::Loading => pill(dim(0.4), spinner().color(paper(1.)).into_node()),
            Load::Ready(s) if s.joined && after => pill(dim(0.4), words("btn-ended")),
            Load::Ready(s) if s.joined && before => pill(Brush::Solid(Color::from_rgba(0xe3, 0xf2, 0xfd, 255)), words("btn-not-started")),
            Load::Ready(s) if s.joined => pill(
                Brush::Solid(Color::from_rgba(0xf5, 0x7c, 0x00, 255)),
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; })
                    .gap(pu(0.01))
                    .children((
                        image(icons().leaderboard.clone()).object_contain().width(pu(0.1)).height(pu(0.1)),
                        page_text(Rc::<str>::from(format!("#{}", s.rank.unwrap_or(0))), 0.7),
                    ))
                    .into_node(),
            ),
            _ => pill(super::slate(1.), words("btn-join")),
        }
    });
    card()
        .style(style! { position: absolute; })
        .style(style! { pointer-events: {chrome.map(|p| if p > 0.25 { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
        .inset_right(pu(0.05))
        .inset_bottom(pu(0.05))
        .width(pu(0.38))
        .height(pu(0.14))
        .radius(pu(0.005))
        .opacity(chrome)
        .on_activate(join)
        .children(content)
        .into_node()
}

