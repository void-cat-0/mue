//! The chart library: Phira's tab column, a toolbar with search, a sort
//! menu, and favorites, a row of filter chips, and a four-column grid of
//! chart cards that rise in one after another.
//!
//! Local holds the demo charts; Ranked, Special, Unstable, and Popular are
//! read from the Phira API a page at a time, with skeleton cards in the
//! cards' exact layout while a page loads. A card grows into its song
//! screen; its left edge shows your clear (AP, FC, or played).
use super::data::{self, Chart, Page as ApiPage, class_color, local_charts};
use super::net::{self, Load};
use super::widgets::{card, chip, clear_strip, cover, fade_scroll, icon, level_pill, notice, rank_badge, rating, skeleton, state_badge};
use super::{Page, animate_for, black, block, bold, cubic_out, glyph, icons, label, now, progress, slate, song, tabs_view, u, white};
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

const TABS: [&str; 5] = ["Local", "Ranked", "Special", "Unstable", "Popular"];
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
    fn label(self) -> &'static str {
        match self {
            Self::Updated => "Updated",
            Self::Name => "Name",
            Self::Difficulty => "Difficulty",
            Self::Rating => "Rating",
            Self::Best => "My best score",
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
    sort_open: Signal<bool>,
    favorites_only: Signal<bool>,
    favorites: Signal<Vec<i32>>,
    classes: [Signal<bool>; 5],
    not_played: Signal<bool>,
    not_fc: Signal<bool>,
    /// The page of each online tab (0-based).
    pages: [Signal<u64>; 5],
    /// When each tab's cards were last (re)shown, for their rise.
    shown: Signal<[f32; 5]>,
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

    /// Whether a chart passes the chips.
    fn passes(self, chart: &Chart) -> bool {
        let classes: Vec<bool> = self.classes.iter().map(|c| c.get()).collect();
        let any_class = classes.iter().any(|on| *on);
        let class_ok = !any_class || CLASSES.iter().position(|c| **c == *chart.class).is_some_and(|k| classes[k]);
        let best = data::best(chart.id);
        class_ok
            && (!self.not_played.get() || best.is_none())
            && (!self.not_fc.get() || best.is_none_or(|b| !b.full_combo))
    }
}

/// The demo charts, filtered and ordered.
fn local_list(library: Library) -> ReadSignal<Rc<[Rc<Chart>]>> {
    computed(move |_| {
        let query = library.query.get_clone().to_lowercase();
        let favorites = library.favorites.get_clone();
        let only = library.favorites_only.get();
        let mut list: Vec<Rc<Chart>> = local_charts()
            .iter()
            .filter(|chart| {
                let text = query.is_empty()
                    || chart.name.to_lowercase().contains(&query)
                    || chart.composer.to_lowercase().contains(&query)
                    || chart.charter.to_lowercase().contains(&query);
                text && (!only || favorites.contains(&chart.id)) && library.passes(chart)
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

/// One online tab's current page, fetched again when its page, order, or
/// search changes.
/// A page of charts and how many there are in all.
type ChartPage = Load<(Rc<[Rc<Chart>]>, u64)>;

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
            let search = library.searched.get_clone();
            let search: String = search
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
    let handle = NodeHandle::new();
    // Rises 0.06 units and fades in, 40 ms after the card before it.
    let motion = computed(move |_| {
        let start = library.shown.get()[tab] + order.min(12) as f32 * 0.04;
        let e = cubic_out(progress(start, 0.7));
        (0.06 * (1. - e), e)
    });
    let opened = song::opened_from(chart.id);
    let id = chart.id;
    let mine = computed(move |_| data::best(id));
    let open_chart = chart.clone();
    frame(
        tab,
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
                    .style(style! { position: absolute; flex-direction: row; align-items: center; justify-content: space-between; pointer-events: none; })
                    .style(style! { left: {u(0.018)}; right: {u(0.012)}; top: {u(0.012)}; })
                    .children((state_badge(chart.state, 0.34), level_pill(&chart, 0.36, false))),
                // Bottom: composer, name, and the meta row.
                flexbox()
                    .style(style! { position: absolute; flex-direction: column; gap: {u(0.002)}; pointer-events: none; })
                    .style(style! { left: {u(0.018)}; right: {u(0.012)}; bottom: {u(0.01)}; })
                    .children((
                        label(chart.composer.clone(), 0.34).color(white(0.72)).style(style! { text-overflow: ellipsis; }),
                        bold(chart.name.clone(), 0.52).style(style! { text-overflow: ellipsis; }),
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; height: {u(0.03)}; })
                            .gap(u(0.008))
                            .children((
                                rating(&chart, 0.34, false),
                                label(Rc::<str>::from(format!("by {}", chart.charter)), 0.34)
                                    .color(white(0.6))
                                    .style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                                keyed(mine, |mine| match mine {
                                    Some(best) => flexbox()
                                        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
                                        .gap(u(0.004))
                                        .children((
                                            rank_badge(best.grade(), 0.034),
                                            label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 0.34).color(white(0.85)),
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
fn frame(_tab: usize, content: impl IntoNode + 'static, motion: ReadSignal<(f32, f32)>) -> Node {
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

fn filter_row(library: Library, tab: usize, count: ReadSignal<Option<u64>>) -> Node {
    let chips = CLASSES
        .iter()
        .enumerate()
        .map(|(k, class)| chip(*class, library.classes[k], Some(class_color(class))))
        .collect::<Vec<_>>();
    let side = library.side(tab);
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; flex-shrink: 0; })
        .style(style! { gap: {u(0.012)}; padding: {(u(0.024), u(0.016), u(0.004), u(0.024))}; })
        .children((
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).style(style! { gap: {u(0.008)}; }).children(chips),
            flexbox().width(u(0.01)),
            chip("Not played", library.not_played, None),
            chip("No FC yet", library.not_fc, None),
            flexbox().style(style! { flex: 1; }),
            label(count.map(|c| Rc::<str>::from(c.map_or(String::new(), |c| format!("{} charts", data::compact(c))))), 0.4).color(white(0.6)),
            when(tab != 4, move || {
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; })
                    .gap(u(0.004))
                    .children((
                        label(library.order[side].map(|o| Rc::<str>::from(o.label())), 0.4).color(white(0.6)),
                        keyed(computed(move |_| library.descending(side)), |&down| icon(if down { "arrow-down" } else { "arrow-up" }, 0.024, white(0.6))),
                    ))
            }),
        ))
        .into_node()
}

fn pager(library: Library, tab: usize, total: ReadSignal<u64>) -> Node {
    let page = library.pages[tab];
    let pages = total.map(|t| t.div_ceil(PER_PAGE).max(1));
    let step = move |delta: i64| {
        move || {
            let next = (page.get_untracked() as i64 + delta).clamp(0, pages.get_untracked() as i64 - 1) as u64;
            page.set(next);
        }
    };
    let arrow = |name: &'static str, enabled: ReadSignal<bool>, action: Box<dyn Fn()>| {
        card()
            .style(style! { align-items: center; justify-content: center; border-radius: 999px; })
            .width(u(0.07))
            .height(u(0.07))
            .background(enabled.map(|on| if on { black(0.4) } else { black(0.15) }))
            .on_activate(action)
            .children(icon(name, 0.03, enabled.map(|on| white(if on { 0.95 } else { 0.3 }))))
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; width: 100%; })
        .style(style! { gap: {u(0.02)}; padding: {(u(0.02),)}; })
        .children((
            arrow("chevron-left", page.map(|p| p > 0), Box::new(step(-1))),
            label(computed(move |_| Rc::<str>::from(format!("{} / {}", page.get() + 1, pages.get()))), 0.45).color(white(0.8)),
            arrow("chevron-right", computed(move |_| page.get() + 1 < pages.get()), Box::new(step(1))),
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

fn grid(library: Library, tab: usize) -> Node {
    let wrap = || flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(u(0.01),)}; });
    if tab == 0 {
        let list = local_list(library);
        let count = list.map(|l| Some(l.len() as u64));
        let empty = list.map(|l| l.is_empty());
        return flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
            .children((
                filter_row(library, tab, count),
                flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children((
                    fade_scroll().style(style! { position: absolute; inset: 0px; }).children(wrap().children(cards(library, tab, list))),
                    when(empty, move || {
                        flexbox()
                            .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                            .style(style! { gap: {u(0.02)}; })
                            .children(super::text_button("Clear filters", 0.5, true).style(style! { padding: {(u(0.03), u(0.012))}; }).on_activate(move || library.clear_filters()))
                    }),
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
    let total = count.map(|c| c.unwrap_or(0));
    let loading = page.map(|p| matches!(p, Load::Loading));
    let failed = page.map(|p| match p {
        Load::Failed(error) => Some(error),
        _ => None,
    });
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
                            when(count.map(|c| c.is_some_and(|c| c > PER_PAGE)), move || pager(library, tab, total)),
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
                keyed(failed, move |failed| match failed {
                    Some(error) => flexbox()
                        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                        .style(style! { gap: {u(0.02)}; })
                        .children((
                            notice("refresh", error.clone()),
                            super::text_button("Try again", 0.5, true)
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

/// A 0.09-unit toolbar square with an icon.
fn tool(texture: &mue_macroquad::paint::shader::SharedTexture, on: impl Into<Prop<bool>>, action: impl Fn() + 'static) -> Node {
    let on: Prop<bool> = on.into();
    card()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: {u(0.008)};
            background: {on.map(|on| if on { white(1.) } else { black(0.4) })};
        })
        .width(u(0.09))
        .height(u(0.09))
        .on_activate(action)
        .children(
            image(texture.clone())
                .object_fill()
                .width(u(0.065))
                .height(u(0.065))
                .color(on.map(|on| if on { Brush::Solid(Color::from_rgba(255, 193, 7, 255)) } else { white(1.) })),
        )
        .into_node()
}

/// The sort menu, a Phira popup under the sort button: pick an order, or
/// pick the current one again to reverse it.
fn sort_menu(library: Library) -> Node {
    let open = library.sort_open;
    let rows = move |side: usize| {
        let orders = if side == 0 { LOCAL_ORDERS } else { ONLINE_ORDERS };
        orders
            .iter()
            .map(|&order| {
                let current = library.order[side].map(move |o| o == order);
                let reversed = library.reversed[side];
                card()
                    .style(style! {
                        flex-direction: row; align-items: center; justify-content: space-between;
                        border-radius: {u(0.008)};
                        background: {current.map(|on| if on { black(0.4) } else { black(0.) })};
                    })
                    .style(style! { padding: {(u(0.024), Size::Px(0.))}; })
                    .height(u(0.085))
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
                        open.set(false);
                    })
                    .children((
                        label(order.label(), 0.48),
                        keyed(computed(move |_| current.get().then(|| library.descending(side))), |state| match state {
                            Some(down) => icon(if *down { "arrow-down" } else { "arrow-up" }, 0.03, white(0.9)),
                            None => flexbox().into_node(),
                        }),
                    ))
                    .into_node()
            })
            .collect::<Vec<_>>()
    };
    let side = library.tab.map(move |tab| library.side(tab));
    presence(open, move || {
        flexbox()
            .style(style! { position: absolute; flex-direction: column; border-radius: {u(0.01)}; background: {slate(1.)}; })
            .style(style! { right: {u(0.03 + 0.11 * 2.)}; top: {u(0.14)}; padding: {(u(0.008),)}; })
            .width(u(0.42))
            .box_shadow(mue_macroquad::BoxShadows::elevation(10.))
            .children(keyed(side, move |&side| flexbox().style(style! { flex-direction: column; }).children(rows(side)).into_node()))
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
            background: {black(0.4)};
        })
        .style(style! { gap: {u(0.012)}; padding: {(u(0.016), Size::Px(0.))}; })
        .width(u(0.6))
        .height(u(0.09))
        .children((
            glyph(&icons.search, 0.055, white(0.8)),
            input()
                .model(library.query)
                .placeholder("Search")
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: #ffffff; })
                .style(style! { font-size: {mue_macroquad::style::FontSize::Vw(4. * 0.5 / 1.362)}; }),
            when(library.query.map(|q| !q.is_empty()), move || {
                card()
                    .on_activate(move || library.query.set(String::new()))
                    .children(glyph(&super::icons().close, 0.05, white(0.8)))
            }),
        ));
    // Online tabs search once typing pauses for half a second.
    watch(*library.query, move |_| library.typed_at.set(now()));
    let open = library.sort_open;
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
            tool(&icons.order, open, move || open.toggle()),
            tool(&icons.star, library.favorites_only, move || library.favorites_only.toggle()),
            tool(&icons.plus, false, || super::shell().push(Page::Studio)),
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
        sort_open: signal(false),
        favorites_only: signal(false),
        favorites: signal(local_charts().iter().filter(|c| c.id % 3 == 0).map(|c| c.id).collect()),
        classes: std::array::from_fn(|_| signal(false)),
        not_played: signal(false),
        not_fc: signal(false),
        pages: std::array::from_fn(|_| signal(0)),
        shown: signal([now(); 5]),
    };
    let selected = library.tab;
    watch(*selected, move |selected| library.restart(selected.get()));
    let s = super::shell();
    watch(*s.stack, move |stack| {
        if stack.get_clone().last() == Some(&Page::Library) {
            library.restart(selected.get_untracked());
        }
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Library, 0, tabs_view(selected, &TABS, move |tab| grid(library, tab))),
            block(Page::Library, 1, toolbar(library)),
            block(Page::Library, 1, sort_menu(library)),
        ))
        .into_node()
}
