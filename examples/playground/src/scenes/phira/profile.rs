//! A player's profile, on one screen: a banner with the avatar, name,
//! badges, RKS, and the bio's first line (the whole bio, Markdown with
//! pictures, opens in a sheet), with Follow and Report (or, on your own,
//! Edit profile, Studio, and Sign out); then the player's figures and
//! their RKS over time beside the best and recent plays, and a mapper's
//! uploaded charts, each opening its song screen.
//!
//! The banner shows a chart cover: the one you chose (see [`super::looks`])
//! on your own profile, else the player's first chart or best play. Behind
//! another player's profile is their first chart's cover. Each profile is
//! its own page on the stack, entering and leaving as a page does.
//!
//! Everything is the player's real data. The RKS line replays their
//! records day by day the way Phira counts RKS (the mean of the best 20
//! plays and the latest 10), ending at their RKS today. Follows stay on
//! this device.
use super::data::{self, ApiChart, Chart, Grade, Page as ApiPage, Pool, Record, State, User, UserStats, play_rks};
use super::i18n::{d, t};
use super::net::{self, Load};
use super::widgets::{
    action, avatar, card, caption, cover, cover_glass, fade_scroll, icon, icon_button, level_pill, notice, panel, rank_badge, rating, segmented, sliding,
    skeleton, skeleton_circle,
};
use super::{Page, Role, bold, digits, flow_as, ink, label, shell, surface};
use mue_components::{system::Palette, *};
use mue_core::prelude::*;
use mue_macroquad::{
    node::NodeHandle,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Styleable, StyleableExt, percent, px, values::Display},
};
use std::{collections::HashMap, rc::Rc};
use taffy::{AlignItems, FlexDirection};

mue::core::local! {
    /// The profiles on the page stack, in its order (one page shows them
    /// all, each in its own layer).
    static PROFILES: Signal<Vec<Shown>> = Scope::null().run(|| signal(Vec::new()));
    /// The profile popped last, drawn while it leaves.
    static LEAVING: Signal<Option<Shown>> = Scope::null().run(|| signal(None));
    static SERIAL: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// One profile on the page stack; `serial` tells apart two visits to the
/// same player.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Shown {
    id: i32,
    serial: u32,
}

fn profiles() -> Signal<Vec<Shown>> {
    PROFILES.with(|p| *p)
}

fn leaving() -> Signal<Option<Shown>> {
    LEAVING.with(|l| *l)
}

/// The covers a profile shows: in its banner, and behind the page.
#[derive(Clone, PartialEq, Default)]
struct Look {
    banner: Option<Rc<Chart>>,
    backdrop: Option<Rc<Chart>>,
}

/// The covers a player may show: their own charts first (a mapper's
/// reward), then the charts of their best and recent plays.
fn cover_choices(uploaded: &Load<Rc<[Rc<Chart>]>>, best: &Load<Rc<[Play]>>, recent: &Load<Rc<[Play]>>) -> Vec<Rc<Chart>> {
    let mut seen = std::collections::HashSet::new();
    let own = uploaded.ready().into_iter().flat_map(|charts| charts.iter().cloned());
    let played = [best, recent].into_iter().filter_map(|plays| plays.ready()).flat_map(|plays| plays.iter().map(|p| p.chart.clone()).collect::<Vec<_>>());
    own.chain(played).filter(|chart| seen.insert(chart.id)).take(24).collect()
}

/// Forget the profiles a previous visit showed.
pub fn reset() {
    profiles().set(Vec::new());
    leaving().set(None);
}

/// Show player `id`'s profile.
///
/// Each profile is its own page on the stack: a profile opened from a song
/// screen opened from a profile goes over both, and Back returns through
/// each in turn.
pub fn open(id: i32) {
    let s = shell();
    if s.busy() {
        return;
    }
    let stack = s.stack.get_clone_untracked();
    let list = profiles().get_clone_untracked();
    // Already showing this player, with nothing over the page.
    if stack.last() == Some(&Page::Profile) && !untracked(super::song::showing) && list.last().map(|p| p.id) == Some(id) {
        return;
    }
    // The song screen waits under the profile and comes back with Back.
    super::song::suspend();
    super::report::close();
    let serial = SERIAL.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    // Profiles no longer on the stack were left another way.
    let on_stack = stack.iter().filter(|&&p| p == Page::Profile).count();
    profiles().update(|list| {
        list.truncate(on_stack);
        list.push(Shown { id, serial });
    });
    leaving().set(None);
    s.push(Page::Profile);
}

/// The profile on top was popped: it leaves in its own layer while the one
/// under it (if any) comes back.
pub fn popped() {
    let mut top = None;
    // One update: between the two writes the layer would be disposed and
    // then rebuilt for its exit, refetching everything it shows.
    mue_core::batch(|| {
        profiles().update(|list| top = list.pop());
        if top.is_some() {
            leaving().set(top);
        }
    });
    let Some(top) = top else { return };
    mue_macroquad::app::runtime::set_timeout(super::PAGE_TIME + 6. * super::STAGGER + 0.05, move || {
        let gone = LEAVING.with(|l| *l);
        if gone.try_get_untracked() == Some(Some(top)) {
            gone.set(None);
        }
    });
}

/// Where profile `shown` stands in the current push or pop. Tracked.
fn role_of(shown: Shown) -> Role {
    let s = shell();
    let stack = s.stack.get_clone();
    if leaving().get() == Some(shown) {
        return Role::at(None, stack.len(), s.leaving.get() == Some(Page::Profile));
    }
    let k = profiles().get_clone().iter().position(|p| *p == shown);
    let position = k.and_then(|k| stack.iter().enumerate().filter(|(_, p)| **p == Page::Profile).nth(k).map(|(i, _)| i));
    Role::at(position, stack.len(), false)
}

/// How much another player's profile covers the page: your background
/// fades out under it. Tracked.
pub fn foreign_alpha() -> f32 {
    let me = data::store().me.get_clone().map(|me| me.id);
    let mut shown = profiles().get_clone();
    shown.extend(leaving().get());
    shown
        .into_iter()
        .filter(|p| Some(p.id) != me)
        .map(|p| super::role_motion(role_of(p), 0).1)
        .fold(0., f32::max)
}

/// A play with its chart, for the lists.
#[derive(Clone, PartialEq)]
pub struct Play {
    record: Record,
    pub chart: Rc<Chart>,
    /// Its share of RKS (best plays), or its own RKS (recent ones).
    rks: f32,
}

fn badge(text: Rc<str>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: 0px 8px; height: 20px; })
        .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
        .children(bold(text, 16.).line_height(20.))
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
        .style(style! { gap: 6px; padding: 0px 13px; height: 39px; })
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
                .style(style! { flex-direction: row; align-items: center; gap: 6px; })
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

/// The banner over its chosen cover: the avatar, name, badges, RKS, and
/// bio, and the actions. It is artwork in both themes: its parts take the
/// dark theme's colors.
fn banner(user: Rc<User>, look: ReadSignal<Look>) -> Node {
    super::on_art_chrome(move || banner_body(user, look))
}

fn banner_body(user: Rc<User>, look: ReadSignal<Look>) -> Node {
    let art = look.map(|l| l.banner);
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
            .style(style! { flex-direction: row; gap: 8px; })
            .children((
                action("pencil", d("edit-profile"), || shell().push(Page::Account)),
                action("upload", d("studio"), || shell().push(Page::Studio)),
                action("log-out", t("profile", "logout"), || {
                    data::sign_out();
                    super::account::reset();
                    super::looks::reset();
                    super::note(super::i18n::now("profile", "logged-out"));
                    shell().pop();
                }),
            ))
            .into_node()
    } else {
        let report_user = user.clone();
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 8px; })
            .children((
                follow_button(user.clone()),
                icon_button("flag", 39., move || super::report::open(super::report::Target::User(report_user.clone()))),
            ))
            .into_node()
    };
    let name: Prop<Rc<str>> = if mine {
        let user = user.clone();
        computed(move |_| super::account::name_of(&user)).into()
    } else {
        Prop::Static(user.name.as_str().into())
    };
    let mut head = vec![
        bold(name, 43.).style(style! { text-overflow: ellipsis; max-width: 100%; }).into_node(),
        flexbox().node_handle(super::tour::spot("profile.rks")).children(super::ranking::rks_pill(user.rks, 21.)).into_node(),
    ];
    head.extend(badges);
    let mut lines: Vec<Node> = vec![
        flexbox().style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; gap: 9px; }).children(head).into_node(),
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
        .style(style! { position: relative; overflow: hidden; border-radius: 7px; width: 100%; flex-shrink: 0; })
        .background(Brush::Solid(Color::from_rgba(30, 36, 48, 255)))
        .children((
            super::looks::fading(art, |chart| cover(chart, false)),
            flexbox().style(style! { position: absolute; inset: 0px; }).background(linear_gradient(
                (0., 0.5),
                (1., 0.5),
                // Darker under the name and under the actions, so any
                // cover keeps them legible.
                [
                    ColorStop::new(0., Color::new(0.04, 0.05, 0.07, 0.94)),
                    ColorStop::new(0.5, Color::new(0.04, 0.05, 0.07, 0.66)),
                    ColorStop::new(1., Color::new(0.04, 0.05, 0.07, 0.84)),
                ],
            )),
            // The actions sit to the right of the rest, or under it on a
            // narrow window.
            flexbox()
                .style(style! { position: relative; width: 100%; })
                .style(style! { flex-direction: {narrow.map(|n| if n { FlexDirection::Column } else { FlexDirection::Row })}; })
                .style(style! { align-items: {narrow.map(|n| Some(if n { AlignItems::FlexStart } else { AlignItems::Center }))}; })
                .style(style! { min-height: {BANNER_H}; gap: 17px; padding: 17px 22px; })
                .children((
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; flex: 1; min-width: 0px; gap: 17px; })
                        .style(style! { align-self: {narrow.map(|n| Some(if n { taffy::AlignSelf::Stretch } else { taffy::AlignSelf::Center }))}; })
                        .children((
                            if mine { super::account::avatar_of(&user, 42.) } else { avatar(user.avatar.as_deref().map(Rc::from), 42.) },
                            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 6px; }).children(lines),
                        )),
                    flexbox().style(style! { flex-shrink: 0; }).children(actions),
                )),
        ))
        .into_node()
}

/// One of the player's figures: an icon, its name, and its value.
fn figure(icon_name: &'static str, name: Prop<Rc<str>>, value: impl Into<Prop<Rc<str>>>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 9px; height: 30px; })
        .children((
            icon(icon_name, 15., ink(0.5)),
            label(name, 18.).color(ink(0.6)).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
            digits(value, 19.),
        ))
        .into_node()
}

/// The player's figures: plays, accuracy, follows, charts, and dates. It
/// takes the room the RKS chart leaves on a tall window, where actions
/// toward the player can join it.
fn stats_panel(user: Rc<User>, stats: Signal<Load<UserStats>>, uploaded: ReadSignal<Load<Rc<[Rc<Chart>]>>>) -> Node {
    let plays = stats.map(|s| Rc::<str>::from(s.ready().map_or("-".into(), |s| s.num_records.to_string())));
    let accuracy = stats.map(|s| Rc::<str>::from(s.ready().and_then(|s| s.accuracy()).map_or("-".into(), |a| format!("{:.2}%", a * 100.))));
    let base = user.follower_count as i64 - i64::from(user.following);
    let followers = computed({
        let user = user.clone();
        move |_| Rc::<str>::from((base + i64::from(data::follows(&user))).to_string())
    });
    let charts = uploaded.map(|u| Rc::<str>::from(u.ready().map_or("-".into(), |c| c.len().to_string())));
    let seen: Rc<str> = data::ago(&user.last_login);
    panel()
        .style(style! { width: 100%; padding: 9px 14px; column-gap: 22px; })
        .style(style! { flex-direction: row; flex-wrap: wrap; align-content: flex-start; })
        .children(
            [
                figure("play", d("plays"), plays),
                figure("target", d("avg-accuracy"), accuracy),
                figure("users", d("followers"), followers),
                figure("user-plus", d("following-count"), Rc::<str>::from(user.following_count.to_string())),
                figure("upload", d("uploaded-charts"), charts),
                figure("clock", d("joined"), data::day(&user.joined)),
                figure("eye", d("last-seen"), seen),
            ]
            .into_iter()
            .map(|f| flexbox().style(style! { flex-direction: column; flex-grow: 1; flex-basis: 40%; min-width: 0px; }).children(f).into_node())
            .collect::<Vec<_>>(),
        )
        .into_node()
}

/// RKS's blue, as on the plays and the RKS line.
const RKS_BLUE: Color = Color { r: 0x7C as f32 / 255., g: 0xB8 as f32 / 255., b: 1., a: 1. };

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
                .style(style! { padding: 11px 12px; gap: 7px; })
                .children((
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; justify-content: flex-end; })
                        .children(segmented(vec![(d("rks-history"), 0), (d("plays-per-day"), 1)], which, 16.)),
                    sliding(which, vec![layer(line), layer(per_day)]),
                )),
        )
        .into_node()
}

fn play_row(index: usize, play: Play) -> Node {
    super::on_art_chrome(move || play_row_body(index, play))
}

fn play_row_body(index: usize, play: Play) -> Node {
    // The row, over its frosted cover, grows into the song screen and gives
    // way to it, as a library row does.
    let row = NodeHandle::new();
    let chart = play.chart.clone();
    let record = play.record.clone();
    let shown = super::song::card_opacity(chart.id);
    // Too narrow for every column (a portrait window), the row leaves out
    // the cover and the accuracy, and the RKS takes the accuracy's place
    // under the score, so the level never runs into the grade.
    let compact = Fit::now().map(|f| f.compact_rows());
    // Shown only in compact rows, or only in full ones.
    let only = move |in_compact: bool| compact.map(move |c| if c == in_compact { Display::Flex } else { Display::None });
    let rks: Rc<str> = Rc::from(format!("{:.2}", play.rks));
    row_card(shown, card()
        .node_handle(row)
        .on_activate(move || {
            if let Some(rect) = row.rect() {
                super::song::open(play.chart.clone(), rect);
            }
        })
        .children((
            cover_glass(&chart),
            flexbox()
                .style(style! { align-items: center; justify-content: center; flex-shrink: 0; width: 25px; })
                .children(bold(Rc::<str>::from(format!("{}", index + 1)), 19.).color(ink(0.5))),
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 73px; height: 41px; })
                .style(style! { display: {only(false)}; })
                .children(cover(&chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 3px; }).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; overflow: hidden; }).children((
                    level_pill(&chart, 14., true),
                    label(data::ago(&record.time), 16.).color(ink(0.5)).style(style! { flex-shrink: 0; }),
                )),
            )),
            rank_badge(record.grade(), 28.),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; gap: 2px; width: 112px; }).children((
                digits(Rc::<str>::from(format!("{:07}", record.score)), 22.),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 4px; }).children((
                    label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 16.)
                        .color(ink(0.65))
                        .style(style! { display: {only(false)}; }),
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: 3px; display: {only(true)}; })
                        .children((digits(rks.clone(), 17.).color(Brush::Solid(RKS_BLUE)), caption("RKS"))),
                    super::song::clear_chip(&record, 13.),
                )),
            )),
            flexbox()
                .style(style! { flex-direction: column; align-items: flex-end; width: 50px; display: {only(false)}; })
                .children((digits(rks, 21.).color(Brush::Solid(RKS_BLUE)), caption("RKS"))),
        )))
}

/// A chart's row in a profile's lists, over its frosted cover: artwork in
/// both themes, built under [`super::on_art_chrome`]. The opacity is on a
/// plain wrapper, not on the card: the card's press transition would make
/// it trail the song screen's art, leaving a frame with neither.
fn row_card(shown: ReadSignal<f32>, card: RippleSurface) -> Node {
    flexbox()
        .style(style! { flex-shrink: 0; width: 100%; })
        .opacity(shown)
        .children(
            card.style(style! { position: relative; overflow: hidden; flex-direction: row; align-items: center; width: 100%; border-radius: 7px; })
                .style(style! { gap: 9px; padding: 6px 7px; }),
        )
        .into_node()
}

fn skeleton_play() -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: 9px; padding: 6px 7px; })
        .children((
            flexbox().width(25.),
            skeleton(Some(73.), 41.),
            flexbox().style(style! { flex: 1; flex-direction: column; gap: 6px; }).children((skeleton(Some(134.), 15.), skeleton(Some(78.), 11.))),
            skeleton_circle(14.),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; gap: 4px; width: 112px; }).children((skeleton(Some(90.), 16.), skeleton(Some(56.), 10.))),
            flexbox().width(50.).children(skeleton(Some(39.), 15.)),
        ))
        .into_node()
}

/// The best or recent plays, with skeletons while loading.
fn plays_list(plays: ReadSignal<Load<Rc<[Play]>>>) -> Node {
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
                    .children(plays.iter().enumerate().map(|(i, p)| play_row(i, p.clone())).collect::<Vec<_>>()),
            )
            .into_node(),
    });
    flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(list).into_node()
}

/// A chart the player uploaded: its cover, name, level, and when it last
/// changed, then its rating; it opens the song screen.
fn chart_row(chart: Rc<Chart>) -> Node {
    super::on_art_chrome(move || chart_row_body(chart))
}

fn chart_row_body(chart: Rc<Chart>) -> Node {
    let row = NodeHandle::new();
    let shown = super::song::card_opacity(chart.id);
    let open = chart.clone();
    row_card(shown, card()
        .node_handle(row)
        .on_activate(move || {
            if let Some(rect) = row.rect() {
                super::song::open(open.clone(), rect);
            }
        })
        .children((
            cover_glass(&chart),
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; width: 73px; height: 41px; })
                .children(cover(&chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 3px; }).children((
                bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; overflow: hidden; }).children((
                    level_pill(&chart, 14., true),
                    label(chart.updated.clone(), 16.).color(ink(0.5)).style(style! { flex-shrink: 0; }),
                )),
            )),
            rating(&chart, 16., false),
        )))
}

/// The charts a player uploaded, newest first.
fn load_charts(id: i32) -> Signal<Load<Rc<[Rc<Chart>]>>> {
    let state = signal(Load::Loading);
    net::get(&format!("/chart?uploader={id}&order=-updated&page=1&pageNum=30"), move |page: Result<ApiPage<ApiChart>, String>| {
        let _ = state.try_set(match page {
            Ok(page) => {
                let charts: Rc<[Rc<Chart>]> = page.results.iter().map(|c| Rc::new(Chart::from_api(c))).collect();
                data::remember(charts.iter().cloned());
                Load::Ready(charts)
            }
            Err(error) => Load::Failed(error.into()),
        });
    });
    state
}

/// The uploaded charts, as the plays' lists show their plays.
fn charts_list(charts: ReadSignal<Load<Rc<[Rc<Chart>]>>>) -> Node {
    let list = keyed(charts, move |charts| match charts {
        Load::Loading => flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .children((0..6).map(|_| skeleton_play()).collect::<Vec<_>>())
            .into_node(),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(charts) if charts.is_empty() => notice("upload", t("common", "list-empty")),
        Load::Ready(charts) => fade_scroll()
            .style(style! { flex: 1; min-height: 0px; width: 100%; })
            .children(
                flexbox()
                    .style(style! { flex-direction: column; width: 100%; })
                    .children(charts.iter().map(|c| chart_row(c.clone())).collect::<Vec<_>>()),
            )
            .into_node(),
    });
    flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(list).into_node()
}

fn plays_panel(best: ReadSignal<Load<Rc<[Play]>>>, recent: ReadSignal<Load<Rc<[Play]>>>, uploaded: ReadSignal<Load<Rc<[Rc<Chart>]>>>) -> Node {
    let showing = signal(0usize);
    let list = move |plays: ReadSignal<Load<Rc<[Play]>>>| -> Box<dyn FnOnce() -> Node> {
        Box::new(move || flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(plays_list(plays)).into_node())
    };
    // A mapper's charts get a third choice once they turn out to exist.
    let mapper = computed(move |_| matches!(uploaded.get_clone(), Load::Ready(charts) if !charts.is_empty()));
    let choices = keyed(mapper, move |&mapper| {
        let mut options = vec![(d("best"), 0), (d("recent"), 1)];
        if mapper {
            options.push((d("uploaded-charts"), 2));
        }
        segmented(options, showing, 18.)
    });
    // How many of the best plays reached each grade.
    let grades = keyed(best, |best| match best {
        Load::Ready(plays) if !plays.is_empty() => {
            let shown = [Grade::Phi, Grade::VFc, Grade::V, Grade::S, Grade::A];
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 9px; })
                .children(
                    shown
                        .iter()
                        .map(|&g| {
                            let n = plays.iter().filter(|p| p.record.grade() == g).count();
                            flexbox()
                                .style(style! { flex-direction: row; align-items: center; gap: 2px; })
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
        .style(style! { width: 100%; height: 100%; padding: 9px 9px; gap: 4px; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { padding: 0px 4px; })
                .children((
                    flexbox().style(style! { flex: 1; }).children(grades),
                    flexbox().style(style! { flex-direction: row; }).children(choices),
                )),
            sliding(showing, vec![list(best), list(recent), Box::new(move || charts_list(uploaded))]),
        ))
        .into_node()
}

/// The best plays behind a player's RKS (their pool).
pub fn load_best(id: i32) -> Signal<Load<Rc<[Play]>>> {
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

fn body(id: i32, role: ReadSignal<Role>) -> Node {
    let user = data::user(id);
    let stats = net::fetch::<UserStats>(&format!("/user/{id}/stats"));
    let best = load_best(id);
    let recent = load_recent(id);
    let uploaded = load_charts(id);
    let choices = computed(move |_| cover_choices(&uploaded.get_clone(), &best.get_clone(), &recent.get_clone()));
    let me = data::store().me;
    let mine = computed(move |_| me.get_clone().is_some_and(|me| me.id == id));
    let looks = super::looks::mine();
    // Your own covers as you chose them; anyone's banner falls back to
    // their first chart or best play, and the page behind another player
    // shows their own first chart.
    let look = computed(move |_| {
        let options = choices.get_clone();
        let own_first = uploaded.get_clone().ready().and_then(|charts| charts.first().cloned());
        if mine.get() {
            Look { banner: looks.banner.get_clone().or_else(|| options.first().cloned()), backdrop: looks.backdrop.get_clone() }
        } else {
            Look { banner: options.first().cloned(), backdrop: own_first }
        }
    });
    // Your background already lies behind every page unless turned off.
    let backdrop = computed(move |_| if mine.get() && looks.everywhere.get() { None } else { look.get_clone().backdrop });
    let header = keyed(user, move |user| match user {
        Load::Ready(user) => flow_as(role, 0, banner(user.clone(), look)).into_node(),
        Load::Loading => flow_as(
            role,
            0,
            flexbox()
                .style(style! { flex-direction: row; align-items: center; border-radius: 7px; flex-shrink: 0; })
                .style(style! { height: {BANNER_H}; gap: 17px; padding: 17px 22px; })
                .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
                .children((
                    skeleton_circle(42.),
                    flexbox().style(style! { flex-direction: column; gap: 8px; }).children((skeleton(Some(168.), 22.), skeleton(Some(134.), 11.))),
                )),
        )
        .into_node(),
        Load::Failed(error) => flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; height: {BANNER_H}; justify-content: center; })
            .children(notice("refresh", error.clone()))
            .into_node(),
    });
    let stats_block = keyed(user, move |user| match user {
        Load::Ready(user) => stats_panel(user.clone(), stats, *uploaded),
        _ => panel().style(style! { width: 100%; height: 132px; }).into_node(),
    });
    let fit = Fit::now();
    // All on one screen: the figures and the RKS chart beside the plays,
    // or all three one under the other on a narrow window.
    let left = flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; gap: 11px; })
        .style(style! { width: {fit.map(|f| if f.narrow { percent(100.) } else { px(504.) })}; })
        .style(style! { height: {fit.map(|f| if f.narrow { mue_macroquad::style::Size::Auto } else { percent(100.) })}; })
        .children((
            flow_as(role, 1, flexbox().style(style! { flex-direction: column; width: 100%; }).children(stats_block)).style(style! { width: 100%; }),
            flow_as(role, 2, charts(best, recent))
                .style(style! { width: 100%; flex: 1; min-height: 0px; max-height: {CHARTS_MAX_H}; })
                .style(style! { height: {fit.map(|f| if f.narrow { px(CHARTS_STACKED_H) } else { mue_macroquad::style::Size::Auto })}; }),
        ));
    let panels = flexbox()
        .style(style! { width: 100%; flex: 1; min-height: 0px; gap: 11px; })
        .style(style! { flex-direction: {fit.map(|f| if f.narrow { FlexDirection::Column } else { FlexDirection::Row })}; })
        .children((left, flow_as(role, 3, plays_panel(*best, *recent, *uploaded)).style(style! { flex: 1; min-height: 240px; min-width: 0px; })));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            // The chosen cover behind the page, blurred and faint, coming
            // and going with the page.
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .opacity(computed(move |_| 0.45 * super::role_motion(role.get(), 0).1))
                .children(super::looks::fading(backdrop, |chart| super::widgets::blurred_cover(chart, 0.35))),
            flexbox()
                .style(style! { position: absolute; left: 0px; right: 0px; top: 84px; bottom: 0px; flex-direction: column; gap: 11px; })
                .style(style! { padding: 0px 34px 17px 34px; })
                .children((header, panels)),
        ))
        .into_node()
}

/// The banner's least height.
const BANNER_H: f32 = 118.;
/// The RKS chart's panel over the plays on a narrow window.
const CHARTS_STACKED_H: f32 = 220.;
/// The RKS chart's tallest; a taller window gives the figures the room.
const CHARTS_MAX_H: f32 = 420.;

/// How the profile fits its window. Values: a resize lays the page out
/// again, it is not rebuilt.
#[derive(Clone, Copy, PartialEq)]
struct Fit {
    narrow: bool,
    width: f32,
    height: f32,
}

impl Fit {
    fn now() -> ReadSignal<Fit> {
        let viewport = mue_macroquad::app::viewport::use_viewport();
        viewport.map(|v| Fit { narrow: v.width < super::widgets::NARROW, width: v.width, height: v.height })
    }

    /// Whether the plays' panel is too narrow for all of a row's columns.
    fn compact_rows(self) -> bool {
        let page = self.width - 68.;
        let panel = if self.narrow { page } else { page - 504. - 11. };
        panel < 480.
    }

}

pub fn view() -> Node {
    let shown = computed(|_| {
        let mut list = profiles().get_clone();
        list.extend(leaving().get());
        Rc::<[Shown]>::from(list)
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(map_keyed(shown, |p| *p, |p| layer(*p)))
        .into_node()
}

/// One profile's layer: drawn while it takes part in the frame, and
/// pressable only on top.
fn layer(shown: Shown) -> Node {
    let role = computed(move |_| role_of(shown));
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .display(role.map(|r| if r == Role::Hidden { Display::None } else { Display::Flex }))
        .pointer_events(role.map(|r| {
            if r == Role::Top { mue_macroquad::input::hit_test::PointerEvents::BoxNone } else { mue_macroquad::input::hit_test::PointerEvents::None }
        }))
        .children(body(shown.id, role))
        .into_node()
}
