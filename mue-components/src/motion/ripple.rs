//! Ripples: a press sends a circle of the content color out from
//! the touch point until it covers the surface, and releasing fades it.
//!
//! Buttons and icon buttons ripple by default (`.ripple(false)` turns it
//! off). [`ripple_surface`] is a container that ripples, for cards, list
//! rows, and other custom pressable surfaces; [`use_ripple`] adds ripples
//! to a component's own node while it is built. A press ripples only
//! the innermost rippling surface under it, so a button inside a card
//! leaves the card still.
//!
//! ```
//! use mue_components::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let _row = ripple_surface()
//!     .style(style! { padding: 1rem; border-radius: 0.75rem; })
//!     .on_activate(|| println!("opened"))
//!     .children(text("Open the chart"));
//! # });
//! ```

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use mue_core::prelude::*;
use mue_macroquad::{
    input::pointer::{PointerAction, PointerId},
    math::{Rect, Vector},
    node::{BuildNode, Node, NodeContext, flexbox::use_container, use_rect},
    paint::{
        color::Color,
        path::{FillRule, PathData},
        shader::Brush,
        use_paint,
    },
    style::{Style, Styleable, StyleableExt},
};

/// Seconds for a wave to reach the far corner.
const EXPAND: f32 = 0.45;
/// Seconds a released wave takes to fade.
const FADE: f32 = 0.3;
/// The shortest time a wave shows before a quick tap's fade begins, so even
/// a click leaves a visible ripple.
const MIN_HOLD: f32 = 0.12;
/// Peak opacity of a wave over the content color.
const STRENGTH: f32 = 0.18;

mue_core::local! {
    /// The press that already started a wave. Its event reaches the
    /// deepest node first, so the surfaces around that one skip it.
    static TAKEN: Cell<Option<(PointerId, f32)>> = const { Cell::new(None) };
}

struct Wave {
    /// Where it started, relative to the surface's top-left corner.
    origin: Vector,
    age: f32,
    /// Age at which the pointer let go.
    released: Option<f32>,
}

impl Wave {
    fn opacity(&self) -> f32 {
        match self.released {
            None => STRENGTH,
            Some(at) => {
                let fading = self.age - at.max(MIN_HOLD);
                STRENGTH * (1. - (fading / FADE).clamp(0., 1.))
            }
        }
    }

    fn done(&self) -> bool {
        self.released.is_some_and(|at| self.age - at.max(MIN_HOLD) >= FADE)
    }
}

/// Ripple the node being built in `color` (usually its text color) while
/// `enabled` holds. Call inside the node's `finish` closure after its
/// layout is set up (`use_layout`); the ripple is clipped to the node's
/// corner radius. `use_container` and `use_background` take the radius
/// out of the style: with them, read it first with
/// [`declared_corner_radii`](mue_macroquad::paint::declared_corner_radii)
/// and call [`use_ripple_with_radii`].
pub fn use_ripple(style: &mut Style, color: impl Into<Prop<Brush>>, enabled: impl Into<Prop<bool>>) {
    let radii = mue_macroquad::paint::declared_corner_radii(style);
    use_ripple_with_radii(style, radii, color, enabled);
}

/// [`use_ripple`] clipped to `radii`, read before the background took them.
pub fn use_ripple_with_radii(
    style: &mut Style,
    radii: Prop<mue_macroquad::math::CornerRadii>,
    color: impl Into<Prop<Brush>>,
    enabled: impl Into<Prop<bool>>,
) {
    let color = color.into();
    let enabled = enabled.into();
    let waves: Rc<RefCell<Vec<Wave>>> = Rc::default();
    let rect = use_rect();
    let paint = use_paint(style);
    style.on_pointer_event.append({
        let waves = waves.clone();
        move |event| match event.action() {
            PointerAction::Down => {
                let press = Some((event.pointer_id(), event.time()));
                if !enabled.get_untracked() || TAKEN.get() == press {
                    return;
                }
                TAKEN.set(press);
                let rect = rect.get_untracked();
                waves.borrow_mut().push(Wave {
                    origin: event.position() - rect.min(),
                    age: 0.,
                    released: None,
                });
            }
            PointerAction::Up | PointerAction::Cancel => {
                for wave in waves.borrow_mut().iter_mut().filter(|wave| wave.released.is_none()) {
                    wave.released = Some(wave.age);
                }
            }
            _ => {}
        }
    });
    style.on_update.append({
        let waves = waves.clone();
        move |dt| {
            let mut waves = waves.borrow_mut();
            for wave in waves.iter_mut() {
                wave.age += *dt;
            }
            waves.retain(|wave| !wave.done());
        }
    });
    // Over the children: an opaque cover or image in the surface would hide
    // it otherwise.
    mue_macroquad::node::on_after_children(move |_| {
        let waves = waves.borrow();
        if waves.is_empty() {
            return;
        }
        let rect = rect.get_untracked();
        if rect.w <= 0. || rect.h <= 0. {
            return;
        }
        let base = match color.get_clone_untracked() {
            Brush::Solid(color) => color,
            _ => Color::WHITE,
        };
        let radius = radii.get_untracked().fit(rect).top_left;
        mue_macroquad::paint::clip::with_clip_radius(rect, radius.max(0.01), || {
            paint.draw(|p| {
                for wave in waves.iter() {
                    let reach = farthest_corner(rect, wave.origin);
                    let grown = 1. - (1. - (wave.age / EXPAND).min(1.)).powi(3);
                    // Start a little open so a tap shows.
                    let r = reach * (0.2 + 0.8 * grown);
                    let center = rect.min() + wave.origin;
                    let tint = Color::new(base.r, base.g, base.b, base.a * wave.opacity());
                    p.fill(&PathData::circle(center, r), FillRule::NonZero, tint);
                }
            });
        });
    });
}

fn farthest_corner(rect: Rect, origin: Vector) -> f32 {
    let dx = origin.x.max(rect.w - origin.x);
    let dy = origin.y.max(rect.h - origin.y);
    (dx * dx + dy * dy).sqrt()
}

/// Builder returned by [`ripple_surface`].
pub struct RippleSurface {
    color: Option<Prop<Brush>>,
    style: Style,
}

/// A container (a flex column) that ripples when pressed, in its text color
/// unless [`RippleSurface::ripple_color`] says otherwise.
pub fn ripple_surface() -> RippleSurface {
    RippleSurface {
        color: None,
        style: Style::new(),
    }
}

impl RippleSurface {
    /// The color of the waves (the text color by default).
    pub fn ripple_color(mut self, color: impl Into<Prop<Brush>>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Styleable for RippleSurface {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for RippleSurface {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self { color, style } = self;
        ctx.push_style(style);
        ctx.finish(Style::new().flex_column(), move |style| {
            let color = color
                .or_else(|| style.declared_color())
                .unwrap_or(Prop::Static(Brush::Solid(Color::WHITE)));
            // The background takes the radius: read it first.
            let radii = mue_macroquad::paint::declared_corner_radii(style);
            use_container(style);
            use_ripple_with_radii(style, radii, color, true);
        })
    }
}
