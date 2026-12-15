//! Where each frame's time goes: [`last_frame_stats`].
//!
//! The [`App`](super::App) times its own phases on every frame (a handful of
//! clock reads, so it stays on in release builds) and adds the counters the
//! macroquad batcher keeps while it submits the frame. Sample the result a
//! few times a second for a debug overlay; it is a plain value, not a
//! signal, so reading it does not make anything re-run.
//!
//! ```no_run
//! let stats = mue_macroquad::app::stats::last_frame_stats();
//! println!(
//!     "{:.1} ms layout, {:.1} ms draw, {} draw calls",
//!     stats.layout * 1000.,
//!     stats.draw * 1000.,
//!     stats.draw_calls,
//! );
//! ```

use std::cell::Cell;

/// One finished frame. Times are seconds of CPU time on the main thread.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    /// Interval since the previous frame began.
    pub frame: f32,
    /// Pointer, key, and text input dispatch.
    pub input: f32,
    /// Ready tasks, the host and Scene update callbacks, and Node update
    /// hooks (animations and transitions).
    pub update: f32,
    /// Collecting roots, styles, Taffy layout, and text shaping. Close to zero
    /// on frames where no signal that affects geometry changed.
    pub layout: f32,
    /// Walking the tree and building geometry for the batcher.
    pub draw: f32,
    /// Uploading the batched geometry and issuing draw calls (after the App
    /// frame, while macroquad ends it).
    pub submit: f32,
    /// Whether layout ran this frame instead of reusing the last one.
    pub relayout: bool,
    /// Nodes in the laid-out trees.
    pub nodes: u32,
    pub draw_calls: u32,
    pub vertices: u32,
    /// Render passes: the window plus each offscreen target drawn into.
    pub passes: u32,
}

impl FrameStats {
    /// CPU time the App and the submission took, in seconds.
    pub fn busy(&self) -> f32 {
        self.input + self.update + self.layout + self.draw + self.submit
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Recorder {
    current: FrameStats,
    started: f64,
}

mue_core::local! {
    static RECORDER: Cell<Recorder> = Cell::new(Recorder::default());
    static LAST: Cell<FrameStats> = Cell::new(FrameStats::default());
}

/// The last finished frame.
pub fn last_frame_stats() -> FrameStats {
    LAST.with(Cell::get)
}

pub(super) fn now() -> f64 {
    miniquad::date::now()
}

/// Start a frame: the previous one is finished once macroquad has
/// submitted it, so its counters are complete now.
pub(super) fn begin_frame() {
    let start = now();
    RECORDER.with(|recorder| {
        let mut state = recorder.get();
        if state.started > 0. {
            let counters = macroquad::telemetry::last_frame_counters();
            let mut done = state.current;
            done.frame = (start - state.started) as f32;
            done.submit = counters.submit_time;
            done.draw_calls = counters.draw.draw_calls;
            done.vertices = counters.draw.vertices;
            done.passes = counters.draw.passes;
            LAST.with(|last| last.set(done));
        }
        state.current = FrameStats::default();
        state.started = start;
        recorder.set(state);
    });
}

/// Which App phase a span of time belongs to.
#[derive(Clone, Copy)]
pub(super) enum Phase {
    Input,
    Update,
    Layout,
    Draw,
}

/// Add the time since `since` to `phase`, and return the current time to
/// start the next span from.
pub(super) fn add(phase: Phase, since: f64) -> f64 {
    let end = now();
    let seconds = (end - since) as f32;
    RECORDER.with(|recorder| {
        let mut state = recorder.get();
        let stats = &mut state.current;
        match phase {
            Phase::Input => stats.input += seconds,
            Phase::Update => stats.update += seconds,
            Phase::Layout => stats.layout += seconds,
            Phase::Draw => stats.draw += seconds,
        }
        recorder.set(state);
    });
    end
}

pub(super) fn record_layout(relayout: bool, nodes: usize) {
    RECORDER.with(|recorder| {
        let mut state = recorder.get();
        state.current.relayout |= relayout;
        state.current.nodes = nodes as u32;
        recorder.set(state);
    });
}
