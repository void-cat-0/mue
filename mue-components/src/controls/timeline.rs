//! Events in order: [`timeline`]. Each item has an indicator on a connector
//! line, a title, an optional description, and any content under them.
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_components::system::Palette;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let _history = timeline()
//!     .item(timeline_item("Order placed").description("Mar 3, 9:12"))
//!     .item(
//!         timeline_item("Shipped")
//!             .description("Mar 4, 16:40")
//!             .indicator(icon_named("check"))
//!             .palette(Palette::Green),
//!     )
//!     .item(timeline_item("Delivered").description("Expected Mar 6"));
//! # });
//! ```

use std::rc::Rc;

use mue_core::prelude::*;
use mue_macroquad::{
    node::{BuildNode, ChildrenPlan, IntoChildren, IntoNode, Node, NodeContext, flexbox, text},
    paint::shader::Brush,
    style::{FontSize, Size, Style, Styleable, StyleableExt},
};

use crate::style;
use crate::system::{self, ControlSize, Palette};

/// How an item's indicator is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimelineVariant {
    /// A filled accent circle with its content in the accent's text color.
    Solid,
    /// A tinted circle with accent-colored content.
    #[default]
    Subtle,
    /// A ring in the accent color on the background.
    Outline,
    /// The content alone, without a circle.
    Plain,
}

impl PropValue for TimelineVariant {}

/// One event of a [`timeline`].
pub struct TimelineItem {
    title: Prop<Rc<str>>,
    description: Option<Prop<Rc<str>>>,
    /// Built inside the indicator, so it takes the indicator's color.
    indicator: Option<Box<dyn FnOnce() -> Node>>,
    palette: Option<Palette>,
    variant: Option<TimelineVariant>,
    body: Option<Box<dyn FnOnce() -> Node>>,
}

/// An event titled `title`.
pub fn timeline_item(title: impl Into<Prop<Rc<str>>>) -> TimelineItem {
    TimelineItem {
        title: title.into(),
        description: None,
        indicator: None,
        palette: None,
        variant: None,
        body: None,
    }
}

impl TimelineItem {
    /// A muted line under the title, such as when it happened.
    pub fn description(mut self, description: impl Into<Prop<Rc<str>>>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// What the indicator shows: an icon, a number, an avatar. Without one it
    /// is a small dot.
    pub fn indicator(mut self, indicator: impl IntoNode + 'static) -> Self {
        self.indicator = Some(Box::new(move || indicator.into_node()));
        self
    }

    /// The indicator's color, over the timeline's.
    pub fn palette(mut self, palette: Palette) -> Self {
        self.palette = Some(palette);
        self
    }

    /// The indicator's variant, over the timeline's.
    pub fn variant(mut self, variant: TimelineVariant) -> Self {
        self.variant = Some(variant);
        self
    }

    /// Content under the title and description: a card, a quote, buttons.
    pub fn body(mut self, body: impl IntoNode + 'static) -> Self {
        self.body = Some(Box::new(move || body.into_node()));
        self
    }
}

/// Builder returned by [`timeline`].
pub struct TimelineBuilder {
    items: Vec<TimelineItem>,
    size: ControlSize,
    variant: TimelineVariant,
    palette: Palette,
    line: Option<Prop<Brush>>,
    style: Style,
}

/// An empty timeline; add events with [`TimelineBuilder::item`].
pub fn timeline() -> TimelineBuilder {
    TimelineBuilder {
        items: Vec::new(),
        size: ControlSize::Md,
        variant: TimelineVariant::default(),
        palette: Palette::Gray,
        line: None,
        style: Style::new(),
    }
}

impl TimelineBuilder {
    /// Add one event at the end.
    pub fn item(mut self, item: TimelineItem) -> Self {
        self.items.push(item);
        self
    }

    /// Add events at the end, in order.
    pub fn items(mut self, items: impl IntoIterator<Item = TimelineItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// Indicator and text size (Md by default).
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// How the indicators are drawn (`Subtle` by default).
    pub fn variant(mut self, variant: TimelineVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The indicators' color (Gray by default).
    pub fn palette(mut self, palette: Palette) -> Self {
        self.palette = palette;
        self
    }

    /// The connector's color (the border color by default).
    pub fn line_color(mut self, brush: impl Into<Prop<Brush>>) -> Self {
        self.line = Some(brush.into());
        self
    }
}

impl Styleable for TimelineBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// Indicator diameter, title size, and gap in `rem`.
fn metrics(size: ControlSize) -> (f32, f32, f32) {
    match size {
        ControlSize::Xs | ControlSize::Sm => (1.25, 0.875, 0.75),
        ControlSize::Md => (1.5, 0.875, 1.),
        ControlSize::Lg => (2., 1., 1.25),
    }
}

fn indicator(
    content: Option<Box<dyn FnOnce() -> Node>>,
    variant: TimelineVariant,
    palette: Palette,
    side: f32,
) -> Node {
    let solid = system::accent(palette);
    let tint = system::mode(palette.alpha(500, 0.16), palette.alpha(300, 0.2));
    let accent_text = system::mode(palette.shade(700), palette.shade(200));
    let mut circle = flexbox()
        .style(style! { align-items: center; justify-content: center; flex-shrink: 0; border-radius: 999px; overflow: hidden; })
        .width(Size::Rem(side))
        .height(Size::Rem(side))
        .font_size(FontSize::Rem(side * 0.55));
    circle = match variant {
        TimelineVariant::Solid => circle.background(solid).color(system::on_accent(palette)),
        TimelineVariant::Subtle => circle.background(tint).color(accent_text),
        TimelineVariant::Outline => circle
            .background(system::bg())
            .style(style! { border-width: 2px; })
            .border_color(solid)
            .color(accent_text),
        TimelineVariant::Plain => circle.color(accent_text),
    };
    // Built when the circle mounts its children, so an icon takes the
    // circle's color.
    let content: Box<dyn FnOnce() -> Node> = content.unwrap_or_else(|| Box::new(move || {
        // A dot in the accent color.
        flexbox()
            .style(style! { border-radius: 999px; })
            .width(Size::Rem(side * 0.33))
            .height(Size::Rem(side * 0.33))
            .background(match variant {
                TimelineVariant::Solid => system::on_accent(palette),
                _ => system::accent(palette),
            })
            .into_node()
    }));
    circle
        .children(ChildrenPlan::new(move || content().into_children()))
        .into_node()
}

impl BuildNode for TimelineBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            items,
            size,
            variant,
            palette,
            line,
            style,
        } = self;
        let (side, title_size, gap) = metrics(size);
        let line = line.unwrap_or_else(system::border);
        let count = items.len();
        let rows = items
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let last = index + 1 == count;
                let marker = indicator(
                    item.indicator,
                    item.variant.unwrap_or(variant),
                    item.palette.unwrap_or(palette),
                    side,
                );
                let connector = flexbox()
                    .style(style! { flex: 1; width: 2px; margin-top: 0.25rem; border-radius: 1px; })
                    .background(if last { Prop::Static(Brush::Solid(mue_macroquad::paint::color::Color::TRANSPARENT)) } else { line.clone() });
                let mut content: Vec<Node> = vec![
                    text(item.title)
                        .font_size(FontSize::Rem(title_size))
                        .line_height(Size::Rem(side))
                        .font_weight(cosmic_text::Weight::MEDIUM)
                        .into_node(),
                ];
                if let Some(description) = item.description {
                    content.push(
                        text(description)
                            .font_size(FontSize::Rem(title_size * 0.9))
                            .line_height(Size::Rem(title_size * 1.35))
                            .style(style! { opacity: 0.65; })
                            .into_node(),
                    );
                }
                if let Some(body) = item.body {
                    content.push(
                        flexbox()
                            .style(style! { flex-direction: column; margin-top: 0.5rem; })
                            .children(ChildrenPlan::new(move || body().into_children()))
                            .into_node(),
                    );
                }
                flexbox()
                    .style(style! { flex-direction: row; align-items: stretch; })
                    .gap(Size::Rem(gap * 0.75))
                    .children((
                        flexbox()
                            .style(style! { flex-direction: column; align-items: center; flex-shrink: 0; })
                            .children((marker, connector)),
                        flexbox()
                            .style(style! { flex-direction: column; flex: 1; min-width: 0px; })
                            .padding_bottom(Size::Rem(if last { 0. } else { gap * 1.25 }))
                            .children(content),
                    ))
                    .into_node()
            })
            .collect::<Vec<_>>();
        flexbox()
            .flex_column()
            .color(system::fg())
            .style(style)
            .children(rows)
            .build(ctx)
    }
}
