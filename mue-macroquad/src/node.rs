pub(crate) mod build;
pub(crate) mod frame;
pub(crate) use build::HoverOwner;
pub use build::{BuildNode, NodeContext};
pub(crate) use frame::GeometrySnapshot;
pub mod atlas;
pub mod children;
pub mod flexbox;
pub mod portal;
pub mod shader_box;
pub mod shape;
pub mod slot;
pub mod text;
pub mod text_edit;
pub mod vector;
pub use atlas::GlyphAtlasStats;
pub use children::*;
pub use flexbox::{FlexboxBuilder, flexbox};
pub use portal::portal;
pub use shader_box::{ShaderBoxBuilder, shader_box};
pub use shape::{ShapeBuilder, shape};
pub use slot::{Callback, ScopedSlot, Slot};
pub use text::{Span, SpanStyle, TextBuilder, TextOverflow, TextVerticalAlign, TextWrap, text};
pub use text_edit::{TextEditBuilder, TextEditHandle, text_edit};
pub use vector::{
    PathBuilder, SvgBuilder, arc, circle, ellipse, line, path, polygon, polyline, rectangle,
    regular_polygon, sector, star, svg,
};

use std::{cell::RefCell, marker::PhantomData, ops::Deref, rc::Rc};

use mue_core::{
    Disposable, Owned,
    prop::Prop,
    scope::{OwnedScope, Scope},
    signal::{Access, ReadSignal, Signal, signal},
};
use slotmap::{Key, new_key_type};

use crate::{
    app::runtime::Runtime,
    hook::NodeHooks,
    input::gesture::GestureId,
    input::hit_test::HitTestFn,
    layout::OwnedLayout,
    math::{Matrix, Rect, Vector},
    paint::clip::Sector,
    style::{
        FontSize, FontSizeExt, SizeExt, Style, Styleable, StyleableExt, Transform, TransformOrigin,
    },
};

new_key_type! {
    pub(crate) struct NodeId;
}

mue_core::local! {
    #[allow(clippy::vec_box)]
    static CONTEXT: RefCell<Vec<Box<NodeInner>>> = RefCell::default();
}

pub(crate) struct NodeInner {
    pub scope: Scope,
    pub(crate) retained_scopes: Vec<Scope>,
    pub(crate) owned_scopes: Vec<OwnedScope>,
    hover_owners: Vec<Rc<HoverOwner>>,
    pub(crate) hovered: Option<Signal<bool>>,
    pub(crate) hovered_aliases: Vec<Signal<bool>>,
    pub hooks: NodeHooks,

    pub(crate) layout_id: Option<taffy::NodeId>,
    pub(crate) layout: OwnedLayout,
    // Return true after changing layout inputs so they are recomputed before paint.
    pub(crate) layout_sync: Option<Rc<dyn Fn(Vector) -> bool>>,
    pub(crate) hit_test: Option<HitTestFn>,
    pub(crate) gestures: Vec<GestureId>,
    pub(crate) clip: Option<ReadSignal<Rect>>,
    pub(crate) clip_radius: Option<Prop<f32>>,
    pub(crate) clip_sector: Option<Prop<Sector>>,
    pub(crate) clip_fade: Option<ReadSignal<crate::paint::clip::EdgeFade>>,
    pub(crate) focus: Option<Box<crate::input::focus::FocusSlot>>,
    pub(crate) cursor: Option<Prop<crate::input::cursor::Cursor>>,
    /// `(hit_slop, min_hit_size)` when either is declared.
    pub(crate) hit_area: Option<(Prop<f32>, Prop<f32>)>,
    pub(crate) pointer_events: Option<Prop<crate::input::hit_test::PointerEvents>>,
    pub(crate) z_index: Option<Prop<i32>>,
    pub(crate) offscreen: Option<Rc<crate::paint::offscreen::OffscreenState>>,
    /// Wrapper nodes (layer hosts) that must not become the `rem` root.
    pub(crate) font_root_transparent: bool,
    /// Pressing this node leaves keyboard focus where it is (text selection
    /// handles drag the focused field's selection).
    pub(crate) keeps_focus: bool,
    node_handles: Vec<NodeHandle>,
    pub(crate) child_offset: Option<ReadSignal<Vector>>,
    pub(crate) center_on_layout_origin: bool,
    /// Laid out as its own Taffy root inside the parent's content box.
    pub(crate) layout_boundary: Option<crate::layout::LayoutBoundary>,
    pub(crate) matrix_transform: Prop<Matrix>,
    transform_list: Prop<Transform>,
    transform_origin: Prop<TransformOrigin>,
    pub(crate) font_size: Option<Prop<FontSize>>,
    pub(crate) computed_font_size: Signal<f32>,
    /// Whether `computed_font_size` was resolved since the node was built.
    pub(crate) font_resolved: bool,
    /// Bounds of this node's subtree after its own and its descendants'
    /// transforms, in its parent's drawing space, as of the last published
    /// geometry. `None` when unknown (3D transforms, nodes without layout):
    /// such subtrees are never culled.
    pub(crate) ink_bounds: Option<Rect>,
    /// This node's own opacity; the renderer multiplies it into the render
    /// alpha around the subtree.
    pub(crate) opacity: Prop<f32>,
    /// What the last geometry publication saw, and whether it is stale.
    pub(crate) geometry: frame::NodeGeometry,

    pub(crate) children: Owned<Children>,
}

pub(crate) struct NodeTransform {
    rect: ReadSignal<Rect>,
    matrix: Prop<Matrix>,
    list: Prop<Transform>,
    origin: Prop<TransformOrigin>,
}

impl NodeTransform {
    pub(crate) fn resolve(self) -> Matrix {
        let bounds = if self.rect.is_null() {
            Rect::default()
        } else {
            self.rect.get()
        };
        let transform_origin = self.origin.get();
        let origin = bounds.min()
            + crate::math::Vector::new(
                match transform_origin.0 {
                    crate::style::Size::Percent(value) => bounds.w * value / 100.,
                    value => value.resolve("transform-origin"),
                },
                match transform_origin.1 {
                    crate::style::Size::Percent(value) => bounds.h * value / 100.,
                    value => value.resolve("transform-origin"),
                },
            );
        let around_origin = Matrix::from_translation(origin)
            * self.matrix.get()
            * Matrix::from_translation(-origin);
        let list = match self.list {
            Prop::Static(list) => list,
            Prop::Dynamic(list) => list.get_clone(),
        };
        around_origin * list.resolve(bounds, transform_origin)
    }
}

impl NodeInner {
    /// Whether the node has no transform at all (the common case), without
    /// reading any signal.
    pub(crate) fn has_no_transform(&self) -> bool {
        matches!(self.matrix_transform, Prop::Static(matrix) if matrix == Matrix::IDENTITY)
            && matches!(&self.transform_list, Prop::Static(list) if list.0.is_empty())
    }

    pub(crate) fn transform(&self) -> NodeTransform {
        NodeTransform {
            rect: *self.layout.rect,
            matrix: self.matrix_transform,
            list: self.transform_list.clone(),
            origin: self.transform_origin,
        }
    }

    pub fn new(scope: Scope, children: Owned<Children>) -> Self {
        Self {
            scope,
            retained_scopes: Vec::new(),
            owned_scopes: Vec::new(),
            hover_owners: Vec::new(),
            hovered: None,
            hovered_aliases: Vec::new(),
            hooks: NodeHooks::default(),

            layout_id: None,
            layout: OwnedLayout::default(),
            layout_sync: None,
            hit_test: None,
            gestures: Vec::new(),
            clip: None,
            clip_radius: None,
            clip_sector: None,
            clip_fade: None,
            focus: None,
            cursor: None,
            hit_area: None,
            pointer_events: None,
            z_index: None,
            offscreen: None,
            font_root_transparent: false,
            keeps_focus: false,
            node_handles: Vec::new(),
            child_offset: None,
            center_on_layout_origin: false,
            layout_boundary: None,
            matrix_transform: Prop::Static(Matrix::IDENTITY),
            transform_list: Prop::default(),
            transform_origin: Prop::default(),
            font_size: None,
            computed_font_size: Signal::null(),
            font_resolved: false,
            ink_bounds: None,
            opacity: Prop::Static(1.),
            geometry: frame::NodeGeometry::default(),

            children,
        }
    }

    pub fn with_mut<T>(f: impl FnOnce(&mut Self) -> T) -> T {
        struct Restore(Option<Box<NodeInner>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                if let Some(node) = self.0.take() {
                    CONTEXT.with_borrow_mut(|stack| stack.push(node));
                }
            }
        }
        let mut restore =
            Restore(Some(CONTEXT.with_borrow_mut(|stack| {
                stack.pop().expect("no node context found")
            })));
        f(restore.0.as_mut().unwrap().as_mut())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
/// A borrowed node handle; copying it does not extend the node's lifetime.
/// Node handles are confined to the thread that owns their runtime.
pub struct NodeRef {
    pub(crate) id: NodeId,
    _thread_affinity: PhantomData<Rc<()>>,
}

impl std::fmt::Debug for NodeRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NodeRef({:?})", self.id.data())
    }
}

impl NodeRef {
    /// Observe an already enabled live node without allocating or retaining it.
    pub fn hovered(&self) -> Option<ReadSignal<bool>> {
        Runtime::try_with(|rt| {
            rt.nodes
                .borrow()
                .get(self.id)
                .and_then(|node| node.hovered.map(|signal| *signal))
        })
        .ok()
        .flatten()
    }
    pub(crate) fn from_id(id: NodeId) -> Self {
        Self {
            id,
            _thread_affinity: PhantomData,
        }
    }

    pub(crate) fn null() -> Self {
        Self::from_id(NodeId::null())
    }

    /// Draw a prepared tree without computing layout or advancing frame state.
    ///
    /// Call [`Self::prepare_layout`] after geometry changes. The node owner must
    /// remain alive throughout this call. Custom render hooks must only draw or
    /// update rendering caches; changes to layout/state belong in update hooks.
    /// This queues macroquad draws and brackets the UI text-atlas pass, which
    /// can flush pending draws; inside an App frame the App's pass covers it. It does not manage a host GPU pass or flush
    /// texture deletions; the host retains camera/pass ownership.
    pub fn render(&self) {
        Runtime::begin_text_render_pass();
        mue_core::batch(|| self.render_inner());
        Runtime::end_text_render_pass();
    }

    fn render_inner(&self) {
        // Keep the per-level call chain short: debug builds recurse once per
        // tree level and the main thread's stack is small on some platforms.
        let Some((transform, offscreen, layout_id, ink, opacity)) = Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let node = nodes.get(self.id)?;
            Some((
                (!node.has_no_transform()).then(|| node.transform()),
                node.offscreen.clone(),
                node.layout_id,
                node.ink_bounds,
                node.opacity,
            ))
        }) else {
            return;
        };
        let opacity = opacity.get();
        if opacity <= 0. {
            // Fully transparent: nothing of the subtree would show.
            return;
        }
        if ink.is_some_and(outside_clip) {
            return;
        }
        let window_ink = offscreen.as_ref().and(ink).and_then(|ink| {
            let parent = crate::paint::current_transform();
            (parent.row(2) == glam::Vec3::Z).then(|| crate::paint::transform_rect(parent, ink))
        });
        if layout_id.is_some_and(layout_hidden) {
            return;
        }
        let content = || match &offscreen {
            Some(state) => crate::paint::offscreen::render(state, window_ink, || self.render_content()),
            None => self.render_content(),
        };
        // Most nodes have neither a transform nor an opacity below 1.
        let transformed = || match transform {
            Some(transform) => crate::paint::with_transform(transform.resolve(), content),
            None => content(),
        };
        if opacity < 1. {
            crate::paint::with_render_alpha(opacity, transformed);
        } else {
            transformed();
        }
    }

    /// Draw this node and its subtree under its clips, then its post-clip hooks.
    fn render_content(&self) {
        Runtime::with(|rt| rt.invoke_hook(self.id, |hooks| &mut hooks.render, &()));
        let Some((clip, clip_radius, clip_sector, clip_fade, layout_rect)) = Runtime::with(|rt| {
            let nodes = rt.nodes.borrow();
            let node = nodes.get(self.id)?;
            Some((
                node.clip,
                node.clip_radius,
                node.clip_sector,
                node.clip_fade,
                *node.layout.rect,
            ))
        }) else {
            return;
        };
        let fade = clip_fade
            .map(|fade| fade.try_get().unwrap_or_default())
            .filter(|fade| fade.start > 0. || fade.end > 0.);
        let clip = clip.map(|rect| rect.get());
        let sector = clip_sector
            .map(|sector| sector.try_get().unwrap_or_default())
            .filter(|sector| sector.is_visible());
        let radius = clip_radius
            .map(|radius| radius.try_get().unwrap_or(0.))
            .filter(|radius| *radius > 0.);
        let shaped = || {
            if let Some(sector) = sector {
                crate::paint::clip::with_clip_sector(layout_rect.get(), sector, || {
                    self.render_children()
                });
            } else if let Some(radius) = radius {
                crate::paint::clip::with_clip_radius(layout_rect.get(), radius, || {
                    self.render_children()
                });
            } else {
                self.render_children();
            }
        };
        let clipped = || match fade {
            Some(fade) => crate::paint::clip::with_clip_fade(layout_rect.get(), fade, shaped),
            None => shaped(),
        };
        // A rounded mask is zero outside its rectangle, so a scissor to the
        // same rectangle changes nothing but would split the batch.
        let clip = clip.filter(|clip| radius.is_none() || sector.is_some() || *clip != layout_rect.get());
        match clip {
            Some(clip) => crate::paint::with_clip(clip, clipped),
            None => clipped(),
        }
        // Outlines and other decorations that must not be clipped by the node itself.
        Runtime::with(|rt| rt.invoke_hook(self.id, |hooks| &mut hooks.after_clip, &()));
    }

    fn render_children(&self) {
        let state = Runtime::with(|rt| {
            rt.nodes.borrow().get(self.id).map(|node| (*node.children, node.geometry.order()))
        });
        if let Some((children, (ordered, lag))) = state.filter(|(children, _)| !children.is_null()) {
            let children = children.try_get_rc().unwrap_or_default();
            // A long run in order: draw only the part in the clip, found
            // by binary search, instead of testing every child.
            if let Some(vertical) = ordered
                && children.len() >= 32
                && let Some(view) = local_clip()
            {
                let (start, end) = frame::visible_run(&children, lag, vertical, view, Vector::ZERO);
                for child in &children[start..end] {
                    child.render_inner();
                }
            } else {
                for child in paint_order(children).iter() {
                    child.render_inner();
                }
            }
        }
        Runtime::with(|rt| rt.invoke_hook(self.id, |hooks| &mut hooks.after_children, &()));
    }
}

/// Clip the current node's children to its box (rounded by its corner
/// radii) while either overflow axis is `hidden` or `clip`.
fn clip_overflow(overflow: [Option<Prop<taffy::Overflow>>; 2], radii: Prop<crate::math::CornerRadii>) {
    let clips = move || {
        overflow.iter().flatten().any(|axis| {
            matches!(axis.get(), taffy::Overflow::Hidden | taffy::Overflow::Clip)
        })
    };
    NodeInner::with_mut(|node| {
        if node.clip.is_some() || node.layout.rect.is_null() {
            return;
        }
        let rect = *node.layout.rect;
        node.clip = Some(mue_core::effect::computed(move |_| {
            if clips() {
                rect.get()
            } else {
                Rect::new(-1e7, -1e7, 2e7, 2e7)
            }
        }));
        if node.clip_radius.is_none() {
            node.clip_radius = Some(radii.map(|radii| radii.top_left));
        }
    });
}

/// How far painting may reach outside a subtree's layout bounds: shadows,
/// outlines, focus rings, and glyph overhang.
pub(crate) const INK_MARGIN: f32 = 96.;

/// Whether a subtree with these ink bounds (in the current drawing space)
/// lies entirely outside the active clip, so drawing it would produce
/// nothing. Long scrolled pages draw only what is near the viewport.
/// The clip in layout space, grown by the ink margin, when the current
/// transform only translates and scales.
fn local_clip() -> Option<Rect> {
    let clip = crate::paint::current_clip_logical()?;
    let transform = crate::paint::current_transform();
    if transform.row(2) != glam::Vec3::Z || transform.x_axis.y != 0. || transform.y_axis.x != 0. {
        return None;
    }
    let inverse = transform.inverse();
    if !inverse.is_finite() || transform.x_axis.x <= 0. || transform.y_axis.y <= 0. {
        return None;
    }
    let rect = crate::paint::transform_rect(inverse, clip);
    Some(Rect::new(
        rect.x - INK_MARGIN,
        rect.y - INK_MARGIN,
        rect.w + 2. * INK_MARGIN,
        rect.h + 2. * INK_MARGIN,
    ))
}

fn outside_clip(ink: Rect) -> bool {
    let Some(clip) = crate::paint::current_clip_logical() else {
        return false;
    };
    let transform = crate::paint::current_transform();
    if transform.row(2) != glam::Vec3::Z {
        return false;
    }
    let ink = Rect::new(
        ink.x - INK_MARGIN,
        ink.y - INK_MARGIN,
        ink.w + 2. * INK_MARGIN,
        ink.h + 2. * INK_MARGIN,
    );
    clip.intersect(&crate::paint::transform_rect(transform, ink))
        .is_none()
}

/// Whether a layout node is `display: none`: its subtree has zero-size
/// layouts and must neither draw (text would wrap per character) nor hit.
pub(crate) fn layout_hidden(id: taffy::NodeId) -> bool {
    crate::layout::with_taffy(|taffy| {
        taffy
            .style(id)
            .is_ok_and(|style| style.display == taffy::Display::None)
    })
}

/// Children in paint order: stable-sorted by `z_index` when any is non-zero.
pub(crate) fn paint_order(children: Rc<[NodeRef]>) -> Rc<[NodeRef]> {
    let keys: Option<Vec<i32>> = Runtime::with(|rt| {
        let nodes = rt.nodes.borrow();
        let z = |child: &NodeRef| {
            nodes
                .get(child.id)
                .and_then(|node| node.z_index.as_ref())
                .map_or(0, |z| z.get())
        };
        // The common case, no z-index among the children, allocates nothing.
        children
            .iter()
            .any(|child| z(child) != 0)
            .then(|| children.iter().map(z).collect())
    });
    let Some(keys) = keys else {
        return children;
    };
    let mut order: Vec<usize> = (0..children.len()).collect();
    order.sort_by_key(|&index| keys[index]);
    order.into_iter().map(|index| children[index]).collect()
}

/// A slot that receives a node's [`NodeRef`] once the node is built (Vue's
/// template ref). Bind it with [`StyleableExt::node_handle`],
/// then read the node or call helpers such as [`NodeHandle::focus`].
#[derive(Clone, Copy)]
pub struct NodeHandle(Signal<Option<NodeRef>>);

impl NodeHandle {
    /// Create an empty handle in the current scope.
    pub fn new() -> Self {
        Self(signal(None))
    }

    /// The bound node while it is alive. Tracked. A handle whose scope was
    /// disposed (it outlived the view that created it) reads as unbound.
    pub fn get(&self) -> Option<NodeRef> {
        self.0.try_get().flatten().filter(NodeRef::is_live)
    }

    pub fn get_untracked(&self) -> Option<NodeRef> {
        self.0.try_get_untracked().flatten().filter(NodeRef::is_live)
    }

    /// The handle as a read-only signal of the last bound node.
    pub fn signal(&self) -> ReadSignal<Option<NodeRef>> {
        *self.0
    }

    /// The bound node's published bounds.
    pub fn rect(&self) -> Option<Rect> {
        self.get_untracked()?.rect()?.try_get_untracked()
    }

    /// Focus the bound node. Returns false when unbound or not focusable.
    pub fn focus(&self) -> bool {
        self.get_untracked().is_some_and(|node| node.focus())
    }

    /// Focus the bound node or its first focusable descendant.
    pub fn focus_within(&self) -> bool {
        self.get_untracked()
            .is_some_and(crate::input::focus::focus_within)
    }

    pub fn blur(&self) {
        if let Some(node) = self.get_untracked() {
            node.blur();
        }
    }

    pub(crate) fn bind(&self, node: Option<NodeRef>) {
        self.0.set(node);
    }
}

impl Default for NodeHandle {
    fn default() -> Self {
        Self::new()
    }
}

/// The node's resolved logical-pixel font size, shared by measurement and paint.
pub fn use_font_size() -> ReadSignal<f32> {
    NodeInner::with_mut(|node| *node.computed_font_size)
}

impl NodeRef {
    /// Resolve `node`'s subtree: `parent` is the parent's computed size and
    /// `root` the `rem` size (`None` when `node` is the tree root).
    pub(crate) fn resolve_font_subtree(node: NodeRef, parent: f32, root: Option<f32>) -> bool {
        fn visit(node: NodeRef, parent: f32, root: Option<f32>) -> bool {
            let state = Runtime::with(|rt| {
                let mut nodes = rt.nodes.borrow_mut();
                let node = nodes.get_mut(node.id)?;
                node.font_resolved = true;
                Some((
                    node.font_size,
                    node.computed_font_size,
                    *node.children,
                    node.font_root_transparent,
                ))
            });
            let Some((declaration, computed, children, transparent)) = state else {
                return false;
            };
            let size = declaration.map_or(parent, |value| {
                value
                    .get()
                    .resolve(parent, root.unwrap_or(FontSize::DEFAULT_PX))
            });
            let mut changed = computed.get_untracked() != size;
            if changed {
                computed.set(size);
            }
            if root.is_none() && !transparent {
                // The tree's root font: what `rem` lengths resolve against.
                crate::style::units::set_root_font_size(size);
            }
            // A transparent wrapper (the App's layer host) leaves the `rem`
            // root to its first child, the content; later children (layer
            // surfaces with teleported overlays) share that root instead of
            // becoming roots of their own.
            let mut root = if transparent && root.is_none() {
                None
            } else {
                Some(root.unwrap_or(size))
            };
            for child in children.try_get_rc().unwrap_or_default().iter() {
                changed |= visit(*child, size, root);
                if root.is_none() {
                    root = Runtime::with(|rt| {
                        rt.nodes
                            .borrow()
                            .get(child.id)
                            .filter(|node| !node.font_root_transparent)
                            .map(|node| node.computed_font_size.get_untracked())
                    });
                }
            }
            changed
        }
        visit(node, parent, root)
    }

    pub(crate) fn resolve_font_sizes(&self) {
        // Font subscribers can mount children when the batch flushes. Resolve
        // those additions before measurement rather than one frame later.
        for _ in 0..64 {
            let mut changed = false;
            mue_core::batch(|| {
                changed = Self::resolve_font_subtree(*self, FontSize::DEFAULT_PX, None)
            });
            if !changed {
                return;
            }
        }
        // What still changes is left for the next frame, as in layout.
        miniquad::window::schedule_update();
    }
}

fn dispose_inner(node: NodeInner) {
    // Drop children and all owned reactive graphs before removing their layout storage.
    node.children.dispose();
    node.scope.dispose();
    for scope in node.retained_scopes {
        scope.dispose();
    }
    let _ = Runtime::try_with(|rt| {
        let measure = node.layout_id.and_then(|layout_id| {
            let mut taffy = rt.taffy_mut();
            let measure = crate::layout::take_measure(&mut taffy, layout_id);
            taffy.remove(layout_id).unwrap();
            measure
        });
        // Measure captures can own further Nodes.
        drop(measure);
        let removed: Vec<_> = {
            let mut gestures = rt.gestures.borrow_mut();
            node.gestures
                .into_iter()
                .filter_map(|id| gestures.remove(id))
                .collect()
        };
        // Gesture closures can own further Nodes. Drop outside the arena borrow.
        drop(removed);
    });
}
impl Disposable for NodeRef {
    fn dispose(&self) {
        let node = Runtime::try_with(|rt| rt.nodes.borrow_mut().remove(self.id))
            .ok()
            .flatten();
        if let Some(node) = node {
            dispose_inner(node);
        }
    }
}

/// An owning node handle. Dropping it releases its children and reactive scope.
#[repr(transparent)]
pub struct Node(Owned<NodeRef>);

impl Node {
    pub fn retain_scope(&self, scope: Scope) {
        Runtime::with(|rt| rt.nodes.borrow_mut()[self.id].retained_scopes.push(scope));
    }
    /// Create a leaf node without styles.
    pub fn empty() -> Self {
        NodeContext::new().finish_without_defaults(|_| {})
    }

    pub fn retain_owned_scope(&self, scope: OwnedScope) {
        Runtime::with(|rt| rt.nodes.borrow_mut()[self.id].owned_scopes.push(scope));
    }

    /// Create a leaf node with the given styles, configuring it in `body`.
    pub fn leaf(style: Style, body: impl FnOnce(&mut Style)) -> Self {
        let mut context = NodeContext::new();
        context.push_style(style);
        context.finish_without_defaults(body)
    }

    fn finish_parts(owner: OwnedScope, style: &mut Style, body: impl FnOnce(&mut Style)) -> Node {
        // A panic inside `body` unwinds out of the application: the runtime does not
        // attempt to recover, so the node stays on the CONTEXT stack and is not disposed.
        let scope = owner.scope();
        scope.run(|| {
            let children = ().into_children();
            let mut node = NodeInner::new(scope, children);
            node.owned_scopes.push(owner);
            CONTEXT.with_borrow_mut(|stack| stack.push(Box::new(node)));
            crate::motion::transition::bind_style(style);
            crate::paint::bind_node_style(style);
            let font_size = style.declared_font_size();
            let matrix = style.take_matrix_transform();
            let transforms = style.take_transform_list();
            let origin = style.take_transform_origin();
            let hover_owners = std::mem::take(&mut style.hover_owners);
            NodeInner::with_mut(|node| {
                node.computed_font_size = signal(FontSize::DEFAULT_PX);
                node.font_size = font_size;
                node.matrix_transform = matrix;
                node.transform_list = transforms;
                node.transform_origin = origin;
                node.hovered = hover_owners.first().map(|owner| owner.signal);
                node.hovered_aliases = hover_owners
                    .iter()
                    .skip(1)
                    .map(|owner| owner.signal)
                    .collect();
                node.hover_owners = hover_owners;
            });
            if let Some(plan) = style.take_children_plan() {
                let children = plan.into_children();
                NodeInner::with_mut(|node| node.children = children);
            }
            // `overflow: hidden` and `clip` also clip painting (Taffy only
            // uses them for layout): read them, and the corner radii the clip
            // follows, before the body's layout consumes the style.
            let overflow = [style.declared_overflow_x(), style.declared_overflow_y()];
            let overflow_radii = overflow
                .iter()
                .any(Option::is_some)
                .then(|| crate::paint::declared_corner_radii(style));
            body(style);
            let clip_radius = style.take_clip_radius();
            let clip_radius = crate::style::units::resolve_length(clip_radius, "clip-radius");
            if !matches!(clip_radius, Prop::Static(value) if value <= 0.) {
                NodeInner::with_mut(|node| node.clip_radius = Some(clip_radius));
            }
            if let Some(radii) = overflow_radii {
                clip_overflow(overflow, radii);
            }
            let clip_sector = style.take_clip_sector();
            if !matches!(clip_sector, Prop::Static(sector) if !sector.is_visible()) {
                NodeInner::with_mut(|node| node.clip_sector = Some(clip_sector));
            }
            let focus_mount = bind_focus(style);
            let z_index = style.take_z_index();
            if !matches!(z_index, Prop::Static(0)) {
                NodeInner::with_mut(|node| node.z_index = Some(z_index));
            }
            let handles = std::mem::take(&mut style.node_handles);
            if !handles.is_empty() {
                NodeInner::with_mut(|node| node.node_handles = handles);
            }
            let cursor = style.take_cursor();
            if !matches!(cursor, Prop::Static(crate::input::cursor::Cursor::Auto)) {
                NodeInner::with_mut(|node| node.cursor = Some(cursor));
            }
            let pointer_events = style.take_pointer_events();
            if !matches!(pointer_events, Prop::Static(crate::input::hit_test::PointerEvents::Auto)) {
                NodeInner::with_mut(|node| node.pointer_events = Some(pointer_events));
            }
            let hit_slop = style.take_hit_slop();
            let min_hit_size = style.take_min_hit_size();
            if !matches!((&hit_slop, &min_hit_size), (Prop::Static(a), Prop::Static(b)) if *a <= 0. && *b <= 0.)
            {
                NodeInner::with_mut(|node| node.hit_area = Some((hit_slop, min_hit_size)));
            }
            NodeInner::with_mut(|node| {
                let after_children = std::mem::take(&mut node.hooks.after_children);
                let after_clip = std::mem::take(&mut node.hooks.after_clip);
                node.hooks = style.build_hooks();
                node.hooks.after_children = after_children;
                node.hooks.after_clip = after_clip;
                append_hooks(node, style);
            });
            // Acquire arena access before removing the node from its stack.
            let id = Runtime::with(|rt| {
                let mut nodes = rt.nodes.borrow_mut();
                let node = CONTEXT
                    .with_borrow_mut(|stack| stack.pop().expect("node being finished is missing"));
                nodes.insert(*node)
            });
            let handles = Runtime::with(|rt| {
                rt.nodes
                    .borrow()
                    .get(id)
                    .map(|node| node.node_handles.clone())
                    .unwrap_or_default()
            });
            for handle in handles {
                handle.bind(Some(NodeRef::from_id(id)));
            }
            if let Some((auto_focus, contain)) = focus_mount {
                crate::input::focus::mounted(id, auto_focus, contain);
            }
            Self(NodeRef::from_id(id).owned())
        })
    }
}

/// Move focus declarations into the node. Returns `(auto_focus, contain)` when
/// the node needs mount-time focus handling.
fn bind_focus(style: &mut Style) -> Option<(bool, bool)> {
    use crate::input::focus::{FocusScope, FocusSlot};
    let declared = style.declared_focusable().is_some()
        || style.declared_tab_index().is_some()
        || style.declared_focus_scope().is_some()
        || !style.focus_owners.is_empty();
    let auto_focus = style.take_auto_focus().get_untracked();
    if !declared {
        return auto_focus.then_some((true, false));
    }
    let slot = FocusSlot {
        focusable: style.take_focusable(),
        tab_index: style.take_tab_index(),
        scope: style.take_focus_scope(),
        owners: std::mem::take(&mut style.focus_owners),
        return_to: Rc::default(),
    };
    let contain = slot.scope.get_untracked() == FocusScope::Contain;
    NodeInner::with_mut(|node| match &mut node.focus {
        // `use_focus` in the body may have created a slot already.
        Some(existing) => {
            // Keep every owner: styles may already be bound to each one.
            let mut owners = std::mem::take(&mut existing.owners);
            owners.extend(slot.owners);
            let return_to = existing.return_to.clone();
            **existing = FocusSlot {
                owners,
                return_to,
                ..slot
            };
        }
        None => node.focus = Some(Box::new(slot)),
    });
    Some((auto_focus, contain))
}

fn append_hooks(node: &mut NodeInner, style: &mut Style) {
    use crate::input::gesture;

    Runtime::with(|rt| {
        let mut gestures = rt.gestures.borrow_mut();
        let mut insert = |gesture| node.gestures.push(gestures.insert(Some(gesture)));

        if !style.on_tap.is_empty() {
            let mut gesture = Box::new(gesture::TapGesture::default());
            gesture.on_tap = style.take_on_tap();
            insert(gesture);
        }

        if !style.on_long_press.is_empty() {
            let mut gesture = Box::new(gesture::LongPressGesture::default());
            gesture.on_long_press = Rc::new(RefCell::new(style.take_on_long_press()));
            insert(gesture);
        }
        if !style.on_pinch.is_empty() {
            let mut gesture = Box::new(gesture::PinchGesture::default());
            gesture.on_pinch = style.take_on_pinch();
            insert(gesture);
        }

        if !style.on_rotate.is_empty() {
            let mut gesture = Box::new(gesture::RotateGesture::default());
            gesture.on_rotate = style.take_on_rotate();
            insert(gesture);
        }

        if !style.on_transform.is_empty() {
            let mut gesture = Box::new(gesture::TransformGesture::default());
            gesture.on_transform = style.take_on_transform();
            insert(gesture);
        }

        if !style.on_pan.is_empty() {
            let mut gesture = Box::new(gesture::PanGesture::default());
            gesture.on_pan = style.take_on_pan();
            insert(gesture);
        }

        if !style.on_pan_x.is_empty() {
            let mut gesture = Box::new(gesture::PanGesture::sideways(10.0));
            gesture.on_pan = style.take_on_pan_x();
            insert(gesture);
        }

        if !style.on_drag.is_empty() {
            let mut gesture = Box::new(gesture::DragGesture::default());
            gesture.on_drag = Rc::new(RefCell::new(style.take_on_drag()));
            insert(gesture);
        }

        if !style.on_swipe.is_empty() {
            let mut gesture = Box::new(gesture::SwipeGesture::default());
            gesture.on_swipe = style.take_on_swipe();
            insert(gesture);
        }
    })
}

impl Deref for Node {
    type Target = NodeRef;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Anything that produces one real node.
///
/// Implemented for [`Node`] itself and, through a blanket impl, for every
/// [`BuildNode`].
pub trait IntoNode {
    fn into_node(self) -> Node;

    fn show_if(self, condition: impl Into<Prop<bool>>) -> ChildrenPlan
    where
        Self: Sized + 'static,
    {
        children::show_if(condition.into(), self)
    }
}

// A prebuilt node owns the context it was built in, so it keeps its own honest
// identity impl. `Node` deliberately does not implement `BuildNode`: the
// blanket impl would then conflict with this one.
impl IntoNode for Node {
    fn into_node(self) -> Node {
        self
    }
}

pub trait Component: BuildNode + Styleable + StyleableExt {}
impl<T: BuildNode + Styleable + StyleableExt> Component for T {}

/// Take the current node's children so a component can wrap or reorder them.
pub fn take_children() -> Owned<Children> {
    NodeInner::with_mut(|node| std::mem::replace(&mut node.children, ().into_children()))
}

/// Set children while building a custom node, before calling `use_layout`.
pub fn set_children(children: Owned<Children>) {
    NodeInner::with_mut(|node| node.children = children);
}

/// Read the current node's bounds after its layout has been created.
pub fn use_rect() -> ReadSignal<Rect> {
    NodeInner::with_mut(|node| *node.layout.rect)
}

pub fn set_clip(rect: ReadSignal<Rect>) {
    NodeInner::with_mut(|node| node.clip = Some(rect));
}

/// Fade the node's children toward its edges (a scroll area's content where
/// more lies beyond the edge).
pub fn set_clip_fade(fade: ReadSignal<crate::paint::clip::EdgeFade>) {
    NodeInner::with_mut(|node| node.clip_fade = Some(fade));
}

pub fn set_child_offset(offset: ReadSignal<Vector>) {
    NodeInner::with_mut(|node| node.child_offset = Some(offset));
}

pub fn center_on_layout_origin() {
    NodeInner::with_mut(|node| node.center_on_layout_origin = true);
}

/// Return true when the callback changes layout inputs after receiving its size.
pub fn set_layout_sync(sync: impl Fn(Vector) -> bool + 'static) {
    NodeInner::with_mut(|node| node.layout_sync = Some(Rc::new(sync)));
}

pub fn on_after_children(hook: impl FnMut(&()) + 'static) {
    NodeInner::with_mut(|node| node.hooks.after_children.append(hook));
}

/// Draw after the node's subtree and outside the node's own clip (but inside
/// its ancestors' clips and its transform), as outlines do.
pub fn on_after_clip(hook: impl FnMut(&()) + 'static) {
    NodeInner::with_mut(|node| node.hooks.after_clip.append(hook));
}

pub fn add_gesture(gesture: impl crate::input::gesture::Gesture + 'static) {
    let id = Runtime::with(|rt| rt.gestures.borrow_mut().insert(Some(Box::new(gesture))));
    NodeInner::with_mut(|node| node.gestures.push(id));
}

impl NodeRef {
    /// Whether the node is still alive.
    pub fn is_live(&self) -> bool {
        Runtime::try_with(|rt| rt.nodes.borrow().contains_key(self.id)).unwrap_or(false)
    }

    /// Make this node a relayout boundary, as browsers do for scroll
    /// containers: its subtree is laid out as a Taffy root of its own,
    /// inside its parent's content box (the sides `boundary` fixes take that
    /// box's size; the others grow with the content), and is placed at the
    /// parent's padding edge. Changes outside it no longer lay it out again,
    /// and changes inside it stop at it. The parent no longer sizes to it
    /// through Taffy; a parent that should (an auto-sized scroll area)
    /// measures it itself. Call before the parent creates its layout.
    pub fn set_layout_boundary(&self, boundary: crate::layout::LayoutBoundary) {
        Runtime::with(|rt| {
            if let Some(node) = rt.nodes.borrow_mut().get_mut(self.id) {
                node.layout_boundary = Some(boundary);
            }
        });
    }

    /// The node's absolute logical-pixel bounds, published by layout preparation.
    /// `None` for disposed nodes and nodes without layout.
    pub fn rect(&self) -> Option<ReadSignal<Rect>> {
        Runtime::try_with(|rt| {
            rt.nodes
                .borrow()
                .get(self.id)
                .map(|node| *node.layout.rect)
                .filter(|rect| !rect.is_null())
        })
        .ok()
        .flatten()
    }

    /// The node's resolved font size in logical pixels, after layout preparation.
    pub fn font_size(&self) -> Option<f32> {
        Runtime::try_with(|rt| {
            rt.nodes
                .borrow()
                .get(self.id)
                .and_then(|node| node.computed_font_size.try_get_untracked())
        })
        .ok()
        .flatten()
    }

    pub fn layout_id(&self) -> Option<taffy::NodeId> {
        Runtime::with(|rt| rt.node(self.id).layout_id)
    }

    pub fn children(&self) -> Children {
        Runtime::with(|rt| *rt.node(self.id).children)
    }

    /// Whether `other` is this node or one of its descendants (untracked).
    pub fn contains(&self, other: NodeRef) -> bool {
        if *self == other {
            return true;
        }
        let children = Runtime::try_with(|rt| {
            rt.nodes
                .borrow()
                .get(self.id)
                .map(|node| *node.children)
                .filter(|children| !children.is_null())
        })
        .ok()
        .flatten();
        children.is_some_and(|children| {
            children
                .get_clone_untracked()
                .iter()
                .any(|child| child.contains(other))
        })
    }
}
