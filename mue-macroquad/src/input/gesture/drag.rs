use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::GesturePhase;
use crate::{
    app::runtime::{TimeoutHandle, set_timeout},
    hook::CallbackList,
    input::gesture::Gesture,
    input::pointer::{ClaimToken, PointerAction, PointerEvent, PointerId},
    math::Vector,
};

/// A drag that starts with a press held still: what lifts an item to move
/// it, as on a phone's home screen. Positions are in screen pixels.
#[derive(Debug, Clone, Copy)]
pub struct DragEvent {
    pub phase: GesturePhase,
    pub pointer_id: PointerId,
    pub position: Vector,
    /// Displacement from where the drag started (the held press).
    pub translation: Vector,
    /// Displacement since the previous callback.
    pub delta: Vector,
}

/// Recognizes a press held within `threshold` px for `duration` seconds,
/// then follows the pointer until it lifts. Moving before the hold ends
/// leaves the press to others (a scroll area scrolls), so a list of
/// draggable items still scrolls.
pub struct DragGesture {
    threshold: f32,
    duration: f32,
    /// The pressed pointer and where it went down.
    active: Option<(PointerId, Vector)>,
    handle: Option<TimeoutHandle>,
    /// Set once the hold ends and the press is claimed.
    started: Rc<Cell<bool>>,
    /// The latest position, for the hold's Start and each delta.
    last: Rc<Cell<Vector>>,
    pub(crate) on_drag: Rc<RefCell<CallbackList<DragEvent>>>,
}

impl Default for DragGesture {
    fn default() -> Self {
        Self::new(10.0, 0.4)
    }
}

impl DragGesture {
    pub fn new(threshold: f32, duration: f32) -> Self {
        assert!(threshold.is_finite() && threshold >= 0.0);
        Self {
            threshold,
            duration,
            active: None,
            handle: None,
            started: Rc::default(),
            last: Rc::default(),
            on_drag: Rc::new(RefCell::new(CallbackList::default())),
        }
    }

    fn emit(&self, phase: GesturePhase, position: Vector) {
        let Some((pointer_id, origin)) = self.active else { return };
        let delta = position - self.last.get();
        self.last.set(position);
        self.on_drag.borrow_mut().invoke(&DragEvent {
            phase,
            pointer_id,
            position,
            translation: position - origin,
            delta,
        });
    }

    fn reset(&mut self) {
        self.active = None;
        self.started.set(false);
        if let Some(handle) = self.handle.take() {
            handle.cancel();
        }
    }
}

impl Drop for DragGesture {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.cancel();
        }
    }
}

impl Gesture for DragGesture {
    fn on_event(&mut self, event: &PointerEvent, token: &ClaimToken) {
        let Some((id, origin)) = self.active else {
            if event.action() != PointerAction::Down {
                token.dismiss();
                return;
            }
            let pointer_id = event.pointer_id();
            let at = event.position();
            self.active = Some((pointer_id, at));
            self.started.set(false);
            self.last.set(at);
            self.handle = Some(set_timeout(self.duration, {
                let token = token.clone();
                let started = self.started.clone();
                let last = self.last.clone();
                let on_drag = self.on_drag.clone();
                move || {
                    if token.claim() {
                        started.set(true);
                        let position = last.get();
                        on_drag.borrow_mut().invoke(&DragEvent {
                            phase: GesturePhase::Start,
                            pointer_id,
                            position,
                            translation: position - at,
                            delta: Vector::new(0., 0.),
                        });
                    }
                }
            }));
            return;
        };
        if id != event.pointer_id() {
            return;
        }
        match event.action() {
            PointerAction::Down => {}
            PointerAction::Move => {
                if self.started.get() {
                    self.emit(GesturePhase::Update, event.position());
                } else if (event.position() - origin).length() > self.threshold {
                    // Moved before the hold ended: not a drag.
                    self.reset();
                    token.dismiss();
                } else {
                    self.last.set(event.position());
                }
            }
            PointerAction::Up | PointerAction::Cancel => {
                if self.started.get() {
                    let phase = if event.action() == PointerAction::Up { GesturePhase::End } else { GesturePhase::Cancel };
                    self.emit(phase, event.position());
                }
                self.reset();
                token.dismiss();
            }
        }
    }

    fn on_rejected(&mut self, pointer_id: PointerId) {
        if self.active.is_some_and(|(id, _)| id == pointer_id) {
            if self.started.get() {
                self.emit(GesturePhase::Cancel, self.last.get());
            }
            self.reset();
        }
    }
}
