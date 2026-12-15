//! The canvas: the viewport that pans, zooms, and selects with a drag, and
//! each part with its bounding box.

use super::kinds::{Look, Resize, build};
use super::{GRID, Lab, Part};
use super::super::{ink, paper};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::{
        gesture::{GesturePhase, PanEvent, PinchEvent},
        pointer::{ButtonState, PointerAction},
        wheel::WheelEvent,
    },
    math::Vector,
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt, Transform, TransformOp, TransformOrigin, percent, px},
};
use std::{cell::Cell, rc::Rc};

mue::core::local! {
    /// When the last press on a part (or its box) began, so the viewport
    /// under it can tell that press from one on empty space.
    static PART_PRESS: Cell<f32> = const { Cell::new(-1.) };
    /// Whether the last press landed on empty space, and whether a drag
    /// from it pans rather than selects.
    static EMPTY_PRESS: Cell<bool> = const { Cell::new(false) };
    static PANNING: Cell<bool> = const { Cell::new(false) };
}

/// Whether a press pans the view wherever it lands: the middle or right
/// button, or any button with Space held.
fn pans(event: &mue_macroquad::input::pointer::PointerEvent) -> bool {
    macroquad::input::is_key_down(macroquad::input::KeyCode::Space) || event.button_state().intersects(ButtonState::SECONDARY | ButtonState::TERTIARY)
}

/// Pan the view by a drag's `event`, from where it was when the drag
/// began (kept in `from`).
fn drag_view(lab: Lab, from: &Cell<Vector>, event: &PanEvent) {
    match event.phase {
        GesturePhase::Start => from.set(lab.pan.get_untracked()),
        _ => lab.pan.set(from.get() + event.translation),
    }
}

fn shift_down() -> bool {
    use macroquad::input::{KeyCode, is_key_down};
    is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift)
}

fn rotate(v: Vector, degrees: f32) -> Vector {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Vector::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

/// A part where it sits on the canvas: a press selects it (with Shift, adds
/// or removes it), a drag moves the selection. A panning press on it pans
/// the view instead, as it would on empty space.
fn placed(part: Part, lab: Lab) -> Node {
    let chosen = computed(move |_| lab.selected.get_clone().contains(&part.id));
    let look = computed(move |_| Look {
        text: part.text.get_clone(),
        value: part.value.get_clone(),
        icon: part.icon.get(),
        variant: part.variant.get(),
        width: part.w.get().round(),
        height: part.h.get().round(),
    });
    let starts: Rc<std::cell::RefCell<Vec<(Part, f32, f32)>>> = Rc::default();
    let pan_from = Rc::new(Cell::new(Vector::ZERO));
    let resize = part.kind.resize();
    let mut wrapper = flexbox().node_handle(part.node).style(style! { position: absolute; }).inset_left(part.x).inset_top(part.y);
    if resize != Resize::Scale {
        wrapper = wrapper.width(part.w);
    }
    if resize == Resize::Both {
        wrapper = wrapper.height(part.h);
    }
    // Controls take presses while trying the mockup out; everything else is
    // covered, so a press always lands on the part itself.
    let shielded = computed(move |_| !(lab.trying.get() && part.kind.interactive()));
    let boxed = computed(move |_| chosen.get() && !lab.trying.get());
    let single = computed(move |_| boxed.get() && lab.selected.get_clone().len() == 1);
    wrapper
        .transform_list(computed(move |_| {
            let s = part.scale.get();
            Transform(vec![TransformOp::Rotate(part.angle.get().to_radians()), TransformOp::Scale(s, s)])
        }))
        .on_pointer_event(move |event| {
            if event.action() != PointerAction::Down || (lab.trying.get_untracked() && part.kind.interactive()) {
                return;
            }
            PART_PRESS.set(event.time());
            mue_macroquad::input::focus::blur();
            PANNING.set(pans(event));
            if PANNING.get() {
                return;
            }
            if shift_down() {
                lab.toggle(part.id);
            } else if !chosen.get_untracked() {
                lab.select_only(part.id);
            }
        })
        .on_pan(move |event: &PanEvent| {
            if lab.trying.get_untracked() {
                return;
            }
            if PANNING.get() {
                drag_view(lab, &pan_from, event);
                return;
            }
            match event.phase {
                GesturePhase::Start => {
                    lab.commit();
                    *starts.borrow_mut() = lab.chosen_untracked().into_iter().map(|p| (p, p.x.get_untracked(), p.y.get_untracked())).collect();
                }
                GesturePhase::Update | GesturePhase::End => {
                    let d = event.translation / lab.zoom.get_untracked();
                    for &(p, x, y) in starts.borrow().iter() {
                        p.x.set(lab.snap(x + d.x));
                        p.y.set(lab.snap(y + d.y));
                    }
                }
                GesturePhase::Cancel => {}
            }
        })
        .children((
            keyed(look, move |look| build(part.kind, look)),
            keyed(shielded, |on| {
                if *on { flexbox().style(style! { position: absolute; inset: 0px; }).into_node() } else { flexbox().style(style! { position: absolute; }).into_node() }
            }),
            frame(part, boxed),
            keyed(single, move |on| if *on { handles(part, lab) } else { flexbox().style(style! { position: absolute; }).into_node() }),
        ))
        .into_node()
}

/// The outline of a selected part, a little outside it so it never moves it.
fn frame(part: Part, shown: ReadSignal<bool>) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: -4px; border-radius: 5px; pointer-events: none; transition: 140ms ease-out; })
        .outline(computed(move |_| px(1.5 / part.scale.get())), paper(0.85), px(0.))
        .opacity(shown.map(|on| if on { 1. } else { 0. }))
        .into_node()
}

/// The bounding box's handles: a corner resizes (or scales) the part from
/// the opposite corner, and the knob above it turns it (with Shift, in
/// 15° steps).
fn handles(part: Part, lab: Lab) -> Node {
    let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(sx, sy)| corner(part, lab, sx, sy));
    let knob = knob(part, lab);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            corners.into_iter().collect::<Vec<_>>(),
            flexbox()
                .style(style! { position: absolute; top: -22px; width: 1.5px; height: 18px; pointer-events: none; })
                .style(style! { left: 50%; margin-left: -0.75px; })
                .background(paper(0.85)),
            knob,
        ))
        .into_node()
}

/// What a press on a handle needs: the press counts as one on the part.
fn mark_press(event: &mue_macroquad::input::pointer::PointerEvent) {
    if event.action() == PointerAction::Down {
        PART_PRESS.set(event.time());
    }
}

fn handle_dot(size: f32) -> FlexboxBuilder {
    flexbox()
        .style(style! { position: absolute; border-radius: 3px; })
        .width(size)
        .height(size)
        .background(paper(1.))
        .outline(px(1.), Brush::Solid(Color::new(0., 0., 0., 0.45)), px(0.))
}

fn corner(part: Part, lab: Lab, sx: f32, sy: f32) -> Node {
    let size = 11.;
    // The part as the drag found it: position, layout size, scale, and the
    // corner that stays put, on the canvas.
    let start = Rc::new(Cell::new((Vector::ZERO, (0_f32, 0_f32), 1_f32, Vector::ZERO)));
    let mut dot = handle_dot(size);
    let off = px(-size * 0.5 - 4.);
    dot = if sx < 0. { dot.inset_left(off) } else { dot.inset_right(off) };
    dot = if sy < 0. { dot.inset_top(off) } else { dot.inset_bottom(off) };
    dot.on_pointer_event(mark_press)
        .on_pan(move |event: &PanEvent| match event.phase {
            GesturePhase::Start => {
                lab.commit();
                let (w, h) = part.layout_size();
                let s = part.scale.get_untracked();
                let origin = Vector::new(part.x.get_untracked(), part.y.get_untracked());
                let center = origin + Vector::new(w, h) * 0.5;
                let anchor = center + rotate(Vector::new(-sx * w * s, -sy * h * s) * 0.5, part.angle.get_untracked());
                start.set((origin, (w, h), s, anchor));
            }
            GesturePhase::Update | GesturePhase::End => {
                let (_, (w0, h0), s0, anchor) = start.get();
                let angle = part.angle.get_untracked();
                let d = rotate(event.translation / lab.zoom.get_untracked(), -angle);
                let (lw, lh, seen) = match part.kind.resize() {
                    Resize::Both => {
                        let (w, h) = ((w0 + sx * d.x).max(8.).round(), (h0 + sy * d.y).max(8.).round());
                        part.w.set(w);
                        part.h.set(h);
                        (w, h, Vector::new(w, h))
                    }
                    Resize::Width => {
                        let w = (w0 + sx * d.x).max(8.).round();
                        part.w.set(w);
                        (w, h0, Vector::new(w, h0))
                    }
                    Resize::Scale => {
                        let grow = ((w0 * s0 + sx * d.x) / (w0 * s0).max(1.) + (h0 * s0 + sy * d.y) / (h0 * s0).max(1.)) * 0.5;
                        let s = (s0 * grow).clamp(0.2, 8.);
                        part.scale.set(s);
                        (w0, h0, Vector::new(w0, h0) * s)
                    }
                };
                let center = anchor + rotate(Vector::new(sx * seen.x, sy * seen.y) * 0.5, angle);
                part.x.set((center.x - lw * 0.5).round());
                part.y.set((center.y - lh * 0.5).round());
            }
            GesturePhase::Cancel => {}
        })
        .into_node()
}

fn knob(part: Part, lab: Lab) -> Node {
    let size = 12.;
    let center = Rc::new(Cell::new(Vector::ZERO));
    handle_dot(size)
        .style(style! { border-radius: 999px; top: -30px; left: 50%; })
        .style(style! { margin-left: {px(-size * 0.5)}; })
        .on_pointer_event(mark_press)
        .on_pan(move |event: &PanEvent| match event.phase {
            GesturePhase::Start => {
                lab.commit();
                let (w, h) = part.layout_size();
                let world = Vector::new(part.x.get_untracked() + w * 0.5, part.y.get_untracked() + h * 0.5);
                center.set(lab.pan.get_untracked() + world * lab.zoom.get_untracked());
            }
            GesturePhase::Update | GesturePhase::End => {
                let to = event.position - center.get();
                let mut angle = to.y.atan2(to.x).to_degrees() + 90.;
                if shift_down() {
                    angle = (angle / 15.).round() * 15.;
                }
                part.angle.set(angle.rem_euclid(360.));
            }
            GesturePhase::Cancel => {}
        })
        .into_node()
}

/// Lines every [`GRID`] px over the canvas.
fn grid_lines(shown: Signal<bool>) -> Node {
    let (w, h) = (CANVAS.0, CANVAS.1);
    let mut path = String::new();
    for i in 0..=(w / GRID) as usize {
        path.push_str(&format!("M{} 0V{h}", i as f32 * GRID));
    }
    for i in 0..=(h / GRID) as usize {
        path.push_str(&format!("M0 {}H{w}", i as f32 * GRID));
    }
    mue_macroquad::node::path(mue_macroquad::paint::path::PathData::parse(&path).expect("a valid path"))
        .view_box(mue_macroquad::math::Rect::new(0., 0., w, h))
        .stroke(Brush::Solid(Color::new(1., 1., 1., 0.06)))
        .stroke_width(1.)
        .style(style! { position: absolute; left: 0px; top: 0px; pointer-events: none; transition: 200ms ease-out; })
        .width(w)
        .height(h)
        .opacity(shown.map(|on| if on { 1. } else { 0. }))
        .into_node()
}

/// The canvas's size; its grid covers this much.
const CANVAS: (f32, f32) = (3840., 2160.);

/// Select the parts the box from `a` to `b` (on the screen) touches; with
/// Shift, add them to the selection.
fn select_in(lab: Lab, a: Vector, b: Vector) {
    let (pan, zoom) = (lab.pan.get_untracked(), lab.zoom.get_untracked());
    let (lo, hi) = ((a.min(b) - pan) / zoom, (a.max(b) - pan) / zoom);
    let hit: Vec<u32> = lab
        .parts
        .get_clone_untracked()
        .iter()
        .filter(|p| {
            let (w, h) = p.layout_size();
            let s = p.scale.get_untracked();
            let center = Vector::new(p.x.get_untracked() + w * 0.5, p.y.get_untracked() + h * 0.5);
            let half = Vector::new(w, h) * (0.5 * s);
            center.x + half.x >= lo.x && center.x - half.x <= hi.x && center.y + half.y >= lo.y && center.y - half.y <= hi.y
        })
        .map(|p| p.id)
        .collect();
    if shift_down() {
        lab.selected.update(|s| *s = s.iter().copied().chain(hit.into_iter().filter(|id| !s.contains(id))).collect());
    } else {
        lab.selected.set(hit.into());
    }
}

/// The viewport: a press on empty space lets go of the selection; a drag
/// there selects with a box, or pans (see [`pans`]); the wheel pans, and with Ctrl, or a pinch, zooms.
fn viewport(lab: Lab) -> Node {
    let pan_from = Rc::new(Cell::new(Vector::ZERO));
    let pinch_from = Rc::new(Cell::new(1_f32));
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .on_pointer_event(move |event| {
            if event.action() != PointerAction::Down {
                return;
            }
            EMPTY_PRESS.set(PART_PRESS.get() != event.time());
            if !EMPTY_PRESS.get() {
                return;
            }
            mue_macroquad::input::focus::blur();
            PANNING.set(pans(event));
            if !PANNING.get() && !shift_down() {
                lab.selected.set(Rc::from([]));
            }
        })
        .on_pan(move |event: &PanEvent| {
            // A drag that began on a part moves the part instead.
            if !EMPTY_PRESS.get() {
                return;
            }
            if PANNING.get() {
                drag_view(lab, &pan_from, event);
                return;
            }
            let from = event.position - event.translation;
            match event.phase {
                GesturePhase::Start | GesturePhase::Update => lab.marquee.set(Some((from, event.position))),
                GesturePhase::End => {
                    lab.marquee.set(None);
                    select_in(lab, from, event.position);
                }
                GesturePhase::Cancel => lab.marquee.set(None),
            }
        })
        .on_wheel_event(move |event: &WheelEvent| {
            use macroquad::input::{KeyCode, is_key_down};
            let d = event.remaining_delta();
            if d == Vector::ZERO {
                return;
            }
            event.consume_delta(d);
            if is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) {
                lab.zoom_at(lab.zoom.get_untracked() * 1.12_f32.powf(d.y.signum()), event.position);
            } else if shift_down() {
                lab.pan.update(|p| p.x += d.y * 60.);
            } else {
                lab.pan.update(|p| *p += Vector::new(d.x, d.y) * 60.);
            }
        })
        .on_pinch(move |event: &PinchEvent| match event.phase {
            GesturePhase::Start => pinch_from.set(lab.zoom.get_untracked()),
            _ => lab.zoom_at(pinch_from.get() * event.scale, event.center),
        })
        .children(world(lab))
        .into_node()
}

/// The canvas itself, moved and scaled by the view.
fn world(lab: Lab) -> Node {
    flexbox()
        .node_handle(lab.world)
        .style(style! { position: absolute; left: 0px; top: 0px; })
        .width(CANVAS.0)
        .height(CANVAS.1)
        .transform_origin(TransformOrigin(percent(0.), percent(0.)))
        .transform_list(computed(move |_| {
            let (pan, zoom) = (lab.pan.get(), lab.zoom.get());
            Transform(vec![TransformOp::Translate(px(pan.x), px(pan.y)), TransformOp::Scale(zoom, zoom)])
        }))
        .children((grid_lines(lab.grid), map_keyed(lab.parts, |p: &Part| p.id, move |p| placed(*p, lab))))
        .into_node()
}

/// The box a drag on empty space selects with.
fn marquee(lab: Lab) -> Node {
    let rect = lab.marquee.map(|m| m.map(|(a, b)| (a.min(b), (a - b).abs())));
    flexbox()
        .style(style! { position: absolute; pointer-events: none; border-radius: 3px; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)))
        .outline(px(1.), paper(0.6), px(-1.))
        .inset_left(rect.map(|r| px(r.map_or(0., |r| r.0.x))))
        .inset_top(rect.map(|r| px(r.map_or(0., |r| r.0.y))))
        .width(rect.map(|r| r.map_or(0., |r| r.1.x)))
        .height(rect.map(|r| r.map_or(0., |r| r.1.y)))
        .opacity(rect.map(|r| if r.is_some() { 1. } else { 0. }))
        .into_node()
}

/// What the canvas sits on: Phira's background, or one of the solid
/// [`super::BACKDROPS`] (`choice` 1 and up).
fn backdrop(choice: Signal<usize>) -> Node {
    let fill = keyed(choice, |&choice| match super::BACKDROPS.get(choice) {
        Some(&(_, Some(gray))) => flexbox()
            .style(style! { position: absolute; inset: 0px; })
            .background(Brush::Solid(Color::new(gray, gray, gray + 0.012, 1.)))
            .into_node(),
        _ => super::super::background(),
    });
    flexbox().style(style! { position: absolute; inset: 0px; }).children(fill).into_node()
}

pub fn view(lab: Lab) -> Node {
    flexbox()
        .style(style! { width: 100%; height: 100%; })
        .children(mue_macroquad::inherit::provide_foreground(computed(|_| ink(1.)), move || {
            flexbox()
                .style(style! { position: absolute; inset: 0px; overflow: hidden; })
                .children((backdrop(lab.backdrop), viewport(lab), marquee(lab), super::panels::view(lab)))
                .into_node()
        }).into_node())
        .into_node()
}
