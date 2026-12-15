//! Edit Chart: one of your charts on a page of its own, laid out as
//! Settings is, with a tab for each part:
//!
//! - **Info**: the fields of Phira's chart info, and the description,
//!   written or previewed as the song screen shows it.
//! - **Config**: how the chart plays (Phira's `info.yml`): the preview's
//!   window in the song, the offset, the aspect ratio, the background dim,
//!   the line length, the loading tip, two note options, and co-authors.
//! - **Submit**: Save, then sending it on (Submit for review for a draft,
//!   Upload new version for a published chart), and Delete.
//!
//! Back with unsaved changes stays on the page: it turns to Submit and
//! shakes Save. Back again drops the changes. Nothing is sent.
use super::super::data::{self, Chart, noise};
use super::super::i18n::{d, now as text_now, t};
use super::super::settings::{heading, row, row_with};
use super::super::widgets::{action_when, caption, danger_action, field, field_with, icon, main_action, range_slider, segmented, select_field, switch, tag_editor};
use super::super::{Page, animate_for, block, bold, ink, label, now, paper, progress, shell, tabs_view_with_header, Tabs};
use super::{Actions, Entry, VersionRow, initial, solid, amber};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::{back::use_back_handler, gesture::GesturePhase, text_input::TextInputKind},
    node::NodeHandle,
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt, Transform, TransformOp, percent, px},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Phira keeps the division apart from the free tags: one of four.
const DIVISIONS: [&str; 4] = ["regular", "troll", "plain", "visual"];
/// Aspect ratios Phira's charts use.
const ASPECTS: [(&str, f32); 4] = [("16:9", 16. / 9.), ("4:3", 4. / 3.), ("21:9", 21. / 9.), ("1:1", 1.)];
/// The preview's lengths to choose from, in seconds.
const SPANS: [f32; 4] = [10., 15., 20., 30.];

/// What the page edits: a chart of yours, and the Mapper side's actions
/// (uploading a version, deleting).
#[derive(Clone)]
struct Target {
    entry: Entry,
    actions: Actions,
    /// Counts the openings, so opening the same chart again builds the
    /// page afresh.
    serial: u32,
}

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
}

/// How a chart plays: what Config edits.
#[derive(Clone, PartialEq)]
struct Config {
    preview_start: f32,
    preview_span: f32,
    offset: f32,
    aspect: usize,
    dim: f32,
    line_length: f32,
    tip: String,
    hold_cover: bool,
    uniform_scale: bool,
    coauthors: Vec<Rc<str>>,
}

impl Config {
    fn new(chart: &Chart) -> Self {
        Self {
            preview_start: (song_length(chart) * 0.35).floor(),
            preview_span: 15.,
            offset: 0.,
            aspect: 0,
            dim: 0.6,
            line_length: 6.,
            tip: String::new(),
            hold_cover: true,
            uniform_scale: false,
            coauthors: Vec::new(),
        }
    }
}

mue::core::local! {
    static TARGET: Signal<Option<Target>> = Scope::null().run(|| signal(None));
    /// Each chart's config as saved in this session.
    static CONFIGS: RefCell<HashMap<i32, Config>> = RefCell::default();
}

/// Open the page on `entry`.
pub(super) fn open(entry: Entry, actions: Actions) {
    TARGET.with(|t| {
        let serial = t.get_clone_untracked().map_or(0, |t| t.serial + 1);
        t.set(Some(Target { entry, actions, serial }));
    });
    shell().push(Page::ChartEdit);
}

/// The song's length in seconds (made up for the demo charts).
fn song_length(chart: &Chart) -> f32 {
    (100. + noise(chart.id.unsigned_abs() * 7) * 110.).floor()
}

/// "1:05".
fn clock(seconds: f32) -> String {
    let s = seconds.max(0.).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The fields, as signals, and what they held when last saved.
#[derive(Clone, Copy)]
struct Form {
    name: Signal<String>,
    composer: Signal<String>,
    charter: Signal<String>,
    illustrator: Signal<String>,
    level: Signal<String>,
    difficulty: Signal<String>,
    division: Signal<usize>,
    tags: Signal<Vec<Rc<str>>>,
    description: Signal<String>,
    preview_start: Signal<f32>,
    preview_span: Signal<f32>,
    offset: Signal<f32>,
    aspect: Signal<usize>,
    dim: Signal<f32>,
    line_length: Signal<f32>,
    tip: Signal<String>,
    hold_cover: Signal<bool>,
    uniform_scale: Signal<bool>,
    coauthors: Signal<Vec<Rc<str>>>,
}

/// The form's values, to tell whether anything changed.
#[derive(Clone, PartialEq)]
struct Values {
    info: (String, String, String, String, String, String, usize, Vec<Rc<str>>, String),
    config: Config,
}

impl Form {
    fn new(chart: &Chart) -> Self {
        let config = CONFIGS.with_borrow(|c| c.get(&chart.id).cloned()).unwrap_or_else(|| Config::new(chart));
        Self {
            name: signal(chart.name.to_string()),
            composer: signal(chart.composer.to_string()),
            charter: signal(chart.charter.to_string()),
            illustrator: signal(chart.illustrator.to_string()),
            level: signal(chart.level_text().to_string()),
            difficulty: signal(format!("{:.1}", chart.difficulty)),
            division: signal(chart.tags.iter().find_map(|tag| DIVISIONS.iter().position(|d| **tag == **d)).unwrap_or(0)),
            tags: signal(chart.tags.iter().filter(|tag| !DIVISIONS.contains(&&***tag)).cloned().collect()),
            description: signal(chart.description.to_string()),
            preview_start: signal(config.preview_start),
            preview_span: signal(config.preview_span),
            offset: signal(config.offset),
            aspect: signal(config.aspect),
            dim: signal(config.dim),
            line_length: signal(config.line_length),
            tip: signal(config.tip),
            hold_cover: signal(config.hold_cover),
            uniform_scale: signal(config.uniform_scale),
            coauthors: signal(config.coauthors),
        }
    }

    /// Tracked.
    fn values(self) -> Values {
        Values {
            info: (
                self.name.get_clone(),
                self.composer.get_clone(),
                self.charter.get_clone(),
                self.illustrator.get_clone(),
                self.level.get_clone(),
                self.difficulty.get_clone(),
                self.division.get(),
                self.tags.get_clone(),
                self.description.get_clone(),
            ),
            config: Config {
                preview_start: self.preview_start.get(),
                preview_span: self.preview_span.get(),
                offset: self.offset.get(),
                aspect: self.aspect.get(),
                dim: self.dim.get(),
                line_length: self.line_length.get(),
                tip: self.tip.get_clone(),
                hold_cover: self.hold_cover.get(),
                uniform_scale: self.uniform_scale.get(),
                coauthors: self.coauthors.get_clone(),
            },
        }
    }

    /// The chart as the fields make it.
    fn chart(self, chart: &Chart) -> Chart {
        let mut edited = chart.clone();
        edited.name = self.name.get_clone_untracked().trim().into();
        edited.composer = self.composer.get_clone_untracked().trim().into();
        edited.charter = self.charter.get_clone_untracked().trim().into();
        edited.illustrator = self.illustrator.get_clone_untracked().trim().into();
        let level = self.level.get_clone_untracked();
        let mut words = level.split_whitespace();
        if let Some(first) = words.next() {
            edited.class = first.into();
            edited.level = words.collect::<Vec<_>>().join(" ").into();
        }
        if let Ok(value) = self.difficulty.get_clone_untracked().trim().parse::<f32>() {
            edited.difficulty = value.clamp(0., 20.);
        }
        let mut tags = self.tags.get_clone_untracked();
        tags.push(Rc::from(DIVISIONS[self.division.get_untracked()]));
        edited.tags = tags.into();
        edited.description = self.description.get_clone_untracked().trim().into();
        edited
    }
}

/// A field with its caption over it.
fn labeled(title: Prop<Rc<str>>, model: Signal<String>) -> Node {
    flexbox()
        .style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 4px; })
        // Enter or the keyboard's Next moves on to the next field.
        .children((
            caption(title).style(style! { padding: 0px 9px; }),
            field_with(model, "", TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Next, None),
        ))
        .into_node()
}

/// A tab's scrolling column, padded as Settings' rows are.
fn column(children: impl IntoChildren) -> Node {
    super::super::widgets::fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: 17px 34px 28px 34px; gap: 13px; }).children(children))
        .into_node()
}

fn info(form: Form, suggestions: Rc<[Rc<str>]>) -> Node {
    // The description, written, or as the song screen shows it.
    let preview = signal(0_usize);
    let description = form.description;
    let shown = computed(move |_| (preview.get() == 1).then(|| description.get_clone()));
    column((
        labeled(t("chart_info", "chart-name"), form.name),
        flexbox().style(style! { flex-direction: row; gap: 9px; }).children((labeled(t("chart_info", "composer"), form.composer), labeled(t("chart_info", "author"), form.charter))),
        flexbox().style(style! { flex-direction: row; gap: 9px; }).children((
            labeled(t("chart_info", "illustrator"), form.illustrator),
            labeled(t("chart_info", "level-displayed"), form.level),
            flexbox().style(style! { flex-direction: column; width: 101px; }).children(labeled(t("chart_info", "diff"), form.difficulty)),
        )),
        // The division, one of four, beside the free tags.
        flexbox().style(style! { flex-direction: row; align-items: flex-start; flex-shrink: 0; gap: 9px; }).children((
            flexbox().style(style! { flex-direction: column; flex-shrink: 0; gap: 4px; }).children((
                caption(d("division")).style(style! { padding: 0px 9px; }),
                select_field(form.division, DIVISIONS.iter().map(|key| t("tags", key)).collect(), 150.),
            )),
            flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 4px; }).children((
                caption(t("chart_info", "tags")).style(style! { padding: 0px 9px; }),
                tag_editor(form.tags, suggestions, 64),
            )),
        )),
        flexbox().style(style! { flex-direction: column; flex-shrink: 0; gap: 6px; }).children((
            flexbox().style(style! { flex-direction: row; align-items: center; padding: 0px 0px 0px 9px; }).children((
                caption(t("chart_info", "intro")).style(style! { flex: 1; }),
                segmented(vec![(d("write"), 0), (d("preview"), 1)], preview, 17.),
            )),
            flexbox().style(style! { flex-direction: column; width: 100%; }).children(keyed(shown, move |shown| match shown {
                Some(text) if !text.trim().is_empty() => flexbox()
                    .style(style! { flex-direction: column; width: 100%; border-radius: 7px; padding: 11px; min-height: 117px; })
                    .background(ink(0.05))
                    .children(super::super::md::markdown(text, 19.))
                    .into_node(),
                Some(_) => flexbox()
                    .style(style! { border-radius: 7px; padding: 11px; min-height: 117px; })
                    .background(ink(0.05))
                    .children(label(t("common", "list-empty"), 19.).color(ink(0.45)))
                    .into_node(),
                None => super::super::widgets::text_area(description, "", 5, Some(2000)),
            })),
        )),
    ))
}

/// The preview's window in the song: a bar the length of the song with the
/// window on it, dragged (or tapped) into place.
fn preview_window(start: Signal<f32>, span: Signal<f32>, length: f32) -> Node {
    let track = NodeHandle::new();
    let place = move |x: f32| {
        if let Some(rect) = track.rect() {
            let span = span.get_untracked();
            let at = (x - rect.x) / rect.w.max(1.) * length - span / 2.;
            start.set(at.clamp(0., (length - span).max(0.)).round());
        }
    };
    // A longer window that no longer fits slides back in.
    watch(*span, move |span| {
        let span = span.get();
        if start.get_untracked() + span > length {
            start.set((length - span).max(0.));
        }
    });
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; gap: 8px; width: 100%; })
        .children((
            flexbox()
                .node_handle(track)
                .style(style! { position: relative; width: 100%; height: 38px; border-radius: 7px; overflow: hidden; })
                .background(ink(0.07))
                .on_pointer_event(move |event| {
                    use mue_macroquad::input::pointer::PointerAction;
                    if event.action() == PointerAction::Down {
                        place(event.position().x);
                    }
                })
                .on_pan(move |event: &mue_macroquad::input::gesture::PanEvent| {
                    if matches!(event.phase, GesturePhase::Start | GesturePhase::Update) {
                        place(event.position.x);
                    }
                })
                .children((
                    // The song's waveform, made up, for something to place
                    // the window against.
                    flexbox()
                        .style(style! { position: absolute; inset: 0px; flex-direction: row; align-items: center; gap: 2px; padding: 0px 6px; pointer-events: none; })
                        .children(
                            (0..64)
                                .map(|i| {
                                    let h = 6. + 22. * noise(i * 13 + length as u32).powf(1.5);
                                    flexbox().style(style! { flex: 1; border-radius: 999px; }).height(h).background(ink(0.18)).into_node()
                                })
                                .collect::<Vec<_>>(),
                        ),
                    flexbox()
                        .style(style! { position: absolute; top: 0px; bottom: 0px; border-radius: 7px; pointer-events: none; transition: 120ms ease-out; })
                        .inset_left(computed(move |_| percent(100. * start.get() / length)))
                        .width(computed(move |_| percent(100. * span.get() / length)))
                        .background(Brush::Solid(Color::new(0.36, 0.49, 0.98, 0.35)))
                        .outline(px(2.), Brush::Solid(Color::from_rgba(0x7C, 0x96, 0xFF, 255)), px(-2.)),
                )),
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 13px; }).children((
                bold(computed(move |_| Rc::<str>::from(format!("{} – {}", clock(start.get()), clock(start.get() + span.get())))), 19.).style(style! { flex: 1; }),
                segmented(SPANS.iter().map(|s| (Prop::Static(Rc::<str>::from(format!("{s:.0}s"))), (*s * 10.) as i32)).collect(), {
                    let chosen = signal((span.get_untracked() * 10.) as i32);
                    watch(*chosen, move |c| span.set(c.get() as f32 / 10.));
                    chosen
                }, 17.),
            )),
        ))
        .into_node()
}

/// A slider beside its value, as Settings shows one.
fn slider(value: Signal<f32>, (min, max, step): (f32, f32, f32), format: fn(f32) -> String) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 17px; width: 347px; })
        .children((
            range_slider(value, min, max, step),
            bold(value.map(move |v| Rc::<str>::from(format(v))), 22.).style(style! { text-align: right; width: 78px; }),
        ))
        .into_node()
}

/// Co-authors: each waits for the player to confirm; a name field adds
/// one.
fn coauthors(list: Signal<Vec<Rc<str>>>) -> Node {
    let name = signal(String::new());
    let add = move || {
        let typed = name.get_clone_untracked().trim().to_string();
        if typed.is_empty() || list.get_clone_untracked().iter().any(|n| **n == *typed) {
            return;
        }
        list.update(|l| l.push(typed.as_str().into()));
        name.set(String::new());
    };
    let can_add = computed(move |_| !name.get_clone().trim().is_empty());
    let chips = transition_group(list.map(|l| Rc::<[Rc<str>]>::from(l.as_slice())), |n: &Rc<str>| n.clone(), move |n| {
        let n = n.clone();
        let gone = n.clone();
        flexbox()
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; gap: 6px; padding: 0px 4px 0px 4px; height: 34px; })
            .background(ink(0.08))
            .children((
                initial(&n, 13.),
                label(n.clone(), 19.),
                icon("clock", 13., ink(0.5)),
                super::super::widgets::card()
                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; width: 26px; height: 26px; })
                    .on_activate(move || list.update(|l| l.retain(|x| *x != gone)))
                    .children(icon("close", 13., ink(0.7))),
            ))
            .into_node()
    })
    .animation(PresenceAnimation::fade().scale(0.9))
    .style(style! { flex-direction: row; flex-wrap: wrap; gap: 6px; });
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; gap: 9px; padding: 0px 34px 0px 34px; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children((
                flexbox()
                    .style(style! { flex: 1; min-width: 0px; })
                    .children(field_with(name, d("coauthor-name"), TextInputKind::Text, mue_macroquad::input::text_input::TextInputAction::Done, Some(Rc::new(add)))),
                action_when("user-plus", d("coauthor-add"), can_add, add),
            )),
            chips,
        ))
        .into_node()
}

fn config(form: Form, chart: Rc<Chart>) -> Node {
    let length = song_length(&chart);
    super::super::widgets::fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(
            flexbox().style(style! { flex-direction: column; width: 100%; padding: 6px 0px 28px 0px; }).children((
                heading(d("cfg-preview")),
                flexbox().style(style! { flex-direction: column; flex-shrink: 0; padding: 4px 34px 9px 34px; }).children(preview_window(form.preview_start, form.preview_span, length)),
                heading(d("cfg-play")),
                row(d("cfg-offset"), None, slider(form.offset, (-400., 400., 5.), |v| format!("{v:+.0} ms"))),
                row(
                    d("cfg-aspect"),
                    None,
                    segmented(ASPECTS.iter().enumerate().map(|(i, (name, _))| (Prop::Static(Rc::<str>::from(*name)), i)).collect(), form.aspect, 18.),
                ),
                row(d("cfg-dim"), None, slider(form.dim, (0., 1., 0.05), |v| format!("{:.0}%", v * 100.))),
                row(d("cfg-line"), None, slider(form.line_length, (1., 12., 0.5), |v| format!("{v:.1}"))),
                row(d("cfg-hold-cover"), None, switch(form.hold_cover)),
                row(d("cfg-uniform"), None, switch(form.uniform_scale)),
                flexbox().style(style! { flex-direction: column; flex-shrink: 0; gap: 4px; padding: 13px 34px 4px 34px; }).children((
                    caption(d("cfg-tip")).style(style! { padding: 0px 9px; }),
                    field(form.tip, d("cfg-tip-hint"), TextInputKind::Text),
                )),
                heading(d("coauthors")),
                coauthors(form.coauthors),
            )),
        )
        .into_node()
}

/// Guards an editing page against losing changes: Back, while `page` is
/// on top with changes unsaved, moves to tab `to` (where Save is) and
/// nudges Save instead of leaving; Back again leaves without them. Gives
/// when that nudge started (0 until then); set it to 0 after saving.
pub(in super::super) fn unsaved_guard(page: Page, dirty: ReadSignal<bool>, tab: Signal<usize>, to: usize) -> Signal<f32> {
    let nudged = signal(0_f32);
    let s = shell();
    let on_top = computed(move |_| s.stack.get_clone().last() == Some(&page));
    use_back_handler(computed(move |_| on_top.get() && dirty.get() && nudged.get() <= 0.), move || {
        tab.set(to);
        nudged.set(now() + 0.15);
        animate_for(0.8);
    });
    nudged
}

/// Whether Back has found changes unsaved: from the nudge's start.
/// `progress` tracks the clock until then.
fn warned(dirty: ReadSignal<bool>, nudged: Signal<f32>) -> ReadSignal<bool> {
    computed(move |_| dirty.get() && nudged.get() > 0. && progress(nudged.get(), 0.001) >= 1.)
}

/// Save: lit while there are changes, amber and shaking once Back found
/// them (see [`unsaved_guard`]).
pub(in super::super) fn save_pill(dirty: ReadSignal<bool>, nudged: Signal<f32>, save: Rc<dyn Fn()>) -> Node {
    let shake = computed(move |_| {
        let p = progress(nudged.get(), 0.5);
        if p >= 1. { 0. } else { (p * std::f32::consts::TAU * 4.).sin() * 9. * (1. - p) }
    });
    let warn = warned(dirty, nudged);
    let ink_on = move || if dirty.get() { Brush::Solid(Color::from_rgba(20, 22, 28, 255)) } else { ink(0.5) };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .transform_list(shake.map(|x| Transform(vec![TransformOp::Translate(px(x), px(0.))])))
        .children(
            super::super::widgets::card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 200ms ease-out; gap: 6px; padding: 0px 14px; height: 38px; })
                .background(computed(move |_| if warn.get() { solid(amber(), 1.) } else if dirty.get() { ink(1.) } else { ink(0.1) }))
                .on_activate(move || {
                    if dirty.get_untracked() {
                        save();
                    }
                })
                .children((icon("check", 15., computed(move |_| ink_on())), label(d("save"), 19.).color(computed(move |_| ink_on())))),
        )
        .into_node()
}

/// The line under Save: `idle`, until Back finds changes unsaved.
pub(in super::super) fn save_note(dirty: ReadSignal<bool>, nudged: Signal<f32>, idle: Prop<Rc<str>>) -> Node {
    let warn = warned(dirty, nudged);
    flexbox().style(style! { position: relative; height: 20px; flex-shrink: 0; }).children((
        presence(computed(move |_| !warn.get()), move || label(idle.clone(), 16.).color(ink(0.5)).style(style! { position: absolute; left: 0px; top: 0px; })).animation(PresenceAnimation::fade()),
        presence(warn, || label(d("edit-unsaved"), 16.).color(solid(amber(), 1.)).style(style! { position: absolute; left: 0px; top: 0px; })).animation(PresenceAnimation::fade()),
    ))
    .into_node()
}

/// Submit: Save (shaking, amber, when Back found changes), sending the
/// chart on, and Delete.
fn submit(target: Target, form: Form, dirty: ReadSignal<bool>, nudged: Signal<f32>, save: Rc<dyn Fn()>) -> Node {
    let entry = target.entry.clone();
    let actions = target.actions;
    let review = entry.review;
    let draft = review.map(|r| r.as_ref() == "draft");
    let can_update = review.map(|r| !matches!(r.as_ref(), "draft" | "awaiting_first_review" | "awaiting_collaborators" | "has_pending_edit"));
    let save_button = save_pill(dirty, nudged, save.clone());
    // A draft goes to review; a chart already there gets a new version.
    let send_button = {
        let save = save.clone();
        let sender = entry.clone();
        move |draft: bool| {
            let sender = sender.clone();
            let save = save.clone();
            if draft {
                main_action("send", d("submit-review"), true, move || {
                    if untracked(|| dirty.get()) {
                        save();
                    }
                    sender.review.set("awaiting_first_review".into());
                    sender.versions.update(|versions| {
                        if let super::super::net::Load::Ready(list) = versions {
                            let next = list.iter().map(|v| v.id).max().unwrap_or(5200) + 1;
                            *list = list.iter().cloned().chain(std::iter::once(VersionRow { id: next, created: data::today().into(), status: "pending".into(), current: false })).collect();
                        }
                    });
                    super::super::note(format!("{} · {}", text_now("demo", "submitted"), text_now("demo", "not-sent")));
                })
            } else {
                action_when("upload", d("upload-version"), can_update, move || actions.update(sender.clone()))
            }
        }
    };
    let id = entry.id();
    // The chart as the song screen will show it, edits and all.
    let base = entry.info;
    let preview_entry = entry.clone();
    let preview = keyed(computed(move |_| form.values()), move |_| {
        let chart = Rc::new(untracked(|| form.chart(&base.get_clone())));
        let credit = |name: &'static str, value: Rc<str>| {
            flexbox()
                .style(style! { flex-direction: row; align-items: center; min-width: 0px; flex-shrink: 1; gap: 4px; })
                .children((icon(name, 14., paper(0.6)), label(value, 17.).color(paper(0.85)).style(style! { text-overflow: ellipsis; min-width: 0px; })))
                .into_node()
        };
        super::chart_card(
            &chart,
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 6px; })
                .children((super::super::widgets::level_pill(&chart, 16., true), super::tags(&preview_entry, false)))
                .into_node(),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 13px; })
                .children((credit("music", chart.composer.clone()), credit("pen-tool", chart.charter.clone()), credit("palette", chart.illustrator.clone())))
                .into_node(),
        )
    });
    // Then, as Settings' rows: keeping the edits here, sending the chart
    // on, and deleting it.
    let send_row = keyed(draft, move |&draft| {
        if draft {
            row(d("submit-review-title"), Some(d("submit-review-note")), send_button(true))
        } else {
            row(d("upload-version-title"), Some(d("upload-version-note")), send_button(false))
        }
    });
    super::super::settings::list((
        flexbox().style(style! { flex-direction: column; flex-shrink: 0; padding: 11px 28px 13px 34px; }).children(preview),
        row_with(d("edits-title"), Some(save_note(dirty, nudged, d("kept-here"))), save_button),
        send_row,
        row(d("chart-delete-row"), Some(d("chart-delete-note")), danger_action("trash", d("delete"), move || actions.ask_delete(id))),
    ))

}

fn page(target: Target) -> Node {
    let entry = target.entry.clone();
    let chart = entry.info.get_clone_untracked();
    let form = Form::new(&chart);
    let saved = signal(untracked(|| form.values()));
    let dirty = computed(move |_| form.values() != saved.get_clone());
    let tab = signal(0_usize);
    // When Back last found unsaved changes: Save shakes, and Back again
    // leaves without them.
    let nudged = unsaved_guard(Page::ChartEdit, dirty, tab, 2);
    let suggestions: Rc<[Rc<str>]> = {
        let mut counts: Vec<(Rc<str>, usize)> = Vec::new();
        for known in data::local_charts().iter() {
            for tag in known.tags.iter().filter(|tag| !DIVISIONS.contains(&&***tag)) {
                match counts.iter_mut().find(|(t, _)| t == tag) {
                    Some(entry) => entry.1 += 1,
                    None => counts.push((tag.clone(), 1)),
                }
            }
        }
        counts.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        counts.into_iter().take(12).map(|(tag, _)| tag).collect()
    };
    let save: Rc<dyn Fn()> = {
        let entry = entry.clone();
        Rc::new(move || {
            let base = entry.info.get_clone_untracked();
            let edited = Rc::new(form.chart(&base));
            data::edit(edited.clone());
            entry.info.set(edited);
            let values = untracked(|| form.values());
            CONFIGS.with_borrow_mut(|c| c.insert(entry.id(), values.config.clone()));
            saved.set(values);
            nudged.set(0.);
            super::super::note_done(text_now("song", "edit-saved"));
        })
    };
    let config_chart = chart.clone();
    tabs_view_with_header(tab, vec![d("edit-info"), d("edit-config"), d("edit-submit")], None, Tabs::Kept, move |i| match i {
        0 => info(form, suggestions.clone()),
        1 => config(form, config_chart.clone()),
        _ => submit(target.clone(), form, dirty, nudged, save.clone()),
    })
}

pub fn view() -> Node {
    let target = TARGET.with(|t| *t);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(block(
            Page::ChartEdit,
            0,
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                .children(keyed(computed(move |_| target.get_clone().map(|t| t.serial)), move |key| match key {
                    Some(_) => match target.get_clone_untracked() {
                        Some(target) => page(target),
                        None => flexbox().into_node(),
                    },
                    None => flexbox().into_node(),
                })),
        ))
        .into_node()
}
