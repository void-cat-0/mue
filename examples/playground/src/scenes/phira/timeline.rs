//! Phira's timeline: a compact history (review votes, versions) in the
//! scene's type scale. Each entry is a small tinted dot with its icon on a
//! hairline, a title, a muted date, and an optional body under them; or,
//! [`inline`](TimelineBuilder::inline), the title and the date on one line.
//!
//! The builders mirror mue-components' `timeline` and `timeline_item`, so
//! a screen switches by importing these instead.
use super::{ink, label};
use mue_components::{system::Palette, *};
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Style, Styleable},
};
use std::rc::Rc;

/// One entry of a [`timeline`].
pub struct TimelineItem {
    title: Prop<Rc<str>>,
    description: Option<Prop<Rc<str>>>,
    indicator: Option<Node>,
    palette: Palette,
    body: Option<Node>,
}

pub fn timeline_item(title: impl Into<Prop<Rc<str>>>) -> TimelineItem {
    TimelineItem { title: title.into(), description: None, indicator: None, palette: Palette::Gray, body: None }
}

impl TimelineItem {
    pub fn description(mut self, text: impl Into<Prop<Rc<str>>>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// The icon in the dot.
    pub fn indicator(mut self, icon: impl IntoNode) -> Self {
        self.indicator = Some(icon.into_node());
        self
    }

    pub fn palette(mut self, palette: Palette) -> Self {
        self.palette = palette;
        self
    }

    pub fn body(mut self, body: impl IntoNode) -> Self {
        self.body = Some(body.into_node());
        self
    }
}

/// Builder returned by [`timeline`].
pub struct TimelineBuilder {
    items: Vec<TimelineItem>,
    inline: bool,
    style: Style,
}

pub fn timeline() -> TimelineBuilder {
    TimelineBuilder { items: Vec::new(), inline: false, style: Style::new() }
}

impl TimelineBuilder {
    /// Kept for the mue-components API; the dots take their entry's color.
    pub fn palette(self, _palette: Palette) -> Self {
        self
    }

    /// Kept for the mue-components API; the line is a hairline of ink.
    pub fn line_color(self, _brush: impl Into<Prop<Brush>>) -> Self {
        self
    }

    /// Each entry's title and date on one line, the date at its end.
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    pub fn item(mut self, item: TimelineItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = TimelineItem>) -> Self {
        self.items.extend(items);
        self
    }
}

impl Styleable for TimelineBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl IntoNode for TimelineBuilder {
    fn into_node(self) -> Node {
        let count = self.items.len();
        let inline = self.inline;
        let rows = self
            .items
            .into_iter()
            .enumerate()
            .map(|(k, item)| {
                let color = if item.palette == Palette::Gray { Color::new(0.75, 0.78, 0.84, 1.) } else { item.palette.shade(300) };
                let dot = flexbox()
                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; width: 20px; height: 20px; })
                    .background(Brush::Solid(Color { a: 0.18, ..color }))
                    .style(style! { color: {Brush::Solid(color)}; font-size: 10px; })
                    .children(item.indicator.unwrap_or_else(|| flexbox().into_node()));
                // The hairline down to the next entry.
                let rail = flexbox()
                    .style(style! { flex: 1; margin-top: 2px; width: 1px; })
                    .background(if k + 1 < count { ink(0.12) } else { ink(0.) });
                let mut text: Vec<Node> = if inline {
                    let title = label(item.title, 19.).color(ink(0.92)).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; });
                    let date = item.description.map(|description| label(description, 16.).color(ink(0.5)).style(style! { flex-shrink: 0; }).into_node());
                    vec![flexbox().style(style! { flex-direction: row; align-items: center; gap: 9px; }).children((title, date.unwrap_or_else(|| flexbox().into_node()))).into_node()]
                } else {
                    let mut text = vec![label(item.title, 19.).color(ink(0.92)).text_wrap(true).into_node()];
                    if let Some(description) = item.description {
                        text.push(label(description, 16.).color(ink(0.5)).into_node());
                    }
                    text
                };
                if let Some(body) = item.body {
                    text.push(flexbox().style(style! { margin-top: 3px; flex-direction: column; }).children(body).into_node());
                }
                flexbox()
                    .style(style! { flex-direction: row; gap: 9px; })
                    .children((
                        flexbox().style(style! { flex-direction: column; align-items: center; flex-shrink: 0; width: 20px; }).children((dot, rail)),
                        flexbox()
                            .style(style! { flex-direction: column; flex: 1; min-width: 0px; })
                            .style(style! { gap: 1px; padding-top: {if inline { 0. } else { 2. }}; padding-bottom: {if inline { 9. } else { 11. }}; })
                            .children(text),
                    ))
                    .into_node()
            })
            .collect::<Vec<_>>();
        // The caller's style (mue's timeline took a text color) is not
        // needed: entries take the scene's ink.
        let _ = self.style;
        flexbox().style(style! { flex-direction: column; width: 100%; }).children(rows).into_node()
    }
}
