//! Playing a chart: notes drawn with macroquad fall onto a judgment line that
//! drifts and turns, under a mue HUD. Taps, clicks, and Space come from the
//! Scene's raw input (taps on the HUD's buttons excluded); with auto play
//! every note is hit on time. The pause menu is a modal in the HUD.
use super::super::super::{icons::ico, themed_root};
use super::super::{apply_requests, clear, pop, replace, request};
use super::result::{Outcome, ResultScene};
use super::{DIFFICULTIES, SONGS, client, difficulty_color, hsl, line, noise, white};
use macroquad::{
    miniquad::{EventHandler, KeyCode, KeyMods, MouseButton, TouchPhase},
    prelude::{Color as MqColor, DrawRectangleParams, draw_circle, draw_line, draw_poly, draw_poly_lines, draw_rectangle_ex, vec2},
};
use mue_components::system::{ControlSize, Palette};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::node::when;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneEvent, SceneFrame, SceneRender, SceneRoot,
    input::back::use_back_handler,
    math::Rect,
    node::NodeHandle,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt, Transform, TransformOp},
};
use std::rc::Rc;

/// Seconds of chart in the demo.
const LENGTH: f32 = 30.;
/// Seconds before the first note.
const LEAD: f32 = 1.5;
/// Hit windows in seconds.
const PERFECT: f32 = 0.045;
const GOOD: f32 = 0.09;
const BAD: f32 = 0.16;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Tap,
    Hold(f32),
    Flick,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Judgment {
    Perfect,
    Good,
    Bad,
    Miss,
}

struct Note {
    time: f32,
    /// Position along the line, -1 to 1.
    x: f32,
    kind: Kind,
    judged: Option<Judgment>,
}

/// A hit's spark: where, when, and how it was judged.
struct Spark {
    x: f32,
    y: f32,
    angle: f32,
    born: f32,
    judgment: Judgment,
}

/// The chart for a song and difficulty: deterministic, denser and more
/// varied on harder difficulties.
fn chart(song: usize, difficulty: usize) -> Vec<Note> {
    let beat = 60. / SONGS[song].bpm as f32;
    let step = match difficulty {
        0 => beat * 2.,
        1 => beat,
        2 => beat / 2.,
        _ => beat / 2.,
    };
    let mut notes = Vec::new();
    let mut time = 0.;
    let mut i = 0u32;
    while time < LENGTH - 2. {
        let seed = song as u32 * 1000 + difficulty as u32 * 100_000 + i;
        let roll = noise(seed);
        // Leave gaps so the chart breathes; fewer on harder charts.
        if roll > 0.18 - difficulty as f32 * 0.04 {
            let kind = match noise(seed + 1) {
                r if r < 0.12 + difficulty as f32 * 0.02 => Kind::Hold(step * (2. + (noise(seed + 2) * 3.).floor())),
                r if r < 0.25 + difficulty as f32 * 0.03 => Kind::Flick,
                _ => Kind::Tap,
            };
            // Melodic movement across the line.
            let x = ((i as f32 * 0.7).sin() * 0.6 + (noise(seed + 3) - 0.5) * 0.6).clamp(-0.9, 0.9);
            notes.push(Note { time: LEAD + time, x, kind, judged: None });
            // Extreme doubles some notes.
            if difficulty == 3 && noise(seed + 4) > 0.82 {
                notes.push(Note { time: LEAD + time, x: -x, kind: Kind::Tap, judged: None });
            }
        }
        time += step;
        i += 1;
    }
    notes
}

/// What the HUD shows, written by the Scene each frame.
#[derive(Clone, Copy)]
struct Hud {
    score: Signal<u32>,
    accuracy: Signal<f32>,
    combo: Signal<u32>,
    /// Seconds since the combo last grew, for its pop.
    pulse: Signal<f32>,
    progress: Signal<f32>,
    judgment: Signal<Option<(Judgment, f32)>>,
    paused: Signal<bool>,
    /// Seconds left of the resume countdown.
    countdown: Signal<Option<f32>>,
    finish: Signal<bool>,
}

pub struct PlayScene {
    root: Node,
    hud: Hud,
    pause_button: NodeHandle,
    song: usize,
    difficulty: usize,
    notes: Vec<Note>,
    sparks: Vec<Spark>,
    /// Chart time in seconds.
    clock: f32,
    counts: [u32; 4],
    combo: u32,
    max_combo: u32,
    done: bool,
}

impl PlayScene {
    pub fn new() -> Self {
        let c = client();
        let song = c.song.get_untracked();
        let difficulty = c.difficulty.get_untracked();
        let hud = Scope::null().run(|| Hud {
            score: signal(0),
            accuracy: signal(100.),
            combo: signal(0),
            pulse: signal(1.),
            progress: signal(0.),
            judgment: signal(None),
            paused: signal(false),
            countdown: signal(None),
            finish: signal(false),
        });
        let pause_button = NodeHandle::new();
        Self {
            root: themed_root(move || view(hud, pause_button, song, difficulty)),
            hud,
            pause_button,
            song,
            difficulty,
            notes: chart(song, difficulty),
            sparks: Vec::new(),
            clock: 0.,
            counts: [0; 4],
            combo: 0,
            max_combo: 0,
            done: false,
        }
    }

    fn running(&self) -> bool {
        !self.hud.paused.get_untracked() && self.hud.countdown.get_untracked().is_none()
    }

    fn judge(&mut self, index: usize, judgment: Judgment) {
        self.notes[index].judged = Some(judgment);
        self.counts[judgment as usize] += 1;
        match judgment {
            Judgment::Perfect | Judgment::Good => {
                self.combo += 1;
                self.max_combo = self.max_combo.max(self.combo);
                self.hud.pulse.set(0.);
            }
            Judgment::Bad | Judgment::Miss => self.combo = 0,
        }
        if judgment != Judgment::Miss {
            let note = &self.notes[index];
            self.sparks.push(Spark { x: note.x, y: 0., angle: 0., born: self.clock, judgment });
        }
        self.hud.judgment.set(Some((judgment, self.clock)));
        self.publish();
    }

    /// Score and accuracy from the counts so far.
    fn publish(&self) {
        let total = self.notes.len().max(1) as f32;
        let [perfect, good, bad, miss] = self.counts.map(|n| n as f32);
        let judged = (perfect + good + bad + miss).max(1.);
        let score = (perfect + good * 0.65) / total * 900_000. + self.max_combo as f32 / total * 100_000.;
        self.hud.score.set(score.round() as u32);
        self.hud.accuracy.set((perfect + good * 0.65) / judged * 100.);
        self.hud.combo.set(self.combo);
    }

    /// A tap at chart time `at`: the earliest open note within reach.
    fn tap(&mut self, at: f32) {
        let offset = client().settings.offset.get_untracked() / 1000.;
        let at = at - offset;
        let candidate = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, note)| note.judged.is_none() && (note.time - at).abs() <= BAD)
            .min_by(|a, b| a.1.time.total_cmp(&b.1.time))
            .map(|(index, note)| (index, (note.time - at).abs()));
        if let Some((index, error)) = candidate {
            let judgment = if error <= PERFECT {
                Judgment::Perfect
            } else if error <= GOOD {
                Judgment::Good
            } else {
                Judgment::Bad
            };
            self.judge(index, judgment);
        }
    }

    fn outcome(&self) -> Outcome {
        let [perfect, good, bad, miss] = self.counts;
        Outcome {
            song: self.song,
            difficulty: self.difficulty,
            score: self.hud.score.get_untracked(),
            accuracy: self.hud.accuracy.get_untracked(),
            counts: [perfect, good, bad, miss],
            max_combo: self.max_combo,
            notes: self.notes.len() as u32,
        }
    }
}

/// Collects taps from the raw batch (logical coordinates).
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
        if matches!(keycode, KeyCode::Space | KeyCode::F | KeyCode::J) && !repeat {
            self.points.push((f32::NAN, f32::NAN));
        }
    }
}

impl Scene for PlayScene {
    fn event(&mut self, event: SceneEvent<'_>, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        let SceneEvent::Input(batch) = event else {
            return Ok(());
        };
        if batch.is_interrupted() || !self.running() || client().settings.auto_play.get_untracked() {
            return Ok(());
        }
        let mut taps = Taps::default();
        batch.repeat(&mut taps);
        let now = self.clock + ctx.frame.dt;
        let mut last: Option<(f32, f32)> = None;
        for (x, y) in taps.points {
            // A touch may also arrive as an emulated click at the same spot.
            if last.is_some_and(|(lx, ly)| (lx - x).abs() < 4. && (ly - y).abs() < 4.) {
                continue;
            }
            last = Some((x, y));
            let on_button = !x.is_nan()
                && self
                    .pause_button
                    .rect()
                    .is_some_and(|rect: Rect| rect.contains(&mue_macroquad::math::vec2(x, y)));
            if !on_button {
                self.tap(now);
            }
        }
        Ok(())
    }

    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        let dt = ctx.frame.dt;
        if let Some(left) = self.hud.countdown.get_untracked() {
            let left = left - dt;
            self.hud.countdown.set((left > 0.).then_some(left));
        } else if self.running() && !self.done {
            self.clock += dt;
            self.hud.pulse.update(|pulse| *pulse += dt);
            let auto = client().settings.auto_play.get_untracked();
            for index in 0..self.notes.len() {
                let note = &self.notes[index];
                if note.judged.is_some() {
                    continue;
                }
                if auto && self.clock >= note.time {
                    // An occasional early or late hit keeps results varied.
                    let seed = (index as u32).wrapping_mul(31) + self.song as u32;
                    let judgment = if noise(seed) > 0.93 { Judgment::Good } else { Judgment::Perfect };
                    self.judge(index, judgment);
                } else if self.clock - note.time > BAD {
                    self.judge(index, Judgment::Miss);
                }
            }
            self.sparks.retain(|spark| self.clock - spark.born < 0.5);
            self.hud.progress.set((self.clock / (LEAD + LENGTH)).clamp(0., 1.));
            if self.clock > LEAD + LENGTH {
                self.hud.finish.set(true);
            }
        }
        if self.hud.finish.get_untracked() && !self.done {
            self.done = true;
            let outcome = self.outcome();
            request(move |ctx| replace(ctx, ResultScene::new(outcome)));
        }
        apply_requests(ctx);
        Ok(())
    }

    fn layout(&mut self, frame: &SceneFrame, roots: &mut Vec<SceneRoot>) -> CallbackResult<()> {
        roots.push(SceneRoot::new(*self.root, frame.viewport));
        Ok(())
    }

    fn render(&mut self, render: &mut SceneRender<'_>) -> CallbackResult<()> {
        let frame = render.frame;
        self.draw_field(&frame);
        render.draw(*self.root)?;
        Ok(())
    }
}

fn mq(color: Color) -> MqColor {
    MqColor::new(color.r, color.g, color.b, color.a)
}

impl PlayScene {
    /// The line's center, direction, and length at chart time `t`.
    fn line_at(&self, v: Rect, t: f32) -> (f32, f32, f32, f32) {
        let late = ((t - LEAD) / LENGTH).clamp(0., 1.);
        let x = v.x + v.w * (0.5 + 0.05 * (t * 0.31).sin());
        let y = v.y + v.h * (0.68 + 0.05 * (t * 0.23).sin());
        // It turns more in the second half.
        let angle = (t * 0.17).sin() * (0.06 + 0.22 * late * late);
        (x, y, angle, v.w.min(v.h * 1.9) * 0.44)
    }

    fn draw_field(&self, frame: &SceneFrame) {
        let v = frame.viewport;
        let s = client().settings;
        let hue = SONGS[self.song].hue;
        let dim = 1. - s.dim.get_untracked() / 100.;
        clear(frame, mq(hsl(hue, 0.4, 0.04 + 0.08 * dim, 1.)));
        for (x, y, r, shift) in [(0.25, 0.3, 0.5, 0.), (0.8, 0.2, 0.35, 40.), (0.6, 0.9, 0.45, 70.)] {
            draw_poly(v.x + v.w * x, v.y + v.h * y, 64, v.w.max(v.h) * r, 0., mq(hsl(hue + shift, 0.6, 0.45, 0.12 * dim)));
        }
        let scale = v.h.min(v.w) / 720.;
        let (cx, cy, angle, half) = self.line_at(v, self.clock);
        let dir = vec2(angle.cos(), angle.sin());
        let up = vec2(angle.sin(), -angle.cos());
        let clean = self.counts[2] == 0 && self.counts[3] == 0;
        let line_color = if s.fc_indicator.get_untracked() && clean {
            MqColor::new(1., 0.86, 0.5, 0.95)
        } else {
            MqColor::new(1., 1., 1., 0.9)
        };
        let (a, b) = (vec2(cx, cy) - dir * half, vec2(cx, cy) + dir * half);
        draw_line(a.x, a.y, b.x, b.y, 4. * scale, line_color);
        // Notes approach along the line's normal.
        let speed = s.speed.get_untracked() * 70. * scale;
        let size = s.note_size.get_untracked();
        let width = 120. * size * scale;
        let height = 14. * size * scale;
        let rotation = angle;
        for note in &self.notes {
            let ahead = note.time - self.clock;
            let tail = match note.kind {
                Kind::Hold(length) => ahead + length,
                _ => ahead,
            };
            if note.judged.is_some() && !matches!(note.kind, Kind::Hold(_)) {
                continue;
            }
            if tail < 0. || ahead * speed > v.h * 1.2 {
                continue;
            }
            if note.judged.is_some_and(|j| j == Judgment::Miss) {
                continue;
            }
            let base = vec2(cx, cy) + dir * (note.x * half);
            let head = base + up * (ahead.max(0.) * speed);
            match note.kind {
                Kind::Tap => draw_note(head, width, height, rotation, MqColor::new(0.45, 0.85, 1., 1.)),
                Kind::Flick => {
                    draw_note(head, width, height, rotation, MqColor::new(1., 0.45, 0.65, 1.));
                    // A chevron marks the flick.
                    let tip = head + up * (height * 1.4);
                    let side = dir * (height * 1.1);
                    draw_line(tip.x - side.x, tip.y - side.y + 0., tip.x, tip.y, 3. * scale, MqColor::new(1., 0.85, 0.9, 1.));
                    draw_line(tip.x + side.x, tip.y + side.y, tip.x, tip.y, 3. * scale, MqColor::new(1., 0.85, 0.9, 1.));
                }
                Kind::Hold(_) => {
                    let end = base + up * (tail * speed);
                    let mid = (head + end) * 0.5;
                    let length = (end - head).length();
                    draw_rectangle_ex(
                        mid.x,
                        mid.y,
                        width * 0.82,
                        length,
                        DrawRectangleParams { offset: vec2(0.5, 0.5), rotation, color: MqColor::new(1., 0.9, 0.55, 0.55) },
                    );
                    draw_note(head, width, height, rotation, MqColor::new(1., 0.9, 0.55, 1.));
                }
            }
        }
        // Sparks: a turning square that grows and fades, plus specks.
        let particles = s.particles.get_untracked();
        for spark in &self.sparks {
            let age = (self.clock - spark.born) / 0.5;
            let at = vec2(cx, cy) + dir * (spark.x * half) + up * spark.y;
            let color = match spark.judgment {
                Judgment::Perfect => MqColor::new(1., 0.86, 0.45, 1. - age),
                Judgment::Good => MqColor::new(0.5, 0.85, 1., 1. - age),
                _ => MqColor::new(0.8, 0.6, 0.6, 1. - age),
            };
            let radius = (30. + 50. * age) * scale;
            draw_poly_lines(at.x, at.y, 4, radius, 45. + spark.angle + age * 90., 3. * scale * (1. - age), color);
            if particles {
                for k in 0..6 {
                    let theta = k as f32 * 1.047 + spark.born * 3.;
                    let reach = (20. + 70. * age) * scale;
                    draw_circle(at.x + theta.cos() * reach, at.y + theta.sin() * reach, 3. * scale * (1. - age), color);
                }
            }
        }
    }
}

fn draw_note(at: macroquad::prelude::Vec2, width: f32, height: f32, rotation: f32, color: MqColor) {
    draw_rectangle_ex(at.x, at.y, width, height, DrawRectangleParams { offset: vec2(0.5, 0.5), rotation, color });
    // A bright core.
    draw_rectangle_ex(
        at.x,
        at.y,
        width * 0.9,
        height * 0.3,
        DrawRectangleParams { offset: vec2(0.5, 0.5), rotation, color: MqColor::new(1., 1., 1., 0.7) },
    );
}

fn view(hud: Hud, pause_button: NodeHandle, song: usize, difficulty: usize) -> Node {
    let c = client();
    use_back_handler(true, move || hud.paused.update(|paused| *paused = !*paused));
    let combo_scale = hud.pulse.map(|pulse| {
        let k = 1. + 0.18 * (1. - (pulse / 0.12).min(1.));
        Transform(vec![TransformOp::Scale(k, k)])
    });
    let judgment_text = hud.judgment.map(|judgment| {
        Rc::<str>::from(match judgment.map(|(j, _)| j) {
            Some(Judgment::Perfect) => "PERFECT",
            Some(Judgment::Good) => "GOOD",
            Some(Judgment::Bad) => "BAD",
            Some(Judgment::Miss) => "MISS",
            None => "",
        })
    });
    let judgment_color = hud.judgment.map(|judgment| {
        Brush::Solid(match judgment.map(|(j, _)| j) {
            Some(Judgment::Perfect) => Color::from_rgba(255, 220, 120, 255),
            Some(Judgment::Good) => Color::from_rgba(130, 215, 255, 255),
            _ => Color::from_rgba(255, 140, 140, 255),
        })
    });
    // Fades out over half a second after each judgment.
    let judgment_alpha = computed(move |_| {
        let pulse = hud.pulse.get();
        hud.judgment.get().map_or(0., |_| (1. - pulse / 0.6).clamp(0., 1.))
    });
    let menu_open = computed(move |_| hud.paused.get() && hud.countdown.get().is_none());
    let resume = move || {
        hud.paused.set(false);
        hud.countdown.set(Some(3.));
    };
    let menu = overlay_host(
        menu_open,
        vstack()
            .style(style! {
                width: 20rem;
                max-width: 90vw;
                padding: 1.5rem;
                gap: 0.75rem;
                border-radius: 1.25rem;
                background: {Brush::Solid(hsl(SONGS[song].hue, 0.3, 0.12, 0.96))};
                border-width: 1px;
                border-color: {white(0.12)};
            })
            .children((
                text("Paused").style(style! { font-size: 1.5rem; font-weight: 750; color: {white(0.96)}; }),
                line(rstr!("{} · {} {}", SONGS[song].title, DIFFICULTIES[difficulty].0, SONGS[song].levels[difficulty]), 0.875, 500., 0.6),
                button("Resume").palette(Palette::Orange).size(ControlSize::Lg).style(style! { width: 100%; }).on_activate(resume),
                button("Retry").variant(ButtonVariant::Outline).style(style! { width: 100%; }).on_activate(|| {
                    request(|ctx| replace(ctx, PlayScene::new()));
                }),
                button("Skip to results").variant(ButtonVariant::Ghost).style(style! { width: 100%; }).on_activate(move || {
                    hud.paused.set(false);
                    hud.finish.set(true);
                }),
                button("Quit").variant(ButtonVariant::Ghost).palette(Palette::Red).style(style! { width: 100%; }).on_activate(|| {
                    request(|ctx| pop(ctx, None));
                }),
            )),
    )
    .dismissible(true)
    .on_dismiss(resume);
    flexbox()
        .style(style! { width: 100%; height: 100%; position: relative; })
        .children((
            // Progress along the top edge.
            flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; height: 3px; background: {white(0.9)}; })
                .width(hud.progress.map(|p| Size::Percent(p * 100.))),
            // Pause and title, top left.
            hstack()
                .style(style! { position: absolute; left: 1rem; top: 0.875rem; align-items: center; gap: 0.75rem; })
                .children((
                    icon_button(ico("pause"))
                        .node_handle(pause_button)
                        .variant(ButtonVariant::Ghost)
                        .on_activate(move || hud.paused.set(true)),
                    vstack().style(style! { gap: 0px; }).children((
                        line(SONGS[song].title, 1., 650., 0.92),
                        hstack().style(style! { gap: 0.375rem; align-items: center; }).children((
                            text(rstr!("{} {}", DIFFICULTIES[difficulty].0, SONGS[song].levels[difficulty])).style(style! {
                                font-size: 0.75rem; font-weight: 650; color: {Brush::Solid(difficulty_color(difficulty))};
                            }),
                            when(c.settings.auto_play, || badge("Auto").palette(Palette::Gray)),
                        )),
                    )),
                )),
            // Score, top right.
            vstack()
                .style(style! { position: absolute; right: 1.25rem; top: 0.75rem; gap: 0px; align-items: flex-end; })
                .children((
                    text!("{:07}", hud.score.get()).style(style! {
                        font-size: 2rem; line-height: 2.25rem; font-weight: 700; font-family: monospace; color: {white(0.96)};
                    }),
                    text!("{:.2}%", hud.accuracy.get()).style(style! { font-size: 0.875rem; color: {white(0.6)}; }),
                )),
            // Combo, top center.
            when(hud.combo.map(|combo| combo >= 3), move || {
                vstack()
                    .style(style! {
                        position: absolute; left: 0px; top: 0.75rem; width: 100%;
                        align-items: center; gap: 0px;
                    })
                    .children((
                        text!("{}", hud.combo.get())
                            .style(style! {
                                font-size: 2.5rem; line-height: 2.75rem; font-weight: 800; color: {white(0.97)};
                            })
                            .transform_list(combo_scale),
                        text("COMBO").style(style! { font-size: 0.6875rem; letter-spacing: 0.2rem; font-weight: 700; color: {white(0.6)}; }),
                    ))
            }),
            // The latest judgment, above the line.
            text(judgment_text)
                .style(style! {
                    position: absolute; left: 0px; top: 42%; width: 100%; text-align: center;
                    font-size: 1.25rem; font-weight: 800; letter-spacing: 0.25rem;
                })
                .color(judgment_color)
                .opacity(judgment_alpha),
            // The resume countdown.
            when(hud.countdown.map(|left| left.is_some()), move || {
                text!("{}", hud.countdown.get().map_or(0, |left| left.ceil() as u32)).style(style! {
                    position: absolute; left: 0px; top: 35%; width: 100%; text-align: center;
                    font-size: 5rem; font-weight: 800; color: {white(0.95)};
                })
            }),
            when(c.settings.auto_play.map(|auto| !auto), || {
                text("Tap anywhere, or press Space, F, or J, as notes reach the line").style(style! {
                    position: absolute; left: 0px; bottom: 1rem; width: 100%; text-align: center;
                    font-size: 0.8125rem; color: {white(0.45)};
                })
            }),
            menu,
        ))
        .into_node()
}
