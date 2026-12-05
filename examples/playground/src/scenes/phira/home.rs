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
use super::{Anim, Page, animate_for, block, cubic_out, glyph, icons, ink, label, now, paper, progress, shell, tile};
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

/// The depth of the 3D tilt's perspective, in px: Phira's one unit.
const DEPTH: f32 = 560.;

/// The stage holding the Play card and the tiles, in px before it is
/// fitted to the window.
const STAGE_W: f32 = 464.;
const STAGE_H: f32 = 372.;
const PLAY_H: f32 = 236.;
const TILES_Y: f32 = PLAY_H + 12.;
const TILES_H: f32 = STAGE_H - TILES_Y;

/// Phira's `ThreeD::build`: a turn toward `(dx, dy)` (px from the plane's
/// center to the anchor) by up to `angle` radians.
fn tilt(dx: f32, dy: f32, angle: f32) -> Transform {
    let (dx, dy) = (dx / DEPTH, dy / DEPTH);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1e-4 {
        return Transform(vec![]);
    }
    let (x, y) = (dx / length, dy / length);
    let amount = ((1. - (1. - length).powi(3)) / 0.6).min(1.) * angle;
    // The side toward the anchor recedes.
    Transform(vec![
        TransformOp::Perspective(DEPTH),
        TransformOp::RotateY(x * amount),
        TransformOp::RotateX(-y * amount),
    ])
}

/// A plane covering `rect` (px on the stage) turned toward `anchor` (px on
/// the stage); children are placed from its top left.
fn plane(rect: (f32, f32, f32, f32), anchor: ReadSignal<(f32, f32)>, angle: f32, content: impl IntoChildren) -> FlexboxBuilder {
    let (x, y, w, h) = rect;
    let transform = computed(move |_| {
        let (ax, ay) = anchor.get();
        tilt(ax - (x + w / 2.), ay - (y + h / 2.), angle)
    });
    flexbox()
        .style(style! { position: absolute; pointer-events: box-none; })
        .inset_left(Size::Px(x))
        .inset_top(Size::Px(y))
        .width(Size::Px(w))
        .height(Size::Px(h))
        .transform_list(transform)
        .transform_origin(TransformOrigin(Size::Percent(50.), Size::Percent(50.)))
        .children(content)
}

/// A surface that ripples without shrinking: a large card scaling under the
/// finger while it also tilts reads as a wobble.
fn flat_card() -> RippleSurface {
    ripple_surface().ripple_color(ink(1.))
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
    // The anchor, in px on the stage; at rest the window's middle on the
    // stage's left edge, where Phira's center lies.
    const REST: (f32, f32) = (0., 186.);
    let anchor_x = Anim::new(REST.0);
    let anchor_y = Anim::new(REST.1);
    let anchor = computed(move |_| (anchor_x.get(), anchor_y.get()));
    let handle = super::tour::spot("home.play");
    let state: Board = signal((0usize, None::<usize>, -10_f32, false));
    let surface = flat_card()
        .node_handle(handle)
        .style(style! {
            position: absolute; inset: 0px; overflow: hidden;
            border-radius: {Size::Px(super::kit::R_SMALL)};
            background: {tile()};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .on_pointer_event(move |event| {
            let Some(r) = handle.rect() else { return };
            // Window pixels to px on the (fitted) stage.
            let to_stage = |px: f32| px / r.w.max(1.) * STAGE_W;
            match event.action() {
                PointerAction::Down | PointerAction::Move => {
                    let at = event.position();
                    anchor_x.go(to_stage(at.x - r.x), 0.2);
                    anchor_y.go(to_stage(at.y - r.y), 0.2);
                }
                PointerAction::Up | PointerAction::Cancel => {
                    anchor_x.go(REST.0, 0.2);
                    anchor_y.go(REST.1, 0.2);
                }
            }
        })
        .on_activate(move || s.push(Page::Library))
        .children((
            board(state),
            flexbox()
                .style(style! { position: absolute; top: 0px; bottom: 0px; left: 0px; pointer-events: none; })
                .width(Size::Px(320.))
                .background(linear_gradient(
                    (0., 0.5),
                    (1., 0.5),
                    [ColorStop::new(0., Color::new(0., 0., 0., 0.7)), ColorStop::new(1., Color::new(0., 0., 0., 0.))],
                )),
            super::bold(super::i18n::t("home", "play"), 32.).style(style! { position: absolute; }).inset_left(Size::Px(20.)).inset_top(Size::Px(18.)),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(Size::Px(10.))
                .inset_top(Size::Px(PLAY_H - 84.))
                .children(glyph(&icons().play, 96., paper(0.6))),
        ));
    plane((0., 0., STAGE_W, PLAY_H), anchor, 0.08, surface).into_node()
}

/// A tile with a label and a big icon cut off by its bottom edge: tall
/// (Event, Collections) or half height (Respack, Studio). `rect` is px in
/// the tiles' plane.
fn tile_card(rect: (f32, f32, f32, f32), title: Prop<Rc<str>>, icon: Node, action: impl Fn() + 'static) -> Node {
    let (x, y, w, h) = rect;
    let tall = h > 80.;
    let (size, side) = if tall { (20., 80.) } else { (16., 56.) };
    flat_card()
        .style(style! {
            position: absolute; overflow: hidden;
            border-radius: {Size::Px(super::kit::R_SMALL)};
            background: {tile()};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .inset_left(Size::Px(x))
        .inset_top(Size::Px(y))
        .width(Size::Px(w))
        .height(Size::Px(h))
        .on_activate(action)
        .children((
            super::bold(title, size).style(style! { position: absolute; }).inset_left(Size::Px(14.)).inset_top(Size::Px(if tall { 14. } else { 10. })),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(Size::Px(if tall { 10. } else { w - side - 6. }))
                .inset_top(Size::Px(h - side * 0.58))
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
/// toward a point above and left of it by up to 0.14 radians. Event and
/// Collections are tall; Respack and Studio share the last column.
fn tiles() -> Node {
    let s = shell();
    let anchor = computed(|_| (112., TILES_Y - 48.));
    let column = (STAGE_W - 24.) / 3.;
    let half = (TILES_H - 12.) / 2.;
    plane(
        (0., TILES_Y, STAGE_W, TILES_H),
        anchor,
        0.14,
        (
            tile_card((0., 0., column, TILES_H), super::i18n::t("home", "event"), icon("medal", 80., tile_ink()), move || s.push(Page::Event)),
            tile_card((column + 12., 0., column, TILES_H), super::i18n::d("collections"), icon("layers", 80., tile_ink()), move || s.push(Page::Collections)),
            tile_card((2. * (column + 12.), 0., column, half), super::i18n::t("home", "respack"), icon("folder", 56., tile_ink()), move || s.push(Page::Respack)),
            tile_card((2. * (column + 12.), half + 12., column, half), super::i18n::d("studio"), icon("pencil", 56., tile_ink()), move || s.push(Page::Studio)),
            // What the tip about the tiles points at: the row of them.
            flexbox()
                .node_handle(super::tour::spot("home.tiles"))
                .style(style! { position: absolute; inset: 0px; pointer-events: none; }),
        ),
    )
    .into_node()
}

/// A small square in the top bar (Exit, Rankings, Messages, Settings), with an
/// optional red dot.
fn small_button(name: &str, dot: bool, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: {Size::Px(4.)};
            background: {tile()};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .width(Size::Px(40.))
        .height(Size::Px(40.))
        .on_activate(action)
        .children((
            icon(name, 20., paper(0.95)),
            mue_macroquad::node::when(dot, || {
                flexbox()
                    .style(style! { position: absolute; border-radius: 999px; background: #e62938; })
                    .inset_right(Size::Px(4.))
                    .inset_top(Size::Px(4.))
                    .width(Size::Px(9.))
                    .height(Size::Px(9.))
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
        .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; background: {tile()}; box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7); })
        .style(style! { padding-left: {Size::Px(12.)}; padding-right: {Size::Px(5.)}; })
        .height(Size::Px(40.))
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
                    super::account::avatar_of(me, 16.),
                ),
                None => (super::i18n::t("home", "not-logged-in"), None, avatar(None, 16.)),
            };
            let mut lines = vec![label(name, 16.).color(paper(0.95)).into_node()];
            if let Some(rks) = rks {
                lines.push(label(rks, 12.).color(paper(0.6)).into_node());
            }
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(Size::Px(9.))
                .children((
                    flexbox().style(style! { flex-direction: column; align-items: flex-end; }).children(lines),
                    picture,
                ))
                .into_node()
        }));
    let s = shell();
    let m = super::kit::metrics();
    flexbox()
        .style(style! { position: absolute; flex-direction: row; align-items: center; })
        .style(style! { gap: {Size::Px(8.)}; })
        .inset_right(m.map(|m| Size::Px(m.right)))
        .inset_top(m.map(|m| Size::Px(((m.header - 40.) / 2.).round())))
        .children((
            small_button("log-out", false, || super::super::request(|ctx| super::super::pop(ctx, None))),
            small_button("podium", false, move || s.push(Page::Ranking)),
            small_button("mail", true, move || s.push(Page::Mail)),
            small_button("settings", false, move || s.push(Page::Settings)),
            pill.into_node(),
        ))
        .into_node()
}

/// The last play, bottom left: its cover, name, level, grade, score, and
/// accuracy. Tapping it opens the chart's song screen.
fn recent(width: ReadSignal<f32>) -> Node {
    let latest = data::store().latest;
    let m = super::kit::metrics();
    flexbox()
        .style(style! { position: absolute; pointer-events: box-none; })
        .inset_left(m.map(|m| Size::Px(m.left)))
        .inset_bottom(m.map(|m| Size::Px(m.bottom)))
        .children(keyed(latest, move |latest| {
            let Some((chart, record)) = latest.clone() else { return flexbox().into_node() };
            // The cover grows into the song screen and gives way to it.
            let handle = NodeHandle::new();
            let open_chart = chart.clone();
            let shown = super::song::card_opacity(chart.id);
            card()
                .node_handle(super::tour::spot("home.continue"))
                .style(style! { flex-direction: row; align-items: center; overflow: hidden; })
                .style(style! { gap: {Size::Px(14.)}; padding: {(Size::Px(9.), Size::Px(9.), Size::Px(9.), Size::Px(9.))}; border-radius: {Size::Px(7.)}; })
                .width(width.map(Size::Px))
                .background(tile())
                .on_activate(move || {
                    if let Some(rect) = handle.rect() {
                        super::song::open(open_chart.clone(), rect);
                    }
                })
                .children((
                    flexbox()
                        .node_handle(handle)
                        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                        .width(Size::Px(112.))
                        .height(Size::Px(68.))
                        .opacity(shown)
                        .children(super::widgets::cover(&chart, false)),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(3.)).children((
                        super::widgets::caption(super::i18n::d("continue")),
                        super::bold(chart.name.clone(), 24.).style(style! { text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                            super::widgets::level_pill(&chart, 12., false),
                            super::widgets::rank_badge(record.grade(), 22.),
                            super::digits(Rc::<str>::from(format!("{:07}", record.score)), 14.),
                            label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 12.).color(paper(0.65)),
                        )),
                    )),
                ))
                .into_node()
        }))
        .into_node()
}

/// How much the stage is scaled to fit the window: the room below the
/// header, up to a little over its own size, and no more than about half
/// the width so the last play fits beside it.
fn fit() -> ReadSignal<f32> {
    let m = super::kit::metrics();
    computed(move |_| {
        let m = m.get();
        let tall = (m.height - m.header - m.bottom - 8.) / STAGE_H;
        let wide = (m.width * 0.55) / STAGE_W;
        tall.min(wide).clamp(0.5, 1.3)
    })
}

pub fn view() -> Node {
    let m = super::kit::metrics();
    let fit = fit();
    let stage = |content: Node| {
        flexbox()
            .style(style! { position: absolute; pointer-events: box-none; })
            .width(Size::Px(STAGE_W))
            .height(Size::Px(STAGE_H))
            .inset_right(m.map(|m| Size::Px(m.right)))
            .inset_top(computed(move |_| {
                let (m, fit) = (m.get(), fit.get());
                Size::Px(m.header + ((m.height - m.header - m.bottom) - STAGE_H * fit).max(0.) / 2.)
            }))
            .transform_list(fit.map(|f| Transform(vec![TransformOp::Scale(f, f)])))
            .transform_origin(TransformOrigin(Size::Percent(100.), Size::Percent(0.)))
            .children(content)
            .into_node()
    };
    let beside = computed(move |_| {
        let (m, fit) = (m.get(), fit.get());
        (m.width - m.left - m.right - STAGE_W * fit - m.gap).min(416.)
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Home, 1, stage(super::on_art(play_card))),
            block(Page::Home, 2, stage(super::on_art(tiles))),
            block(Page::Home, 4, user()),
            block(Page::Home, 0, super::on_art(move || recent(beside))),
        ))
        .into_node()
}
