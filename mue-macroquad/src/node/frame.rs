//! Layout/geometry preparation is repeatable; frame updates run separately.

use super::{Children, NodeRef};
use crate::{
    app::runtime::Runtime,
    math::{Edges, Rect, Vector},
};
use mue_core::{
    batch,
    signal::{Access, Signal},
};
use std::rc::Rc;
use taffy::{AvailableSpace, Size};

/// Geometry actually published during preparation, before any later root is run.
#[derive(Default)]
pub(crate) struct GeometrySnapshot {
    published: Vec<PublishedGeometry>,
    layout_roots: Vec<taffy::NodeId>,
    /// The available size layout was last computed for.
    computed_for: Option<Vector>,
}

struct PublishedGeometry {
    node: NodeRef,
    parent: Option<NodeRef>,
    rect: Option<Rect>,
    offset: Vector,
    children: Rc<[NodeRef]>,
}

fn child_list(children: Children) -> Rc<[NodeRef]> {
    if children.is_null() {
        Rc::from([])
    } else {
        children.try_get_rc_untracked().unwrap_or_default()
    }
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
        let available_size = bounds.size();
        for _ in 0..64 {
            if !self.is_live() {
                return false;
            }
            self.resolve_font_sizes();
            let layout_roots = self.layout_roots();
            // A clean tree laid out for this size already has its layout, and
            // its size observers have seen it (scrolling changes neither).
            let laid_out =
                snapshot.computed_for == Some(available_size) && layout_is_clean(&layout_roots);
            if !laid_out {
                snapshot.computed_for = None;
                if !Self::compute_layout(&layout_roots, available_size, || self.sync_layout()) {
                    continue;
                }
                snapshot.computed_for = Some(available_size);
            }
            snapshot.published.clear();
            let changes = mue_core::runtime::change_count();
            let mut complete = false;
            // Saved and restored: a nested pass's writes are not this pass's.
            let outer = OWN_CHANGES.replace(0);
            batch(|| {
                complete = self.publish_geometry(None, bounds.min(), &mut snapshot.published, None)
            });
            let own = OWN_CHANGES.replace(outer);
            if !self.is_live() {
                return false;
            }
            if !complete {
                continue;
            }
            // Publishing changed no signal (geometry as before, no layout
            // hook reacted): fonts, published values, and roots are as they
            // were when this pass began.
            // Publishing changed no signal but the geometry it published
            // (no layout hook or effect reacted, as on most scroll frames):
            // fonts, published values, and roots are as they were when this
            // pass began.
            if mue_core::runtime::change_count() == changes.wrapping_add(own)
                && layout_is_clean(&layout_roots)
            {
                snapshot.layout_roots = layout_roots;
                return true;
            }
            self.resolve_font_sizes();
            if snapshot.published.iter().all(PublishedGeometry::is_current) {
                self.collect_layout_roots(&mut snapshot.layout_roots);
                if layout_is_clean(&snapshot.layout_roots) {
                    return true;
                }
            }
        }
        panic!("layout dependencies did not stabilize before rendering");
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

    fn layout_tree_is_dirty(&self) -> bool {
        Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let Some(id) = nodes.get(self.id).and_then(|node| node.layout_id) else {
                return false;
            };
            let taffy = rt.taffy.borrow();
            let mut root = id;
            while let Some(parent) = taffy.parent(root) {
                root = parent;
            }
            taffy.dirty(root).unwrap()
        })
    }

    /// `root` is the Taffy root of the parent's layout tree, if known.
    fn publish_geometry(
        &self,
        parent: Option<NodeRef>,
        mut origin: Vector,
        published: &mut Vec<PublishedGeometry>,
        root: Option<taffy::NodeId>,
    ) -> bool {
        // Everything this node needs, read in one borrow: this walk visits
        // every node on every frame that geometry changes (each scroll frame).
        struct Geometry {
            rect: (Signal<Rect>, Rect),
            border: (Signal<Edges>, Edges),
            padding: (Signal<Edges>, Edges),
        }
        struct State {
            root: Option<taffy::NodeId>,
            /// `None` when the tree must be checked from the node upwards.
            dirty: Option<bool>,
            geometry: Option<Geometry>,
            layout_hook: bool,
            offset: Option<mue_core::signal::ReadSignal<Vector>>,
            children: Children,
        }
        let state = Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let node = nodes.get(self.id)?;
            let taffy = rt.taffy.borrow();
            // This node's layout tree: the parent's, unless it starts its own.
            let root = match node.layout_id {
                Some(id) => match (taffy.parent(id), root) {
                    (None, _) => Some(id),
                    (Some(_), root) => root,
                },
                None => root,
            };
            let dirty = root.map(|root| taffy.dirty(root).unwrap_or(false));
            let geometry = node.layout_id.map(|id| {
                let layout = taffy.layout(id).unwrap();
                origin += Vector::new(layout.location.x, layout.location.y);
                let size = Vector::new(layout.size.width, layout.size.height);
                if node.center_on_layout_origin {
                    origin -= size / 2.;
                }
                Geometry {
                    rect: (node.layout.rect, Rect::new(origin.x, origin.y, size.x, size.y)),
                    border: (node.layout.border, Edges::from(layout.border)),
                    padding: (node.layout.padding, Edges::from(layout.padding)),
                }
            });
            Some(State {
                root,
                dirty,
                geometry,
                layout_hook: !node.hooks.layout.is_empty(),
                offset: node.child_offset,
                children: *node.children,
            })
        });
        let Some(state) = state else {
            return false;
        };
        let root = state.root;
        let dirty = || match root {
            Some(root) => Runtime::with(|rt| rt.taffy.borrow().dirty(root).unwrap_or(false)),
            None => self.layout_tree_is_dirty(),
        };
        // A layout hook can mount a new subtree. Never run its geometry hooks
        // against uncomputed zero sizes: return to measurement first.
        if state.dirty.unwrap_or_else(dirty) {
            return false;
        }
        let rect = state.geometry.map(|Geometry { rect: (signal, rect), border, padding }| {
            let mut own = 0;
            if signal.get_untracked() != rect {
                signal.set(rect);
                own += 1;
            }
            for (signal, value) in [border, padding] {
                if !signal.is_null() && signal.get_untracked() != value {
                    signal.set(value);
                    own += 1;
                }
            }
            OWN_CHANGES.set(OWN_CHANGES.get() + own);
            rect
        });
        if state.layout_hook {
            Runtime::with(|rt| rt.invoke_hook(self.id, |hooks| &mut hooks.layout, &()));
            if dirty() {
                return false;
            }
        }
        let offset = state.offset.map_or(Vector::ZERO, snapped_offset);
        let children = child_list(state.children);
        published.push(PublishedGeometry {
            node: *self,
            parent,
            rect,
            offset,
            children: children.clone(),
        });
        for child in children.iter() {
            if !child.publish_geometry(Some(*self), origin - offset, published, root) {
                return false;
            }
        }
        self.publish_ink_bounds(rect, &children);
        true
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
        self.published.iter().map(|geometry| geometry.node)
    }

    pub(crate) fn edges(&self) -> impl Iterator<Item = (NodeRef, Option<NodeRef>)> + '_ {
        self.published
            .iter()
            .map(|geometry| (geometry.node, geometry.parent))
    }

    /// Compare the published values before checking Taffy's dirtiness: reactive
    /// reads can run observers and dirty the tree.
    pub(crate) fn is_current(&self, root: NodeRef) -> bool {
        root.is_live()
            && self.published.iter().all(PublishedGeometry::is_current)
            && root.layout_roots() == self.layout_roots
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

impl PublishedGeometry {
    fn is_current(&self) -> bool {
        let state = Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let node = nodes.get(self.node.id)?;
            Some((node.layout.rect, node.child_offset, *node.children))
        });
        let Some((rect, offset, children)) = state else {
            return false;
        };
        self.rect
            .is_none_or(|value| rect.try_get_untracked() == Some(value))
            && offset.map_or(Vector::ZERO, snapped_offset) == self.offset
            && child_list(children) == self.children
    }
}

thread_local! {
    /// Signal changes made by the running geometry publication itself.
    static OWN_CHANGES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
