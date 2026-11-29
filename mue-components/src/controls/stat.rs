//! A figure with a label: [`stat`], like Chakra UI's `Stat`.
//!
//! ```
//! use mue_components::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let _sales = stat("Sales", "£ 340.20")
//!     .help("Feb 12 – Feb 28")
//!     .change(StatChange::Increase, "23.4%");
//! # });
//! ```

use std::rc::Rc;

use mue_core::prelude::*;
use mue_macroquad::{
    layout::use_layout,
    math::vec2,
    node::{BuildNode, IntoNode, Node, NodeContext, flexbox, text},
    paint::{
        path::{FillRule, PathData},
        shader::Brush,
        use_paint,
    },
    style::{FontSize, Size, Style, Styleable, StyleableExt},
};

use crate::system::{self, Palette};

/// Direction of a [`stat`]'s change: a green arrow up or a red arrow down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatChange {
    Increase,
    Decrease,
}

impl PropValue for StatChange {}

/// Builder returned by [`stat`].
pub struct StatBuilder {
    label: Prop<Rc<str>>,
    value: Prop<Rc<str>>,
    help: Option<Prop<Rc<str>>>,
    change: Option<(Prop<StatChange>, Prop<Rc<str>>)>,
    style: Style,
}

/// A labeled figure: a small muted `label` over a large `value`.
pub fn stat(label: impl Into<Prop<Rc<str>>>, value: impl Into<Prop<Rc<str>>>) -> StatBuilder {
    StatBuilder {
        label: label.into(),
        value: value.into(),
        help: None,
        change: None,
        style: Style::new(),
    }
}

impl StatBuilder {
    /// A muted line under the value.
    pub fn help(mut self, help: impl Into<Prop<Rc<str>>>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// An arrow and an amount under the value (before the help text).
    pub fn change(
        mut self,
        direction: impl Into<Prop<StatChange>>,
        amount: impl Into<Prop<Rc<str>>>,
    ) -> Self {
        self.change = Some((direction.into(), amount.into()));
        self
    }
}

impl Styleable for StatBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// A filled triangle pointing up or down, in `color`.
struct Arrow {
    direction: Prop<StatChange>,
    color: Prop<Brush>,
    style: Style,
}

impl Styleable for Arrow {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for Arrow {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self { direction, color, style } = self;
        ctx.push_style(style);
        ctx.finish(Style::new(), move |style| {
            let rect = use_layout(style).rect;
            let paint = use_paint(style);
            style.on_render.append(move |_| {
                let rect = rect.get_untracked();
                let d = rect.w.min(rect.h);
                if d <= 0. {
                    return;
                }
                let c = rect.center();
                let flip = if direction.get_untracked() == StatChange::Increase { 1. } else { -1. };
                let path = PathData::polygon([
                    c + vec2(0., -0.3 * d * flip),
                    c + vec2(0.35 * d, 0.25 * d * flip),
                    c + vec2(-0.35 * d, 0.25 * d * flip),
                ]);
                let brush = color.get_clone_untracked();
                paint.draw(|p| p.fill(&path, FillRule::NonZero, brush.shader(rect)));
            });
        })
    }
}

impl BuildNode for StatBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            label,
            value,
            help,
            change,
            style,
        } = self;
        let muted = |content: Prop<Rc<str>>| {
            text(content)
                .font_size(system::font_size::SM)
                .line_height(Size::Rem(1.25))
                .color(system::fg_muted())
        };
        let mut children: Vec<Node> = vec![
            muted(label).font_weight(cosmic_text::Weight::MEDIUM).into_node(),
            text(value)
                .font_size(FontSize::Rem(1.5))
                .line_height(Size::Rem(2.))
                .font_weight(cosmic_text::Weight::SEMIBOLD)
                .color(system::fg())
                .into_node(),
        ];
        let mut line: Vec<Node> = Vec::new();
        if let Some((direction, amount)) = change {
            let color: Prop<Brush> = {
                let up = system::accent(Palette::Green);
                let down = system::accent(Palette::Red);
                computed(move |_| {
                    if direction.get() == StatChange::Increase {
                        up.get_clone()
                    } else {
                        down.get_clone()
                    }
                })
                .into()
            };
            line.push(
                Arrow {
                    direction,
                    color,
                    style: Style::new(),
                }
                .width(Size::Rem(0.875))
                .height(Size::Rem(0.875))
                .flex_shrink(0.)
                .into_node(),
            );
            line.push(muted(amount).into_node());
        }
        if let Some(help) = help {
            line.push(muted(help).into_node());
        }
        if !line.is_empty() {
            children.push(
                flexbox()
                    .flex_row()
                    .items_center()
                    .gap(Size::Rem(0.25))
                    .children(line)
                    .into_node(),
            );
        }
        flexbox()
            .flex_column()
            .flex_grow(1.)
            .style(style)
            .children(children)
            .build(ctx)
    }
}
