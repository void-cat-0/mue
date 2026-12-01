//! The home page: the Play card with its rotating chart art, the Event,
//! Respack, Message, and Settings tiles, and the player in the top right.
//! Cards sit in a slight 3D tilt; the Play card leans toward the finger.
use super::{
    Anim, CHARTS, Page, block, black, cubic_out, glyph, icons, illustration, illustration_art,
    label, level_text, now, pressable, progress, shell, u, white, animate_for,
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::pointer::PointerAction,
    paint::{
        color::Color,
        shader::{ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, TransformOrigin},
};
use std::rc::Rc;

/// Seconds each chart stays on the Play card, and the wipe between two.
const BOARD_SWITCH: f32 = 4.;
const BOARD_TRANSIT: f32 = 1.2;

fn soon() {
    super::note("Not available yet.");
}

/// A perspective tilt of `angle` radians about the axis perpendicular to
/// `(dx, dy)` (the direction from the card's center to the point that
/// leans away), as Phira's `ThreeD`.
fn tilt(dx: f32, dy: f32, angle: f32) -> Transform {
    let length = (dx * dx + dy * dy).sqrt().max(1e-4);
    let (x, y) = (dx / length, dy / length);
    // The side toward (x, y) recedes.
    Transform(vec![
        TransformOp::Perspective(900.),
        TransformOp::RotateY(-x * angle),
        TransformOp::RotateX(y * angle),
    ])
}

/// The rotating art behind "Play": every four seconds the next chart
/// squeezes in from the top or the bottom (1.2 s, cubic out).
type Board = Signal<(usize, Option<usize>, f32, bool)>;

fn board(state: Board) -> Node {
    use_interval(BOARD_SWITCH + BOARD_TRANSIT, move || {
        state.update(|(current, previous, at, dir)| {
            *previous = Some(*current);
            *current = (*current + 5) % CHARTS.len();
            *at = now();
            *dir = !*dir;
        });
        animate_for(BOARD_TRANSIT);
    });
    let share = computed(move |_| {
        let (_, previous, at, _) = state.get();
        if previous.is_none() { 1. } else { cubic_out(progress(at, BOARD_TRANSIT)) }
    });
    // Two strips: the new chart grows while the old one shrinks.
    let strip = move |new: bool| {
        let chart = state.map(move |(current, previous, _, _)| if new { current } else { previous.unwrap_or(current) });
        let height = share.map(move |p| Size::Percent(100. * if new { p } else { 1. - p }));
        let at_top = state.map(move |(_, _, _, dir)| dir == new);
        flexbox()
            .style(style! {
                position: absolute; left: 0px; width: 100%; overflow: hidden;
                top: {at_top.map(|top| if top { Size::Px(0.) } else { Size::Auto })};
                bottom: {at_top.map(|top| if top { Size::Auto } else { Size::Px(0.) })};
            })
            .height(height)
            .background(chart.map(illustration))
            .children(map_keyed(chart.map(|chart| Rc::<[usize]>::from([chart])), |chart| *chart, |chart| illustration_art(*chart)))
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((strip(false), strip(true)))
        .into_node()
}

fn play_card() -> Node {
    let s = shell();
    // Where the card leans from, relative to its center, in units.
    let lean_x = Anim::new(-0.415);
    let lean_y = Anim::new(0.105);
    let transform = computed(move |_| tilt(lean_x.get(), lean_y.get(), 0.08));
    let card = NodeHandle::new();
    // (current, previous, switched at, from the top)
    let state: Board = signal((0usize, None::<usize>, -10_f32, false));
    pressable()
        .node_handle(card)
        .style(style! {
            position: absolute;
            overflow: hidden;
            border-radius: {u(0.005)};
            background: {black(0.4)};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .inset_left(u(1.0))
        .inset_top(u(-0.33))
        .width(u(0.83))
        .height(u(0.45))
        .transform_list(transform)
        .transform_origin(TransformOrigin(Size::Percent(50.), Size::Percent(50.)))
        .on_pointer_event(move |event| {
            let Some(rect) = card.rect() else { return };
            let to_units = |px: f32| px / rect.w * 0.83;
            match event.action() {
                PointerAction::Down | PointerAction::Move => {
                    let at = event.position();
                    lean_x.go(to_units(at.x - rect.center().x), 0.2);
                    lean_y.go(to_units(at.y - rect.center().y), 0.2);
                }
                PointerAction::Up | PointerAction::Cancel => {
                    lean_x.go(-0.415, 0.2);
                    lean_y.go(0.105, 0.2);
                }
            }
        })
        .on_activate(move || s.push(Page::Library))
        .children((
            board(state),
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                .background(linear_gradient(
                    (0., 0.5),
                    (1., 0.5),
                    [ColorStop::new(0., Color::new(0., 0., 0., 0.7)), ColorStop::new(1., Color::new(0., 0., 0., 0.))],
                )),
            shimmer().color(Color::new(1., 1., 1., 0.08)),
            label("Play", 1.).style(style! { position: absolute; }).inset_left(u(0.04)).inset_top(u(0.03)),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(u(0.02))
                .inset_top(u(0.45 - 0.18))
                .children(glyph(&icons().play, 0.17, white(0.6))),
            // Added: what is on the card right now.
            flexbox()
                .style(style! { position: absolute; flex-direction: column; align-items: flex-end; })
                .style(style! { right: {u(0.03)}; bottom: {u(0.025)}; })
                .children(board_caption(state)),
        ))
        .into_node()
}

/// The chart on the Play card, bottom right (an addition to Phira's card).
fn board_caption(state: Board) -> Node {
    let chart = state.map(|(current, _, _, _)| current);
    mue_components::vstack()
        .style(style! { gap: 0px; align-items: flex-end; })
        .children((
            label(chart.map(|c| Rc::<str>::from(CHARTS[c].name)), 0.5),
            label(chart.map(|c| level_text(&CHARTS[c])), 0.36).color(white(0.65)),
        ))
        .into_node()
}

/// Event and Respack: a label and a big icon cut off by the bottom edge.
fn text_and_icon(x: f32, w: f32, title: &'static str, icon: &mue_macroquad::paint::shader::SharedTexture) -> Node {
    super::widgets::card()
        .style(style! {
            position: absolute; overflow: hidden;
            border-radius: {u(0.005)};
            background: {black(0.4)};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .inset_left(u(1. + x))
        .inset_top(u(0.17))
        .width(u(w))
        .height(u(0.23))
        .on_activate(soon)
        .children((
            label(title, 0.7).style(style! { position: absolute; }).inset_left(u(0.026)).inset_top(u(0.02)),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(u(0.02))
                .inset_top(u(0.23 - 0.08))
                .children(glyph(icon, 0.14, white(0.4))),
        ))
        .into_node()
}

fn square(y: f32, icon: &mue_macroquad::paint::shader::SharedTexture, side: f32, dot: bool, action: impl Fn() + 'static) -> Node {
    super::widgets::card()
        .style(style! {
            position: absolute; align-items: center; justify-content: center;
            border-radius: {u(0.008)};
            background: {black(0.4)};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .inset_left(u(1.71))
        .inset_top(u(y))
        .width(u(0.11))
        .height(u(0.11))
        .on_activate(action)
        .children((
            glyph(icon, side, white(1.)),
            mue_macroquad::node::when(dot, || {
                flexbox()
                    .style(style! { position: absolute; border-radius: 999px; background: #e62938; })
                    .inset_left(u(0.093 - 0.01))
                    .inset_top(u(0.017 - 0.01))
                    .width(u(0.02))
                    .height(u(0.02))
            }),
        ))
        .into_node()
}

fn user() -> Node {
    let s = shell();
    super::widgets::card()
        .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: 999px; })
        .style(style! { right: {u(0.03)}; top: {u(0.03)}; gap: {u(0.02)}; padding: {(u(0.024), u(0.008), u(0.008), u(0.008))}; })
        .on_activate(move || s.push(Page::Profile))
        .children((
            mue_components::vstack()
                .style(style! { gap: 0px; align-items: flex-end; })
                .children((
                    label("Nova", 0.6),
                    label(Rc::<str>::from(format!("RKS {:.2}", super::data::rks())), 0.4).color(white(0.6)),
                )),
            super::avatar_circle(0.05),
        ))
        .into_node()
}

/// An addition to Phira's home: the last chart played, in the empty left
/// half (the open-source build draws no character there). Tapping it
/// opens the chart's song screen.
fn recent() -> Node {
    let index = CHARTS.iter().position(|c| c.best.is_some()).unwrap_or(0);
    let chart = &CHARTS[index];
    let best = chart.best.unwrap();
    let grade = super::data::Grade::of(best.score, best.full_combo);
    let handle = NodeHandle::new();
    super::widgets::card()
        .node_handle(handle)
        .style(style! { position: absolute; flex-direction: row; align-items: center; overflow: hidden; })
        .style(style! { left: {u(0.06)}; bottom: {u(0.06)}; gap: {u(0.024)}; padding: {(u(0.016),)}; border-radius: {u(0.012)}; background: {black(0.4)}; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::song::open(index, rect);
            }
        })
        .children((
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {u(0.008)}; })
                .width(u(0.2))
                .height(u(0.12))
                .background(illustration(index))
                .children(illustration_art(index)),
            flexbox().style(style! { flex-direction: column; gap: {u(0.006)}; }).children((
                label("CONTINUE", 0.34).color(white(0.55)).letter_spacing(u(0.006)),
                super::bold(chart.name, 0.7),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: {u(0.012)}; }).children((
                    super::widgets::level_pill(chart, 0.36, false),
                    super::widgets::grade_badge(grade, 0.04),
                    super::digits(Rc::<str>::from(format!("{:07}", best.score)), 0.42),
                    label(Rc::<str>::from(format!("{:.2}%", best.accuracy)), 0.38).color(white(0.65)),
                )),
            )),
        ))
        .into_node()
}

pub fn view() -> Node {
    let s = shell();
    let icons = icons();
    let tilted = |content: Node| {
        flexbox()
            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
            .transform_list(Prop::Static(tilt(-0.93, -0.37, 0.127)))
            .children(content)
            .into_node()
    };
    // Home cards are placed from the window's vertical center.
    let centered = |content: Node| {
        flexbox()
            .style(style! { position: absolute; left: 0px; top: 50%; width: 100%; height: 0px; pointer-events: box-none; })
            .children(content)
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Home, 0, recent()),
            block(Page::Home, 1, centered(play_card())),
            block(Page::Home, 2, centered(tilted(text_and_icon(0., 0.38, "Event", &icons.medal)))),
            block(Page::Home, 3, centered(tilted(text_and_icon(0.40, 0.29, "Respack", &icons.respack)))),
            block(
                Page::Home,
                4,
                centered(tilted(
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                        .children((
                            square(0.17, &icons.message, 0.09, true, soon),
                            square(0.29, &icons.settings, 0.118, false, move || s.push(Page::Settings)),
                        ))
                        .into_node(),
                )),
            ),
            block(Page::Home, 4, user()),
        ))
        .into_node()
}
