//! The chart library: Phira's tab column, a toolbar (search, filters,
//! favorites, Studio), a row of quick filters with the count and the
//! page, and a four-column grid of chart cards that rise in one after
//! another.
//!
//! Every filter and the sort order live in one panel under the filter
//! button; its Display section picks which quick filters the row shows and
//! what each card shows.
//!
//! Local holds the demo charts; Ranked, Special, Unstable, and Popular are
//! read from the Phira API a page at a time, with skeleton cards in the
//! cards' exact layout while a page loads. A card grows into its song
//! screen; its left edge shows your clear (AP, FC, or played).
use super::data::{self, Chart, Page as ApiPage, class_color, local_charts};
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{card, chip, clear_strip, cover, fade_scroll, icon, level_pill, notice, rank_badge, rating, skeleton, state_badge, switch};
use super::{Page, animate_for, block, bold, cubic_out, glyph, icons, ink, label, now, paper, progress, shade, song, surface, tabs_view, u};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::{NodeHandle, when},
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};
use std::rc::Rc;

const CLASSES: [&str; 5] = ["EZ", "HD", "IN", "AT", "SP"];
/// Charts per online page: six rows of four.
const PER_PAGE: u64 = 24;
const CARD_H: f32 = 0.3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    Updated,
    Name,
    Difficulty,
    Rating,
    Best,
}

impl Order {
    fn text(self) -> Prop<Rc<str>> {
        match self {
            Self::Updated => t("chart_order", "time"),
            Self::Name => t("chart_order", "name"),
            Self::Difficulty => t("chart_order", "difficulty"),
            Self::Rating => t("chart_order", "rating"),
            Self::Best => d("order-best"),
        }
    }

    /// Whether the order runs high to low unless reversed (names run A
    /// to Z).
    fn falls(self) -> bool {
        self != Self::Name
    }

    /// The API's name for the order (Best is local only).
    fn api(self) -> &'static str {
        match self {
            Self::Updated | Self::Best => "updated",
            Self::Name => "name",
            Self::Difficulty => "difficulty",
            Self::Rating => "rating",
        }
    }
}

const LOCAL_ORDERS: [Order; 4] = [Order::Name, Order::Difficulty, Order::Rating, Order::Best];
const ONLINE_ORDERS: [Order; 4] = [Order::Updated, Order::Name, Order::Difficulty, Order::Rating];

/// What a card shows, and which quick filters the row shows.
#[derive(Clone, Copy)]
struct Show {
    state: Signal<bool>,
    composer: Signal<bool>,
    rating: Signal<bool>,
    charter: Signal<bool>,
    best: Signal<bool>,
    quick_levels: Signal<bool>,
    quick_progress: Signal<bool>,
}

#[derive(Clone, Copy)]
struct Library {
    tab: Signal<usize>,
    query: Signal<String>,
    /// The query the online tabs searched for (the typed one, once typing
    /// pauses).
    searched: Signal<String>,
    typed_at: Signal<f32>,
    order: [Signal<Order>; 2],
    /// Whether each side's order runs the other way.
    reversed: [Signal<bool>; 2],
    /// Bumped by Try again.
    retry: Signal<u32>,
    panel_open: Signal<bool>,
    favorites_only: Signal<bool>,
    favorites: Signal<Vec<i32>>,
    classes: [Signal<bool>; 5],
    not_played: Signal<bool>,
    not_fc: Signal<bool>,
    /// The page of each online tab (0-based), and how many there are.
    pages: [Signal<u64>; 5],
    totals: [Signal<u64>; 5],
    /// When each tab's cards were last (re)shown, for their rise.
    shown: Signal<[f32; 5]>,
    show: Show,
}

impl Library {
    fn side(self, tab: usize) -> usize {
        usize::from(tab != 0)
    }

    /// Whether `side`'s list runs high to low (Z to A for names). Tracked.
    fn descending(self, side: usize) -> bool {
        self.order[side].get().falls() != self.reversed[side].get()
    }

    fn restart(self, tab: usize) {
        self.shown.update(|shown| shown[tab] = now());
        animate_for(0.7 + 0.04 * 12.);
    }

    /// How many filters are on (besides the search). Tracked.
    fn active(self) -> usize {
        self.classes.iter().filter(|c| c.get()).count()
            + usize::from(self.not_played.get())
            + usize::from(self.not_fc.get())
            + usize::from(self.favorites_only.get())
    }

    fn clear_filters(self) {
        self.query.set(String::new());
        self.searched.set(String::new());
        for class in self.classes {
            class.set(false);
        }
        self.not_played.set(false);
        self.not_fc.set(false);
        self.favorites_only.set(false);
    }

    /// Whether a chart passes the filters.
    fn passes(self, chart: &Chart) -> bool {
        let classes: Vec<bool> = self.classes.iter().map(|c| c.get()).collect();
        let any_class = classes.iter().any(|on| *on);
        let class_ok = !any_class || CLASSES.iter().position(|c| **c == *chart.class).is_some_and(|k| classes[k]);
        let best = data::best(chart.id);
        class_ok
            && (!self.not_played.get() || best.is_none())
            && (!self.not_fc.get() || best.is_none_or(|b| !b.full_combo))
            && (!self.favorites_only.get() || self.favorites.get_clone().contains(&chart.id))
    }
}

/// The demo charts, filtered and ordered.
fn local_list(library: Library) -> ReadSignal<Rc<[Rc<Chart>]>> {
    computed(move |_| {
        let query = library.query.get_clone().to_lowercase();
        let mut list: Vec<Rc<Chart>> = local_charts()
            .iter()
            .filter(|chart| {
                let text = query.is_empty()
                    || chart.name.to_lowercase().contains(&query)
                    || chart.composer.to_lowercase().contains(&query)
                    || chart.charter.to_lowercase().contains(&query);
                text && library.passes(chart)
            })
            .cloned()
            .collect();
        let order = library.order[0].get();
        let key = |chart: &Chart| -> f32 {
            match order {
                Order::Difficulty => chart.difficulty,
                Order::Rating => chart.rating.unwrap_or(0.),
                Order::Best => data::best(chart.id).map_or(0, |b| b.score) as f32,
                _ => 0.,
            }
        };
        if order == Order::Name {
            list.sort_by(|a, b| a.name.cmp(&b.name));
        } else {
            list.sort_by(|a, b| key(a).total_cmp(&key(b)));
        }
        if library.descending(0) {
            list.reverse();
        }
        list.into()
    })
}

/// A page of charts and how many there are in all.
type ChartPage = Load<(Rc<[Rc<Chart>]>, u64)>;

/// One online tab's current page, fetched again when its page, order, or
/// search changes.
fn online_page(library: Library, tab: usize) -> Signal<ChartPage> {
    let state = signal(Load::Loading);
    let request = computed(move |_| {
        if library.tab.get() != tab {
            return None;
        }
        let page = library.pages[tab].get();
        let retry = library.retry.get();
        let path = if tab == 4 {
            format!("/chart/popular?page={}&pageNum={PER_PAGE}", page + 1)
        } else {
            let order = library.order[1].get().api();
            let order = if library.descending(1) { format!("-{order}") } else { order.to_string() };
            let search: String = library
                .searched
                .get_clone()
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
                    _ => format!("%{b:02X}"),
                })
                .collect();
            format!(
                "/chart?type={}&order={order}&search={search}&division=regular&page={}&pageNum={PER_PAGE}",
                tab - 1,
                page + 1
            )
        };
        Some((path, retry))
    });
    let fetched = Rc::new(std::cell::RefCell::new(None::<String>));
    watch(request, move |request| {
        let Some((path, _)) = request.get_clone() else { return };
        if fetched.borrow().as_deref() == Some(path.as_str()) {
            return;
        }
        *fetched.borrow_mut() = Some(path.clone());
        state.set(Load::Loading);
        let fetched = fetched.clone();
        let url = path.clone();
        net::get(&url, move |result: Result<ApiPage<data::ApiChart>, String>| {
            // A newer request replaced this one.
            if fetched.borrow().as_deref() != Some(path.as_str()) {
                return;
            }
            let _ = state.try_set(match result {
                Ok(page) => {
                    let charts: Rc<[Rc<Chart>]> = page.results.iter().map(|c| Rc::new(Chart::from_api(c))).collect();
                    data::remember(charts.iter().cloned());
                    let _ = library.totals[tab].try_set(page.count);
                    Load::Ready((charts, page.count))
                }
                Err(error) => {
                    *fetched.borrow_mut() = None;
                    Load::Failed(error.into())
                }
            });
            library.restart(tab);
        });
    });
    state
}

/// One chart card.
fn chart_card(library: Library, tab: usize, chart: Rc<Chart>, order: usize) -> Node {
    super::on_art(move || chart_card_body(library, tab, chart, order))
}

fn chart_card_body(library: Library, tab: usize, chart: Rc<Chart>, order: usize) -> Node {
    let handle = NodeHandle::new();
    let show = library.show;
    // Rises 0.06 units and fades in, 40 ms after the card before it.
    let motion = computed(move |_| {
        let start = library.shown.get()[tab] + order.min(12) as f32 * 0.04;
        let e = cubic_out(progress(start, 0.7));
        (0.06 * (1. - e), e)
    });
    let opened = song::opened_from(chart.id);
    let id = chart.id;
    let mine = computed(move |_| if show.best.get() { data::best(id) } else { None });
    let open_chart = chart.clone();
    let visible = |on: Signal<bool>| on.map(|on| if on { Display::Flex } else { Display::None });
    let state = state_badge(chart.state, 0.34);
    frame(
        card()
            .node_handle(handle)
            .style(style! {
                width: 100%; height: 100%;
                overflow: hidden;
                border-radius: {u(0.008)};
                background: #000000;
                opacity: {opened.map(|open| if open { 0. } else { 1. })};
            })
            .on_activate(move || {
                if let Some(rect) = handle.rect() {
                    song::open(open_chart.clone(), rect);
                }
            })
            .children((
                cover(&chart, false),
                // Darker toward the bottom, where the text sits.
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .background(linear_gradient(
                        (0.5, 0.),
                        (0.5, 1.),
                        [
                            ColorStop::new(0., Color::new(0., 0., 0., 0.15)),
                            ColorStop::new(0.45, Color::new(0., 0., 0., 0.3)),
                            ColorStop::new(1., Color::new(0., 0., 0., 0.88)),
                        ],
                    )),
                clear_strip(chart.id, 0.008),
                // Top row: state and level.
                flexbox()
                    .style(style! { position: absolute; flex-direction: row; align-items: center; pointer-events: none; })
                    .style(style! { left: {u(0.018)}; right: {u(0.012)}; top: {u(0.012)}; })
                    .children((
                        flexbox().style(style! { display: {visible(show.state)}; }).children(state),
                        flexbox().style(style! { flex: 1; }),
                        level_pill(&chart, 0.36, false),
                    )),
                // Bottom: composer, name, and the meta row.
                flexbox()
                    .style(style! { position: absolute; flex-direction: column; gap: {u(0.002)}; pointer-events: none; })
                    .style(style! { left: {u(0.018)}; right: {u(0.012)}; bottom: {u(0.01)}; })
                    .children((
                        label(chart.composer.clone(), 0.34)
                            .color(paper(0.72))
                            .style(style! { text-overflow: ellipsis; display: {visible(show.composer)}; }),
                        bold(chart.name.clone(), 0.52).style(style! { text-overflow: ellipsis; }),
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; height: {u(0.03)}; })
                            .gap(u(0.008))
                            .children((
                                flexbox().style(style! { display: {visible(show.rating)}; }).children(rating(&chart, 0.34, false)),
                                label(Rc::<str>::from(format!("by {}", chart.charter)), 0.34)
                                    .color(paper(0.6))
                                    .style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })
                                    .opacity(show.charter.map(|on| if on { 1. } else { 0. })),
                                keyed(mine, |mine| match mine {
                                    Some(best) => flexbox()
                                        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
                                        .gap(u(0.004))
                                        .children((
                                            rank_badge(best.grade(), 0.034),
                                            label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 0.34).color(paper(0.85)),
                                        ))
                                        .into_node(),
                                    None => flexbox().into_node(),
                                }),
                            )),
                    )),
            )),
        motion,
    )
}

/// The grid cell around a card, rising with `motion`.
fn frame(content: impl IntoNode + 'static, motion: ReadSignal<(f32, f32)>) -> Node {
    flexbox()
        .style(style! {
            padding: {(u(0.013),)};
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), u(dy))]))};
        })
        .width(u(1.65 / 4.))
        .height(u(CARD_H))
        .children(content.into_node())
        .into_node()
}

/// A skeleton card: the card's frame with its badges and lines where the
/// card puts them.
fn skeleton_card() -> Node {
    flexbox()
        .style(style! { padding: {(u(0.013),)}; })
        .width(u(1.65 / 4.))
        .height(u(CARD_H))
        .children(
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
                .radius(u(0.008))
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children((
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; align-items: center; justify-content: space-between; })
                        .style(style! { left: {u(0.018)}; right: {u(0.012)}; top: {u(0.012)}; })
                        .children((skeleton(Some(0.075), 0.0255), skeleton(Some(0.085), 0.027))),
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: {u(0.006)}; })
                        .style(style! { left: {u(0.018)}; right: {u(0.012)}; bottom: {u(0.014)}; })
                        .children((skeleton(Some(0.12), 0.02), skeleton(Some(0.22), 0.032), skeleton(Some(0.17), 0.02))),
                )),
        )
        .into_node()
}

/// Back and forward through an online tab's pages, with "2 / 409".
fn pager(library: Library, tab: usize, size: f32) -> Node {
    let page = library.pages[tab];
    let pages = library.totals[tab].map(|t| t.div_ceil(PER_PAGE).max(1));
    let step = move |delta: i64| {
        move || {
            let next = (page.get_untracked() as i64 + delta).clamp(0, pages.get_untracked() as i64 - 1) as u64;
            page.set(next);
        }
    };
    let arrow = |name: &'static str, enabled: ReadSignal<bool>, action: Box<dyn Fn()>| {
        card()
            .style(style! { align-items: center; justify-content: center; border-radius: 999px; })
            .width(u(size))
            .height(u(size))
            .background(enabled.map(|on| if on { shade(0.4) } else { shade(0.15) }))
            .on_activate(action)
            .children(icon(name, size * 0.45, enabled.map(|on| ink(if on { 0.95 } else { 0.3 }))))
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; flex-shrink: 0; })
        .style(style! { gap: {u(size * 0.2)}; })
        .children((
            arrow("chevron-left", page.map(|p| p > 0), Box::new(step(-1))),
            label(computed(move |_| Rc::<str>::from(format!("{} / {}", page.get() + 1, pages.get()))), size * 6.)
                .color(ink(0.8))
                .style(style! { text-align: center; })
                .width(u(size * 1.8)),
            arrow("chevron-right", computed(move |_| page.get() + 1 < pages.get()), Box::new(step(1))),
        ))
        .into_node()
}

/// The row over the grid: the quick filters the Display settings show,
/// how many charts match, and (online) the page.
fn filter_row(library: Library, tab: usize, count: ReadSignal<Option<u64>>) -> Node {
    let show = library.show;
    let levels = CLASSES
        .iter()
        .enumerate()
        .map(|(k, class)| chip(*class, library.classes[k], Some(class_color(class))))
        .collect::<Vec<_>>();
    let visible = |on: Signal<bool>| on.map(|on| if on { Display::Flex } else { Display::None });
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {u(0.012)}; padding: {(u(0.024), u(0.016), u(0.004), u(0.024))}; height: {u(0.1)}; })
        .children((
            flexbox().style(style! { flex-direction: row; display: {visible(show.quick_levels)}; }).style(style! { gap: {u(0.008)}; }).children(levels),
            flexbox().style(style! { flex-direction: row; display: {visible(show.quick_progress)}; }).style(style! { gap: {u(0.008)}; }).children((
                chip(d("not-played"), library.not_played, None),
                chip(d("no-fc"), library.not_fc, None),
            )),
            flexbox().style(style! { flex: 1; }),
            label(
                tf("demo", "chart-count", move || {
                    let mut args = mue_i18n::FluentArgs::new();
                    args.set("count", count.get().unwrap_or(0) as i64);
                    args
                }),
                0.4,
            )
            .color(ink(0.6))
            .opacity(count.map(|c| if c.is_some() { 1. } else { 0. })),
            when(count.map(move |c| tab != 0 && c.is_some_and(|c| c > PER_PAGE)), move || pager(library, tab, 0.056)),
        ))
        .into_node()
}

fn cards(library: Library, tab: usize, list: ReadSignal<Rc<[Rc<Chart>]>>) -> ChildrenPlan {
    map_keyed(
        list.map(|list| list.iter().cloned().enumerate().collect::<Rc<[(usize, Rc<Chart>)]>>()),
        |(order, chart)| (*order, chart.id),
        move |(order, chart)| chart_card(library, tab, chart.clone(), *order),
    )
}

/// Nothing matches: clear the filters.
fn empty(library: Library) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
        .style(style! { gap: {u(0.02)}; })
        .children((
            notice("search", t("common", "list-empty")),
            super::text_button(d("clear-filters"), 0.5, true)
                .style(style! { padding: {(u(0.03), u(0.012))}; })
                .on_activate(move || library.clear_filters()),
        ))
        .into_node()
}

fn grid(library: Library, tab: usize) -> Node {
    let wrap = || flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(u(0.01),)}; });
    if tab == 0 {
        let list = local_list(library);
        let count = list.map(|l| Some(l.len() as u64));
        let is_empty = list.map(|l| l.is_empty());
        return flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
            .children((
                filter_row(library, tab, count),
                flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children((
                    fade_scroll().style(style! { position: absolute; inset: 0px; }).children(wrap().children(cards(library, tab, list))),
                    when(is_empty, move || empty(library)),
                )),
            ))
            .into_node();
    }
    let page = online_page(library, tab);
    let list = computed(move |_| match page.get_clone() {
        Load::Ready((charts, _)) => charts.iter().filter(|c| library.passes(c)).cloned().collect(),
        _ => Rc::from([]),
    });
    let count = page.map(|p| p.ready().map(|(_, count)| *count));
    let loading = page.map(|p| matches!(p, Load::Loading));
    let failed = page.map(|p| match p {
        Load::Failed(error) => Some(error),
        _ => None,
    });
    let is_empty = computed(move |_| !loading.get() && failed.get_clone().is_none() && list.get_clone().is_empty());
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
        .children((
            filter_row(library, tab, count),
            flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children((
                fade_scroll()
                    .style(style! { position: absolute; inset: 0px; display: {loading.map(|l| if l { Display::None } else { Display::Flex })}; })
                    .children(
                        flexbox().style(style! { flex-direction: column; width: 100%; }).children((
                            wrap().children(cards(library, tab, list)),
                            when(count.map(|c| c.is_some_and(|c| c > PER_PAGE)), move || {
                                flexbox()
                                    .style(style! { flex-direction: row; justify-content: center; width: 100%; padding: {(u(0.02),)}; })
                                    .children(pager(library, tab, 0.07))
                            }),
                        )),
                    ),
                // While loading: the grid's shape, shimmering.
                flexbox()
                    .style(style! {
                        position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; align-content: flex-start; overflow: hidden;
                        padding: {(u(0.01),)};
                        display: {loading.map(|l| if l { Display::Flex } else { Display::None })};
                    })
                    .children((0..12).map(|_| skeleton_card()).collect::<Vec<_>>()),
                when(is_empty, move || empty(library)),
                keyed(failed, move |failed| match failed {
                    Some(error) => flexbox()
                        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                        .style(style! { gap: {u(0.02)}; })
                        .children((
                            notice("refresh", error.clone()),
                            super::text_button(d("try-again"), 0.5, true)
                                .style(style! { padding: {(u(0.03), u(0.012))}; })
                                .on_activate(move || library.retry.update(|r| *r += 1)),
                        ))
                        .into_node(),
                    None => flexbox().into_node(),
                }),
            )),
        ))
        .into_node()
}

/// A 0.09-unit toolbar square with an icon, and a count badge.
fn tool(texture: &mue_macroquad::paint::shader::SharedTexture, on: impl Into<Prop<bool>>, badge: ReadSignal<usize>, action: impl Fn() + 'static) -> Node {
    let on: Prop<bool> = on.into();
    card()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: {u(0.008)};
            background: {on.map(|on| if on { ink(1.) } else { shade(0.4) })};
        })
        .width(u(0.09))
        .height(u(0.09))
        .on_activate(action)
        .children((
            image(texture.clone())
                .object_fill()
                .width(u(0.065))
                .height(u(0.065))
                .color(on.map(|on| if on { super::on_accent() } else { ink(1.) })),
            when(badge.map(|n| n > 0), move || {
                flexbox()
                    .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                    .style(style! { right: {u(-0.008)}; top: {u(-0.008)}; })
                    .width(u(0.034))
                    .height(u(0.034))
                    .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
                    .children(label(badge.map(|n| Rc::<str>::from(n.to_string())), 0.34))
            }),
        ))
        .into_node()
}

/// A section of the filter panel: a caption over its controls.
fn section(title: Prop<Rc<str>>, content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; })
        .gap(u(0.01))
        .children((super::widgets::caption(title), flexbox().style(style! { flex-direction: column; }).children(content)))
        .into_node()
}

/// A row with a label and a switch.
fn toggle_row(text: Prop<Rc<str>>, on: Signal<bool>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .height(u(0.06))
        .children((label(text, 0.44).style(style! { flex: 1; }), switch(on)))
        .into_node()
}

/// Sort, filters, and display, in one panel under the filter button.
fn filter_panel(library: Library) -> Node {
    let open = library.panel_open;
    let side = library.tab.map(move |tab| library.side(tab));
    let orders = keyed(side, move |&side| {
        let orders = if side == 0 { LOCAL_ORDERS } else { ONLINE_ORDERS };
        flexbox()
            .style(style! { flex-direction: row; flex-wrap: wrap; })
            .gap(u(0.008))
            .children(
                orders
                    .iter()
                    .map(|&order| {
                        let current = library.order[side].map(move |o| o == order);
                        let reversed = library.reversed[side];
                        card()
                            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
                            .style(style! { gap: {u(0.006)}; padding: {(u(0.018), Size::Px(0.))}; })
                            .height(u(0.055))
                            .background(current.map(|on| if on { ink(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.07)) }))
                            .on_activate(move || {
                                if library.order[side].get_untracked() == order {
                                    reversed.toggle();
                                } else {
                                    library.order[side].set(order);
                                    reversed.set(false);
                                }
                                for page in library.pages {
                                    page.set(0);
                                }
                            })
                            .children((
                                label(order.text(), 0.42).color(current.map(|on| if on { super::on_accent() } else { ink(0.85) })),
                                keyed(computed(move |_| current.get().then(|| library.descending(side))), |state| match state {
                                    Some(down) => icon(if *down { "arrow-down" } else { "arrow-up" }, 0.024, super::on_accent()),
                                    None => flexbox().into_node(),
                                }),
                            ))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            )
            .into_node()
    });
    let levels = CLASSES
        .iter()
        .enumerate()
        .map(|(k, class)| chip(*class, library.classes[k], Some(class_color(class))))
        .collect::<Vec<_>>();
    let show = library.show;
    let mut content = Some((orders, levels));
    presence(open, move || {
        let (orders, levels) = content.take().expect("built once");
        flexbox()
            .style(style! { position: absolute; flex-direction: column; border-radius: {u(0.014)}; })
            .style(style! { right: {u(0.03 + 0.11 * 2.)}; top: {u(0.14)}; padding: {(u(0.026), u(0.024))}; gap: {u(0.022)}; })
            .width(u(0.62))
            .background(surface(1.))
            .outline(Size::Px(1.), ink(0.08), Size::Px(-1.))
            .box_shadow(mue_macroquad::BoxShadows::elevation(14.))
            .children((
                section(d("sort"), orders),
                section(t("chart_info", "level-displayed"), flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).gap(u(0.008)).children(levels)),
                section(
                    d("progress"),
                    flexbox().style(style! { flex-direction: column; }).children((
                        toggle_row(d("not-played"), library.not_played),
                        toggle_row(d("no-fc"), library.not_fc),
                        toggle_row(t("common", "favorites"), library.favorites_only),
                    )),
                ),
                section(
                    d("display"),
                    flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).gap(u(0.008)).children((
                        chip(d("show-state"), show.state, None),
                        chip(t("chart_info", "composer"), show.composer, None),
                        chip(t("song", "info-rating"), show.rating, None),
                        chip(t("song", "info-charter"), show.charter, None),
                        chip(d("show-best"), show.best, None),
                        chip(d("quick-levels"), show.quick_levels, None),
                        chip(d("quick-progress"), show.quick_progress, None),
                    )),
                ),
                flexbox().style(style! { flex-direction: row; justify-content: flex-end; }).children(
                    card()
                        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                        .style(style! { gap: {u(0.008)}; padding: {(u(0.02), Size::Px(0.))}; })
                        .height(u(0.055))
                        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)))
                        .on_activate(move || library.clear_filters())
                        .children((icon("close", 0.022, ink(0.85)), label(d("clear-filters"), 0.4))),
                ),
            ))
    })
    .keep_mounted(true)
    .animation(PresenceAnimation::fade().slide(0., 8.))
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.25))
    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
    .into_node()
}

fn toolbar(library: Library) -> Node {
    let icons = icons();
    let search = flexbox()
        .style(style! {
            flex-direction: row; align-items: center;
            border-radius: {u(0.008)};
            background: {shade(0.4)};
        })
        .style(style! { gap: {u(0.012)}; padding: {(u(0.016), Size::Px(0.))}; })
        .width(u(0.6))
        .height(u(0.09))
        .children((
            glyph(&icons.search, 0.055, ink(0.8)),
            input()
                .model(library.query)
                .placeholder(d("search"))
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: #ffffff; })
                .style(style! { font-size: {mue_macroquad::style::FontSize::Vw(4. * 0.5 / 1.362)}; }),
            when(library.query.map(|q| !q.is_empty()), move || {
                card()
                    .on_activate(move || library.query.set(String::new()))
                    .children(glyph(&super::icons().close, 0.05, ink(0.8)))
            }),
        ));
    // Online tabs search once typing pauses for half a second.
    watch(*library.query, move |_| library.typed_at.set(now()));
    let open = library.panel_open;
    let active = computed(move |_| library.active());
    let none = computed(|_| 0);
    flexbox()
        .style(style! { position: absolute; flex-direction: row; })
        .style(style! { right: {u(0.03)}; top: {u(0.035)}; gap: {u(0.02)}; })
        .on_update(move |_: &f32| {
            let typed = library.query.get_clone_untracked();
            if typed != library.searched.get_clone_untracked() && now() - library.typed_at.get_untracked() > 0.5 {
                library.searched.set(typed);
                for page in library.pages {
                    page.set(0);
                }
            }
        })
        .children((
            search,
            tool(&icons.order, open, active, move || open.toggle()),
            tool(&icons.star, library.favorites_only, none, move || library.favorites_only.toggle()),
            tool(&icons.plus, false, none, || super::shell().push(Page::Studio)),
        ))
        .into_node()
}

pub fn view() -> Node {
    let library = Library {
        tab: signal(0usize),
        query: signal(String::new()),
        searched: signal(String::new()),
        typed_at: signal(0.),
        order: [signal(Order::Name), signal(Order::Updated)],
        reversed: [signal(false), signal(false)],
        retry: signal(0),
        panel_open: signal(false),
        favorites_only: signal(false),
        favorites: signal(local_charts().iter().filter(|c| c.id % 3 == 0).map(|c| c.id).collect()),
        classes: std::array::from_fn(|_| signal(false)),
        not_played: signal(false),
        not_fc: signal(false),
        pages: std::array::from_fn(|_| signal(0)),
        totals: std::array::from_fn(|_| signal(0)),
        shown: signal([now(); 5]),
        show: Show {
            state: signal(true),
            composer: signal(true),
            rating: signal(true),
            charter: signal(true),
            best: signal(true),
            quick_levels: signal(true),
            quick_progress: signal(true),
        },
    };
    let selected = library.tab;
    watch(*selected, move |selected| library.restart(selected.get()));
    let s = super::shell();
    watch(*s.stack, move |stack| {
        if stack.get_clone().last() == Some(&Page::Library) {
            library.restart(selected.get_untracked());
        }
    });
    let tabs = vec![
        t("library", "local"),
        t("common", "chart-ranked"),
        t("common", "chart-special"),
        t("common", "chart-unstable"),
        t("library", "popular"),
    ];
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Library, 0, tabs_view(selected, tabs, move |tab| grid(library, tab))),
            block(Page::Library, 1, toolbar(library)),
            block(Page::Library, 1, filter_panel(library)),
        ))
        .into_node()
}
