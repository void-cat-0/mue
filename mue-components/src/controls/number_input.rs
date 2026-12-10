//! A numeric field with steppers: [`number_input`].
//!
//! Type a number, or press the up and down steppers inside the field's
//! right edge (or the Up and Down keys while it is focused) to add or
//! subtract the step. Values are kept within `min..=max` and rounded to
//! `precision` decimals; text that is not a number marks the field invalid
//! until it is.
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_core::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let quantity = signal(1.0);
//! let _field = number_input(quantity).min(0.).max(10.).step(0.5).precision(1);
//! # });
//! ```

use mue_core::prelude::*;
use mue_macroquad::{
    input::{cursor::Cursor, keyboard::KeyCode, text_input::TextInputKind},
    motion::transition::Transition,
    node::{BuildNode, IntoNode, Node, NodeContext, flexbox},
    paint::{color::Color, shader::Brush},
    style::{Size, Style, Styleable, StyleableExt, Transform, TransformOp},
};

use crate::{
    controls::{
        input::{InputSize, input, input_group},
        menu::chevron,
    },
    system,
};

/// Builder returned by [`number_input`].
pub struct NumberInputBuilder {
    value: Signal<f64>,
    min: f64,
    max: f64,
    step: f64,
    precision: u32,
    size: InputSize,
    disabled: Prop<bool>,
    style: Style,
}

/// A field editing `value`, with steppers. Builder styles apply to the
/// field's group.
pub fn number_input(value: Signal<f64>) -> NumberInputBuilder {
    NumberInputBuilder {
        value,
        min: f64::NEG_INFINITY,
        max: f64::INFINITY,
        step: 1.,
        precision: 0,
        size: InputSize::Md,
        disabled: Prop::Static(false),
        style: Style::new(),
    }
}

impl NumberInputBuilder {
    /// The lowest value; values are clamped to it (unbounded by default).
    pub fn min(mut self, min: f64) -> Self {
        self.min = min;
        self
    }

    /// The highest value; values are clamped to it (unbounded by default).
    pub fn max(mut self, max: f64) -> Self {
        self.max = max;
        self
    }

    /// Added or subtracted by the steppers and arrow keys (1 by default).
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// Decimals kept (0 by default).
    pub fn precision(mut self, decimals: u32) -> Self {
        self.precision = decimals;
        self
    }

    /// The height and text size (`Md` by default).
    pub fn size(mut self, size: InputSize) -> Self {
        self.size = size;
        self
    }

    /// Dim it and ignore input.
    pub fn disabled(mut self, disabled: impl Into<Prop<bool>>) -> Self {
        self.disabled = disabled.into();
        self
    }
}

impl Styleable for NumberInputBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// One half of the stepper column: a chevron pointing `up` or down.
fn stepper(up: bool, disabled: ReadSignal<bool>, action: impl Fn() + 'static) -> Node {
    let hover = system::mode(system::black_alpha(0.06), system::white_alpha(0.08));
    flexbox()
        .flex_grow(1.)
        .width(Size::Percent(100.))
        .items_center()
        .justify_center()
        .cursor(disabled.map(|off| if off { Cursor::NotAllowed } else { Cursor::Pointer }))
        .opacity(disabled.map(|off| if off { 0.4 } else { 1. }))
        .with_hovered(move |view, hovered| {
            view.background(computed(move |_| {
                if hovered.get() && !disabled.get() {
                    hover.get_clone()
                } else {
                    Brush::Solid(Color::TRANSPARENT)
                }
            }))
        })
        .transition(Transition::ease_out(0.1))
        .on_activate(move || {
            if !disabled.get_untracked() {
                action()
            }
        })
        .children(
            flexbox()
                .width(Size::Rem(0.75))
                .height(Size::Rem(0.75))
                .transform(Transform(vec![TransformOp::Rotate(if up {
                    std::f32::consts::PI
                } else {
                    0.
                })]))
                .children(chevron().width(Size::Percent(100.)).height(Size::Percent(100.))),
        )
        .into_node()
}

impl BuildNode for NumberInputBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            value,
            min,
            max,
            step,
            precision,
            size,
            disabled,
            style,
        } = self;
        // A reversed range (only `min` raised past the default `max`, say)
        // would make `clamp` panic.
        let (min, max) = if max < min { (max, min) } else { (min, max) };
        let scale = 10f64.powi(precision as i32);
        let fit = move |v: f64| ((v * scale).round() / scale).clamp(min, max);
        // Typed values are kept in range and precision too.
        watch_effect(move || {
            let current = value.get();
            let fitted = fit(current);
            if fitted != current && current.is_finite() {
                value.set(fitted);
            }
        });
        let nudge = move |by: f64| value.update(|v| *v = fit(*v + by));
        let at_max = computed(move |_| disabled.get() || value.get() >= max);
        let at_min = computed(move |_| disabled.get() || value.get() <= min);
        // Flush against the field's right border (inside its 1px), not centered
        // in the element slot, which is as wide as the field is tall.
        let steppers = flexbox()
            .flex_column()
            .width(Size::Rem(1.5))
            .height(Size::Percent(100.))
            .margin_left(Size::Auto)
            .margin_right(Size::Px(1.))
            .border_left(Size::Px(1.))
            .border_color(system::border())
            .color(system::fg_muted())
            .children((
                stepper(true, at_max, move || nudge(step)),
                flexbox().height(Size::Px(1.)).background(system::border()),
                stepper(false, at_min, move || nudge(-step)),
            ));
        flexbox()
            .flex_column()
            .on_key_down(move |event| {
                let by = match event.key {
                    KeyCode::Up => step,
                    KeyCode::Down => -step,
                    _ => return,
                };
                if !disabled.get_untracked() {
                    event.stop_propagation();
                    nudge(by);
                }
            })
            .children(
                input_group(
                    input()
                        .model_parsed(value)
                        .lazy()
                        .kind(if precision == 0 { TextInputKind::Number } else { TextInputKind::Decimal })
                        .size(size)
                        .disabled(disabled),
                )
                .right_element(steppers)
                .style(style),
            )
            .build(ctx)
    }
}
