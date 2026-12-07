//! Layout/geometry preparation is repeatable; frame updates run separately.
//!
//! Preparation is incremental, node by node. Each published node keeps a
//! reaction over the inputs its publication read: its children, scroll
//! offset, font size, transform, and whatever its layout hooks read. When
//! one of them changes, the node is marked dirty and each ancestor learns
//! that something inside it is. Taffy keeps its own dirty marks for styles
//! and measurement. A frame where neither kind of mark is set reuses the last
//! geometry without walking the tree; otherwise the walk enters only the
//! subtrees that are dirty, contain a dirty node, were laid out again, or
//! moved, and leaves everything else as it was published.

use super::{Children, NodeRef};
use crate::{
    app::runtime::Runtime,
    math::{Edges, Rect, Vector},
    style::{FontSize, FontSizeExt},
};
use mue_core::{
    batch,
    effect::{Reaction, create_reaction},
    signal::Access,
};
use rustc_hash::FxHashSet;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use taffy::{AvailableSpace, Size};

/// A node's part in incremental preparation: what its last publication saw,
/// and whether that is stale.
pub(crate) struct NodeGeometry {
    /// The parent it was published under.
    parent: Option<NodeRef>,
    /// An input of this node's geometry changed, or it was never published.
    dirty: bool,
    /// A descendant is dirty (so every ancestor of a dirty node has this set).
    inside: bool,
    /// The publication pass that last visited the node.
    pass: u32,
    /// Children, origin, and snapped child offset as last published.
    children: Rc<[NodeRef]>,
    origin: Option<Vector>,
    offset: Vector,
    /// How far the subtree below moved since its rects were last published:
    /// it was out of sight, so only this node's rect and ink moved.
    drift: Vector,
    /// How far this node's children moved without being published one by
    /// one (a long ordered list scrolled): a child is behind by `lag` minus
    /// its `lag_seen`.
    lag: Vector,
    /// The parent's `lag` when this node was last published.
    lag_seen: Vector,
    /// Whether the children's ink is in order down the y axis (`Some(true)`)
    /// or along x (`Some(false)`), without z-index: the visible ones are
    /// then a contiguous run found by binary search.
    ordered: Option<bool>,
    /// Tracks the inputs read while publishing; created on first publication.
    reaction: Option<Reaction>,
    /// Tracks the transform: a change only refreshes ink bounds, as a
    /// browser animates a transform without layout.
    ink_reaction: Option<Reaction>,
}

impl NodeGeometry {
    /// For drawing: whether the children run in order, and their lag.
    pub(crate) fn order(&self) -> (Option<bool>, Vector) {
        (self.ordered, self.lag)
    }
}

impl Default for NodeGeometry {
    fn default() -> Self {
        Self {
            parent: None,
            dirty: true,
            inside: false,
            pass: 0,
            children: Rc::from([]),
            origin: None,
            offset: Vector::ZERO,
            drift: Vector::ZERO,
            lag: Vector::ZERO,
            lag_seen: Vector::ZERO,
            ordered: None,
            reaction: None,
            ink_reaction: None,
        }
    }
}

mue_core::local! {
    /// Nodes whose reaction fired since the queue was last drained.
    static QUEUE: RefCell<Vec<NodeRef>> = const { RefCell::new(Vec::new()) };
    /// Nodes whose transform changed: their ink, and their ancestors', is stale.
    static INK_QUEUE: RefCell<Vec<NodeRef>> = const { RefCell::new(Vec::new()) };
    /// Counts geometry input changes and structure changes.
    static EPOCH: Cell<u64> = const { Cell::new(0) };
    static STRUCTURE: Cell<u64> = const { Cell::new(0) };
    static PASS: Cell<u32> = const { Cell::new(0) };
}

/// Changes when any published node's geometry inputs change. Unchanged
/// between two readings (and no Taffy edit, same roots) means geometry
/// prepared in between is still current.
pub(crate) fn geometry_epoch() -> u64 {
    EPOCH.get()
}

/// Changes when a published node's children change.
pub(crate) fn structure_epoch() -> u64 {
    STRUCTURE.get()
}

fn bump(counter: &'static mue_core::local::Key<Cell<u64>>) {
    counter.with(|counter| counter.set(counter.get().wrapping_add(1)));
}

/// Mark the nodes whose inputs changed. With `skip`, nodes visited in that
/// pass are left alone: they run their layout hooks in it anyway.
/// Note that `what` did not settle within a frame's passes: once, in debug
/// builds, and keep frames coming so the next one carries on.
fn unsettled(what: &str) {
    #[cfg(debug_assertions)]
    {
        mue_core::local! {
            static WARNED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        if !WARNED.replace(true) {
            eprintln!("mue: {what} dependencies did not settle within a frame; continuing next frame");
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = what;
    miniquad::window::schedule_update();
}

fn drain(skip: Option<u32>) {
    let queued = QUEUE.with_borrow_mut(std::mem::take);
    for node in queued {
        mark(node, skip);
    }
}

fn mark(node: NodeRef, skip: Option<u32>) {
    let restructured = Runtime::with(|rt| {
        let mut nodes = rt.nodes.borrow_mut();
        let inner = nodes.get_mut(node.id)?;
        if skip.is_some_and(|pass| inner.geometry.pass == pass) {
            return None;
        }
        inner.geometry.dirty = true;
        let restructured = child_list(*inner.children) != inner.geometry.children;
        let mut parent = inner.geometry.parent;
        while let Some(at) = parent {
            let Some(inner) = nodes.get_mut(at.id) else { break };
            if inner.geometry.inside {
                break;
            }
            inner.geometry.inside = true;
            parent = inner.geometry.parent;
        }
        Some(restructured)
    });
    match restructured {
        Some(true) => {
            bump(&STRUCTURE);
            bump(&EPOCH);
        }
        Some(false) => bump(&EPOCH),
        None => {}
    }
}

/// A Taffy root of a tree; for a relayout boundary, also the node whose
/// content box it fills.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LayoutRoot {
    id: taffy::NodeId,
    host: Option<(NodeRef, crate::layout::LayoutBoundary)>,
}

/// Geometry actually published during preparation, kept between frames.
#[derive(Default)]
pub(crate) struct GeometrySnapshot {
    /// The root this was collected for. A Scene stack hands one list of
    /// snapshots to whichever roots it shows, so a new root starts afresh
    /// (the old one's Taffy nodes may be gone).
    root: Option<NodeRef>,
    /// Every node of the tree in preorder, with its parent.
    nodes: Vec<(NodeRef, Option<NodeRef>)>,
    /// The nodes with update hooks, in preorder: only these are visited
    /// each frame.
    updating: Vec<NodeRef>,
    layout_roots: Vec<LayoutRoot>,
    /// Nodes with a layout sync, in tree order: only these run after layout.
    syncing: Vec<NodeRef>,
    /// The structure epoch `nodes` and `layout_roots` were collected at.
    structure: Option<u64>,
    /// The available size layout was last computed for.
    computed_for: Option<Vector>,
    /// The origin geometry was last published at.
    origin: Option<Vector>,
}

fn child_list(children: Children) -> Rc<[NodeRef]> {
    if children.is_null() {
        Rc::from([])
    } else {
        children.try_get_rc_untracked().unwrap_or_default()
    }
}

/// Where a parent puts a child.
#[derive(Clone, Copy)]
struct Place {
    /// The parent's origin, less its scroll offset.
    origin: Vector,
    /// The parent's border and padding: where a relayout boundary, laid out
    /// on its own, starts.
    inset: Vector,
    /// What the enclosing scroll containers show: a subtree moved out of it
    /// (by scrolling) waits to be published until it shows again, as
    /// browsers skip off-screen content.
    view: Option<Rect>,
    /// The parent's lag (see [`NodeGeometry`]).
    lag: Vector,
}

/// One publication pass: which Taffy nodes were laid out again, and the
/// nodes it visited in preorder.
struct Pass<'a> {
    id: u32,
    relaid: &'a FxHashSet<taffy::NodeId>,
    visited: Vec<NodeRef>,
    restructured: bool,
}

impl NodeRef {
    /// Compute layout and publish absolute logical-pixel bounds, clips and scroll
    /// geometry without drawing or advancing time. Call on a tree root; its
    /// origin is `(0, 0)` and available size is in logical pixels.
    ///
    /// Layout hooks and rect observers may update layout inputs; preparation
    /// repeats until Taffy and published geometry agree, up to 64 passes;
    /// what still changes after them carries on in the next frame.
    /// Call outside an enclosing `mue_core::batch`, so each pass can flush rect
    /// observers. Repeated calls are safe within one frame. They publish the next geometry,
    /// so dispatch input for the displayed frame before calling this method.
    pub fn prepare_layout(&self, available_size: Vector) {
        self.prepare_layout_in(Rect::new(0., 0., available_size.x, available_size.y));
    }

    /// Prepare a tree within absolute logical-pixel bounds without drawing or
    /// advancing time. Taffy uses `bounds.size()` as its available constraints;
    /// published geometry starts at `bounds.min()`.
    ///
    /// Like [`Self::prepare_layout`], call outside an enclosing `mue_core::batch`
    /// so layout hooks and rect observers can converge before this returns.
    pub fn prepare_layout_in(&self, bounds: Rect) {
        self.prepare_layout_snapshot(bounds, &mut GeometrySnapshot::default());
    }

    pub(crate) fn prepare_layout_snapshot(
        &self,
        bounds: Rect,
        snapshot: &mut GeometrySnapshot,
    ) -> bool {
        let available = bounds.size();
        if snapshot.root != Some(*self) {
            *snapshot = GeometrySnapshot { root: Some(*self), ..Default::default() };
        }
        // A new size or origin moves everything: publish the whole tree.
        let mut all = snapshot.origin != Some(bounds.min());
        for _ in 0..64 {
            if !self.is_live() {
                return false;
            }
            drain(None);
            refresh_inks();
            all |= snapshot.computed_for != Some(available);
            self.resolve_changed_fonts(all);
            if all || snapshot.structure != Some(structure_epoch()) {
                self.collect_layout_roots(&mut snapshot.layout_roots, &mut snapshot.syncing);
            }
            let roots = snapshot.layout_roots.clone();
            let syncing = snapshot.syncing.clone();
            let mut relaid = FxHashSet::default();
            if all || !layout_is_clean(&roots) {
                relaid = taffy_dirty(&roots);
                snapshot.computed_for = None;
                if !Self::compute_layout(&roots, available, || sync_nodes(&syncing)) {
                    continue;
                }
                snapshot.computed_for = Some(available);
                // A boundary laid out again is reached through its host,
                // which also learns its new content size.
                for root in &roots {
                    if let Some((host, _)) = root.host
                        && relaid.contains(&root.id)
                    {
                        mark(host, None);
                    }
                }
            }
            if !all && relaid.is_empty() && self.geometry_clean() {
                if snapshot.structure != Some(structure_epoch()) {
                    snapshot.collect(*self);
                }
                return true;
            }
            PASS.with(|pass| pass.set(pass.get().wrapping_add(1)));
            let mut pass = Pass {
                id: PASS.get(),
                relaid: &relaid,
                visited: Vec::new(),
                restructured: false,
            };
            batch(|| self.publish_rects(None, Place { origin: bounds.min(), inset: Vector::ZERO, view: None, lag: Vector::ZERO }, all, &mut pass));
            snapshot.origin = Some(bounds.min());
            all = false;
            if pass.restructured {
                bump(&STRUCTURE);
            }
            if !self.is_live() {
                return false;
            }
            // Rect observers ran as the batch ended. Visited nodes run their
            // hooks next, against the rects just published.
            drain(Some(pass.id));
            if !layout_is_clean(&roots) {
                // Measure again first. Publishing unmarked their ancestors, so
                // mark them again, or the next pass stops above them.
                for &node in &pass.visited {
                    mark(node, None);
                }
                continue;
            }
            let mut ran = 0;
            batch(|| ran = Self::run_layout_hooks(&pass.visited, &roots));
            // Hooks that stopped for a new measurement run in the next pass.
            for &node in &pass.visited[ran..] {
                mark(node, None);
            }
            drain(None);
        }
        // Observers that keep changing what they observe (a scrollbar that
        // shows, narrows the content, so it fits and the bar hides) never
        // settle at some sizes. As browsers do with resize observers, draw
        // the latest geometry and leave the rest marked for the next frame.
        unsettled("layout");
        true
    }

    /// Whether no node of this tree is marked.
    fn geometry_clean(&self) -> bool {
        Runtime::with(|rt| {
            rt.nodes
                .borrow()
                .get(self.id)
                .is_some_and(|node| !node.geometry.dirty && !node.geometry.inside)
        })
    }

    /// Resolve font sizes where they may have changed, or everywhere with
    /// `all`. A dirty node whose size is unchanged (it was marked for its
    /// scroll offset, say) resolves only its new or marked descendants.
    fn resolve_changed_fonts(&self, all: bool) {
        /// `parent` is the parent's computed size, `None` at the tree root.
        fn visit(node: NodeRef, parent: Option<f32>) -> bool {
            let state = Runtime::with(|rt| {
                let nodes = rt.nodes.borrow();
                let inner = nodes.get(node.id)?;
                Some((
                    inner.geometry.dirty,
                    inner.geometry.inside,
                    inner.geometry.origin.is_none(),
                    inner.font_size,
                    inner.computed_font_size,
                    *inner.children,
                ))
            });
            let Some((dirty, inside, new, declaration, computed, children)) = state else {
                return false;
            };
            if !dirty && !inside {
                return false;
            }
            let root = crate::style::units::root_font_size().get_untracked();
            if dirty {
                let Some(parent) = parent else {
                    return NodeRef::resolve_font_subtree(node, FontSize::DEFAULT_PX, None);
                };
                let size = declaration.map_or(parent, |value| {
                    mue_core::effect::untracked(|| value.get()).resolve(parent, root)
                });
                if new || computed.get_untracked() != size {
                    return NodeRef::resolve_font_subtree(node, parent, Some(root));
                }
            }
            let size = computed.get_untracked();
            let mut changed = false;
            for &child in child_list(children).iter() {
                changed |= visit(child, Some(size));
            }
            changed
        }
        if all {
            self.resolve_font_sizes();
            return;
        }
        // Font subscribers can mount children when the batch flushes.
        for _ in 0..64 {
            let mut changed = false;
            batch(|| changed = visit(*self, None));
            drain(None);
            if !changed {
                return;
            }
        }
        // Left marked for the next frame (see `unsettled`).
        unsettled("font-size");
    }

    /// Lay out each root and let size observers react: a tree's roots get
    /// `available`, a relayout boundary its host's content box on the sides
    /// it fixes (hosts come first: roots are in tree order). False when
    /// that changed something and layout must run again.
    fn compute_layout(roots: &[LayoutRoot], available: Vector, sync: impl FnOnce() -> bool) -> bool {
        let mut changed = false;
        batch(|| {
            for root in roots {
                let space = match root.host {
                    Some((host, boundary)) => {
                        let inner = Runtime::with(|rt| {
                            let id = rt.nodes.borrow().get(host.id)?.layout_id?;
                            let taffy = rt.taffy.borrow();
                            let layout = taffy.layout(id).ok()?;
                            let (border, padding) = (layout.border, layout.padding);
                            Some(Vector::new(
                                layout.size.width - border.left - border.right - padding.left - padding.right,
                                layout.size.height - border.top - border.bottom - padding.top - padding.bottom,
                            ))
                        })
                        .unwrap_or(available)
                        .max(Vector::ZERO);
                        let side = |fixed: bool, length: f32| {
                            if fixed { AvailableSpace::Definite(length) } else { AvailableSpace::MaxContent }
                        };
                        Size {
                            width: side(boundary.fixed_width, inner.x),
                            height: side(boundary.fixed_height, inner.y),
                        }
                    }
                    None => Size {
                        width: AvailableSpace::Definite(available.x),
                        height: AvailableSpace::Definite(available.y),
                    },
                };
                Runtime::with_taffy_mut(|taffy| {
                    taffy
                        .compute_layout_with_measure(root.id, space, |known, available, _, context, _| {
                            context.map_or(Size::ZERO, |f| f.measure(known, available))
                        })
                        .unwrap();
                });
            }
            changed = sync();
        });
        // Roots are found again by the caller if anything changed in between.
        !changed && layout_is_clean(roots)
    }

    /// The tree's Taffy roots and the nodes with a layout sync.
    fn collect_layout_roots(&self, roots: &mut Vec<LayoutRoot>, syncing: &mut Vec<NodeRef>) {
        fn collect(node: NodeRef, parent: Option<NodeRef>, roots: &mut Vec<LayoutRoot>, syncing: &mut Vec<NodeRef>) {
            let state = Runtime::with(|rt| {
                let nodes = rt.nodes.borrow();
                let inner = nodes.get(node.id)?;
                if let Some(id) = inner.layout_id
                    && rt.taffy.borrow().parent(id).is_none()
                {
                    let host = inner.layout_boundary.zip(parent).map(|(boundary, host)| (host, boundary));
                    roots.push(LayoutRoot { id, host });
                }
                if inner.layout_sync.is_some() {
                    syncing.push(node);
                }
                Some(*inner.children)
            });
            if let Some(children) = state {
                for &child in child_list(children).iter() {
                    collect(child, Some(node), roots, syncing);
                }
            }
        }
        roots.clear();
        syncing.clear();
        collect(*self, None, roots, syncing);
    }

    /// Publish this node's rect, then its children's, skipping each child
    /// whose subtree cannot have changed. Runs no layout hooks; `all`
    /// publishes the whole subtree.
    /// `place` says where the parent puts this node.
    fn publish_rects(&self, parent: Option<NodeRef>, place: Place, all: bool, pass: &mut Pass) {
        let Place { mut origin, inset, view, lag } = place;
        struct Published {
            rect: Rect,
            border: Edges,
            padding: Edges,
            relaid: bool,
        }
        struct State {
            layout: Option<Published>,
            rect: mue_core::signal::Signal<Rect>,
            border: mue_core::signal::Signal<Edges>,
            padding: mue_core::signal::Signal<Edges>,
            dirty: bool,
            inside: bool,
            parent: Option<NodeRef>,
            origin: Option<Vector>,
            offset: Vector,
            drift: Vector,
            lag: Vector,
            lag_seen: Vector,
            ordered: Option<bool>,
            transformed: bool,
            ink: Option<Rect>,
            child_offset: Option<mue_core::signal::ReadSignal<Vector>>,
            published_children: Rc<[NodeRef]>,
            children: Children,
            font_resolved: bool,
        }
        let state = Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let node = nodes.get(self.id)?;
            let layout = node.layout_id.map(|id| {
                let taffy = rt.taffy.borrow();
                let layout = taffy.layout(id).unwrap();
                let start = if node.layout_boundary.is_some() { origin + inset } else { origin };
                let mut at = start + Vector::new(layout.location.x, layout.location.y);
                let size = Vector::new(layout.size.width, layout.size.height);
                if node.center_on_layout_origin {
                    at -= size / 2.;
                }
                Published {
                    rect: Rect::new(at.x, at.y, size.x, size.y),
                    border: Edges::from(layout.border),
                    padding: Edges::from(layout.padding),
                    relaid: pass.relaid.contains(&id),
                }
            });
            let geometry = &node.geometry;
            Some(State {
                layout,
                rect: node.layout.rect,
                border: node.layout.border,
                padding: node.layout.padding,
                dirty: geometry.dirty,
                inside: geometry.inside,
                parent: geometry.parent,
                origin: geometry.origin,
                offset: geometry.offset,
                drift: geometry.drift,
                lag: geometry.lag,
                lag_seen: geometry.lag_seen,
                ordered: geometry.ordered,
                transformed: !node.has_no_transform(),
                ink: node.ink_bounds,
                child_offset: node.child_offset,
                published_children: geometry.children.clone(),
                children: *node.children,
                font_resolved: node.font_resolved,
            })
        });
        let Some(state) = state else { return };
        if !state.font_resolved {
            // Built after this pass resolved fonts: a lazy children list that
            // the walk above just read (a `keyed` view that follows a rect,
            // say). Resolve it now; its new size leaves layout dirty, so the
            // next pass measures it again.
            let inherited = parent.and_then(|parent| parent.font_size()).unwrap_or(FontSize::DEFAULT_PX);
            let root = crate::style::units::root_font_size().get_untracked();
            NodeRef::resolve_font_subtree(*self, inherited, parent.map(|_| root));
        }
        let same = |signal: mue_core::signal::Signal<Edges>, value: Edges| {
            signal.is_null() || signal.get_untracked() == value
        };
        // Unmarked, not laid out again, and where it was: so is everything
        // below it.
        if !all
            && !state.dirty
            && !state.inside
            && state.parent == parent
            && state.drift == Vector::ZERO
            && let Some(layout) = &state.layout
            && !layout.relaid
            && state.rect.get_untracked() == layout.rect
            && same(state.border, layout.border)
            && same(state.padding, layout.padding)
        {
            if state.lag_seen != lag {
                set_lag_seen(*self, lag);
            }
            return;
        }
        // Scrolled out of sight: the whole subtree moves by the same amount.
        // Move this node's rect and ink, and leave the rest until it shows.
        let outside = |ink: Rect| view.is_some_and(|view| view.intersect(&ink).is_none_or(|i| i.w * i.h == 0.));
        // Behind its parent's lag, it was not published last frame: it was
        // out of sight then.
        let behind = state.lag_seen != lag;
        if all
            && !state.dirty
            && !state.inside
            && state.parent == parent
            && let Some(layout) = &state.layout
            && !layout.relaid
            && let Some(ink) = state.ink
        {
            let old = state.rect.get_untracked();
            let delta = layout.rect.min() - old.min();
            let moved = Rect::new(ink.x + delta.x, ink.y + delta.y, ink.w, ink.h);
            if old.size() == layout.rect.size()
                && same(state.border, layout.border)
                && same(state.padding, layout.padding)
                && (behind || outside(ink))
                && outside(moved)
            {
                if old != layout.rect {
                    state.rect.set(layout.rect);
                }
                Runtime::with(|rt| {
                    if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                        node.geometry.origin = Some(layout.rect.min());
                        node.geometry.drift += delta;
                        node.geometry.lag_seen = lag;
                        node.ink_bounds = Some(moved);
                    }
                });
                return;
            }
            // A long ordered list that only moved: publish the children in
            // sight (before or after the move) and let the rest lag.
            let children = child_list(state.children);
            if let (Some(vertical), Some(view)) = (state.ordered, view)
                && children.len() >= 32
                && old.size() == layout.rect.size()
                && state.drift == Vector::ZERO
                && !state.transformed
                && same(state.border, layout.border)
                && same(state.padding, layout.padding)
                && children == state.published_children
            {
                let offset = state.child_offset.map_or(Vector::ZERO, snapped_offset);
                if offset == state.offset {
                    let new_lag = state.lag + delta;
                    let child_view = match state.child_offset {
                        Some(_) => Some(view.intersect(&grow(layout.rect)).unwrap_or(Rect::new(layout.rect.x, layout.rect.y, 0., 0.))),
                        None => Some(view),
                    };
                    let inset = Vector::new(
                        layout.border.left + layout.padding.left,
                        layout.border.top + layout.padding.top,
                    );
                    state.rect.set(layout.rect);
                    Runtime::with(|rt| {
                        if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                            node.geometry.origin = Some(layout.rect.min());
                            node.geometry.lag = new_lag;
                            node.geometry.lag_seen = lag;
                            node.geometry.pass = pass.id;
                            node.ink_bounds = Some(moved);
                        }
                    });
                    pass.visited.push(*self);
                    let seen = visible_run(&children, new_lag, vertical, view, Vector::ZERO);
                    let was = visible_run(&children, new_lag, vertical, view, delta);
                    let (start, end) = (seen.0.min(was.0), seen.1.max(was.1));
                    for child in &children[start..end] {
                        let place = Place { origin: layout.rect.min() - offset, inset, view: child_view, lag: new_lag };
                        child.publish_rects(Some(*self), place, true, pass);
                    }
                    return;
                }
            }
        }
        let inset = state.layout.as_ref().map_or(Vector::ZERO, |layout| {
            Vector::new(layout.border.left + layout.padding.left, layout.border.top + layout.padding.top)
        });
        let rect = state.layout.map(|layout| {
            if state.rect.get_untracked() != layout.rect {
                state.rect.set(layout.rect);
            }
            for (signal, value) in [(state.border, layout.border), (state.padding, layout.padding)] {
                if !same(signal, value) {
                    signal.set(value);
                }
            }
            origin = layout.rect.min();
            layout.rect
        });
        let offset = state.child_offset.map_or(Vector::ZERO, snapped_offset);
        let children = child_list(state.children);
        let restructured = children != state.published_children;
        pass.restructured |= restructured;
        // Moved, resized, scrolled, or re-parented: every descendant's
        // absolute rect changes with it.
        let moved = state.origin != Some(origin) || state.parent != parent;
        let all = all || moved || offset != state.offset || state.drift != Vector::ZERO;
        // A scroll container shows only its own box of what is below it.
        // Below a transform, what shows is no longer the box in layout space.
        let view = match (state.child_offset, rect) {
            _ if state.transformed => None,
            (Some(_), Some(rect)) => {
                let rect = grow(rect);
                Some(view.map_or(rect, |view| view.intersect(&rect).unwrap_or(Rect::new(rect.x, rect.y, 0., 0.))))
            }
            _ => view,
        };
        Runtime::with(|rt| {
            if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                let geometry = &mut node.geometry;
                geometry.pass = pass.id;
                geometry.parent = parent;
                geometry.origin = Some(origin);
                geometry.offset = offset;
                geometry.drift = Vector::ZERO;
                geometry.lag_seen = lag;
                // Marks reaching this node from now on propagate again.
                geometry.inside = false;
                if restructured {
                    geometry.children = children.clone();
                }
            }
        });
        pass.visited.push(*self);
        for child in children.iter() {
            child.publish_rects(Some(*self), Place { origin: origin - offset, inset, view, lag: state.lag }, all, pass);
        }
        self.publish_ink_bounds(rect, &children);
        self.note_order(&children);
    }

    /// Record whether the children's ink runs in order along an axis.
    fn note_order(&self, children: &[NodeRef]) {
        let ordered = (children.len() >= 32)
            .then(|| {
                Runtime::with(|rt| {
                    let nodes = rt.nodes.borrow();
                    let mut inks = Vec::with_capacity(children.len());
                    for child in children {
                        let node = nodes.get(child.id)?;
                        if node.z_index.is_some() {
                            return None;
                        }
                        inks.push(node.ink_bounds?);
                    }
                    let along = |key: fn(&Rect) -> (f32, f32)| {
                        inks.windows(2).all(|pair| {
                            let (a, b) = (key(&pair[0]), key(&pair[1]));
                            a.0 <= b.0 && a.1 <= b.1
                        })
                    };
                    if along(|ink| (ink.y, ink.bottom())) {
                        Some(true)
                    } else if along(|ink| (ink.x, ink.right())) {
                        Some(false)
                    } else {
                        None
                    }
                })
            })
            .flatten();
        Runtime::with(|rt| {
            if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                node.geometry.ordered = ordered;
            }
        });
    }

    /// Run the layout hooks of `visited` in preorder, each inside its node's
    /// reaction so a later change of anything it read marks the node again.
    /// Returns how many ran: a hook that leaves Taffy dirty stops the rest
    /// until layout is measured again.
    fn run_layout_hooks(visited: &[NodeRef], roots: &[LayoutRoot]) -> usize {
        for (index, &node) in visited.iter().enumerate() {
            if !layout_is_clean(roots) {
                return index;
            }
            let state = Runtime::with(|rt| {
                let mut nodes = rt.nodes.borrow_mut();
                let inner = nodes.get_mut(node.id)?;
                let hook = !inner.hooks.layout.is_empty();
                // Moved but unmarked, without hooks: what it read is unchanged.
                if !inner.geometry.dirty && !hook && inner.geometry.reaction.is_some() {
                    return None;
                }
                inner.geometry.dirty = false;
                let reaction = *inner.geometry.reaction.get_or_insert_with(|| {
                    inner.scope.run(|| {
                        create_reaction(move || {
                            QUEUE.with_borrow_mut(|queue| queue.push(node));
                            bump(&EPOCH);
                        })
                    })
                });
                Some((
                    reaction,
                    *inner.children,
                    inner.child_offset,
                    inner.font_size,
                    hook,
                    inner.z_index,
                ))
            });
            let Some((reaction, children, offset, font_size, hook, z_index)) = state else {
                continue;
            };
            reaction.track(|| {
                // The inputs this node's publication used.
                if !children.is_null() {
                    let _ = children.try_get_rc();
                }
                if let Some(offset) = offset {
                    offset.get();
                }
                if let Some(font_size) = &font_size {
                    font_size.get();
                }
                if let Some(z_index) = z_index {
                    z_index.get();
                }
                if hook {
                    Runtime::with(|rt| rt.invoke_hook(node.id, |hooks| &mut hooks.layout, &()));
                }
            });
        }
        visited.len()
    }

    /// Record the subtree's bounds for render culling, after its children's
    /// (caught up with this node's lag). A transformed node reads its
    /// transform in its ink reaction: a change refreshes only ink.
    fn publish_ink_bounds(&self, rect: Option<Rect>, children: &[NodeRef]) {
        let state = Runtime::with(|rt| {
            let mut nodes = rt.nodes.borrow_mut();
            let lag = nodes.get(self.id)?.geometry.lag;
            let mut bounds = rect;
            let mut known = rect.is_some() || !children.is_empty();
            for child in children {
                match nodes.get(child.id).and_then(|child| {
                    let ink = child.ink_bounds?;
                    let behind = lag - child.geometry.lag_seen;
                    Some(Rect::new(ink.x + behind.x, ink.y + behind.y, ink.w, ink.h))
                }) {
                    Some(ink) => bounds = Some(bounds.map_or(ink, |bounds| bounds.union(&ink))),
                    None => known = false,
                }
            }
            let node = nodes.get_mut(self.id)?;
            let bounds = bounds.filter(|_| known);
            if node.has_no_transform() || bounds.is_none() {
                node.ink_bounds = bounds;
                return None;
            }
            let transform = node.transform();
            let node_id = *self;
            let reaction = *node.geometry.ink_reaction.get_or_insert_with(|| {
                node.scope.run(|| {
                    create_reaction(move || {
                        INK_QUEUE.with_borrow_mut(|queue| queue.push(node_id));
                        bump(&EPOCH);
                    })
                })
            });
            Some((transform, reaction, bounds?))
        });
        let Some((transform, reaction, bounds)) = state else { return };
        let matrix = reaction.track(|| transform.resolve());
        let ink = (matrix.row(2) == glam::Vec3::Z && matrix.is_finite())
            .then(|| crate::paint::transform_rect(matrix, bounds));
        Runtime::with(|rt| {
            if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                node.ink_bounds = ink;
            }
        });
    }

}

/// Refresh the ink of nodes whose transform changed, then of their
/// ancestors, a level at a time so a parent of many is refreshed once.
fn refresh_inks() {
    let mut level: Vec<NodeRef> = INK_QUEUE.with_borrow_mut(std::mem::take);
    let mut seen = FxHashSet::default();
    while !level.is_empty() {
        let mut parents = Vec::new();
        for node in level.drain(..) {
            if !seen.insert(node) {
                continue;
            }
            let state = Runtime::with(|rt| {
                let nodes = rt.nodes.borrow();
                let inner = nodes.get(node.id)?;
                let rect = inner.layout_id.map(|_| inner.layout.rect.get_untracked());
                Some((rect, inner.geometry.children.clone(), inner.ink_bounds, inner.geometry.parent))
            });
            let Some((rect, children, before, parent)) = state else { continue };
            node.publish_ink_bounds(rect, &children);
            let after = Runtime::with(|rt| rt.nodes.borrow().get(node.id).and_then(|inner| inner.ink_bounds));
            if after != before
                && let Some(parent) = parent
            {
                // Its ink may now be out of order among its siblings.
                Runtime::with(|rt| {
                    if let Some(parent) = rt.nodes.borrow_mut().get_mut(parent.id) {
                        parent.geometry.ordered = None;
                    }
                });
                parents.push(parent);
            }
        }
        seen.clear();
        level = parents;
    }
}

/// Let each node's layout sync see its new size; true when one changed a
/// layout input.
fn sync_nodes(nodes: &[NodeRef]) -> bool {
    let mut changed = false;
    for node in nodes {
        let state = Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let inner = nodes.get(node.id)?;
            let sync = inner.layout_sync.clone()?;
            let size = rt.taffy.borrow().layout(inner.layout_id?).ok()?.size;
            Some((sync, Vector::new(size.width, size.height)))
        });
        if let Some((sync, size)) = state {
            changed |= sync(size);
        }
    }
    changed
}

/// The renderer may draw this far outside a scroll container's box (see
/// `INK_MARGIN`): content there must be published.
fn grow(rect: Rect) -> Rect {
    let margin = super::INK_MARGIN;
    Rect::new(rect.x - margin, rect.y - margin, rect.w + 2. * margin, rect.h + 2. * margin)
}

fn set_lag_seen(node: NodeRef, lag: Vector) {
    Runtime::with(|rt| {
        if let Some(node) = rt.nodes.borrow_mut().get_mut(node.id) {
            node.geometry.lag_seen = lag;
        }
    });
}

/// A child's ink where it is now, given its parent's `lag`.
pub(crate) fn caught_up_ink(child: NodeRef, lag: Vector) -> Option<Rect> {
    Runtime::with(|rt| {
        let nodes = rt.nodes.borrow();
        let node = nodes.get(child.id)?;
        let ink = node.ink_bounds?;
        let behind = lag - node.geometry.lag_seen;
        Some(Rect::new(ink.x + behind.x, ink.y + behind.y, ink.w, ink.h))
    })
}

/// The run of ordered `children` whose ink (shifted back by `back`) meets
/// `view`, by binary search: `start..end`.
pub(crate) fn visible_run(children: &[NodeRef], lag: Vector, vertical: bool, view: Rect, back: Vector) -> (usize, usize) {
    let span = |index: usize| {
        caught_up_ink(children[index], lag).map_or((f32::MIN, f32::MAX), |ink| {
            let ink = Rect::new(ink.x - back.x, ink.y - back.y, ink.w, ink.h);
            if vertical { (ink.y, ink.bottom()) } else { (ink.x, ink.right()) }
        })
    };
    let (low, high) = if vertical { (view.y, view.bottom()) } else { (view.x, view.right()) };
    // Ends and starts both grow along the run.
    let start = {
        let (mut lo, mut hi) = (0, children.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if span(mid).1 < low { lo = mid + 1 } else { hi = mid }
        }
        lo
    };
    let end = {
        let (mut lo, mut hi) = (start, children.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if span(mid).0 <= high { lo = mid + 1 } else { hi = mid }
        }
        lo
    };
    (start, end)
}

/// The Taffy nodes under `roots` whose layout is stale (Taffy marks every
/// ancestor of a changed node, so only marked branches are searched).
fn taffy_dirty(roots: &[LayoutRoot]) -> FxHashSet<taffy::NodeId> {
    Runtime::with(|rt| {
        let taffy = rt.taffy.borrow();
        let dirty = |id| taffy.dirty(id).unwrap_or(false);
        let mut found = FxHashSet::default();
        let mut stack: Vec<_> = roots.iter().map(|root| root.id).filter(|&id| dirty(id)).collect();
        while let Some(id) = stack.pop() {
            found.insert(id);
            for child in taffy.children(id).unwrap_or_default() {
                if dirty(child) {
                    stack.push(child);
                }
            }
        }
        found
    })
}

fn layout_is_clean(roots: &[LayoutRoot]) -> bool {
    Runtime::with(|rt| {
        let taffy = rt.taffy.borrow();
        roots
            .iter()
            .all(|root| taffy.dirty(root.id).is_ok_and(|dirty| !dirty))
    })
}

impl GeometrySnapshot {
    pub(crate) fn updating(&self) -> &[NodeRef] {
        &self.updating
    }

    pub(crate) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn edges(&self) -> impl Iterator<Item = (NodeRef, Option<NodeRef>)> + '_ {
        self.nodes.iter().copied()
    }

    /// Collect the tree's nodes and layout roots as they are now.
    fn collect(&mut self, root: NodeRef) {
        fn visit(
            node: NodeRef,
            parent: Option<NodeRef>,
            nodes: &mut Vec<(NodeRef, Option<NodeRef>)>,
            updating: &mut Vec<NodeRef>,
        ) {
            let state = Runtime::with(|rt| {
                rt.nodes.borrow().get(node.id).map(|inner| (*inner.children, !inner.hooks.update.is_empty()))
            });
            let Some((children, updates)) = state else { return };
            nodes.push((node, parent));
            if updates {
                updating.push(node);
            }
            for &child in child_list(children).iter() {
                visit(child, Some(node), nodes, updating);
            }
        }
        self.nodes.clear();
        self.updating.clear();
        visit(root, None, &mut self.nodes, &mut self.updating);
        root.collect_layout_roots(&mut self.layout_roots, &mut self.syncing);
        self.structure = Some(structure_epoch());
    }

    /// Whether the tree's Taffy roots are laid out.
    pub(crate) fn layout_clean(&self) -> bool {
        self.root.is_some_and(|root| root.is_live()) && layout_is_clean(&self.layout_roots)
    }

    /// Whether this tree's published geometry is still current: no mark
    /// pending or set, layout measured, and the structure as collected.
    pub(crate) fn is_current(&self, root: NodeRef) -> bool {
        drain(None);
        self.root == Some(root)
            && root.is_live()
            && root.geometry_clean()
            && self.structure == Some(structure_epoch())
            && layout_is_clean(&self.layout_roots)
    }
}

/// A child offset (a scroll position) on the device pixel grid, as browsers
/// do: scrolled text then keeps its sub-pixel phase, so it stays as sharp as
/// at rest and its cached glyph quads stay valid.
fn snapped_offset(offset: mue_core::signal::ReadSignal<Vector>) -> Vector {
    let offset = offset.get_untracked();
    Vector::new(super::text::snap_to_pixel(offset.x), super::text::snap_to_pixel(offset.y))
}
