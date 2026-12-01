//! The player: name, rating and its trend, totals, and recent plays.
use super::{DIFFICULTIES, SONGS, accent, art, caption, client, glass, line, noise, screen_frame, top_bar, white};
use mue_components::system::Palette;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::polyline,
    paint::{path::StrokeStyle, shader::Brush},
    style::Styleable,
};
use std::rc::Rc;

fn total(label: &'static str, value: impl Into<Prop<Rc<str>>>) -> Node {
    glass()
        .style(style! { flex: 1; min-width: 8rem; padding: 0.875rem 1rem; gap: 0.25rem; })
        .children((caption(label), line(value, 1.5, 750., 0.95)))
        .into_node()
}

/// The rating over the last twenty sessions, ending at today's.
fn trend(rating: f32) -> Vec<(f32, f32)> {
    let points = 20;
    let start = (rating - 2.2).max(0.);
    let values: Vec<f32> = (0..points)
        .map(|i| {
            let t = i as f32 / (points - 1) as f32;
            start + (rating - start) * t.powf(0.7) + (noise(i as u32 * 5) - 0.5) * 0.4 * (1. - t)
        })
        .collect();
    let (low, high) = values.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let span = (high - low).max(0.01);
    values
        .iter()
        .enumerate()
        .map(|(i, v)| (i as f32 / (points - 1) as f32, 0.9 - (v - low) / span * 0.8))
        .collect()
}

pub fn view() -> Node {
    let c = client();
    let name = c.settings.player.map(|name| Rc::<str>::from(name.as_str()));
    let rating = computed(move |_| {
        c.records.track();
        c.rating()
    });
    let counts = computed(move |_| {
        let records = c.records.get_clone();
        {
            let played = records.iter().flatten().flatten().count();
            let full = records.iter().flatten().flatten().filter(|r| r.full_combo).count();
            let perfect = records.iter().flatten().flatten().filter(|r| r.score >= 1_000_000).count();
            (played, full, perfect)
        }
    });
    // Recent plays: every record, newest first.
    let recent = computed(move |_| -> Rc<[(usize, usize, super::Record)]> {
        let records = c.records.get_clone();
        {
            let mut all: Vec<(usize, usize, super::Record)> = records
                .iter()
                .enumerate()
                .flat_map(|(song, charts)| {
                    charts.iter().enumerate().filter_map(move |(d, r)| r.map(|r| (song, d, r)))
                })
                .collect();
            all.sort_by_key(|(_, _, record)| record.played);
            all.truncate(8);
            all.into()
        }
    });
    let header = glass()
        .style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 1.25rem; padding: 1.25rem; })
        .children((
            avatar().name(name).size(AvatarSize::Xl),
            vstack().style(style! { flex: 1; min-width: 12rem; gap: 0.25rem; }).children((
                line(name, 1.75, 750., 0.97),
                hstack().style(style! { gap: 0.5rem; align-items: center; }).children((
                    badge("Level 37").palette(Palette::Orange).variant(BadgeVariant::Solid),
                    badge("Season 4").palette(Palette::Gray),
                )),
                input()
                    .model(c.settings.player)
                    .placeholder("Player name")
                    .size(InputSize::Sm)
                    .style(style! { max-width: 16rem; margin: 0.375rem 0px 0px 0px; }),
            )),
            vstack().style(style! { gap: 0px; align-items: flex-end; }).children((
                caption("RATING"),
                text!("{:.2}", rating.get()).style(style! {
                    font-size: 2.75rem; line-height: 3rem; font-weight: 800; color: {Brush::Solid(accent())};
                }),
            )),
        ));
    let chart = glass()
        .style(style! { width: 100%; padding: 1rem; gap: 0.5rem; })
        .children((
            caption("RATING, LAST 20 SESSIONS"),
            flexbox().style(style! { width: 100%; height: 7rem; position: relative; }).children(
                // Rebuilt when the rating changes: the points are not reactive.
                map_keyed(
                    rating.map(|rating| Rc::<[i32]>::from([(rating * 100.) as i32])),
                    |key| *key,
                    move |key| {
                        polyline(trend(*key as f32 / 100.))
                            .stroke(Brush::Solid(accent()))
                            .stroke_style(StrokeStyle::round(2.5))
                            .style(style! { position: absolute; inset: 0px; })
                    },
                ),
            ),
        ));
    let plays = glass()
        .style(style! { width: 100%; padding: 0.75rem; gap: 0.25rem; })
        .children((
            caption("RECENT").style(style! { padding: 0.25rem 0.5rem; }),
            map_keyed(
                recent,
                |(song, difficulty, record)| (*song, *difficulty, record.score),
                |&(song, difficulty, record)| {
                    hstack()
                        .style(style! { width: 100%; align-items: center; gap: 0.75rem; padding: 0.375rem 0.5rem; })
                        .children((
                            art::thumb(song, 2.5),
                            vstack().style(style! { flex: 1; gap: 0px; min-width: 0px; }).children((
                                line(SONGS[song].title, 0.9375, 600., 0.92),
                                line(
                                    rstr!("{} {} · {} days ago", DIFFICULTIES[difficulty].0, SONGS[song].levels[difficulty], record.played),
                                    0.75,
                                    400.,
                                    0.5,
                                ),
                            )),
                            text(record.grade()).style(style! {
                                font-size: 1.125rem; font-weight: 800; color: {Brush::Solid(accent())}; width: 2.25rem; text-align: center;
                            }),
                            text(rstr!("{:07}", record.score)).style(style! {
                                font-size: 0.875rem; font-family: monospace; color: {white(0.8)};
                            }),
                        ))
                },
            ),
        ));
    screen_frame()
        .children((
            top_bar("Profile", ()),
            scroll_area().style(style! { flex: 1; min-height: 0px; width: 100%; }).children(
                vstack().style(style! { width: 100%; gap: 1rem; max-width: 56rem; }).children((
                    header,
                    hstack().style(style! { width: 100%; gap: 1rem; flex-wrap: wrap; }).children((
                        total("CHARTS PLAYED", rstr!("{}", counts.get().0)),
                        total("FULL COMBOS", rstr!("{}", counts.get().1)),
                        total("PERFECT", rstr!("{}", counts.get().2)),
                        total("THIS SESSION", rstr!("{}", c.plays.get())),
                    )),
                    chart,
                    plays,
                )),
            ),
        ))
        .into_node()
}
