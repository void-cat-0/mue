//! The home page: the Play card with its rotating chart art, the Event,
//! Multiplayer, Collections, Respack, and Studio tiles, and in the top right Rankings,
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
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, TransformOrigin, percent, px, values::Display},
};
use std::rc::Rc;

/// Seconds each chart stays on the Play card, and the wipe between two.
const BOARD_SWITCH: f32 = 4.;
const BOARD_TRANSIT: f32 = 1.2;

/// How far away the cards are seen from, in px.
const DEPTH: f32 = 560.;
/// Where the cards are placed from: this far left of the window's right
/// edge (the cards and their margin), and the window's middle.
const CENTER: f32 = 560.;
/// How far the cards reach below the window's middle (the tiles' bottom;
/// the Play card reaches less far above it).
const REACH: f32 = 232.;
/// The room kept for the top bar and for Exit, from each edge.
const BARS: f32 = 64.;
/// The most of the window's height the cards take, below and above the
/// middle together.
const FILL: f32 = 0.72;
/// The least room kept left of the cards.
const EDGE: f32 = 24.;

/// How much the cards are scaled on a `width` × `height` window, about
/// the right edge's middle: in proportion to the height, as Phira lays its
/// home out, clear of the top bar and Exit, and narrower windows only as
/// far as their width allows. A big window gets big cards rather than
/// empty room.
pub fn scale(width: f32, height: f32) -> f32 {
    let tall = (height / 2. - BARS).min(height * FILL / 2.) / REACH;
    let wide = (width - EDGE) / CENTER;
    tall.min(wide).max(0.1)
}

/// The background's glow behind the cards, on a `width` × `height`
/// window: its center from the top left, and its radius, in px.
pub fn glow(width: f32, height: f32) -> (f32, f32, f32) {
    let k = scale(width, height);
    (width - 140. * k, height / 2. - 152. * k, 403. * k)
}

/// Phira's `ThreeD::build`: a turn toward `(dx, dy)` (px from the plane's
/// center to the anchor) by up to `angle` radians, seen from [`DEPTH`]
/// away.
fn tilt(dx: f32, dy: f32, angle: f32) -> Transform {
    let (dx, dy) = (dx / DEPTH, dy / DEPTH);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1e-4 || angle == 0. {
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
    // Flat in low quality.
    let angle = if super::theme::low_quality() { 0. } else { angle };
    let transform = computed(move |_| {
        let (ax, ay) = anchor.get();
        tilt(ax - (x + w / 2.), ay - (y + h / 2.), angle)
    });
    flexbox()
        .style(style! { position: absolute; pointer-events: box-none; })
        .inset_right(CENTER - x - w)
        .inset_top(y)
        .width(w)
        .height(h)
        .transform_list(transform)
        .transform_origin(TransformOrigin(percent(50.), percent(50.)))
        .children(content)
}

/// The rotating art behind "Play": every four seconds the next chart
/// squeezes in from the top or the bottom (1.2 s, cubic out).
type Board = Signal<(usize, Option<usize>, f32, bool)>;

fn board(state: Board) -> Node {
    let charts = local_charts();
    let count = charts.len();
    // In low quality the first chart stays.
    let still = super::theme::low_quality();
    use_interval(BOARD_SWITCH + BOARD_TRANSIT, move || {
        if still {
            return;
        }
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
        let height = share.map(move |p| percent(100. * if new { p } else { 1. - p }));
        let at_top = state.map(move |(_, _, _, dir)| dir == new);
        flexbox()
            .style(style! {
                position: absolute; left: 0px; width: 100%; overflow: hidden;
                top: {at_top.map(|top| if top { px(0.) } else { Size::Auto })};
                bottom: {at_top.map(|top| if top { Size::Auto } else { px(0.) })};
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
            border-radius: 4px;
            background: {tile()};
        })
        .box_shadow(card_shadow(1., 5.))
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
                .style(style! { position: absolute; top: 0px; bottom: 0px; left: 0px; pointer-events: none; width: 336px; })
                .background(linear_gradient(
                    (0., 0.5),
                    (1., 0.5),
                    [ColorStop::new(0., Color::new(0., 0., 0., 0.7)), ColorStop::new(1., Color::new(0., 0., 0., 0.))],
                )),
            label(super::i18n::t("home", "play"), 45.).style(style! { position: absolute; left: 22px; top: 22px; }),
            flexbox()
                .style(style! { position: absolute; left: 11px; top: 151px; })
                .children(glyph(&icons().play, 95., paper(0.6))),
        ));
    plane(rect, anchor, 0.08, surface).into_node()
}

/// The cards' and buttons' shadow, `y` px down and `blur` px soft: dark
/// on the dark page, faint on the light one; none in low quality.
fn card_shadow(y: f32, blur: f32) -> mue_macroquad::BoxShadows {
    let alpha = if untracked(super::theme::mode) == super::theme::Mode::Light { 0.16 } else { 0.7 };
    super::theme::shadow(mue_macroquad::BoxShadows::from([mue_macroquad::BoxShadow::new(0., y, blur, Color::new(0., 0., 0., alpha))]))
}

/// A tile with a label and its icon, whole: at the bottom left of a tall
/// tile (Collections), at the right of a half-height one (Event,
/// Multiplayer, Respack, Studio). Phira cuts its filled icons off at the bottom edge;
/// Lucide's thin lines would not read cut.
fn tile_card(rect: (f32, f32, f32, f32), title: Prop<Rc<str>>, icon: Node, action: impl Fn() + 'static) -> Node {
    let (x, y, w, h) = rect;
    let tall = h > 84.;
    let (size, side) = if tall { (31., TALL_ICON) } else { (25., SHORT_ICON) };
    let title_room = if tall { w - 30. } else { w - side - 34. };
    card()
        .style(style! {
            position: absolute; overflow: hidden;
            border-radius: 4px;
            background: {tile()};
        })
        .box_shadow(card_shadow(0., 2.))
        .inset_left(x)
        .inset_top(y)
        .width(w)
        .height(h)
        .on_activate(action)
        .children((
            super::fit(title, size, title_room).style(style! { position: absolute; left: 15px; }).inset_top(if tall { 15. } else { 11. }),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(if tall { 15. } else { w - side - 14. })
                .inset_top(if tall { h - side - 14. } else { (h - side) / 2. })
                .children(icon),
        ))
        .into_node()
}

const TALL_ICON: f32 = 44.;
const SHORT_ICON: f32 = 28.;

/// The tiles' big icons: one line weight for all four, in an opaque gray
/// (a translucent stroke would show darker where its lines cross).
fn tile_ink() -> Brush {
    Brush::Solid(Color::new(0.5, 0.53, 0.59, 1.))
}

/// The Event, Multiplayer, Collections, Respack, and Studio tiles: one
/// plane turned toward (112, -112) by up to 0.14 radians, about the 465 ×
/// 129 box above them. Collections is tall, in the middle; Event and
/// Multiplayer share the first column, Respack and Studio the last.
fn tiles() -> Node {
    let s = shell();
    let anchor = computed(|_| (112., -112.));
    plane(
        (0., -129., 465., 129.),
        anchor,
        0.14,
        (
            tile_card((0., 224., 151., 59.), super::i18n::t("home", "event"), icon("award", SHORT_ICON, tile_ink()), move || s.push(Page::Event)),
            tile_card((0., 294., 151., 59.), super::i18n::t("multiplayer", "multiplayer"), icon("users", SHORT_ICON, tile_ink()), move || s.push(Page::Multiplayer)),
            tile_card((162., 224., 151., 129.), super::i18n::d("collections"), icon("library-big", TALL_ICON, tile_ink()), move || s.push(Page::Collections)),
            tile_card((325., 224., 140., 59.), super::i18n::t("home", "respack"), icon("palette", SHORT_ICON, tile_ink()), move || s.push(Page::Respack)),
            tile_card((325., 294., 140., 59.), super::i18n::d("studio"), icon("pen-tool", SHORT_ICON, tile_ink()), move || s.push(Page::Studio)),
            // What the tip about the tiles points at: the row of them.
            flexbox()
                .node_handle(super::tour::spot("home.tiles"))
                .style(style! { position: absolute; pointer-events: none; left: 0px; top: 224px; width: 465px; height: 129px; }),
        ),
    )
    .into_node()
}

/// A small square in the top bar (Rankings, Messages, Settings), with an
/// optional red dot.
fn small_button(name: &str, dot: impl Into<Prop<bool>>, action: impl Fn() + 'static) -> Node {
    let dot = dot.into();
    card()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0;
            border-radius: 4px;
            background: {tile()};
            width: 42px; height: 42px;
        })
        .box_shadow(card_shadow(0., 2.))
        .on_activate(action)
        .children((
            icon(name, 20., ink(0.95)),
            flexbox()
                .style(style! { position: absolute; border-radius: 999px; background: #e62938; right: 4px; top: 4px; width: 9px; height: 9px; })
                .style(style! { transition: 200ms ease-out; opacity: {dot.map(|on| if on { 1. } else { 0. })}; }),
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
        .style(style! { flex-direction: row; align-items: center; border-radius: 4px; background: {tile()}; })
        .box_shadow(card_shadow(0., 2.))
        .style(style! { padding-left: {named.map(|on| px(if on { 11. } else { 5. }))}; padding-right: 5px; height: 42px; })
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
            let mut lines = vec![label(name, 22.).color(ink(0.95)).into_node()];
            if let Some(rks) = rks {
                lines.push(label(rks, 16.).color(ink(0.6)).into_node());
            }
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 9px; })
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
        .style(style! { right: 17px; top: 17px; gap: 8px; })
        .children((
            small_button("podium", false, move || s.push(Page::Ranking)),
            small_button("mail", super::mail::unread(), move || s.push(Page::Mail)),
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
/// The room Exit takes from the right edge, which the card stays clear of.
const EXIT_ROOM: f32 = 140.;

/// How much the Continue card is scaled beside cards scaled by `cards`:
/// with them, within limits, so it neither crowds a small window's menu
/// nor turns too small to read.
fn recent_scale(cards: f32) -> f32 {
    cards.clamp(0.7, 1.25)
}

/// The last play, bottom left: its cover, name, level, grade, score, and
/// accuracy. Tapping it opens the chart's song screen.
///
/// `width` is the room it has beside the cards (before it is scaled by
/// `scale`, from its bottom left); on a small window it narrows, leaving
/// out the cover and then the accuracy.
fn recent(width: ReadSignal<f32>, scale: ReadSignal<f32>) -> Node {
    let latest = data::store().latest;
    flexbox()
        .style(style! { position: absolute; left: {RECENT_MARGIN}; bottom: {RECENT_MARGIN}; pointer-events: box-none; })
        .transform_list(scale.map(|k| Transform(vec![TransformOp::Scale(k, k)])))
        .transform_origin(TransformOrigin(percent(0.), percent(100.)))
        .children(keyed(latest, move |latest| {
            let Some((chart, record)) = latest.clone() else { return flexbox().into_node() };
            // The cover grows into the song screen and gives way to it.
            let handle = NodeHandle::new();
            let open_chart = chart.clone();
            let shown = super::song::card_opacity(chart.id);
            card()
                .node_handle(super::tour::spot("home.continue"))
                .style(style! { flex-direction: row; align-items: center; overflow: hidden; })
                .style(style! { gap: 13px; padding: 9px 9px 9px 9px; border-radius: 7px; })
                .width(width)
                .background(tile())
                .on_activate(move || {
                    if let Some(rect) = handle.rect() {
                        super::song::open(open_chart.clone(), rect);
                    }
                })
                .children((
                    flexbox()
                        .node_handle(handle)
                        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 112px; height: 67px; })
                        .style(style! { display: {width.map(|w| if w < 360. { Display::None } else { Display::Flex })}; })
                        .opacity(shown)
                        .children(super::widgets::cover(&chart, false)),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 3px; }).children((
                        super::widgets::caption(super::i18n::d("continue")),
                        super::bold(chart.name.clone(), 32.).style(style! { text-overflow: ellipsis; }),
                        flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children((
                            super::widgets::level_pill(&chart, 16., false),
                            super::widgets::rank_badge(record.grade(), 22.),
                            super::digits(Rc::<str>::from(format!("{:07}", record.score)), 19.),
                            label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 16.)
                                .color(ink(0.65))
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
        .style(style! { position: absolute; right: 17px; bottom: 17px; pointer-events: box-none; })
        .children(
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                .style(style! { gap: 6px; padding: 0px 12px; height: 36px; })
                .background(shade(0.4))
                .on_activate(|| super::super::request(|ctx| super::super::pop(ctx, None)))
                .children((super::widgets::icon("log-out", 16., ink(0.85)), label(super::i18n::d("exit"), 19.).color(ink(0.85)))),
        )
        .into_node()
}

pub fn view() -> Node {
    // Home cards are placed from the window's vertical center.
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let fit = viewport.map(|v| scale(v.width, v.height));
    let recent_k = fit.map(recent_scale);
    // The Continue card stays clear of Exit, and stops short of the cards
    // when it would reach under the tiles.
    let recent_w = computed(move |_| {
        let (v, f, k) = (viewport.get(), fit.get(), recent_k.get());
        let room = (v.width - RECENT_MARGIN - EXIT_ROOM) / k;
        let tiles_bottom = v.height / 2. + REACH * f;
        let beside = if tiles_bottom + 8. < v.height - RECENT_MARGIN - RECENT_H * k {
            room
        } else {
            (v.width - CENTER * f - RECENT_MARGIN - 17.) / k
        };
        beside.min(room).clamp(240., RECENT_W)
    });
    let centered = move |content: Node| {
        flexbox()
            .style(style! { position: absolute; left: 0px; top: 50%; width: 100%; height: 0px; pointer-events: box-none; })
            .transform_list(fit.map(|f| Transform(vec![TransformOp::Scale(f, f)])))
            .transform_origin(TransformOrigin(percent(100.), percent(50.)))
            .children(content)
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Home, 1, centered(super::on_art(play_card))),
            block(Page::Home, 2, centered(tiles())),
            block(Page::Home, 4, user()),
            block(Page::Home, 0, recent(recent_w, recent_k)),
            block(Page::Home, 5, exit()),
        ))
        .into_node()
}

