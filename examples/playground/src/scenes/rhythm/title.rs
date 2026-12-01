//! The title screen: the client's name, the player, today's chart, and the
//! main menu.
use super::super::super::icons::ico;
use super::{SONGS, Screen, accent, art, caption, client, glass, line, screen_frame, white};
use super::super::{pop, request};
use mue_components::system::Palette;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::shader::{ColorStop, linear_gradient},
    paint::color::Color,
    style::{Styleable, StyleableExt},
};
use std::rc::Rc;

/// The player's name, level, and rating; opens the profile.
fn player_chip() -> Node {
    let c = client();
    let name = c.settings.player;
    let rating = computed(move |_| {
        c.records.track();
        c.rating()
    });
    link_overlay()
        .style(style! {
            flex-direction: row;
            align-items: center;
            gap: 0.625rem;
            padding: 0.375rem 0.875rem 0.375rem 0.375rem;
            border-radius: 999px;
            background: {white(0.08)};
            transition: 120ms ease-out;
            hover { background: {white(0.14)}; }
        })
        .on_activate(move || c.go(Screen::Profile))
        .children((
            avatar().name(name.map(|name| Rc::<str>::from(name.as_str()))).size(AvatarSize::Sm),
            vstack().style(style! { gap: 0px; }).children((
                line(name.map(|name| Rc::<str>::from(name.as_str())), 0.875, 600., 0.95),
                line(rstr!("Rating {:.2}", rating.get()), 0.6875, 500., 0.6),
            )),
        ))
        .into_node()
}

/// A large menu tile.
fn tile(
    title: &'static str,
    detail: impl Into<Prop<Rc<str>>>,
    icon: &'static str,
    action: impl Fn() + 'static,
) -> Node {
    link_overlay()
        .style(style! {
            flex-direction: row;
            align-items: center;
            gap: 1rem;
            padding: 1rem 1.25rem;
            border-radius: 1rem;
            background: {white(0.06)};
            border-width: 1px;
            border-color: {white(0.1)};
            transition: 150ms ease-out;
            hover { background: {white(0.12)}; transform: translate(0.25rem, 0px); }
            pressed { background: {white(0.16)}; }
        })
        .on_activate(action)
        .children((
            flexbox()
                .style(style! {
                    width: 2.75rem; height: 2.75rem;
                    border-radius: 0.75rem;
                    align-items: center; justify-content: center;
                    background: {white(0.1)};
                    flex-shrink: 0;
                })
                .children(ico(icon).style(style! { font-size: 1.375rem; color: {white(0.95)}; })),
            vstack().style(style! { flex: 1; gap: 0.125rem; min-width: 0px; }).children((
                line(title, 1.125, 650., 0.95),
                line(detail, 0.8125, 400., 0.6),
            )),
            ico("chevron-right").style(style! { font-size: 1.125rem; color: {white(0.45)}; }),
        ))
        .into_node()
}

/// Today's chart: a fixed pick from the library, with a shortcut to it.
fn daily() -> Node {
    let c = client();
    let song = 5;
    glass()
        .style(style! { flex-direction: row; gap: 1rem; padding: 0.875rem; align-items: center; })
        .children((
            art::thumb(song, 4.),
            vstack().style(style! { flex: 1; gap: 0.25rem; min-width: 0px; }).children((
                caption("TODAY'S CHART"),
                line(SONGS[song].title, 1.0625, 650., 0.95),
                line(rstr!("{} · Hard {}", SONGS[song].artist, SONGS[song].levels[2]), 0.8125, 400., 0.6),
            )),
            button("Go")
                .size(mue_components::system::ControlSize::Sm)
                .palette(Palette::Orange)
                .on_activate(move || {
                    c.song.set(song);
                    c.difficulty.set(2);
                    c.go(Screen::Library);
                }),
        ))
        .into_node()
}

pub fn view() -> Node {
    let c = client();
    let wordmark = text("AFTERGLOW").style(style! {
        font-size: 3rem;
        line-height: 3.5rem;
        font-weight: 800;
        letter-spacing: 0.3rem;
        white-space: nowrap;
    })
    .color(linear_gradient(
        (0., 0.),
        (1., 1.),
        [
            ColorStop::new(0., accent()),
            ColorStop::new(1., Color::from_rgba(255, 120, 150, 255)),
        ],
    ));
    let played = computed(move |_| {
        let records = c.records.get_clone();
        records.iter().flatten().filter(|record| record.is_some()).count()
    });
    let brand = vstack()
        .style(style! { flex: 1; min-width: 17rem; gap: 0.5rem; justify-content: center; })
        .children((
            caption("A RHYTHM CLIENT"),
            wordmark,
            text("Fourteen songs, four difficulties each, and a judgment line that never sits still.")
                .style(style! {
                    font-size: 1rem; line-height: 1.5rem; color: {white(0.7)}; max-width: 26rem;
                }),
            hstack().style(style! { gap: 0.5rem; margin: 0.5rem 0px 0px 0px; flex-wrap: wrap; }).children((
                tag(rstr!("{} charts played", played.get())).palette(Palette::Orange),
                tag(rstr!("{} this session", c.plays.get())).palette(Palette::Gray),
            )),
        ));
    let menu = vstack()
        .style(style! { flex: 1; min-width: 17rem; max-width: 30rem; gap: 0.75rem; justify-content: center; })
        .children((
            tile("Play", "Browse the library and pick a chart", "play", move || c.go(Screen::Library)),
            daily(),
            tile("Profile", rstr!("{} · records and rating", c.settings.player.get_clone()), "star", move || {
                c.go(Screen::Profile)
            }),
            tile("Settings", "Offset, speed, audio, and display", "settings", move || c.go(Screen::Settings)),
            tile("Leave", "Back to the playground", "arrow-left", || request(|ctx| pop(ctx, None))),
        ));
    screen_frame()
        .children((
            hstack()
                .style(style! { width: 100%; align-items: center; gap: 0.75rem; flex-shrink: 0; })
                .children((
                    badge("Season 4").palette(Palette::Orange).variant(BadgeVariant::Subtle),
                    flexbox().style(style! { flex: 1; }),
                    player_chip(),
                )),
            scroll_area()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(
                    flexbox()
                        .style(style! {
                            width: 100%;
                            min-height: 100%;
                            flex-direction: row;
                            flex-wrap: wrap;
                            gap: 2rem;
                            align-items: center;
                            padding: 1rem 0px;
                        })
                        .children((brand, menu)),
                ),
        ))
        .into_node()
}
