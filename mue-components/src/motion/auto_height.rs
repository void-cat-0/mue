//! A container whose height follows its content smoothly: [`auto_height`].
//!
//! When the content grows or shrinks (an item leaves a list, a panel
//! expands, text wraps differently), the container eases its height to the
//! new size instead of jumping, clipping the content while it moves, so
//! whatever sits below glides along. At rest its height is `auto`.
//!
//! ```
//! use mue_components::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let _list = auto_height(stack().children((text("One"), text("Two"))));
//! # });
//! ```

use std::{cell::Cell, rc::Rc};

use mue_core::prelude::*;
use mue_macroquad::{
    math::Rect,
    motion::transition::Transition,
    node::{
        BuildNode, IntoChildren, IntoNode, Node, NodeContext, NodeHandle, flexbox,
        flexbox::use_container, set_clip, use_rect,
    },
    style::{Size, Style, Styleable, StyleableExt, values::Display},
};

/// Builder returned by [`auto_height`].
pub struct AutoHeightBuilder {
    content: Node,
    transition: Transition,
    style: Style,
}

/// Wrap `content` in a container that eases its height to the content's
/// height whenever that changes (0.25 s ease-out by default).
///
/// Builder styles apply to the container; size the content itself.
pub fn auto_height(content: impl IntoNode) -> AutoHeightBuilder {
    AutoHeightBuilder {
        content: content.into_node(),
        transition: Transition::ease_out(0.25),
        style: Style::new(),
    }
}

impl AutoHeightBuilder {
    /// Curve and duration of height changes; `Transition::Instant` turns
    /// the animation off.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = transition;
        self
    }
}

impl Styleable for AutoHeightBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// An eased move of the container's height from `from` to `to`.
#[derive(Clone, Copy)]
struct Motion {
    from: f32,
    to: f32,
    elapsed: f32,
    /// The content animates its own height (a part collapsing in): follow
    /// it exactly instead of easing after it.
    follow: bool,
}

/// Changes smaller than this, coming frame after frame, are the content's
/// own animation.
const FOLLOW_STEP: f32 = 12.;
/// How long a followed animation may pause before following ends.
const FOLLOW_REST: f32 = 0.05;

impl BuildNode for AutoHeightBuilder {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self {
            content,
            transition,
            style,
        } = self;
        // The height while it animates; `None` at rest (auto).
        let height: Signal<Option<f32>> = signal(None);
        // The content sits in a column that never shrinks: it keeps its own
        // height (so it can be measured while the container is shorter) and
        // fills the width, at rest and in motion alike.
        let natural: Rc<Cell<Option<f32>>> = Rc::default();
        let motion: Rc<Cell<Option<Motion>>> = Rc::default();
        let measured_by = NodeHandle::new();
        let mut wrapper = flexbox()
            .node_handle(measured_by)
            .flex_column()
            .flex_shrink(0.);
        // Measured in the content's own layout hook, which runs whenever the
        // content is laid out again, so the motion starts on the frame the
        // new height is published, before it is drawn.
        wrapper.style_mut().on_layout.append({
            let natural = natural.clone();
            let motion = motion.clone();
            move |_| {
                let Some(measured) = measured_by.rect().map(|rect| rect.h) else {
                    return;
                };
                let previous = natural.replace(Some(measured));
                let Some(previous) = previous else {
                    return;
                };
                if (previous - measured).abs() < 0.5 || transition.duration() <= 0. {
                    return;
                }
                // Small steps on consecutive frames: the content is moving
                // by itself, and easing after it would clip its end.
                let small = |m: &Motion| (m.to - m.from).abs() < FOLLOW_STEP || m.follow;
                if (previous - measured).abs() < FOLLOW_STEP
                    && motion.get().is_some_and(|m| m.elapsed < FOLLOW_REST && small(&m))
                {
                    motion.set(Some(Motion {
                        from: measured,
                        to: measured,
                        elapsed: 0.,
                        follow: true,
                    }));
                    height.set(Some(measured));
                    return;
                }
                // Start (or redirect) from the height shown now.
                let from = height.get_untracked().unwrap_or(previous);
                motion.set(Some(Motion {
                    from,
                    to: measured,
                    elapsed: 0.,
                    follow: false,
                }));
                height.set(Some(from));
            }
        });
        let wrapper = wrapper.children(content.into_children()).into_node();
        ctx.push_style(style);
        let defaults = Style::new()
            .display(Display::Flex)
            .flex_column()
            .height(height.map(|height| height.map_or(Size::Auto, Size::Px)))
            // While moving, the hidden part must not count as overflow, or a
            // scroll area around the container scrolls (and fades) into it.
            .overflow_y(height.map(|height| {
                if height.is_some() {
                    taffy::Overflow::Clip
                } else {
                    taffy::Overflow::Visible
                }
            }));
        ctx.finish(defaults, move |style| {
            mue_macroquad::node::set_children(wrapper.into_children());
            use_container(style);
            let rect = use_rect();
            // Clip only while moving; at rest the content draws freely.
            set_clip(computed(move |_| {
                if height.get().is_some() {
                    rect.get()
                } else {
                    Rect::new(-1e7, -1e7, 2e7, 2e7)
                }
            }));
            style.on_update.append(move |dt: &f32| {
                let Some(mut current) = motion.get() else {
                    return;
                };
                if let Some(to) = natural.get() {
                    current.to = to;
                }
                if current.follow {
                    current.elapsed += dt;
                    if current.elapsed >= FOLLOW_REST {
                        motion.set(None);
                        height.set(None);
                    } else {
                        motion.set(Some(current));
                        height.set(Some(current.to));
                    }
                    return;
                }
                let duration = transition.duration().max(0.001);
                current.elapsed = (current.elapsed + dt).min(duration);
                let t = current.elapsed / duration;
                if t >= 1. {
                    motion.set(None);
                    height.set(None);
                } else {
                    let eased = transition.sample(t);
                    motion.set(Some(current));
                    height.set(Some(current.from + (current.to - current.from) * eased));
                }
            });
        })
    }
}
