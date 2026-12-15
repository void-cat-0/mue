use super::text::text;
use mue_core::{prelude::*, prop::PropValue};
use mue_macroquad::node::flexbox::flexbox;
use mue_macroquad::node::flexbox::use_container;
use mue_macroquad::node::{Node, NodeContext};
use mue_macroquad::{
    node::{IntoChildren, IntoNode, KeyedItem, NodeRef, map_keyed_prop},
    style::{Style, Styleable, StyleableExt},
};
use std::rc::Rc;

/// What marks each item of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListMarker {
    /// A bullet.
    #[default]
    Bullet,
    /// Numbers counting up from the given start, each followed by a period.
    Ordered(u64),
    /// No marker.
    None,
}
impl PropValue for ListMarker {}

impl ListMarker {
    pub(crate) fn label(self, index: usize) -> String {
        match self {
            Self::Bullet => "•".into(),
            Self::Ordered(start) => format!("{}.", start.saturating_add(index as u64)),
            Self::None => String::new(),
        }
    }
}

/// A vertical list of arbitrary child nodes, with bullets or ordered markers.
/// Marker typography comes from this node's font/color styles; content styles stay local.
#[mue_macros::node]
pub fn list(ctx: NodeContext, #[default] marker: ListMarker) -> Node {
    ctx.finish(Style::new().flex_column().gap(8.), move |style| {
        let source = mue_macroquad::node::take_children();
        let entries = computed(move |_| source.get_clone());
        let line_height = style.take_line_height();
        let font_family = style.take_font_family();
        let font_weight = style.take_font_weight();
        let color = style
            .declared_color()
            .or_else(mue_macroquad::inherit::inherited_foreground)
            .unwrap_or_else(|| style.take_color());
        let rows = map_keyed_prop(
            entries,
            |child: &NodeRef| *child,
            move |KeyedItem {
                      key: child, index, ..
                  }| {
                let children = computed(move |_| Rc::from([child])).owned();
                flexbox()
                    .gap(marker.map(|m| if m == ListMarker::None { 0. } else { 10. }))
                    .items_start()
                    .children((
                        text(computed(move |_| {
                            Rc::<str>::from(marker.get().label(index.get()))
                        }))
                        .line_height(line_height)
                        .font_family(font_family.clone())
                        .font_weight(font_weight)
                        .color(color.clone())
                        .flex_none(),
                        flexbox()
                            .flex_column()
                            .min_width(0.)
                            .flex_1()
                            .children(children),
                    ))
                    .into_node()
            },
        );
        mue_macroquad::node::set_children(rows.into_children());
        use_container(style);
    })
}

/// A column for one list item's content, including nested lists.
pub fn list_item() -> crate::StackBuilder {
    crate::stack()
}
