//! The home page: the Play card with its rotating chart art, the Event,
//! Collections, Respack, and Studio tiles, and in the top right Rankings,
//! Messages, Settings, and the player.
//!
//! The cards sit in Phira's 3D tilt (its `ThreeD`): each group is one plane
//! turned about its own center, with a perspective 560 px deep, so the
//! side toward an anchor point recedes. The Play card's anchor follows the
//! finger while it is pressed.
use super::data::{self, local_charts};
use super::widgets::{avatar, card, cover, icon};
use super::{Anim, Page, animate_for, block, cubic_out, glyph, icons, ink, label, now, paper, progress, shade, shell, tile};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::pointer::PointerAction,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, TransformOrigin, values::Display},
};
use std::rc::Rc;

/// Seconds each chart stays on the Play card, and the wipe between two.
const BOARD_SWITCH: f32 = 4.;
const BOARD_TRANSIT: f32 = 1.2;

/// How far away the cards are seen from, in px.
const DEPTH: f32 = 560.;
/// Where the cards are placed from: this far left of the window's right
/// edge, and the window's middle.
const CENTER: f32 = 560.;
/// The width the cards are drawn for, and how far they reach above and
/// below the window's middle; a smaller window scales them down to fit,
/// about the right edge's middle, clear of the top bar and Exit.
const FITS: (f32, f32, f32) = (1120., 190., 232.);
/// The room kept for the top bar and for Exit, from each edge.
const BARS: f32 = 64.;

/// Phira's `ThreeD::build`: a turn toward `(dx, dy)` (px from the plane's
/// center to the anchor) by up to `angle` radians, seen from [`DEPTH`]
/// away.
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

/// A plane covering `rect` (px; x from [`CENTER`], y from the window's
/// middle) turned toward `anchor`; children are placed from its top left.
///
/// The plane keeps its distance from the window's right edge: on a wider
/// window the extra width opens on the left, which Phira keeps for its
/// character art.
fn plane(rect: (f32, f32, f32, f32), anchor: ReadSignal<(f32, f32)>, angle: f32, content: impl IntoChildren) -> FlexboxBuilder {
    let (x, y, w, h) = rect;
    let transform = computed(move |_| {
        let (ax, ay) = anchor.get();
        tilt(ax - (x + w / 2.), ay - (y + h / 2.), angle)
    });
    flexbox()
        .style(style! { position: absolute; pointer-events: box-none; })
        .inset_right(Size::Px(CENTER - x - w))
        .inset_top(Size::Px(y))
        .width(Size::Px(w))
        .height(Size::Px(h))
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
    // The anchor, in px from the center; at rest Phira's (0, 0).
    let anchor_x = Anim::new(0.);
    let anchor_y = Anim::new(0.);
    let anchor = computed(move |_| (anchor_x.get(), anchor_y.get()));
    let handle = super::tour::spot("home.play");
    let state: Board = signal((0usize, None::<usize>, -10_f32, false));
    let rect = (0., -185., 465., 252.);
    // Pressed, the card only turns toward the finger, as in Phira: no
    // shrink on top of the turn, and a faint ripple over the art.
    let surface = ripple_surface()
        .ripple_color(Brush::Solid(Color::new(1., 1., 1., 0.14)))
        .node_handle(handle)
        .style(style! {
            position: absolute; inset: 0px; overflow: hidden;
            border-radius: {Size::Px(4.)};
            background: {tile()};
            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
        })
        .on_pointer_event(move |event| {
            let Some(r) = handle.rect() else { return };
            // Window pixels to px on the (fitted) plane.
            let to_plane = |px: f32| px / r.w.max(1.) * rect.2;
            match event.action() {
                PointerAction::Down | PointerAction::Move => {
                    let at = event.position();
                    anchor_x.go(rect.0 + to_plane(at.x - r.x), 0.2);
                    anchor_y.go(rect.1 + to_plane(at.y - r.y), 0.2);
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
                .width(Size::Px(336.))
                .background(linear_gradient(
                    (0., 0.5),
                    (1., 0.5),
                    [ColorStop::new(0., Color::new(0., 0., 0., 0.7)), ColorStop::new(1., Color::new(0., 0., 0., 0.))],
                )),
            label(super::i18n::t("home", "play"), 45.).style(style! { position: absolute; }).inset_left(Size::Px(22.)).inset_top(Size::Px(22.)),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(Size::Px(11.))
                .inset_top(Size::Px(151.))
                .children(glyph(&icons().play, 95., paper(0.6))),
        ));
    plane(rect, anchor, 0.08, surface).into_node()
}

/// A tile with a label and a big icon cut off by its bottom edge: tall
/// (Event, Collections) or half height (Respack, Studio).
fn tile_card(rect: (f32, f32, f32, f32), title: Prop<Rc<str>>, icon: Node, action: impl Fn() + 'static) -> Node {
    let (x, y, w, h) = rect;
    let tall = h > 84.;
    let (size, side) = if tall { (31., 78.) } else { (25., 56.) };
    card()
        .style(style! {
            position: absolute; overflow: hidden;
            border-radius: {Size::Px(4.)};
            background: {tile()};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .inset_left(Size::Px(x))
        .inset_top(Size::Px(y))
        .width(Size::Px(w))
        .height(Size::Px(h))
        .on_activate(action)
        .children((
            label(title, size).style(style! { position: absolute; }).inset_left(Size::Px(15.)).inset_top(Size::Px(if tall { 15. } else { 11. })),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(Size::Px(if tall { 11. } else { w - side - 7. }))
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
/// toward (112, -112) by up to 0.14 radians, about the 465 × 129 box
/// above them. Event and Collections are tall; Respack and Studio share
/// the last column.
fn tiles() -> Node {
    let s = shell();
    let anchor = computed(|_| (112., -112.));
    plane(
        (0., -129., 465., 129.),
        anchor,
        0.14,
        (
            tile_card((0., 224., 151., 129.), super::i18n::t("home", "event"), icon("medal", 78., tile_ink()), move || s.push(Page::Event)),
            tile_card((162., 224., 151., 129.), super::i18n::d("collections"), icon("layers", 78., tile_ink()), move || s.push(Page::Collections)),
            tile_card((325., 224., 140., 59.), super::i18n::t("home", "respack"), icon("folder", 56., tile_ink()), move || s.push(Page::Respack)),
            tile_card((325., 294., 140., 59.), super::i18n::d("studio"), icon("pencil", 56., tile_ink()), move || s.push(Page::Studio)),
            // What the tip about the tiles points at: the row of them.
            flexbox()
                .node_handle(super::tour::spot("home.tiles"))
                .style(style! { position: absolute; pointer-events: none; })
                .inset_left(Size::Px(0.))
                .inset_top(Size::Px(224.))
                .width(Size::Px(465.))
                .height(Size::Px(129.)),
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
            border-radius: {Size::Px(4.)};
            background: {tile()};
            box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7);
        })
        .width(Size::Px(42.))
        .height(Size::Px(42.))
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
    // On a very narrow window the name gives way, clear of the title.
    let named = mue_macroquad::app::viewport::use_viewport().map(|v| v.width >= 640.);
    // The same tile, height, and corners as the buttons beside it.
    let pill = card()
        .node_handle(super::tour::spot("home.player"))
        .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; background: {tile()}; box-shadow: 0px 0px 2px rgba(0, 0, 0, 0.7); })
        .style(style! { padding-left: {named.map(|on| Size::Px(if on { 11. } else { 5. }))}; padding-right: {Size::Px(5.)}; })
        .height(Size::Px(42.))
        .on_activate(move || match me.get_clone_untracked() {
            Some(me) => super::profile::open(me.id),
            None => super::login::open(),
        })
        .children(keyed(me, move |me| {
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
            let mut lines = vec![label(name, 22.).color(paper(0.95)).into_node()];
            if let Some(rks) = rks {
                lines.push(label(rks, 16.).color(paper(0.6)).into_node());
            }
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(Size::Px(9.))
                .children((
                    flexbox()
                        .style(style! { flex-direction: column; align-items: flex-end; })
                        .style(style! { display: {named.map(|on| if on { Display::Flex } else { Display::None })}; })
                        .children(lines),
                    picture,
                ))
                .into_node()
        }));
    let s = shell();
    flexbox()
        .style(style! { position: absolute; flex-direction: row; align-items: center; })
        .style(style! { right: {Size::Px(17.)}; top: {Size::Px(17.)}; gap: {Size::Px(8.)}; })
        .children((
            small_button("podium", false, move || s.push(Page::Ranking)),
            small_button("mail", true, move || s.push(Page::Mail)),
            small_button("settings", false, move || s.push(Page::Settings)),
            pill.into_node(),
        ))
        .into_node()
}

/// The Continue card's widest size, and its margin from the window's edges.
const RECENT_W: f32 = 414.;
const RECENT_MARGIN: f32 = 34.;
/// The card's height: its cover and padding.
const RECENT_H: f32 = 85.;

/// The last play, bottom left: its cover, name, level, grade, score, and
/// accuracy. Tapping it opens the chart's song screen.
///
/// `width` is the room it has beside the cards; on a small window it
/// narrows, leaving out the cover and then the accuracy.
fn recent(width: ReadSignal<f32>) -> Node {
    let latest = data::store().latest;
    flexbox()
        .style(style! { position: absolute; left: {Size::Px(RECENT_MARGIN)}; bottom: {Size::Px(RECENT_MARGIN)}; pointer-events: box-none; })
        .children(keyed(latest, move |latest| {
            let Some((chart, record)) = latest.clone() else { return flexbox().into_node() };
            // The cover grows into the song screen and gives way to it.
            let handle = NodeHandle::new();
            let open_chart = chart.clone();
            let shown = super::song::card_opacity(chart.id);
            card()
                .node_handle(super::tour::spot("home.continue"))
                .style(style! { flex-direction: row; align-items: center; overflow: hidden; })
                .style(style! { gap: {Size::Px(13.)}; padding: {(Size::Px(9.), Size::Px(9.), Size::Px(9.), Size::Px(9.))}; border-radius: {Size::Px(7.)}; })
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
                        .height(Size::Px(67.))
                        .style(style! { display: {width.map(|w| if w < 360. { Display::None } else { Display::Flex })}; })
                        .opacity(shown)
                        .children(super::widgets::cover(&chart, false)),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(3.)).children((
                        super::widgets::caption(super::i18n::d("continue")),
                        super::bold(chart.name.clone(), 32.).style(style! { text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                            super::widgets::level_pill(&chart, 16., false),
                            super::widgets::rank_badge(record.grade(), 22.),
                            super::digits(Rc::<str>::from(format!("{:07}", record.score)), 19.),
                            label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 16.)
                                .color(paper(0.65))
                                .style(style! { display: {width.map(|w| if w < 280. { Display::None } else { Display::Flex })}; }),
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
        .style(style! { position: absolute; right: {Size::Px(17.)}; bottom: {Size::Px(17.)}; pointer-events: box-none; })
        .children(
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(0.))}; })
                .height(Size::Px(36.))
                .background(shade(0.4))
                .on_activate(|| super::super::request(|ctx| super::super::pop(ctx, None)))
                .children((super::widgets::icon("log-out", 16., ink(0.85)), label(super::i18n::d("exit"), 19.).color(ink(0.85)))),
        )
        .into_node()
}

pub fn view() -> Node {
    // Home cards are placed from the window's vertical center.
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let fit = viewport.map(|v| {
        let half = v.height / 2. - BARS;
        (v.width / FITS.0).min(half / FITS.1).min(half / FITS.2).min(1.)
    });
    // The Continue card stops short of the cards when it would reach
    // under the tiles.
    let recent_w = computed(move |_| {
        let (v, f) = (viewport.get(), fit.get());
        let tiles_bottom = v.height / 2. + FITS.2 * f;
        if tiles_bottom + 8. < v.height - RECENT_MARGIN - RECENT_H {
            return RECENT_W;
        }
        (v.width - CENTER * f - RECENT_MARGIN - 17.).clamp(240., RECENT_W)
    });
    let centered = move |content: Node| {
        flexbox()
            .style(style! { position: absolute; left: 0px; top: 50%; width: 100%; height: 0px; pointer-events: box-none; })
            .transform_list(fit.map(|f| Transform(vec![TransformOp::Scale(f, f)])))
            .transform_origin(TransformOrigin(Size::Percent(100.), Size::Percent(50.)))
            .children(content)
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Home, 1, centered(super::on_art(play_card))),
            block(Page::Home, 2, centered(super::on_art(tiles))),
            block(Page::Home, 4, user()),
            block(Page::Home, 0, super::on_art(move || recent(recent_w))),
            block(Page::Home, 5, exit()),
        ))
        .into_node()
}

