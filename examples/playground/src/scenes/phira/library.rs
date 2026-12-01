//! The chart library: Phira's tab column, a four-column grid of chart
//! cards that rise in one after another, the toolbar (search, order,
//! favorites, import), and a pager on the online tabs. A card grows into
//! its song screen.
use super::{
    CHARTS, Page, black, block, cubic_out, glyph, icons, illustration, illustration_art, label,
    level_text, now, pressable, progress, slate, song, tabs_view, text_button, u, white,
    animate_for,
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::{NodeHandle, when},
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp},
};
use std::rc::Rc;

const TABS: [&str; 5] = ["Local", "Ranked", "Special", "Unstable", "Popular"];
/// Charts per page on the online tabs (Phira shows 28; the demo has 16).
const PAGE: usize = 8;

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Name,
    Difficulty,
}

#[derive(Clone, Copy)]
struct Library {
    query: Signal<String>,
    order: Signal<Order>,
    favorites_only: Signal<bool>,
    favorites: Signal<Vec<bool>>,
    page: Signal<usize>,
    /// When each tab's list was last (re)shown, for the cards' entrance.
    shown: Signal<[f32; 5]>,
}

/// The charts on `tab`, filtered and ordered.
fn charts(library: Library, tab: usize) -> ReadSignal<Rc<[usize]>> {
    computed(move |_| {
        let query = library.query.get_clone().to_lowercase();
        let favorites = library.favorites.get_clone();
        let only = library.favorites_only.get();
        let mut list: Vec<usize> = (0..CHARTS.len())
            .filter(|&i| {
                let chart = &CHARTS[i];
                let on_tab = match tab {
                    0 => true,
                    1 => matches!(chart.level.0, "IN" | "AT"),
                    2 => chart.level.0 == "HD",
                    3 => chart.level.0 == "EZ" || i % 5 == 0,
                    _ => chart.score.is_some(),
                };
                let matches = query.is_empty()
                    || chart.name.to_lowercase().contains(&query)
                    || chart.composer.to_lowercase().contains(&query);
                on_tab && matches && (tab != 0 || !only || favorites[i])
            })
            .collect();
        match library.order.get() {
            Order::Name => list.sort_by_key(|&i| CHARTS[i].name),
            Order::Difficulty => list.sort_by(|&a, &b| CHARTS[b].level.1.total_cmp(&CHARTS[a].level.1)),
        }
        if tab == 4 {
            list.sort_by_key(|&i| std::cmp::Reverse(CHARTS[i].score.map_or(0, |s| s.0)));
        }
        if tab != 0 {
            let page = library.page.get();
            list = list.into_iter().skip(page * PAGE).take(PAGE).collect();
        }
        list.into()
    })
}

/// One chart card: the illustration under a darkening gradient, the level
/// badge top right, and the name bottom left.
fn card(library: Library, tab: usize, chart: usize, order: usize) -> Node {
    let handle = NodeHandle::new();
    let info = &CHARTS[chart];
    // Rises 0.06 units and fades in, 40 ms after the card before it.
    let motion = computed(move |_| {
        let start = library.shown.get()[tab] + order as f32 * 0.04;
        let e = cubic_out(progress(start, 0.7));
        (0.06 * (1. - e), e)
    });
    let opened = song::opened_from(chart);
    flexbox()
        .style(style! {
            padding: {(u(0.013),)};
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), u(dy))]))};
        })
        .width(u(1.65 / 4.))
        .height(u(0.3))
        .children(
            pressable()
                .node_handle(handle)
                .style(style! {
                    width: 100%; height: 100%;
                    overflow: hidden;
                    border-radius: {u(0.005)};
                    background: #000000;
                    box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
                    // The card's art is the song screen's while it is open.
                    opacity: {opened.map(|open| if open { 0. } else { 1. })};
                })
                .on_activate(move || {
                    if let Some(rect) = handle.rect() {
                        song::open(chart, rect);
                    }
                })
                .children((
                    flexbox()
                        .style(style! { position: absolute; left: -3%; top: -4%; width: 106%; height: 108%; })
                        .background(illustration(chart))
                        .children(illustration_art(chart)),
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                        .background(linear_gradient(
                            (0.5, 0.),
                            (0.5, 1.),
                            [ColorStop::new(0., Color::new(0., 0., 0., 0.417)), ColorStop::new(1., Color::new(0., 0., 0., 0.783))],
                        )),
                    flexbox()
                        .style(style! { position: absolute; border-radius: {u(0.01)}; background: {slate(0.7)}; })
                        .style(style! { right: {u(0.008)}; top: {u(0.008)}; padding: {(u(0.006), u(0.008))}; })
                        .children(label(level_text(info), 0.487)),
                    label(info.name, 0.562)
                        .style(style! { position: absolute; text-overflow: ellipsis; })
                        .style(style! { left: {u(0.01)}; right: {u(0.01)}; bottom: {u(0.012)}; }),
                )),
        )
        .into_node()
}

fn grid(library: Library, tab: usize) -> Node {
    let list = charts(library, tab);
    let empty = list.map(|list| list.is_empty());
    let online = tab != 0;
    let pages = computed(move |_| {
        let _ = library.query.get_clone();
        CHARTS.len().div_ceil(PAGE)
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
        .children((
            scroll_area()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .options(ScrollOptions { touch: true, scrollbars: false, ..Default::default() })
                .children(
                    flexbox()
                        .style(style! { flex-direction: row; flex-wrap: wrap; padding: {(u(0.01),)}; })
                        .children(map_keyed(
                            list.map(|list| list.iter().copied().enumerate().collect::<Rc<[(usize, usize)]>>()),
                            |(order, chart)| (*order, *chart),
                            move |&(order, chart)| card(library, tab, chart, order),
                        )),
                ),
            when(empty, || {
                label("Nothing here.", 1.).style(style! { position: absolute; left: 0px; top: 40%; width: 100%; text-align: center; })
            }),
            // Online tabs: the pager under the grid.
            when(online, move || {
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; justify-content: center; gap: {u(0.08)}; flex-shrink: 0; })
                    .height(u(0.08))
                    .children((
                        text_button("Back", 0.5, false)
                            .style(style! { padding: {(Size::Px(0.), u(0.024))}; height: {u(0.06)}; })
                            .on_activate(move || {
                                if library.page.get_untracked() > 0 {
                                    library.page.update(|p| *p -= 1);
                                    restart(library, tab);
                                }
                            }),
                        label(rstr!("Page: {} / {}", library.page.get() + 1, pages.get()), 0.5),
                        text_button("Next", 0.5, false)
                            .style(style! { padding: {(Size::Px(0.), u(0.024))}; height: {u(0.06)}; })
                            .on_activate(move || {
                                if library.page.get_untracked() + 1 < pages.get_untracked() {
                                    library.page.update(|p| *p += 1);
                                    restart(library, tab);
                                }
                            }),
                    ))
            }),
        ))
        .into_node()
}

/// Replay the cards' entrance on `tab`.
fn restart(library: Library, tab: usize) {
    library.shown.update(|shown| shown[tab] = now());
    animate_for(0.7 + 0.04 * 16.);
}

/// A 0.09-unit toolbar square with an icon.
fn tool(icon: &mue_macroquad::paint::shader::SharedTexture, on: impl Into<Prop<bool>>, action: impl Fn() + 'static) -> Node {
    let on: Prop<bool> = on.into();
    pressable()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: {u(0.005)};
            background: {on.map(|on| if on { white(1.) } else { black(0.4) })};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .width(u(0.09))
        .height(u(0.09))
        .on_activate(action)
        .children(
            image(icon.clone())
                .object_fill()
                .width(u(0.07))
                .height(u(0.07))
                .color(on.map(|on| {
                    if on { Brush::Solid(Color::from_rgba(255, 193, 7, 255)) } else { white(1.) }
                })),
        )
        .into_node()
}

fn toolbar(library: Library) -> Node {
    let icons = icons();
    // Unlike Phira's dialog, the search is typed in place.
    let search = flexbox()
        .style(style! {
            flex-direction: row; align-items: center; gap: {u(0.01)};
            padding: {(Size::Px(0.), u(0.01))};
            border-radius: {u(0.005)};
            background: {black(0.4)};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .width(u(0.53))
        .height(u(0.09))
        .children((
            glyph(&icons.search, 0.07, white(1.)),
            input()
                .model(library.query)
                .placeholder("Search")
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: #ffffff; })
                .style(style! { font-size: {mue_macroquad::style::FontSize::Vw(4. * 0.6 / 1.362)}; }),
            when(library.query.map(|q| !q.is_empty()), move || {
                pressable()
                    .on_activate(move || library.query.set(String::new()))
                    .children(glyph(&super::icons().close, 0.06, white(0.8)))
            }),
        ));
    let order = library.order;
    flexbox()
        .style(style! { position: absolute; flex-direction: row; gap: {u(0.02)}; })
        .style(style! { right: {u(0.03)}; top: {u(0.04)}; })
        .children((
            search,
            tool(&icons.order, false, move || {
                let next = if order.get_untracked() == Order::Name { Order::Difficulty } else { Order::Name };
                order.set(next);
                toast(format!("Order by: {}", if next == Order::Name { "Name" } else { "Difficulty" }))
                    .duration(Some(1.5))
                    .show();
            }),
            tool(&icons.star, library.favorites_only, move || library.favorites_only.toggle()),
            tool(&icons.plus, false, || {
                super::note("Import a chart file (.zip or .pez)");
            }),
        ))
        .into_node()
}

pub fn view() -> Node {
    let library = Library {
        query: signal(String::new()),
        order: signal(Order::Name),
        favorites_only: signal(false),
        favorites: signal((0..CHARTS.len()).map(|i| i % 3 == 0).collect()),
        page: signal(0),
        shown: signal([now(); 5]),
    };
    let selected = signal(0usize);
    // Each tab's cards rise in when the tab opens; the page restarts at 1.
    watch(*selected, move |selected| {
        library.page.set(0);
        restart(library, selected.get());
    });
    // And when the library page itself opens.
    let s = super::shell();
    watch(*s.stack, move |stack| {
        if stack.get_clone().last() == Some(&Page::Library) {
            restart(library, selected.get_untracked());
        }
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Library, 0, tabs_view(selected, &TABS, move |tab| grid(library, tab))),
            block(Page::Library, 1, toolbar(library)),
        ))
        .into_node()
}
