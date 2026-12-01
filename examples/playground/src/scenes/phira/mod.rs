//! Phira's interface rebuilt with mue: the home page, the chart library, a
//! chart's song screen, and settings, kept close to the original at a
//! glance (layout, proportions, colors, fonts, icons, and motion) with a few
//! additions where a component makes the screen better.
//!
//! Layout follows Phira's units: one unit is half the window width (50 vw),
//! so everything scales with the width and a taller window only gains room.
//! Text sizes use Phira's `size` scale, where a size of 1 is a line 0.08
//! units tall.
//!
//! Motion follows Phira's timing: pages fade and rise 0.2 units over 0.7 s
//! (cubic out) while the page below sinks 0.12, each block 40 ms after the
//! previous one; the page title rolls through a clipped band; tabs move a
//! white pill whose edges travel at different speeds; a chart card grows
//! into its song screen. A small clock drives these curves exactly, and
//! only ticks while one runs.
//!
//! Charts are made-up demo data with drawn covers; gameplay is not part of
//! the demo.
mod home;
mod library;
mod settings;
mod song;

use super::super::themed_root;
use super::{apply_requests, clear, pop, request};
use macroquad::prelude::{Color as MqColor, Texture2D};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneFrame, SceneRender, SceneRoot,
    font::FamilyOwned,
    input::back::use_back_handler,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, SharedTexture, linear_gradient},
    },
    style::{FontSize, Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};
use std::{cell::Cell, rc::Rc};

// Units and text.

/// A length in Phira units (one unit is half the window width).
pub fn u(value: f32) -> Size {
    Size::Vw(value * 50.)
}

/// Text in the regular face at Phira `size` (line box 0.08·size units).
pub fn label(content: impl Into<Prop<Rc<str>>>, size: f32) -> mue_macroquad::node::TextBuilder {
    // Noto Sans: ascent − descent is 1.362 em.
    text(content)
        .font_size(FontSize::Vw(4. * size / 1.362))
        .line_height(Size::Vw(4. * size))
        .color(white(1.))
        .text_wrap(false)
}

/// Text in Onest Bold, Phira's title face.
pub fn bold(content: impl Into<Prop<Rc<str>>>, size: f32) -> mue_macroquad::node::TextBuilder {
    // Onest: ascent − descent is 1.275 em.
    text(content)
        .font_family(FamilyOwned::Name("Onest".into()))
        .font_size(FontSize::Vw(4. * size / 1.275))
        .line_height(Size::Vw(4. * size))
        .color(white(1.))
        .text_wrap(false)
}

/// Digits in Phira's score face.
pub fn digits(content: impl Into<Prop<Rc<str>>>, size: f32) -> mue_macroquad::node::TextBuilder {
    text(content)
        .font_family(FamilyOwned::Name("Untitled2".into()))
        .font_size(FontSize::Vw(4. * size))
        .line_height(Size::Vw(4. * size))
        .color(white(1.))
        .text_wrap(false)
}

pub fn white(alpha: f32) -> Brush {
    Brush::Solid(Color::new(1., 1., 1., alpha))
}

pub fn black(alpha: f32) -> Brush {
    Brush::Solid(Color::new(0., 0., 0., alpha))
}

/// Phira's dialog and popup surface, `#2a323c`.
pub fn slate(alpha: f32) -> Brush {
    Brush::Solid(Color::new(42. / 255., 50. / 255., 60. / 255., alpha))
}

/// The gray of text on a white ("chosen") surface.
pub fn chosen_text() -> Brush {
    Brush::Solid(Color::new(0.3, 0.3, 0.3, 1.))
}

// Icons.

/// Phira's icons and rank badges, decoded once.
pub struct Icons {
    pub back: SharedTexture,
    pub play: SharedTexture,
    pub medal: SharedTexture,
    pub respack: SharedTexture,
    pub message: SharedTexture,
    pub settings: SharedTexture,
    pub user: SharedTexture,
    pub search: SharedTexture,
    pub close: SharedTexture,
    pub order: SharedTexture,
    pub plus: SharedTexture,
    pub star: SharedTexture,
    pub star_outline: SharedTexture,
    pub menu: SharedTexture,
    pub info: SharedTexture,
    pub edit: SharedTexture,
    pub r#mod: SharedTexture,
    pub leaderboard: SharedTexture,
    pub language: SharedTexture,
    pub icon: SharedTexture,
    /// F, C, B, A, S, V, FC, φ.
    pub ranks: [SharedTexture; 8],
}

fn texture(bytes: &[u8]) -> SharedTexture {
    Texture2D::from_file_with_format(bytes, None).into()
}

macro_rules! asset {
    ($name:literal) => {
        texture(include_bytes!(concat!("../../../assets/phira/", $name)))
    };
}

thread_local! {
    static ICONS: Rc<Icons> = Rc::new(Icons {
        back: asset!("back.png"),
        play: asset!("resume.png"),
        medal: asset!("medal.png"),
        respack: asset!("respack.png"),
        message: asset!("message.png"),
        settings: asset!("settings.png"),
        user: asset!("user.png"),
        search: asset!("search.png"),
        close: asset!("close.png"),
        order: asset!("order.png"),
        plus: asset!("plus.png"),
        star: asset!("star.png"),
        star_outline: asset!("star_outline.png"),
        menu: asset!("menu.png"),
        info: asset!("info.png"),
        edit: asset!("edit.png"),
        r#mod: asset!("mod.png"),
        leaderboard: asset!("leaderboard.png"),
        language: asset!("language.png"),
        icon: asset!("icon.png"),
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
    });
}

pub fn icons() -> Rc<Icons> {
    ICONS.with(Rc::clone)
}

/// An icon square of `side` units, tinted `tint`.
pub fn glyph(texture: &SharedTexture, side: f32, tint: Brush) -> Node {
    image(texture.clone())
        .object_fill()
        .style(style! { flex-shrink: 0; })
        .width(u(side))
        .height(u(side))
        .color(tint)
        .into_node()
}

// Animation.

thread_local! {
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

pub fn cubic_out(x: f32) -> f32 {
    1. - (1. - x).powi(3)
}

pub fn quart_out(x: f32) -> f32 {
    1. - (1. - x).powi(4)
}

/// A value that eases to its target (Phira's `Anim`, cubic out).
#[derive(Clone, Copy)]
pub struct Anim {
    from: Signal<f32>,
    to: Signal<f32>,
    start: Signal<f32>,
    duration: Signal<f32>,
}

impl Anim {
    pub fn new(value: f32) -> Self {
        Self {
            from: signal(value),
            to: signal(value),
            start: signal(-10.),
            duration: signal(0.),
        }
    }

    /// The current value. Tracked.
    pub fn get(self) -> f32 {
        let (from, to) = (self.from.get(), self.to.get());
        let p = progress(self.start.get(), self.duration.get());
        from + (to - from) * cubic_out(p)
    }

    /// Ease from the current value to `to` over `duration` seconds.
    pub fn go(self, to: f32, duration: f32) {
        let current = untracked(|| self.get());
        batch(|| {
            self.from.set(current);
            self.to.set(to);
            self.start.set(now());
            self.duration.set(duration);
        });
        animate_for(duration);
    }
}

// Pages.

/// The pages of the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Library,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Home => "PHIRA",
            Self::Library => "LIBRARY",
            Self::Settings => "SETTINGS",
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
    pub song: Signal<Option<usize>>,
}

const PAGE_TIME: f32 = 0.7;
const STAGGER: f32 = 0.04;

impl Shell {
    pub fn push(self, page: Page) {
        if self.busy() {
            return;
        }
        self.stack.update(|stack| stack.push(page));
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
        self.leaving.set(Some(top));
        self.transition.set((now(), true));
        animate_for(PAGE_TIME + 0.4);
        true
    }

    fn busy(self) -> bool {
        now() - self.transition.get_untracked().0 < PAGE_TIME
    }
}

thread_local! {
    static SHELL: Shell = Scope::null().run(|| Shell {
        stack: signal(vec![Page::Home]),
        leaving: signal(None),
        transition: signal((-10., false)),
        song: signal(None),
    });
}

pub fn shell() -> Shell {
    SHELL.with(|shell| *shell)
}

/// How a page is placed during the current transition: its vertical
/// offset in units and its opacity, for the block at `index`.
fn page_motion(page: Page, index: usize) -> (f32, f32) {
    let s = shell();
    let (start, back) = s.transition.get();
    let stack = s.stack.get_clone();
    let top = *stack.last().unwrap();
    let below = stack.len().checked_sub(2).map(|i| stack[i]);
    let p = progress(start + index as f32 * STAGGER, PAGE_TIME);
    let e = cubic_out(p);
    let q = (1. - p).powi(3);
    if !back {
        if page == top {
            (0.2 * q, e)
        } else if Some(page) == below {
            (0.12 * e, 1. - e)
        } else {
            (0., 0.)
        }
    } else if Some(page) == s.leaving.get() {
        (0.2 * e, 1. - e)
    } else if page == top {
        (0.12 * q, 1. - q)
    } else {
        (0., 0.)
    }
}

/// One block of a page that enters and leaves with the page, `index`
/// blocks (40 ms each) after its first.
pub fn block(page: Page, index: usize, child: impl IntoNode + 'static) -> Node {
    let motion = computed(move |_| page_motion(page, index));
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            pointer-events: box-none;
            opacity: {motion.map(|(_, alpha)| alpha)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), u(dy))]))};
        })
        .children(child.into_node())
        .into_node()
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

// Chart data.

/// One chart in the demo library.
pub struct Chart {
    pub name: &'static str,
    pub composer: &'static str,
    pub charter: &'static str,
    /// Difficulty name and constant.
    pub level: (&'static str, f32),
    pub hue: f32,
    pub score: Option<(u32, f32, bool)>,
}

pub const CHARTS: [Chart; 16] = [
    Chart { name: "Aurora Line", composer: "Kaori Lune", charter: "fennel", level: ("IN", 13.4), hue: 200., score: Some((986_412, 99.12, true)) },
    Chart { name: "Paper Satellites", composer: "Odd Meridian", charter: "tamsin", level: ("HD", 10.8), hue: 30., score: Some((1_000_000, 100., true)) },
    Chart { name: "Glasswing", composer: "Sora & the Static", charter: "q.e.d.", level: ("AT", 15.9), hue: 285., score: Some((912_004, 96.40, false)) },
    Chart { name: "Midnight Arcade", composer: "VECTORLINE", charter: "gale", level: ("IN", 14.2), hue: 320., score: Some((958_330, 98.02, true)) },
    Chart { name: "Hollow Lanterns", composer: "Mirei Aster", charter: "tamsin", level: ("EZ", 4.5), hue: 45., score: None },
    Chart { name: "Crimson Overdrive", composer: "Hexfall", charter: "gale", level: ("IN", 15.1), hue: 352., score: Some((874_120, 93.75, false)) },
    Chart { name: "Saltwater Hymn", composer: "Juniper Coast", charter: "fennel", level: ("HD", 11.6), hue: 178., score: Some((993_870, 99.60, true)) },
    Chart { name: "Lattice", composer: "t.n.r.", charter: "q.e.d.", level: ("IN", 13.9), hue: 140., score: Some((940_210, 97.44, false)) },
    Chart { name: "Starboard", composer: "Quiet Harbor", charter: "fennel", level: ("HD", 9.7), hue: 220., score: Some((968_500, 98.81, true)) },
    Chart { name: "Afterimage", composer: "Kaori Lune", charter: "tamsin", level: ("AT", 16.4), hue: 260., score: None },
    Chart { name: "Copper Bloom", composer: "Field Notes", charter: "gale", level: ("EZ", 5.2), hue: 18., score: Some((1_000_000, 100., true)) },
    Chart { name: "Event Horizon Waltz", composer: "Celeste Ito", charter: "q.e.d.", level: ("IN", 15.6), hue: 240., score: Some((902_765, 95.10, false)) },
    Chart { name: "Ribbon Theory", composer: "Odd Meridian", charter: "fennel", level: ("HD", 12.1), hue: 300., score: Some((976_001, 98.95, true)) },
    Chart { name: "Kitefall", composer: "Ume Ando", charter: "tamsin", level: ("IN", 13.0), hue: 160., score: Some((949_990, 97.80, true)) },
    Chart { name: "Neon Postcard", composer: "VECTORLINE", charter: "gale", level: ("HD", 11.2), hue: 330., score: None },
    Chart { name: "Quiet Engine", composer: "Field Notes", charter: "q.e.d.", level: ("IN", 14.8), hue: 100., score: Some((931_448, 96.98, false)) },
];

/// "IN Lv.13" style badge text.
pub fn level_text(chart: &Chart) -> Rc<str> {
    Rc::from(format!("{} Lv.{}", chart.level.0, chart.level.1 as u32))
}

/// The rank badge index for a score (F, C, B, A, S, V, FC, φ).
pub fn rank(score: Option<(u32, f32, bool)>) -> usize {
    match score {
        None => 0,
        Some((1_000_000, _, _)) => 7,
        Some((s, _, _)) if s < 700_000 => 0,
        Some((s, _, _)) if s < 820_000 => 1,
        Some((s, _, _)) if s < 880_000 => 2,
        Some((s, _, _)) if s < 920_000 => 3,
        Some((s, _, _)) if s < 960_000 => 4,
        Some((_, _, true)) => 6,
        Some(_) => 5,
    }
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

/// A chart's illustration: a drawn cover from its hue (the demo has no
/// image files).
pub fn illustration(chart: usize) -> Brush {
    let hue = CHARTS[chart].hue;
    linear_gradient(
        (0.1, 0.),
        (0.9, 1.),
        [
            ColorStop::new(0., hsl(hue, 0.65, 0.62, 1.)),
            ColorStop::new(0.5, hsl(hue + 30., 0.55, 0.38, 1.)),
            ColorStop::new(1., hsl(hue + 65., 0.5, 0.16, 1.)),
        ],
    )
}

/// Decorative shapes over an illustration, so covers differ by more than
/// color.
pub fn illustration_art(chart: usize) -> Node {
    use mue_macroquad::node::{circle, regular_polygon};
    let layer = flexbox().style(style! { position: absolute; inset: 0px; pointer-events: box-none; });
    match chart % 3 {
        0 => layer.children((
            circle().fill(white(0.2)).style(style! { position: absolute; left: 52%; top: 8%; width: 40%; height: 56%; }),
            circle().fill(white(0.1)).style(style! { position: absolute; left: 8%; top: 50%; width: 22%; height: 31%; }),
        )),
        1 => layer.children((
            regular_polygon(6).fill(white(0.14)).style(style! { position: absolute; left: 10%; top: 20%; width: 34%; height: 48%; }),
            regular_polygon(6).stroke(white(0.3)).stroke_width(2.).style(style! { position: absolute; left: 55%; top: 35%; width: 26%; height: 37%; }),
        )),
        _ => layer.children((
            circle().stroke(white(0.18)).stroke_width(8.).style(style! { position: absolute; left: 25%; top: 5%; width: 50%; height: 70%; }),
            circle().fill(white(0.35)).style(style! { position: absolute; left: 44%; top: 30%; width: 12%; height: 17%; }),
        )),
    }
    .into_node()
}

// Shared parts.

/// A short message in Phira's top-right toast.
pub fn note(message: impl Into<Rc<str>>) {
    toast(message).duration(Some(2.)).show();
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
            border-radius: {u(0.005)};
            background: {chosen.map(|on| if on { white(1.) } else { black(0.4) })};
        })
        .children(label(content, size).color(chosen.map(|on| if on { chosen_text() } else { white(1.) })))
}

/// Phira's avatar: a circle with the user icon and a white ring.
pub fn avatar_circle(radius: f32) -> Node {
    flexbox()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: 999px;
            background: {black(0.2)};
            border-width: {(u(0.004),)};
            border-color: {white(1.)};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .width(u(radius * 2.))
        .height(u(radius * 2.))
        .children(glyph(&icons().user, radius, white(1.)))
        .into_node()
}

/// Phira's tab column and content panel (Library, Settings): dark cells,
/// a white pill whose leading edge moves in 0.24 s and trailing edge in
/// 0.35 s, and content that slides 0.06 units while it cross-fades.
pub fn tabs_view(selected: Signal<usize>, labels: &[&'static str], content: impl Fn(usize) -> Node) -> Node {
    let count = labels.len();
    let upper = Anim::new(selected.get_untracked() as f32 * 0.125);
    let lower = Anim::new(selected.get_untracked() as f32 * 0.125 + 0.125);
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
            let (top, bottom) = (to as f32 * 0.125, to as f32 * 0.125 + 0.125);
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
                .style(style! { align-items: center; justify-content: center; background: {black(0.4)}; })
                .width(u(0.2))
                .height(u(0.125))
                .on_activate(move || selected.set(index))
                .children(label(*name, 0.5))
                .into_node()
        })
        .collect::<Vec<_>>();
    // The pill clips a black copy of the labels, so the selected label is
    // black on white.
    let pill_labels = labels
        .iter()
        .map(|name| {
            flexbox()
                .style(style! { align-items: center; justify-content: center; flex-shrink: 0; })
                .width(u(0.2))
                .height(u(0.125))
                .children(label(*name, 0.5).color(black(1.)))
                .into_node()
        })
        .collect::<Vec<_>>();
    let pill_top = computed(move |_| upper.get() + 0.012);
    let pill_height = computed(move |_| lower.get() - upper.get() - 0.024);
    let pill = flexbox()
        .style(style! {
            position: absolute;
            overflow: hidden;
            border-radius: {u(0.008)};
            background: {white(1.)};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.5);
        })
        .inset_left(u(-0.007))
        .width(u(0.214))
        .inset_top(pill_top.map(u))
        .height(pill_height.map(|h| u(h.max(0.))))
        .children(
            flexbox()
                .style(style! { position: absolute; flex-direction: column; })
                .inset_left(u(0.007))
                .inset_top(pill_top.map(|y| u(-y)))
                .children(pill_labels),
        );
    let column = flexbox()
        .style(style! { position: absolute; flex-direction: column; })
        .inset_left(u(0.06))
        .inset_top(u(0.16))
        .children((flexbox().style(style! { flex-direction: column; }).children(cells), pill));
    // Content panels: the old one slides out and fades while the new one
    // comes in from the other side.
    let panels = (0..count)
        .map(|index| {
            let motion = computed(move |_| {
                let (start, from, to) = switched.get();
                let p = cubic_out(progress(start, 0.4));
                let sign = if to > from { 1. } else { -1. };
                if index == to {
                    (0.06 * (1. - p) * sign, p)
                } else if index == from && p < 1. {
                    (-0.06 * p * sign, 1. - p)
                } else if index == selected.get() {
                    (0., 1.)
                } else {
                    (0., 0.)
                }
            });
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px;
                    opacity: {motion.map(|(_, alpha)| alpha)};
                    transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), u(dy))]))};
                    display: {motion.map(|(_, alpha)| if alpha > 0. { Display::Flex } else { Display::None })};
                })
                .children(content(index))
                .into_node()
        })
        .collect::<Vec<_>>();
    let panel = flexbox()
        .style(style! {
            position: absolute;
            overflow: hidden;
            border-radius: {u(0.005)};
            background: {black(0.4)};
        })
        .style(style! { left: {u(0.3)}; top: {u(0.15)}; width: {u(1.67)}; bottom: {u(0.03)}; })
        .children(panels);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((column, panel))
        .into_node()
}

// The scene.

pub struct PhiraScene {
    root: Node,
    time: f32,
}

impl PhiraScene {
    pub fn new() -> Self {
        let s = shell();
        s.stack.set(vec![Page::Home]);
        s.leaving.set(None);
        s.song.set(None);
        NOW.set(0.);
        BUSY_UNTIL.set(0.);
        CLOCK.with(|clock| clock.set(0.));
        Self {
            root: themed_root(view),
            time: 0.,
        }
    }
}

impl Scene for PhiraScene {
    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        self.time += ctx.frame.dt;
        tick(self.time);
        apply_requests(ctx);
        Ok(())
    }

    fn layout(&mut self, frame: &SceneFrame, roots: &mut Vec<SceneRoot>) -> CallbackResult<()> {
        roots.push(SceneRoot::new(*self.root, frame.viewport));
        Ok(())
    }

    fn render(&mut self, render: &mut SceneRender<'_>) -> CallbackResult<()> {
        let frame = render.frame;
        clear(&frame, MqColor::new(0., 0., 0., 1.));
        render.draw(*self.root)?;
        Ok(())
    }
}

/// The shell's background: Phira ships a photo here; the demo paints a deep
/// gradient with soft light, under Phira's drifting diagonal sheen.
fn background() -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let period = viewport.map(|v| v.width * 0.01);
    let speed = viewport.map(|v| v.width * 0.0125);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .background(linear_gradient(
            (0., 0.),
            (1., 1.),
            [
                ColorStop::new(0., Color::from_rgba(58, 74, 104, 255)),
                ColorStop::new(0.55, Color::from_rgba(33, 41, 60, 255)),
                ColorStop::new(1., Color::from_rgba(20, 22, 34, 255)),
            ],
        ))
        .children((
            mue_macroquad::node::circle()
                .fill(Brush::Solid(Color::from_rgba(120, 150, 220, 40)))
                .style(style! { position: absolute; left: 55%; top: -30%; width: 70%; height: 120%; }),
            stripes()
                .angle(0.66)
                .period(period)
                .duty(0.6)
                .speed(speed)
                .color(Color::new(1., 1., 1., 0.07))
                .style(style! { position: absolute; inset: 0px; pointer-events: box-none; }),
        ))
        .into_node()
}

/// The page title in its clipped band: the new title rolls up into place
/// while the old one rolls out (0.44 s, cubic out).
fn title_band() -> Node {
    let s = shell();
    let titles = [Page::Home, Page::Library, Page::Settings].map(|page| {
        let offset = computed(move |_| {
            let (start, back) = s.transition.get();
            let stack = s.stack.get_clone();
            let top = *stack.last().unwrap();
            let p = progress(start, PAGE_TIME / 1.6);
            let e = cubic_out(p);
            let q = (1. - p).powi(3);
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
        let x = if page == Page::Home { 0.05 } else { 0.13 };
        // Per-letter tracking, as Phira draws the title glyph by glyph.
        let mut row = vec![bold(page.title(), 1.2).letter_spacing(u(0.012)).into_node()];
        if page == Page::Home {
            row.push(bold("v0.6.7", 0.5).color(white(0.4)).style(style! { margin-left: {u(0.01)}; margin-bottom: {u(0.012)}; }).into_node());
        }
        flexbox()
            .style(style! {
                position: absolute; top: 0px; flex-direction: row; align-items: flex-end;
                display: {offset.map(|o| if o.is_some() { Display::Flex } else { Display::None })};
                transform: {offset.map(|o| Transform(vec![TransformOp::Translate(Size::Px(0.), u(o.unwrap_or(0.) * 0.096))]))};
            })
            .inset_left(u(x))
            .height(u(0.096))
            .children(row)
            .into_node()
    });
    flexbox()
        .style(style! { position: absolute; left: 0px; width: 100%; overflow: hidden; pointer-events: none; })
        .inset_top(u(0.08 - 0.048))
        .height(u(0.096))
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
            (1, true) => cubic_out(p),
            (1, false) => 1.,
            (2, false) => (1. - p).powi(3),
            _ => 0.,
        }
    });
    flexbox()
        .style(style! { position: absolute; overflow: hidden; })
        .inset_left(u(0.03))
        .inset_top(u(0.04))
        .width(u(0.08))
        .height(u(0.08))
        .on_activate(move || {
            s.pop();
        })
        .children(
            flexbox()
                .style(style! {
                    transform: {hidden.map(|h| Transform(vec![TransformOp::Translate(Size::Px(0.), u(h * 0.08))]))};
                })
                .children(glyph(&icons().back, 0.08, white(1.))),
        )
        .into_node()
}

fn view() -> Node {
    let s = shell();
    use_back_handler(true, move || {
        if s.song.get_untracked().is_some() {
            song::close();
        } else if !s.pop() {
            request(|ctx| pop(ctx, None));
        }
    });
    let page = |which: Page, build: fn() -> Node| {
        let shown = page_shown(which);
        // Every page is built once and keeps its state; hidden pages take
        // no space, input, or drawing.
        flexbox()
            .style(style! {
                position: absolute; inset: 0px;
                pointer-events: box-none;
                display: {shown.map(|on| if on { Display::Flex } else { Display::None })};
            })
            .children(build())
            .into_node()
    };
    flexbox()
        .style(style! { width: 100%; height: 100%; position: relative; overflow: hidden; })
        .children((
            background(),
            page(Page::Home, home::view),
            page(Page::Library, library::view),
            page(Page::Settings, settings::view),
            title_band(),
            back_button(),
            song::view(),
        ))
        .into_node()
}
