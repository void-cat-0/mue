//! A hint bubble for a control: [`tooltip`], modeled on Chakra UI's
//! `Tooltip`.
//!
//! The tooltip wraps a child. It opens after a short delay while a mouse
//! hovers the child, and on a long press for touch (closing a moment after
//! the finger lifts); a press on the child closes it. The bubble is
//! teleported into [`Layer::Tooltip`], so scroll areas never clip it, and
//! anchored next to the child with a [`Placement`] that flips to stay in the
//! window. It fades and scales in and out. Colors follow the color mode;
//! sizes are in `rem`.
//!
//! ```
//! use mue_components::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let _save = tooltip("Save the document (Ctrl+S)", button("Save"))
//!     .placement(Placement::Bottom)
//!     .has_arrow(true)
//!     .into_node();
//! let _help = tooltip("More about plans", icon_button(text("?"))).open_delay(0.);
//! # });
//! ```

use crate::overlay::anchor::{Placement, anchored, floating_motion, use_anchor};
use crate::motion::presence::{PresenceAnimation, presence};
use std::{cell::RefCell, rc::Rc};

use mue_core::prelude::*;
use mue_macroquad::{
    app::runtime::{TimeoutHandle, set_timeout},
    input::pointer::{PointerAction, PointerType},
    motion::transition::Transition,
    math::{Rect, vec2},
    node::{BuildNode, ChildrenPlan, IntoChildren, IntoNode, Node, NodeContext, NodeHandle, flexbox, flexbox::use_container, text, use_rect},
    overlay::layer::{Layer, teleport},
    paint::{
        path::{FillRule, PathData, StrokeStyle},
        shader::Brush,
        use_paint,
    },
    style::{BoxShadow, BoxShadows, Size, Style, Styleable, StyleableExt, root_font_size},
};

use crate::system::{self, Palette, black_alpha, white_alpha};

/// Builder returned by [`tooltip`].
pub struct TooltipBuilder {
    label: Prop<Rc<str>>,
    child: Node,
    placement: Prop<Placement>,
    open_delay: f32,
    close_delay: f32,
    has_arrow: bool,
    disabled: Prop<bool>,
    style: Style,
}

/// Show `label` in a bubble above `child` while it is hovered (after 0.4 s)
/// or long-pressed.
///
/// Builder styles apply to the bubble.
pub fn tooltip(label: impl Into<Prop<Rc<str>>>, child: impl IntoNode) -> TooltipBuilder {
    TooltipBuilder {
        label: label.into(),
        child: child.into_node(),
        placement: Prop::Static(Placement::Top),
        open_delay: 0.4,
        close_delay: 0.,
        has_arrow: false,
        disabled: Prop::Static(false),
        style: Style::new(),
    }
}

impl TooltipBuilder {
    /// The preferred side; the bubble flips when it would leave the window.
    pub fn placement(mut self, placement: impl Into<Prop<Placement>>) -> Self {
        self.placement = placement.into();
        self
    }

    /// Seconds of hover before the bubble opens (0.4 by default).
    pub fn open_delay(mut self, seconds: f32) -> Self {
        self.open_delay = seconds.max(0.);
        self
    }

    /// Seconds before the bubble closes once the pointer leaves (0 by default).
    pub fn close_delay(mut self, seconds: f32) -> Self {
        self.close_delay = seconds.max(0.);
        self
    }

    /// Draw a small arrow pointing at the child.
    pub fn has_arrow(mut self, arrow: bool) -> Self {
        self.has_arrow = arrow;
        self
    }

    /// Never open while `disabled`.
    pub fn disabled(mut self, disabled: impl Into<Prop<bool>>) -> Self {
        self.disabled = disabled.into();
        self
    }
}

impl Styleable for TooltipBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// Opens and closes the bubble after delays; a newer request replaces an
/// older one.
#[derive(Clone)]
struct Timer {
    open: Signal<bool>,
    pending: Rc<RefCell<Option<TimeoutHandle>>>,
}

impl Timer {
    fn cancel(&self) {
        if let Some(handle) = self.pending.borrow_mut().take() {
            handle.cancel();
        }
    }

    fn set_after(&self, open: bool, delay: f32) {
        self.cancel();
        if delay <= 0. {
            self.open.set(open);
            return;
        }
        let target = self.open;
        let pending = self.pending.clone();
        let handle = set_timeout(delay, move || {
            pending.borrow_mut().take();
            // The tooltip may be gone by now.
            let _ = target.try_set(open);
        });
        *self.pending.borrow_mut() = Some(handle);
    }
}

/// How long a tooltip opened by a long press stays after the finger lifts.
const TOUCH_LINGER: f32 = 1.5;

impl BuildNode for TooltipBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            label,
            child,
            placement,
            open_delay,
            close_delay,
            has_arrow,
            disabled,
            style,
        } = self;
        let trigger = NodeHandle::new();
        let open = signal(false);
        let timer = Timer {
            open,
            pending: Rc::default(),
        };
        {
            let timer = timer.clone();
            watch_effect(move || {
                let timer = timer.clone();
                on_cleanup(move || timer.cancel());
            });
        }
        // Close at once when disabled.
        watch_effect(move || {
            if disabled.get() && open.get_untracked() {
                open.set(false);
            }
        });
        let shown = computed(move |_| open.get() && !disabled.get());
        let dark = system::is_dark();
        let background = system::mode(Palette::Gray.shade(700), Palette::Gray.shade(300));
        let foreground = system::mode(white_alpha(0.92), Palette::Gray.shade(900));
        // In `rem`: the bubble sits 0.5 from the child, or its arrow's tip
        // 0.25 from it.
        let arrow_size = 0.5;
        let offset = if has_arrow {
            0.25 + arrow_size * std::f32::consts::FRAC_1_SQRT_2
        } else {
            0.5
        };

        let mut parts = Some((style, label));
        let layer = teleport(Layer::Tooltip, move || {
            // Kept mounted, so the bubble is built once.
            let mut parts = parts.take();
            presence(shown, move || {
                let (style, label) = parts.take().unwrap_or_default();
                let label = text(label.clone())
                    .font_size(system::font_size::SM)
                    .line_height(Size::Rem(1.25))
                    .font_weight(cosmic_text::Weight::MEDIUM)
                    .color(foreground.clone());
                // A builder, built inside the bubble, so it takes no context
                // from here.
                let children = label.into_children_plan();
                let background = background.clone();
                anchored(trigger)
                    .placement(placement)
                    .offset(Size::Rem(offset))
                    .children(ChildrenPlan::new(move || {
                        // Grows out of the side facing the child.
                        let (transform, origin) = floating_motion(0.9);
                        // The bubble paints its own fill: rounded body and
                        // arrow as one outline, so their overlap is not
                        // painted twice while it fades.
                        Bubble {
                            color: background.clone(),
                            border: None,
                            arrow: has_arrow.then_some(arrow_size),
                            radius: 0.125,
                            style: Style::new(),
                        }
                            .transform_list(transform)
                            .transform_origin(origin)
                            .relative()
                            .padding_x(Size::Rem(0.5))
                            .padding_y(Size::Rem(0.125))
                            .max_width(Size::Rem(20.))
                            .radius(system::radius::SM)
                            .box_shadow(dark.map(|dark| {
                                BoxShadows::from(BoxShadow::new(
                                    0.,
                                    4.,
                                    6.,
                                    black_alpha(if dark { 0.4 } else { 0.15 }),
                                ))
                            }))
                            .children(children)
                            .style(style)
                            .into_children()
                    }))
            })
            .keep_mounted(true)
            .animation(PresenceAnimation::fade())
            .transition(Transition::ease_out(0.15))
        });

        let hover_timer = timer.clone();
        let press_timer = timer.clone();
        let long_timer = timer;
        flexbox()
            .node_handle(trigger)
            .flex_row()
            .flex_shrink(0.)
            .on_hover_event(move |event| {
                if event.pointer_type() == PointerType::Touch {
                    return;
                }
                match event.action() {
                    PointerAction::Down if !disabled.get_untracked() => {
                        hover_timer.set_after(true, open_delay)
                    }
                    PointerAction::Up => hover_timer.set_after(false, close_delay),
                    _ => {}
                }
            })
            .on_pointer_event(move |event| match (event.pointer_type(), event.action()) {
                // A press closes the tooltip; a long press reopens it.
                (_, PointerAction::Down) => press_timer.set_after(false, 0.),
                (PointerType::Touch, PointerAction::Up | PointerAction::Cancel)
                    if press_timer.open.get_untracked() =>
                {
                    press_timer.set_after(false, TOUCH_LINGER);
                }
                _ => {}
            })
            .on_long_press(move |_| {
                if !disabled.get_untracked() {
                    long_timer.set_after(true, 0.);
                }
            })
            .children((child, layer))
            .build(ctx)
    }
}

/// The tooltip's bubble: a flex container that fills a rounded rectangle
/// in `color`, with an arrow of `arrow` (the side of the square it is cut
/// from, in `rem`) on the side facing the anchor. Body and arrow are one
/// outline.
pub(crate) struct Bubble {
    pub(crate) color: Prop<Brush>,
    /// A 1-pixel outline around body and arrow (popovers have one).
    pub(crate) border: Option<Prop<Brush>>,
    /// The arrow's square side in `rem`.
    pub(crate) arrow: Option<f32>,
    /// Corner radius in `rem`.
    pub(crate) radius: f32,
    pub(crate) style: Style,
}

impl Styleable for Bubble {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for Bubble {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self {
            color,
            border,
            arrow,
            radius,
            style,
        } = self;
        // Built inside `anchored`, so its placement is available here.
        let anchor = use_anchor();
        ctx.push_style(style);
        ctx.finish(Style::new(), move |style| {
            // Only the shadow: the fill below replaces the background.
            use_container(style);
            let rect = use_rect();
            let paint = use_paint(style);
            let rem = root_font_size();
            style.on_render.append(move |_| {
                let rect = rect.get_untracked();
                if rect.w <= 0. || rect.h <= 0. {
                    return;
                }
                let rem = rem.get_untracked();
                let radius = (radius * rem).min(rect.w / 2.).min(rect.h / 2.);
                let notch = arrow.zip(anchor).map(|(size, anchor)| {
                    (anchor.placement.get_untracked(), anchor.arrow.get_untracked(), size * rem)
                });
                let outline = bubble_outline(rect, radius, notch);
                let brush = color.get_clone_untracked();
                let edge = border.as_ref().map(|border| border.get_clone_untracked());
                paint.draw(|p| {
                    p.fill(&outline, FillRule::NonZero, brush.shader(rect));
                    if let Some(edge) = &edge {
                        p.stroke(&outline, &StrokeStyle::new(1.), edge.shader(rect));
                    }
                });
            });
        })
    }
}

/// A rounded rectangle, with an isosceles arrow (of a `size` square turned
/// 45°: half its diagonal deep) at `along` on the side facing the anchor of
/// `placement`.
pub(crate) fn bubble_outline(rect: Rect, radius: f32, notch: Option<(Placement, f32, f32)>) -> PathData {
    const ARC: usize = 6;
    // Corners clockwise from the top left, each with its arc's start angle
    // (y points down), then the side that follows it.
    let corners = [
        (vec2(rect.x + radius, rect.y + radius), std::f32::consts::PI),
        (vec2(rect.right() - radius, rect.y + radius), -std::f32::consts::FRAC_PI_2),
        (vec2(rect.right() - radius, rect.bottom() - radius), 0.),
        (vec2(rect.x + radius, rect.bottom() - radius), std::f32::consts::FRAC_PI_2),
    ];
    // Which side (0 top, 1 right, 2 bottom, 3 left) carries the arrow.
    let notch = notch.map(|(placement, along, size)| {
        let side = match placement {
            Placement::Top | Placement::TopStart | Placement::TopEnd => 2,
            Placement::Bottom | Placement::BottomStart | Placement::BottomEnd => 0,
            Placement::Left | Placement::LeftStart | Placement::LeftEnd => 1,
            Placement::Right | Placement::RightStart | Placement::RightEnd => 3,
        };
        // Half the arrow's base; a short side gets a smaller arrow, never
        // one that runs into the corners.
        let length = if side % 2 == 0 { rect.w } else { rect.h };
        let half = (size * std::f32::consts::FRAC_1_SQRT_2).min(length / 2. - radius);
        (side, along, half)
    })
    .filter(|&(_, _, half)| half >= 0.5);
    let mut points = Vec::with_capacity(4 * (ARC + 1) + 3);
    for (side, (center, start)) in corners.into_iter().enumerate() {
        for step in 0..=ARC {
            let a = start + std::f32::consts::FRAC_PI_2 * step as f32 / ARC as f32;
            points.push(center + vec2(a.cos(), a.sin()) * radius);
        }
        // The arrow on the side after this corner: base, tip, base.
        let Some((_, along, half)) = notch.filter(|notch| notch.0 == side) else {
            continue;
        };
        let (base, out) = match side {
            0 => (vec2(1., 0.), vec2(0., -1.)),
            1 => (vec2(0., 1.), vec2(1., 0.)),
            2 => (vec2(-1., 0.), vec2(0., 1.)),
            _ => (vec2(0., -1.), vec2(-1., 0.)),
        };
        // `along` runs left to right or top to bottom; keep the base
        // between the corner arcs.
        let length = if side % 2 == 0 { rect.w } else { rect.h };
        let along = along.clamp(radius + half, (length - radius - half).max(radius + half));
        let origin = match side {
            0 => vec2(rect.x + along, rect.y),
            1 => vec2(rect.right(), rect.y + along),
            2 => vec2(rect.x + along, rect.bottom()),
            _ => vec2(rect.x, rect.y + along),
        };
        points.push(origin - base * half);
        points.push(origin + out * half);
        points.push(origin + base * half);
    }
    PathData::polygon(points)
}
