//! A rhythm-game home screen as its own Scene: drifting artwork drawn with
//! macroquad under a mue UI, a settings dialog in the Scene's own overlay
//! layer, and a calibration screen pushed on top that returns its result.
use super::super::{controls::*, icons::ico, themed_root};
use super::{
    apply_requests, calibration::CalibrationScene, clear, offset, pop, push, receive, replace, request,
};
use macroquad::prelude::{Color as MqColor, draw_poly};
use mue_components::system::{ControlSize, Palette};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneEvent, SceneFrame, SceneRender, SceneRoot,
    input::back::use_back_handler,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Styleable, StyleableExt},
};
use std::rc::Rc;

pub struct HomeScene {
    root: Node,
    time: f32,
}

impl HomeScene {
    pub fn new() -> Self {
        Self {
            root: themed_root(view),
            time: 0.,
        }
    }
}

impl Scene for HomeScene {
    fn event(&mut self, event: SceneEvent<'_>, _ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        // The calibration Scene pops with its offset.
        if let SceneEvent::Returned(result) = event {
            receive(result);
        }
        Ok(())
    }

    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        // Covered Scenes get no updates: the artwork pauses under calibration.
        self.time += ctx.frame.dt;
        apply_requests(ctx);
        Ok(())
    }

    fn layout(&mut self, frame: &SceneFrame, roots: &mut Vec<SceneRoot>) -> CallbackResult<()> {
        roots.push(SceneRoot::new(*self.root, frame.viewport));
        Ok(())
    }

    fn render(&mut self, render: &mut SceneRender<'_>) -> CallbackResult<()> {
        let frame = render.frame;
        draw_artwork(&frame, self.time);
        render.draw(*self.root)?;
        Ok(())
    }
}

/// Soft colored discs drifting over a dark field, drawn before the UI.
fn draw_artwork(frame: &SceneFrame, time: f32) {
    clear(frame, MqColor::from_rgba(14, 16, 28, 255));
    let v = frame.viewport;
    let blobs = [
        (0.2, 0.3, 0.45, (88, 86, 214)),
        (0.75, 0.25, 0.4, (214, 86, 160)),
        (0.6, 0.8, 0.5, (40, 150, 200)),
        (0.15, 0.85, 0.3, (240, 170, 70)),
    ];
    for (i, (x, y, r, (red, green, blue))) in blobs.into_iter().enumerate() {
        let phase = time * 0.25 + i as f32 * 1.7;
        let cx = v.x + v.w * (x + 0.06 * phase.sin());
        let cy = v.y + v.h * (y + 0.05 * (phase * 1.3).cos());
        let radius = v.w.max(v.h) * r;
        // Concentric discs fake a soft edge.
        for step in 0..6 {
            let k = 1. - step as f32 / 6.;
            draw_poly(cx, cy, 96, radius * k, 0., MqColor::from_rgba(red, green, blue, 14));
        }
    }
}

fn view() -> Node {
    let settings_open = signal(false);
    // Back and Escape leave this Scene (the settings dialog handles them
    // first while it is open).
    use_back_handler(true, || request(|ctx| pop(ctx, None)));
    let white = |alpha: f32| Brush::Solid(Color::new(1., 1., 1., alpha));
    let label = |content: &'static str, size: f32, weight: u16| {
        text(content).style(mue_macroquad::style! {
            font-size: {f(size)};
            line-height: {u(size * 1.3)};
            font-weight: {cosmic_text::Weight(weight)};
            color: {white(0.95)};
        })
    };
    let top_bar = hstack()
        .style(mue_macroquad::style! {
            width: 100%;
            gap: {u(12.)};
            align-items: center;
        })
        .children((
            icon_button(ico("chevron-left"))
                .variant(ButtonVariant::Ghost)
                .on_activate(|| request(|ctx| pop(ctx, None))),
            avatar().name("Nova Reyes").size(AvatarSize::Sm),
            stack()
                .style(mue_macroquad::style! { gap: 0px; })
                .children((
                    label("Nova Reyes", 15., 600),
                    text(offset().map(|ms| Rc::<str>::from(format!("Rating 14.82 · offset {ms:+.0} ms"))))
                        .style(mue_macroquad::style! {
                            font-size: {f(12.)}; line-height: {u(16.)}; color: {white(0.6)};
                        }),
                )),
            flexbox().style(mue_macroquad::style! { flex: 1; }),
            badge("Season 3").palette(Palette::Purple).variant(BadgeVariant::Solid),
            icon_button(ico("settings"))
                .variant(ButtonVariant::Ghost)
                .on_activate(move || settings_open.set(true)),
        ));
    let play = link_overlay()
        .style(mue_macroquad::style! {
            flex: 3;
            min-width: {u(260.)};
            min-height: {u(200.)};
            padding: {(u(24.),)};
            gap: {u(8.)};
            border-radius: {u(20.)};
            justify-content: flex-end;
            transition: 150ms ease-out;
        })
        .background(linear_gradient(
            (0., 0.),
            (1., 1.),
            [
                ColorStop::new(0., Color::from_rgba(76, 92, 230, 255)),
                ColorStop::new(1., Color::from_rgba(200, 70, 170, 255)),
            ],
        ))
        .with_hovered(|view, hovered| {
            view.style(mue_macroquad::style! {
                transform: {hovered.map(|on| mue_macroquad::style::Transform(vec![
                    mue_macroquad::style::TransformOp::Scale(if on { 1.02 } else { 1. }, if on { 1.02 } else { 1. }),
                ]))};
            })
        })
        .on_activate(|| {
            toast("Song select is not part of the demo")
                .description("Try Calibrate instead.")
                .duration(Some(3.))
                .show();
        })
        .children((
            ico("play").style(mue_macroquad::style! { font-size: {f(44.)}; color: {white(0.95)}; }),
            label("Play", 40., 700),
            text("Chapter 3 · Night Drive").style(mue_macroquad::style! {
                font-size: {f(14.)}; line-height: {u(20.)}; color: {white(0.75)};
            }),
        ));
    let tile = |title: &'static str, detail: &'static str, icon: &'static str, action: Rc<dyn Fn()>| {
        link_overlay()
            .style(mue_macroquad::style! {
                width: 100%;
                padding: {(u(12.), u(16.))};
                gap: {u(14.)};
                flex-direction: row;
                align-items: center;
                border-radius: {u(16.)};
                border-width: 1px;
                border-color: {white(0.12)};
                transition: 150ms ease-out;
            })
            .with_hovered(move |view, hovered| {
                view.style(mue_macroquad::style! {
                    background: {hovered.map(move |on| Brush::Solid(Color::new(1., 1., 1., if on { 0.14 } else { 0.07 })))};
                })
            })
            .on_activate(move || action())
            .children((
                ico(icon).style(mue_macroquad::style! { font-size: {f(22.)}; color: {white(0.9)}; }),
                stack()
                    .style(mue_macroquad::style! { flex: 1; gap: {u(2.)}; min-width: 0px; })
                    .children((
                        label(title, 16., 600),
                        text(detail).style(mue_macroquad::style! {
                            font-size: {f(12.)}; line-height: {u(16.)}; color: {white(0.6)};
                        }),
                    )),
                ico("chevron-right").style(mue_macroquad::style! { font-size: {f(16.)}; color: {white(0.5)}; }),
            ))
    };
    let side = stack()
        .style(mue_macroquad::style! {
            flex: 2;
            min-width: {u(240.)};
            gap: {u(10.)};
        })
        .children((
            tile(
                "Calibrate",
                "Tap along to measure your input offset",
                "check",
                Rc::new(|| request(|ctx| push(ctx, CalibrationScene::new()))),
            ),
            tile(
                "Replace with calibration",
                "Leaving it returns to the playground",
                "arrow-right",
                Rc::new(|| request(|ctx| replace(ctx, CalibrationScene::new()))),
            ),
            tile(
                "Notify",
                "A toast drawn above every Scene",
                "plus",
                Rc::new(|| {
                    toast("Daily goal reached")
                        .description("Toasts stay while Scenes change.")
                        .status(AlertStatus::Info)
                        .show();
                }),
            ),
            tile(
                "Leave",
                "Back to the playground",
                "arrow-left",
                Rc::new(|| request(|ctx| pop(ctx, None))),
            ),
        ));
    let dialog = overlay_host(
        settings_open,
        stack()
            .style(mue_macroquad::style! {
                width: {u(340.)};
                max-width: 92vw;
                padding: {(u(22.),)};
                gap: {u(14.)};
                border-radius: {mue_components::system::radius::LG};
                background: {panel_brush()};
                font-size: {f(15.)};
            })
            .box_shadow(mue_macroquad::BoxShadows::elevation(8.))
            .children((
                heading("Settings").level(HeadingLevel::H4).style(mue_macroquad::style! {
                    font-size: {f(18.)}; line-height: {u(24.)}; color: {foreground()};
                }),
                switch().label("Hit sounds").checked(signal(true)).size(ControlSize::Sm),
                switch().label("Show combo").checked(signal(true)).size(ControlSize::Sm),
                slider().value(signal(70.)).size(ControlSize::Sm),
                hstack()
                    .style(mue_macroquad::style! { width: 100%; justify-content: flex-end; })
                    .children(button("Done").primary(true).on_activate(move || settings_open.set(false))),
            )),
    )
    .dismissible(true)
    .on_dismiss(move || settings_open.set(false));
    stack()
        .style(mue_macroquad::style! {
            width: 100%;
            height: 100%;
            padding: {(u(20.), u(24.))};
            gap: {u(20.)};
        })
        .children((
            top_bar,
            // Scrolls when the window is too short for both columns.
            scroll_area()
                .style(mue_macroquad::style! { flex: 1; min-height: 0px; width: 100%; })
                .options(ScrollOptions { touch: true, ..Default::default() })
                .children(
                    flexbox()
                        .style(mue_macroquad::style! {
                            width: 100%;
                            gap: {u(16.)};
                            flex-direction: row;
                            flex-wrap: wrap;
                            align-items: stretch;
                        })
                        .children((play, side)),
                ),
            text("Esc or Back returns to the playground").style(mue_macroquad::style! {
                font-size: {f(12.)}; line-height: {u(16.)}; color: {white(0.45)};
            }),
            dialog,
        ))
        .into_node()
}
