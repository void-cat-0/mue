//! A chart's song screen. The tapped card grows to fill the window (0.4 s,
//! quartic out) under a dark wash, then the screen rises in: badges, title,
//! and credits at the bottom left; your best and the Play pill at the
//! bottom right; panel toggles at the top. Leaderboard, Info, and Mods open
//! as panels that slide in from the right. Closing shrinks the art back
//! into its card.
use super::data::{CHARTS, Grade, JUDGMENTS, State, ago, difficulty_color, leaderboard, note_count};
use super::widgets::{avatar, card, fade_scroll, grade_badge, level_pill, panel, rating, stat, state_badge};
use super::{
    animate_for, black, bold, chosen_text, cubic_out, digits, glyph, icons, illustration, illustration_art,
    label, now, progress, quart_out, shell, slate, u, white,
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    math::Rect,
    node::when,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};
use std::rc::Rc;

const TRANSIT: f32 = 0.4;
const SIDE_TIME: f32 = 0.32;

/// The open song screen: chart, the card's rect, when the grow or shrink
/// started, and whether it is closing.
#[derive(Clone, Copy, PartialEq)]
struct Open {
    chart: usize,
    from: Rect,
    start: f32,
    closing: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Leaderboard,
    Info,
    Mods,
}

/// Phira's mods: name, description, group color.
const MODS: [(&str, &str, [u8; 3]); 9] = [
    ("Autoplay", "Results will not be submitted when enabled.", [0x66, 0xCC, 0xFF]),
    ("Mirror", "Mirrors the chart by the X-axis.", [0x8C, 0x66, 0xFF]),
    ("Fade-In", "Notes fade in as they approach the judgment line.", [0xFF, 0x66, 0x66]),
    ("Fade-Out", "Notes fade out as they approach the judgment line.", [0xFF, 0x66, 0x66]),
    ("Instant Death (AP)", "Fail on any judgment below Perfect.", [0xFF, 0x66, 0x66]),
    ("Instant Death (FC)", "Fail if the combo is broken.", [0xFF, 0x66, 0x66]),
    ("Nightcore", "Plays the chart at higher speed.", [0xFF, 0x66, 0xAB]),
    ("Rainbow", "Makes your game a little more colorful.", [0xFF, 0x66, 0xAB]),
    ("No Shader", "Disables shader effects. Scores can't be uploaded.", [0xFF, 0xCC, 0x22]),
];
/// Mods that cannot both be on: Fade-In/Fade-Out, the two Instant Deaths.
const CONFLICTS: [(usize, usize); 2] = [(2, 3), (4, 5)];
/// Mods whose scores are not submitted.
const UNRANKED: [usize; 2] = [0, 8];

thread_local! {
    static OPEN: Signal<Option<Open>> = Scope::null().run(|| signal(None));
    /// The side panel, when it opened or started closing, and whether closing.
    static SIDE: Signal<Option<(Side, f32, bool)>> = Scope::null().run(|| signal(None));
    /// When play was pressed.
    static PLAYING: Signal<Option<f32>> = Scope::null().run(|| signal(None));
    static ACTIVE_MODS: Signal<[bool; 9]> = Scope::null().run(|| signal([false; 9]));
}

fn state() -> Signal<Option<Open>> {
    OPEN.with(|open| *open)
}

fn side() -> Signal<Option<(Side, f32, bool)>> {
    SIDE.with(|side| *side)
}

fn mods() -> Signal<[bool; 9]> {
    ACTIVE_MODS.with(|mods| *mods)
}

/// Grow `chart`'s card from `from` (window pixels) into its song screen.
pub fn open(chart: usize, from: Rect) {
    if state().get_untracked().is_some() {
        return;
    }
    state().set(Some(Open { chart, from, start: now(), closing: false }));
    shell().song.set(Some(chart));
    animate_for(TRANSIT + 0.8);
}

/// Close the song screen (or its side panel first).
pub fn close() {
    if let Some((which, _, false)) = side().get_untracked() {
        side().set(Some((which, now(), true)));
        animate_for(SIDE_TIME);
        return;
    }
    let Some(open) = state().get_untracked().filter(|open| !open.closing) else { return };
    state().set(Some(Open { start: now(), closing: true, ..open }));
    animate_for(TRANSIT + 0.1);
}

/// Whether `chart`'s card is the one open as the song screen (its card is
/// hidden meanwhile).
pub fn opened_from(chart: usize) -> ReadSignal<bool> {
    let open = state();
    computed(move |_| open.get().is_some_and(|open| open.chart == chart))
}

/// Open `which`, or close it when it is the open one.
fn toggle_side(which: Side) {
    match side().get_untracked() {
        Some((open, _, false)) if open == which => close(),
        _ => {
            side().set(Some((which, now(), false)));
            animate_for(SIDE_TIME);
        }
    }
}

/// The growing (or shrinking) art and its wash; at rest it drifts slowly.
fn transit(viewport: ReadSignal<mue_macroquad::app::viewport::Viewport>) -> Node {
    let open = state();
    let geometry = computed(move |_| {
        let open = open.get()?;
        let v = viewport.get();
        let x = progress(open.start, TRANSIT);
        if open.closing && x >= 1. {
            return None;
        }
        let p = if open.closing { (1. - x).powi(4) } else { quart_out(x) };
        let to = Rect::new(0., 0., v.width, v.height);
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let r = Rect::new(lerp(open.from.x, to.x), lerp(open.from.y, to.y), lerp(open.from.w, to.w), lerp(open.from.h, to.h));
        Some((r, p, open.chart))
    });
    // Clear the state once the shrink has finished.
    watch(geometry, move |geometry| {
        if geometry.get().is_none() && open.get_untracked().is_some_and(|o| o.closing) {
            open.set(None);
            shell().song.set(None);
            side().set(None);
        }
    });
    let part = move |f: fn(Rect) -> f32| geometry.map(move |g| Size::Px(g.map_or(0., |(r, _, _)| f(r))));
    let chart = geometry.map(|g| g.map_or(0, |(_, _, chart)| chart));
    // A slow drift of the art (scale 1 to 1.04 over 20 s), as on a cover.
    let time = use_time();
    let drift = time.map(|t| {
        let s = 1.02 + 0.02 * (t * std::f32::consts::TAU / 20.).sin();
        Transform(vec![TransformOp::Scale(s, s)])
    });
    flexbox()
        .style(style! {
            position: absolute; overflow: hidden;
            display: {geometry.map(|g| if g.is_some() { Display::Flex } else { Display::None })};
            border-radius: {geometry.map(|g| u(0.02 * (1. - g.map_or(1., |(_, p, _)| p))))};
        })
        .inset_left(part(|r| r.x))
        .inset_top(part(|r| r.y))
        .width(part(|r| r.w))
        .height(part(|r| r.h))
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .background(chart.map(illustration))
                .transform_list(drift)
                .children(map_keyed(chart.map(|c| Rc::<[usize]>::from([c])), |c| *c, |c| illustration_art(*c))),
            flexbox().style(style! { position: absolute; inset: 0px; background: {black(0.55)}; }),
        ))
        .into_node()
}

/// A pill that toggles a side panel; white while its panel is open.
fn panel_toggle(text: &'static str, which: Side) -> Node {
    let on = side().map(move |s| s.is_some_and(|(open, _, closing)| open == which && !closing));
    let icons = icons();
    let icon = match which {
        Side::Leaderboard => icons.leaderboard.clone(),
        Side::Info => icons.info.clone(),
        Side::Mods => icons.r#mod.clone(),
    };
    card()
        .style(style! {
            flex-direction: row; align-items: center; border-radius: 999px;
            background: {on.map(|on| if on { white(1.) } else { black(0.4) })};
        })
        .style(style! { gap: {u(0.01)}; padding: {(u(0.022), Size::Px(0.))}; })
        .height(u(0.07))
        .on_activate(move || toggle_side(which))
        .children((
            image(icon)
                .object_fill()
                .style(style! { flex-shrink: 0; })
                .width(u(0.034))
                .height(u(0.034))
                .color(on.map(|on| if on { chosen_text() } else { white(1.) })),
            label(text, 0.46).color(on.map(|on| if on { chosen_text() } else { white(1.) })),
        ))
        .into_node()
}

fn top_bar(chart: usize, start: ReadSignal<f32>) -> Node {
    let favorite = signal(chart.is_multiple_of(3));
    let (alpha, lift) = rise(start, 0.);
    flexbox()
        .opacity(alpha)
        .transform_list(lift)
        .style(style! { position: absolute; flex-direction: row; align-items: center; })
        .style(style! { right: {u(0.03)}; top: {u(0.045)}; gap: {u(0.014)}; })
        .children((
            panel_toggle("Leaderboard", Side::Leaderboard),
            panel_toggle("Info", Side::Info),
            panel_toggle("Mods", Side::Mods),
            card()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; background: {black(0.4)}; })
                .width(u(0.07))
                .height(u(0.07))
                .on_activate(move || {
                    favorite.toggle();
                    if favorite.get_untracked() {
                        super::note("Added to favorites (long press to manage)");
                    }
                })
                .children((
                    when(favorite, || glyph(&super::icons().star, 0.045, Brush::Solid(Color::from_rgba(255, 193, 7, 255)))),
                    when(favorite.map(|on| !on), || glyph(&super::icons().star_outline, 0.045, white(1.))),
                )),
        ))
        .into_node()
}

/// Rises 0.04 units and fades in `delay` seconds after the screen appears.
fn rise(start: ReadSignal<f32>, delay: f32) -> (Prop<f32>, Prop<Transform>) {
    let p = computed(move |_| cubic_out(progress(start.get() + delay, 0.45)));
    (
        p.map(|p| p).into(),
        p.map(|p| Transform(vec![TransformOp::Translate(Size::Px(0.), u(0.04 * (1. - p)))])).into(),
    )
}

/// Badges, title, credits, and secondary actions.
fn info_block(chart: usize, start: ReadSignal<f32>) -> Node {
    let c = &CHARTS[chart];
    let (alpha, lift) = rise(start, 0.08);
    let credit = |key: &'static str, value: &'static str| {
        flexbox()
            .style(style! { flex-direction: row; gap: {u(0.008)}; flex-shrink: 0; })
            .children((label(key, 0.42).color(white(0.5)), label(value, 0.42)))
    };
    let ghost = |text: &'static str, message: &'static str| {
        card()
            .style(style! { align-items: center; justify-content: center; border-radius: 999px; background: {black(0.35)}; })
            .style(style! { padding: {(u(0.024), Size::Px(0.))}; })
            .outline(Size::Px(1.), white(0.25), Size::Px(-1.))
            .height(u(0.07))
            .on_activate(move || super::note(message))
            .children(label(text, 0.44))
    };
    flexbox()
        .style(style! { position: absolute; flex-direction: column; })
        .style(style! { left: {u(0.06)}; bottom: {u(0.06)}; gap: {u(0.014)}; max-width: 55%; })
        .opacity(alpha)
        .transform_list(lift)
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; })
                .style(style! { gap: {u(0.012)}; })
                .children((state_badge(c.state, 0.4), level_pill(c, 0.42, true), rating(c, 0.42, true))),
            bold(c.name, 1.3).style(style! { text-overflow: ellipsis; }),
            flexbox()
                .style(style! { flex-direction: row; flex-wrap: wrap; })
                .style(style! { gap: {u(0.024)}; })
                .children((credit("Music", c.composer), credit("Illustration", c.illustrator), credit("Chart", c.charter))),
            flexbox()
                .style(style! { flex-direction: row; })
                .style(style! { gap: {u(0.012)}; margin-top: {u(0.01)}; })
                .children((
                    ghost("Practice", "Practice plays a section on loop"),
                    ghost("Adjust offset", "Opens offset calibration for this chart"),
                )),
        ))
        .into_node()
}

/// Your best and the Play pill.
fn play_block(chart: usize, start: ReadSignal<f32>) -> Node {
    let c = &CHARTS[chart];
    let (alpha, lift) = rise(start, 0.16);
    let active = mods();
    let unranked = active.map(|m| UNRANKED.iter().any(|&k| m[k]));
    let count = active.map(|m| m.iter().filter(|on| **on).count());
    let me = leaderboard(chart).into_iter().find(|e| e.me).map(|e| e.rank);
    let best_card = match c.best {
        Some(best) => {
            let grade = Grade::of(best.score, best.full_combo);
            panel()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: {u(0.02)}; padding: {(u(0.022), u(0.016))}; })
                .children((
                    glyph(&icons().ranks[grade.badge()], 0.13, white(1.)),
                    flexbox().style(style! { flex-direction: column; gap: {u(0.004)}; }).children((
                        label("MY BEST", 0.32).letter_spacing(u(0.003)).color(white(0.55)),
                        digits(Rc::<str>::from(format!("{:07}", best.score)), 0.85),
                        label(
                            Rc::<str>::from(format!(
                                "{:.2}%{}  ·  {}",
                                best.accuracy,
                                if best.full_combo { "  ·  FC" } else { "" },
                                ago(best.days * 24 + 1)
                            )),
                            0.4,
                        )
                        .color(white(0.75)),
                        label(Rc::<str>::from(me.map_or("Not ranked".into(), |r| format!("#{r} global"))), 0.38).color(white(0.55)),
                    )),
                ))
                .into_node()
        }
        None => panel()
            .style(style! { padding: {(u(0.024), u(0.02))}; })
            .children(label("Not played yet. Be the first!", 0.44).color(white(0.75)))
            .into_node(),
    };
    let play = card()
        .style(style! {
            flex-direction: row; align-items: center; justify-content: center;
            border-radius: 999px; background: {white(1.)};
            transition: 160ms ease-out;
            hover { transform: scale(1.03); }
        })
        .style(style! { gap: {u(0.016)}; })
        .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
        .height(u(0.11))
        .on_activate(|| {
            PLAYING.with(|p| p.set(Some(now())));
            animate_for(2.4);
        })
        .children((
            glyph(&icons().play, 0.06, chosen_text()),
            bold("PLAY", 0.7).letter_spacing(u(0.006)).color(chosen_text()),
            when(count.map(|n| n > 0), move || {
                label(rstr!("{} mods", count.get()), 0.38).color(Brush::Solid(Color::new(0.4, 0.4, 0.4, 1.)))
            }),
        ));
    flexbox()
        .style(style! { position: absolute; flex-direction: column; align-items: stretch; })
        .style(style! { right: {u(0.06)}; bottom: {u(0.06)}; gap: {u(0.016)}; })
        .width(u(0.6))
        .opacity(alpha)
        .transform_list(lift)
        .children((
            best_card,
            when(unranked, || {
                label("Scores won't be submitted with these mods", 0.36)
                    .color(Brush::Solid(Color::from_rgba(0xFF, 0x9A, 0x9A, 255)))
                    .style(style! { text-align: center; })
            }),
            play,
        ))
        .into_node()
}

/// The side panel frame: a wash over the screen and a panel that slides in
/// from the right on a gradient that darkens toward the edge.
fn side_panel(which: Side, width: f32, content: Node) -> Node {
    let side = side();
    let p = computed(move |_| match side.get() {
        Some((open, start, closing)) if open == which => {
            let e = cubic_out(progress(start, SIDE_TIME));
            if closing { 1. - e } else { e }
        }
        _ => 0.,
    });
    watch(p, move |p| {
        if p.get() <= 0. && side.get_untracked().is_some_and(|(open, _, closing)| open == which && closing) {
            side.set(None);
        }
    });
    let visible = p.map(|p| if p > 0. { Display::Flex } else { Display::None });
    flexbox()
        .style(style! { position: absolute; inset: 0px; display: {visible}; })
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; background: {p.map(|p| black(0.5 * p))}; })
                .on_activate(close),
            flexbox()
                .style(style! {
                    position: absolute; top: 0px; bottom: 0px; right: 0px; flex-direction: column;
                    transform: {p.map(move |p| Transform(vec![TransformOp::Translate(u((1. - p) * (width + 0.04)), Size::Px(0.))]))};
                })
                .style(style! { width: {u(width)}; padding: {(u(0.04), u(0.15), u(0.03), u(0.04))}; })
                .background(p.map(|p| Brush::Solid(Color::new(0.04, 0.05, 0.07, 0.86 * p))))
                .children(content),
        ))
        .into_node()
}

/// Leaderboard: scope and metric, ranked rows that expand into a score
/// breakdown, and your own row pinned at the bottom.
fn leaderboard_panel(chart: usize) -> Node {
    let scope = signal(0usize);
    let purity = signal(false);
    let expanded: Signal<Option<usize>> = signal(None);
    let started = now();
    let rows = leaderboard(chart);
    let mine = rows.iter().find(|e| e.me).cloned();
    let notes = note_count(chart);
    let pill = |text: &'static str, on: ReadSignal<bool>, action: Rc<dyn Fn()>| {
        card()
            .style(style! {
                align-items: center; justify-content: center; border-radius: 999px;
                background: {on.map(|on| if on { white(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.07)) })};
            })
            .style(style! { padding: {(u(0.018), Size::Px(0.))}; })
            .height(u(0.055))
            .on_activate(move || action())
            .children(label(text, 0.4).color(on.map(|on| if on { chosen_text() } else { white(0.8) })))
            .into_node()
    };
    let row_view = move |entry: &super::data::Entry, index: usize, pinned: bool| {
        let entry = entry.clone();
        let rank = entry.rank;
        let grade = Grade::of(entry.score, entry.full_combo);
        let motion = computed(move |_| cubic_out(progress(started + index.min(12) as f32 * 0.03, 0.5)));
        let trophy = match rank {
            1 => Some(Color::from_rgba(0xFF, 0xD7, 0x00, 255)),
            2 => Some(Color::from_rgba(0xC0, 0xC0, 0xC0, 255)),
            3 => Some(Color::from_rgba(0xCD, 0x7F, 0x32, 255)),
            _ => None,
        };
        let open = expanded.map(move |e| e == Some(rank));
        let detail = {
            let judgments = entry.judgments;
            let max_combo = entry.max_combo;
            let deviation = entry.deviation;
            presence(open, move || {
                let total: u32 = judgments.iter().sum::<u32>().max(1);
                let bar = judgments
                    .iter()
                    .enumerate()
                    .map(|(k, &n)| {
                        let [r, g, b] = JUDGMENTS[k].1;
                        flexbox()
                            .style(style! { height: 100%; })
                            .style(style! { flex-grow: {n as f32 / total as f32}; })
                            .background(Brush::Solid(Color::from_rgba(r, g, b, 255)))
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                let tiles = judgments
                    .iter()
                    .enumerate()
                    .map(|(k, &n)| stat(JUDGMENTS[k].0, Rc::<str>::from(n.to_string()), 0.48))
                    .collect::<Vec<_>>();
                flexbox()
                    .style(style! { flex-direction: column; })
                    .style(style! { gap: {u(0.012)}; padding: {(u(0.13), u(0.004), u(0.02), u(0.02))}; })
                    .children((
                        flexbox()
                            .style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; })
                            .height(u(0.014))
                            .children(bar),
                        flexbox().style(style! { flex-direction: row; justify-content: space-between; }).children(tiles),
                        label(rstr!("Max combo {max_combo} / {notes}  ·  Purity ±{deviation:.1} ms"), 0.38).color(white(0.65)),
                    ))
            })
            .collapse(true)
        };
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; border-radius: {u(0.012)}; })
            .style(style! { opacity: {motion.map(|p| p)}; })
            .transform_list(motion.map(|p| Transform(vec![TransformOp::Translate(Size::Px(0.), u(0.06 * (1. - p)))])))
            .background(if pinned || entry.me { slate(1.) } else { black(0.) })
            .children((
                card()
                    .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.012)}; })
                    .style(style! { gap: {u(0.016)}; padding: {(u(0.016), Size::Px(0.))}; })
                    .height(u(0.11))
                    .on_activate(move || expanded.update(|e| *e = if *e == Some(rank) { None } else { Some(rank) }))
                    .children((
                        digits(Rc::<str>::from(format!("#{rank}")), 0.5)
                            .color(trophy.map_or(white(0.9), Brush::Solid))
                            .style(style! { text-align: center; })
                            .width(u(0.07)),
                        avatar(entry.player, 0.035),
                        label(entry.player, 0.48).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                        grade_badge(grade, 0.05),
                        flexbox().style(style! { flex-direction: column; align-items: flex-end; gap: {u(0.002)}; }).children((
                            digits(
                                purity.map(move |p| {
                                    Rc::<str>::from(if p { format!("±{:.1}ms", entry.deviation) } else { format!("{:07}", entry.score) })
                                }),
                                0.55,
                            ),
                            label(
                                Rc::<str>::from(format!(
                                    "{:.2}%  ·  {}  ·  {}",
                                    entry.accuracy,
                                    if entry.full_combo { "FC".to_string() } else { format!("x{}", entry.max_combo) },
                                    ago(entry.hours)
                                )),
                                0.34,
                            )
                            .color(white(0.6)),
                        )),
                    )),
                detail,
            ))
            .into_node()
    };
    let list = rows.iter().enumerate().map(|(i, e)| row_view(e, i, false)).collect::<Vec<_>>();
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; })
        .style(style! { gap: {u(0.016)}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: {u(0.01)}; })
                .children((
                    bold("Leaderboard", 0.85).style(style! { flex: 1; }),
                    pill("Global", scope.map(|s| s == 0), Rc::new(move || scope.set(0))),
                    pill("Friends", scope.map(|s| s == 1), Rc::new(move || scope.set(1))),
                    pill("Local", scope.map(|s| s == 2), Rc::new(move || scope.set(2))),
                    flexbox().width(u(0.01)),
                    pill("Score", purity.map(|p| !p), Rc::new(move || purity.set(false))),
                    pill("Purity", purity.map(|p| p), Rc::new(move || purity.set(true))),
                )),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(list)),
            match mine {
                Some(me) => row_view(&me, 0, true),
                None => label("You have no record on this chart yet.", 0.42).color(white(0.6)).into_node(),
            },
        ))
        .into_node()
}

/// Info: credits, difficulty on the color scale, state, rating, tags, and
/// your stats on this chart.
fn info_panel(chart: usize) -> Node {
    let c = &CHARTS[chart];
    let section = |title: &'static str, content: Node| {
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; })
            .style(style! { gap: {u(0.012)}; })
            .children((label(title, 0.34).letter_spacing(u(0.003)).color(white(0.5)), content))
            .into_node()
    };
    let pair = |key: &'static str, value: Rc<str>| {
        flexbox()
            .style(style! { flex-direction: row; })
            .style(style! { gap: {u(0.02)}; })
            .children((label(key, 0.46).color(white(0.55)).width(u(0.2)), label(value, 0.46).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
            .into_node()
    };
    // The difficulty bar: the scale from 1 to 17, with a marker.
    let stops = (0..=16)
        .map(|k| {
            flexbox()
                .style(style! { flex: 1; height: 100%; })
                .background(Brush::Solid(difficulty_color(1. + k as f32)))
                .into_node()
        })
        .collect::<Vec<_>>();
    let marker = ((c.difficulty - 1.) / 16.).clamp(0., 1.) * 100.;
    let difficulty = flexbox()
        .style(style! { flex-direction: column; })
        .style(style! { gap: {u(0.012)}; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).style(style! { gap: {u(0.012)}; }).children((
                level_pill(c, 0.44, true),
                label(rstr!("{} notes", note_count(chart)), 0.42).color(white(0.65)),
            )),
            flexbox()
                .style(style! { position: relative; flex-direction: row; overflow: visible; })
                .height(u(0.012))
                .children((
                    flexbox().style(style! { flex-direction: row; width: 100%; height: 100%; overflow: hidden; border-radius: 999px; }).children(stops),
                    flexbox()
                        .style(style! { position: absolute; border-radius: 999px; background: #ffffff; })
                        .style(style! { left: {Size::Percent(marker)}; top: {u(-0.008)}; margin-left: {u(-0.004)}; })
                        .width(u(0.008))
                        .height(u(0.028)),
                )),
        ))
        .into_node();
    let tags = flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; })
        .style(style! { gap: {u(0.008)}; })
        .children(
            c.tags
                .iter()
                .map(|tag| {
                    flexbox()
                        .style(style! { border-radius: 999px; })
                        .style(style! { padding: {(u(0.016), u(0.006))}; })
                        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)))
                        .children(label(Rc::<str>::from(format!("#{tag}")), 0.4))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node();
    let yours = match c.best {
        Some(best) => flexbox()
            .style(style! { flex-direction: row; })
            .style(style! { gap: {u(0.04)}; })
            .children((
                stat("BEST", Rc::<str>::from(format!("{:07}", best.score)), 0.55),
                stat("ACCURACY", Rc::<str>::from(format!("{:.2}%", best.accuracy)), 0.55),
                stat("PLAYS", Rc::<str>::from(format!("{}", 3 + chart % 11)), 0.55),
            ))
            .into_node(),
        None => label("Not played yet", 0.44).color(white(0.6)).into_node(),
    };
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: {u(0.04)}; padding: {(Size::Px(0.), Size::Px(0.), u(0.04), Size::Px(0.))}; })
                .children((
                    bold("Info", 0.85),
                    section(
                        "CREDITS",
                        flexbox().style(style! { flex-direction: column; }).style(style! { gap: {u(0.01)}; }).children((
                            pair("Music", c.composer.into()),
                            pair("Illustration", c.illustrator.into()),
                            pair("Chart", c.charter.into()),
                            flexbox().style(style! { flex-direction: row; align-items: center; }).style(style! { gap: {u(0.012)}; margin-top: {u(0.008)}; }).children((
                                avatar(c.charter, 0.03),
                                label(Rc::<str>::from(format!("Uploaded by {}", c.charter)), 0.42).color(white(0.75)),
                            )),
                        )).into_node(),
                    ),
                    section("DIFFICULTY", difficulty),
                    section(
                        "STATUS",
                        flexbox().style(style! { flex-direction: row; align-items: center; }).style(style! { gap: {u(0.012)}; }).children((
                            state_badge(c.state, 0.42),
                            label(Rc::<str>::from(format!("Updated {} ago", ago(48 + chart as u32 * 37))), 0.42).color(white(0.65)),
                        )).into_node(),
                    ),
                    section(
                        "RATING",
                        flexbox().style(style! { flex-direction: row; align-items: center; }).style(style! { gap: {u(0.012)}; }).children((
                            bold(Rc::<str>::from(format!("{:.2}", c.rating)), 0.9),
                            label(Rc::<str>::from(format!("/ 5.00  ·  {} votes", super::data::compact(c.votes))), 0.42).color(white(0.65)),
                        )).into_node(),
                    ),
                    section("TAGS", tags),
                    section("YOUR STATS", yours),
                    when(c.state == State::Unreviewed, || {
                        label("This chart hasn't been reviewed yet.", 0.42).color(white(0.55))
                    }),
                )),
        )
        .into_node()
}

/// Mods: cards that switch on and off, conflicts that turn their partner
/// off, and a warning while scores won't be submitted.
fn mods_panel() -> Node {
    let active = mods();
    let cards = MODS
        .iter()
        .enumerate()
        .map(|(k, (name, about, [r, g, b]))| {
            let on = active.map(move |m| m[k]);
            let tint = Color::from_rgba(*r, *g, *b, 255);
            card()
                .style(style! {
                    flex-direction: row; align-items: center; flex-shrink: 0;
                    border-radius: {u(0.012)};
                    background: {on.map(|on| if on { white(1.) } else { black(0.35) })};
                })
                .style(style! { gap: {u(0.018)}; padding: {(u(0.02), u(0.016))}; })
                .on_activate(move || {
                    let mut turned_off = None;
                    active.update(|m| {
                        m[k] = !m[k];
                        if m[k] {
                            for &(a, b) in &CONFLICTS {
                                let other = if a == k { Some(b) } else if b == k { Some(a) } else { None };
                                if let Some(other) = other.filter(|&o| m[o]) {
                                    m[other] = false;
                                    turned_off = Some(other);
                                }
                            }
                        }
                    });
                    if let Some(other) = turned_off {
                        super::note(format!("{} turned off (it conflicts)", MODS[other].0));
                    }
                })
                .children((
                    flexbox()
                        .style(style! { border-radius: 999px; flex-shrink: 0; })
                        .width(u(0.022))
                        .height(u(0.022))
                        .background(Brush::Solid(tint)),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).style(style! { gap: {u(0.004)}; }).children((
                        bold(*name, 0.5).color(on.map(|on| if on { chosen_text() } else { white(1.) })),
                        label(*about, 0.36).text_wrap(true).color(on.map(|on| if on { Brush::Solid(Color::new(0.35, 0.35, 0.35, 1.)) } else { white(0.6) })),
                    )),
                    label(on.map(|on| Rc::<str>::from(if on { "On" } else { "Off" })), 0.42)
                        .color(on.map(|on| if on { chosen_text() } else { white(0.6) })),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let count = active.map(|m| m.iter().filter(|on| **on).count());
    let unranked = active.map(|m| UNRANKED.iter().any(|&k| m[k]));
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; })
        .style(style! { gap: {u(0.016)}; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).children((
                bold("Mods", 0.85).style(style! { flex: 1; }),
                label(rstr!("{} on", count.get()), 0.42).color(white(0.6)),
                flexbox().width(u(0.02)),
                card()
                    .style(style! { border-radius: 999px; })
                    .style(style! { padding: {(u(0.016), u(0.008))}; })
                    .on_activate(move || active.set([false; 9]))
                    .children(label("Clear all", 0.42)),
            )),
            when(unranked, || {
                flexbox()
                    .style(style! { border-radius: {u(0.01)}; })
                    .style(style! { padding: {(u(0.018), u(0.012))}; })
                    .background(Brush::Solid(Color::new(1., 0.35, 0.35, 0.2)))
                    .children(label("Scores won't be submitted", 0.42).color(Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0xB0, 255))))
            }),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).style(style! { gap: {u(0.012)}; }).children(cards)),
        ))
        .into_node()
}

/// After play: a sheet of the art slides up, holds with a spinner, and
/// slides away (the demo has no gameplay).
fn play_sheet(chart: usize) -> Node {
    let playing = PLAYING.with(|p| *p);
    let shift = computed(move |_| {
        let Some(start) = playing.get() else { return 1. };
        let up = cubic_out(progress(start + 0.2, 0.4));
        let down = cubic_out(progress(start + 1.8, 0.4));
        1. - up + down
    });
    watch(shift, move |shift| {
        if let Some(start) = playing.get_untracked()
            && shift.get() >= 1.
            && now() - start > 2.
        {
            playing.set(None);
            super::note("Gameplay is not part of this demo");
        }
    });
    flexbox()
        .style(style! {
            position: absolute; inset: 0px; align-items: center; justify-content: center;
            display: {shift.map(|s| if s < 1. { Display::Flex } else { Display::None })};
            transform: {shift.map(|s| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Percent(100. * s))]))};
        })
        .background(illustration(chart))
        .children((
            flexbox().style(style! { position: absolute; inset: 0px; background: {black(0.5)}; }),
            flexbox().style(style! { flex-direction: column; align-items: center; }).style(style! { gap: {u(0.03)}; }).children((
                spinner().style(style! { color: #ffffff; }),
                bold(CHARTS[chart].name, 0.9),
                label("Loading…", 0.5).color(white(0.7)),
            )),
        ))
        .into_node()
}

pub fn view() -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let open = state();
    // The screen appears once the art has grown, and goes at once when
    // closing.
    let content = computed(move |_| {
        let open = open.get()?;
        (!open.closing).then_some(open.chart)
    });
    let appeared = computed(move |_| open.get().map_or(0., |o| o.start + TRANSIT * 0.7));
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            display: {open.map(|o| if o.is_some() { Display::Flex } else { Display::None })};
        })
        .children((
            transit(viewport),
            map_keyed(
                content.map(|c| c.into_iter().collect::<Rc<[usize]>>()),
                |c| *c,
                move |&chart| {
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                        .children((
                            info_block(chart, appeared),
                            play_block(chart, appeared),
                            side_panel(Side::Leaderboard, 1.1, leaderboard_panel(chart)),
                            side_panel(Side::Info, 0.9, info_panel(chart)),
                            side_panel(Side::Mods, 0.95, mods_panel()),
                            top_bar(chart, appeared),
                            play_sheet(chart),
                        ))
                },
            ),
            // The back arrow, above everything on this screen.
            flexbox()
                .style(style! { position: absolute; display: {content.map(|c| if c.is_some() { Display::Flex } else { Display::None })}; })
                .inset_left(u(0.03))
                .inset_top(u(0.04))
                .on_activate(close)
                .children(glyph(&icons().back, 0.08, white(1.))),
        ))
        .into_node()
}
