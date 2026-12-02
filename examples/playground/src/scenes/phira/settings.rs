//! Settings: Phira's tab column and rows, each a title (and a short value
//! where one helps) with its control on the right: a switch, a slider with
//! its value, a choice, or an action.
use super::widgets::{card, fade_scroll, icon, range_slider, segmented, switch};
use super::{Page, block, bold, digits, icons, label, tabs_view, u, white};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

const TABS: [&str; 5] = ["General", "Audio", "Chart", "Debug", "About"];

/// A row: title (and a muted note) on the left, `control` on the right.
fn row(title: &'static str, note: Option<Prop<Rc<str>>>, control: impl IntoNode + 'static) -> Node {
    let mut text: Vec<Node> = vec![label(title, 0.56).into_node()];
    if let Some(note) = note {
        text.push(label(note, 0.36).color(white(0.55)).into_node());
    }
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .height(u(0.13))
        .style(style! { padding-left: {u(0.06)}; padding-right: {u(0.05)}; gap: {u(0.04)}; })
        .style(style! { border-width: {(Size::Px(0.), Size::Px(0.), Size::Px(1.), Size::Px(0.))}; border-color: {white(0.06)}; })
        .children((
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(u(0.006)).children(text),
            control.into_node(),
        ))
        .into_node()
}

fn toggle(on: bool) -> Node {
    switch(signal(on))
}

/// A quiet pill button with an icon.
fn action(name: &'static str, text: &'static str, run: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {u(0.01)}; padding: {(u(0.022), Size::Px(0.))}; })
        .height(u(0.064))
        .background(Brush::Solid(Color::new(1., 1., 1., 0.1)))
        .on_activate(run)
        .children((icon(name, 0.026, white(0.9)), label(text, 0.42)))
        .into_node()
}

/// A slider and its value.
fn slider(value: Signal<f32>, (min, max, step): (f32, f32, f32), format: fn(f32) -> String) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(u(0.03))
        .width(u(0.62))
        .children((
            range_slider(value, min, max, step),
            digits(value.map(move |v| Rc::<str>::from(format(v))), 0.5).style(style! { text-align: right; }).width(u(0.12)),
        ))
        .into_node()
}

/// A group heading between rows.
fn heading(title: &'static str) -> Node {
    label(title, 0.34)
        .letter_spacing(u(0.004))
        .color(white(0.45))
        .style(style! { flex-shrink: 0; })
        .style(style! { padding: {(u(0.06), u(0.03), u(0.008), u(0.06))}; })
        .into_node()
}

fn list(rows: impl IntoChildren) -> Node {
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(0.), u(0.01))}; }).children(rows))
        .into_node()
}

/// The language: a pill with the current one that drops down the others.
fn language() -> Node {
    const LANGUAGES: [&str; 6] = ["English", "简体中文", "繁體中文", "日本語", "한국어", "Русский"];
    let chosen = signal(0usize);
    let open = signal(false);
    let items = LANGUAGES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let on = chosen.map(move |c| c == i);
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.008)}; })
                .style(style! { padding: {(u(0.02), Size::Px(0.))}; gap: {u(0.01)}; })
                .height(u(0.07))
                .background(on.map(|on| if on { Brush::Solid(Color::new(1., 1., 1., 0.1)) } else { Brush::Solid(Color::TRANSPARENT) }))
                .on_activate(move || {
                    chosen.set(i);
                    open.set(false);
                })
                .children((
                    label(*name, 0.44).style(style! { flex: 1; }),
                    keyed(on, |&on| if on { icon("check", 0.026, white(0.9)) } else { flexbox().into_node() }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let mut items = Some(items);
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; })
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
                .style(style! { gap: {u(0.01)}; padding: {(u(0.024), Size::Px(0.))}; })
                .height(u(0.064))
                .background(Brush::Solid(Color::new(1., 1., 1., 0.1)))
                .on_activate(move || open.toggle())
                .children((
                    image(icons().language.clone()).object_cover().width(u(0.034)).height(u(0.034)),
                    label(chosen.map(|i| Rc::<str>::from(LANGUAGES[i])), 0.44),
                    icon("chevron-down", 0.024, white(0.7)),
                )),
            presence(open, move || {
                flexbox()
                    .style(style! { position: absolute; right: 0px; flex-direction: column; border-radius: {u(0.01)}; })
                    .style(style! { top: {u(0.075)}; padding: {(u(0.008),)}; })
                    .width(u(0.34))
                    .background(super::slate(1.))
                    .box_shadow(mue_macroquad::BoxShadows::elevation(10.))
                    .children(items.take().unwrap_or_default())
            })
            .keep_mounted(true)
            .animation(PresenceAnimation::fade().slide(0., -6.))
            .transition(mue_macroquad::motion::transition::Transition::ease_out(0.2))
            .style(style! { position: absolute; right: 0px; top: 0px; }),
        ))
        .into_node()
}

fn general() -> Node {
    list((
        heading("INTERFACE"),
        row("Language", None, language()),
        row("Reduced motion", None, toggle(false)),
        row("Low resolution", None, toggle(false)),
        heading("NETWORK"),
        row("Offline mode", None, toggle(false)),
        row("Multiplayer", None, toggle(true)),
        row("Server status", None, action("arrow-right", "Open status page", || super::note("status.phira.cn"))),
        row("Cache", Some(Prop::Static("48.2 MB".into())), action("close", "Clear cache", || super::note("Cache cleared"))),
    ))
}

fn audio() -> Node {
    let offset = super::super::offset();
    let percent = |v: f32| format!("{:.0}%", v * 100.);
    list((
        heading("TIMING"),
        row(
            "Offset",
            Some(offset.map(|ms| Rc::<str>::from(format!("{ms:+.0} ms"))).into()),
            action("clock", "Calibrate", super::calibrate),
        ),
        row("Automatic adjustment", None, toggle(true)),
        heading("VOLUME"),
        row("Music", None, slider(signal(1.), (0., 2., 0.05), percent)),
        row("Sound effects", None, slider(signal(0.8), (0., 2., 0.05), percent)),
        row("Menu music", None, slider(signal(0.6), (0., 2., 0.05), percent)),
    ))
}

fn chart() -> Node {
    let speed = signal(1_f32);
    list((
        heading("DISPLAY"),
        row("Real-time accuracy", None, toggle(true)),
        row("AP/FC line color", None, toggle(true)),
        row("Average FPS on results", None, toggle(false)),
        heading("GAMEPLAY"),
        row("Double-tap to pause", None, toggle(true)),
        row("Simultaneous hint", None, toggle(true)),
        row("Chart optimization", None, toggle(true)),
        row("Speed", None, segmented(&[("0.75×", 0.75), ("1×", 1.), ("1.25×", 1.25), ("1.5×", 1.5)], speed, 0.4)),
        row("Note size", None, slider(signal(1.), (0.8, 1.2, 0.01), |v| format!("{v:.2}"))),
    ))
}

fn debug() -> Node {
    list((
        row("Line IDs", None, toggle(false)),
        row("Touch points", None, toggle(false)),
        row("Logs", None, action("upload", "Export logs", || super::note("Exporting logs…"))),
    ))
}

fn about() -> Node {
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; align-items: center; width: 100%; padding: {(u(0.06), u(0.05))}; gap: {u(0.024)}; })
                .children((
                    image(icons().icon.clone())
                        .object_cover()
                        .style(style! { border-radius: {u(0.03)}; })
                        .width(u(0.18))
                        .height(u(0.18)),
                    bold("Phira", 0.9),
                    label("v0.6.7  ·  mue rebuild", 0.44).color(white(0.55)),
                    flexbox().style(style! { flex-direction: row; }).gap(u(0.016)).children((
                        action("arrow-right", "phira.moe", || super::note("phira.moe")),
                        action("arrow-right", "GitHub", || super::note("github.com/TeamFlos/phira")),
                    )),
                    label("Development · Operations · Documentation · Art · Music · Localization", 0.4)
                        .color(white(0.45))
                        .text_wrap(true)
                        .style(style! { text-align: center; width: 100%; }),
                )),
        )
        .into_node()
}

pub fn view() -> Node {
    let selected = signal(0usize);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(block(
            Page::Settings,
            0,
            tabs_view(selected, &TABS, |tab| match tab {
                0 => general(),
                1 => audio(),
                2 => chart(),
                3 => debug(),
                _ => about(),
            }),
        ))
        .into_node()
}
