//! Demo data shaped like Phira's (phira-web's `Chart`, `Record`, and `User`
//! fields), and the colors that carry its meaning: level classes, the
//! difficulty scale, grades, and judgments.
use super::hsl;
use mue_macroquad::paint::color::Color;
use std::rc::Rc;

/// A chart's review state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ranked,
    Special,
    Unstable,
    Unreviewed,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ranked => "Ranked",
            Self::Special => "Special",
            Self::Unstable => "Unstable",
            Self::Unreviewed => "Unreviewed",
        }
    }
}

/// The player's best play of a chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Best {
    pub score: u32,
    /// Percent.
    pub accuracy: f32,
    pub full_combo: bool,
    /// Days since.
    pub days: u32,
}

pub struct Chart {
    pub name: &'static str,
    pub composer: &'static str,
    pub charter: &'static str,
    pub illustrator: &'static str,
    /// Level class (EZ, HD, IN, AT, SP) and number.
    pub class: &'static str,
    pub level: u8,
    /// The difficulty constant, about 1 to 17.
    pub difficulty: f32,
    /// Out of 5.
    pub rating: f32,
    pub votes: u32,
    pub state: State,
    pub best: Option<Best>,
    pub plays: u32,
    pub tags: &'static [&'static str],
    pub hue: f32,
}

macro_rules! chart {
    ($name:literal, $composer:literal, $charter:literal, $illustrator:literal, $class:literal $level:literal, $difficulty:literal, $rating:literal / $votes:literal, $state:ident, $best:expr, $plays:literal, [$($tag:literal),*], $hue:literal) => {
        Chart {
            name: $name,
            composer: $composer,
            charter: $charter,
            illustrator: $illustrator,
            class: $class,
            level: $level,
            difficulty: $difficulty,
            rating: $rating,
            votes: $votes,
            state: State::$state,
            best: $best,
            plays: $plays,
            tags: &[$($tag),*],
            hue: $hue,
        }
    };
}

const fn best(score: u32, accuracy: f32, full_combo: bool, days: u32) -> Option<Best> {
    Some(Best { score, accuracy, full_combo, days })
}

pub const CHARTS: [Chart; 20] = [
    chart!("Aurora Line", "Kaori Lune", "fennel", "Mika Arai", "IN" 14, 14.6, 4.6 / 1284, Ranked, best(986_412, 99.12, true, 2), 18_204, ["regular", "stream"], 200.),
    chart!("Paper Satellites", "Odd Meridian", "tamsin", "Haru", "HD" 11, 11.2, 4.3 / 862, Ranked, best(1_000_000, 100., true, 5), 9_812, ["regular"], 30.),
    chart!("Glasswing", "Sora & the Static", "q.e.d.", "Noa Kim", "AT" 16, 16.3, 4.8 / 2011, Ranked, best(912_004, 96.40, false, 1), 25_430, ["regular", "technical"], 285.),
    chart!("Midnight Arcade", "VECTORLINE", "gale", "Ponta", "IN" 14, 14.2, 4.1 / 540, Special, best(958_330, 98.02, true, 9), 6_311, ["visual"], 320.),
    chart!("Hollow Lanterns", "Mirei Aster", "tamsin", "Lu Yan", "EZ" 4, 4.5, 3.9 / 211, Ranked, None, 2_904, ["plain"], 45.),
    chart!("Crimson Overdrive", "Hexfall", "gale", "R.K.", "IN" 15, 15.1, 4.4 / 1044, Ranked, best(874_120, 93.75, false, 3), 14_881, ["regular", "jump"], 352.),
    chart!("Saltwater Hymn", "Juniper Coast", "fennel", "Mika Arai", "HD" 12, 11.6, 4.5 / 702, Ranked, best(993_870, 99.60, true, 12), 7_402, ["plain"], 178.),
    chart!("Lattice", "t.n.r.", "q.e.d.", "Ponta", "IN" 14, 13.9, 3.8 / 330, Unstable, best(940_210, 97.44, false, 6), 3_006, ["technical"], 140.),
    chart!("Starboard", "Quiet Harbor", "fennel", "Haru", "HD" 10, 9.7, 4.2 / 455, Ranked, best(968_500, 98.81, true, 20), 5_513, ["regular"], 220.),
    chart!("Afterimage", "Kaori Lune", "tamsin", "Noa Kim", "AT" 16, 16.4, 4.7 / 1630, Ranked, None, 21_077, ["regular", "stream"], 260.),
    chart!("Copper Bloom", "Field Notes", "gale", "Lu Yan", "EZ" 5, 5.2, 4.0 / 190, Special, best(1_000_000, 100., true, 30), 1_920, ["plain"], 18.),
    chart!("Event Horizon Waltz", "Celeste Ito", "q.e.d.", "R.K.", "IN" 15, 15.6, 4.9 / 3120, Ranked, best(902_765, 95.10, false, 4), 31_660, ["regular", "technical"], 240.),
    chart!("Ribbon Theory", "Odd Meridian", "fennel", "Mika Arai", "HD" 12, 12.1, 4.2 / 512, Ranked, best(976_001, 98.95, true, 8), 6_998, ["visual"], 300.),
    chart!("Kitefall", "Ume Ando", "tamsin", "Haru", "IN" 13, 13.0, 4.0 / 404, Unstable, best(949_990, 97.80, true, 15), 4_120, ["regular"], 160.),
    chart!("Neon Postcard", "VECTORLINE", "gale", "Ponta", "HD" 11, 11.4, 3.6 / 120, Unreviewed, None, 640, ["troll"], 330.),
    chart!("Quiet Engine", "Field Notes", "q.e.d.", "Noa Kim", "IN" 15, 14.8, 4.3 / 860, Ranked, best(931_448, 96.98, false, 2), 11_250, ["regular", "jump"], 100.),
    chart!("Moonlit Relay", "Celeste Ito", "fennel", "Lu Yan", "SP" 17, 17.2, 4.9 / 980, Special, None, 8_740, ["technical"], 270.),
    chart!("Signal Garden", "Juniper Coast", "tamsin", "R.K.", "HD" 9, 8.8, 4.1 / 377, Ranked, best(990_210, 99.40, true, 40), 4_455, ["regular"], 120.),
    chart!("Polar Courier", "Hexfall", "gale", "Mika Arai", "IN" 13, 12.7, 3.9 / 266, Unstable, best(921_780, 96.11, false, 10), 2_210, ["stream"], 210.),
    chart!("Velvet Static", "t.n.r.", "q.e.d.", "Ponta", "AT" 15, 15.3, 4.5 / 1402, Ranked, best(887_655, 94.20, false, 7), 16_008, ["regular", "jump"], 340.),
];

/// "IN Lv.14".
pub fn level_text(chart: &Chart) -> Rc<str> {
    Rc::from(format!("{} Lv.{}", chart.class, chart.level))
}

/// A level class's color.
pub fn class_color(class: &str) -> Color {
    match class {
        "EZ" => Color::from_rgba(0x57, 0xC2, 0x6B, 255),
        "HD" => Color::from_rgba(0x3C, 0x8D, 0xDB, 255),
        "IN" => Color::from_rgba(0xE0, 0x47, 0x3A, 255),
        "AT" => Color::from_rgba(0x9A, 0x9A, 0xA6, 255),
        _ => Color::from_rgba(0xB4, 0x6C, 0xF0, 255),
    }
}

/// The difficulty scale: cyan through green, yellow, red, and purple to
/// near black, like osu!'s star spectrum over Phira's range.
pub fn difficulty_color(difficulty: f32) -> Color {
    const STOPS: [(f32, [u8; 3]); 10] = [
        (1.0, [0x4F, 0xC0, 0xFF]),
        (4.0, [0x4F, 0xFF, 0xD5]),
        (7.0, [0x7C, 0xFF, 0x4F]),
        (10.0, [0xF6, 0xF0, 0x5C]),
        (12.0, [0xFF, 0x80, 0x68]),
        (13.5, [0xFF, 0x4E, 0x6F]),
        (14.5, [0xC6, 0x45, 0xB8]),
        (15.5, [0x65, 0x63, 0xDE]),
        (16.5, [0x2A, 0x26, 0x90]),
        (17.0, [0x10, 0x10, 0x10]),
    ];
    let rgb = |c: [u8; 3]| Color::from_rgba(c[0], c[1], c[2], 255);
    if difficulty <= STOPS[0].0 {
        return rgb(STOPS[0].1);
    }
    for pair in STOPS.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if difficulty <= b {
            return rgb(ca).lerp(rgb(cb), (difficulty - a) / (b - a));
        }
    }
    rgb(STOPS[9].1)
}

/// A grade from a score (phira-web's thresholds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Phi => "φ",
            Self::VFc | Self::V => "V",
            Self::S => "S",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::F => "F",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Phi => Color::from_rgba(0xF5, 0xC4, 0x51, 255),
            Self::VFc => Color::from_rgba(0x7F, 0xC8, 0xFF, 255),
            Self::V => Color::from_rgba(0xFF, 0xFF, 0xFF, 255),
            Self::S => Color::from_rgba(0xF5, 0xC4, 0x51, 255),
            Self::A => Color::from_rgba(0xFF, 0x7F, 0xB0, 255),
            Self::B => Color::from_rgba(0x5F, 0xB8, 0xFF, 255),
            Self::C => Color::from_rgba(0x9A, 0xE0, 0x7A, 255),
            Self::F => Color::from_rgba(0x6B, 0x6B, 0x6B, 255),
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

/// Judgment colors: perfect, good, bad, miss.
pub const JUDGMENTS: [(&str, [u8; 3]); 4] = [
    ("Perfect", [0xFF, 0xE5, 0x8A]),
    ("Good", [0x7F, 0xC8, 0xFF]),
    ("Bad", [0xFF, 0x9A, 0x5A]),
    ("Miss", [0x8A, 0x8A, 0x8A]),
];

/// A small deterministic hash for demo numbers.
pub fn noise(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.
}

/// One leaderboard row.
#[derive(Clone, PartialEq)]
pub struct Entry {
    pub rank: usize,
    pub player: &'static str,
    pub score: u32,
    pub accuracy: f32,
    pub full_combo: bool,
    pub max_combo: u32,
    /// Perfect, good, bad, miss.
    pub judgments: [u32; 4],
    /// Hours since the play.
    pub hours: u32,
    /// Timing deviation in milliseconds (Phira's "Purity").
    pub deviation: f32,
    pub me: bool,
}

pub const PLAYERS: [&str; 14] = [
    "Mivik", "Juno", "Kestrel", "mika_s", "Okapi", "Rin", "Tessellate", "Nova", "wren.", "Yuzu", "Zephyr",
    "Halcyon", "Ivo", "Saki",
];

/// Notes in a chart (from its difficulty, for the demo).
pub fn note_count(chart: usize) -> u32 {
    (700. + CHARTS[chart].difficulty * 70. + noise(chart as u32 * 3) * 200.) as u32
}

/// The leaderboard of a chart, best first; "Nova" is the player.
pub fn leaderboard(chart: usize) -> Vec<Entry> {
    let notes = note_count(chart);
    let mut rows: Vec<Entry> = PLAYERS
        .iter()
        .enumerate()
        .map(|(i, &player)| {
            let me = player == "Nova";
            let quality = noise((chart * 131 + i) as u32).powf(0.4);
            let miss = ((1. - quality) * 6.) as u32;
            let bad = ((1. - quality) * 8.) as u32;
            let good = ((1. - quality) * 40.) as u32 + i as u32 % 4;
            let perfect = notes.saturating_sub(miss + bad + good);
            let mut accuracy = (perfect as f32 + good as f32 * 0.65) / notes as f32 * 100.;
            let mut full_combo = miss == 0 && bad == 0;
            let mut hours = 1 + (noise((chart * 7 + i) as u32) * 900.) as u32;
            // The player's row is their best on this chart.
            if let (true, Some(best)) = (me, CHARTS[chart].best) {
                accuracy = best.accuracy;
                full_combo = best.full_combo;
                hours = best.days * 24 + 1;
            }
            let score = if me {
                CHARTS[chart].best.map_or((accuracy * 9_800.) as u32, |best| best.score)
            } else {
                ((accuracy / 100.) * 900_000. + if full_combo { 100_000. } else { 80_000. * quality }) as u32
            };
            Entry {
                rank: 0,
                player,
                score: score.min(1_000_000),
                accuracy,
                full_combo,
                max_combo: if full_combo { notes } else { (notes as f32 * (0.4 + 0.5 * quality)) as u32 },
                judgments: [perfect, good, bad, miss],
                hours,
                deviation: 8. + (1. - quality) * 20.,
                me,
            }
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.score));
    for (i, row) in rows.iter_mut().enumerate() {
        row.rank = i + 1;
    }
    rows
}

/// "3h", "2d", "5mo".
pub fn ago(hours: u32) -> Rc<str> {
    Rc::from(match hours {
        0..24 => format!("{hours}h"),
        24..720 => format!("{}d", hours / 24),
        _ => format!("{}mo", hours / 720),
    })
}

/// "1.2k" for counts of a thousand and more.
pub fn compact(count: u32) -> Rc<str> {
    Rc::from(if count >= 1000 {
        format!("{:.1}k", count as f32 / 1000.)
    } else {
        count.to_string()
    })
}

/// The player's rating: the average difficulty of the best 20 plays,
/// weighted by accuracy (an approximation of Phira's RKS).
pub fn rks() -> f32 {
    let mut values: Vec<f32> = CHARTS
        .iter()
        .filter_map(|chart| {
            let best = chart.best?;
            let factor = ((best.accuracy - 55.) / 45.).clamp(0., 1.).powi(2);
            Some(chart.difficulty * factor)
        })
        .collect();
    values.sort_by(|a, b| b.total_cmp(a));
    let top: Vec<f32> = values.into_iter().take(20).collect();
    top.iter().sum::<f32>() / 20.
}

/// A chart's drawn cover colors.
pub fn cover_stops(chart: usize) -> [Color; 3] {
    let hue = CHARTS[chart].hue;
    [hsl(hue, 0.65, 0.62, 1.), hsl(hue + 30., 0.55, 0.38, 1.), hsl(hue + 65., 0.5, 0.16, 1.)]
}
