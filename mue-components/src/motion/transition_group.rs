//! Animated keyed lists (Vue's `<TransitionGroup>`).
//!
//! [`transition_group`] maps a reactive list to nodes like
//! [`map_keyed`](mue_macroquad::node::map_keyed), and animates the changes:
//!
//! - **enter**: a new item fades/scales/slides in with its
//!   [`PresenceAnimation`];
//! - **leave**: a removed item stays where it was (taken out of the flow)
//!   while it animates out, then it is disposed;
//! - **move**: items whose position changed because of insertions,
//!   removals, or reordering slide from their old place to the new one,
//!   using the FLIP technique (a transform that starts at the old position
//!   and eases to zero), so layout is computed once. Only a change of the
//!   list moves items: when the group is laid out again for another reason
//!   (the window resized, the group's first layouts), its items take their
//!   new places at once, as a browser's FLIP list does.
//!
//! Items present when the group is built appear without animation, as in Vue
//! without `appear`.
//!
//! ```
//! use mue_core::prelude::*;
//! use mue_macroquad::{
//!     node::{IntoNode, text},
//!     style::StyleableExt,
//! };
//! use mue_components::motion::transition_group::transition_group;
//! use mue_components::motion::presence::PresenceAnimation;
//! use std::rc::Rc;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let todos: Signal<Rc<[(u32, Rc<str>)]>> = signal(Rc::from([(1, Rc::from("Write docs"))]));
//! let _list = transition_group(todos, |todo| todo.0, |todo| text(todo.1.clone()))
//!     .animation(PresenceAnimation::fade().slide(0., -8.))
//!     .flex_column();
//! # });
//! ```

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::Hash,
    rc::Rc,
};

use mue_core::{
    Disposable as _,
    effect::{computed, untracked, watch_effect},
    prop::Prop,
    scope::{OwnedScope, current_scope},
    signal::{Access, Signal, signal},
};

use crate::motion::presence::PresenceAnimation;
use mue_macroquad::{
    math::{Rect, Vector},
    motion::transition::Transition,
    node::{
        BuildNode, IntoChildren, IntoNode, Node, NodeContext, NodeHandle, NodeRef, flexbox,
        flexbox::use_container, set_children,
    },
    style::{Size, Style, Styleable, StyleableExt, Transform, TransformOp, values::Position},
};

/// Builder returned by [`transition_group`].
pub struct TransitionGroupBuilder<T: 'static, K: 'static> {
    list: Prop<Rc<[T]>>,
    key_fn: Box<dyn FnMut(&T) -> K>,
    node_fn: Box<dyn FnMut(&T) -> Node>,
    animation: PresenceAnimation,
    transition: Transition,
    move_transition: Transition,
    animate_height: bool,
    style: Style,
}

/// Map a list to keyed nodes and animate entering, leaving, and moving items.
pub fn transition_group<T, K, N>(
    list: impl Into<Prop<Rc<[T]>>>,
    key_fn: impl FnMut(&T) -> K + 'static,
    mut node_fn: impl FnMut(&T) -> N + 'static,
) -> TransitionGroupBuilder<T, K>
where
    T: 'static,
    K: Hash + Eq + Clone + 'static,
    N: IntoNode,
{
    TransitionGroupBuilder {
        list: list.into(),
        key_fn: Box::new(key_fn),
        node_fn: Box::new(move |value| node_fn(value).into_node()),
        animation: PresenceAnimation::fade().scale(0.96),
        transition: Transition::ease_out(0.22),
        move_transition: Transition::ease_out(0.25),
        animate_height: true,
        style: Style::new(),
    }
}

impl<T, K> TransitionGroupBuilder<T, K> {
    /// Enter and leave effect of each item.
    pub fn animation(mut self, animation: PresenceAnimation) -> Self {
        self.animation = animation;
        self
    }

    /// Curve and duration of entering and leaving.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = transition;
        self
    }

    /// Curve and duration of moves; `Transition::Instant` disables them.
    pub fn move_transition(mut self, transition: Transition) -> Self {
        self.move_transition = transition;
        self
    }

    /// Ease the group's height when items arrive or leave (default on), so
    /// what follows the list glides instead of jumping. The group is then
    /// wrapped in an [`auto_height`](crate::motion::auto_height::auto_height)
    /// container.
    pub fn animate_height(mut self, animate: bool) -> Self {
        self.animate_height = animate;
        self
    }
}

impl<T, K> Styleable for TransitionGroupBuilder<T, K> {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Entering(f32),
    Present,
    Leaving(f32),
}

struct Item {
    node: Node,
    /// Owns the item's resources; dropped after the node.
    _owner: Option<OwnedScope>,
    phase: Phase,
    /// 0 hidden .. 1 shown.
    progress: Signal<f32>,
    /// Where a leaving item stays, in window coordinates: the group can move
    /// meanwhile (a bottom-anchored stack shrinks upward from its end), and
    /// the item must not move with it.
    pinned: Signal<Option<Rect>>,
    /// FLIP offset, measured by the item's own layout hook.
    flip: Rc<RefCell<Flip>>,
    shift: Signal<Vector>,
}

#[derive(Default)]
struct Flip {
    /// Offset the move started from and its progress (0..1).
    from: Vector,
    time: f32,
    /// Last layout position relative to the group's top-left corner.
    last: Option<Rect>,
    /// The same position's vertical offset from the group's bottom edge.
    last_from_bottom: f32,
}

/// The group's rectangle in this frame and the one before, to tell which
/// edge held still when its height changed.
#[derive(Clone, Copy, Default)]
struct GroupFrames {
    previous: Option<Rect>,
    current: Option<Rect>,
}

impl GroupFrames {
    /// True when the group's top moved but its bottom stayed: it is
    /// anchored at the bottom (a bottom toast stack), so positions must be
    /// compared from there.
    fn bottom_anchored(&self) -> bool {
        match (self.previous, self.current) {
            (Some(before), Some(now)) => {
                (before.bottom() - now.bottom()).abs() < 0.5 && (before.y - now.y).abs() >= 0.5
            }
            _ => false,
        }
    }
}

/// Whether the group's items may slide to new places: armed when the list
/// changes, and taken by the group's next layout, which its items' layout
/// hooks follow.
#[derive(Default)]
struct Moves {
    armed: Cell<bool>,
    now: Cell<bool>,
}

struct State<K> {
    order: Vec<K>,
    items: HashMap<K, Item>,
    /// Leaving items, kept until their animation ends.
    leaving: Vec<K>,
    initialized: bool,
}

impl<T, K> BuildNode for TransitionGroupBuilder<T, K>
where
    T: 'static,
    K: Hash + Eq + Clone + 'static,
{
    fn build(self, ctx: NodeContext) -> Node {
        if self.animate_height {
            let move_transition = self.move_transition;
            let group = TransitionGroupBuilder {
                animate_height: false,
                ..self
            };
            return crate::motion::auto_height::auto_height(group)
                .transition(move_transition)
                .build(ctx);
        }
        self.build_group(ctx)
    }
}

impl<T, K> TransitionGroupBuilder<T, K>
where
    T: 'static,
    K: Hash + Eq + Clone + 'static,
{
    fn build_group(self, mut ctx: NodeContext) -> Node {
        let Self {
            list,
            mut key_fn,
            mut node_fn,
            animation,
            transition,
            move_transition,
            animate_height: _,
            style,
        } = self;
        ctx.push_style(style);
        ctx.finish(Style::new().flex_column().relative(), move |style| {
            let owner = current_scope();
            let state: Rc<RefCell<State<K>>> = Rc::new(RefCell::new(State {
                order: Vec::new(),
                items: HashMap::new(),
                leaving: Vec::new(),
                initialized: false,
            }));
            let refs: Signal<Rc<[NodeRef]>> = signal(Rc::from([]));
            // The group's bounds, for item hooks that measure moves. Layout
            // publishes a parent before its children, so items read it fresh.
            let group_rect: Rc<RefCell<Option<mue_core::signal::ReadSignal<Rect>>>> =
                Rc::new(RefCell::new(None));
            let frames: Rc<std::cell::Cell<GroupFrames>> = Rc::default();
            let moves: Rc<Moves> = Rc::default();

            // Reconcile the list: create entering items, mark leaving ones.
            {
                let state = state.clone();
                let group_rect = group_rect.clone();
                let frames = frames.clone();
                let moves = moves.clone();
                watch_effect(move || {
                    let values = list.get_clone();
                    untracked(|| {
                        let mut state = state.borrow_mut();
                        let initial = !state.initialized;
                        state.initialized = true;
                        if !initial {
                            moves.armed.set(true);
                        }
                        let keys: Vec<K> = values.iter().map(&mut key_fn).collect();
                        for (value, key) in values.iter().zip(&keys) {
                            if let Some(item) = state.items.get_mut(key) {
                                if let Phase::Leaving(t) = item.phase {
                                    // Re-added while leaving: come back.
                                    item.phase = Phase::Entering(1. - t);
                                    item.pinned.set(None);
                                }
                                continue;
                            }
                            let item = owner.run(|| {
                                let scope = OwnedScope::new_inherited();
                                let item = scope.run(|| {
                                    build_item(
                                        node_fn(value),
                                        animation,
                                        if initial { 1. } else { 0. },
                                        group_rect.clone(),
                                        frames.clone(),
                                        moves.clone(),
                                        move_transition,
                                    )
                                });
                                Item {
                                    _owner: Some(scope),
                                    ..item
                                }
                            });
                            let item = Item {
                                phase: if initial {
                                    Phase::Present
                                } else {
                                    Phase::Entering(0.)
                                },
                                ..item
                            };
                            state.items.insert(key.clone(), item);
                        }
                        let removed: Vec<K> = state
                            .order
                            .iter()
                            .filter(|key| !keys.contains(key))
                            .cloned()
                            .collect();
                        for key in removed {
                            if let Some(item) = state.items.get_mut(&key)
                                && !matches!(item.phase, Phase::Leaving(_))
                            {
                                let t = match item.phase {
                                    Phase::Entering(t) => 1. - t,
                                    _ => 0.,
                                };
                                item.phase = Phase::Leaving(t);
                                // Pin it where it is drawn so the others can
                                // move in: its layout place plus the slide it
                                // may still be in (an item leaving right after
                                // another one left above it), which stops.
                                let last = item.flip.borrow().last.unwrap_or_default();
                                let shift = item.shift.get_untracked();
                                item.flip.borrow_mut().from = Vector::ZERO;
                                item.shift.set(Vector::ZERO);
                                let origin = group_rect
                                    .borrow()
                                    .map(|rect| rect.get_untracked())
                                    .unwrap_or_default();
                                item.pinned.set(Some(Rect::new(
                                    last.x + origin.x + shift.x,
                                    last.y + origin.y + shift.y,
                                    last.w,
                                    last.h,
                                )));
                                if !state.leaving.contains(&key) {
                                    state.leaving.push(key);
                                }
                            }
                        }
                        state.leaving.retain(|key| !keys.contains(key));
                        state.order = keys;
                        refs.set(collect_refs(&state));
                    });
                });
            }
            set_children(computed(move |_| refs.get_clone()).owned());
            use_container(style);
            let rect = mue_macroquad::node::use_rect();
            group_rect.replace(Some(rect));
            // A parent's layout hook runs before its children's, so items
            // see this frame's group rectangle and the previous one.
            style.on_layout.append({
                let frames = frames.clone();
                let moves = moves.clone();
                move |_| {
                    moves.now.set(moves.armed.replace(false));
                    let now = rect.get_untracked();
                    let mut f = frames.get();
                    if f.current != Some(now) {
                        f.previous = f.current;
                        f.current = Some(now);
                        frames.set(f);
                    }
                }
            });

            // Advance enter, leave, and move animations.
            style.on_update.append({
                let state = state.clone();
                move |dt: &f32| {
                    let dt = dt.clamp(0., 0.05);
                    let mut finished = Vec::new();
                    {
                        let mut state = state.borrow_mut();
                        let duration = transition.duration().max(0.001);
                        for (key, item) in state.items.iter_mut() {
                            match item.phase {
                                Phase::Entering(t) => {
                                    let t = (t + dt / duration).min(1.);
                                    item.progress.set(transition.sample(t));
                                    item.phase = if t >= 1. {
                                        Phase::Present
                                    } else {
                                        Phase::Entering(t)
                                    };
                                }
                                Phase::Leaving(t) => {
                                    let t = (t + dt / duration).min(1.);
                                    item.progress.set(1. - transition.sample(t));
                                    item.phase = Phase::Leaving(t);
                                    if t >= 1. {
                                        finished.push(key.clone());
                                    }
                                }
                                Phase::Present => {}
                            }
                            let mut flip = item.flip.borrow_mut();
                            if flip.from != Vector::ZERO {
                                let move_duration = move_transition.duration().max(0.001);
                                flip.time = (flip.time + dt / move_duration).min(1.);
                                let remaining = 1. - move_transition.sample(flip.time);
                                item.shift.set(flip.from * remaining);
                                if flip.time >= 1. {
                                    flip.from = Vector::ZERO;
                                    item.shift.set(Vector::ZERO);
                                }
                            }
                        }
                    }
                    if !finished.is_empty() {
                        let removed: Vec<Item> = {
                            let mut state = state.borrow_mut();
                            state.leaving.retain(|key| !finished.contains(key));
                            let removed = finished
                                .iter()
                                .filter_map(|key| state.items.remove(key))
                                .collect();
                            refs.set(collect_refs(&state));
                            removed
                        };
                        // Dispose nodes after the children no longer list them.
                        drop(removed);
                    }
                }
            });
        })
    }
}

/// Present items in list order, then leaving ones (pinned, out of the flow).
fn collect_refs<K: Hash + Eq>(state: &State<K>) -> Rc<[NodeRef]> {
    state
        .order
        .iter()
        .chain(&state.leaving)
        .filter_map(|key| state.items.get(key))
        .map(|item| *item.node)
        .collect()
}

fn build_item(
    content: Node,
    animation: PresenceAnimation,
    initial: f32,
    group_rect: Rc<RefCell<Option<mue_core::signal::ReadSignal<Rect>>>>,
    frames: Rc<std::cell::Cell<GroupFrames>>,
    moves: Rc<Moves>,
    move_transition: Transition,
) -> Item {
    let progress = signal(initial);
    let pinned: Signal<Option<Rect>> = signal(None);
    let shift = signal(Vector::ZERO);
    let flip = Rc::new(RefCell::new(Flip::default()));
    // The pinned window position, relative to the group as it is now.
    let placed = {
        let group_rect = group_rect.clone();
        computed(move |_| {
            let pinned = pinned.get()?;
            let origin = group_rect.borrow().map(|rect| rect.get()).unwrap_or_default();
            Some(Rect::new(pinned.x - origin.x, pinned.y - origin.y, pinned.w, pinned.h))
        })
    };
    // A column so the item fills the wrapper's width, as it would unwrapped.
    let mut wrapper = flexbox()
        .flex_column()
        .position(pinned.map(|pinned| {
            if pinned.is_some() {
                Position::Absolute
            } else {
                Position::Relative
            }
        }))
        .inset_left(placed.map(|placed| placed.map_or(Size::Auto, |rect| Size::Px(rect.x))))
        .inset_top(placed.map(|placed| placed.map_or(Size::Auto, |rect| Size::Px(rect.y))))
        .width(placed.map(|placed| placed.map_or(Size::Auto, |rect| Size::Px(rect.w))))
        .transform(computed(move |_| {
            let p = progress.get().clamp(0., 1.);
            let hidden = 1. - p;
            let shift = shift.get();
            let mut ops = vec![
                TransformOp::Translate(Size::Px(shift.x), Size::Px(shift.y)),
                animation.translate(hidden),
            ];
            if animation.scale != 1. {
                let scale = animation.scale + (1. - animation.scale) * p;
                ops.push(TransformOp::Scale(scale, scale));
            }
            Transform(ops)
        }));
    if animation.fade {
        wrapper = wrapper.opacity(computed(move |_| progress.get().clamp(0., 1.)));
    }
    // FLIP: this hook runs once the item's new place is published and before
    // anything is drawn, so a moved item starts its slide from where it was
    // drawn last frame instead of flashing at the new place for a frame.
    let handle = NodeHandle::new();
    wrapper = wrapper.node_handle(handle);
    let measure = {
        let flip = flip.clone();
        move |rect: Rect| {
            if pinned.get_untracked().is_some() {
                return;
            }
            let Some(origin) = group_rect.borrow().map(|rect| rect.get_untracked()) else {
                return;
            };
            let relative = Rect::new(rect.x - origin.x, rect.y - origin.y, rect.w, rect.h);
            let from_bottom = rect.y - origin.bottom();
            let mut flip = flip.borrow_mut();
            if let Some(last) = flip.last {
                let dx = last.x - relative.x;
                // Compare from the edge that held still.
                let dy = if frames.get().bottom_anchored() {
                    flip.last_from_bottom - from_bottom
                } else {
                    last.y - relative.y
                };
                if (dx != 0. || dy != 0.) && move_transition.duration() > 0. && moves.now.get() {
                    // Start from where it is drawn now (mid-move included).
                    flip.from = Vector::new(dx, dy) + shift.get_untracked();
                    flip.time = 0.;
                    shift.set(flip.from);
                }
            }
            flip.last = Some(relative);
            flip.last_from_bottom = from_bottom;
        }
    };
    // FLIP: this hook runs once the item's new place is published and before
    // anything is drawn, so a moved item starts its slide from where it was
    // drawn last frame instead of flashing at the new place for a frame.
    wrapper.style_mut().on_layout.append(move |_| {
        if let Some(rect) = handle.rect() {
            measure(rect);
        }
    });
    let node = wrapper.children(content.into_children()).into_node();
    Item {
        node,
        _owner: None,
        phase: Phase::Present,
        progress,
        pinned,
        flip,
        shift,
    }
}
