//! Scenes: the playground itself is one Scene of an App, and the Scenes page
//! pushes a rebuild of Phira's interface on top of it (see [`phira`]); from
//! Phira, the input-offset calibration screen (custom drawing and raw input)
//! pushes a third Scene and returns its result. The component lab is
//! Phira's Scene with a canvas of its parts, for mockups, instead of its
//! pages.
//!
//! UI callbacks have no `SceneContext`. They queue stack requests with
//! [`request`]; the top Scene applies them in its next `update`. Toasts are
//! drawn by the App's overlay (see `run` in lib.rs), so they stay on screen
//! while Scenes change.
mod calibration;
mod effect;
mod phira;

pub use effect::Effect;

use super::controls::*;
use macroquad::prelude::{Color as MqColor, draw_rectangle};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneEvent, SceneFrame, SceneRender, SceneResult,
    SceneRoot,
};
use std::cell::RefCell;

const PAGE: &str = "Scenes";

type Request = Box<dyn FnOnce(&mut SceneContext<'_>)>;

mue::core::local! {
    static REQUESTS: RefCell<Vec<Request>> = RefCell::default();
    static EFFECT: Signal<Effect> = Scope::null().run(|| signal(Effect::Slide));
    /// The calibrated input offset in milliseconds, shared by the scenes.
    static OFFSET: Signal<f32> = Scope::null().run(|| signal(0.));
}

/// Queue a Scene-stack request from a UI callback.
pub fn request(f: impl FnOnce(&mut SceneContext<'_>) + 'static) {
    REQUESTS.with(|requests| requests.borrow_mut().push(Box::new(f)));
}

/// Apply queued requests (the last stack request of a frame wins).
fn apply_requests(ctx: &mut SceneContext<'_>) {
    let requests = REQUESTS.with(|requests| std::mem::take(&mut *requests.borrow_mut()));
    for request in requests {
        request(ctx);
    }
}

/// The transition picked on the Scenes page.
pub fn effect() -> Signal<Effect> {
    EFFECT.with(|effect| *effect)
}

pub fn offset() -> Signal<f32> {
    OFFSET.with(|offset| *offset)
}

/// Push `scene` with the selected effect.
pub fn push(ctx: &mut SceneContext<'_>, scene: impl Scene + 'static) {
    let request = ctx.push(scene);
    match effect().get_untracked().transition(true) {
        Some(transition) => {
            request.transition(transition);
        }
        None => {
            request.without_transition();
        }
    }
}

/// Pop the top Scene with the selected effect, returning a calibrated
/// offset (milliseconds) to the Scene below if there is one.
pub fn pop(ctx: &mut SceneContext<'_>, result: Option<f32>) {
    let request = match result {
        Some(result) => ctx.pop_with_result(result),
        None => ctx.pop(),
    };
    match effect().get_untracked().transition(false) {
        Some(transition) => {
            request.transition(transition);
        }
        None => {
            request.without_transition();
        }
    }
}

/// A Scene showing one Node tree, which applies queued requests. The
/// playground runs in one of these.
pub struct UiScene {
    root: Node,
}

impl UiScene {
    pub fn new(root: Node) -> Self {
        Self { root }
    }
}

impl Scene for UiScene {
    fn event(&mut self, event: SceneEvent<'_>, _ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        if let SceneEvent::Returned(result) = event {
            receive(result);
        }
        Ok(())
    }

    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        apply_requests(ctx);
        Ok(())
    }

    fn layout(&mut self, frame: &SceneFrame, roots: &mut Vec<SceneRoot>) -> CallbackResult<()> {
        roots.push(SceneRoot::new(*self.root, frame.viewport));
        Ok(())
    }

    fn render(&mut self, render: &mut SceneRender<'_>) -> CallbackResult<()> {
        render.draw(*self.root)?;
        Ok(())
    }
}

/// Fill the window behind a Scene's UI; pictures for transitions must be
/// opaque.
fn clear(frame: &SceneFrame, color: MqColor) {
    let v = frame.viewport;
    draw_rectangle(v.x, v.y, v.w, v.h, color);
}

/// Take a calibration result returned to the Scene below: store it and
/// confirm with a toast (drawn by the App's overlay, so it stays through the
/// return transition).
fn receive(result: SceneResult) {
    if let Ok(ms) = result.downcast::<f32>() {
        offset().set(*ms);
        toast(format!("Offset set to {:+.0} ms", *ms))
            .status(AlertStatus::Success)
            .duration(Some(3.))
            .show();
    }
}

pub fn page() -> Node {
    let offset = offset();
    page_body((
        card(
            "Scene stack",
            (
                para(
                    "The playground is a Scene. Open Phira to push a second Scene with its own UI; \
                     its offset calibration (Settings, or Adjust offset on a chart) pushes a third \
                     and returns its result when you leave it.",
                ),
                field(
                    "Transition",
                    picker(Effect::ALL.to_vec(), effect()),
                ),
                row((
                    button("Open Phira")
                        .primary(true)
                        .on_activate(|| {
                            phira::turn_landscape();
                            request(|ctx| push(ctx, phira::PhiraScene::new()));
                        }),
                    button("Component lab")
                        .variant(ButtonVariant::Outline)
                        .on_activate(|| {
                            phira::turn_landscape();
                            request(|ctx| push(ctx, phira::PhiraScene::lab()));
                        }),
                )),
                mono(rstr!("offset {offset:+.0} ms")),
                hint(
                    "Slide, Crossfade, Blur, and Turbulence blend complete pictures of both \
                     Scenes (composite); Sweep draws over the live Scenes and switches while they \
                     are covered (overlay, AroundSwitch). Back, Escape, or the buttons in each Scene return.",
                ),
            ),
        ),
        card(
            "Across Scenes",
            (
                para(
                    "Toasts live in the App's overlay, above every Scene and transition. Show one, \
                     then open Phira: it stays on screen.",
                ),
                row((
                    button("Show toast")
                        .variant(ButtonVariant::Outline)
                        .on_activate(|| {
                            toast("Saved to the cloud")
                                .description("This toast outlives the Scene switch.")
                                .status(AlertStatus::Success)
                                .duration(Some(6.))
                                .show();
                        }),
                    button("Toast, then open")
                        .variant(ButtonVariant::Outline)
                        .on_activate(|| {
                            toast("Opening Phira").duration(Some(3.)).show();
                            phira::turn_landscape();
                            request(|ctx| push(ctx, phira::PhiraScene::new()));
                        }),
                )),
            ),
        ),
        checklist(
            PAGE,
            &[
                "Each transition plays on open and in reverse on return",
                "The page keeps its scroll position after returning",
                "Back and Escape leave the top Scene first, then return here",
                "A toast stays on screen during a transition",
                "Calibration returns its offset to Phira; Settings > Audio shows it",
                "The beat counter in calibration ignores taps (a second root without input)",
                "Phira: home cards tilt like one plane; the Play card leans toward the finger",
                "Phira: online tabs show skeleton cards in the cards' layout, then real charts",
                "Phira: card strips show AP (gold) and FC (blue)",
                "Phira: a chart card grows into its song screen and shrinks back on Back",
                "Phira: leaderboard avatars open profiles; Follow switches on the spot",
                "Phira: Play, set the sliders, Finish: the results reveal the art and count up",
                "Phira: Report builds the request and does not send it",
                "Phira: Studio shows the review history on a timeline",
                "Component lab: parts drag, box-select, resize, and turn; Ctrl+Z undoes; Try it lets the tabs switch",
            ],
        ),
    ))
}
