//! Free-form keywords edited in place: [`tags_input`], modeled on Chakra UI's
//! `TagsInput`.
//!
//! The chosen tags sit in a wrapping row inside the field, each with a close
//! button, followed by the text being typed. Enter or a comma adds the text
//! as a tag (pasting `a, b, c` adds three); Backspace in the empty field
//! removes the last tag. Duplicates are ignored without regard to case, and
//! [`max`](TagsInputBuilder::max) stops adding at a count. Optional
//! [`suggestions`](TagsInputBuilder::suggestions) appear under the field,
//! narrowed by what is typed, and add themselves when activated.
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_core::prelude::*;
//! use std::rc::Rc;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let tags = signal(vec![Rc::<str>::from("piano")]);
//! let _field = tags_input(tags)
//!     .placeholder("Add a tag")
//!     .suggestions(["piano", "rock", "vocal"])
//!     .max(8)
//!     .into_node();
//! # });
//! ```

use std::rc::Rc;

use taffy::FlexWrap;

use mue_core::prelude::*;
use mue_macroquad::{
    input::cursor::Cursor,
    input::keyboard::KeyCode,
    node::{BuildNode, IntoNode, Node, NodeContext, flexbox, map_keyed},
    style::{Size, Style, Styleable, StyleableExt},
};

use crate::{
    controls::{
        badge::BadgeVariant,
        input::{InputVariant, input},
        tag::tag,
    },
    system::{self, ControlSize, Palette},
};

/// Builder returned by [`tags_input`].
pub struct TagsInputBuilder {
    model: Signal<Vec<Rc<str>>>,
    placeholder: Prop<Rc<str>>,
    suggestions: Prop<Rc<[Rc<str>]>>,
    max: Option<usize>,
    palette: Palette,
    size: ControlSize,
    disabled: Prop<bool>,
    style: Style,
}

/// A field editing the tags in `model`, medium size, gray tags.
pub fn tags_input(model: Signal<Vec<Rc<str>>>) -> TagsInputBuilder {
    TagsInputBuilder {
        model,
        placeholder: Prop::Static(Rc::from("")),
        suggestions: Prop::Static(Rc::from([])),
        max: None,
        palette: Palette::Gray,
        size: ControlSize::Md,
        disabled: Prop::Static(false),
        style: Style::new(),
    }
}

impl TagsInputBuilder {
    /// Shown while nothing is typed.
    pub fn placeholder(mut self, text: impl Into<Prop<Rc<str>>>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Tags offered under the field; chosen ones are left out.
    pub fn suggestions<S: Into<Rc<str>>>(mut self, suggestions: impl IntoIterator<Item = S>) -> Self {
        self.suggestions = Prop::Static(suggestions.into_iter().map(Into::into).collect());
        self
    }

    /// Stop adding once there are `max` tags.
    pub fn max(mut self, max: usize) -> Self {
        self.max = Some(max);
        self
    }

    /// The color of the chosen tags.
    pub fn palette(mut self, palette: Palette) -> Self {
        self.palette = palette;
        self
    }

    /// Small, medium, or large, like [`input`](crate::controls::input).
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Dim the field and ignore edits.
    pub fn disabled(mut self, disabled: impl Into<Prop<bool>>) -> Self {
        self.disabled = disabled.into();
        self
    }
}

impl Styleable for TagsInputBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// Add each comma-separated part of `typed` that is new, up to `max`.
fn add(model: Signal<Vec<Rc<str>>>, typed: &str, max: Option<usize>) {
    model.update(|tags| {
        for part in typed.split(',').map(str::trim).filter(|part| !part.is_empty()) {
            if max.is_some_and(|max| tags.len() >= max) {
                break;
            }
            if !tags.iter().any(|tag| tag.eq_ignore_ascii_case(part) || **tag == *part) {
                tags.push(Rc::from(part));
            }
        }
    });
}

impl BuildNode for TagsInputBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            model,
            placeholder,
            suggestions,
            max,
            palette,
            size,
            disabled,
            style,
        } = self;
        let draft = signal(String::new());
        let list = model.map(|tags| Rc::<[Rc<str>]>::from(tags.as_slice()));
        let tag_size = match size {
            ControlSize::Lg => ControlSize::Md,
            _ => ControlSize::Sm,
        };
        let chosen = map_keyed(
            list,
            |tag: &Rc<str>| tag.clone(),
            move |label: &Rc<str>| {
                let label = label.clone();
                let remove = label.clone();
                tag(label)
                    .palette(palette)
                    .size(tag_size)
                    .disabled(disabled)
                    .radius(Size::Px(999.))
                    .on_close(move || model.update(|tags| tags.retain(|tag| *tag != remove)))
                    .into_node()
            },
        );
        let field = input()
            .model(draft)
            .variant(InputVariant::Unstyled)
            .size(size)
            .placeholder(placeholder)
            .disabled(disabled)
            .on_change(move |text| {
                // A comma ends a tag: typed, or anywhere in pasted text.
                if text.contains(',') {
                    add(model, text, max);
                    draft.set(String::new());
                }
            })
            .on_submit(move |_| {
                add(model, &draft.get_clone_untracked(), max);
                draft.set(String::new());
            })
            // Runs before the field's own key handling, so the draft still
            // holds the text from before this key.
            .on_key_down(move |event| {
                if event.key == KeyCode::Backspace && draft.get_clone_untracked().is_empty() {
                    model.update(|tags| {
                        tags.pop();
                    });
                }
            })
            .flex_grow(1.)
            .min_width(Size::Rem(4.));
        let offered = computed(move |_| {
            let typed = draft.get_clone().trim().to_lowercase();
            let tags = model.get_clone();
            suggestions
                .get_clone()
                .iter()
                .filter(|s| !tags.iter().any(|tag| tag.eq_ignore_ascii_case(s)))
                .filter(|s| typed.is_empty() || s.to_lowercase().contains(&typed))
                .cloned()
                .collect::<Rc<[Rc<str>]>>()
        });
        let offers = map_keyed(
            offered,
            |s: &Rc<str>| s.clone(),
            move |s: &Rc<str>| {
                let label = s.clone();
                flexbox()
                    .cursor(Cursor::Pointer)
                    .focusable(true)
                    .focus_ring(2., system::focus_ring(), 1.)
                    .radius(Size::Px(999.))
                    .on_activate(move || {
                        add(model, &label, max);
                        draft.set(String::new());
                    })
                    .children(
                        // Quieter than the chosen tags: a faint pill.
                        tag(Rc::<str>::from(format!("+ {s}")))
                            .variant(BadgeVariant::Subtle)
                            .palette(Palette::Gray)
                            .size(tag_size)
                            .radius(Size::Px(999.))
                            .opacity(0.8),
                    )
                    .into_node()
            },
        );
        let height = size.height();
        flexbox()
            .flex_column()
            .gap(Size::Rem(0.5))
            .opacity(disabled.map(|disabled| if disabled { 0.4 } else { 1. }))
            .children((
                flexbox()
                    .flex_row()
                    .flex_wrap(FlexWrap::Wrap)
                    .items_center()
                    .gap(Size::Rem(0.375))
                    .min_height(height)
                    .padding_x(Size::Rem(0.375))
                    .padding_y(Size::Rem(0.3125))
                    .radius(size.radius())
                    .border((Size::Px(1.),))
                    .border_color(system::border())
                    .children((chosen, field))
                    .style(style),
                flexbox()
                    .flex_row()
                    .flex_wrap(FlexWrap::Wrap)
                    .gap(Size::Rem(0.375))
                    .color(system::fg_muted())
                    .children(offers),
            ))
            .build(ctx)
    }
}
