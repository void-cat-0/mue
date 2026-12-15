//! Phira's look as tokens: one [`TokenSet`] of colors per theme, held in a
//! [`Theme`] store. Screens read tokens as live properties (through the
//! helpers in the parent module: `ink`, `shade`, `surface`, `accent`, ...),
//! so switching the theme recolors every screen in place.
//!
//! The chrome (pages, lists, panels, dialogs, toasts) follows the theme.
//! What sits on artwork (a chart's cover, the song and results screens,
//! the cards' captions) keeps white text on darkened art in both themes,
//! as `paper` and `dim` do.

use mue_components::{token_set, tokens::{Theme, TokenSet}};
use mue_core::prelude::*;
use mue_macroquad::paint::color::Color;
use std::rc::Rc;

/// Which set of tokens is in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba(r, g, b, 255)
}

/// The tokens of `mode`.
///
/// - `ink`: text and icons on the page (other alphas of it for quieter text,
///   tiles, and dividers).
/// - `shade`: what recesses into the page (pills, wells, track grooves).
/// - `surface`: solid panels above the page (a chart's tooltip); `line` is
///   the outline of what floats and `scrim` dims the page under a dialog.
/// - `acrylic`: every layer above the page (dialogs, menus, toasts): dark
///   tinted glass over a blur of what lies below.
/// - `accent`: the chosen pill or the primary button; `on-accent` is text on it.
/// - `bg-*`, `glow`, `stripe`: the page background's gradient, glow, and
///   blinds.
/// - `tile`: the home page's glass tiles (dark on the dark page, frosted
///   white on the light one), which carry the page's ink.
fn tokens(mode: Mode) -> TokenSet<Color> {
    match mode {
        Mode::Dark => token_set! {
            ink: Color::new(1., 1., 1., 1.),
            shade: Color::new(0., 0., 0., 1.),
            surface: Color::new(0.075, 0.082, 0.095, 0.97),
            acrylic: Color::new(0.04, 0.045, 0.058, 0.7),
            line: Color::new(1., 1., 1., 0.1),
            scrim: Color::new(0., 0., 0., 0.55),
            accent: Color::new(1., 1., 1., 1.),
            "on-accent": Color::new(0.16, 0.17, 0.2, 1.),
            "bg-a": rgb(58, 74, 104),
            "bg-b": rgb(33, 41, 60),
            "bg-c": rgb(20, 22, 34),
            glow: rgb(120, 150, 220),
            stripe: Color::new(1., 1., 1., 0.07),
            tile: Color::new(0., 0., 0., 0.4),
        },
        Mode::Light => token_set! {
            ink: rgb(24, 28, 38),
            shade: Color::new(1., 1., 1., 1.),
            surface: Color::new(0.985, 0.988, 0.995, 0.97),
            acrylic: Color::new(0.97, 0.975, 0.985, 0.74),
            line: Color::new(0.09, 0.11, 0.16, 0.12),
            scrim: Color::new(0.08, 0.1, 0.14, 0.35),
            accent: rgb(24, 28, 38),
            "on-accent": Color::new(1., 1., 1., 1.),
            "bg-a": rgb(236, 241, 250),
            "bg-b": rgb(218, 226, 240),
            "bg-c": rgb(200, 210, 228),
            glow: rgb(255, 255, 255),
            stripe: Color::new(1., 1., 1., 0.35),
            tile: Color::new(1., 1., 1., 0.62),
        },
    }
}

struct Store {
    theme: Rc<Theme>,
    mode: Signal<Mode>,
    low_quality: Signal<bool>,
}

mue::core::local! {
    static STORE: Store = Scope::null().run(|| {
        let theme = Theme::new();
        theme.register(&tokens(Mode::Dark));
        Store { theme: Rc::new(theme), mode: signal(Mode::Dark), low_quality: signal(false) }
    });
}

/// What the screens are built for: the theme, and whether in low quality.
pub type Look = (Mode, bool);

/// The look in use. Tracked: the screens are built again when it changes.
pub fn look() -> Look {
    STORE.with(|store| (store.mode.get(), store.low_quality.get()))
}

/// Low quality: glass is a solid panel with no blur, nothing casts a
/// shadow, art holds still (no drifting blinds, no turning cards, no
/// rotating Play art), and pages fade without sliding. Read once at build
/// time, as the colors are; switching it builds the screens again.
pub fn low_quality() -> bool {
    STORE.with(|store| store.low_quality.get_untracked())
}

/// Turn low quality on or off.
pub fn set_low_quality(on: bool) {
    STORE.with(|store| store.low_quality.set(on));
}

/// `shadows`, or none in low quality.
pub fn shadow(shadows: mue_macroquad::BoxShadows) -> mue_macroquad::BoxShadows {
    if low_quality() { mue_macroquad::BoxShadows::none() } else { shadows }
}

/// A token as a live property.
pub fn color(key: &str) -> Prop<Color> {
    STORE.with(|store| store.theme.get(key))
}

/// `key` in the dark theme, whichever theme is in use: chrome on artwork
/// (the song screen) keeps it (see `on_art_chrome` in the parent module).
pub fn dark(key: &str) -> Color {
    mue::core::local! {
        static DARK: TokenSet<Color> = tokens(Mode::Dark);
    }
    DARK.with(|set| set.get(key).copied().unwrap_or(Color::TRANSPARENT))
}

/// The theme in use. Tracked.
pub fn mode() -> Mode {
    STORE.with(|store| store.mode.get())
}

/// Switch every screen to `mode`'s tokens.
pub fn set_mode(mode: Mode) {
    STORE.with(|store| {
        store.theme.apply(&tokens(mode));
        store.mode.set(mode);
    });
}
