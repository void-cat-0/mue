//! A finished play: the grade lands with a spring, the score counts up, and
//! the judgment bars fill one after another. The record is saved when the
//! Scene opens.
use super::super::super::themed_root;
use super::super::{apply_requests, clear, pop, replace, request};
use super::play::PlayScene;
use super::{DIFFICULTIES, Record, SONGS, accent, art, caption, client, difficulty_color, glass, grade, hsl, line, white};
use macroquad::prelude::{Color as MqColor, draw_poly};
use mue_components::system::{ControlSize, Palette};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::node::when;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneFrame, SceneRender, SceneRoot,
    input::back::use_back_handler,
    paint::shader::Brush,
    style::{Size, Styleable},
};

/// What a play produced.
#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    pub song: usize,
    pub difficulty: usize,
    pub score: u32,
    pub accuracy: f32,
    /// Perfect, good, bad, miss.
    pub counts: [u32; 4],
    pub max_combo: u32,
    pub notes: u32,
}

pub struct ResultScene {
    root: Node,
    time: f32,
    /// Seconds since the Scene opened, for the UI's animations.
    elapsed: Signal<f32>,
    hue: f32,
}

impl ResultScene {
    pub fn new(outcome: Outcome) -> Self {
        let c = client();
        let previous = c.record(outcome.song, outcome.difficulty);
        let full_combo = outcome.counts[2] == 0 && outcome.counts[3] == 0;
        let new_best = c.submit(
            outcome.song,
            outcome.difficulty,
            Record { score: outcome.score, accuracy: outcome.accuracy, full_combo, played: 0 },
        );
        let elapsed = Scope::null().run(|| signal(0.));
        Self {
            root: themed_root(move || view(outcome, previous.map(|p| p.score), new_best, elapsed)),
            time: 0.,
            elapsed,
            hue: SONGS[outcome.song].hue,
        }
    }
}

impl Scene for ResultScene {
    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        self.time += ctx.frame.dt;
        // Stop writing once every animation has finished.
        if self.time < 3. {
            self.elapsed.set(self.time);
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
        let v = frame.viewport;
        let c = hsl(self.hue, 0.45, 0.07, 1.);
        clear(&frame, MqColor::new(c.r, c.g, c.b, 1.));
        let glow = hsl(self.hue + 30., 0.7, 0.5, 0.1);
        for step in 0..5 {
            let k = 1. - step as f32 / 5.;
            draw_poly(v.x + v.w * 0.5, v.y + v.h * 0.45, 64, v.w.max(v.h) * 0.45 * k, 0., MqColor::new(glow.r, glow.g, glow.b, glow.a));
        }
        render.draw(*self.root)?;
        Ok(())
    }
}

/// Ease out over `duration` seconds, starting at `delay`.
fn ease(elapsed: f32, delay: f32, duration: f32) -> f32 {
    let t = ((elapsed - delay) / duration).clamp(0., 1.);
    1. - (1. - t).powi(3)
}

fn view(outcome: Outcome, previous: Option<u32>, new_best: bool, elapsed: Signal<f32>) -> Node {
    let song = &SONGS[outcome.song];
    let letter = grade(outcome.score);
    use_back_handler(true, || request(|ctx| pop(ctx, None)));
    // The grade drops in from twice its size.
    let grade_scale = elapsed.map(|t| {
        let p = ease(t, 0.15, 0.45);
        let k = 2. - p;
        mue_macroquad::style::Transform(vec![mue_macroquad::style::TransformOp::Scale(k, k)])
    });
    let grade_alpha = elapsed.map(|t| ease(t, 0.15, 0.3));
    let shown_score = elapsed.map(move |t| (outcome.score as f32 * ease(t, 0.3, 1.2)) as u32);
    let labels = [("Perfect", 45.), ("Good", 200.), ("Bad", 20.), ("Miss", 350.)];
    let bars = labels.iter().enumerate().map(|(i, (label, hue))| {
        let count = outcome.counts[i];
        let share = count as f32 / outcome.notes.max(1) as f32;
        let fill = elapsed.map(move |t| Size::Percent(100. * share * ease(t, 0.6 + i as f32 * 0.15, 0.6)));
        let color = hsl(*hue, 0.75, 0.62, 1.);
        hstack()
            .style(style! { width: 100%; align-items: center; gap: 0.75rem; })
            .children((
                text(*label).style(style! { width: 4.5rem; font-size: 0.875rem; font-weight: 600; color: {Brush::Solid(color)}; }),
                flexbox()
                    .style(style! { flex: 1; height: 0.5rem; border-radius: 0.25rem; background: {white(0.08)}; })
                    .children(
                        flexbox()
                            .style(style! { height: 100%; border-radius: 0.25rem; background: {Brush::Solid(color)}; })
                            .width(fill),
                    ),
                text(rstr!("{count}")).style(style! {
                    width: 3rem; text-align: right; font-family: monospace; font-size: 0.9375rem; color: {white(0.9)};
                }),
            ))
            .into_node()
    }).collect::<Vec<_>>();
    let difference = previous.map(|previous| outcome.score as i64 - previous as i64);
    let summary = vstack()
        .style(style! { flex: 1; min-width: 12rem; gap: 0.5rem; align-items: center; })
        .children((
            text(letter)
                .style(style! {
                    font-size: 5.5rem; line-height: 6rem; font-weight: 900; color: {Brush::Solid(accent())};
                })
                .transform_list(grade_scale)
                .opacity(grade_alpha),
            text!("{:07}", shown_score.get()).style(style! {
                font-size: 2.5rem; line-height: 2.75rem; font-weight: 700; font-family: monospace; color: {white(0.97)};
            }),
            hstack().style(style! { gap: 0.5rem; align-items: center; flex-wrap: wrap; justify-content: center; }).children((
                when(new_best, || badge("New best").palette(Palette::Orange).variant(BadgeVariant::Solid)),
                when(outcome.counts[2] + outcome.counts[3] == 0, || badge("Full combo").palette(Palette::Yellow).variant(BadgeVariant::Solid)),
                text(match difference {
                    Some(d) => rstr!("{d:+} on your best"),
                    None => rstr!("First clear"),
                })
                .style(style! { font-size: 0.875rem; color: {white(0.6)}; }),
            )),
        ));
    let breakdown = glass()
        .style(style! { flex: 1; min-width: 15rem; padding: 1rem 1.25rem; gap: 0.625rem; })
        .children((
            caption("JUDGMENTS"),
            vstack().style(style! { width: 100%; gap: 0.625rem; }).children(bars),
            hstack().style(style! { width: 100%; gap: 1rem; padding: 0.5rem 0px 0px 0px; }).children((
                vstack().style(style! { flex: 1; gap: 0px; }).children((
                    caption("ACCURACY"),
                    line(rstr!("{:.2}%", outcome.accuracy), 1.25, 700., 0.95),
                )),
                vstack().style(style! { flex: 1; gap: 0px; }).children((
                    caption("MAX COMBO"),
                    line(rstr!("{} / {}", outcome.max_combo, outcome.notes), 1.25, 700., 0.95),
                )),
            )),
        ));
    let info = vstack()
        .style(style! { width: 9rem; gap: 0.375rem; })
        .children((
            art::cover(outcome.song),
            line(song.title, 1.0625, 700., 0.95),
            line(song.artist, 0.8125, 400., 0.6),
            text(rstr!("{} {}", DIFFICULTIES[outcome.difficulty].0, song.levels[outcome.difficulty])).style(style! {
                font-size: 0.8125rem; font-weight: 650; color: {Brush::Solid(difficulty_color(outcome.difficulty))};
            }),
        ));
    vstack()
        .style(style! { width: 100%; height: 100%; padding: 1.25rem 1.5rem; gap: 1rem; })
        .children((
            scroll_area().style(style! { flex: 1; min-height: 0px; width: 100%; }).children(
                flexbox()
                    .style(style! {
                        width: 100%; min-height: 100%;
                        flex-direction: row; flex-wrap: wrap;
                        gap: 1.5rem; align-items: center; justify-content: center;
                    })
                    .children((info, summary, breakdown)),
            ),
            hstack()
                .style(style! { width: 100%; gap: 0.75rem; justify-content: flex-end; flex-shrink: 0; })
                .children((
                    button("Retry")
                        .variant(ButtonVariant::Outline)
                        .on_activate(|| request(|ctx| replace(ctx, PlayScene::new()))),
                    button("Continue")
                        .palette(Palette::Orange)
                        .size(ControlSize::Lg)
                        .on_activate(|| request(|ctx| pop(ctx, None))),
                )),
        ))
        .into_node()
}
