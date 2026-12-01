//! The chart library: Phira's tab column, a toolbar with search, a sort
//! menu, and favorites, a row of filter chips, and a four-column grid of
//! chart cards that rise in one after another. Online tabs show a shimmer
//! skeleton while they "load". A card grows into its song screen.
use super::data::{CHARTS, Grade, State, class_color, difficulty_color};
use super::widgets::{card, chip, fade_scroll, grade_badge, level_pill, rating, skeleton, state_badge};
use super::{
    Page, animate_for, black, block, bold, cubic_out, glyph, icons, illustration, illustration_art, label,
    now, progress, slate, song, tabs_view, u, white,
};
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
/// How long an online tab "loads".
const LOADING: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    Name,
    Difficulty,
    Rating,
    Recent,
    Best,
}

impl Order {
    const ALL: [Order; 5] = [Order::Name, Order::Difficulty, Order::Rating, Order::Recent, Order::Best];

    fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Difficulty => "Difficulty",
            Self::Rating => "Rating",
            Self::Recent => "Recently played",
            Self::Best => "My best score",
        }
    }
}

#[derive(Clone, Copy)]
struct Library {
    query: Signal<String>,
    order: Signal<Order>,
    descending: Signal<bool>,
    sort_open: Signal<bool>,
    favorites_only: Signal<bool>,
    favorites: Signal<Vec<bool>>,
    classes: [Signal<bool>; 5],
    not_played: Signal<bool>,
    not_fc: Signal<bool>,
    /// When each tab's list was last (re)shown.
    shown: Signal<[f32; 5]>,
}

impl Library {
    fn restart(self, tab: usize) {
        self.shown.update(|shown| shown[tab] = now());
        animate_for(LOADING + 0.7 + 0.04 * 12.);
    }

    fn clear_filters(self) {
        self.query.set(String::new());
        for class in self.classes {
            class.set(false);
        }
        self.not_played.set(false);
        self.not_fc.set(false);
        self.favorites_only.set(false);
    }
}

/// The charts on `tab`, filtered and ordered.
fn charts(library: Library, tab: usize) -> ReadSignal<Rc<[usize]>> {
    computed(move |_| {
        let query = library.query.get_clone().to_lowercase();
        let favorites = library.favorites.get_clone();
        let only = library.favorites_only.get();
        let classes: Vec<bool> = library.classes.iter().map(|c| c.get()).collect();
        let any_class = classes.iter().any(|on| *on);
        let (not_played, not_fc) = (library.not_played.get(), library.not_fc.get());
        let mut list: Vec<usize> = (0..CHARTS.len())
            .filter(|&i| {
                let chart = &CHARTS[i];
                let on_tab = match tab {
                    0 => chart.best.is_some() || i % 3 != 2,
                    1 => chart.state == State::Ranked,
                    2 => chart.state == State::Special,
                    3 => matches!(chart.state, State::Unstable | State::Unreviewed),
                    _ => true,
                };
                let text = query.is_empty()
                    || chart.name.to_lowercase().contains(&query)
                    || chart.composer.to_lowercase().contains(&query)
                    || chart.charter.to_lowercase().contains(&query);
                let class = !any_class || CLASSES.iter().position(|c| *c == chart.class).is_some_and(|k| classes[k]);
                let progress = (!not_played || chart.best.is_none())
                    && (!not_fc || chart.best.is_none_or(|best| !best.full_combo));
                on_tab && text && class && progress && (tab != 0 || !only || favorites[i])
            })
            .collect();
        if tab == 4 {
            list.sort_by_key(|&i| std::cmp::Reverse(CHARTS[i].plays));
        } else {
            let order = library.order.get();
            let key = |i: usize| -> f32 {
                let chart = &CHARTS[i];
                match order {
                    Order::Name => 0.,
                    Order::Difficulty => chart.difficulty,
                    Order::Rating => chart.rating,
                    Order::Recent => -(chart.best.map_or(10_000, |b| b.days) as f32),
                    Order::Best => chart.best.map_or(0, |b| b.score) as f32,
                }
            };
            if order == Order::Name {
                list.sort_by_key(|&i| CHARTS[i].name);
            } else {
                // Highest first unless reversed.
                list.sort_by(|&a, &b| key(b).total_cmp(&key(a)));
            }
            if library.descending.get() {
                list.reverse();
            }
        }
        list.into()
    })
}

/// One chart card.
fn chart_card(library: Library, tab: usize, chart: usize, order: usize) -> Node {
    let handle = NodeHandle::new();
    let info = &CHARTS[chart];
    // Rises 0.06 units and fades in, 40 ms after the card before it, once
    // the tab has "loaded".
    let motion = computed(move |_| {
        let delay = if tab == 0 { 0. } else { LOADING };
        let start = library.shown.get()[tab] + delay + order.min(12) as f32 * 0.04;
        let e = cubic_out(progress(start, 0.7));
        (0.06 * (1. - e), e)
    });
    let opened = song::opened_from(chart);
    let scale = difficulty_color(info.difficulty);
    let popular_rank = (tab == 4 && order < 3).then_some(order);
    let best = info.best;
    let top_left = match popular_rank {
        Some(rank) => {
            let medal = [
                Color::from_rgba(0xFF, 0xD7, 0x00, 255),
                Color::from_rgba(0xC0, 0xC0, 0xC0, 255),
                Color::from_rgba(0xCD, 0x7F, 0x32, 255),
            ][rank];
            bold(Rc::<str>::from(format!("#{}", rank + 1)), 0.55).color(Brush::Solid(medal)).into_node()
        }
        None => state_badge(info.state, 0.34),
    };
    let meta_left = if tab == 4 {
        label(Rc::<str>::from(format!("▶ {}", super::data::compact(info.plays))), 0.34).color(white(0.8)).into_node()
    } else {
        rating(info, 0.34, false)
    };
    let mine = match best {
        Some(best) => flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: {u(0.006)}; flex-shrink: 0; })
            .children((
                grade_badge(Grade::of(best.score, best.full_combo), 0.036),
                label(Rc::<str>::from(format!("{:.2}%", best.accuracy)), 0.34).color(white(0.85)),
            ))
            .into_node(),
        None => flexbox().into_node(),
    };
    flexbox()
        .style(style! {
            padding: {(u(0.013),)};
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), u(dy))]))};
        })
        .width(u(1.65 / 4.))
        .height(u(0.3))
        .children(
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
                        song::open(chart, rect);
                    }
                })
                .children((
                    flexbox()
                        .style(style! { position: absolute; left: -3%; top: -4%; width: 106%; height: 108%; pointer-events: none; })
                        .background(illustration(chart))
                        .children(illustration_art(chart)),
                    // Darker toward the bottom, where the text sits.
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                        .background(linear_gradient(
                            (0.5, 0.),
                            (0.5, 1.),
                            [
                                ColorStop::new(0., Color::new(0., 0., 0., 0.1)),
                                ColorStop::new(0.45, Color::new(0., 0., 0., 0.25)),
                                ColorStop::new(1., Color::new(0., 0., 0., 0.85)),
                            ],
                        )),
                    // The difficulty strip, for scanning a grid by difficulty.
                    flexbox()
                        .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; pointer-events: none; })
                        .width(u(0.006))
                        .background(Brush::Solid(scale)),
                    // Top row: state (or popular rank) and level.
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; align-items: center; justify-content: space-between; pointer-events: none; })
                        .style(style! { left: {u(0.016)}; right: {u(0.012)}; top: {u(0.012)}; })
                        .children((top_left, level_pill(info, 0.36, false))),
                    // Bottom: composer, name, and the meta row.
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: {u(0.002)}; pointer-events: none; })
                        .style(style! { left: {u(0.016)}; right: {u(0.012)}; bottom: {u(0.01)}; })
                        .children((
                            label(info.composer, 0.34).color(white(0.72)).style(style! { text-overflow: ellipsis; }),
                            bold(info.name, 0.52).style(style! { text-overflow: ellipsis; }),
                            flexbox()
                                .style(style! { flex-direction: row; align-items: center; gap: {u(0.008)}; })
                                .children((
                                    meta_left,
                                    label(Rc::<str>::from(format!("by {}", info.charter)), 0.34)
                                        .color(white(0.6))
                                        .style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                                    mine,
                                )),
                        )),
                )),
        )
        .into_node()
}

/// A skeleton card, the shape of a chart card.
fn skeleton_card() -> Node {
    flexbox()
        .style(style! { padding: {(u(0.013),)}; })
        .width(u(1.65 / 4.))
        .height(u(0.3))
        .children(
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; flex-direction: column; justify-content: flex-end; })
                .style(style! { gap: {u(0.008)}; padding: {(u(0.016),)}; })
                .radius(u(0.008))
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children((skeleton(Some(0.14), 0.022), skeleton(Some(0.24), 0.03), skeleton(Some(0.18), 0.022))),
        )
        .into_node()
}

fn filter_row(library: Library, tab: usize, count: ReadSignal<usize>) -> Node {
    let chips = CLASSES
        .iter()
        .enumerate()
        .map(|(k, class)| chip(*class, library.classes[k], Some(class_color(class))))
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; flex-shrink: 0; })
        .style(style! { gap: {u(0.012)}; padding: {(u(0.024), u(0.016), u(0.004), u(0.024))}; })
        .children((
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).style(style! { gap: {u(0.008)}; }).children(chips),
            flexbox().width(u(0.01)),
            chip("Not played", library.not_played, None),
            chip("No FC yet", library.not_fc, None),
            flexbox().style(style! { flex: 1; }),
            label(rstr!("{} charts", count.get()), 0.4).color(white(0.6)),
            when(tab != 4, move || {
                label(rstr!("{} {}", library.order.get().label(), if library.descending.get() { "↑" } else { "↓" }), 0.4)
                    .color(white(0.6))
            }),
        ))
        .into_node()
}

fn grid(library: Library, tab: usize) -> Node {
    let list = charts(library, tab);
    let count = list.map(|list| list.len());
    let empty = list.map(|list| list.is_empty());
    let loading = computed(move |_| tab != 0 && progress(library.shown.get()[tab], LOADING) < 1.);
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
        .children((
            filter_row(library, tab, count),
            flexbox()
                .style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; })
                .children((
                    fade_scroll()
                        .style(style! { position: absolute; inset: 0px; display: {loading.map(|l| if l { Display::None } else { Display::Flex })}; })
                        .children(
                            flexbox()
                                .style(style! { flex-direction: row; flex-wrap: wrap; padding: {(u(0.01),)}; })
                                .children(map_keyed(
                                    list.map(|list| list.iter().copied().enumerate().collect::<Rc<[(usize, usize)]>>()),
                                    |(order, chart)| (*order, *chart),
                                    move |&(order, chart)| chart_card(library, tab, chart, order),
                                )),
                        ),
                    // While loading: the grid's shape, shimmering.
                    flexbox()
                        .style(style! {
                            position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; overflow: hidden;
                            padding: {(u(0.01),)};
                            display: {loading.map(|l| if l { Display::Flex } else { Display::None })};
                        })
                        .children((0..8).map(|_| skeleton_card()).collect::<Vec<_>>()),
                    when(computed(move |_| empty.get() && !loading.get()), move || {
                        flexbox()
                            .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                            .style(style! { gap: {u(0.02)}; })
                            .children((
                                label("No charts match.", 0.7),
                                super::text_button("Clear filters", 0.5, true)
                                    .style(style! { padding: {(u(0.03), u(0.012))}; })
                                    .on_activate(move || library.clear_filters()),
                            ))
                    }),
                )),
        ))
        .into_node()
}

/// A 0.09-unit toolbar square with an icon.
fn tool(icon: &mue_macroquad::paint::shader::SharedTexture, on: impl Into<Prop<bool>>, action: impl Fn() + 'static) -> Node {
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
            image(icon.clone())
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
    let mut rows = Some(
        Order::ALL
            .iter()
            .map(|&order| {
                let current = library.order.map(move |o| o == order);
                card()
                    .style(style! {
                        flex-direction: row; align-items: center; justify-content: space-between;
                        border-radius: {u(0.008)};
                        background: {current.map(|on| if on { black(0.4) } else { black(0.) })};
                    })
                    .style(style! { padding: {(u(0.024), Size::Px(0.))}; })
                    .height(u(0.085))
                    .on_activate(move || {
                        if library.order.get_untracked() == order {
                            library.descending.toggle();
                        } else {
                            library.order.set(order);
                            library.descending.set(false);
                        }
                        open.set(false);
                    })
                    .children((
                        label(order.label(), 0.48),
                        label(
                            rstr!("{}", if current.get() { if library.descending.get() { "↑" } else { "↓" } } else { "" }),
                            0.48,
                        ),
                    ))
                    .into_node()
            })
            .collect::<Vec<_>>(),
    );
    presence(open, move || {
        flexbox()
            .style(style! { position: absolute; flex-direction: column; border-radius: {u(0.01)}; background: {slate(1.)}; })
            .style(style! { right: {u(0.03 + 0.11 * 2.)}; top: {u(0.14)}; padding: {(u(0.008),)}; })
            .width(u(0.42))
            .box_shadow(mue_macroquad::BoxShadows::elevation(10.))
            .children(rows.take().unwrap_or_default())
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
                .placeholder("Search charts, charters, composers…")
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: #ffffff; })
                .style(style! { font-size: {mue_macroquad::style::FontSize::Vw(4. * 0.5 / 1.362)}; }),
            when(library.query.map(|q| !q.is_empty()), move || {
                card()
                    .on_activate(move || library.query.set(String::new()))
                    .children(glyph(&super::icons().close, 0.05, white(0.8)))
            }),
        ));
    let open = library.sort_open;
    flexbox()
        .style(style! { position: absolute; flex-direction: row; })
        .style(style! { right: {u(0.03)}; top: {u(0.035)}; gap: {u(0.02)}; })
        .children((
            search,
            tool(&icons.order, open, move || open.toggle()),
            tool(&icons.star, library.favorites_only, move || library.favorites_only.toggle()),
            tool(&icons.plus, false, || super::note("Import a chart file (.zip or .pez)")),
        ))
        .into_node()
}

pub fn view() -> Node {
    let library = Library {
        query: signal(String::new()),
        order: signal(Order::Name),
        descending: signal(false),
        sort_open: signal(false),
        favorites_only: signal(false),
        favorites: signal((0..CHARTS.len()).map(|i| i % 3 == 0).collect()),
        classes: std::array::from_fn(|_| signal(false)),
        not_played: signal(false),
        not_fc: signal(false),
        shown: signal([now(); 5]),
    };
    let selected = signal(0usize);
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
