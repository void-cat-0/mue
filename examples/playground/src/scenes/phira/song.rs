//! A chart's song screen. The page dims and the tapped card grows to fill
//! the window (0.4 s, quartic out), then the screen rises in over the slowly drifting art:
//! level, state, and rating, the title and credits, and the uploader with
//! Practice and Adjust Offset at the bottom left; your best and the Play
//! pill at the bottom right; panel toggles at the top.
//!
//! Opened from a list (the library's tabs, a collection's Play and
//! Shuffle), a swipe up or down on the art changes to the next or previous
//! chart in it, like a playlist; closing then shrinks into that chart's
//! card.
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
    style::{FontSize, Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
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
/// How long the next chart takes to slide in.
const SWAP_TIME: f32 = 0.34;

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

/// Phira's mods: message key, group color.
pub const MODS: [(&str, [u8; 3]); 9] = [
    ("autoplay", [0x66, 0xCC, 0xFF]),
    ("flip-x", [0x8C, 0x66, 0xFF]),
    ("fade-in", [0xFF, 0x66, 0x66]),
    ("fade-out", [0xFF, 0x66, 0x66]),
    ("instant-death-ap", [0xFF, 0x66, 0x66]),
    ("instant-death-fc", [0xFF, 0x66, 0x66]),
    ("nightcore", [0xFF, 0x66, 0xAB]),
    ("rainbow", [0xFF, 0x66, 0xAB]),
    ("no-shader", [0xFF, 0xCC, 0x22]),
];
/// Mods that cannot both be on: Fade In/Fade Out, the two Instant Deaths.
const CONFLICTS: [(usize, usize); 2] = [(2, 3), (4, 5)];
/// Mods whose plays are unrated.
pub const UNRANKED: [usize; 2] = [0, 8];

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
    static PLAYLIST: Signal<Option<Playlist>> = Scope::null().run(|| signal(None));
    /// How far a vertical swipe has pulled the screen, in px, and when it
    /// was let go (it then eases back), or a negative time while held.
    static PULL: Signal<(f32, f32)> = Scope::null().run(|| signal((0., -10.)));
    /// The chart before a swipe, its art fading out under the new one.
    static PREVIOUS: Signal<Option<Rc<Chart>>> = Scope::null().run(|| signal(None));
    /// The open chart's leaderboard.
    static BOARD: Signal<Load<Rc<[Record]>>> = Scope::null().run(|| signal(Load::Loading));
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

fn previous() -> Signal<Option<Rc<Chart>>> {
    PREVIOUS.with(|p| *p)
}

fn suspended() -> Signal<Option<usize>> {
    SUSPENDED.with(|s| *s)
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

/// Hide the song screen under a page about to be pushed (a player's
/// profile): it shows again, as it was, once that page is popped.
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
    state().set(None);
    side().set(None);
    suspended().set(None);
    mods().set([false; 9]);
}

/// Grow `chart`'s card from `from` (window pixels) into its song screen.
pub fn open(chart: Rc<Chart>, from: Rect) {
    // A suspended screen gives way to the new one.
    if untracked(hidden) {
        state().set(None);
        side().set(None);
    }
    suspended().set(None);
    if state().get_clone_untracked().is_some() {
        return;
    }
    let chart = data::edited(chart);
    playlist().set(None);
    pull().set((0., -10.));
    previous().set(None);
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
    let busy = side().get_untracked().is_some() || state().get_clone_untracked().is_none_or(|open| open.closing);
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
                Some(next) => change_to(next, toward as f32),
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

/// Show `chart` in place of the open one; its title and Play slide in
/// from `from_side` (1 below, -1 above) while the art crossfades.
fn change_to(chart: Rc<Chart>, from_side: f32) {
    let Some(open) = state().get_clone_untracked() else { return };
    let chart = data::edited(chart);
    previous().set(Some(open.chart.clone()));
    pull().set((0., -10.));
    state().set(Some(Open { chart: chart.clone(), entered: now(), from_side, ..open }));
    load_chart(&chart);
    animate_for(SWAP_TIME + 0.45);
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
    let Some(open) = state().get_clone_untracked().filter(|open| !open.closing) else { return };
    // Into the card of the chart shown now, which a swipe may have changed.
    let from = playlist().get_clone_untracked().and_then(|list| (list.locate)(open.chart.id)).unwrap_or(open.from);
    pull().set((0., -10.));
    state().set(Some(Open { start: now(), closing: true, from, ..open }));
    animate_for(TRANSIT + 0.1);
}

/// Whether the song screen covers the whole window: open, grown, and not
/// closing. What lies below need not be drawn then.
pub fn covering() -> ReadSignal<bool> {
    let open = state();
    computed(move |_| !hidden() && open.get_clone().is_some_and(|open| !open.closing && progress(open.start, TRANSIT) >= 1.))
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
/// left, as one shader pass instead of three translucent layers filled
/// over the whole window.
const ART_SHADE: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 v_pos;
uniform vec4 u_rect;
uniform vec3 u_sweep;
void main() {
    vec2 uv = (v_pos - u_rect.xy) / max(u_rect.zw, vec2(1.0));
    // The band: 30 % of the width wide, turned 0.35 rad, centered at
    // u_sweep.x pixels from the left, brightest along its middle.
    vec2 n = vec2(cos(0.35), sin(0.35));
    vec2 c = vec2(u_rect.x + u_sweep.x, u_rect.y + u_rect.w * 0.5);
    float d = abs(dot(v_pos - c, n));
    float light = u_sweep.z * clamp(1.0 - d / max(u_sweep.y, 1.0), 0.0, 1.0);
    float down = uv.y < 0.55 ? mix(0.45, 0.5, uv.y / 0.55) : mix(0.5, 0.88, (uv.y - 0.55) / 0.45);
    float left = 0.35 * clamp(1.0 - uv.x / 0.6, 0.0, 1.0);
    float keep = (1.0 - down) * (1.0 - left);
    float alpha = 1.0 - (1.0 - light) * keep;
    gl_FragColor = vec4(vec3(light * keep / max(alpha, 0.0001)), alpha);
}
"#;

fn art_shade(live: ReadSignal<bool>, time: ReadSignal<f32>) -> Node {
    use macroquad::prelude::{UniformDesc, UniformType};
    use mue_macroquad::paint::material::UiMaterial;
    let material = Rc::new(
        UiMaterial::new(ART_SHADE, vec![UniformDesc::new("u_sweep", UniformType::Float3)], Vec::new()).expect("the art shade compiles"),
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
    });
    node.into_node()
}

/// The growing (or shrinking) art. At rest it drifts and pans slowly, a
/// soft light sweeps across it, and the edges darken.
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
    // Clear the state once the shrink has finished.
    watch(geometry, move |geometry| {
        if geometry.get().is_none() && open.get_clone_untracked().is_some_and(|o| o.closing) {
            open.set(None);
            shell().song.set(None);
            side().set(None);
        }
    });
    let part = move |f: fn(Rect) -> f32| geometry.map(move |g| Size::Px(g.map_or(0., |(r, _, _)| f(r))));
    let chart = open.map(|o| o.map(|o| o.chart));
    // A slow drift and pan of the art (a 30 s loop), as on a cover.
    // Only while the screen shows: a transform changing under a hidden
    // screen would still have the whole window laid out every frame.
    let time = use_time();
    let live = computed(move |_| geometry.get().is_some() && !hidden());
    let drift = computed(move |_| {
        if !live.get() {
            return Transform(vec![]);
        }
        let a = time.get() * std::f32::consts::TAU / 30.;
        let s = 1.06 + 0.03 * a.sin();
        // It follows a swipe a little, behind the title that follows it.
        let pulled = pulled() * 0.15;
        Transform(vec![
            TransformOp::Translate(Size::Percent(1.6 * a.cos()), Size::Percent(1.2 * (a * 0.7).sin())),
            TransformOp::Translate(Size::Px(0.), Size::Px(pulled)),
            TransformOp::Scale(s, s),
        ])
    });
    flexbox()
        .style(style! {
            position: absolute; overflow: hidden;
            display: {geometry.map(|g| if g.is_some() { Display::Flex } else { Display::None })};
            border-radius: {geometry.map(|g| Size::Px(4. * (1. - g.map_or(1., |(_, p, _)| p))))};
        })
        .opacity(geometry.map(|g| g.map_or(0., |(_, _, share)| share)))
        .inset_left(part(|r| r.x))
        .inset_top(part(|r| r.y))
        .width(part(|r| r.w))
        .height(part(|r| r.h))
        // Swiped up or down, the playlist's next or previous chart.
        .on_pan(swipe)
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .transform_list(drift)
                .children((
                    // After a swipe, the chart before fades out under the new one.
                    keyed(previous(), |chart| match chart {
                        Some(chart) => cover(chart, true),
                        None => flexbox().into_node(),
                    }),
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; })
                        .opacity(computed(move |_| match open.get_clone() {
                            Some(open) if previous().get_clone().is_some() => cubic_out(progress(open.entered, SWAP_TIME)),
                            _ => 1.,
                        }))
                        .children(keyed(chart, |chart| match chart {
                            Some(chart) => cover(chart, true),
                            None => flexbox().into_node(),
                        })),
                )),
            // The light sweeping across and the darkening at the bottom and
            // left, where the text sits, in one pass over the art.
            art_shade(live, time),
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
                row.push(image(texture).object_fill().style(style! { flex-shrink: 0; }).width(Size::Px(19.)).height(Size::Px(19.)).color(ink.clone()).into_node());
            }
            row.push(label(text, 22.).color(ink).into_node());
            if which == Side::Mods {
                row.push(mod_count(count));
            }
            card()
                .node_handle(handles[k])
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(0.))}; })
                .height(Size::Px(39.))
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
                .inset_left(computed(move |_| Size::Px(x.get())))
                .width(computed(move |_| Size::Px(w.get())))
                .opacity(computed(move |_| shown.get())),
            buttons,
        ))
        .into_node()
}

/// The number of mods on, in a dot that grows into the pill when the first
/// mod turns on (the pill widens with it), pops when the number changes,
/// and shrinks away when the last turns off.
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
        .style(style! { flex-shrink: 0; align-items: center; justify-content: center; })
        .width(p.map(move |p| Size::Px(side * p)))
        .style(style! { margin-left: {p.map(|p| Size::Px(-6. * (1. - p)))}; })
        .height(Size::Px(side))
        .children(
            flexbox()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
                .width(Size::Px(side))
                .height(Size::Px(side))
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
            .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(0.))}; })
            .height(Size::Px(39.))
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
        .style(style! { right: {Size::Px(17.)}; top: {Size::Px(25.)}; gap: {Size::Px(7.)}; })
        // Its left edge, for the side panel (see side_panels).
        .on_update(move |_: &f32| {
            if let Some(rect) = bar.rect()
                && (rect.x - top_bar_left().get_untracked()).abs() > 0.5
            {
                top_bar_left().set(rect.x);
            }
        })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children(pills),
            icon_button("flag", 39., move || super::report::open(super::report::Target::Chart(report_chart.clone()))),
            card()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; background: {dim(0.45)}; })
                .width(Size::Px(39.))
                .height(Size::Px(39.))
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
    (p.into(), p.map(|p| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(22. * (1. - p)))])).into())
}

/// The uploader: avatar and name, opening their profile.
fn uploader(id: i32, size: f32) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(2.), Size::Px(2.), Size::Px(2.), Size::Px(9.))}; })
        .background(dim(0.35))
        .on_activate(move || super::profile::open(id))
        .children((player_avatar(id, 12.), player_name(id, size).style(style! { margin-right: {Size::Px(6.)}; })))
        .into_node()
}

/// A dark pill with an icon: Practice, Review, Edit.
fn pill_button(name: &'static str, text: Prop<Rc<str>>, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(11.), Size::Px(0.))}; })
        .background(dim(0.4))
        .outline(Size::Px(1.), paper(0.18), Size::Px(-1.))
        .height(Size::Px(34.))
        .on_activate(action)
        .children((icon(name, 15., paper(0.85)), label(text, 19.)))
        .into_node()
}

/// Level, state, and rating; the title; the credits on one line; the
/// uploader and the practice and offset buttons.
fn info_block(chart: Rc<Chart>, start: ReadSignal<f32>) -> Node {
    let (alpha, lift) = rise(start, 0.08);
    let credit = |name: &'static str, value: Rc<str>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; min-width: 0px; flex-shrink: 1; })
            .gap(Size::Px(4.))
            .children((icon(name, 15., paper(0.55)), label(value, 19.).style(style! { text-overflow: ellipsis; min-width: 0px; })))
    };
    let practice_chart = chart.clone();
    let mut actions = vec![
        match chart.uploader {
            Some(id) => uploader(id, 18.),
            None => flexbox().into_node(),
        },
        pill_button("play", t("song", "exercise"), move || super::play::start_practice(practice_chart.clone())),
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
        .style(style! { left: {Size::Px(34.)}; bottom: {Size::Px(34.)}; gap: {Size::Px(8.)}; width: {Size::Px(672.)}; })
        .opacity(alpha)
        .transform_list(lift)
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: {Size::Px(7.)}; })
                .children((level_pill(&chart, 19., true), state_badge(chart.state, 18.), rating(&chart, 19., true))),
            bold(chart.name.clone(), 58.).style(style! { text-overflow: ellipsis; max-width: 100%; }),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; max-width: 100%; })
                .style(style! { gap: {Size::Px(17.)}; })
                .children((credit("music", chart.composer.clone()), credit("pencil", chart.charter.clone()))),
            flexbox()
                .node_handle(super::tour::spot("song.tools"))
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: {Size::Px(7.)}; margin-top: {Size::Px(4.)}; })
                .children(actions),
        ))
        .into_node()
}

/// The clear (AP or FC) as a small chip, or nothing.
pub fn clear_chip(best: &Record, size: f32) -> Node {
    match Clear::of(best) {
        Clear::Played => flexbox().into_node(),
        clear => flexbox()
            .style(style! { align-items: center; justify-content: center; border-radius: {Size::Px(4.)}; flex-shrink: 0; })
            .style(style! { padding: {(Size::Px(size * 0.275), Size::Px(0.))}; })
            .height(Size::Px(size * 0.875))
            .background(Brush::Solid(clear.color()))
            .children(bold(clear.label(), size * 0.9).color(chosen_text()).line_height(Size::Px(size * 0.875)))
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
fn play_block(chart: Rc<Chart>, start: ReadSignal<f32>) -> Node {
    let (alpha, lift) = rise(start, 0.16);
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
                .style(style! { gap: {Size::Px(12.)}; padding: {(Size::Px(12.), Size::Px(10.))}; margin-bottom: {Size::Px(9.)}; })
                .children((
                    // The band of light.
                    flexbox()
                        .style(style! { position: absolute; top: -20%; bottom: -20%; width: 35%; pointer-events: none; })
                        .opacity(sweep.map(|x| if (0. ..1.).contains(&x) { 1. } else { 0. }))
                        .transform_list(sweep.map(|x| Transform(vec![TransformOp::Translate(Size::Percent(-100. + 400. * x.max(0.)), Size::Px(0.)), TransformOp::Rotate(0.3)])))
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
                                .style(style! { position: absolute; border-radius: 999px; pointer-events: none; })
                                .width(Size::Px(67.))
                                .height(Size::Px(67.))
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
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(2.)).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                            caption(d("my-best")),
                            flexbox()
                                .opacity(after)
                                .transform_list(after.map(|a| Transform(vec![TransformOp::Translate(Size::Px(-6. * (1. - a)), Size::Px(0.))])))
                                .children(clear_chip(&best, 15.)),
                            label(gain.map(|g| Rc::<str>::from(g.map_or(String::new(), |(n, _)| format!("+{n}")))), 16.)
                                .color(Brush::Solid(Color::from_rgba(0x8F, 0xE3, 0x9E, 255)))
                                .opacity(gain_alpha),
                        )),
                        digits(shown_score, 38.),
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; })
                            .gap(Size::Px(11.))
                            .opacity(after)
                            .transform_list(after.map(|a| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(6. * (1. - a)))])))
                            .children((
                                label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 19.),
                                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(3.)).children((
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
    let play = card()
        .node_handle(play_handle)
        .on_update(track_landing(play_handle, move || !has_best.get_untracked()))
        .style(style! {
            flex-direction: row; align-items: center; justify-content: center;
            border-radius: 999px; background: {paper(1.)};
            transition: 160ms ease-out;
            hover { transform: scale(1.03); }
        })
        .style(style! { gap: {Size::Px(9.)}; })
        .outline(tag_p.map(|p| Size::Px(2.5 * p)), Brush::Solid(amber), Size::Px(0.))
        .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
        .height(Size::Px(62.))
        .on_activate(move || super::play::start(play_chart.clone()))
        .children((
            glyph(&icons().play, 34., chosen_text()),
            bold(t("home", "play"), 32.).letter_spacing(Size::Px(3.)).color(chosen_text()),
            flexbox()
                .style(style! { flex-shrink: 0; overflow: hidden; flex-direction: row; })
                .width(tag_p.map(|p| Size::Px(73. * p)))
                .style(style! { margin-left: {tag_p.map(|p| Size::Px(-9. * (1. - p)))}; })
                .opacity(tag_p)
                .children(
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
                        .width(Size::Px(73.))
                        .height(Size::Px(24.))
                        .background(Brush::Solid(amber))
                        .children(bold("UNRATED", 16.).color(chosen_text()).line_height(Size::Px(24.))),
                ),
        ));
    flexbox()
        .style(style! { position: absolute; flex-direction: column; align-items: stretch; })
        .style(style! { right: {Size::Px(34.)}; bottom: {Size::Px(34.)}; })
        .width(Size::Px(336.))
        .opacity(alpha)
        .transform_list(lift)
        .children((
            my_standing(chart.clone()),
            best_card,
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
fn side_panels(chart: Rc<Chart>, contents: Vec<(Side, Box<dyn FnOnce() -> Node>)>) -> Node {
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
            let opened = signal(false);
            watch(shown, move |shown| {
                if shown.get() {
                    opened.set(true);
                }
            });
            let mut build = Some(build);
            let body = keyed(opened, move |&on| match (on, build.take()) {
                (true, Some(build)) => build(),
                (false, kept) => {
                    build = kept;
                    flexbox().into_node()
                }
                (true, None) => flexbox().into_node(),
            });
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px; flex-direction: column;
                    display: {shown.map(|on| if on { Display::Flex } else { Display::None })};
                })
                .style(style! { padding-left: {Size::Px(17.)}; padding-right: {Size::Px(17.)}; padding-top: {Size::Px(84.)}; padding-bottom: {Size::Px(17.)}; })
                .opacity(motion.map(|m| m.map_or(0., |(_, alpha)| alpha)))
                .transform_list(motion.map(|m| Transform(vec![TransformOp::Translate(Size::Px(m.map_or(0., |(dx, _)| dx)), Size::Px(0.))])))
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
        if left > 0. { (v.width - left + 17.).max(PANEL_WIDTH * 0.8) } else { PANEL_WIDTH }
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; display: {visible.map(|on| if on { Display::Flex } else { Display::None })}; })
        .children((
            // The dim only left of the panel: under it, it would be filled
            // over by the panel's opaque glass anyway.
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; background: {p.map(|p| dim(0.5 * p))}; })
                .inset_right(computed(move |_| Size::Px((width.get() - (1. - p.get()) * (width.get() + 20.)).max(0.))))
                .on_activate(close),
            flexbox()
                .style(style! {
                    position: absolute; top: 0px; bottom: 0px; right: 0px; overflow: hidden;
                    transform: {computed(move |_| Transform(vec![TransformOp::Translate(Size::Px((1. - p.get()) * (width.get() + 20.)), Size::Px(0.))]))};
                })
                .width(width.map(Size::Px))
                .outline(Size::Px(1.), paper(0.06), Size::Px(-1.))
                .children((
                    // The glass: the chart's art blurred once on a worker
                    // (as the results show it), kept where the art lies on
                    // screen while the panel slides, under the black tint.
                    // It reads as a backdrop blur at the cost of one quad.
                    flexbox()
                        .style(style! { position: absolute; top: 0px; pointer-events: none; })
                        .inset_left(computed(move |_| Size::Px(-(viewport.get().width - width.get()) - (1. - p.get()) * (width.get() + 20.))))
                        .width(viewport.map(|v| Size::Px(v.width)))
                        .height(viewport.map(|v| Size::Px(v.height)))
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
                    .style(style! { flex-direction: column; min-width: 0px; })
                    .gap(Size::Px(1.))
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
                .style(style! { padding-left: {Size::Px(46.)}; padding-right: {Size::Px(9.)}; padding-top: {Size::Px(1.)}; padding-bottom: {Size::Px(11.)}; gap: {Size::Px(8.)}; })
                .children((
                    flexbox().style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; }).height(Size::Px(3.)).children(bar),
                    flexbox().style(style! { flex-direction: row; justify-content: space-between; }).gap(Size::Px(7.)).children(figures),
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
            .style(style! { flex-direction: row; align-items: center; flex: 1; min-width: 0px; })
            .gap(Size::Px(9.))
            .children((avatar(None, 18.), label(name.clone(), 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
            .into_node(),
        None => flexbox()
            .style(style! { flex-direction: row; align-items: center; flex: 1; min-width: 0px; })
            .gap(Size::Px(9.))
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
        .style(style! { flex-direction: column; flex-shrink: 0; border-radius: {Size::Px(7.)}; transition: 200ms ease-out; })
        .background(tint)
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; })
                .style(style! { gap: {Size::Px(9.)}; padding-left: {Size::Px(9.)}; padding-right: {Size::Px(9.)}; })
                .height(Size::Px(62.))
                .on_activate(move || expanded.update(|e| *e = if *e == Some(id) { None } else { Some(id) }))
                .children((
                    digits(Rc::<str>::from(if rank > 0 { format!("{rank}") } else { "–".into() }), 22.)
                        .color(rank_color(rank))
                        .width(Size::Px(28.)),
                    who,
                    rank_badge(record.grade(), 28.),
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(Size::Px(1.)).width(Size::Px(140.)).children((
                        digits(value, 25.),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((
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
            .style(style! { flex-direction: row; align-items: center; })
            .gap(Size::Px(7.))
            .opacity(alpha)
            .children((
                digits(Rc::<str>::from(format!("#{}", record.rank.unwrap_or(0))), 17.).width(Size::Px(39.)),
                flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: row; }).children(who),
                digits(Rc::<str>::from(format!("{:07}", record.score)), 17.),
            ))
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: column; })
        .children(keyed(near, move |near| match near {
            Some(near) if near.len() > 1 => card()
                .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; })
                .style(style! { gap: {Size::Px(2.)}; padding: {(Size::Px(8.), Size::Px(6.))}; margin-bottom: {Size::Px(7.)}; })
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
        .style(style! { gap: {Size::Px(9.)}; padding-left: {Size::Px(9.)}; padding-right: {Size::Px(9.)}; })
        .height(Size::Px(62.))
        .children((
            flexbox().width(Size::Px(28.)),
            skeleton_circle(18.),
            flexbox().style(style! { flex: 1; }).children(skeleton(Some(101.), 15.)),
            skeleton(Some(28.), 28.),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(Size::Px(4.)).width(Size::Px(140.)).children((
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
        .style(style! { gap: {Size::Px(6.)}; padding-left: {Size::Px(9.)}; })
        .children((bold(title, 38.).style(style! { flex: 1; }), extra))
        .into_node()
}

/// Leaderboard: everyone or the players you follow, by score or purity;
/// ranked rows expand into their judgments, and your best sits among them
/// at its rank. Opened from your standing, it scrolls to your row.
fn leaderboard_panel(chart: Rc<Chart>) -> Node {
    let purity = signal(false);
    let scope = signal(Circle::Global);
    let expanded: Signal<Option<i32>> = signal(None);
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
                    .style(style! { flex-direction: column; width: 100%; })
                    .gap(Size::Px(2.))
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
        .style(style! { gap: {Size::Px(9.)}; })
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
        .style(style! { gap: {Size::Px(11.)}; min-height: {Size::Px(28.)}; })
        .children((label(name, 19.).color(paper(0.55)).width(Size::Px(123.)), flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: row; align-items: center; }).children(value.into_node())))
        .into_node()
}

/// A card of facts with a caption.
fn info_card(title: Prop<Rc<str>>, content: Vec<Node>) -> Node {
    panel()
        .style(style! { flex-shrink: 0; })
        // Its text 0.016 in, in line with the panel's heading.
        .style(style! { padding-left: {Size::Px(9.)}; padding-right: {Size::Px(9.)}; padding-top: {Size::Px(11.)}; padding-bottom: {Size::Px(11.)}; gap: {Size::Px(4.)}; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.05)))
        .children({
            let mut children = vec![caption(title).style(style! { margin-bottom: {Size::Px(3.)}; }).into_node()];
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
        .style(style! { position: relative; flex-direction: row; overflow: visible; width: 100%; flex-shrink: 0; margin-top: {Size::Px(6.)}; })
        .height(Size::Px(7.))
        .children((
            flexbox().style(style! { flex-direction: row; width: 100%; height: 100%; overflow: hidden; border-radius: 999px; }).children(stops),
            flexbox()
                .style(style! { position: absolute; border-radius: 999px; background: #ffffff; })
                .style(style! { left: {Size::Percent(marker)}; top: {Size::Px(-4.)}; margin-left: {Size::Px(-2.)}; })
                .width(Size::Px(4.))
                .height(Size::Px(16.)),
        ))
        .into_node();
    let notes = notes(&chart);
    let summary = flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; })
        .gap(Size::Px(28.))
        .children((
            flexbox().style(style! { flex-direction: column; }).gap(Size::Px(2.)).children((
                caption(t("song", "info-rating")),
                flexbox().style(style! { flex-direction: row; align-items: flex-end; }).gap(Size::Px(4.)).children((
                    digits(Rc::<str>::from(chart.rating.map_or("–".to_string(), |r| format!("{r:.2}"))), 40.),
                    label("/ 5.00", 19.).color(paper(0.55)).style(style! { margin-bottom: {Size::Px(3.)}; }),
                )),
                label(Rc::<str>::from(format!("{} ★", data::compact(chart.votes as u64))), 16.).color(paper(0.5)),
            )),
            flexbox().style(style! { flex-direction: column; }).gap(Size::Px(2.)).children((
                caption(t("song", "info-difficulty")),
                digits(Rc::<str>::from(format!("{:.1}", chart.difficulty)), 40.),
                label(Rc::<str>::from(format!("{notes} notes")), 16.).color(paper(0.5)),
            )),
            flexbox().style(style! { flex-direction: column; }).gap(Size::Px(2.)).children((
                caption(t("song", "info-type")),
                flexbox().style(style! { flex-direction: row; margin-top: {Size::Px(7.)}; }).children(state_badge(chart.state, 20.)),
            )),
        ))
        .into_node();
    let tags = flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; })
        .style(style! { gap: {Size::Px(4.)}; })
        .children(
            chart
                .tags
                .iter()
                .map(|tag| {
                    flexbox()
                        .style(style! { border-radius: 999px; })
                        .style(style! { padding: {(Size::Px(9.), Size::Px(3.))}; })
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
                .style(style! { flex-direction: row; align-items: center; })
                .gap(Size::Px(6.))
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
                .style(style! { gap: {Size::Px(13.)}; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(22.), Size::Px(0.))}; })
                .children(sections),
        )
        .into_node()
}

/// What a mod does, played on a tiny lane: two notes fall to a judgeline
/// in turn and burst as they are hit, and the mod changes that. Autoplay's
/// robot hits them; Mirror shows each note's reflection; the Fades hide
/// the notes near the top or the line; the Instant Deaths fail the screen
/// red on a Good or a miss; Nightcore falls faster; Rainbow colors them;
/// No Shader strikes out a lit band. Runs while the Mods panel shows.
fn mod_preview(k: usize, tint: Color, on: ReadSignal<bool>, time: ReadSignal<f32>, live: ReadSignal<bool>) -> Node {
    const W: f32 = 52.;
    const H: f32 = 36.;
    const LINE: f32 = 25.;
    const NOTE: f32 = 16.;
    /// The part of a note's cycle spent falling; the rest is its burst.
    const FALL: f32 = 0.8;
    let period = if k == 6 { 0.7 } else { 1.4 };
    let lanes = if k == 1 { [12., 17.] } else { [18., 34.] };
    let smooth = |x: f32| {
        let x = x.clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    // Cycle position 0..1 of note `n` (the second runs half a cycle behind).
    let phase = move |n: usize| computed(move |_| if live.get() { (time.get() / period + n as f32 * 0.5).fract() } else { 0.3 + n as f32 * 0.4 });
    let fails = move |n: usize| n == 1 && (k == 4 || k == 5);
    let place = |x: f32, y: f32| Transform(vec![TransformOp::Translate(Size::Px(x), Size::Px(y))]);
    let mut parts: Vec<Node> = Vec::new();
    // The judgeline.
    parts.push(
        flexbox()
            .style(style! { position: absolute; left: 0px; top: 0px; border-radius: 999px; pointer-events: none; })
            .width(Size::Px(W - 12.))
            .height(Size::Px(2.))
            .transform_list(place(6., LINE - 1.))
            .background(paper(0.85))
            .into_node(),
    );
    if k == 1 {
        // The mirror's axis.
        parts.push(
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; pointer-events: none; })
                .width(Size::Px(1.))
                .height(Size::Px(H - 8.))
                .transform_list(place(W / 2., 4.))
                .background(Brush::Solid(Color { a: 0.5, ..tint }))
                .into_node(),
        );
    }
    if k == 8 {
        // A lit band, struck out.
        parts.push(
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; pointer-events: none; })
                .width(Size::Px(W))
                .height(Size::Px(14.))
                .transform_list(place(0., 6.))
                .background(linear_gradient(
                    (0., 0.5),
                    (1., 0.5),
                    [
                        ColorStop::new(0., Color { a: 0., ..tint }),
                        ColorStop::new(0.5, Color { a: 0.55, ..tint }),
                        ColorStop::new(1., Color { a: 0., ..tint }),
                    ],
                ))
                .into_node(),
        );
        parts.push(
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; border-radius: 999px; pointer-events: none; })
                .width(Size::Px(30.))
                .height(Size::Px(2.))
                .transform_list(Transform(vec![TransformOp::Translate(Size::Px(11.), Size::Px(12.)), TransformOp::Rotate(-0.5)]))
                .background(Brush::Solid(tint))
                .into_node(),
        );
    }
    for n in 0..2 {
        let f = phase(n);
        let lane = lanes[n];
        // Down to the line, or through it on a miss.
        let y = computed(move |_| {
            let u = f.get() / FALL;
            if k == 5 && n == 1 { 2. + (LINE - 2.) * u.min(1.3) } else { 2. + (LINE - 2.) * u.min(1.) }
        });
        let falling = computed(move |_| f.get() < FALL || (k == 5 && n == 1 && f.get() < FALL * 1.3));
        let alpha = computed(move |_| {
            if !falling.get() {
                return 0.;
            }
            let u = f.get() / FALL;
            match k {
                2 => smooth((u - 0.35) / 0.4),
                3 => 1. - smooth((u - 0.2) / 0.4),
                _ => 1.,
            }
        });
        let color = computed(move |_| match k {
            7 => Brush::Solid(super::hsl(time.get() * 180. + n as f32 * 120., 0.9, 0.7, 1.)),
            _ => paper(0.95),
        });
        let mut copies = vec![(lane, 1.)];
        if k == 1 {
            copies.push((W - lane, 0.35));
        }
        for (x, strength) in copies {
            parts.push(
                flexbox()
                    .style(style! { position: absolute; left: 0px; top: 0px; border-radius: 1px; pointer-events: none; })
                    .width(Size::Px(NOTE))
                    .height(Size::Px(3.))
                    .background(color)
                    .opacity(alpha.map(move |a| a * strength))
                    .transform_list(y.map(move |y| place(x - NOTE / 2., y - 1.5)))
                    .into_node(),
            );
        }
        // The burst: Perfect gold, or a Good's blue where that fails.
        if !(k == 5 && n == 1) {
            let burst = computed(move |_| ((f.get() - FALL) / (1. - FALL)).max(0.));
            let ring = if fails(n) { Color::from_rgba(0x9F, 0xD8, 0xFF, 255) } else { Color::from_rgba(0xFF, 0xE6, 0x9A, 255) };
            parts.push(
                flexbox()
                    .style(style! { position: absolute; left: 0px; top: 0px; pointer-events: none; })
                    .width(Size::Px(12.))
                    .height(Size::Px(12.))
                    .outline(Size::Px(1.5), Brush::Solid(ring), Size::Px(-1.5))
                    .opacity(burst.map(|b| if b > 0. { 1. - b } else { 0. }))
                    .transform_list(burst.map(move |b| {
                        let s = 0.5 + b;
                        Transform(vec![TransformOp::Translate(Size::Px(lane - 6.), Size::Px(LINE - 6.)), TransformOp::Scale(s, s), TransformOp::Rotate(0.785)])
                    }))
                    .into_node(),
            );
        }
    }
    if k == 0 {
        // The robot, moving to each note's lane before it lands.
        let f = phase(0);
        let x = computed(move |_| {
            let f = f.get();
            // Under note 0 from 0.55 of its fall to its hit, then under
            // note 1 (half a cycle behind) the same way.
            let toward = |at: f32| smooth((f - at) / 0.25);
            let to_second = toward(0.85) - toward(0.35);
            lanes[0] + (lanes[1] - lanes[0]) * to_second.clamp(0., 1.)
        });
        parts.push(
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; pointer-events: none; })
                .transform_list(x.map(move |x| place(x - 5., LINE + 1.)))
                .children(match &icons().mods[0] {
                    Some(texture) => glyph(texture, 10., Brush::Solid(tint)),
                    None => flexbox().into_node(),
                })
                .into_node(),
        );
    }
    if k == 4 || k == 5 {
        // The fail: the lane flushes red as the second note goes wrong.
        let f = phase(1);
        parts.push(
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .background(Brush::Solid(Color::new(1., 0.25, 0.25, 1.)))
                .opacity(computed(move |_| {
                    let at = if k == 5 { FALL * 1.1 } else { FALL };
                    let x = (f.get() - at) / 0.18;
                    if (0. ..1.).contains(&x) { 0.45 * (1. - x) } else { 0. }
                }))
                .into_node(),
        );
    }
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; overflow: hidden; border-radius: {Size::Px(7.)}; transition: 160ms ease-out; })
        .width(Size::Px(W))
        .height(Size::Px(H))
        .background(on.map(move |on| Brush::Solid(Color { a: if on { 0.3 } else { 0.14 }, ..tint })))
        .children(parts)
        .into_node()
}

/// The amber UNRATED tag, as on Play.
fn unrated_tag(size: f32) -> Node {
    flexbox()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(size * 0.45), Size::Px(0.))}; })
        .height(Size::Px(size * 1.5))
        .background(Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0x70, 255)))
        .children(bold("UNRATED", size).color(chosen_text()).line_height(Size::Px(size * 1.5)))
        .into_node()
}

/// Mods: one card each, with its group's color and a preview of what it
/// does; an active mod takes that color's tint and a check. A conflict
/// turns its partner off. Unrated mods carry Play's UNRATED tag.
fn mods_panel() -> Node {
    let time = use_time();
    let live = computed(move |_| matches!(side().get(), Some((Side::Mods, _, false))) && !hidden());
    let active = mods();
    // The mod a conflict last turned off, and when.
    let bumped = signal((usize::MAX, -10_f32));
    let cards = MODS
        .iter()
        .enumerate()
        .map(|(k, &(_, [r, g, b]))| {
            let on = active.map(move |m| m[k]);
            let tint = Color::from_rgba(r, g, b, 255);
            let shake = computed(move |_| {
                let (which, at) = bumped.get();
                if which != k {
                    return 0.;
                }
                let x = progress(at, 0.45);
                (x * std::f32::consts::TAU * 3.).sin() * (1. - x).powi(2)
            });
            card()
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; transition: 160ms ease-out; })
                .style(style! { gap: {Size::Px(10.)}; padding: {(Size::Px(11.), Size::Px(9.))}; })
                .transform_list(shake.map(|s| Transform(vec![TransformOp::Translate(Size::Px(4. * s), Size::Px(0.))])))
                .background(on.map(move |on| Brush::Solid(if on { Color { a: 0.2, ..tint } } else { Color::new(1., 1., 1., 0.05) })))
                .outline(Size::Px(1.), on.map(move |on| Brush::Solid(if on { Color { a: 0.75, ..tint } } else { Color::TRANSPARENT })), Size::Px(-1.))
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
                    mod_preview(k, tint, on, time, live),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).style(style! { gap: {Size::Px(2.)}; }).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; }).gap(Size::Px(7.)).children((
                            bold(mod_name(k), 22.).into_node(),
                            if UNRANKED.contains(&k) { unrated_tag(13.) } else { flexbox().into_node() },
                        )),
                        label(mod_about(k), 16.).text_wrap(true).color(paper(0.6)),
                    )),
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
                        .width(Size::Px(22.))
                        .height(Size::Px(22.))
                        .background(on.map(move |on| Brush::Solid(if on { tint } else { Color::new(1., 1., 1., 0.08) })))
                        .opacity(on.map(|on| if on { 1. } else { 0.6 }))
                        .children(icon("check", 12., on.map(|on| if on { Brush::Solid(Color::new(0.08, 0.08, 0.1, 1.)) } else { Brush::Solid(Color::TRANSPARENT) }))),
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
                        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(9.), Size::Px(4.))}; })
                        .background(dim(0.3))
                        .on_activate(move || active.set([false; 9]))
                        .children((icon("close", 12., paper(0.8)), label(d("all-off"), 19.)))
                })
                .animation(PresenceAnimation::fade().scale(0.9))
                .transition(mue_macroquad::motion::transition::Transition::ease_out(0.18)),
            ),
            flexbox().style(style! { flex-shrink: 0; }).height(Size::Px(9.)),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).style(style! { gap: {Size::Px(7.)}; }).children(cards)),
        ))
        .into_node()
}

/// A dark action pill that builds a request and says it was not sent.
fn vote_button(name: &'static str, text: Prop<Rc<str>>, tint: Color, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; flex: 1; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(11.), Size::Px(0.))}; })
        .height(Size::Px(39.))
        .background(Brush::Solid(Color { a: 0.2, ..tint }))
        .outline(Size::Px(1.), Brush::Solid(Color { a: 0.6, ..tint }), Size::Px(-1.))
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
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; padding-left: {Size::Px(9.)}; padding-right: {Size::Px(9.)}; })
        .gap(Size::Px(7.))
        .children(
            steps
                .into_iter()
                .enumerate()
                .flat_map(|(i, (name, done))| {
                    let mut nodes = Vec::new();
                    if i > 0 {
                        nodes.push(flexbox().style(style! { flex: 1; }).height(Size::Px(2.)).background(paper(if done { 0.6 } else { 0.15 })).into_node());
                    }
                    nodes.push(
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
                            .gap(Size::Px(4.))
                            .children((
                                flexbox()
                                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; })
                                    .width(Size::Px(22.))
                                    .height(Size::Px(22.))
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
                .style(style! { gap: {Size::Px(13.)}; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(22.), Size::Px(0.))}; })
                .children((heading(title, flexbox().into_node()), flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(13.)).children(content))),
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
                    flexbox().style(style! { flex-direction: row; }).gap(Size::Px(7.)).children((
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
            .style(style! { flex-direction: column; })
            .gap(Size::Px(9.))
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
                            .style(style! { flex-direction: column; })
                            .gap(Size::Px(4.))
                            .children((
                                match (reviewer, name) {
                                    (Some(id), _) => flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((player_avatar(id, 10.), player_name(id, 18.))).into_node(),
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
                        flexbox().style(style! { flex-direction: row; }).gap(Size::Px(7.)).children((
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
            caption(d("history")).style(style! { padding-left: {Size::Px(9.)}; }).into_node(),
            flexbox().style(style! { flex-direction: column; padding-left: {Size::Px(9.)}; padding-right: {Size::Px(9.)}; }).children(history).into_node(),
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
                    .style(style! { flex-direction: row; align-items: center; })
                    .gap(Size::Px(6.))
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
            .style(style! { flex-direction: column; })
            .gap(Size::Px(4.))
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
                    .style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; })
                    .height(Size::Px(6.))
                    .background(Brush::Solid(Color { a: 0.5, ..green }))
                    .children(
                        flexbox()
                            .style(style! { height: 100%; })
                            .width(computed(move |_| Size::Percent(shown.get() * 100.)))
                            .background(Brush::Solid(red)),
                    ),
                presence(lead.map(|l| l >= 2), move || {
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; })
                        .gap(Size::Px(4.))
                        .children((glyph(&icons().warn, 13., Brush::Solid(red)), label(d("objection-final"), 16.).color(paper(0.75))))
                })
                .collapse(true),
            ))
            .into_node()
    };
    let voting = flexbox()
        .style(style! { flex-direction: column; })
        .gap(Size::Px(8.))
        .children((
            bar,
            flexbox().style(style! { flex-direction: row; }).gap(Size::Px(7.)).children((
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
                .style(style! { padding-left: {Size::Px(10.)}; padding-right: {Size::Px(10.)}; })
                .height(Size::Px(29.))
                .background(on.map(|on| if on { paper(1.) } else { paper(0.08) }))
                .on_activate(move || reason.set(Some(k)))
                .children(label(d(key), 19.).color(on.map(|on| if on { chosen_text() } else { paper(0.85) })))
                .into_node()
        })
        .collect::<Vec<_>>();
    let form = flexbox()
        .style(style! { flex-direction: column; })
        .gap(Size::Px(8.))
        .children((
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).gap(Size::Px(4.)).children(chips),
            super::widgets::field_with(note, d("objection-what"), TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Send, Some(Rc::new(raise))),
            primary(d("objection-raise"), reason.map(|r| r.is_some()), computed(|_| false), raise),
        ))
        .into_node();
    let start = card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; })
        .style(style! { gap: {Size::Px(6.)}; })
        .height(Size::Px(39.))
        .background(Brush::Solid(Color { a: 0.14, ..red }))
        .outline(Size::Px(1.), Brush::Solid(Color { a: 0.5, ..red }), Size::Px(-1.))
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
            .style(style! { flex-direction: column; flex-shrink: 0; })
            .gap(Size::Px(4.))
            // Enter or the keyboard's Next moves on to the next field.
            .children((caption(title), super::widgets::field_with(model, "", TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Next, None)))
            .into_node()
    };
    let save_chart = chart.clone();
    let save = move || {
        let mut edited = (*save_chart).clone();
        edited.name = name.get_clone_untracked().trim().into();
        edited.composer = composer.get_clone_untracked().trim().into();
        edited.charter = charter.get_clone_untracked().trim().into();
        edited.illustrator = illustrator.get_clone_untracked().trim().into();
        let level_text = level.get_clone_untracked();
        let mut words = level_text.split_whitespace();
        if let Some(first) = words.next() {
            edited.class = first.into();
            edited.level = words.collect::<Vec<_>>().join(" ").into();
        }
        if let Ok(value) = difficulty.get_clone_untracked().trim().parse::<f32>() {
            edited.difficulty = value.clamp(0., 20.);
        }
        let mut all = tags.get_clone_untracked();
        all.push(Rc::from(DIVISIONS[division.get_untracked()]));
        edited.tags = all.into();
        edited.description = description.get_clone_untracked().trim().into();
        data::edit(Rc::new(edited));
        super::note_done(text_now("song", "edit-saved"));
        close();
    };
    let local = chart.local();
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: {Size::Px(11.)}; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(22.), Size::Px(0.))}; })
                .children((
                    heading(t("chart_info", "edit-chart"), flexbox().into_node()),
                    row(t("chart_info", "chart-name"), name),
                    flexbox().style(style! { flex-direction: row; }).gap(Size::Px(9.)).children((
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "composer"), composer)),
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "author"), charter)),
                    )),
                    flexbox().style(style! { flex-direction: row; }).gap(Size::Px(9.)).children((
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "illustrator"), illustrator)),
                        flexbox().style(style! { flex: 1; flex-direction: column; }).children(row(t("chart_info", "level-displayed"), level)),
                        flexbox().style(style! { flex-direction: column; }).width(Size::Px(101.)).children(row(t("chart_info", "diff"), difficulty)),
                    )),
                    flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).gap(Size::Px(4.)).children((
                        caption(t("chart_info", "tags")),
                        flexbox().style(style! { flex-direction: row; }).children(segmented(DIVISIONS.iter().enumerate().map(|(i, key)| (t("tags", key), i)).collect(), division, 18.)),
                        super::widgets::tag_editor(tags, suggestions.clone(), 64),
                    )),
                    flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).gap(Size::Px(4.)).children((
                        caption(t("chart_info", "intro")),
                        flexbox()
                            // The shared text area's shape, in the song
                            // screen's own dark tint over the art.
                            .style(style! { border-radius: {Size::Px(7.)}; })
                            .style(style! { padding: {(Size::Px(11.), Size::Px(11.))}; })
                            .background(dim(0.35))
                            .outline(Size::Px(1.), paper(0.12), Size::Px(-1.))
                            .children(
                                textarea()
                                    .model(description)
                                    .rows(4)
                                    .variant(InputVariant::Unstyled)
                                    .style(style! { width: 100%; color: #ffffff; })
                                    .style(style! { font-size: {FontSize::Px(16.)}; }),
                            ),
                    )),
                    when(!local, || {
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; })
                            .gap(Size::Px(6.))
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
    // The screen rises in once the art has grown; when closing it is gone
    // (0.12 s) before the shrinking art leaves the page around it.
    let content = computed(move |_| open.get_clone().map(|o| (o.chart, o.opened.to_bits())));
    let appeared = computed(move |_| open.get_clone().map_or(0., |o| o.opened + TRANSIT * 0.7));
    let entered = computed(move |_| open.get_clone().map_or(0., |o| o.entered));
    // The title and Play follow a swipe, fading as they go; the next
    // chart's slide in from the side the swipe came from.
    let follow = computed(move |_| {
        let (side, at) = open.get_clone().map_or((0., 0.), |o| (o.from_side, o.entered));
        let y = pulled() + side * 56. * (1. - cubic_out(progress(at, SWAP_TIME)));
        (y, (1. - pulled().abs() / 240.).clamp(0., 1.))
    });
    let fade = computed(move |_| match open.get_clone() {
        Some(o) if o.closing => 1. - cubic_out(progress(o.start, TRANSIT * 0.3)),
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
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            display: {open.map(|o| if o.is_some() { Display::Flex } else { Display::None })};
        })
        // Hidden, but kept as it was, under a page pushed over it.
        .opacity(computed(|_| if hidden() { 0. } else { 1. }))
        .style(style! { pointer-events: {computed(move |_| if hidden() || closing.get() { mue_macroquad::input::hit_test::PointerEvents::None } else { mue_macroquad::input::hit_test::PointerEvents::Auto })}; })
        .children((
            flexbox().style(style! { position: absolute; inset: 0px; }).background(dim.map(super::scrim)),
            transit(viewport),
            keyed(content, move |content| {
                let Some((chart, _)) = content.clone() else { return flexbox().into_node() };
                let (a, b, c, e, f) = (chart.clone(), chart.clone(), chart.clone(), chart.clone(), chart.clone());
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                    .opacity(fade)
                    .children((
                        flexbox()
                            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                            .opacity(follow.map(|(_, alpha)| alpha))
                            .transform_list(follow.map(|(y, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(y))])))
                            .children((info_block(chart.clone(), entered), play_block(chart.clone(), entered))),
                        side_panels(chart.clone(), vec![
                            (Side::Leaderboard, Box::new(move || leaderboard_panel(a))),
                            (Side::Info, Box::new(move || info_panel(b))),
                            (Side::Mods, Box::new(mods_panel)),
                            (Side::Review, Box::new({
                                let c = c.clone();
                                move || review_panel(c)
                            })),
                            (Side::Board, Box::new(move || board_panel(c))),
                            (Side::Edit, Box::new(move || edit_panel(e))),
                        ]),
                        top_bar(f, appeared),
                        // The back arrow, above everything on this screen.
                        flexbox()
                            .style(style! { position: absolute; })
                            .inset_left(Size::Px(17.))
                            .inset_top(Size::Px(22.))
                            .opacity(computed(move |_| cubic_out(progress(appeared.get() - TRANSIT * 0.4, 0.3))))
                            .on_activate(close)
                            .children(glyph(&icons().back, 45., paper(1.))),
                    ))
                    .into_node()
            }),
        ))
        .into_node()
}
