//! Reporting a chart or a player, as phira-web's issue form: a category,
//! what happened (5 to 2000 characters), and a contact email. The demo
//! builds the request but does not send it.
use super::data::{Chart, User};
use super::i18n::{d, t};
use super::widgets::{avatar, caption, choice_chip, cover, icon, modal, primary};
use super::{bold, ink, label};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputKind,
    paint::{color::Color, shader::Brush},
    style::Styleable,
};
use std::rc::Rc;

/// What a report is about.
#[derive(Clone, PartialEq)]
pub enum Target {
    Chart(Rc<Chart>),
    User(Rc<User>),
}

/// phira-web's categories (its `IssueCategory`) for charts and for players:
/// message key in the demo namespace, and the API's name.
const CHART: [(&str, &str); 7] = [
    ("report-plagiarism", "plagiarism"),
    ("report-rights", "rightsInfringement"),
    ("report-sexual", "pornographic"),
    ("report-political", "political"),
    ("report-conflict", "provokingConflict"),
    ("report-illegal", "illegal"),
    ("report-other", "other"),
];
const PLAYER: [(&str, &str); 6] = [
    ("report-cheating", "cheatingOrDisruption"),
    ("report-harassment", "insultOrHarassment"),
    ("report-profile", "badValues"),
    ("report-sexual", "pornographic"),
    ("report-illegal", "illegal"),
    ("report-other", "other"),
];

mue::core::local! {
    static OPEN: Signal<Option<Target>> = Scope::null().run(|| signal(None));
}

fn state() -> Signal<Option<Target>> {
    OPEN.with(|o| *o)
}

pub fn open(target: Target) {
    state().set(Some(target));
}

/// Close the sheet; false when it was not open.
/// Whether the report sheet is open. Untracked.
pub fn is_open() -> bool {
    state().get_clone_untracked().is_some()
}

pub fn close() -> bool {
    if state().get_clone_untracked().is_none() {
        return false;
    }
    state().set(None);
    true
}

fn target_chip(target: &Target) -> Node {
    let (picture, name): (Node, Rc<str>) = match target {
        Target::Chart(chart) => (
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 56px; height: 31px; })
                .children(cover(chart, false))
                .into_node(),
            chart.name.clone(),
        ),
        Target::User(user) => (avatar(user.avatar.as_deref().map(Rc::from), 16.), user.name.as_str().into()),
    };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 7px; })
        .style(style! { gap: 8px; padding: 7px 8px; })
        .background(Brush::Solid(Color::new(0., 0., 0., 0.3)))
        .children((picture, bold(name, 22.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; })))
        .into_node()
}

fn sheet(target: Target) -> Node {
    let options: &'static [(&'static str, &'static str)] = match target {
        Target::Chart(_) => &CHART,
        Target::User(_) => &PLAYER,
    };
    let category = signal(None::<usize>);
    let story = signal(String::new());
    let email = signal(super::data::store().me.get_clone_untracked().and_then(|me| me.email.clone()).unwrap_or_default());
    let built = signal(None::<Rc<str>>);
    let length = story.map(|t| t.trim().chars().count());
    let ready = computed(move |_| category.get().is_some() && (5..=2000).contains(&length.get()) && email.get_clone().contains('@'));
    let (kind, id) = match &target {
        Target::Chart(chart) => ("Chart", chart.id),
        Target::User(user) => ("User", user.id),
    };
    let submit = move || {
        let Some(k) = category.get_untracked() else { return };
        let body = serde_json::json!({
            "category": options[k].1,
            "email": email.get_clone_untracked(),
            "target": { "type": kind, "id": id },
            "text": story.get_clone_untracked().trim(),
        });
        built.set(Some(serde_json::to_string_pretty(&body).unwrap_or_default().into()));
    };
    let form = {
        let target = target.clone();
        move || {
            let chips = options
                .iter()
                .enumerate()
                .map(|(k, (key, _))| {
                    let on = category.map(move |c| c == Some(k));
                    choice_chip(d(key), on, move || category.set(Some(k)))
                })
                .collect::<Vec<_>>();
            flexbox()
                .style(style! { flex-direction: column; gap: 11px; })
                .children((
                    target_chip(&target),
                    caption(d("report-reason")),
                    flexbox().style(style! { flex-direction: row; flex-wrap: wrap; gap: 6px; }).children(chips),
                    super::widgets::text_area(story, d("report-what"), 4, Some(2000)),
                    super::widgets::field_with(email, t("login", "email"), TextInputKind::Email, mue_macroquad::input::text_input::TextInputAction::Go, Some({
                        let submit = submit.clone();
                        Rc::new(move || {
                            if ready.get_untracked() {
                                submit();
                            }
                        })
                    })),
                    primary(d("report-submit"), ready, computed(|_| false), move || submit()),
                ))
                .into_node()
        }
    };
    let content = keyed(built, move |built| match built {
        None => form(),
        Some(body) => flexbox()
            .style(style! { flex-direction: column; gap: 11px; })
            .children((
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 7px; }).children((
                    icon("check", 19., Brush::Solid(Color::from_rgba(0x6B, 0xD6, 0x8A, 255))),
                    bold(d("report-ready"), 27.),
                )),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children((
                    icon("upload", 15., ink(0.55)),
                    label(d("not-sent"), 19.).color(ink(0.65)),
                )),
                flexbox()
                    .style(style! { border-radius: 7px; })
                    .style(style! { padding: 8px 10px; })
                    .background(Brush::Solid(Color::new(0., 0., 0., 0.35)))
                    .children(
                        text(body.clone())
                            .font_family(mue_macroquad::font::FamilyOwned::Monospace)
                            .font_size(12.)
                            .color(ink(0.8)),
                    ),
                primary(t("common", "confirm"), computed(|_| true), computed(|_| false), || {
                    close();
                }),
            ))
            .into_node(),
    });
    flexbox().style(style! { flex-direction: column; }).children(content).into_node()
}

pub fn view() -> Node {
    let open = state();
    // The last target stays while the sheet animates out.
    let shown = signal(None::<Target>);
    watch(*open, move |open| {
        if let Some(target) = open.get_clone() {
            shown.set(Some(target));
        }
    });
    let is_open = open.map(|o| o.is_some());
    modal(is_open, 560., "flag", d("report"), || {
        close();
    }, move || {
        flexbox()
            .style(style! { flex-direction: column; })
            .children(keyed(shown, |target| match target {
                Some(target) => sheet(target.clone()),
                None => flexbox().into_node(),
            }))
            .into_node()
    })
}
