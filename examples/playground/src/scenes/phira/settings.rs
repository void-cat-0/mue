//! Settings: Phira's tab column and rows, each a title (and a short value
//! where one helps) with its control on the right: a switch, a slider with
//! its value, a choice, or an action. General starts with your account,
//! which opens the account page (or signs in).
use super::i18n::{self, d, t};
use super::widgets::{card, dropdown, fade_scroll, icon, range_slider, segmented, switch};
use super::{Page, block, bold, digits, icons, ink, label, tabs_view};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

/// A Phira settings message.
fn s(key: &'static str) -> Prop<Rc<str>> {
    t("settings", key)
}

/// A row: title (and a muted note) on the left, `control` on the right.
pub fn row(title: Prop<Rc<str>>, note: Option<Prop<Rc<str>>>, control: impl IntoNode + 'static) -> Node {
    let mut text: Vec<Node> = vec![label(title, 20.).into_node()];
    if let Some(note) = note {
        text.push(label(note, 12.).color(ink(0.55)).into_node());
    }
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .height(Size::Px(72.))
        .style(style! { padding-left: {Size::Px(34.)}; padding-right: {Size::Px(28.)}; gap: {Size::Px(22.)}; })
        .style(style! { border-width: {(Size::Px(0.), Size::Px(0.), Size::Px(1.), Size::Px(0.))}; border-color: {ink(0.06)}; })
        .children((
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children(text),
            control.into_node(),
        ))
        .into_node()
}

fn toggle(on: bool) -> Node {
    switch(signal(on))
}

/// A quiet pill button with an icon.
pub fn action(name: &'static str, text: impl Into<Prop<Rc<str>>>, run: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(0.))}; })
        .height(Size::Px(36.))
        .background(Brush::Solid(Color::new(1., 1., 1., 0.1)))
        .on_activate(run)
        .children((icon(name, 14., ink(0.9)), label(text, 14.)))
        .into_node()
}

/// A slider and its value.
fn slider(value: Signal<f32>, (min, max, step): (f32, f32, f32), format: fn(f32) -> String) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(Size::Px(16.))
        .width(Size::Px(348.))
        .children((
            range_slider(value, min, max, step),
            digits(value.map(move |v| Rc::<str>::from(format(v))), 16.).style(style! { text-align: right; }).width(Size::Px(68.)),
        ))
        .into_node()
}

/// A group heading between rows.
pub fn heading(title: Prop<Rc<str>>) -> Node {
    label(title, 12.)
        .letter_spacing(Size::Px(2.))
        .color(ink(0.45))
        .style(style! { flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(34.), Size::Px(16.), Size::Px(4.), Size::Px(34.))}; })
        .into_node()
}

pub fn list(rows: impl IntoChildren) -> Node {
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(0.), Size::Px(6.))}; }).children(rows))
        .into_node()
}

/// The language: a pill with the current one that drops down Phira's
/// languages.
fn language() -> Node {
    let chosen = computed(|_| i18n::language());
    let open = signal(false);
    let items = i18n::LANGUAGES
        .iter()
        .enumerate()
        .map(|(i, (_, name))| {
            let on = chosen.map(move |c| c == i);
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; flex-shrink: 0; })
                .style(style! { padding: {(Size::Px(12.), Size::Px(0.))}; gap: {Size::Px(6.)}; })
                .height(Size::Px(36.))
                .background(on.map(|on| if on { ink(0.08) } else { Brush::Solid(Color::TRANSPARENT) }))
                .on_activate(move || {
                    i18n::set_language(i);
                    open.set(false);
                })
                .children((
                    label(*name, 14.).style(style! { flex: 1; }),
                    keyed(on, |&on| if on { icon("check", 14., ink(0.9)) } else { flexbox().into_node() }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let trigger = card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(14.), Size::Px(0.))}; })
        .height(Size::Px(36.))
        .background(super::shade(0.25))
        .children((
            image(icons().language.clone()).object_cover().width(Size::Px(20.)).height(Size::Px(20.)).color(ink(1.)),
            label(chosen.map(|i| Rc::<str>::from(i18n::LANGUAGES[i].1)), 14.),
            icon("chevron-down", 14., ink(0.7)),
        ));
    dropdown(trigger, open, 224., move || {
        fade_scroll()
            .style(style! { height: {Size::Px(280.)}; width: 100%; padding: {(Size::Px(4.),)}; })
            .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(items))
            .into_node()
    })
}

/// Dark or light: the theme's tokens apply to every screen at once.
fn theme_choice() -> Node {
    use super::theme::{self, Mode};
    let mode = signal(untracked(theme::mode));
    watch(*mode, |mode| theme::set_mode(mode.get()));
    segmented(vec![(d("theme-dark"), Mode::Dark), (d("theme-light"), Mode::Light)], mode, 14.)
}

/// Your account: name and email with a way into the account page, or a
/// way to sign in.
fn account_row() -> Node {
    let me = super::data::store().me;
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; })
        .children(keyed(me, |me| match me {
            Some(user) => {
                let name = {
                    let user = user.clone();
                    computed(move |_| super::account::name_of(&user))
                };
                let email: Option<Prop<Rc<str>>> = user.email.as_deref().map(|e| Prop::Static(Rc::from(e)));
                row(name.into(), email, action("pencil", d("edit-account"), || super::shell().push(Page::Account)))
            }
            None => row(d("phira-account"), None, action("user-plus", t("login", "login"), super::login::open)),
        }))
        .into_node()
}

fn general() -> Node {
    list((
        heading(d("account-label")),
        account_row(),
        heading(d("interface")),
        row(d("tips-again"), None, action("refresh", d("tips-again-button"), || {
            super::tour::reset();
            super::note_done(super::i18n::now("demo", "tips-again-done"));
        })),
        row(s("item-lang"), None, language()),
        row(d("theme"), None, theme_choice()),
        row(s("item-prefer-reduced-motion"), Some(s("item-prefer-reduced-motion-sub")), toggle(false)),
        row(s("item-lowq"), Some(s("item-lowq-sub")), toggle(false)),
        heading(d("network")),
        row(s("item-offline"), Some(s("item-offline-sub")), toggle(false)),
        row(s("item-mp"), Some(s("item-mp-sub")), toggle(true)),
        row(s("item-server-status"), Some(s("item-server-status-sub")), action("arrow-right", s("check-status"), || super::note("status.phira.cn"))),
        row(
            s("item-clear-cache"),
            Some(i18n::tf("settings", "item-cache-size", || {
                let mut args = mue_i18n::FluentArgs::new();
                args.set("size", "48.2 MB");
                args
            })),
            action("close", s("item-clear-cache-btn"), || super::note(i18n::now("settings", "item-cache-cleared"))),
        ),
        row(s("item-insecure"), Some(s("item-insecure-sub")), toggle(false)),
    ))
}

fn audio() -> Node {
    let offset = super::super::offset();
    let percent = |v: f32| format!("{:.0}%", v * 100.);
    list((
        heading(d("timing")),
        row(
            s("item-cali"),
            Some(offset.map(|ms| Rc::<str>::from(format!("{ms:+.0} ms"))).into()),
            action("clock", s("item-cali"), super::calibrate),
        ),
        row(s("item-adjust"), Some(s("item-adjust-sub")), toggle(true)),
        heading(d("volume")),
        row(s("item-music"), None, slider(signal(1.), (0., 2., 0.05), percent)),
        row(s("item-sfx"), None, slider(signal(0.8), (0., 2., 0.05), percent)),
        row(s("item-bgm"), None, slider(signal(0.6), (0., 2., 0.05), percent)),
    ))
}

fn chart() -> Node {
    let speed = signal(1_f32);
    list((
        heading(d("display")),
        row(s("item-show-acc"), None, toggle(true)),
        row(s("item-ap-fc-indicator"), Some(s("item-ap-fc-indicator-sub")), toggle(true)),
        row(s("item-show-avg-fps"), Some(s("item-show-avg-fps-sub")), toggle(false)),
        heading(d("gameplay")),
        row(s("item-dc-pause"), None, toggle(true)),
        row(s("item-dhint"), Some(s("item-dhint-sub")), toggle(true)),
        row(s("item-opt"), Some(s("item-opt-sub")), toggle(true)),
        row(
            s("item-speed"),
            None,
            segmented(
                vec![(Prop::Static("0.75×".into()), 0.75), (Prop::Static("1×".into()), 1.), (Prop::Static("1.25×".into()), 1.25), (Prop::Static("1.5×".into()), 1.5)],
                speed,
                14.,
            ),
        ),
        row(s("item-note-size"), None, slider(signal(1.), (0.8, 1.2, 0.01), |v| format!("{v:.2}"))),
    ))
}

fn debug() -> Node {
    list((
        row(s("item-chart-debug"), Some(s("item-chart-debug-sub")), toggle(false)),
        row(s("item-touch-debug"), Some(s("item-touch-debug-sub")), toggle(false)),
        row(s("item-export-logs"), Some(s("item-export-logs-sub")), action("upload", s("item-export-logs-button"), || super::note(i18n::now("settings", "log-exporting")))),
    ))
}

fn about() -> Node {
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; align-items: center; width: 100%; padding: {(Size::Px(34.), Size::Px(28.))}; gap: {Size::Px(14.)}; })
                .children((
                    image(icons().icon.clone())
                        .object_cover()
                        .style(style! { border-radius: {Size::Px(16.)}; })
                        .width(Size::Px(100.))
                        .height(Size::Px(100.)),
                    bold("Phira", 28.),
                    label("v0.6.7  ·  mue rebuild", 14.).color(ink(0.55)),
                    flexbox().style(style! { flex-direction: row; }).gap(Size::Px(9.)).children((
                        action("arrow-right", "phira.moe", || super::note("phira.moe")),
                        action("arrow-right", "GitHub", || super::note("github.com/TeamFlos/phira")),
                    )),
                    label("Development · Operations · Documentation · Art · Music · Localization", 14.)
                        .color(ink(0.45))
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
            tabs_view(selected, vec![s("general"), s("audio"), s("chart"), s("debug"), s("about")], |tab| match tab {
                0 => general(),
                1 => audio(),
                2 => chart(),
                3 => debug(),
                _ => about(),
            }),
        ))
        .into_node()
}
