//! Afterglow, a rhythm-game client built as a set of Scenes: a large, real
//! application to test mue against. It is an original design, laid out the
//! way such clients usually are.
//!
//! - [`RhythmScene`] holds the menus: a title screen, the song library, a
//!   chart's details and leaderboard, the player profile, and settings. They
//!   switch inside one Scene with a short cross-fade and keep their state
//!   (scroll positions, tabs). An animated backdrop drawn with macroquad sits
//!   under the UI and takes the selected song's color.
//! - [`play::PlayScene`] is pushed to play a chart: notes drawn with macroquad
//!   fall onto a moving judgment line, under a mue HUD (score, combo,
//!   progress, pause menu). Taps are read from the Scene's raw input; auto
//!   play hits every note.
//! - [`result::ResultScene`] replaces it when the chart ends, with animated
//!   grade, score, and judgment counts.
//!
//! Everything shares one [`Client`]: the library, records, and settings.
mod art;
mod detail;
mod library;
pub mod play;
mod profile;
pub mod result;
mod settings;
mod title;

use super::super::themed_root;
use super::{apply_requests, clear, pop, receive, request};
use macroquad::prelude::{Color as MqColor, draw_circle, draw_poly, draw_poly_lines};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    CallbackResult, Scene, SceneContext, SceneEvent, SceneFrame, SceneRender, SceneRoot,
    input::back::use_back_handler,
    motion::transition::Transition,
    paint::{color::Color, shader::Brush},
    style::Styleable,
};
use std::rc::Rc;

/// One song in the library.
pub struct Song {
    pub title: &'static str,
    pub artist: &'static str,
    pub charter: &'static str,
    pub bpm: u16,
    /// Length in seconds.
    pub length: u16,
    /// The cover's base hue in degrees.
    pub hue: f32,
    /// Level of each difficulty (see [`DIFFICULTIES`]).
    pub levels: [u8; 4],
    /// Added in the latest update.
    pub new: bool,
}

pub const SONGS: [Song; 14] = [
    Song { title: "Neon Tide", artist: "Kaori Lune", charter: "fennel", bpm: 174, length: 132, hue: 196., levels: [3, 7, 11, 14], new: false },
    Song { title: "Paper Satellites", artist: "Odd Meridian", charter: "tamsin", bpm: 128, length: 118, hue: 32., levels: [2, 5, 9, 12], new: false },
    Song { title: "Glasswing", artist: "Sora & the Static", charter: "fennel", bpm: 150, length: 141, hue: 282., levels: [4, 8, 12, 15], new: true },
    Song { title: "Midnight Arcade", artist: "VECTORLINE", charter: "q.e.d.", bpm: 140, length: 125, hue: 320., levels: [3, 6, 10, 13], new: false },
    Song { title: "Hollow Lanterns", artist: "Mirei Aster", charter: "tamsin", bpm: 96, length: 154, hue: 44., levels: [1, 4, 8, 11], new: false },
    Song { title: "Crimson Overdrive", artist: "Hexfall", charter: "gale", bpm: 200, length: 117, hue: 352., levels: [5, 9, 13, 16], new: true },
    Song { title: "Saltwater Hymn", artist: "Juniper Coast", charter: "q.e.d.", bpm: 110, length: 166, hue: 178., levels: [2, 5, 8, 11], new: false },
    Song { title: "Lattice", artist: "t.n.r.", charter: "gale", bpm: 165, length: 109, hue: 140., levels: [4, 7, 11, 14], new: false },
    Song { title: "Starboard", artist: "Quiet Harbor", charter: "fennel", bpm: 132, length: 128, hue: 220., levels: [2, 6, 9, 12], new: false },
    Song { title: "Afterimage", artist: "Kaori Lune", charter: "tamsin", bpm: 186, length: 136, hue: 260., levels: [4, 8, 12, 15], new: false },
    Song { title: "Copper Bloom", artist: "Field Notes", charter: "q.e.d.", bpm: 120, length: 147, hue: 18., levels: [1, 4, 7, 10], new: true },
    Song { title: "Event Horizon Waltz", artist: "Celeste Ito", charter: "gale", bpm: 210, length: 158, hue: 240., levels: [6, 10, 14, 16], new: false },
    Song { title: "Ribbon Theory", artist: "Odd Meridian", charter: "fennel", bpm: 155, length: 121, hue: 300., levels: [3, 7, 10, 13], new: false },
    Song { title: "Kitefall", artist: "Ume Ando", charter: "tamsin", bpm: 144, length: 133, hue: 160., levels: [2, 6, 10, 13], new: false },
];

/// Difficulty names, in order, with their hues.
pub const DIFFICULTIES: [(&str, f32); 4] =
    [("Easy", 150.), ("Normal", 205.), ("Hard", 352.), ("Extreme", 280.)];

/// The best play of one chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    pub score: u32,
    /// Percent.
    pub accuracy: f32,
    pub full_combo: bool,
    /// Days ago.
    pub played: u32,
}

impl Record {
    pub fn grade(&self) -> &'static str {
        grade(self.score)
    }
}

pub fn grade(score: u32) -> &'static str {
    match score {
        1_000_000.. => "P",
        990_000.. => "SS",
        950_000.. => "S",
        900_000.. => "A",
        820_000.. => "B",
        700_000.. => "C",
        _ => "D",
    }
}

/// A small deterministic hash for demo data.
pub fn noise(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.
}

fn starting_records() -> Vec<[Option<Record>; 4]> {
    (0..SONGS.len() as u32)
        .map(|song| {
            std::array::from_fn(|difficulty| {
                let seed = song * 7 + difficulty as u32;
                // Harder charts are played less, and scored lower.
                if noise(seed) > 0.85 - difficulty as f32 * 0.17 {
                    return None;
                }
                let quality = noise(seed + 101).powf(0.35 + difficulty as f32 * 0.25);
                let score = (640_000. + quality * 360_000.) as u32;
                Some(Record {
                    score: score.min(1_000_000),
                    accuracy: 82. + quality * 18.,
                    full_combo: quality > 0.93,
                    played: (noise(seed + 7) * 40.) as u32,
                })
            })
        })
        .collect()
}

/// The menu screens of [`RhythmScene`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    Library,
    Detail,
    Profile,
    Settings,
}

/// How the library is narrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Favourites,
    New,
    Unplayed,
}

/// How the library is ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Title,
    Artist,
    Level,
    Bpm,
}

/// Player settings, shared by every screen and the play Scene.
#[derive(Clone, Copy)]
pub struct Settings {
    pub player: Signal<String>,
    /// Input offset in milliseconds; shared with the calibration Scene.
    pub offset: Signal<f32>,
    pub speed: Signal<f32>,
    pub note_size: Signal<f32>,
    pub music: Signal<f32>,
    pub effects: Signal<f32>,
    pub hit_sounds: Signal<bool>,
    pub auto_play: Signal<bool>,
    pub fc_indicator: Signal<bool>,
    pub dim: Signal<f32>,
    pub particles: Signal<bool>,
    pub language: Signal<&'static str>,
}

/// The client's state: navigation, library, records, and settings.
#[derive(Clone, Copy)]
pub struct Client {
    pub screen: Signal<Screen>,
    history: Signal<Vec<Screen>>,
    pub song: Signal<usize>,
    pub difficulty: Signal<usize>,
    pub favourites: Signal<Vec<bool>>,
    pub records: Signal<Vec<[Option<Record>; 4]>>,
    pub query: Signal<String>,
    pub filter: Signal<Filter>,
    pub sort: Signal<Sort>,
    /// Charts played in this session.
    pub plays: Signal<u32>,
    pub settings: Settings,
}

thread_local! {
    static CLIENT: Client = Scope::null().run(|| Client {
        screen: signal(Screen::Title),
        history: signal(Vec::new()),
        song: signal(0),
        difficulty: signal(2),
        favourites: signal((0..SONGS.len()).map(|i| i % 4 == 1).collect()),
        records: signal(starting_records()),
        query: signal(String::new()),
        filter: signal(Filter::All),
        sort: signal(Sort::Title),
        plays: signal(0),
        settings: Settings {
            player: signal("Nova".to_string()),
            offset: super::offset(),
            speed: signal(6.5),
            note_size: signal(1.),
            music: signal(80.),
            effects: signal(60.),
            hit_sounds: signal(true),
            auto_play: signal(true),
            fc_indicator: signal(true),
            dim: signal(55.),
            particles: signal(true),
            language: signal("English"),
        },
    });
}

/// The shared client state.
pub fn client() -> Client {
    CLIENT.with(|client| *client)
}

impl Client {
    /// Open `screen`, remembering the current one for [`Client::back`].
    pub fn go(self, screen: Screen) {
        let current = self.screen.get_untracked();
        if current != screen {
            self.history.update(|history| history.push(current));
            self.screen.set(screen);
        }
    }

    /// Return to the previous screen; false on the title screen.
    pub fn back(self) -> bool {
        let mut previous = None;
        if !self.history.get_clone_untracked().is_empty() {
            self.history.update(|history| previous = history.pop());
        }
        match previous {
            Some(screen) => {
                self.screen.set(screen);
                true
            }
            None => false,
        }
    }

    /// The selected song and difficulty's best record.
    pub fn record(self, song: usize, difficulty: usize) -> Option<Record> {
        self.records.get_clone()[song][difficulty]
    }

    /// Store a play's result; true when it beats the best record.
    pub fn submit(self, song: usize, difficulty: usize, record: Record) -> bool {
        self.plays.update(|plays| *plays += 1);
        let best = self.record(song, difficulty);
        let better = best.is_none_or(|best| record.score > best.score);
        if better {
            self.records.update(|records| records[song][difficulty] = Some(record));
        }
        better
    }

    /// The player's rating: the average chart constant of the best ten
    /// plays, weighted by accuracy.
    pub fn rating(self) -> f32 {
        let records = self.records.get_clone();
        let mut values: Vec<f32> = {
            records
                .iter()
                .enumerate()
                .flat_map(|(song, charts)| {
                    charts.iter().enumerate().filter_map(move |(difficulty, record)| {
                        let record = (*record)?;
                        let level = SONGS[song].levels[difficulty] as f32;
                        let factor = ((record.accuracy - 70.) / 30.).clamp(0., 1.).powi(2);
                        Some(level * factor)
                    })
                })
                .collect()
        };
        values.sort_by(|a, b| b.total_cmp(a));
        let top: Vec<f32> = values.into_iter().take(10).collect();
        if top.is_empty() { 0. } else { top.iter().sum::<f32>() / top.len() as f32 }
    }
}

// Colors.

/// A color from hue (degrees), saturation, and lightness (0 to 1).
pub fn hsl(hue: f32, saturation: f32, lightness: f32, alpha: f32) -> Color {
    let h = hue.rem_euclid(360.) / 60.;
    let c = (1. - (2. * lightness - 1.).abs()) * saturation;
    let x = c * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = lightness - c / 2.;
    Color::new(r + m, g + m, b + m, alpha)
}

pub fn white(alpha: f32) -> Brush {
    Brush::Solid(Color::new(1., 1., 1., alpha))
}

/// The client's accent: a warm amber.
pub fn accent() -> Color {
    Color::from_rgba(255, 184, 77, 255)
}

pub fn difficulty_color(difficulty: usize) -> Color {
    hsl(DIFFICULTIES[difficulty].1, 0.75, 0.6, 1.)
}

/// The translucent panel every screen is built from.
pub fn glass() -> FlexboxBuilder {
    flexbox().style(style! {
        flex-direction: column;
        border-radius: 1rem;
        background: {white(0.06)};
        border-width: 1px;
        border-color: {white(0.1)};
    })
}

/// Small uppercase label above a value.
pub fn caption(content: impl Into<Prop<Rc<str>>>) -> FlexboxBuilder {
    flexbox().children(text(content).style(style! {
        font-size: 0.6875rem;
        line-height: 1rem;
        font-weight: 600;
        letter-spacing: 0.08rem;
        color: {white(0.5)};
    }))
}

/// One line of text that ends in an ellipsis when it does not fit.
pub fn line(content: impl Into<Prop<Rc<str>>>, size: f32, weight: f32, alpha: f32) -> Node {
    text(content)
        .style(style! {
            font-size: {mue_macroquad::style::FontSize::Rem(size)};
            line-height: {mue_macroquad::style::Size::Rem(size * 1.35)};
            font-weight: {mue_macroquad::font::Weight(weight as u16)};
            color: {white(alpha)};
            white-space: nowrap;
            text-overflow: ellipsis;
            min-width: 0px;
        })
        .into_node()
}

/// A top bar with a back button, a title, and optional trailing content.
pub fn top_bar(title: &'static str, trailing: impl IntoChildren) -> Node {
    let c = client();
    hstack()
        .style(style! { width: 100%; gap: 0.75rem; align-items: center; flex-shrink: 0; })
        .children((
            icon_button(super::super::icons::ico("chevron-left"))
                .variant(ButtonVariant::Ghost)
                .on_activate(move || {
                    c.back();
                }),
            line(title, 1.375, 700., 0.95),
            flexbox().style(style! { flex: 1; }),
            hstack().style(style! { gap: 0.5rem; align-items: center; }).children(trailing),
        ))
        .into_node()
}

/// The menus as one Scene.
pub struct RhythmScene {
    root: Node,
    time: f32,
    /// The backdrop's hue, easing towards the selected song's.
    hue: f32,
}

impl RhythmScene {
    pub fn new() -> Self {
        let c = client();
        c.screen.set(Screen::Title);
        c.history.set(Vec::new());
        Self {
            root: themed_root(view),
            time: 0.,
            hue: SONGS[c.song.get_untracked()].hue,
        }
    }
}

impl Scene for RhythmScene {
    fn event(&mut self, event: SceneEvent<'_>, _ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        // Calibration pops with an offset; it is the settings' offset too.
        if let SceneEvent::Returned(result) = event {
            receive(result);
        }
        Ok(())
    }

    fn update(&mut self, ctx: &mut SceneContext<'_>) -> CallbackResult<()> {
        let dt = ctx.frame.dt;
        self.time += dt;
        let target = SONGS[client().song.get_untracked()].hue;
        // The shorter way around the color wheel.
        let delta = (target - self.hue + 540.).rem_euclid(360.) - 180.;
        self.hue = (self.hue + delta * (1. - (-dt * 4.).exp())).rem_euclid(360.);
        apply_requests(ctx);
        Ok(())
    }

    fn layout(&mut self, frame: &SceneFrame, roots: &mut Vec<SceneRoot>) -> CallbackResult<()> {
        roots.push(SceneRoot::new(*self.root, frame.viewport));
        Ok(())
    }

    fn render(&mut self, render: &mut SceneRender<'_>) -> CallbackResult<()> {
        let frame = render.frame;
        draw_backdrop(&frame, self.time, self.hue);
        render.draw(*self.root)?;
        Ok(())
    }
}

fn mq(color: Color) -> MqColor {
    MqColor::new(color.r, color.g, color.b, color.a)
}

/// A dark field in the song's color, soft glows, slowly turning rings, and
/// rising specks.
fn draw_backdrop(frame: &SceneFrame, time: f32, hue: f32) {
    clear(frame, mq(hsl(hue, 0.45, 0.07, 1.)));
    let v = frame.viewport;
    let reach = v.w.max(v.h);
    for (i, (x, y, r, shift)) in [(0.18, 0.2, 0.55, 0.), (0.85, 0.75, 0.6, 40.), (0.6, 0.1, 0.35, -50.)]
        .into_iter()
        .enumerate()
    {
        let phase = time * 0.2 + i as f32 * 2.1;
        let cx = v.x + v.w * (x + 0.04 * phase.sin());
        let cy = v.y + v.h * (y + 0.04 * (phase * 1.3).cos());
        for step in 0..5 {
            let k = 1. - step as f32 / 5.;
            draw_poly(cx, cy, 64, reach * r * k, 0., mq(hsl(hue + shift, 0.7, 0.45, 0.035)));
        }
    }
    let (cx, cy) = (v.x + v.w * 0.72, v.y + v.h * 0.5);
    for ring in 0..3 {
        let radius = reach * (0.22 + ring as f32 * 0.11);
        let turn = time * (6. + ring as f32 * 3.) * if ring % 2 == 0 { 1. } else { -1. };
        draw_poly_lines(cx, cy, 6 + ring as u8 * 2, radius, turn, 1.5, mq(hsl(hue, 0.5, 0.75, 0.06)));
    }
    for i in 0..36 {
        let seed = i as u32 * 13;
        let speed = 12. + noise(seed) * 24.;
        let x = v.x + v.w * noise(seed + 1);
        let y = v.y + v.h - ((time * speed + noise(seed + 2) * v.h) % (v.h + 20.));
        let alpha = 0.08 + noise(seed + 3) * 0.18;
        draw_circle(x, y, 1. + noise(seed + 4) * 1.6, mq(hsl(hue + 20., 0.6, 0.85, alpha)));
    }
}

fn view() -> Node {
    let c = client();
    // Back and Escape go up one screen, and leave from the title screen.
    use_back_handler(true, move || {
        if !c.back() {
            request(|ctx| pop(ctx, None));
        }
    });
    let screen = |which: Screen, build: fn() -> Node| {
        presence(c.screen.map(move |screen| screen == which), build)
            .keep_mounted(true)
            .animation(PresenceAnimation::fade().scale(0.985))
            .transition(Transition::ease_out(0.22))
            .style(style! { position: absolute; inset: 0px; })
    };
    flexbox()
        .style(style! { width: 100%; height: 100%; position: relative; })
        .children((
            screen(Screen::Title, title::view),
            screen(Screen::Library, library::view),
            screen(Screen::Detail, detail::view),
            screen(Screen::Profile, profile::view),
            screen(Screen::Settings, settings::view),
        ))
        .into_node()
}

/// The padding every screen uses, roomier on wide windows.
pub fn screen_frame() -> FlexboxBuilder {
    flexbox().style(style! {
        width: 100%;
        height: 100%;
        flex-direction: column;
        padding: 1.25rem 1.5rem;
        gap: 1rem;
    })
}
