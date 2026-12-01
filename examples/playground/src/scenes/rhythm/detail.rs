//! One chart in depth: its notes and description, a leaderboard, and the
//! player's own history on it.
use super::{DIFFICULTIES, SONGS, art, caption, client, difficulty_color, glass, line, noise, screen_frame, top_bar, white};
use super::super::{push, request};
use super::play::PlayScene;
use mue_components::system::{ControlSize, Palette};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::node::when;
use mue_macroquad::{
    paint::shader::Brush,
    style::Styleable,
};
use std::rc::Rc;

const PLAYERS: [&str; 12] = [
    "Juno", "Kestrel", "mika_s", "Okapi", "Rin", "Tessellate", "Valk", "wren.", "Yuzu", "Zephyr",
    "Halcyon", "Ivo",
];

/// The leaderboard for a chart: twelve players, scores descending.
fn leaderboard(song: usize, difficulty: usize) -> Vec<(&'static str, u32, f32)> {
    let mut rows: Vec<(&'static str, u32, f32)> = PLAYERS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let seed = (song * 97 + difficulty * 13 + i) as u32;
            let quality = noise(seed).powf(0.3);
            (*name, (880_000. + quality * 120_000.) as u32, 92. + quality * 8.)
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.1));
    rows
}

fn stat(label: &'static str, value: impl Into<Prop<Rc<str>>>) -> Node {
    vstack()
        .style(style! { flex: 1; min-width: 6rem; gap: 0.125rem; })
        .children((caption(label), line(value, 1.25, 700., 0.95)))
        .into_node()
}

fn overview() -> Node {
    let c = client();
    let chart = computed(move |_| (c.song.get(), c.difficulty.get()));
    let notes = chart.map(|(song, difficulty)| {
        let song = &SONGS[song];
        let per_second = 1.2 + song.levels[difficulty] as f32 * 0.42;
        (song.length as f32 * per_second) as u32
    });
    let description = c.song.map(|song| {
        let song = &SONGS[song];
        Rc::<str>::from(format!(
            "{} wrote this one at {} beats per minute. The chart by {} leans on {} and saves its hardest \
             stretch for the last thirty seconds, where the judgment line starts to turn.",
            song.artist,
            song.bpm,
            song.charter,
            if song.bpm > 160 { "fast streams and flicks" } else { "holds and syncopated taps" },
        ))
    });
    vstack()
        .style(style! { width: 100%; gap: 1rem; padding: 0.75rem 0px; })
        .children((
            hstack().style(style! { width: 100%; gap: 1rem; flex-wrap: wrap; }).children((
                stat("NOTES", rstr!("{notes}")),
                stat("LEVEL", rstr!("{}", SONGS[chart.get().0].levels[chart.get().1])),
                stat("BPM", rstr!("{}", SONGS[chart.get().0].bpm)),
                stat("CHARTER", rstr!("{}", SONGS[chart.get().0].charter)),
            )),
            text(description).style(style! { font-size: 0.9375rem; line-height: 1.5rem; color: {white(0.75)}; }),
            hstack().style(style! { gap: 0.5rem; flex-wrap: wrap; }).children((
                tag("Holds").palette(Palette::Cyan),
                tag("Flicks").palette(Palette::Pink),
                tag("Moving line").palette(Palette::Purple),
                when(c.song.map(|song| SONGS[song].bpm > 160), || tag("Speed").palette(Palette::Red)),
            )),
        ))
        .into_node()
}

fn ranking() -> Node {
    let c = client();
    let rows = computed(move |_| -> Rc<[(usize, &'static str, u32, f32)]> {
        leaderboard(c.song.get(), c.difficulty.get())
            .into_iter()
            .enumerate()
            .map(|(rank, (name, score, accuracy))| (rank, name, score, accuracy))
            .collect()
    });
    let medal = |rank: usize| match rank {
        0 => Brush::Solid(super::hsl(45., 0.9, 0.6, 1.)),
        1 => Brush::Solid(super::hsl(210., 0.15, 0.78, 1.)),
        2 => Brush::Solid(super::hsl(25., 0.6, 0.55, 1.)),
        _ => white(0.45),
    };
    vstack()
        .style(style! { width: 100%; gap: 0.25rem; padding: 0.5rem 0px; })
        .children(map_keyed(
            rows,
            // Rows are rebuilt when the chart changes.
            |row| (row.0, row.1, row.2),
            move |&(rank, name, score, accuracy)| {
                hstack()
                    .style(style! {
                        width: 100%;
                        align-items: center;
                        gap: 0.75rem;
                        padding: 0.5rem 0.75rem;
                        border-radius: 0.625rem;
                        hover { background: {white(0.05)}; }
                    })
                    .children((
                        text(rstr!("{}", rank + 1)).style(style! {
                            width: 1.75rem; font-size: 1rem; font-weight: 800; color: {medal(rank)}; text-align: center;
                        }),
                        avatar().name(name).size(AvatarSize::Xs),
                        flexbox().style(style! { flex: 1; min-width: 0px; }).children(line(name, 0.9375, 550., 0.9)),
                        text(rstr!("{accuracy:.2}%")).style(style! { font-size: 0.8125rem; color: {white(0.55)}; }),
                        text(rstr!("{score:07}")).style(style! {
                            font-size: 0.9375rem; font-weight: 700; font-family: monospace; color: {white(0.92)};
                        }),
                    ))
            },
        ))
        .into_node()
}

fn history() -> Node {
    let c = client();
    // The best record per difficulty of this song.
    let rows = computed(move |_| -> Rc<[(usize, Option<super::Record>)]> {
        let song = c.song.get();
        c.records.get_clone()[song].iter().copied().enumerate().collect()
    });
    vstack()
        .style(style! { width: 100%; gap: 0.5rem; padding: 0.75rem 0px; })
        .children(map_keyed(
            rows,
            |row| (row.0, row.1.map(|record| record.score)),
            |&(difficulty, record)| {
                let color = difficulty_color(difficulty);
                let fill = record.map_or(0., |record| record.accuracy);
                hstack()
                    .style(style! { width: 100%; align-items: center; gap: 0.75rem; })
                    .children((
                        text(DIFFICULTIES[difficulty].0).style(style! {
                            width: 4.5rem; font-size: 0.8125rem; font-weight: 650; color: {Brush::Solid(color)};
                        }),
                        progress()
                            .value(fill)
                            .min(60.)
                            .max(100.)
                            .size(ControlSize::Sm)
                            .palette(Palette::Orange)
                            .style(style! { flex: 1; }),
                        text(match record {
                            Some(record) => Rc::<str>::from(format!("{} · {:07}", record.grade(), record.score)),
                            None => Rc::from("not played"),
                        })
                        .style(style! {
                            width: 8.5rem; text-align: right; font-size: 0.8125rem;
                            font-family: monospace; color: {white(0.75)};
                        }),
                    ))
            },
        ))
        .into_node()
}

pub fn view() -> Node {
    let c = client();
    let difficulty = c.difficulty.map(|d| Rc::<str>::from(DIFFICULTIES[d].0));
    let title = c.song.map(|song| Rc::<str>::from(SONGS[song].title));
    screen_frame()
        .children((
            top_bar(
                "Chart",
                button("Play")
                    .palette(Palette::Orange)
                    .size(ControlSize::Sm)
                    .on_activate(|| request(|ctx| push(ctx, PlayScene::new()))),
            ),
            scroll_area().style(style! { flex: 1; min-height: 0px; width: 100%; }).children(
                flexbox()
                    .style(style! { width: 100%; flex-direction: row; flex-wrap: wrap; gap: 1.25rem; align-items: flex-start; })
                    .children((
                        vstack().style(style! { width: 13rem; gap: 0.75rem; }).children((
                            art::cover(c.song),
                            line(title, 1.125, 700., 0.95),
                            line(difficulty, 0.875, 500., 0.6),
                        )),
                        glass()
                            .style(style! { flex: 1; min-width: 18rem; padding: 0.5rem 1rem 1rem 1rem; })
                            .children(
                                tabs().palette(Palette::Orange).children((
                                    tab_list().children((tab("Overview"), tab("Leaderboard"), tab("History"))),
                                    tab_panels().children((
                                        tab_panel().children(overview()),
                                        tab_panel().children(ranking()),
                                        tab_panel().children(history()),
                                    )),
                                )),
                            ),
                    )),
            ),
        ))
        .into_node()
}
