//! What the screens show: charts, players, and records, in the shapes the
//! Phira API sends them (phira-web's `Chart`, `User`, and `Record`), and the
//! colors that carry their meaning: level classes, the difficulty scale,
//! grades, and judgments.
//!
//! Online charts come from the API. The Local tab holds a few demo charts
//! with drawn covers, so the screens work offline (and on the web build).
use super::net::{self, Load};
use mue_core::prelude::*;
use mue_macroquad::paint::{
    color::Color,
    shader::{Brush, ColorStop, linear_gradient},
};
use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

// API shapes.

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApiChart {
    pub id: i32,
    pub name: String,
    pub level: String,
    pub difficulty: f32,
    pub charter: String,
    pub composer: String,
    pub illustrator: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub ranked: bool,
    #[serde(default)]
    pub reviewed: bool,
    #[serde(default)]
    pub stable: bool,
    pub illustration: String,
    pub uploader: i32,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default)]
    pub rating_count: Option<u32>,
    #[serde(default)]
    pub updated: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Page<T> {
    pub count: u64,
    pub results: Vec<T>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct User {
    pub id: i32,
    pub name: String,
    pub avatar: Option<String>,
    pub badges: Vec<String>,
    #[serde(rename = "badgeNames")]
    pub badge_names: HashMap<String, String>,
    pub bio: Option<String>,
    pub rks: f32,
    pub joined: String,
    pub last_login: String,
    pub roles: i32,
    pub banned: bool,
    pub follower_count: u32,
    pub following_count: u32,
    pub following: bool,
    pub email: Option<String>,
    /// The interface language the player chose ("zh-CN").
    pub language: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct UserStats {
    pub num_records: u32,
    pub avg_accuracy: f32,
}

impl UserStats {
    /// The mean accuracy, 0 to 1. Some accounts carry a value past 1 from
    /// the server: then none.
    pub fn accuracy(&self) -> Option<f32> {
        (0. ..=1.).contains(&self.avg_accuracy).then_some(self.avg_accuracy)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Record {
    pub id: i32,
    pub player: i32,
    pub chart: i32,
    pub score: u32,
    /// 0 to 1.
    pub accuracy: f32,
    pub perfect: u32,
    pub good: u32,
    pub bad: u32,
    pub miss: u32,
    pub speed: f32,
    pub max_combo: u32,
    pub best: bool,
    pub mods: i32,
    pub full_combo: bool,
    pub time: String,
    /// Timing deviation in seconds.
    pub std: Option<f32>,
    pub rank: Option<u32>,
}

impl Record {
    pub fn notes(&self) -> u32 {
        self.perfect + self.good + self.bad + self.miss
    }

    pub fn grade(&self) -> Grade {
        Grade::of(self.score, self.full_combo)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PoolItem {
    pub chart: i32,
    pub record: i32,
    pub rks: f32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Pool {
    pub best_pool: Vec<PoolItem>,
    pub recent_pool: Vec<PoolItem>,
    pub rks: f32,
}

/// A chart of the signed-in player (`/me/charts`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct MyChart {
    pub id: i32,
    pub name: String,
    pub level: String,
    pub difficulty: f32,
    pub composer: String,
    pub charter: String,
    pub illustrator: String,
    pub ranked: bool,
    pub stable: bool,
    pub stable_request: bool,
    pub hidden: bool,
    pub pending_review: bool,
    pub review_state: String,
    pub deny_reason: Option<String>,
    pub play_count: u64,
    pub rating: Option<f32>,
    pub rating_count: u32,
    pub created: String,
    pub updated: String,
}

/// One version of a chart (`/chart/{id}/versions`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Version {
    pub id: i32,
    pub created: String,
    pub is_published: bool,
    pub status: String,
}

/// A review vote on a chart (`/chart/{id}/stabilize-status`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Vote {
    pub approve: Option<bool>,
    pub comment: Option<String>,
    pub reviewer: Option<i32>,
    pub reviewer_name: Option<String>,
    pub reviewer_avatar: Option<String>,
    pub time: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Stability {
    pub stable: bool,
    #[serde(rename = "stableRequest")]
    pub stable_request: bool,
    pub history: Vec<Vote>,
}

// Charts as the screens use them.

/// A chart's review state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ranked,
    Special,
    Unstable,
    Unreviewed,
}

impl State {
    /// Phira's name for the state, in the chosen language.
    pub fn text(self) -> Prop<Rc<str>> {
        use super::i18n::t;
        match self {
            Self::Ranked => t("common", "chart-ranked"),
            Self::Special => t("common", "chart-special"),
            Self::Unstable => t("common", "chart-unstable"),
            Self::Unreviewed => t("song", "unreviewed"),
        }
    }
}

/// Where a cover comes from: a demo chart's art (by index, bundled with
/// the playground), or an image.
#[derive(Clone, Debug, PartialEq)]
pub enum Cover {
    Art(u8),
    Url(Rc<str>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// Demo charts have negative ids.
    pub id: i32,
    pub name: Rc<str>,
    pub composer: Rc<str>,
    pub charter: Rc<str>,
    pub illustrator: Rc<str>,
    pub description: Rc<str>,
    /// "IN", "HD", ..., or whatever the uploader wrote ("STORY", "SV").
    pub class: Rc<str>,
    /// "Lv.15".
    pub level: Rc<str>,
    pub difficulty: f32,
    /// Out of 5.
    pub rating: Option<f32>,
    pub votes: u32,
    pub state: State,
    pub tags: Rc<[Rc<str>]>,
    pub cover: Cover,
    pub uploader: Option<i32>,
    /// "2026-12-01".
    pub updated: Rc<str>,
}

impl Chart {
    pub fn local(&self) -> bool {
        self.id < 0
    }

    /// "IN Lv.15".
    pub fn level_text(&self) -> Rc<str> {
        if self.class.is_empty() {
            self.level.clone()
        } else {
            Rc::from(format!("{} {}", self.class, self.level))
        }
    }

    pub fn from_api(api: &ApiChart) -> Self {
        let mut words = api.level.split_whitespace();
        let first = words.next().unwrap_or_default();
        let (class, level) = if first.starts_with("Lv") {
            (String::new(), api.level.split_whitespace().collect::<Vec<_>>().join(" "))
        } else {
            (first.to_string(), words.collect::<Vec<_>>().join(" "))
        };
        let state = if api.ranked {
            State::Ranked
        } else if api.stable {
            State::Special
        } else if api.reviewed {
            State::Unstable
        } else {
            State::Unreviewed
        };
        Self {
            id: api.id,
            name: api.name.as_str().into(),
            composer: api.composer.as_str().into(),
            charter: api.charter.as_str().into(),
            illustrator: api.illustrator.as_str().into(),
            description: api.description.clone().unwrap_or_default().trim().into(),
            class: class.into(),
            level: level.into(),
            difficulty: api.difficulty,
            rating: api.rating.map(|r| (r * 5.).clamp(0., 5.)),
            votes: api.rating_count.unwrap_or(0),
            state,
            tags: api.tags.iter().map(|t| Rc::from(t.as_str())).collect(),
            cover: Cover::Url(api.illustration.as_str().into()),
            uploader: Some(api.uploader),
            updated: day(&api.updated),
        }
    }
}

/// "2026-12-01" from an RFC 3339 time.
pub fn day(time: &str) -> Rc<str> {
    Rc::from(time.get(..10).unwrap_or(time))
}

/// Days from a "YYYY-MM-DD" date to `today` (a rough count, for "3d ago").
pub fn days_between(from: &str, today: &str) -> i64 {
    let parse = |s: &str| -> Option<i64> {
        let y: i64 = s.get(0..4)?.parse().ok()?;
        let m: i64 = s.get(5..7)?.parse().ok()?;
        let d: i64 = s.get(8..10)?.parse().ok()?;
        // Days from a civil date (Howard Hinnant's algorithm).
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(era * 146_097 + doe)
    };
    match (parse(from), parse(today)) {
        (Some(a), Some(b)) => b - a,
        _ => 0,
    }
}

/// Today's date, "YYYY-MM-DD" (UTC).
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let days = secs.div_euclid(86_400);
    // Civil date from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// "3d", "2mo", "1y" (or "today") since an RFC 3339 time, in the chosen
/// language.
pub fn ago(time: &str) -> Rc<str> {
    let days = days_between(time, &today());
    let count = |key: &'static str, n: i64| {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("n", n);
        super::i18n::now_with("demo", key, &args)
    };
    match days {
        ..=0 => super::i18n::now("demo", "today"),
        1..=29 => count("days-short", days),
        30..=364 => count("months-short", days / 30),
        _ => count("years-short", days / 365),
    }
}

/// "1.2k" for counts of a thousand and more.
pub fn compact(count: u64) -> Rc<str> {
    Rc::from(if count >= 1000 {
        format!("{:.1}k", count as f32 / 1000.)
    } else {
        count.to_string()
    })
}

/// A level class's color, in rainbow order from easy to hard: EZ blue, HD
/// yellow-green, IN amber, AT red. SP is black (its marks carry
/// [`class_brush`]'s rainbow); a class that is none of these is gray.
pub fn class_color(class: &str) -> Color {
    match class {
        "EZ" => Color::from_rgba(0x3D, 0x9B, 0xF0, 255),
        "HD" => Color::from_rgba(0x9B, 0xCF, 0x3A, 255),
        "IN" => Color::from_rgba(0xF4, 0xA2, 0x24, 255),
        "AT" => Color::from_rgba(0xF0, 0x3A, 0x47, 255),
        "SP" => Color::from_rgba(0x14, 0x14, 0x18, 255),
        _ => Color::from_rgba(0x8E, 0x8E, 0x99, 255),
    }
}

/// What a level class's marks (its name on a pill, a filter's dot) are
/// drawn with: the rainbow for SP, which sits on black; [`class_color`]
/// otherwise.
pub fn class_brush(class: &str) -> Brush {
    if class == "SP" {
        let stop = |at: f32, rgb: [u8; 3]| ColorStop::new(at, Color::from_rgba(rgb[0], rgb[1], rgb[2], 255));
        linear_gradient(
            (0., 0.5),
            (1., 0.5),
            [stop(0., [0xFF, 0x6B, 0x6B]), stop(0.25, [0xFF, 0xC8, 0x4A]), stop(0.5, [0x6B, 0xE6, 0x8A]), stop(0.75, [0x5C, 0xB8, 0xFF]), stop(1., [0xC0, 0x7C, 0xFF])],
        )
    } else {
        Brush::Solid(class_color(class))
    }
}

/// The color of a chart constant: a sweep from blue through green,
/// yellow, orange, red, and purple to SP's black, its hues spaced evenly
/// along [`scale_position`], so 10–18, where charts crowd, get most of them.
pub fn difficulty_color(difficulty: f32) -> Color {
    const STOPS: [[u8; 3]; 9] = [
        [0x4A, 0x9E, 0xF5],
        [0x2E, 0xC4, 0xD0],
        [0x4F, 0xD6, 0x7A],
        [0xA6, 0xD6, 0x3A],
        [0xF2, 0xCC, 0x33],
        [0xF5, 0x89, 0x2E],
        [0xF0, 0x3E, 0x47],
        [0x7E, 0x40, 0xC8],
        [0x14, 0x14, 0x18],
    ];
    let rgb = |c: [u8; 3]| Color::from_rgba(c[0], c[1], c[2], 255);
    let at = scale_position(difficulty) * (STOPS.len() - 1) as f32;
    let k = (at.floor() as usize).min(STOPS.len() - 2);
    mix_oklch(rgb(STOPS[k]), rgb(STOPS[k + 1]), (at - k as f32).clamp(0., 1.))
}

/// Where `difficulty` sits along the color scale, from 0 (1) to 1
/// ([`SCALE_END`] and past): 1 to 10 share the first [`SCALE_KNEE`] of it.
pub fn scale_position(difficulty: f32) -> f32 {
    let d = if difficulty.is_nan() { 1. } else { difficulty.clamp(1., SCALE_END) };
    if d <= 10. { (d - 1.) / 9. * SCALE_KNEE } else { SCALE_KNEE + (d - 10.) / (SCALE_END - 10.) * (1. - SCALE_KNEE) }
}

/// The difficulty at `position` along the color scale; the inverse of
/// [`scale_position`].
pub fn scale_difficulty(position: f32) -> f32 {
    let p = position.clamp(0., 1.);
    if p <= SCALE_KNEE { 1. + p / SCALE_KNEE * 9. } else { 10. + (p - SCALE_KNEE) / (1. - SCALE_KNEE) * (SCALE_END - 10.) }
}

/// How much of the color scale 1 to 10 take.
const SCALE_KNEE: f32 = 0.3;

/// Where [`difficulty_color`] reaches SP's black; harder charts stay
/// there.
pub const SCALE_END: f32 = 18.2;

/// The color `t` of the way from `a` to `b` in OKLCH: lightness, chroma,
/// and hue (the short way round) each move evenly, so a blend stays as
/// vivid as its ends instead of going muddy halfway, as it does in RGB.
pub fn mix_oklch(a: Color, b: Color, t: f32) -> Color {
    let (la, lb) = (oklab(a), oklab(b));
    let (ca, cb) = (la[1].hypot(la[2]), lb[1].hypot(lb[2]));
    let (mut ha, mut hb) = (la[2].atan2(la[1]), lb[2].atan2(lb[1]));
    // A gray end has no hue of its own: it takes the other end's.
    if ca < 0.02 {
        ha = hb;
    }
    if cb < 0.02 {
        hb = ha;
    }
    let turn = std::f32::consts::TAU;
    let dh = (hb - ha + turn * 1.5).rem_euclid(turn) - turn * 0.5;
    let (l, c, h) = (la[0] + (lb[0] - la[0]) * t, ca + (cb - ca) * t, ha + dh * t);
    let mut color = from_oklab([l, c * h.cos(), c * h.sin()]);
    color.a = a.a + (b.a - a.a) * t;
    color
}

/// `color` with its OKLCH lightness at most `lightness` (0 to 1), hue and
/// chroma kept: a fill light enough to need dark text, deepened to carry
/// white.
pub fn deepen(color: Color, lightness: f32) -> Color {
    let lab = oklab(color);
    if lab[0] <= lightness {
        return color;
    }
    let mut deep = from_oklab([lightness, lab[1], lab[2]]);
    deep.a = color.a;
    deep
}

fn oklab(c: Color) -> [f32; 3] {
    let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([l, a, b]: [f32; 3]) -> Color {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let encode = |v: f32| {
        let v = v.clamp(0., 1.);
        if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
    };
    Color::new(
        encode(4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_),
        encode(-1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_),
        encode(-0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_),
        1.,
    )
}


/// A grade from a score (Phira's thresholds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Grade {
    Phi,
    VFc,
    V,
    S,
    A,
    B,
    C,
    F,
}

impl Grade {
    pub fn of(score: u32, full_combo: bool) -> Self {
        match score {
            1_000_000.. => Self::Phi,
            960_000.. if full_combo => Self::VFc,
            960_000.. => Self::V,
            920_000.. => Self::S,
            880_000.. => Self::A,
            820_000.. => Self::B,
            700_000.. => Self::C,
            _ => Self::F,
        }
    }


    /// Index into Phira's rank badge bitmaps (F, C, B, A, S, V, FC, φ).
    pub fn badge(self) -> usize {
        match self {
            Self::F => 0,
            Self::C => 1,
            Self::B => 2,
            Self::A => 3,
            Self::S => 4,
            Self::V => 5,
            Self::VFc => 6,
            Self::Phi => 7,
        }
    }
}

/// How far a chart has been cleared, for the strip on its card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear {
    AllPerfect,
    FullCombo,
    Played,
}

impl Clear {
    pub fn of(best: &Record) -> Self {
        if best.score >= 1_000_000 {
            Self::AllPerfect
        } else if best.full_combo {
            Self::FullCombo
        } else {
            Self::Played
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::AllPerfect => Color::from_rgba(0xF5, 0xC4, 0x51, 255),
            Self::FullCombo => Color::from_rgba(0x7F, 0xC8, 0xFF, 255),
            Self::Played => Color::new(1., 1., 1., 0.35),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AllPerfect => "AP",
            Self::FullCombo => "FC",
            Self::Played => "Clear",
        }
    }
}

/// Judgment colors: perfect, good, bad, miss.
pub const JUDGMENTS: [(&str, [u8; 3]); 4] = [
    ("Perfect", [0xFF, 0xE5, 0x8A]),
    ("Good", [0x7F, 0xC8, 0xFF]),
    ("Bad", [0xFF, 0x9A, 0x5A]),
    ("Miss", [0x8A, 0x8A, 0x8A]),
];

pub fn judgment_color(k: usize) -> Color {
    let [r, g, b] = JUDGMENTS[k].1;
    Color::from_rgba(r, g, b, 255)
}

/// Phira's score: 90 % from accuracy (a good is worth 0.65), 10 % from the
/// longest combo.
pub fn score(perfect: u32, good: u32, notes: u32, max_combo: u32) -> u32 {
    if notes == 0 {
        return 0;
    }
    let n = notes as f64;
    let value = 900_000. * (perfect as f64 + good as f64 * 0.65) / n + 100_000. * max_combo as f64 / n;
    value.round().min(1_000_000.) as u32
}

pub fn accuracy(perfect: u32, good: u32, notes: u32) -> f32 {
    if notes == 0 { 0. } else { (perfect as f32 + good as f32 * 0.65) / notes as f32 }
}

/// A play's RKS: the difficulty, scaled by accuracy above 55 %, and nothing
/// under 70 %.
pub fn play_rks(difficulty: f32, accuracy: f32) -> f32 {
    if accuracy < 0.7 {
        return 0.;
    }
    difficulty * ((accuracy * 100. - 55.) / 45.).powi(2)
}

/// A small deterministic hash for demo numbers.
pub fn noise(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.
}

// Demo charts.

macro_rules! demo {
    ($id:literal, $name:literal, $composer:literal, $charter:literal, $illustrator:literal, $class:literal $level:literal, $difficulty:literal, $rating:literal / $votes:literal, $state:ident, [$($tag:literal),*]) => {
        (
            $id,
            $name,
            $composer,
            $charter,
            $illustrator,
            $class,
            $level,
            $difficulty,
            $rating,
            $votes,
            State::$state,
            &[$($tag),*] as &[&str],
        )
    };
}

type DemoRow = (i32, &'static str, &'static str, &'static str, &'static str, &'static str, u8, f32, f32, u32, State, &'static [&'static str]);

const DEMO: [DemoRow; 20] = [
    demo!(-1, "Aurora Line", "Kaori Lune", "fennel", "Mika Arai", "IN" 14, 14.6, 4.6 / 1284, Ranked, ["regular", "stream"]),
    demo!(-2, "Paper Satellites", "Odd Meridian", "tamsin", "Haru", "HD" 11, 11.2, 4.3 / 862, Ranked, ["regular"]),
    demo!(-3, "Glasswing", "Sora & the Static", "q.e.d.", "Noa Kim", "AT" 16, 16.3, 4.8 / 2011, Ranked, ["regular", "technical"]),
    demo!(-4, "Midnight Arcade", "VECTORLINE", "gale", "Ponta", "IN" 14, 14.2, 4.1 / 540, Special, ["visual"]),
    demo!(-5, "Hollow Lanterns", "Mirei Aster", "tamsin", "Lu Yan", "EZ" 4, 4.5, 3.9 / 211, Ranked, ["plain"]),
    demo!(-6, "Crimson Overdrive", "Hexfall", "gale", "R.K.", "IN" 15, 15.1, 4.4 / 1044, Ranked, ["regular", "jump"]),
    demo!(-7, "Saltwater Hymn", "Juniper Coast", "fennel", "Mika Arai", "HD" 12, 11.6, 4.5 / 702, Ranked, ["plain"]),
    demo!(-8, "Lattice", "t.n.r.", "q.e.d.", "Ponta", "IN" 14, 13.9, 3.8 / 330, Unstable, ["technical"]),
    demo!(-9, "Starboard", "Quiet Harbor", "fennel", "Haru", "HD" 10, 9.7, 4.2 / 455, Ranked, ["regular"]),
    demo!(-10, "Afterimage", "Kaori Lune", "tamsin", "Noa Kim", "AT" 16, 16.4, 4.7 / 1630, Ranked, ["regular", "stream"]),
    demo!(-11, "Copper Bloom", "Field Notes", "gale", "Lu Yan", "EZ" 5, 5.2, 4.0 / 190, Special, ["plain"]),
    demo!(-12, "Event Horizon Waltz", "Celeste Ito", "q.e.d.", "R.K.", "IN" 15, 15.6, 4.9 / 3120, Ranked, ["regular", "technical"]),
    demo!(-13, "Ribbon Theory", "Odd Meridian", "fennel", "Mika Arai", "HD" 12, 12.1, 4.2 / 512, Ranked, ["visual"]),
    demo!(-14, "Kitefall", "Ume Ando", "tamsin", "Haru", "IN" 13, 13.0, 4.0 / 404, Unstable, ["regular"]),
    demo!(-15, "Neon Postcard", "VECTORLINE", "gale", "Ponta", "HD" 11, 11.4, 3.6 / 120, Unreviewed, ["troll"]),
    demo!(-16, "Quiet Engine", "Field Notes", "q.e.d.", "Noa Kim", "IN" 15, 14.8, 4.3 / 860, Ranked, ["regular", "jump"]),
    demo!(-17, "Moonlit Relay", "Celeste Ito", "fennel", "Lu Yan", "SP" 17, 17.2, 4.9 / 980, Special, ["technical"]),
    demo!(-18, "Signal Garden", "Juniper Coast", "tamsin", "R.K.", "HD" 9, 8.8, 4.1 / 377, Ranked, ["regular"]),
    demo!(-19, "Polar Courier", "Hexfall", "gale", "Mika Arai", "IN" 13, 12.7, 3.9 / 266, Unstable, ["stream"]),
    demo!(-20, "Velvet Static", "t.n.r.", "q.e.d.", "Ponta", "AT" 15, 15.3, 4.5 / 1402, Ranked, ["regular", "jump"]),
];

/// Best plays on the demo charts: score, accuracy (percent), full combo.
const DEMO_BESTS: [(i32, u32, f32, bool); 15] = [
    (-1, 986_412, 99.12, true),
    (-2, 1_000_000, 100., true),
    (-3, 912_004, 96.40, false),
    (-4, 958_330, 98.02, true),
    (-6, 874_120, 93.75, false),
    (-7, 993_870, 99.60, true),
    (-8, 940_210, 97.44, false),
    (-9, 968_500, 98.81, true),
    (-11, 1_000_000, 100., true),
    (-12, 902_765, 95.10, false),
    (-13, 976_001, 98.95, true),
    (-14, 949_990, 97.80, true),
    (-16, 931_448, 96.98, false),
    (-18, 990_210, 99.40, true),
    (-20, 887_655, 94.20, false),
];

/// Descriptions of some demo charts, in Markdown as charters write them
/// on the website (made up: the samples show headings, lists, quotes,
/// code, and covers as pictures).
const DEMO_DESCRIPTIONS: [(i32, &str); 7] = [
    (-1, r#"
## Aurora Line
A **stream chart** built around the chorus: holds follow the synth pads, flicks land on every cymbal.

![](cover:-1)

- Speed changes at *0:42* and *1:58*
- The last 16 bars are one long stream, so breathe before it
- Plays best at `1.0×` with note size `1.05`

> Thanks to Kaori Lune for the stems. Illustration by Mika Arai.

[Original song](https://example.com/aurora-line)
"#),
    (-3, r#"
# 玻璃之翼 · Glasswing
技术向谱面，**AT 16.3**。副歌前判定线会碎成三条：

1. 主线保持不动，负责节奏
2. 左右两条随旋律交替出现
3. 最后的 *glass break* 段三线合一

![](cover:-3) ![](cover:-10)

```
BPM    174 / 87 / 174
Offset +12 ms
```

有问题欢迎留言～
"#),
    (-4, r#"
### Visual chart
Neon judgment lines, CRT flicker, and a **boss stage** at the end.

---

*Lights off, volume up.*

![](https://raw.githubusercontent.com/TeamFlos/phira/main/assets/abstract.jpg)
"#),
    (-5, "A gentle first chart. Tap with the vocals; nothing tricky."),
    (-12, r#"
**3/4 time** the whole way through, so count in threes.

- Waltz: alternating holds
  - left hand on the downbeat
  - right hand on two and three
- Bridge: drags over a rotating line

> 谱师留言：第二段的旋转线可以开 *FadeOut* 试试。
"#),
    (-13, r#"
Ribbons, ribbons, ribbons. Every judgment line is drawn as a *ribbon* that folds on the beat.

![](cover:-13) ![](cover:-2) ![](cover:-7)
"#),
    (-17, r#"
## SP Lv.17
Not for the faint of heart: *every* line moves.

![](cover:-17)

Clear rate in testing: **3 of 40** players. Good luck.
"#),
];

/// The bio your own profile shows while the account's real one is plain
/// text or empty (made up, as no player has a Markdown bio yet): the real
/// one, if any, leads it.
pub fn demo_bio(user: &User) -> Rc<str> {
    let real = user.bio.as_deref().map(str::trim).filter(|b| !b.is_empty());
    let mut bio = String::new();
    if let Some(real) = real {
        bio.push_str(real);
        bio.push_str("\n\n");
    }
    bio.push_str(&format!(
        r#"## Hi, I'm {}
Charting since **2023**, mostly *technical* and visual charts.

- Favorite chart: [Glasswing](https://phira.moe/chart/-3)
- Main game: Phira
- Open to collabs, send a message

![](cover:-3) ![](cover:-12) ![](cover:-17)

> 打歌要开心！"#,
        user.name
    ));
    bio.into()
}

mue::core::local! {
    static LOCAL: Rc<[Rc<Chart>]> = DEMO
        .iter()
        .map(|&(id, name, composer, charter, illustrator, class, level, difficulty, rating, votes, state, tags)| {
            Rc::new(Chart {
                id,
                name: name.into(),
                composer: composer.into(),
                charter: charter.into(),
                illustrator: illustrator.into(),
                description: Rc::from(DEMO_DESCRIPTIONS.iter().find(|(d, _)| *d == id).map_or("", |(_, text)| text.trim())),
                class: class.into(),
                level: format!("Lv.{level}").into(),
                difficulty,
                rating: Some(rating),
                votes,
                state,
                tags: tags.iter().map(|t| Rc::from(*t)).collect(),
                cover: Cover::Art((-id - 1) as u8),
                uploader: None,
                updated: Rc::from("2026-10-01"),
            })
        })
        .collect();
}

mue::core::local! {
    /// Charts edited in this session, by id.
    static EDITS: RefCell<HashMap<i32, Rc<Chart>>> = RefCell::default();
    static REVISION: Signal<u32> = Scope::null().run(|| signal(0));
}

/// The demo charts of the Local tab, as edited. Tracks edits.
pub fn local_charts() -> Rc<[Rc<Chart>]> {
    REVISION.with(|r| r.get());
    let charts = LOCAL.with(Clone::clone);
    EDITS.with_borrow(|edits| {
        if edits.is_empty() {
            charts
        } else {
            charts.iter().map(|c| edits.get(&c.id).cloned().unwrap_or_else(|| c.clone())).collect()
        }
    })
}

/// `chart` as edited in this session.
pub fn edited(chart: Rc<Chart>) -> Rc<Chart> {
    EDITS.with_borrow(|edits| edits.get(&chart.id).cloned()).unwrap_or(chart)
}

/// Keep `chart`'s edited info for the session.
pub fn edit(chart: Rc<Chart>) {
    EDITS.with_borrow_mut(|edits| edits.insert(chart.id, chart.clone()));
    if chart.id > 0 {
        remember([chart]);
    }
    REVISION.with(|r| r.update(|r| *r += 1));
}

/// Notes in a demo chart (from its difficulty).
pub fn demo_notes(chart: &Chart) -> u32 {
    (700. + chart.difficulty * 70. + noise(chart.id.unsigned_abs() * 3) * 200.) as u32
}

fn demo_best(chart: &Chart, score: u32, accuracy: f32, full_combo: bool) -> Record {
    let notes = demo_notes(chart);
    let lost = ((1. - accuracy / 100.) * notes as f32 / 0.35).round() as u32;
    let (miss, bad) = if full_combo { (0, 0) } else { (lost.min(6) / 2, lost.min(6) - lost.min(6) / 2) };
    let good = lost.saturating_sub(miss + bad);
    Record {
        id: chart.id,
        player: 0,
        chart: chart.id,
        score,
        accuracy: accuracy / 100.,
        perfect: notes.saturating_sub(good + bad + miss),
        good,
        bad,
        miss,
        speed: 1.,
        max_combo: if full_combo { notes } else { notes * 2 / 3 },
        best: true,
        full_combo,
        time: "2026-11-20T12:00:00Z".into(),
        std: Some(0.012 + noise(chart.id.unsigned_abs()) * 0.02),
        ..Default::default()
    }
}

/// Made-up players for the demo charts' leaderboards.
pub const DEMO_PLAYERS: [&str; 12] = [
    "Juno", "Kestrel", "mika_s", "Okapi", "Rin", "Tessellate", "wren.", "Yuzu", "Zephyr", "Halcyon", "Ivo", "Saki",
];

/// A demo chart's leaderboard, best first.
pub fn demo_leaderboard(chart: &Chart) -> Vec<(Rc<str>, Record)> {
    let notes = demo_notes(chart);
    let mut rows: Vec<(Rc<str>, Record)> = DEMO_PLAYERS
        .iter()
        .enumerate()
        .map(|(i, &player)| {
            let quality = noise((chart.id.unsigned_abs() as usize * 131 + i) as u32).powf(0.4);
            let miss = ((1. - quality) * 6.) as u32;
            let bad = ((1. - quality) * 8.) as u32;
            let good = ((1. - quality) * 40.) as u32 + i as u32 % 4;
            let perfect = notes.saturating_sub(miss + bad + good);
            let full_combo = miss == 0 && bad == 0;
            let max_combo = if full_combo { notes } else { (notes as f32 * (0.4 + 0.5 * quality)) as u32 };
            let record = Record {
                id: -(i as i32) - 1,
                chart: chart.id,
                score: score(perfect, good, notes, max_combo),
                accuracy: accuracy(perfect, good, notes),
                perfect,
                good,
                bad,
                miss,
                speed: 1.,
                max_combo,
                full_combo,
                time: format!("2026-11-{:02}T10:00:00Z", 1 + (noise(i as u32 * 7) * 27.) as u32),
                std: Some(0.008 + (1. - quality) * 0.02),
                ..Default::default()
            };
            (Rc::from(player), record)
        })
        .collect();
    rows.sort_by_key(|(_, record)| std::cmp::Reverse(record.score));
    for (k, (_, record)) in rows.iter_mut().enumerate() {
        record.rank = Some(k as u32 + 1);
    }
    rows
}

// What is known about the player and the charts.

mue::core::local! {
    /// Charts seen so far, by id.
    static CHARTS: RefCell<HashMap<i32, Rc<Chart>>> = RefCell::default();
    static USERS: RefCell<HashMap<i32, Signal<Load<Rc<User>>>>> = RefCell::default();
    static STORE: Store = Scope::null().run(|| Store {
        me: signal(None),
        bests: signal(Rc::new(HashMap::new())),
        following: signal(Rc::new(HashMap::new())),
        latest: signal(None),
    });
}

/// The signed-in player and their best plays.
#[derive(Clone, Copy)]
pub struct Store {
    pub me: Signal<Option<Rc<User>>>,
    /// The player's best record per chart: the demo bests, those read from
    /// the API after signing in, and plays made in this session.
    pub bests: Signal<Rc<HashMap<i32, Record>>>,
    /// Follows changed here (never sent): user id to following.
    pub following: Signal<Rc<HashMap<i32, bool>>>,
    /// The last play: the player's latest record once signed in, a play
    /// made here, or a demo chart's best.
    pub latest: Signal<Option<(Rc<Chart>, Record)>>,
}

pub fn store() -> Store {
    STORE.with(|store| *store)
}

mue::core::local! {
    static AWAY: Signal<Vec<i32>> = Scope::null().run(|| signal(Vec::new()));
    static DRAFTED: Signal<Vec<i32>> = Scope::null().run(|| signal(Vec::new()));
}

/// Local charts deleted from this device in this visit.
pub fn away() -> Signal<Vec<i32>> {
    AWAY.with(|a| *a)
}

/// Local charts sent to Studio's drafts: Studio lists them, Local does not.
pub fn drafted() -> Signal<Vec<i32>> {
    DRAFTED.with(|d| *d)
}

/// Start a session: the demo bests, no player.
pub fn reset() {
    CHARTS.with_borrow_mut(HashMap::clear);
    USERS.with_borrow_mut(HashMap::clear);
    let s = store();
    away().set(Vec::new());
    drafted().set(Vec::new());
    s.me.set(None);
    s.following.set(Rc::new(HashMap::new()));
    let charts = local_charts();
    s.bests.set(Rc::new(
        DEMO_BESTS
            .iter()
            .filter_map(|&(id, score, accuracy, fc)| {
                let chart = charts.iter().find(|c| c.id == id)?;
                Some((id, demo_best(chart, score, accuracy, fc)))
            })
            .collect(),
    ));
    net::set_token(None);
    let latest = charts.iter().find(|c| c.id == -1).cloned().zip(s.bests.get_clone_untracked().get(&-1).cloned());
    s.latest.set(latest);
}

/// Remember `record` on `chart` as the last play.
pub fn played(chart: Rc<Chart>, record: Record) {
    store().latest.set(Some((chart, record)));
}

/// The player's best on `chart`. Tracked.
pub fn best(chart: i32) -> Option<Record> {
    store().bests.get_clone().get(&chart).cloned()
}

/// Keep `record` as the best on its chart if it beats the one known.
pub fn offer_best(record: Record) {
    store().bests.update(|bests| {
        let better = bests.get(&record.chart).is_none_or(|old| record.score > old.score);
        if better {
            Rc::make_mut(bests).insert(record.chart, record);
        }
    });
}

/// Remember charts from a list or page.
pub fn remember(charts: impl IntoIterator<Item = Rc<Chart>>) {
    CHARTS.with_borrow_mut(|known| {
        for chart in charts {
            known.insert(chart.id, chart);
        }
    });
}

pub fn known_chart(id: i32) -> Option<Rc<Chart>> {
    if id < 0 {
        return local_charts().iter().find(|c| c.id == id).cloned();
    }
    CHARTS.with_borrow(|known| known.get(&id).cloned())
}

/// A player, loaded once and kept for the scene.
pub fn user(id: i32) -> Signal<Load<Rc<User>>> {
    if let Some(found) = USERS.with_borrow(|users| users.get(&id).copied()) {
        return found;
    }
    let owner = net::cache_scope();
    let slot = owner.run(|| signal(Load::Loading));
    USERS.with_borrow_mut(|users| users.insert(id, slot));
    // The slot outlives the page that asked first, and so must its request.
    net::for_scope(owner, || {
        net::get(&format!("/user/{id}"), move |result: Result<User, String>| {
            slot.set(match result {
                Ok(user) => Load::Ready(Rc::new(user)),
                Err(error) => Load::Failed(error.into()),
            });
        })
    });
    slot
}

/// Keep `user`, read by another request (a list of players), as player
/// `user.id`.
pub fn offer_user(user: Rc<User>) {
    let id = user.id;
    match USERS.with_borrow(|users| users.get(&id).copied()) {
        Some(slot) => slot.set(Load::Ready(user)),
        None => {
            let slot = net::cache_scope().run(|| signal(Load::Ready(user)));
            USERS.with_borrow_mut(|users| users.insert(id, slot));
        }
    }
}

/// Whether the player follows `user`, with follows changed here. Tracked.
pub fn follows(user: &User) -> bool {
    store().following.get_clone().get(&user.id).copied().unwrap_or(user.following)
}

/// Charts by id, from the cache or one multi-get, in the order asked.
pub fn charts_by_id(ids: Vec<i32>, done: impl FnOnce(Vec<Rc<Chart>>) + 'static) {
    let missing: Vec<i32> = ids.iter().copied().filter(|&id| known_chart(id).is_none()).collect();
    let finish = move || done(ids.iter().filter_map(|&id| known_chart(id)).collect());
    if missing.is_empty() {
        finish();
        return;
    }
    let list = missing.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    net::get(&format!("/chart/multi-get?ids={list}"), move |result: Result<Vec<ApiChart>, String>| {
        if let Ok(charts) = result {
            remember(charts.iter().map(|c| Rc::new(Chart::from_api(c))));
        }
        finish();
    });
}

/// Sign in, then load the player and their recent bests.
pub fn sign_in(email: String, password: String, done: impl FnOnce(Result<(), String>) + 'static) {
    #[derive(Deserialize)]
    struct Login {
        token: String,
    }
    let body = serde_json::json!({ "email": email, "password": password });
    net::post("/login", &body, move |result: Result<Login, String>| match result {
        Ok(login) => {
            net::set_token(Some(login.token.into()));
            net::get("/me", move |me: Result<User, String>| match me {
                Ok(me) => {
                    let id = me.id;
                    store().me.set(Some(Rc::new(me)));
                    load_bests(id);
                    done(Ok(()));
                }
                Err(error) => {
                    net::set_token(None);
                    done(Err(error));
                }
            });
        }
        Err(error) => done(Err(error)),
    });
}

pub fn sign_out() {
    let s = store();
    s.me.set(None);
    net::set_token(None);
    // Keep only the demo bests.
    s.bests.update(|bests| Rc::make_mut(bests).retain(|id, _| *id < 0));
}

/// The player's best records on the charts they played lately, and the
/// last play.
fn load_bests(player: i32) {
    net::get(&format!("/record?player={player}&page=1"), |result: Result<Vec<Record>, String>| {
        let Some(record) = result.ok().and_then(|records| records.into_iter().next()) else { return };
        charts_by_id(vec![record.chart], move |charts| {
            if let Some(chart) = charts.into_iter().next() {
                played(chart, record);
            }
        });
    });
    for page in 1..=3 {
        net::get(&format!("/record?player={player}&page={page}"), |result: Result<Vec<Record>, String>| {
            if let Ok(records) = result {
                for record in records.into_iter().filter(|r| r.best) {
                    offer_best(record);
                }
            }
        });
    }
}
