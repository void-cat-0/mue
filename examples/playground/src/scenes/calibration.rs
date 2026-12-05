//! Input-offset calibration as a Scene: notes drawn with macroquad fall to a
//! line on a steady beat, and taps (pointer, touch, or Space) read from the
//! Scene's raw input measure how early or late the player is. The mue UI
//! around it reports the offset; Save pops with it as the Scene's result.
use super::super::themed_root;
use super::{apply_requests, clear, offset, pop, request};
use macroquad::{
    miniquad::{EventHandler, KeyCode, KeyMods, MouseButton, TouchPhase},
    prelude::{Color as MqColor, draw_circle, draw_rectangle},
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    CallbackResult, RootInput, Scene, SceneContext, SceneEvent, SceneFrame, SceneRender, SceneRoot,
    input::back::use_back_handler, math::Rect, node::NodeHandle, style::{Styleable, StyleableExt},
};
use std::rc::Rc;

/// Seconds between beats (80 per minute).
const PERIOD: f32 = 0.75;
/// The first beat, after the Scene has entered.
const LEAD: f32 = 1.5;
/// Taps averaged into the offset.
const KEEP: usize = 12;

pub struct CalibrationScene {
    root: Node,
    /// A second root drawn over the lane that takes no input: taps pass
    /// through it to the Scene.
    hud: Node,
    beat: Signal<i32>,
    /// UI that takes taps for itself: they are not beats.
    chrome: [NodeHandle; 2],
    /// Seconds since the Scene first ran.
    clock: f32,
    /// Offsets of recent taps, in seconds (positive: late).
    taps: Signal<Vec<f32>>,
}

impl CalibrationScene {
    pub fn new() -> Self {
        let taps = signal(Vec::new());
        let chrome = [NodeHandle::new(), NodeHandle::new()];
        let beat = signal(0);
        Self {
            root: themed_root(move || super::phira::on_art(move || view(taps, chrome))),
            hud: themed_root(move || hud(beat)),
            beat,
            chrome,
            clock: 0.,
            taps,
        }
    }

    fn chrome_contains(&self, x: f32, y: f32) -> bool {
        self.chrome.iter().any(|handle| {
            handle
                .rect()
                .is_some_and(|rect: Rect| rect.contains(&mue_macroquad::math::vec2(x, y)))
        })
    }

    /// Record a tap at scene time `at`.
    fn tap(&mut self, at: f32) {
        let beat = ((at - LEAD) / PERIOD).round();
        if beat < 0. {
            return;
        }
        let offset = at - (LEAD + beat * PERIOD);
        if offset.abs() > PERIOD * 0.45 {
            return;
        }
        self.taps.update(|taps| {
            taps.push(offset);
            if taps.len() > KEEP {
                taps.remove(0);
            }
        });
    }
}

/// Collects tap positions from the raw batch (logical coordinates).
#[derive(Default)]
struct Taps {
    dpi: f32,
    points: Vec<(f32, f32)>,
}

impl EventHandler for Taps {
    fn update(&mut self) {}
    fn draw(&mut self) {}

    fn input_event_dpi_scale(&mut self, scale: f32) {
        self.dpi = scale;
    }

    fn mouse_button_down_event(&mut self, button: MouseButton, x: f32, y: f32) {
        if button == MouseButton::Left {
            let dpi = if self.dpi > 0. { self.dpi } else { 1. };
            self.points.push((x / dpi, y / dpi));
        }
    }

    fn touch_event(&mut self, phase: TouchPhase, _id: u64, x: f32, y: f32, _time: f64) {
        if phase == TouchPhase::Started {
            self.mouse_button_down_event(MouseButton::Left, x, y);
        }
    }

    fn key_down_event(&mut self, keycode: KeyCode, _mods: KeyMods, repeat: bool) {
        if keycode == KeyCode::Space && !repeat {
            self.points.push((f32::NAN, f32::NAN));
        }
    }
}

impl Scene for CalibrationScene {
    fn event(&mut self, event: SceneEvent<'_>, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        let SceneEvent::Input(batch) = event else {
            return Ok(());
        };
        if batch.is_interrupted() {
            return Ok(());
        }
        let mut taps = Taps::default();
        batch.repeat(&mut taps);
        // The events arrived since the last update: count them as now.
        let now = self.clock + ctx.frame.dt;
        let mut last: Option<(f32, f32)> = None;
        for (x, y) in taps.points {
            // A touch can also arrive as an emulated click at the same spot.
            if last.is_some_and(|(lx, ly)| (lx - x).abs() < 4. && (ly - y).abs() < 4.) {
                continue;
            }
            last = Some((x, y));
            if !x.is_nan() && self.chrome_contains(x, y) {
                continue;
            }
            self.tap(now);
        }
        Ok(())
    }

    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        self.clock += ctx.frame.dt;
        let beat = ((self.clock - LEAD) / PERIOD).floor() as i32 + 1;
        if beat != self.beat.get_untracked() {
            self.beat.set(beat.max(0));
        }
        apply_requests(ctx);
        Ok(())
    }

    fn layout(&mut self, frame: &SceneFrame, roots: &mut Vec<SceneRoot>) -> CallbackResult<()> {
        roots.push(SceneRoot::new(*self.root, frame.viewport));
        roots.push(SceneRoot::new(*self.hud, frame.viewport).input(RootInput::None));
        Ok(())
    }

    fn render(&mut self, render: &mut SceneRender<'_>) -> CallbackResult<()> {
        let frame = render.frame;
        self.draw_lane(&frame);
        render.draw(*self.root)?;
        render.draw(*self.hud)?;
        Ok(())
    }
}

impl CalibrationScene {
    /// The lane, the falling notes, the judgment line, and recent taps.
    fn draw_lane(&self, frame: &SceneFrame) {
        // Phira's slate, lighter toward the top.
        clear(frame, MqColor::from_rgba(24, 29, 42, 255));
        let v = frame.viewport;
        for k in 0..12 {
            let t = k as f32 / 12.;
            draw_rectangle(v.x, v.y + v.h * t * 0.6, v.w, v.h * 0.05, MqColor::new(0.35, 0.45, 0.7, 0.05 * (1. - t)));
        }
        let cx = v.x + v.w / 2.;
        let lane = (v.w * 0.22).clamp(120., 300.);
        let line_y = v.y + v.h * 0.55;
        let speed = v.h * 0.4;
        // Beats from slightly in the past to two seconds ahead.
        let first = (((self.clock - LEAD) / PERIOD).floor() - 1.).max(0.) as i32;
        for beat in first..first + 6 {
            let at = LEAD + beat as f32 * PERIOD;
            let y = line_y - (at - self.clock) * speed;
            if y < v.y - 20. || y > v.y + v.h {
                continue;
            }
            let alpha = if at < self.clock { (1. - (self.clock - at) * 4.).max(0.) } else { 1. };
            // Fade in below the header text.
            let alpha = alpha * ((y - v.y - 70.) / 60.).clamp(0., 1.);
            // A Phira tap note: a cyan bar with a white core.
            let w = lane;
            draw_rectangle(cx - w / 2., y - 7., w, 14., MqColor::new(0.04, 0.76, 1., alpha));
            draw_rectangle(cx - w / 2. + 4., y - 2., w - 8., 4., MqColor::new(1., 1., 1., alpha * 0.85));
        }
        // The line flashes on each beat.
        let since = (self.clock - LEAD).rem_euclid(PERIOD);
        let flash = if self.clock >= LEAD { (-since * 10.).exp() } else { 0. };
        // Phira's judgment line, across the window, warm on the beat.
        draw_rectangle(
            v.x,
            line_y - 2.,
            v.w,
            4.,
            MqColor::new(1., 0.93 + 0.07 * (1. - flash), 0.62 + 0.38 * (1. - flash), 0.75 + 0.25 * flash),
        );
        // Recent taps on a ±200 ms scale under the line, newest brightest.
        let scale_y = line_y + 28.;
        let half = lane / 2. + 60.;
        draw_rectangle(cx - half, scale_y - 0.5, half * 2., 1., MqColor::from_rgba(255, 255, 255, 50));
        draw_rectangle(cx - 0.5, scale_y - 8., 1., 16., MqColor::from_rgba(255, 255, 255, 90));
        let taps = self.taps.get_clone_untracked();
        let count = taps.len();
        for (i, offset) in taps.into_iter().enumerate() {
            let x = cx + (offset / 0.2).clamp(-1., 1.) * half;
            let age = (count - 1 - i) as f32 / KEEP as f32;
            draw_circle(x, scale_y, 5., MqColor::new(1., 0.8, 0.35, 1. - age * 0.8));
        }
    }
}

/// The beat counter: a big number in the top-right corner, drawn as a
/// separate root without input.
fn hud(beat: Signal<i32>) -> Node {
    stack()
        .style(style! {
            width: 100%;
            height: 100%;
            padding: 1.25rem 1.5rem;
            align-items: flex-end;
        })
        .children((
            text(beat.map(|beat| Rc::<str>::from(beat.to_string()))).style(style! {
                font-size: 2.75rem; line-height: 3.25rem; font-weight: 700;
                color: {mue_macroquad::paint::color::Color::new(1., 1., 1., 0.25)};
            }),
            text("beat").style(style! {
                font-size: 0.75rem; line-height: 1rem;
                color: {mue_macroquad::paint::color::Color::new(1., 1., 1., 0.35)};
            }),
        ))
        .into_node()
}

fn average(taps: &[f32]) -> Option<f32> {
    (taps.len() >= 3).then(|| taps.iter().sum::<f32>() / taps.len() as f32 * 1000.)
}

fn view(taps: Signal<Vec<f32>>, chrome: [NodeHandle; 2]) -> Node {
    use super::phira::{bold, digits, dim, glyph, icons, label, paper, text_button};
    use mue_macroquad::style::Size;
    use_back_handler(true, || request(|ctx| pop(ctx, None)));
    let measured = taps.map(|taps| average(&taps));
    let count = taps.map(|taps| taps.len());
    let previous = offset().get_untracked();
    let dots = (0..3)
        .map(|k| {
            flexbox()
                .style(style! { border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
                .width(Size::Px(9.))
                .height(Size::Px(9.))
                .background(count.map(move |n| if n > k { paper(0.95) } else { paper(0.2) }))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { width: 100%; height: 100%; position: relative; })
        .children((
            // Back and the title, as Phira's pages.
            flexbox()
                .node_handle(chrome[0])
                .style(style! { position: absolute; flex-direction: row; align-items: center; })
                .style(style! { left: {Size::Px(16.)}; top: {Size::Px(18.)}; gap: {Size::Px(12.)}; })
                .children((
                    flexbox()
                        .on_activate(|| request(|ctx| pop(ctx, None)))
                        .children(glyph(&icons().back, 44., paper(1.))),
                    bold(super::phira::tr("cali", "label"), 40.).letter_spacing(Size::Px(7.)),
                )),
            // The offset, the taps so far, and the actions.
            flexbox()
                .node_handle(chrome[1])
                .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: {Size::Px(9.)}; })
                .style(style! { left: {Size::Px(34.)}; right: {Size::Px(34.)}; bottom: {Size::Px(28.)}; gap: {Size::Px(22.)}; padding: {(Size::Px(16.), Size::Px(14.))}; })
                .background(dim(0.45))
                .children((
                    flexbox().style(style! { flex-direction: column; }).gap(Size::Px(3.)).children((
                        label(super::phira::tr("settings", "item-cali"), 12.).color(paper(0.55)),
                        flexbox().style(style! { flex-direction: row; align-items: flex-end; }).gap(Size::Px(7.)).children((
                            digits(measured.map(move |ms| Rc::<str>::from(format!("{:+.0}", ms.unwrap_or(previous)))), 32.),
                            label("ms", 16.).color(paper(0.6)).style(style! { margin-bottom: {Size::Px(6.)}; }),
                        )),
                    )),
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children(dots),
                    label(count.map(|n| Rc::<str>::from(format!("{n}"))), 14.).color(paper(0.55)),
                    flexbox().style(style! { flex: 1; }),
                    super::phira::pressable()
                        .style(style! { align-items: center; justify-content: center; border-radius: {Size::Px(3.)}; })
                        .background(dim(0.4))
                        .width(Size::Px(52.))
                        .height(Size::Px(44.))
                        .on_activate(move || taps.set(Vec::new()))
                        .children(super::super::icons::ico("refresh").size(Size::Px(20.)).color(paper(0.9))),
                    text_button(super::phira::tr("common", "cancel"), 16., false)
                        .width(Size::Px(124.))
                        .height(Size::Px(44.))
                        .on_activate(|| request(|ctx| pop(ctx, None))),
                    text_button(super::phira::tr("song", "edit-save"), 16., true)
                        .width(Size::Px(124.))
                        .height(Size::Px(44.))
                        .opacity(measured.map(|ms| if ms.is_some() { 1. } else { 0.4 }))
                        .on_activate(move || {
                            if let Some(ms) = measured.get_untracked() {
                                request(move |ctx| pop(ctx, Some(ms)));
                            }
                        }),
                )),
        ))
        .into_node()
}
