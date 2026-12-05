//! The Reviewer and Board sides: phira-web's review queue and review card
//! in one screen. Reviewers (审核) get new charts and edits, filtered by
//! kind; the review board (评议) gets the stable requests, as a list across
//! the page in the library's row style, each opening its chart's song
//! screen (where the stable vote is cast). The queue is
//! sorted by wait or votes, with how long each has waited, the
//! votes so far, and what the automated checks found. For the chosen chart:
//! the checks (a stolen or duplicate file, the copyright lookup, blocked
//! words, the offset against the audio, and the info fields), each problem
//! to fix or ignore; the manual checklist; the votes with their comments;
//! and the decision, with rejection templates for what the checks found.
//! Approving needs the checklist done and every problem ignored; denying
//! needs a message.
//!
//! The queue is a sample (the real one needs a reviewer's account), built
//! on the demo charts, and votes are not sent.
use super::super::data::{Chart, local_charts};
use super::super::i18n::{d, now as text_now, t};
use super::super::widgets::{Picker, card, caption, cover, dropdown, fade_scroll, icon, level_pill, notice, panel, primary, split, stat};
use super::super::{bold, ink, label, on_accent, paper};
use super::super::super::super::icons::ico;
use super::super::{Page, block};
use super::{ArgValue, amber, chart_card, columns, green, icon_line, initial, pick, pill, pill_on, red, section, slides, solid, tabs, tf1, tf2, tf_live};
use mue_components::{system::Palette, *};
use super::super::timeline::{timeline, timeline_item};
use mue_core::prelude::*;
use mue_macroquad::{
    style::{Styleable, StyleableExt, px},
};
use std::rc::Rc;

/// What a queue item asks for.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    New,
    Edit,
    Stable,
}

impl Kind {
    /// The kind as a pill, tinted for the chart's art when `on_art`.
    fn pill(self, on_art: bool) -> Node {
        match self {
            Self::New => pill_on(d("kind-new"), Palette::Blue, on_art),
            Self::Edit => pill_on(d("kind-edit"), Palette::Purple, on_art),
            Self::Stable => pill_on(d("kind-stable"), Palette::Yellow, on_art),
        }
    }
}

/// How bad a check's finding is (phira-web's severity ladder, without
/// `info`).
#[derive(Clone, Copy, PartialEq)]
enum Level {
    Ok,
    Warning,
    Problem,
}

/// The automated checks.
#[derive(Clone, Copy, PartialEq)]
enum Check {
    Stolen,
    Duplicate,
    Copyright,
    Words,
    Offset,
    Info,
}

impl Check {
    const ALL: [Check; 6] = [Self::Stolen, Self::Duplicate, Self::Copyright, Self::Words, Self::Offset, Self::Info];

    fn icon(self) -> &'static str {
        match self {
            Self::Stolen => "shield",
            Self::Duplicate => "copy",
            Self::Copyright => "music",
            Self::Words => "ban",
            Self::Offset => "waveform",
            Self::Info => "file",
        }
    }

    fn name(self) -> Prop<Rc<str>> {
        d(match self {
            Self::Stolen => "check-stolen",
            Self::Duplicate => "check-duplicate",
            Self::Copyright => "check-copyright",
            Self::Words => "check-words",
            Self::Offset => "check-offset",
            Self::Info => "check-info",
        })
    }

    /// The rejection template's message.
    fn template(self) -> &'static str {
        match self {
            Self::Stolen => "tpl-stolen",
            Self::Duplicate => "tpl-duplicate",
            Self::Copyright => "tpl-copyright",
            Self::Words => "tpl-words",
            Self::Offset => "tpl-offset",
            Self::Info => "tpl-info",
        }
    }
}

/// A check's result: its level and what it found.
#[derive(Clone)]
struct Finding {
    check: Check,
    level: Level,
    detail: Prop<Rc<str>>,
}

/// A vote already cast.
#[derive(Clone)]
struct Cast {
    who: Rc<str>,
    approve: bool,
    comment: Option<Rc<str>>,
    day: Rc<str>,
}

/// A chart in the queue.
#[derive(Clone)]
struct Item {
    chart: Rc<Chart>,
    uploader: Rc<str>,
    kind: Kind,
    /// Days since it was submitted.
    waited: u32,
    findings: Rc<[Finding]>,
    votes: Rc<[Cast]>,
    /// Your vote and its message, once cast.
    mine: Signal<Option<(bool, Rc<str>)>>,
    /// Findings you ignored, by check.
    ignored: Signal<Vec<Check>>,
    /// The manual checklist.
    ticked: Signal<[bool; 4]>,
}

impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.chart.id == other.chart.id
    }
}

impl Item {
    fn problems(&self) -> usize {
        self.findings.iter().filter(|f| f.level == Level::Problem).count()
    }

    /// Problems not ignored. Tracked.
    fn open_problems(&self) -> usize {
        let ignored = self.ignored.get_clone();
        self.findings.iter().filter(|f| f.level == Level::Problem && !ignored.contains(&f.check)).count()
    }
}

fn finding(check: Check, level: Level, detail: Prop<Rc<str>>) -> Finding {
    Finding { check, level, detail }
}

fn cast(who: &str, approve: bool, comment: Option<&str>, day: &str) -> Cast {
    Cast { who: who.into(), approve, comment: comment.map(Rc::from), day: day.into() }
}

/// The sample queue, on the demo charts.
fn queue() -> Rc<[Item]> {
    let charts = local_charts();
    let chart = |id: i32| charts.iter().find(|c| c.id == id).cloned().unwrap_or_else(|| charts[0].clone());
    let clean = |check: Check| finding(check, Level::Ok, d("found-nothing"));
    let offset_ok = || finding(Check::Offset, Level::Ok, d("offset-aligned"));
    let all_clean = |overrides: Vec<Finding>| -> Rc<[Finding]> {
        Check::ALL
            .iter()
            .map(|&check| overrides.iter().find(|f| f.check == check).cloned().unwrap_or_else(|| if check == Check::Offset { offset_ok() } else { clean(check) }))
            .collect()
    };
    let item = |id: i32, uploader: &str, kind: Kind, waited: u32, findings: Rc<[Finding]>, votes: Vec<Cast>| Item {
        chart: chart(id),
        uploader: uploader.into(),
        kind,
        waited,
        findings,
        votes: votes.into(),
        mine: signal(None),
        ignored: signal(Vec::new()),
        ticked: signal([false; 4]),
    };
    let same_file = |id: i64, who: &str| tf2("found-same-file", ("id", id.into()), ("who", ArgValue::from(who)));
    Rc::from([
        item(
            -15,
            "pixelmoth",
            Kind::New,
            9,
            all_clean(vec![finding(Check::Stolen, Level::Problem, same_file(18342, "kiri"))]),
            vec![cast("tamsin", false, Some("Same file as kiri's chart from last year."), "2026-11-27")],
        ),
        item(-8, "lumen", Kind::Edit, 6, all_clean(vec![finding(Check::Offset, Level::Warning, tf1("found-offset", "ms", 38))]), vec![cast("fennel", true, None, "2026-11-29")]),
        item(
            -14,
            "ume",
            Kind::Stable,
            12,
            all_clean(vec![]),
            vec![cast("gale", true, Some("Clean patterns, fair difficulty."), "2026-11-23"), cast("q.e.d.", true, None, "2026-11-26")],
        ),
        item(-19, "hexa", Kind::New, 4, all_clean(vec![finding(Check::Copyright, Level::Problem, tf1("found-restricted", "track", "Polar Courier"))]), vec![]),
        item(
            -13,
            "ribbon",
            Kind::New,
            3,
            all_clean(vec![
                finding(Check::Words, Level::Problem, tf1("found-in-fields", "fields", "name")),
                finding(Check::Info, Level::Warning, d("found-composer-uk")),
            ]),
            vec![],
        ),
        item(
            -17,
            "celeste",
            Kind::Stable,
            15,
            all_clean(vec![]),
            vec![
                cast("tamsin", true, None, "2026-11-19"),
                cast("gale", false, Some("The last section is far denser than the rest."), "2026-11-21"),
                cast("fennel", true, Some("Dense, but readable."), "2026-11-24"),
            ],
        ),
        item(-11, "field", Kind::Edit, 1, all_clean(vec![finding(Check::Duplicate, Level::Problem, tf1("found-own-file", "id", 20931))]), vec![]),
        item(-20, "velvet", Kind::New, 0, all_clean(vec![]), vec![]),
    ])
}

/// A small round dot per vote: green approvals, red denials; yours fades
/// in once cast.
fn vote_dots(item: &Item) -> Node {
    let mine = item.mine;
    let fixed: Vec<Node> = item
        .votes
        .iter()
        .map(|v| {
            let color = solid(if v.approve { green() } else { red() }, 1.);
            flexbox().style(style! { border-radius: 999px; flex-shrink: 0; width: 7px; height: 7px; }).background(color).into_node()
        })
        .collect();
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 2px; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 2px; }).children(fixed),
            presence(mine.map(|m| m.is_some()), move || {
                let approve = mine.get_clone_untracked().is_some_and(|m| m.0);
                flexbox()
                    .style(style! { border-radius: 999px; flex-shrink: 0; width: 7px; height: 7px; })
                    .background(solid(if approve { green() } else { red() }, 1.))
            })
            .animation(PresenceAnimation::fade().scale(0.4)),
        ))
        .into_node()
}

fn level_icon(level: Level, side: f32) -> Node {
    match level {
        Level::Ok => icon("check", side, solid(green(), 1.)),
        Level::Warning => icon("alert", side, solid(amber(), 1.)),
        Level::Problem => icon("alert", side, solid(red(), 1.)),
    }
}

fn row(item: Item, pick: Picker) -> Node {
    let id = item.chart.id;
    let chart = item.chart.clone();
    let problems = item.problems();
    let warnings = item.findings.iter().filter(|f| f.level == Level::Warning).count();
    let flag: Node = if problems > 0 {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 2px; })
            .children((level_icon(Level::Problem, 12.), label(Rc::<str>::from(problems.to_string()), 16.).color(solid(red(), 1.))))
            .into_node()
    } else if warnings > 0 {
        level_icon(Level::Warning, 12.)
    } else {
        level_icon(Level::Ok, 12.)
    };
    let voted = item.mine.map(|m| m.is_some());
    pick.row(id, (
        flexbox()
            .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 73px; height: 41px; })
            .children(cover(&chart, false)),
        flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 3px; }).children((
            bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children((
                item.kind.pill(false),
                label(item.uploader.clone(), 16.).color(ink(0.55)).style(style! { text-overflow: ellipsis; flex-shrink: 1; min-width: 0px; }),
                presence(voted, || pill(d("voted"), Palette::Gray)).animation(PresenceAnimation::fade()),
            )),
        )),
        flexbox().style(style! { flex-direction: column; align-items: flex-end; flex-shrink: 0; gap: 4px; }).children((
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children((
                flag,
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 2px; }).children((
                    icon("clock", 11., ink(0.5)),
                    label(waited(item.waited), 16.).color(ink(0.6)),
                )),
            )),
            vote_dots(&item),
        )),
    ))
    .style(style! { flex-direction: row; align-items: center; })
    .style(style! { gap: 9px; padding: 7px 7px; })
    .into_node()
}

/// A stable request on the Board, as the library's list shows a chart:
/// the cover small, the name over the level and credits, then the votes
/// so far and the wait. Tapping it grows it into the chart's song screen,
/// where the vote is cast.
fn board_row(item: Item) -> Node {
    let chart = item.chart.clone();
    let handle = mue_macroquad::node::NodeHandle::new();
    let open_chart = chart.clone();
    let credit = |text: Rc<str>| label(text, 16.).color(ink(0.55)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; });
    card()
        .node_handle(handle)
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: 7px; })
        .style(style! { gap: 9px; padding: 0px 11px 0px 5px; height: {super::super::library::ROW_H}; })
        .background(ink(0.05))
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::super::song::open(open_chart.clone(), rect);
            }
        })
        .children((
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 71px; height: 40px; })
                .children(cover(&chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 3px; }).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; min-width: 0px; gap: 7px; }).children((
                    level_pill(&chart, 14., false),
                    credit(chart.composer.clone()),
                    credit(Rc::from(format!("by {}", item.uploader))),
                )),
            )),
            vote_dots(&item),
            flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 3px; width: 50px; justify-content: flex-end; }).children((
                icon("clock", 13., ink(0.5)),
                label(waited(item.waited), 16.).color(ink(0.65)),
            )),
        ))
        .into_node()
}

/// "3d", or "today".
fn waited(days: u32) -> Prop<Rc<str>> {
    if days == 0 { d("today") } else { tf1("days-short", "n", days as i64) }
}

/// The automated checks: what they found, each problem with a toggle to
/// ignore it, then the clean ones in a row.
fn checks(item: &Item) -> Node {
    let ignored = item.ignored;
    let rows = item
        .findings
        .iter()
        .filter(|f| f.level != Level::Ok)
        .map(|f| {
            let check = f.check;
            let is_ignored = ignored.map(move |list| list.contains(&check));
            let problem = f.level == Level::Problem;
            let toggle: Node = if problem {
                card()
                    .style(style! { align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
                    .style(style! { padding: 0px 8px; height: 25px; })
                    .background(is_ignored.map(|on| if on { ink(0.9) } else { ink(0.08) }))
                    .on_activate(move || {
                        ignored.update(|list| {
                            if let Some(i) = list.iter().position(|c| *c == check) {
                                list.remove(i);
                            } else {
                                list.push(check);
                            }
                        })
                    })
                    .children(label(d("ignore"), 16.).color(is_ignored.map(|on| if on { on_accent() } else { ink(0.85) })))
                    .into_node()
            } else {
                flexbox().into_node()
            };
            let color = if problem { red() } else { amber() };
            flexbox()
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: 7px; transition: 200ms ease-out; })
                .style(style! { gap: 8px; padding: 9px 8px; })
                .background(solid(color, 0.12))
                .opacity(is_ignored.map(|on| if on { 0.5 } else { 1. }))
                .children((
                    level_icon(f.level, 17.),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 1px; }).children((
                        label(check.name(), 19.),
                        label(f.detail.clone(), 16.).color(solid(color, 1.)).text_wrap(true),
                    )),
                    toggle,
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let clean = item
        .findings
        .iter()
        .filter(|f| f.level == Level::Ok)
        .map(|f| {
            flexbox()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
                .style(style! { gap: 4px; padding: 0px 8px; height: 27px; })
                .background(ink(0.05))
                .children((icon(f.check.icon(), 12., ink(0.6)), label(f.check.name(), 16.).color(ink(0.75)), icon("check", 12., solid(green(), 1.))))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; gap: 4px; })
        .children((
            flexbox().style(style! { flex-direction: column; width: 100%; gap: 4px; }).children(rows),
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: 4px; }).children(clean),
        ))
        .into_node()
}

/// The manual checklist: what the checks cannot tell.
fn checklist(item: &Item) -> Node {
    let ticked = item.ticked;
    let rows = ["cl-sync", "cl-art", "cl-full", "cl-file"]
        .into_iter()
        .enumerate()
        .map(|(i, key)| {
            let on = ticked.map(move |t| t[i]);
            card()
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: 7px; })
                .style(style! { gap: 8px; padding: 8px 7px; })
                .on_activate(move || ticked.update(|t| t[i] = !t[i]))
                .children((
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; border-radius: 4px; flex-shrink: 0; transition: 160ms ease-out; width: 20px; height: 20px; })
                        .background(on.map(|on| if on { ink(1.) } else { ink(0.) }))
                        .outline(px(2.), on.map(|on| if on { ink(1.) } else { ink(0.35) }), px(-2.))
                        .children(icon("check", 15., on.map(|on| if on { on_accent() } else { ink(0.) }))),
                    label(d(key), 19.).color(on.map(|on| if on { ink(0.95) } else { ink(0.75) })).text_wrap(true).style(style! { flex: 1; min-width: 0px; }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox().style(style! { flex-direction: column; width: 100%; flex-shrink: 0; gap: 1px; }).children(rows).into_node()
}

/// The votes so far, yours on top once cast.
fn votes(item: &Item) -> Node {
    let line = || timeline().palette(Palette::Gray).line_color(ink(0.14)).style(style! { color: #ffffff; });
    let entry = |vote: &Cast| {
        let (key, name, palette) = if vote.approve { ("tl-approved", "check", Palette::Green) } else { ("tl-denied", "close", Palette::Red) };
        let mut item = timeline_item(tf1(key, "who", vote.who.clone())).description(vote.day.clone()).indicator(ico(name)).palette(palette);
        if let Some(comment) = &vote.comment {
            item = item.body(label(comment.clone(), 19.).text_wrap(true).color(ink(0.8)));
        }
        item
    };
    let mine = item.mine;
    let yours = presence(mine.map(|m| m.is_some()), move || {
        let (approve, comment) = mine.get_clone_untracked().unwrap_or((true, Rc::from("")));
        let comment = (!comment.trim().is_empty()).then_some(comment);
        let vote = Cast { who: text_now("demo", "review-you"), approve, comment, day: super::super::data::today().into() };
        line().item(entry(&vote))
    })
    .collapse(true)
    .animation(PresenceAnimation::fade())
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.3));
    let others: Node = if item.votes.is_empty() {
        presence(mine.map(|m| m.is_none()), || icon_line("clock", d("no-votes"), ink(0.55))).collapse(true).animation(PresenceAnimation::fade()).into_node()
    } else {
        line().items(item.votes.iter().rev().map(entry)).into_node()
    };
    flexbox().style(style! { flex-direction: column; width: 100%; flex-shrink: 0; }).children((yours, others)).into_node()
}

fn form(item: &Item, cast_count: Signal<(u32, u32)>) -> Node {
    // Problems turn the default to Deny.
    let choice = signal(if item.problems() > 0 { 1_usize } else { 0 });
    let comment = signal(String::new());
    let it = item.clone();
    let blocked_by_checks = computed(move |_| it.open_problems());
    let ticked = item.ticked;
    let checklist_done = computed(move |_| ticked.get().iter().all(|t| *t));
    let ready = computed(move |_| if choice.get() == 0 { checklist_done.get() && blocked_by_checks.get() == 0 } else { !comment.get_clone().trim().is_empty() });
    // Templates, the ones for what the checks found first.
    let mut ordered: Vec<(Check, bool)> = Check::ALL
        .iter()
        .map(|&c| (c, item.findings.iter().any(|f| f.check == c && f.level != Level::Ok)))
        .collect();
    ordered.sort_by_key(|(_, found)| !found);
    let templates = presence(choice.map(|c| c == 1), move || {
        let chips = ordered
            .iter()
            .map(|&(check, found)| {
                let mut row: Vec<Node> = Vec::new();
                if found {
                    row.push(flexbox().style(style! { border-radius: 999px; flex-shrink: 0; width: 7px; height: 7px; }).background(solid(red(), 1.)).into_node());
                }
                row.push(label(check.name(), 16.).color(ink(0.85)).into_node());
                card()
                    .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
                    .style(style! { gap: 4px; padding: 0px 9px; height: 28px; })
                    .background(ink(0.08))
                    .on_activate(move || {
                        let body = text_now("demo", check.template());
                        comment.update(|c| {
                            if !c.trim().is_empty() {
                                c.push('\n');
                            }
                            c.push_str(&body);
                        });
                    })
                    .children(row)
                    .into_node()
            })
            .collect::<Vec<_>>();
        flexbox()
            .style(style! { flex-direction: column; width: 100%; gap: 6px; })
            .children((caption(d("templates")), flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: 4px; }).children(chips)))
    })
    .collapse(true)
    .animation(PresenceAnimation::fade())
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24));
    // What stands in the way of approving.
    let open_checklist = computed(move |_| choice.get() == 0 && !checklist_done.get());
    let open_findings = computed(move |_| choice.get() == 0 && blocked_by_checks.get() > 0);
    let blockers = flexbox().style(style! { flex-direction: column; width: 100%; }).children((
        presence(open_checklist, || icon_line("alert", d("finish-checklist"), solid(amber(), 1.))).collapse(true).animation(PresenceAnimation::fade()),
        presence(open_findings, move || icon_line("alert", tf_live("findings-open", "n", move || blocked_by_checks.get() as i64), solid(amber(), 1.)))
            .collapse(true)
            .animation(PresenceAnimation::fade()),
    ));
    let mine = item.mine;
    let submit = move || {
        let approve = choice.get_untracked() == 0;
        mine.set(Some((approve, comment.get_clone_untracked().trim().into())));
        cast_count.update(|(all, approved)| {
            *all += 1;
            if approve {
                *approved += 1;
            }
        });
        super::super::note(format!("{} · {}", text_now("demo", if approve { "voted-approve" } else { "voted-deny" }), text_now("demo", "not-sent")));
    };
    let label_text = pick(vec![d("vote-approve"), d("vote-deny")], move || choice.get());
    flexbox()
        .style(style! { flex-direction: column; width: 100%; gap: 9px; })
        .children((
            flexbox().style(style! { flex-direction: row; }).children(super::super::widgets::segmented(vec![(t("song", "review-approve"), 0), (t("song", "review-deny"), 1)], choice, 19.)),
            templates,
            super::super::widgets::text_area(comment, d("review-message"), 3, Some(1000)),
            blockers,
            primary(label_text, ready, computed(|_| false), submit),
        ))
        .into_node()
}

fn detail(item: Item, cast_count: Signal<(u32, u32)>) -> Node {
    let chart = item.chart.clone();
    // The card: kind and level, then the name over who sent it and how
    // long it has waited.
    let header = chart_card(
        &chart,
        flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children((item.kind.pill(true), level_pill(&chart, 16., true))).into_node(),
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 6px; })
            .children((
                initial(&item.uploader, 8.),
                label(item.uploader.clone(), 19.).color(paper(1.)).style(style! { flex-shrink: 0; }),
                label(chart.composer.clone(), 19.).color(paper(0.6)).style(style! { text-overflow: ellipsis; min-width: 0px; flex-shrink: 1; }),
                flexbox().style(style! { flex: 1; }),
                icon("clock", 13., paper(0.7)),
                label(waited(item.waited), 19.).color(paper(0.8)).style(style! { flex-shrink: 0; }),
            ))
            .into_node(),
    );
    // The card across the pane; what to look at on the left, what others
    // said and your say on the right.
    columns(
        header,
        vec![section(caption(d("checks")), checks(&item)), section(caption(d("checklist")), checklist(&item))],
        vec![
            section(caption(d("review-votes")), votes(&item)),
            section(caption(d("decision")), flexbox().style(style! { position: relative; width: 100%; flex-shrink: 0; }).children(decision_flow(&item, cast_count))),
        ],
    )
}

/// The decision in the flow of the list: the form until you vote, then
/// what you voted, sliding across.
fn decision_flow(item: &Item, cast_count: Signal<(u32, u32)>) -> Node {
    let mine = item.mine;
    let voted = signal(usize::from(mine.get_clone_untracked().is_some()));
    watch(*mine, move |mine| voted.set(usize::from(mine.get_clone().is_some())));
    let item = item.clone();
    slides(voted, 2, true, move |i| {
        if i == 0 {
            form(&item, cast_count)
        } else {
            let item = item.clone();
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .children(keyed(item.mine, |mine| match mine {
                    Some((approve, comment)) => {
                        let mut lines = vec![icon_line(
                            if *approve { "check" } else { "close" },
                            d(if *approve { "voted-approve" } else { "voted-deny" }),
                            solid(if *approve { green() } else { red() }, 1.),
                        )];
                        if !comment.trim().is_empty() {
                            lines.push(label(comment.clone(), 19.).text_wrap(true).color(ink(0.75)).into_node());
                        }
                        flexbox()
                            .style(style! { flex-direction: column; border-radius: 7px; width: 100%; })
                            .style(style! { gap: 7px; padding: 10px 10px; })
                            .background(ink(0.05))
                            .children(lines)
                            .into_node()
                    }
                    None => flexbox().into_node(),
                }))
                .into_node()
        }
    })
}

/// How the queue is sorted.
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Oldest,
    Newest,
    FewestVotes,
}

impl Sort {
    const ALL: [Sort; 3] = [Self::Oldest, Self::Newest, Self::FewestVotes];

    fn name(self) -> Prop<Rc<str>> {
        d(match self {
            Self::Oldest => "sort-oldest",
            Self::Newest => "sort-newest",
            Self::FewestVotes => "sort-votes",
        })
    }
}

fn sort_menu(sort: Signal<Sort>) -> Node {
    let open = signal(false);
    let trigger = card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: 4px; padding: 0px 9px; height: 28px; })
        .background(ink(0.08))
        .children((
            icon("sort", 12., ink(0.8)),
            label(pick(Sort::ALL.iter().map(|s| s.name()).collect(), move || Sort::ALL.iter().position(|s| *s == sort.get()).unwrap_or(0)), 17.).color(ink(0.9)),
            icon("chevron-down", 12., ink(0.6)),
        ));
    dropdown(trigger, open, 224., move || {
        flexbox()
            .style(style! { flex-direction: column; })
            .style(style! { padding: 6px; })
            .children(
                Sort::ALL
                    .iter()
                    .map(|&option| {
                        let on = sort.map(move |s| s == option);
                        card()
                            .style(style! { flex-direction: row; align-items: center; border-radius: 7px; })
                            .style(style! { gap: 7px; padding: 0px 9px; height: 39px; })
                            .on_activate(move || {
                                sort.set(option);
                                open.set(false);
                            })
                            .children((
                                label(option.name(), 19.).style(style! { flex: 1; }),
                                icon("check", 15., on.map(|on| if on { ink(1.) } else { ink(0.) })),
                            ))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            )
            .into_node()
    })
}

/// The review queue (审核: new charts and edits) or, with `board`, the
/// review board's (评议: stable requests).
pub fn view(board: bool) -> Node {
    let items: Rc<[Item]> = queue().iter().filter(|i| (i.kind == Kind::Stable) == board).cloned().collect();
    // The one waiting longest first.
    let pick = Picker::new(items.iter().max_by_key(|i| i.waited).map(|i| i.chart.id));
    let filter = signal(0_usize);
    let sort = signal(Sort::Oldest);
    // This month's votes before the session, and the session's.
    let cast_count = signal((0_u32, 0_u32));
    let all = items.clone();
    let shown = computed(move |_| {
        let f = filter.get();
        let mut list: Vec<Item> = all
            .iter()
            .filter(|i| match f {
                1 => i.kind == Kind::New,
                2 => i.kind == Kind::Edit,
                _ => true,
            })
            .cloned()
            .collect();
        match sort.get() {
            Sort::Oldest => list.sort_by_key(|i| std::cmp::Reverse(i.waited)),
            Sort::Newest => list.sort_by_key(|i| i.waited),
            Sort::FewestVotes => list.sort_by_key(|i| (i.votes.len(), std::cmp::Reverse(i.waited))),
        }
        list.into_iter().collect::<Rc<[Item]>>()
    });
    let list = transition_group(shown, |i: &Item| i.chart.id, move |i| if board { board_row(i.clone()) } else { row(i.clone(), pick) })
        .animation(PresenceAnimation::fade().slide(0., 8.))
        .animate_height(true)
        .style(style! { flex-direction: column; width: 100%; gap: {if board { 6. } else { 3. }}; });
    // The numbers: your votes, the wait, how often you approve.
    let all = items.clone();
    let numbers = computed(move |_| {
        let pending: Vec<&Item> = all.iter().filter(|i| i.mine.get_clone().is_none()).collect();
        let wait = if pending.is_empty() { 0. } else { pending.iter().map(|i| i.waited as f32).sum::<f32>() / pending.len() as f32 };
        let (cast, approved) = cast_count.get();
        let (cast, approved) = (23 + cast, 17 + approved);
        (cast, wait, approved as f32 / cast as f32)
    });
    let stats = flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; gap: 25px; })
        .children((
            stat(d("my-votes"), numbers.map(|n| Rc::<str>::from(n.0.to_string())), 22.),
            stat(d("avg-wait"), tf_live("days-short", "n", move || numbers.get().1.round() as i64), 22.),
            stat(d("approval-rate"), numbers.map(|n| Rc::<str>::from(format!("{:.0}%", n.2 * 100.))), 22.),
        ))
        .into_node();
    let list_panel = panel().style(style! { padding: 9px 11px; gap: 9px; }).children((
        // Aligned with the rows' content below.
        flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).style(style! { gap: 11px; padding: 7px 0px; }).children((
            // The panel's actions lead it.
            flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 7px; }).children(sort_menu(sort)),
            stats,
            if board { flexbox().into_node() } else { tabs(filter, vec![d("filter-all"), d("kind-new"), d("kind-edit")]) },
        )),
        fade_scroll()
            .style(style! { flex: 1; min-height: 0px; width: 100%; })
            .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(list)),
    ));
    // The Board's queue is a list across the page: each request opens its
    // chart.
    if board {
        return block(Page::Studio, 1, list_panel.style(style! { position: absolute; left: 34px; right: 34px; top: 84px; bottom: 17px; }));
    }
    let all = items.clone();
    let shown_detail = pick.page(move |id| match id.and_then(|id| all.iter().find(|i| i.chart.id == id).cloned()) {
        Some(item) => detail(item, cast_count),
        None => notice("inbox", t("common", "list-empty")),
    });
    split(Page::Studio, 1, 437., || super::role().get() == 1, pick, list_panel, panel().style(style! { padding: 13px 13px; }).children(shown_detail))
}
