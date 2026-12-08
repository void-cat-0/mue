//! Playing a chart, without gameplay: Phira's loading screen, then sliders
//! that set how the play went (kept to what a play can be), then Phira's
//! results screen. Nothing is uploaded; a better rated play becomes your
//! best for this session. Practice plays the same way, unrated.
//!
//! Each finished play keeps a replay (see [`super::replay`]). Watching one
//! plays it back: the judgments and the score count up as it goes, a tap
//! pauses it and shows a bar to seek with, and it ends on the same results
//! screen, where Retry watches it again.
//!
//! The results follow Phira's ending screen over a soft, blurred copy of
//! the art: the illustration is revealed through a sector that turns about
//! a point below the window's left edge, each digit of the score rolls into
//! place (the leftmost last, as Phira's do), the grade pops in, and the
//! judgments, max combo, and RKS change sit on a slope (1.9 down for 0.4
//! across).
use super::data::{self, Chart, Grade, Record, judgment_color, play_rks};
use super::replay::{self, Replay};
use super::i18n::{d, t};
use super::widgets::{avatar, blurred_cover, card, cover, icon, icon_button, level_pill, panel, range_slider, rank_badge};
use super::{animate_for, bold, chosen_text, cubic_out, digits, dim, glyph, icons, label, now, paper, progress};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    math::Vector,
    paint::{
        clip::Sector,
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Styleable, StyleableExt, Transform, TransformOp, percent, px, values::Display},
};
use std::rc::Rc;

const LOADING: f32 = 1.8;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Loading,
    Playing,
    Results,
}

#[derive(Clone, PartialEq)]
struct Play {
    chart: Rc<Chart>,
    phase: Phase,
    /// When the phase began.
    at: f32,
    notes: u32,
    /// Whether the play counts (no Autoplay or No Shader, not practice).
    rated: bool,
    practice: bool,
    /// A multiplayer room's game: no Retry, and the results close into the
    /// room's chart card ([`ROOM_CARD`]).
    room: bool,
    /// The replay being watched, if this is one.
    replay: Option<Replay>,
}

mue::core::local! {
    static PLAY: Signal<Option<Play>> = Scope::null().run(|| signal(None));
    /// The finished play and the best before it.
    static RESULT: Signal<Option<(Record, Option<Record>)>> = Scope::null().run(|| signal(None));
}

fn play() -> Signal<Option<Play>> {
    PLAY.with(|p| *p)
}

fn result() -> Signal<Option<(Record, Option<Record>)>> {
    RESULT.with(|r| *r)
}

mue::core::local! {
    /// The replay the finished play kept, for the results' Replay button.
    static KEPT: Signal<Option<Replay>> = Scope::null().run(|| signal(None));
}

fn kept() -> Signal<Option<Replay>> {
    KEPT.with(|k| *k)
}

mue::core::local! {
    /// When the results screen began leaving (Proceed), if it is.
    static LEAVING: Signal<Option<f32>> = Scope::null().run(|| signal(None));
}

fn leaving() -> Signal<Option<f32>> {
    LEAVING.with(|l| *l)
}

const LEAVE_TIME: f32 = 0.5;

/// Close the results screen: it fades out over the song screen, which
/// shows again beneath it, then the play ends.
fn leave_results() {
    if leaving().get_untracked().is_some() {
        return;
    }
    leaving().set(Some(now()));
    animate_for(LEAVE_TIME + 0.1);
}

fn enter(phase: Phase) {
    play().update(|p| {
        if let Some(p) = p {
            p.phase = phase;
            p.at = now();
        }
    });
    animate_for(3.2);
}

mue::core::local! {
    /// The room's chart card, where a room game's results close into.
    static ROOM_CARD: std::cell::Cell<Option<mue_macroquad::node::NodeHandle>> = const { std::cell::Cell::new(None) };
}

fn begin(chart: Rc<Chart>, practice: bool, room: bool, replay: Option<Replay>) {
    let notes = super::song::notes(&chart);
    let mods = super::song::mods().get_untracked();
    let rated = replay.is_none() && !practice && !super::song::UNRANKED.iter().any(|&k| mods[k]);
    leaving().set(None);
    result().set(None);
    kept().set(None);
    play().set(Some(Play { chart, phase: Phase::Loading, at: now(), notes, rated, practice, room, replay }));
    animate_for(LOADING + 0.5);
}

/// Forget a play a previous visit left open.
pub fn reset() {
    play().set(None);
    result().set(None);
    leaving().set(None);
    kept().set(None);
}

/// Play `chart`: the loading screen first.
pub fn start(chart: Rc<Chart>) {
    begin(chart, false, false, None);
}

/// Play `chart` as a multiplayer room's game; the results close into
/// `card`.
pub fn start_in_room(chart: Rc<Chart>, card: mue_macroquad::node::NodeHandle) {
    ROOM_CARD.set(Some(card));
    begin(chart, false, true, None);
}

/// Practice `chart`: the same, unrated.
pub fn start_practice(chart: Rc<Chart>) {
    begin(chart, true, false, None);
}

/// Watch `replay` of `chart`: the loading screen, then the replay.
pub fn watch_replay(chart: Rc<Chart>, replay: Replay) {
    begin(chart, false, false, Some(replay));
}

/// Whether a play (its loading, play, or results screen) is open.
pub fn active() -> bool {
    play().get_clone_untracked().is_some()
}

/// The result of the last play finished since it started (none if it was
/// left before Finish).
pub fn last_record() -> Option<Record> {
    result().get_clone_untracked().map(|(record, _)| record)
}

/// Whether the loading, play, or results screen covers the whole window
/// (it has faded in). What lies below need not be drawn then.
pub fn covering() -> ReadSignal<bool> {
    let state = play();
    let leaving = leaving();
    computed(move |_| leaving.get().is_none() && state.get_clone().is_some_and(|p| progress(p.at, 0.35) >= 1.))
}

/// Back: leave the play, or the results as Proceed does (shrinking into
/// your best's card). False when nothing is open.
pub fn back() -> bool {
    match play().get_clone_untracked() {
        None => false,
        Some(p) if p.phase == Phase::Results => {
            leave_results();
            true
        }
        Some(_) => {
            play().set(None);
            true
        }
    }
}

/// Who played: you, or an imported replay's player.
fn player(p: &Play) -> (Prop<Rc<str>>, Option<Rc<str>>, Option<f32>) {
    match p.replay.as_ref().and_then(|r| r.player.clone()) {
        Some(name) => (Prop::Static(name), None, None),
        None => me(),
    }
}

fn me() -> (Prop<Rc<str>>, Option<Rc<str>>, Option<f32>) {
    match data::store().me.get_clone_untracked() {
        Some(me) => (Prop::Static(me.name.as_str().into()), me.avatar.as_deref().map(Rc::from), Some(me.rks)),
        None => (t("song", "guest"), None, None),
    }
}

/// Phira's loading screen: the art, the chart's card with its name and
/// level, and your avatar and name, with a bar filling along the bottom.
fn loading(p: &Play) -> Node {
    let chart = p.chart.clone();
    let start = p.at;
    let fill = computed(move |_| progress(start, LOADING));
    let shown = computed(move |_| cubic_out(progress(start, 0.5)));
    let (name, picture, rks) = player(p);
    let tag = if p.replay.is_some() {
        Some(d("replay-tag"))
    } else if p.practice {
        Some(t("song", "exercise"))
    } else {
        None
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            blurred_cover(&chart, 0.5),
            // The chart's card, rising in.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: flex-end; })
                .style(style! { left: 56px; right: 56px; bottom: 78px; gap: 22px; })
                .opacity(shown)
                .transform_list(shown.map(|p| Transform(vec![TransformOp::Translate(px(0.), px(28. * (1. - p)))])))
                .children((
                    flexbox()
                        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 7px; box-shadow: 0px 8px 30px rgba(0, 0, 0, 0.6); width: 403px; height: 227px; })
                        .children(cover(&chart, true)),
                    flexbox()
                        .style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 8px; })
                        .children((
                            flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children((
                                level_pill(&chart, 22., true),
                                match tag {
                                    Some(tag) => flexbox()
                                        .style(style! { align-items: center; border-radius: 999px; })
                                        .style(style! { padding: 0px 9px; height: 22px; })
                                        .background(paper(0.16))
                                        .children(label(tag, 18.))
                                        .into_node(),
                                    None => flexbox().into_node(),
                                },
                            )),
                            bold(chart.name.clone(), 58.).style(style! { text-overflow: ellipsis; max-width: 100%; }),
                            label(Rc::<str>::from(format!("{}  ·  {}", chart.composer, chart.charter)), 22.)
                                .color(paper(0.7))
                                .style(style! { text-overflow: ellipsis; max-width: 100%; }),
                        )),
                )),
            // You: a plain avatar, your name, and RKS.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { right: 28px; top: 28px; gap: 9px; padding: 6px 6px 6px 17px; })
                .background(dim(0.45))
                .opacity(shown)
                .children((
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).children((
                        label(name, 23.),
                        label(Rc::<str>::from(rks.map_or(String::new(), |r| format!("RKS {r:.2}"))), 17.).color(paper(0.6)),
                    )),
                    avatar(picture, 28.),
                )),
            flexbox()
                .style(style! { position: absolute; left: 0px; bottom: 0px; height: 3px; })
                .width(fill.map(|f| percent(cubic_out(f) * 100.)))
                .background(paper(0.85)),
        ))
        .into_node()
}

/// The sliders that set how the play went, and a live preview.
fn playing(p: &Play) -> Node {
    if let Some(replay) = &p.replay {
        return watching(p, replay.clone());
    }
    let chart = p.chart.clone();
    let notes = p.notes as f32;
    let good = signal(0_f32);
    let bad = signal(0_f32);
    let miss = signal(0_f32);
    let combo = signal(notes);
    let error = signal(18_f32);
    // Every count leaves room for the others; Perfect takes the rest.
    let room = move |others: [Signal<f32>; 2]| computed(move |_| (notes - others[0].get() - others[1].get()).max(0.));
    let good_max = room([bad, miss]);
    let bad_max = room([good, miss]);
    let miss_max = room([good, bad]);
    // The longest combo: every bad or miss breaks it, so the notes between
    // breaks bound it below; with none, it is every note.
    let breaks = computed(move |_| bad.get() + miss.get());
    let combo_max = computed(move |_| (notes - breaks.get()).max(0.));
    let combo_min = computed(move |_| ((notes - breaks.get()) / (breaks.get() + 1.)).ceil().max(0.));
    watch(combo_max, move |_| {
        let (lo, hi) = (combo_min.get_untracked(), combo_max.get_untracked());
        combo.set(combo.get_untracked().clamp(lo, hi.max(lo)));
    });
    let record = computed(move |_| {
        let n = notes as u32;
        let (g, b, m) = (good.get() as u32, bad.get() as u32, miss.get() as u32);
        let perfect = n.saturating_sub(g + b + m);
        let max_combo = combo.get() as u32;
        Record {
            chart: 0,
            score: data::score(perfect, g, n, max_combo),
            accuracy: data::accuracy(perfect, g, n),
            perfect,
            good: g,
            bad: b,
            miss: m,
            speed: 1.,
            max_combo,
            full_combo: b + m == 0,
            std: Some(error.get() / 1000.),
            ..Default::default()
        }
    });
    let dot = |color: Option<Color>| {
        flexbox()
            .style(style! { border-radius: 999px; flex-shrink: 0; width: 8px; height: 8px; })
            .background(Brush::Solid(color.unwrap_or(Color::TRANSPARENT)))
            .into_node()
    };
    let row = |name: Prop<Rc<str>>, color: Option<Color>, value: Signal<f32>, min: Prop<f32>, max: Prop<f32>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 13px; })
            .children((
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; width: 123px; }).children((dot(color), label(name, 21.))),
                range_slider(value, min, max, 1.),
                bold(value.map(|v| Rc::<str>::from(format!("{}", v as u32))), 22.)
                    .style(style! { text-align: right; width: 56px; }),
            ))
            .into_node()
    };
    let perfect = record.map(|r| Rc::<str>::from(r.perfect.to_string()));
    let finish_chart = chart.clone();
    let rated = p.rated;
    // Practice and a room's game keep no replay.
    let keeps = !p.practice && !p.room;
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            blurred_cover(&chart, 0.62),
            // The chart, top left, and Quit.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; })
                .style(style! { left: 34px; top: 28px; gap: 11px; })
                .children((
                    icon_button("close", 45., || {
                        play().set(None);
                    }),
                    flexbox().style(style! { flex-direction: column; gap: 2px; }).children((
                        bold(chart.name.clone(), 31.),
                        level_pill(&chart, 17., true),
                    )),
                )),
            // The sliders.
            panel()
                .style(style! { position: absolute; })
                .style(style! { left: 34px; top: 123px; width: 560px; gap: 10px; padding: 15px 17px; })
                .children((
                    flexbox().style(style! { flex-direction: row; align-items: center; gap: 13px; }).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; width: 123px; }).children((
                            dot(Some(judgment_color(0))),
                            label("Perfect", 21.),
                        )),
                        flexbox().style(style! { flex: 1; }),
                        digits(perfect, 22.).style(style! { text-align: right; width: 56px; }),
                    )),
                    row(Prop::Static("Good".into()), Some(judgment_color(1)), good, Prop::Static(0.), good_max.into()),
                    row(Prop::Static("Bad".into()), Some(judgment_color(2)), bad, Prop::Static(0.), bad_max.into()),
                    row(Prop::Static("Miss".into()), Some(judgment_color(3)), miss, Prop::Static(0.), miss_max.into()),
                    flexbox().height(1.).style(style! { width: 100%; }).background(paper(0.08)),
                    row(t("ending", "max-combo"), None, combo, combo_min.into(), combo_max.into()),
                    row(t("ending", "error"), None, error, Prop::Static(4.), Prop::Static(80.)),
                )),
            // The live result.
            flexbox()
                .style(style! { position: absolute; flex-direction: column; align-items: flex-end; })
                .style(style! { right: 45px; top: 123px; gap: 7px; })
                .children(keyed(record, move |r| {
                    flexbox()
                        .style(style! { flex-direction: column; align-items: flex-end; gap: 7px; })
                        .children((
                            rank_badge(r.grade(), 112.),
                            digits(Rc::<str>::from(format!("{:07}", r.score)), 45.),
                            label(Rc::<str>::from(format!("{:.2}%", r.accuracy * 100.)), 27.).color(paper(0.8)),
                            super::song::clear_chip(r, 21.),
                        ))
                        .into_node()
                })),
            // Finish.
            card()
                .style(style! {
                    position: absolute; flex-direction: row; align-items: center; justify-content: center;
                    border-radius: 999px; background: {paper(1.)};
                })
                .style(style! { right: 45px; bottom: 45px; gap: 8px; padding: 0px 28px; })
                .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
                .height(56.)
                .on_activate(move || {
                    let mut record = record.get_clone_untracked();
                    record.chart = finish_chart.id;
                    record.time = format!("{}T00:00:00Z", data::today());
                    record.best = true;
                    let before = data::best(finish_chart.id);
                    // The chart's earlier replays come from its best,
                    // before this play can replace it.
                    if keeps {
                        replay::seed(&finish_chart);
                    }
                    if rated {
                        data::offer_best(record.clone());
                        data::played(finish_chart.clone(), record.clone());
                    }
                    if keeps {
                        kept().set(Some(replay::keep(record.clone())));
                    }
                    result().set(Some((record, before)));
                    enter(Phase::Results);
                })
                .children((icon("check", 22., chosen_text()), bold(d("finish"), 27.).color(chosen_text()))),
        ))
        .into_node()
}

/// How long a pause's bar takes to show or hide.
const BAR_TIME: f32 = 0.24;

/// A replay playing back: the art, the chart and whose replay it is, the
/// judgments and the score counting up as it goes, and a thin progress line
/// along the top. A tap pauses it: the bar to seek with and Resume rise
/// from the bottom. It ends on the results screen.
fn watching(p: &Play, replay: Replay) -> Node {
    let chart = p.chart.clone();
    let length = replay::length(&chart);
    let record = replay.record.clone();
    // Where it was when it last started or stopped (s), when (clock), and
    // whether it is playing.
    let clock = signal((now(), 0_f32, true));
    animate_for(length + 0.2);
    let position = computed(move |_| {
        let (at, from, playing) = clock.get();
        if playing {
            let rest = (length - from).max(0.);
            from + progress(at, rest) * rest
        } else {
            from
        }
    });
    let paused = clock.map(|(_, _, playing)| !playing);
    // When it last paused or resumed, for the bar's slide.
    let toggled = signal(-10_f32);
    let set_playing = move |playing: bool| {
        let from = position.get_untracked().min(length);
        // Resuming at the end starts over.
        let from = if playing && from >= length - 0.05 { 0. } else { from };
        clock.set((now(), from, playing));
        toggled.set(now());
        animate_for(if playing { length - from + 0.2 } else { BAR_TIME + 0.05 });
    };
    // The seek bar's value: set when paused, and moving it seeks.
    let seek = signal(0_f32);
    watch(paused, move |paused| {
        if paused.get() {
            seek.set(position.get_untracked());
        }
    });
    watch(*seek, move |seek| {
        let to = seek.get();
        let (at, from, playing) = clock.get_untracked();
        if !playing && (to - from).abs() > 1e-3 {
            clock.set((at, to.clamp(0., length), false));
        }
    });
    // The end: the results, as a play's.
    let ended = std::cell::Cell::new(false);
    let result_record = record.clone();
    watch(position, move |position| {
        if position.get() >= length && clock.get_untracked().2 && !ended.replace(true) {
            result().set(Some((result_record.clone(), None)));
            enter(Phase::Results);
        }
    });
    // The judgments so far: each spread evenly over the play.
    let notes = record.notes().max(1);
    let so_far = computed(move |_| {
        let f = (position.get() / length).clamp(0., 1.);
        let part = |n: u32| (n as f32 * f).floor() as u32;
        let (perfect, good, bad, miss) = (part(record.perfect), part(record.good), part(record.bad), part(record.miss));
        let combo = ((notes as f32 * f).floor() as u32).min(record.max_combo);
        let judged = perfect + good + bad + miss;
        let score = data::score(perfect, good, notes, combo);
        let accuracy = if judged == 0 { 1. } else { data::accuracy(perfect, good, judged) };
        ([perfect, good, bad, miss], combo, score, accuracy)
    });
    let bar = computed(move |_| {
        let p = cubic_out(progress(toggled.get(), BAR_TIME));
        if paused.get() { p } else { 1. - p }
    });
    let time = |s: f32| Rc::<str>::from(format!("{}:{:02}", s as u32 / 60, s as u32 % 60));
    let (name, _, _) = player(p);
    let tag: Prop<Rc<str>> = {
        let tag = d("replay-tag");
        computed(move |_| Rc::<str>::from(format!("{} · {}", tag.get_clone(), name.get_clone()))).into()
    };
    let counts = (0..4).map(|k| {
        let names = ["Perfect", "Good", "Bad", "Miss"];
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 6px; })
            .children((
                flexbox()
                    .style(style! { border-radius: 999px; flex-shrink: 0; width: 8px; height: 8px; })
                    .background(Brush::Solid(judgment_color(k))),
                label(names[k], 21.).color(paper(0.7)),
                bold(so_far.map(move |(j, ..)| Rc::<str>::from(j[k].to_string())), 22.),
            ))
            .into_node()
    }).collect::<Vec<_>>();
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            blurred_cover(&chart, 0.62),
            // A tap anywhere pauses or resumes.
            flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .on_activate(move || set_playing(paused.get_untracked())),
            // The progress line.
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; height: 3px; })
                .width(position.map(move |s| percent(s / length * 100.)))
                .background(paper(0.85)),
            // The chart, top left, and Quit.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; })
                .style(style! { left: 34px; top: 28px; gap: 11px; })
                .children((
                    icon_button("close", 45., || {
                        play().set(None);
                    }),
                    flexbox().style(style! { flex-direction: column; gap: 2px; }).children((
                        bold(chart.name.clone(), 31.),
                        level_pill(&chart, 17., true),
                    )),
                )),
            // Whose replay, top right.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { right: 34px; top: 34px; gap: 6px; padding: 0px 14px 0px 11px; })
                .height(36.)
                .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)))
                .outline(px(1.), paper(0.14), px(-1.))
                .children((icon("history", 17., paper(0.92)), label(tag, 19.))),
            // The score so far, in the middle.
            flexbox()
                .style(style! { position: absolute; left: 0px; right: 0px; top: 0px; bottom: 0px; pointer-events: none; })
                .style(style! { flex-direction: column; align-items: center; justify-content: center; gap: 6px; })
                .children((
                    digits(so_far.map(|(_, _, score, _)| Rc::<str>::from(format!("{score:07}"))), 67.),
                    label(so_far.map(|(.., accuracy)| Rc::<str>::from(format!("{:.2}%", accuracy * 100.))), 27.).color(paper(0.8)),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: baseline; gap: 7px; margin-top: 9px; })
                        .children((
                            bold(so_far.map(|(_, combo, ..)| Rc::<str>::from(combo.to_string())), 34.),
                            label(d("replay-combo"), 19.).color(paper(0.6)),
                        )),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: 22px; margin-top: 13px; })
                        .children(counts),
                )),
            // Paused: Resume and the bar, risen from the bottom.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { left: 34px; right: 34px; bottom: 28px; gap: 13px; padding: 7px 22px 7px 7px; })
                .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)))
                .outline(px(1.), paper(0.14), px(-1.))
                .box_shadow(mue_macroquad::BoxShadows::elevation(8.))
                .opacity(bar)
                .transform_list(bar.map(|b| Transform(vec![TransformOp::Translate(px(0.), px(34. * (1. - b)))])))
                .style(style! { pointer-events: {bar.map(|b| if b > 0.5 { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
                .children((
                    card()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
                        .width(45.)
                        .height(45.)
                        .background(paper(1.))
                        .on_activate(move || set_playing(true))
                        .children(icon("play", 20., chosen_text())),
                    label(seek.map(time), 19.).style(style! { width: 50px; text-align: right; }),
                    flexbox().style(style! { flex: 1; }).children(range_slider(seek, 0., length, 0.1)),
                    label(time(length), 19.).color(paper(0.6)).style(style! { width: 50px; }),
                )),
        ))
        .into_node()
}

/// The rolling score's column width, in ems: a little wider than the
/// face's own figures, as Phira's digits stand apart.
const DIGIT_PITCH: f32 = 0.62;

/// Phira's rolling score: each digit scrolls from seven places away into
/// its value, the rightmost first, within a clipped band.
fn rolling_score(score: u32, start: f32, size: f32) -> Node {
    let mut digits_of = [0u32; 7];
    let mut s = score;
    for slot in digits_of.iter_mut().rev() {
        *slot = s % 10;
        s /= 10;
    }
    let h = size;
    let w = size * DIGIT_PITCH;
    let columns = digits_of
        .iter()
        .enumerate()
        .map(|(i, &digit)| {
            let roll = computed(move |_| {
                let p = progress(start + 0.9, 1.7);
                let p = (p * (1. + (0.16 * (6 - i) as f32).powi(2))).min(1.);
                let p = 1. - (1. - p).powi(3);
                let mut v = digit as f32 + (1. - p) * 7.;
                if v >= 10. {
                    v -= 10.;
                }
                v
            });
            let up = roll.map(|v| v.floor() as u32 % 10);
            let offset = roll.map(move |v| px(-h * (v - v.floor())));
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; })
                .width(w)
                .height(h)
                .children(
                    flexbox()
                        .style(style! { position: absolute; left: 0px; right: 0px; flex-direction: column; align-items: center; })
                        .inset_top(offset)
                        .children((
                            super::digits(up.map(|d| Rc::<str>::from(d.to_string())), size).line_height(h),
                            super::digits(up.map(|d| Rc::<str>::from(((d + 1) % 10).to_string())), size).line_height(h),
                        )),
                )
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox().style(style! { flex-direction: row; }).children(columns).into_node()
}

/// A count that rises from 0 to `value` between `from` and `to` seconds.
fn count_up(start: f32, from: f32, to: f32, value: f32) -> ReadSignal<f32> {
    computed(move |_| {
        let p = progress(start + from, to - from);
        value * (1. - (1. - p).powi(3))
    })
}

/// Content placed at a point (px; x from the window's center, y from its
/// middle): left-aligned from `x`, or right-aligned ending at `x`.
fn at(x: f32, y: f32, right: bool, content: impl IntoNode + 'static) -> Node {
    let node = flexbox().style(style! { position: absolute; flex-direction: row; align-items: center; }).inset_top(y);
    let node = if right { node.inset_right(-x) } else { node.inset_left(x) };
    node.children(content.into_node()).into_node()
}



/// Phira's results screen.
fn results(p: &Play) -> Node {
    let Some((record, before)) = result().get_clone_untracked() else { return flexbox().into_node() };
    let chart = p.chart.clone();
    let start = p.at;
    let viewport = mue_macroquad::app::viewport::use_viewport();
    // The screen is laid out for a 1120 by 700 px window and scaled to fit
    // the window, as Phira's is; the band and the corners still reach the
    // window's edges. Half the window's width and height in layout px,
    // and the scale.
    let frame = viewport.map(|v| {
        let s = (v.width / 1120.).min(v.height / 700.);
        (v.width / 2. / s, v.height / 2. / s, s)
    });
    let scale = frame.map(|(_, _, s)| s);
    // The sector that reveals the illustration turns about this point,
    // layout px from the window's center.
    let ct = (-308_f32, 672_f32);
    let angle_start = (504_f32 - ct.1).atan2(700. - ct.0) * 0.4;
    let angle_end = (-392_f32 - ct.1).atan2(-84. - ct.0);
    let center_angle = 1.8;
    let sweep = move |p: f32| p * (angle_end - angle_start - center_angle) + angle_start;
    let reveal = computed(move |_| cubic_out(progress(start + 0.1, 1.7)));
    let sector = move |offset: fn(f32) -> f32, width: f32| {
        computed(move |_| {
            let (v, s) = (viewport.get(), scale.get());
            let center = Vector::new(v.width / 2. + ct.0 * s, v.height / 2. + ct.1 * s);
            let s = sweep(offset(reveal.get()));
            Sector { center, start: s, end: s + width, feather: 0.002 }
        })
    };
    let fade = computed(move |_| progress(start + 2., 0.4));
    // Phira draws the score UI once the sweeping sector's edge has crossed
    // the bottom of the window; a short fade softens that cut.
    let uncovered = computed(move |_| {
        let edge = ct.1 + (560. - ct.0) * (sweep(reveal.get()) + center_angle).sin();
        ((frame.get().1 - edge) / 70.).clamp(0., 1.)
    });
    let mods = super::song::mods().get_untracked();
    // Leaving, the screen shrinks into your best's card on the song screen
    // as a chart's art shrinks into its card: the results fade to the art
    // while the window closes in, the art then fades into the card, and a
    // new best is celebrated there.
    let leave = {
        let leaving = leaving();
        computed(move |_| leaving.get().map_or(0., |at| progress(at, LEAVE_TIME)))
    };
    let landing = if p.room {
        let card = ROOM_CARD.get().and_then(|card| card.rect()).unwrap_or(mue_macroquad::math::Rect::new(0., 0., 0., 0.));
        *signal(card)
    } else {
        super::song::landing()
    };
    let celebrated = (p.rated && !p.room).then(|| (chart.id, before.as_ref().map_or(0, |b| b.score), record.score));
    let started = std::cell::Cell::new(false);
    watch(leave, move |leave| {
        let x = leave.get();
        // The card keeps the old score from the start, and counts up once
        // the screen has landed on it.
        if x > 0. && !started.replace(true)
            && let Some((id, before, after)) = celebrated
            && after > before
        {
            super::song::celebrate(id, before, LEAVE_TIME);
        }
        if x >= 1. && play().get_clone_untracked().is_some() {
            play().set(None);
            leaving().set(None);
        }
    });
    let window = computed(move |_| {
        let v = viewport.get();
        let x = leave.get();
        let full = mue_macroquad::math::Rect::new(0., 0., v.width, v.height);
        let landing = landing.get();
        let to = if landing.w > 0. { landing } else { full };
        let p = (1. - x).powi(4);
        let lerp = |a: f32, b: f32| b + (a - b) * p;
        (mue_macroquad::math::Rect::new(lerp(full.x, to.x), lerp(full.y, to.y), lerp(full.w, to.w), lerp(full.h, to.h)), x)
    });
    let combo = count_up(start, 0.8, 1.8, record.max_combo as f32);
    let notes = p.notes.max(record.notes()).max(1);
    let improvement = before.as_ref().map_or(record.score as i64, |b| record.score as i64 - b.score as i64);
    let new_best = p.rated && improvement > 0;
    let rks_now = play_rks(chart.difficulty, record.accuracy);
    let rks_before = before.as_ref().map_or(0., |b| play_rks(chart.difficulty, b.accuracy));
    let rks_text: Rc<str> = if !p.rated || rks_now <= rks_before + 1e-4 {
        Rc::from("-")
    } else {
        Rc::from(format!("{:+.2}", rks_now - rks_before))
    };
    let grade = Grade::of(record.score, record.full_combo);
    let (name, picture, _) = player(p);
    let slope = |y: f32, x0: f32, y0: f32| x0 + (y0 - y) / 1.9 * 0.4;
    // Layout px from the window's center, scaled about it.
    let center_layer = move |s: f32, children: Vec<Node>| {
        flexbox()
            .style(style! { position: absolute; left: 50%; top: 50%; width: 0px; height: 0px; pointer-events: box-none; })
            .transform_list(Transform(vec![TransformOp::Scale(s, s)]))
            .children(children)
            .into_node()
    };
    let rows_chart = chart.clone();
    let rated = p.rated;
    let practice = p.practice;
    let room = p.room;
    let watched = p.replay.is_some();
    let replay_chart = chart.clone();
    let rows = keyed(frame, move |&(wide, half, s): &(f32, f32, f32)| {
        let chart = &rows_chart;
        let band_y = -half + 67.;
        let name_y = band_y - 39.;
        let digits_y = name_y + 90.;
        let lf = slope(digits_y, -269., 672.);
        let mut nodes: Vec<Node> = vec![
            // The band behind the score, darkest on the left.
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(-wide)
                .inset_top(band_y)
                .width(2. * wide)
                .height(190.)
                .background(linear_gradient(
                    (0., 0.),
                    (1., 0.),
                    [ColorStop::new(0., Color::new(0.025, 0.03, 0.045, 0.94)), ColorStop::new(1., Color::new(0.025, 0.03, 0.045, 0.5))],
                ))
                .box_shadow(mue_macroquad::BoxShadows::elevation(18.))
                .into_node(),
            // A hairline along its bottom edge.
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(-wide)
                .inset_top(band_y + 190.)
                .width(2. * wide)
                .height(1.)
                .background(paper(0.12))
                .into_node(),
            // The band brightens for a moment as the grade lands.
            flexbox()
                .style(style! { position: absolute; pointer-events: none; })
                .inset_left(-wide)
                .inset_top(band_y)
                .width(2. * wide)
                .height(190.)
                .background(linear_gradient(
                    (0., 0.5),
                    (1., 0.5),
                    [ColorStop::new(0.4, Color::new(1., 1., 1., 0.)), ColorStop::new(0.88, Color::new(1., 1., 1., 0.1)), ColorStop::new(1., Color::new(1., 1., 1., 0.))],
                ))
                .opacity(computed(move |_| {
                    let t = progress(start + 2.05, 0.7);
                    if t <= 0. || t >= 1. { 0. } else { (t / 0.1).min(1.) * (1. - t).powi(2) }
                }))
                .into_node(),
            // The chart's name and level on a thin band above.
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(-wide)
                .inset_top(name_y)
                .width(2. * wide)
                .height(39.)
                .background(dim(0.35))
                .into_node(),
            at(slope(name_y, -297., 672.), name_y + 7., false, label(chart.name.clone(), 25.).color(paper(0.75))),
            at(
                wide - 17.,
                name_y,
                true,
                flexbox().style(style! { flex-direction: row; align-items: center; height: 39px; }).children(level_pill(&chart, 24., true)),
            ),
            // The score, digit by digit.
            at(lf, digits_y, false, rolling_score(record.score, start, 67.)),
            // Accuracy and error.
            at(
                lf - 10.,
                digits_y + 78.,
                false,
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 11px; }).children((
                    bold(t("ending", "accuracy"), 22.).color(paper(0.6)),
                    bold(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 22.).color(paper(0.9)),
                    flexbox().width(11.),
                    bold(t("ending", "error"), 22.).color(paper(0.6)),
                    bold(Rc::<str>::from(record.std.map_or("-".to_string(), |s| format!("±{}ms", (s * 1000.).round() as i32))), 22.).color(paper(0.9)),
                )),
            ),
            // What kind of play it was and its mods, centered on the band's
            // bottom edge, starting on the slope the score's lines follow.
            at(slope(band_y + 190., -269., 672.) - 10., band_y + 190. - 13., false, play_tags(rated, practice, watched, mods)),
        ];
        if new_best {
            // Phira's plain line over the score's right end, fading in last.
            nodes.push(at(
                lf + 7. * 67. * DIGIT_PITCH - 5.,
                digits_y - 28.,
                true,
                flexbox()
                    .style(style! { flex-direction: row; align-items: baseline; gap: 10px; })
                    .opacity(fade)
                    .transform_list(fade.map(|p| Transform(vec![TransformOp::Translate(px(11. * (1. - cubic_out(p))), px(0.))])))
                    .children((
                        bold(t("ending", "new-best"), 22.),
                        bold(Rc::<str>::from(format!("{improvement:+07}")), 22.).color(paper(0.8)),
                    )),
            ));
        }
        // The judgments, down the slope.
        let mut y = -half + 224. + half * 0.3;
        let x0 = slope(y, -146., 672.);
        let jy = y;
        let mut x = x0;
        for (row, (title, count)) in [("PERFECT", record.perfect), ("GOOD", record.good), ("BAD", record.bad), ("MISS", record.miss)].into_iter().enumerate() {
            // Each row slides in from the left after the one above.
            let (alpha, shift) = stagger(start + 1.0 + row as f32 * 0.07);
            nodes.push(at(x, y, true, bold(title, 29.).color(paper(0.6)).opacity(alpha).transform_list(shift)));
            nodes.push(at(
                x + 34.,
                y,
                false,
                bold(Rc::<str>::from(count.to_string()), 29.).opacity(alpha).transform_list(shift),
            ));
            let dy = 46.;
            y += dy;
            x -= dy / 1.9 * 0.4;
        }
        // Max combo: a slanted bar filling in; then the RKS change.
        // Phira puts the title's end 235 px right of the judgments; our
        // bold face sets wider, so leave room for a four-digit count.
        let mx = x0 + 291.;
        let bar_w = 224.;
        nodes.push(at(mx, jy, true, bold(t("ending", "max-combo"), 29.).color(paper(0.6))));
        let fill = combo.map(move |c| c / notes as f32);
        let combo_text = combo.map(move |c| Rc::<str>::from(format!("{} / {notes}", c.round() as u32)));
        nodes.push(
            flexbox()
                .style(style! { position: absolute; overflow: hidden; border-radius: 999px; })
                .inset_left(mx + 17.)
                .inset_top(jy + 3.)
                .width(bar_w)
                .height(27.)
                .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.75)))
                .outline(px(1.), paper(0.14), px(-1.))
                .children((
                    // White over the track...
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                        .children(bold(combo_text, 18.)),
                    // ...black over the fill, which clips a full-width copy.
                    flexbox()
                        .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; overflow: hidden; border-radius: 999px; })
                        .width(fill.map(|f| percent(f * 100.)))
                        .background(paper(1.))
                        .children(
                            flexbox()
                                .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; align-items: center; justify-content: center; })
                                .width(bar_w)
                                .children(bold(combo_text, 18.).color(dim(1.))),
                        ),
                ))
                .into_node(),
        );
        let ry = jy + 45.;
        let rx = mx - 45. / 1.9 * 0.4;
        nodes.push(at(rx, ry, true, bold(t("ending", "rks-delta"), 29.).color(paper(0.6))));
        let rks_color = if rks_text.starts_with('+') { Brush::Solid(Color::from_rgba(0x8F, 0xE3, 0x9E, 255)) } else { paper(0.9) };
        nodes.push(at(rx + 17., ry, false, bold(rks_text.clone(), 29.).color(rks_color)));
        center_layer(s, nodes)
    });
    let leave_chart = chart.clone();
    let screen = flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .background(Brush::Solid(Color::new(0.05, 0.06, 0.09, 1.)))
        .children((
            // The soft art behind everything.
            blurred_cover(&chart, 0.66),
            flexbox().style(style! { position: absolute; inset: 0px; }).opacity(uncovered).children(rows),
            // The illustration in its turning sectors: the full sweep, then
            // a narrower one trailing it with the art zoomed out past the
            // window, so the two edges slide apart.
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .clip_sector(sector(|p| p, center_angle))
                .children(cover(&chart, true)),
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .clip_sector(sector(|p| (p * 1.4 - 0.3).max(0.), center_angle * 0.5))
                .children(
                    flexbox()
                        .style(style! { position: absolute; left: -84px; right: -84px; top: -84px; bottom: -84px; })
                        .children(cover(&chart, true)),
                ),
            // The grade, stamped in: it falls from 1.5x as it fades in,
            // squashes a little on landing, and the landing sends out two
            // thinning rings and a soft flash.
            keyed(frame, move |&(_, half, s): &(f32, f32, f32)| {
                let cy = -half + 67. + 95.;
                let side = 146.;
                let land = start + 2.05;
                let fall = computed(move |_| progress(land - 0.35, 0.35));
                let settle = computed(move |_| progress(land, 0.18));
                // The landing blooms: a soft light behind the badge flares
                // and settles into a faint halo that stays.
                let bloom = computed(move |_| progress(land - 0.05, 0.9));
                center_layer(s, vec![
                        flexbox()
                            .style(style! { position: absolute; pointer-events: none; })
                            .inset_left(420. - side)
                            .inset_top(cy - side)
                            .width(side * 2.)
                            .height(side * 2.)
                            .background(mue_macroquad::paint::shader::radial_gradient(
                                (0.5, 0.5),
                                0.5,
                                [
                                    ColorStop::new(0., Color::new(1., 1., 1., 0.55)),
                                    ColorStop::new(0.35, Color::new(1., 1., 1., 0.16)),
                                    ColorStop::new(1., Color::new(1., 1., 1., 0.)),
                                ],
                            ))
                            .opacity(bloom.map(|t| {
                                if t <= 0. {
                                    0.
                                } else {
                                    // Up fast, down to a 15 % halo.
                                    let rise = (t / 0.12).min(1.);
                                    let fall = 0.15 + 0.85 * (1. - ((t - 0.12) / 0.88).clamp(0., 1.)).powi(2);
                                    rise * fall
                                }
                            }))
                            .transform_list(bloom.map(|t| {
                                let s = 0.7 + 0.35 * cubic_out(t.clamp(0., 1.));
                                Transform(vec![TransformOp::Scale(s, s)])
                            }))
                            .into_node(),
                        flexbox()
                            .style(style! { position: absolute; })
                            .inset_left(420. - side / 2.)
                            .inset_top(cy - side / 2.)
                            .opacity(fall.map(|p| cubic_out(p.min(1.) * 1.4).min(1.)))
                            .transform_list(computed(move |_| {
                                // Falling: accelerating toward 1x; then a
                                // brief squash and back.
                                let f = fall.get();
                                let s = 1. + 0.5 * (1. - f * f);
                                let q = settle.get();
                                let squash = if f >= 1. && q < 1. { (q * std::f32::consts::PI).sin() * 0.06 } else { 0. };
                                Transform(vec![TransformOp::Scale(s * (1. + squash * 0.5), s * (1. - squash))])
                            }))
                            .children(rank_badge(grade, side))
                            .into_node(),
                ])
            }),
            // You, top left, and Retry and Proceed, bottom right.
            keyed(frame, move |&(wide, half, s): &(f32, f32, f32)| {
                center_layer(s, vec![
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; })
                        .style(style! { gap: 9px; padding-left: 6px; padding-right: 16px; })
                        .inset_left(22. - wide)
                        .inset_top(22. - half)
                        .height(56.)
                        .opacity(fade)
                        .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)))
                        .outline(px(1.), paper(0.14), px(-1.))
                        .box_shadow(mue_macroquad::BoxShadows::elevation(8.))
                        .children((avatar(picture.clone(), 22.), label(name.clone(), 25.)))
                        .into_node(),
                    flexbox()
                        .style(style! { position: absolute; flex-direction: row; })
                        .style(style! { right: {22. - wide}; bottom: {px(22. - half)}; gap: 11px; })
                        .opacity(fade)
                        .children({
                            // A room plays each chart once. Retry on a
                            // replay watches it again.
                            let mut buttons = Vec::new();
                            if let Some(replay) = kept().get_clone_untracked() {
                                let chart = replay_chart.clone();
                                buttons.push(result_button(d("replay-tag"), false, |ink| icon("history", 26., ink), move || watch_replay(chart.clone(), replay.clone())));
                            }
                            if !room {
                                buttons.push(result_button(t("ending", "retry"), false, |ink| glyph(&icons().retry, 28., ink), || enter(Phase::Playing)));
                            }
                            buttons.push(result_button(t("ending", "proceed"), true, |ink| glyph(&icons().proceed, 28., ink), leave_results));
                            buttons
                        })
                        .into_node(),
                ])
            }),
        ))
        .opacity(leave.map(|x| 1. - (x / 0.45).min(1.)))
        .into_node();
    let window_part = move |f: fn(mue_macroquad::math::Rect) -> f32| window.map(move |(r, _)| px(f(r)));
    flexbox()
        .style(style! { position: absolute; overflow: hidden; })
        .inset_left(window_part(|r| r.x))
        .inset_top(window_part(|r| r.y))
        .width(window_part(|r| r.w))
        .height(window_part(|r| r.h))
        .style(style! { border-radius: {window.map(|(_, x)| px(6. * x.min(1.) * 1.5))}; })
        // The art fades into the card as the window closes in on it, so
        // the card shows through as it lands instead of being covered by
        // a patch of art.
        .opacity(window.map(|(_, x)| 1. - ((x - 0.3) / 0.4).clamp(0., 1.)))
        .children(
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(window_part(|r| -r.x))
                .inset_top(window_part(|r| -r.y))
                .width(viewport.map(|v| px(v.width)))
                .height(viewport.map(|v| px(v.height)))
                .children((
                    // What the results fade to as the window closes in.
                    flexbox().style(style! { position: absolute; inset: 0px; }).opacity(leave.map(|x| (x / 0.45).min(1.))).children((
                        cover(&leave_chart, true),
                        flexbox().style(style! { position: absolute; inset: 0px; }).background(dim(0.3)),
                    )),
                    screen,
                )),
        )
        .into_node()
}

/// What kind of play it was (a replay, UNRATED, Practice) and the mods it used, as
/// dark chips with a hairline edge; nothing for a plain rated play.
fn play_tags(rated: bool, practice: bool, watched: bool, mods: [bool; 9]) -> Node {
    let h = 27.;
    let chip = || {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; justify-content: center; flex-shrink: 0; border-radius: 999px; })
            .height(h)
            .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)))
            .outline(px(1.), paper(0.14), px(-1.))
            .box_shadow(mue_macroquad::BoxShadows::elevation(6.))
    };
    let mut row: Vec<Node> = Vec::new();
    if watched {
        row.push(
            chip()
                .style(style! { gap: 5px; padding-left: 9px; padding-right: 11px; })
                .children((icon("history", 15., paper(0.92)), bold(d("replay-tag"), 18.).color(paper(0.92))))
                .into_node(),
        );
    } else if !rated {
        let amber = Color::from_rgba(0xFF, 0xB0, 0x70, 255);
        let tag = if practice { t("song", "exercise") } else { Prop::Static("UNRATED".into()) };
        row.push(
            chip()
                .style(style! { gap: 4px; padding-left: 9px; padding-right: 11px; })
                .outline(px(1.), Brush::Solid(Color { a: 0.55, ..amber }), px(-1.))
                .children((glyph(&icons().warn, 15., Brush::Solid(amber)), bold(tag, 18.).color(Brush::Solid(amber))))
                .into_node(),
        );
    }
    for (k, &on) in mods.iter().enumerate() {
        if !on {
            continue;
        }
        let content: Node = match &icons().mods[k] {
            Some(texture) => glyph(texture, h * 0.56, paper(0.92)),
            // The Instant Deaths have no icon: their initials.
            None => bold(if k == 4 { "AP" } else { "FC" }, 16.).color(paper(0.92)).into_node(),
        };
        row.push(chip().width(h).children(content).into_node());
    }
    flexbox().style(style! { flex-direction: row; align-items: center; gap: 4px; }).children(row).into_node()
}

/// Opacity and a slide from the left for a row appearing at `at`.
fn stagger(at: f32) -> (ReadSignal<f32>, ReadSignal<Transform>) {
    let p = computed(move |_| cubic_out(progress(at, 0.4)));
    (p, p.map(|p| Transform(vec![TransformOp::Translate(px(-28. * (1. - p)), px(0.))])))
}

/// Phira's pills, as on the song screen: the main action white, the other
/// glass.
fn result_button(text: Prop<Rc<str>>, main: bool, mark: impl FnOnce(Brush) -> Node, action: impl Fn() + 'static) -> Node {
    let ink = if main { chosen_text() } else { paper(1.) };
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; box-shadow: 0px 2px 10px rgba(0, 0, 0, 0.45); })
        .style(style! { gap: 8px; width: 151px; height: 53px; })
        .background(if main { paper(1.) } else { Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)) })
        .outline(px(1.), paper(if main { 0. } else { 0.16 }), px(-1.))
        .on_activate(action)
        .children((mark(ink.clone()), bold(text, 20.).color(ink)))
        .into_node()
}

pub fn view() -> Node {
    let state = play();
    // Rebuilt for each chart and phase.
    let key = state.map(|p| p.map(|p| (p.chart.id, p.phase as u8, p.at.to_bits())));
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            display: {state.map(|p| if p.is_some() { Display::Flex } else { Display::None })};
        })
        .children(keyed(key, move |key| {
            if key.is_none() {
                return flexbox().into_node();
            }
            let Some(p) = state.get_clone_untracked() else { return flexbox().into_node() };
            if p.phase == Phase::Loading {
                // Playing starts once the bar has filled.
                let at = p.at;
                let timer = computed(move |_| progress(at, LOADING) >= 1.);
                watch(timer, move |done| {
                    if done.get() && play().get_clone_untracked().is_some_and(|p| p.phase == Phase::Loading) {
                        enter(Phase::Playing);
                    }
                });
            }
            let shown = {
                let at = p.at;
                computed(move |_| cubic_out(progress(at, 0.35)))
            };
            let body = match p.phase {
                Phase::Loading => loading(&p),
                Phase::Playing => playing(&p),
                Phase::Results => results(&p),
            };
            flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .opacity(shown)
                .children(body)
                .into_node()
        }))
        .into_node()
}
