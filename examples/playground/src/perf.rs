//! Frame cost: a live HUD and a benchmark that visits every page.
//!
//! The HUD samples `last_frame_stats` four times a second and shows where
//! the frame's CPU time went. The benchmark opens each page, measures it
//! idle and while scrolling at a steady speed, and reports the averages, so
//! a change can be compared before and after on the device that matters.
//! Start it from the Performance page, or launch the desktop playground
//! with `MUE_BENCH=1` to run it once, print the table, and quit. With
//! `MUE_SHOTS=<folder>` as well, it saves a screenshot of each page when it
//! has settled, for comparing rendering before and after a change, and
//! `MUE_BENCH_PAGES=2,5` limits it to those pages.

use super::controls::*;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    app::stats::{FrameStats, last_frame_stats},
    math::Vector,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable},
};
use std::{cell::RefCell, fmt::Write, rc::Rc};

const PAGE: &str = "Performance";

thread_local! {
    static HUD: Signal<bool> = Scope::null().run(|| signal(false));
    static SAMPLE: Signal<FrameStats> = Scope::null().run(|| signal(FrameStats::default()));
    static REPORT: Signal<Rc<str>> = Scope::null().run(|| signal(Rc::from("")));
    static BENCH: RefCell<Option<Bench>> = const { RefCell::new(None) };
}

/// Whether the frame-cost HUD is shown.
pub fn hud_visible() -> Signal<bool> {
    HUD.with(|hud| *hud)
}

/// Stats averaged over the frames since the HUD last sampled.
#[derive(Clone, Copy, Default)]
struct Sum {
    frames: u32,
    relayouts: u32,
    total: FrameStats,
}

impl Sum {
    fn add(&mut self, stats: FrameStats) {
        let t = &mut self.total;
        self.frames += 1;
        self.relayouts += stats.relayout as u32;
        t.frame += stats.frame;
        t.input += stats.input;
        t.update += stats.update;
        t.layout += stats.layout;
        t.draw += stats.draw;
        t.submit += stats.submit;
        t.nodes = t.nodes.max(stats.nodes);
        t.draw_calls = t.draw_calls.max(stats.draw_calls);
        t.vertices = t.vertices.max(stats.vertices);
        t.passes = t.passes.max(stats.passes);
    }

    fn relayout_share(&self) -> f32 {
        self.relayouts as f32 / self.frames.max(1) as f32
    }

    /// Mean times; counts are the maximum seen.
    fn mean(&self) -> FrameStats {
        let n = self.frames.max(1) as f32;
        let t = self.total;
        FrameStats {
            frame: t.frame / n,
            input: t.input / n,
            update: t.update / n,
            layout: t.layout / n,
            draw: t.draw / n,
            submit: t.submit / n,
            relayout: self.relayouts * 2 > self.frames,
            ..t
        }
    }
}

thread_local! {
    static RUNNING: RefCell<Sum> = RefCell::new(Sum::default());
    /// A page whose screenshot is due after the next frame is drawn.
    static SHOT_DUE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Call after the App frame is drawn, before `next_frame`: saves a due
/// screenshot.
pub fn after_draw() {
    let Some(page) = SHOT_DUE.with(|due| due.take()) else {
        return;
    };
    let Some(folder) = std::env::var_os("MUE_SHOTS") else {
        return;
    };
    let path = std::path::Path::new(&folder).join(format!("{page:02}.png"));
    // Draws still batched would be missing from the capture.
    unsafe { macroquad::window::get_internal_gl() }.flush();
    macroquad::texture::get_screen_data().export_png(&path.to_string_lossy());
}

/// Call once per frame from the host loop, after the App frame.
pub fn tick() {
    let stats = last_frame_stats();
    RUNNING.with(|sum| sum.borrow_mut().add(stats));
    BENCH.with(|bench| {
        let mut slot = bench.borrow_mut();
        if let Some(bench) = slot.as_mut()
            && bench.step(stats)
        {
            let bench = slot.take().unwrap();
            let report = bench.report();
            println!("{report}");
            REPORT.with(|out| out.set(report.into()));
            if bench.quit_when_done {
                std::process::exit(0);
            }
        }
    });
}

/// Publish the mean since the last sample (four times a second), while the
/// HUD or the Performance page shows it: a new sample changes text, which
/// lays the window out again.
fn sample() {
    let mean = RUNNING.with(|sum| std::mem::take(&mut *sum.borrow_mut()).mean());
    let shown = hud_visible().get_untracked() || super::current_page() == super::PERFORMANCE;
    if shown && BENCH.with(|bench| bench.borrow().is_none()) {
        SAMPLE.with(|sample| sample.set(mean));
    }
}

fn ms(seconds: f32) -> f32 {
    seconds * 1000.
}

/// The phases of a frame, with their HUD colors.
const PHASES: [(&str, Color); 5] = [
    ("input", Color::from_rgba(148, 163, 184, 255)),
    ("update", Color::from_rgba(168, 85, 247, 255)),
    ("layout", Color::from_rgba(234, 179, 8, 255)),
    ("draw", Color::from_rgba(59, 130, 246, 255)),
    ("submit", Color::from_rgba(34, 197, 94, 255)),
];

fn phase_times(stats: &FrameStats) -> [f32; 5] {
    [stats.input, stats.update, stats.layout, stats.draw, stats.submit]
}

/// A bar of the phases against a 60 fps budget (the bar's full width).
fn budget_bar(sample: ReadSignal<FrameStats>) -> Node {
    const BUDGET: f32 = 1. / 60.;
    let segments = (0..PHASES.len())
        .map(|phase| {
            flexbox()
                .style(mue_macroquad::style! {
                    height: 100%;
                    background: {Brush::Solid(PHASES[phase].1)};
                    width: {sample.map(move |stats| {
                        Size::Percent((phase_times(&stats)[phase] / BUDGET * 100.).min(100.))
                    })};
                })
                .into_node()
        })
        .collect::<Vec<_>>();
    hstack()
        .style(mue_macroquad::style! {
            width: 100%; height: 6px;
            gap: 0px;
            border-radius: 3px;
            overflow: hidden;
            background: {Brush::Solid(Color::from_rgba(127, 127, 127, 60))};
        })
        .children(segments)
        .into_node()
}

fn hud_lines(stats: FrameStats) -> Rc<str> {
    let fps = if stats.frame > 0. { 1. / stats.frame } else { 0. };
    let mut out = format!("{fps:>3.0} fps {:>5.1} ms  busy {:.1} ms\n", ms(stats.frame), ms(stats.busy()));
    for ((name, _), time) in PHASES.iter().zip(phase_times(&stats)) {
        let _ = write!(out, "{name} {:.2}  ", ms(time));
    }
    let _ = write!(
        out,
        "\n{} nodes{}  {} draws  {} passes  {}k vtx",
        stats.nodes,
        if stats.relayout { " (relayout)" } else { "" },
        stats.draw_calls,
        stats.passes,
        stats.vertices / 1000,
    );
    out.into()
}

/// The HUD, for the App overlay: a small panel in the bottom-left corner
/// that ignores the pointer.
pub fn hud() -> mue_macroquad::node::ChildrenPlan {
    let visible = hud_visible();
    use_interval(0.25, sample);
    let sample = SAMPLE.with(|sample| **sample);
    flexbox()
        .style(mue_macroquad::style! {
            position: absolute;
            left: 8px; bottom: 8px;
            width: 300px;
            padding: 8px;
            gap: 6px;
            flex-direction: column;
            border-radius: 6px;
            background: {Brush::Solid(Color::from_rgba(15, 23, 42, 210))};
            color: {Brush::Solid(Color::from_rgba(226, 232, 240, 255))};
        })
        .children((
            text(sample.map(hud_lines)).style(mue_macroquad::style! {
                font-size: 11px; line-height: 15px;
                font-family: monospace;
            }),
            budget_bar(sample),
        ))
        .show_if(visible)
}

/// How the benchmark moves through one page.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Settle,
    Idle,
    Scroll,
}

/// Seconds to wait after opening a page (its slide-in takes 0.2 s).
const SETTLE: f32 = 0.6;
/// Seconds to measure each stage.
const MEASURE: f32 = 1.5;
/// Logical pixels scrolled per frame.
const SCROLL_SPEED: f32 = 14.;

struct PageResult {
    page: &'static str,
    idle: FrameStats,
    /// Share of idle frames that laid out again.
    idle_relayout: f32,
    scroll: FrameStats,
    scroll_relayout: f32,
}

struct Bench {
    /// Pages still to visit after the current one.
    queue: std::collections::VecDeque<usize>,
    page: usize,
    stage: Stage,
    elapsed: f32,
    sum: Sum,
    direction: f32,
    results: Vec<PageResult>,
    idle: FrameStats,
    idle_relayout: f32,
    quit_when_done: bool,
}

impl Bench {
    fn new(quit_when_done: bool) -> Self {
        let mut queue: std::collections::VecDeque<usize> = std::env::var("MUE_BENCH_PAGES")
            .ok()
            .map(|pages| pages.split(',').filter_map(|page| page.trim().parse().ok()).collect())
            .unwrap_or_else(|| (0..super::PAGES.len()).collect());
        queue.retain(|&page| page < super::PAGES.len());
        let page = queue.pop_front().unwrap_or(0);
        super::open_page(page);
        Self {
            queue,
            page,
            stage: Stage::Settle,
            elapsed: 0.,
            sum: Sum::default(),
            direction: 1.,
            results: Vec::new(),
            idle: FrameStats::default(),
            idle_relayout: 0.,
            quit_when_done,
        }
    }

    /// Record one frame; true when every page is done.
    fn step(&mut self, stats: FrameStats) -> bool {
        self.elapsed += stats.frame;
        match self.stage {
            Stage::Settle => {
                if self.elapsed >= SETTLE {
                    super::scroll_page(self.page, None);
                    SHOT_DUE.with(|due| due.set(Some(self.page)));
                    self.next(Stage::Idle);
                }
            }
            Stage::Idle => {
                self.sum.add(stats);
                if self.elapsed >= MEASURE {
                    self.idle = self.sum.mean();
                    self.idle_relayout = self.sum.relayout_share();
                    self.direction = 1.;
                    self.next(Stage::Scroll);
                }
            }
            Stage::Scroll => {
                self.sum.add(stats);
                // Back and forth over the page at a steady speed.
                if !super::scroll_page(self.page, Some(SCROLL_SPEED * self.direction)) {
                    self.direction = -self.direction;
                }
                if self.elapsed >= MEASURE {
                    self.results.push(PageResult {
                        page: super::PAGES[self.page].0,
                        idle: self.idle,
                        idle_relayout: self.idle_relayout,
                        scroll: self.sum.mean(),
                        scroll_relayout: self.sum.relayout_share(),
                    });
                    let Some(page) = self.queue.pop_front() else {
                        return true;
                    };
                    self.page = page;
                    super::open_page(self.page);
                    self.next(Stage::Settle);
                }
            }
        }
        false
    }

    fn next(&mut self, stage: Stage) {
        self.stage = stage;
        self.elapsed = 0.;
        self.sum = Sum::default();
    }

    fn report(&self) -> String {
        let mut out = String::from(
            "page                  | idle ms: upd  lay  draw  sub relay | scroll ms: upd  lay  draw  sub relay | nodes draws
",
        );
        let mut idle_total = 0.;
        let mut scroll_total = 0.;
        for r in &self.results {
            let (i, s) = (&r.idle, &r.scroll);
            idle_total += i.busy();
            scroll_total += s.busy();
            let _ = writeln!(
                out,
                "{:<21} | {:>12.2} {:>4.2} {:>5.2} {:>4.2} {:>4.0}% | {:>14.2} {:>4.2} {:>5.2} {:>4.2} {:>4.0}% | {:>5} {:>5}",
                r.page,
                ms(i.update), ms(i.layout), ms(i.draw), ms(i.submit), r.idle_relayout * 100.,
                ms(s.update), ms(s.layout), ms(s.draw), ms(s.submit), r.scroll_relayout * 100.,
                s.nodes, s.draw_calls,
            );
        }
        let n = self.results.len().max(1) as f32;
        let _ = write!(
            out,
            "mean busy: idle {:.2} ms, scrolling {:.2} ms",
            ms(idle_total / n),
            ms(scroll_total / n),
        );
        out
    }
}

/// Start the benchmark (from the page, or `MUE_BENCH=1` at launch).
pub fn start_bench(quit_when_done: bool) {
    hud_visible().set(false);
    BENCH.with(|bench| *bench.borrow_mut() = Some(Bench::new(quit_when_done)));
}

fn hud_card() -> Node {
    let sample = SAMPLE.with(|sample| **sample);
    card(
        "Frame cost",
        (
            switch()
                .checked(hud_visible())
                .label("Show HUD over every page")
                .size(mue_components::system::ControlSize::Sm),
            mono(sample.map(hud_lines)),
            budget_bar(sample),
            hint(
                "Times are CPU milliseconds per frame on the main thread. The bar is a 60 fps \
                 budget: input, update (tasks, animations), layout (styles, Taffy, text), draw \
                 (building geometry), and submit (uploading it and issuing draw calls). GPU time \
                 is not included. Tap the fps readout in the header to toggle the HUD.",
            ),
        ),
    )
}

fn bench_card() -> Node {
    let report = REPORT.with(|report| **report);
    card(
        "Benchmark",
        (
            row((button("Run benchmark")
                .primary(true)
                .on_activate(|| start_bench(false)),)),
            hint(
                "Visits every page: settles, measures 1.5 s idle, then 1.5 s scrolling back and \
                 forth. Takes about a minute; leave the device alone meanwhile. The table is also \
                 printed to the log.",
            ),
            text(report).style(mue_macroquad::style! {
                min-width: 0px;
                font-size: 11px; line-height: 15px;
                font-family: monospace;
                text-wrap: {false};
                color: {foreground()};
            }),
        ),
    )
}

pub fn page() -> Node {
    page_body((
        hud_card(),
        bench_card(),
        super::stress::cards(),
        checklist(
            PAGE,
            &[
                "The HUD shows plausible numbers and follows interaction",
                "Idle pages show no relayout and little update time",
                "Scrolling a page does not relayout it every frame",
                "The benchmark finishes and prints a table",
            ],
        ),
    ))
}

/// For `scroll_page`: scroll a page's area by `delta`, or to the top.
pub fn scroll(handle: &ScrollAreaHandle, delta: Option<f32>) -> bool {
    match delta {
        None => {
            handle.scroll_to_top(false);
            true
        }
        Some(delta) => {
            let before = handle.offset().y;
            handle.scroll_by(Vector::new(0., delta), false);
            let max = handle.max_offset().y;
            let after = (before + delta).clamp(0., max);
            // Report whether there is room to keep going this way.
            if delta > 0. { after < max } else { after > 0. }
        }
    }
}
