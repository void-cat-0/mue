//! What the lab can place: each kind's name, starting values, options, and
//! how it draws from them.

use super::super::data::{self, Chart, Grade, State};
use super::super::widgets::{
    action, caption, danger_action, difficulty_bar, field, icon, icon_button, icon_chip, chip, level_pill, main_action, notice, panel, range_slider,
    segmented, select_field, skeleton, stat, state_badge, switch, tally,
};
use super::super::{accent, bold, ink, label, paper};
use mue_components::{system::Palette, *};
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputKind,
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt, px},
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Panel,
    Cover,
    Divider,
    Skeleton,
    Card,
    StudioCard,
    Level,
    Bar,
    Rks,
    State,
    Rank,
    Rating,
    Button,
    IconButton,
    Tabs,
    Segmented,
    Chip,
    Switch,
    Slider,
    Field,
    Select,
    Title,
    Text,
    Pill,
    Figure,
    Votes,
    Notice,
    Avatar,
    Icon,
}

/// The palette's sections.
pub const GROUPS: [(&str, &[Kind]); 4] = [
    ("Surfaces", &[Kind::Panel, Kind::Cover, Kind::Divider, Kind::Skeleton]),
    ("Charts", &[Kind::Card, Kind::StudioCard, Kind::Level, Kind::Bar, Kind::Rks, Kind::State, Kind::Rank, Kind::Rating]),
    ("Controls", &[Kind::Button, Kind::IconButton, Kind::Tabs, Kind::Segmented, Kind::Chip, Kind::Switch, Kind::Slider, Kind::Field, Kind::Select]),
    ("Text", &[Kind::Title, Kind::Text, Kind::Pill, Kind::Figure, Kind::Votes, Kind::Notice, Kind::Avatar, Kind::Icon]),
];

/// The icons a part can show.
pub const ICONS: &[&str] = &[
    "upload", "download", "pencil", "trash", "copy", "plus", "minus", "check", "close", "search", "settings", "refresh", "sort", "flag", "send",
    "link", "eye", "eye-off", "lock", "shield", "ban", "star", "heart", "heart-line", "play", "pause", "music", "waveform", "image", "file",
    "folder", "inbox", "mail", "message", "paperclip", "user-plus", "user-check", "users", "crown", "medal", "award", "podium", "target", "clock",
    "history", "layers", "grid", "list", "palette", "pen-tool", "brush", "library-big", "globe", "server", "monitor", "smartphone", "info",
    "help", "alert", "check-circle", "x-circle", "circle-dashed", "arrow-left", "arrow-right", "arrow-up", "arrow-down", "chevron-down", "menu",
    "log-out", "shuffle", "repeat",
];

/// How the bounding box changes a part.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Resize {
    /// Laid out at its width and height.
    Both,
    /// Laid out at its width; its height follows its content.
    Width,
    /// Sizes itself: the box scales it instead.
    Scale,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Panel => "Panel",
            Kind::Cover => "Cover",
            Kind::Divider => "Divider",
            Kind::Skeleton => "Skeleton",
            Kind::Card => "Chart tile",
            Kind::StudioCard => "Chart card",
            Kind::Level => "Level",
            Kind::Bar => "Difficulty bar",
            Kind::Rks => "RKS",
            Kind::State => "State",
            Kind::Rank => "Rank",
            Kind::Rating => "Rating",
            Kind::Button => "Button",
            Kind::IconButton => "Icon button",
            Kind::Tabs => "Tabs",
            Kind::Segmented => "Segmented",
            Kind::Chip => "Chip",
            Kind::Switch => "Switch",
            Kind::Slider => "Slider",
            Kind::Field => "Field",
            Kind::Select => "Select",
            Kind::Title => "Title",
            Kind::Text => "Text",
            Kind::Pill => "Pill",
            Kind::Figure => "Figure",
            Kind::Votes => "Votes",
            Kind::Notice => "Notice",
            Kind::Avatar => "Avatar",
            Kind::Icon => "Icon",
        }
    }

    /// The text and the value a new part starts with.
    pub fn defaults(self) -> (&'static str, &'static str) {
        match self {
            Kind::Panel => ("", "7"),
            Kind::Cover => ("", "0"),
            Kind::Card => ("Aurora Line", "IN Lv.14"),
            Kind::StudioCard => ("Aurora Line", "IN Lv.14"),
            Kind::Level => ("IN Lv.14", "14.6"),
            Kind::Bar => ("", "14.6"),
            Kind::Rks => ("", "15.32"),
            Kind::Rating => ("", "4.6"),
            Kind::Button => ("Upload chart", ""),
            Kind::Tabs => ("Mapper, Reviewer, Board", ""),
            Kind::Segmented => ("Global, Following", ""),
            Kind::Chip => ("Ranked", ""),
            Kind::Slider => ("", "40"),
            Kind::Field => ("Search", ""),
            Kind::Select => ("Newest, Most played, Rating", ""),
            Kind::Title => ("Studio", ""),
            Kind::Text => ("A line of text that wraps at the part's width.", ""),
            Kind::Pill => ("Unstable", ""),
            Kind::Figure => ("Plays", "67.5k"),
            Kind::Votes => ("Stable", "2/1"),
            Kind::Notice => ("Nothing here yet", ""),
            Kind::Avatar => ("Kaori Lune", "20"),
            Kind::Icon => ("", "28"),
            _ => ("", ""),
        }
    }

    /// What the inspector calls the text, or None when the kind has none.
    pub fn text_hint(self) -> Option<&'static str> {
        match self {
            Kind::Panel => Some("Caption"),
            Kind::Card | Kind::StudioCard => Some("Name"),
            Kind::Level => Some("Level"),
            Kind::Tabs | Kind::Segmented | Kind::Select => Some("Options, comma-separated"),
            Kind::Field => Some("Placeholder"),
            Kind::Avatar => Some("Name"),
            Kind::Button | Kind::Chip | Kind::Title | Kind::Text | Kind::Pill | Kind::Figure | Kind::Votes | Kind::Notice => Some("Text"),
            _ => None,
        }
    }

    /// What the inspector calls the value, or None when the kind has none.
    pub fn value_hint(self) -> Option<&'static str> {
        match self {
            Kind::Panel => Some("Corner radius"),
            Kind::Cover => Some("Blur and darken, 0 to 1"),
            Kind::Card | Kind::StudioCard => Some("Level"),
            Kind::Level | Kind::Bar => Some("Difficulty"),
            Kind::Rks => Some("RKS"),
            Kind::Rating => Some("Rating"),
            Kind::Slider => Some("Value, 0 to 100"),
            Kind::Figure => Some("Value"),
            Kind::Votes => Some("For/against"),
            Kind::Avatar => Some("Radius"),
            Kind::Icon => Some("Size"),
            _ => None,
        }
    }

    /// The kind's variants, the first being where a new part starts; empty
    /// when it has one look.
    pub fn variants(self) -> Vec<Rc<str>> {
        let names = |list: &[&str]| list.iter().map(|&n| Rc::from(n)).collect();
        match self {
            Kind::Panel => names(&["Shade", "Glass", "Dark glass", "Tint", "Outline"]),
            Kind::Cover | Kind::Card | Kind::StudioCard => data::local_charts().iter().map(|c| c.name.clone()).collect(),
            Kind::Level => names(&["With difficulty", "Level only"]),
            Kind::State => names(&["Ranked", "Special", "Unstable", "Unreviewed"]),
            Kind::Rank => names(&["φ", "V (full combo)", "V", "S", "A", "B", "C", "F"]),
            Kind::Rating => names(&["With votes", "Rating only"]),
            Kind::Button => names(&["Main", "Plain", "Danger"]),
            Kind::Chip | Kind::Switch => names(&["Off", "On"]),
            Kind::Title => names(&["Large", "Medium", "Small"]),
            Kind::Text => names(&["Body", "Muted", "Caption"]),
            Kind::Pill => PALETTES.iter().map(|(n, _)| Rc::from(*n)).collect(),
            Kind::Icon => names(&["Ink", "Muted", "Accent"]),
            _ => Vec::new(),
        }
    }

    /// The icon a new part starts with, for kinds that show one.
    pub fn icon(self) -> Option<&'static str> {
        match self {
            Kind::Button => Some("upload"),
            Kind::IconButton => Some("settings"),
            Kind::Chip => Some("check"),
            Kind::Notice => Some("inbox"),
            Kind::Icon => Some("star"),
            _ => None,
        }
    }

    pub fn resize(self) -> Resize {
        match self {
            Kind::Panel | Kind::Cover | Kind::Skeleton | Kind::Card | Kind::StudioCard => Resize::Both,
            Kind::Divider | Kind::Bar | Kind::Slider | Kind::Field | Kind::Select | Kind::Text | Kind::Notice => Resize::Width,
            _ => Resize::Scale,
        }
    }

    /// The width and height a new part starts at; only what [`Self::resize`]
    /// lays out is used.
    pub fn size(self) -> (f32, f32) {
        match self {
            Kind::Panel => (320., 200.),
            Kind::Cover => (240., 140.),
            Kind::Skeleton => (200., 22.),
            Kind::Card => (220., 140.),
            Kind::StudioCard => (300., 170.),
            Kind::Field | Kind::Select => (240., 48.),
            Kind::Notice => (280., 0.),
            Kind::Text => (280., 0.),
            _ => (240., 0.),
        }
    }

    /// Whether the part takes presses while trying the mockup out. Chart
    /// tiles and cards open the song screen, which the lab has no room for.
    pub fn interactive(self) -> bool {
        matches!(self, Kind::Button | Kind::IconButton | Kind::Tabs | Kind::Segmented | Kind::Chip | Kind::Switch | Kind::Slider | Kind::Field | Kind::Select)
    }
}

const PALETTES: [(&str, Palette); 8] = [
    ("Gray", Palette::Gray),
    ("Red", Palette::Red),
    ("Orange", Palette::Orange),
    ("Yellow", Palette::Yellow),
    ("Green", Palette::Green),
    ("Blue", Palette::Blue),
    ("Purple", Palette::Purple),
    ("Pink", Palette::Pink),
];

/// What a part shows: everything [`build`] reads.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub text: String,
    pub value: String,
    pub icon: &'static str,
    pub variant: usize,
    pub width: f32,
    pub height: f32,
}

/// A sample chart (the `variant`th, wrapping), with `level` ("IN Lv.14")
/// and `difficulty`, and `name` when given.
fn chart_with(variant: usize, level: &str, difficulty: f32, name: Option<&str>) -> Rc<Chart> {
    let charts = data::local_charts();
    let mut chart = (*charts[variant % charts.len()]).clone();
    let mut words = level.split_whitespace();
    let first = words.next().unwrap_or_default();
    let rest = words.collect::<Vec<_>>().join(" ");
    if rest.is_empty() {
        (chart.class, chart.level) = ("".into(), first.into());
    } else {
        (chart.class, chart.level) = (first.into(), rest.into());
    }
    chart.difficulty = difficulty;
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        chart.name = name.into();
    }
    Rc::new(chart)
}

/// The comma-separated options of `text`, at least one.
fn options(text: &str) -> Vec<Rc<str>> {
    let list: Vec<Rc<str>> = text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(Rc::from).collect();
    if list.is_empty() { vec![Rc::from("Option")] } else { list }
}

/// What `kind` draws for `look`.
pub fn build(kind: Kind, look: &Look) -> Node {
    let number = |v: &str| v.trim().parse::<f32>().unwrap_or(0.);
    let text: Rc<str> = look.text.as_str().into();
    let (w, h) = (look.width, look.height);
    match kind {
        Kind::Panel => surface(look),
        Kind::Cover => {
            let chart = chart_with(look.variant, "IN 14", 14.6, None);
            let darken = number(&look.value);
            let art = if darken > 0. { super::super::widgets::blurred_cover(&chart, darken.min(1.)) } else { super::super::widgets::cover(&chart, true) };
            flexbox().style(style! { position: relative; overflow: hidden; border-radius: 7px; }).width(w).height(h).children(art).into_node()
        }
        Kind::Divider => flexbox().style(style! { height: 1px; }).width(w).background(ink(0.14)).into_node(),
        Kind::Skeleton => skeleton(Some(w), h),
        Kind::Card => {
            let chart = chart_with(look.variant, &look.value, 14.6, Some(&look.text));
            flexbox().width(w).height(h).children(super::super::library::chart_tile(chart, super::super::library::Show::new(), None)).into_node()
        }
        Kind::StudioCard => {
            let chart = chart_with(look.variant, &look.value, 14.6, Some(&look.text));
            let top = super::super::studio::pill("Unstable", Palette::Orange);
            let bottom = level_pill(&chart, 19., true);
            flexbox().style(style! { flex-direction: column; }).width(w).height(h).children(super::super::studio::chart_card(&chart, top, bottom)).into_node()
        }
        Kind::Level => level_pill(&chart_with(0, &look.text, number(&look.value), None), 21., look.variant == 0),
        Kind::Bar => difficulty_bar(number(&look.value)).width(w).into_node(),
        Kind::Rks => super::super::ranking::rks_pill(number(&look.value), 21.),
        Kind::State => state_badge([State::Ranked, State::Special, State::Unstable, State::Unreviewed][look.variant.min(3)], 19.),
        Kind::Rank => {
            let grade = [Grade::Phi, Grade::VFc, Grade::V, Grade::S, Grade::A, Grade::B, Grade::C, Grade::F][look.variant.min(7)];
            super::super::widgets::rank_badge(grade, 48.)
        }
        Kind::Rating => {
            let mut chart = (*chart_with(0, "IN 14", 14.6, None)).clone();
            chart.rating = Some(number(&look.value));
            chart.votes = chart.votes.max(128);
            super::super::widgets::rating(&chart, 19., look.variant == 0)
        }
        Kind::Button => match look.variant {
            1 => action(look.icon, text, || {}),
            2 => danger_action(look.icon, text, || {}),
            _ => main_action(look.icon, text, true, || {}),
        },
        Kind::IconButton => icon_button(look.icon, 40., || {}),
        Kind::Tabs => super::super::studio::tabs(signal(0), options(&look.text).into_iter().map(Prop::from).collect()),
        Kind::Segmented => segmented(options(&look.text).into_iter().enumerate().map(|(k, n)| (Prop::from(n), k)).collect(), signal(0), 18.),
        Kind::Chip => {
            let on = signal(look.variant == 1);
            if look.icon == "none" { chip(text, on, None) } else { icon_chip(look.icon, text, on) }
        }
        Kind::Switch => switch(signal(look.variant == 1)),
        Kind::Slider => flexbox().style(style! { flex-direction: column; }).width(w).children(range_slider(signal(number(&look.value).clamp(0., 100.)), 0., 100., 1.)).into_node(),
        Kind::Field => flexbox().style(style! { flex-direction: column; }).width(w).children(field(signal(String::new()), text, TextInputKind::Text)).into_node(),
        Kind::Select => select_field(signal(0), options(&look.text).into_iter().map(Prop::from).collect(), w),
        Kind::Title => bold(text, [40., 28., 22.][look.variant.min(2)]).into_node(),
        Kind::Text => {
            let line = match look.variant {
                1 => label(text, 19.).color(paper(0.55)),
                2 => caption(text),
                _ => label(text, 19.),
            };
            line.text_wrap(true).width(w).into_node()
        }
        Kind::Pill => super::super::studio::pill(text, PALETTES[look.variant.min(PALETTES.len() - 1)].1),
        Kind::Figure => stat(text, Rc::<str>::from(look.value.as_str()), 22.),
        Kind::Votes => {
            let mut counts = look.value.split('/').map(|n| n.trim().parse::<usize>().unwrap_or(0));
            let (yes, no) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
            let dots = |count: usize, color: Color| *signal(vec![color; count]);
            let green = Color::from_rgba(0x5F, 0xD0, 0x8A, 255);
            let red = Color::from_rgba(0xF0, 0x5A, 0x5A, 255);
            flexbox().style(style! { width: 320px; }).children(tally((text.into(), dots(yes, green)), (Rc::<str>::from("Reject").into(), dots(no, red)), 3)).into_node()
        }
        Kind::Notice => flexbox().style(style! { flex-direction: column; }).width(w).children(notice(look.icon, text)).into_node(),
        Kind::Avatar => super::super::studio::initial(&look.text, number(&look.value).clamp(6., 120.)),
        Kind::Icon => {
            let tint = match look.variant {
                1 => ink(0.55),
                2 => accent(1.),
                _ => ink(1.),
            };
            icon(look.icon, number(&look.value).clamp(8., 200.), tint)
        }
    }
}

/// A panel in one of Phira's surfaces, with an optional caption.
fn surface(look: &Look) -> Node {
    let radius = look.value.trim().parse::<f32>().unwrap_or(7.).max(0.);
    let base = match look.variant {
        1 => super::super::widgets::acrylic(),
        2 => super::super::widgets::dark_acrylic(),
        3 => flexbox().background(Brush::Solid(Color::new(1., 1., 1., 0.05))),
        4 => flexbox().outline(px(1.), ink(0.18), px(-1.)),
        _ => panel(),
    };
    base.style(style! { flex-direction: column; padding: 11px; })
        .style(style! { border-radius: {px(radius)}; })
        .width(look.width)
        .height(look.height)
        .children((!look.text.is_empty()).then(|| caption(Rc::<str>::from(look.text.as_str())).into_node()).into_iter().collect::<Vec<_>>())
        .into_node()
}
