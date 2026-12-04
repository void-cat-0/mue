//! Browsing chart collections, laid out like the library: Phira's tab
//! column (All, Liked, Mine), a search field, a row of orders with the
//! count, and a grid of collection cards that rise in one after another,
//! a page at a time as the list scrolls on.
//!
//! Collections come from the Phira API (`/collection`, sorted by likes,
//! creation, update, or name, and searched by name); each card then loads
//! its collection for the chart count and, without a cover, the covers of
//! its first charts. Likes stay on this device.
use super::collection::{self, Summary, art, sheets};
use super::data::{self, Page as ApiPage};
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{avatar, card, fade_scroll, icon, notice, segmented, skeleton};
use super::{Page, animate_for, block, bold, cubic_out, glyph, icons, ink, label, now, paper, progress, shade, tabs_view_with_header, u};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::when,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};
use std::rc::Rc;

/// Collections per page.
const PER_PAGE: u64 = 24;
/// The narrowest a card gets, and its width over its height.
const CARD_W: f32 = 1.65 / 3.;
const CARD_ASPECT: f32 = CARD_W / 0.38;
/// What lies beside the grid: the tab column, the panel's margin, and the
/// grid's padding, in units.
const BESIDE: f32 = 0.3 + 0.03 + 0.02;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    Likes,
    Created,
    Updated,
    Name,
}

impl Order {
    fn text(self) -> Prop<Rc<str>> {
        match self {
            Self::Likes => d("order-likes"),
            Self::Created => d("order-created"),
            Self::Updated => d("order-updated"),
            Self::Name => t("chart_order", "name"),
        }
    }

    fn api(self) -> &'static str {
        match self {
            Self::Likes => "-likes",
            Self::Created => "-created",
            Self::Updated => "-updated",
            Self::Name => "name",
        }
    }
}

const ORDERS: [Order; 4] = [Order::Likes, Order::Created, Order::Updated, Order::Name];

#[derive(Clone, Copy)]
struct Browse {
    tab: Signal<usize>,
    query: Signal<String>,
    /// The query searched for, once typing pauses.
    searched: Signal<String>,
    typed_at: Signal<f32>,
    order: Signal<Order>,
    retry: Signal<u32>,
    /// The page each tab is on (0-based), and how many collections it has.
    pages: [Signal<u64>; 3],
    totals: [Signal<Option<u64>>; 3],
    /// When each tab's cards were last (re)shown, for their rise.
    shown: Signal<[f32; 3]>,
    /// Cards in a row: as many as fit, the cards widening to fill it.
    columns: ReadSignal<usize>,
}

impl Browse {
    fn restart(self, tab: usize) {
        self.shown.update(|shown| shown[tab] = now());
        animate_for(0.7 + 0.04 * 12.);
    }
}

/// The URL-encoded `text`.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

type CollectionPage = Load<Rc<[Rc<Summary>]>>;

/// A tab's collections from the API, a page at a time (All, or Mine with
/// `owner`): the first page again when the order, search, or owner
/// changes, and the next one when `browse.pages[tab]` asks.
fn online(browse: Browse, tab: usize, owner: ReadSignal<Option<i32>>) -> (Signal<CollectionPage>, Signal<bool>) {
    let state: Signal<CollectionPage> = signal(Load::Loading);
    let more = signal(false);
    let query = computed(move |_| {
        if browse.tab.get() != tab {
            return None;
        }
        let owner = match (tab, owner.get()) {
            (2, Some(id)) => format!("&owner={id}"),
            (2, None) => return None,
            _ => String::new(),
        };
        let path = format!("/collection?order={}&search={}{owner}&", browse.order.get().api(), encode(&browse.searched.get_clone()));
        Some((path, browse.retry.get()))
    });
    let current = Rc::new(std::cell::RefCell::new(None::<(String, u32)>));
    // A watch runs on changes only: the first list (All shows at once)
    // starts once the page watch below exists.
    let start = {
        let current = current.clone();
        Rc::new(move |query: Option<(String, u32)>| {
            let Some(query) = query else { return };
            if current.borrow().as_ref() == Some(&query) {
                return;
            }
            *current.borrow_mut() = Some(query);
            state.set(Load::Loading);
            more.set(false);
            if browse.pages[tab].get_untracked() == 0 {
                browse.pages[tab].set(u64::MAX);
            }
            browse.pages[tab].set(0);
        })
    };
    {
        let start = start.clone();
        watch(query, move |query| start(query.get_clone()));
    }
    let fetched = Rc::new(std::cell::Cell::new(None::<u64>));
    watch(*browse.pages[tab], move |page| {
        let page = page.get();
        let Some((query, _)) = current.borrow().clone() else { return };
        if page == u64::MAX || fetched.get() == Some(page) && page > 0 {
            return;
        }
        fetched.set(Some(page));
        if page > 0 {
            more.set(true);
        }
        let current = current.clone();
        let fetched = fetched.clone();
        let asked = query.clone();
        net::get(&format!("{query}page={}&pageNum={PER_PAGE}", page + 1), move |result: Result<ApiPage<Summary>, String>| {
            if current.borrow().as_ref().map(|(q, _)| q) != Some(&asked) {
                return;
            }
            let _ = more.try_set(false);
            match result {
                Ok(fresh) => {
                    let found: Vec<Rc<Summary>> = fresh.results.into_iter().map(Rc::new).collect();
                    for summary in &found {
                        collection::remember(summary.clone());
                    }
                    let _ = browse.totals[tab].try_set(Some(fresh.count));
                    let before: Vec<Rc<Summary>> = match (page, state.get_clone_untracked()) {
                        (0, _) => Vec::new(),
                        (_, Load::Ready(list)) => list.to_vec(),
                        _ => Vec::new(),
                    };
                    let all: Rc<[Rc<Summary>]> = before.into_iter().chain(found).collect();
                    let _ = state.try_set(Load::Ready(all));
                    if page == 0 {
                        browse.restart(tab);
                    }
                }
                Err(error) => {
                    if page == 0 {
                        let _ = state.try_set(Load::Failed(error.into()));
                    } else {
                        fetched.set(None);
                        super::note(error);
                    }
                }
            }
        });
    });
    start(query.get_clone_untracked());
    (state, more)
}

/// A small pill on a card's art.
fn pill(content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; pointer-events: none; })
        .style(style! { gap: {u(0.006)}; padding: {(u(0.012), Size::Px(0.))}; })
        .height(u(0.034))
        .background(super::dim(0.5))
        .children(content)
        .into_node()
}

/// One collection: its art as a stack of sheets, the chart count and
/// likes on it, and its name and owner along the bottom.
fn collection_card(browse: Browse, tab: usize, summary: Rc<Summary>, order: usize) -> Node {
    let motion = computed(move |_| {
        let start = browse.shown.get()[tab] + order.min(12) as f32 * 0.04;
        let e = cubic_out(progress(start, 0.7));
        (0.06 * (1. - e), e)
    });
    let id = summary.id;
    let owner = summary.owner;
    let loaded = collection::detail(id);
    let count = loaded.map(|c| c.ready().map(|c| c.charts.len()));
    let user = data::user(owner);
    let body = super::on_art(move || {
        card()
            .style(style! { position: absolute; inset: 0px; overflow: hidden; border-radius: {u(0.012)}; })
            .style(style! { top: {u(STACK_PEEK)}; })
            .background(Brush::Solid(Color::from_rgba(30, 36, 48, 255)))
            .on_activate(move || collection::open(id))
            .children((
                art(&summary, loaded),
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .background(linear_gradient(
                        (0.5, 0.),
                        (0.5, 1.),
                        [
                            ColorStop::new(0., Color::new(0., 0., 0., 0.2)),
                            ColorStop::new(0.5, Color::new(0., 0., 0., 0.25)),
                            ColorStop::new(1., Color::new(0., 0., 0., 0.88)),
                        ],
                    )),
                // The chart count (once loaded) and the likes.
                flexbox()
                    .style(style! { position: absolute; flex-direction: row; align-items: center; pointer-events: none; })
                    .style(style! { left: {u(0.016)}; right: {u(0.016)}; top: {u(0.016)}; })
                    .children((
                        flexbox().opacity(count.map(|c| if c.is_some() { 1. } else { 0. })).style(style! { transition: 200ms ease-out; }).children(pill((
                            icon("layers", 0.02, paper(0.9)),
                            super::digits(count.map(|c| Rc::<str>::from(c.unwrap_or(0).to_string())), 0.36),
                        ))),
                        flexbox().style(style! { flex: 1; }),
                        pill({
                            let summary = summary.clone();
                            let on = computed(move |_| collection::liked(id));
                            (
                                keyed(on, |&on| {
                                    icon(
                                        if on { "heart" } else { "heart-line" },
                                        0.02,
                                        if on { Brush::Solid(Color::from_rgba(0xFF, 0x6B, 0x8B, 255)) } else { paper(0.9) },
                                    )
                                }),
                                super::digits(computed(move |_| data::compact(collection::likes(&summary).max(0) as u64)), 0.36),
                            )
                        }),
                    )),
                flexbox()
                    .style(style! { position: absolute; flex-direction: column; pointer-events: none; })
                    .style(style! { left: {u(0.02)}; right: {u(0.02)}; bottom: {u(0.016)}; gap: {u(0.006)}; })
                    .children((
                        bold(summary.name.as_str(), 0.6).style(style! { text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.008)).children((
                            keyed(user.map(|u| u.ready().and_then(|u| u.avatar.clone())), |picture| avatar(picture.as_deref().map(Rc::from), 0.014)),
                            super::widgets::player_name(owner, 0.36).color(paper(0.75)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }),
                            flexbox().style(style! { flex: 1; }),
                            icon("clock", 0.02, paper(0.5)),
                            label(data::ago(&summary.updated), 0.36).color(paper(0.6)),
                        )),
                    )),
            ))
            .into_node()
    });
    cell(browse)
        .style(style! {
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), u(dy))]))};
        })
        .children(flexbox().style(style! { position: relative; width: 100%; height: 100%; }).children((sheets(STACK_PEEK), body)))
        .into_node()
}

/// A grid cell: a column's width, the card's shape.
fn cell(browse: Browse) -> FlexboxBuilder {
    flexbox()
        .style(style! { padding: {(u(0.014),)}; flex-shrink: 0; })
        .width(browse.columns.map(|n| Size::Percent(100. / n as f32)))
        .aspect_ratio(Some(CARD_ASPECT))
}

/// How far the stack's sheets show above a card.
const STACK_PEEK: f32 = 0.028;

fn skeleton_card(browse: Browse) -> Node {
    cell(browse)
        .children(
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
                .style(style! { margin-top: {u(STACK_PEEK)}; })
                .radius(u(0.012))
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children((
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; justify-content: space-between; })
                        .style(style! { left: {u(0.016)}; right: {u(0.016)}; top: {u(0.016)}; })
                        .children((skeleton(Some(0.06), 0.034), skeleton(Some(0.07), 0.034))),
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: {u(0.008)}; })
                        .style(style! { left: {u(0.02)}; right: {u(0.02)}; bottom: {u(0.02)}; })
                        .children((skeleton(Some(0.26), 0.036), skeleton(Some(0.18), 0.022))),
                )),
        )
        .into_node()
}

fn cards(browse: Browse, tab: usize, list: ReadSignal<Rc<[Rc<Summary>]>>) -> ChildrenPlan {
    map_keyed(
        list.map(|list| list.iter().cloned().enumerate().collect::<Rc<[(usize, Rc<Summary>)]>>()),
        |(order, summary)| (*order, summary.id),
        move |(order, summary)| collection_card(browse, tab, summary.clone(), *order),
    )
}

fn wrap() -> FlexboxBuilder {
    flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(u(0.01), u(0.01), u(0.04), u(0.01))}; })
}

fn centered(content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: {u(0.02)}; })
        .children(content)
        .into_node()
}

/// The collections liked here, newest like last.
fn liked_grid(browse: Browse) -> Node {
    let list = computed(move |_| {
        let liked = collection::liked_map().get_clone();
        let mut ids: Vec<i32> = liked.iter().filter(|(_, on)| **on).map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.into_iter().filter_map(collection::summary).collect::<Rc<[Rc<Summary>]>>()
    });
    let is_empty = list.map(|l| l.is_empty());
    watch(list.map(|l| l.len()), move |_| browse.totals[1].set(Some(untracked(|| list.get_clone().len() as u64))));
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            fade_scroll().style(style! { position: absolute; inset: 0px; }).children(wrap().children(cards(browse, 1, list))),
            when(is_empty, || centered(notice("heart-line", t("common", "list-empty")))),
        ))
        .into_node()
}

/// All collections, or the player's own (`tab` 2).
fn online_grid(browse: Browse, tab: usize) -> Node {
    let me = data::store().me;
    let owner = me.map(|me| me.map(|me| me.id));
    let (page, more) = online(browse, tab, owner);
    let list = page.map(|p| p.ready().cloned().unwrap_or_else(|| Rc::from([])));
    let loading = page.map(|p| matches!(p, Load::Loading));
    let failed = page.map(|p| match p {
        Load::Failed(error) => Some(error),
        _ => None,
    });
    let signed_out = computed(move |_| tab == 2 && me.get_clone().is_none());
    let is_empty = computed(move |_| !signed_out.get() && !loading.get() && failed.get_clone().is_none() && list.get_clone().is_empty());
    let showing_skeleton = computed(move |_| loading.get() && !signed_out.get());
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            fade_scroll()
                .style(style! { position: absolute; inset: 0px; display: {showing_skeleton.map(|l| if l { Display::None } else { Display::Flex })}; })
                .on_reach_end(600., move || {
                    let loaded = list.get_clone_untracked().len() as u64;
                    let has_more = browse.totals[tab].get_untracked().is_some_and(|total| loaded < total);
                    if has_more && !more.get_untracked() {
                        browse.pages[tab].update(|page| *page += 1);
                    }
                })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children((
                    wrap().children(cards(browse, tab, list)),
                    when(more, || {
                        flexbox()
                            .style(style! { flex-direction: row; justify-content: center; width: 100%; padding: {(u(0.03),)}; })
                            .children(spinner().size(mue_components::system::ControlSize::Sm))
                    }),
                ))),
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; align-content: flex-start; overflow: hidden;
                    padding: {(u(0.01),)};
                    display: {showing_skeleton.map(|l| if l { Display::Flex } else { Display::None })};
                })
                .children((0..6).map(|_| skeleton_card(browse)).collect::<Vec<_>>()),
            when(is_empty, || centered(notice("layers", t("common", "list-empty")))),
            when(signed_out, || {
                centered((
                    icon("user-plus", 0.06, ink(0.5)),
                    super::text_button(t("login", "login"), 0.5, true)
                        .style(style! { padding: {(u(0.04), u(0.014))}; })
                        .on_activate(super::login::open),
                ))
            }),
            keyed(failed, move |failed| match failed {
                Some(error) => centered((
                    notice("refresh", error.clone()),
                    super::text_button(d("try-again"), 0.5, true)
                        .style(style! { padding: {(u(0.03), u(0.012))}; })
                        .on_activate(move || browse.retry.update(|r| *r += 1)),
                )),
                None => flexbox().into_node(),
            }),
        ))
        .into_node()
}

/// `build` once `page` is first on top: a segmented control placed while
/// its page is still hidden keeps a highlight of no width.
fn once_on_top(page: Page, build: impl FnOnce() -> Node + 'static) -> Node {
    let s = super::shell();
    let on_top = computed(move |_| s.stack.get_clone().last() == Some(&page));
    let ever = signal(on_top.get_untracked());
    watch(on_top, move |top| {
        if top.get() {
            ever.set(true);
        }
    });
    let mut build = Some(build);
    flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; })
        .children(keyed(ever, move |&on| match if on { build.take() } else { None } {
            Some(build) => build(),
            None => flexbox().into_node(),
        }))
        .into_node()
}

/// The orders and the count.
fn header(browse: Browse) -> Node {
    let count = computed(move |_| browse.totals[browse.tab.get()].get());
    let orders = once_on_top(Page::Collections, move || segmented(ORDERS.iter().map(|&order| (order.text(), order)).collect(), browse.order, 0.42));
    // The liked tab keeps its own order.
    let online = browse.tab.map(|tab| tab != 1);
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {u(0.008)}; padding: {(u(0.024), u(0.018), u(0.004), u(0.024))}; height: {u(0.1)}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; transition: 200ms ease-out; })
                .opacity(online.map(|on| if on { 1. } else { 0.3 }))
                .pointer_events(online.map(|on| if on { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None }))
                .children(orders),
            flexbox().style(style! { flex: 1; }),
            label(
                tf("demo", "collection-count", move || {
                    let mut args = mue_i18n::FluentArgs::new();
                    args.set("count", count.get().unwrap_or(0) as i64);
                    args
                }),
                0.36,
            )
            .color(ink(0.55))
            .opacity(count.map(|c| if c.is_some() { 1. } else { 0. })),
        ))
        .into_node()
}

fn toolbar(browse: Browse) -> Node {
    let search = flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.008)}; background: {shade(0.4)}; })
        .style(style! { gap: {u(0.012)}; padding: {(u(0.016), Size::Px(0.))}; })
        .width(u(0.6))
        .height(u(0.09))
        .children((
            glyph(&icons().search, 0.055, ink(0.8)),
            input()
                .model(browse.query)
                .placeholder(d("search"))
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {ink(1.)}; })
                .style(style! { font-size: {super::uf(0.08 * 0.5 / 1.362)}; }),
            when(browse.query.map(|q| !q.is_empty()), move || {
                card().on_activate(move || browse.query.set(String::new())).children(glyph(&icons().close, 0.05, ink(0.8)))
            }),
        ));
    // Searches once typing pauses for half a second.
    watch(*browse.query, move |_| browse.typed_at.set(now()));
    flexbox()
        .style(style! { position: absolute; flex-direction: row; })
        .style(style! { right: {u(0.03)}; top: {u(0.035)}; gap: {u(0.02)}; })
        .on_update(move |_: &f32| {
            let typed = browse.query.get_clone_untracked();
            if typed != browse.searched.get_clone_untracked() && now() - browse.typed_at.get_untracked() > 0.5 {
                browse.searched.set(typed);
            }
        })
        .children(search)
        .into_node()
}

pub fn view() -> Node {
    let browse = Browse {
        tab: signal(0usize),
        query: signal(String::new()),
        searched: signal(String::new()),
        typed_at: signal(0.),
        order: signal(Order::Likes),
        retry: signal(0),
        pages: std::array::from_fn(|_| signal(0)),
        totals: std::array::from_fn(|_| signal(None)),
        shown: signal([now(); 3]),
        columns: {
            let viewport = mue_macroquad::app::viewport::use_viewport();
            computed(move |_| {
                let v = viewport.get();
                ((v.width / super::unit_px(v) - BESIDE) / CARD_W).floor().max(1.) as usize
            })
        },
    };
    let selected = browse.tab;
    watch(*selected, move |selected| browse.restart(selected.get()));
    watch(*super::shell().stack, move |stack| {
        if stack.get_clone().last() == Some(&Page::Collections) {
            browse.restart(selected.get_untracked());
        }
    });
    let tabs = vec![d("coll-all"), d("coll-liked"), d("coll-mine")];
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(
                Page::Collections,
                0,
                tabs_view_with_header(selected, tabs, Some(header(browse)), move |tab| match tab {
                    1 => liked_grid(browse),
                    tab => online_grid(browse, tab),
                }),
            ),
            block(Page::Collections, 1, toolbar(browse)),
        ))
        .into_node()
}
