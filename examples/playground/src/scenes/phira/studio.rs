//! Studio, the creator center (phira-web's My Charts): your charts with
//! their review state, plays, and rating, and for the chosen one its
//! history on a timeline: uploaded versions and how each review vote went,
//! with the reviewers' comments.
//!
//! Signed in, the charts are yours (`/me/charts`, `/chart/{id}/versions`,
//! and `/chart/{id}/stabilize-status`). Signed out, sample charts show the
//! same screen.
use super::data::{self, ApiChart, Chart, MyChart, Page as ApiPage, Stability, Version, local_charts};
use super::net::{self, Load};
use super::widgets::{card, caption, cover, fade_scroll, icon, notice, panel, skeleton, stat};
use super::i18n::{d, t};
use super::{Page, black, block, bold, label, u, white};
use super::super::super::icons::ico;
use mue_components::{system::Palette, *};
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

/// A chart on the list: what Studio shows of it.
#[derive(Clone, PartialEq)]
struct Entry {
    chart: Rc<Chart>,
    review: Rc<str>,
    deny_reason: Option<Rc<str>>,
    plays: u64,
    hidden: bool,
    sample: bool,
}

/// A review state's name and color.
fn review(state: &str) -> (Prop<Rc<str>>, Palette) {
    match state {
        "awaiting_first_review" => (d("state-in-review"), Palette::Yellow),
        "awaiting_collaborators" => (d("state-coauthors"), Palette::Purple),
        "has_pending_edit" => (d("state-edit-review"), Palette::Blue),
        "rejected_edit" => (d("state-edit-rejected"), Palette::Red),
        _ => (d("state-published"), Palette::Green),
    }
}

fn pill(text: Prop<Rc<str>>, palette: Palette) -> Node {
    let color = palette.shade(300);
    flexbox()
        .style(style! { align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(u(0.012), Size::Px(0.))}; })
        .height(u(0.034))
        .background(Brush::Solid(Color { a: 0.18, ..color }))
        .children(bold(text, 0.34).color(Brush::Solid(color)).line_height(u(0.034)))
        .into_node()
}

/// Sample charts for signed-out visitors.
fn samples() -> Rc<[Entry]> {
    let states = ["published", "awaiting_first_review", "has_pending_edit", "rejected_edit", "published", "awaiting_collaborators"];
    local_charts()
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, chart)| Entry {
            chart: chart.clone(),
            review: states[i].into(),
            deny_reason: (states[i] == "rejected_edit").then(|| Rc::from("The offset drifts after the bridge.")),
            plays: (data::noise(i as u32 * 17) * 20_000.) as u64,
            hidden: false,
            sample: true,
        })
        .collect()
}

/// Your charts, with their illustrations from a multi-get.
fn mine() -> Signal<Load<Rc<[Entry]>>> {
    let state = signal(Load::Loading);
    net::get("/me/charts?pageNum=50", move |result: Result<ApiPage<MyChart>, String>| {
        let mine = match result {
            Ok(page) => page.results,
            Err(error) => {
                let _ = state.try_set(Load::Failed(error.into()));
                return;
            }
        };
        let ids = mine.iter().map(|c| c.id).collect::<Vec<_>>();
        data::charts_by_id(ids, move |_| {
            let entries: Rc<[Entry]> = mine
                .iter()
                .map(|c| {
                    let chart = data::known_chart(c.id).unwrap_or_else(|| {
                        Rc::new(Chart::from_api(&ApiChart {
                            id: c.id,
                            name: c.name.clone(),
                            level: c.level.clone(),
                            difficulty: c.difficulty,
                            charter: c.charter.clone(),
                            composer: c.composer.clone(),
                            illustrator: c.illustrator.clone(),
                            description: None,
                            ranked: c.ranked,
                            reviewed: c.review_state == "published",
                            stable: c.stable,
                            illustration: String::new(),
                            uploader: 0,
                            tags: Vec::new(),
                            rating: c.rating,
                            rating_count: Some(c.rating_count),
                            updated: c.updated.clone(),
                        }))
                    });
                    Entry {
                        chart,
                        review: c.review_state.as_str().into(),
                        deny_reason: c.deny_reason.as_deref().map(Rc::from),
                        plays: c.play_count,
                        hidden: c.hidden,
                        sample: false,
                    }
                })
                .collect();
            let _ = state.try_set(Load::Ready(entries));
        });
    });
    state
}

fn row(entry: Entry, chosen: Signal<Option<i32>>) -> Node {
    let id = entry.chart.id;
    let on = chosen.map(move |c| c == Some(id));
    let (state, palette) = review(&entry.review);
    card()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {u(0.01)}; })
        .style(style! { gap: {u(0.016)}; padding: {(u(0.012), u(0.012))}; })
        .background(on.map(|on| if on { Brush::Solid(Color::new(1., 1., 1., 0.1)) } else { black(0.) }))
        .on_activate(move || chosen.set(Some(id)))
        .children((
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {u(0.006)}; })
                .width(u(0.13))
                .height(u(0.074))
                .children(cover(&entry.chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(u(0.006)).children((
                bold(entry.chart.name.clone(), 0.48).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.01)).children((
                    pill(state, palette),
                    label(Rc::<str>::from(format!("▶ {}", data::compact(entry.plays))), 0.34).color(white(0.55)),
                )),
            )),
        ))
        .into_node()
}

/// The history of a chart: versions and review votes, newest first.
fn history(entry: &Entry) -> Node {
    let line = |t: TimelineBuilder| t.palette(Palette::Gray).line_color(white(0.14)).style(style! { color: #ffffff; });
    if entry.sample {
        let chart = &entry.chart;
        let mut items = vec![timeline_item("Version 1 uploaded").description("2026-09-02").indicator(ico("upload"))];
        match &*entry.review {
            "awaiting_first_review" => items.push(timeline_item("Waiting for reviewers").description("2 of 3 votes needed").indicator(ico("clock")).palette(Palette::Yellow)),
            "rejected_edit" | "has_pending_edit" => {
                items.push(timeline_item("Approved by tamsin").description("2026-09-05").indicator(ico("check")).palette(Palette::Green));
                items.push(timeline_item("Published").description("2026-09-06").indicator(ico("star")).palette(Palette::Green));
                items.push(timeline_item("Version 2 uploaded").description("2026-10-11").indicator(ico("upload")));
                if &*entry.review == "rejected_edit" {
                    items.push(
                        timeline_item("Changes requested by q.e.d.")
                            .description("2026-10-14")
                            .indicator(ico("close"))
                            .palette(Palette::Red)
                            .body(label(entry.deny_reason.clone().unwrap_or_default(), 0.42).text_wrap(true).color(white(0.8))),
                    );
                } else {
                    items.push(timeline_item("Edit in review").description("1 of 3 votes").indicator(ico("clock")).palette(Palette::Blue));
                }
            }
            "awaiting_collaborators" => items.push(timeline_item("Waiting for co-authors").description(Rc::<str>::from(format!("{} has not confirmed", chart.charter))).indicator(ico("user-plus")).palette(Palette::Purple)),
            _ => {
                items.push(timeline_item("Approved by fennel").description("2026-09-03").indicator(ico("check")).palette(Palette::Green));
                items.push(timeline_item("Approved by gale").description("2026-09-04").indicator(ico("check")).palette(Palette::Green));
                items.push(timeline_item("Published").description("2026-09-04").indicator(ico("star")).palette(Palette::Green));
            }
        }
        items.reverse();
        return line(timeline()).items(items).into_node();
    }
    let id = entry.chart.id;
    let versions = net::fetch::<Vec<Version>>(&format!("/chart/{id}/versions"));
    let votes = net::fetch::<Stability>(&format!("/chart/{id}/stabilize-status"));
    flexbox()
        .style(style! { flex-direction: column; })
        .children(keyed(computed(move |_| (versions.get_clone(), votes.get_clone())), move |(versions, votes)| {
            if matches!(versions, Load::Loading) || matches!(votes, Load::Loading) {
                return flexbox()
                    .style(style! { flex-direction: column; })
                    .gap(u(0.02))
                    .children((skeleton(Some(0.5), 0.03), skeleton(Some(0.4), 0.03), skeleton(Some(0.45), 0.03)))
                    .into_node();
            }
            // (time, item) pairs, sorted newest first.
            let mut events: Vec<(String, TimelineItem)> = Vec::new();
            if let Load::Ready(versions) = versions {
                for (n, v) in versions.iter().enumerate() {
                    let (state, palette) = match v.status.as_str() {
                        "published" => ("published", Palette::Green),
                        "pending" => ("in review", Palette::Yellow),
                        "rejected" => ("rejected", Palette::Red),
                        "awaitingCollaborators" => ("waiting for co-authors", Palette::Purple),
                        "yanked" => ("withdrawn", Palette::Gray),
                        _ => ("replaced", Palette::Gray),
                    };
                    events.push((
                        v.created.clone(),
                        timeline_item(Rc::<str>::from(format!("Version {} {state}", n + 1)))
                            .description(data::day(&v.created))
                            .indicator(ico("upload"))
                            .palette(palette),
                    ));
                }
            }
            if let Load::Ready(votes) = votes {
                for vote in &votes.history {
                    let who = vote.reviewer_name.clone().unwrap_or_else(|| "a reviewer".into());
                    let (title, name, palette) = match vote.approve {
                        Some(true) => (format!("Approved by {who}"), "check", Palette::Green),
                        Some(false) => (format!("Changes requested by {who}"), "close", Palette::Red),
                        None => (format!("Comment from {who}"), "pencil", Palette::Gray),
                    };
                    let mut item = timeline_item(Rc::<str>::from(title)).description(data::day(&vote.time)).indicator(ico(name)).palette(palette);
                    if let Some(comment) = vote.comment.as_deref().filter(|c| !c.trim().is_empty()) {
                        item = item.body(label(comment.trim(), 0.42).text_wrap(true).color(white(0.8)));
                    }
                    events.push((vote.time.clone(), item));
                }
            }
            if events.is_empty() {
                return notice("clock", t("common", "list-empty"));
            }
            events.sort_by(|a, b| b.0.cmp(&a.0));
            line(timeline()).items(events.into_iter().map(|(_, item)| item)).into_node()
        }))
        .into_node()
}

fn detail(entry: Entry) -> Node {
    let chart = entry.chart.clone();
    let (state, palette) = review(&entry.review);
    let mut sections: Vec<Node> = vec![
        flexbox()
            .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {u(0.01)}; })
            .height(u(0.24))
            .children((
                cover(&chart, true),
                flexbox().style(style! { position: absolute; inset: 0px; background: {black(0.45)}; }),
                flexbox()
                    .style(style! { position: absolute; flex-direction: column; })
                    .style(style! { left: {u(0.024)}; bottom: {u(0.02)}; right: {u(0.024)}; gap: {u(0.008)}; })
                    .children((
                        flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.01)).children((
                            pill(state, palette),
                            super::widgets::level_pill(&chart, 0.36, true),
                        )),
                        bold(chart.name.clone(), 0.8).style(style! { text-overflow: ellipsis; }),
                    )),
            ))
            .into_node(),
        flexbox()
            .style(style! { flex-direction: row; flex-shrink: 0; })
            .gap(u(0.05))
            .children((
                stat(d("plays"), data::compact(entry.plays), 0.55),
                stat(t("song", "info-rating"), Rc::<str>::from(chart.rating.map_or("–".to_string(), |r| format!("{r:.2}"))), 0.55),
                stat(d("votes"), Rc::<str>::from(chart.votes.to_string()), 0.55),
                stat(d("updated"), chart.updated.clone(), 0.55),
            ))
            .into_node(),
    ];
    if entry.hidden {
        sections.push(
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(u(0.01))
                .children((icon("close", 0.026, white(0.6)), label(d("hidden"), 0.42).color(white(0.65))))
                .into_node(),
        );
    }
    sections.push(caption(d("history")).into_node());
    sections.push(history(&entry));
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; }).gap(u(0.024)).children(sections))
        .into_node()
}

fn screen(entries: Rc<[Entry]>, signed_in: bool) -> Node {
    let chosen = signal(entries.first().map(|e| e.chart.id));
    let list = entries.iter().map(|e| row(e.clone(), chosen)).collect::<Vec<_>>();
    let all = entries.clone();
    let shown = keyed(chosen, move |id| match id.and_then(|id| all.iter().find(|e| e.chart.id == id)) {
        Some(entry) => detail(entry.clone()),
        None => notice("upload", t("common", "list-empty")),
    });
    let header: Node = if signed_in {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .children((caption(Rc::<str>::from(format!("{}", entries.len()))).style(style! { flex: 1; }),))
            .into_node()
    } else {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(u(0.012))
            .children((
                caption(d("sample-charts")).style(style! { flex: 1; }),
                card()
                    .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                    .style(style! { gap: {u(0.008)}; padding: {(u(0.018), Size::Px(0.))}; })
                    .height(u(0.055))
                    .background(white(1.))
                    .on_activate(super::login::open)
                    .children(label(t("login", "login"), 0.4).color(super::chosen_text())),
            ))
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(
                Page::Studio,
                0,
                panel()
                    .style(style! { position: absolute; })
                    .style(style! { left: {u(0.06)}; top: {u(0.16)}; bottom: {u(0.03)}; width: {u(0.78)}; padding: {(u(0.02), u(0.016))}; gap: {u(0.012)}; })
                    .children((
                        header,
                        fade_scroll()
                            .style(style! { flex: 1; min-height: 0px; width: 100%; })
                            .children(flexbox().style(style! { flex-direction: column; width: 100%; }).gap(u(0.006)).children(list)),
                    )),
            ),
            block(
                Page::Studio,
                1,
                panel()
                    .style(style! { position: absolute; })
                    .style(style! { left: {u(0.88)}; right: {u(0.06)}; top: {u(0.16)}; bottom: {u(0.03)}; padding: {(u(0.024), u(0.024))}; })
                    .children(shown),
            ),
        ))
        .into_node()
}

pub fn view() -> Node {
    let me = data::store().me;
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(me.map(|me| me.map(|m| m.id)), |id| match id {
            None => screen(samples(), false),
            Some(_) => {
                let charts = mine();
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                    .children(keyed(charts, |charts| match charts {
                        Load::Ready(entries) => screen(entries.clone(), true),
                        Load::Loading => flexbox()
                            .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                            .children(spinner().style(style! { color: #ffffff; }))
                            .into_node(),
                        Load::Failed(error) => flexbox()
                            .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                            .children(notice("refresh", error.clone()))
                            .into_node(),
                    }))
                    .into_node()
            }
        }))
        .into_node()
}
