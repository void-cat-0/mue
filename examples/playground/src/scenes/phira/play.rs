//! Playing a chart, without gameplay: Phira's loading screen, then sliders
//! that set how the play went (kept to what a play can be), then Phira's
//! results screen. Nothing is uploaded; a better rated play becomes your
//! best for this session. Practice plays the same way, unrated.
//!
//! The results follow Phira's ending screen over a soft, blurred copy of
//! the art: the illustration is revealed through a sector that turns about
//! a point below the window's left edge, each digit of the score rolls into
//! place (the leftmost last, as Phira's do) while the grade climbs with it,
//! and the final grade stamps in harder the higher it is. The judgments,
//! max combo, and RKS change follow in one row.
use super::data::{self, Chart, Grade, Record, judgment_color, play_rks};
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
    node::when,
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
    /// Whether the play counts (no Autoplay or No Shader, not practice).
    rated: bool,
    practice: bool,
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

fn begin(chart: Rc<Chart>, practice: bool) {
    let notes = super::song::notes(&chart);
    let mods = super::song::mods().get_untracked();
    let rated = !practice && !super::song::UNRANKED.iter().any(|&k| mods[k]);
    leaving().set(None);
    play().set(Some(Play { chart, phase: Phase::Loading, at: now(), notes, rated, practice }));
    animate_for(LOADING + 0.5);
}

/// Forget a play a previous visit left open.
pub fn reset() {
    play().set(None);
    result().set(None);
    leaving().set(None);
}

/// Play `chart`: the loading screen first.
pub fn start(chart: Rc<Chart>) {
    begin(chart, false);
}

/// Practice `chart`: the same, unrated.
pub fn start_practice(chart: Rc<Chart>) {
    begin(chart, true);
}

/// Whether the loading, play, or results screen covers the whole window
/// (it has faded in). What lies below need not be drawn then.
pub fn covering() -> ReadSignal<bool> {
    let state = play();
    let leaving = leaving();
    computed(move |_| leaving.get().is_none() && state.get_clone().is_some_and(|p| progress(p.at, 0.35) >= 1.))
}

/// Back: leave the play (or the results). False when nothing is open.
pub fn back() -> bool {
    if play().get_clone_untracked().is_none() {
        return false;
    }
    play().set(None);
    true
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
    let (name, picture, rks) = me();
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            blurred_cover(&chart, 0.5),
            // The chart's card, rising in.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: flex-end; })
                .style(style! { left: {Size::Px(56.)}; right: {Size::Px(56.)}; bottom: {Size::Px(80.)}; gap: {Size::Px(22.)}; })
                .opacity(shown)
                .transform_list(shown.map(|p| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(28. * (1. - p)))])))
                .children((
                    flexbox()
                        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(7.)}; box-shadow: 0px 8px 30px rgba(0, 0, 0, 0.6); })
                        .width(Size::Px(404.))
                        .height(Size::Px(228.))
                        .children(cover(&chart, true)),
                    flexbox()
                        .style(style! { flex-direction: column; flex: 1; min-width: 0px; })
                        .gap(Size::Px(8.))
                        .children((
                            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                                level_pill(&chart, 16., true),
                                when(p.practice, || {
                                    flexbox()
                                        .style(style! { align-items: center; border-radius: 999px; })
                                        .style(style! { padding: {(Size::Px(9.), Size::Px(0.))}; })
                                        .height(Size::Px(22.))
                                        .background(paper(0.16))
                                        .children(label(t("song", "exercise"), 14.))
                                }),
                            )),
                            bold(chart.name.clone(), 40.).style(style! { text-overflow: ellipsis; max-width: 100%; }),
                            label(Rc::<str>::from(format!("{}  ·  {}", chart.composer, chart.charter)), 16.)
                                .color(paper(0.7))
                                .style(style! { text-overflow: ellipsis; max-width: 100%; }),
                        )),
                )),
            // You: a plain avatar, your name, and RKS.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { right: {Size::Px(28.)}; top: {Size::Px(28.)}; gap: {Size::Px(9.)}; padding: {(Size::Px(16.), Size::Px(6.), Size::Px(6.), Size::Px(6.))}; })
                .background(dim(0.45))
                .opacity(shown)
                .children((
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).children((
                        label(name, 18.),
                        label(Rc::<str>::from(rks.map_or(String::new(), |r| format!("RKS {r:.2}"))), 12.).color(paper(0.6)),
                    )),
                    avatar(picture, 28.),
                )),
            flexbox()
                .style(style! { position: absolute; left: 0px; bottom: 0px; })
                .height(Size::Px(3.))
                .width(fill.map(|f| Size::Percent(cubic_out(f) * 100.)))
                .background(paper(0.85)),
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
    let dot = |color: Option<Color>| {
        flexbox()
            .style(style! { border-radius: 999px; flex-shrink: 0; })
            .width(Size::Px(8.))
            .height(Size::Px(8.))
            .background(Brush::Solid(color.unwrap_or(Color::TRANSPARENT)))
            .into_node()
    };
    let row = |name: Prop<Rc<str>>, color: Option<Color>, value: Signal<f32>, min: Prop<f32>, max: Prop<f32>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(Size::Px(14.))
            .children((
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).width(Size::Px(124.)).children((dot(color), label(name, 16.))),
                range_slider(value, min, max, 1.),
                digits(value.map(|v| Rc::<str>::from(format!("{}", v as u32))), 16.)
                    .style(style! { text-align: right; })
                    .width(Size::Px(56.)),
            ))
            .into_node()
    };
    let perfect = record.map(|r| Rc::<str>::from(r.perfect.to_string()));
    let finish_chart = chart.clone();
    let rated = p.rated;
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children((
            blurred_cover(&chart, 0.62),
            // The chart, top left, and Quit.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; })
                .style(style! { left: {Size::Px(34.)}; top: {Size::Px(28.)}; gap: {Size::Px(12.)}; })
                .children((
                    icon_button("close", 44., || {
                        play().set(None);
                    }),
                    flexbox().style(style! { flex-direction: column; }).gap(Size::Px(2.)).children((
                        bold(chart.name.clone(), 24.),
                        level_pill(&chart, 12., true),
                    )),
                )),
            // The sliders.
            panel()
                .style(style! { position: absolute; })
                .style(style! { left: {Size::Px(34.)}; top: {Size::Px(124.)}; width: {Size::Px(560.)}; gap: {Size::Px(10.)}; padding: {(Size::Px(16.), Size::Px(14.))}; })
                .children((
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(14.)).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).width(Size::Px(124.)).children((
                            dot(Some(judgment_color(0))),
                            label("Perfect", 16.),
                        )),
                        flexbox().style(style! { flex: 1; }),
                        digits(perfect, 16.).style(style! { text-align: right; }).width(Size::Px(56.)),
                    )),
                    row(Prop::Static("Good".into()), Some(judgment_color(1)), good, Prop::Static(0.), good_max.into()),
                    row(Prop::Static("Bad".into()), Some(judgment_color(2)), bad, Prop::Static(0.), bad_max.into()),
                    row(Prop::Static("Miss".into()), Some(judgment_color(3)), miss, Prop::Static(0.), miss_max.into()),
                    flexbox().height(Size::Px(1.)).style(style! { width: 100%; }).background(paper(0.08)),
                    row(t("ending", "max-combo"), None, combo, combo_min.into(), combo_max.into()),
                    row(t("ending", "error"), None, error, Prop::Static(4.), Prop::Static(80.)),
                )),
            // The live result.
            flexbox()
                .style(style! { position: absolute; flex-direction: column; align-items: flex-end; })
                .style(style! { right: {Size::Px(44.)}; top: {Size::Px(124.)}; gap: {Size::Px(7.)}; })
                .children(keyed(record, move |r| {
                    flexbox()
                        .style(style! { flex-direction: column; align-items: flex-end; })
                        .gap(Size::Px(7.))
                        .children((
                            rank_badge(r.grade(), 112.),
                            digits(Rc::<str>::from(format!("{:07}", r.score)), 32.),
                            label(Rc::<str>::from(format!("{:.2}%", r.accuracy * 100.)), 20.).color(paper(0.8)),
                            super::song::clear_chip(r, 0.46),
                        ))
                        .into_node()
                })),
            // Finish.
            card()
                .style(style! {
                    position: absolute; flex-direction: row; align-items: center; justify-content: center;
                    border-radius: 999px; background: {paper(1.)};
                })
                .style(style! { right: {Size::Px(44.)}; bottom: {Size::Px(44.)}; gap: {Size::Px(8.)}; padding: {(Size::Px(28.), Size::Px(0.))}; })
                .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
                .height(Size::Px(56.))
                .on_activate(move || {
                    let mut record = record.get_clone_untracked();
                    record.chart = finish_chart.id;
                    record.time = format!("{}T00:00:00Z", data::today());
                    record.best = true;
                    let before = data::best(finish_chart.id);
                    if rated {
                        data::offer_best(record.clone());
                        data::played(finish_chart.clone(), record.clone());
                    }
                    result().set(Some((record, before)));
                    enter(Phase::Results);
                })
                .children((icon("check", 22., chosen_text()), bold(d("finish"), 20.).color(chosen_text()))),
        ))
        .into_node()
}

/// Phira's rolling score: each digit scrolls from seven places away into
/// its value, the rightmost first, within a clipped band. Every digit has
/// one cell of the same width, so the number reads as evenly spaced
/// whatever its digits are.
fn rolling_score(score: u32, start: f32, size: f32) -> Node {
    let mut digits_of = [0u32; 7];
    let mut s = score;
    for slot in digits_of.iter_mut().rev() {
        *slot = s % 10;
        s /= 10;
    }
    let h = (size * 1.18).round();
    let w = (size * 0.62).round();
    let columns = digits_of
        .iter()
        .enumerate()
        .map(|(i, &digit)| {
            let roll = computed(move |_| {
                let p = progress(start + SCORE_AT, SCORE_TIME);
                let p = (p * (1. + (0.16 * (6 - i) as f32).powi(2))).min(1.);
                let p = 1. - (1. - p).powi(3);
                let mut v = digit as f32 + (1. - p) * 7.;
                if v >= 10. {
                    v -= 10.;
                }
                v
            });
            let up = roll.map(|v| v.floor() as u32 % 10);
            let offset = roll.map(move |v| Size::Px(-h * (v - v.floor())));
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; })
                .width(Size::Px(w))
                .height(Size::Px(h))
                .children(
                    flexbox()
                        .style(style! { position: absolute; left: 0px; right: 0px; flex-direction: column; align-items: center; })
                        .inset_top(offset)
                        .children((
                            digits(up.map(|d| Rc::<str>::from(d.to_string())), size).line_height(Size::Px(h)),
                            digits(up.map(|d| Rc::<str>::from(((d + 1) % 10).to_string())), size).line_height(Size::Px(h)),
                        )),
                )
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox().style(style! { flex-direction: row; flex-shrink: 0; }).children(columns).into_node()
}

/// A count that rises from 0 to `value` between `from` and `to` seconds.
fn count_up(start: f32, from: f32, to: f32, value: f32) -> ReadSignal<f32> {
    computed(move |_| {
        let p = progress(start + from, to - from);
        value * (1. - (1. - p).powi(3))
    })
}

/// When the score starts rolling and how long it takes; the grade lands
/// as it ends.
const SCORE_AT: f32 = 0.9;
const SCORE_TIME: f32 = 1.7;
const LAND_AT: f32 = SCORE_AT + SCORE_TIME - 0.2;

/// How hard a grade lands: φ shakes the screen and blooms widest, an F
/// barely settles.
fn impact(grade: Grade) -> f32 {
    match grade {
        Grade::Phi => 1.,
        Grade::VFc => 0.85,
        Grade::V => 0.7,
        Grade::S => 0.55,
        Grade::A => 0.42,
        Grade::B => 0.3,
        Grade::C => 0.2,
        Grade::F => 0.1,
    }
}

/// The grade badge, `side` px square. While the score counts up it shows
/// the grade the score has reached so far, popping at each step; when the
/// count ends the final grade stamps in, with a bloom and a flash as
/// strong as the grade is high.
pub fn climbing_grade(score: u32, full_combo: bool, start: f32, side: f32) -> Node {
    let final_grade = Grade::of(score, full_combo);
    let count = computed(move |_| {
        let p = progress(start + SCORE_AT, SCORE_TIME - 0.2);
        (score as f32 * cubic_out(p)) as u32
    });
    let shown = computed(move |_| {
        let c = count.get();
        if c >= score { final_grade } else { Grade::of(c, false) }
    });
    // When the badge last changed: each step pops it a little.
    let stepped = signal(-10_f32);
    watch(shown, move |_| stepped.set(now()));
    let k = impact(final_grade);
    let land = start + LAND_AT;
    let first = computed(move |_| progress(start + SCORE_AT - 0.1, 0.25));
    let pop = computed(move |_| {
        let p = progress(stepped.get(), 0.22);
        let landed = progress(land, 0.45);
        // Steps: a small bump. Landing: down from a size that grows with
        // the grade, then a squash.
        let step = (p * std::f32::consts::PI).sin() * 0.12;
        let stamp = if landed > 0. && landed < 1. {
            let fall = (landed / 0.4).min(1.);
            let over = (1. - fall * fall) * (0.2 + 0.5 * k);
            let squash = if landed >= 0.4 { ((landed - 0.4) / 0.6 * std::f32::consts::PI).sin() * 0.08 * k } else { 0. };
            over - squash
        } else {
            0.
        };
        1. + step + stamp
    });
    let bloom = computed(move |_| progress(land + 0.12, 1.1));
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; align-items: center; justify-content: center; })
        .width(Size::Px(side))
        .height(Size::Px(side))
        .children((
            flexbox()
                .style(style! { position: absolute; pointer-events: none; })
                .inset_left(Size::Px(-side * (0.5 + 0.5 * k)))
                .inset_top(Size::Px(-side * (0.5 + 0.5 * k)))
                .width(Size::Px(side * (2. + k)))
                .height(Size::Px(side * (2. + k)))
                .background(mue_macroquad::paint::shader::radial_gradient(
                    (0.5, 0.5),
                    0.5,
                    [
                        ColorStop::new(0., Color::new(1., 1., 1., 0.3 + 0.35 * k)),
                        ColorStop::new(0.35, Color::new(1., 1., 1., 0.08 + 0.12 * k)),
                        ColorStop::new(1., Color::new(1., 1., 1., 0.)),
                    ],
                ))
                .opacity(bloom.map(move |t| {
                    if t <= 0. {
                        0.
                    } else {
                        // Up fast, then down to a faint halo that stays.
                        let rise = (t / 0.1).min(1.);
                        let fall = 0.12 * k + (1. - 0.12 * k) * (1. - ((t - 0.1) / 0.9).clamp(0., 1.)).powi(2);
                        rise * fall
                    }
                }))
                .transform_list(bloom.map(|t| {
                    let s = 0.6 + 0.45 * cubic_out(t.clamp(0., 1.));
                    Transform(vec![TransformOp::Scale(s, s)])
                })),
            flexbox()
                .opacity(first)
                .transform_list(pop.map(|s| Transform(vec![TransformOp::Scale(s, s)])))
                .children(keyed(shown, move |&grade| rank_badge(grade, side))),
        ))
        .into_node()
}

/// A shake of the whole screen as a high grade lands (V and up).
fn shake(grade: Grade, start: f32) -> ReadSignal<Transform> {
    let k = (impact(grade) - 0.6).max(0.) / 0.4;
    computed(move |_| {
        let t = progress(start + LAND_AT + 0.16, 0.35);
        if k <= 0. || t <= 0. || t >= 1. {
            return Transform(vec![]);
        }
        let a = (1. - t).powi(2) * 6. * k;
        Transform(vec![TransformOp::Translate(Size::Px(a * (t * 38.).sin()), Size::Px(a * 0.6 * (t * 31.).cos()))])
    })
}

/// A judgment's or a total's title over its value.
fn stat(title: impl Into<Prop<Rc<str>>>, value: Node) -> Node {
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; })
        .gap(Size::Px(2.))
        .children((super::kit::text_of(title, super::kit::Type::Caption).color(paper(0.6)), value))
        .into_node()
}

/// Phira's results screen.
fn results(p: &Play) -> Node {
    let Some((record, before)) = result().get_clone_untracked() else { return flexbox().into_node() };
    let chart = p.chart.clone();
    let start = p.at;
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let m = super::kit::metrics();
    // The sector that reveals the illustration turns about a point below
    // the window's left edge, placed in halves of the window's width so the
    // sweep looks the same on any window.
    let ct = (-0.55_f32, 1.2_f32);
    let angle_start = (0.9_f32 - ct.1).atan2(1.25 - ct.0) * 0.4;
    let angle_end = (-0.7_f32 - ct.1).atan2(-0.15 - ct.0);
    let center_angle = 1.8;
    let sweep = move |p: f32| p * (angle_end - angle_start - center_angle) + angle_start;
    let reveal = computed(move |_| cubic_out(progress(start + 0.1, 1.7)));
    let sector = move |offset: fn(f32) -> f32, width: f32| {
        computed(move |_| {
            let v = viewport.get();
            let half = v.width / 2.;
            let center = Vector::new(v.width / 2. + ct.0 * half, v.height / 2. + ct.1 * half);
            let s = sweep(offset(reveal.get()));
            Sector { center, start: s, end: s + width, feather: 0.002 }
        })
    };
    let fade = computed(move |_| progress(start + 2., 0.4));
    // What lands after the grade: the clear and the new best.
    let after = computed(move |_| cubic_out(progress(start + LAND_AT + 0.35, 0.4)));
    // The score UI shows once the sweeping sector's edge has crossed the
    // bottom of the window; a short fade softens that cut.
    let uncovered = computed(move |_| {
        let v = viewport.get();
        let bottom = v.height / v.width.max(1.);
        let edge = ct.1 + (1. - ct.0) * (sweep(reveal.get()) + center_angle).sin();
        ((bottom - edge) * 8.).clamp(0., 1.)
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
    let landing = super::song::landing();
    let celebrated = (p.rated).then(|| (chart.id, before.as_ref().map_or(0, |b| b.score), record.score));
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
    let clear = data::Clear::of(&record);
    let (name, picture, _) = me();
    let rated = p.rated;
    let practice = p.practice;
    let leave_chart = chart.clone();
    // Built again when the window crosses the compact size.
    let compact = m.map(|m| m.compact);
    let body_chart = chart.clone();
    let body = keyed(compact, move |&compact| {
        let chart = &body_chart;
        let (score_size, grade_side, value) = if compact { (44., 104., 18.) } else { (64., 168., 22.) };
        let m = super::kit::metrics();
        // The band behind the score bleeds to the window's edges.
        let band = flexbox()
            .style(style! { position: relative; flex-direction: row; align-items: center; flex-shrink: 0; })
            .style(style! { padding-top: {Size::Px(if compact { 10. } else { 18. })}; padding-bottom: {Size::Px(if compact { 10. } else { 18. })}; })
            .margin_left(m.map(|m| Size::Px(-m.left)))
            .margin_right(m.map(|m| Size::Px(-m.right)))
            .padding_left(m.map(|m| Size::Px(m.left)))
            .padding_right(m.map(|m| Size::Px(m.right)))
            .gap(Size::Px(24.))
            .background(linear_gradient(
                (0., 0.),
                (1., 0.),
                [ColorStop::new(0., Color::new(0.025, 0.03, 0.045, 0.94)), ColorStop::new(1., Color::new(0.025, 0.03, 0.045, 0.55))],
            ))
            .outline(Size::Px(1.), paper(0.1), Size::Px(-1.))
            .box_shadow(mue_macroquad::BoxShadows::elevation(18.))
            .children((
                // The band brightens for a moment as the grade lands.
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .background(linear_gradient(
                        (0., 0.5),
                        (1., 0.5),
                        [ColorStop::new(0.3, Color::new(1., 1., 1., 0.)), ColorStop::new(0.85, Color::new(1., 1., 1., 0.06 + 0.1 * impact(grade))), ColorStop::new(1., Color::new(1., 1., 1., 0.))],
                    ))
                    .opacity(computed(move |_| {
                        let t = progress(start + LAND_AT + 0.1, 0.7);
                        if t <= 0. || t >= 1. { 0. } else { (t / 0.1).min(1.) * (1. - t).powi(2) }
                    })),
                flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(4.)).children((
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(8.)).children((
                        label(chart.name.clone(), 16.).color(paper(0.8)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }),
                        level_pill(chart, 12., false),
                    )),
                    flexbox().style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; }).gap(Size::Px(14.)).children((
                        rolling_score(record.score, start, score_size),
                        when_node(new_best, || {
                            flexbox()
                                .style(style! { flex-direction: column; flex-shrink: 0; })
                                .opacity(after)
                                .transform_list(after.map(|p| Transform(vec![TransformOp::Translate(Size::Px(12. * (1. - p)), Size::Px(0.))])))
                                .children((
                                    bold(t("ending", "new-best"), 14.),
                                    digits(Rc::<str>::from(format!("{improvement:+}")), 14.).color(paper(0.75)),
                                ))
                                .into_node()
                        }),
                    )),
                    flexbox().style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; }).gap(Size::Px(16.)).children((
                        flexbox().style(style! { flex-direction: row; align-items: baseline; }).gap(Size::Px(6.)).children((
                            label(t("ending", "accuracy"), 14.).color(paper(0.6)),
                            digits(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 16.),
                        )),
                        flexbox().style(style! { flex-direction: row; align-items: baseline; }).gap(Size::Px(6.)).children((
                            label(t("ending", "error"), 14.).color(paper(0.6)),
                            digits(Rc::<str>::from(record.std.map_or("-".to_string(), |s| format!("±{}ms", (s * 1000.).round() as i32))), 16.),
                        )),
                        when_node(clear != data::Clear::Played, move || clear_tag(clear, after)),
                    )),
                )),
                climbing_grade(record.score, record.full_combo, start, grade_side),
            ));
        // The judgments, max combo, and the RKS change in one row, each
        // sliding in after the one before.
        let mut stats: Vec<Node> = Vec::new();
        for (k, (title, count)) in [("PERFECT", record.perfect), ("GOOD", record.good), ("BAD", record.bad), ("MISS", record.miss)].into_iter().enumerate() {
            let (alpha, shift) = stagger(start + 1.0 + k as f32 * 0.07);
            stats.push(
                flexbox()
                    .opacity(alpha)
                    .transform_list(shift)
                    .children(stat(title, digits(Rc::<str>::from(count.to_string()), value).color(Brush::Solid(judgment_color(k))).into_node()))
                    .into_node(),
            );
        }
        let fill = combo.map(move |c| c / notes as f32);
        let combo_text = combo.map(move |c| Rc::<str>::from(format!("{} / {notes}", c.round() as u32)));
        let bar_w = if compact { 168. } else { 240. };
        let bar_h = if compact { 24. } else { 28. };
        let (alpha, shift) = stagger(start + 1.3);
        stats.push(
            flexbox()
                .opacity(alpha)
                .transform_list(shift)
                .children(stat(
                    t("ending", "max-combo"),
                    flexbox()
                        .style(style! { position: relative; overflow: hidden; border-radius: 999px; flex-shrink: 0; })
                        .width(Size::Px(bar_w))
                        .height(Size::Px(bar_h))
                        .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.75)))
                        .outline(Size::Px(1.), paper(0.14), Size::Px(-1.))
                        .children((
                            // White over the track...
                            flexbox()
                                .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                                .children(digits(combo_text, 13.)),
                            // ...dark over the fill, which clips a full-width copy.
                            flexbox()
                                .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; overflow: hidden; border-radius: 999px; })
                                .width(fill.map(|f| Size::Percent(f * 100.)))
                                .background(paper(1.))
                                .children(
                                    flexbox()
                                        .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; align-items: center; justify-content: center; })
                                        .width(Size::Px(bar_w))
                                        .children(digits(combo_text, 13.).color(dim(1.))),
                                ),
                        ))
                        .into_node(),
                ))
                .into_node(),
        );
        let rks_color = if rks_text.starts_with('+') { Brush::Solid(Color::from_rgba(0x8F, 0xE3, 0x9E, 255)) } else { paper(0.9) };
        let (alpha, shift) = stagger(start + 1.37);
        stats.push(
            flexbox()
                .opacity(alpha)
                .transform_list(shift)
                .children(stat(t("ending", "rks-delta"), digits(rks_text.clone(), value).color(rks_color).into_node()))
                .into_node(),
        );
        let (name, picture) = (name.clone(), picture.clone());
        flexbox()
            .style(style! { position: absolute; inset: 0px; flex-direction: column; })
            .padding_left(m.map(|m| Size::Px(m.left)))
            .padding_right(m.map(|m| Size::Px(m.right)))
            .padding_top(m.map(|m| Size::Px(m.bottom)))
            .padding_bottom(m.map(|m| Size::Px(m.bottom)))
            .gap(Size::Px(if compact { 12. } else { 20. }))
            .children((
                // You.
                flexbox().style(style! { flex-direction: row; flex-shrink: 0; }).opacity(fade).children(
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                        .style(style! { gap: {Size::Px(8.)}; padding-left: {Size::Px(4.)}; padding-right: {Size::Px(14.)}; })
                        .height(Size::Px(if compact { 36. } else { 44. }))
                        .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)))
                        .outline(Size::Px(1.), paper(0.14), Size::Px(-1.))
                        .children((avatar(picture, if compact { 14. } else { 18. }), label(name, 14.))),
                ),
                band,
                flexbox()
                    .style(style! { flex-direction: row; align-items: flex-end; flex-wrap: wrap; flex-shrink: 0; })
                    .gap(Size::Px(if compact { 20. } else { 32. }))
                    .row_gap(Size::Px(8.))
                    .children(stats),
                flexbox().style(style! { flex: 1; }),
                // What kind of play it was and its mods; Retry and Proceed.
                flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; }).gap(Size::Px(12.)).opacity(fade).children((
                    play_tags(rated, practice, mods),
                    flexbox().style(style! { flex: 1; }),
                    result_button(t("ending", "retry"), false, icons().retry.clone(), compact, || enter(Phase::Playing)),
                    result_button(t("ending", "proceed"), true, icons().proceed.clone(), compact, leave_results),
                )),
            ))
            .into_node()
    });
    let screen = flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .background(Brush::Solid(Color::new(0.05, 0.06, 0.09, 1.)))
        .transform_list(shake(grade, start))
        .children((
            // The soft art behind everything.
            blurred_cover(&chart, 0.66),
            flexbox().style(style! { position: absolute; inset: 0px; }).opacity(uncovered).children(body),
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
                        .style(style! { position: absolute; left: {Size::Px(-84.)}; right: {Size::Px(-84.)}; top: {Size::Px(-84.)}; bottom: {Size::Px(-84.)}; })
                        .children(cover(&chart, true)),
                ),
        ))
        .opacity(leave.map(|x| 1. - (x / 0.45).min(1.)))
        .into_node();
    let window_part = move |f: fn(mue_macroquad::math::Rect) -> f32| window.map(move |(r, _)| Size::Px(f(r)));
    flexbox()
        .style(style! { position: absolute; overflow: hidden; })
        .inset_left(window_part(|r| r.x))
        .inset_top(window_part(|r| r.y))
        .width(window_part(|r| r.w))
        .height(window_part(|r| r.h))
        .style(style! { border-radius: {window.map(|(_, x)| Size::Px(6. * x.min(1.) * 1.5))}; })
        // The art over the card fades into it at the end.
        .opacity(window.map(|(_, x)| 1. - ((x - 0.65) / 0.35).clamp(0., 1.)))
        .children(
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(window_part(|r| -r.x))
                .inset_top(window_part(|r| -r.y))
                .width(viewport.map(|v| Size::Px(v.width)))
                .height(viewport.map(|v| Size::Px(v.height)))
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

/// What kind of play it was (UNRATED, Practice) and the mods it used, as
/// dark chips with a hairline edge; nothing for a plain rated play.
fn play_tags(rated: bool, practice: bool, mods: [bool; 9]) -> Node {
    let h = 28.;
    let chip = || {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; justify-content: center; flex-shrink: 0; border-radius: 999px; })
            .height(Size::Px(h))
            .background(Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)))
            .outline(Size::Px(1.), paper(0.14), Size::Px(-1.))
    };
    let mut row: Vec<Node> = Vec::new();
    if !rated {
        let amber = Color::from_rgba(0xFF, 0xB0, 0x70, 255);
        let tag = if practice { t("song", "exercise") } else { Prop::Static("UNRATED".into()) };
        row.push(
            chip()
                .style(style! { gap: {Size::Px(4.)}; padding-left: {Size::Px(9.)}; padding-right: {Size::Px(12.)}; })
                .outline(Size::Px(1.), Brush::Solid(Color { a: 0.55, ..amber }), Size::Px(-1.))
                .children((glyph(&icons().warn, 14., Brush::Solid(amber)), bold(tag, 12.).color(Brush::Solid(amber))))
                .into_node(),
        );
    }
    for (k, &on) in mods.iter().enumerate() {
        if !on {
            continue;
        }
        let content: Node = match &icons().mods[k] {
            Some(texture) => glyph(texture, 16., paper(0.92)),
            // The Instant Deaths have no icon: their initials.
            None => bold(if k == 4 { "AP" } else { "FC" }, 12.).color(paper(0.92)).into_node(),
        };
        row.push(chip().width(Size::Px(h)).children(content).into_node());
    }
    flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 1; min-width: 0px; flex-wrap: wrap; }).gap(Size::Px(4.)).children(row).into_node()
}

/// The clear a play reached (Full Combo, All Perfect) in its color, shown
/// once the grade has landed.
fn clear_tag(clear: data::Clear, shown: ReadSignal<f32>) -> Node {
    let color = clear.color();
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: 999px; })
        .style(style! { padding: {(Size::Px(10.), Size::Px(0.))}; })
        .height(Size::Px(24.))
        .background(Brush::Solid(Color { a: 0.18, ..color }))
        .outline(Size::Px(1.), Brush::Solid(Color { a: 0.7, ..color }), Size::Px(-1.))
        .opacity(shown)
        .transform_list(shown.map(|p| {
            let s = 0.8 + 0.2 * p;
            Transform(vec![TransformOp::Scale(s, s)])
        }))
        .children(bold(if clear == data::Clear::AllPerfect { "ALL PERFECT" } else { "FULL COMBO" }, 12.).color(Brush::Solid(color)))
        .into_node()
}

/// A node only when `on`.
fn when_node(on: bool, build: impl FnOnce() -> Node) -> Node {
    if on { build() } else { flexbox().style(style! { display: none; }).into_node() }
}

/// Opacity and a slide from the left for a row appearing at `at`.
fn stagger(at: f32) -> (ReadSignal<f32>, ReadSignal<Transform>) {
    let p = computed(move |_| cubic_out(progress(at, 0.4)));
    (p, p.map(|p| Transform(vec![TransformOp::Translate(Size::Px(-28. * (1. - p)), Size::Px(0.))])))
}

/// Phira's pills, as on the song screen: the main action white, the other
/// glass.
fn result_button(text: Prop<Rc<str>>, main: bool, texture: mue_macroquad::paint::shader::SharedTexture, compact: bool, action: impl Fn() + 'static) -> Node {
    let ink = if main { chosen_text() } else { paper(1.) };
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; box-shadow: 0px 2px 10px rgba(0, 0, 0, 0.45); })
        .style(style! { gap: {Size::Px(8.)}; })
        .width(Size::Px(if compact { 132. } else { 152. }))
        .height(Size::Px(if compact { 44. } else { 52. }))
        .background(if main { paper(1.) } else { Brush::Solid(Color::new(0.03, 0.035, 0.05, 0.78)) })
        .outline(Size::Px(1.), paper(if main { 0. } else { 0.16 }), Size::Px(-1.))
        .on_activate(action)
        .children((glyph(&texture, if compact { 22. } else { 28. }, ink.clone()), bold(text, 14.).color(ink)))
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
