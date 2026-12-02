//! Playing a chart, without gameplay: Phira's loading screen, then sliders
//! that set how the play went (kept to what a play can be), then Phira's
//! results screen. Nothing is uploaded; a better play becomes your best
//! for this session.
//!
//! The results follow Phira's ending screen: the illustration is revealed
//! through a sector that turns about a point below the window's left edge,
//! the score counts up in the score face, the grade fades in, and the
//! judgments, max combo, and RKS sit on a slope (1.9 down for 0.4 across).
use super::data::{self, Chart, Grade, Record, judgment_color, play_rks};
use super::widgets::{avatar, card, cover, icon, icon_button, level_pill, panel, range_slider, rank_badge};
use super::{animate_for, black, bold, chosen_text, cubic_out, digits, glyph, icons, label, now, progress, u, white};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    math::Vector,
    paint::{
        clip::Sector,
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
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
    /// Whether the play counts (no Autoplay or No Shader).
    rated: bool,
}

thread_local! {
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

fn enter(phase: Phase) {
    play().update(|p| {
        if let Some(p) = p {
            p.phase = phase;
            p.at = now();
        }
    });
    animate_for(3.);
}

/// Start playing `chart`: the loading screen first.
pub fn start(chart: Rc<Chart>) {
    let notes = super::song::notes(&chart);
    let mods = super::song::mods().get_untracked();
    let rated = !super::song::UNRANKED.iter().any(|&k| mods[k]);
    play().set(Some(Play { chart, phase: Phase::Loading, at: now(), notes, rated }));
    animate_for(LOADING + 0.5);
}

/// Back: leave the play (or the results). False when nothing is open.
pub fn back() -> bool {
    if play().get_clone_untracked().is_none() {
        return false;
    }
    play().set(None);
    true
}

/// Phira's loading screen: the illustration, the chart's name and level,
/// and your avatar and name, with a bar filling along the bottom.
fn loading(p: &Play) -> Node {
    let chart = p.chart.clone();
    let start = p.at;
    let fill = computed(move |_| progress(start, LOADING));
    let shown = computed(move |_| cubic_out(progress(start, 0.4)));
    let me = data::store().me.get_clone_untracked();
    let (name, picture, rks) = match &me {
        Some(me) => (Rc::<str>::from(me.name.as_str()), me.avatar.as_deref().map(Rc::from), Some(me.rks)),
        None => (Rc::from("Guest"), None, None),
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .opacity(shown)
        .children((
            cover(&chart, true),
            flexbox().style(style! { position: absolute; inset: 0px; }).background(linear_gradient(
                (0.5, 0.),
                (0.5, 1.),
                [ColorStop::new(0., Color::new(0., 0., 0., 0.35)), ColorStop::new(1., Color::new(0., 0., 0., 0.85))],
            )),
            flexbox()
                .style(style! { position: absolute; flex-direction: column; })
                .style(style! { left: {u(0.08)}; bottom: {u(0.1)}; gap: {u(0.012)}; max-width: 60%; })
                .children((
                    level_pill(&chart, 0.5, true),
                    bold(chart.name.clone(), 1.4).style(style! { text-overflow: ellipsis; }),
                    label(Rc::<str>::from(format!("{}  ·  {}", chart.composer, chart.charter)), 0.48).color(white(0.7)),
                )),
            // You: a plain avatar, your name, and RKS.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; })
                .style(style! { right: {u(0.08)}; bottom: {u(0.1)}; gap: {u(0.02)}; })
                .children((
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).children((
                        label(name, 0.6),
                        label(Rc::<str>::from(rks.map_or(String::new(), |r| format!("RKS {r:.2}"))), 0.42).color(white(0.65)),
                    )),
                    avatar(picture, 0.06),
                )),
            flexbox()
                .style(style! { position: absolute; left: 0px; bottom: 0px; })
                .height(u(0.008))
                .width(fill.map(|f| Size::Percent(cubic_out(f) * 100.)))
                .background(white(0.85)),
        ))
        .into_node()
}

/// The sliders that set how the play went, and a live preview.
fn playing(p: &Play) -> Node {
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
    let row = |name: &'static str, color: Option<Color>, value: Signal<f32>, min: Prop<f32>, max: Prop<f32>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(u(0.024))
            .children((
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.01)).width(u(0.2)).children((
                    flexbox()
                        .style(style! { border-radius: 999px; flex-shrink: 0; })
                        .width(u(0.014))
                        .height(u(0.014))
                        .background(Brush::Solid(color.unwrap_or(Color::TRANSPARENT))),
                    label(name, 0.46),
                )),
                range_slider(value, min, max, 1.),
                digits(value.map(|v| Rc::<str>::from(format!("{}", v as u32))), 0.5)
                    .style(style! { text-align: right; })
                    .width(u(0.1)),
            ))
            .into_node()
    };
    let perfect = record.map(|r| Rc::<str>::from(r.perfect.to_string()));
    let finish_chart = chart.clone();
    let rated = p.rated;
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            cover(&chart, true),
            flexbox().style(style! { position: absolute; inset: 0px; background: {black(0.72)}; }),
            // The chart, top left, and Quit.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; })
                .style(style! { left: {u(0.06)}; top: {u(0.05)}; gap: {u(0.02)}; })
                .children((
                    icon_button("close", 0.08, || {
                        play().set(None);
                    }),
                    flexbox().style(style! { flex-direction: column; }).gap(u(0.004)).children((
                        bold(chart.name.clone(), 0.7),
                        level_pill(&chart, 0.38, true),
                    )),
                )),
            // The sliders.
            panel()
                .style(style! { position: absolute; })
                .style(style! { left: {u(0.06)}; top: {u(0.22)}; width: {u(1.)}; gap: {u(0.018)}; padding: {(u(0.03), u(0.026))}; })
                .children((
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.024)).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.01)).width(u(0.2)).children((
                            flexbox()
                                .style(style! { border-radius: 999px; flex-shrink: 0; })
                                .width(u(0.014))
                                .height(u(0.014))
                                .background(Brush::Solid(judgment_color(0))),
                            label("Perfect", 0.46),
                        )),
                        flexbox().style(style! { flex: 1; }),
                        digits(perfect, 0.5).style(style! { text-align: right; }).width(u(0.1)),
                    )),
                    row("Good", Some(judgment_color(1)), good, Prop::Static(0.), good_max.into()),
                    row("Bad", Some(judgment_color(2)), bad, Prop::Static(0.), bad_max.into()),
                    row("Miss", Some(judgment_color(3)), miss, Prop::Static(0.), miss_max.into()),
                    flexbox().height(u(0.004)).style(style! { width: 100%; }).background(white(0.06)),
                    row("Max combo", None, combo, combo_min.into(), combo_max.into()),
                    row("Error (ms)", None, error, Prop::Static(4.), Prop::Static(80.)),
                )),
            // The live result.
            flexbox()
                .style(style! { position: absolute; flex-direction: column; align-items: flex-end; })
                .style(style! { right: {u(0.08)}; top: {u(0.22)}; gap: {u(0.012)}; })
                .children(keyed(record, move |r| {
                    flexbox()
                        .style(style! { flex-direction: column; align-items: flex-end; })
                        .gap(u(0.012))
                        .children((
                            rank_badge(r.grade(), 0.2),
                            digits(Rc::<str>::from(format!("{:07}", r.score)), 1.),
                            label(Rc::<str>::from(format!("{:.2}%", r.accuracy * 100.)), 0.6).color(white(0.8)),
                            super::song::clear_chip(r, 0.46),
                        ))
                        .into_node()
                })),
            // Finish.
            card()
                .style(style! {
                    position: absolute; flex-direction: row; align-items: center; justify-content: center;
                    border-radius: 999px; background: {white(1.)};
                })
                .style(style! { right: {u(0.08)}; bottom: {u(0.08)}; gap: {u(0.014)}; padding: {(u(0.05), Size::Px(0.))}; })
                .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
                .height(u(0.1))
                .on_activate(move || {
                    let mut record = record.get_clone_untracked();
                    record.chart = finish_chart.id;
                    record.time = format!("{}T00:00:00Z", data::today());
                    record.best = true;
                    let before = data::best(finish_chart.id);
                    if rated {
                        data::offer_best(record.clone());
                    }
                    result().set(Some((record, before)));
                    enter(Phase::Results);
                })
                .children((icon("check", 0.04, chosen_text()), bold("Finish", 0.6).color(chosen_text()))),
        ))
        .into_node()
}

/// A count that rises from 0 to `value` between `from` and `to` seconds.
fn count_up(start: f32, from: f32, to: f32, value: f32) -> ReadSignal<f32> {
    computed(move |_| {
        let p = progress(start + from, to - from);
        value * (1. - (1. - p).powi(3))
    })
}

/// Text placed at a Phira point (x from the window's center, y from its
/// middle, in units): left-aligned from `x`, or right-aligned ending at `x`.
fn at(x: f32, y: f32, right: bool, content: impl IntoNode + 'static) -> Node {
    let node = flexbox().style(style! { position: absolute; flex-direction: row; align-items: center; }).inset_top(u(y));
    let node = if right { node.inset_right(u(-x)) } else { node.inset_left(u(x)) };
    node.children(content.into_node()).into_node()
}

/// Phira's results screen.
fn results(p: &Play) -> Node {
    let Some((record, before)) = result().get_clone_untracked() else { return flexbox().into_node() };
    let chart = p.chart.clone();
    let start = p.at;
    let viewport = mue_macroquad::app::viewport::use_viewport();
    // The window's half height in units.
    let top = viewport.map(|v| v.height / v.width.max(1.));
    // The sector that reveals the illustration turns about this point.
    let ct = (-0.55_f32, 1.2_f32);
    let angle_start = (0.9_f32 - ct.1).atan2(1.25 - ct.0) * 0.4;
    let angle_end = (-0.7_f32 - ct.1).atan2(-0.15 - ct.0);
    let center_angle = 1.8;
    let sweep = move |p: f32| p * (angle_end - angle_start - center_angle) + angle_start;
    let reveal = computed(move |_| cubic_out(progress(start + 0.1, 1.7)));
    let sector = move |offset: fn(f32) -> f32, width: f32| {
        computed(move |_| {
            let v = viewport.get();
            let unit = v.width / 2.;
            let t = top.get();
            let center = Vector::new((ct.0 + 1.) * unit, (ct.1 + t) * unit);
            let s = sweep(offset(reveal.get()));
            Sector { center, start: s, end: s + width, feather: 0.002 }
        })
    };
    let fade = computed(move |_| progress(start + 2., 0.4));
    let grade_in = computed(move |_| progress(start + 1.7, 0.7).powi(2));
    let score = count_up(start, 0.9, 2.6, record.score as f32);
    let combo = count_up(start, 0.8, 1.8, record.max_combo as f32);
    let notes = p.notes.max(record.notes()).max(1);
    let improvement = before.as_ref().map_or(record.score as i64, |b| record.score as i64 - b.score as i64);
    let new_best = p.rated && improvement > 0;
    let rks_now = play_rks(chart.difficulty, record.accuracy);
    let rks_before = before.as_ref().map_or(0., |b| play_rks(chart.difficulty, b.accuracy));
    let rks_text: Rc<str> = if !p.rated || rks_now <= rks_before + 1e-4 {
        Rc::from("–")
    } else {
        Rc::from(format!("{:+.2}", rks_now - rks_before))
    };
    let grade = Grade::of(record.score, record.full_combo);
    let me = data::store().me.get_clone_untracked();
    let (name, picture) = match &me {
        Some(me) => (Rc::<str>::from(me.name.as_str()), me.avatar.as_deref().map(Rc::from)),
        None => (Rc::from("Guest"), None),
    };
    // Rows on Phira's slope.
    let slope = |y: f32, x0: f32, y0: f32| x0 + (y0 - y) / 1.9 * 0.4;
    let band_y = computed(move |_| -top.get() + 0.12);
    let center_layer = move |children: Vec<Node>| {
        flexbox()
            .style(style! { position: absolute; left: 50%; top: 50%; width: 0px; height: 0px; pointer-events: box-none; })
            .children(children)
            .into_node()
    };
    let rows_chart = chart.clone();
    let rows = keyed(top, move |&t: &f32| {
        let chart = &rows_chart;
        let y = -t + 0.12;
        let name_y = y - 0.07;
        let lf = slope(name_y + 0.16, -0.48, 1.2);
        let digits_y = name_y + 0.16;
        let mut nodes: Vec<Node> = vec![
            // The band and its gradient.
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(u(-1.))
                .inset_top(u(y))
                .width(u(2.))
                .height(u(0.34))
                .background(linear_gradient(
                    (0., 0.),
                    (1., 0.9),
                    [ColorStop::new(0., Color::new(0.05, 0.06, 0.09, 1.)), ColorStop::new(1., Color::new(0.05, 0.06, 0.09, 0.1))],
                ))
                .into_node(),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(u(-1.))
                .inset_top(u(name_y))
                .width(u(2.))
                .height(u(0.07))
                .background(Brush::Solid(Color::new(0.05, 0.06, 0.09, 0.3)))
                .into_node(),
            at(slope(name_y, -0.53, 1.2), name_y + 0.012, false, label(chart.name.clone(), 0.56).color(white(0.6))),
            at(0.97, name_y + 0.012, true, label(chart.level_text(), 0.56).color(white(0.7))),
            // The score, counting up.
            at(lf, digits_y, false, digits(score.map(|s| Rc::<str>::from(format!("{:07}", s.round() as u32))), 1.5)),
            // Accuracy and error.
            at(
                lf - 0.017,
                digits_y + 0.135,
                false,
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.02)).children((
                    bold("Accuracy", 0.5).color(white(0.6)),
                    bold(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 0.5).color(white(0.8)),
                    flexbox().width(Size::Px(1.)).height(u(0.03)).background(white(0.4)),
                    bold("Error", 0.5).color(white(0.6)),
                    bold(Rc::<str>::from(record.std.map_or("–".to_string(), |s| format!("±{}ms", (s * 1000.).round() as i32))), 0.5).color(white(0.8)),
                )),
            ),
        ];
        if new_best {
            nodes.push(at(
                lf + 0.76,
                digits_y - 0.05,
                true,
                bold(Rc::<str>::from(format!("NEW BEST  {improvement:+07}")), 0.5).opacity(fade),
            ));
        }
        // The judgments, down the slope.
        let mut y = -t + 0.4 + t * 0.3;
        let x0 = slope(y, -0.26, 1.2);
        let jy = y;
        let mut x = x0;
        for (k, (title, count)) in [("PERFECT", record.perfect), ("GOOD", record.good), ("BAD", record.bad), ("MISS", record.miss)].into_iter().enumerate() {
            nodes.push(at(x, y, true, bold(title, 0.64).color(white(0.6))));
            nodes.push(at(
                x + 0.06,
                y,
                false,
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.012)).children((
                    bold(Rc::<str>::from(count.to_string()), 0.64),
                    flexbox().style(style! { border-radius: 999px; }).width(u(0.012)).height(u(0.012)).background(Brush::Solid(judgment_color(k))),
                )),
            ));
            let dy = 0.0512 + 0.03;
            y += dy;
            x -= dy / 1.9 * 0.4;
        }
        // Max combo: a slanted bar filling in, and the RKS change.
        let mx = x0 + 0.5;
        nodes.push(at(mx, jy, true, bold("Max Combo", 0.64).color(white(0.6))));
        let fill = combo.map(move |c| c / notes as f32);
        let bar = flexbox()
            .style(style! { position: absolute; overflow: hidden; })
            .transform_list(Transform(vec![TransformOp::Skew(-0.21, 0.)]))
            .inset_left(u(mx + 0.03))
            .inset_top(u(jy + 0.004))
            .width(u(0.45))
            .height(u(0.0512))
            .background(black(0.4))
            .children((
                flexbox()
                    .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; })
                    .width(fill.map(|f| Size::Percent(f * 100.)))
                    .background(white(1.)),
                flexbox()
                    .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                    .transform_list(Transform(vec![TransformOp::Skew(0.21, 0.)]))
                    .children(label(combo.map(move |c| Rc::<str>::from(format!("{} / {notes}", c.round() as u32))), 0.4).color(Brush::Solid(Color::new(0.5, 0.5, 0.5, 1.)))),
            ))
            .into_node();
        nodes.push(bar);
        let ry = jy + 0.0812;
        let rx = mx - 0.0812 / 1.9 * 0.4;
        nodes.push(at(rx, ry, true, bold("RKS", 0.64).color(white(0.6))));
        nodes.push(at(rx + 0.03, ry, false, bold(rks_text.clone(), 0.64)));
        center_layer(nodes)
    });
    let rated = p.rated;
    let retry_chart = chart.clone();
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .background(Brush::Solid(Color::new(0.05, 0.06, 0.09, 1.)))
        .children((
            // A dim copy of the art behind everything.
            flexbox().style(style! { position: absolute; inset: 0px; }).opacity(0.25).children(cover(&chart, true)),
            flexbox().style(style! { position: absolute; inset: 0px; }).children(rows),
            // The illustration in its turning sectors.
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .clip_sector(sector(|p| (p * 1.4 - 0.3).max(0.), center_angle * 0.5))
                .opacity(0.55)
                .children(cover(&chart, true)),
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .clip_sector(sector(|p| p, center_angle))
                .children(cover(&chart, true)),
            // The grade.
            keyed(top, move |&t: &f32| {
                let cy = -t + 0.12 + 0.17;
                let side = 0.26;
                flexbox()
                    .style(style! { position: absolute; left: 50%; top: 50%; width: 0px; height: 0px; })
                    .children(
                        flexbox()
                            .style(style! { position: absolute; })
                            .inset_left(u(0.75 - side / 2.))
                            .inset_top(u(cy - side / 2.))
                            .opacity(grade_in)
                            .transform_list(grade_in.map(|p| {
                                let s = 1. + (1. - p) * 0.35;
                                Transform(vec![TransformOp::Scale(s, s)])
                            }))
                            .children(rank_badge(grade, side)),
                    )
                    .into_node()
            }),
            // You, top left.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { left: {u(0.04)}; top: {u(0.04)}; gap: {u(0.02)}; padding: {(u(0.01), u(0.01), u(0.01), u(0.03))}; })
                .background(black(0.6))
                .opacity(fade)
                .children((avatar(picture, 0.04), label(name, 0.6))),
            // Unrated, under the band.
            keyed(band_y, move |&y: &f32| {
                if rated {
                    return flexbox().into_node();
                }
                flexbox()
                    .style(style! { position: absolute; left: 0px; align-items: center; })
                    .style(style! { padding: {(u(0.03), Size::Px(0.))}; })
                    .transform_list(Transform(vec![TransformOp::Skew(-0.21, 0.)]))
                    .style(style! { top: {u(y + 0.34 - 0.02)}; })
                    .height(u(0.04))
                    .background(white(1.))
                    .children(bold("UNRATED", 0.5).color(black(0.6)))
                    .into_node()
            }),
            // Retry and Proceed.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; })
                .style(style! { right: {u(0.04)}; bottom: {u(0.04)}; gap: {u(0.02)}; })
                .children((
                    result_button("Retry", Color::from_rgba(0x78, 0x90, 0x9c, 255), icons().retry.clone(), move || {
                        let _ = &retry_chart;
                        enter(Phase::Playing);
                    }),
                    result_button("Proceed", Color::from_rgba(0x3f, 0x51, 0xb5, 255), icons().proceed.clone(), || {
                        play().set(None);
                    }),
                )),
        ))
        .into_node()
}

fn result_button(text: &'static str, color: Color, texture: mue_macroquad::paint::shader::SharedTexture, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: {u(0.01)}; box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.6); })
        .style(style! { gap: {u(0.014)}; })
        .width(u(0.25))
        .height(u(0.1))
        .background(Brush::Solid(color))
        .on_activate(action)
        .children((glyph(&texture, 0.06, white(1.)), bold(text, 0.44)))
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
