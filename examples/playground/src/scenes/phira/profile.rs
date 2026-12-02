//! A player's profile, laid out like osu! and BeatLeader profiles: a banner
//! with the avatar, name, badges, and bio, and Follow (or, on your own,
//! Studio and Sign out); a strip of figures; the RKS of recent plays on a
//! chart and the grades of the best plays; and the best and recent plays,
//! each opening its song screen.
//!
//! Any player opens here: tap an avatar on a leaderboard or an uploader.
//! Follows stay on this device.
use super::data::{self, Chart, Grade, Pool, Record, User, UserStats, play_rks};
use super::net::{self, Load};
use super::widgets::{
    avatar, card, caption, cover, fade_scroll, icon, icon_button, level_pill, notice, panel, rank_badge, segmented, skeleton,
    skeleton_circle,
};
use super::{Page, block, bold, digits, label, shell, slate, u, white};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::NodeHandle,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

thread_local! {
    /// The player on the profile page.
    static TARGET: Signal<Option<i32>> = Scope::null().run(|| signal(None));
}

fn target() -> Signal<Option<i32>> {
    TARGET.with(|t| *t)
}

/// Show player `id`'s profile.
pub fn open(id: i32) {
    super::song::dismiss();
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
        .style(style! { align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(u(0.014), Size::Px(0.))}; })
        .height(u(0.036))
        .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
        .children(bold(text, 0.36))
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
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {u(0.01)}; padding: {(u(0.024), Size::Px(0.))}; })
        .height(u(0.07))
        .background(following.map(|on| if on { Brush::Solid(Color::new(1., 1., 1., 0.14)) } else { white(1.) }))
        .on_activate(move || {
            let next = !following.get_untracked();
            data::store().following.update(|map| {
                Rc::make_mut(map).insert(id, next);
            });
        })
        .children(keyed(following, move |&on| {
            let ink = if on { white(1.) } else { super::chosen_text() };
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(u(0.01))
                .children((
                    icon(if on { "user-check" } else { "user-plus" }, 0.03, ink.clone()),
                    label(if on { "Following" } else { "Follow" }, 0.44).color(ink.clone()),
                    label(Rc::<str>::from(format!("{}", base + i64::from(on))), 0.44).color(ink).style(style! { opacity: 0.6; }),
                ))
                .into_node()
        }))
        .into_node()
}

fn action(name: &'static str, text: &'static str, run: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {u(0.01)}; padding: {(u(0.022), Size::Px(0.))}; })
        .height(u(0.07))
        .background(Brush::Solid(Color::new(1., 1., 1., 0.14)))
        .on_activate(run)
        .children((icon(name, 0.03, white(1.)), label(text, 0.44)))
        .into_node()
}

/// The banner: art from the best play, the avatar, name, badges, dates,
/// bio, and the actions.
fn banner(user: Rc<User>, art: ReadSignal<Option<Rc<Chart>>>) -> Node {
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
            .gap(u(0.014))
            .children((
                action("upload", "Studio", || shell().push(Page::Studio)),
                action("log-out", "Sign out", || {
                    data::sign_out();
                    shell().pop();
                }),
            ))
            .into_node()
    } else {
        let report_user = user.clone();
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(u(0.014))
            .children((
                follow_button(user.clone()),
                icon_button("flag", 0.07, move || super::report::open(super::report::Target::User(report_user.clone()))),
            ))
            .into_node()
    };
    let today = data::today();
    let seen = data::days_between(&user.last_login, &today);
    let mut lines: Vec<Node> = vec![
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-wrap: wrap; })
            .gap(u(0.012))
            .children({
                let mut row = vec![bold(user.name.as_str(), 0.95).into_node()];
                row.extend(badges);
                row
            })
            .into_node(),
        flexbox()
            .style(style! { flex-direction: row; align-items: center; })
            .gap(u(0.024))
            .children((
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.008)).children((
                    icon("clock", 0.024, white(0.55)),
                    label(Rc::<str>::from(format!("Joined {}", data::day(&user.joined))), 0.38).color(white(0.65)),
                )),
                label(
                    Rc::<str>::from(if seen <= 0 { "Online today".to_string() } else { format!("Seen {} ago", data::ago(&user.last_login)) }),
                    0.38,
                )
                .color(white(0.65)),
            ))
            .into_node(),
    ];
    if let Some(bio) = user.bio.as_deref().filter(|b| !b.trim().is_empty()) {
        lines.push(label(bio.trim(), 0.42).color(white(0.8)).style(style! { text-overflow: ellipsis; }).into_node());
    }
    flexbox()
        .style(style! { position: absolute; overflow: hidden; border-radius: {u(0.012)}; })
        .style(style! { left: {u(0.06)}; right: {u(0.06)}; top: {u(0.15)}; height: {u(0.25)}; })
        .background(Brush::Solid(Color::from_rgba(30, 36, 48, 255)))
        .children((
            keyed(art, |chart| match chart {
                Some(chart) => cover(chart, false),
                None => flexbox().into_node(),
            }),
            flexbox().style(style! { position: absolute; inset: 0px; }).background(linear_gradient(
                (0., 0.5),
                (1., 0.5),
                [ColorStop::new(0., Color::new(0.04, 0.05, 0.07, 0.92)), ColorStop::new(1., Color::new(0.04, 0.05, 0.07, 0.55))],
            )),
            flexbox()
                .style(style! { position: absolute; inset: 0px; flex-direction: row; align-items: center; })
                .style(style! { gap: {u(0.03)}; padding: {(u(0.04), u(0.03))}; })
                .children((
                    avatar(user.avatar.as_deref().map(Rc::from), 0.075),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(u(0.008)).children(lines),
                    actions,
                )),
        ))
        .into_node()
}

fn figure(name: &'static str, value: impl Into<Prop<Rc<str>>>, size: f32) -> Node {
    flexbox()
        .style(style! { flex-direction: column; flex: 1; min-width: 0px; })
        .gap(u(0.004))
        .children((caption(name), digits(value, size)))
        .into_node()
}

/// RKS, plays, accuracy, and follows.
fn figures(user: Rc<User>, stats: Signal<Load<UserStats>>) -> Node {
    let plays = stats.map(|s| Rc::<str>::from(s.ready().map_or("–".into(), |s| s.num_records.to_string())));
    let accuracy = stats.map(|s| Rc::<str>::from(s.ready().map_or("–".into(), |s| format!("{:.2}%", s.avg_accuracy * 100.))));
    let base = user.follower_count as i64 - i64::from(user.following);
    let followers = computed({
        let user = user.clone();
        move |_| Rc::<str>::from((base + i64::from(data::follows(&user))).to_string())
    });
    panel()
        .style(style! { position: absolute; flex-direction: row; align-items: flex-end; })
        .style(style! { left: {u(0.06)}; right: {u(0.06)}; top: {u(0.42)}; height: {u(0.1)}; padding: {(u(0.03), Size::Px(0.))}; gap: {u(0.02)}; })
        .children((
            figure("RKS", Rc::<str>::from(format!("{:.2}", user.rks)), 0.8),
            figure("PLAYS", plays, 0.6),
            figure("AVG ACCURACY", accuracy, 0.6),
            figure("FOLLOWERS", followers, 0.6),
            figure("FOLLOWING", Rc::<str>::from(user.following_count.to_string()), 0.6),
        ))
        .into_node()
}

/// RKS of the latest plays, oldest first, on a line chart.
fn rks_chart(recent: ReadSignal<Load<Rc<[Play]>>>) -> Node {
    let body = keyed(recent, |recent| match recent {
        Load::Loading => skeleton(None, 0.22),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(plays) if plays.len() < 2 => notice("leaderboard", "Not enough plays yet"),
        Load::Ready(plays) => {
            let mut plays: Vec<&Play> = plays.iter().collect();
            plays.sort_by(|a, b| a.record.time.cmp(&b.record.time));
            let labels: Vec<Rc<str>> = plays.iter().map(|p| Rc::from(p.record.time.get(5..10).unwrap_or(""))).collect();
            let data = chart_data(labels)
                .series(chart_series("Play RKS", plays.iter().map(|p| p.rks)).area(true).color(Color::from_rgba(0x7C, 0xB8, 0xFF, 255)))
                .series(
                    chart_series("Difficulty", plays.iter().map(|p| p.chart.difficulty))
                        .color(Color::new(1., 1., 1., 0.35)),
                );
            line_chart(data)
                .format(|v| format!("{v:.1}"))
                .labels(5)
                .grid_color(white(0.08))
                .label_color(white(0.5))
                .tooltip_background(slate(1.))
                .style(style! { flex: 1; min-height: 0px; color: #ffffff; })
                .into_node()
        }
    });
    panel()
        .style(style! { flex: 1; min-height: 0px; })
        .style(style! { padding: {(u(0.024), u(0.02))}; gap: {u(0.008)}; })
        .children((caption("RECENT PLAYS"), flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(body)))
        .into_node()
}

/// How many best plays reached each grade, as a bar and counts.
fn grades(best: ReadSignal<Load<Rc<[Play]>>>) -> Node {
    let body = keyed(best, |best| match best {
        Load::Ready(plays) if !plays.is_empty() => {
            let shown = [Grade::Phi, Grade::VFc, Grade::V, Grade::S, Grade::A, Grade::B];
            let counts: Vec<(Grade, usize)> = shown
                .iter()
                .map(|&g| (g, plays.iter().filter(|p| p.record.grade() == g).count()))
                .collect();
            let total = plays.len().max(1);
            let bar = counts
                .iter()
                .filter(|(_, n)| *n > 0)
                .map(|&(g, n)| {
                    flexbox()
                        .style(style! { height: 100%; })
                        .style(style! { flex-grow: {n as f32 / total as f32}; })
                        .background(Brush::Solid(g.color()))
                        .into_node()
                })
                .collect::<Vec<_>>();
            flexbox()
                .style(style! { flex-direction: column; })
                .gap(u(0.014))
                .children((
                    flexbox().style(style! { flex-direction: row; overflow: hidden; border-radius: 999px; }).height(u(0.012)).children(bar),
                    flexbox()
                        .style(style! { flex-direction: row; justify-content: space-between; })
                        .children(
                            counts
                                .iter()
                                .map(|&(g, n)| {
                                    flexbox()
                                        .style(style! { flex-direction: row; align-items: center; })
                                        .gap(u(0.006))
                                        .children((rank_badge(g, 0.04), digits(Rc::<str>::from(n.to_string()), 0.42)))
                                        .into_node()
                                })
                                .collect::<Vec<_>>(),
                        ),
                ))
                .into_node()
        }
        Load::Loading => skeleton(None, 0.05),
        _ => flexbox().into_node(),
    });
    panel()
        .style(style! { flex-shrink: 0; })
        .style(style! { padding: {(u(0.024), u(0.02))}; gap: {u(0.012)}; })
        .children((caption("BEST PLAYS BY GRADE"), body))
        .into_node()
}

fn play_row(index: usize, play: Play, best: bool) -> Node {
    let handle = NodeHandle::new();
    let chart = play.chart.clone();
    let record = play.record.clone();
    card()
        .node_handle(handle)
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {u(0.01)}; })
        .style(style! { gap: {u(0.016)}; padding: {(u(0.012), u(0.01))}; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::song::open(play.chart.clone(), rect);
            }
        })
        .children((
            digits(Rc::<str>::from(if best { format!("{}", index + 1) } else { String::new() }), 0.42).color(white(0.5)).width(u(0.045)),
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {u(0.006)}; })
                .width(u(0.13))
                .height(u(0.074))
                .children(cover(&chart, false)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(u(0.006)).children((
                bold(chart.name.clone(), 0.5).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.01)).children((
                    level_pill(&chart, 0.32, true),
                    label(data::ago(&record.time), 0.34).color(white(0.5)),
                )),
            )),
            rank_badge(record.grade(), 0.05),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(u(0.004)).width(u(0.2)).children((
                digits(Rc::<str>::from(format!("{:07}", record.score)), 0.5),
                flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.008)).children((
                    label(Rc::<str>::from(format!("{:.2}%", record.accuracy * 100.)), 0.34).color(white(0.65)),
                    super::song::clear_chip(&record, 0.28),
                )),
            )),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).width(u(0.09)).children((
                digits(Rc::<str>::from(format!("{:.2}", play.rks)), 0.46).color(Brush::Solid(Color::from_rgba(0x7C, 0xB8, 0xFF, 255))),
                caption("RKS"),
            )),
        ))
        .into_node()
}

fn skeleton_play() -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {u(0.016)}; padding: {(u(0.012), u(0.01))}; })
        .children((
            flexbox().width(u(0.045)),
            skeleton(Some(0.13), 0.074),
            flexbox().style(style! { flex: 1; flex-direction: column; }).gap(u(0.01)).children((skeleton(Some(0.24), 0.026), skeleton(Some(0.14), 0.02))),
            skeleton_circle(0.025),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; }).gap(u(0.008)).width(u(0.2)).children((skeleton(Some(0.16), 0.028), skeleton(Some(0.1), 0.018))),
            flexbox().width(u(0.09)).children(skeleton(Some(0.07), 0.026)),
        ))
        .into_node()
}

fn plays_panel(best: ReadSignal<Load<Rc<[Play]>>>, recent: ReadSignal<Load<Rc<[Play]>>>) -> Node {
    let showing = signal(true);
    let list = keyed(computed(move |_| if showing.get() { (true, best.get_clone()) } else { (false, recent.get_clone()) }), |(is_best, plays)| match plays {
        Load::Loading => flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .children((0..6).map(|_| skeleton_play()).collect::<Vec<_>>())
            .into_node(),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(plays) if plays.is_empty() => notice("leaderboard", "No plays yet"),
        Load::Ready(plays) => fade_scroll()
            .style(style! { flex: 1; min-height: 0px; width: 100%; })
            .children(
                flexbox()
                    .style(style! { flex-direction: column; width: 100%; })
                    .children(plays.iter().enumerate().map(|(i, p)| play_row(i, p.clone(), *is_best)).collect::<Vec<_>>()),
            )
            .into_node(),
    });
    panel()
        .style(style! { position: absolute; })
        .style(style! { left: {u(0.98)}; right: {u(0.06)}; top: {u(0.54)}; bottom: {u(0.03)}; padding: {(u(0.016), u(0.016))}; gap: {u(0.008)}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .style(style! { padding: {(u(0.008), Size::Px(0.))}; })
                .children((flexbox().style(style! { flex: 1; }), segmented(&[("Best", true), ("Recent", false)], showing, 0.4))),
            flexbox().style(style! { flex: 1; min-height: 0px; flex-direction: column; }).children(list),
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

/// The latest plays (two pages).
fn load_recent(id: i32) -> Signal<Load<Rc<[Play]>>> {
    let state = signal(Load::Loading);
    net::get(&format!("/record?player={id}&page=1"), move |first: Result<Vec<Record>, String>| {
        let first = match first {
            Ok(records) => records,
            Err(error) => {
                let _ = state.try_set(Load::Failed(error.into()));
                return;
            }
        };
        net::get(&format!("/record?player={id}&page=2"), move |second: Result<Vec<Record>, String>| {
            let mut records = first;
            records.extend(second.unwrap_or_default());
            let charts = records.iter().map(|r| r.chart).collect::<Vec<_>>();
            let mut unique = charts.clone();
            unique.sort_unstable();
            unique.dedup();
            data::charts_by_id(unique, move |_| {
                let plays: Rc<[Play]> = records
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
    });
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
            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
            .children((block(Page::Profile, 0, banner(user.clone(), art)), block(Page::Profile, 1, figures(user.clone(), stats))))
            .into_node(),
        Load::Loading => flexbox()
            .style(style! { position: absolute; flex-direction: row; align-items: center; border-radius: {u(0.012)}; })
            .style(style! { left: {u(0.06)}; right: {u(0.06)}; top: {u(0.15)}; height: {u(0.25)}; gap: {u(0.03)}; padding: {(u(0.04), u(0.03))}; })
            .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
            .children((
                skeleton_circle(0.075),
                flexbox().style(style! { flex-direction: column; }).gap(u(0.014)).children((skeleton(Some(0.3), 0.04), skeleton(Some(0.24), 0.02))),
            ))
            .into_node(),
        Load::Failed(error) => flexbox()
            .style(style! { position: absolute; left: 0px; right: 0px; top: {u(0.3)}; })
            .children(notice("refresh", error.clone()))
            .into_node(),
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            header,
            block(
                Page::Profile,
                2,
                flexbox()
                    .style(style! { position: absolute; flex-direction: column; })
                    .style(style! { left: {u(0.06)}; width: {u(0.9)}; top: {u(0.54)}; bottom: {u(0.03)}; gap: {u(0.016)}; })
                    .children((grades(*best), rks_chart(*recent))),
            ),
            block(Page::Profile, 3, plays_panel(*best, *recent)),
        ))
        .into_node()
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
