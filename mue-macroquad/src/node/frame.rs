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
    /// Tracks the inputs read while publishing; created on first publication.
    reaction: Option<Reaction>,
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
            reaction: None,
        }
    }
}

thread_local! {
    /// Nodes whose reaction fired since the queue was last drained.
    static QUEUE: RefCell<Vec<NodeRef>> = const { RefCell::new(Vec::new()) };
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

fn bump(counter: &'static std::thread::LocalKey<Cell<u64>>) {
    counter.with(|counter| counter.set(counter.get().wrapping_add(1)));
}

/// Mark the nodes whose inputs changed. With `skip`, nodes visited in that
/// pass are left alone: they run their layout hooks in it anyway.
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

/// Geometry actually published during preparation, kept between frames.
#[derive(Default)]
pub(crate) struct GeometrySnapshot {
    /// Every node of the tree in preorder, with its parent.
    nodes: Vec<(NodeRef, Option<NodeRef>)>,
    layout_roots: Vec<taffy::NodeId>,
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
    /// repeats until Taffy and published geometry agree (up to 64 passes).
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
        // A new size or origin moves everything: publish the whole tree.
        let mut all = snapshot.origin != Some(bounds.min());
        for _ in 0..64 {
            if !self.is_live() {
                return false;
            }
            drain(None);
            all |= snapshot.computed_for != Some(available);
            self.resolve_changed_fonts(all);
            if all || snapshot.structure != Some(structure_epoch()) {
                self.collect_layout_roots(&mut snapshot.layout_roots);
            }
            let roots = snapshot.layout_roots.clone();
            let mut relaid = FxHashSet::default();
            if all || !layout_is_clean(&roots) {
                relaid = taffy_dirty(&roots);
                snapshot.computed_for = None;
                if !Self::compute_layout(&roots, available, || self.sync_layout()) {
                    continue;
                }
                snapshot.computed_for = Some(available);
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
            batch(|| self.publish_rects(None, bounds.min(), all, &mut pass));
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
                // Measure again first; visited nodes are still marked dirty.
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
        panic!("layout dependencies did not stabilize before rendering");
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
        panic!("font-size dependencies did not stabilize before layout");
    }

    /// Lay out each root for `available` and let size observers react.
    /// False when that changed something and layout must run again.
    fn compute_layout(roots: &[taffy::NodeId], available: Vector, sync: impl FnOnce() -> bool) -> bool {
        let mut changed = false;
        batch(|| {
            for &id in roots {
                Runtime::with_taffy_mut(|taffy| {
                    taffy
                        .compute_layout_with_measure(
                            id,
                            Size {
                                width: AvailableSpace::Definite(available.x),
                                height: AvailableSpace::Definite(available.y),
                            },
                            |known, available, _, context, _| {
                                context.map_or(Size::ZERO, |f| f.measure(known, available))
                            },
                        )
                        .unwrap();
                });
            }
            changed = sync();
        });
        // Roots are found again by the caller if anything changed in between.
        !changed && layout_is_clean(roots)
    }

    fn layout_roots(&self) -> Vec<taffy::NodeId> {
        let mut roots = Vec::new();
        self.collect_layout_roots(&mut roots);
        roots
    }

    fn collect_layout_roots(&self, roots: &mut Vec<taffy::NodeId>) {
        fn collect(node: NodeRef, roots: &mut Vec<taffy::NodeId>) {
            let state = Runtime::with(|rt| {
                let nodes = rt.nodes.borrow();
                let node = nodes.get(node.id)?;
                if let Some(id) = node.layout_id
                    && rt.taffy.borrow().parent(id).is_none()
                {
                    roots.push(id);
                }
                Some(*node.children)
            });
            if let Some(children) = state {
                for &child in child_list(children).iter() {
                    collect(child, roots);
                }
            }
        }
        roots.clear();
        collect(*self, roots);
    }

    /// Publish this node's rect, then its children's, skipping each child
    /// whose subtree cannot have changed. Runs no layout hooks; `all`
    /// publishes the whole subtree.
    fn publish_rects(&self, parent: Option<NodeRef>, mut origin: Vector, all: bool, pass: &mut Pass) {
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
            child_offset: Option<mue_core::signal::ReadSignal<Vector>>,
            published_children: Rc<[NodeRef]>,
            children: Children,
        }
        let state = Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let node = nodes.get(self.id)?;
            let layout = node.layout_id.map(|id| {
                let taffy = rt.taffy.borrow();
                let layout = taffy.layout(id).unwrap();
                let mut at = origin + Vector::new(layout.location.x, layout.location.y);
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
                child_offset: node.child_offset,
                published_children: geometry.children.clone(),
                children: *node.children,
            })
        });
        let Some(state) = state else { return };
        let same = |signal: mue_core::signal::Signal<Edges>, value: Edges| {
            signal.is_null() || signal.get_untracked() == value
        };
        // Unmarked, not laid out again, and where it was: so is everything
        // below it.
        if !all
            && !state.dirty
            && !state.inside
            && state.parent == parent
            && let Some(layout) = &state.layout
            && !layout.relaid
            && state.rect.get_untracked() == layout.rect
            && same(state.border, layout.border)
            && same(state.padding, layout.padding)
        {
            return;
        }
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
        let all = all || moved || offset != state.offset;
        Runtime::with(|rt| {
            if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                let geometry = &mut node.geometry;
                geometry.pass = pass.id;
                geometry.parent = parent;
                geometry.origin = Some(origin);
                geometry.offset = offset;
                // Marks reaching this node from now on propagate again.
                geometry.inside = false;
                if restructured {
                    geometry.children = children.clone();
                }
            }
        });
        pass.visited.push(*self);
        for child in children.iter() {
            child.publish_rects(Some(*self), origin - offset, all, pass);
        }
        self.publish_ink_bounds(rect, &children);
    }

    /// Run the layout hooks of `visited` in preorder, each inside its node's
    /// reaction so a later change of anything it read marks the node again.
    /// Returns how many ran: a hook that leaves Taffy dirty stops the rest
    /// until layout is measured again.
    fn run_layout_hooks(visited: &[NodeRef], roots: &[taffy::NodeId]) -> usize {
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
                    (!inner.has_no_transform()).then(|| inner.transform()),
                    hook,
                ))
            });
            let Some((reaction, children, offset, font_size, transform, hook)) = state else {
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
                if let Some(transform) = transform {
                    transform.resolve();
                }
                if hook {
                    Runtime::with(|rt| rt.invoke_hook(node.id, |hooks| &mut hooks.layout, &()));
                }
            });
        }
        visited.len()
    }

    /// Record the subtree's bounds for render culling, after its children's.
    fn publish_ink_bounds(&self, rect: Option<Rect>, children: &[NodeRef]) {
        Runtime::with(|rt| {
            let mut nodes = rt.nodes.borrow_mut();
            let mut bounds = rect;
            let mut known = rect.is_some() || !children.is_empty();
            for child in children {
                match nodes.get(child.id).and_then(|child| child.ink_bounds) {
                    Some(ink) => bounds = Some(bounds.map_or(ink, |bounds| bounds.union(&ink))),
                    None => known = false,
                }
            }
            let Some(node) = nodes.get_mut(self.id) else {
                return;
            };
            node.ink_bounds = match bounds.filter(|_| known) {
                Some(bounds) if node.has_no_transform() => Some(bounds),
                Some(bounds) => {
                    let transform = node.transform();
                    drop(nodes);
                    let matrix = mue_core::effect::untracked(|| transform.resolve());
                    let ink = (matrix.row(2) == glam::Vec3::Z && matrix.is_finite())
                        .then(|| crate::paint::transform_rect(matrix, bounds));
                    if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                        node.ink_bounds = ink;
                    }
                    return;
                }
                None => None,
            };
        });
    }
}

/// The Taffy nodes under `roots` whose layout is stale (Taffy marks every
/// ancestor of a changed node, so only marked branches are searched).
fn taffy_dirty(roots: &[taffy::NodeId]) -> FxHashSet<taffy::NodeId> {
    Runtime::with(|rt| {
        let taffy = rt.taffy.borrow();
        let dirty = |id| taffy.dirty(id).unwrap_or(false);
        let mut found = FxHashSet::default();
        let mut stack: Vec<_> = roots.iter().copied().filter(|&id| dirty(id)).collect();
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

fn layout_is_clean(roots: &[taffy::NodeId]) -> bool {
    Runtime::with(|rt| {
        let taffy = rt.taffy.borrow();
        roots
            .iter()
            .all(|&id| taffy.dirty(id).is_ok_and(|dirty| !dirty))
    })
}

impl GeometrySnapshot {
    pub(crate) fn nodes(&self) -> impl Iterator<Item = NodeRef> + '_ {
        self.nodes.iter().map(|&(node, _)| node)
    }

    pub(crate) fn edges(&self) -> impl Iterator<Item = (NodeRef, Option<NodeRef>)> + '_ {
        self.nodes.iter().copied()
    }

    /// Collect the tree's nodes and layout roots as they are now.
    fn collect(&mut self, root: NodeRef) {
        fn visit(node: NodeRef, parent: Option<NodeRef>, nodes: &mut Vec<(NodeRef, Option<NodeRef>)>) {
            let children = Runtime::with(|rt| rt.nodes.borrow().get(node.id).map(|inner| *inner.children));
            let Some(children) = children else { return };
            nodes.push((node, parent));
            for &child in child_list(children).iter() {
                visit(child, Some(node), nodes);
            }
        }
        self.nodes.clear();
        visit(root, None, &mut self.nodes);
        self.layout_roots = root.layout_roots();
        self.structure = Some(structure_epoch());
    }

    /// Whether the tree's Taffy roots are laid out.
    pub(crate) fn layout_clean(&self) -> bool {
        layout_is_clean(&self.layout_roots)
    }

    /// Whether this tree's published geometry is still current: no mark
    /// pending or set, layout measured, and the structure as collected.
    pub(crate) fn is_current(&self, root: NodeRef) -> bool {
        drain(None);
        root.is_live()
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
