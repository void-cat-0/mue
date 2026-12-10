//! Brief notifications: [`toast`] and its host, [`toaster`].
//!
//! Mount one [`toaster`] in the app's root; then `toast(title)…show()` from
//! anywhere queues a notification. A toast is an [`alert`] card in the
//! toast layer, stacked with the others at one of six window positions, the
//! newest nearest the window's edge. Colors follow the color mode; sizes
//! are in `rem`.
//!
//! The host moves every toast itself, frame by frame:
//!
//! - **enter**: the stack first makes room (the toasts farther from the
//!   edge glide away), then the toast slides in from its side, by default
//!   the side its position is on (the left or right edge for the corners,
//!   the top or bottom edge for the centered positions; see
//!   [`ToastBuilder::enter_from`]). A toast stays hidden until it has been
//!   measured, and toasts queued together slide in one after another.
//! - **leave**: after its duration (5 s by default, counted from when it
//!   starts sliding in), with its close button, or with [`close_toast`], it
//!   slides back out to its side (or, for the top and bottom edges, fades
//!   out where it is), and only then does the stack close the gap.
//!
//! Interrupted motions continue from where the toast is drawn, and toasts
//! never overlap one another while the stack moves.
//!
//! [`ToastBuilder::pill`] draws the card as a capsule as wide as its text,
//! [`ToastBuilder::countdown`] adds a thin bar to the card that shrinks
//! with the remaining time, and [`ToastBuilder::render`] replaces the card
//! with the app's own: the host still stacks and moves it, and the
//! [`ToastView`] it receives has the texts, the remaining time, and a way to
//! close it.
//!
//! (`no_run`: toasts move and close with the app's frames.)
//!
//! ```no_run
//! use mue_components::prelude::*;
//! use mue_macroquad::{node::{flexbox, text}, style::{Size, Styleable, StyleableExt}};
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! // Once, next to the app's content:
//! let _root = stack().children((text("App"), toaster()));
//!
//! // Anywhere, for example in a button's action:
//! let id = toast("Profile saved")
//!     .description("Your changes are live.")
//!     .status(AlertStatus::Success)
//!     .countdown(true)
//!     .pill(true)
//!     .show();
//! close_toast(id);
//!
//! // The app's own card, sliding in from the right edge at the top right,
//! // with a bar that shrinks with the remaining time:
//! toast("Copied")
//!     .position(ToastPosition::TopRight)
//!     .duration(Some(2.))
//!     .render(|view| {
//!         let (title, remaining) = (view.title.clone(), view.remaining);
//!         flexbox()
//!             .flex_column()
//!             .padding((Size::Rem(0.75),))
//!             .background(mue_macroquad::paint::color::Color::BLACK)
//!             .on_activate(move || view.close())
//!             .children((
//!                 text(title),
//!                 flexbox()
//!                     .height(Size::Px(2.))
//!                     .width(remaining.map(|left| Size::Percent(left * 100.)))
//!                     .background(mue_macroquad::paint::color::Color::WHITE),
//!             ))
//!     })
//!     .show();
//! # });
//! ```

use std::{cell::RefCell, rc::Rc};

use mue_core::prelude::*;
use mue_macroquad::{
    app::viewport::use_viewport,
    input::hit_test::PointerEvents,
    math::Vector,
    node::{
        BuildNode, FlexboxBuilder, IntoChildren, IntoNode, Node, NodeContext, NodeHandle, NodeRef,
        flexbox, flexbox::use_container, set_children,
    },
    overlay::layer::{Layer, teleport},
    style::{
        BoxShadows, Size, Style, Styleable, StyleableExt, Transform, TransformOp, TransformOrigin,
        root_font_size,
    },
};

use crate::{
    controls::{AlertStatus, AlertVariant, alert, alert_description, alert_title},
    system,
};

/// Where toasts stack in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToastPosition {
    /// Centered along the top edge.
    Top,
    /// The top-left corner.
    TopLeft,
    /// The top-right corner.
    TopRight,
    /// Centered along the bottom edge.
    #[default]
    Bottom,
    /// The bottom-left corner.
    BottomLeft,
    /// The bottom-right corner.
    BottomRight,
}

impl ToastPosition {
    const ALL: [Self; 6] = [
        Self::Top,
        Self::TopLeft,
        Self::TopRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    /// Whether it stacks down from the window's top edge.
    pub fn is_top(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }

    /// The edge a toast at this position enters from unless
    /// [`ToastBuilder::enter_from`] picks another: the left or right edge
    /// for the corners, the top or bottom edge for the centered positions.
    pub fn side(self) -> ToastSide {
        match self {
            Self::Top => ToastSide::Top,
            Self::Bottom => ToastSide::Bottom,
            Self::TopLeft | Self::BottomLeft => ToastSide::Left,
            Self::TopRight | Self::BottomRight => ToastSide::Right,
        }
    }
}

/// A window edge a toast slides in from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastSide {
    Top,
    Bottom,
    Left,
    Right,
}

impl ToastSide {
    fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    /// The unit vector pointing toward this edge.
    fn direction(self) -> Vector {
        match self {
            Self::Top => Vector::new(0., -1.),
            Self::Bottom => Vector::new(0., 1.),
            Self::Left => Vector::new(-1., 0.),
            Self::Right => Vector::new(1., 0.),
        }
    }
}

/// Identifies a shown toast, for [`close_toast`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ToastId(u64);

/// What a custom card ([`ToastBuilder::render`]) shows and can do.
#[derive(Clone)]
pub struct ToastView {
    /// Identifies it, for [`close_toast`].
    pub id: ToastId,
    /// The title text.
    pub title: Rc<str>,
    /// The text under the title, if any.
    pub description: Option<Rc<str>>,
    /// What it reports; it picks the color and the icon.
    pub status: AlertStatus,
    /// The alert style.
    pub variant: AlertVariant,
    /// Whether the toast asked for a close button.
    pub closable: bool,
    /// Where it stacks.
    pub position: ToastPosition,
    /// The part of the duration still left, from 1 when the toast starts
    /// sliding in down to 0 when it closes by itself. Stays 1 without a
    /// duration, and holds its value once the toast is closed early.
    pub remaining: ReadSignal<f32>,
}

impl ToastView {
    /// Close this toast (it slides or fades out).
    pub fn close(&self) {
        close_toast(self.id);
    }
}

type Render = Rc<dyn Fn(ToastView) -> Node>;

struct Entry {
    id: ToastId,
    title: Rc<str>,
    description: Option<Rc<str>>,
    status: AlertStatus,
    variant: AlertVariant,
    duration: Option<f32>,
    closable: bool,
    countdown: bool,
    pill: bool,
    position: ToastPosition,
    side: ToastSide,
    render: Option<Render>,
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

mue_core::local! {
    static TOASTS: Signal<Rc<[Rc<Entry>]>> = Scope::null().run(|| signal(Rc::from([])));
    static NEXT_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Builder returned by [`toast`]; call [`show`](ToastBuilder::show).
pub struct ToastBuilder {
    title: Rc<str>,
    description: Option<Rc<str>>,
    status: AlertStatus,
    variant: AlertVariant,
    duration: Option<f32>,
    closable: bool,
    countdown: bool,
    pill: bool,
    position: ToastPosition,
    side: Option<ToastSide>,
    render: Option<Render>,
}

/// A notification titled `title`: an info toast on a surface card at the
/// bottom, closing after 5 seconds, with a close button.
pub fn toast(title: impl Into<Rc<str>>) -> ToastBuilder {
    ToastBuilder {
        title: title.into(),
        description: None,
        status: AlertStatus::Info,
        variant: AlertVariant::Surface,
        duration: Some(5.),
        closable: true,
        countdown: false,
        pill: false,
        position: ToastPosition::Bottom,
        side: None,
        render: None,
    }
}

impl ToastBuilder {
    /// A second line under the title.
    pub fn description(mut self, description: impl Into<Rc<str>>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Color and icon (info by default).
    pub fn status(mut self, status: AlertStatus) -> Self {
        self.status = status;
        self
    }

    /// The card's alert variant ([`AlertVariant::Surface`] by default).
    pub fn variant(mut self, variant: AlertVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Seconds before it closes by itself, counted from when it starts
    /// sliding in; `None` keeps it until closed.
    pub fn duration(mut self, seconds: Option<f32>) -> Self {
        self.duration = seconds;
        self
    }

    /// Show a close button (default on).
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Draw a thin bar along the card's bottom that shrinks with the
    /// remaining time (default off; nothing shows without a duration).
    pub fn countdown(mut self, countdown: bool) -> Self {
        self.countdown = countdown;
        self
    }

    /// Draw the card as a capsule (fully rounded ends) as wide as its text,
    /// up to the usual 22 rem, instead of a rounded rectangle of that width
    /// (default off). The countdown bar then runs along the capsule's
    /// bottom, clipped to its curve.
    pub fn pill(mut self, pill: bool) -> Self {
        self.pill = pill;
        self
    }

    /// Where it stacks (bottom center by default).
    pub fn position(mut self, position: ToastPosition) -> Self {
        self.position = position;
        self
    }

    /// The edge it slides in from; by default [`ToastPosition::side`].
    /// From the left or right edge it also slides back out that way; from
    /// the top or bottom edge it fades out where it is.
    pub fn enter_from(mut self, side: ToastSide) -> Self {
        self.side = Some(side);
        self
    }

    /// Draw the toast with `view` instead of the alert card. The host still
    /// stacks and moves it; the card decides its own width (at most the
    /// window's, less the margins) and closes itself
    /// with [`ToastView::close`] if it wants a close button.
    pub fn render<N: IntoNode>(mut self, view: impl Fn(ToastView) -> N + 'static) -> Self {
        self.render = Some(Rc::new(move |toast| view(toast).into_node()));
        self
    }

    /// Queue the toast. It appears in the mounted [`toaster`]; without one
    /// it is kept until closed but not drawn.
    pub fn show(self) -> ToastId {
        let id = ToastId(NEXT_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        }));
        let entry = Rc::new(Entry {
            id,
            title: self.title,
            description: self.description,
            status: self.status,
            variant: self.variant,
            duration: self.duration.map(|seconds| seconds.max(0.)),
            closable: self.closable,
            countdown: self.countdown,
            pill: self.pill,
            position: self.position,
            side: self.side.unwrap_or(self.position.side()),
            render: self.render,
        });
        TOASTS.with(|toasts| {
            toasts.update(|toasts| {
                *toasts = toasts.iter().cloned().chain([entry]).collect();
            });
        });
        id
    }
}

/// Close a toast (it slides or fades out); nothing happens if it is already
/// closed.
pub fn close_toast(id: ToastId) {
    let _ = TOASTS.try_with(|toasts| {
        if toasts.get_clone_untracked().iter().any(|entry| entry.id == id) {
            toasts.update(|toasts| {
                *toasts = toasts.iter().filter(|entry| entry.id != id).cloned().collect();
            });
        }
    });
}

/// Close every toast.
pub fn close_all_toasts() {
    let _ = TOASTS.try_with(|toasts| {
        if !toasts.get_clone_untracked().is_empty() {
            toasts.set(Rc::from([]));
        }
    });
}

/// A flex container that pointers pass through: only its children can be
/// hit. The toast areas span the window but must not block the page.
fn pass_through() -> FlexboxBuilder {
    flexbox().pointer_events(PointerEvents::BoxNone)
}

/// Builder returned by [`toaster`].
pub struct ToasterBuilder;

/// The host that draws toasts: mount exactly one, anywhere in the app (it
/// draws in [`Layer::Toast`] and takes no space).
pub fn toaster() -> ToasterBuilder {
    ToasterBuilder
}

impl BuildNode for ToasterBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        teleport(Layer::Toast, || Host).build(ctx)
    }
}

/// Making room for an entering toast, and closing a leaving one's gap.
///
/// This and the other durations are for a whole way (0 to 1); a motion that starts part of
/// the way there takes that part of the time.
const MAKE_ROOM: f32 = 0.3;
/// Sliding in, in seconds for the whole way.
const ENTER: f32 = 0.32;
/// Sliding or fading out, in seconds for the whole way.
const LEAVE: f32 = 0.22;
/// How much a toast fading out where it is shrinks.
const LEAVE_SCALE: f32 = 0.95;

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

fn ease_in(t: f32) -> f32 {
    t * t
}

/// Gentle at both ends and never fast in between, for the stack's glides
/// (several at once add up).
fn ease_in_out(t: f32) -> f32 {
    (1. - (t * std::f32::consts::PI).cos()) / 2.
}

/// A value easing toward a target. Retargeting starts from the current
/// value, so an interrupted motion continues from where it is drawn.
#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    t: f32,
    duration: f32,
    curve: fn(f32) -> f32,
}

impl Tween {
    fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            t: 1.,
            duration: 0.,
            curve: ease_out,
        }
    }

    fn value(&self) -> f32 {
        if self.t >= 1. {
            self.to
        } else {
            self.from + (self.to - self.from) * (self.curve)(self.t)
        }
    }

    fn settled_at(&self, value: f32) -> bool {
        self.t >= 1. && self.to == value
    }

    /// Head for `to`, taking `full` seconds for the whole way.
    fn aim(&mut self, to: f32, full: f32, curve: fn(f32) -> f32) {
        if self.to == to {
            return;
        }
        let from = self.value();
        *self = Self {
            from,
            to,
            t: 0.,
            duration: full * (to - from).abs(),
            curve,
        };
        if self.duration <= 0. {
            self.t = 1.;
        }
    }

    fn step(&mut self, dt: f32) {
        if self.t < 1. {
            self.t = (self.t + dt / self.duration).min(1.);
        }
    }
}

struct Item {
    entry: Rc<Entry>,
    /// The positioned strip; dropped before the scope that owns its parts.
    node: Node,
    _scope: Option<OwnedScope>,
    /// The card, measured each frame.
    card: NodeHandle,
    /// The card's layout size, once it has been laid out.
    size: Option<Vector>,
    /// How much of its place in the stack it takes (0..1).
    room: Tween,
    /// How far it has slid in (0 out of view, 1 in place).
    shown: Tween,
    leaving: bool,
    /// The slide offset and `shown` when a toast entering from the top or
    /// bottom edge started leaving: it fades out there instead of sliding
    /// back across the stack.
    held: Option<(Vector, f32)>,
    /// The slide offset and the place in the stack drawn last frame.
    slide: Vector,
    offset: f32,
    /// Seconds since it started sliding in.
    elapsed: f32,
    transform: Signal<Transform>,
    opacity: Signal<f32>,
    pointer: Signal<PointerEvents>,
    remaining: Signal<f32>,
}

impl Item {
    fn visible(&self) -> bool {
        self.shown.value() > 0.
    }

    /// How far its near side is drawn from where the stack starts, along
    /// the stack (last frame): less than its place's offset while it slides
    /// in from the window's top or bottom edge, across newer toasts' places.
    fn drawn_offset(&self, top: bool) -> f32 {
        self.offset + if top { self.slide.y } else { -self.slide.y }
    }

    fn start_leaving(&mut self) {
        if self.leaving {
            return;
        }
        self.leaving = true;
        if self.entry.side.is_vertical() {
            self.held = Some((self.slide, self.shown.value()));
        }
    }

    fn finished(&self) -> bool {
        self.leaving && self.shown.settled_at(0.) && self.room.settled_at(0.)
    }
}

/// The host's root: a pass-through layer over the window holding one
/// absolutely positioned strip per toast.
struct Host;

impl BuildNode for Host {
    fn build(self, ctx: NodeContext) -> Node {
        let rem = root_font_size();
        let viewport = use_viewport();
        ctx.finish(
            Style::new()
                .absolute()
                .inset((Size::Px(0.),))
                .pointer_events(PointerEvents::BoxNone),
            move |style| {
                let owner = current_scope();
                let items: Rc<RefCell<Vec<Item>>> = Rc::default();
                let refs: Signal<Rc<[NodeRef]>> = signal(Rc::from([]));
                // The default card: 22 rem wide, narrower on small windows.
                let card_width = computed(move |_| {
                    let rem = rem.get();
                    Size::Px((22. * rem).min(viewport.get().width - 2. * rem).max(0.))
                });

                // Add new toasts; mark closed ones as leaving.
                {
                    let items = items.clone();
                    let toasts = TOASTS.with(|toasts| **toasts);
                    watch_effect(move || {
                        let list = toasts.get_clone();
                        untracked(|| {
                            let fresh: Vec<Rc<Entry>> = {
                                let items = items.borrow();
                                list.iter()
                                    .filter(|entry| !items.iter().any(|item| item.entry.id == entry.id))
                                    .cloned()
                                    .collect()
                            };
                            let built: Vec<Item> = fresh
                                .into_iter()
                                .map(|entry| owner.run(|| build_item(entry, card_width)))
                                .collect();
                            let mut items = items.borrow_mut();
                            items.extend(built);
                            for item in items.iter_mut() {
                                if !list.iter().any(|entry| entry.id == item.entry.id) {
                                    item.start_leaving();
                                }
                            }
                            refs.set(items.iter().map(|item| *item.node).collect());
                        });
                    });
                }
                set_children(computed(move |_| refs.get_clone()).owned());
                use_container(style);

                style.on_update.append(move |dt: &f32| {
                    let timer_dt = dt.clamp(0., 1.);
                    let dt = dt.clamp(0., 0.034);
                    let viewport = viewport.get_untracked();
                    let rem = rem.get_untracked();
                    let mut expired = Vec::new();
                    let finished = {
                        let mut items = items.borrow_mut();
                        for item in items.iter_mut() {
                            item.size = item.card.rect().map(|rect| rect.size()).or(item.size);
                        }
                        for position in ToastPosition::ALL {
                            advance(&mut items, position, dt, rem, viewport.width, viewport.height);
                        }
                        for item in items.iter_mut() {
                            update_timer(item, timer_dt, &mut expired);
                        }
                        let before = items.len();
                        let mut finished = Vec::new();
                        let mut index = 0;
                        while index < items.len() {
                            if items[index].finished() {
                                finished.push(items.remove(index));
                            } else {
                                index += 1;
                            }
                        }
                        if items.len() != before {
                            refs.set(items.iter().map(|item| *item.node).collect());
                        }
                        finished
                    };
                    // Dispose nodes after the children no longer list them.
                    drop(finished);
                    for id in expired {
                        close_toast(id);
                    }
                });
            },
        )
    }
}

/// Count down a shown toast's duration.
fn update_timer(item: &mut Item, dt: f32, expired: &mut Vec<ToastId>) {
    if item.leaving || item.shown.to != 1. {
        return;
    }
    item.elapsed += dt;
    if let Some(duration) = item.entry.duration {
        let left = if duration > 0. {
            (1. - item.elapsed / duration).clamp(0., 1.)
        } else {
            0.
        };
        // Only a countdown bar or a custom card reads it.
        if item.entry.countdown || item.entry.render.is_some() {
            item.remaining.set(left);
        }
        if left <= 0. {
            expired.push(item.entry.id);
        }
    }
}

/// Advance the toasts at `position` by `dt` and place them.
///
/// Walks from the oldest (farthest from the edge) to the newest, tracking whether any toast
/// farther out is visible or about to slide in, the least distance from the edge any of them
/// is drawn at, and whether one is still waiting to slide in: toasts slide in in the order they
/// were shown, so an older one never slides across a newer one.
fn advance(items: &mut [Item], position: ToastPosition, dt: f32, rem: f32, width: f32, height: f32) {
    // Newest first: the newest toast sits nearest the window's edge.
    let mut order: Vec<usize> = (0..items.len())
        .filter(|&index| items[index].entry.position == position)
        .collect();
    if order.is_empty() {
        return;
    }
    order.sort_by_key(|&index| std::cmp::Reverse(items[index].entry.id));
    let gap = 0.5 * rem;
    let top = position.is_top();
    let (mut visible_beyond, mut nearest_beyond, mut waiting_beyond) = (false, f32::INFINITY, false);
    for &index in order.iter().rev() {
        let item = &mut items[index];
        if item.leaving {
            if item.shown.value() > 0. {
                // Slide or fade out first, in its place.
                item.shown.aim(0., LEAVE, ease_in);
            } else if visible_beyond {
                // Then close the gap.
                item.room.aim(0., MAKE_ROOM, ease_in_out);
            } else {
                // Nothing visible would move.
                item.room = Tween::at(0.);
            }
        } else if item.size.is_some() {
            if !item.room.settled_at(1.) {
                if visible_beyond {
                    item.room.aim(1., MAKE_ROOM, ease_in_out);
                } else {
                    item.room = Tween::at(1.);
                }
            }
            // Slide in once there is room, every older toast has slid in, and
            // none is still drawn across this one's place.
            let far_side = item.offset + item.size.map_or(0., |size| size.y);
            if item.room.settled_at(1.) && !waiting_beyond && nearest_beyond >= far_side - 0.5 {
                item.shown.aim(1., ENTER, ease_out);
            }
        }
        if item.visible() || item.shown.to == 1. {
            visible_beyond = true;
            nearest_beyond = nearest_beyond.min(item.drawn_offset(top));
        }
        if !item.leaving && item.shown.to != 1. {
            waiting_beyond = true;
        }
        item.room.step(dt);
        item.shown.step(dt);
    }

    // Place them: each one after the room the nearer ones take.
    let mut offset = 0.;
    for &index in &order {
        let item = &mut items[index];
        let size = item.size.unwrap_or(Vector::ZERO);
        let stack = if top { offset } else { -offset };
        item.offset = offset;
        offset += item.room.value() * (size.y + gap);
        let Some(rect) = item.card.rect() else {
            continue;
        };
        let shown = item.shown.value();
        // Where it rests, in window coordinates.
        let x = rect.x;
        let y = rect.y + stack;
        // Far enough to be out of the window, shadow included.
        let margin = 2. * rem;
        let distance = match item.entry.side {
            ToastSide::Top => y + rect.h + margin,
            ToastSide::Bottom => height - y + margin,
            ToastSide::Left => x + rect.w + margin,
            ToastSide::Right => width - x + margin,
        };
        let mut scale = 1.;
        let slide = match item.held {
            Some((held, from)) => {
                if from > 0. {
                    scale = 1. - (1. - LEAVE_SCALE) * (1. - shown / from);
                }
                held
            }
            None => item.entry.side.direction() * distance * (1. - shown),
        };
        item.slide = slide;
        let mut ops = vec![TransformOp::Translate(
            Size::Px(slide.x),
            Size::Px(slide.y + stack),
        )];
        if scale != 1. {
            ops.push(TransformOp::Scale(scale, scale));
        }
        item.transform.set(Transform(ops));
        item.opacity.set(shown);
        item.pointer.set(if item.leaving || shown <= 0. {
            PointerEvents::None
        } else {
            PointerEvents::Auto
        });
    }
}

fn build_item(entry: Rc<Entry>, card_width: ReadSignal<Size>) -> Item {
    let scope = OwnedScope::new_inherited();
    let item = scope.run(|| {
        let transform = signal(Transform::default());
        let opacity = signal(0.);
        let pointer = signal(PointerEvents::None);
        let remaining = signal(1.);
        let card = NodeHandle::new();
        let content = match &entry.render {
            Some(render) => render(ToastView {
                id: entry.id,
                title: entry.title.clone(),
                description: entry.description.clone(),
                status: entry.status,
                variant: entry.variant,
                closable: entry.closable,
                position: entry.position,
                remaining: *remaining,
            }),
            None => default_card(&entry, *remaining, card_width),
        };
        let edge = Size::Rem(1.);
        // A strip between the window's side margins aligns the card; the
        // card itself carries the motion.
        let mut strip = pass_through()
            .absolute()
            .inset_left(edge)
            .inset_right(edge)
            .flex_column();
        strip = match entry.position {
            ToastPosition::Top | ToastPosition::Bottom => strip.items_center(),
            ToastPosition::TopLeft | ToastPosition::BottomLeft => strip.items_start(),
            ToastPosition::TopRight | ToastPosition::BottomRight => strip.items_end(),
        };
        strip = if entry.position.is_top() {
            strip.inset_top(edge)
        } else {
            strip.inset_bottom(edge)
        };
        let node = strip
            .children(
                flexbox()
                    .flex_column()
                    .max_width(Size::Percent(100.))
                    .node_handle(card)
                    .transform(transform)
                    .opacity(opacity)
                    .pointer_events(pointer)
                    .children(content.into_children()),
            )
            .into_node();
        Item {
            entry: entry.clone(),
            node,
            _scope: None,
            card,
            size: None,
            room: Tween::at(0.),
            shown: Tween::at(0.),
            leaving: false,
            held: None,
            slide: Vector::ZERO,
            offset: 0.,
            elapsed: 0.,
            transform,
            opacity,
            pointer,
            remaining,
        }
    });
    Item {
        _scope: Some(scope),
        ..item
    }
}

/// The alert card, with the countdown bar if asked for.
fn default_card(entry: &Entry, remaining: ReadSignal<f32>, width: ReadSignal<Size>) -> Node {
    let id = entry.id;
    let mut card = alert(entry.status).variant(entry.variant);
    if entry.closable {
        card = card.on_close(move || close_toast(id));
    }
    // Builders, built inside the alert so they take its text color.
    let title = alert_title(entry.title.clone());
    let text = match &entry.description {
        Some(description) => (title, alert_description(description.clone())).into_children_plan(),
        None => title.into_children_plan(),
    };
    let mut frame = flexbox().relative().box_shadow(BoxShadows::elevation(12.));
    frame = if entry.pill {
        // As wide as its text; the card and countdown bar are clipped to the
        // capsule, and the outline is redrawn on its edge.
        let frame = frame
            .max_width(width)
            .radius(system::radius::FULL)
            .clip_radius(system::radius::FULL);
        if entry.variant == AlertVariant::Surface {
            frame.outline(Size::Px(1.), system::border(), Size::Px(-1.))
        } else {
            frame
        }
    } else {
        frame.width(width).radius(system::radius::MD)
    };
    let card = card.children(text);
    if entry.countdown && entry.duration.is_some() {
        let palette = entry.status.palette();
        let color = if entry.variant == AlertVariant::Solid {
            system::on_accent(palette)
        } else {
            system::accent(palette)
        };
        // Inset by the corner radius so square corners need no clip. Scaled,
        // not resized, so the card is not laid out again.
        let inset = if entry.pill { Size::Px(0.) } else { system::radius::MD };
        let bar = flexbox()
            .absolute()
            .inset_left(inset)
            .inset_right(inset)
            .inset_bottom(Size::Px(0.))
            .height(Size::Rem(0.1875))
            .background(color)
            .transform_origin(TransformOrigin(Size::Percent(0.), Size::Percent(50.)))
            .transform(remaining.map(|left| Transform(vec![TransformOp::Scale(left, 1.)])));
        frame.children((card, bar)).into_node()
    } else {
        frame.children(card).into_node()
    }
}
