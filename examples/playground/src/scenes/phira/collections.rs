//! Browsing chart collections, laid out like the library: Phira's tab
//! column (All, Liked, Mine), a search field, a row of orders with the
//! count, and a grid of collection cards that rise in one after another,
//! a page at a time as the list scrolls on.
//!
//! Collections come from the Phira API (`/collection`, sorted by likes,
//! creation, update, or name, and searched by name); each card then loads
//! its collection for the chart count and, without a cover, the covers of
//! its first charts. Likes stay on this device. Mine starts with a card
//! that makes a collection, then yours (stand-ins while signed out).
use super::collection::{self, Summary, art, sheets};
use super::data::{self, Page as ApiPage};
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{card, fade_scroll, icon, notice, segmented, skeleton};
use super::{Page, animate_for, block, bold, cubic_out, glyph, icons, ink, label, now, paper, progress, shade, tabs_view_with_header};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::when,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{FontSize, Size, Styleable, StyleableExt, Transform, TransformOp},
};
use std::rc::Rc;

/// Collections per page.
const PER_PAGE: u64 = 24;
/// The width a card is drawn near, and its width over its height.
const CARD_W: f32 = 308.;
const CARD_ASPECT: f32 = CARD_W / 213.;
/// What lies beside the grid: the tab column, the panel's margin, and the
/// grid's padding.
const BESIDE: f32 = 196.;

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
    /// Your collections kept here, beside those the API counts.
    mine_extra: Signal<u64>,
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
    let owner = current_scope();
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
        net::for_scope(owner, || net::get(&format!("{query}page={}&pageNum={PER_PAGE}", page + 1), move |result: Result<ApiPage<Summary>, String>| {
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
                    let before: Vec<Rc<Summary>> = match (page, state.try_get_clone_untracked().unwrap_or(Load::Loading)) {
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
        }));
    });
    start(query.get_clone_untracked());
    (state, more)
}

/// A small pill on a card's art.
fn pill(content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; pointer-events: none; })
        .style(style! { gap: {Size::Px(3.)}; padding: {(Size::Px(7.), Size::Px(0.))}; })
        .height(Size::Px(19.))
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
        (34. * (1. - e), e)
    });
    let id = summary.id;
    let owner = summary.owner;
    let loaded = collection::detail(id);
    let count = loaded.map(|c| c.ready().map(|c| c.charts.len()));
    // The card follows edits made here.
    let info = {
        let summary = summary.clone();
        computed(move |_| loaded.get_clone().ready().map_or_else(|| summary.clone(), |c| c.info.clone()))
    };
    let face = move |summary: &Rc<Summary>| {
        let summary = summary.clone();
        super::on_art(move || {
        card()
            .style(style! { position: absolute; inset: 0px; overflow: hidden; border-radius: {Size::Px(7.)}; })
            .style(style! { top: {Size::Px(STACK_PEEK)}; })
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
                    .style(style! { left: {Size::Px(9.)}; right: {Size::Px(9.)}; top: {Size::Px(9.)}; })
                    .children((
                        flexbox().opacity(count.map(|c| if c.is_some() { 1. } else { 0. })).style(style! { transition: 200ms ease-out; }).children(pill((
                            icon("layers", 11., paper(0.9)),
                            super::digits(count.map(|c| Rc::<str>::from(c.unwrap_or(0).to_string())), 16.),
                        ))),
                        if summary.public {
                            flexbox().into_node()
                        } else {
                            flexbox().style(style! { margin-left: {Size::Px(4.)}; }).children(pill(icon("lock", 11., paper(0.9)))).into_node()
                        },
                        flexbox().style(style! { flex: 1; }),
                        pill({
                            let summary = summary.clone();
                            let on = computed(move |_| collection::liked(id));
                            (
                                keyed(on, |&on| {
                                    icon(
                                        if on { "heart" } else { "heart-line" },
                                        11.,
                                        if on { Brush::Solid(Color::from_rgba(0xFF, 0x6B, 0x8B, 255)) } else { paper(0.9) },
                                    )
                                }),
                                super::digits(computed(move |_| data::compact(collection::likes(&summary).max(0) as u64)), 16.),
                            )
                        }),
                    )),
                flexbox()
                    .style(style! { position: absolute; flex-direction: column; pointer-events: none; })
                    .style(style! { left: {Size::Px(11.)}; right: {Size::Px(11.)}; bottom: {Size::Px(9.)}; gap: {Size::Px(3.)}; })
                    .children((
                        bold(summary.name.as_str(), 27.).style(style! { text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((
                            collection::owner_avatar(owner, 8.),
                            collection::owner_name(owner, 16.).color(paper(0.75)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }),
                            flexbox().style(style! { flex: 1; }),
                            icon("clock", 11., paper(0.5)),
                            label(data::ago(&summary.updated), 16.).color(paper(0.6)),
                        )),
                    )),
            ))
            .into_node()
        })
    };
    cell(browse)
        .style(style! {
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))]))};
        })
        .children(flexbox().style(style! { position: relative; width: 100%; height: 100%; }).children((sheets(STACK_PEEK), keyed(info, face))))
        .into_node()
}

/// A grid cell: a column's width, the card's shape.
fn cell(browse: Browse) -> FlexboxBuilder {
    flexbox()
        .style(style! { padding: {(Size::Px(8.),)}; flex-shrink: 0; })
        .width(browse.columns.map(|n| Size::Percent(100. / n as f32)))
        .aspect_ratio(Some(CARD_ASPECT))
}

/// How far the stack's sheets show above a card.
const STACK_PEEK: f32 = 16.;

fn skeleton_card(browse: Browse) -> Node {
    cell(browse)
        .children(
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
                .style(style! { margin-top: {Size::Px(STACK_PEEK)}; })
                .radius(Size::Px(7.))
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children((
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; justify-content: space-between; })
                        .style(style! { left: {Size::Px(9.)}; right: {Size::Px(9.)}; top: {Size::Px(9.)}; })
                        .children((skeleton(Some(34.), 19.), skeleton(Some(39.), 19.))),
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: {Size::Px(4.)}; })
                        .style(style! { left: {Size::Px(11.)}; right: {Size::Px(11.)}; bottom: {Size::Px(11.)}; })
                        .children((skeleton(Some(146.), 20.), skeleton(Some(101.), 12.))),
                )),
        )
        .into_node()
}

/// The cards of `list`, rising after `skip` cells before them.
fn cards(browse: Browse, tab: usize, list: ReadSignal<Rc<[Rc<Summary>]>>, skip: usize) -> ChildrenPlan {
    map_keyed(
        list.map(move |list| list.iter().cloned().enumerate().map(|(k, s)| (k + skip, s)).collect::<Rc<[(usize, Rc<Summary>)]>>()),
        |(order, summary)| (*order, summary.id),
        move |(order, summary)| collection_card(browse, tab, summary.clone(), *order),
    )
}

fn wrap() -> FlexboxBuilder {
    flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(Size::Px(6.), Size::Px(6.), Size::Px(22.), Size::Px(6.))}; })
}

fn centered(content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: {Size::Px(11.)}; })
        .children(content)
        .into_node()
}

/// The collections liked here, newest like last.
fn liked_grid(browse: Browse) -> Node {
    let list = computed(move |_| {
        let liked = collection::liked_map().get_clone();
        let mut ids: Vec<i32> = liked.iter().filter(|(_, on)| **on).map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.into_iter().filter(|id| !collection::is_deleted(*id)).filter_map(collection::summary).collect::<Rc<[Rc<Summary>]>>()
    });
    let is_empty = list.map(|l| l.is_empty());
    watch(list.map(|l| l.len()), move |_| browse.totals[1].set(Some(untracked(|| list.get_clone().len() as u64))));
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            fade_scroll().style(style! { position: absolute; inset: 0px; }).children(wrap().children(cards(browse, 1, list, 0))),
            presence(is_empty, || centered(notice("heart-line", t("common", "list-empty"))))
                .animation(PresenceAnimation::fade())
                .style(style! { position: absolute; inset: 0px; }),
        ))
        .into_node()
}

/// All collections, or the player's own (`tab` 2): with those made here
/// first, and while signed out the stand-ins for yours.
fn online_grid(browse: Browse, tab: usize) -> Node {
    let me = data::store().me;
    let owner = me.map(|me| me.map(|me| me.id));
    let (page, more) = online(browse, tab, owner);
    let signed_in = me.map(|me| me.is_some());
    let remote = page.map(|p| p.ready().cloned().unwrap_or_else(|| Rc::from([])));
    let list = computed(move |_| {
        let local: Rc<[Rc<Summary>]> = if tab == 2 { collection::mine(signed_in.get()) } else { Rc::from([]) };
        local
            .iter()
            .cloned()
            .chain(remote.get_clone().iter().filter(|s| !collection::is_deleted(s.id) && !local.iter().any(|l| l.id == s.id)).cloned())
            .collect::<Rc<[Rc<Summary>]>>()
    });
    let loading = computed(move |_| matches!(page.get_clone(), Load::Loading) && (tab != 2 || signed_in.get()));
    let failed = page.map(|p| match p {
        Load::Failed(error) => Some(error),
        _ => None,
    });
    if tab == 2 {
        // The count takes in what is kept here.
        let local = computed(move |_| collection::mine(signed_in.get()).len() as u64);
        browse.mine_extra.set(untracked(|| local.get()));
        watch(local, move |n| browse.mine_extra.set(n.get()));
    }
    let is_empty = computed(move |_| tab != 2 && !loading.get() && failed.get_clone().is_none() && list.get_clone().is_empty());
    let create_open = signal(false);
    let first: Node = if tab == 2 { create_card(browse, create_open) } else { flexbox().into_node() };
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            fade_scroll()
                .style(style! { position: absolute; inset: 0px; })
                .opacity(loading.map(|l| if l { 0. } else { 1. }))
                .on_reach_end(600., move || {
                    let loaded = remote.get_clone_untracked().len() as u64;
                    let has_more = browse.totals[tab].get_untracked().is_some_and(|total| loaded < total);
                    if has_more && !more.get_untracked() {
                        browse.pages[tab].update(|page| *page += 1);
                    }
                })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children((
                    wrap().children((first, cards(browse, tab, list, if tab == 2 { 1 } else { 0 }))),
                    when(more, || {
                        flexbox()
                            .style(style! { flex-direction: row; justify-content: center; width: 100%; padding: {(Size::Px(17.),)}; })
                            .children(spinner().size(mue_components::system::ControlSize::Sm))
                    }),
                ))),
            presence(loading, move || {
                flexbox()
                    .style(style! {
                        position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; align-content: flex-start; overflow: hidden;
                        padding: {(Size::Px(6.),)};
                    })
                    .children((0..6).map(|_| skeleton_card(browse)).collect::<Vec<_>>())
            })
            .animation(PresenceAnimation::fade())
            .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
            .style(style! { position: absolute; inset: 0px; }),
            presence(is_empty, || centered(notice("layers", t("common", "list-empty"))))
                .animation(PresenceAnimation::fade())
                .style(style! { position: absolute; inset: 0px; }),
            keyed(failed, move |failed| match failed {
                Some(error) => centered((
                    notice("refresh", error.clone()),
                    super::text_button(d("try-again"), 22., true)
                        .style(style! { padding: {(Size::Px(17.), Size::Px(7.))}; })
                        .on_activate(move || browse.retry.update(|r| *r += 1)),
                )),
                None => flexbox().into_node(),
            }),
            collection::create_sheet(create_open),
        ))
        .into_node()
}

/// The first cell of your collections: makes a new one.
fn create_card(browse: Browse, open: Signal<bool>) -> Node {
    let motion = computed(move |_| {
        let e = cubic_out(progress(browse.shown.get()[2], 0.7));
        (34. * (1. - e), e)
    });
    cell(browse)
        .style(style! {
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))]))};
        })
        .children(
            card()
                .style(style! { width: 100%; height: 100%; flex-direction: column; align-items: center; justify-content: center; border-radius: {Size::Px(7.)}; })
                .style(style! { margin-top: {Size::Px(STACK_PEEK)}; gap: {Size::Px(9.)}; })
                .background(ink(0.06))
                .on_activate(move || open.set(true))
                .children((
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; })
                        .width(Size::Px(45.))
                        .height(Size::Px(45.))
                        .background(ink(0.08))
                        .children(icon("plus", 20., ink(0.9))),
                    label(d("coll-new"), 22.).color(ink(0.85)),
                )),
        )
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
    let count = computed(move |_| match browse.tab.get() {
        2 => Some(browse.totals[2].get().unwrap_or(0) + browse.mine_extra.get()),
        tab => browse.totals[tab].get(),
    });
    let orders = once_on_top(Page::Collections, move || segmented(ORDERS.iter().map(|&order| (order.text(), order)).collect(), browse.order, 19.));
    // The liked tab keeps its own order.
    let online = browse.tab.map(|tab| tab != 1);
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(13.), Size::Px(10.), Size::Px(2.), Size::Px(13.))}; height: {Size::Px(56.)}; })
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
                16.,
            )
            .color(ink(0.55))
            .opacity(count.map(|c| if c.is_some() { 1. } else { 0. })),
        ))
        .into_node()
}

fn toolbar(browse: Browse) -> Node {
    // Narrower on a narrow window, to stay clear of the page's title.
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let search = flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; background: {shade(0.4)}; })
        .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(9.), Size::Px(0.))}; })
        .width(viewport.map(|v| Size::Px((v.width - 476.).clamp(240., 336.))))
        .height(Size::Px(50.))
        .children((
            glyph(&icons().search, 31., ink(0.8)),
            input()
                .model(browse.query)
                .placeholder(d("search"))
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {ink(1.)}; })
                .style(style! { font-size: {FontSize::Px(16.)}; }),
            when(browse.query.map(|q| !q.is_empty()), move || {
                card().on_activate(move || browse.query.set(String::new())).children(glyph(&icons().close, 28., ink(0.8)))
            }),
        ));
    // Searches once typing pauses for half a second.
    watch(*browse.query, move |_| browse.typed_at.set(now()));
    flexbox()
        .style(style! { position: absolute; flex-direction: row; })
        .style(style! { right: {Size::Px(17.)}; top: {Size::Px(20.)}; gap: {Size::Px(11.)}; })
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
    collection::register_icons();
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
        mine_extra: signal(0),
        columns: {
            let viewport = mue_macroquad::app::viewport::use_viewport();
            computed(move |_| {
                let v = viewport.get();
                // The nearest count, so a narrow window keeps two columns
                // of slightly smaller cards rather than one stretched one.
                ((v.width - BESIDE) / CARD_W).round().max(1.) as usize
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
