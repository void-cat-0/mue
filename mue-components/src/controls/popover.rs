//! A panel anchored to a trigger: [`popover`], like Chakra UI's `Popover`.
//!
//! Pressing the trigger opens a floating panel next to it (with an optional
//! arrow pointing at it); pressing the trigger again, pressing outside the
//! panel, Escape, or back closes it. Unlike a [`tooltip`](crate::tooltip),
//! the panel is interactive: put buttons, fields, or links in it. It grows
//! out of the side facing the trigger and flips when it would leave the
//! window.
//!
//! ```
//! use mue_components::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let _info = popover(button("Details"))
//!     .has_arrow(true)
//!     .children((text("Shipping"), text("Arrives Tuesday.")));
//! # });
//! ```

use mue_core::prelude::*;
use mue_macroquad::{
    input::{back::use_back_handler, keyboard::KeyCode, pointer::use_pointer_down_observer},
    motion::transition::Transition,
    node::{BuildNode, ChildrenPlan, IntoChildren, IntoNode, Node, NodeContext, NodeHandle, flexbox},
    overlay::layer::{Layer, teleport},
    style::{BoxShadows, Size, Style, Styleable, StyleableExt},
};

use crate::{
    controls::tooltip::Bubble,
    motion::presence::{PresenceAnimation, presence},
    overlay::anchor::{Placement, anchored, floating_motion},
    system,
};

/// Builder returned by [`popover`].
pub struct PopoverBuilder {
    trigger: Node,
    open: Option<Signal<bool>>,
    placement: Prop<Placement>,
    has_arrow: bool,
    style: Style,
}

/// A panel anchored to `trigger`, holding the builder's children. Builder
/// styles apply to the panel (padded, 20 rem wide at most).
pub fn popover(trigger: impl IntoNode) -> PopoverBuilder {
    PopoverBuilder {
        trigger: trigger.into_node(),
        open: None,
        placement: Prop::Static(Placement::Bottom),
        has_arrow: false,
        style: Style::new(),
    }
}

impl PopoverBuilder {
    /// Bind the open state, to open or close it from code.
    pub fn open(mut self, open: Signal<bool>) -> Self {
        self.open = Some(open);
        self
    }

    /// The preferred side (below by default); it flips to stay visible.
    pub fn placement(mut self, placement: impl Into<Prop<Placement>>) -> Self {
        self.placement = placement.into();
        self
    }

    /// Draw an arrow pointing at the trigger.
    pub fn has_arrow(mut self, arrow: bool) -> Self {
        self.has_arrow = arrow;
        self
    }
}

impl Styleable for PopoverBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for PopoverBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            trigger,
            open,
            placement,
            has_arrow,
            style,
        } = self;
        let open = open.unwrap_or_else(|| signal(false));
        let anchor = NodeHandle::new();
        let panel = NodeHandle::new();
        use_back_handler(open, move || open.set(false));
        // A press on the trigger toggles; one outside both closes.
        use_pointer_down_observer(move |_, path| {
            let inside = |handle: NodeHandle| {
                handle
                    .get_untracked()
                    .is_some_and(|node| path.iter().any(|hit| node.contains(*hit)))
            };
            if inside(anchor) {
                open.update(|open| *open = !*open);
            } else if open.get_untracked() && !inside(panel) {
                open.set(false);
            }
        });
        // In `rem`: the panel, or its arrow's tip, sits 0.25 from the anchor.
        let arrow = has_arrow.then_some(0.75);
        let offset = 0.25 + arrow.map_or(0., |size| size * std::f32::consts::FRAC_1_SQRT_2);
        let mut style = Some(style);
        let layer = teleport(Layer::Popover, move || {
            let mut style = style.take();
            presence(open, move || {
                let style = style.take().unwrap_or_default();
                anchored(anchor)
                    .placement(placement)
                    .offset(Size::Rem(offset))
                    .children(ChildrenPlan::new(move || {
                        let (transform, origin) = floating_motion(0.95);
                        Bubble {
                            color: system::bg_panel(),
                            border: Some(system::border()),
                            arrow,
                            radius: 0.375,
                            style: Style::new(),
                        }
                        .node_handle(panel)
                        .transform_list(transform)
                        .transform_origin(origin)
                        .flex_column()
                        .gap(Size::Rem(0.5))
                        .padding((Size::Rem(0.75), Size::Rem(1.)))
                        .max_width(Size::Rem(20.))
                        .radius(system::radius::MD)
                        .box_shadow(BoxShadows::elevation(8.))
                        .font_size(system::font_size::MD)
                        .color(system::fg())
                        .focus_scope(mue_macroquad::input::focus::FocusScope::Contain)
                        .on_tap(|_| {})
                        .on_key_down(move |event| {
                            if event.key == KeyCode::Escape {
                                event.stop_propagation();
                                open.set(false);
                            }
                        })
                        .style(style)
                        .into_children()
                    }))
            })
            .keep_mounted(true)
            .animation(PresenceAnimation::fade())
            .transition(Transition::ease_out(0.15))
        });
        flexbox()
            .node_handle(anchor)
            .flex_row()
            .flex_shrink(0.)
            .children((trigger, layer))
            .build(ctx)
    }
}
