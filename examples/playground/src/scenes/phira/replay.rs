//! Replays, as Phira's judge-refactor branch keeps them: each finished play
//! records its touches, kept per chart (your best and your five latest), to
//! watch again, export to a file, or import a file someone shared. Here a
//! replay is its record and who played it; nothing is read or written.
use super::data::{self, Chart, Record};
use mue_core::prelude::*;
use std::{cell::RefCell, collections::HashSet, rc::Rc};

/// How many of your latest plays a chart keeps besides your best.
const LATEST: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub id: u32,
    pub chart: i32,
    pub record: Record,
    /// Who played it, for an imported replay; you otherwise.
    pub player: Option<Rc<str>>,
}

impl Replay {
    /// Your best of the chart's own replays.
    pub fn best(&self) -> bool {
        self.player.is_none() && self.record.best
    }
}

mue::core::local! {
    static REPLAYS: Signal<Rc<Vec<Replay>>> = Scope::null().run(|| signal(Rc::new(Vec::new())));
    static NEXT: std::cell::Cell<u32> = const { std::cell::Cell::new(1) };
    /// Charts whose demo replays were made.
    static SEEDED: RefCell<HashSet<i32>> = RefCell::new(HashSet::new());
}

fn replays() -> Signal<Rc<Vec<Replay>>> {
    REPLAYS.with(|r| *r)
}

fn next_id() -> u32 {
    NEXT.with(|n| n.replace(n.get() + 1))
}

/// How long `chart` plays, in seconds (a stand-in: charts carry no length
/// here).
pub fn length(chart: &Chart) -> f32 {
    96. + (chart.id.unsigned_abs() % 64) as f32
}

/// The replays of `chart`: your best first, then the latest. Tracked.
pub fn of(chart: i32) -> Vec<Replay> {
    let mut list: Vec<Replay> = replays().get_clone().iter().filter(|r| r.chart == chart).cloned().collect();
    list.sort_by(|a, b| b.best().cmp(&a.best()).then(b.id.cmp(&a.id)));
    list
}

/// Give `chart` the replays of the plays it already has (your best, and
/// an earlier try), once.
pub fn seed(chart: &Chart) {
    if !SEEDED.with_borrow_mut(|seeded| seeded.insert(chart.id)) {
        return;
    }
    let Some(best) = data::best(chart.id) else { return };
    let mut earlier = best.clone();
    let slip = 3 + chart.id.unsigned_abs() % 9;
    earlier.perfect = earlier.perfect.saturating_sub(slip);
    earlier.good += slip.saturating_sub(2);
    earlier.miss += 2.min(slip);
    earlier.max_combo = earlier.max_combo * 3 / 5;
    earlier.score = data::score(earlier.perfect, earlier.good, earlier.notes(), earlier.max_combo);
    earlier.accuracy = data::accuracy(earlier.perfect, earlier.good, earlier.notes());
    earlier.full_combo = false;
    earlier.best = false;
    let mut best = best;
    best.best = true;
    let id = chart.id;
    replays().update(|all| {
        let all = Rc::make_mut(all);
        all.push(Replay { id: next_id(), chart: id, record: earlier, player: None });
        all.push(Replay { id: next_id(), chart: id, record: best, player: None });
    });
}

/// Keep the replay of a play you just finished on its chart, and drop
/// what falls out of your best and five latest.
pub fn keep(record: Record) -> Replay {
    let chart = record.chart;
    let replay = Replay { id: next_id(), chart, record, player: None };
    let kept = replay.clone();
    replays().update(|all| {
        let all = Rc::make_mut(all);
        all.push(kept);
        // Your best of the chart: the highest score.
        let best = all.iter().filter(|r| r.chart == chart && r.player.is_none()).max_by_key(|r| (r.record.score, r.id)).map(|r| r.id);
        for r in all.iter_mut().filter(|r| r.chart == chart && r.player.is_none()) {
            r.record.best = Some(r.id) == best;
        }
        let mut latest: Vec<u32> = all.iter().filter(|r| r.chart == chart && r.player.is_none() && !r.record.best).map(|r| r.id).collect();
        latest.sort_unstable_by(|a, b| b.cmp(a));
        latest.truncate(LATEST);
        all.retain(|r| r.chart != chart || r.player.is_some() || r.record.best || latest.contains(&r.id));
    });
    replay
}

/// Import a replay of `chart` (a demo: a shared play by another player).
pub fn import(chart: &Chart) -> Replay {
    const PLAYERS: [&str; 4] = ["Mivik", "Sakura", "Lumen", "Kiri"];
    let seed = (chart.id.unsigned_abs() as usize + replays().get_clone_untracked().len()) % PLAYERS.len();
    let notes = super::song::notes(chart);
    let (good, miss) = (seed as u32 * 2 + 1, seed as u32 % 2);
    let perfect = notes.saturating_sub(good + miss);
    let max_combo = if miss == 0 { notes } else { notes * 4 / 5 };
    let record = Record {
        chart: chart.id,
        score: data::score(perfect, good, notes, max_combo),
        accuracy: data::accuracy(perfect, good, notes),
        perfect,
        good,
        miss,
        speed: 1.,
        max_combo,
        full_combo: miss == 0,
        time: format!("{}T00:00:00Z", data::today()),
        ..Default::default()
    };
    let replay = Replay { id: next_id(), chart: chart.id, record, player: Some(PLAYERS[seed].into()) };
    let kept = replay.clone();
    replays().update(|all| Rc::make_mut(all).push(kept));
    replay
}

pub fn remove(id: u32) {
    replays().update(|all| Rc::make_mut(all).retain(|r| r.id != id));
}

/// The file an exported replay would be saved as.
pub fn file_name(chart: &Chart, replay: &Replay) -> String {
    let day = replay.record.time.get(..10).unwrap_or("");
    format!("{}-{}-{}.phirarec", chart.name, day, replay.record.score)
}
