//! A panel that slides in from a window edge: [`drawer`].
//!
//! It is a modal [`overlay_host`](crate::overlay_host) whose content is a
//! full-height (or full-width) panel at one edge: the backdrop fades in while
//! the panel slides in from outside the window, focus moves into it and
//! stays there, and a backdrop tap, Escape, or back closes it when it is
//! dismissible.
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_core::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let open = signal(false);
//! let _menu = drawer(open, text("Navigation"))
//!     .placement(DrawerPlacement::Left)
//!     .on_dismiss(move || open.set(false));
//! # });
//! ```

use mue_core::prelude::*;
use mue_macroquad::{
    motion::transition::Transition,
    node::{BuildNode, IntoNode, Node, NodeContext, flexbox},
    style::{BoxShadows, Size, Style, Styleable, StyleableExt},
};

use crate::{
    motion::presence::PresenceAnimation,
    overlay::overlay_host::overlay_host,
    system,
};

/// The window edge a [`drawer`] slides in from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawerPlacement {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

/// Builder returned by [`drawer`].
pub struct DrawerBuilder {
    open: Prop<bool>,
    content: Node,
    placement: DrawerPlacement,
    size: f32,
    dismissible: bool,
    on_dismiss: Option<Box<dyn FnMut()>>,
    style: Style,
}

/// A panel at a window edge, open while `open`, holding `content`. Builder
/// styles apply to the panel.
pub fn drawer(open: impl Into<Prop<bool>>, content: impl IntoNode + 'static) -> DrawerBuilder {
    DrawerBuilder {
        open: open.into(),
        content: content.into_node(),
        placement: DrawerPlacement::Right,
        size: 20.,
        dismissible: true,
        on_dismiss: None,
        style: Style::new(),
    }
}

impl DrawerBuilder {
    /// The edge it slides in from (right by default).
    pub fn placement(mut self, placement: DrawerPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Width (left, right) or height (top, bottom) in `rem`, at most the
    /// window's (20 by default).
    pub fn size(mut self, rem: f32) -> Self {
        self.size = rem;
        self
    }

    /// Close on a backdrop tap, Escape, or back (on by default); the
    /// action passed to [`on_dismiss`](Self::on_dismiss) does the closing.
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// Called when the user dismisses the drawer; close it here.
    pub fn on_dismiss(mut self, action: impl FnMut() + 'static) -> Self {
        self.on_dismiss = Some(Box::new(action));
        self
    }
}

impl Styleable for DrawerBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for DrawerBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            open,
            content,
            placement,
            size,
            dismissible,
            on_dismiss,
            style,
        } = self;
        // Slide in from one whole panel size outside the window edge.
        let (offset, horizontal) = match placement {
            DrawerPlacement::Left => ((Size::Percent(-100.), Size::Px(0.)), true),
            DrawerPlacement::Right => ((Size::Percent(100.), Size::Px(0.)), true),
            DrawerPlacement::Top => ((Size::Px(0.), Size::Percent(-100.)), false),
            DrawerPlacement::Bottom => ((Size::Px(0.), Size::Percent(100.)), false),
        };
        let mut panel = flexbox()
            .flex_column()
            .gap(Size::Rem(0.75))
            .padding((Size::Rem(1.5),))
            .background(system::bg_panel())
            .color(system::fg())
            .font_size(system::font_size::MD)
            .box_shadow(BoxShadows::elevation(12.));
        panel = if horizontal {
            panel.width(Size::Rem(size)).max_width(Size::Vw(100.)).height(Size::Vh(100.))
        } else {
            panel.height(Size::Rem(size)).max_height(Size::Vh(100.)).width(Size::Vw(100.))
        };
        let panel = panel.style(style).children(content);
        let mut host = overlay_host(open, panel)
            .dismissible(dismissible)
            .content_animation(PresenceAnimation::none().slide_by(offset.0, offset.1))
            .transition(Transition::ease_out(0.3));
        if let Some(action) = on_dismiss {
            host = host.on_dismiss(action);
        }
        // Move the content from the center to its edge.
        host = match placement {
            DrawerPlacement::Left => host.justify_start(),
            DrawerPlacement::Right => host.justify_end(),
            DrawerPlacement::Top => host.items_start(),
            DrawerPlacement::Bottom => host.items_end(),
        };
        host.build(ctx)
    }
}
