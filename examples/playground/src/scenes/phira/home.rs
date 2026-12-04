//! The home page: the Play card with its rotating chart art, the Event,
//! Collections, Respack, and Studio tiles, and in the top right Rankings,
//! Messages, Settings, and the player.
//!
//! The cards sit in Phira's 3D tilt (its `ThreeD`): each group is one plane
//! turned about its own center, with a perspective one unit deep, so the
//! side toward an anchor point recedes. The Play card's anchor follows the
//! finger while it is pressed.
use super::data::{self, local_charts};
use super::widgets::{avatar, card, cover, icon};
use super::{Anim, Page, animate_for, block, cubic_out, glyph, icons, ink, label, now, paper, progress, shade, shell, u, tile};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::pointer::PointerAction,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, TransformOrigin},
};
use std::rc::Rc;

/// Seconds each chart stays on the Play card, and the wipe between two.
const BOARD_SWITCH: f32 = 4.;
const BOARD_TRANSIT: f32 = 1.2;

/// Phira's `ThreeD::build`: a turn toward `(dx, dy)` (from the plane's
/// center to the anchor, in units) by up to `angle` radians, seen from one
/// unit away (`unit` pixels).
fn tilt(dx: f32, dy: f32, angle: f32, unit: f32) -> Transform {
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1e-4 {
        return Transform(vec![]);
    }
    let (x, y) = (dx / length, dy / length);
    let amount = ((1. - (1. - length).powi(3)) / 0.6).min(1.) * angle;
    // The side toward the anchor recedes.
    Transform(vec![
        TransformOp::Perspective(unit),
        TransformOp::RotateY(x * amount),
        TransformOp::RotateX(-y * amount),
    ])
}

/// A plane covering `rect` (units; x from the window's center, y from its
/// middle) turned toward `anchor`; children are placed from its top left.
///
/// The plane keeps its distance from the window's right edge: on a short
/// window, where units come from the height, the extra width opens on the
/// left, which Phira keeps for its character art.
fn plane(rect: (f32, f32, f32, f32), anchor: ReadSignal<(f32, f32)>, angle: f32, content: impl IntoChildren) -> FlexboxBuilder {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let (x, y, w, h) = rect;
    let transform = computed(move |_| {
        let (ax, ay) = anchor.get();
        tilt(ax - (x + w / 2.), ay - (y + h / 2.), angle, super::unit_px(viewport.get()))
    });
    flexbox()
        .style(style! { position: absolute; pointer-events: box-none; })
        .inset_right(u(1. - x - w))
        .inset_top(u(y))
        .width(u(w))
        .height(u(h))
        .transform_list(transform)
        .transform_origin(TransformOrigin(Size::Percent(50.), Size::Percent(50.)))
        .children(content)
}

/// The rotating art behind "Play": every four seconds the next chart
/// squeezes in from the top or the bottom (1.2 s, cubic out).
type Board = Signal<(usize, Option<usize>, f32, bool)>;

fn board(state: Board) -> Node {
    let charts = local_charts();
    let count = charts.len();
    use_interval(BOARD_SWITCH + BOARD_TRANSIT, move || {
        state.update(|(current, previous, at, dir)| {
            *previous = Some(*current);
            *current = (*current + 5) % count;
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
        let charts = charts.clone();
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
            .children(keyed(chart, move |&chart| cover(&charts[chart], false)))
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((strip(false), strip(true)))
        .into_node()
}

fn play_card() -> Node {
    let s = shell();
    // The anchor, in units from the window's center; at rest Phira's (0, 0).
    let anchor_x = Anim::new(0.);
    let anchor_y = Anim::new(0.);
    let anchor = computed(move |_| (anchor_x.get(), anchor_y.get()));
    let handle = super::tour::spot("home.play");
    let state: Board = signal((0usize, None::<usize>, -10_f32, false));
    let rect = (0., -0.33, 0.83, 0.45);
    let surface = card()
        .node_handle(handle)
        .style(style! {
            position: absolute; inset: 0px; overflow: hidden;
            border-radius: {u(0.008)};
            background: {tile()};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .on_pointer_event(move |event| {
            let Some(r) = handle.rect() else { return };
            // Window pixels to units from the window's center.
            let to_units = |px: f32| px / r.w * 0.83;
            match event.action() {
                PointerAction::Down | PointerAction::Move => {
                    let at = event.position();
                    anchor_x.go(rect.0 + to_units(at.x - r.x), 0.2);
                    anchor_y.go(rect.1 + to_units(at.y - r.y), 0.2);
                }
                PointerAction::Up | PointerAction::Cancel => {
                    anchor_x.go(0., 0.2);
                    anchor_y.go(0., 0.2);
                }
            }
        })
        .on_activate(move || s.push(Page::Library))
        .children((
            board(state),
            flexbox()
                .style(style! { position: absolute; top: 0px; bottom: 0px; left: 0px; pointer-events: none; })
                .width(u(0.6))
                .background(linear_gradient(
                    (0., 0.5),
                    (1., 0.5),
                    [ColorStop::new(0., Color::new(0., 0., 0., 0.7)), ColorStop::new(1., Color::new(0., 0., 0., 0.))],
                )),
            label(super::i18n::t("home", "play"), 1.).style(style! { position: absolute; }).inset_left(u(0.04)).inset_top(u(0.04)),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(u(0.02))
                .inset_top(u(0.45 - 0.18))
                .children(glyph(&icons().play, 0.17, paper(0.6))),
        ));
    plane(rect, anchor, 0.08, surface).into_node()
}

/// A tile with a label and a big icon cut off by its bottom edge: tall
/// (Event, Collections) or half height (Respack, Studio).
fn tile_card(rect: (f32, f32, f32, f32), title: Prop<Rc<str>>, icon: Node, action: impl Fn() + 'static) -> Node {
    let (x, y, w, h) = rect;
    let tall = h > 0.15;
    let (size, side) = if tall { (0.7, 0.14) } else { (0.55, 0.1) };
    card()
        .style(style! {
            position: absolute; overflow: hidden;
            border-radius: {u(0.008)};
            background: {tile()};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .inset_left(u(x))
        .inset_top(u(y))
        .width(u(w))
        .height(u(h))
        .on_activate(action)
        .children((
            label(title, size).style(style! { position: absolute; }).inset_left(u(0.026)).inset_top(u(if tall { 0.026 } else { 0.02 })),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(u(if tall { 0.02 } else { w - side - 0.012 }))
                .inset_top(u(h - side * 0.58))
                .children(icon),
        ))
        .into_node()
}

/// The tiles' big icons: one line weight for all four, in an opaque gray
/// (a translucent stroke would show darker where its lines cross).
fn tile_ink() -> Brush {
    Brush::Solid(Color::new(0.5, 0.53, 0.59, 1.))
}

/// The Event, Collections, Respack, and Studio tiles: one plane turned
/// toward (0.2, -0.2) by up to 0.14 radians, about the 0.83 × 0.23 box
/// above them. Event and Collections are tall; Respack and Studio share
/// the last column.
fn tiles() -> Node {
    let s = shell();
    let anchor = computed(|_| (0.2, -0.2));
    plane(
        (0., -0.23, 0.83, 0.23),
        anchor,
        0.14,
        (
            tile_card((0., 0.4, 0.27, 0.23), super::i18n::t("home", "event"), icon("medal", 0.14, tile_ink()), move || s.push(Page::Event)),
            tile_card((0.29, 0.4, 0.27, 0.23), super::i18n::d("collections"), icon("layers", 0.14, tile_ink()), move || s.push(Page::Collections)),
            tile_card((0.58, 0.4, 0.25, 0.105), super::i18n::t("home", "respack"), icon("folder", 0.1, tile_ink()), move || s.push(Page::Respack)),
            tile_card((0.58, 0.525, 0.25, 0.105), super::i18n::d("studio"), icon("pencil", 0.1, tile_ink()), move || s.push(Page::Studio)),
            // What the tip about the tiles points at: the row of them.
            flexbox()
                .node_handle(super::tour::spot("home.tiles"))
                .style(style! { position: absolute; pointer-events: none; })
                .inset_left(u(0.))
                .inset_top(u(0.4))
                .width(u(0.83))
                .height(u(0.23)),
        ),
    )
    .into_node()
}

/// A small square in the top bar (Rankings, Messages, Settings), with an
/// optional red dot.
fn small_button(name: &str, dot: bool, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: {u(0.008)};
            background: {tile()};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .width(u(0.075))
        .height(u(0.075))
        .on_activate(action)
        .children((
            icon(name, 0.036, paper(0.95)),
            mue_macroquad::node::when(dot, || {
                flexbox()
                    .style(style! { position: absolute; border-radius: 999px; background: #e62938; })
                    .inset_right(u(0.008))
                    .inset_top(u(0.008))
                    .width(u(0.016))
                    .height(u(0.016))
            }),
        ))
        .into_node()
}

/// The player: name and RKS beside the avatar, or "Not logged in".
fn user() -> Node {
    let me = data::store().me;
    // The same tile, height, and corners as the buttons beside it.
    let pill = card()
        .node_handle(super::tour::spot("home.player"))
        .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.008)}; background: {tile()}; box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7); })
        .style(style! { padding-left: {u(0.02)}; padding-right: {u(0.009)}; })
        .height(u(0.075))
        .on_activate(move || match me.get_clone_untracked() {
            Some(me) => super::profile::open(me.id),
            None => super::login::open(),
        })
        .children(keyed(me, |me| {
            // Your name and avatar as edited on the account page.
            let (name, rks, picture): (Prop<Rc<str>>, Option<Rc<str>>, Node) = match me {
                Some(me) => (
                    {
                        let me = me.clone();
                        computed(move |_| super::account::name_of(&me)).into()
                    },
                    Some(Rc::from(format!("RKS {:.2}", me.rks))),
                    super::account::avatar_of(me, 0.0285),
                ),
                None => (super::i18n::t("home", "not-logged-in"), None, avatar(None, 0.0285)),
            };
            let mut lines = vec![label(name, 0.5).color(paper(0.95)).into_node()];
            if let Some(rks) = rks {
                lines.push(label(rks, 0.36).color(paper(0.6)).into_node());
            }
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(u(0.016))
                .children((
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).children(lines),
                    picture,
                ))
                .into_node()
        }));
    let s = shell();
    flexbox()
        .style(style! { position: absolute; flex-direction: row; align-items: center; })
        .style(style! { right: {u(0.03)}; top: {u(0.03)}; gap: {u(0.014)}; })
        .children((
            small_button("podium", false, move || s.push(Page::Ranking)),
            small_button("mail", true, move || s.push(Page::Mail)),
            small_button("settings", false, move || s.push(Page::Settings)),
            pill.into_node(),
        ))
        .into_node()
}

/// The last play, bottom left: its cover, name, level, grade, score, and
/// accuracy. Tapping it opens the chart's song screen.
fn recent() -> Node {
    let latest = data::store().latest;
    flexbox()
        .style(style! { position: absolute; left: {u(0.06)}; bottom: {u(0.06)}; pointer-events: box-none; })
        .children(keyed(latest, |latest| {
            let Some((chart, record)) = latest.clone() else { return flexbox().into_node() };
            // The cover grows into the song screen and gives way to it.
            let handle = NodeHandle::new();
            let open_chart = chart.clone();
            let shown = super::song::card_opacity(chart.id);
            card()
                .node_handle(super::tour::spot("home.continue"))
                .style(style! { flex-direction: row; align-items: center; overflow: hidden; })
                .style(style! { gap: {u(0.024)}; padding: {(u(0.016), u(0.016), u(0.016), u(0.016))}; border-radius: {u(0.012)}; })
                .width(u(0.74))
                .background(tile())
                .on_activate(move || {
                    if let Some(rect) = handle.rect() {
                        super::song::open(open_chart.clone(), rect);
                    }
                })
                .children((
                    flexbox()
                        .node_handle(handle)
                        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {u(0.008)}; })
                        .width(u(0.2))
                        .height(u(0.12))
                        .opacity(shown)
                        .children(super::widgets::cover(&chart, false)),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(u(0.006)).children((
                        super::widgets::caption(super::i18n::d("continue")),
                        super::bold(chart.name.clone(), 0.72).style(style! { text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.012)).children((
                            super::widgets::level_pill(&chart, 0.36, false),
                            super::widgets::rank_badge(record.grade(), 0.04),
                            super::digits(Rc::<str>::from(format!("{:07}", record.score)), 0.42),
                            label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 0.36).color(paper(0.65)),
                        )),
                    )),
                ))
                .into_node()
        }))
        .into_node()
}

/// Leave Phira for the playground.
fn exit() -> Node {
    flexbox()
        .style(style! { position: absolute; right: {u(0.03)}; bottom: {u(0.03)}; pointer-events: box-none; })
        .children(
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { gap: {u(0.01)}; padding: {(u(0.022), Size::Px(0.))}; })
                .height(u(0.064))
                .background(shade(0.4))
                .on_activate(|| super::super::request(|ctx| super::super::pop(ctx, None)))
                .children((super::widgets::icon("log-out", 0.028, ink(0.85)), label(super::i18n::d("exit"), 0.42).color(ink(0.85)))),
        )
        .into_node()
}

pub fn view() -> Node {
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
            block(Page::Home, 1, centered(super::on_art(play_card))),
            block(Page::Home, 2, centered(super::on_art(tiles))),
            block(Page::Home, 4, user()),
            block(Page::Home, 0, super::on_art(recent)),
            block(Page::Home, 5, exit()),
        ))
        .into_node()
}

