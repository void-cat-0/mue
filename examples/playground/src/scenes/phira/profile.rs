//! A player's profile, laid out like osu! and BeatLeader profiles: a banner
//! with the avatar, name, badges, dates, and the bio's first line (the
//! whole bio, Markdown with pictures, opens in a sheet), and Follow and
//! Report (or,
//! on your own, Studio and Sign out); a row of figures; the player's RKS
//! over their recent plays, their plays per day, and the kinds of chart
//! behind their best plays; and the best and recent plays, each opening its
//! song screen.
//!
//! Everything is the player's real data. The RKS line replays their
//! records day by day the way Phira counts RKS (the mean of the best 20
//! plays and the latest 10), ending at their RKS today. Follows stay on
//! this device.
use super::data::{self, Chart, Grade, Pool, Record, State, User, UserStats, play_rks};
use super::i18n::{d, t};
use super::net::{self, Load};
use super::widgets::{
    action, avatar, card, caption, cover, fade_scroll, icon, icon_button, level_pill, notice, panel, rank_badge, segmented, sliding,
    skeleton, skeleton_circle,
};
use super::{Page, bold, digits, flow, ink, label, shell, surface};
use mue_components::{system::Palette, *};
use mue_core::prelude::*;
use mue_macroquad::{
    node::NodeHandle,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt},
};
use std::{collections::HashMap, rc::Rc};
use taffy::{AlignItems, FlexDirection};

mue::core::local! {
    /// The player on the profile page.
    static TARGET: Signal<Option<i32>> = Scope::null().run(|| signal(None));
}

fn target() -> Signal<Option<i32>> {
    TARGET.with(|t| *t)
}

/// Forget the profile a previous visit showed.
pub fn reset() {
    target().set(None);
}

/// Show player `id`'s profile.
pub fn open(id: i32) {
    // The song screen waits under the profile and comes back with Back.
    super::song::suspend();
    super::report::close();
    target().set(Some(id));
    let s = shell();
    if s.stack.get_clone_untracked().last() != Some(&Page::Profile) {
        s.push(Page::Profile);
    }
}

/// A play with its chart, for the lists.
#[derive(Clone, PartialEq)]
struct Play {
    record: Record,
    chart: Rc<Chart>,
    /// Its share of RKS (best plays), or its own RKS (recent ones).
    rks: f32,
}

fn badge(text: Rc<str>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(8.), Size::Px(0.))}; })
        .height(Size::Px(20.))
        .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
        .children(bold(text, 16.).line_height(Size::Px(20.)))
        .into_node()
}

/// Follow, with the follower count; it switches on the spot.
fn follow_button(user: Rc<User>) -> Node {
    let id = user.id;
    let base = user.follower_count as i64 - i64::from(user.following);
    let following = computed({
        let user = user.clone();
        move |_| data::follows(&user)
    });
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(13.), Size::Px(0.))}; })
        .height(Size::Px(39.))
        .background(following.map(|on| if on { Brush::Solid(Color::new(1., 1., 1., 0.14)) } else { ink(1.) }))
        .on_activate(move || {
            let next = !following.get_untracked();
            data::store().following.update(|map| {
                Rc::make_mut(map).insert(id, next);
            });
        })
        .children(keyed(following, move |&on| {
            let ink = if on { ink(1.) } else { super::on_accent() };
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(Size::Px(6.))
                .children((
                    icon(if on { "user-check" } else { "user-plus" }, 17., ink.clone()),
                    label(d(if on { "following" } else { "follow" }), 19.).color(ink.clone()),
                    label(Rc::<str>::from(format!("{}", base + i64::from(on))), 20.).color(ink).style(style! { opacity: 0.6; }),
                ))
                .into_node()
        }))
        .into_node()
}

/// The bio a profile shows, in Markdown: the player's own, or on your
/// own profile a made-up one while yours is plain (see [`data::demo_bio`]).
fn bio_source(user: &User, mine: bool) -> Option<Rc<str>> {
    let real = user.bio.as_deref().map(str::trim).filter(|b| !b.is_empty());
    match real {
        Some(real) if !mine || super::md::is_rich(real) => Some(real.into()),
        _ if mine => Some(data::demo_bio(user)),
        _ => None,
    }
}

/// The banner: art from the best play, the avatar, name, badges, dates,
/// bio, and the actions.
fn banner(user: Rc<User>, art: ReadSignal<Option<Rc<Chart>>>) -> Node {
    super::on_art(move || banner_body(user, art))
}

fn banner_body(user: Rc<User>, art: ReadSignal<Option<Rc<Chart>>>) -> Node {
    let me = data::store().me;
    let mine = me.get_clone_untracked().is_some_and(|me| me.id == user.id);
    let mut badges: Vec<Node> = user
        .badges
        .iter()
        .map(|b| badge(Rc::from(user.badge_names.get(b).map_or(b.as_str(), String::as_str))))
        .collect();
    if user.banned {
        badges.push(badge("Banned".into()));
    }
    let actions: Node = if mine {
        flexbox()
            .style(style! { flex-direction: row; })
            .gap(Size::Px(8.))
            .children((
                action("pencil", d("edit-profile"), || shell().push(Page::Account)),
                action("upload", d("studio"), || shell().push(Page::Studio)),
                action("log-out", t("profile", "logout"), || {
                    data::sign_out();
                    super::account::reset();
                    super::note(super::i18n::now("profile", "logged-out"));
                    shell().pop();
                }),
            ))
            .into_node()
    } else {
        let report_user = user.clone();
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(Size::Px(8.))
            .children((
                follow_button(user.clone()),
                icon_button("flag", 39., move || super::report::open(super::report::Target::User(report_user.clone()))),
            ))
            .into_node()
    };
    let mut lines: Vec<Node> = vec![
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; })
            .gap(Size::Px(7.))
            .children({
                let name: Prop<Rc<str>> = if mine {
                    let user = user.clone();
                    computed(move |_| super::account::name_of(&user)).into()
                } else {
                    Prop::Static(user.name.as_str().into())
                };
                let mut row = vec![bold(name, 43.).style(style! { text-overflow: ellipsis; max-width: 100%; }).into_node()];
                row.extend(badges);
                row
            })
            .into_node(),
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(Size::Px(13.))
            .children((
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((
                    icon("clock", 13., ink(0.55)),
                    label(Rc::<str>::from(format!("{}", data::day(&user.joined))), 17.).color(ink(0.65)),
                )),
                label(
                    super::i18n::tf("profile", "last-login", {
                        let time = user.last_login.clone();
                        move || {
                            let mut args = mue_i18n::FluentArgs::new();
                            args.set("time", data::ago(&time).to_string());
                            args
                        }
                    }),
                    17.,
                )
                .color(ink(0.65)),
            ))
            .into_node(),
    ];
    if mine {
        // Your bio as edited on the account page, else the account's.
        let user = user.clone();
        lines.push(
            flexbox()
                .style(style! { flex-direction: column; min-width: 0px; })
                .children(keyed(super::account::edits().bio, move |edited| {
                    let bio = match edited {
                        Some(bio) => (!bio.trim().is_empty()).then(|| bio.clone()),
                        None => bio_source(&user, true),
                    };
                    let name = untracked(|| super::account::name_of(&user));
                    bio.map_or_else(|| flexbox().into_node(), |bio| super::widgets::text_line(name, "user-check", bio))
                }))
                .into_node(),
        );
    } else if let Some(bio) = bio_source(&user, mine) {
        lines.push(super::widgets::text_line(user.name.as_str().into(), "user-check", bio));
    }
    let narrow = Fit::now().map(|f| f.narrow);
    flexbox()
        .style(style! { position: relative; overflow: hidden; border-radius: {Size::Px(7.)}; width: 100%; })
        .style(style! { height: {narrow.map(|n| Size::Px(if n { BANNER_STACKED } else { BANNER_H }))}; })
        .background(Brush::Solid(Color::from_rgba(30, 36, 48, 255)))
        .children((
            keyed(art, |chart| match chart {
                Some(chart) => cover(chart, false),
                None => flexbox().into_node(),
            }),
            flexbox().style(style! { position: absolute; inset: 0px; }).background(linear_gradient(
                (0., 0.5),
                (1., 0.5),
                [ColorStop::new(0., Color::new(0.04, 0.05, 0.07, 0.94)), ColorStop::new(1., Color::new(0.04, 0.05, 0.07, 0.5))],
            )),
            // On a narrow window the actions go in a row under the rest.
            flexbox()
                .style(style! { position: absolute; inset: 0px; justify-content: center; })
                .style(style! { flex-direction: {narrow.map(|n| if n { FlexDirection::Column } else { FlexDirection::Row })}; })
                .style(style! { align-items: {narrow.map(|n| Some(if n { AlignItems::FlexEnd } else { AlignItems::Center }))}; })
                .style(style! { gap: {Size::Px(17.)}; padding: {(Size::Px(22.), Size::Px(17.))}; })
                .children((
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; min-width: 0px; })
                        .style(style! { flex-grow: {narrow.map(|n| if n { 0. } else { 1. })}; width: {narrow.map(|n| if n { Size::Percent(100.) } else { Size::Auto })}; })
                        .gap(Size::Px(17.))
                        .children((
                            if mine { super::account::avatar_of(&user, 42.) } else { avatar(user.avatar.as_deref().map(Rc::from), 42.) },
                            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(4.)).children(lines),
                        )),
                    actions,
                )),
        ))
        .into_node()
}

/// One figure: a caption over its value, on a tile of its own.
fn figure(name: Prop<Rc<str>>, value: impl Into<Prop<Rc<str>>>) -> FlexboxBuilder {
    panel()
        .style(style! { flex: 1; min-width: 0px; justify-content: center; })
        .style(style! { flex-basis: {Fit::now().map(|f| if f.narrow { Size::Percent(30.) } else { Size::Px(0.) })}; })
        .style(style! { padding: {(Size::Px(13.), Size::Px(8.))}; gap: {Size::Px(3.)}; })
        .height(Size::Px(FIGURE_H))
        .background(super::shade(0.4))
        .children((caption(name), digits(value, 30.)))
}

/// RKS's blue, as on the plays and the RKS line.
const RKS_BLUE: Color = Color { r: 0x7C as f32 / 255., g: 0xB8 as f32 / 255., b: 1., a: 1. };

/// The RKS figure, first and lit: RKS's blue glows in from its left edge
/// under a hairline of it, and the number is in it. The RKS tip points here.
fn rks_figure(rks: f32) -> Node {
    panel()
        .node_handle(super::tour::spot("profile.rks"))
        .style(style! { flex: 1; min-width: 0px; justify-content: center; })
        .style(style! { flex-basis: {Fit::now().map(|f| if f.narrow { Size::Percent(30.) } else { Size::Px(0.) })}; })
        .height(Size::Px(FIGURE_H))
        .style(style! { padding: {(Size::Px(13.), Size::Px(8.))}; gap: {Size::Px(3.)}; })
        .background(linear_gradient(
            (0., 0.5),
            (1., 0.5),
            [ColorStop::new(0., Color { a: 0.26, ..RKS_BLUE }), ColorStop::new(1., Color { a: 0.06, ..RKS_BLUE })],
        ))
        .outline(Size::Px(1.), Brush::Solid(Color { a: 0.22, ..RKS_BLUE }), Size::Px(-1.))
        .children((caption(Prop::Static("RKS".into())), digits(Rc::<str>::from(format!("{rks:.2}")), 30.).color(Brush::Solid(RKS_BLUE))))
        .into_node()
}

/// RKS, plays, accuracy, and follows.
fn figures(user: Rc<User>, stats: Signal<Load<UserStats>>) -> Node {
    let plays = stats.map(|s| Rc::<str>::from(s.ready().map_or("-".into(), |s| s.num_records.to_string())));
    let accuracy = stats.map(|s| Rc::<str>::from(s.ready().and_then(|s| s.accuracy()).map_or("-".into(), |a| format!("{:.2}%", a * 100.))));
    let base = user.follower_count as i64 - i64::from(user.following);
    let followers = computed({
        let user = user.clone();
        move |_| Rc::<str>::from((base + i64::from(data::follows(&user))).to_string())
    });
    // Five abreast, or on a narrow window three over two, so no figure
    // runs into the next.
    flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: {Size::Px(9.)}; })
        .children((
            rks_figure(user.rks),
            figure(d("plays"), plays),
            figure(d("avg-accuracy"), accuracy),
            figure(d("followers"), followers),
            figure(d("following-count"), Rc::<str>::from(user.following_count.to_string())),
        ))
        .into_node()
}

/// RKS by day, as Phira counts it: the mean of the best 20 plays (one per
/// chart) and the latest 10, over every record known at the end of the day.
fn rks_by_day(best: &[Play], recent: &[Play]) -> Vec<(Rc<str>, f32)> {
    // Only ranked and special charts count toward RKS.
    let counts = |p: &&Play| matches!(p.chart.state, State::Ranked | State::Special);
    let mut records: Vec<&Play> = recent.iter().chain(best.iter()).filter(counts).collect();
    records.sort_by(|a, b| a.record.time.cmp(&b.record.time));
    records.dedup_by_key(|p| p.record.id);
    let mut days: Vec<&str> = recent.iter().map(|p| p.record.time.get(..10).unwrap_or("")).collect();
    days.sort_unstable();
    days.dedup();
    let rks_of = |p: &Play| play_rks(p.chart.difficulty, p.record.accuracy);
    days.into_iter()
        .map(|day| {
            let known: Vec<&&Play> = records.iter().filter(|p| p.record.time.get(..10).unwrap_or("") <= day).collect();
            let mut per_chart: HashMap<i32, f32> = HashMap::new();
            for p in &known {
                let value = rks_of(p);
                let slot = per_chart.entry(p.record.chart).or_insert(0.);
                *slot = slot.max(value);
            }
            let mut tops: Vec<f32> = per_chart.into_values().collect();
            tops.sort_by(|a, b| b.total_cmp(a));
            let best20: f32 = tops.iter().take(20).sum();
            let latest10: f32 = known.iter().rev().take(10).map(|p| rks_of(p)).sum();
            (Rc::from(day.get(5..).unwrap_or(day)), (best20 + latest10) / 30.)
        })
        .collect()
}

fn styled<T: Styleable>(chart: T) -> T {
    chart.style(style! { flex: 1; min-height: 0px; color: {ink(1.)}; })
}

/// The RKS line or the plays per day, chosen with a switch.
fn charts(best: Signal<Load<Rc<[Play]>>>, recent: Signal<Load<Rc<[Play]>>>) -> Node {
    let both = computed(move |_| match (best.get_clone(), recent.get_clone()) {
        (Load::Ready(best), Load::Ready(recent)) => Load::Ready((best, recent)),
        (Load::Failed(error), _) | (_, Load::Failed(error)) => Load::Failed(error),
        _ => Load::Loading,
    });
    let line = keyed(both, |both| match both {
        Load::Loading => skeleton(None, 112.),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready((best, recent)) => {
            let points = rks_by_day(best, recent);
            if points.len() < 2 {
                return notice("leaderboard", t("common", "list-empty"));
            }
            let data = chart_data(points.iter().map(|(day, _)| day.clone()))
                .series(chart_series("RKS", points.iter().map(|(_, rks)| *rks)).area(true).color(RKS_BLUE));
            styled(
                line_chart(data)
                    .format(|v| format!("{v:.2}"))
                    .labels(6)
                    .dots(points.len() <= 16)
                    .grid_color(ink(0.08))
                    .label_color(ink(0.5))
                    .tooltip_background(surface(1.)),
            )
            .into_node()
        }
    });
    let per_day = keyed(recent, |recent| match recent {
        Load::Ready(plays) if !plays.is_empty() => {
            let mut counts: Vec<(Rc<str>, f32)> = Vec::new();
            let mut sorted: Vec<&Play> = plays.iter().collect();
            sorted.sort_by(|a, b| a.record.time.cmp(&b.record.time));
            for play in sorted {
                let day = play.record.time.get(5..10).unwrap_or("");
                match counts.last_mut() {
                    Some((last, count)) if &**last == day => *count += 1.,
                    _ => counts.push((Rc::from(day), 1.)),
                }
            }
            let tail = counts.len().saturating_sub(10);
            let counts = &counts[tail..];
            let data = chart_data(counts.iter().map(|(day, _)| day.clone()))
                .series(chart_series("Plays", counts.iter().map(|(_, n)| *n)).palette(Palette::Teal));
            styled(bar_chart(data).ticks(3).grid_color(ink(0.08)).label_color(ink(0.5)).tooltip_background(surface(1.))).into_node()
        }
        Load::Loading => skeleton(None, 67.),
        _ => notice("clock", t("common", "list-empty")),
    });
    // One chart at a time, so it has the room on a short screen; they
    // slide past each other when switched.
    let which = signal(0usize);
    let layer = |body: ChildrenPlan| -> Box<dyn FnOnce() -> Node> {
        Box::new(move || flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(body).into_node())
    };
    flexbox()
        .style(style! { flex-direction: column; width: 100%; height: 100%; })
        .children(
            panel()
                .style(style! { flex: 1; min-height: 0px; min-width: 0px; })
                .style(style! { padding: {(Size::Px(12.), Size::Px(11.))}; gap: {Size::Px(7.)}; })
                .children((
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; justify-content: flex-end; })
                        .children(segmented(vec![(d("rks-history"), 0), (d("plays-per-day"), 1)], which, 16.)),
                    sliding(which, vec![layer(line), layer(per_day)]),
                )),
        )
        .into_node()
}

fn play_row(index: usize, play: Play, best: bool) -> Node {
    // The cover grows into the song screen and gives way to it.
    let handle = NodeHandle::new();
    let chart = play.chart.clone();
    let record = play.record.clone();
    let shown = super::song::card_opacity(chart.id);
    card()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
        .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(7.), Size::Px(6.))}; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::song::open(play.chart.clone(), rect);
            }
        })
        .children((
            digits(Rc::<str>::from(if best { format!("{}", index + 1) } else { String::new() }), 19.).color(ink(0.5)).width(Size::Px(25.)),
            flexbox()
                .node_handle(handle)
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                .width(Size::Px(73.))
                .height(Size::Px(41.))
                .opacity(shown)
                .children(cover(&chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children((
                    level_pill(&chart, 14., true),
                    label(data::ago(&record.time), 16.).color(ink(0.5)),
                )),
            )),
            rank_badge(record.grade(), 28.),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(Size::Px(2.)).width(Size::Px(112.)).children((
                digits(Rc::<str>::from(format!("{:07}", record.score)), 22.),
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((
                    label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 16.).color(ink(0.65)),
                    super::song::clear_chip(&record, 13.),
                )),
            )),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).width(Size::Px(50.)).children((
                digits(Rc::<str>::from(format!("{:.2}", play.rks)), 21.).color(Brush::Solid(RKS_BLUE)),
                caption("RKS"),
            )),
        ))
        .into_node()
}

fn skeleton_play() -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(7.), Size::Px(6.))}; })
        .children((
            flexbox().width(Size::Px(25.)),
            skeleton(Some(73.), 41.),
            flexbox().style(style! { flex: 1; flex-direction: column; }).gap(Size::Px(6.)).children((skeleton(Some(134.), 15.), skeleton(Some(78.), 11.))),
            skeleton_circle(14.),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(Size::Px(4.)).width(Size::Px(112.)).children((skeleton(Some(90.), 16.), skeleton(Some(56.), 10.))),
            flexbox().width(Size::Px(50.)).children(skeleton(Some(39.), 15.)),
        ))
        .into_node()
}

/// The best or recent plays, with skeletons while loading.
fn plays_list(plays: ReadSignal<Load<Rc<[Play]>>>, is_best: bool) -> Node {
    let list = keyed(plays, move |plays| match plays {
        Load::Loading => flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .children((0..6).map(|_| skeleton_play()).collect::<Vec<_>>())
            .into_node(),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(plays) if plays.is_empty() => notice("leaderboard", t("common", "list-empty")),
        Load::Ready(plays) => fade_scroll()
            .style(style! { flex: 1; min-height: 0px; width: 100%; })
            .children(
                flexbox()
                    .style(style! { flex-direction: column; width: 100%; })
                    .children(plays.iter().enumerate().map(|(i, p)| play_row(i, p.clone(), is_best)).collect::<Vec<_>>()),
            )
            .into_node(),
    });
    flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(list).into_node()
}

fn plays_panel(best: ReadSignal<Load<Rc<[Play]>>>, recent: ReadSignal<Load<Rc<[Play]>>>) -> Node {
    let showing = signal(0usize);
    let list = move |plays: ReadSignal<Load<Rc<[Play]>>>, is_best: bool| -> Box<dyn FnOnce() -> Node> {
        Box::new(move || flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(plays_list(plays, is_best)).into_node())
    };
    // How many of the best plays reached each grade.
    let grades = keyed(best, |best| match best {
        Load::Ready(plays) if !plays.is_empty() => {
            let shown = [Grade::Phi, Grade::VFc, Grade::V, Grade::S, Grade::A];
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(Size::Px(9.))
                .children(
                    shown
                        .iter()
                        .map(|&g| {
                            let n = plays.iter().filter(|p| p.record.grade() == g).count();
                            flexbox()
                                .style(style! { flex-direction: row; align-items: center; })
                                .gap(Size::Px(2.))
                                .opacity(if n == 0 { 0.4 } else { 1. })
                                .children((rank_badge(g, 20.), digits(Rc::<str>::from(n.to_string()), 18.)))
                                .into_node()
                        })
                        .collect::<Vec<_>>(),
                )
                .into_node()
        }
        _ => flexbox().into_node(),
    });
    panel()
        .style(style! { width: 100%; height: 100%; padding: {(Size::Px(9.), Size::Px(9.))}; gap: {Size::Px(4.)}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { padding: {(Size::Px(4.), Size::Px(0.))}; })
                .children((
                    flexbox().style(style! { flex: 1; }).children(grades),
                    segmented(vec![(d("best"), 0), (d("recent"), 1)], showing, 18.),
                )),
            sliding(showing, vec![list(best, true), list(recent, false)]),
        ))
        .into_node()
}

/// The best plays behind a player's RKS (their pool).
fn load_best(id: i32) -> Signal<Load<Rc<[Play]>>> {
    let state = signal(Load::Loading);
    net::get(&format!("/record/get-pool/{id}"), move |pool: Result<Pool, String>| {
        let pool = match pool {
            Ok(pool) => pool,
            Err(error) => {
                let _ = state.try_set(Load::Failed(error.into()));
                return;
            }
        };
        if pool.best_pool.is_empty() {
            let _ = state.try_set(Load::Ready(Rc::from([])));
            return;
        }
        let ids = pool.best_pool.iter().map(|p| p.record.to_string()).collect::<Vec<_>>().join(",");
        net::get(&format!("/record/multi-get?ids={ids}"), move |records: Result<Vec<Record>, String>| {
            let records = match records {
                Ok(records) => records,
                Err(error) => {
                    let _ = state.try_set(Load::Failed(error.into()));
                    return;
                }
            };
            let charts = pool.best_pool.iter().map(|p| p.chart).collect();
            data::charts_by_id(charts, move |_| {
                let plays: Rc<[Play]> = pool
                    .best_pool
                    .iter()
                    .filter_map(|item| {
                        let record = records.iter().find(|r| r.id == item.record)?.clone();
                        let chart = data::known_chart(item.chart)?;
                        Some(Play { record, chart, rks: item.rks })
                    })
                    .collect();
                let _ = state.try_set(Load::Ready(plays));
            });
        });
    });
    state
}

/// The latest plays: five pages, fetched one after another.
fn load_recent(id: i32) -> Signal<Load<Rc<[Play]>>> {
    const PAGES: u32 = 5;
    let state = signal(Load::Loading);
    fn next(id: i32, page: u32, mut gathered: Vec<Record>, state: Signal<Load<Rc<[Play]>>>) {
        net::get(&format!("/record?player={id}&page={page}"), move |result: Result<Vec<Record>, String>| {
            match result {
                Ok(records) => {
                    let more = records.len() >= 20;
                    gathered.extend(records);
                    if more && page < PAGES {
                        next(id, page + 1, gathered, state);
                        return;
                    }
                }
                Err(error) if gathered.is_empty() => {
                    let _ = state.try_set(Load::Failed(error.into()));
                    return;
                }
                Err(_) => {}
            }
            let mut ids: Vec<i32> = gathered.iter().map(|r| r.chart).collect();
            ids.sort_unstable();
            ids.dedup();
            data::charts_by_id(ids, move |_| {
                let plays: Rc<[Play]> = gathered
                    .into_iter()
                    .filter_map(|record| {
                        let chart = data::known_chart(record.chart)?;
                        let rks = play_rks(chart.difficulty, record.accuracy);
                        Some(Play { record, chart, rks })
                    })
                    .collect();
                let _ = state.try_set(Load::Ready(plays));
            });
        });
    }
    next(id, 1, Vec::new(), state);
    state
}

fn body(id: i32) -> Node {
    let user = data::user(id);
    let stats = net::fetch::<UserStats>(&format!("/user/{id}/stats"));
    let best = load_best(id);
    let recent = load_recent(id);
    let art = best.map(|b| b.ready().and_then(|plays| plays.first().map(|p| p.chart.clone())));
    let header = keyed(user, move |user| match user {
        Load::Ready(user) => flexbox()
            .style(style! { flex-direction: column; width: 100%; gap: {Size::Px(12.)}; })
            .children((flow(Page::Profile, 0, banner(user.clone(), art)), flow(Page::Profile, 1, figures(user.clone(), stats))))
            .into_node(),
        Load::Loading => flexbox()
            .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; flex-shrink: 0; })
            .style(style! { height: {Size::Px(BANNER_H)}; gap: {Size::Px(17.)}; padding: {(Size::Px(22.), Size::Px(17.))}; })
            .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
            .children((
                skeleton_circle(42.),
                flexbox().style(style! { flex-direction: column; }).gap(Size::Px(8.)).children((skeleton(Some(168.), 22.), skeleton(Some(134.), 11.))),
            ))
            .into_node(),
        Load::Failed(error) => flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; height: {Size::Px(BANNER_H + 12. + FIGURE_H)}; justify-content: center; })
            .children(notice("refresh", error.clone()))
            .into_node(),
    });
    let fit = Fit::now();
    // The charts and the plays: side by side under the figures, filling the
    // window's height; on a narrow window, one under the other. A short
    // window scrolls the whole page.
    let panels = flexbox()
        .style(style! { width: 100%; flex-shrink: 0; gap: {Size::Px(11.)}; })
        .style(style! { flex-direction: {fit.map(|f| if f.narrow { FlexDirection::Column } else { FlexDirection::Row })}; })
        .style(style! { height: {fit.map(|f| Size::Px(f.panels_h()))}; })
        .children((
            flow(Page::Profile, 2, charts(best, recent))
                .style(style! { width: {fit.map(|f| if f.narrow { Size::Percent(100.) } else { Size::Px(504.) })}; })
                .style(style! { height: {fit.map(|f| if f.narrow { Size::Px(CHARTS_STACKED_H) } else { Size::Percent(100.) })}; }),
            flow(Page::Profile, 3, plays_panel(*best, *recent)).style(style! { flex: 1; min-height: 0px; min-width: 0px; }),
        ));
    fade_scroll()
        .style(style! { position: absolute; left: 0px; right: 0px; top: {Size::Px(84.)}; bottom: 0px; })
        .children(
            flexbox()
                .style(style! { flex-direction: column; width: 100%; gap: {Size::Px(11.)}; })
                .style(style! { padding: {(Size::Px(34.), Size::Px(0.), Size::Px(17.), Size::Px(34.))}; })
                .children((header, panels)),
        )
        .into_node()
}

/// The banner's height, and its height with the actions under the rest.
const BANNER_H: f32 = 134.;
const BANNER_STACKED: f32 = 196.;
const FIGURE_H: f32 = 64.;
/// The charts' panel over the plays on a narrow window.
const CHARTS_STACKED_H: f32 = 300.;

/// How the profile fits its window. Values: a resize lays the page out
/// again, it is not rebuilt.
#[derive(Clone, Copy, PartialEq)]
struct Fit {
    narrow: bool,
    height: f32,
}

impl Fit {
    fn now() -> ReadSignal<Fit> {
        let viewport = mue_macroquad::app::viewport::use_viewport();
        viewport.map(|v| Fit { narrow: v.width < super::widgets::NARROW, height: v.height })
    }

    /// The height of the charts and plays: the rest of the window under the
    /// figures, at least enough for a few plays. On a narrow window the
    /// plays fill a window of their own under the charts.
    fn panels_h(self) -> f32 {
        if self.narrow {
            CHARTS_STACKED_H + 11. + (self.height - 84. - 17.).max(360.)
        } else {
            (self.height - 84. - BANNER_H - 12. - FIGURE_H - 11. - 17.).max(300.)
        }
    }
}

pub fn view() -> Node {
    let target = target();
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(target, |id| match id {
            Some(id) => body(*id),
            None => flexbox().into_node(),
        }))
        .into_node()
}
