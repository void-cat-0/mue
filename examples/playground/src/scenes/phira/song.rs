//! A chart's song screen. The page dims and the tapped card grows to fill
//! the window (0.4 s, quartic out), then the screen rises in over the slowly drifting art:
//! level, state, and rating, the title and credits, and the uploader with
//! Practice and Adjust Offset at the bottom left; your best and the Play
//! pill at the bottom right; panel toggles at the top.
//!
//! Opened from a list (the library's tabs, a collection's Play and
//! Shuffle), a swipe up or down on the art changes to the next or previous
//! chart in it, like a playlist: the art follows the finger with the next
//! chart's art edge to edge, and Play stays where it is. The arrow keys and
//! the mouse wheel page the same way. Closing then shrinks into that
//! chart's card.
//!
//! A player's profile opened from the screen goes over it, and a song
//! screen opened from that profile over both: Back returns through each in
//! turn, and each screen comes back as it was.
//!
//! Leaderboard, Info, Mods, Review, and Edit open as panels that slide in
//! from the right. Review shows the chart's review state and its history
//! (from the API); its votes, like Edit's Save on an online chart, are
//! built but not sent. Closing fades the screen, shrinks the art back into
//! its card, and clears the page last.
use super::data::{self, Chart, Clear, JUDGMENTS, Record, State, Stability, difficulty_color, judgment_color};
use super::i18n::{d, now as text_now, t};
use super::net::{self, Load};
use super::widgets::{
    avatar, card, caption, cover, fade_scroll, icon, icon_button, level_pill, notice, panel, player_avatar,
    player_name, primary, rank_badge, rating, segmented, skeleton, skeleton_circle, state_badge,
};
use super::{Anim, animate_for, bold, chosen_text, cubic_out, digits, dim, glyph, icons, label, now, paper, progress, quart_out, shell};
use mue_components::{system::Palette, *};
use super::timeline::{timeline, timeline_item};
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputKind,
    math::Rect,
    node::when,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Styleable, StyleableExt, Transform, TransformOp, percent, px, values::Display},
};
use std::rc::Rc;

const TRANSIT: f32 = 0.4;
const SIDE_TIME: f32 = 0.32;

/// The open song screen: chart, the card's rect, when the grow or shrink
/// started, and whether it is closing.
#[derive(Clone, PartialEq)]
struct Open {
    chart: Rc<Chart>,
    from: Rect,
    /// When the screen opened; the top bar shows from then.
    opened: f32,
    /// When this chart's title and Play rose in, and from which way: 1 from
    /// below (swiped to the next chart), -1 from above, 0 just rising.
    entered: f32,
    from_side: f32,
    start: f32,
    closing: bool,
}

/// The charts the song screen pages through with a vertical swipe (the
/// list it was opened from, in its order), and where each one's card is
/// now, for closing into it.
#[derive(Clone)]
pub struct Playlist {
    pub charts: Rc<[Rc<Chart>]>,
    pub locate: Rc<dyn Fn(i32) -> Option<Rect>>,
}

impl PartialEq for Playlist {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.charts, &other.charts)
    }
}

/// How far the swipe must go to change charts, in px, unless flicked.
const SWIPE: f32 = 110.;
/// How long the new chart's title takes to settle after a change.
const SWAP_TIME: f32 = 0.34;
/// How long the art takes to slide the rest of the way to the next chart
/// (a let-go swipe, an arrow key, or the wheel).
const SLIDE_TIME: f32 = 0.42;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Leaderboard,
    Info,
    Mods,
    /// The first review (审核), until the chart is published.
    Review,
    /// The review board (评议) on a published chart.
    Board,
    Edit,
}

/// Mods that cannot both be on: Fade In/Fade Out, the two Instant Deaths.
const CONFLICTS: [(usize, usize); 2] = [(2, 3), (4, 5)];
/// Mods whose plays are unrated.
pub const UNRANKED: [usize; 2] = [0, 8];

/// Phira's mods, by index: Autoplay, Mirror, Fade In, Fade Out, the two
/// Instant Deaths, Nightcore, Rainbow, No Shader.
const MOD_NAMES: [&str; 9] = [
    "mods-autoplay", "mods-flip-x", "mods-fade-in", "mods-fade-out", "mods-instant-death-ap",
    "mods-instant-death-fc", "mods-nightcore", "mods-rainbow", "mods-no-shader",
];

pub(super) fn mod_name(k: usize) -> Prop<Rc<str>> {
    t("song", MOD_NAMES[k])
}

fn mod_about(k: usize) -> Prop<Rc<str>> {
    const ABOUT: [&str; 9] = [
        "mods-autoplay-sub", "mods-flip-x-sub", "mods-fade-in-sub", "mods-fade-out-sub", "mods-instant-death-ap-sub",
        "mods-instant-death-fc-sub", "mods-nightcore-sub", "mods-rainbow-sub", "mods-no-shader-sub",
    ];
    t("song", ABOUT[k])
}

mue::core::local! {
    static OPEN: Signal<Option<Open>> = Scope::null().run(|| signal(None));
    /// The side panel, when it opened or started closing, and whether closing.
    static SIDE: Signal<Option<(Side, f32, bool)>> = Scope::null().run(|| signal(None));
    /// When the open panel last changed to another, from which, to which.
    static SWITCH: Signal<(f32, Option<Side>, Side)> = Scope::null().run(|| signal((-10., None, Side::Leaderboard)));
    static ACTIVE_MODS: Signal<[bool; 9]> = Scope::null().run(|| signal([false; 9]));
    /// Set while a page pushed over the song screen hides it: the depth of
    /// the page stack the screen comes back at.
    static SUSPENDED: Signal<Option<usize>> = Scope::null().run(|| signal(None));
    /// When a page last went over the song screen or came off it, and
    /// whether it went over: the screen sinks away and rises back as the
    /// page below a pushed page does.
    static LAYER: Signal<(f32, bool)> = Scope::null().run(|| signal((-10., false)));
    static PLAYLIST: Signal<Option<Playlist>> = Scope::null().run(|| signal(None));
    /// How far a vertical swipe has pulled the screen, in px, and when it
    /// was let go (it then eases back), or a negative time while held.
    static PULL: Signal<(f32, f32)> = Scope::null().run(|| signal((0., -10.)));
    /// A change of chart sliding the rest of the way: the chart coming in,
    /// the offset the slide started from (px), when, and which way (1 the
    /// next chart, coming up from below; -1 the previous one, from above).
    static SLIDE: Signal<Option<(Rc<Chart>, f32, f32, f32)>> = Scope::null().run(|| signal(None));
    /// Song screens waiting under the pages above them, the nearest last:
    /// each comes back when the screen opened over its page closes.
    static SAVED: std::cell::RefCell<Vec<Saved>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Set when a saved screen comes back already out of sight under a
    /// page, so it does not sink away again.
    static RESTORED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The window's height, for how far a slide goes.
    static HEIGHT: std::cell::Cell<f32> = const { std::cell::Cell::new(560.) };
    /// The open chart's leaderboard.
    static BOARD: Signal<Load<Rc<[Record]>>> = Scope::null().run(|| signal(Load::Loading));
}

/// A song screen waiting under a page: what it showed, its playlist, and
/// the depth of the page stack it comes back at.
struct Saved {
    open: Open,
    playlist: Option<Playlist>,
    at: usize,
}

fn state() -> Signal<Option<Open>> {
    OPEN.with(|open| *open)
}

fn side() -> Signal<Option<(Side, f32, bool)>> {
    SIDE.with(|side| *side)
}

fn switch() -> Signal<(f32, Option<Side>, Side)> {
    SWITCH.with(|s| *s)
}

fn playlist() -> Signal<Option<Playlist>> {
    PLAYLIST.with(|p| *p)
}

fn pull() -> Signal<(f32, f32)> {
    PULL.with(|p| *p)
}

/// How far the screen is pulled now, in px. Tracked.
fn pulled() -> f32 {
    let (y, released) = pull().get();
    if released < 0. { y } else { y * (1. - cubic_out(progress(released, 0.3))) }
}

fn slide() -> Signal<Option<(Rc<Chart>, f32, f32, f32)>> {
    SLIDE.with(|s| *s)
}

/// How far the open chart's art and title are moved now, in px (negative
/// up), and the chart coming in beside them with the side it comes from.
/// The art follows a swipe exactly; let go, it slides the rest of the way.
/// Tracked.
fn offset() -> (f32, Option<(Rc<Chart>, f32)>) {
    if let Some((chart, from, start, way)) = slide().get_clone() {
        let to = -way * HEIGHT.get();
        let y = from + (to - from) * cubic_out(progress(start, SLIDE_TIME));
        return (y, Some((chart, way)));
    }
    let y = pulled();
    if y == 0. {
        return (0., None);
    }
    let way = if y < 0. { 1. } else { -1. };
    (y, neighbor_tracked(way as isize).map(|chart| (chart, way)))
}

/// [`neighbor`], tracked.
fn neighbor_tracked(by: isize) -> Option<Rc<Chart>> {
    let open = state().get_clone()?;
    let list = playlist().get_clone()?;
    let k = list.charts.iter().position(|chart| chart.id == open.chart.id)?;
    list.charts.get(k.checked_add_signed(by)?).cloned()
}

fn suspended() -> Signal<Option<usize>> {
    SUSPENDED.with(|s| *s)
}

fn layer() -> Signal<(f32, bool)> {
    LAYER.with(|l| *l)
}

/// Whether the song screen is sinking away under a page or rising back
/// from under it. Tracked.
fn layering() -> bool {
    progress(layer().get().0, super::PAGE_TIME) < 1.
}

/// Where the song screen is in a push over it or a pop back to it: its
/// offset in px and its opacity, as the shell moves the page below.
/// Tracked.
fn layer_motion() -> (f32, f32) {
    let (at, over) = layer().get();
    let p = progress(at, super::PAGE_TIME);
    if over {
        let e = cubic_out(p);
        (super::SINK * e, 1. - e)
    } else {
        let q = (1. - p).powi(3);
        (super::SINK * q, 1. - q)
    }
}

/// Whether `page` lies under the song screen while a page pushed over
/// the screen comes or goes: it stays out of sight then, so only the song
/// screen shows going and coming back. Tracked.
pub fn beneath(page: super::Page) -> bool {
    let Some(at) = suspended().get() else { return false };
    let s = shell();
    let stack = s.stack.get_clone();
    if !(state().get_clone().is_some_and(|open| !open.closing) && at > 0 && stack.get(at - 1) == Some(&page)) {
        return false;
    }
    // The same page can also be over the screen (a profile opened from a
    // song screen opened from a profile): shown then, and while it leaves.
    let over = stack.len() > at && stack.last() == Some(&page);
    let leaving = s.leaving.get() == Some(page) && progress(s.transition.get().0, super::PAGE_TIME) < 1.;
    !over && !leaving
}

/// Whether the song screen is open and showing (not hidden under a page
/// pushed over it). Tracked.
pub fn showing() -> bool {
    state().get_clone().is_some() && !hidden()
}

/// Whether the song screen is closed or closing. Tracked.
pub fn closed() -> bool {
    state().get_clone().is_none_or(|open| open.closing)
}

/// Whether a page pushed over the song screen hides it. Tracked.
fn hidden() -> bool {
    suspended().get().is_some_and(|at| shell().stack.get_clone().len() > at)
}

/// Put the song screen under a page about to be pushed (a player's
/// profile): it sinks away as that page rises, as a page under a pushed
/// page does, and rises back, as it was, once that page is popped.
pub fn suspend() {
    if state().get_clone_untracked().is_some_and(|open| !open.closing) {
        suspended().set(Some(shell().stack.get_clone_untracked().len()));
    }
}

pub fn mods() -> Signal<[bool; 9]> {
    ACTIVE_MODS.with(|mods| *mods)
}

fn board() -> Signal<Load<Rc<[Record]>>> {
    BOARD.with(|board| *board)
}

/// The open chart's note count: from a leaderboard record, or estimated.
pub fn notes(chart: &Chart) -> u32 {
    if chart.local() {
        return data::demo_notes(chart);
    }
    board()
        .get_clone_untracked()
        .ready()
        .and_then(|rows| rows.first().map(Record::notes))
        .filter(|&n| n > 0)
        .unwrap_or((600. + chart.difficulty * 60.) as u32)
}

/// Forget the song screen a previous visit left open.
pub fn reset() {
    SAVED.with_borrow_mut(Vec::clear);
    state().set(None);
    side().set(None);
    suspended().set(None);
    layer().set((-10., false));
    mods().set([false; 9]);
}

/// Grow `chart`'s card from `from` (window pixels) into its song screen.
pub fn open(chart: Rc<Chart>, from: Rect) {
    // A screen suspended under a page waits there, and comes back when the
    // screen opened over that page closes.
    if untracked(hidden) {
        if let (Some(open), Some(at)) = (state().get_clone_untracked(), suspended().get_untracked()) {
            let playlist = playlist().get_clone_untracked();
            SAVED.with_borrow_mut(|saved| saved.push(Saved { open, playlist, at }));
        }
        state().set(None);
        side().set(None);
    }
    suspended().set(None);
    layer().set((-10., false));
    if state().get_clone_untracked().is_some() {
        return;
    }
    let chart = data::edited(chart);
    playlist().set(None);
    pull().set((0., -10.));
    slide().set(None);
    state().set(Some(Open { chart: chart.clone(), from, opened: now(), entered: now() + TRANSIT * 0.7, from_side: 0., start: now(), closing: false }));
    load_chart(&chart);
    animate_for(TRANSIT + 0.8);
}

/// [`open`], paging through `list` with a vertical swipe.
pub fn open_in(chart: Rc<Chart>, from: Rect, list: Playlist) {
    let was_open = state().get_clone_untracked().is_some_and(|open| !open.closing) && !untracked(hidden);
    open(chart, from);
    if !was_open && list.charts.len() > 1 {
        playlist().set(Some(list));
    }
}

/// Bring back the song screen saved under the page on top, out of sight
/// under it until that page is popped; then it rises back as it was.
fn restore() {
    if state().try_get_clone_untracked().flatten().is_some() {
        return;
    }
    let depth = shell().stack.get_clone_untracked().len();
    let Some(saved) = SAVED.with_borrow_mut(|saved| if saved.last().is_some_and(|s| s.at < depth) { saved.pop() } else { None }) else {
        return;
    };
    let chart = saved.open.chart.clone();
    RESTORED.set(true);
    batch(|| {
        suspended().set(Some(saved.at));
        layer().set((-10., true));
        playlist().set(saved.playlist);
        pull().set((0., -10.));
        slide().set(None);
        state().set(Some(Open { closing: false, ..saved.open }));
    });
    load_chart(&chart);
}

/// Load what the screen shows for `chart`: its leaderboard and your best.
fn load_chart(chart: &Rc<Chart>) {
    load_board(chart, false);
    if !chart.local() && net::token().is_some() {
        let id = chart.id;
        net::get(&format!("/record/best/{id}"), |best: Result<Record, String>| {
            if let Ok(best) = best {
                data::offer_best(best);
            }
        });
    }
    shell().song.set(Some(chart.id));
}

/// The chart `by` places from the open one in the playlist, if any.
fn neighbor(by: isize) -> Option<Rc<Chart>> {
    let open = state().get_clone_untracked()?;
    let list = playlist().get_clone_untracked()?;
    let k = list.charts.iter().position(|chart| chart.id == open.chart.id)?;
    list.charts.get(k.checked_add_signed(by)?).cloned()
}

/// Follow a vertical swipe on the art; released far or fast enough
/// toward a neighbor, change to it.
fn swipe(event: &mue_macroquad::input::gesture::PanEvent) {
    use mue_macroquad::input::gesture::GesturePhase;
    thread_local! {
        /// The last two positions and times, for the release speed.
        static TRACK: std::cell::Cell<(f32, f32, f32, f32)> = const { std::cell::Cell::new((0., 0., 0., 0.)) };
    }
    let busy = side().get_untracked().is_some()
        || slide().get_clone_untracked().is_some()
        || state().get_clone_untracked().is_none_or(|open| open.closing);
    let y = event.translation.y;
    // Past either end the screen gives, but less and less.
    let toward = if y < 0. { 1 } else { -1 };
    let room = neighbor(toward).is_some();
    let give = |y: f32| if room { y } else { y.signum() * 60. * (1. - (-y.abs() / 160.).exp()) };
    match event.phase {
        GesturePhase::Start | GesturePhase::Update => {
            if busy || playlist().get_clone_untracked().is_none() {
                return;
            }
            TRACK.with(|t| {
                let (_, _, y1, t1) = t.get();
                t.set((y1, t1, y, now()));
            });
            pull().set((give(y), -10.));
            animate_for(0.1);
        }
        GesturePhase::End | GesturePhase::Cancel => {
            let (y0, t0, y1, t1) = TRACK.with(|t| t.replace((0., 0., 0., 0.)));
            let speed = if t1 > t0 { (y1 - y0) / (t1 - t0) } else { 0. };
            let flicked = speed.abs() > 700. && speed.signum() == y.signum() && y.abs() > 24.;
            let next = (event.phase == GesturePhase::End && room && (y.abs() > SWIPE || flicked)).then(|| neighbor(toward)).flatten();
            match next {
                Some(next) => slide_to(next, toward as f32, pull().get_untracked().0),
                None => settle_pull(),
            }
        }
    }
}

/// Ease the pulled screen back to rest.
fn settle_pull() {
    let (y, _) = pull().get_untracked();
    pull().set((y, now()));
    animate_for(0.3);
}

/// Slide the rest of the way from `from` px to `chart`, the next (`way`
/// 1) or previous (-1) one; it takes the open chart's place once there.
fn slide_to(chart: Rc<Chart>, way: f32, from: f32) {
    pull().set((0., -10.));
    slide().set(Some((chart, from, now(), way)));
    animate_for(SLIDE_TIME + 0.1);
}

/// Change to the next (`by` 1) or previous (-1) chart in the playlist, as
/// a swipe would: the arrow keys and the mouse wheel.
pub fn step(by: isize) {
    let busy = side().get_untracked().is_some()
        || slide().get_clone_untracked().is_some()
        || pull().get_untracked().1 < 0. && pull().get_untracked().0 != 0.
        || state().get_clone_untracked().is_none_or(|open| open.closing)
        || untracked(hidden);
    if busy {
        return;
    }
    if let Some(next) = neighbor(by) {
        slide_to(next, by as f32, 0.);
    } else {
        // Nothing that way: the art gives a little and settles.
        pull().set((-(by as f32) * 36., now()));
        animate_for(0.3);
    }
}

/// Show `chart` in place of the open one once its art has slid in: the
/// art is where the open one's was, and the title settles from `from_side`
/// (1 below, -1 above).
fn change_to(chart: Rc<Chart>, from_side: f32) {
    let Some(open) = state().get_clone_untracked() else { return };
    let chart = data::edited(chart);
    batch(|| {
        slide().set(None);
        pull().set((0., -10.));
        state().set(Some(Open { chart: chart.clone(), entered: now(), from_side, ..open }));
    });
    load_chart(&chart);
    animate_for(SWAP_TIME + 0.1);
}

fn load_board(chart: &Chart, purity: bool) {
    let slot = board();
    if chart.local() {
        let rows: Rc<[Record]> = data::demo_leaderboard(chart).into_iter().map(|(_, r)| r).collect();
        slot.set(Load::Ready(rows));
        return;
    }
    slot.set(Load::Loading);
    let id = chart.id;
    net::get(&format!("/record/list15/{id}{}", if purity { "?std=true" } else { "" }), move |rows: Result<Vec<Record>, String>| {
        // Another chart may have opened meanwhile.
        if OPEN.with(|o| o.get_clone_untracked().is_some_and(|o| o.chart.id == id)) {
            // Start on the players and their avatars now, so the panel
            // shows them when it opens rather than one request later.
            if let Ok(rows) = &rows {
                for row in rows {
                    prefetch_avatar(row.player);
                }
            }
            slot.set(match rows {
                Ok(rows) => Load::Ready(rows.into()),
                Err(error) => Load::Failed(error.into()),
            });
        }
    });
}

/// Load player `id` and, once known, their avatar at the size rows use.
fn prefetch_avatar(id: i32) {
    let user = data::user(id);
    let fetch = |user: Load<Rc<data::User>>| {
        if let Some(url) = user.ready().and_then(|u| u.avatar.clone()) {
            let _ = net::image(&url, 256);
        }
    };
    if user.get_clone_untracked().ready().is_some() {
        fetch(user.get_clone_untracked());
    } else {
        Scope::null().run(|| watch(*user, move |user| fetch(user.get_clone())));
    }
}

/// Close the song screen (or its side panel first).
pub fn close() {
    if let Some((which, _, false)) = side().get_untracked() {
        side().set(Some((which, now(), true)));
        animate_for(SIDE_TIME);
        return;
    }
    if slide().get_clone_untracked().is_some() {
        return;
    }
    let Some(open) = state().get_clone_untracked().filter(|open| !open.closing) else { return };
    // Into the card of the chart shown now, which a swipe may have changed.
    let from = playlist().get_clone_untracked().and_then(|list| (list.locate)(open.chart.id)).unwrap_or(open.from);
    pull().set((0., -10.));
    state().set(Some(Open { start: now(), closing: true, from, ..open }));
    animate_for(TRANSIT + 0.1);
}

/// Close the screen into `rect` (a place on the page beneath it, such as
/// a room's chart card) rather than into the card it opened from.
pub fn close_into(rect: Rect) {
    side().set(None);
    let Some(open) = state().get_clone_untracked().filter(|open| !open.closing) else { return };
    pull().set((0., -10.));
    state().set(Some(Open { start: now(), closing: true, from: rect, ..open }));
    animate_for(TRANSIT + 0.1);
}

/// Whether the song screen covers the whole window: open, grown, and not
/// closing. What lies below need not be drawn then.
pub fn covering() -> ReadSignal<bool> {
    let open = state();
    computed(move |_| !hidden() && !layering() && open.get_clone().is_some_and(|open| !open.closing && progress(open.start, TRANSIT) >= 1.))
}

/// How much of the growing art shows over its card, 0 to 1: it fades in
/// over the card in the first part of the grow, and back out into the card
/// in the last part of the shrink, so neither end swaps one for the other.
fn art_share(open: &Open) -> f32 {
    let x = progress(open.start, TRANSIT);
    if open.closing { (1. - (x - 0.55) / 0.45).clamp(0., 1.) } else { (x / 0.3).clamp(0., 1.) }
}

/// The opacity of `chart`'s card: it gives way to its art while that is
/// open as the song screen. The art lies over the card, so the card stays
/// whole until the art has faded in, and is whole again before the art
/// fades out: the two never show through each other.
pub fn card_opacity(chart: i32) -> ReadSignal<f32> {
    let open = state();
    computed(move |_| match open.get_clone() {
        // Under a page pushed over the screen (a profile listing the same
        // chart), the card shows.
        Some(_) if hidden() || (suspended().get().is_some() && layering()) => 1.,
        Some(open) if open.chart.id == chart => {
            let x = progress(open.start, TRANSIT);
            if open.closing { ((x - 0.35) / 0.2).clamp(0., 1.) } else if x >= 0.3 { 0. } else { 1. }
        }
        _ => 1.,
    })
}

/// Open `which`, or close it when it is the open one. With another panel
/// open, the panel stays and its content slides over to `which`.
fn toggle_side(which: Side) {
    match side().get_untracked() {
        Some((open, _, false)) if open == which => close(),
        Some((open, start, false)) => {
            side().set(Some((which, start, false)));
            switch().set((now(), Some(open), which));
            animate_for(SWITCH_TIME + 0.05);
        }
        _ => {
            side().set(Some((which, now(), false)));
            switch().set((-10., None, which));
            animate_for(SIDE_TIME);
        }
    }
}

const SWITCH_TIME: f32 = 0.36;

/// The art's shade: a soft band of white light that crosses it every 12
/// seconds (while `live`), and the darkening toward the bottom and the
/// left (at `strength`, 0 to 1), as one shader pass instead of three
/// translucent layers filled over the whole window. It is drawn at the
/// node's opacity, as other shapes are.
const ART_SHADE: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 v_pos;
varying lowp vec4 v_color;
uniform vec4 u_rect;
uniform vec3 u_sweep;
uniform float u_strength;
void main() {
    vec2 uv = (v_pos - u_rect.xy) / max(u_rect.zw, vec2(1.0));
    // The band: 30 % of the width wide, turned 0.35 rad, centered at
    // u_sweep.x pixels from the left, brightest along its middle.
    vec2 n = vec2(cos(0.35), sin(0.35));
    vec2 c = vec2(u_rect.x + u_sweep.x, u_rect.y + u_rect.w * 0.5);
    float d = abs(dot(v_pos - c, n));
    float light = u_sweep.z * clamp(1.0 - d / max(u_sweep.y, 1.0), 0.0, 1.0);
    float down = u_strength * (uv.y < 0.55 ? mix(0.45, 0.5, uv.y / 0.55) : mix(0.5, 0.88, (uv.y - 0.55) / 0.45));
    float left = u_strength * 0.35 * clamp(1.0 - uv.x / 0.6, 0.0, 1.0);
    float keep = (1.0 - down) * (1.0 - left);
    float alpha = 1.0 - (1.0 - light) * keep;
    // The vertex color carries the node's opacity: the shade fades with
    // the screen as a page goes over it.
    gl_FragColor = vec4(vec3(light * keep / max(alpha, 0.0001)), alpha * v_color.a);
}
"#;

fn art_shade(live: ReadSignal<bool>, time: ReadSignal<f32>, strength: ReadSignal<f32>) -> Node {
    use macroquad::prelude::{UniformDesc, UniformType};
    use mue_macroquad::paint::material::UiMaterial;
    let material = Rc::new(
        UiMaterial::new(ART_SHADE, vec![UniformDesc::new("u_sweep", UniformType::Float3), UniformDesc::new("u_strength", UniformType::Float1)], Vec::new()).expect("the art shade compiles"),
    );
    let handle = NodeHandle::new();
    let shader = material.clone();
    let mut node = mue_macroquad::node::shader_box(material)
        .node_handle(handle)
        .style(style! { position: absolute; inset: 0px; pointer-events: none; });
    // A uniform, not a transform: moving the light changes no geometry.
    node.style_mut().on_update.append(move |_: &f32| {
        let w = handle.rect().map_or(0., |r| r.w);
        let (x, alpha) = if live.get_untracked() {
            let band = 0.3 * w;
            (((time.get_untracked() / 12.).fract() * 1.8 - 0.4) * band + band / 2., 0.07)
        } else {
            (0., 0.)
        };
        shader.set_uniform("u_sweep", macroquad::math::vec3(x, 0.15 * w, alpha));
        shader.set_uniform("u_strength", strength.get_untracked());
    });
    node.into_node()
}

/// The growing (or shrinking) art. At rest it drifts and pans slowly, a
/// soft light sweeps across it, and the edges darken.
/// Whether the screen opens from a list's row (shorter than any card)
/// rather than from a card.
fn from_row(open: &Open) -> bool {
    open.from.h < 90.
}

fn transit(viewport: ReadSignal<mue_macroquad::app::viewport::Viewport>) -> Node {
    let open = state();
    let geometry = computed(move |_| {
        let open = open.get_clone()?;
        let v = viewport.get();
        let x = progress(open.start, TRANSIT);
        if open.closing && x >= 1. {
            return None;
        }
        let p = if open.closing { (1. - x).powi(4) } else { quart_out(x) };
        let to = Rect::new(0., 0., v.width, v.height);
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let r = Rect::new(lerp(open.from.x, to.x), lerp(open.from.y, to.y), lerp(open.from.w, to.w), lerp(open.from.h, to.h));
        Some((r, p, art_share(&open)))
    });
    // From a list's row, far wider than any cover, the art would show as a
    // thin crop of itself: there the row's place turns into the art's
    // black acrylic first, and the art itself fades in over it as the
    // screen opens (and out of it first as it closes into the row).
    let sharp = computed(move |_| {
        let Some(open) = open.get_clone() else { return 1. };
        if !from_row(&open) {
            return 1.;
        }
        let smooth = |x: f32| {
            let x = x.clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        let x = progress(open.start, TRANSIT);
        if open.closing { 1. - smooth(x / 0.5) } else { smooth((x - 0.25) / 0.55) }
    });
    // Clear the state once the shrink has finished.
    watch(geometry, move |geometry| {
        if geometry.get().is_none() && open.get_clone_untracked().is_some_and(|o| o.closing) {
            open.set(None);
            shell().song.set(None);
            side().set(None);
            // Not from inside this watch, which then would not see the
            // next close.
            mue_macroquad::app::runtime::set_timeout(0., restore);
        }
    });
    let part = move |f: fn(Rect) -> f32| geometry.map(move |g| px(g.map_or(0., |(r, _, _)| f(r))));
    let chart = open.map(|o| o.map(|o| o.chart));
    // A swipe moves the art with the finger, the neighbor's art following
    // edge to edge from the side it comes in from, like a vertical pager;
    // let go past the point of changing (or an arrow key, or the wheel), it
    // slides the rest of the way and the neighbor takes the open chart's
    // place.
    let moved = computed(|_| offset());
    let shift = moved.map(|(y, _)| y);
    let incoming = moved.map(|(_, incoming)| incoming.map(|(chart, _)| chart));
    let way = moved.map(|(_, incoming)| incoming.map_or(1., |(_, way)| way));
    let strip = move |new: bool| {
        let shown: ReadSignal<Option<Rc<Chart>>> = if new { incoming } else { chart };
        let place = computed(move |_| {
            let y = shift.get();
            let mut ops = vec![TransformOp::Translate(px(0.), px(y))];
            if new {
                ops.push(TransformOp::Translate(px(0.), percent(100. * way.get())));
            }
            Transform(ops)
        });
        flexbox()
            .style(style! {
                position: absolute; inset: 0px; overflow: hidden;
                display: {shown.map(|c| if c.is_some() { Display::Flex } else { Display::None })};
            })
            .transform_list(place)
            .children(keyed(shown, |chart| match chart {
                Some(chart) => cover(chart, true),
                None => flexbox().into_node(),
            }))
    };
    // A slow drift and pan of the art (a 30 s loop), as on a cover.
    // Only while the screen shows: a transform changing under a hidden
    // screen would still have the whole window laid out every frame.
    let time = use_time();
    let live = computed(move |_| geometry.get().is_some() && !hidden());
    // The drift grows in with the card (none at the card's size, so the
    // art meets its card exactly) and, under a page pushed over the
    // screen, holds where it was instead of snapping back.
    let drift = computed(move |before: Option<&Transform>| {
        if !live.get() {
            return before.cloned().unwrap_or_else(|| Transform(vec![]));
        }
        let k = geometry.get().map_or(0., |(_, p, _)| p);
        let a = time.get() * std::f32::consts::TAU / 30.;
        let s = 1. + k * (0.06 + 0.03 * a.sin());
        Transform(vec![
            TransformOp::Translate(percent(k * 1.6 * a.cos()), percent(k * 1.2 * (a * 0.7).sin())),
            TransformOp::Scale(s, s),
        ])
    });
    // The shade darkens as the card grows into the screen and lifts as it
    // shrinks back, so the art meets its card as bright as the card is.
    let strength = geometry.map(|g| g.map_or(0., |(_, p, _)| p));
    flexbox()
        .style(style! {
            position: absolute;
            display: {geometry.map(|g| if g.is_some() { Display::Flex } else { Display::None })};
        })
        .opacity(geometry.map(|g| g.map_or(0., |(_, _, share)| share)))
        .inset_left(part(|r| r.x))
        .inset_top(part(|r| r.y))
        .width(part(|r| r.w))
        .height(part(|r| r.h))
        // Swiped up or down, the playlist's next or previous chart.
        .on_pan(swipe)
        .on_update(move |_: &f32| {
            HEIGHT.set(viewport.get_untracked().height);
            // A slide that has arrived hands the screen to its chart.
            if let Some((chart, _, start, way)) = slide().get_clone_untracked()
                && now() - start >= SLIDE_TIME
            {
                change_to(chart, way);
            }
        })
        // The wheel pages too, one chart a notch.
        .on_wheel_event(|event: &mue_macroquad::input::wheel::WheelEvent| {
            let dy = event.remaining_delta().y;
            if dy != 0. {
                step(if dy < 0. { 1 } else { -1 });
                event.consume_delta(event.remaining_delta());
            }
        })
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; overflow: hidden; })
                .style(style! { border-radius: {geometry.map(|g| px(4. * (1. - g.map_or(1., |(_, p, _)| p))))}; })
                .children((
                    // The acrylic, only while the art is not whole.
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                        .opacity(sharp.map(|s| if s < 1. { 1. } else { 0. }))
                        // As dark as the row's own frosted art (see
                        // `cover_glass`), so the row does not darken on
                        // its way to the screen.
                        .children(keyed(chart, |chart| match chart {
                            Some(chart) => super::widgets::blurred_cover(chart, 0.6),
                            None => flexbox().into_node(),
                        })),
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; })
                        .opacity(sharp)
                        .transform_list(drift)
                        .children((strip(false), strip(true))),
                    // A grid card's own darkening toward its title, at the
                    // card's size, giving way to the screen's shade as the
                    // art grows: the art meets the card as dark as the card
                    // is, instead of flashing brighter.
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                        .opacity(computed(move |_| {
                            let big = open.get_clone().is_some_and(|o| o.from.w >= 150. && !from_row(&o));
                            if big { 1. - geometry.get().map_or(1., |(_, p, _)| p) } else { 0. }
                        }))
                        .background(super::widgets::card_shade()),
                )),
            // The light sweeping across and the darkening at the bottom and
            // left, where the text sits, in one pass over the art. Outside
            // the rounded clip, which a custom material is not drawn under.
            art_shade(live, time, strength),
        ))
        .into_node()
}

/// The panel buttons as one segmented control: a white highlight slides
/// to the open panel's button (and fades in on the first), and each label
/// turns dark as the highlight covers it.
fn panel_tabs() -> Node {
    let set = icons();
    let tabs: [(Prop<Rc<str>>, Side, Option<mue_macroquad::paint::shader::SharedTexture>); 3] = [
        (t("song", "ldb"), Side::Leaderboard, Some(set.leaderboard.clone())),
        (d("info"), Side::Info, Some(set.info.clone())),
        (t("song", "mods"), Side::Mods, Some(set.r#mod.clone())),
    ];
    let row = super::tour::spot("song.tabs");
    let handles = [NodeHandle::new(), NodeHandle::new(), NodeHandle::new()];
    let x = Anim::new(0.);
    let w = Anim::new(0.);
    let shown = Anim::new(0.);
    // Where button `k` lies in the row, in pixels.
    let place = move |k: usize| -> Option<(f32, f32)> {
        let (r, b) = (row.rect()?, handles[k].rect()?);
        Some((b.x - r.x, b.w))
    };
    let open_tab = computed(move |_| side().get().and_then(|(open, _, closing)| (!closing).then_some(open)).and_then(|open| [Side::Leaderboard, Side::Info, Side::Mods].iter().position(|s| *s == open)));
    watch(open_tab, move |tab| match tab.get() {
        Some(k) => {
            let Some((px, pw)) = place(k) else { return };
            if untracked(|| shown.get()) <= 0.01 {
                // From nothing: appear on the button, no slide.
                x.go(px, 0.);
                w.go(pw, 0.);
            } else {
                x.go(px, SWITCH_TIME);
                w.go(pw, SWITCH_TIME);
            }
            shown.go(1., 0.2);
        }
        None => shown.go(0., 0.2),
    });
    let count = mods().map(|m| m.iter().filter(|on| **on).count());
    let buttons = tabs
        .into_iter()
        .enumerate()
        .map(|(k, (text, which, texture))| {
            // How much of this button the highlight covers, 0 to 1.
            let covered = computed(move |_| {
                // Read the highlight first: the buttons have no place yet
                // the first time this runs.
                let (hx, hw, alpha) = (x.get(), w.get(), shown.get());
                let Some((px, pw)) = place(k) else { return 0. };
                let overlap = ((px + pw).min(hx + hw) - px.max(hx)).max(0.);
                overlap / pw.max(1.) * alpha
            });
            let ink = covered.map(|c| {
                let (a, b) = (Color::new(1., 1., 1., 1.), Color::new(0.3, 0.3, 0.3, 1.));
                let mix = |p: f32, q: f32| p + (q - p) * c;
                Brush::Solid(Color::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), 1.))
            });
            let mut row: Vec<Node> = Vec::new();
            if let Some(texture) = texture {
                row.push(image(texture).object_fill().style(style! { flex-shrink: 0; width: 19px; height: 19px; }).color(ink.clone()).into_node());
            }
            row.push(label(text, 22.).color(ink).into_node());
            if which == Side::Mods {
                row.push(mod_count(count));
            }
            card()
                .node_handle(handles[k])
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { gap: 6px; padding: 0px 12px; height: 39px; })
                .on_activate(move || toggle_side(which))
                .children(row)
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .node_handle(row)
        .style(style! { position: relative; flex-direction: row; align-items: center; border-radius: 999px; background: {dim(0.45)}; })
        // A button that changes width (the mod count growing into Mods)
        // takes the highlight with it once the highlight has settled.
        .on_update(move |_: &f32| {
            let Some((px, pw)) = open_tab.get_untracked().and_then(place) else { return };
            if x.settled() && w.settled() && ((x.target() - px).abs() > 0.5 || (w.target() - pw).abs() > 0.5) {
                x.go(px, 0.);
                w.go(pw, 0.);
            }
        })
        .children((
            flexbox()
                .style(style! { position: absolute; top: 0px; bottom: 0px; border-radius: 999px; background: {paper(1.)}; pointer-events: none; })
                .inset_left(computed(move |_| px(x.get())))
                .width(computed(move |_| px(w.get())))
                .opacity(computed(move |_| shown.get())),
            buttons,
        ))
        .into_node()
}

/// The number of mods on, in a dot on the Mods button's top right corner:
/// it grows in when the first mod turns on, pops when the number changes,
/// and shrinks away when the last turns off. It lies over the button, so
/// the button never changes width.
fn mod_count(count: ReadSignal<usize>) -> Node {
    let shown = Anim::new(if count.get_untracked() > 0 { 1. } else { 0. });
    let popped = signal(-10_f32);
    let last = std::cell::Cell::new(count.get_untracked());
    watch(count, move |count| {
        let n = count.get();
        let before = last.replace(n);
        shown.go(if n > 0 { 1. } else { 0. }, 0.28);
        if n > 0 && before > 0 && n != before {
            popped.set(now());
            animate_for(0.3);
        }
    });
    // While shrinking away the dot keeps the last number it showed.
    let kept = std::cell::Cell::new(count.get_untracked().max(1));
    let text = computed(move |_| {
        let n = count.get();
        if n > 0 {
            kept.set(n);
        }
        Rc::<str>::from(kept.get().to_string())
    });
    let side = 20.;
    let p = computed(move |_| shown.get());
    let pop = computed(move |_| {
        let x = progress(popped.get(), 0.28);
        if x >= 1. { 0. } else { (x * std::f32::consts::PI).sin() * (1. - x) }
    });
    flexbox()
        .style(style! { position: absolute; top: -6px; right: -6px; align-items: center; justify-content: center; pointer-events: none; })
        .width(side)
        .height(side)
        .children(
            flexbox()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
                .width(side)
                .height(side)
                .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
                .opacity(p)
                .transform_list(computed(move |_| {
                    let s = p.get() * (1. + 0.3 * pop.get());
                    Transform(vec![TransformOp::Scale(s, s)])
                }))
                .children(label(text, 16.)),
        )
        .into_node()
}

/// Whether the player may edit `chart`: a local chart, or their own.
fn editable(chart: &Chart) -> bool {
    chart.local() || data::store().me.get_clone_untracked().is_some_and(|me| Some(me.id) == chart.uploader)
}

fn top_bar(chart: Rc<Chart>, start: ReadSignal<f32>) -> Node {
    let favorite = signal(chart.id.rem_euclid(3) == 0);
    let (alpha, lift) = rise(start, 0.);
    let report_chart = chart.clone();
    let pills = vec![
        panel_tabs(),
        // Calibration is a tool for the player, not for this chart: it
        // sits with the screen's other tools instead of the chart's actions.
        card()
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; background: {dim(0.45)}; })
            .style(style! { gap: 6px; padding: 0px 12px; height: 39px; })
            .on_activate(super::calibrate)
            .children((icon("clock", 17., paper(1.)), label(t("song", "offset"), 22.)))
            .into_node(),
    ];
    let bar = NodeHandle::new();
    flexbox()
        .node_handle(bar)
        .opacity(alpha)
        .transform_list(lift)
        .style(style! { position: absolute; flex-direction: row; align-items: center; })
        .style(style! { right: 17px; top: 25px; gap: 7px; })
        // Its left edge, for the side panel (see side_panels).
        .on_update(move |_: &f32| {
            if let Some(rect) = bar.rect()
                && (rect.x - top_bar_left().get_untracked()).abs() > 0.5
            {
                top_bar_left().set(rect.x);
            }
        })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children(pills),
            icon_button("flag", 39., move || super::report::open(super::report::Target::Chart(report_chart.clone()))),
            card()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; background: {dim(0.45)}; width: 39px; height: 39px; })
                .on_activate(move || {
                    favorite.toggle();
                    if favorite.get_untracked() {
                        super::note_done(text_now("song", "fav-added"));
                    }
                })
                .children(keyed(favorite, |&on| {
                    if on {
                        glyph(&icons().star, 22., Brush::Solid(Color::from_rgba(255, 193, 7, 255)))
                    } else {
                        glyph(&icons().star_outline, 22., paper(1.))
                    }
                })),
        ))
        .into_node()
}

/// Rises 0.04 units and fades in `delay` seconds after the screen appears.
fn rise(start: ReadSignal<f32>, delay: f32) -> (Prop<f32>, Prop<Transform>) {
    let p = computed(move |_| cubic_out(progress(start.get() + delay, 0.45)));
    (p.into(), p.map(|p| Transform(vec![TransformOp::Translate(px(0.), px(22. * (1. - p)))])).into())
}

/// The uploader: avatar and name, opening their profile.
fn uploader(id: i32, size: f32) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        // The name ends about as far in as the avatar's middle sits.
        .style(style! { gap: 7px; padding: 2px 12px 2px 2px; })
        .background(dim(0.35))
        .on_activate(move || super::profile::open(id))
        .children((player_avatar(id, 12.), player_name(id, size)))
        .into_node()
}

/// A dark pill with an icon: Practice, Review, Edit.
fn pill_button(name: &'static str, text: Prop<Rc<str>>, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: 4px; padding: 0px 11px; })
        .background(dim(0.4))
        .height(34.)
        .on_activate(action)
        .children((icon(name, 15., paper(0.85)), label(text, 19.)))
        .into_node()
}

/// Level, state, and rating; the title; the credits (composer, charter,
/// illustrator) on one line; the uploader and the practice and offset
/// buttons.
fn info_block(chart: Rc<Chart>, start: ReadSignal<f32>) -> Node {
    let (alpha, lift) = rise(start, 0.08);
    let credit = |name: &'static str, value: Rc<str>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; min-width: 0px; flex-shrink: 1; gap: 4px; })
            .children((icon(name, 15., paper(0.55)), label(value, 19.).style(style! { text-overflow: ellipsis; min-width: 0px; })))
    };
    let practice_chart = chart.clone();
    let mut actions = vec![
        match chart.uploader {
            Some(id) => uploader(id, 18.),
            None => flexbox().into_node(),
        },
        pill_button("target", t("song", "exercise"), move || super::play::start_practice(practice_chart.clone())),
        if chart.state == State::Unreviewed {
            pill_button("check", d("review"), || toggle_side(Side::Review))
        } else {
            pill_button("users", d("board"), || toggle_side(Side::Board))
        },
    ];
    if editable(&chart) {
        actions.push(pill_button("pencil", t("chart_info", "edit-chart"), || toggle_side(Side::Edit)));
    }
    flexbox()
        .style(style! { position: absolute; flex-direction: column; })
        .style(style! { left: 34px; bottom: 34px; gap: 8px; width: 672px; })
        .opacity(alpha)
        .transform_list(lift)
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: 7px; })
                .children((level_pill(&chart, 19., true), state_badge(chart.state, 18.), rating(&chart, 19., true))),
            bold(chart.name.clone(), 58.).style(style! { text-overflow: ellipsis; max-width: 100%; }),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; max-width: 100%; })
                .style(style! { gap: 17px; })
                .children((credit("music", chart.composer.clone()), credit("pen-tool", chart.charter.clone()), credit("palette", chart.illustrator.clone()))),
            flexbox()
                .node_handle(super::tour::spot("song.tools"))
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: 7px; margin-top: 4px; })
                .children(actions),
        ))
        .into_node()
}

/// The clear (AP or FC) as a small chip, or nothing.
pub fn clear_chip(best: &Record, size: f32) -> Node {
    match Clear::of(best) {
        Clear::Played => flexbox().into_node(),
        clear => flexbox()
            .style(style! { align-items: center; justify-content: center; border-radius: 4px; flex-shrink: 0; })
            .style(style! { padding: {(px(size * 0.275), px(0.))}; })
            .height(size * 0.875)
            .background(Brush::Solid(clear.color()))
            .children(bold(clear.label(), size * 0.9).color(chosen_text()).line_height(size * 0.875))
            .into_node(),
    }
}

mue::core::local! {
    /// Where the results screen shrinks into when it closes: your best's
    /// card, or the Play pill before you have one (window pixels).
    static LANDING: Signal<Rect> = Scope::null().run(|| signal(Rect::new(0., 0., 0., 0.)));
    /// A new best to celebrate on its card: the chart, the score before,
    /// and when.
    static CELEBRATE: Signal<Option<(i32, u32, f32)>> = Scope::null().run(|| signal(None));
}

/// Where the results screen lands on the song screen (see `LANDING`).
/// Tracked: the best's card appears once a first best is set.
pub fn landing() -> ReadSignal<Rect> {
    LANDING.with(|l| **l)
}

/// Celebrate a new best on `chart`'s card, counting up from `before`,
/// `delay` seconds from now (the card shows `before` until then).
pub fn celebrate(chart: i32, before: u32, delay: f32) {
    CELEBRATE.with(|c| c.set(Some((chart, before, now() + delay))));
    animate_for(delay + 2.6);
}

/// Keep `LANDING` on the node of `handle` while `active`.
fn track_landing(handle: NodeHandle, active: impl Fn() -> bool + 'static) -> impl FnMut(&f32) + 'static {
    move |_: &f32| {
        if active()
            && let Some(rect) = handle.rect()
            && LANDING.with(|l| l.get_untracked()) != rect
        {
            LANDING.with(|l| l.set(rect));
        }
    }
}

/// Your best and the Play pill.
fn play_block(chart: Rc<Chart>, appeared: ReadSignal<f32>, entered: ReadSignal<f32>, leaving: ReadSignal<f32>) -> Node {
    let (alpha, lift) = rise(appeared, 0.16);
    let best_p = computed(move |_| cubic_out(progress(entered.get() + 0.16, 0.45)));
    let active = mods();
    let id = chart.id;
    let best = computed(move |_| data::best(id));
    let best_card = keyed(best, move |best| match best {
        Some(best) => {
            let best = best.clone();
            let handle = NodeHandle::new();
            // A new best counts up from the old score in COUNT seconds, and
            // the badge follows the counting score, popping at each grade it
            // passes. When the count lands the badge lands too, harder the
            // higher the grade (from V a flash behind it, from S a band of
            // light across the card), and then the clear and the date come
            // in. "+N" shows for a while.
            const COUNT: f32 = 1.;
            let party = computed(move |_| CELEBRATE.with(|c| c.get()).filter(|(chart, _, _)| *chart == id));
            let start = computed(move |_| party.get().map(|(_, _, at)| at + 0.1));
            let t = computed(move |_| start.get().map_or(1., |at| progress(at, COUNT)));
            let (score, full_combo) = (best.score, best.full_combo);
            let counted = computed(move |_| {
                let from = party.get().map_or(score, |(_, before, _)| before);
                (from as f32 + (score as f32 - from as f32) * cubic_out(t.get())).round() as u32
            });
            let shown_score = counted.map(|n| Rc::<str>::from(format!("{n:07}")));
            // FC only once the count lands: the clear comes in then.
            let grade = computed(move |_| data::Grade::of(counted.get(), full_combo && t.get() >= 1.));
            // When the badge last moved up a grade, and to which (0 F to 7 φ).
            let passed = signal((-10_f32, 0_usize));
            let last = std::cell::Cell::new(grade.get_untracked().badge());
            watch(grade, move |grade| {
                let level = grade.get().badge();
                if level != last.replace(level) && untracked(|| party.get().is_some()) {
                    passed.set((now(), level));
                    animate_for(0.4);
                }
            });
            let level = best.grade().badge() as f32;
            // The landing: 0 to 1 over 0.45 s after the count, -1 before.
            let land = computed(move |_| match start.get() {
                Some(at) if t.get() >= 1. => progress(at + COUNT, 0.45),
                _ => -1.,
            });
            let pop = computed(move |_| {
                let (at, passed_level) = passed.get();
                let x = progress(at, 0.3);
                let step = if x < 1. { (0.06 + 0.02 * passed_level as f32) * (x * std::f32::consts::PI).sin() } else { 0. };
                let x = land.get();
                let landing = if (0. ..1.).contains(&x) { (0.05 + 0.04 * level) * (x * std::f32::consts::PI).sin() * (1. - x) } else { 0. };
                1. + step + landing
            });
            let flash = computed(move |_| {
                let x = land.get();
                if level >= 5. && (0. ..1.).contains(&x) { (1. - x) * (0.35 + 0.15 * (level - 5.)) } else { 0. }
            });
            let sweep = computed(move |_| match start.get() {
                Some(at) if level >= 4. && t.get() >= 1. => progress(at + COUNT, 0.9),
                _ => -1.,
            });
            // The clear and the date, after the landing.
            let after = computed(move |_| start.get().map_or(1., |at| cubic_out(progress(at + COUNT + 0.15, 0.35))));
            let gain = computed(move |_| party.get().map(|(_, before, at)| (score.saturating_sub(before), at)));
            let gain_alpha = computed(move |_| gain.get().map_or(0., |(_, at)| {
                let x = progress(at, 3.) * 3.;
                (x / 0.3).clamp(0., 1.) * (1. - ((x - 2.2) / 0.4).clamp(0., 1.))
            }));
            panel()
                .node_handle(handle)
                .on_update(track_landing(handle, || true))
                .style(style! { flex-direction: row; align-items: center; overflow: hidden; })
                .style(style! { gap: 12px; padding: 10px 12px; margin-bottom: 9px; })
                .children((
                    // The band of light.
                    flexbox()
                        .style(style! { position: absolute; top: -20%; bottom: -20%; width: 35%; pointer-events: none; })
                        .opacity(sweep.map(|x| if (0. ..1.).contains(&x) { 1. } else { 0. }))
                        .transform_list(sweep.map(|x| Transform(vec![TransformOp::Translate(percent(-100. + 400. * x.max(0.)), px(0.)), TransformOp::Rotate(0.3)])))
                        .background(linear_gradient(
                            (0., 0.5),
                            (1., 0.5),
                            [
                                ColorStop::new(0., Color::new(1., 1., 1., 0.)),
                                ColorStop::new(0.5, Color::new(1., 1., 1., 0.12 + 0.04 * (level - 4.).max(0.))),
                                ColorStop::new(1., Color::new(1., 1., 1., 0.)),
                            ],
                        )),
                    flexbox()
                        .style(style! { position: relative; align-items: center; justify-content: center; })
                        .children((
                            // The flash behind the badge, growing as it fades.
                            flexbox()
                                .style(style! { position: absolute; border-radius: 999px; pointer-events: none; width: 67px; height: 67px; })
                                .background(Brush::Solid(Color::new(1., 1., 1., 1.)))
                                .opacity(flash)
                                .transform_list(land.map(|x| {
                                    let s = 0.6 + 0.9 * x.clamp(0., 1.);
                                    Transform(vec![TransformOp::Scale(s, s)])
                                })),
                            flexbox()
                                .transform_list(pop.map(|s| Transform(vec![TransformOp::Scale(s, s)])))
                                .children(keyed(grade, |grade| rank_badge(*grade, 67.))),
                        )),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 2px; }).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children((
                            caption(d("my-best")),
                            flexbox()
                                .opacity(after)
                                .transform_list(after.map(|a| Transform(vec![TransformOp::Translate(px(-6. * (1. - a)), px(0.))])))
                                .children(clear_chip(&best, 15.)),
                            label(gain.map(|g| Rc::<str>::from(g.map_or(String::new(), |(n, _)| format!("+{n}")))), 16.)
                                .color(Brush::Solid(Color::from_rgba(0x8F, 0xE3, 0x9E, 255)))
                                .opacity(gain_alpha),
                        )),
                        digits(shown_score, 38.),
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; gap: 11px; })
                            .opacity(after)
                            .transform_list(after.map(|a| Transform(vec![TransformOp::Translate(px(0.), px(6. * (1. - a)))])))
                            .children((
                                label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 19.),
                                flexbox().style(style! { flex-direction: row; align-items: center; gap: 3px; }).children((
                                    icon("clock", 12., paper(0.55)),
                                    label(data::ago(&best.time), 19.).color(paper(0.55)),
                                )),
                            )),
                    )),
                ))
                .into_node()
        }
        None => flexbox().into_node(),
    });
    let unranked = active.map(|m| UNRANKED.iter().any(|&k| m[k]));
    let play_chart = chart.clone();
    let amber = Color::from_rgba(0xFF, 0xB0, 0x70, 255);
    // Unrated, the pill takes an amber ring and an UNRATED tag that grows
    // in beside its label: all the warning there is, so the block keeps
    // its height and never pushes up under the top bar.
    let tagged = Anim::new(if unranked.get_untracked() { 1. } else { 0. });
    watch(unranked, move |on| tagged.go(if on.get() { 1. } else { 0. }, 0.28));
    let tag_p = computed(move |_| tagged.get());
    let play_handle = super::tour::spot("song.play");
    let has_best = best.map(|b| b.is_some());
    // Hosting a room that is picking its chart, the pill picks this one.
    let picking = super::mp::picking();
    let (face, word): (Node, Prop<Rc<str>>) = if picking {
        (icon("check", 30., chosen_text()), d("mp-select"))
    } else {
        (glyph(&icons().play, 34., chosen_text()).into_node(), t("home", "play"))
    };
    let play = card()
        .node_handle(play_handle)
        .on_update(track_landing(play_handle, move || !has_best.get_untracked()))
        .style(style! {
            flex-direction: row; align-items: center; justify-content: center;
            border-radius: 999px; background: {paper(1.)};
            transition: 160ms ease-out;
            hover { transform: scale(1.03); }
        })
        .style(style! { gap: 9px; })
        .outline(tag_p.map(|p| px(2.5 * p)), Brush::Solid(amber), px(0.))
        .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
        .height(62.)
        .on_activate(move || if picking { super::mp::choose(play_chart.clone()) } else { super::play::start(play_chart.clone()) })
        .children((
            face,
            bold(word, 32.).letter_spacing(3.).color(chosen_text()),
            flexbox()
                .style(style! { flex-shrink: 0; overflow: hidden; flex-direction: row; })
                .width(tag_p.map(|p| px(73. * p)))
                .style(style! { margin-left: {tag_p.map(|p| px(-9. * (1. - p)))}; })
                .opacity(tag_p)
                .children(
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; width: 73px; height: 24px; })
                        .background(Brush::Solid(amber))
                        .children(bold("UNRATED", 16.).color(chosen_text()).line_height(24.)),
                ),
        ));
    flexbox()
        .style(style! { position: absolute; flex-direction: column; align-items: stretch; })
        .style(style! { right: 34px; bottom: 34px; width: 336px; })
        .opacity(alpha)
        .transform_list(lift)
        .children((
            flexbox()
                .style(style! { flex-direction: column; align-items: stretch; })
                // It goes with the chart's title as the next one slides in.
                .opacity(computed(move |_| best_p.get() * leaving.get()))
                .transform_list(best_p.map(|p| Transform(vec![TransformOp::Translate(px(0.), px(22. * (1. - p)))])))
                .children((my_standing(chart.clone()), best_card)),
            play,
        ))
        .into_node()
}

/// The side panel's width in units before the top bar is laid out.
const PANEL_WIDTH: f32 = 616.;

mue::core::local! {
    /// The left edge of the top bar's buttons, in pixels (0 before layout).
    static TOP_BAR_LEFT: Signal<f32> = Scope::null().run(|| signal(0.));
}

fn top_bar_left() -> Signal<f32> {
    TOP_BAR_LEFT.with(|l| *l)
}

/// The panels in the order of their buttons, so a switch slides the way
/// the buttons lie.
const SIDES: [Side; 6] = [Side::Leaderboard, Side::Info, Side::Mods, Side::Review, Side::Board, Side::Edit];

/// The side panel: a wash over the screen and one panel that slides in
/// from the right with whichever content is open. Switching to another
/// panel while one is open keeps the panel in place: the old content slides
/// out toward the button it came from and the new one comes in from the
/// other side. Each content is built the first time it shows, then kept.
fn side_panels(chart: Rc<Chart>, contents: Vec<(Side, Box<dyn Fn() -> Node>)>) -> Node {
    let side = side();
    let switch = switch();
    let p = computed(move |_| match side.get() {
        Some((_, start, closing)) => {
            let e = cubic_out(progress(start, SIDE_TIME));
            if closing { 1. - e } else { e }
        }
        None => 0.,
    });
    watch(p, move |p| {
        if p.get() <= 0. && side.get_untracked().is_some_and(|(_, _, closing)| closing) {
            side.set(None);
        }
    });
    let visible = p.map(|p| p > 0.);
    let order = |which: Side| SIDES.iter().position(|s| *s == which).unwrap_or(0) as f32;
    let layers = contents
        .into_iter()
        .map(|(which, build)| {
            // Offset in units and opacity of this content.
            let motion = computed(move |_| {
                let current = side.get().map(|(open, _, _)| open);
                let (start, from, to) = switch.get();
                let e = cubic_out(progress(start, SWITCH_TIME));
                let sign = match from {
                    Some(from) if order(to) < order(from) => -1.,
                    _ => 1.,
                };
                // The old content clears out in the first 40 % while the
                // new one comes in over the rest, so the two never read
                // through each other.
                if from.is_some() && e < 1. {
                    if which == to {
                        let a = ((e - 0.25) / 0.75).clamp(0., 1.);
                        return Some((56. * (1. - e) * sign, a));
                    }
                    if Some(which) == from {
                        return Some((-56. * e * sign, (1. - e / 0.4).max(0.)));
                    }
                }
                (current == Some(which)).then_some((0., 1.))
            });
            let shown = motion.map(|m| m.is_some());
            // Built while shown: an expanded row or a half-typed comment is
            // gone once you look at another panel.
            let body = keyed(shown, move |&on| if on { build() } else { flexbox().into_node() });
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px; flex-direction: column;
                    display: {shown.map(|on| if on { Display::Flex } else { Display::None })};
                })
                .style(style! { padding-left: 17px; padding-right: 17px; padding-top: 84px; padding-bottom: 17px; })
                .opacity(motion.map(|m| m.map_or(0., |(_, alpha)| alpha)))
                .transform_list(motion.map(|m| Transform(vec![TransformOp::Translate(px(m.map_or(0., |(dx, _)| dx)), px(0.))])))
                // Only the content arriving takes input.
                .style(style! { pointer-events: {computed(move |_| if side.get().is_some_and(|(open, _, _)| open == which) { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
                .children(body)
                .into_node()
        })
        .collect::<Vec<_>>();
    // The panel reaches from the right edge to just left of the top bar's
    // buttons, so its edge lines up with them and follows when they widen
    // (the mod count growing into Mods).
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let width = computed(move |_| {
        let v = viewport.get();
        let left = top_bar_left().get();
        let wanted = if left > 0. { (v.width - left + 17.).max(PANEL_WIDTH * 0.8) } else { PANEL_WIDTH };
        wanted.min(v.width)
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; display: {visible.map(|on| if on { Display::Flex } else { Display::None })}; })
        .children((
            // The dim only left of the panel: under it, it would be filled
            // over by the panel's opaque glass anyway.
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; background: {p.map(|p| dim(0.5 * p))}; })
                .inset_right(computed(move |_| px((width.get() - (1. - p.get()) * (width.get() + 20.)).max(0.))))
                .on_activate(close),
            flexbox()
                .style(style! {
                    position: absolute; top: 0px; bottom: 0px; right: 0px; overflow: hidden;
                    transform: {computed(move |_| Transform(vec![TransformOp::Translate(px((1. - p.get()) * (width.get() + 20.)), px(0.))]))};
                })
                .width(width)
                .outline(px(1.), paper(0.06), px(-1.))
                .children((
                    // The glass: the chart's art blurred once on a worker
                    // (as the results show it), kept where the art lies on
                    // screen while the panel slides, under the black tint.
                    // It reads as a backdrop blur at the cost of one quad.
                    flexbox()
                        .style(style! { position: absolute; top: 0px; pointer-events: none; })
                        .inset_left(computed(move |_| px(-(viewport.get().width - width.get()) - (1. - p.get()) * (width.get() + 20.))))
                        .width(viewport.map(|v| px(v.width)))
                        .height(viewport.map(|v| px(v.height)))
                        .opacity(p)
                        // The black tint, as the image's own color.
                        .children(super::widgets::blurred_cover(&chart, 0.83)),
                    flexbox().style(style! { position: absolute; inset: 0px; flex-direction: column; }).children(layers),
                )),
        ))
        .into_node()
}

/// The rank: gold, silver, and bronze for the top three.
fn rank_color(rank: u32) -> Brush {
    match rank {
        1 => Brush::Solid(Color::from_rgba(0xFF, 0xD7, 0x00, 255)),
        2 => Brush::Solid(Color::from_rgba(0xC8, 0xD0, 0xDA, 255)),
        3 => Brush::Solid(Color::from_rgba(0xE0, 0x9A, 0x5A, 255)),
        _ => paper(0.75),
    }
}

/// One leaderboard row that expands into its judgments. `name` is set for
/// players without a profile (demo players, and you on a demo chart).
/// Expanded, the row and its details share one quiet tint; nothing is
/// boxed.
fn record_row(record: Record, name: Option<Rc<str>>, notes: u32, purity: bool, expanded: Signal<Option<i32>>, mine: bool) -> Node {
    let id = record.id;
    let open = expanded.map(move |e| e == Some(id));
    let rank = record.rank.unwrap_or(0);
    let detail = {
        let record = record.clone();
        presence(open, move || {
            let counts = [record.perfect, record.good, record.bad, record.miss];
            let total: u32 = counts.iter().sum::<u32>().max(1);
            let bar = counts
                .iter()
                .enumerate()
                .map(|(k, &n)| {
                    flexbox()
                        .style(style! { height: 100%; })
                        .style(style! { flex-grow: {n as f32 / total as f32}; })
                        .background(Brush::Solid(judgment_color(k)))
                        .into_node()
                })
                .collect::<Vec<_>>();
            // A figure over its name, the name small and muted.
            let cell = |name: Prop<Rc<str>>, value: Rc<str>, color: Option<Color>| {
                flexbox()
                    .style(style! { flex-direction: column; min-width: 0px; gap: 1px; })
                    .children((
                        bold(value, 22.).color(color.map_or(paper(0.95), Brush::Solid)).style(style! { text-overflow: ellipsis; }),
                        label(name, 16.).color(paper(0.5)).style(style! { text-overflow: ellipsis; }),
                    ))
                    .into_node()
            };
            let mut figures: Vec<Node> = counts
                .iter()
                .enumerate()
                .map(|(k, &n)| cell(Rc::<str>::from(JUDGMENTS[k].0.to_uppercase()).into(), Rc::from(n.to_string()), Some(judgment_color(k))))
                .collect();
            let purity_text: Rc<str> = Rc::from(record.std.map_or("–".to_string(), |std| format!("±{:.1}ms", std * 1000.)));
            // The figure the row does not show: the score beside a purity,
            // the purity beside a score.
            figures.push(if purity {
                cell(t("song", "ldb-score"), Rc::from(format!("{:07}", record.score)), None)
            } else {
                cell(t("song", "ldb-std"), purity_text, None)
            });
            figures.push(cell(t("ending", "max-combo"), Rc::from(format!("{}/{}", record.max_combo, notes.max(record.notes()))), None));
            figures.push(cell(t("settings", "item-speed"), Rc::from(format!("{:.2}x", record.speed)), None));
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { padding-left: 46px; padding-right: 9px; padding-top: 1px; padding-bottom: 11px; gap: 8px; })
                .children((
                    flexbox().style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; height: 3px; }).children(bar),
                    flexbox().style(style! { flex-direction: row; justify-content: space-between; gap: 7px; }).children(figures),
                ))
        })
        .animation(PresenceAnimation::fade())
        .transition(mue_macroquad::motion::transition::Transition::ease_out(0.2))
        .style(style! { width: 100%; })
    };
    // The height eases open and shut while the details fade.
    let detail = auto_height(flexbox().style(style! { flex-direction: column; width: 100%; }).children(detail))
        .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
        .style(style! { width: 100%; });
    let player = record.player;
    let who: Node = match &name {
        Some(name) => flexbox()
            .style(style! { flex-direction: row; align-items: center; flex: 1; min-width: 0px; gap: 9px; })
            .children((avatar(None, 18.), label(name.clone(), 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
            .into_node(),
        None => flexbox()
            .style(style! { flex-direction: row; align-items: center; flex: 1; min-width: 0px; gap: 9px; })
            .children((player_avatar(player, 18.), player_name(player, 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
            .into_node(),
    };
    let value: Rc<str> = if purity {
        Rc::from(record.std.map_or("–".to_string(), |std| format!("±{:.1}ms", std * 1000.)))
    } else {
        Rc::from(format!("{:07}", record.score))
    };
    let tint = computed(move |_| {
        let on = open.get();
        match (mine, on) {
            (true, true) => paper(0.16),
            (true, false) => paper(0.1),
            (false, true) => paper(0.06),
            (false, false) => paper(0.),
        }
    });
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; border-radius: 7px; transition: 200ms ease-out; })
        .background(tint)
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 7px; })
                .style(style! { gap: 9px; padding-left: 9px; padding-right: 9px; height: 62px; })
                .on_activate(move || expanded.update(|e| *e = if *e == Some(id) { None } else { Some(id) }))
                .children((
                    digits(Rc::<str>::from(if rank > 0 { format!("{rank}") } else { "–".into() }), 22.)
                        .color(rank_color(rank))
                        .width(28.),
                    who,
                    rank_badge(record.grade(), 28.),
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; gap: 1px; width: 140px; }).children((
                        digits(value, 25.),
                        flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children((
                            label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 16.).color(paper(0.7)),
                            clear_chip(&record, 13.),
                            label(data::ago(&record.time), 16.).color(paper(0.5)),
                        )),
                    )),
                )),
            detail,
        ))
        .into_node()
}

/// Which players a leaderboard lists.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Circle {
    Global,
    Following,
}

/// A leaderboard row: the record and, for players without a profile, a
/// name; `mine` marks your best.
type Row = (Record, Option<Rc<str>>, bool);

/// The open chart's leaderboard in rank order, with your best placed by
/// its score (or purity) and numbered, and only the players you follow
/// (and you) under Following. The API has no Following board: it is the
/// global one filtered, plus a few demo players followed on this device.
fn standings(chart: &Chart, purity: bool, scope: Circle) -> Option<Rc<[Row]>> {
    let rows = board().get_clone();
    let Load::Ready(rows) = rows else { return None };
    let names: Vec<(Rc<str>, Record)> = if chart.local() { data::demo_leaderboard(chart) } else { Vec::new() };
    let me = data::store().me.get_clone();
    let following = data::store().following.get_clone();
    let followed = |record: &Record, index: usize| -> bool {
        following.get(&record.player).copied().unwrap_or(index % 3 == 1)
    };
    let mut list: Vec<Row> = rows
        .iter()
        .enumerate()
        .filter(|(i, record)| scope == Circle::Global || followed(record, *i))
        .filter(|(_, record)| me.as_ref().is_none_or(|me| record.player != me.id || chart.local()))
        .map(|(_, record)| (record.clone(), names.iter().find(|(_, r)| r.id == record.id).map(|(n, _)| n.clone()), false))
        .collect();
    if let Some(mut best) = data::best(chart.id) {
        let online = me.is_some() && best.chart > 0;
        if let Some(me) = &me {
            best.player = me.id;
        }
        let name = if online { None } else { Some(me.as_ref().map_or(text_now("song", "guest"), |m| Rc::from(m.name.as_str()))) };
        best.id = i32::MIN;
        list.push((best, name, true));
    }
    let key = |r: &Record| if purity { -(r.std.unwrap_or(1.) as f64) } else { r.score as f64 };
    list.sort_by(|a, b| key(&b.0).total_cmp(&key(&a.0)));
    for (i, row) in list.iter_mut().enumerate() {
        // The API's own rank when it has one (online, Global).
        if scope == Circle::Following || row.0.rank.is_none() || chart.local() {
            row.0.rank = Some(i as u32 + 1);
        }
    }
    Some(list.into())
}

mue::core::local! {
    /// Set to ask the leaderboard to bring your row into view when it opens.
    static FOCUS_ME: Signal<f32> = Scope::null().run(|| signal(-10.));
}

fn focus_me() -> Signal<f32> {
    FOCUS_ME.with(|f| *f)
}

/// Open the leaderboard at your row.
fn show_my_rank() {
    focus_me().set(now());
    if side().get_untracked().is_none_or(|(open, _, closing)| open != Side::Leaderboard || closing) {
        toggle_side(Side::Leaderboard);
    }
}

/// Where you stand on the open chart, quietly above your best: the player
/// just ahead, you, and the one just behind. Tapping it opens the
/// leaderboard at your row.
fn my_standing(chart: Rc<Chart>) -> Node {
    let rows = computed(move |_| standings(&chart, false, Circle::Global));
    let near = computed(move |_| {
        let rows = rows.get_clone()?;
        let at = rows.iter().position(|row| row.2)?;
        Some((at > 0).then(|| rows[at - 1].clone()).into_iter().chain([rows[at].clone()]).chain(rows.get(at + 1).cloned()).collect::<Vec<_>>())
    });
    let line = |row: &Row| {
        let (record, name, mine) = row;
        let who: Node = match name {
            Some(name) => label(name.clone(), 16.).into_node(),
            None => player_name(record.player, 16.).into_node(),
        };
        let alpha = if *mine { 1. } else { 0.55 };
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 7px; })
            .opacity(alpha)
            .children((
                digits(Rc::<str>::from(format!("#{}", record.rank.unwrap_or(0))), 17.).width(39.),
                flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: row; }).children(who),
                digits(Rc::<str>::from(format!("{:07}", record.score)), 17.),
            ))
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: column; })
        .children(keyed(near, move |near| match near {
            Some(near) if near.len() > 1 => card()
                .style(style! { flex-direction: column; border-radius: 7px; })
                .style(style! { gap: 2px; padding: 6px 8px; margin-bottom: 7px; })
                .on_activate(show_my_rank)
                .children(near.iter().map(line).collect::<Vec<_>>())
                .into_node(),
            _ => flexbox().into_node(),
        }))
        .into_node()
}

fn skeleton_row() -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: 9px; padding-left: 9px; padding-right: 9px; height: 62px; })
        .children((
            flexbox().width(28.),
            skeleton_circle(18.),
            flexbox().style(style! { flex: 1; }).children(skeleton(Some(101.), 15.)),
            skeleton(Some(28.), 28.),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; gap: 4px; width: 140px; }).children((
                skeleton(Some(101.), 17.),
                skeleton(Some(78.), 10.),
            )),
        ))
        .into_node()
}

/// A panel's title row.
fn heading(title: Prop<Rc<str>>, extra: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        // In line with the text of the rows and cards below, which sit
        // 0.016 inside their own edges.
        .style(style! { gap: 6px; padding-left: 9px; })
        .children((bold(title, 38.).style(style! { flex: 1; }), extra))
        .into_node()
}

/// Leaderboard: everyone or the players you follow, by score or purity;
/// ranked rows expand into their judgments, and your best sits among them
/// at its rank. Opened from your standing, it scrolls to your row.
fn leaderboard_panel(chart: Rc<Chart>, purity: Signal<bool>, scope: Signal<Circle>) -> Node {
    let expanded: Signal<Option<i32>> = signal(None);
    let notes_chart = chart.clone();
    let rows_chart = chart.clone();
    let list = computed(move |_| (standings(&rows_chart, purity.get(), scope.get()), matches!(board().get_clone(), Load::Failed(_)), purity.get(), scope.get()));
    let scroller = ScrollAreaHandle::new();
    let mine = NodeHandle::new();
    // Bring your row to the middle once it is laid out.
    let focus = focus_me();
    let pending = std::rc::Rc::new(std::cell::Cell::new(0_u8));
    {
        let pending = pending.clone();
        watch(*focus, move |_| pending.set(3));
    }
    if focus.get_untracked() > now() - 1. {
        pending.set(3);
    }
    // One list per board, scope, and order: switching cross-fades them.
    let lists = computed(move |_| {
        let (rows, failed, purity, scope) = list.get_clone();
        Rc::<[(Option<Rc<[Row]>>, bool, bool, Circle)]>::from([(rows, failed, purity, scope)])
    });
    let content = transition_group(
        lists,
        |(rows, failed, purity, scope)| (rows.as_ref().map(|r| r.len()), *failed, *purity, *scope),
        move |(rows, failed, purity, _)| {
            let notes = notes(&notes_chart);
            match rows {
                None if *failed => notice("refresh", match board().get_clone_untracked() {
                    Load::Failed(error) => error,
                    _ => Rc::from(""),
                }),
                None => flexbox()
                    .style(style! { flex-direction: column; width: 100%; })
                    .children((0..8).map(|_| skeleton_row()).collect::<Vec<_>>())
                    .into_node(),
                Some(rows) if rows.is_empty() => notice("leaderboard", t("common", "list-empty")),
                Some(rows) => flexbox()
                    .style(style! { flex-direction: column; width: 100%; gap: 2px; })
                    .children(
                        rows.iter()
                            .map(|(record, name, is_mine)| {
                                let row = record_row(record.clone(), name.clone(), notes, *purity, expanded, *is_mine);
                                if *is_mine { flexbox().node_handle(mine).style(style! { flex-direction: column; flex-shrink: 0; }).children(row).into_node() } else { row }
                            })
                            .collect::<Vec<_>>(),
                    )
                    .into_node(),
            }
        },
    )
    .animation(PresenceAnimation::fade().slide(0., 8.))
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.22))
    .animate_height(false)
    .style(style! { width: 100%; });
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; })
        .style(style! { gap: 9px; })
        .children((
            heading(
                t("song", "ldb"),
                (
                    segmented(vec![(d("ldb-global"), Circle::Global), (d("ldb-following"), Circle::Following)], scope, 18.),
                    segmented(vec![(t("song", "ldb-score"), false), (t("song", "ldb-std"), true)], purity, 18.),
                ),
            ),
            fade_scroll()
                .handle(scroller.clone())
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .on_update(move |_: &f32| {
                    let left = pending.get();
                    if left == 0 {
                        return;
                    }
                    pending.set(left - 1);
                    if left == 1
                        && let Some(row) = mine.rect()
                    {
                        scroller.scroll_into_view(row, true);
                    }
                })
                .children(content),
        ))
        .into_node()
}

/// A labeled value in the Info panel.
fn fact(name: Prop<Rc<str>>, value: impl IntoNode + 'static) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: 11px; min-height: 28px; })
        .children((label(name, 19.).color(paper(0.55)).width(123.), flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: row; align-items: center; }).children(value.into_node())))
        .into_node()
}

/// A card of facts with a caption.
fn info_card(title: Prop<Rc<str>>, content: Vec<Node>) -> Node {
    panel()
        .style(style! { flex-shrink: 0; })
        // Its text 0.016 in, in line with the panel's heading.
        .style(style! { padding-left: 9px; padding-right: 9px; padding-top: 11px; padding-bottom: 11px; gap: 4px; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
        .children({
            let mut children = vec![caption(title).style(style! { margin-bottom: 3px; }).into_node()];
            children.extend(content);
            children
        })
        .into_node()
}

/// Info: the rating and its votes, difficulty on the color scale and the
/// notes, credits, state and dates, tags, and the description last.
fn info_panel(chart: Rc<Chart>) -> Node {
    // The difficulty bar: the scale from 1 to 17, with a marker.
    let stops = (0..=16)
        .map(|k| {
            flexbox()
                .style(style! { flex: 1; height: 100%; })
                .background(Brush::Solid(difficulty_color(1. + k as f32)))
                .into_node()
        })
        .collect::<Vec<_>>();
    let marker = ((chart.difficulty - 1.) / 16.).clamp(0., 1.) * 100.;
    let difficulty_bar = flexbox()
        .style(style! { position: relative; flex-direction: row; overflow: visible; flex-shrink: 0; margin: 6px 9px 0px 9px; height: 7px; })
        .children((
            flexbox().style(style! { flex-direction: row; width: 100%; height: 100%; overflow: hidden; border-radius: 999px; }).children(stops),
            flexbox()
                .style(style! { position: absolute; border-radius: 999px; background: #ffffff; })
                .style(style! { left: {percent(marker)}; top: -4px; margin-left: -2px; width: 4px; height: 16px; }),
        ))
        .into_node();
    let notes = notes(&chart);
    let summary = flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; gap: 28px; padding: 0px 9px; })
        .children((
            flexbox().style(style! { flex-direction: column; gap: 2px; }).children((
                caption(t("song", "info-rating")),
                flexbox().style(style! { flex-direction: row; align-items: flex-end; gap: 4px; }).children((
                    digits(Rc::<str>::from(chart.rating.map_or("–".to_string(), |r| format!("{r:.2}"))), 40.),
                    label("/ 5.00", 19.).color(paper(0.55)).style(style! { margin-bottom: 3px; }),
                )),
                label(Rc::<str>::from(format!("{} ★", data::compact(chart.votes as u64))), 16.).color(paper(0.5)),
            )),
            flexbox().style(style! { flex-direction: column; gap: 2px; }).children((
                caption(t("song", "info-difficulty")),
                digits(Rc::<str>::from(format!("{:.1}", chart.difficulty)), 40.),
                label(Rc::<str>::from(format!("{notes} notes")), 16.).color(paper(0.5)),
            )),
            flexbox().style(style! { flex-direction: column; gap: 2px; }).children((
                caption(t("song", "info-type")),
                flexbox().style(style! { flex-direction: row; margin-top: 7px; }).children(state_badge(chart.state, 20.)),
            )),
        ))
        .into_node();
    let tags = flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; })
        .style(style! { gap: 4px; })
        .children(
            chart
                .tags
                .iter()
                .map(|tag| {
                    flexbox()
                        .style(style! { border-radius: 999px; })
                        .style(style! { padding: 3px 9px; })
                        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)))
                        .children(label(Rc::<str>::from(format!("#{tag}")), 19.))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node();
    let mut sections: Vec<Node> = vec![
        heading(d("info"), flexbox().into_node()),
        summary,
        difficulty_bar,
        info_card(
            d("credits"),
            vec![
                fact(t("chart_info", "chart-name"), label(chart.name.clone(), 19.).style(style! { text-overflow: ellipsis; })),
                fact(t("chart_info", "composer"), label(chart.composer.clone(), 19.).style(style! { text-overflow: ellipsis; })),
                fact(t("chart_info", "illustrator"), label(chart.illustrator.clone(), 19.).style(style! { text-overflow: ellipsis; })),
                fact(t("chart_info", "author"), label(chart.charter.clone(), 19.).style(style! { text-overflow: ellipsis; })),
                fact(t("chart_info", "level-displayed"), level_pill(&chart, 18., false)),
            ],
        ),
    ];
    let mut details = vec![fact(d("updated"), label(chart.updated.clone(), 19.))];
    if let Some(id) = chart.uploader {
        details.insert(0, fact(d("uploader"), uploader(id, 18.)));
        details.push(fact(Prop::Static("ID".into()), label(Rc::<str>::from(chart.id.to_string()), 19.)));
    }
    sections.push(info_card(d("details"), details));
    if !chart.tags.is_empty() {
        sections.push(info_card(t("song", "info-tags"), vec![tags]));
    }
    if chart.state == State::Unreviewed {
        sections.push(
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 6px; padding: 0px 9px; })
                .children((glyph(&icons().warn, 17., paper(0.6)), label(t("song", "unreviewed"), 19.).color(paper(0.6))))
                .into_node(),
        );
    }
    // The description last: some run long.
    if !chart.description.is_empty() {
        sections.push(info_card(t("song", "info-desc"), vec![super::md::markdown(&chart.description, 19.)]));
    }
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: 13px; padding: 0px 0px 22px 0px; })
                .children(sections),
        )
        .into_node()
}

/// The amber UNRATED tag, as on Play.
fn unrated_tag(size: f32) -> Node {
    flexbox()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(px(size * 0.45), px(0.))}; })
        .height(size * 1.5)
        .background(Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0x70, 255)))
        .children(bold("UNRATED", size).color(chosen_text()).line_height(size * 1.5))
        .into_node()
}

/// The order Phira lists the mods in (indices into [`MOD_NAMES`]).
const MOD_ORDER: [usize; 9] = [0, 1, 2, 3, 6, 7, 4, 5, 8];

/// A mod's icon: Phira's own picture, or for the Instant Deaths (which
/// have none) a Lucide one.
fn mod_icon(k: usize, side: f32) -> Node {
    match &icons().mods[k] {
        Some(texture) => glyph(texture, side, paper(0.9)),
        None => icon("ban", side * 0.86, paper(0.9)),
    }
}

/// Phira's On / Off switch: white with dark text when on, the panel's
/// slate when off; the change eases.
fn mod_switch(on: ReadSignal<bool>) -> Node {
    let p = Anim::new(if on.get_untracked() { 1. } else { 0. });
    watch(on, move |on| p.go(if on.get() { 1. } else { 0. }, 0.18));
    let mix = move |a: Color, b: Color| {
        computed(move |_| {
            let t = p.get();
            Brush::Solid(Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, 1.))
        })
    };
    let off = Color::from_rgba(0x2A, 0x32, 0x3C, 255);
    let ink = mix(Color::new(1., 1., 1., 1.), Color::new(0.3, 0.3, 0.3, 1.));
    flexbox()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; pointer-events: none; })
        .width(106.)
        .height(44.)
        .background(mix(off, Color::new(1., 1., 1., 1.)))
        .children(keyed(on, move |&on| label(t("common", if on { "switch-on" } else { "switch-off" }), 21.).color(ink).into_node()))
        .into_node()
}

/// Mods, as Phira lists them: a row each with its icon, name, and what it
/// does, and an On / Off switch. A conflict turns its partner off.
/// Unrated mods carry Play's UNRATED tag.
fn mods_panel() -> Node {
    let active = mods();
    // The mod a conflict last turned off, and when.
    let bumped = signal((usize::MAX, -10_f32));
    let rows = MOD_ORDER
        .iter()
        .map(|&k| {
            let on = active.map(move |m| m[k]);
            let shake = computed(move |_| {
                let (which, at) = bumped.get();
                if which != k {
                    return 0.;
                }
                let x = progress(at, 0.45);
                (x * std::f32::consts::TAU * 3.).sin() * (1. - x).powi(2)
            });
            card()
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: 7px; })
                .style(style! { gap: 13px; padding: 0px 9px; min-height: 78px; })
                .on_activate(move || {
                    let mut turned_off = None;
                    active.update(|m| {
                        m[k] = !m[k];
                        if m[k] {
                            for &(a, b) in &CONFLICTS {
                                let other = if a == k { Some(b) } else if b == k { Some(a) } else { None };
                                if let Some(other) = other.filter(|&o| m[o]) {
                                    m[other] = false;
                                    turned_off = Some(other);
                                }
                            }
                        }
                    });
                    // The mod this one turned off gives a short shake.
                    if let Some(other) = turned_off {
                        bumped.set((other, now()));
                        animate_for(0.5);
                    }
                })
                .children((
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; flex-shrink: 0; width: 34px; height: 34px; })
                        .opacity(on.map(|on| if on { 1. } else { 0.55 }))
                        .style(style! { transition: 160ms ease-out; })
                        .children(mod_icon(k, 34.)),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; padding: 9px 0px; gap: 2px; }).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; gap: 7px; }).children((
                            label(mod_name(k), 25.).into_node(),
                            if UNRANKED.contains(&k) { unrated_tag(13.) } else { flexbox().into_node() },
                        )),
                        label(mod_about(k), 16.).text_wrap(true).color(paper(0.6)),
                    )),
                    flexbox()
                        .transform_list(shake.map(|s| Transform(vec![TransformOp::Translate(px(4. * s), px(0.))])))
                        .children(mod_switch(on)),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let any = active.map(|m| m.iter().any(|on| *on));
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; })
        .children((
            heading(
                t("song", "mods"),
                presence(any, move || {
                    card()
                        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                        .style(style! { gap: 4px; padding: 4px 9px; })
                        .background(dim(0.3))
                        .on_activate(move || active.set([false; 9]))
                        .children((icon("close", 12., paper(0.8)), label(d("all-off"), 19.)))
                })
                .animation(PresenceAnimation::fade().scale(0.9))
                .transition(mue_macroquad::motion::transition::Transition::ease_out(0.18)),
            ),
            flexbox().style(style! { flex-shrink: 0; height: 9px; }),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).style(style! { gap: 2px; }).children(rows)),
        ))
        .into_node()
}

/// A dark action pill that builds a request and says it was not sent.
fn vote_button(name: &'static str, text: Prop<Rc<str>>, tint: Color, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; flex: 1; })
        .style(style! { gap: 6px; padding: 0px 11px; height: 39px; })
        .background(Brush::Solid(Color { a: 0.2, ..tint }))
        .outline(px(1.), Brush::Solid(Color { a: 0.6, ..tint }), px(-1.))
        .on_activate(action)
        .children((icon(name, 15., Brush::Solid(tint)), label(text, 19.)))
        .into_node()
}

fn not_sent(action: &str) {
    super::note(format!("{action} · {}", text_now("demo", "not-sent")));
}

/// Where the chart stands: reviewed, then Special, then Ranked.
fn standing_steps(chart: &Chart) -> Node {
    let steps = [
        (t("song", "reviewed"), !matches!(chart.state, State::Unreviewed)),
        (t("common", "chart-special"), matches!(chart.state, State::Special | State::Ranked)),
        (t("common", "chart-ranked"), chart.state == State::Ranked),
    ];
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; padding-left: 9px; padding-right: 9px; gap: 7px; })
        .children(
            steps
                .into_iter()
                .enumerate()
                .flat_map(|(i, (name, done))| {
                    let mut nodes = Vec::new();
                    if i > 0 {
                        nodes.push(flexbox().style(style! { flex: 1; height: 2px; }).background(paper(if done { 0.6 } else { 0.15 })).into_node());
                    }
                    nodes.push(
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 4px; })
                            .children((
                                flexbox()
                                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; width: 22px; height: 22px; })
                                    .background(if done { paper(1.) } else { paper(0.12) })
                                    .children(icon("check", 12., if done { chosen_text() } else { paper(0.4) })),
                                label(name, 19.).color(paper(if done { 0.95 } else { 0.5 })),
                            ))
                            .into_node(),
                    );
                    nodes
                })
                .collect::<Vec<_>>(),
        )
        .into_node()
}

/// A side panel's scrolling column under its heading.
fn side_column(title: Prop<Rc<str>>, content: impl IntoChildren) -> Node {
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: 13px; padding: 0px 0px 22px 0px; })
                .children((heading(title, flexbox().into_node()), flexbox().style(style! { flex-direction: column; width: 100%; gap: 13px; }).children(content))),
        )
        .into_node()
}

/// Review (审核): the first review of a chart not yet published. A
/// reviewer approves or denies it, with a note to the uploader.
fn review_panel(chart: Rc<Chart>) -> Node {
    let comment = signal(String::new());
    let green = Color::from_rgba(0x6B, 0xD6, 0x8A, 255);
    let red = Color::from_rgba(0xFF, 0x7A, 0x7A, 255);
    side_column(
        d("review"),
        (
            standing_steps(&chart),
            info_card(
                d("review-actions"),
                vec![
                    flexbox().style(style! { flex-direction: row; gap: 7px; }).children((
                        vote_button("check", t("song", "review-approve"), green, || not_sent("review-approve")),
                        vote_button("close", t("song", "review-deny"), red, || not_sent("review-deny")),
                    )).into_node(),
                    super::widgets::field_with(comment, d("review-note"), TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Send, Some(Rc::new(move || {
                        if !comment.get_clone_untracked().trim().is_empty() {
                            comment.set(String::new());
                            not_sent("review-note");
                        }
                    }))),
                ],
            ),
        ),
    )
}

/// Board (评议): the review board on a published chart. Its stable vote
/// (request it, vote, comment) until decided, objections, and the history
/// of the board's votes with their comments.
fn board_panel(chart: Rc<Chart>) -> Node {
    let status: Signal<Load<Stability>> = if chart.local() {
        signal(Load::Ready(Stability::default()))
    } else {
        net::fetch(&format!("/chart/{}/stabilize-status", chart.id))
    };
    let comment = signal(String::new());
    let history = keyed(status, |status| match status {
        Load::Loading => flexbox()
            .style(style! { flex-direction: column; gap: 9px; })
            .children((skeleton(Some(280.), 17.), skeleton(Some(224.), 17.), skeleton(Some(252.), 17.)))
            .into_node(),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(status) if status.history.is_empty() => notice("clock", t("common", "list-empty")),
        Load::Ready(status) => {
            let mut votes: Vec<_> = status.history.clone();
            votes.sort_by(|a, b| b.time.cmp(&a.time));
            timeline()
                .palette(Palette::Gray)
                .line_color(paper(0.14))
                .style(style! { color: #ffffff; })
                .items(votes.into_iter().map(|vote| {
                    let (key, name, palette) = match vote.approve {
                        Some(true) => ("stabilize-approved", "check", Palette::Green),
                        Some(false) => ("stabilize-denied", "close", Palette::Red),
                        None => ("stabilize-commented", "pencil", Palette::Gray),
                    };
                    let mut item = timeline_item(t("song", key)).description(data::day(&vote.time)).indicator(super::super::super::icons::ico(name)).palette(palette);
                    // Who voted, and what they said.
                    let comment = vote.comment.clone().filter(|c| !c.trim().is_empty());
                    let reviewer = vote.reviewer;
                    let name = vote.reviewer_name.clone();
                    item = item.body(
                        flexbox()
                            .style(style! { flex-direction: column; gap: 4px; })
                            .children((
                                match (reviewer, name) {
                                    (Some(id), _) => flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children((player_avatar(id, 10.), player_name(id, 18.))).into_node(),
                                    (None, Some(name)) => label(Rc::<str>::from(name.as_str()), 19.).into_node(),
                                    _ => flexbox().into_node(),
                                },
                                match comment {
                                    Some(comment) => label(Rc::<str>::from(comment.trim()), 19.).text_wrap(true).color(paper(0.8)).into_node(),
                                    None => flexbox().into_node(),
                                },
                            )),
                    );
                    item
                }))
                .into_node()
        }
    });
    let blue = Color::from_rgba(0x7C, 0xB8, 0xFF, 255);
    side_column(
        d("board"),
        (
            standing_steps(&chart),
            when(chart.state == State::Unstable, move || {
                info_card(
                    d("board-vote"),
                    vec![
                        flexbox().style(style! { flex-direction: row; gap: 7px; }).children((
                            vote_button("star", t("song", "stabilize-approve"), blue, || not_sent("stabilize-approve")),
                            vote_button("arrow-up", t("song", "stabilize"), blue, || not_sent("stabilize")),
                        )).into_node(),
                        super::widgets::field_with(comment, t("song", "stabilize-comment"), TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Send, Some(Rc::new(move || {
                            if !comment.get_clone_untracked().trim().is_empty() {
                                comment.set(String::new());
                                not_sent("stabilize-comment");
                            }
                        }))),
                    ],
                )
            }),
            objection_card(chart.clone()),
            caption(d("history")).style(style! { padding-left: 9px; }).into_node(),
            flexbox().style(style! { flex-direction: column; padding-left: 9px; padding-right: 9px; }).children(history).into_node(),
        ),
    )
}

/// Objections to a published chart (the review board's flow): anyone
/// can raise one with a reason; others vote objection or no objection, and
/// the chart goes to a final review once objections lead by two. Charts
/// tagged Legacy are exempt. Nothing is sent: the votes stay here.
fn objection_card(chart: Rc<Chart>) -> Node {
    let red = Color::from_rgba(0xFF, 0x7A, 0x7A, 255);
    let green = Color::from_rgba(0x6B, 0xD6, 0x8A, 255);
    if chart.tags.iter().any(|t| t.eq_ignore_ascii_case("legacy")) {
        return info_card(
            d("objection"),
            vec![
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; gap: 6px; })
                    .children((icon("check", 15., paper(0.6)), label(d("objection-legacy"), 19.).color(paper(0.7))))
                    .into_node(),
            ],
        );
    }
    // A demo: some charts already have an objection open.
    let seed = chart.id.unsigned_abs();
    let open = signal(seed % 3 == 0);
    let tally = signal(if seed % 3 == 0 { (2 + seed % 3, 1 + seed % 2) } else { (0, 0) });
    let mine = signal(None::<bool>);
    let raising = signal(false);
    let reason = signal(None::<usize>);
    let note = signal(String::new());
    const REASONS: [&str; 5] = ["objection-gameplay", "objection-offset", "objection-quality", "objection-copyright", "objection-other"];
    let vote = move |object: bool| {
        if mine.get_untracked() == Some(object) {
            return;
        }
        tally.update(|(yes, no)| {
            match mine.get_untracked() {
                Some(true) => *yes -= 1,
                Some(false) => *no -= 1,
                None => {}
            }
            if object { *yes += 1 } else { *no += 1 }
        });
        mine.set(Some(object));
    };
    let raise = move || {
        if reason.get_untracked().is_none() {
            return;
        }
        raising.set(false);
        open.set(true);
        tally.set((1, 0));
        mine.set(Some(true));
        not_sent("objection");
    };
    // The tally: objection on the left in red, none on the right in green,
    // and the line two votes past even where a final review starts.
    let bar = {
        let share = computed(move |_| {
            let (yes, no) = tally.get();
            let total = (yes + no).max(1) as f32;
            yes as f32 / total
        });
        let lead = computed(move |_| {
            let (yes, no) = tally.get();
            yes as i32 - no as i32
        });
        let shown = Anim::new(share.get_untracked());
        watch(share, move |s| shown.go(s.get(), 0.3));
        flexbox()
            .style(style! { flex-direction: column; gap: 4px; })
            .children((
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; })
                    .children((
                        label(tally.map(|(yes, _)| Rc::<str>::from(yes.to_string())), 19.).color(Brush::Solid(red)),
                        flexbox().style(style! { flex: 1; }),
                        label(
                            lead.map(|l| Rc::<str>::from(if l >= 2 { "≥ +2".to_string() } else { format!("{:+}", l) })),
                            16.,
                        )
                        .color(paper(0.55)),
                        flexbox().style(style! { flex: 1; }),
                        label(tally.map(|(_, no)| Rc::<str>::from(no.to_string())), 19.).color(Brush::Solid(green)),
                    )),
                flexbox()
                    .style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; height: 6px; })
                    .background(Brush::Solid(Color { a: 0.5, ..green }))
                    .children(
                        flexbox()
                            .style(style! { height: 100%; })
                            .width(computed(move |_| percent(shown.get() * 100.)))
                            .background(Brush::Solid(red)),
                    ),
                presence(lead.map(|l| l >= 2), move || {
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: 4px; })
                        .children((glyph(&icons().warn, 13., Brush::Solid(red)), label(d("objection-final"), 16.).color(paper(0.75))))
                })
                .collapse(true),
            ))
            .into_node()
    };
    let voting = flexbox()
        .style(style! { flex-direction: column; gap: 8px; })
        .children((
            bar,
            flexbox().style(style! { flex-direction: row; gap: 7px; }).children((
                vote_button("flag", d("objection-object"), red, move || vote(true)),
                vote_button("check", d("objection-none"), green, move || vote(false)),
            )),
            presence(mine.map(|m| m.is_some()), move || {
                flexbox().children(keyed(mine, |m| label(d(if *m == Some(true) { "objection-voted-object" } else { "objection-voted-none" }), 16.).color(paper(0.55)).into_node()))
            })
            .collapse(true),
        ))
        .into_node();
    let chips = REASONS
        .iter()
        .enumerate()
        .map(|(k, key)| {
            let on = reason.map(move |r| r == Some(k));
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 140ms ease-out; })
                .style(style! { padding-left: 10px; padding-right: 10px; height: 29px; })
                .background(on.map(|on| if on { paper(1.) } else { paper(0.08) }))
                .on_activate(move || reason.set(Some(k)))
                .children(label(d(key), 19.).color(on.map(|on| if on { chosen_text() } else { paper(0.85) })))
                .into_node()
        })
        .collect::<Vec<_>>();
    let form = flexbox()
        .style(style! { flex-direction: column; gap: 8px; })
        .children((
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; gap: 4px; }).children(chips),
            super::widgets::field_with(note, d("objection-what"), TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Send, Some(Rc::new(raise))),
            primary(d("objection-raise"), reason.map(|r| r.is_some()), computed(|_| false), raise),
        ))
        .into_node();
    let start = card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; })
        .style(style! { gap: 6px; height: 39px; })
        .background(Brush::Solid(Color { a: 0.14, ..red }))
        .outline(px(1.), Brush::Solid(Color { a: 0.5, ..red }), px(-1.))
        .on_activate(move || raising.toggle())
        .children((icon("flag", 15., Brush::Solid(red)), label(d("objection-raise"), 19.)))
        .into_node();
    let mut form = Some(form);
    let mut start = Some(start);
    let mut voting = Some(voting);
    info_card(
        d("objection"),
        vec![
            presence(open, move || voting.take().unwrap_or_else(|| flexbox().into_node())).collapse(true).keep_mounted(true).into_node(),
            presence(open.map(|o| !o), move || start.take().unwrap_or_else(|| flexbox().into_node())).collapse(true).keep_mounted(true).into_node(),
            presence(computed(move |_| raising.get() && !open.get()), move || form.take().unwrap_or_else(|| flexbox().into_node()))
                .collapse(true)
                .keep_mounted(true)
                .into_node(),
        ],
    )
}

/// The edited chart as the song screen shows it: its art behind the
/// level, state, and rating, the title and credits, and the tags; the
/// description under it as Info shows it.
fn chart_preview(chart: Rc<Chart>) -> Node {
    let credit = |name: &'static str, value: Rc<str>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; min-width: 0px; flex-shrink: 1; gap: 4px; })
            .children((icon(name, 15., paper(0.55)), label(value, 19.).style(style! { text-overflow: ellipsis; min-width: 0px; })))
    };
    let tags = chart
        .tags
        .iter()
        .map(|tag| {
            flexbox()
                .style(style! { border-radius: 999px; padding: 2px 9px; })
                .background(Brush::Solid(Color::new(1., 1., 1., 0.12)))
                .children(label(Rc::<str>::from(format!("#{tag}")), 16.))
                .into_node()
        })
        .collect::<Vec<_>>();
    let mut parts = vec![
        flexbox()
            .style(style! { position: relative; flex-direction: column; flex-shrink: 0; overflow: hidden; border-radius: 7px; })
            .children((
                cover(&chart, false),
                flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).background(linear_gradient(
                    (0.5, 0.),
                    (0.5, 1.),
                    [ColorStop::new(0., Color::new(0., 0., 0., 0.2)), ColorStop::new(1., Color::new(0., 0., 0., 0.85))],
                )),
                flexbox()
                    .style(style! { flex-direction: column; gap: 6px; padding: 101px 9px 13px 9px; })
                    .children((
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; gap: 7px; })
                            .children((level_pill(&chart, 17., true), state_badge(chart.state, 16.), rating(&chart, 17., true))),
                        bold(chart.name.clone(), 40.).style(style! { text-overflow: ellipsis; max-width: 100%; }),
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; max-width: 100%; gap: 17px; })
                            .children((credit("music", chart.composer.clone()), credit("pen-tool", chart.charter.clone()), credit("palette", chart.illustrator.clone()))),
                        flexbox().style(style! { flex-direction: row; flex-wrap: wrap; gap: 4px; margin-top: 2px; }).children(tags),
                    )),
            ))
            .into_node(),
    ];
    if !chart.description.is_empty() {
        parts.push(info_card(t("song", "info-desc"), vec![super::md::markdown(&chart.description, 19.)]));
    }
    flexbox().style(style! { flex-direction: column; width: 100%; gap: 11px; }).children(parts).into_node()
}

/// A caption over an Edit field, in line with the heading and with the
/// text inside the field.
fn edit_caption(title: Prop<Rc<str>>) -> Node {
    caption(title).style(style! { padding: 0px 9px; }).into_node()
}

/// Edit: the chart's info. Saving keeps it for the session (and does not
/// upload an online chart).
fn edit_panel(chart: Rc<Chart>) -> Node {
    let name = signal(chart.name.to_string());
    let composer = signal(chart.composer.to_string());
    let charter = signal(chart.charter.to_string());
    let illustrator = signal(chart.illustrator.to_string());
    let level = signal(chart.level_text().to_string());
    let difficulty = signal(format!("{:.1}", chart.difficulty));
    // Phira keeps the division apart from the free tags: one of four.
    const DIVISIONS: [&str; 4] = ["regular", "troll", "plain", "visual"];
    let division = signal(chart.tags.iter().find_map(|tag| DIVISIONS.iter().position(|d| **tag == **d)).unwrap_or(0));
    let tags = signal(chart.tags.iter().filter(|tag| !DIVISIONS.contains(&&***tag)).cloned().collect::<Vec<Rc<str>>>());
    // Offer the tags other charts use, most common first.
    let suggestions: Rc<[Rc<str>]> = {
        let mut counts: Vec<(Rc<str>, usize)> = Vec::new();
        for known in data::local_charts().iter() {
            for tag in known.tags.iter().filter(|tag| !DIVISIONS.contains(&&***tag)) {
                match counts.iter_mut().find(|(t, _)| t == tag) {
                    Some(entry) => entry.1 += 1,
                    None => counts.push((tag.clone(), 1)),
                }
            }
        }
        counts.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        counts.into_iter().take(12).map(|(tag, _)| tag).collect()
    };
    let description = signal(chart.description.to_string());
    let row = |title: Prop<Rc<str>>, model: Signal<String>| {
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; gap: 4px; })
            // Enter or the keyboard's Next moves on to the next field.
            .children((edit_caption(title), super::widgets::field_with(model, "", TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Next, None)))
            .into_node()
    };
    // The chart as the fields make it. Tracked.
    let edited = {
        let chart = chart.clone();
        Rc::new(move || {
            let mut edited = (*chart).clone();
            edited.name = name.get_clone().trim().into();
            edited.composer = composer.get_clone().trim().into();
            edited.charter = charter.get_clone().trim().into();
            edited.illustrator = illustrator.get_clone().trim().into();
            let level_text = level.get_clone();
            let mut words = level_text.split_whitespace();
            if let Some(first) = words.next() {
                edited.class = first.into();
                edited.level = words.collect::<Vec<_>>().join(" ").into();
            }
            if let Ok(value) = difficulty.get_clone().trim().parse::<f32>() {
                edited.difficulty = value.clamp(0., 20.);
            }
            let mut all = tags.get_clone();
            all.push(Rc::from(DIVISIONS[division.get()]));
            edited.tags = all.into();
            edited.description = description.get_clone().trim().into();
            edited
        })
    };
    let save = {
        let edited = edited.clone();
        move || {
            data::edit(Rc::new(untracked(|| edited())));
            super::note_done(text_now("song", "edit-saved"));
            close();
        }
    };
    // Write, or see the chart as the song screen will show it.
    let preview = signal(0usize);
    let previewed = computed(move |_| (preview.get() == 1).then(|| Rc::new(edited())));
    let preview_view = flexbox()
        .style(style! { flex-direction: column; width: 100%; })
        .children(keyed(previewed, |chart| match chart {
            Some(chart) => chart_preview(chart.clone()),
            None => flexbox().into_node(),
        }))
        .into_node();
    let local = chart.local();
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: 11px; padding: 0px 0px 22px 0px; })
                .children((
                    heading(t("chart_info", "edit-chart"), segmented(vec![(d("write"), 0), (d("preview"), 1)], preview, 18.)),
                    super::widgets::steps(preview, vec![flexbox()
                .style(style! { flex-direction: column; width: 100%; gap: 11px; })
                .children((
                    row(t("chart_info", "chart-name"), name),
                    flexbox().style(style! { flex-direction: row; gap: 9px; }).children((
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "composer"), composer)),
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "author"), charter)),
                    )),
                    flexbox().style(style! { flex-direction: row; gap: 9px; }).children((
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "illustrator"), illustrator)),
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "level-displayed"), level)),
                        flexbox().style(style! { flex-direction: column; width: 101px; }).children(row(t("chart_info", "diff"), difficulty)),
                    )),
                    flexbox().style(style! { flex-direction: column; flex-shrink: 0; gap: 4px; }).children((
                        edit_caption(t("chart_info", "tags")),
                        flexbox().style(style! { flex-direction: row; }).children(segmented(DIVISIONS.iter().enumerate().map(|(i, key)| (t("tags", key), i)).collect(), division, 18.)),
                        super::widgets::tag_editor(tags, suggestions.clone(), 64),
                    )),
                    flexbox().style(style! { flex-direction: column; flex-shrink: 0; gap: 4px; }).children((
                        edit_caption(t("chart_info", "intro")),
                        flexbox()
                            // The shared text area's shape, in the song
                            // screen's own dark tint over the art.
                            .style(style! { border-radius: 7px; })
                            .style(style! { padding: 11px 11px; })
                            .background(dim(0.35))
                            .outline(px(1.), paper(0.12), px(-1.))
                            .children(
                                textarea()
                                    .model(description)
                                    .rows(4)
                                    .variant(InputVariant::Unstyled)
                                    .style(style! { width: 100%; color: #ffffff; })
                                    .style(style! { font-size: 16px; }),
                            ),
                    )),
                ))
                .into_node(), preview_view]),
                    when(!local, || {
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; gap: 6px; padding: 0px 9px; })
                            .children((icon("upload", 15., paper(0.55)), label(d("kept-here"), 16.).color(paper(0.6))))
                    }),
                    primary(t("song", "edit-save"), computed(|_| true), computed(|_| false), save),
                )),
        )
        .into_node()
}

pub fn view() -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let open = state();
    // The screen rises in once the art has grown; when closing it fades and
    // sinks (0.24 s) as the art shrinks, gone before the art leaves the page
    // around it.
    let content = computed(move |_| open.get_clone().map(|o| (o.chart, o.opened.to_bits())));
    let appeared = computed(move |_| open.get_clone().map_or(0., |o| o.opened + TRANSIT * 0.7));
    let entered = computed(move |_| open.get_clone().map_or(0., |o| o.entered));
    // The title and Play follow a swipe, fading as they go; the next
    // chart's slide in from the side the swipe came from.
    let follow = computed(move |_| {
        let (side, at) = open.get_clone().map_or((0., 0.), |o| (o.from_side, o.entered));
        let (moved, _) = offset();
        let y = moved + side * 56. * (1. - cubic_out(progress(at, SWAP_TIME)));
        (y, (1. - moved.abs() / 240.).clamp(0., 1.))
    });
    // Evenly, over the page still dimmed, so the bars and the title are
    // seen to go rather than vanishing in the first frames.
    let fade = computed(move |_| match open.get_clone() {
        Some(o) if o.closing => 1. - progress(o.start, TRANSIT * 0.6),
        _ => 1.,
    });
    let closing = open.map(|o| o.is_some_and(|o| o.closing));
    // The page dims first, under the growing card, and clears last, after
    // the card has shrunk back: the scrim leads in and trails out.
    let dim = computed(move |_| match open.get_clone() {
        Some(o) if o.closing => 1. - cubic_out(((progress(o.start, TRANSIT) - 0.45) / 0.55).clamp(0., 1.)),
        Some(o) => cubic_out(progress(o.start, TRANSIT * 0.6)),
        None => 0.,
    });
    // Each time a page goes over the screen or comes off it.
    let over = computed(|_| hidden());
    watch(over, move |over| {
        let over = over.get();
        if RESTORED.replace(false) {
            return;
        }
        if untracked(|| suspended().get().is_some()) {
            layer().set((now(), over));
            animate_for(super::PAGE_TIME + 0.1);
        }
    });
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            display: {open.map(|o| if o.is_some() { Display::Flex } else { Display::None })};
        })
        // Under a page pushed over it the screen sinks away, kept as it
        // was, and rises back when that page is popped.
        .opacity(computed(|_| layer_motion().1))
        .transform_list(computed(|_| Transform(vec![TransformOp::Translate(px(0.), px(layer_motion().0))])))
        .style(style! { pointer-events: {computed(move |_| if hidden() || closing.get() { mue_macroquad::input::hit_test::PointerEvents::None } else { mue_macroquad::input::hit_test::PointerEvents::Auto })}; })
        .children((
            flexbox().style(style! { position: absolute; inset: 0px; }).background(dim.map(super::scrim)),
            transit(viewport),
            keyed(content, move |content| {
                let Some((chart, _)) = content.clone() else { return flexbox().into_node() };
                let (a, b, c, e, f) = (chart.clone(), chart.clone(), chart.clone(), chart.clone(), chart.clone());
                // The board's order and circle outlive the panel; the row
                // left open does not.
                let purity = signal(false);
                let scope = signal(Circle::Global);
                {
                    let chart = chart.clone();
                    let first = std::cell::Cell::new(true);
                    watch(*purity, move |purity| {
                        let value = purity.get();
                        if !first.replace(false) {
                            load_board(&chart, value);
                        }
                    });
                }
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                    .opacity(fade)
                    .transform_list(fade.map(|f| Transform(vec![TransformOp::Translate(px(0.), px(22. * (1. - f)))])))
                    .children((
                        flexbox()
                            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                            .opacity(follow.map(|(_, alpha)| alpha))
                            .transform_list(follow.map(|(y, _)| Transform(vec![TransformOp::Translate(px(0.), px(y))])))
                            .children(info_block(chart.clone(), entered)),
                        // Play stays where it is while the charts change
                        // under it; only your best on it changes.
                        play_block(chart.clone(), appeared, entered, follow.map(|(_, alpha)| alpha)),
                        side_panels(chart.clone(), vec![
                            (Side::Leaderboard, Box::new(move || leaderboard_panel(a.clone(), purity, scope))),
                            (Side::Info, Box::new(move || info_panel(b.clone()))),
                            (Side::Mods, Box::new(mods_panel)),
                            (Side::Review, Box::new({
                                let c = c.clone();
                                move || review_panel(c.clone())
                            })),
                            (Side::Board, Box::new(move || board_panel(c.clone()))),
                            (Side::Edit, Box::new(move || edit_panel(e.clone()))),
                        ]),
                        top_bar(f, appeared),
                        // The back arrow, above everything on this screen.
                        flexbox()
                            .style(style! { position: absolute; left: 17px; top: 22px; })
                            .opacity(computed(move |_| cubic_out(progress(appeared.get() - TRANSIT * 0.4, 0.3))))
                            .on_activate(close)
                            .children(glyph(&icons().back, 45., paper(1.))),
                    ))
                    .into_node()
            }),
        ))
        .into_node()
}
