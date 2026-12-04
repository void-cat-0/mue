//! A keyboard key: [`kbd`], like Chakra UI's `Kbd`.
//!
//! ```
//! use mue_components::prelude::*;
//!
//! let _shortcut = hstack().children((kbd("Ctrl"), text("+"), kbd("K")));
//! ```

use std::rc::Rc;

use mue_core::prelude::*;
use mue_macroquad::{
    node::{BuildNode, Node, NodeContext, flexbox, text},
    style::{FontSize, Size, Style, Styleable, StyleableExt},
};

use crate::system::{self, Palette, white_alpha};

/// Builder returned by [`kbd`].
pub struct KbdBuilder {
    label: Prop<Rc<str>>,
    style: Style,
}

/// A key cap showing `label` in a bold monospace font at 0.8 of the
/// surrounding text size, with a thicker bottom border.
pub fn kbd(label: impl Into<Prop<Rc<str>>>) -> KbdBuilder {
    KbdBuilder {
        label: label.into(),
        style: Style::new(),
    }
}

impl Styleable for KbdBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for KbdBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self { label, style } = self;
        flexbox()
            .flex_shrink(0.)
            .items_center()
            .padding_x(Size::Rem(0.35))
            .radius(system::radius::MD)
            .border((Size::Px(1.),))
            .border_bottom(Size::Px(3.))
            .border_color(system::mode(Palette::Gray.shade(200), white_alpha(0.16)))
            .background(system::mode(Palette::Gray.shade(100), white_alpha(0.06)))
            .style(style)
            .children(
                text(label)
                    .font_size(FontSize::Em(0.8))
                    .line_height(Size::Rem(1.25))
                    .font_family(cosmic_text::FamilyOwned::Monospace)
                    .font_weight(cosmic_text::Weight::BOLD)
                    .color(system::fg())
                    .text_wrap(false),
            )
            .build(ctx)
    }
}
