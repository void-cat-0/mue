//! Uploading a chart or a new version of one, as the client does it: the
//! slots it takes, Phira's rules, the chart file, and the info (or what
//! changed). The file comes from the system's file picker (a sample one
//! where there is none); nothing is sent: the chart joins the list waiting
//! for its first review, or the version waits for review.
use super::super::data::{Chart, Cover, State, noise, today};
use super::super::i18n::{d, now, t};
use super::super::widgets::{caption, field, icon, modal, primary};
use super::super::{Anim, animate_for, bold, cubic_out, ink, label, progress};
use super::{Entry, Seed, VersionRow, amber, icon_line, solid, tf1};
use mue_components::*;
use mue_core::{prelude::*, task::spawn};
use mue_macroquad::{
    input::files::{FileKind, FilePicker, PickedFile, has_file_picker, pick_files},
    input::text_input::TextInputKind,
    overlay::layer::{Layer, teleport},
    style::{Size, Styleable, StyleableExt},
};
use std::{cell::Cell, rc::Rc};

/// What is being uploaded.
#[derive(Clone)]
pub enum Target {
    New,
    Version(Entry),
}

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::New, Self::New) => true,
            (Self::Version(a), Self::Version(b)) => a == b,
            _ => false,
        }
    }
}

/// What an upload left: a new chart, or a chart with a new version.
pub enum Done {
    New(Seed),
    Version(Entry),
}

mue::core::local! {
    /// Ids for charts uploaded in the demo.
    static NEXT_ID: Cell<i32> = const { Cell::new(-1000) };
}

/// A sample file name for a chart.
fn file_name(name: &str) -> Rc<str> {
    let stem: String = name.trim().chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    let stem = if stem.trim_matches('_').is_empty() { "chart".to_string() } else { stem };
    format!("{stem}.pez").into()
}

/// A file's size as the client writes it: 4.2 MB.
fn size_text(file: &PickedFile) -> Rc<str> {
    let bytes = match &file.path {
        Some(path) => std::fs::metadata(path).map_or(0, |meta| meta.len()),
        None => file.bytes().map_or(0, |bytes| bytes.len() as u64),
    };
    let mb = bytes as f64 / 1_048_576.;
    if mb >= 0.1 { format!("{mb:.1} MB") } else { format!("{:.0} KB", (bytes as f64 / 1024.).max(1.)) }.into()
}

/// A demo chart from what the form holds.
fn new_chart(name: &str, composer: &str, level: &str) -> Rc<Chart> {
    let id = NEXT_ID.with(|n| {
        let id = n.get();
        n.set(id - 1);
        id
    });
    let level = level.trim();
    let mut words = level.split_whitespace();
    let first = words.next().unwrap_or_default();
    let (class, rest) = if first.starts_with("Lv") || first.is_empty() { ("", level.to_string()) } else { (first, words.collect::<Vec<_>>().join(" ")) };
    let difficulty = rest.trim_start_matches("Lv.").trim().parse::<f32>().unwrap_or(10.);
    let me = untracked(|| super::super::data::store().me.get_clone()).map_or_else(|| Rc::from("you"), |me| Rc::from(me.name.as_str()));
    Rc::new(Chart {
        id,
        name: name.trim().into(),
        composer: composer.trim().into(),
        charter: me,
        illustrator: "".into(),
        description: "".into(),
        class: class.into(),
        level: if rest.is_empty() { "Lv.?".into() } else { rest.into() },
        difficulty,
        rating: None,
        votes: 0,
        state: State::Unreviewed,
        tags: Rc::from([]),
        // One of the demo pictures, until the upload carries its own.
        cover: Cover::Art((noise(id.unsigned_abs()) * 20.) as u8 % 20),
        uploader: None,
        updated: today().into(),
    })
}

/// The upload sheet: open while `target` holds something.
pub fn dialog(target: Signal<Option<Target>>, slots: ReadSignal<(usize, usize)>, done: impl Fn(Done) + 'static) -> Node {
    // The last target stays while the sheet animates out.
    let shown = signal(None::<(Target, u32)>);
    let opened = Rc::new(Cell::new(0_u32));
    watch(*target, move |target| {
        if let Some(target) = target.get_clone() {
            opened.set(opened.get() + 1);
            shown.set(Some((target, opened.get())));
        }
    });
    // Leaving the page closes it.
    let s = super::super::shell();
    watch(computed(move |_| s.stack.get_clone().len()), move |_| target.set(None));
    let open = target.map(|t| t.is_some());
    let title = super::pick(vec![d("upload-chart"), d("upload-version")], move || usize::from(matches!(shown.get_clone(), Some((Target::Version(_), _)))));
    let done = Rc::new(done);
    teleport(Layer::Modal, move || {
        modal(open, 560., "upload", title, move || target.set(None), move || {
            let done = done.clone();
            flexbox()
                .style(style! { flex-direction: column; })
                .children(keyed(shown, move |shown| match shown {
                    Some((which, _)) => sheet(which.clone(), target, slots, done.clone()),
                    None => flexbox().into_node(),
                }))
                .into_node()
        })
    })
    .into_node()
}

fn sheet(which: Target, target: Signal<Option<Target>>, slots: ReadSignal<(usize, usize)>, done: Rc<dyn Fn(Done)>) -> Node {
    let name = signal(String::new());
    let composer = signal(String::new());
    let level = signal(String::new());
    let changes = signal(String::new());
    let file = signal(None::<Rc<str>>);
    let size = signal(Rc::<str>::from(""));
    let busy = signal(false);
    let started = signal(-10_f32);
    let is_new = matches!(which, Target::New);
    let base_name: Rc<str> = match &which {
        Target::New => "".into(),
        Target::Version(entry) => entry.seed.chart.name.clone(),
    };
    let left = slots.map(|(used, total)| total.saturating_sub(used));
    let ready = computed(move |_| file.get_clone().is_some() && (!is_new || (!name.get_clone().trim().is_empty() && left.get() > 0)));
    // The upload runs for a moment, then the sheet closes.
    let finished = computed(move |_| busy.get() && progress(started.get(), 1.2) >= 1.);
    {
        let which = which.clone();
        watch(finished, move |finished| {
            if !finished.get() {
                return;
            }
            busy.set(false);
            target.set(None);
            match &which {
                Target::New => {
                    let chart = new_chart(&name.get_clone_untracked(), &composer.get_clone_untracked(), &level.get_clone_untracked());
                    let day: Rc<str> = today().into();
                    done(Done::New(Seed {
                        chart,
                        review: "awaiting_first_review".into(),
                        deny_reason: None,
                        plays: 0,
                        hidden: false,
                        stable: false,
                        ranked: false,
                        stable_request: false,
                        coauthors: Rc::from([]),
                        versions: Some(Rc::from([VersionRow { id: 5200, created: day, status: "pending".into(), current: false }])),
                        days_left: None,
                        stable_votes: (0, 0),
                        sample: true,
                    }));
                }
                Target::Version(entry) => done(Done::Version(entry.clone())),
            }
            super::super::note(format!("{} · {}", now("demo", "upload-sent"), now("demo", "not-sent")));
        });
    }
    // The file: from the system's picker, or a sample one where there is none.
    let pick_name = base_name.clone();
    // A new chart's info comes from its file, as in the client.
    let fill_info = move |stem: &str| {
        if !is_new {
            return;
        }
        if name.get_clone_untracked().trim().is_empty() {
            name.set(if stem.is_empty() { "Lumen Drift".into() } else { stem.into() });
        }
        if composer.get_clone_untracked().trim().is_empty() {
            composer.set("Odd Meridian".into());
        }
        if level.get_clone_untracked().trim().is_empty() {
            level.set("IN Lv.13".into());
        }
    };
    let file_card = super::super::widgets::card()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(10.), Size::Px(11.))}; })
        .background(file.map(|f| if f.is_some() { ink(0.12) } else { ink(0.06) }))
        .on_activate(move || {
            if !has_file_picker() {
                fill_info("");
                let n = if is_new { name.get_clone_untracked() } else { pick_name.to_string() };
                file.set(Some(file_name(&n)));
                size.set("4.2 MB".into());
                return;
            }
            spawn(async move {
                let picker = FilePicker::new(FileKind::Any).extensions(&["zip", "pez"]);
                let Some(picked) = pick_files(picker).await.into_iter().next() else {
                    return;
                };
                let stem = picked.name.rsplit_once('.').map_or(picked.name.as_str(), |(stem, _)| stem);
                fill_info(stem);
                size.set(size_text(&picked));
                file.set(Some(picked.name.as_str().into()));
            })
            .detach();
        })
        .children((
            icon("studio-file", 22., ink(0.8)),
            flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(2.)).children((
                keyed(file, |f| match f {
                    Some(f) => bold(f.clone(), 19.).style(style! { text-overflow: ellipsis; }).into_node(),
                    None => bold(d("file-choose"), 19.).into_node(),
                }),
                presence(file.map(|f| f.is_some()), move || label(size, 16.).color(ink(0.5)))
                    .collapse(true)
                    .animation(PresenceAnimation::fade()),
            )),
            keyed(file, |f| icon(if f.is_some() { "refresh" } else { "plus" }, 15., ink(0.6))),
        ))
        .into_node();
    let mut parts: Vec<Node> = Vec::new();
    if is_new {
        // Slots: how many are left, and how more are earned.
        let fraction = Anim::new(untracked(|| {
            let (used, total) = slots.get();
            used as f32 / total.max(1) as f32
        }));
        watch(slots, move |slots| {
            let (used, total) = slots.get();
            fraction.go(used as f32 / total.max(1) as f32, 0.5);
        });
        parts.push(
            flexbox()
                .style(style! { flex-direction: column; flex-shrink: 0; })
                .gap(Size::Px(6.))
                .children((
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                        caption(d("studio-slots")).style(style! { flex: 1; }),
                        keyed(left, |left| bold(tf1("slots-left", "n", *left as i64), 19.).into_node()),
                    )),
                    flexbox()
                        .style(style! { position: relative; border-radius: 999px; overflow: hidden; width: 100%; })
                        .height(Size::Px(6.))
                        .background(ink(0.12))
                        .children(
                            flexbox()
                                .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; border-radius: 999px; })
                                .width(computed(move |_| Size::Percent(fraction.get() * 100.)))
                                .background(ink(0.85)),
                        ),
                    icon_line("star", d("slot-rule-stable"), ink(0.6)),
                    icon_line("heart", d("slot-rule-loved"), ink(0.6)),
                ))
                .into_node(),
        );
    }
    parts.push(file_card);
    if is_new {
        parts.push(field(name, t("chart_info", "chart-name"), TextInputKind::Text));
        parts.push(
            flexbox()
                .style(style! { flex-direction: row; flex-shrink: 0; })
                .gap(Size::Px(7.))
                .children((
                    flexbox()
                        .style(style! { flex: 1; min-width: 0px; flex-direction: column; })
                        .children(field(composer, t("chart_info", "composer"), TextInputKind::Text)),
                    flexbox()
                        .style(style! { flex: 1; min-width: 0px; flex-direction: column; })
                        .children(field(level, t("chart_info", "level-displayed"), TextInputKind::Text)),
                ))
                .into_node(),
        );
    } else {
        parts.push(
            super::super::widgets::text_area(changes, d("upload-changes"), 3, Some(500)),
        );
        parts.push(icon_line("studio-alert", d("upload-ldb-reset"), solid(amber(), 1.)));
    }
    // Phira's rules, the ones an upload fails on.
    parts.push(
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; })
            .gap(Size::Px(6.))
            .children((
                caption(t("song", "upload-rules")),
                icon_line("user-check", d("rule-own"), ink(0.75)),
                icon_line("music", d("rule-copyright"), ink(0.75)),
                icon_line("studio-wave", d("rule-offset"), ink(0.75)),
                icon_line("studio-copy", d("rule-duplicate"), ink(0.75)),
            ))
            .into_node(),
    );
    // The upload's progress while it runs.
    let fill = computed(move |_| if busy.get() { cubic_out(progress(started.get(), 1.2)) } else { 0. });
    parts.push(
        presence(busy, move || {
            flexbox()
                .style(style! { position: relative; border-radius: 999px; overflow: hidden; width: 100%; })
                .height(Size::Px(4.))
                .background(ink(0.12))
                .children(
                    flexbox()
                        .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; border-radius: 999px; })
                        .width(fill.map(|f| Size::Percent(f * 100.)))
                        .background(ink(0.85)),
                )
        })
        .collapse(true)
        .animation(PresenceAnimation::fade())
        .into_node(),
    );
    parts.push(primary(t("song", "edit-upload"), ready, *busy, move || {
        started.set(super::super::now());
        busy.set(true);
        animate_for(1.3);
    }));
    flexbox().style(style! { flex-direction: column; }).gap(Size::Px(12.)).children(parts).into_node()
}
