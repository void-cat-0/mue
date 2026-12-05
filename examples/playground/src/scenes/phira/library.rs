//! The chart library: Phira's tab column, a toolbar (search, and filters
//! with favorites), a row of quick filters with the count and the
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
use super::widgets::{back_to_top, card, chip, clear_strip, cover, fade_scroll, icon, level_pill, notice, rank_badge, rating, skeleton, state_badge, switch};
use super::{Page, animate_for, block, bold, cubic_out, glyph, icons, ink, label, now, paper, progress, shade, song, surface, tabs_view_with_header};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    math::Rect,
    input::gesture::{DragEvent, GesturePhase},
    node::{NodeHandle, TextEditHandle, when},
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{FontSize, Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};
use std::rc::Rc;

const CLASSES: [&str; 5] = ["EZ", "HD", "IN", "AT", "SP"];
/// Charts per online page: six rows of four.
const PER_PAGE: u64 = 24;
const CARD_H: f32 = 168.;
/// A row's height, its padding in.
pub(super) const ROW_H: f32 = 64.;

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
pub(super) struct Show {
    /// 0 cards in a grid, 1 rows.
    layout: Signal<usize>,
    state: Signal<bool>,
    composer: Signal<bool>,
    rating: Signal<bool>,
    charter: Signal<bool>,
    best: Signal<bool>,
    quick_levels: Signal<bool>,
    quick_progress: Signal<bool>,
}

impl Show {
    /// The composer on the cards and the level chips over them; the rest
    /// is there to turn on.
    pub(super) fn new() -> Self {
        Self {
            layout: signal(0),
            state: signal(false),
            composer: signal(true),
            rating: signal(false),
            charter: signal(false),
            best: signal(false),
            quick_levels: signal(true),
            quick_progress: signal(false),
        }
    }

    /// 0 cards in a grid, 1 rows.
    pub(super) fn layout(self) -> Signal<usize> {
        self.layout
    }

    /// The same, laid out as `layout` (0 cards, 1 rows) whatever the
    /// browser's own layout is: for a view that stays in one.
    pub(super) fn with_layout(self, layout: usize) -> Self {
        Self { layout: signal(layout), ..self }
    }
}

/// A chart browser's search, filters, and display: the library's, and a
/// collection page's.
#[derive(Clone, Copy)]
pub(super) struct Browse {
    pub(super) query: Signal<String>,
    pub(super) classes: [Signal<bool>; 5],
    pub(super) not_played: Signal<bool>,
    pub(super) not_fc: Signal<bool>,
    /// Whether the filter panel is open.
    pub(super) panel_open: Signal<bool>,
    pub(super) show: Show,
}

impl Browse {
    pub(super) fn new() -> Self {
        Self {
            query: signal(String::new()),
            classes: std::array::from_fn(|_| signal(false)),
            not_played: signal(false),
            not_fc: signal(false),
            panel_open: signal(false),
            show: Show::new(),
        }
    }

    /// How many filters are on (besides the search). Tracked.
    pub(super) fn active(self) -> usize {
        self.classes.iter().filter(|c| c.get()).count() + usize::from(self.not_played.get()) + usize::from(self.not_fc.get())
    }

    pub(super) fn clear(self) {
        self.query.set(String::new());
        for class in self.classes {
            class.set(false);
        }
        self.not_played.set(false);
        self.not_fc.set(false);
    }

    /// Whether the search finds a chart. Tracked.
    pub(super) fn finds(self, chart: &Chart) -> bool {
        finds(&self.query.get_clone(), chart)
    }

    /// Whether a chart passes the level and progress filters. Tracked.
    pub(super) fn passes(self, chart: &Chart) -> bool {
        let classes: Vec<bool> = self.classes.iter().map(|c| c.get()).collect();
        let any_class = classes.iter().any(|on| *on);
        let class_ok = !any_class || CLASSES.iter().position(|c| **c == *chart.class).is_some_and(|k| classes[k]);
        let best = data::best(chart.id);
        class_ok && (!self.not_played.get() || best.is_none()) && (!self.not_fc.get() || best.is_none_or(|b| !b.full_combo))
    }
}

#[derive(Clone, Copy)]
struct Library {
    tab: Signal<usize>,
    browse: Browse,
    /// The query the online tabs searched for (the typed one, once typing
    /// pauses).
    searched: Signal<String>,
    typed_at: Signal<f32>,
    /// Each side's order (local, online); none is your own order on Local
    /// and the server's on the online tabs.
    order: [Signal<Option<Order>>; 2],
    /// Whether each side's order runs the other way.
    reversed: [Signal<bool>; 2],
    /// Your own order of the local charts, by id (kept for the session).
    arranged: Signal<Vec<i32>>,
    /// Bumped by Try again.
    retry: Signal<u32>,
    favorites_only: Signal<bool>,
    favorites: Signal<Vec<i32>>,
    /// The page of each online tab (0-based), and how many there are.
    pages: [Signal<u64>; 5],
    totals: [Signal<u64>; 5],
    /// When each tab's cards were last (re)shown, for their rise.
    shown: Signal<[f32; 5]>,
    /// The local charts picked for a batch action (long press a card).
    picked: Signal<Vec<i32>>,
    /// Local charts removed from this device in this session.
    removed: Signal<Vec<i32>>,
    /// The local charts being dragged to a new place in your order.
    drag: Signal<Option<Drag>>,
}

/// A drag in your order: the charts lifted (the picked ones), the card
/// held (drawn under the finger), where on it the finger holds it, its
/// size, and the pointer, in screen px.
#[derive(Clone, PartialEq)]
struct Drag {
    ids: Rc<[i32]>,
    held: Rc<Chart>,
    grab: (f32, f32),
    size: (f32, f32),
    at: (f32, f32),
    /// When it was dropped: the card then settles into its new place.
    dropped: Option<f32>,
}

/// How long a dropped card takes to settle into its place: as long as the
/// others take to move (the grid's move transition).
const SETTLE: f32 = 0.32;

thread_local! {
    /// Each card's cell by tab and chart: where a drag drops, and the card
    /// a song screen closes into after a swipe.
    static CELLS: std::cell::RefCell<Vec<(usize, i32, NodeHandle)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Where chart `id`'s cell on `tab` is now, in window px.
fn cell_rect(tab: usize, id: i32) -> Option<Rect> {
    CELLS.with_borrow(|cells| cells.iter().find(|(t, other, _)| *t == tab && *other == id).and_then(|(_, _, cell)| cell.rect()))
}

/// `list` as a song screen's playlist, closing into the cards on `tab`.
fn playlist(tab: usize, list: ReadSignal<Rc<[Rc<Chart>]>>) -> song::Playlist {
    song::Playlist {
        charts: list.get_clone_untracked(),
        // The card inside the cell's padding.
        locate: Rc::new(move |id| cell_rect(tab, id).map(|r| Rect::new(r.x + 7., r.y + 7., r.w - 14., r.h - 14.))),
    }
}

impl Library {
    fn side(self, tab: usize) -> usize {
        usize::from(tab != 0)
    }

    /// Whether `side`'s list runs high to low (Z to A for names). Tracked.
    fn descending(self, side: usize) -> bool {
        self.order[side].get().is_some_and(|order| order.falls() != self.reversed[side].get())
    }

    /// Choose `order` on `side`: a new one runs its usual way; choosing the
    /// current one again reverses it, and a third time turns it off.
    fn choose(self, side: usize, order: Option<Order>) {
        let reversed = self.reversed[side];
        if order.is_some() && self.order[side].get_untracked() == order {
            if reversed.get_untracked() {
                self.order[side].set(None);
                reversed.set(false);
            } else {
                reversed.set(true);
            }
        } else {
            self.order[side].set(order);
            reversed.set(false);
        }
        for page in self.pages {
            page.set(0);
        }
    }

    fn restart(self, tab: usize) {
        self.shown.update(|shown| shown[tab] = now());
        animate_for(0.7 + 0.04 * 12.);
    }

    /// How many filters are on (besides the search). Tracked.
    fn active(self) -> usize {
        self.browse.active() + usize::from(self.favorites_only.get())
    }

    fn clear_filters(self) {
        self.browse.clear();
        self.searched.set(String::new());
        self.favorites_only.set(false);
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

    /// Drop the dragged charts at `at` (screen px): before the card under
    /// it, or after it past its middle; on no card, after the nearest.
    fn drop_at(self, ids: &[i32], at: (f32, f32)) {
        let shown = local_list(self).get_clone_untracked();
        let cells: Vec<(i32, Rect)> =
            shown.iter().filter(|chart| !ids.contains(&chart.id)).filter_map(|chart| cell_rect(0, chart.id).map(|rect| (chart.id, rect))).collect();
        let distance = |r: &Rect| {
            let (cx, cy) = (r.x + r.w / 2., r.y + r.h / 2.);
            (cx - at.0).powi(2) + ((cy - at.1) * 2.).powi(2)
        };
        let Some((target, rect)) = cells.iter().min_by(|a, b| distance(&a.1).total_cmp(&distance(&b.1))) else { return };
        // Past the card's middle: across in the grid, down in rows.
        let after = if self.browse.show.layout.get_untracked() == 1 { at.1 > rect.y + rect.h / 2. } else { at.0 > rect.x + rect.w / 2. };
        let target = *target;
        self.arranged.update(|arranged| {
            let moved: Vec<i32> = arranged.iter().copied().filter(|id| ids.contains(id)).collect();
            arranged.retain(|id| !ids.contains(id));
            let Some(k) = arranged.iter().position(|id| *id == target) else { return };
            let k = if after { k + 1 } else { k };
            arranged.splice(k..k, moved);
        });
    }

    /// Whether a chart passes the filters.
    fn passes(self, chart: &Chart) -> bool {
        self.browse.passes(chart) && (!self.favorites_only.get() || self.favorites.get_clone().contains(&chart.id))
    }
}

/// The demo charts, filtered and ordered.
fn local_list(library: Library) -> ReadSignal<Rc<[Rc<Chart>]>> {
    computed(move |_| {
        let removed = library.removed.get_clone();
        let mut list: Vec<Rc<Chart>> = local_charts()
            .iter()
            .filter(|chart| !removed.contains(&chart.id))
            .filter(|chart| library.browse.finds(chart) && library.passes(chart))
            .cloned()
            .collect();
        let Some(order) = library.order[0].get() else {
            // Your own order; charts not yet placed keep theirs, after.
            let arranged = library.arranged.get_clone();
            list.sort_by_key(|chart| arranged.iter().position(|id| *id == chart.id).unwrap_or(usize::MAX));
            return list.into();
        };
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

/// One online tab's charts, a page at a time: the first page is fetched
/// again when the order or search changes, and `library.pages[tab]` asks
/// for more (see [`grid`], which bumps it near the end of the list). The
/// second signal is set while a further page loads.
fn online_page(library: Library, tab: usize) -> (Signal<ChartPage>, Signal<bool>) {
    let state: Signal<ChartPage> = signal(Load::Loading);
    let more = signal(false);
    // What the list is of: a change starts again from the first page.
    let query = computed(move |_| {
        if library.tab.get() != tab {
            return None;
        }
        let retry = library.retry.get();
        let path = if tab == 4 {
            "/chart/popular?".to_string()
        } else {
            // No order: the server's own.
            let order = match library.order[1].get() {
                Some(order) if library.descending(1) => format!("order=-{}&", order.api()),
                Some(order) => format!("order={}&", order.api()),
                None => String::new(),
            };
            let search: String = library
                .searched
                .get_clone()
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
                    _ => format!("%{b:02X}"),
                })
                .collect();
            format!("/chart?type={}&{order}search={search}&division=regular&", tab - 1)
        };
        Some((path, retry))
    });
    let current = Rc::new(std::cell::RefCell::new(None::<(String, u32)>));
    {
        let current = current.clone();
        watch(query, move |query| {
            let Some(query) = query.get_clone() else { return };
            if current.borrow().as_ref() == Some(&query) {
                return;
            }
            *current.borrow_mut() = Some(query);
            state.set(Load::Loading);
            more.set(false);
            // A new list: its first page (a changed page also fetches).
            if library.pages[tab].get_untracked() == 0 {
                library.pages[tab].set(u64::MAX);
            }
            library.pages[tab].set(0);
        });
    }
    let fetched = Rc::new(std::cell::Cell::new(None::<u64>));
    let owner = current_scope();
    watch(*library.pages[tab], move |page| {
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
        net::for_scope(owner, || net::get(&format!("{query}page={}&pageNum={PER_PAGE}", page + 1), move |result: Result<ApiPage<data::ApiChart>, String>| {
            // The list changed meanwhile.
            if current.borrow().as_ref().map(|(q, _)| q) != Some(&asked) {
                return;
            }
            let _ = more.try_set(false);
            match result {
                Ok(fresh) => {
                    let charts: Vec<Rc<Chart>> = fresh.results.iter().map(|c| Rc::new(Chart::from_api(c))).collect();
                    data::remember(charts.iter().cloned());
                    let _ = library.totals[tab].try_set(fresh.count);
                    let before: Vec<Rc<Chart>> = match (page, state.try_get_clone_untracked().unwrap_or(Load::Loading)) {
                        (0, _) => Vec::new(),
                        (_, Load::Ready((list, _))) => list.to_vec(),
                        _ => Vec::new(),
                    };
                    let all: Rc<[Rc<Chart>]> = before.into_iter().chain(charts).collect();
                    let _ = state.try_set(Load::Ready((all, fresh.count)));
                    if page == 0 {
                        library.restart(tab);
                    }
                }
                Err(error) => {
                    if page == 0 {
                        let _ = state.try_set(Load::Failed(error.into()));
                    } else {
                        // Try that page again the next time the end comes near.
                        fetched.set(None);
                        super::note_error(error);
                    }
                }
            }
        }));
    });
    (state, more)
}

/// One chart card in a grid cell that rises in after the cards before it.
/// A card of `list` on `tab`; opened, the song screen pages through `list`.
fn chart_card(library: Library, tab: usize, list: ReadSignal<Rc<[Rc<Chart>]>>, chart: Rc<Chart>, order: usize) -> Node {
    // Rises 0.06 units and fades in, 40 ms after the card before it.
    let motion = computed(move |_| {
        let start = library.shown.get()[tab] + order.min(12) as f32 * 0.04;
        let e = cubic_out(progress(start, 0.7));
        (34. * (1. - e), e)
    });
    let pick = (tab == 0).then_some(library);
    let id = chart.id;
    let picked = computed(move |_| pick.is_some_and(|library| library.picked.get_clone().contains(&id)));
    // A picked card shrinks the slightest bit, its corners rounding off
    // with its edge (see pick_mark).
    let shrink = super::Anim::new(0.);
    watch(picked, move |p| shrink.go(if p.get() { 1. } else { 0. }, 0.22));
    let f = computed(move |_| shrink.get());
    // A lifted card follows the pointer, over the others.
    let cell = NodeHandle::new();
    CELLS.with_borrow_mut(|cells| {
        cells.retain(|(t, other, _)| (*t, *other) != (tab, id));
        cells.push((tab, id, cell));
    });
    // A lifted card leaves a faint place behind; the drag layer draws it
    // under the finger.
    let lifted = computed(move |_| library.drag.get_clone().is_some_and(|drag| drag.ids.contains(&id)));
    let motion = computed(move |_| {
        let (dy, alpha) = motion.get();
        (dy, if lifted.get() { alpha * 0.3 } else { alpha })
    });
    frame(
        cell,
        library.browse.show,
        flexbox()
            .style(style! { width: 100%; height: 100%; })
            .transform_list(f.map(|f| {
                let s = 1. - 0.02 * f;
                Transform(vec![TransformOp::Scale(s, s)])
            }))
            .children(super::on_art(move || chart_tile_body(chart, library.browse.show, pick, Some(Rc::new(move |chart, rect| song::open_in(chart, rect, playlist(tab, list))))))),
        motion,
    )
}

/// Where a list's cards are, by chart: the song screen opened from one
/// pages through the list and closes into the card it ends on.
#[derive(Clone, Default)]
pub(super) struct Cards(Rc<std::cell::RefCell<std::collections::HashMap<i32, NodeHandle>>>);

impl Cards {
    /// A handle for chart `id`'s card, to put on the node the card fills.
    pub(super) fn handle(&self, id: i32) -> NodeHandle {
        let handle = NodeHandle::new();
        self.0.borrow_mut().insert(id, handle);
        handle
    }

    /// `charts` for the song screen to page through, finding these cards.
    pub(super) fn playlist(&self, charts: Rc<[Rc<Chart>]>) -> song::Playlist {
        let cards = self.0.clone();
        song::Playlist { charts, locate: Rc::new(move |id| cards.borrow().get(&id).and_then(|h| h.rect())) }
    }
}

/// What a chart card does when tapped, given its chart and where it is;
/// without one it grows into the song screen.
pub(super) type Opener = Rc<dyn Fn(Rc<Chart>, Rect)>;

/// A chart card filling its parent: the cover, the clear strip, state and
/// level at the top, and the name with its credits at the bottom, showing
/// what `show` asks for. Tapping it grows it into the song screen, or
/// does what `open` says (as paging through a list there).
pub(super) fn chart_tile(chart: Rc<Chart>, show: Show, open: Option<Opener>) -> Node {
    super::on_art(move || chart_tile_body(chart, show, None, open))
}

/// The card; with `pick`, holding it picks local charts and taps then
/// pick them.
fn chart_tile_body(chart: Rc<Chart>, show: Show, pick: Option<Library>, open: Option<Opener>) -> Node {
    let handle = NodeHandle::new();
    let opened = song::card_opacity(chart.id);
    let id = chart.id;
    let local = pick.is_some();
    let picking = computed(move |_| pick.is_some_and(|library| library.picking()));
    let picked = computed(move |_| pick.is_some_and(|library| library.picked.get_clone().contains(&id)));
    let mine = computed(move |_| if show.best.get() { data::best(id) } else { None });
    let meta = computed(move |_| show.rating.get() || show.charter.get());
    let open_chart = chart.clone();
    let drag_chart = chart.clone();
    // Picked, the corners round off with the white edge (see pick_mark).
    let round = super::Anim::new(0.);
    watch(picked, move |p| round.go(if p.get() { 1. } else { 0. }, 0.22));
    let rows = show.layout.map(|layout| layout == 1);
    let radius = computed(move |_| Size::Px(if rows.get() { 7. } else { 4. } + 6. * round.get()));
    let face_chart = chart.clone();
    card()
            .node_handle(handle)
            .style(style! {
                width: 100%; height: 100%;
                overflow: hidden;
                border-radius: {radius};
                background: {rows.map(|rows| if rows { Brush::Solid(Color::new(1., 1., 1., 0.05)) } else { Brush::Solid(Color::BLACK) })};
                opacity: {opened};
            })
            .on_activate(move || {
                if let Some(library) = pick.filter(|_| picking.get_untracked()) {
                    library.toggle_pick(id);
                } else if let Some(rect) = handle.rect() {
                    match &open {
                        Some(open) => open(open_chart.clone(), rect),
                        None => song::open(open_chart.clone(), rect),
                    }
                }
            })
            // Holding a card picks it; in your order, the picked cards then
            // follow the finger and drop where it lifts.
            .on_drag(move |event: &DragEvent| {
                let Some(library) = pick.filter(|_| local) else { return };
                let at = (event.position.x, event.position.y);
                match event.phase {
                    GesturePhase::Start => {
                        if !picked.get_untracked() {
                            library.toggle_pick(id);
                        }
                        if library.order[0].get_untracked().is_none()
                            && let Some(rect) = handle.rect()
                        {
                            let ids: Rc<[i32]> = library.picked.get_clone_untracked().into();
                            let grab = (at.0 - rect.x, at.1 - rect.y);
                            library.drag.set(Some(Drag { ids, held: drag_chart.clone(), grab, size: (rect.w, rect.h), at, dropped: None }));
                        }
                    }
                    GesturePhase::Update => {
                        library.drag.update(|drag| {
                            if let Some(drag) = drag {
                                drag.at = at;
                            }
                        });
                    }
                    GesturePhase::End => {
                        if let Some(drag) = library.drag.get_clone_untracked() {
                            if event.translation.length() > 12. {
                                library.drop_at(&drag.ids, at);
                                library.picked.set(Vec::new());
                            }
                            // The card settles into its (new) place, then the
                            // grid shows it again.
                            let dropped = now();
                            library.drag.update(|drag| {
                                if let Some(drag) = drag {
                                    drag.dropped = Some(dropped);
                                }
                            });
                            animate_for(SETTLE);
                            // Unless another drag has started since.
                            mue_macroquad::app::runtime::set_timeout(SETTLE, move || {
                                if library.drag.try_get_clone_untracked().flatten().is_some_and(|drag| drag.dropped == Some(dropped)) {
                                    library.drag.set(None);
                                }
                            });
                        }
                    }
                    GesturePhase::Cancel => library.drag.set(None),
                }
            })
            .children((
                keyed(rows, move |&rows| if rows { row_face(&face_chart, show, mine) } else { card_face(&face_chart, show, picking, mine, meta) }),
                clear_strip(id, 4.),
                pick_mark(picking, picked),
            ))
        .into_node()
}

/// A card's face: the cover, state and level at the top, and the name
/// with its credits at the bottom, showing what `show` asks for.
fn card_face(chart: &Rc<Chart>, show: Show, picking: ReadSignal<bool>, mine: ReadSignal<Option<data::Record>>, meta: ReadSignal<bool>) -> Node {
    let visible = |on: Signal<bool>| on.map(|on| if on { Display::Flex } else { Display::None });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .children((
            cover(chart, false),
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
            // Top row: state and level.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; pointer-events: none; })
                .style(style! { left: {Size::Px(10.)}; right: {Size::Px(7.)}; top: {Size::Px(7.)}; })
                .children((
                    flexbox()
                        .style(style! { display: {visible(show.state)}; transition: 200ms ease-out; })
                        .opacity(picking.map(|p| if p { 0. } else { 1. }))
                        .children(state_badge(chart.state, 15.)),
                    flexbox().style(style! { flex: 1; }),
                    level_pill(chart, 16., false),
                )),
            // Bottom: composer, name, and the meta row (rating, charter,
            // your best). With rating and charter off, the meta row goes
            // and the name sits at the bottom, your best beside it.
            flexbox()
                .style(style! { position: absolute; flex-direction: column; gap: {Size::Px(1.)}; pointer-events: none; })
                .style(style! { left: {Size::Px(10.)}; right: {Size::Px(7.)}; bottom: {Size::Px(6.)}; })
                .children((
                    label(chart.composer.clone(), 16.)
                        .color(paper(0.72))
                        .style(style! { text-overflow: ellipsis; display: {visible(show.composer)}; }),
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((
                        bold(chart.name.clone(), 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-shrink: 0; display: {meta.map(|m| if m { Display::None } else { Display::Flex })}; }).children(best_mark(mine)),
                    )),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; height: {Size::Px(17.)}; })
                        .style(style! { display: {meta.map(|m| if m { Display::Flex } else { Display::None })}; })
                        .gap(Size::Px(4.))
                        .children((
                            flexbox().style(style! { flex-shrink: 0; display: {visible(show.rating)}; }).children(rating(chart, 15., false)),
                            label(Rc::<str>::from(format!("by {}", chart.charter)), 16.)
                                .color(paper(0.6))
                                .style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })
                                .opacity(show.charter.map(|on| if on { 1. } else { 0. })),
                            flexbox().style(style! { flex-shrink: 0; }).children(best_mark(mine)).into_node(),
                        )),
                )),
        ))
        .into_node()
}

/// A row's face: the cover small at the start, the name over the level
/// and credits, then state, rating, and your best as `show` asks. The name
/// and credits give way first, so nothing overlaps on a narrow screen.
fn row_face(chart: &Rc<Chart>, show: Show, mine: ReadSignal<Option<data::Record>>) -> Node {
    let visible = |on: Signal<bool>| on.map(|on| if on { Display::Flex } else { Display::None });
    let credit = |text: Rc<str>, on: Signal<bool>| {
        label(text, 16.).color(ink(0.55)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; display: {visible(on)}; })
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: row; align-items: center; pointer-events: none; })
        .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(5.), Size::Px(11.), Size::Px(5.), Size::Px(9.))}; })
        .children((
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                .width(Size::Px(71.))
                .height(Size::Px(40.))
                .children(cover(chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; min-width: 0px; }).gap(Size::Px(7.)).children((
                    level_pill(chart, 14., false),
                    credit(chart.composer.clone(), show.composer),
                    credit(Rc::from(format!("by {}", chart.charter)), show.charter),
                )),
            )),
            flexbox().style(style! { flex-shrink: 0; display: {visible(show.state)}; }).children(state_badge(chart.state, 15.)),
            flexbox().style(style! { flex-shrink: 0; display: {visible(show.rating)}; }).children(rating(chart, 16., false)),
            flexbox().style(style! { flex-shrink: 0; }).children(best_mark(mine)),
        ))
        .into_node()
}

/// Your best on a card: its grade and accuracy, or nothing.
fn best_mark(mine: ReadSignal<Option<data::Record>>) -> ChildrenPlan {
    keyed(mine, |mine| match mine {
        Some(best) => flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
            .gap(Size::Px(2.))
            .children((
                rank_badge(best.grade(), 19.),
                label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 16.).color(paper(0.85)),
            ))
            .into_node(),
        None => flexbox().into_node(),
    })
}

/// The card being dragged in your order, under the finger, a little
/// larger and lifted with a shadow; with more picked, a count on it.
fn drag_layer(library: Library) -> Node {
    let layer = NodeHandle::new();
    let ghost = keyed(computed(move |_| library.drag.get_clone().map(|drag| (drag.held.clone(), drag.ids.len(), drag.size))), move |held| {
        let Some((chart, count, (w, h))) = held.clone() else { return flexbox().into_node() };
        let id = chart.id;
        // Under the finger; once dropped, easing into the card's place.
        let settled = computed(move |_| library.drag.get_clone().and_then(|drag| drag.dropped).map_or(0., |at| cubic_out(progress(at, SETTLE))));
        let place = computed(move |_| {
            let origin = layer.rect().map_or((0., 0.), |r| (r.x, r.y));
            let Some(drag) = library.drag.get_clone() else { return (0., 0.) };
            let held = (drag.at.0 - drag.grab.0, drag.at.1 - drag.grab.1);
            let home = cell_rect(0, id);
            let (x, y) = match home {
                // The cell's padding (7 px) around the card.
                Some(home) => {
                    let e = settled.get();
                    (held.0 + (home.x + 7. - held.0) * e, held.1 + (home.y + 7. - held.1) * e)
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
            .radius(Size::Px(10.))
            .width(Size::Px(w))
            .height(Size::Px(h))
            .inset_left(place.map(|(x, _)| Size::Px(x)))
            .inset_top(place.map(|(_, y)| Size::Px(y)))
            .transform_list(s.map(|s| Transform(vec![TransformOp::Scale(s, s)])))
            .children((
                chart_tile(chart, library.browse.show, None),
                when(computed(move |_| count > 1), move || {
                    flexbox()
                        .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                        .style(style! { right: {Size::Px(-8.)}; top: {Size::Px(-8.)}; padding: {(Size::Px(8.), Size::Px(0.))}; })
                        .height(Size::Px(26.))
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

/// The grid cell around a card, rising with `motion`.
fn frame(cell: NodeHandle, show: Show, content: impl IntoNode + 'static, motion: ReadSignal<(f32, f32)>) -> Node {
    let (width, height) = cell_size(show);
    flexbox()
        .node_handle(cell)
        .style(style! {
            padding: {(Size::Px(7.),)};
            flex-shrink: 0;
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))]))};
        })
        .width(width)
        .height(height)
        .children(content.into_node())
        .into_node()
}

/// A cell's size: a card's, or a row across the grid.
fn cell_size(show: Show) -> (ReadSignal<Size>, ReadSignal<Size>) {
    let (card, row) = (card_width(), grid_width());
    let width = computed(move |_| if show.layout.get() == 1 { Size::Px(row.get()) } else { card.get() });
    let height = show.layout.map(|layout| Size::Px(if layout == 1 { ROW_H } else { CARD_H }));
    (width, height)
}

/// While picking: every card dims a little and shows a thin ring; a
/// picked card lights up again, its white edge thickens as its corners
/// round off, and the ring fills with a check. All of it eases.
fn pick_mark(picking: ReadSignal<bool>, picked: ReadSignal<bool>) -> Node {
    let on = super::Anim::new(0.);
    let full = super::Anim::new(0.);
    watch(picking, move |p| on.go(if p.get() { 1. } else { 0. }, 0.22));
    watch(picked, move |p| full.go(if p.get() { 1. } else { 0. }, 0.22));
    let shown = computed(move |_| on.get());
    let fill = computed(move |_| full.get());
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .style(style! { border-radius: {fill.map(|f| Size::Px(4. + 6. * f))}; })
        .outline(fill.map(|f| Size::Px(3.5 * f)), paper(0.95), Size::Px(-1.))
        .background(fill.map(move |f| Brush::Solid(Color::new(0., 0., 0., 0.35 * (1. - f)))))
        .opacity(shown)
        .children(
            flexbox()
                .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                .style(style! { left: {Size::Px(8.)}; top: {Size::Px(6.)}; })
                .width(Size::Px(21.))
                .height(Size::Px(21.))
                .background(fill.map(|f| paper(0.95 * f)))
                .outline(Size::Px(1.), paper(0.8), Size::Px(-1.))
                .children(icon("check", 11., fill.map(|f| Brush::Solid(Color::new(0.16, 0.17, 0.2, f))))),
        )
        .into_node()
}

/// The padding around the grid of cards.
const GRID_PAD: f32 = 6.;

/// A card's width: the grid's width split into the column count nearest
/// to cards of the usual width (a quarter of the reference panel), so the
/// row is always filled, with no gap at its end, and a phone's cards are
/// not squeezed four abreast.
fn card_width() -> ReadSignal<Size> {
    let inner = grid_width();
    inner.map(|inner| Size::Px(inner / (inner / 231.).round().max(2.)))
}

/// The grid's inner width: the panel spans the window but its margins
/// (168 px left, 17 px right) and the grid's padding. In px, as a percent
/// would not resolve inside the cards' transition wrappers.
fn grid_width() -> ReadSignal<f32> {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    viewport.map(|v| v.width - 168. - 17. - 2. * GRID_PAD)
}

/// A skeleton card: the card's frame with its badges and lines where the
/// card puts them.
fn skeleton_card(show: Show) -> Node {
    let (width, height) = cell_size(show);
    flexbox()
        .style(style! { padding: {(Size::Px(7.),)}; })
        .width(width)
        .height(height)
        .children(keyed(show.layout, |&layout| {
            if layout == 1 {
                return flexbox()
                    .style(style! { width: 100%; height: 100%; flex-direction: row; align-items: center; })
                    .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(5.), Size::Px(9.), Size::Px(5.), Size::Px(5.))}; })
                    .radius(Size::Px(7.))
                    .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                    .children((skeleton(Some(71.), 40.), flexbox().style(style! { flex-direction: column; gap: {Size::Px(5.)}; }).children((skeleton(Some(150.), 16.), skeleton(Some(96.), 11.)))))
                    .into_node();
            }
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
                .radius(Size::Px(4.))
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children((
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; align-items: center; justify-content: space-between; })
                        .style(style! { left: {Size::Px(10.)}; right: {Size::Px(7.)}; top: {Size::Px(7.)}; })
                        .children((skeleton(Some(42.), 14.), skeleton(Some(48.), 15.))),
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: {Size::Px(3.)}; })
                        .style(style! { left: {Size::Px(10.)}; right: {Size::Px(7.)}; bottom: {Size::Px(8.)}; })
                        .children((skeleton(Some(67.), 11.), skeleton(Some(123.), 18.), skeleton(Some(95.), 11.))),
                ))
                .into_node()
        }))
        .into_node()
}

/// `content` in a box whose width grows from nothing to the content's
/// own width while `on` (and shrinks back), clipping it, so what follows
/// in the row glides along instead of jumping.
fn reveal_x(on: ReadSignal<bool>, height: f32, content: Node) -> Node {
    let p = super::Anim::new(if on.get_untracked() { 1. } else { 0. });
    watch(on, move |on| p.go(if on.get() { 1. } else { 0. }, 0.28));
    let inner = NodeHandle::new();
    let natural = signal(0_f32);
    let shown = computed(move |_| p.get());
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; overflow: hidden; })
        .height(Size::Px(height))
        .width(computed(move |_| Size::Px(natural.get() * shown.get())))
        .opacity(shown)
        .on_update(move |_: &f32| {
            if let Some(rect) = inner.rect()
                && (rect.w - natural.get_untracked()).abs() > 0.5
            {
                natural.set(rect.w);
            }
        })
        .children(
            flexbox()
                .node_handle(inner)
                .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; flex-direction: row; align-items: center; })
                .children(content),
        )
        .into_node()
}

/// The row over the cards: the quick filters with the count, or, while
/// picking charts, the batch actions. It collapses when it has nothing to
/// show, and the two cross-fade as picking starts and ends.
fn filter_row(library: Library, count: ReadSignal<Option<u64>>, actions: Batch) -> Node {
    let show = library.browse.show;
    let picking = computed(move |_| library.tab.get() == 0 && library.picking());
    let quick = computed(move |_| show.quick_levels.get() || show.quick_progress.get());
    let open = super::Anim::new(if quick.get_untracked() { 1. } else { 0. });
    let mode = super::Anim::new(0.);
    watch(computed(move |_| quick.get() || picking.get()), move |any| open.go(if any.get() { 1. } else { 0. }, 0.3));
    watch(picking, move |p| mode.go(if p.get() { 1. } else { 0. }, 0.26));
    let height = computed(move |_| open.get());
    let to_bar = computed(move |_| mode.get());
    let filters = flexbox()
        .style(style! { position: absolute; left: 0px; right: 0px; top: 0px; flex-direction: column; justify-content: center; })
        .style(style! { padding-left: {Size::Px(13.)}; padding-right: {Size::Px(13.)}; padding-top: {Size::Px(9.)}; })
        .height(Size::Px(56.))
        .opacity(to_bar.map(|m| 1. - m))
        .transform_list(to_bar.map(|m| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(-17. * m))])))
        .style(style! { pointer-events: {picking.map(|p| if p { mue_macroquad::input::hit_test::PointerEvents::None } else { mue_macroquad::input::hit_test::PointerEvents::BoxNone })}; })
        .children(quick_filters(library.browse, count));
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; overflow: hidden; width: 100%; })
        .height(height.map(|h| Size::Px(56. * h)))
        .children((filters, batch_bar(library, picking, to_bar, actions)))
        .into_node()
}

/// The dialogs a batch action opens.
#[derive(Clone, Copy)]
struct Batch {
    tags: Signal<bool>,
    collection: Signal<bool>,
    delete: Signal<bool>,
}

/// While picking: how many are picked, Select all, and the batch actions.
fn batch_bar(library: Library, picking: ReadSignal<bool>, to_bar: ReadSignal<f32>, actions: Batch) -> Node {
    let count = computed(move |_| library.picked.get_clone().len());
    let button = |name: &'static str, text: Prop<Rc<str>>, tint: Option<Color>, run: Box<dyn Fn()>| {
        let ink_color = tint.map_or(ink(0.92), Brush::Solid);
        card()
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
            .style(style! { gap: {Size::Px(4.)}; padding-left: {Size::Px(9.)}; padding-right: {Size::Px(10.)}; })
            .height(Size::Px(31.))
            .background(tint.map_or(Brush::Solid(Color::new(1., 1., 1., 0.07)), |c| Brush::Solid(Color { a: 0.16, ..c })))
            .on_activate(move || run())
            .children((icon(name, 13., ink_color.clone()), label(text, 19.).color(ink_color)))
            .into_node()
    };
    let red = Color::from_rgba(0xFF, 0x7A, 0x7A, 255);
    // The actions come in one after another from the right as picking
    // starts, and leave the same way.
    let changed = signal(-10_f32);
    watch(picking, move |_| {
        changed.set(super::now());
        animate_for(0.6);
    });
    let stagger = move |index: usize, node: Node| -> Node {
        let p = computed(move |_| {
            let e = super::cubic_out(progress(changed.get() + index as f32 * 0.03, 0.24));
            if picking.get() { e } else { 1. - e }
        });
        flexbox()
            .style(style! { flex-direction: row; flex-shrink: 0; })
            .opacity(p)
            .transform_list(p.map(|p| Transform(vec![TransformOp::Translate(Size::Px(17. * (1. - p)), Size::Px(0.))])))
            .children(node)
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; left: 0px; right: 0px; top: 0px; flex-direction: row; align-items: center; })
        .style(style! { padding-left: {Size::Px(9.)}; padding-right: {Size::Px(13.)}; padding-top: {Size::Px(9.)}; gap: {Size::Px(6.)}; })
        .height(Size::Px(56.))
        .opacity(to_bar)
        .transform_list(to_bar.map(|m| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(17. * (1. - m)))])))
        .style(style! { pointer-events: {picking.map(|p| if p { mue_macroquad::input::hit_test::PointerEvents::BoxNone } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
        .children((
            card()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
                .width(Size::Px(31.))
                .height(Size::Px(31.))
                .on_activate(move || library.picked.set(Vec::new()))
                .children(icon("close", 15., ink(0.9))),
            super::digits(count.map(|n| Rc::<str>::from(n.max(1).to_string())), 22.),
            label(d("picked"), 19.).color(ink(0.65)),
            flexbox().style(style! { flex: 1; }),
            stagger(0, button("check", d("pick-all"), None, Box::new(move || {
                let all: Vec<i32> = untracked(|| local_list(library).get_clone()).iter().map(|c| c.id).collect();
                library.picked.set(all);
            }))),
            stagger(1, button("star", t("common", "favorites"), None, Box::new(move || {
                let picked = library.picked.get_clone_untracked();
                library.favorites.update(|favorites| {
                    let all_in = picked.iter().all(|id| favorites.contains(id));
                    favorites.retain(|id| !picked.contains(id));
                    if !all_in {
                        favorites.extend(picked.iter().copied());
                    }
                });
                library.picked.set(Vec::new());
            }))),
            stagger(2, button("plus", d("pick-tags"), None, Box::new(move || actions.tags.set(true)))),
            stagger(3, button("music", d("pick-collection"), None, Box::new(move || actions.collection.set(true)))),
            stagger(4, button("upload", t("respack", "export"), None, Box::new(move || {
                let n = library.picked.get_clone_untracked().len();
                super::note_done(format!("{} · {n}", super::i18n::now("respack", "export")));
                library.picked.set(Vec::new());
            }))),
            stagger(5, button("close", d("pick-delete-short"), Some(red), Box::new(move || actions.delete.set(true)))),
        ))
        .into_node()
}

/// The batch dialogs: tags to add to every picked chart, a collection to
/// add them to, and deleting them from this device.
fn batch_dialogs(library: Library, actions: Batch) -> Node {
    let tags = signal(Vec::<Rc<str>>::new());
    let tag_dialog = super::widgets::modal(*actions.tags, 504., "plus", d("pick-tags"), move || actions.tags.set(false), move || {
        flexbox()
            .style(style! { flex-direction: column; })
            .gap(Size::Px(11.))
            .children((
                tags_input(tags)
                    .placeholder(t("tags", "edit"))
                    .max(12)
                    .size(mue_components::system::ControlSize::Lg)
                    .style(style! { border-color: {ink(0.12)}; background: {super::shade(0.35)}; color: {ink(1.)}; border-radius: {Size::Px(7.)}; min-height: {Size::Px(48.)}; }),
                super::widgets::primary(d("pick-tags-apply"), tags.map(|t| !t.is_empty()), computed(|_| false), move || {
                    let added = tags.get_clone_untracked();
                    let picked = library.picked.get_clone_untracked();
                    for chart in local_charts().iter().filter(|c| picked.contains(&c.id)) {
                        let mut edited = (**chart).clone();
                        let mut all: Vec<Rc<str>> = edited.tags.to_vec();
                        for tag in &added {
                            if !all.contains(tag) {
                                all.push(tag.clone());
                            }
                        }
                        edited.tags = all.into();
                        data::edit(Rc::new(edited));
                    }
                    super::note_done(super::i18n::now("song", "edit-saved"));
                    tags.set(Vec::new());
                    actions.tags.set(false);
                    library.picked.set(Vec::new());
                }),
            ))
            .into_node()
    });
    // Collections are mocked: Phira keeps them online.
    const MINE: [(&str, u32); 3] = [("Late-night stream", 14), ("Ranked practice", 32), ("Sightread queue", 7)];
    let collection_dialog = super::widgets::modal(*actions.collection, 448., "music", d("pick-collection"), move || actions.collection.set(false), move || {
        flexbox()
            .style(style! { flex-direction: column; })
            .gap(Size::Px(4.))
            .children(
                MINE.iter()
                    .map(|&(name, n)| {
                        card()
                            .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; })
                            .style(style! { gap: {Size::Px(9.)}; padding-left: {Size::Px(11.)}; padding-right: {Size::Px(11.)}; })
                            .height(Size::Px(48.))
                            .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                            .on_activate(move || {
                                let added = library.picked.get_clone_untracked().len();
                                super::note_done(format!("{name} · +{added}"));
                                actions.collection.set(false);
                                library.picked.set(Vec::new());
                            })
                            .children((
                                icon("music", 16., ink(0.7)),
                                label(name, 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                                super::digits(Rc::<str>::from(n.to_string()), 18.).color(ink(0.5)),
                            ))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            )
            .into_node()
    });
    let count = computed(move |_| library.picked.get_clone().len() as i64);
    let delete_dialog = super::widgets::modal(*actions.delete, 448., "alert", d("pick-delete-title"), move || actions.delete.set(false), move || {
        flexbox()
            .style(style! { flex-direction: column; })
            .gap(Size::Px(13.))
            .children((
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; })
                    .gap(Size::Px(7.))
                    .children((glyph(&super::icons().warn, 17., ink(0.7)), label(d("pick-delete-note"), 19.).color(ink(0.75)))),
                super::widgets::danger(
                    "close",
                    tf("demo", "pick-delete", move || {
                        let mut args = mue_i18n::FluentArgs::new();
                        args.set("count", count.get());
                        args
                    }),
                    true,
                    move || {
                        let picked = library.picked.get_clone_untracked();
                        library.removed.update(|removed| removed.extend(picked));
                        actions.delete.set(false);
                        library.picked.set(Vec::new());
                    },
                ),
            ))
            .into_node()
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((tag_dialog, collection_dialog, delete_dialog))
        .into_node()
}

fn cards(library: Library, tab: usize, list: ReadSignal<Rc<[Rc<Chart>]>>) -> ChildrenPlan {
    map_keyed(
        list.map(|list| list.iter().cloned().enumerate().collect::<Rc<[(usize, Rc<Chart>)]>>()),
        |(order, chart)| (*order, chart.id),
        move |(order, chart)| chart_card(library, tab, list, chart.clone(), *order),
    )
}

/// The local cards: those a filter or a deletion takes away fade out
/// while the rest slide into their new places.
fn local_cards(library: Library, list: ReadSignal<Rc<[Rc<Chart>]>>) -> Node {
    transition_group(
        list.map(|list| list.iter().cloned().enumerate().collect::<Rc<[(usize, Rc<Chart>)]>>()),
        |(_, chart)| chart.id,
        move |(order, chart)| chart_card(library, 0, list, chart.clone(), *order),
    )
    .animation(PresenceAnimation::fade().scale(0.92))
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
    .move_transition(mue_macroquad::motion::transition::Transition::ease_out(0.32))
    .animate_height(false)
    .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(Size::Px(GRID_PAD),)}; })
    .into_node()
}

/// Nothing matches: clear the filters.
fn empty(library: Library) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
        .style(style! { gap: {Size::Px(11.)}; })
        .children((
            notice("search", t("common", "list-empty")),
            super::text_button(d("clear-filters"), 22., true)
                .style(style! { padding: {(Size::Px(17.), Size::Px(7.))}; })
                .on_activate(move || library.clear_filters()),
        ))
        .into_node()
}

fn grid(library: Library, tab: usize) -> Node {
    let scroll = ScrollAreaHandle::new();
    let wrap = || flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(Size::Px(GRID_PAD),)}; });
    if tab == 0 {
        let list = local_list(library);
        let is_empty = list.map(|l| l.is_empty());
        return flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
            .children((
                flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children((
                    fade_scroll()
                        .handle(scroll.clone())
                        .node_handle(super::tour::spot("library.grid"))
                        .style(style! { position: absolute; inset: 0px; })
                        .children(local_cards(library, list)),
                    when(is_empty, move || empty(library)),
                    back_to_top(scroll),
                )),
            ))
            .into_node();
    }
    let (page, more) = online_page(library, tab);
    let list = computed(move |_| match page.get_clone() {
        Load::Ready((charts, _)) => charts.iter().filter(|c| library.passes(c)).cloned().collect(),
        _ => Rc::from([]),
    });
    let count = page.map(|p| p.ready().map(|(_, count)| *count));
    let loaded = page.map(|p| p.ready().map_or(0, |(charts, _)| charts.len() as u64));
    let loading = page.map(|p| matches!(p, Load::Loading));
    let failed = page.map(|p| match p {
        Load::Failed(error) => Some(error),
        _ => None,
    });
    let is_empty = computed(move |_| !loading.get() && failed.get_clone().is_none() && list.get_clone().is_empty());
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
        .children((
            flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children((
                fade_scroll()
                    .handle(scroll.clone())
                    .style(style! { position: absolute; inset: 0px; display: {loading.map(|l| if l { Display::None } else { Display::Flex })}; })
                    // Near the end, the next page: the list scrolls on
                    // instead of being paged.
                    .on_reach_end(600., move || {
                        let has_more = count.get_untracked().is_some_and(|total| loaded.get_untracked() < total);
                        if has_more && !more.get_untracked() {
                            library.pages[tab].update(|page| *page += 1);
                        }
                    })
                    .children(
                        flexbox().style(style! { flex-direction: column; width: 100%; }).children((
                            wrap().children(cards(library, tab, list)),
                            when(more, || {
                                flexbox()
                                    .style(style! { flex-direction: row; justify-content: center; width: 100%; padding: {(Size::Px(17.),)}; })
                                    .children(spinner().size(mue_components::system::ControlSize::Sm))
                            }),
                        )),
                    ),
                // While loading: the grid's shape, shimmering.
                flexbox()
                    .style(style! {
                        position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; align-content: flex-start; overflow: hidden;
                        padding: {(Size::Px(GRID_PAD),)};
                        display: {loading.map(|l| if l { Display::Flex } else { Display::None })};
                    })
                    .children((0..12).map(|_| skeleton_card(library.browse.show)).collect::<Vec<_>>()),
                when(is_empty, move || empty(library)),
                back_to_top(scroll),
                keyed(failed, move |failed| match failed {
                    Some(error) => flexbox()
                        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                        .style(style! { gap: {Size::Px(11.)}; })
                        .children((
                            notice("refresh", error.clone()),
                            super::text_button(d("try-again"), 22., true)
                                .style(style! { padding: {(Size::Px(17.), Size::Px(7.))}; })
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
fn tool(texture: &mue_macroquad::paint::shader::SharedTexture, on: impl Into<Prop<bool>>, badge: ReadSignal<usize>, action: Option<Box<dyn Fn()>>) -> Node {
    let on: Prop<bool> = on.into();
    card()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: {Size::Px(4.)};
            background: {on.map(|on| if on { ink(1.) } else { shade(0.4) })};
        })
        .width(Size::Px(50.))
        .height(Size::Px(50.))
        .on_activate(move || if let Some(action) = &action { action() })
        .children((
            image(texture.clone())
                .object_fill()
                .width(Size::Px(36.))
                .height(Size::Px(36.))
                .color(on.map(|on| if on { super::on_accent() } else { ink(1.) })),
            when(badge.map(|n| n > 0), move || {
                flexbox()
                    .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                    .style(style! { right: {Size::Px(-4.)}; top: {Size::Px(-4.)}; })
                    .width(Size::Px(19.))
                    .height(Size::Px(19.))
                    .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
                    .children(label(badge.map(|n| Rc::<str>::from(n.to_string())), 15.))
            }),
        ))
        .into_node()
}

/// A section of the filter panel: a caption over its controls.
fn section(title: Prop<Rc<str>>, content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; })
        .gap(Size::Px(6.))
        .children((super::widgets::caption(title), flexbox().style(style! { flex-direction: column; }).children(content)))
        .into_node()
}

/// A row with a label and a switch.
fn toggle_row(text: Prop<Rc<str>>, on: Signal<bool>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .height(Size::Px(34.))
        .children((label(text, 19.).style(style! { flex: 1; }), switch(on)))
        .into_node()
}

/// Sort, filters, and display, in one panel under the filter button.
fn filter_panel(library: Library) -> Node {
    let side = library.tab.map(move |tab| library.side(tab));
    // Your own order comes first on Local; on any side, the chosen order
    // turns off on its third tap.
    let orders = keyed(side, move |&side| {
        let mut pills: Vec<(Prop<Rc<str>>, Option<Order>)> = Vec::new();
        if side == 0 {
            pills.push((d("order-mine"), None));
        }
        let orders = if side == 0 { LOCAL_ORDERS } else { ONLINE_ORDERS };
        pills.extend(orders.iter().map(|&order| (order.text(), Some(order))));
        order_pills(
            pills
                .into_iter()
                .map(|(text, order)| {
                    let current = library.order[side].map(move |o| o == order);
                    let down = computed(move |_| (current.get() && order.is_some()).then(|| library.descending(side)));
                    order_pill(text, current, down, move || library.choose(side, order))
                })
                .collect(),
        )
    });
    filter_sections(library.browse, orders, vec![toggle_row(t("common", "favorites"), library.favorites_only)], move || library.clear_filters())
}

fn toolbar(library: Library) -> Node {
    // Online tabs search once typing pauses for half a second.
    watch(*library.browse.query, move |_| library.typed_at.set(now()));
    let active = computed(move |_| library.active());
    flexbox()
        .node_handle(super::tour::spot("library.tools"))
        .style(style! { position: absolute; flex-direction: row; })
        .style(style! { right: {Size::Px(17.)}; top: {Size::Px(20.)}; gap: {Size::Px(11.)}; })
        .on_update(move |_: &f32| {
            let typed = library.browse.query.get_clone_untracked();
            if typed != library.searched.get_clone_untracked() && now() - library.typed_at.get_untracked() > 0.5 {
                library.searched.set(typed);
                for page in library.pages {
                    page.set(0);
                }
            }
        })
        .children((
            search_field(library.browse.query, 61.),
            // Sorting and filters (favorites among them) in one menu.
            filter_button(library.browse.panel_open, active, move || filter_panel(library)),
        ))
        .into_node()
}

// The browser's parts, shared with a collection's page.

/// Whether `query` is in a chart's name, composer, or charter, case
/// ignored; an empty one finds every chart.
pub(super) fn finds(query: &str, chart: &Chart) -> bool {
    let query = query.to_lowercase();
    query.is_empty()
        || chart.name.to_lowercase().contains(&query)
        || chart.composer.to_lowercase().contains(&query)
        || chart.charter.to_lowercase().contains(&query)
}

/// The search box at the top right. On a narrow window it folds into a
/// search button that opens the field over the page's title, up to
/// `beside` px (the tools right of it); it folds back when emptied and
/// left, on Back, or when the page changes.
pub(super) fn search_field(query: Signal<String>, beside: f32) -> Node {
    use mue_macroquad::input::{back::use_back_handler, pointer::use_pointer_down_observer};
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let narrow = viewport.map(|v| v.width < super::widgets::NARROW);
    let open = Signal::new(false);
    let covering = computed(move |_| narrow.get() && open.get());
    let unfolded = computed(move |_| !narrow.get() || open.get());
    let field = NodeHandle::new();
    let text = TextEditHandle::new();
    let s = super::shell();
    watch(covering, move |on| s.title_covered.set(on.get()));
    watch(computed(move |_| (s.stack.get_clone(), s.song.get())), move |_| open.set(false));
    use_back_handler(covering, move || {
        query.set(String::new());
        open.set(false);
    });
    // Pressing anywhere else folds an empty field.
    use_pointer_down_observer(move |_, path| {
        let inside = field.get_untracked().is_some_and(|node| path.iter().any(|hit| node.contains(*hit)));
        if !inside && query.get_clone_untracked().is_empty() {
            open.set(false);
        }
    });
    // The page title starts 73 px in; the tools sit 17 px from the edge.
    let width = computed(move |_| match (narrow.get(), open.get()) {
        (false, _) => 336.,
        (true, false) => 50.,
        (true, true) => (viewport.get().width - 73. - 17. - beside).max(50.),
    });
    flexbox()
        .node_handle(field)
        .style(style! {
            flex-direction: row; align-items: center; flex-shrink: 0; overflow: hidden;
            border-radius: {Size::Px(4.)};
            transition: 250ms ease-out;
        })
        .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(9.), Size::Px(0.))}; })
        // Solid while open over the title, so the title does not show through.
        .background(covering.map(|on| if on { surface(1.) } else { shade(0.4) }))
        .width(width.map(|w| Size::Px(w)))
        .height(Size::Px(50.))
        .on_tap({
            let text = text.clone();
            move |_| {
                open.set(true);
                text.focus();
            }
        })
        .children((
            glyph(&icons().search, 31., ink(0.8)),
            input()
                .model(query)
                .handle(text)
                .placeholder(d("search"))
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {ink(1.)}; })
                .style(style! { display: {unfolded.map(|on| if on { Display::Flex } else { Display::None })}; })
                .style(style! { font-size: {FontSize::Px(16.)}; }),
            when(computed(move |_| unfolded.get() && !query.get_clone().is_empty()), move || {
                card()
                    .on_activate(move || query.set(String::new()))
                    .children(glyph(&icons().close, 28., ink(0.8)))
            }),
        ))
        .into_node()
}

/// The filter button beside the search, lit while `open`, badged with how
/// many filters are `active`; it opens `panel` under it.
pub(super) fn filter_button(open: Signal<bool>, active: ReadSignal<usize>, panel: impl Fn() -> Node + 'static) -> Node {
    super::widgets::dropdown(tool(&icons().order, open, active, None), open, 347., panel)
}

/// An order in the filter panel: white while `current`, with its
/// direction (`down`) then.
pub(super) fn order_pill(text: Prop<Rc<str>>, current: ReadSignal<bool>, down: ReadSignal<Option<bool>>, choose: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(3.)}; padding: {(Size::Px(10.), Size::Px(0.))}; })
        .height(Size::Px(31.))
        .background(current.map(|on| if on { ink(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.07)) }))
        .on_activate(choose)
        .children((
            label(text, 19.).color(current.map(|on| if on { super::on_accent() } else { ink(0.85) })),
            keyed(down, |state| match state {
                Some(down) => icon(if *down { "arrow-down" } else { "arrow-up" }, 13., super::on_accent()),
                None => flexbox().into_node(),
            }),
        ))
        .into_node()
}

/// Order pills, wrapping.
pub(super) fn order_pills(pills: Vec<Node>) -> Node {
    flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).gap(Size::Px(4.)).children(pills).into_node()
}

/// The filter panel's sections: `orders`, the levels, the progress
/// filters (and `more`), how the cards show, and Clear filters (`clear`).
pub(super) fn filter_sections(browse: Browse, orders: impl IntoChildren, more: Vec<Node>, clear: impl Fn() + 'static) -> Node {
    let levels = CLASSES
        .iter()
        .enumerate()
        .map(|(k, class)| chip(*class, browse.classes[k], Some(class_color(class))))
        .collect::<Vec<_>>();
    let show = browse.show;
    let mut progress = vec![toggle_row(d("not-played"), browse.not_played), toggle_row(d("no-fc"), browse.not_fc)];
    progress.extend(more);
    flexbox()
        .style(style! { flex-direction: column; padding: {(Size::Px(15.), Size::Px(13.))}; gap: {Size::Px(12.)}; })
        .children((
            section(d("sort"), orders),
            section(t("chart_info", "level-displayed"), flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).gap(Size::Px(4.)).children(levels)),
            section(d("progress"), flexbox().style(style! { flex-direction: column; }).children(progress)),
            section(
                d("display"),
                flexbox().style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; }).gap(Size::Px(4.)).children((
                    // Cards or rows.
                    flexbox().style(style! { margin-right: {Size::Px(4.)}; }).children(super::widgets::mode_switch(show.layout)),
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
                    .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(11.), Size::Px(0.))}; })
                    .height(Size::Px(31.))
                    .background(ink(0.08))
                    .on_activate(clear)
                    .children((icon("close", 12., ink(0.85)), label(d("clear-filters"), 19.))),
            ),
        ))
        .into_node()
}

/// The quick filters over the cards, as the display options turn them on,
/// and how many charts there are (`count`, once known).
pub(super) fn quick_filters(browse: Browse, count: ReadSignal<Option<u64>>) -> Node {
    let show = browse.show;
    let levels = CLASSES
        .iter()
        .enumerate()
        .map(|(k, class)| chip(*class, browse.classes[k], Some(class_color(class))))
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex-direction: row; align-items: center; width: 100%; })
        .children((
            reveal_x(*show.quick_levels, 31., flexbox().style(style! { flex-direction: row; padding-right: {Size::Px(7.)}; }).gap(Size::Px(4.)).children(levels).into_node()),
            reveal_x(
                *show.quick_progress,
                31.,
                flexbox().style(style! { flex-direction: row; }).gap(Size::Px(4.)).children((
                    chip(d("not-played"), browse.not_played, None),
                    chip(d("no-fc"), browse.not_fc, None),
                )).into_node(),
            ),
            flexbox().style(style! { flex: 1; }),
            label(
                tf("demo", "chart-count", move || {
                    let mut args = mue_i18n::FluentArgs::new();
                    args.set("count", count.get().unwrap_or(0) as i64);
                    args
                }),
                18.,
            )
            .color(ink(0.6))
            .opacity(count.map(|c| if c.is_some() { 1. } else { 0. })),
        ))
        .into_node()
}

pub fn view() -> Node {
    CELLS.with_borrow_mut(Vec::clear);
    let library = Library {
        tab: signal(0usize),
        browse: Browse::new(),
        searched: signal(String::new()),
        typed_at: signal(0.),
        order: [signal(None), signal(Some(Order::Updated))],
        reversed: [signal(false), signal(false)],
        arranged: signal(local_charts().iter().map(|c| c.id).collect()),
        retry: signal(0),
        favorites_only: signal(false),
        favorites: signal(local_charts().iter().filter(|c| c.id % 3 == 0).map(|c| c.id).collect()),
        pages: std::array::from_fn(|_| signal(0)),
        totals: std::array::from_fn(|_| signal(0)),
        shown: signal([now(); 5]),
        picked: signal(Vec::new()),
        removed: signal(Vec::new()),
        drag: signal(None),
    };
    let selected = library.tab;
    // The count beside the filter chips, for the tab shown.
    let local = local_list(library);
    let chart_count = computed(move |_| match library.tab.get() {
        0 => Some(local.get_clone().len() as u64),
        tab => Some(library.totals[tab].get()).filter(|&total| total > 0),
    });
    watch(*selected, move |selected| library.restart(selected.get()));
    let s = super::shell();
    watch(*s.stack, move |stack| {
        if stack.get_clone().last() == Some(&Page::Library) {
            library.restart(selected.get_untracked());
        }
    });
    // Picking ends when the tab or the page changes.
    watch(*selected, move |_| library.picked.set(Vec::new()));
    let batch = Batch { tags: signal(false), collection: signal(false), delete: signal(false) };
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
            block(Page::Library, 0, tabs_view_with_header(selected, tabs, Some(filter_row(library, chart_count, batch)), move |tab| grid(library, tab))),
            block(Page::Library, 1, toolbar(library)),
            batch_dialogs(library, batch),
            drag_layer(library),
        ))
        .into_node()
}
