//! The Reviewer and Board sides: phira-web's review queue and review card
//! in one screen. Reviewers (审核) get new charts and edits, filtered by
//! kind; the review board (评议) gets the stable requests, as a list across
//! the page in the library's row style, each opening its chart's song
//! screen (where the stable vote is cast). The queue is
//! sorted by wait or votes, with how long each has waited, the
//! votes so far, and what the automated checks found. For the chosen chart,
//! under its card, nothing to scroll: on the left the six checks (a stolen
//! or duplicate file, the copyright lookup, blocked words, the offset
//! against the audio, and the info fields), each a button that marks it as
//! a reason to send the chart back (the problems start marked); on the
//! right the decision, a message and Approve, or Send back once a reason is
//! marked, the reasons' templates leading the message.
//!
//! The queue is a sample (the real one needs a reviewer's account), built
//! on the demo charts, and votes are not sent.
use super::super::data::{Chart, local_charts};
use super::super::i18n::{d, now as text_now, t};
use super::super::widgets::{Picker, card, caption, cover, danger, dropdown, fade_scroll, icon, level_pill, notice, panel, primary, split, stat};
use super::super::{bold, ink, label, paper};
use super::super::{Page, block};
use super::{ArgValue, SECTION_GAP, amber, chart_card, green, icon_line, initial, pick, pill, pill_on, red, slides, solid, tabs, tf1, tf2, tf_live};
use mue_components::{system::Palette, *};
use mue_core::prelude::*;
use mue_macroquad::{
    input::hit_test::PointerEvents,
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
    approve: bool,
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
    /// The checks marked as reasons to send it back.
    flagged: Signal<Vec<Check>>,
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
}

fn finding(check: Check, level: Level, detail: Prop<Rc<str>>) -> Finding {
    Finding { check, level, detail }
}

fn cast(approve: bool) -> Cast {
    Cast { approve }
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
        flagged: signal(findings.iter().filter(|f| f.level == Level::Problem).map(|f| f.check).collect()),
        findings,
        votes: votes.into(),
        mine: signal(None),
    };
    let same_file = |id: i64, who: &str| tf2("found-same-file", ("id", id.into()), ("who", ArgValue::from(who)));
    Rc::from([
        item(
            -15,
            "pixelmoth",
            Kind::New,
            9,
            all_clean(vec![finding(Check::Stolen, Level::Problem, same_file(18342, "kiri"))]),
            vec![cast(false)],
        ),
        item(-8, "lumen", Kind::Edit, 6, all_clean(vec![finding(Check::Offset, Level::Warning, tf1("found-offset", "ms", 38))]), vec![cast(true)]),
        item(
            -14,
            "ume",
            Kind::Stable,
            12,
            all_clean(vec![]),
            vec![cast(true), cast(true)],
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
                cast(true),
                cast(false),
                cast(true),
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
    super::super::on_art_chrome(move || board_row_body(item))
}

fn board_row_body(item: Item) -> Node {
    let chart = item.chart.clone();
    let handle = mue_macroquad::node::NodeHandle::new();
    let open_chart = chart.clone();
    let credit = |text: Rc<str>| label(text, 16.).color(ink(0.55)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; });
    card()
        .node_handle(handle)
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: 7px; })
        .style(style! { position: relative; overflow: hidden; gap: 9px; padding: 0px 11px 0px 5px; height: {super::super::library::ROW_H}; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::super::song::open(open_chart.clone(), rect);
            }
        })
        .children((
            // Frosted, as the library's rows are.
            super::super::widgets::cover_glass(&chart),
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
            split_votes(&item),
            flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 3px; width: 50px; justify-content: flex-end; }).children((
                icon("clock", 13., ink(0.5)),
                label(waited(item.waited), 16.).color(ink(0.65)),
            )),
        ))
        .into_node()
}

/// A stable vote's two sides in a row: approvals in green on the left,
/// denials in red on the right, each padded with hollow dots up to the
/// votes that decide it, and its count; yours joins its side once cast.
fn split_votes(item: &Item) -> Node {
    const NEED: usize = 3;
    let fixed = item.votes.clone();
    let mine = item.mine;
    let side = move |approve: bool| {
        let fixed = fixed.clone();
        let count = computed(move |_| fixed.iter().filter(|v| v.approve == approve).count() + usize::from(mine.get_clone().is_some_and(|m| m.0 == approve)));
        let color = if approve { green() } else { red() };
        let dots = keyed(count, move |&n| {
            let mut dots: Vec<Node> = (0..n.max(NEED))
                .map(|i| {
                    let dot = flexbox().style(style! { border-radius: 999px; flex-shrink: 0; width: 8px; height: 8px; });
                    if i < n { dot.background(solid(color, 1.)) } else { dot.outline(px(1.3), ink(0.35), px(-1.3)) }.into_node()
                })
                .collect();
            if !approve {
                dots.reverse();
            }
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 3px; }).children(dots).into_node()
        });
        let number = super::super::digits(count.map(|n| Rc::<str>::from(n.to_string())), 16.).color(solid(color, 1.)).into_node();
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 5px; })
            .children(if approve { vec![number, flexbox().children(dots).into_node()] } else { vec![flexbox().children(dots).into_node(), number] })
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 8px; })
        .children((side(true), flexbox().style(style! { width: 1px; height: 14px; }).background(ink(0.2)), side(false)))
        .into_node()
}

/// "3d", or "today".
fn waited(days: u32) -> Prop<Rc<str>> {
    if days == 0 { d("today") } else { tf1("days-short", "n", days as i64) }
}

/// The six checks, each a button that marks it as a reason to send the
/// chart back. What they found is told in full, tinted by how bad, in a
/// column; the clean ones follow as small pills. Marked ones turn red and
/// crossed; the problems start marked. Settled once you vote.
fn reasons(item: &Item) -> Node {
    let flagged = item.flagged;
    let voted = item.mine.map(|m| m.is_some());
    let toggle = move |check: Check| {
        move || {
            flagged.update(|list| {
                if let Some(i) = list.iter().position(|c| *c == check) {
                    list.remove(i);
                } else {
                    list.push(check);
                }
            })
        }
    };
    let rows = item
        .findings
        .iter()
        .filter(|f| f.level != Level::Ok)
        .map(|f| {
            let check = f.check;
            let on = flagged.map(move |list| list.contains(&check));
            let color = if f.level == Level::Problem { red() } else { amber() };
            card()
                .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: 7px; transition: 160ms ease-out; })
                .style(style! { gap: 9px; padding: 9px 11px; })
                .background(on.map(move |on| if on { solid(red(), 0.2) } else { solid(color, 0.1) }))
                .outline(px(1.), on.map(|on| if on { solid(red(), 0.6) } else { solid(red(), 0.) }), px(-1.))
                .on_activate(toggle(check))
                .children((
                    level_icon(f.level, 17.),
                    flexbox().style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 2px; }).children((
                        label(check.name(), 19.),
                        label(f.detail.clone(), 16.).color(solid(color, 1.)).text_wrap(true),
                    )),
                    icon("close", 15., on.map(|on| if on { solid(red(), 1.) } else { ink(0.) })),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let pills = item
        .findings
        .iter()
        .filter(|f| f.level == Level::Ok)
        .map(|f| {
            let check = f.check;
            let on = flagged.map(move |list| list.contains(&check));
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
                .style(style! { gap: 4px; padding: 0px 9px; height: 29px; })
                .background(on.map(|on| if on { solid(red(), 0.2) } else { ink(0.06) }))
                .outline(px(1.), on.map(|on| if on { solid(red(), 0.6) } else { solid(red(), 0.) }), px(-1.))
                .on_activate(toggle(check))
                .children((
                    icon(check.icon(), 13., ink(0.6)),
                    label(check.name(), 16.).color(ink(0.8)),
                    keyed(on, |&on| if on { icon("close", 12., solid(red(), 1.)) } else { icon("check", 12., solid(green(), 1.)) }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; width: 100%; gap: 6px; transition: 200ms ease-out; })
        .style(style! { pointer-events: {voted.map(|v| if v { PointerEvents::None } else { PointerEvents::Auto })}; })
        .opacity(voted.map(|v| if v { 0.6 } else { 1. }))
        .children((
            flexbox().style(style! { flex-direction: column; width: 100%; gap: 6px; }).children(rows),
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: 5px; }).children(pills),
        ))
        .into_node()
}

/// The decision: a message, then Approve, or Send back once a check is
/// marked; the marked checks' templates lead the message sent.
fn form(item: &Item, cast_count: Signal<(u32, u32)>) -> Node {
    let comment = signal(String::new());
    let flagged = item.flagged;
    let deny = computed(move |_| !flagged.get_clone().is_empty());
    let mine = item.mine;
    let submit = move || {
        let approve = !deny.get_untracked();
        let mut message: Vec<String> = if approve { Vec::new() } else { flagged.get_clone_untracked().iter().map(|c| text_now("demo", c.template()).to_string()).collect() };
        let extra = comment.get_clone_untracked();
        if !extra.trim().is_empty() {
            message.push(extra.trim().to_string());
        }
        mine.set(Some((approve, message.join("\n").into())));
        cast_count.update(|(all, approved)| {
            *all += 1;
            if approve {
                *approved += 1;
            }
        });
        super::super::note(format!("{} · {}", text_now("demo", if approve { "voted-approve" } else { "voted-deny" }), text_now("demo", "not-sent")));
    };
    let submit = Rc::new(submit);
    let button = keyed(deny, move |&deny| {
        let submit = submit.clone();
        if deny {
            let count = flagged.map(|list| list.len() as i64);
            danger("close", tf_live("send-back-n", "n", move || count.get()), true, move || submit())
        } else {
            primary(d("vote-approve"), computed(|_| true), computed(|_| false), move || submit())
        }
    });
    flexbox()
        .style(style! { flex-direction: column; flex: 1; min-height: 0px; width: 100%; gap: 9px; })
        .children((
            flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(super::super::widgets::text_area(comment, d("review-message"), 6, Some(1000))),
            flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).children(button),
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
    // The card across the pane, the checks on the left and the decision on
    // the right filling what is left: nothing to scroll.
    // The checks' pills want two to a line; the decision takes the rest.
    let column = |grow: f32, head: Node, body: Node| -> Node {
        flexbox()
            .style(style! { flex-direction: column; flex-basis: 0px; flex-grow: {grow}; min-width: 0px; gap: 9px; })
            .children((head, body))
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: column; flex: 1; min-height: 0px; width: 100%; })
        .style(style! { gap: {SECTION_GAP}; })
        .children((
            header,
            flexbox().style(style! { flex-direction: row; flex: 1; min-height: 0px; width: 100%; gap: 18px; }).children((
                column(1.15, caption(d("checks")).into_node(), reasons(&item)),
                column(1., caption(d("decision")).into_node(), flexbox().style(style! { position: relative; flex: 1; min-height: 0px; width: 100%; }).children(decision_flow(&item, cast_count)).into_node()),
            )),
        ))
        .into_node()
}

/// The decision, filling its column: the form until you vote, then
/// what you voted, sliding across.
fn decision_flow(item: &Item, cast_count: Signal<(u32, u32)>) -> Node {
    let mine = item.mine;
    let voted = signal(usize::from(mine.get_clone_untracked().is_some()));
    watch(*mine, move |mine| voted.set(usize::from(mine.get_clone().is_some())));
    let item = item.clone();
    slides(voted, 2, false, move |i| {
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
        .style(style! { gap: 6px; padding: 0px 12px; height: 36px; })
        .background(ink(0.1))
        .children((
            icon("sort", 15., ink(0.9)),
            label(pick(Sort::ALL.iter().map(|s| s.name()).collect(), move || Sort::ALL.iter().position(|s| *s == sort.get()).unwrap_or(0)), 19.).color(ink(0.9)),
            icon("chevron-down", 13., ink(0.6)),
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
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 13px; margin-left: auto; })
        .children((
            stat(d("my-votes"), numbers.map(|n| Rc::<str>::from(n.0.to_string())), 19.),
            stat(d("avg-wait"), tf_live("days-short", "n", move || numbers.get().1.round() as i64), 19.),
            stat(d("approval-rate"), numbers.map(|n| Rc::<str>::from(format!("{:.0}%", n.2 * 100.))), 19.),
        ))
        .into_node();
    let list_panel = panel().style(style! { padding: 9px 11px; gap: 9px; }).children((
        // Aligned with the rows' content below.
        flexbox().style(style! { flex-direction: column; flex-shrink: 0; }).style(style! { gap: 11px; padding: 7px 0px; }).children((
            // The panel's actions lead it and its numbers end it, as in Mapper.
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; flex-shrink: 0; column-gap: 7px; row-gap: 9px; }).children((sort_menu(sort), stats)),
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
    split(Page::Studio, 1, 380., || super::role().get() == 1, pick, list_panel, panel().style(style! { padding: 13px 13px; }).children(shown_detail))
}
