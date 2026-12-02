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
//! Online charts, players, and records come from the live Phira API (see
//! [`net`]); signing in shows your own bests and charts. The demo only
//! reads: plays are set with sliders and never uploaded, and follows and
//! reports stay on this device. The Local tab keeps a few demo charts with
//! drawn covers, so the screens also work offline.
mod data;
mod home;
mod i18n;
mod library;
mod login;
mod net;
mod play;
mod profile;
mod report;
mod settings;
mod song;
mod studio;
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
    Profile,
    Studio,
}

impl Page {
    fn title(self) -> Prop<Rc<str>> {
        match self {
            Self::Home => Prop::Static("PHIRA".into()),
            Self::Library => i18n::t("library", "label"),
            Self::Settings => i18n::t("settings", "label"),
            Self::Profile => i18n::d("profile-label"),
            Self::Studio => i18n::d("studio-label"),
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

mue::core::local! {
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

// Chart data lives in `data`.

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

/// Phira's tab column and content panel (Library, Settings): dark cells,
/// a white pill whose leading edge moves in 0.24 s and trailing edge in
/// 0.35 s, and content that slides 0.06 units while it cross-fades.
pub fn tabs_view(selected: Signal<usize>, labels: Vec<Prop<Rc<str>>>, content: impl Fn(usize) -> Node) -> Node {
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
                .children(label(name.clone(), 0.5))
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
                .children(label(name.clone(), 0.5).color(black(1.)))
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
        net::reset();
        data::reset();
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
    fn event(&mut self, event: SceneEvent<'_>, _ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        // The offset from calibration.
        if let SceneEvent::Returned(result) = event {
            super::receive(result);
        }
        Ok(())
    }

    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        self.time += ctx.frame.dt;
        tick(self.time);
        net::pump();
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
void main() {
    vec2 uv = (v_pos - u_rect.xy) / max(u_rect.zw, vec2(1.0));
    // Gradient from the top left to the bottom right.
    float t = clamp((uv.x + uv.y) * 0.5, 0.0, 1.0);
    vec3 a = vec3(58.0, 74.0, 104.0) / 255.0;
    vec3 b = vec3(33.0, 41.0, 60.0) / 255.0;
    vec3 c = vec3(20.0, 22.0, 34.0) / 255.0;
    vec3 color = t < 0.55 ? mix(a, b, t / 0.55) : mix(b, c, (t - 0.55) / 0.45);
    // The glow: an ellipse 70 % wide and 120 % tall around (90 %, 30 %).
    vec2 radius = u_rect.zw * vec2(0.35, 0.6);
    vec2 q = (v_pos - (u_rect.xy + u_rect.zw * vec2(0.9, 0.3))) / radius;
    float edge = (1.0 - length(q)) * min(radius.x, radius.y) * u_dpi;
    color = mix(color, vec3(120.0, 150.0, 220.0) / 255.0, clamp(edge + 0.5, 0.0, 1.0) * 40.0 / 255.0);
    // The blinds at 0.66 rad, 60 % filled, white at 7 %.
    vec2 dir = vec2(cos(0.66), sin(0.66));
    float d = dot(v_pos - (u_rect.xy + u_rect.zw * 0.5), dir) - u_offset;
    float half_width = u_period * 0.3;
    float s = abs(mod(d - half_width + u_period * 0.5, u_period) - u_period * 0.5);
    float band = clamp((half_width - s) * u_dpi + 0.5, 0.0, 1.0);
    color = mix(color, vec3(1.0), 0.07 * band);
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
            vec![UniformDesc::new("u_period", UniformType::Float1), UniformDesc::new("u_offset", UniformType::Float1)],
            Vec::new(),
        )
        .expect("the background shader compiles"),
    );
    // How far the blinds have moved, within one period; kept on the CPU so
    // the shader's numbers stay small however long the app runs.
    let mut offset = 0_f32;
    let shader = material.clone();
    let mut upload = move |dt: f32| {
        let width = viewport.get_untracked().width;
        let period = (width * 0.01).max(1.);
        offset = (offset + dt * width * 0.0125).rem_euclid(period);
        shader.set_uniform("u_period", period);
        shader.set_uniform("u_offset", offset);
    };
    upload(0.);
    let mut node = mue_macroquad::node::shader_box(material)
        .style(style! { position: absolute; inset: 0px; pointer-events: none; });
    node.style_mut().on_update.append(move |dt| upload(*dt));
    node.into_node()
}

/// The page title in its clipped band: the new title rolls up into place
/// while the old one rolls out (0.44 s, cubic out).
fn title_band() -> Node {
    let s = shell();
    let titles = [Page::Home, Page::Library, Page::Settings, Page::Profile, Page::Studio].map(|page| {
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
        if report::close() || login::close() || play::back() {
            return;
        }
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
            page(Page::Profile, profile::view),
            page(Page::Studio, studio::view),
            title_band(),
            back_button(),
            song::view(),
            play::view(),
            report::view(),
            login::view(),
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

pub fn probe_step(f: u32) {
    use super::super::probe::{seg, shot, report};
    let open_first = || { if let Some(c) = data::probe_first_online() { song::open(c, mue_macroquad::math::Rect::new(300., 200., 200., 150.)); } };
    let shots = std::env::var_os("MUE_PROBE_SHOTS").is_some();
    let sh = |n: &str| if shots { shot(n) };
    match f {
        25 => { let k: f32 = std::env::var("PSCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.); macroquad::window::request_new_screen_size(1450. * k, 897. * k) }
        1000 => sh("home"),
        1010 => shell().push(Page::Library),
        2000 => sh("local"),
        2010 => library::probe_tab(1),
        3500 => sh("ranked"),
        3510 => open_first(),
        4500 => sh("song"),
        4510 => song::probe_side(0),
        5800 => sh("leaderboard"),
        5810 => song::close(),
        5900 => { if let Some(c) = data::probe_first_online() { play::start(c); } }
        6400 => play::probe_finish(),
        7400 => sh("results"),
        7410 => { play::back(); }
        7500 => profile::open(2),
        8800 => sh("profile"),
        8810 => { report(); std::process::exit(0); }
        _ => {}
    }
    if let Ok(v) = std::env::var("MUE_DUMP") { let at: u32 = v.parse().unwrap(); if f == at { macroquad::PROBE_DUMP.store(true, std::sync::atomic::Ordering::Relaxed); eprintln!("DUMP-START"); } if f == at + 1 { macroquad::PROBE_DUMP.store(false, std::sync::atomic::Ordering::Relaxed); std::process::exit(0); } }
    seg(f, 400, 1000, "home");
    seg(f, 1400, 2000, "lib-local");
    seg(f, 2900, 3500, "lib-ranked");
    seg(f, 3900, 4500, "song");
    seg(f, 5200, 5800, "leaderboard");
    seg(f, 6800, 7400, "results");
    seg(f, 8200, 8800, "profile");
}
