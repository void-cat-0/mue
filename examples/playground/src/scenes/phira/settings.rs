//! Settings: Phira's tab column and rows, each a title (and a short value
//! where one helps) with its control on the right: a switch, a slider with
//! its value, a choice, or an action. General starts with your account,
//! which opens the account page (or signs in).
use super::i18n::{self, d, t};
use super::widgets::{action, fade_scroll, language_picker, limited_field, problem, range_slider, segmented, switch};
use super::{Page, block, bold, icons, ink, label, tabs_view};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::style::Styleable;
use std::rc::Rc;

/// A Phira settings message.
fn s(key: &'static str) -> Prop<Rc<str>> {
    t("settings", key)
}

/// A row: title (and a muted note) on the left, `control` on the right.
pub fn row(title: Prop<Rc<str>>, note: Option<Prop<Rc<str>>>, control: impl IntoNode + 'static) -> Node {
    row_with(title, note.map(|note| label(note, 16.).color(ink(0.55)).into_node()), control)
}

/// A [`row`] whose note is any node (one that changes, say).
pub fn row_with(title: Prop<Rc<str>>, note: Option<Node>, control: impl IntoNode + 'static) -> Node {
    let mut text: Vec<Node> = vec![label(title, 27.).into_node()];
    text.extend(note);
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; height: 73px; })
        .style(style! { padding-left: 34px; padding-right: 28px; gap: 22px; })
        .style(style! { border-width: 0px 0px 1px 0px; border-color: {ink(0.06)}; })
        .children((
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 3px; }).children(text),
            control.into_node(),
        ))
        .into_node()
}

fn toggle(on: bool) -> Node {
    switch(signal(on))
}

/// A slider and its value.
fn slider(value: Signal<f32>, (min, max, step): (f32, f32, f32), format: fn(f32) -> String) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 17px; width: 347px; })
        .children((
            range_slider(value, min, max, step),
            bold(value.map(move |v| Rc::<str>::from(format(v))), 22.).style(style! { text-align: right; width: 67px; }),
        ))
        .into_node()
}

/// A group heading between rows.
pub fn heading(title: Prop<Rc<str>>) -> Node {
    label(title, 16.)
        .color(ink(0.55))
        .style(style! { flex-shrink: 0; })
        .style(style! { padding: 17px 34px 4px 34px; })
        .into_node()
}

pub fn list(rows: impl IntoChildren) -> Node {
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: 6px 0px; }).children(rows))
        .into_node()
}

/// The language: a pill with the current one that drops down Phira's
/// languages.
fn language() -> Node {
    language_picker(computed(|_| i18n::language()), i18n::set_language)
}

/// Dark or light: the theme's tokens apply to every screen at once, once
/// the highlight has slid over (the page is built again in the new
/// colors, which would cut the slide short).
fn theme_choice() -> Node {
    use super::theme::{self, Mode};
    let mode = signal(untracked(theme::mode));
    watch(*mode, |mode| {
        let mode = mode.get();
        mue_macroquad::app::runtime::set_timeout(0.3, move || theme::set_mode(mode));
    });
    segmented(vec![(d("theme-dark"), Mode::Dark), (d("theme-light"), Mode::Light)], mode, 19.)
}

/// Low quality, once the knob has slid over (the page is built again).
fn low_quality() -> Node {
    use super::theme;
    let on = signal(theme::low_quality());
    watch(*on, |on| {
        let on = on.get();
        mue_macroquad::app::runtime::set_timeout(0.2, move || theme::set_low_quality(on));
    });
    switch(on)
}

/// The multiplayer server, as host:port; a problem under it while it is
/// not one.
fn mp_address() -> Node {
    let address = super::mp::address();
    let invalid = address.map(|a| {
        let ok = a.rsplit_once(':').is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok());
        (!ok).then(|| i18n::now("settings", "item-mp-addr-invalid"))
    });
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; width: 336px; gap: 4px; })
        .children((limited_field(address, super::mp::SERVER, 64), problem(invalid, 4.)))
        .into_node()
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
        heading(d("account")),
        account_row(),
        heading(d("interface")),
        row(d("tips-again"), None, action("refresh", d("tips-again-button"), || {
            super::tour::reset();
            super::note_done(super::i18n::now("demo", "tips-again-done"));
        })),
        row(s("item-lang"), None, language()),
        row(d("theme"), None, theme_choice()),
        row(s("item-prefer-reduced-motion"), Some(s("item-prefer-reduced-motion-sub")), toggle(false)),
        row(s("item-lowq"), Some(s("item-lowq-sub")), low_quality()),
        row(d("my-background"), Some(d("my-background-sub")), switch(super::looks::mine().everywhere)),
        heading(d("network")),
        row(s("item-offline"), Some(s("item-offline-sub")), toggle(false)),
        row(s("item-mp"), Some(s("item-mp-sub")), toggle(true)),
        row(s("item-mp-addr"), Some(s("item-mp-addr-sub")), mp_address()),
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
                18.,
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
                .style(style! { flex-direction: column; align-items: center; width: 100%; padding: 28px 34px; gap: 13px; })
                .children((
                    image(icons().icon.clone())
                        .object_cover()
                        .style(style! { border-radius: 17px; width: 101px; height: 101px; }),
                    bold("Phira", 40.),
                    label("v0.6.7  ·  mue rebuild", 19.).color(ink(0.55)),
                    flexbox().style(style! { flex-direction: row; gap: 9px; }).children((
                        action("arrow-right", "phira.moe", || super::note("phira.moe")),
                        action("arrow-right", "GitHub", || super::note("github.com/TeamFlos/phira")),
                        action("help", d("feedback"), super::feedback::open),
                    )),
                    label("Development · Operations · Documentation · Art · Music · Localization", 19.)
                        .color(ink(0.45))
                        .text_wrap(true)
                        .style(style! { text-align: center; width: 100%; }),
                )),
        )
        .into_node()
}

mue::core::local! {
    /// The tab last shown, kept while the page is built again for a theme.
    static TAB: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn view() -> Node {
    let selected = signal(TAB.with(|tab| tab.get()));
    watch(*selected, |selected| TAB.with(|tab| tab.set(selected.get())));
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
