//! The chart library: Phira's tab column, a toolbar (on Local an import
//! button, then search and filters), a row of quick filters, and a grid
//! of chart cards that rise in one after another.
//!
//! Every filter and the sort order live in one panel under the filter
//! button; its Display section picks which quick filters the row shows and
//! what each card shows.
//!
//! Local holds the demo charts; Ranked, Special, Unstable, and Popular are
//! read from the Phira API a page at a time, with skeleton cards in the
//! cards' exact layout while a page loads. A card grows into its song
//! screen; its left edge shows your clear (AP, FC, or played).
use super::data::{self, Chart, Page as ApiPage, class_brush, local_charts};
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{back_to_top, card, chip, chip_with, icon_chip, clear_strip, cover, fade_scroll, icon, level_pill, notice, rank_badge, rating, skeleton, state_badge, switch, cover_glass};
use super::{Page, animate_for, block, bold, cubic_out, glyph, icons, ink, label, now, paper, progress, shade, song, surface, tabs_view_with_header};
use mue_components::*;
use mue_core::{prelude::*, task::spawn};
use mue_macroquad::{
    math::{Rect, Vector},
    input::{
        files::{FileKind, FilePicker, has_file_picker, pick_files},
        gesture::{DragEvent, GesturePhase},
    },
    node::{NodeHandle, TextEditHandle, when},
    paint::{
        color::Color,
        shader::Brush,
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, px, values::Display},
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
    /// Which filter chips show over the cards: levels and progress.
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
            quick_progress: signal(true),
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
        let browse = Self {
            query: signal(String::new()),
            classes: std::array::from_fn(|_| signal(false)),
            not_played: signal(false),
            not_fc: signal(false),
            panel_open: signal(false),
            show: Show::new(),
        };
        // Chips put away take their filters with them: nothing filters
        // the list unseen.
        watch(*browse.show.quick_levels, move |on| {
            if !on.get() {
                browse.classes.iter().for_each(|class| class.set(false));
            }
        });
        watch(*browse.show.quick_progress, move |on| {
            if !on.get() {
                browse.not_played.set(false);
                browse.not_fc.set(false);
            }
        });
        browse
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

mue::core::local! {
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

    /// Choose `order` on `side`: a new one runs its usual way, and choosing
    /// the current one again turns it around. An order stays chosen until
    /// another is.
    fn choose(self, side: usize, order: Option<Order>) {
        let reversed = self.reversed[side];
        if self.order[side].get_untracked() == order {
            if order.is_some() {
                reversed.update(|r| *r = !*r);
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
        self.browse.active()
    }

    fn clear_filters(self) {
        self.browse.clear();
        self.searched.set(String::new());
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

    /// Place the dragged charts at `at` (screen px): before the card under
    /// it, or after it past its middle; on no card, after the nearest. Runs
    /// as the drag moves, so the order is live.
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
        let mut arranged = self.arranged.get_clone_untracked();
        let moved: Vec<i32> = arranged.iter().copied().filter(|id| ids.contains(id)).collect();
        arranged.retain(|id| !ids.contains(id));
        let Some(k) = arranged.iter().position(|id| *id == target) else { return };
        let k = if after { k + 1 } else { k };
        arranged.splice(k..k, moved);
        // Called on every move of a drag: only a new order moves the cards.
        if arranged != self.arranged.get_clone_untracked() {
            self.arranged.set(arranged);
        }
    }

    /// Whether a chart passes the filters.
    fn passes(self, chart: &Chart) -> bool {
        self.browse.passes(chart)
    }
}

/// The demo charts, filtered and ordered.
fn local_list(library: Library) -> ReadSignal<Rc<[Rc<Chart>]>> {
    computed(move |_| {
        let removed = library.removed.get_clone();
        let (away, drafted) = (data::away().get_clone(), data::drafted().get_clone());
        let mut list: Vec<Rc<Chart>> = local_charts()
            .iter()
            .filter(|chart| !removed.contains(&chart.id) && !away.contains(&chart.id) && !drafted.contains(&chart.id))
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
    let follow = {
        let current = current.clone();
        move |query: Option<(String, u32)>| {
            let Some(query) = query else { return };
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
        }
    };
    {
        let follow = follow.clone();
        watch(query, move |query| follow(query.get_clone()));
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
    // The tab is built when it first shows, so its list is already asked
    // for: start on it now.
    follow(query.get_clone_untracked());
    (state, more)
}

/// One chart card in a grid cell that rises in after the cards before it.
/// A card of `list` on `tab`; opened, the song screen pages through `list`.
fn chart_card(library: Library, tab: usize, list: ReadSignal<Rc<[Rc<Chart>]>>, chart: Rc<Chart>, order: usize) -> Node {
    // Rises 0.06 units and fades in, 40 ms after the card before it, in
    // the list's order when it is shown (not the order the card was made
    // in: your order may have changed since).
    let id = chart.id;
    let motion = computed(move |_| {
        let shown = library.shown.get()[tab];
        let order = untracked(|| list.get_clone().iter().position(|c| c.id == id)).unwrap_or(order);
        let start = shown + order.min(12) as f32 * 0.04;
        let e = cubic_out(progress(start, 0.7));
        (34. * (1. - e), e)
    });
    let pick = (tab == 0).then_some(library);
    let picked = computed(move |_| pick.is_some_and(|library| library.picked.get_clone().contains(&id)));
    // A picked card shrinks the slightest bit, its corners rounding off
    // with its edge (see pick_mark); a picked row keeps its size.
    let shrink = super::Anim::new(0.);
    watch(picked, move |p| shrink.go(if p.get() { 1. } else { 0. }, 0.22));
    let rows = library.browse.show.layout.map(|layout| layout == 1);
    let f = computed(move |_| if rows.get() { 0. } else { shrink.get() });
    // A lifted card follows the pointer, over the others.
    let cell = NodeHandle::new();
    CELLS.with_borrow_mut(|cells| {
        cells.retain(|(t, other, _)| (*t, *other) != (tab, id));
        cells.push((tab, id, cell));
    });
    // A lifted card leaves a faint place behind; the drag layer draws it
    // under the finger.
    // Once dropped, the place fills in under the settling card, so the
    // card is whole when the drag layer lets it go.
    let lifted = computed(move |_| library.drag.get_clone().is_some_and(|drag| drag.dropped.is_none() && drag.ids.contains(&id)));
    let lift = super::Anim::new(0.);
    watch(lifted, move |on| lift.go(if on.get() { 1. } else { 0. }, 0.2));
    let motion = computed(move |_| {
        let (dy, alpha) = motion.get();
        (dy, alpha * (1. - 0.7 * lift.get()))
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
            .children(super::on_art_chrome(move || chart_tile_body(chart, library.browse.show, pick, Some(Rc::new(move |chart, rect| song::open_in(chart, rect, playlist(tab, list))))))),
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
/// does what `open` says (as paging through a list there). It is artwork
/// in both themes: its parts take the dark theme's colors.
pub(super) fn chart_tile(chart: Rc<Chart>, show: Show, open: Option<Opener>) -> Node {
    super::on_art_chrome(move || chart_tile_body(chart, show, None, open))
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
    // A row keeps its corners.
    let radius = computed(move |_| px(if rows.get() { 7. } else { 4. + 6. * round.get() }));
    let face_chart = chart.clone();
    // The opacity is on a plain wrapper, not on the card: the card's press
    // transition would make it trail the song screen's art, leaving a frame
    // with neither.
    flexbox()
        .style(style! { width: 100%; height: 100%; })
        .opacity(opened)
        .children(card()
            .node_handle(handle)
            .style(style! {
                width: 100%; height: 100%;
                overflow: hidden;
                border-radius: {radius};
                background: {rows.map(|rows| if rows { Brush::Solid(Color::new(1., 1., 1., 0.05)) } else { Brush::Solid(Color::BLACK) })};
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
                        // The others make room as the finger moves.
                        if let Some(drag) = library.drag.get_clone_untracked().filter(|drag| drag.dropped.is_none()) {
                            library.drop_at(&drag.ids, at);
                        }
                    }
                    GesturePhase::End => {
                        if library.drag.get_clone_untracked().is_some() {
                            if event.translation.length() > 12. {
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
                // Under a picked card's white edge, the strip would thicken
                // its left side: it fades as the edge comes.
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .opacity(computed(move |_| 1. - round.get()))
                    .children(clear_strip(id, 4.)),
                pick_mark(picking, picked, radius, rows.map(|rows| if rows { 2. } else { 3.5 })),
            )))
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
                .background(super::widgets::card_shade()),
            // Top row: state and level.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; pointer-events: none; })
                .style(style! { left: 10px; right: 7px; top: 7px; })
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
                .style(style! { position: absolute; flex-direction: column; gap: 1px; pointer-events: none; })
                .style(style! { left: 10px; right: 7px; bottom: 6px; })
                .children((
                    label(chart.composer.clone(), 16.)
                        .color(paper(0.72))
                        .style(style! { text-overflow: ellipsis; display: {visible(show.composer)}; }),
                    flexbox().style(style! { flex-direction: row; align-items: center; gap: 4px; }).children((
                        bold(chart.name.clone(), 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-shrink: 0; display: {meta.map(|m| if m { Display::None } else { Display::Flex })}; }).children(best_mark(mine)),
                    )),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; height: 17px; })
                        .style(style! { display: {meta.map(|m| if m { Display::Flex } else { Display::None })}; gap: 4px; })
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
/// and credits, then your best (in a column of its own, so the rows' bests
/// line up), state, and rating as `show` asks. The name and credits give
/// way first, so nothing overlaps on a narrow screen.
fn row_face(chart: &Rc<Chart>, show: Show, mine: ReadSignal<Option<data::Record>>) -> Node {
    let visible = |on: Signal<bool>| on.map(|on| if on { Display::Flex } else { Display::None });
    let credit = |text: Rc<str>, on: Signal<bool>| {
        label(text, 16.).color(ink(0.55)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; display: {visible(on)}; })
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: row; align-items: center; pointer-events: none; })
        .style(style! { gap: 9px; padding: 8px 9px 8px 5px; })
        .children((
            // The art behind the row, frosted: opening the song grows it
            // from what the row already shows.
            cover_glass(chart),
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 71px; height: 40px; })
                .children(cover(chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 3px; }).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; min-width: 0px; gap: 7px; }).children((
                    level_pill(chart, 14., false),
                    credit(chart.composer.clone(), show.composer),
                    credit(Rc::from(format!("by {}", chart.charter)), show.charter),
                )),
            )),
            flexbox().style(style! { flex-shrink: 0; flex-direction: row; width: 112px; display: {visible(show.best)}; }).children(best_mark(mine)),
            flexbox().style(style! { flex-shrink: 0; display: {visible(show.state)}; }).children(state_badge(chart.state, 15.)),
            flexbox().style(style! { flex-shrink: 0; display: {visible(show.rating)}; }).children(rating(chart, 16., false)),
        ))
        .into_node()
}

/// Your best on a card: its grade and accuracy, or nothing.
fn best_mark(mine: ReadSignal<Option<data::Record>>) -> ChildrenPlan {
    keyed(mine, |mine| match mine {
        Some(best) => flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 2px; })
            .children((
                rank_badge(best.grade(), 19.),
                label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 16.).color(paper(0.85)),
            ))
            .into_node(),
        None => flexbox().into_node(),
    })
}

/// A card dragged near the top or bottom of `view` scrolls the list,
/// faster the closer it gets, and the others keep making room.
fn edge_scroll(library: Library, view: NodeHandle, scroll: ScrollAreaHandle) -> impl FnMut(&f32) + 'static {
    const EDGE: f32 = 64.;
    move |dt: &f32| {
        let Some(drag) = library.drag.get_clone_untracked().filter(|drag| drag.dropped.is_none()) else { return };
        let Some(r) = view.rect() else { return };
        let y = drag.at.1;
        let pull = if y < r.y + EDGE {
            -((r.y + EDGE - y) / EDGE).min(1.)
        } else if y > r.y + r.h - EDGE {
            ((y - (r.y + r.h - EDGE)) / EDGE).min(1.)
        } else {
            return;
        };
        let before = scroll.offset().y;
        // Eased, so a card resting at the edge creeps and one pushed past
        // it runs.
        scroll.scroll_by(Vector::new(0., pull.signum() * pull * pull * 1100. * dt.min(0.05)), false);
        animate_for(0.1);
        if scroll.offset().y != before {
            library.drop_at(&drag.ids, drag.at);
        }
    }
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
        // It takes over from the held card mid-press: from its pressed
        // scale and under its press wash, rising out of both.
        let lift = super::Anim::new(0.);
        lift.go(1., 0.22);
        let wash = super::Anim::new(1.);
        wash.go(0., 0.3);
        let s = computed(move |_| 1. + (0.07 * lift.get() - 0.03) * (1. - settled.get()));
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
                chart_tile(chart, library.browse.show, None),
                flexbox()
                    .style(style! { position: absolute; inset: 0px; border-radius: 10px; })
                    .background(Brush::Solid(Color::new(1., 1., 1., 0.18)))
                    .opacity(computed(move |_| wash.get())),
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

/// The grid cell around a card, rising with `motion`.
fn frame(cell: NodeHandle, show: Show, content: impl IntoNode + 'static, motion: ReadSignal<(f32, f32)>) -> Node {
    let (width, height) = cell_size(show);
    flexbox()
        .node_handle(cell)
        .style(style! {
            padding: 7px;
            flex-shrink: 0;
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(px(0.), px(dy))]))};
        })
        .width(width)
        .height(height)
        .children(content.into_node())
        .into_node()
}

/// A cell's size: a card's, or a row across the grid.
fn cell_size(show: Show) -> (ReadSignal<Size>, ReadSignal<Size>) {
    let (card, row) = (card_width(), grid_width());
    let width = computed(move |_| if show.layout.get() == 1 { px(row.get()) } else { card.get() });
    let height = show.layout.map(|layout| px(if layout == 1 { ROW_H } else { CARD_H }));
    (width, height)
}

/// While picking: every card dims a little and shows a thin ring; a
/// picked card lights up again, its white edge thickens as its corners
/// round off (with the card's own, `radius`) to `edge` px, and the ring
/// fills with a check. All of it eases.
fn pick_mark(picking: ReadSignal<bool>, picked: ReadSignal<bool>, radius: ReadSignal<Size>, edge: ReadSignal<f32>) -> Node {
    let on = super::Anim::new(0.);
    let full = super::Anim::new(0.);
    watch(picking, move |p| on.go(if p.get() { 1. } else { 0. }, 0.22));
    watch(picked, move |p| full.go(if p.get() { 1. } else { 0. }, 0.22));
    let shown = computed(move |_| on.get());
    let fill = computed(move |_| full.get());
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .style(style! { border-radius: {radius}; })
        .outline(computed(move |_| px(edge.get() * fill.get())), paper(0.95), px(-1.))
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

/// The padding around the grid of cards.
const GRID_PAD: f32 = 6.;

/// A card's width: the grid's width split into the column count nearest
/// to cards of the usual width (a quarter of the reference panel), so the
/// row is always filled, with no gap at its end, and a phone's cards are
/// not squeezed four abreast.
fn card_width() -> ReadSignal<Size> {
    let inner = grid_width();
    // A hair narrower: the widths summed in f32 often come out just over
    // the row, and the last card of each row would wrap.
    inner.map(|inner| px(inner / (inner / 231.).round().max(2.) - 0.01))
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
        .style(style! { padding: 7px; })
        .width(width)
        .height(height)
        .children(keyed(show.layout, |&layout| {
            if layout == 1 {
                return flexbox()
                    .style(style! { width: 100%; height: 100%; flex-direction: row; align-items: center; })
                    .style(style! { gap: 9px; padding: 9px 5px 5px 5px; })
                    .radius(7.)
                    .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                    .children((skeleton(Some(71.), 40.), flexbox().style(style! { flex-direction: column; gap: 5px; }).children((skeleton(Some(150.), 16.), skeleton(Some(96.), 11.)))))
                    .into_node();
            }
            flexbox()
                .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
                .radius(4.)
                .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                .children((
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; align-items: center; justify-content: space-between; })
                        .style(style! { left: 10px; right: 7px; top: 7px; })
                        .children((skeleton(Some(42.), 14.), skeleton(Some(48.), 15.))),
                    flexbox()
                        .style(style! { position: absolute; flex-direction: column; gap: 3px; })
                        .style(style! { left: 10px; right: 7px; bottom: 8px; })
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
        .height(height)
        .width(computed(move |_| px(natural.get() * shown.get())))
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

/// The row over the cards: the quick filters and the grid or rows switch,
/// or, while picking charts, the batch actions; the two cross-fade as
/// picking starts and ends.
fn filter_row(library: Library, actions: Batch) -> Node {
    let picking = computed(move |_| library.tab.get() == 0 && library.picking());
    let mode = super::Anim::new(0.);
    watch(picking, move |p| mode.go(if p.get() { 1. } else { 0. }, 0.26));
    let to_bar = computed(move |_| mode.get());
    let filters = flexbox()
        .style(style! { position: absolute; left: 0px; right: 0px; top: 0px; flex-direction: column; justify-content: center; })
        .style(style! { padding-left: 13px; padding-right: 13px; padding-top: 9px; height: 56px; })
        .opacity(to_bar.map(|m| 1. - m))
        .transform_list(to_bar.map(|m| Transform(vec![TransformOp::Translate(px(0.), px(-17. * m))])))
        .style(style! { pointer-events: {picking.map(|p| if p { mue_macroquad::input::hit_test::PointerEvents::None } else { mue_macroquad::input::hit_test::PointerEvents::BoxNone })}; })
        .children(quick_filters(library.browse, ()));
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; overflow: hidden; width: 100%; height: 56px; })
        .children((filters, batch_bar(library, picking, to_bar, actions)))
        .into_node()
}

/// On Local, a plus left of the search that imports a chart file from
/// this device, as Phira's does. It grows in and out as the tab changes,
/// and steps aside while the search covers the title on a narrow window.
fn import_button(library: Library) -> Node {
    let s = super::shell();
    let shown = computed(move |_| library.tab.get() == 0 && !s.title_covered.get());
    // Without a file picker (the demo on some platforms), a made-up file.
    let import = move || {
        if !has_file_picker() {
            super::note_done(format!("{} · chart.zip", super::i18n::now("demo", "imported")));
            return;
        }
        spawn(async move {
            if let Some(file) = pick_files(FilePicker::new(FileKind::Any)).await.into_iter().next() {
                super::note_done(format!("{} · {}", super::i18n::now("demo", "imported"), file.name));
            }
        })
        .detach();
    };
    let plus = card()
        .style(style! { align-items: center; justify-content: center; flex-shrink: 0; border-radius: 4px; width: 50px; height: 50px; })
        .background(shade(0.4))
        .on_activate(import)
        .children(icon("plus", 30., ink(1.)));
    reveal_x(shown, 50., flexbox().style(style! { flex-direction: row; padding-right: 11px; }).children(plus).into_node())
}

/// The dialogs a batch action opens.
#[derive(Clone, Copy)]
struct Batch {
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
            .style(style! { gap: 4px; padding-left: 9px; padding-right: 10px; height: 31px; })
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
                .on_activate(move || library.picked.set(Vec::new()))
                .children(icon("close", 15., ink(0.9))),
            super::bold(count.map(|n| Rc::<str>::from(n.max(1).to_string())), 22.),
            label(d("picked"), 19.).color(ink(0.65)),
            flexbox().style(style! { flex: 1; }),
            stagger(0, button("check", d("pick-all"), None, Box::new(move || {
                let all: Vec<i32> = untracked(|| local_list(library).get_clone()).iter().map(|c| c.id).collect();
                library.picked.set(all);
            }))),
            stagger(1, button("music", d("pick-collection"), None, Box::new(move || actions.collection.set(true)))),
            stagger(2, button("close", d("pick-delete-short"), Some(red), Box::new(move || actions.delete.set(true)))),
        ))
        .into_node()
}

/// The batch dialogs: a collection to add the picked charts to, and
/// deleting them from this device.
/// Your collections to add charts to, each led by its cover; `pick` gets
/// the one pressed. Collections are mocked (Phira keeps them online).
pub(super) fn collection_choices(pick: impl Fn(&'static str) + Clone + 'static) -> Node {
    const MINE: [(&str, u32, usize); 3] = [("Late-night stream", 14, 2), ("Ranked practice", 32, 0), ("Sightread queue", 7, 4)];
    let charts = local_charts();
    flexbox()
            .style(style! { flex-direction: column; gap: 6px; })
            .children(
                MINE.iter()
                    .map(|&(name, n, art)| {
                        let shown = charts.get(art % charts.len().max(1)).cloned();
                        let pick = pick.clone();
                        card()
                            .style(style! { flex-direction: row; align-items: center; border-radius: 7px; })
                            .style(style! { gap: 11px; padding: 6px 11px 6px 6px; })
                            .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
                            .on_activate(move || pick(name))
                            .children((
                                flexbox()
                                    .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 5px; width: 80px; height: 45px; })
                                    .background(super::shade(0.4))
                                    .children(shown.map_or_else(|| flexbox().into_node(), |chart| cover(&chart, false))),
                                label(name, 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                                label(Rc::<str>::from(n.to_string()), 19.).color(ink(0.5)),
                            ))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            )
            .into_node()
}

fn batch_dialogs(library: Library, actions: Batch) -> Node {
    let collection_dialog = super::widgets::modal(*actions.collection, 448., "music", d("pick-collection"), move || actions.collection.set(false), move || {
        collection_choices(move |name| {
            let added = library.picked.get_clone_untracked().len();
            super::note_done(format!("{name} · +{added}"));
            actions.collection.set(false);
            library.picked.set(Vec::new());
        })
    });
    let count = computed(move |_| library.picked.get_clone().len() as i64);
    let delete_dialog = super::widgets::modal(*actions.delete, 448., "alert", d("pick-delete-title"), move || actions.delete.set(false), move || {
        flexbox()
            .style(style! { flex-direction: column; gap: 13px; })
            .children((
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; gap: 7px; })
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
        .children((collection_dialog, delete_dialog))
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
    .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(px(GRID_PAD),)}; })
    .into_node()
}

/// Nothing matches: clear the filters.
fn empty(library: Library) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
        .style(style! { gap: 11px; })
        .children((
            notice("search", t("common", "list-empty")),
            super::text_button(d("clear-filters"), 22., true)
                .style(style! { padding: 7px 17px; })
                .on_activate(move || library.clear_filters()),
        ))
        .into_node()
}

fn grid(library: Library, tab: usize) -> Node {
    let scroll = ScrollAreaHandle::new();
    let wrap = || flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; padding: {(px(GRID_PAD),)}; });
    if tab == 0 {
        let view = NodeHandle::new();
        let list = local_list(library);
        let is_empty = list.map(|l| l.is_empty());
        return flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: column; pointer-events: box-none; })
            .children((
                flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).node_handle(view).on_update(edge_scroll(library, view, scroll.clone())).children((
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
    let skeleton_fade = super::Anim::new(if loading.get_untracked() { 1. } else { 0. });
    watch(loading, move |l| skeleton_fade.go(if l.get() { 1. } else { 0. }, 0.25));
    let skeleton_opacity = computed(move |_| skeleton_fade.get());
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
                                    .style(style! { flex-direction: row; justify-content: center; width: 100%; padding: 17px; })
                                    .children(spinner().size(mue_components::system::ControlSize::Sm))
                            }),
                        )),
                    ),
                // While loading: the grid's shape, shimmering, fading out
                // as the cards rise in.
                flexbox()
                    .style(style! {
                        position: absolute; inset: 0px; flex-direction: row; flex-wrap: wrap; align-content: flex-start; overflow: hidden;
                        padding: {(px(GRID_PAD),)}; pointer-events: none;
                        opacity: {skeleton_opacity};
                        display: {skeleton_opacity.map(|o| if o > 0. { Display::Flex } else { Display::None })};
                    })
                    .children((0..12).map(|_| skeleton_card(library.browse.show)).collect::<Vec<_>>()),
                when(is_empty, move || empty(library)),
                back_to_top(scroll),
                keyed(failed, move |failed| match failed {
                    Some(error) => flexbox()
                        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                        .style(style! { gap: 11px; })
                        .children((
                            notice("refresh", error.clone()),
                            super::text_button(d("try-again"), 22., true)
                                .style(style! { padding: 7px 17px; })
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
            border-radius: 4px;
            background: {on.map(|on| if on { ink(1.) } else { shade(0.4) })};
            width: 50px; height: 50px;
        })
        .on_activate(move || if let Some(action) = &action { action() })
        .children((
            image(texture.clone())
                .object_fill()
                .width(36.)
                .height(36.)
                .color(on.map(|on| if on { super::on_accent() } else { ink(1.) })),
            when(badge.map(|n| n > 0), move || {
                flexbox()
                    .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                    .style(style! { right: -4px; top: -4px; width: 19px; height: 19px; })
                    .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
                    .children(label(badge.map(|n| Rc::<str>::from(n.to_string())), 15.))
            }),
        ))
        .into_node()
}

/// A section of the filter panel: a caption over its controls.
fn section(title: Prop<Rc<str>>, content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; gap: 6px; })
        .children((super::widgets::caption(title), flexbox().style(style! { flex-direction: column; }).children(content)))
        .into_node()
}

/// Sort, filters, and display, in one panel under the filter button.
fn filter_panel(library: Library) -> Node {
    let side = library.tab.map(move |tab| library.side(tab));
    // Your own order, Default, comes first on Local.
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
    filter_sections(library.browse, orders, move || library.clear_filters())
}

fn toolbar(library: Library) -> Node {
    // Online tabs search once typing pauses for half a second.
    watch(*library.browse.query, move |_| library.typed_at.set(now()));
    let active = computed(move |_| library.active());
    flexbox()
        .node_handle(super::tour::spot("library.tools"))
        .style(style! { position: absolute; flex-direction: row; })
        .style(style! { right: 17px; top: 20px; })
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
            import_button(library),
            search_field(library.browse.query, 61.),
            // Sorting and filters in one menu.
            flexbox()
                .style(style! { margin-left: 11px; })
                .children(filter_button(library.browse.panel_open, active, move || filter_panel(library))),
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
            border-radius: 4px;
            transition: 250ms ease-out;
        })
        .style(style! { gap: 7px; padding: 0px 9px; })
        // Solid while open over the title, so the title does not show through.
        .background(covering.map(|on| if on { surface(1.) } else { shade(0.4) }))
        .width(width.map(|w| px(w)))
        .height(50.)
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
                .style(style! { font-size: 16px; }),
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
    chip_with(current, choose, move |main, _| {
        vec![
            label(text, 19.).color(main).into_node(),
            flexbox()
                .children(keyed(down, |state| match state {
                    Some(down) => icon(if *down { "arrow-down" } else { "arrow-up" }, 13., super::on_accent()),
                    None => flexbox().into_node(),
                }))
                .into_node(),
        ]
    })
}

/// Order pills, wrapping.
pub(super) fn order_pills(pills: Vec<Node>) -> Node {
    flexbox().style(style! { flex-direction: row; flex-wrap: wrap; gap: 4px; }).children(pills).into_node()
}

/// A row with a label and a switch.
fn toggle_row(text: Prop<Rc<str>>, on: Signal<bool>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; height: 34px; })
        .children((label(text, 19.).style(style! { flex: 1; }), switch(on)))
        .into_node()
}

/// The filter panel's sections: `orders`; which filter chips show over
/// the cards (levels, progress, and `more`, the browser's own); what the
/// cards show; and Clear filters (`clear`). The filters themselves are the
/// chips over the cards, not repeated here.
pub(super) fn filter_sections(browse: Browse, orders: impl IntoChildren, clear: impl Fn() + 'static) -> Node {
    let show = browse.show;
    let switches = vec![toggle_row(d("quick-levels"), show.quick_levels), toggle_row(d("quick-progress"), show.quick_progress)];
    flexbox()
        .style(style! { flex-direction: column; padding: 13px 15px; gap: 12px; })
        .children((
            section(d("sort"), orders),
            section(d("filters"), flexbox().style(style! { flex-direction: column; }).children(switches)),
            section(
                d("display"),
                flexbox().style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 4px; }).children((
                    chip(d("show-state"), show.state, None),
                    chip(t("chart_info", "composer"), show.composer, None),
                    chip(t("song", "info-rating"), show.rating, None),
                    chip(t("song", "info-charter"), show.charter, None),
                    chip(d("show-best"), show.best, None),
                )),
            ),
            flexbox().style(style! { flex-direction: row; justify-content: flex-end; }).children(
                chip_with(computed(|_| false), clear, |main, _| {
                    vec![icon("close", 13., main.clone()), label(d("clear-filters"), 19.).color(main).into_node()]
                }),
            ),
        ))
        .into_node()
}

/// The filter chips over the cards, as the filter panel's switches show
/// them (after `lead`, the browser's own), sliding sideways when they do
/// not fit; the grid or rows switch at the end.
pub(super) fn quick_filters(browse: Browse, lead: impl IntoChildren) -> Node {
    let show = browse.show;
    let levels = CLASSES
        .iter()
        .enumerate()
        .map(|(k, class)| chip(*class, browse.classes[k], Some(class_brush(class))))
        .collect::<Vec<_>>();
    let progress = vec![icon_chip("circle-dashed", d("not-played"), browse.not_played), icon_chip("target", d("no-fc"), browse.not_fc)];
    flexbox()
        .style(style! { flex-direction: row; align-items: center; width: 100%; gap: 7px; })
        .children((
            scroll_area()
                .options(ScrollOptions { axis: ScrollAxis::Horizontal, touch: true, scrollbars: false, fade_edges: 17., ..Default::default() })
                .style(style! { flex: 1; min-width: 0px; height: 31px; })
                .children(flexbox().style(style! { flex-direction: row; align-items: center; height: 31px; }).children((
                    flexbox().style(style! { flex-direction: row; flex-shrink: 0; }).children(lead),
                    reveal_x(*show.quick_levels, 31., flexbox().style(style! { flex-direction: row; padding-right: 7px; gap: 4px; }).children(levels).into_node()),
                    reveal_x(*show.quick_progress, 31., flexbox().style(style! { flex-direction: row; padding-right: 4px; gap: 4px; }).children(progress).into_node()),
                ))),
            super::widgets::mode_switch(show.layout),
        ))
        .into_node()
}

/// Whether the library was opened to pick a room's chart: it opens on
/// online charts then (a room plays only those).
fn for_room() -> bool {
    untracked(for_room_tracked)
}

fn for_room_tracked() -> bool {
    super::shell().stack.get_clone().ends_with(&[Page::Multiplayer, Page::Library]) && super::mp::picking()
}

pub fn view() -> Node {
    CELLS.with_borrow_mut(Vec::clear);
    let library = Library {
        tab: signal(if for_room() { 1 } else { 0 }),
        browse: Browse::new(),
        searched: signal(String::new()),
        typed_at: signal(0.),
        order: [signal(None), signal(Some(Order::Updated))],
        reversed: [signal(false), signal(false)],
        arranged: signal(local_charts().iter().map(|c| c.id).collect()),
        retry: signal(0),
        pages: std::array::from_fn(|_| signal(0)),
        totals: std::array::from_fn(|_| signal(0)),
        shown: signal([now(); 5]),
        picked: signal(Vec::new()),
        removed: signal(Vec::new()),
        drag: signal(None),
    };
    let selected = library.tab;
    watch(*selected, move |selected| library.restart(selected.get()));
    // Cards and rows trade places by rising in, not by snapping.
    watch(*library.browse.show.layout, move |_| library.restart(selected.get_untracked()));
    let s = super::shell();
    watch(*s.stack, move |stack| {
        if stack.get_clone().last() == Some(&Page::Library) {
            if for_room() && selected.get_untracked() == 0 {
                selected.set(1);
            } else {
                library.restart(selected.get_untracked());
            }
        }
    });
    // Picking ends when the tab or the page changes.
    watch(*selected, move |_| library.picked.set(Vec::new()));
    let batch = Batch { collection: signal(false), delete: signal(false) };
    // Picking a room's chart, the column leaves out Local (a room plays
    // online charts only). Decided while the library is on top, so it does
    // not change under the page as it slides away.
    let room = computed(move |before: Option<&bool>| match before {
        Some(&before) if s.stack.get_clone().last() != Some(&Page::Library) => before,
        _ => for_room_tracked(),
    });
    let was_room = std::rc::Rc::new(std::cell::Cell::new(false));
    let column = keyed(room, move |&room| {
        let skip = usize::from(room);
        // Back from picking for a room, the library opens on Local again.
        if was_room.replace(room) && !room {
            selected.set(0);
        }
        let tabs: Vec<_> = [
            t("library", "local"),
            t("common", "chart-ranked"),
            t("common", "chart-special"),
            t("common", "chart-unstable"),
            t("library", "popular"),
        ]
        .into_iter()
        .skip(skip)
        .collect();
        // The column's place, kept in step with the library's tab.
        let place = signal(selected.get_untracked().saturating_sub(skip));
        watch(*place, move |place| {
            let tab = place.get() + skip;
            if selected.get_untracked() != tab {
                selected.set(tab);
            }
        });
        watch(*selected, move |selected| {
            let at = selected.get().saturating_sub(skip);
            if place.get_untracked() != at {
                place.set(at);
            }
        });
        block(Page::Library, 0, tabs_view_with_header(place, tabs, Some(filter_row(library, batch)), super::Tabs::Kept, move |at| grid(library, at + skip)))
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            flexbox().style(style! { position: absolute; inset: 0px; pointer-events: box-none; }).children(column),
            block(Page::Library, 1, toolbar(library)),
            batch_dialogs(library, batch),
            drag_layer(library),
        ))
        .into_node()
}
