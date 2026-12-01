//! A chart's song screen. The tapped card grows to fill the window (0.4 s,
//! quartic out) under a 55 % dim, then the screen's text fades in: the name
//! and composer, the rank badge with the best score, the leaderboard rank,
//! the play button, and the icon row. Leaderboard, Info, and Mods open as
//! panels that slide in from the right over a darkened screen. Closing
//! shrinks the art back into its card.
use super::{
    CHARTS, animate_for, avatar_circle, black, bold, chosen_text, cubic_out, digits, glyph, icons,
    illustration, illustration_art, label, level_text, now, pressable, progress, quart_out, rank,
    shell, slate, u, white,
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    math::Rect,
    node::when,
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

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Leaderboard,
    Info,
    Mods,
}

thread_local! {
    static OPEN: Signal<Option<Open>> = Scope::null().run(|| signal(None));
    /// The side panel, when it opened or started closing, and whether closing.
    static SIDE: Signal<Option<(Side, f32, bool)>> = Scope::null().run(|| signal(None));
    /// When play was pressed.
    static PLAYING: Signal<Option<f32>> = Scope::null().run(|| signal(None));
}

fn state() -> Signal<Option<Open>> {
    OPEN.with(|open| *open)
}

/// Grow `chart`'s card from `from` (window pixels) into its song screen.
pub fn open(chart: usize, from: Rect) {
    if state().get_untracked().is_some() {
        return;
    }
    state().set(Some(Open { chart, from, start: now(), closing: false }));
    shell().song.set(Some(chart));
    animate_for(TRANSIT + 0.4);
}

/// Close the song screen (or its side panel first).
pub fn close() {
    let side = SIDE.with(|side| *side);
    if let Some((which, _, false)) = side.get_untracked() {
        side.set(Some((which, now(), true)));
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

fn open_side(side: Side) {
    SIDE.with(|s| s.set(Some((side, now(), false))));
    animate_for(SIDE_TIME);
}

/// The growing (or shrinking) art and its dim.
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
            SIDE.with(|s| s.set(None));
        }
    });
    let part = move |f: fn(Rect) -> f32| geometry.map(move |g| Size::Px(g.map_or(0., |(r, _, _)| f(r))));
    let chart = geometry.map(|g| g.map_or(0, |(_, _, chart)| chart));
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
        .background(chart.map(illustration))
        .children((
            map_keyed(chart.map(|c| Rc::<[usize]>::from([c])), |c| *c, |c| illustration_art(*c)),
            flexbox().style(style! { position: absolute; inset: 0px; background: {black(0.55)}; }),
        ))
        .into_node()
}

/// The icon row, top right: menu, info, favorite, edit, mods.
fn icon_row(chart: usize) -> Node {
    let icons = icons();
    let favorite = signal(chart.is_multiple_of(3));
    let button = |icon: &mue_macroquad::paint::shader::SharedTexture, action: Rc<dyn Fn()>| {
        flexbox().on_activate(move || action()).children(glyph(icon, 0.08, white(1.))).into_node()
    };
    flexbox()
        .style(style! { position: absolute; flex-direction: row; gap: {u(0.03)}; })
        .style(style! { right: {u(0.03)}; top: {u(0.03)}; })
        .children((
            button(&icons.r#mod, Rc::new(|| open_side(Side::Mods))),
            button(&icons.edit, Rc::new(|| super::note("Chart editing needs a local chart file"))),
            flexbox()
                .on_activate(move || {
                    favorite.toggle();
                    if favorite.get_untracked() {
                        super::note("Added to favorites (long press to manage)");
                    }
                })
                .children((
                    when(favorite, || glyph(&super::icons().star, 0.08, white(1.))),
                    when(favorite.map(|on| !on), || glyph(&super::icons().star_outline, 0.08, white(1.))),
                )),
            button(&icons.info, Rc::new(|| open_side(Side::Info))),
            button(&icons.menu, Rc::new(|| super::note("Delete · Rate · Practice · Adjust Offset · Export"))),
        ))
        .into_node()
}

/// Everything over the art once it has grown.
fn screen(chart: usize) -> Node {
    let info = &CHARTS[chart];
    let icons = icons();
    let (score, accuracy) = info.score.map_or((0, 0.), |(s, a, _)| (s, a));
    let rank_index = rank(info.score);
    let leaderboard_rank = 1 + (chart * 7) % 40;
    let play = pressable()
        .style(style! {
            position: absolute; align-items: center; justify-content: center;
            border-radius: {u(0.005)};
            background: {white(0.3)};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .style(style! { right: {u(0.08)}; bottom: {u(0.08)}; })
        .width(u(0.26))
        .height(u(0.26))
        .on_activate(|| {
            PLAYING.with(|p| p.set(Some(now())));
            animate_for(2.4);
        })
        .children(glyph(&icons.play, 0.18, white(1.)));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            // Name and composer, beside the back arrow.
            flexbox()
                .style(style! { position: absolute; flex-direction: column; gap: {u(0.015)}; })
                .inset_left(u(0.13))
                .inset_top(u(0.03))
                .style(style! { right: {u(0.6)}; })
                .children((
                    label(info.name, 1.2).style(style! { text-overflow: ellipsis; }),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: {u(0.015)}; padding-left: {u(0.02)}; })
                        .children((
                            label(info.composer, 0.5).color(white(0.8)),
                            // Added: the level, which Phira keeps in the Info panel.
                            flexbox()
                                .style(style! { border-radius: {u(0.01)}; background: {slate(0.7)}; padding: {(u(0.004), u(0.01))}; })
                                .children(label(level_text(info), 0.42)),
                        )),
                )),
            // Rank badge, best score, accuracy, and leaderboard rank.
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: center; gap: {u(0.03)}; })
                .inset_left(u(0.06))
                .style(style! { bottom: {u(0.06)}; })
                .children((
                    glyph(&icons.ranks[rank_index], 0.25, white(1.)),
                    flexbox().style(style! { flex-direction: column; gap: {u(0.008)}; }).children((
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; gap: {u(0.01)}; })
                            .on_activate(|| open_side(Side::Leaderboard))
                            .children((
                                glyph(&icons.leaderboard, 0.09, white(1.)),
                                label(rstr!("#{leaderboard_rank}"), 0.7),
                            )),
                        label(rstr!("{score:07}"), 1.2),
                        label(rstr!("{accuracy:.2}%"), 0.7).color(white(0.7)),
                    )),
                )),
            play,
            icon_row(chart),
        ))
        .into_node()
}

/// The side panel frame: a dark wash over the screen and a panel that
/// slides in from the right on a gradient that darkens toward the edge.
fn side_panel(which: Side, width: f32, content: Node) -> Node {
    let side = SIDE.with(|side| *side);
    let p = computed(move |_| match side.get() {
        Some((open, start, closing)) if open == which => {
            let e = cubic_out(progress(start, SIDE_TIME));
            if closing { 1. - e } else { e }
        }
        _ => 0.,
    });
    // Clear the panel once it has slid out.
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
                .style(style! { position: absolute; inset: 0px; background: {p.map(|p| black(0.6 * p))}; })
                .on_activate(close),
            flexbox()
                .style(style! {
                    position: absolute; top: 0px; bottom: 0px; flex-direction: column;
                    padding: {(u(0.03),)};
                    transform: {p.map(move |p| Transform(vec![TransformOp::Translate(u((1. - p) * (width + 0.04)), Size::Px(0.))]))};
                })
                .style(style! { right: 0px; width: {u(width)}; })
                .background(p.map(move |p| {
                    mue_macroquad::paint::shader::linear_gradient(
                        (0., 0.5),
                        (1., 0.5),
                        [
                            mue_macroquad::paint::shader::ColorStop::new(0., mue_macroquad::paint::color::Color::new(0., 0., 0., 0.7 * p * 0.2 / (width + 0.2))),
                            mue_macroquad::paint::shader::ColorStop::new(1., mue_macroquad::paint::color::Color::new(0., 0., 0., 0.7 * p)),
                        ],
                    )
                }))
                .children(content),
        ))
        .into_node()
}

const PLAYERS: [&str; 10] = ["Mivik", "Juno", "Kestrel", "mika_s", "Okapi", "Nova", "Rin", "Tessellate", "wren.", "Yuzu"];

fn leaderboard(chart: usize) -> Node {
    let mode = signal(false);
    let started = now();
    let rows = (0..PLAYERS.len())
        .map(|i| {
            let base = CHARTS[chart].score.map_or(990_000, |s| s.0.max(900_000));
            let score = (1_000_000 - (i as u32 * 3_217 + chart as u32 * 211) % 40_000).min(base + 9_000 - i as u32 * 1_500);
            let me = PLAYERS[i] == "Nova";
            // Rows rise in 40 ms apart.
            let motion = computed(move |_| {
                let e = cubic_out(progress(started + i as f32 * 0.04, 0.7));
                (0.12 * (1. - e), e)
            });
            flexbox()
                .style(style! {
                    flex-direction: row; align-items: center; gap: {u(0.02)}; flex-shrink: 0;
                    padding: {(Size::Px(0.), u(0.02))};
                    border-radius: {u(0.02)};
                    background: {if me { slate(1.) } else { black(0.) }};
                    opacity: {motion.map(|(_, a)| a)};
                    transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), u(dy))]))};
                })
                .height(u(0.13))
                .children((
                    digits(rstr!("#{}", i + 1), 0.52).style(style! { width: {u(0.08)}; text-align: center; }),
                    avatar_circle(0.05),
                    label(PLAYERS[i], 0.5).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
                    digits(rstr!("{score:07}"), 0.6),
                    bold(rstr!("{:.2}%", 100. - i as f32 * 0.31 - (chart % 4) as f32 * 0.07), 0.4).color(white(0.6)),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; gap: {u(0.02)}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; justify-content: space-between; })
                .children((
                    bold("Leaderboard", 0.9),
                    super::text_button(mode.map(|purity| Rc::<str>::from(if purity { "Purity" } else { "Score" })), 0.6, true)
                        .width(u(0.23))
                        .height(u(0.08))
                        .on_activate(move || mode.toggle()),
                )),
            scroll_area()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .options(ScrollOptions { touch: true, scrollbars: false, ..Default::default() })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(rows)),
        ))
        .into_node()
}

fn info(chart: usize) -> Node {
    let c = &CHARTS[chart];
    let item = |key: &'static str, value: Rc<str>| {
        flexbox()
            .style(style! { flex-direction: column; gap: {u(0.02)}; flex-shrink: 0; })
            .children((
                label(key, 0.4).color(white(0.7)),
                label(value, 0.6).text_wrap(true).style(style! { padding-left: {u(0.03)}; }),
            ))
            .into_node()
    };
    scroll_area()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .options(ScrollOptions { touch: true, scrollbars: false, ..Default::default() })
        .children(
            flexbox()
                .style(style! { flex-direction: column; gap: {u(0.03)}; width: 100%; })
                .children((
                    super::text_button("View in Web", 0.6, true).height(u(0.1)).on_activate(|| {
                        super::note("Opens the chart page in the browser");
                    }),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: {u(0.02)}; })
                        .children((avatar_circle(0.05), label(c.charter, 0.6))),
                    item("Name", c.name.into()),
                    item("Composer", c.composer.into()),
                    item("Charter", c.charter.into()),
                    item("Difficulty", Rc::from(format!("{} ({:.1})", level_text(c), c.level.1))),
                    item(
                        "Description",
                        Rc::from(format!("A demo chart for the mue rebuild of Phira's song screen. {} wrote the music; {} charted it.", c.composer, c.charter)),
                    ),
                    item("Rating", "4.62 / 5.00".into()),
                    item("Type", "Reviewed Ranked".into()),
                )),
        )
        .into_node()
}

const MODS: [(&str, &str); 6] = [
    ("Autoplay", "Results will not be submitted when enabled."),
    ("Mirror", "Mirrors the chart by the X-axis."),
    ("Fade-In", "Makes notes fade in when they approach the judgeline."),
    ("Fade-Out", "Makes notes fade out when they approach the judgeline."),
    ("Nightcore", "Plays the chart at higher speed"),
    ("Rainbow", "Makes your game a *little* more colorful"),
];

fn mods() -> Node {
    let rows = MODS
        .iter()
        .map(|(title, subtitle)| {
            let on = signal(false);
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: {u(0.03)}; flex-shrink: 0; padding-left: {u(0.03)}; })
                .height(u(0.15))
                .children((
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: {u(0.006)}; }).children((
                        label(*title, 0.6),
                        label(*subtitle, 0.35).color(white(0.6)).text_wrap(true),
                    )),
                    super::pressable()
                        .style(style! {
                            align-items: center; justify-content: center; flex-shrink: 0;
                            border-radius: {u(0.005)};
                            background: {on.map(|on| if on { white(1.) } else { slate(1.) })};
                        })
                        .width(u(0.2))
                        .height(u(0.09))
                        .on_activate(move || on.toggle())
                        .children(
                            label(on.map(|on| Rc::<str>::from(if on { "On" } else { "Off" })), 0.5)
                                .color(on.map(|on| if on { chosen_text() } else { white(1.) })),
                        ),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex: 1; min-height: 0px; flex-direction: column; gap: {u(0.02)}; })
        .children((
            bold("Mods", 0.9),
            scroll_area()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .options(ScrollOptions { touch: true, scrollbars: false, ..Default::default() })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(rows)),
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
            flexbox().style(style! { flex-direction: column; align-items: center; gap: {u(0.03)}; }).children((
                spinner().style(style! { color: #ffffff; }),
                label(CHARTS[chart].name, 0.8),
                label("Loading…", 0.5).color(white(0.7)),
            )),
        ))
        .into_node()
}

pub fn view() -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let open = state();
    // The screen's content fades in over 0.3 s once the art has grown, and
    // is gone at once when closing.
    let content = computed(move |_| {
        let open = open.get()?;
        if open.closing {
            return None;
        }
        let alpha = progress(open.start + TRANSIT, 0.3);
        Some((open.chart, alpha))
    });
    let chart = content.map(|c| c.map(|(chart, _)| chart));
    flexbox()
        .style(style! {
            position: absolute; inset: 0px;
            display: {open.map(|o| if o.is_some() { Display::Flex } else { Display::None })};
        })
        .children((
            transit(viewport),
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px;
                    opacity: {content.map(|c| c.map_or(0., |(_, a)| a))};
                    display: {content.map(|c| if c.is_some() { Display::Flex } else { Display::None })};
                })
                .children(map_keyed(
                    chart.map(|c| c.into_iter().collect::<Rc<[usize]>>()),
                    |c| *c,
                    |&chart| {
                        flexbox()
                            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                            .children((
                                screen(chart),
                                side_panel(Side::Leaderboard, 0.94, leaderboard(chart)),
                                side_panel(Side::Info, 0.75, info(chart)),
                                side_panel(Side::Mods, 0.8, mods()),
                                play_sheet(chart),
                            ))
                    },
                )),
            // The back arrow stays opaque while the content fades.
            flexbox()
                .style(style! { position: absolute; display: {content.map(|c| if c.is_some() { Display::Flex } else { Display::None })}; })
                .inset_left(u(0.03))
                .inset_top(u(0.04))
                .on_activate(close)
                .children(glyph(&icons().back, 0.08, white(1.))),
        ))
        .into_node()
}
