//! Settings in four groups, chosen from a side list; the group pages slide
//! vertically. Changes apply at once and the play Scene reads them.
use super::super::super::icons::ico;
use super::super::{calibration::CalibrationScene, push, request};
use super::{SONGS, accent, caption, client, glass, line, starting_records, screen_frame, top_bar, white};
use mue_components::system::{ControlSize, Palette};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::shader::Brush,
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

const GROUPS: [(&str, &str); 4] = [
    ("Gameplay", "play"),
    ("Audio", "star"),
    ("Display", "settings"),
    ("Account", "heart"),
];

/// A labeled row: title and help on the left, the control on the right.
fn row(title: &'static str, help: impl Into<Prop<Rc<str>>>, control: impl IntoNode + 'static) -> Node {
    hstack()
        .style(style! {
            width: 100%;
            align-items: center;
            gap: 1rem;
            padding: 0.75rem 0px;
            flex-wrap: wrap;
        })
        .children((
            vstack().style(style! { flex: 1; min-width: 12rem; gap: 0.125rem; }).children((
                line(title, 0.9375, 600., 0.92),
                text(help).style(style! { font-size: 0.8125rem; line-height: 1.125rem; color: {white(0.5)}; }),
            )),
            flexbox().style(style! { flex-shrink: 0; align-items: center; }).children(control),
        ))
        .into_node()
}

/// A slider with its value printed beside it.
fn slider_row(
    title: &'static str,
    help: &'static str,
    value: Signal<f32>,
    (min, max, step): (f32, f32, f32),
    format: fn(f32) -> String,
) -> Node {
    row(
        title,
        help,
        hstack().style(style! { gap: 0.75rem; align-items: center; }).children((
            slider()
                .value(value)
                .min(min)
                .max(max)
                .step(step)
                .size(ControlSize::Sm)
                .palette(Palette::Orange)
                .style(style! { width: 11rem; }),
            text(value.map(move |value| Rc::<str>::from(format(value)))).style(style! {
                width: 4.5rem; text-align: right; font-family: monospace; font-size: 0.875rem; color: {white(0.85)};
            }),
        )),
    )
}

fn toggle(value: Signal<bool>) -> Node {
    switch().checked(value).palette(Palette::Orange).into_node()
}

fn group(title: &'static str, rows: impl IntoChildren) -> Node {
    vstack()
        .style(style! { width: 100%; gap: 0px; padding: 0.25rem 0px 1rem 0px; })
        .children((
            text(title).style(style! { font-size: 1.25rem; line-height: 1.75rem; font-weight: 700; color: {white(0.95)}; padding: 0px 0px 0.25rem 0px; }),
            vstack().style(style! { width: 100%; gap: 0px; }).children(rows),
        ))
        .into_node()
}

fn gameplay() -> Node {
    let s = client().settings;
    // A preview note that follows the size setting.
    let preview = flexbox()
        .style(style! {
            height: 0.6rem;
            border-radius: 0.3rem;
            background: {Brush::Solid(super::hsl(195., 0.85, 0.65, 1.))};
            transition: 120ms ease-out;
        })
        .width(s.note_size.map(|size| Size::Rem(5. * size)));
    group(
        "Gameplay",
        (
            row(
                "Input offset",
                rstr!("{:+.0} ms: positive if you tap late", s.offset.get()),
                hstack().style(style! { gap: 0.5rem; align-items: center; }).children((
                    slider()
                        .value(s.offset)
                        .min(-200.)
                        .max(200.)
                        .step(1.)
                        .size(ControlSize::Sm)
                        .palette(Palette::Orange)
                        .style(style! { width: 9rem; }),
                    button("Calibrate")
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Outline)
                        .on_activate(|| request(|ctx| push(ctx, CalibrationScene::new()))),
                )),
            ),
            slider_row("Note speed", "How fast notes approach the line", s.speed, (1., 10., 0.5), |v| format!("{v:.1}")),
            row(
                "Note size",
                "Scales every note",
                hstack().style(style! { gap: 0.75rem; align-items: center; }).children((
                    flexbox().style(style! { width: 7.5rem; align-items: center; }).children(preview),
                    slider()
                        .value(s.note_size)
                        .min(0.6)
                        .max(1.4)
                        .step(0.05)
                        .size(ControlSize::Sm)
                        .palette(Palette::Orange)
                        .style(style! { width: 8rem; }),
                )),
            ),
            row("Auto play", "Every note is hit for you; turn off to tap along", toggle(s.auto_play)),
            row("Full-combo indicator", "Tint the line gold while no note was missed", toggle(s.fc_indicator)),
        ),
    )
}

fn audio() -> Node {
    let s = client().settings;
    group(
        "Audio",
        (
            slider_row("Music", "Volume of the song", s.music, (0., 100., 1.), |v| format!("{v:.0}%")),
            slider_row("Effects", "Volume of hit sounds and menus", s.effects, (0., 100., 1.), |v| format!("{v:.0}%")),
            row("Hit sounds", "A click for every judged note", toggle(s.hit_sounds)),
        ),
    )
}

fn display() -> Node {
    let s = client().settings;
    group(
        "Display",
        (
            slider_row("Background dim", "Darken the song art while playing", s.dim, (0., 90., 1.), |v| format!("{v:.0}%")),
            row("Hit particles", "Sparks around each hit", toggle(s.particles)),
            row(
                "Language",
                "Menus and judgments",
                flexbox().style(style! { width: 10rem; }).children(
                    select([("English", "English"), ("日本語", "日本語"), ("中文", "中文"), ("Deutsch", "Deutsch")])
                        .value(s.language)
                        .size(ControlSize::Sm),
                ),
            ),
        ),
    )
}

fn account() -> Node {
    let c = client();
    let confirm = signal(false);
    let dialog = overlay_host(
        confirm,
        glass()
            .style(style! {
                width: 22rem;
                max-width: 92vw;
                padding: 1.375rem;
                gap: 0.875rem;
                background: {Brush::Solid(super::hsl(230., 0.25, 0.14, 1.))};
            })
            .box_shadow(mue_macroquad::BoxShadows::elevation(10.))
            .children((
                text("Reset records?").style(style! { font-size: 1.125rem; font-weight: 700; color: {white(0.95)}; }),
                text("Every best score goes back to the demo data. Settings stay.").style(style! {
                    font-size: 0.875rem; line-height: 1.25rem; color: {white(0.65)};
                }),
                hstack().style(style! { width: 100%; gap: 0.5rem; justify-content: flex-end; }).children((
                    button("Cancel").variant(ButtonVariant::Ghost).on_activate(move || confirm.set(false)),
                    button("Reset").palette(Palette::Red).on_activate(move || {
                        c.records.set(starting_records());
                        confirm.set(false);
                        toast("Records reset").status(AlertStatus::Info).duration(Some(2.5)).show();
                    }),
                )),
            )),
    )
    .dismissible(true)
    .on_dismiss(move || confirm.set(false));
    group(
        "Account",
        (
            row(
                "Player name",
                "Shown on the title screen and leaderboards",
                input().model(c.settings.player).size(InputSize::Sm).style(style! { width: 12rem; }),
            ),
            row(
                "Library",
                rstr!("{} songs, {} charts", SONGS.len(), SONGS.len() * 4),
                badge("Up to date").palette(Palette::Green),
            ),
            row(
                "Reset records",
                "Restore the demo scores",
                button("Reset").size(ControlSize::Sm).variant(ButtonVariant::Outline).palette(Palette::Red).on_activate(move || confirm.set(true)),
            ),
            dialog,
        ),
    )
}

pub fn view() -> Node {
    let selected = signal(0usize);
    let nav = vstack()
        .style(style! { width: 12rem; gap: 0.25rem; flex-shrink: 0; })
        .children(
            GROUPS
                .iter()
                .enumerate()
                .map(|(index, (name, icon))| {
                    let active = selected.map(move |selected| selected == index);
                    link_overlay()
                        .style(style! {
                            flex-direction: row;
                            align-items: center;
                            gap: 0.75rem;
                            padding: 0.625rem 0.75rem;
                            border-radius: 0.75rem;
                            color: {white(0.65)};
                            transition: 120ms ease-out;
                            hover { background: {white(0.06)}; }
                            when {active} { background: {white(0.12)}; color: {Brush::Solid(accent())}; }
                        })
                        .on_activate(move || selected.set(index))
                        .children((
                            ico(icon).style(style! { font-size: 1.125rem; }),
                            text(*name).style(style! { font-size: 0.9375rem; font-weight: 600; }),
                        ))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        );
    let content = glass()
        .style(style! { flex: 1; min-width: 18rem; min-height: 0px; padding: 0.5rem 1.25rem; })
        .children(
            pages(
                selected,
                [
                    scroll_area().style(style! { width: 100%; height: 100%; }).children(gameplay()).into_node(),
                    scroll_area().style(style! { width: 100%; height: 100%; }).children(audio()).into_node(),
                    scroll_area().style(style! { width: 100%; height: 100%; }).children(display()).into_node(),
                    scroll_area().style(style! { width: 100%; height: 100%; }).children(account()).into_node(),
                ],
            )
            .page_transition(PagesTransition::SlideVertical)
            .style(style! { width: 100%; height: 100%; }),
        );
    screen_frame()
        .children((
            top_bar("Settings", caption("CHANGES APPLY AT ONCE")),
            hstack()
                .style(style! { flex: 1; min-height: 0px; width: 100%; gap: 1rem; align-items: stretch; })
                .children((nav, content)),
        ))
        .into_node()
}
