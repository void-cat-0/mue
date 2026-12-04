//! Selection handles for touch: the draggable teardrops under a selection's
//! ends, and under the caret after a tap, as on Android and iOS.
//!
//! They hang below the text, outside the field, so they are drawn in the
//! popover layer (above any clipping ancestor) by one full-window node that
//! hit-tests the handles itself. The field records where each handle points
//! while it draws (in window coordinates, after scrolling and transforms);
//! the layer draws them there in the same frame.

use std::{
    f32::consts::FRAC_PI_4,
    rc::{Rc, Weak},
};

use mue_core::{prop::Prop, signal::Access};

use super::{Field, TextSelection};
use crate::{
    input::{
        hit_test::{HitTestResult, set_hit_test_fn},
        pointer::{PointerAction, PointerEvent, PointerId},
    },
    math::{CornerRadii, Matrix, Rect, Vector, vec2},
    node::{IntoNode, Node, NodeRef},
    overlay::layer::{Layer, teleport},
    paint::{path::CornerShape, shader::Brush, use_paint},
    style::Style,
};

/// Half the handle's size in logical pixels (Material's 22 dp handle).
const RADIUS: f32 = 11.;
/// Touch radius around a handle's center: a 48 dp target.
const TARGET: f32 = 24.;
/// Seconds the caret handle stays after the last touch on the field.
const CARET_TIMEOUT: f64 = 4.;

/// Which handles the field shows.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Handles {
    #[default]
    Hidden,
    /// The insertion handle under the caret, since this time.
    Caret { since: f64 },
    /// Handles at both ends of the selection.
    Selection,
}

/// Where the handles point: the bottom of the caret at the selection's
/// start and end, in window pixels, when that spot is visible.
#[derive(Clone, Copy, Default)]
pub(super) struct Anchors {
    pub start: Option<Vector>,
    pub end: Option<Vector>,
}

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Caret,
    Start,
    End,
}

impl Which {
    /// The handle's body: a square whose corner toward the text is sharp.
    fn body(self, point: Vector) -> (Rect, CornerRadii) {
        let size = 2. * RADIUS;
        let round = |sharp_left: bool| CornerRadii {
            top_left: if sharp_left { 0. } else { RADIUS },
            top_right: if sharp_left { RADIUS } else { 0. },
            bottom_right: RADIUS,
            bottom_left: RADIUS,
        };
        match self {
            // Below and left of the start: the sharp corner is top right.
            Which::Start => (Rect::new(point.x - size, point.y, size, size), round(false)),
            Which::End => (Rect::new(point.x, point.y, size, size), round(true)),
            // Drawn as the end handle rotated 45° about the point.
            Which::Caret => (Rect::new(point.x, point.y, size, size), round(true)),
        }
    }

    fn center(self, point: Vector) -> Vector {
        match self {
            Which::Start => point + vec2(-RADIUS, RADIUS),
            Which::End => point + vec2(RADIUS, RADIUS),
            Which::Caret => point + vec2(0., RADIUS * std::f32::consts::SQRT_2),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pointer: PointerId,
    which: Which,
    /// The selection end that stays put while the other is dragged.
    fixed: usize,
    /// Added to the touch position to find the spot the handle points at.
    aim: Vector,
}

/// The handles visible now, with the spot each points at.
fn visible(field: &Field) -> Vec<(Which, Vector)> {
    let state = field.state.borrow();
    let anchors = field.anchors.get();
    let collapsed = state.value.selection.is_collapsed();
    if !state.focused {
        return Vec::new();
    }
    match state.handles {
        Handles::Hidden => Vec::new(),
        Handles::Caret { since } => {
            let fresh = miniquad::date::now() - since < CARET_TIMEOUT || field.drag.get().is_some();
            match anchors.end {
                Some(point) if collapsed && fresh => vec![(Which::Caret, point)],
                _ => Vec::new(),
            }
        }
        Handles::Selection if !collapsed => [(Which::Start, anchors.start), (Which::End, anchors.end)]
            .into_iter()
            .filter_map(|(which, point)| point.map(|point| (which, point)))
            .collect(),
        Handles::Selection => Vec::new(),
    }
}

fn handle_at(field: &Field, position: Vector) -> Option<(Which, Vector)> {
    visible(field)
        .into_iter()
        .filter(|(which, point)| (which.center(*point) - position).length() <= TARGET)
        .min_by(|a, b| {
            let distance = |(which, point): &(Which, Vector)| (which.center(*point) - position).length();
            distance(a).total_cmp(&distance(b))
        })
}

fn pointer(field: &Rc<Field>, event: &PointerEvent) {
    let position = event.position();
    match event.action() {
        PointerAction::Down => {
            let Some((which, point)) = handle_at(field, position) else {
                return;
            };
            let selection = field.state.borrow().value.selection;
            let fixed = match which {
                Which::Start => selection.end(),
                Which::End | Which::Caret => selection.start(),
            };
            // Aim at the middle of the line above the handle, not the finger.
            let line = field.buffer.borrow().metrics().line_height;
            field.drag.set(Some(Drag {
                pointer: event.pointer_id(),
                which,
                fixed,
                aim: point - position - vec2(0., line / 2.),
            }));
            field.hide_text_menu();
        }
        PointerAction::Move => {
            let Some(drag) = field.drag.take() else {
                return;
            };
            if drag.pointer == event.pointer_id() {
                let target = field.window_to_field(position + drag.aim);
                let offset = super::hit(field, target);
                let selection = match drag.which {
                    Which::Caret => TextSelection::caret(offset),
                    // The other end stays; never collapse a selection.
                    _ if offset == drag.fixed => field.state.borrow().value.selection,
                    _ => TextSelection::new(drag.fixed, offset),
                };
                field.set_selection(selection);
                let mut state = field.state.borrow_mut();
                if let Handles::Caret { .. } = state.handles {
                    state.handles = Handles::Caret { since: miniquad::date::now() };
                }
            }
            field.drag.set(Some(drag));
        }
        PointerAction::Up | PointerAction::Cancel => {
            if field.drag.take().is_some() && !field.state.borrow().value.selection.is_collapsed() {
                field.request_text_menu();
            }
        }
    }
}

/// The layer that draws and drags the handles of `field`. Keep the returned
/// placeholder alive as long as the field.
pub(super) fn layer(field: Weak<Field>, color: Prop<Brush>) -> Node {
    teleport(Layer::Popover, move || {
        Node::leaf(Style::new(), move |style| {
            crate::node::NodeInner::with_mut(|node| node.keeps_focus = true);
            let hit = field.clone();
            set_hit_test_fn(Rc::new(move |node: NodeRef, position: Vector, result: &mut HitTestResult| {
                if let Some(field) = hit.upgrade()
                    && handle_at(&field, position).is_some()
                {
                    result.hit_self(node);
                }
            }));
            let paint = use_paint(style);
            let draw = field.clone();
            style.on_render.append(move |_| {
                let Some(field) = draw.upgrade() else {
                    return;
                };
                let handles = visible(&field);
                if handles.is_empty() {
                    return;
                }
                let brush = color.get_clone();
                for (which, point) in handles {
                    let (rect, radii) = which.body(point);
                    let fill = || {
                        paint.draw(|p| p.fill_shaped_rect(rect, radii, CornerShape::Round, brush.shader(rect)));
                    };
                    if which == Which::Caret {
                        let turn = Matrix::from_translation(point)
                            * Matrix::from_angle(FRAC_PI_4)
                            * Matrix::from_translation(-point);
                        crate::paint::with_transform(turn, fill);
                    } else {
                        fill();
                    }
                }
            });
            let events = field.clone();
            style.on_pointer_event.append(move |event| {
                if let Some(field) = events.upgrade() {
                    pointer(&field, event);
                }
            });
        })
    })
    .into_node()
}
