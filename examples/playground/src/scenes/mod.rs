//! Scenes: the playground itself is one Scene of an App, and the Scenes page
//! pushes others on top of it: a rhythm-game home screen, and from there an
//! input-offset calibration screen with custom drawing and raw input; and a
//! complete rhythm-game client (see [`rhythm`]) with menus, play, and results.
//!
//! UI callbacks have no `SceneContext`. They queue stack requests with
//! [`request`]; the top Scene applies them in its next `update`. Toasts are
//! drawn by the App's overlay (see `run` in lib.rs), so they stay on screen
//! while Scenes change.
mod calibration;
mod home;
mod rhythm;

use super::controls::*;
use macroquad::prelude::{
    Color as MqColor, DrawTextureParams, draw_poly, draw_rectangle, draw_texture_ex, vec2,
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneEvent, SceneFrame, SceneRender, SceneResult,
    SceneRoot, SceneTransition,
    TransitionPhase, TransitionTiming, motion::transition::Transition,
};
use std::cell::RefCell;

const PAGE: &str = "Scenes";

type Request = Box<dyn FnOnce(&mut SceneContext<'_>)>;

thread_local! {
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

/// How a push or pop is animated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Instant,
    Crossfade,
    Slide,
    Wipe,
}

impl Effect {
    /// The effect for a push (`forward`) or the pop that undoes it.
    pub fn transition(self, forward: bool) -> Option<SceneTransition> {
        match self {
            Self::Instant => None,
            Self::Crossfade => Some(SceneTransition::crossfade(Transition::ease(0.3))),
            // Both complete pictures move: a composite.
            Self::Slide => Some(SceneTransition::composite(
                Transition::ease_out(0.35),
                move |frame, pictures| {
                    let v = frame.viewport;
                    let shift = if forward { -v.w } else { v.w } * frame.progress;
                    let enter = if forward { v.w } else { -v.w } * (1. - frame.progress);
                    for (texture, x, tint) in [
                        (pictures.from, shift * 0.3, 1. - 0.4 * frame.progress),
                        (pictures.to, enter, 1.),
                    ] {
                        draw_texture_ex(
                            texture,
                            v.x + x,
                            v.y,
                            MqColor::new(tint, tint, tint, 1.),
                            DrawTextureParams {
                                dest_size: Some(vec2(v.w, v.h)),
                                flip_y: true,
                                ..Default::default()
                            },
                        );
                    }
                    Ok(())
                },
            )),
            // Drawn over the live Scenes, no pictures: a circle covers the
            // old Scene, the switch happens under it, and it uncovers the new.
            Self::Wipe => Some(SceneTransition::overlay(
                TransitionTiming::AroundSwitch {
                    exit: Transition::ease_in(0.25),
                    enter: Transition::ease_out(0.3),
                },
                |frame| {
                    let v = frame.viewport;
                    let reach = (v.w * v.w + v.h * v.h).sqrt() / 2. + 2.;
                    let cover = match frame.phase {
                        TransitionPhase::BeforeSwitch => frame.progress,
                        TransitionPhase::AfterSwitch => 1. - frame.progress,
                    };
                    let (cx, cy) = (v.x + v.w / 2., v.y + v.h / 2.);
                    draw_poly(cx, cy, 96, reach * cover, 0., MqColor::from_rgba(56, 112, 214, 255));
                    draw_poly(cx, cy, 96, reach * cover * 0.7, 0., MqColor::from_rgba(24, 28, 40, 255));
                    Ok(())
                },
            )),
        }
    }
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

/// Replace the top Scene with `scene`, using the selected effect.
pub fn replace(ctx: &mut SceneContext<'_>, scene: impl Scene + 'static) {
    let request = ctx.replace(scene);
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
                    "The playground is a Scene. Open the game demo to push a second Scene with \
                     its own UI and drawing; from there, the calibration screen pushes a third \
                     and returns its result when you leave it.",
                ),
                field(
                    "Transition",
                    picker(
                        vec![
                            ("Slide", Effect::Slide),
                            ("Crossfade", Effect::Crossfade),
                            ("Wipe", Effect::Wipe),
                            ("None", Effect::Instant),
                        ],
                        effect(),
                    ),
                ),
                row((
                    button("Open game demo")
                        .primary(true)
                        .on_activate(|| request(|ctx| push(ctx, home::HomeScene::new()))),
                    button("Open rhythm client")
                        .variant(ButtonVariant::Outline)
                        .on_activate(|| request(|ctx| push(ctx, rhythm::RhythmScene::new()))),
                    button("Calibrate offset")
                        .variant(ButtonVariant::Outline)
                        .on_activate(|| {
                            request(|ctx| push(ctx, calibration::CalibrationScene::new()))
                        }),
                )),
                mono(rstr!("offset {offset:+.0} ms")),
                hint(
                    "Slide and Crossfade blend complete pictures of both Scenes (composite); \
                     Wipe draws over the live Scenes and switches while they are covered \
                     (overlay, AroundSwitch). Back, Escape, or the buttons in each Scene return.",
                ),
            ),
        ),
        card(
            "Across Scenes",
            (
                para(
                    "Toasts live in the App's overlay, above every Scene and transition. Show one, \
                     then open the game demo: it stays on screen.",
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
                            toast("Opening the game demo").duration(Some(3.)).show();
                            request(|ctx| push(ctx, home::HomeScene::new()));
                        }),
                )),
            ),
        ),
        checklist(
            PAGE,
            &[
                "Each transition plays on open and in reverse on return",
                "The page keeps its scroll position after returning",
                "Back and Escape leave the top Scene first",
                "A toast stays on screen during a transition",
                "Calibration returns its offset to the Scene below",
                "Calibrate (replace) from the game demo returns straight to this page",
                "The beat counter in calibration ignores taps (a second root without input)",
                "Taps on the calibration buttons do not count as beats",
                "Rhythm client: every menu screen cross-fades and keeps its scroll position",
                "Rhythm client: search, filters, and sort narrow and reorder the library",
                "Rhythm client: auto play hits every note; without it taps and Space are judged",
                "Rhythm client: pausing freezes the chart and Resume counts down from 3",
                "Rhythm client: the result screen saves a new best and the library shows it",
            ],
        ),
    ))
}
