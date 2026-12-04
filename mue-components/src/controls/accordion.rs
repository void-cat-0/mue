//! Collapsible sections: [`accordion`] and its [`accordion_item`]s, modeled
//! on Chakra UI's Accordion.
//!
//! Each item has a header button with its title and a chevron, and a panel
//! (the item's children) that expands and collapses smoothly; whatever sits
//! below glides along. By default one item is open at a time; with
//! [`allow_multiple`](AccordionBuilder::allow_multiple) each toggles on its
//! own. Headers are focusable and open with Enter or Space.
//!
//! ```
//! use mue_components::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let _faq = accordion().default_open([0]).children((
//!     accordion_item("What is mue?").children(text("A UI library for macroquad.")),
//!     accordion_item("Does it run on phones?").children(text("Android and iOS.")),
//! ));
//! # });
//! ```

use std::{cell::Cell, rc::Rc};

use mue_core::prelude::*;
use mue_macroquad::{
    input::cursor::Cursor,
    motion::transition::Transition,
    node::{BuildNode, IntoNode, Node, NodeContext, flexbox, text},
    paint::{color::Color, shader::Brush},
    style::{Size, Style, Styleable, StyleableExt, Transform, TransformOp},
};

use crate::{
    controls::menu::chevron,
    motion::presence::{PresenceAnimation, presence},
    state::{provide_part, use_part},
    system,
};

#[derive(Clone)]
struct AccordionContext {
    /// Indexes of the open items.
    open: Signal<Vec<usize>>,
    allow_multiple: bool,
    /// Items built so far: the next item's index.
    count: Rc<Cell<usize>>,
}

/// Builder returned by [`accordion`].
pub struct AccordionBuilder {
    open: Option<Signal<Vec<usize>>>,
    default_open: Vec<usize>,
    allow_multiple: bool,
    style: Style,
}

/// A stack of collapsible [`accordion_item`]s, passed with `.children(..)`.
/// Builder styles apply to the stack.
pub fn accordion() -> AccordionBuilder {
    AccordionBuilder {
        open: None,
        default_open: Vec::new(),
        allow_multiple: false,
        style: Style::new(),
    }
}

impl AccordionBuilder {
    /// Let several items be open at once (one at a time by default).
    pub fn allow_multiple(mut self, allow: bool) -> Self {
        self.allow_multiple = allow;
        self
    }

    /// Items open at first, by position (none by default).
    pub fn default_open(mut self, items: impl IntoIterator<Item = usize>) -> Self {
        self.default_open = items.into_iter().collect();
        self
    }

    /// Bind the open items (positions) to a signal, to read or set them.
    pub fn open(mut self, open: Signal<Vec<usize>>) -> Self {
        self.open = Some(open);
        self
    }
}

impl Styleable for AccordionBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for AccordionBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let open = self.open.unwrap_or_else(|| signal(self.default_open));
        provide_part(AccordionContext {
            open,
            allow_multiple: self.allow_multiple,
            count: Rc::default(),
        });
        flexbox()
            .flex_column()
            .width(Size::Percent(100.))
            .border_bottom(Size::Px(1.))
            .border_color(system::border())
            .style(self.style)
            .build(ctx)
    }
}

/// Builder returned by [`accordion_item`].
pub struct AccordionItemBuilder {
    title: Prop<Rc<str>>,
    disabled: Prop<bool>,
    style: Style,
}

/// One section of an [`accordion`]: a header with `title`, and a panel
/// holding the item's children. Builder styles apply to the panel.
///
/// # Panics
///
/// When built outside [`accordion`].
pub fn accordion_item(title: impl Into<Prop<Rc<str>>>) -> AccordionItemBuilder {
    AccordionItemBuilder {
        title: title.into(),
        disabled: Prop::Static(false),
        style: Style::new(),
    }
}

impl AccordionItemBuilder {
    /// Dim the header and ignore presses.
    pub fn disabled(mut self, disabled: impl Into<Prop<bool>>) -> Self {
        self.disabled = disabled.into();
        self
    }
}

impl Styleable for AccordionItemBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for AccordionItemBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            title,
            disabled,
            style,
        } = self;
        let accordion: AccordionContext = use_part("accordion_item", "accordion");
        let index = accordion.count.get();
        accordion.count.set(index + 1);
        let open_items = accordion.open;
        let open = open_items.map(move |items| items.contains(&index));
        let allow_multiple = accordion.allow_multiple;
        let toggle = move || {
            if disabled.get_untracked() {
                return;
            }
            open_items.update(|items| {
                if let Some(at) = items.iter().position(|&item| item == index) {
                    items.remove(at);
                } else {
                    if !allow_multiple {
                        items.clear();
                    }
                    items.push(index);
                }
            });
        };
        let hover = system::mode(system::black_alpha(0.04), system::white_alpha(0.06));
        let header = flexbox()
            .flex_row()
            .items_center()
            .width(Size::Percent(100.))
            .padding_x(Size::Rem(1.))
            .padding_y(Size::Rem(0.5))
            .gap(Size::Rem(0.5))
            .min_height(Size::Rem(2.5))
            .focusable(disabled.map(|disabled| !disabled))
            .focus_ring(2., system::focus_ring(), -2.)
            .cursor(disabled.map(|disabled| if disabled { Cursor::NotAllowed } else { Cursor::Pointer }))
            .opacity(disabled.map(|disabled| if disabled { 0.4 } else { 1. }))
            .with_hovered(move |view, hovered| {
                view.background(computed(move |_| {
                    if hovered.get() && !disabled.get() {
                        hover.get_clone()
                    } else {
                        Brush::Solid(Color::TRANSPARENT)
                    }
                }))
            })
            .transition(Transition::ease_out(0.15))
            .on_activate(toggle)
            .children((
                text(title)
                    .flex_grow(1.)
                    .font_size(system::font_size::MD)
                    .line_height(Size::Rem(1.5))
                    .font_weight(cosmic_text::Weight::MEDIUM)
                    .color(system::fg()),
                // Turns to point up while open.
                flexbox()
                    .width(Size::Rem(1.25))
                    .height(Size::Rem(1.25))
                    .flex_shrink(0.)
                    .transform(open.map(|open| {
                        Transform(vec![TransformOp::Rotate(if open { std::f32::consts::PI } else { 0. })])
                    }))
                    .transition(Transition::ease_out(0.2))
                    .color(system::fg_muted())
                    .children(chevron().width(Size::Percent(100.)).height(Size::Percent(100.))),
            ));
        let mut panel = Some(style);
        let body = presence(open, move || {
            flexbox()
                .flex_column()
                .width(Size::Percent(100.))
                .padding_x(Size::Rem(1.))
                .padding_top(Size::Rem(0.5))
                .padding_bottom(Size::Rem(1.25))
                .gap(Size::Rem(0.5))
                .font_size(system::font_size::MD)
                .color(system::fg())
                .style(panel.take().unwrap_or_default())
                .into_node()
        })
        .keep_mounted(true)
        .collapse(true)
        .animation(PresenceAnimation::fade())
        .transition(Transition::ease_out(0.2));
        flexbox()
            .flex_column()
            .width(Size::Percent(100.))
            .border_top(Size::Px(1.))
            .border_color(system::border())
            .children((header, body))
            .build(ctx)
    }
}
