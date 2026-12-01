//! The song library: search, filter, and sort on the left, the selected
//! song's cover, difficulties, and best record on the right.
use super::super::super::icons::ico;
use super::super::{push, request};
use super::{
    DIFFICULTIES, Filter, SONGS, Screen, Sort, accent, art, caption, client, difficulty_color,
    glass, line, play::PlayScene, screen_frame, top_bar, white,
};
use mue_components::system::{ControlSize, Palette};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::node::when;
use mue_macroquad::{
    paint::shader::Brush,
    style::{Styleable, StyleableExt},
};
use std::rc::Rc;

/// The songs shown, in order, after the search, filter, and sort.
fn visible() -> ReadSignal<Rc<[usize]>> {
    let c = client();
    computed(move |_| {
        let query = c.query.get_clone().to_lowercase();
        let filter = c.filter.get();
        let sort = c.sort.get();
        let difficulty = c.difficulty.get();
        let favourites = c.favourites.get_clone();
        let records = c.records.get_clone();
        let mut songs: Vec<usize> = (0..SONGS.len())
            .filter(|&i| {
                let song = &SONGS[i];
                let matches = query.is_empty()
                    || song.title.to_lowercase().contains(&query)
                    || song.artist.to_lowercase().contains(&query);
                matches
                    && match filter {
                        Filter::All => true,
                        Filter::Favourites => favourites[i],
                        Filter::New => song.new,
                        Filter::Unplayed => records[i].iter().all(Option::is_none),
                    }
            })
            .collect();
        songs.sort_by(|&a, &b| {
            let (a, b) = (&SONGS[a], &SONGS[b]);
            match sort {
                Sort::Title => a.title.cmp(b.title),
                Sort::Artist => a.artist.cmp(b.artist).then(a.title.cmp(b.title)),
                Sort::Level => a.levels[difficulty].cmp(&b.levels[difficulty]).then(a.title.cmp(b.title)),
                Sort::Bpm => a.bpm.cmp(&b.bpm),
            }
        });
        songs.into()
    })
}

/// One row of the list.
fn row(index: usize) -> Node {
    let c = client();
    let song = &SONGS[index];
    let selected = c.song.map(move |song| song == index);
    let favourite = c.favourites.map(move |favourites| favourites[index]);
    let level = c.difficulty.map(move |difficulty| SONGS[index].levels[difficulty]);
    let level_color = c.difficulty.map(|difficulty| Brush::Solid(difficulty_color(difficulty)));
    link_overlay()
        .style(style! {
            flex-direction: row;
            align-items: center;
            gap: 0.75rem;
            padding: 0.5rem 0.75rem 0.5rem 0.5rem;
            border-radius: 0.75rem;
            border-width: 1px;
            border-color: {white(0.)};
            transition: 140ms ease-out;
            hover { background: {white(0.06)}; }
            when {selected} {
                background: {white(0.12)};
                border-color: {white(0.18)};
            }
        })
        .on_activate(move || c.song.set(index))
        .children((
            art::thumb(index, 3.),
            vstack().style(style! { flex: 1; gap: 0.125rem; min-width: 0px; }).children((
                hstack().style(style! { gap: 0.375rem; align-items: center; min-width: 0px; }).children((
                    line(song.title, 0.9375, 600., 0.95),
                    when(favourite, || {
                        ico("heart").style(style! { font-size: 0.75rem; color: {Brush::Solid(super::hsl(350., 0.8, 0.65, 1.))}; flex-shrink: 0; })
                    }),
                    when(song.new, || badge("New").palette(Palette::Orange).variant(BadgeVariant::Solid)),
                )),
                line(song.artist, 0.8125, 400., 0.55),
            )),
            text(rstr!("{level}")).style(style! {
                font-size: 1.125rem;
                font-weight: 700;
                color: {level_color};
                flex-shrink: 0;
            }),
        ))
        .into_node()
}

/// Search, filters, sort, and the list.
fn browser() -> Node {
    let c = client();
    let songs = visible();
    let count = songs.map(|songs| songs.len());
    let search = input()
        .model(c.query)
        .placeholder("Search titles and artists")
        .size(InputSize::Sm);
    let filters = super::super::super::controls::picker(
        vec![
            ("All", Filter::All),
            ("Liked", Filter::Favourites),
            ("New", Filter::New),
            ("Unplayed", Filter::Unplayed),
        ],
        c.filter,
    );
    let sort = select([
        ("Title", Sort::Title),
        ("Artist", Sort::Artist),
        ("Level", Sort::Level),
        ("BPM", Sort::Bpm),
    ])
    .value(c.sort)
    .size(ControlSize::Sm);
    glass()
        .style(style! {
            flex: 4;
            min-width: 18rem;
            min-height: 0px;
            padding: 0.75rem;
            gap: 0.625rem;
        })
        .children((
            search,
            filters,
            hstack()
                .style(style! { width: 100%; align-items: center; gap: 0.5rem; })
                .children((
                    caption(rstr!("{count} SONGS")).style(style! { flex: 1; }),
                    text("Sort").style(style! { font-size: 0.8125rem; color: {white(0.55)}; }),
                    flexbox().style(style! { width: 7.5rem; }).children(sort),
                )),
            scroll_area()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(
                    vstack()
                        .style(style! { width: 100%; gap: 0.25rem; padding: 0px 0.25rem 0px 0px; })
                        .children((
                            map_keyed(songs, |index| *index, |index| row(*index)),
                            when(count.map(|count| count == 0), || {
                                text("No songs match.").style(style! {
                                    padding: 2rem 0px; width: 100%; text-align: center;
                                    font-size: 0.9375rem; color: {white(0.5)};
                                })
                            }),
                        )),
                ),
        ))
        .into_node()
}

/// The four difficulty chips for the selected song.
fn difficulties() -> Node {
    let c = client();
    let chip = |difficulty: usize| {
        let selected = c.difficulty.map(move |d| d == difficulty);
        let level = c.song.map(move |song| SONGS[song].levels[difficulty]);
        let color = difficulty_color(difficulty);
        link_overlay()
            .style(style! {
                flex: 1;
                min-width: 4.5rem;
                padding: 0.5rem 0.25rem;
                gap: 0px;
                align-items: center;
                border-radius: 0.75rem;
                border-width: 1px;
                border-color: {white(0.12)};
                transition: 140ms ease-out;
                hover { background: {white(0.06)}; }
                when {selected} {
                    background: {Brush::Solid(mue_components::system::with_alpha(color, 0.22))};
                    border-color: {Brush::Solid(color)};
                }
            })
            .on_activate(move || c.difficulty.set(difficulty))
            .children((
                text(DIFFICULTIES[difficulty].0).style(style! {
                    font-size: 0.6875rem; line-height: 1rem; font-weight: 600;
                    letter-spacing: 0.06rem; color: {Brush::Solid(color)};
                }),
                text(rstr!("{level}")).style(style! {
                    font-size: 1.375rem; line-height: 1.75rem; font-weight: 800; color: {white(0.95)};
                }),
            ))
    };
    hstack()
        .style(style! { width: 100%; gap: 0.5rem; flex-wrap: wrap; })
        .children((chip(0), chip(1), chip(2), chip(3)))
        .into_node()
}

/// The selected chart's best play, or a prompt to play it.
fn best() -> Node {
    let c = client();
    let record = computed(move |_| {
        c.records.track();
        c.record(c.song.get(), c.difficulty.get())
    });
    let played = record.map(|record| record.is_some());
    let score = record.map(|record| record.map_or(0, |record| record.score));
    let grade = record.map(|record| record.map_or("–", |record| record.grade()));
    let accuracy = record.map(|record| record.map_or(0., |record| record.accuracy));
    let full_combo = record.map(|record| record.is_some_and(|record| record.full_combo));
    let days = record.map(|record| record.map_or(0, |record| record.played));
    glass()
        .style(style! { flex-direction: row; align-items: center; gap: 1rem; padding: 0.875rem 1rem; })
        .children((
            text(rstr!("{grade}")).style(style! {
                font-size: 2.25rem; line-height: 2.5rem; font-weight: 800;
                color: {Brush::Solid(accent())}; min-width: 3rem; text-align: center;
            }),
            vstack().style(style! { flex: 1; gap: 0.125rem; min-width: 0px; }).children((
                caption("BEST"),
                when(played, move || {
                    hstack().style(style! { gap: 0.625rem; align-items: baseline; flex-wrap: wrap; }).children((
                        text!("{:07}", score.get()).style(style! {
                            font-size: 1.5rem; line-height: 1.875rem; font-weight: 700;
                            font-family: monospace; color: {white(0.95)};
                        }),
                        text!("{:.2}%", accuracy.get()).style(style! {
                            font-size: 0.875rem; color: {white(0.65)};
                        }),
                    ))
                }),
                when(played.map(|played| !played), || {
                    text("Not played yet").style(style! { font-size: 1rem; line-height: 1.875rem; color: {white(0.55)}; })
                }),
                when(played, move || line(rstr!("{} days ago", days.get()), 0.75, 400., 0.45)),
            )),
            when(full_combo, || tag("Full combo").palette(Palette::Yellow)),
        ))
        .into_node()
}

/// The selected song's cover and details.
fn details() -> Node {
    let c = client();
    let title = c.song.map(|song| Rc::<str>::from(SONGS[song].title));
    let artist = c.song.map(|song| Rc::<str>::from(SONGS[song].artist));
    let facts = c.song.map(|song| {
        let song = &SONGS[song];
        Rc::<str>::from(format!(
            "{} BPM · {}:{:02} · charted by {}",
            song.bpm,
            song.length / 60,
            song.length % 60,
            song.charter
        ))
    });
    let favourite = computed(move |_| c.favourites.get_clone()[c.song.get()]);
    flexbox()
        .style(style! {
            flex: 5;
            min-width: 18rem;
            min-height: 0px;
        })
        .children(
            scroll_area().style(style! { width: 100%; height: 100%; }).children(
                flexbox()
                    .style(style! {
                        width: 100%;
                        flex-direction: row;
                        flex-wrap: wrap;
                        gap: 1rem;
                        align-items: flex-start;
                    })
                    .children((
                        flexbox()
                            .style(style! { flex: 2; min-width: 8rem; max-width: 13rem; })
                            .children(art::cover(c.song)),
                        vstack()
                            .style(style! { flex: 3; min-width: 14rem; gap: 0.75rem; })
                            .children((
                                vstack().style(style! { gap: 0.125rem; width: 100%; }).children((
                                    text(title).style(style! {
                                        font-size: 1.75rem; line-height: 2.125rem; font-weight: 750; color: {white(0.97)};
                                    }),
                                    line(artist, 1., 500., 0.7),
                                    line(facts, 0.8125, 400., 0.5),
                                )),
                                difficulties(),
                                best(),
                                hstack()
                                    .style(style! { width: 100%; gap: 0.5rem; flex-wrap: wrap; })
                                    .children((
                                        icon_button(ico("heart"))
                                            .variant(ButtonVariant::Ghost)
                                            .style(style! {
                                                color: {white(0.6)};
                                                when {favourite} { color: {Brush::Solid(super::hsl(350., 0.8, 0.65, 1.))}; }
                                            })
                                            .on_activate(move || {
                                                let song = c.song.get_untracked();
                                                c.favourites.update(|f| f[song] = !f[song]);
                                            }),
                                        button("Details")
                                            .variant(ButtonVariant::Outline)
                                            .on_activate(move || c.go(Screen::Detail)),
                                        flexbox().style(style! { flex: 1; }),
                                        button("Start")
                                            .palette(Palette::Orange)
                                            .size(ControlSize::Lg)
                                            .style(style! { min-width: 8rem; })
                                            .on_activate(|| request(|ctx| push(ctx, PlayScene::new()))),
                                    )),
                            )),
                    )),
            ),
        )
        .into_node()
}

pub fn view() -> Node {
    let c = client();
    screen_frame()
        .children((
            top_bar(
                "Library",
                (
                    text(rstr!("Speed {:.1}", c.settings.speed.get())).style(style! {
                        font-size: 0.8125rem; color: {white(0.55)};
                    }),
                    icon_button(ico("settings"))
                        .variant(ButtonVariant::Ghost)
                        .on_activate(move || c.go(Screen::Settings)),
                ),
            ),
            flexbox()
                .style(style! {
                    flex: 1;
                    min-height: 0px;
                    width: 100%;
                    flex-direction: row;
                    gap: 1rem;
                })
                .children((browser(), details())),
        ))
        .into_node()
}
