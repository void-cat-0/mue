//! Pick one value from a list: [`select`].
//!
//! The field shows the chosen option's label (or a placeholder) with a
//! chevron; pressing it opens a floating list under it with a check mark on
//! the current option. It is a [`menu`](crate::menu) underneath, so the
//! arrow keys, Home and End, Escape, and presses outside behave the same.
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_core::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let size = signal("m");
//! let _field = select([("Small", "s"), ("Medium", "m"), ("Large", "l")]).value(size);
//! # });
//! ```

use std::rc::Rc;

use mue_core::prelude::*;
use mue_macroquad::{
    layout::use_layout,
    math::vec2,
    node::{BuildNode, Node, NodeContext, flexbox},
    paint::{
        path::{PathData, StrokeStyle},
        shader::Brush,
        use_paint,
    },
    style::{Size, Style, Styleable, StyleableExt},
};

use crate::{
    controls::{
        button::ButtonVariant,
        menu::{menu, menu_button, menu_item, menu_list},
    },
    system::{self, ControlSize},
};

/// Runs after the user picks an option.
type OnChange<T> = Option<Box<dyn FnMut(&T)>>;

/// Builder returned by [`select`].
pub struct SelectBuilder<T: 'static> {
    options: Vec<(Rc<str>, T)>,
    value: Option<Signal<T>>,
    placeholder: Rc<str>,
    size: ControlSize,
    disabled: Prop<bool>,
    on_change: OnChange<T>,
    style: Style,
}

/// A field choosing one of `options` (label, value). Without
/// [`value`](SelectBuilder::value) it starts on the first option. Builder
/// styles apply to the field.
pub fn select<T, L>(options: impl IntoIterator<Item = (L, T)>) -> SelectBuilder<T>
where
    T: Clone + PartialEq + 'static,
    L: Into<Rc<str>>,
{
    SelectBuilder {
        options: options
            .into_iter()
            .map(|(label, value)| (label.into(), value))
            .collect(),
        value: None,
        placeholder: Rc::from("Select…"),
        size: ControlSize::Md,
        disabled: Prop::Static(false),
        on_change: None,
        style: Style::new(),
    }
}

impl<T: Clone + PartialEq + 'static> SelectBuilder<T> {
    /// Bind the chosen value to a signal.
    pub fn value(mut self, value: Signal<T>) -> Self {
        self.value = Some(value);
        self
    }

    /// Shown while the value matches no option.
    pub fn placeholder(mut self, placeholder: impl Into<Rc<str>>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// The height and text size (`Md` by default).
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Dim it and ignore input.
    pub fn disabled(mut self, disabled: impl Into<Prop<bool>>) -> Self {
        self.disabled = disabled.into();
        self
    }

    /// Runs after the user picks an option.
    pub fn on_change(mut self, action: impl FnMut(&T) + 'static) -> Self {
        self.on_change = Some(Box::new(action));
        self
    }
}

impl<T> Styleable for SelectBuilder<T> {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// A painted check mark, shown while `shown`.
struct Check {
    shown: ReadSignal<bool>,
    style: Style,
}

impl Styleable for Check {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for Check {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self { shown, style } = self;
        let color = mue_macroquad::inherit::inherited_foreground().unwrap_or_else(system::fg);
        ctx.push_style(style);
        ctx.finish(Style::new(), move |style| {
            let rect = use_layout(style).rect;
            let paint = use_paint(style);
            style.on_render.append(move |_| {
                let rect = rect.get_untracked();
                let d = rect.w.min(rect.h);
                if d <= 0. || !shown.get_untracked() {
                    return;
                }
                let c = rect.center();
                let path = PathData::polyline([
                    c + vec2(-d * 0.3, 0.),
                    c + vec2(-d * 0.08, d * 0.22),
                    c + vec2(d * 0.32, -d * 0.2),
                ]);
                let brush: Brush = color.get_clone_untracked();
                paint.draw(|p| p.stroke(&path, &StrokeStyle::round((d * 0.12).max(1.)), brush.shader(rect)));
            });
        })
    }
}

impl<T: Clone + PartialEq + 'static> BuildNode for SelectBuilder<T> {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            options,
            value,
            placeholder,
            size,
            disabled,
            on_change,
            style,
        } = self;
        let value = value.unwrap_or_else(|| {
            let first = options.first().map(|(_, value)| value.clone());
            signal(first.expect("select needs at least one option without a bound value"))
        });
        let options = Rc::new(options);
        let label = {
            let options = options.clone();
            computed(move |_| {
                let current = value.get_clone();
                options
                    .iter()
                    .find(|(_, option)| *option == current)
                    .map_or_else(|| placeholder.clone(), |(label, _)| label.clone())
            })
        };
        let on_change = Rc::new(std::cell::RefCell::new(on_change));
        // Builders: an item needs the menu, which exists only once built.
        let items: Vec<_> = options
            .iter()
            .map(|(label, option)| {
                let option = option.clone();
                let selected = {
                    let option = option.clone();
                    value.map(move |current| current == option)
                };
                let on_change = on_change.clone();
                menu_item(label.clone())
                    .icon(
                        Check {
                            shown: selected,
                            style: Style::new(),
                        }
                        .width(Size::Rem(1.))
                        .height(Size::Rem(1.))
                        .flex_shrink(0.),
                    )
                    .on_select(move || {
                        if value.get_clone_untracked() != option {
                            value.set(option.clone());
                            if let Some(action) = on_change.borrow_mut().as_mut() {
                                action(&option);
                            }
                        }
                    })
            })
            .collect();
        let field = menu_button(label)
            .variant(ButtonVariant::Outline)
            .size(size)
            .disabled(disabled)
            .spread()
            .width(Size::Percent(100.))
            .font_weight(cosmic_text::Weight::NORMAL)
            .style(style);
        flexbox()
            .flex_column()
            .children(
                menu()
                    .width(Size::Percent(100.))
                    .children((field, menu_list().children(items))),
            )
            .build(ctx)
    }
}
