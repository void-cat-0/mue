//! A chart's song screen. The tapped card grows to fill the window (0.4 s,
//! quartic out) under a dark wash, then the screen rises in: badges, title,
//! credits, and the uploader at the bottom left; your best and the Play
//! pill at the bottom right; panel toggles at the top. Leaderboard, Info,
//! and Mods open as panels that slide in from the right. Closing shrinks
//! the art back into its card.
use super::data::{self, Chart, Clear, JUDGMENTS, Record, State, difficulty_color, judgment_color};
use super::net::{self, Load};
use super::widgets::{
    avatar, card, caption, cover, fade_scroll, icon, icon_button, level_pill, notice, panel, player_avatar, player_name,
    rank_badge, rating, segmented, skeleton, skeleton_circle, stat, state_badge, switch,
};
use super::{animate_for, black, bold, chosen_text, cubic_out, digits, glyph, icons, label, now, progress, quart_out, shell, slate, u, white};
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
#[derive(Clone, PartialEq)]
struct Open {
    chart: Rc<Chart>,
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

/// Phira's mods: name, description.
pub const MODS: [(&str, &str); 9] = [
    ("Autoplay", "Plays the chart for you"),
    ("Mirror", "Flips the chart left to right"),
    ("Fade In", "Notes appear close to the line"),
    ("Fade Out", "Notes vanish before the line"),
    ("Instant Death (AP)", "Fails on anything below Perfect"),
    ("Instant Death (FC)", "Fails when the combo breaks"),
    ("Nightcore", "Faster and higher"),
    ("Rainbow", "Colors the notes"),
    ("No Shader", "Turns shader effects off"),
];
/// Mods that cannot both be on: Fade In/Fade Out, the two Instant Deaths.
const CONFLICTS: [(usize, usize); 2] = [(2, 3), (4, 5)];
/// Mods whose plays are unrated.
pub const UNRANKED: [usize; 2] = [0, 8];

thread_local! {
    static OPEN: Signal<Option<Open>> = Scope::null().run(|| signal(None));
    /// The side panel, when it opened or started closing, and whether closing.
    static SIDE: Signal<Option<(Side, f32, bool)>> = Scope::null().run(|| signal(None));
    static ACTIVE_MODS: Signal<[bool; 9]> = Scope::null().run(|| signal([false; 9]));
    /// The open chart's leaderboard.
    static BOARD: Signal<Load<Rc<[Record]>>> = Scope::null().run(|| signal(Load::Loading));
}

fn state() -> Signal<Option<Open>> {
    OPEN.with(|open| *open)
}

fn side() -> Signal<Option<(Side, f32, bool)>> {
    SIDE.with(|side| *side)
}

pub fn mods() -> Signal<[bool; 9]> {
    ACTIVE_MODS.with(|mods| *mods)
}

fn board() -> Signal<Load<Rc<[Record]>>> {
    BOARD.with(|board| *board)
}

/// The open chart's note count: from a leaderboard record, or estimated.
pub fn notes(chart: &Chart) -> u32 {
    if chart.local() {
        return data::demo_notes(chart);
    }
    board()
        .get_clone_untracked()
        .ready()
        .and_then(|rows| rows.first().map(Record::notes))
        .filter(|&n| n > 0)
        .unwrap_or((600. + chart.difficulty * 60.) as u32)
}

/// Grow `chart`'s card from `from` (window pixels) into its song screen.
pub fn open(chart: Rc<Chart>, from: Rect) {
    if state().get_clone_untracked().is_some() {
        return;
    }
    state().set(Some(Open { chart: chart.clone(), from, start: now(), closing: false }));
    load_board(&chart, false);
    if !chart.local() && net::token().is_some() {
        let id = chart.id;
        net::get(&format!("/record/best/{id}"), |best: Result<Record, String>| {
            if let Ok(best) = best {
                data::offer_best(best);
            }
        });
    }
    shell().song.set(Some(chart.id));
    animate_for(TRANSIT + 0.8);
}

fn load_board(chart: &Chart, purity: bool) {
    let slot = board();
    if chart.local() {
        let rows: Rc<[Record]> = data::demo_leaderboard(chart).into_iter().map(|(_, r)| r).collect();
        slot.set(Load::Ready(rows));
        return;
    }
    slot.set(Load::Loading);
    let id = chart.id;
    net::get(&format!("/record/list15/{id}{}", if purity { "?std=true" } else { "" }), move |rows: Result<Vec<Record>, String>| {
        // Another chart may have opened meanwhile.
        if OPEN.with(|o| o.get_clone_untracked().is_some_and(|o| o.chart.id == id)) {
            slot.set(match rows {
                Ok(rows) => Load::Ready(rows.into()),
                Err(error) => Load::Failed(error.into()),
            });
        }
    });
}

/// Close the song screen (or its side panel first).
pub fn close() {
    if let Some((which, _, false)) = side().get_untracked() {
        side().set(Some((which, now(), true)));
        animate_for(SIDE_TIME);
        return;
    }
    let Some(open) = state().get_clone_untracked().filter(|open| !open.closing) else { return };
    state().set(Some(Open { start: now(), closing: true, ..open }));
    animate_for(TRANSIT + 0.1);
}

/// Close the song screen and its panel at once, as when leaving for a
/// profile.
pub fn dismiss() {
    side().set(None);
    if let Some(open) = state().get_clone_untracked().filter(|open| !open.closing) {
        state().set(Some(Open { start: now(), closing: true, ..open }));
        animate_for(TRANSIT + 0.1);
    }
}

/// Whether `chart`'s card is the one open as the song screen (its card is
/// hidden meanwhile).
pub fn opened_from(chart: i32) -> ReadSignal<bool> {
    let open = state();
    computed(move |_| open.get_clone().is_some_and(|open| open.chart.id == chart))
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
        let open = open.get_clone()?;
        let v = viewport.get();
        let x = progress(open.start, TRANSIT);
        if open.closing && x >= 1. {
            return None;
        }
        let p = if open.closing { (1. - x).powi(4) } else { quart_out(x) };
        let to = Rect::new(0., 0., v.width, v.height);
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let r = Rect::new(lerp(open.from.x, to.x), lerp(open.from.y, to.y), lerp(open.from.w, to.w), lerp(open.from.h, to.h));
        Some((r, p))
    });
    // Clear the state once the shrink has finished.
    watch(geometry, move |geometry| {
        if geometry.get().is_none() && open.get_clone_untracked().is_some_and(|o| o.closing) {
            open.set(None);
            shell().song.set(None);
            side().set(None);
        }
    });
    let part = move |f: fn(Rect) -> f32| geometry.map(move |g| Size::Px(g.map_or(0., |(r, _)| f(r))));
    let chart = open.map(|o| o.map(|o| o.chart));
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
            border-radius: {geometry.map(|g| u(0.02 * (1. - g.map_or(1., |(_, p)| p))))};
        })
        .inset_left(part(|r| r.x))
        .inset_top(part(|r| r.y))
        .width(part(|r| r.w))
        .height(part(|r| r.h))
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .transform_list(drift)
                .children(keyed(chart, |chart| match chart {
                    Some(chart) => cover(chart, true),
                    None => flexbox().into_node(),
                })),
            flexbox().style(style! { position: absolute; inset: 0px; background: {black(0.55)}; }),
        ))
        .into_node()
}

/// A pill that toggles a side panel; white while its panel is open.
fn panel_toggle(text: &'static str, which: Side) -> Node {
    let on = side().map(move |s| s.is_some_and(|(open, _, closing)| open == which && !closing));
    let icons = icons();
    let texture = match which {
        Side::Leaderboard => icons.leaderboard.clone(),
        Side::Info => icons.info.clone(),
        Side::Mods => icons.r#mod.clone(),
    };
    let count = mods().map(|m| m.iter().filter(|on| **on).count());
    card()
        .style(style! {
            flex-direction: row; align-items: center; border-radius: 999px;
            background: {on.map(|on| if on { white(1.) } else { black(0.4) })};
        })
        .style(style! { gap: {u(0.01)}; padding: {(u(0.022), Size::Px(0.))}; })
        .height(u(0.07))
        .on_activate(move || toggle_side(which))
        .children((
            image(texture)
                .object_fill()
                .style(style! { flex-shrink: 0; })
                .width(u(0.034))
                .height(u(0.034))
                .color(on.map(|on| if on { chosen_text() } else { white(1.) })),
            label(text, 0.46).color(on.map(|on| if on { chosen_text() } else { white(1.) })),
            // How many mods are on.
            when(count.map(move |n| which == Side::Mods && n > 0), move || {
                flexbox()
                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; })
                    .style(style! { padding: {(u(0.01), Size::Px(0.))}; })
                    .height(u(0.036))
                    .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
                    .children(label(count.map(|n| Rc::<str>::from(n.to_string())), 0.36))
            }),
        ))
        .into_node()
}

fn top_bar(chart: Rc<Chart>, start: ReadSignal<f32>) -> Node {
    let favorite = signal(chart.id.rem_euclid(3) == 0);
    let (alpha, lift) = rise(start, 0.);
    let report_chart = chart.clone();
    flexbox()
        .opacity(alpha)
        .transform_list(lift)
        .style(style! { position: absolute; flex-direction: row; align-items: center; })
        .style(style! { right: {u(0.03)}; top: {u(0.045)}; gap: {u(0.014)}; })
        .children((
            panel_toggle("Leaderboard", Side::Leaderboard),
            panel_toggle("Info", Side::Info),
            panel_toggle("Mods", Side::Mods),
            icon_button("flag", 0.07, move || super::report::open(super::report::Target::Chart(report_chart.clone()))),
            card()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; background: {black(0.4)}; })
                .width(u(0.07))
                .height(u(0.07))
                .on_activate(move || favorite.toggle())
                .children(keyed(favorite, |&on| {
                    if on {
                        glyph(&icons().star, 0.04, Brush::Solid(Color::from_rgba(255, 193, 7, 255)))
                    } else {
                        glyph(&icons().star_outline, 0.04, white(1.))
                    }
                })),
        ))
        .into_node()
}

/// Rises 0.04 units and fades in `delay` seconds after the screen appears.
fn rise(start: ReadSignal<f32>, delay: f32) -> (Prop<f32>, Prop<Transform>) {
    let p = computed(move |_| cubic_out(progress(start.get() + delay, 0.45)));
    (p.into(), p.map(|p| Transform(vec![TransformOp::Translate(Size::Px(0.), u(0.04 * (1. - p)))])).into())
}

/// The uploader: avatar and name, opening their profile.
fn uploader(id: i32, size: f32) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {u(0.01)}; padding: {(u(0.004), u(0.004), u(0.004), u(0.016))}; })
        .background(black(0.3))
        .on_activate(move || super::profile::open(id))
        .children((player_avatar(id, 0.022), player_name(id, size).style(style! { margin-right: {u(0.01)}; })))
        .into_node()
}

/// Badges, title, credits, and the uploader.
fn info_block(chart: Rc<Chart>, start: ReadSignal<f32>) -> Node {
    let (alpha, lift) = rise(start, 0.08);
    let credit = |name: &'static str, value: Rc<str>| {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
            .gap(u(0.008))
            .children((icon(name, 0.026, white(0.5)), label(value, 0.42)))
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
                .children((state_badge(chart.state, 0.4), level_pill(&chart, 0.42, true), rating(&chart, 0.42, true))),
            bold(chart.name.clone(), 1.3).style(style! { text-overflow: ellipsis; }),
            flexbox()
                .style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; })
                .style(style! { gap: {u(0.024)}; })
                .children((
                    credit("music", chart.composer.clone()),
                    credit("pencil", chart.charter.clone()),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
                        .gap(u(0.008))
                        .children((label("Illustration", 0.42).color(white(0.5)), label(chart.illustrator.clone(), 0.42))),
                )),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: {u(0.012)}; margin-top: {u(0.008)}; })
                .children((
                    match chart.uploader {
                        Some(id) => uploader(id, 0.4),
                        None => flexbox().into_node(),
                    },
                    card()
                        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; background: {black(0.35)}; })
                        .style(style! { gap: {u(0.008)}; padding: {(u(0.02), Size::Px(0.))}; })
                        .outline(Size::Px(1.), white(0.2), Size::Px(-1.))
                        .height(u(0.06))
                        .on_activate(super::calibrate)
                        .children((icon("clock", 0.026, white(0.8)), label("Adjust offset", 0.4))),
                )),
        ))
        .into_node()
}

/// The clear (AP or FC) as a small chip, or nothing.
pub fn clear_chip(best: &Record, size: f32) -> Node {
    match Clear::of(best) {
        Clear::Played => flexbox().into_node(),
        clear => flexbox()
            .style(style! { align-items: center; justify-content: center; border-radius: {u(0.006)}; flex-shrink: 0; })
            .style(style! { padding: {(u(size * 0.022), Size::Px(0.))}; })
            .height(u(size * 0.07))
            .background(Brush::Solid(clear.color()))
            .children(bold(clear.label(), size * 0.9).color(chosen_text()))
            .into_node(),
    }
}

/// Your best and the Play pill.
fn play_block(chart: Rc<Chart>, start: ReadSignal<f32>) -> Node {
    let (alpha, lift) = rise(start, 0.16);
    let active = mods();
    let id = chart.id;
    let best = computed(move |_| data::best(id));
    let best_card = keyed(best, |best| match best {
        Some(best) => {
            let best = best.clone();
            panel()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: {u(0.022)}; padding: {(u(0.022), u(0.018))}; })
                .children((
                    rank_badge(best.grade(), 0.12),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(u(0.004)).children((
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.012)).children((
                            caption("MY BEST"),
                            clear_chip(&best, 0.34),
                        )),
                        digits(Rc::<str>::from(format!("{:07}", best.score)), 0.85),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.02)).children((
                            label(Rc::<str>::from(format!("{:.2}%", best.accuracy * 100.)), 0.42),
                            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.006)).children((
                                icon("clock", 0.022, white(0.55)),
                                label(data::ago(&best.time), 0.4).color(white(0.55)),
                            )),
                        )),
                    )),
                ))
                .into_node()
        }
        None => flexbox().into_node(),
    });
    let unranked = active.map(|m| UNRANKED.iter().any(|&k| m[k]));
    let play_chart = chart.clone();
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
        .on_activate(move || super::play::start(play_chart.clone()))
        .children((
            glyph(&icons().play, 0.06, chosen_text()),
            bold("PLAY", 0.7).letter_spacing(u(0.006)).color(chosen_text()),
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
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; justify-content: center; })
                    .gap(u(0.01))
                    .children((
                        glyph(&icons().warn, 0.03, Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0x70, 255))),
                        label("Unrated", 0.4).color(Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0x70, 255))),
                    ))
            }),
            play,
        ))
        .into_node()
}

/// The side panel frame: a wash over the screen and a panel that slides in
/// from the right.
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
                .background(p.map(|p| Brush::Solid(Color::new(0.04, 0.05, 0.07, 0.96 * p))))
                .children(content),
        ))
        .into_node()
}

/// The rank: gold, silver, and bronze for the top three.
fn rank_color(rank: u32) -> Brush {
    match rank {
        1 => Brush::Solid(Color::from_rgba(0xFF, 0xD7, 0x00, 255)),
        2 => Brush::Solid(Color::from_rgba(0xC8, 0xD0, 0xDA, 255)),
        3 => Brush::Solid(Color::from_rgba(0xE0, 0x9A, 0x5A, 255)),
        _ => white(0.75),
    }
}

/// One leaderboard row that expands into its judgments. `name` is set for
/// players without a profile (demo players, and you on a demo chart).
fn record_row(record: Record, name: Option<Rc<str>>, notes: u32, purity: bool, expanded: Signal<Option<i32>>, mine: bool) -> Node {
    let id = record.id;
    let open = expanded.map(move |e| e == Some(id));
    let rank = record.rank.unwrap_or(0);
    let detail = {
        let record = record.clone();
        presence(open, move || {
            let counts = [record.perfect, record.good, record.bad, record.miss];
            let total: u32 = counts.iter().sum::<u32>().max(1);
            let bar = counts
                .iter()
                .enumerate()
                .map(|(k, &n)| {
                    flexbox()
                        .style(style! { height: 100%; })
                        .style(style! { flex-grow: {n as f32 / total as f32}; })
                        .background(Brush::Solid(judgment_color(k)))
                        .into_node()
                })
                .collect::<Vec<_>>();
            let tiles = counts
                .iter()
                .enumerate()
                .map(|(k, &n)| stat(JUDGMENTS[k].0.to_uppercase(), Rc::<str>::from(n.to_string()), 0.48))
                .collect::<Vec<_>>();
            let purity = record.std.map_or("–".to_string(), |std| format!("±{:.1} ms", std * 1000.));
            flexbox()
                .style(style! { flex-direction: column; })
                .style(style! { gap: {u(0.012)}; padding: {(u(0.14), u(0.004), u(0.02), u(0.02))}; })
                .children((
                    flexbox().style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; }).height(u(0.012)).children(bar),
                    flexbox().style(style! { flex-direction: row; justify-content: space-between; }).children(tiles),
                    flexbox().style(style! { flex-direction: row; }).gap(u(0.04)).children((
                        stat("MAX COMBO", Rc::<str>::from(format!("{} / {}", record.max_combo, notes.max(record.notes()))), 0.42),
                        stat("PURITY", Rc::<str>::from(purity), 0.42),
                        stat("SPEED", Rc::<str>::from(format!("{:.2}x", record.speed)), 0.42),
                    )),
                ))
        })
        .collapse(true)
    };
    let player = record.player;
    let who: Node = match &name {
        Some(name) => flexbox()
            .style(style! { flex-direction: row; align-items: center; flex: 1; min-width: 0px; })
            .gap(u(0.016))
            .children((avatar(None, 0.032), label(name.clone(), 0.48).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
            .into_node(),
        None => flexbox()
            .style(style! { flex-direction: row; align-items: center; flex: 1; min-width: 0px; })
            .gap(u(0.016))
            .children((player_avatar(player, 0.032), player_name(player, 0.48).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
            .into_node(),
    };
    let value: Rc<str> = if purity {
        Rc::from(record.std.map_or("–".to_string(), |std| format!("±{:.1}ms", std * 1000.)))
    } else {
        Rc::from(format!("{:07}", record.score))
    };
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; border-radius: {u(0.012)}; })
        .background(if mine { slate(1.) } else { black(0.) })
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.012)}; })
                .style(style! { gap: {u(0.016)}; padding: {(u(0.016), Size::Px(0.))}; })
                .height(u(0.11))
                .on_activate(move || expanded.update(|e| *e = if *e == Some(id) { None } else { Some(id) }))
                .children((
                    digits(Rc::<str>::from(if rank > 0 { format!("{rank}") } else { "–".into() }), 0.5)
                        .color(rank_color(rank))
                        .style(style! { text-align: center; })
                        .width(u(0.06)),
                    who,
                    rank_badge(record.grade(), 0.05),
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(u(0.002)).width(u(0.25)).children((
                        digits(value, 0.55),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.01)).children((
                            label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 0.34).color(white(0.7)),
                            clear_chip(&record, 0.3),
                            label(data::ago(&record.time), 0.34).color(white(0.5)),
                        )),
                    )),
                )),
            detail,
        ))
        .into_node()
}

fn skeleton_row() -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {u(0.016)}; padding: {(u(0.016), Size::Px(0.))}; })
        .height(u(0.11))
        .children((
            flexbox().width(u(0.06)),
            skeleton_circle(0.032),
            flexbox().style(style! { flex: 1; }).children(skeleton(Some(0.18), 0.026)),
            skeleton(Some(0.05), 0.05),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(u(0.008)).width(u(0.25)).children((
                skeleton(Some(0.18), 0.03),
                skeleton(Some(0.14), 0.018),
            )),
        ))
        .into_node()
}

/// Leaderboard: score or purity, ranked rows that expand into a score
/// breakdown, and your best pinned at the bottom.
fn leaderboard_panel(chart: Rc<Chart>) -> Node {
    let purity = signal(false);
    let expanded: Signal<Option<i32>> = signal(None);
    {
        let chart = chart.clone();
        let first = std::cell::Cell::new(true);
        watch(*purity, move |purity| {
            let value = purity.get();
            if !first.replace(false) {
                load_board(&chart, value);
            }
        });
    }
    let names: Rc<[(Rc<str>, Record)]> = if chart.local() { data::demo_leaderboard(&chart).into() } else { Rc::from([]) };
    let local = chart.local();
    let notes_chart = chart.clone();
    let rows = keyed(computed(move |_| (board().get_clone(), purity.get())), move |(rows, purity)| {
        let notes = notes(&notes_chart);
        match rows {
            Load::Loading => flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .children((0..8).map(|_| skeleton_row()).collect::<Vec<_>>())
                .into_node(),
            Load::Failed(error) => notice("refresh", error.clone()),
            Load::Ready(rows) if rows.is_empty() => notice("leaderboard", "No plays yet"),
            Load::Ready(rows) => fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(
                    flexbox().style(style! { flex-direction: column; width: 100%; }).children(
                        rows.iter()
                            .map(|record| {
                                let name = local.then(|| names.iter().find(|(_, r)| r.id == record.id).map(|(n, _)| n.clone())).flatten();
                                record_row(record.clone(), name, notes, *purity, expanded, false)
                            })
                            .collect::<Vec<_>>(),
                    ),
                )
                .into_node(),
        }
    });
    let id = chart.id;
    let me = data::store().me;
    let mine = keyed(computed(move |_| (data::best(id), purity.get(), me.get_clone())), move |(best, purity, me)| match best {
        Some(best) => {
            let mut best = best.clone();
            let online = me.is_some() && best.chart > 0;
            if let Some(me) = me {
                best.player = me.id;
            }
            let name = if online { None } else { Some(me.as_ref().map_or(Rc::from("You"), |m| Rc::from(m.name.as_str()))) };
            record_row(best, name, 0, *purity, expanded, true)
        }
        None => flexbox().into_node(),
    });
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; })
        .style(style! { gap: {u(0.016)}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { gap: {u(0.01)}; })
                .children((
                    bold("Leaderboard", 0.85).style(style! { flex: 1; }),
                    segmented(&[("Score", false), ("Purity", true)], purity, 0.4),
                )),
            flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(rows),
            mine,
        ))
        .into_node()
}

/// Info: description, credits, difficulty on the color scale, state,
/// rating, tags, and the uploader.
fn info_panel(chart: Rc<Chart>) -> Node {
    let section = |title: &'static str, content: Node| {
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; })
            .style(style! { gap: {u(0.012)}; })
            .children((caption(title), content))
            .into_node()
    };
    let pair = |key: &'static str, value: Rc<str>| {
        flexbox()
            .style(style! { flex-direction: row; })
            .style(style! { gap: {u(0.02)}; })
            .children((label(key, 0.44).color(white(0.55)).width(u(0.2)), label(value, 0.44).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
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
    let marker = ((chart.difficulty - 1.) / 16.).clamp(0., 1.) * 100.;
    let difficulty = flexbox()
        .style(style! { flex-direction: column; align-items: flex-start; })
        .style(style! { gap: {u(0.012)}; })
        .children((
            level_pill(&chart, 0.44, true),
            flexbox()
                .style(style! { position: relative; flex-direction: row; overflow: visible; width: 100%; })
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
            chart
                .tags
                .iter()
                .map(|tag| {
                    flexbox()
                        .style(style! { border-radius: 999px; })
                        .style(style! { padding: {(u(0.016), u(0.006))}; })
                        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)))
                        .children(label(tag.clone(), 0.4))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node();
    let mut sections: Vec<Node> = vec![bold("Info", 0.85).into_node()];
    if !chart.description.is_empty() {
        sections.push(label(chart.description.clone(), 0.44).text_wrap(true).color(white(0.85)).into_node());
    }
    sections.push(section(
        "CREDITS",
        flexbox()
            .style(style! { flex-direction: column; })
            .style(style! { gap: {u(0.01)}; })
            .children((pair("Music", chart.composer.clone()), pair("Illustration", chart.illustrator.clone()), pair("Chart", chart.charter.clone())))
            .into_node(),
    ));
    if let Some(id) = chart.uploader {
        sections.push(section("UPLOADER", flexbox().style(style! { flex-direction: row; }).children(uploader(id, 0.42)).into_node()));
    }
    sections.push(section("DIFFICULTY", difficulty));
    sections.push(section(
        "STATUS",
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .style(style! { gap: {u(0.012)}; })
            .children((state_badge(chart.state, 0.42), label(Rc::<str>::from(format!("Updated {}", chart.updated)), 0.42).color(white(0.65))))
            .into_node(),
    ));
    sections.push(section("RATING", flexbox().style(style! { flex-direction: row; }).children(rating(&chart, 0.6, true)).into_node()));
    if !chart.tags.is_empty() {
        sections.push(section("TAGS", tags));
    }
    if chart.state == State::Unreviewed {
        sections.push(
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(u(0.01))
                .children((glyph(&icons().warn, 0.03, white(0.6)), label("Not reviewed", 0.42).color(white(0.6))))
                .into_node(),
        );
    }
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: {u(0.04)}; padding: {(Size::Px(0.), Size::Px(0.), u(0.04), Size::Px(0.))}; })
                .children(sections),
        )
        .into_node()
}

/// Mods: rows with a switch each; a conflict turns its partner off.
fn mods_panel() -> Node {
    let active = mods();
    let rows = MODS
        .iter()
        .enumerate()
        .map(|(k, (name, about))| {
            let on = signal(active.get_untracked()[k]);
            // The switch and the shared list follow each other.
            watch(*on, move |on| {
                let value = on.get();
                if active.get_untracked()[k] == value {
                    return;
                }
                let mut turned_off = None;
                active.update(|m| {
                    m[k] = value;
                    if value {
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
                    super::note(format!("{} off", MODS[other].0));
                }
            });
            watch(*active, move |active| on.set(active.get()[k]));
            flexbox()
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
                .style(style! { gap: {u(0.02)}; padding: {(u(0.02), u(0.016))}; })
                .style(style! { border-width: {(Size::Px(0.), Size::Px(0.), Size::Px(1.), Size::Px(0.))}; border-color: {white(0.06)}; })
                .children((
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(u(0.004)).children((
                        label(*name, 0.48),
                        label(*about, 0.36).text_wrap(true).color(white(0.55)),
                    )),
                    switch(on),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let any = active.map(|m| m.iter().any(|on| *on));
    let unranked = active.map(|m| UNRANKED.iter().any(|&k| m[k]));
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; })
        .style(style! { gap: {u(0.016)}; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).children((
                bold("Mods", 0.85).style(style! { flex: 1; }),
                when(any, move || {
                    card()
                        .style(style! { border-radius: 999px; })
                        .style(style! { padding: {(u(0.016), u(0.008))}; })
                        .background(black(0.3))
                        .on_activate(move || active.set([false; 9]))
                        .children(label("Turn all off", 0.4))
                }),
            )),
            when(unranked, || {
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.01)}; })
                    .style(style! { gap: {u(0.012)}; padding: {(u(0.018), u(0.012))}; })
                    .background(Brush::Solid(Color::new(1., 0.6, 0.3, 0.14)))
                    .children((
                        glyph(&icons().warn, 0.03, Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0x70, 255))),
                        label("Plays with these mods are unrated", 0.4).color(Brush::Solid(Color::from_rgba(0xFF, 0xC8, 0xA0, 255))),
                    ))
            }),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(rows)),
        ))
        .into_node()
}

pub fn view() -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let open = state();
    // The screen appears once the art has grown, and goes at once when
    // closing.
    let content = computed(move |_| {
        let open = open.get_clone()?;
        (!open.closing).then_some(open.chart)
    });
    let appeared = computed(move |_| open.get_clone().map_or(0., |o| o.start + TRANSIT * 0.7));
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            display: {open.map(|o| if o.is_some() { Display::Flex } else { Display::None })};
        })
        .children((
            transit(viewport),
            keyed(content, move |chart| {
                let Some(chart) = chart.clone() else { return flexbox().into_node() };
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                    .children((
                        info_block(chart.clone(), appeared),
                        play_block(chart.clone(), appeared),
                        side_panel(Side::Leaderboard, 1.1, leaderboard_panel(chart.clone())),
                        side_panel(Side::Info, 0.9, info_panel(chart.clone())),
                        side_panel(Side::Mods, 0.95, mods_panel()),
                        top_bar(chart, appeared),
                    ))
                    .into_node()
            }),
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
