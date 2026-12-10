//! Phira's interface rebuilt with mue: the home page, the chart library, a
//! chart's song screen, chart collections, player rankings, multiplayer
//! rooms, and settings, kept close to the original at a glance (layout, proportions, colors, fonts, icons, and motion) with a few
//! additions where a component makes the screen better.
//!
//! Layout is in logical pixels, sized as Phira lays out a 1120 px wide
//! window (one of its units is 560 px there). Windows smaller than 1000 x
//! 560 logical pixels zoom the whole scene out to fit (a phone held
//! sideways shows it at about 0.7), as Phira scales with the window; pages
//! reflow for the shapes in between. Text is sized by its line, as Phira's `size` is: a
//! size of 1 is a 44.8 px line.
//!
//! Motion follows Phira's timing: pages fade and rise 0.2 units over 0.7 s
//! (eased) while the page below sinks 0.12, each block 40 ms after the
//! previous one; the page title rolls through a clipped band; tabs move a
//! white pill whose edges travel at different speeds; a chart card grows
//! into its song screen. A small clock drives these curves exactly, and
//! only ticks while one runs.
//!
//! Online charts, players, and records come from the live Phira API (see
//! [`net`]); signing in shows your own bests and charts, and opens your
//! account page. The demo only reads: plays are set with sliders and never
//! uploaded, and follows, reports, and account changes stay on this device.
//! The Local tab keeps 20 demo charts with their own covers (art made for
//! the playground, bundled with it), so the screens also work offline.
mod collection;
mod collections;
mod account;
mod data;
mod event;
mod feedback;
mod home;
mod i18n;
mod library;
mod login;
mod lab;
mod looks;
mod mail;
mod md;
mod mp;
mod net;
mod play;
mod profile;
mod ranking;
mod replay;
mod report;
mod respack;
mod settings;
mod song;
mod studio;
mod theme;
mod timeline;
mod tour;
mod uml;
mod widgets;

use super::super::themed_root;
use super::{apply_requests, pop, push, request};
use macroquad::prelude::Texture2D;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneEvent, SceneFrame, SceneRender, SceneRoot,
    font::FamilyOwned,
    input::back::use_back_handler,
    paint::{
        color::Color,
        shader::{Brush, SharedTexture},
    },
    style::{Styleable, StyleableExt, Transform, TransformOp, percent, px, values::Display},
};
use std::{cell::Cell, rc::Rc};

/// Text in the regular face whose line is `size` px tall, as Phira sizes
/// its text by the line.
pub fn label(content: impl Into<Prop<Rc<str>>>, size: f32) -> mue_macroquad::node::TextBuilder {
    // Noto Sans: ascent − descent is 1.362 em.
    text(content)
        .font_size(size / 1.362)
        .line_height(size)
        .color(text_color())
        .text_wrap(false)
}

/// The color text takes unless told otherwise: the theme's ink on the page,
/// white inside [`on_art`].
pub fn text_color() -> Prop<Brush> {
    mue_macroquad::inherit::inherited_foreground().unwrap_or_else(|| ink(1.).into())
}

/// Build `view` as content on artwork (a cover, the song screen): its text
/// is white by default, in either theme.
pub fn on_art<T: IntoNode>(view: impl FnOnce() -> T) -> Node {
    mue_macroquad::inherit::provide_foreground(paper(1.), view).into_node()
}

/// Text in Onest Bold, Phira's title face, on a line `size` px tall.
pub fn bold(content: impl Into<Prop<Rc<str>>>, size: f32) -> mue_macroquad::node::TextBuilder {
    // Onest: ascent − descent is 1.275 em.
    text(content)
        .font_family(FamilyOwned::Name("Onest".into()))
        .font_size(size / 1.275)
        .line_height(size)
        .color(text_color())
        .text_wrap(false)
}

/// Numbers (scores, counts, times) in Chakra Petch Medium, an open face in the
/// spirit of Phira's squared score digits; on a line `size` px tall with the font as large
/// as the line, as Phira draws them.
pub fn digits(content: impl Into<Prop<Rc<str>>>, size: f32) -> mue_macroquad::node::TextBuilder {
    label(content, size).font_family(FamilyOwned::Name("Chakra Petch".into())).font_size(size)
}

/// A one-line [`label`] scaled down, never up, to fit in `width` px, from
/// its left edge: a translation longer than the English (リソースパック on a
/// home tile) stays whole and inside its button.
pub fn fit(content: impl Into<Prop<Rc<str>>>, size: f32, width: f32) -> mue_macroquad::node::TextBuilder {
    let handle = NodeHandle::new();
    let scale = computed(move |_| {
        let natural = handle.get().and_then(|node| node.rect()).map_or(0., |rect| rect.get().w);
        if natural > width { width / natural } else { 1. }
    });
    label(content, size)
        .node_handle(handle)
        .style(style! { transform-origin: left center; transform: {scale.map(|k| Transform(vec![TransformOp::Scale(k, k)]))}; })
}

/// A theme token as a brush, its alpha scaled by `alpha`. Tracked inside
/// a computed value; elsewhere it is read once, and switching the theme
/// rebuilds the screens (see [`view`]). Built under [`on_art_chrome`], it is
/// the dark theme's.
fn token(key: &'static str, alpha: f32) -> Brush {
    let c = if mue_core::scope::inject::<DarkChrome>().is_some() { theme::dark(key) } else { theme::color(key).get() };
    Brush::Solid(Color { a: c.a * alpha, ..c })
}

#[derive(Clone)]
struct DarkChrome;

/// Whether what is being built is under [`on_art_chrome`] (dark in both
/// themes).
pub fn dark_chrome() -> bool {
    mue_core::scope::inject::<DarkChrome>().is_some()
}

/// [`on_art`] for a whole screen on artwork, with its own chrome (panels,
/// pills, fields, lists): the theme's tokens read while building it are the
/// dark theme's, so it looks the same in both themes. Read a token before a
/// closure that runs later, not inside it, or it is the page's.
pub fn on_art_chrome<T: IntoNode>(view: impl FnOnce() -> T) -> Node {
    let scope = OwnedScope::new_inherited();
    scope.provide(DarkChrome);
    let node = scope.run(|| on_art(view));
    node.retain_owned_scope(scope);
    node
}

/// Text and icons on the page (see [`theme`]).
pub fn ink(alpha: f32) -> Brush {
    token("ink", alpha)
}

/// What recesses into the page: pills, wells, grooves.
pub fn shade(alpha: f32) -> Brush {
    token("shade", alpha)
}

/// Dialogs, menus, and toasts above the page.
pub fn surface(alpha: f32) -> Brush {
    token("surface", alpha)
}

/// Tinted glass for the layers above the page (see [`widgets::acrylic`]).
pub fn acrylic_tint(alpha: f32) -> Brush {
    token("acrylic", alpha)
}

/// The outline of a surface.
pub fn line() -> Brush {
    token("line", 1.)
}

/// The page dimmed under a dialog, at `p` of its full strength.
pub fn scrim(p: f32) -> Brush {
    token("scrim", p)
}

/// The chosen pill and the primary button.
pub fn accent(alpha: f32) -> Brush {
    token("accent", alpha)
}

/// Text on [`accent`].
pub fn on_accent() -> Brush {
    token("on-accent", 1.)
}

/// The home page's glass tiles (white text on them in either theme).
pub fn tile() -> Brush {
    token("tile", 1.)
}

/// White on artwork, in either theme.
pub fn paper(alpha: f32) -> Brush {
    Brush::Solid(Color::new(1., 1., 1., alpha))
}

/// Black over artwork, in either theme.
pub fn dim(alpha: f32) -> Brush {
    Brush::Solid(Color::new(0., 0., 0., alpha))
}

/// Phira's dialog surface over artwork, `#2a323c`.
pub fn slate(alpha: f32) -> Brush {
    Brush::Solid(Color::new(42. / 255., 50. / 255., 60. / 255., alpha))
}

/// The gray of text on a white ("chosen") pill over artwork.
pub fn chosen_text() -> Brush {
    Brush::Solid(Color::new(0.3, 0.3, 0.3, 1.))
}

/// Phira's icons and rank badges, decoded once.
pub struct Icons {
    pub back: SharedTexture,
    pub play: SharedTexture,
    pub user: SharedTexture,
    pub search: SharedTexture,
    pub close: SharedTexture,
    pub order: SharedTexture,
    pub star: SharedTexture,
    pub info: SharedTexture,
    pub r#mod: SharedTexture,
    pub leaderboard: SharedTexture,
    pub language: SharedTexture,
    pub icon: SharedTexture,
    pub warn: SharedTexture,
    pub retry: SharedTexture,
    pub proceed: SharedTexture,
    /// F, C, B, A, S, V, FC, φ.
    pub ranks: [SharedTexture; 8],
    /// Each of the song screen's mods (see `song::mod_name`); the Instant
    /// Deaths have none.
    pub mods: [Option<SharedTexture>; 9],
}

/// An icon texture. Icons are drawn far below their size (a 256-pixel
/// rank badge at 40), which aliases without mipmaps: square power-of-two
/// icons get a mipmap chain and trilinear filtering.
fn texture(bytes: &[u8]) -> SharedTexture {
    let texture = Texture2D::from_file_with_format(bytes, None);
    let (w, h) = (texture.width() as u32, texture.height() as u32);
    if w.is_power_of_two() && h.is_power_of_two() {
        let id = texture.raw_miniquad_id();
        let gl = unsafe { macroquad::window::get_internal_gl() };
        gl.quad_context.texture_generate_mipmaps(id);
        gl.quad_context.texture_set_min_filter(
            id,
            macroquad::miniquad::FilterMode::Linear,
            macroquad::miniquad::MipmapFilterMode::Linear,
        );
    }
    texture.into()
}

macro_rules! asset {
    ($name:literal) => {
        texture(include_bytes!(concat!("../../../assets/phira/", $name)))
    };
}

mue::core::local! {
    static ICONS: Rc<Icons> = Rc::new(Icons {
        back: asset!("back.png"),
        play: asset!("resume.png"),
        user: asset!("user.png"),
        search: asset!("search.png"),
        close: asset!("close.png"),
        order: asset!("order.png"),
        star: asset!("star.png"),
        info: asset!("info.png"),
        r#mod: asset!("mod.png"),
        leaderboard: asset!("leaderboard.png"),
        language: asset!("language.png"),
        icon: asset!("icon.png"),
        warn: asset!("warn.png"),
        retry: asset!("retry.png"),
        proceed: asset!("proceed.png"),
        ranks: [
            asset!("rank/F.png"),
            asset!("rank/C.png"),
            asset!("rank/B.png"),
            asset!("rank/A.png"),
            asset!("rank/S.png"),
            asset!("rank/V.png"),
            asset!("rank/FC.png"),
            asset!("rank/phi.png"),
        ],
        mods: [
            Some(asset!("mod/autoplay.png")),
            Some(asset!("mod/flip_x.png")),
            Some(asset!("mod/fade_in.png")),
            Some(asset!("mod/fade_out.png")),
            None,
            None,
            Some(asset!("mod/nightcore.png")),
            Some(asset!("mod/rainbow.png")),
            Some(asset!("mod/no-shader.png")),
        ],
    });
}

pub fn icons() -> Rc<Icons> {
    ICONS.with(Rc::clone)
}

/// An icon square of `side` px, tinted `tint`.
pub fn glyph(texture: &SharedTexture, side: f32, tint: impl Into<Prop<Brush>>) -> Node {
    image(texture.clone())
        .object_fill()
        .style(style! { flex-shrink: 0; })
        .width(side)
        .height(side)
        .color(tint)
        .into_node()
}

mue::core::local! {
    /// Seconds since the scene opened, written only while an animation runs.
    static CLOCK: Signal<f32> = Scope::null().run(|| signal(0.));
    static NOW: Cell<f32> = const { Cell::new(0.) };
    static BUSY_UNTIL: Cell<f32> = const { Cell::new(0.) };
}

/// The current time, untracked.
pub fn now() -> f32 {
    NOW.get()
}

/// Keep the clock ticking for `seconds` from now.
pub fn animate_for(seconds: f32) {
    let until = now() + seconds;
    if until > BUSY_UNTIL.get() {
        BUSY_UNTIL.set(until);
    }
}

fn tick(time: f32) {
    NOW.set(time);
    // One extra frame past the end lands every curve exactly on 1.
    if time <= BUSY_UNTIL.get() + 0.05 {
        CLOCK.with(|clock| clock.set(time));
    }
}

/// Progress 0..1 of a run that started at `start` and lasts `duration`
/// seconds. Tracks the clock only while running.
pub fn progress(start: f32, duration: f32) -> f32 {
    if duration <= 0. || now() - start >= duration + 0.05 {
        return 1.;
    }
    let t = CLOCK.with(|clock| clock.get());
    ((t - start) / duration).clamp(0., 1.)
}

/// How fast the scene's spring settles: over a run of `duration` seconds
/// its angular frequency is `SPRING_RATE / duration`.
const SPRING_RATE: f32 = 6.;
/// With `SPRING_RATE`, fits the spring to Phira's cubic ease out (within
/// 1.5 %): a run starts at `SPRING_RATE - SPRING_LAUNCH` times its distance
/// per run, close to the cubic's 3.
const SPRING_LAUNCH: f32 = 3.5;

/// The scene's one easing curve, 0 to 1 over a run: a critically damped
/// spring launched toward its target, scaled to land exactly on 1.
pub fn ease(x: f32) -> f32 {
    spring(x, SPRING_LAUNCH)
}

/// The scene's spring started from rest, 0 to 1 over a run: it eases in
/// as well as out, for a card shrinking back into its place, which a fast
/// start would make look like a jump.
pub fn glide(x: f32) -> f32 {
    spring(x, SPRING_RATE)
}

/// A critically damped run from 0 to 1, launched at `SPRING_RATE - launch`.
fn spring(x: f32, launch: f32) -> f32 {
    if x >= 1. {
        return 1.;
    }
    let end = 1. - (-SPRING_RATE).exp() * (1. + launch);
    (1. - (-SPRING_RATE * x).exp() * (1. + launch * x)) / end
}

/// A run of the scene's spring from `from` to `to`, started at `start` with
/// velocity `speed` (units per second). Retargeted mid-run it keeps its
/// velocity, so an interrupted motion turns smoothly instead of restarting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    from: f32,
    to: f32,
    speed: f32,
    start: f32,
    duration: f32,
}

impl Motion {
    /// At rest at `value`.
    pub fn rest(value: f32) -> Self {
        Self { from: value, to: value, speed: 0., start: -10., duration: 0. }
    }

    /// Where the run is `t` seconds in, and how fast it moves there. The
    /// spring's own remainder at the end is taken out evenly over the run,
    /// so the run lands on `to` exactly when it ends.
    fn sample(self, t: f32) -> (f32, f32) {
        if self.duration <= 0. || t >= self.duration {
            return (self.to, 0.);
        }
        let w = SPRING_RATE / self.duration;
        let spring = |t: f32| {
            let c1 = self.from - self.to;
            let c2 = self.speed + w * c1;
            let decay = (-w * t).exp();
            (self.to + (c1 + c2 * t) * decay, (c2 - w * (c1 + c2 * t)) * decay)
        };
        let (rest, _) = spring(self.duration);
        let (x, v) = spring(t);
        let drift = (rest - self.to) / self.duration;
        (x - drift * t, v - drift)
    }

    /// The value now. Tracks the clock while running.
    pub fn value(self) -> f32 {
        if now() - self.start >= self.duration + 0.05 {
            return self.to;
        }
        let t = CLOCK.with(|clock| clock.get());
        self.sample(t - self.start).0
    }

    /// The value now, untracked.
    pub fn value_untracked(self) -> f32 {
        self.sample(now() - self.start).0
    }

    /// The target.
    pub fn target(self) -> f32 {
        self.to
    }

    /// Whether the run has ended. Untracked.
    pub fn settled(self) -> bool {
        now() - self.start >= self.duration
    }

    /// A run from where this one is now to `to` over `duration` seconds. It
    /// keeps the current velocity and adds the spring's launch toward `to`,
    /// at most as much as would carry it past `to`.
    pub fn toward(self, to: f32, duration: f32) -> Self {
        let (from, speed) = self.sample(now() - self.start);
        Self::launch(from, speed, to, duration)
    }

    /// A run from `from`, moving at `speed`, to `to` over `duration`
    /// seconds, launched as [`Motion::toward`] launches.
    pub fn launch(from: f32, speed: f32, to: f32, duration: f32) -> Self {
        let distance = to - from;
        let mut speed = speed;
        if duration > 0. {
            let launch = (SPRING_RATE - SPRING_LAUNCH) / duration * distance;
            let limit = SPRING_RATE / duration * distance;
            speed += launch;
            if distance != 0. && speed / distance > SPRING_RATE / duration {
                speed = limit;
            }
        }
        Self { from, to, speed, start: now(), duration }
    }

    /// The same target, reached over `duration` seconds, with `speed` added
    /// to the current velocity: a nudge that springs back.
    pub fn kicked(self, speed: f32, duration: f32) -> Self {
        let (from, v) = self.sample(now() - self.start);
        Self { from, to: self.to, speed: v + speed, start: now(), duration }
    }

    /// The same run with its value shifted by `by` (when what it measures
    /// changes its origin).
    pub fn shifted(self, by: f32) -> Self {
        Self { from: self.from + by, to: self.to + by, ..self }
    }
}

/// A value that eases to its target on the scene's spring.
#[derive(Clone, Copy)]
pub struct Anim {
    motion: Signal<Motion>,
}

impl Anim {
    pub fn new(value: f32) -> Self {
        Self { motion: signal(Motion::rest(value)) }
    }

    /// The current value. Tracked.
    pub fn get(self) -> f32 {
        self.motion.get().value()
    }

    /// Ease from the current value to `to` over `duration` seconds, keeping
    /// the speed it has now.
    pub fn go(self, to: f32, duration: f32) {
        let motion = self.motion.get_untracked().toward(to, duration);
        self.motion.set(motion);
        animate_for(duration);
    }

    /// Stand at `value` at once.
    pub fn snap(self, value: f32) {
        self.motion.set(Motion::rest(value));
    }

    /// The value it eases to. Untracked.
    pub fn target(self) -> f32 {
        self.motion.get_untracked().target()
    }

    /// Whether it has reached its target. Untracked.
    pub fn settled(self) -> bool {
        self.motion.get_untracked().settled()
    }
}

/// The pages of the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Library,
    Settings,
    Profile,
    Studio,
    Event,
    Respack,
    Mail,
    Collections,
    Collection,
    Ranking,
    Account,
    Feedback,
    Multiplayer,
    /// One of your charts, opened from Studio.
    ChartEdit,
    /// One of your collections, opened from its page.
    CollectionEdit,
}

impl Page {
    /// About how wide the page's tools at the top right are on a narrow
    /// window, with their margin: the title keeps clear of them.
    fn tools_width(self) -> f32 {
        match self {
            Page::Home => 235.,
            Page::Studio => 250.,
            Page::Library => 206.,
            Page::Collection => 145.,
            Page::Mail => 135.,
            Page::Collections => 85.,
            _ => 20.,
        }
    }

    fn title(self) -> Prop<Rc<str>> {
        match self {
            Self::Home => Prop::Static("PHIRA".into()),
            Self::Library => i18n::t("library", "label"),
            Self::Settings => i18n::t("settings", "label"),
            Self::Profile => i18n::d("profile-label"),
            Self::Studio => i18n::d("studio-label"),
            Self::Event => i18n::t("event", "label"),
            Self::Respack => i18n::t("respack", "label"),
            Self::Mail => i18n::t("message", "label"),
            Self::Collections => i18n::d("collections-label"),
            Self::Collection => i18n::d("collection-label"),
            Self::Ranking => i18n::d("ranking-label"),
            Self::Account => i18n::d("account-label"),
            Self::Feedback => i18n::d("feedback-label"),
            Self::Multiplayer => i18n::t("multiplayer", "multiplayer"),
            Self::ChartEdit => i18n::d("chart-edit-label"),
            Self::CollectionEdit => i18n::d("coll-edit-label"),
        }
    }
}

/// The page stack and its transition.
#[derive(Clone, Copy)]
pub struct Shell {
    pub stack: Signal<Vec<Page>>,
    /// The page that is leaving during a pop, drawn until the pop ends.
    leaving: Signal<Option<Page>>,
    /// When the last push or pop started, and whether it was a pop.
    transition: Signal<(f32, bool)>,
    /// The chart whose song screen is open, if any.
    pub song: Signal<Option<i32>>,
    /// Whether a field covers the page title (a narrow window's search),
    /// which fades out under it.
    pub title_covered: Signal<bool>,
}

const PAGE_TIME: f32 = 0.7;
const STAGGER: f32 = 0.04;
/// How far an entering page rises and the page below it sinks, in px.
const RISE: f32 = 112.;
const SINK: f32 = 67.;

impl Shell {
    pub fn push(self, page: Page) {
        if self.busy() {
            return;
        }
        self.stack.update(|stack| stack.push(page));
        // A page popped earlier is gone: it must not leave a second time.
        self.leaving.set(None);
        self.transition.set((now(), false));
        animate_for(PAGE_TIME + 0.4);
    }

    /// Pop the top page; false on the home page.
    pub fn pop(self) -> bool {
        if self.busy() {
            return true;
        }
        let mut top = None;
        if self.stack.get_clone_untracked().len() > 1 {
            self.stack.update(|stack| top = stack.pop());
        }
        let Some(top) = top else { return false };
        if top == Page::Profile {
            profile::popped();
        }
        self.leaving.set(Some(top));
        self.transition.set((now(), true));
        animate_for(PAGE_TIME + 0.4);
        true
    }

    /// Whether a push or pop is still running (another waits for it).
    pub fn busy(self) -> bool {
        now() - self.transition.get_untracked().0 < PAGE_TIME
    }
}

mue::core::local! {
    static SHELL: Shell = Scope::null().run(|| Shell {
        stack: signal(vec![Page::Home]),
        leaving: signal(None),
        transition: signal((-10., false)),
        song: signal(None),
        title_covered: signal(false),
    });
}

pub fn shell() -> Shell {
    SHELL.with(|shell| *shell)
}

/// Where a page stands in the current push or pop. Each profile on the
/// stack has its own (one page shows them all).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Top,
    /// Under the page being pushed: it sinks away.
    Below,
    /// Popped: it rises away.
    Leaving,
    Hidden,
}

impl Role {
    /// The role of what sits at `position` on a stack `len` long, or is
    /// the page popped last (`leaving`). Tracked.
    pub fn at(position: Option<usize>, len: usize, leaving: bool) -> Role {
        let (_, back) = shell().transition.get();
        if back && leaving {
            Role::Leaving
        } else if position == Some(len - 1) {
            Role::Top
        } else if !back && position.is_some() && position == len.checked_sub(2) {
            Role::Below
        } else {
            Role::Hidden
        }
    }
}

/// How a page in `role` is placed during the current transition: its
/// vertical offset in px and its opacity, for the block at `index`.
pub fn role_motion(role: Role, index: usize) -> (f32, f32) {
    let (start, back) = shell().transition.get();
    let p = progress(start + index as f32 * STAGGER, PAGE_TIME);
    let e = ease(p);
    let q = 1. - ease(p);
    match (back, role) {
        (false, Role::Top) => (RISE * q, e),
        (false, Role::Below) => (SINK * e, 1. - e),
        (true, Role::Leaving) => (RISE * e, 1. - e),
        (true, Role::Top) => (SINK * q, 1. - q),
        _ => (0., 0.),
    }
}

/// [`Role`] of `page`, by its last place on the stack. Tracked.
fn page_role(page: Page) -> Role {
    let s = shell();
    let stack = s.stack.get_clone();
    let position = stack.iter().rposition(|&p| p == page);
    let leaving = s.leaving.get() == Some(page) && stack.last() != Some(&page);
    Role::at(position, stack.len(), leaving)
}

fn page_motion(page: Page, index: usize) -> (f32, f32) {
    role_motion(page_role(page), index)
}

/// One block of a page that enters and leaves with the page, `index`
/// blocks (40 ms each) after its first.
pub fn block(page: Page, index: usize, child: impl IntoNode + 'static) -> Node {
    let motion = block_motion(page, index);
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            pointer-events: box-none;
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| block_shift(dy))};
        })
        .children(child.into_node())
        .into_node()
}

/// [`page_motion`] as a block shows it: in low quality it only fades.
fn block_motion(page: Page, index: usize) -> ReadSignal<(f32, f32)> {
    let still = theme::low_quality();
    computed(move |_| {
        let (dy, alpha) = page_motion(page, index);
        (if still { 0. } else { dy }, alpha)
    })
}

/// A block in its parent's flow, entering and leaving as a page in `role`
/// does, `index` blocks after its first. Each profile on the stack has its
/// own role; style it as a flex item of its parent.
pub fn flow_as(role: ReadSignal<Role>, index: usize, child: impl IntoNode + 'static) -> FlexboxBuilder {
    let still = theme::low_quality();
    let motion = computed(move |_| {
        let (dy, alpha) = role_motion(role.get(), index);
        (if still { 0. } else { dy }, alpha)
    });
    flexbox()
        .style(style! {
            flex-direction: column; flex-shrink: 0;
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| block_shift(dy))};
        })
        .children(child.into_node())
}

/// A block's offset; none at rest.
fn block_shift(dy: f32) -> Transform {
    if dy == 0. { Transform(vec![]) } else { Transform(vec![TransformOp::Translate(px(0.), px(dy))]) }
}

/// Whether `page` takes part in the frame: on the stack top, or in a
/// transition.
fn page_shown(page: Page) -> ReadSignal<bool> {
    let s = shell();
    computed(move |_| {
        let stack = s.stack.get_clone();
        let (start, _) = s.transition.get();
        let running = progress(start, PAGE_TIME + 6. * STAGGER) < 1.;
        stack.last() == Some(&page)
            || (running && (stack.iter().rev().nth(1) == Some(&page) || s.leaving.get() == Some(page)))
    })
}

/// A color from hue (degrees), saturation, and lightness.
pub fn hsl(hue: f32, saturation: f32, lightness: f32, alpha: f32) -> Color {
    let h = hue.rem_euclid(360.) / 60.;
    let c = (1. - (2. * lightness - 1.).abs()) * saturation;
    let x = c * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = lightness - c / 2.;
    Color::new(r + m, g + m, b + m, alpha)
}

/// What a toast says about what happened: its icon and color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Done,
    Error,
}

impl Tone {
    fn look(self) -> (&'static str, Color) {
        match self {
            Self::Info => ("info", Color::new(0.16, 0.71, 0.96, 1.)),
            Self::Done => ("check-circle", Color::new(0.4, 0.8, 0.45, 1.)),
            Self::Error => ("x-circle", Color::new(0.96, 0.33, 0.3, 1.)),
        }
    }
}

/// A short message in Phira's toast.
pub fn note(message: impl Into<Rc<str>>) {
    toast_with(Tone::Info, message);
}

/// A toast for something done (saved, added, signed in).
pub fn note_done(message: impl Into<Rc<str>>) {
    toast_with(Tone::Done, message);
}

/// A toast for something that failed.
pub fn note_error(message: impl Into<Rc<str>>) {
    toast_with(Tone::Error, message);
}

/// A dark acrylic pill (in either theme) at the bottom center with the
/// tone's icon and Phira's countdown along its bottom edge. Tap it, or flick it down or sideways,
/// to dismiss it early; let go short of that and it springs back.
fn toast_with(tone: Tone, message: impl Into<Rc<str>>) {
    let (icon_name, color) = tone.look();
    toast(message)
        .position(ToastPosition::Bottom)
        .duration(Some(if tone == Tone::Error { 3.6 } else { 2.4 }))
        .render(move |view| {
            let (title, remaining) = (view.title.clone(), view.remaining);
            let close = view.clone();
            // The drag offset in pixels; let go past the point of
            // dismissing, the toast keeps flying that way while it fades.
            let offset = signal((0_f32, 0_f32));
            let flung = signal(None::<(f32, f32)>);
            let start = Rc::new(Cell::new(None::<(f32, f32)>));
            let moved = Rc::new(Cell::new(false));
            let back = Anim::new(1.);
            let dragged = computed(move |_| {
                let (x, y) = offset.get();
                let k = back.get();
                (x * k, y * k)
            });
            let fade = dragged.map(|(x, y)| (1. - (x.abs() / 160.).max(y / 90.)).clamp(0., 1.));
            widgets::dark_acrylic()
                .style(style! { flex-direction: row; align-items: center; overflow: hidden; border-radius: 999px; })
                .style(style! { gap: 7px; padding-left: 9px; padding-right: 17px; max-width: 672px; height: 42px; })
                .opacity(fade)
                .transform(dragged.map(|(x, y)| Transform(vec![TransformOp::Translate(px(x), px(y))])))
                .on_update(move |dt: &f32| {
                    if let Some((vx, vy)) = flung.get_untracked() {
                        offset.update(|(x, y)| {
                            *x += vx * dt;
                            *y += vy * dt;
                        });
                    }
                })
                .on_pointer_event(move |event| {
                    use mue_macroquad::input::pointer::PointerAction;
                    let at = event.position();
                    match event.action() {
                        PointerAction::Down => {
                            start.set(Some((at.x, at.y)));
                            moved.set(false);
                            back.go(1., 0.);
                        }
                        PointerAction::Move => {
                            if let Some((sx, sy)) = start.get() {
                                let (dx, dy) = (at.x - sx, (at.y - sy).max(0.));
                                if dx.abs() > 4. || dy > 4. {
                                    moved.set(true);
                                }
                                // Sideways or down, whichever leads.
                                offset.set(if dx.abs() > dy { (dx, 0.) } else { (0., dy) });
                            }
                        }
                        PointerAction::Up | PointerAction::Cancel => {
                            if start.take().is_none() {
                                return;
                            }
                            let (x, y) = offset.get_untracked();
                            if !moved.get() {
                                close.close();
                            } else if x.abs() > 70. {
                                flung.set(Some((x.signum() * 900., 0.)));
                                close.close();
                            } else if y > 32. {
                                flung.set(Some((0., 500.)));
                                close.close();
                            } else {
                                back.go(0., 0.25);
                            }
                        }
                    }
                })
                .children((
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; width: 26px; height: 26px; })
                        .background(Brush::Solid(Color { a: 0.2, ..color }))
                        .children(widgets::icon(icon_name, 16., Brush::Solid(color))),
                    label(title, 22.).color(paper(0.95)).style(style! { text-overflow: ellipsis; min-width: 0px; }),
                    // Phira's countdown: what is left of the time, along the
                    // bottom edge, clipped by the rounded ends.
                    flexbox()
                        .style(style! { position: absolute; left: 0px; right: 0px; bottom: 0px; height: 2px; })
                        .background(Brush::Solid(Color { a: 0.7, ..color }))
                        .transform_origin(mue_macroquad::style::TransformOrigin(percent(0.), percent(50.)))
                        .transform(remaining.map(|left| Transform(vec![TransformOp::Scale(left, 1.)]))),
                ))
        })
        .show();
}

/// Phira's pressable surface: shrinks to 96 % over 0.2 s while pressed.
pub fn pressable() -> FlexboxBuilder {
    flexbox().style(style! {
        transition: 200ms linear;
        pressed { transform: scale(0.96); }
    })
}

/// Phira's "text button": white with gray text when `chosen`, otherwise 40 %
/// black with white text.
pub fn text_button(content: impl Into<Prop<Rc<str>>>, size: f32, chosen: impl Into<Prop<bool>>) -> FlexboxBuilder {
    let chosen: Prop<bool> = chosen.into();
    pressable()
        .style(style! {
            align-items: center;
            justify-content: center;
            border-radius: 4px;
            background: {chosen.map(|on| if on { ink(1.) } else { shade(0.4) })};
        })
        .children(label(content, size).color(chosen.map(|on| if on { on_accent() } else { ink(1.) })))
}

/// Phira's tab column and content panel (Settings, Account): dark cells,
/// a white pill whose leading edge moves in 0.24 s and trailing edge in
/// 0.35 s, and content that slides 34 px while it cross-fades. A tab is
/// built each time it is shown, so what was typed into a form (a password)
/// is gone once you look elsewhere.
pub fn tabs_view(selected: Signal<usize>, labels: Vec<Prop<Rc<str>>>, content: impl Fn(usize) -> Node + 'static) -> Node {
    tabs_view_with_header(selected, labels, None, Tabs::Fresh, content)
}

/// Whether a tab's content outlives being hidden.
#[derive(Clone, Copy, PartialEq)]
pub enum Tabs {
    /// Built again each time it is shown.
    Fresh,
    /// Built the first time it is shown and kept, scroll position and all
    /// (a browser's lists).
    Kept,
}

/// [`tabs_view`] with `header` fixed at the top of the content panel: it
/// stays in place while the tabs' contents slide past under it.
pub fn tabs_view_with_header(
    selected: Signal<usize>,
    labels: Vec<Prop<Rc<str>>>,
    header: Option<Node>,
    tabs: Tabs,
    content: impl Fn(usize) -> Node + 'static,
) -> Node {
    let content = Rc::new(content);
    let count = labels.len();
    // The cells are this tall; the pill's edges are tracked in px.
    const CELL: f32 = 70.;
    let upper = Anim::new(selected.get_untracked() as f32 * CELL);
    let lower = Anim::new(selected.get_untracked() as f32 * CELL + CELL);
    let previous = Rc::new(Cell::new(selected.get_untracked()));
    let initial = selected.get_untracked();
    let switched = signal((-10_f32, initial, initial));
    {
        let previous = previous.clone();
        watch(*selected, move |selected| {
            let to = selected.get();
            let from = previous.replace(to);
            if from == to {
                return;
            }
            let (top, bottom) = (to as f32 * CELL, to as f32 * CELL + CELL);
            // The edge in the direction of travel leads.
            let (fast, slow) = (0.24, 0.35);
            if to > from {
                lower.go(bottom, fast);
                upper.go(top, slow);
            } else {
                upper.go(top, fast);
                lower.go(bottom, slow);
            }
            switched.set((now(), from, to));
            animate_for(0.45);
        });
    }
    let cells = labels
        .iter()
        .enumerate()
        .map(|(index, name)| {
            flexbox()
                .style(style! { align-items: center; justify-content: center; background: {shade(0.4)}; width: 112px; })
                .height(CELL)
                .on_activate(move || selected.set(index))
                .children(label(name.clone(), 22.))
                .into_node()
        })
        .collect::<Vec<_>>();
    // The pill clips a black copy of the labels, so the selected label is
    // black on white.
    let pill_labels = labels
        .iter()
        .map(|name| {
            flexbox()
                .style(style! { align-items: center; justify-content: center; flex-shrink: 0; width: 112px; })
                .height(CELL)
                .children(label(name.clone(), 22.).color(on_accent()))
                .into_node()
        })
        .collect::<Vec<_>>();
    let pill_top = computed(move |_| upper.get() + 7.);
    let pill_height = computed(move |_| lower.get() - upper.get() - 13.);
    let pill = flexbox()
        .style(style! {
            position: absolute;
            overflow: hidden;
            border-radius: 4px;
            background: {accent(1.)};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.5);
            left: -4px; width: 120px;
        })
        .inset_top(pill_top)
        .height(pill_height.map(|h| px(h.max(0.))))
        .children(
            flexbox()
                .style(style! { position: absolute; flex-direction: column; left: 4px; })
                .inset_top(pill_top.map(|y| px(-y)))
                .children(pill_labels),
        );
    let column = flexbox()
        .style(style! { position: absolute; flex-direction: column; left: 34px; top: 90px; })
        .children((flexbox().style(style! { flex-direction: column; }).children(cells), pill));
    // Content panels: the old one slides out and fades while the new one
    // comes in from the other side.
    let panels = (0..count)
        .map(|index| {
            let motion = computed(move |_| {
                let (start, from, to) = switched.get();
                let p = ease(progress(start, 0.4));
                let sign = if to > from { 1. } else { -1. };
                if index == to {
                    (34. * (1. - p) * sign, p)
                } else if index == from && p < 1. {
                    (-34. * p * sign, 1. - p)
                } else if index == selected.get() {
                    (0., 1.)
                } else {
                    (0., 0.)
                }
            });
            let shown = motion.map(|(_, alpha)| alpha > 0.);
            let content = content.clone();
            let layer = flexbox().style(style! {
                position: absolute; inset: 0px;
                opacity: {motion.map(|(_, alpha)| alpha)};
                transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(px(0.), px(dy))]))};
                display: {shown.map(|on| if on { Display::Flex } else { Display::None })};
            });
            match tabs {
                Tabs::Kept => {
                    // Built the first time it shows, not with the page.
                    let seen = computed(move |before: Option<&bool>| before.copied().unwrap_or(false) || shown.get());
                    layer.children(keyed(seen, move |&on| if on { content(index) } else { flexbox().into_node() }))
                }
                Tabs::Fresh => layer.children(keyed(shown, move |&on| if on { content(index) } else { flexbox().into_node() })),
            }
            .into_node()
        })
        .collect::<Vec<_>>();
    let panel = flexbox()
        .style(style! {
            position: absolute;
            overflow: hidden;
            border-radius: 4px;
            background: {shade(0.4)};
        })
        .style(style! { left: 168px; top: 84px; right: 17px; bottom: 17px; flex-direction: column; })
        .children((
            header.unwrap_or_else(|| flexbox().into_node()),
            flexbox().style(style! { flex: 1; min-height: 0px; width: 100%; position: relative; }).children(panels),
        ));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((column, panel))
        .into_node()
}

pub struct PhiraScene {
    root: Node,
    time: f32,
    /// Whether this is the component lab, which takes the keyboard.
    lab: bool,
}

impl PhiraScene {
    pub fn new() -> Self {
        let s = shell();
        net::reset();
        data::reset();
        // What the last visit left open.
        s.stack.set(vec![Page::Home]);
        s.leaving.set(None);
        s.transition.set((-10., false));
        s.song.set(None);
        song::reset();
        play::reset();
        mp::reset();
        event::close();
        login::close();
        report::close();
        profile::reset();
        looks::reset();
        collection::reset();
        ranking::reset();
        account::reset();
        feedback::reset();
        // The clock runs on from the last visit rather than restarting at 0,
        // so every stored start time (a page's transition, a panel's slide) stays past.
        turn_landscape();
        Self {
            root: themed_root(view),
            time: now(),
            lab: false,
        }
    }

    /// The component lab ([`lab`]) in place of Phira's pages.
    pub fn lab() -> Self {
        turn_landscape();
        Self {
            root: themed_root(lab::view),
            time: now(),
            lab: true,
        }
    }
}

/// Phira is laid out for a wide screen: phones stay sideways. Ask as soon
/// as the scene is chosen, so the phone turns while the scene is built
/// rather than after.
pub fn turn_landscape() {
    macroquad::miniquad::window::set_orientation(macroquad::miniquad::ScreenOrientation::Landscape);
}

/// The window Phira's layout is drawn for, in logical pixels: smaller
/// windows (a phone held sideways is about 830 x 390) zoom the whole scene
/// out until it fits, as Phira scales its interface to the window.
const DESIGN: (f32, f32) = (1000., 560.);

/// Zoom the interface out on windows smaller than [`DESIGN`], never in. Only
/// from `update`: the Scene is built during the update of the Scene below,
/// which is pictured for the transition after that, and must keep its zoom.
fn fit_zoom() {
    use macroquad::miniquad::window;
    let (width, height) = window::screen_size();
    let zoom = window::content_scale();
    let display = window::dpi_scale() / zoom;
    let fit = (width / display / DESIGN.0).min(height / display / DESIGN.1).clamp(0.5, 1.);
    if (fit - zoom).abs() > 0.005 {
        window::set_content_scale(fit);
    }
}

impl Drop for PhiraScene {
    fn drop(&mut self) {
        macroquad::miniquad::window::set_content_scale(1.);
        macroquad::miniquad::window::set_orientation(macroquad::miniquad::ScreenOrientation::Any);
    }
}

impl Scene for PhiraScene {
    fn event(&mut self, event: SceneEvent<'_>, _ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        // The offset from calibration.
        if let SceneEvent::Returned(result) = event {
            super::receive(result);
        }
        Ok(())
    }

    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        self.time += ctx.frame.dt;
        fit_zoom();
        tick(self.time);
        net::pump();
        widgets::pump_covers();
        mp::pump();
        tour::pump();
        // The arrow keys page through the song screen's playlist, as a
        // swipe does, unless a sheet over it takes the keys.
        if !report::is_open() && !login::is_open() && untracked(song::showing) {
            use macroquad::input::{KeyCode, is_key_pressed};
            if is_key_pressed(KeyCode::Down) {
                song::step(1);
            } else if is_key_pressed(KeyCode::Up) {
                song::step(-1);
            }
        }
        if self.lab {
            lab::keys();
        }
        apply_requests(ctx);
        Ok(())
    }

    fn layout(&mut self, frame: &SceneFrame, roots: &mut Vec<SceneRoot>) -> CallbackResult<()> {
        roots.push(SceneRoot::new(*self.root, frame.viewport));
        Ok(())
    }

    fn render(&mut self, render: &mut SceneRender<'_>) -> CallbackResult<()> {
        // The background is opaque and covers the window: no clear.
        render.draw(*self.root)?;
        Ok(())
    }
}

/// The shell's background: Phira ships a photo here; the demo paints a deep
/// gradient with soft light, under Phira's drifting diagonal sheen.
/// Phira's backdrop in one opaque pass: the slate gradient, the soft glow
/// at the top right, and the drifting blinds. Three stacked full-window
/// layers cost three times the fill.
const BACKGROUND: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 v_pos;
uniform vec4 u_rect;
uniform float u_dpi;
uniform float u_period;
uniform float u_offset;
uniform vec3 u_a;
uniform vec3 u_b;
uniform vec3 u_c;
uniform vec3 u_glow;
uniform vec3 u_glow_at;
uniform vec4 u_stripe;
void main() {
    vec2 uv = (v_pos - u_rect.xy) / max(u_rect.zw, vec2(1.0));
    // Gradient from the top left to the bottom right.
    float t = clamp((uv.x + uv.y) * 0.5, 0.0, 1.0);
    vec3 a = u_a;
    vec3 b = u_b;
    vec3 c = u_c;
    vec3 color = t < 0.55 ? mix(a, b, t / 0.55) : mix(b, c, (t - 0.55) / 0.45);
    // The glow: a circle (center and radius in u_glow_at), kept round and
    // in proportion to the layout whatever the window's shape.
    float edge = (u_glow_at.z - length(v_pos - (u_rect.xy + u_glow_at.xy))) * u_dpi;
    color = mix(color, u_glow, clamp(edge + 0.5, 0.0, 1.0) * 40.0 / 255.0);
    // The blinds at 0.66 rad, 60 % filled, white at 7 %.
    vec2 dir = vec2(cos(0.66), sin(0.66));
    float d = dot(v_pos - (u_rect.xy + u_rect.zw * 0.5), dir) - u_offset;
    float half_width = u_period * 0.3;
    float s = abs(mod(d - half_width + u_period * 0.5, u_period) - u_period * 0.5);
    float band = clamp((half_width - s) * u_dpi + 0.5, 0.0, 1.0);
    color = mix(color, u_stripe.rgb, u_stripe.a * band);
    gl_FragColor = vec4(color, 1.0);
}
"#;

fn background() -> Node {
    use mue_macroquad::paint::material::UiMaterial;
    use macroquad::prelude::{UniformDesc, UniformType};
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let material = Rc::new(
        UiMaterial::new(
            BACKGROUND,
            vec![
                UniformDesc::new("u_period", UniformType::Float1),
                UniformDesc::new("u_offset", UniformType::Float1),
                UniformDesc::new("u_a", UniformType::Float3),
                UniformDesc::new("u_b", UniformType::Float3),
                UniformDesc::new("u_c", UniformType::Float3),
                UniformDesc::new("u_glow", UniformType::Float3),
                UniformDesc::new("u_glow_at", UniformType::Float3),
                UniformDesc::new("u_stripe", UniformType::Float4),
            ],
            Vec::new(),
        )
        .expect("the background shader compiles"),
    );
    // How far the blinds have moved, within one period; kept on the CPU so
    // the shader's numbers stay small however long the app runs.
    let mut offset = 0_f32;
    let shader = material.clone();
    let drift = if theme::low_quality() { 0. } else { 0.0125 };
    let mut upload = move |dt: f32| {
        let v = viewport.get_untracked();
        let width = v.width;
        let period = (width * 0.01).max(1.);
        offset = (offset + dt * width * drift).rem_euclid(period);
        shader.set_uniform("u_period", period);
        shader.set_uniform("u_offset", offset);
        // The same circle behind the home cards on any window.
        let (x, y, radius) = home::glow(v.width, v.height);
        shader.set_uniform("u_glow_at", macroquad::math::vec3(x, y, radius));
    };
    upload(0.);
    // The colors from the theme's tokens.
    let rgb = |key: &str| {
        let c = theme::color(key).get_untracked();
        macroquad::math::vec3(c.r, c.g, c.b)
    };
    for key in ["a", "b", "c"] {
        material.set_uniform(&format!("u_{key}"), rgb(&format!("bg-{key}")));
    }
    material.set_uniform("u_glow", rgb("glow"));
    let stripe = theme::color("stripe").get_untracked();
    material.set_uniform("u_stripe", macroquad::math::vec4(stripe.r, stripe.g, stripe.b, stripe.a));
    let mut node = mue_macroquad::node::shader_box(material)
        .style(style! { position: absolute; inset: 0px; pointer-events: none; });
    node.style_mut().on_update.append(move |dt| upload(*dt));
    node.into_node()
}

/// The page title in its clipped band: the new title rolls up into place
/// while the old one rolls out (0.44 s, eased).
fn title_band() -> Node {
    let s = shell();
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let titles = [
        Page::Home,
        Page::Library,
        Page::Settings,
        Page::Profile,
        Page::Studio,
        Page::Event,
        Page::Respack,
        Page::Mail,
        Page::Collections,
        Page::Collection,
        Page::Ranking,
        Page::Account,
        Page::Feedback,
        Page::Multiplayer,
        Page::ChartEdit,
        Page::CollectionEdit,
    ]
    .map(|page| {
        let offset = computed(move |_| {
            let (start, back) = s.transition.get();
            let stack = s.stack.get_clone();
            let top = *stack.last().unwrap();
            let p = progress(start, PAGE_TIME / 1.6);
            let e = ease(p);
            let q = 1. - ease(p);
            let leaving = s.leaving.get();
            let below = stack.len().checked_sub(2).map(|i| stack[i]);
            // In band heights: 0 shown, +1 below the band, -1 above it.
            if !back {
                if page == top { Some(q) } else if Some(page) == below && p < 1. { Some(-e) } else { None }
            } else if Some(page) == leaving && p < 1. {
                Some(e)
            } else if page == top {
                Some(-q)
            } else {
                None
            }
        });
        let x = if page == Page::Home { 28. } else { 73. };
        // Per-letter tracking, as Phira draws the title glyph by glyph. A CJK
        // title is set solid and lifted: the fallback face sits low by the arrow.
        let title = page.title();
        let latin = title.map(|t| t.is_ascii());
        let mut row = vec![
            bold(title, 54.)
                .letter_spacing(latin.select(7., 0.))
                .style(style! { margin-bottom: {latin.map(|on| px(if on { 0. } else { 5. }))}; })
                .into_node(),
        ];
        if page == Page::Home {
            row.push(bold("v0.6.7", 22.).color(ink(0.4)).style(style! { margin-left: 6px; margin-bottom: 7px; }).into_node());
        }
        // On a narrow window (a phone held upright) the title shrinks,
        // from its bottom left, to keep clear of the tools beside it.
        let handle = NodeHandle::new();
        let scale = computed(move |_| {
            let room = viewport.get().width - x - page.tools_width();
            let natural = handle.get().and_then(|node| node.rect()).map_or(0., |rect| rect.get().w);
            if natural > room { (room / natural).max(0.4) } else { 1. }
        });
        flexbox()
            .node_handle(handle)
            .style(style! {
                position: absolute; top: 0px; flex-direction: row; align-items: flex-end;
                display: {offset.map(|o| if o.is_some() { Display::Flex } else { Display::None })};
                transform: {computed(move |_| {
                    let k = scale.get();
                    Transform(vec![TransformOp::Translate(px(0.), px(offset.get().unwrap_or(0.) * 54.)), TransformOp::Scale(k, k)])
                })};
                transform-origin: left bottom;
            })
            .opacity(computed(move |_| if song::beneath(page) { 0. } else { 1. }))
            .inset_left(x)
            .height(54.)
            .children(row)
            .into_node()
    });
    flexbox()
        .style(style! { position: absolute; left: 0px; width: 100%; overflow: hidden; pointer-events: none; })
        .style(style! { transition: 200ms ease-out; opacity: {s.title_covered.map(|c| if c { 0. } else { 1. })}; top: 18px; height: 54px; })
        .children(Vec::from(titles))
        .into_node()
}

/// The back arrow: it wipes up out of its own bottom edge when the first
/// page opens over home, and wipes down when home returns.
fn back_button() -> Node {
    let s = shell();
    let hidden = computed(move |_| {
        let (start, back) = s.transition.get();
        let depth = s.stack.get_clone().len();
        let p = progress(start, PAGE_TIME);
        match (depth, back) {
            (1, true) => ease(p),
            (1, false) => 1.,
            (2, false) => 1. - ease(p),
            _ => 0.,
        }
    });
    flexbox()
        .style(style! { position: absolute; overflow: hidden; left: 17px; top: 22px; width: 45px; height: 45px; })
        // Back as Escape goes: what a page opened over itself closes first.
        .on_activate(|| {
            mue_macroquad::input::back::dispatch_back();
        })
        .children(
            flexbox()
                .style(style! {
                    transform: {hidden.map(|h| Transform(vec![TransformOp::Translate(px(0.), px(h * 45.))]))};
                })
                .children(glyph(&icons().back, 45., ink(1.))),
        )
        .into_node()
}

/// The screens. Colors are read once at build time, so a theme change
/// builds again what shows; see [`screens`].
fn view() -> Node {
    flexbox()
        .style(style! { width: 100%; height: 100%; })
        .children(mue_macroquad::inherit::provide_foreground(computed(|_| ink(1.)), screens).into_node())
        .into_node()
}

/// `build`'s layer, built again when the theme or the quality changes.
fn themed(build: impl Fn() -> Node + 'static) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(computed(|_| theme::look()), move |_| build()))
        .into_node()
}

/// After a theme change, the frames before the hidden pages are built
/// again, and between two of them (all 14, in the order of [`Page`]).
const WARM_AFTER: usize = 20;
const WARM_EVERY: usize = 4;
const WARM_DONE: usize = WARM_AFTER + WARM_EVERY * 14;

fn screens() -> Node {
    let s = shell();
    use_back_handler(true, move || {
        if report::close() || login::close() || play::back() || event::close() {
            return;
        }
        if untracked(song::showing) {
            song::close();
        } else if !s.pop() {
            request(|ctx| pop(ctx, None));
        }
    });
    // A theme or quality change rebuilds the shown pages at once and the rest a
    // few frames apart (`warmed` counts them): all in one frame was a visible hitch.
    let warmed = signal((untracked(theme::look), WARM_DONE));
    let warm = move |_: &f32| {
        let mode = untracked(theme::look);
        let (built, frames) = warmed.get_untracked();
        if built != mode {
            warmed.set((mode, 0));
        } else if frames < WARM_DONE {
            warmed.set((mode, frames + 1));
        }
    };
    let page = |which: Page, order: usize, build: fn() -> Node| {
        let shown = page_shown(which);
        // The theme (and quality) the page is built for.
        let built_for = computed(move |previous: Option<&theme::Look>| {
            let mode = theme::look();
            match previous {
                Some(&old) if old != mode && !shown.get() && {
                    let (built, frames) = warmed.get();
                    built != mode || frames <= WARM_AFTER + WARM_EVERY * order
                } =>
                {
                    old
                }
                _ => mode,
            }
        });
        // Every page is built once and keeps its state; hidden pages take no
        // space, input, or drawing, and a page sliding away cannot be pressed.
        let on_top = computed(move |_| shell().stack.get_clone().last() == Some(&which));
        flexbox()
            .style(style! {
                position: absolute; inset: 0px;
                pointer-events: {on_top.map(|top| if top { mue_macroquad::input::hit_test::PointerEvents::BoxNone } else { mue_macroquad::input::hit_test::PointerEvents::None })};
                display: {shown.map(|on| if on { Display::Flex } else { Display::None })};
            })
            // The page under the song screen stays out of sight while a
            // page pushed over the screen comes and goes.
            .opacity(computed(move |_| if song::beneath(which) { 0. } else { 1. }))
            .children(keyed(built_for, move |_| build()))
            .into_node()
    };
    // Under an opaque full-window screen nothing below shows: an opacity of
    // zero skips drawing those layers (and walking their trees).
    let playing = play::covering();
    let song_covers = song::covering();
    let hidden_under = |covered: ReadSignal<bool>, layers: Node| {
        flexbox()
            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
            .opacity(covered.map(|on| if on { 0. } else { 1. }))
            .children(layers)
            .into_node()
    };
    let shell_covered = computed(move |_| playing.get() || song_covers.get());
    flexbox()
        .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
        .on_update(warm)
        .children((
            hidden_under(
                shell_covered,
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                    .children(vec![
                        themed(background),
                        looks::layer(),
                        page(Page::Home, 0, home::view),
                        page(Page::Library, 1, library::view),
                        page(Page::Settings, 2, settings::view),
                        page(Page::Profile, 3, profile::view),
                        page(Page::Studio, 4, studio::view),
                        page(Page::Event, 5, event::view),
                        page(Page::Respack, 6, respack::view),
                        page(Page::Mail, 7, mail::view),
                        page(Page::Collections, 8, collections::view),
                        page(Page::Collection, 9, collection::view),
                        page(Page::Ranking, 10, ranking::view),
                        page(Page::Account, 11, account::view),
                        page(Page::Feedback, 12, feedback::view),
                        page(Page::Multiplayer, 13, mp::view),
                        page(Page::ChartEdit, 14, studio::edit_view),
                        page(Page::CollectionEdit, 15, collection::edit_view),
                        themed(title_band),
                        themed(back_button),
                    ])
                    .into_node(),
            ),
            // An event's page lies over the shell and under the song
            // screen, so its charts grow over it as over any page.
            hidden_under(shell_covered, themed(event::page_view)),
            hidden_under(playing, themed(|| on_art_chrome(song::view))),
            themed(|| on_art(play::view)),
            themed(report::view),
            themed(login::view),
            themed(tour::view),
        ))
        .into_node()
}

/// A Phira message, for the calibration screen.
pub fn tr(ns: &'static str, key: &'static str) -> Prop<Rc<str>> {
    i18n::t(ns, key)
}

/// Open offset calibration over Phira; its result comes back to the scene.
pub fn calibrate() {
    request(|ctx| push(ctx, super::calibration::CalibrationScene::new()));
}
