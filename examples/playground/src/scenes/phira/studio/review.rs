//! The Reviewer side: phira-web's review queue and review card in one
//! screen. The queue, filtered by kind (a new chart, an edit, a stable
//! request) and sorted by wait or votes, with how long each has waited, the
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
use super::super::widgets::{card, caption, cover, dropdown, fade_scroll, icon, level_pill, notice, panel, primary, stat};
use super::super::{Page, block, bold, ink, label, on_accent, shade};
use super::super::super::super::icons::ico;
use super::{ArgValue, amber, crossfade, green, icon_line, initial, pick, pill, red, section, slides, solid, tabs, SECTION_GAP, tf1, tf2, tf_live};
use mue_components::{system::Palette, *};
use super::super::timeline::{timeline, timeline_item};
use mue_core::prelude::*;
use mue_macroquad::{
    style::{FontSize, Size, Styleable, StyleableExt},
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
    fn pill(self) -> Node {
        match self {
            Self::New => pill(d("kind-new"), Palette::Blue),
            Self::Edit => pill(d("kind-edit"), Palette::Purple),
            Self::Stable => pill(d("kind-stable"), Palette::Yellow),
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
            Self::Stolen => "studio-shield",
            Self::Duplicate => "studio-copy",
            Self::Copyright => "music",
            Self::Words => "studio-ban",
            Self::Offset => "studio-wave",
            Self::Info => "studio-file",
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
            flexbox().style(style! { border-radius: 999px; flex-shrink: 0; }).width(Size::Px(7.)).height(Size::Px(7.)).background(color).into_node()
        })
        .collect();
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(Size::Px(2.))
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(2.)).children(fixed),
            presence(mine.map(|m| m.is_some()), move || {
                let approve = mine.get_clone_untracked().is_some_and(|m| m.0);
                flexbox()
                    .style(style! { border-radius: 999px; flex-shrink: 0; })
                    .width(Size::Px(7.))
                    .height(Size::Px(7.))
                    .background(solid(if approve { green() } else { red() }, 1.))
            })
            .animation(PresenceAnimation::fade().scale(0.4)),
        ))
        .into_node()
}

fn level_icon(level: Level, side: f32) -> Node {
    match level {
        Level::Ok => icon("check", side, solid(green(), 1.)),
        Level::Warning => icon("studio-alert", side, solid(amber(), 1.)),
        Level::Problem => icon("studio-alert", side, solid(red(), 1.)),
    }
}

fn row(item: Item, chosen: Signal<Option<i32>>) -> Node {
    let id = item.chart.id;
    let on = chosen.map(move |c| c == Some(id));
    let chart = item.chart.clone();
    let problems = item.problems();
    let warnings = item.findings.iter().filter(|f| f.level == Level::Warning).count();
    let flag: Node = if problems > 0 {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(Size::Px(2.))
            .children((level_icon(Level::Problem, 12.), label(Rc::<str>::from(problems.to_string()), 16.).color(solid(red(), 1.))))
            .into_node()
    } else if warnings > 0 {
        level_icon(Level::Warning, 12.)
    } else {
        level_icon(Level::Ok, 12.)
    };
    let voted = item.mine.map(|m| m.is_some());
    card()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(7.), Size::Px(7.))}; })
        .background(on.map(|on| if on { ink(0.1) } else { shade(0.) }))
        .on_activate(move || chosen.set(Some(id)))
        .children((
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                .width(Size::Px(73.))
                .height(Size::Px(41.))
                .children(cover(&chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((
                    item.kind.pill(),
                    label(item.uploader.clone(), 16.).color(ink(0.55)).style(style! { text-overflow: ellipsis; flex-shrink: 1; min-width: 0px; }),
                    presence(voted, || pill(d("voted"), Palette::Gray)).animation(PresenceAnimation::fade()),
                )),
            )),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; flex-shrink: 0; }).gap(Size::Px(4.)).children((
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((
                    flag,
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(2.)).children((
                        icon("clock", 11., ink(0.5)),
                        label(waited(item.waited), 16.).color(ink(0.6)),
                    )),
                )),
                vote_dots(&item),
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
                    .style(style! { padding: {(Size::Px(8.), Size::Px(0.))}; })
                    .height(Size::Px(25.))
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
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; transition: 200ms ease-out; })
                .style(style! { gap: {Size::Px(8.)}; padding: {(Size::Px(8.), Size::Px(9.))}; })
                .background(solid(color, 0.12))
                .opacity(is_ignored.map(|on| if on { 0.5 } else { 1. }))
                .children((
                    level_icon(f.level, 17.),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; }).gap(Size::Px(1.)).children((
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
                .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(8.), Size::Px(0.))}; })
                .height(Size::Px(27.))
                .background(ink(0.05))
                .children((icon(f.check.icon(), 12., ink(0.6)), label(f.check.name(), 16.).color(ink(0.75)), icon("check", 12., solid(green(), 1.))))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
        .gap(Size::Px(4.))
        .children((
            flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(4.)).children(rows),
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; }).gap(Size::Px(4.)).children(clean),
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
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
                .style(style! { gap: {Size::Px(8.)}; padding: {(Size::Px(7.), Size::Px(8.))}; })
                .on_activate(move || ticked.update(|t| t[i] = !t[i]))
                .children((
                    flexbox()
                        .style(style! { align-items: center; justify-content: center; border-radius: {Size::Px(4.)}; flex-shrink: 0; transition: 160ms ease-out; })
                        .width(Size::Px(20.))
                        .height(Size::Px(20.))
                        .background(on.map(|on| if on { ink(1.) } else { ink(0.) }))
                        .outline(Size::Px(2.), on.map(|on| if on { ink(1.) } else { ink(0.35) }), Size::Px(-2.))
                        .children(icon("check", 15., on.map(|on| if on { on_accent() } else { ink(0.) }))),
                    label(d(key), 19.).color(on.map(|on| if on { ink(0.95) } else { ink(0.75) })).text_wrap(true).style(style! { flex: 1; min-width: 0px; }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox().style(style! { flex-direction: column; width: 100%; flex-shrink: 0; }).gap(Size::Px(1.)).children(rows).into_node()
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
                    row.push(flexbox().style(style! { border-radius: 999px; flex-shrink: 0; }).width(Size::Px(7.)).height(Size::Px(7.)).background(solid(red(), 1.)).into_node());
                }
                row.push(label(check.name(), 16.).color(ink(0.85)).into_node());
                card()
                    .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
                    .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(9.), Size::Px(0.))}; })
                    .height(Size::Px(28.))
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
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(6.))
            .children((caption(d("templates")), flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; }).gap(Size::Px(4.)).children(chips)))
    })
    .collapse(true)
    .animation(PresenceAnimation::fade())
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24));
    // What stands in the way of approving.
    let open_checklist = computed(move |_| choice.get() == 0 && !checklist_done.get());
    let open_findings = computed(move |_| choice.get() == 0 && blocked_by_checks.get() > 0);
    let blockers = flexbox().style(style! { flex-direction: column; width: 100%; }).children((
        presence(open_checklist, || icon_line("studio-alert", d("finish-checklist"), solid(amber(), 1.))).collapse(true).animation(PresenceAnimation::fade()),
        presence(open_findings, move || icon_line("studio-alert", tf_live("findings-open", "n", move || blocked_by_checks.get() as i64), solid(amber(), 1.)))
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
        .style(style! { flex-direction: column; width: 100%; })
        .gap(Size::Px(9.))
        .children((
            flexbox().style(style! { flex-direction: row; }).children(super::super::widgets::segmented(vec![(t("song", "review-approve"), 0), (t("song", "review-deny"), 1)], choice, 19.)),
            templates,
            flexbox()
                .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; width: 100%; })
                .style(style! { padding: {(Size::Px(10.), Size::Px(8.))}; })
                .background(shade(0.35))
                .outline(Size::Px(1.), ink(0.12), Size::Px(-1.))
                .children(
                    textarea()
                        .model(comment)
                        .rows(3)
                        .max_length(Some(1000))
                        .placeholder(d("review-message"))
                        .variant(InputVariant::Unstyled)
                        .style(style! { width: 100%; color: {super::super::text_color()}; })
                        .style(style! { font-size: {FontSize::Px(14.)}; }),
                ),
            blockers,
            primary(label_text, ready, computed(|_| false), submit),
            icon_line("studio-alert", d("vote-final"), ink(0.5)),
        ))
        .into_node()
}

fn detail(item: Item, cast_count: Signal<(u32, u32)>) -> Node {
    let chart = item.chart.clone();
    // The cover opens the chart's song screen, growing from it.
    let handle = mue_macroquad::node::NodeHandle::new();
    let open_chart = chart.clone();
    let header = card()
        .node_handle(handle)
        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::super::song::open(open_chart.clone(), rect);
            }
        })
        .height(Size::Px(123.))
        .children((
            cover(&chart, true),
            flexbox().style(style! { position: absolute; inset: 0px; background: {shade(0.45)}; }),
            flexbox()
                .style(style! { position: absolute; flex-direction: column; })
                .style(style! { left: {Size::Px(13.)}; bottom: {Size::Px(11.)}; right: {Size::Px(13.)}; gap: {Size::Px(4.)}; })
                .children((
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((item.kind.pill(), level_pill(&chart, 16., true))),
                    bold(chart.name.clone(), 36.).style(style! { text-overflow: ellipsis; }),
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((
                        initial(&item.uploader, 8.),
                        label(item.uploader.clone(), 19.),
                        label(chart.composer.clone(), 19.).color(ink(0.6)).style(style! { text-overflow: ellipsis; min-width: 0px; flex-shrink: 1; }),
                        flexbox().style(style! { flex: 1; }),
                        icon("clock", 12., ink(0.6)),
                        label(waited(item.waited), 19.).color(ink(0.75)),
                    )),
                )),
        ))
        .into_node();
    let sections: Vec<Node> = vec![
        header,
        section(caption(d("checks")), checks(&item)),
        section(caption(d("checklist")), checklist(&item)),
        section(caption(d("review-votes")), votes(&item)),
        section(caption(d("decision")), flexbox().style(style! { position: relative; width: 100%; flex-shrink: 0; }).children(decision_flow(&item, cast_count))),
    ];
    fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .style(style! { gap: {Size::Px(SECTION_GAP)}; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(22.), Size::Px(0.))}; })
                .children(sections),
        )
        .into_node()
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
                            .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; width: 100%; })
                            .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(10.), Size::Px(10.))}; })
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
        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(9.), Size::Px(0.))}; })
        .height(Size::Px(28.))
        .background(ink(0.08))
        .children((
            icon("studio-sort", 12., ink(0.8)),
            label(pick(Sort::ALL.iter().map(|s| s.name()).collect(), move || Sort::ALL.iter().position(|s| *s == sort.get()).unwrap_or(0)), 17.).color(ink(0.9)),
            icon("chevron-down", 12., ink(0.6)),
        ));
    dropdown(trigger, open, 224., move || {
        flexbox()
            .style(style! { flex-direction: column; })
            .style(style! { padding: {(Size::Px(6.),)}; })
            .children(
                Sort::ALL
                    .iter()
                    .map(|&option| {
                        let on = sort.map(move |s| s == option);
                        card()
                            .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; })
                            .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(9.), Size::Px(0.))}; })
                            .height(Size::Px(39.))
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

pub fn view() -> Node {
    let items = queue();
    // The one waiting longest first.
    let chosen = signal(items.iter().max_by_key(|i| i.waited).map(|i| i.chart.id));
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
                3 => i.kind == Kind::Stable,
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
    let list = transition_group(shown, |i: &Item| i.chart.id, move |i| row(i.clone(), chosen))
        .animation(PresenceAnimation::fade().slide(0., 8.))
        .animate_height(true)
        .style(style! { flex-direction: column; width: 100%; })
        .gap(Size::Px(3.));
    let all = items.clone();
    let shown_detail = crossfade(*chosen, move |id| match id.and_then(|id| all.iter().find(|i| i.chart.id == id).cloned()) {
        Some(item) => detail(item, cast_count),
        None => notice("studio-inbox", t("common", "list-empty")),
    });
    // The numbers: what is left, your votes, the wait, how often you approve.
    let all = items.clone();
    let numbers = computed(move |_| {
        let pending: Vec<&Item> = all.iter().filter(|i| i.mine.get_clone().is_none()).collect();
        let wait = if pending.is_empty() { 0. } else { pending.iter().map(|i| i.waited as f32).sum::<f32>() / pending.len() as f32 };
        let (cast, approved) = cast_count.get();
        let (cast, approved) = (23 + cast, 17 + approved);
        (pending.len(), cast, wait, approved as f32 / cast as f32)
    });
    let stats = flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; })
        .gap(Size::Px(25.))
        .children((
            stat(d("queue"), numbers.map(|n| Rc::<str>::from(n.0.to_string())), 22.),
            stat(d("my-votes"), numbers.map(|n| Rc::<str>::from(n.1.to_string())), 22.),
            stat(d("avg-wait"), tf_live("days-short", "n", move || numbers.get().2.round() as i64), 22.),
            stat(d("approval-rate"), numbers.map(|n| Rc::<str>::from(format!("{:.0}%", n.3 * 100.))), 22.),
        ))
        .into_node();
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(
                Page::Studio,
                1,
                panel()
                    .style(style! { position: absolute; })
                    .style(style! { left: {Size::Px(34.)}; top: {Size::Px(90.)}; bottom: {Size::Px(17.)}; width: {Size::Px(437.)}; padding: {(Size::Px(11.), Size::Px(9.))}; gap: {Size::Px(9.)}; })
                    .children((
                        // Aligned with the rows' content below.
                        flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).style(style! { gap: {Size::Px(11.)}; padding: {(Size::Px(0.), Size::Px(7.))}; }).children((
                            flexbox()
                                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
                                .gap(Size::Px(7.))
                                .children((caption(d("sample-queue")).style(style! { flex: 1; }), sort_menu(sort))),
                            stats,
                            tabs(filter, vec![d("filter-all"), d("kind-new"), d("kind-edit"), d("kind-stable")]),
                        )),
                        fade_scroll()
                            .style(style! { flex: 1; min-height: 0px; width: 100%; })
                            .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(list)),
                    )),
            ),
            block(
                Page::Studio,
                2,
                panel()
                    .style(style! { position: absolute; })
                    .style(style! { left: {Size::Px(493.)}; right: {Size::Px(34.)}; top: {Size::Px(90.)}; bottom: {Size::Px(17.)}; padding: {(Size::Px(13.), Size::Px(13.))}; })
                    .children(shown_detail),
            ),
        ))
        .into_node()
}
