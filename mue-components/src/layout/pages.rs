//! Ordered, retained pages selected by index, independent of navigation paths.

use mue_macroquad::node::flexbox::flexbox;
use mue_core::prelude::*;
use mue_macroquad::{
    layout::use_layout,
    math::Vector,
    motion::transition::{self, Driver, Transition as Curve},
    node::{BuildNode, IntoNode, Node, NodeContext, NodeRef},
    paint::use_background,
    style::{Size, Style, Styleable, StyleableExt, Transform, TransformOp},
};
use std::{cell::RefCell, rc::Rc};

/// How [`pages`] moves from one page to another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PagesTransition {
    /// Switch at once.
    None,
    /// Slide horizontally.
    #[default]
    Slide,
    /// Slide vertically.
    SlideVertical,
}

/// Builder returned by [`pages`].
pub struct PagesBuilder<I> {
    selected: Prop<usize>,
    pages: I,
    style: Style,
    transition: PagesTransition,
    curve: Curve,
}

/// Another name for [`PagesBuilder`].
pub type Pages<I> = PagesBuilder<I>;

/// Display a fixed list of pages, retaining every page's state until disposal.
/// Increasing the index slides left (up vertically); decreasing it reverses direction.
/// Jumps pass through intermediate pages. Out-of-range indices select the last page;
/// an empty list displays nothing. The supplied selection is never modified.
pub fn pages<I>(selected: impl Into<Prop<usize>>, pages: I) -> PagesBuilder<I>
where
    I: IntoIterator,
    I::Item: IntoNode,
{
    PagesBuilder {
        selected: selected.into(),
        pages,
        style: Style::new(),
        transition: PagesTransition::Slide,
        curve: Curve::spring(0.45, 0.12),
    }
}

impl<I> PagesBuilder<I> {
    /// How a page change moves (`Slide` by default).
    pub fn page_transition(mut self, transition: PagesTransition) -> Self {
        self.transition = transition;
        self
    }

    /// Configure timing; slide progress is bounded to keep the viewport covered.
    pub fn transition_curve(mut self, curve: Curve) -> Self {
        self.curve = curve;
        self
    }
}

impl<I> Styleable for PagesBuilder<I> {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    fn children(self, _: impl mue_macroquad::node::IntoChildren) -> Self {
        panic!("pages content is supplied through the fixed page list")
    }
}

struct Motion {
    from: f32,
    elapsed: f32,
}

struct Presentation {
    pages: Vec<Node>,
    selected: Option<usize>,
    position: Signal<f32>,
    size: Signal<Vector>,
    visible: Signal<Rc<[NodeRef]>>,
    interactive: Signal<Option<NodeRef>>,
    transition: PagesTransition,
    curve: Curve,
    motion: Option<Motion>,
}

impl Presentation {
    fn publish(&self) {
        let mut visible = Vec::new();
        if !self.pages.is_empty() {
            let position = self.position.get_untracked();
            let first = position.floor() as usize;
            let last = (position.ceil() as usize).min(self.pages.len() - 1);
            for i in self.pages.iter().take(last + 1).skip(first) {
                visible.push(**i);
            }
        }
        let interactive = self.selected.and_then(|index| {
            let page = *self.pages[index];
            visible.contains(&page).then_some(page)
        });
        self.visible.set(visible.into());
        self.interactive.set(interactive);
    }

    fn settle(&mut self) {
        self.motion = None;
        self.position.set(self.selected.unwrap_or(0) as f32);
        self.publish();
    }

    fn select(&mut self, index: usize) {
        let selected = self.pages.len().checked_sub(1).map(|last| index.min(last));
        if self.selected == selected {
            return;
        }
        self.selected = selected;
        let size = self.size.get_untracked();
        if self.transition == PagesTransition::None
            || !self.curve.duration().is_finite()
            || self.curve.duration() <= 0.
            || size.x <= 0.
            || size.y <= 0.
        {
            self.settle();
        } else {
            self.motion = Some(Motion {
                from: self.position.get_untracked(),
                elapsed: 0.,
            });
            self.publish();
        }
    }

    fn resize(&mut self, size: Vector) -> bool {
        if self.size.get_untracked() == size {
            return false;
        }
        self.size.set(size);
        self.settle();
        true
    }

    fn advance(&mut self, dt: f32) {
        let Some(motion) = self.motion.as_mut() else {
            return;
        };
        motion.elapsed = (motion.elapsed + dt).min(self.curve.duration());
        let progress = motion.elapsed / self.curve.duration();
        if progress >= 1. {
            self.settle();
        } else {
            // A single bounded coordinate keeps neighboring pages adjacent, even on reversal.
            let sample = self.curve.sample(progress).clamp(0., 1.);
            let to = self.selected.unwrap_or(0) as f32;
            self.position.set(motion.from * (1. - sample) + to * sample);
            self.publish();
        }
    }
}

struct PresentationDriver(RefCell<Presentation>);
impl PresentationDriver {
    fn new(value: Presentation) -> Self {
        Self(RefCell::new(value))
    }
}
impl std::ops::Deref for PresentationDriver {
    type Target = RefCell<Presentation>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl Driver for PresentationDriver {
    fn advance(&self, dt: f32) {
        self.borrow_mut().advance(dt);
    }
}

impl<I> BuildNode for PagesBuilder<I>
where
    I: IntoIterator,
    I::Item: IntoNode + 'static,
{
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self {
            selected,
            pages,
            style,
            transition,
            curve,
        } = self;
        ctx.push_style(style);
        let defaults = Style::new().size_full();
        ctx.finish(defaults, move |style| {
            let position = signal(0.);
            let size = signal(Vector::ZERO);
            let visible = signal(Rc::<[NodeRef]>::default());
            let interactive = signal(None::<NodeRef>);
            let pages: Vec<_> = pages
                .into_iter()
                .enumerate()
                .map(|(index, page)| {
                    let offset = computed(move |_| {
                        let distance = index as f32 - position.get();
                        let size = size.get();
                        if transition == PagesTransition::SlideVertical {
                            Vector::new(0., distance * size.y)
                        } else {
                            Vector::new(distance * size.x, 0.)
                        }
                    });
                    // A transform, not a layout offset: moving the page by layout
                    // would change the geometry of every node in it each frame.
                    flexbox()
                        .absolute()
                        .inset_left(0.)
                        .inset_top(0.)
                        .width(computed(move |_| size.get().x))
                        .height(computed(move |_| size.get().y))
                        .transform_list(offset.map(|offset| {
                            Transform(vec![TransformOp::Translate(
                                Size::Px(offset.x),
                                Size::Px(offset.y),
                            )])
                        }))
                        .children(page)
                        .into_node()
                })
                .collect();
            let initial = pages
                .len()
                .checked_sub(1)
                .map(|last| selected.get_untracked().min(last));
            let presentation = Rc::new(PresentationDriver::new(Presentation {
                pages,
                selected: initial,
                position,
                size,
                visible,
                interactive,
                transition,
                curve,
                motion: None,
            }));
            presentation.borrow_mut().settle();
            let driver: Rc<dyn Driver> = presentation.clone();
            transition::register_driver(&driver);
            if let Prop::Dynamic(selected) = selected {
                let presentation = presentation.clone();
                watch(selected, move |selected| {
                    presentation.borrow_mut().select(selected.get_untracked());
                });
            }
            mue_macroquad::node::set_children((*visible).owned());
            mue_macroquad::node::set_layout_sync(move |size| {
                presentation.borrow_mut().resize(size)
            });
            let layout = use_layout(style);
            mue_macroquad::node::set_clip(layout.rect);
            mue_macroquad::input::hit_test::set_hit_test_fn(Rc::new(move |node, pos, result| {
                if !layout.rect.get().contains(&pos) {
                    return;
                }
                if let Some(page) = interactive.get_untracked() {
                    mue_macroquad::input::hit_test::hit_test_into(page, pos, result);
                }
                result.hit_self(node);
            }));
            use_background(style, layout.rect);
        })
    }
}
