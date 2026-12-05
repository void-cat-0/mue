//! Player rankings, laid out like osu!'s and BeatLeader's: Phira's tab
//! column (Global, Following, Language), a search field and the order, a
//! podium for the first three, and a table of players with their rank
//! movement, language, accuracy, plays, followers, and RKS on its colour
//! tier; your own row stays pinned at the bottom.
//!
//! Phira has no ranking endpoint, so the demo gathers players from the
//! leaderboards of the hardest ranked charts and the popular ones, reads
//! each player (`/user/{id}`, with their real RKS and language), and ranks
//! them. Following lists the players you follow (`/user?followedBy=`) and
//! follows made here. Rank movement is made up; everything else is real.
use super::data::{self, Page as ApiPage, User, UserStats};
use super::i18n::{LANGUAGES, d, t};
use super::net::{self, Load};
use super::widgets::{avatar, caption, card, fade_scroll, icon, notice, segmented, skeleton, skeleton_circle};
use super::{Page, animate_for, block, bold, cubic_out, digits, ink, label, now, paper, progress, shade, tabs_view_with_header};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::when,
    paint::{
        color::Color,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{FontSize, Size, Styleable, StyleableExt, Transform, TransformOp},
};
use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Rows built at a time; more as the table nears its end.
const BATCH: usize = 20;
/// The table's columns, in units: rank, movement, language, accuracy,
/// plays, followers, RKS. The name takes what is left.
const COL_RANK: f32 = 45.;
const COL_MOVE: f32 = 28.;
const COL_LANGUAGE: f32 = 73.;
const COL_ACCURACY: f32 = 67.;
const COL_PLAYS: f32 = 56.;
const COL_FOLLOWERS: f32 = 67.;
const COL_RKS: f32 = 78.;
/// The gap between columns, and the rows' side padding.
const COL_GAP: f32 = 9.;
const ROW_PAD: f32 = 10.;

mue::core::local! {
    /// The players found on the charts' leaderboards.
    static POOL: RefCell<Option<Signal<Load<Rc<[Rc<User>]>>>>> = const { RefCell::new(None) };
    static STATS: RefCell<HashMap<i32, Signal<Load<UserStats>>>> = RefCell::default();
}

/// Forget the players a previous visit gathered.
pub fn reset() {
    POOL.with_borrow_mut(|pool| *pool = None);
}

#[derive(Deserialize)]
struct Row {
    player: i32,
}

#[derive(Deserialize)]
struct ChartId {
    id: i32,
}

/// Read players `ids`, then hand over those that loaded.
fn read_players(ids: Vec<i32>, done: impl FnOnce(Vec<Rc<User>>) + 'static) {
    if ids.is_empty() {
        done(Vec::new());
        return;
    }
    let left = Rc::new(std::cell::Cell::new(ids.len()));
    let found = Rc::new(RefCell::new(Vec::new()));
    let done = Rc::new(RefCell::new(Some(done)));
    for id in ids {
        let (left, found, done) = (left.clone(), found.clone(), done.clone());
        net::get(&format!("/user/{id}"), move |user: Result<User, String>| {
            if let Ok(user) = user {
                let user = Rc::new(user);
                data::offer_user(user.clone());
                found.borrow_mut().push(user);
            }
            left.set(left.get() - 1);
            if left.get() == 0
                && let Some(done) = done.borrow_mut().take()
            {
                done(std::mem::take(&mut *found.borrow_mut()));
            }
        });
    }
}

/// The players on the leaderboards of the hardest ranked charts and the
/// popular ones, read once for the scene.
fn pool() -> Signal<Load<Rc<[Rc<User>]>>> {
    if let Some(pool) = POOL.with_borrow(|pool| *pool) {
        return pool;
    }
    let slot: Signal<Load<Rc<[Rc<User>]>>> = Scope::null().run(|| signal(Load::Loading));
    POOL.with_borrow_mut(|pool| *pool = Some(slot));
    let charts: Rc<RefCell<Vec<i32>>> = Rc::default();
    let lists = Rc::new(std::cell::Cell::new(2));
    let gather = move |charts: Vec<i32>| {
        let left = Rc::new(std::cell::Cell::new(charts.len()));
        let players: Rc<RefCell<Vec<i32>>> = Rc::default();
        if charts.is_empty() {
            slot.set(Load::Failed(Rc::from("No charts")));
            return;
        }
        for chart in charts {
            let (left, players) = (left.clone(), players.clone());
            net::get(&format!("/record/list15/{chart}"), move |rows: Result<Vec<Row>, String>| {
                if let Ok(rows) = rows {
                    let mut players = players.borrow_mut();
                    for row in rows {
                        if !players.contains(&row.player) {
                            players.push(row.player);
                        }
                    }
                }
                left.set(left.get() - 1);
                if left.get() > 0 {
                    return;
                }
                let mut ids = std::mem::take(&mut *players.borrow_mut());
                ids.truncate(90);
                if let Some(me) = data::store().me.get_clone_untracked()
                    && !ids.contains(&me.id)
                {
                    ids.push(me.id);
                }
                read_players(ids, move |users| {
                    if users.is_empty() {
                        slot.set(Load::Failed(Rc::from("No players")));
                    } else {
                        slot.set(Load::Ready(users.into()));
                    }
                });
            });
        }
    };
    let gather = Rc::new(RefCell::new(Some(gather)));
    for path in [
        "/chart?type=0&order=-difficulty&division=regular&page=1&pageNum=8",
        "/chart/popular?page=1&pageNum=6",
    ] {
        let (charts, lists, gather) = (charts.clone(), lists.clone(), gather.clone());
        net::get(path, move |page: Result<ApiPage<ChartId>, String>| {
            match page {
                Ok(page) => charts.borrow_mut().extend(page.results.iter().map(|c| c.id)),
                Err(error) if lists.get() == 1 && charts.borrow().is_empty() => {
                    slot.set(Load::Failed(error.into()));
                    gather.borrow_mut().take();
                }
                Err(_) => {}
            }
            lists.set(lists.get() - 1);
            if lists.get() == 0
                && let Some(gather) = gather.borrow_mut().take()
            {
                let mut ids = std::mem::take(&mut *charts.borrow_mut());
                ids.dedup();
                gather(ids);
            }
        });
    }
    slot
}

/// The players you follow, with follows changed here, and yourself.
fn following() -> Signal<Load<Rc<[Rc<User>]>>> {
    let slot = signal(Load::Loading);
    let me = data::store().me.get_clone_untracked();
    let local: Vec<i32> = data::store().following.get_clone_untracked().iter().filter(|(_, on)| **on).map(|(id, _)| *id).collect();
    let finish = move |mut users: Vec<Rc<User>>| {
        // Follows taken back here leave the list.
        let unfollowed = data::store().following.get_clone_untracked();
        users.retain(|user| unfollowed.get(&user.id) != Some(&false));
        let _ = slot.try_set(Load::Ready(users.into()));
    };
    match me {
        Some(me) => net::get(&format!("/user?followedBy={}&page=1&pageNum=60", me.id), move |page: Result<ApiPage<User>, String>| {
            let mut users: Vec<Rc<User>> = page.map(|p| p.results.into_iter().map(Rc::new).collect()).unwrap_or_default();
            for user in &users {
                data::offer_user(user.clone());
            }
            users.push(me.clone());
            let missing: Vec<i32> = local.into_iter().filter(|id| !users.iter().any(|u| u.id == *id)).collect();
            read_players(missing, move |more| {
                users.extend(more);
                finish(users);
            });
        }),
        None => read_players(local, finish),
    }
    slot
}

fn stats(id: i32) -> Signal<Load<UserStats>> {
    if let Some(found) = STATS.with_borrow(|s| s.get(&id).copied()) {
        return found;
    }
    let slot = Scope::null().run(|| net::fetch::<UserStats>(&format!("/user/{id}/stats")));
    STATS.with_borrow_mut(|s| s.insert(id, slot));
    slot
}

/// RKS on its colour tier, from green through blue, purple, orange, and
/// red to gold.
fn tier(rks: f32) -> Brush {
    let rgb = |r, g, b| Brush::Solid(Color::from_rgba(r, g, b, 255));
    match rks {
        x if x >= 16. => linear_gradient((0., 0.), (1., 1.), [ColorStop::new(0., Color::from_rgba(0xFF, 0xD8, 0x6B, 255)), ColorStop::new(1., Color::from_rgba(0xE0, 0x8A, 0x2E, 255))]),
        x if x >= 15. => rgb(0xE0, 0x47, 0x3A),
        x if x >= 13.5 => rgb(0xF0, 0x8A, 0x3C),
        x if x >= 12. => rgb(0xB4, 0x6C, 0xF0),
        x if x >= 10. => rgb(0x3C, 0x8D, 0xDB),
        x if x >= 7. => rgb(0x3B, 0xB0, 0x8F),
        _ => rgb(0x6E, 0x78, 0x86),
    }
}

fn rks_pill(rks: f32, size: f32) -> Node {
    flexbox()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(size * 0.45), Size::Px(0.))}; })
        .height(Size::Px(size * 1.0625))
        .background(tier(rks))
        .children(digits(Rc::<str>::from(format!("{rks:.2}")), size).color(paper(1.)))
        .into_node()
}

/// How far player `id` moved this week: made up, steady for the day.
fn movement(id: i32, rank: usize) -> i32 {
    let today = data::days_between("2026-01-01", &data::today()).unsigned_abs() as u32;
    let roll = data::noise(id.unsigned_abs().wrapping_mul(31).wrapping_add(today / 7));
    if roll < 0.35 {
        return 0;
    }
    let size = (data::noise(id.unsigned_abs() + 7) * 6.) as i32 + 1;
    let up = roll > 0.62;
    if up { size.min(rank as i32 - 1) } else { -size }
}

fn movement_mark(change: i32) -> Node {
    let (name, color) = match change {
        0 => ("minus", ink(0.3)),
        c if c > 0 => ("arrow-up", Brush::Solid(Color::from_rgba(0x5E, 0xD0, 0x7C, 255))),
        _ => ("arrow-down", Brush::Solid(Color::from_rgba(0xF0, 0x5A, 0x5A, 255))),
    };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(Size::Px(1.))
        .width(Size::Px(COL_MOVE))
        .children((
            icon(name, 11., color.clone()),
            label(Rc::<str>::from(if change == 0 { String::new() } else { change.abs().to_string() }), 14.).color(color),
        ))
        .into_node()
}

/// A language's name ("简体中文"), or its code.
fn language_name(code: &str) -> Rc<str> {
    Rc::from(LANGUAGES.iter().find(|(id, _)| *id == code).map_or(code, |(_, name)| *name))
}

fn badge_of(user: &User) -> Option<Rc<str>> {
    user.badges.first().map(|b| Rc::from(user.badge_names.get(b).map_or(b.as_str(), String::as_str)))
}

/// One of the first three, on its step of the podium.
fn podium_card(rank: usize, user: Rc<User>, order: usize, shown: Signal<f32>) -> Node {
    let medal = match rank {
        1 => Color::from_rgba(0xF5, 0xC4, 0x51, 255),
        2 => Color::from_rgba(0xC9, 0xD1, 0xDA, 255),
        _ => Color::from_rgba(0xD8, 0x8E, 0x5A, 255),
    };
    let lift = if rank == 1 { 0. } else { 17. };
    let motion = computed(move |_| {
        let e = cubic_out(progress(shown.get() + order as f32 * 0.06, 0.7));
        (34. * (1. - e), e)
    });
    let id = user.id;
    flexbox()
        .style(style! {
            flex: 1; min-width: 0px; flex-direction: column; max-width: {Size::Px(246.)};
            opacity: {motion.map(|(_, a)| a)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))]))};
        })
        .style(style! { padding-top: {Size::Px(lift)}; })
        .children(
            card()
                .style(style! { flex: 1; flex-direction: column; align-items: center; justify-content: center; overflow: hidden; border-radius: {Size::Px(7.)}; })
                .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(9.), Size::Px(10.))}; })
                .background(linear_gradient(
                    (0.5, 0.),
                    (0.5, 1.),
                    [ColorStop::new(0., Color { a: if rank == 1 { 0.34 } else { 0.24 }, ..medal }), ColorStop::new(1., Color { a: 0.04, ..medal })],
                ))
                .on_activate(move || super::profile::open(id))
                .children((
                    flexbox().style(style! { position: relative; flex-shrink: 0; }).children((
                        flexbox()
                            .style(style! { border-radius: 999px; padding: {(Size::Px(2.),)}; })
                            .background(Brush::Solid(medal))
                            .children(avatar(user.avatar.as_deref().map(Rc::from), if rank == 1 { 24. } else { 20. })),
                        flexbox()
                            .style(style! { position: absolute; align-items: center; justify-content: center; border-radius: 999px; })
                            .style(style! { right: {Size::Px(-3.)}; bottom: {Size::Px(-2.)}; })
                            .width(Size::Px(18.))
                            .height(Size::Px(18.))
                            .background(Brush::Solid(medal))
                            .children(bold(Rc::<str>::from(rank.to_string()), 19.).color(Brush::Solid(Color::new(0.1, 0.1, 0.12, 1.)))),
                    )),
                    bold(user.name.as_str(), 22.).style(style! { text-overflow: ellipsis; max-width: 100%; }),
                    rks_pill(user.rks, 19.),
                )),
        )
        .into_node()
}

/// A right-aligned cell `width` px wide.
fn right_cell(width: f32, content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; justify-content: flex-end; flex-shrink: 0; })
        .width(Size::Px(width))
        .children(content)
        .into_node()
}

/// A number, right-aligned; a placeholder while it loads.
fn stat_cell(value: ReadSignal<Option<Rc<str>>>, width: f32) -> Node {
    right_cell(
        width,
        keyed(value, |value| match value {
            Some(value) => label(value.clone(), 19.).color(ink(0.8)).into_node(),
            None => skeleton(Some(34.), 11.),
        }),
    )
}

/// A player's row: rank, movement, avatar, name, language, accuracy,
/// plays, followers, and RKS.
fn player_row(rank: usize, user: Rc<User>, order: usize, shown: Signal<f32>, mine: bool) -> Node {
    let id = user.id;
    let figures = stats(id);
    let accuracy = figures.map(|s| s.ready().map(|s| Rc::<str>::from(s.accuracy().map_or("-".into(), |a| format!("{:.2}%", a * 100.)))));
    let plays = figures.map(|s| s.ready().map(|s| data::compact(s.num_records as u64)));
    let motion = computed(move |_| {
        let e = cubic_out(progress(shown.get() + order.min(12) as f32 * 0.04, 0.7));
        (28. * (1. - e), e)
    });
    let mut name_row = vec![bold(user.name.as_str(), 22.).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }).into_node()];
    if let Some(badge) = badge_of(&user) {
        name_row.push(
            flexbox()
                .style(style! { align-items: center; border-radius: 999px; flex-shrink: 0; padding: {(Size::Px(6.), Size::Px(0.))}; })
                .height(Size::Px(16.))
                .background(Brush::Solid(Color::from_rgba(0x5C, 0x7C, 0xFA, 255)))
                .children(bold(badge, 14.).line_height(Size::Px(16.)).color(paper(1.)))
                .into_node(),
        );
    }
    flexbox()
        .style(style! {
            flex-shrink: 0; width: 100%;
            opacity: {motion.map(|(_, a)| a)};
            transform: {motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))]))};
        })
        .children(
            card()
                .style(style! { flex-direction: row; align-items: center; width: 100%; border-radius: {Size::Px(7.)}; })
                .style(style! { gap: {Size::Px(COL_GAP)}; padding: {(Size::Px(ROW_PAD), Size::Px(6.))}; })
                .background(if mine { Brush::Solid(Color::new(0.36, 0.48, 0.98, 0.2)) } else if rank % 2 == 0 { ink(0.03) } else { shade(0.) })
                .on_activate(move || super::profile::open(id))
                .children((
                    digits(Rc::<str>::from(if rank == 0 { "–".to_string() } else { format!("#{rank}") }), 22.).color(ink(if rank <= 3 { 1. } else { 0.6 })).width(Size::Px(COL_RANK)),
                    movement_mark(if rank == 0 { 0 } else { movement(id, rank) }),
                    avatar(user.avatar.as_deref().map(Rc::from), 13.),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: row; align-items: center; }).gap(Size::Px(6.)).children(name_row),
                    label(language_name(&user.language), 16.).color(ink(0.55)).style(style! { flex-shrink: 0; text-overflow: ellipsis; }).width(Size::Px(COL_LANGUAGE)),
                    stat_cell(accuracy, COL_ACCURACY),
                    stat_cell(plays, COL_PLAYS),
                    right_cell(COL_FOLLOWERS, label(data::compact(user.follower_count as u64), 19.).color(ink(0.8))),
                    right_cell(COL_RKS, rks_pill(user.rks, 19.)),
                )),
        )
        .into_node()
}

/// The table's column names.
fn columns() -> Node {
    // A caption's letter spacing trails its last letter: pulled back by
    // that much, a right-aligned caption ends where the numbers do.
    let right = |text: Prop<Rc<str>>, width: f32| right_cell(width, caption(text).style(style! { margin-right: {Size::Px(-2.)}; }));
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; width: 100%; })
        .style(style! { gap: {Size::Px(COL_GAP)}; padding: {(Size::Px(ROW_PAD), Size::Px(4.))}; })
        .children((
            // Rank, movement, and avatar: the name's caption starts at the avatar.
            flexbox().style(style! { flex-shrink: 0; }).width(Size::Px(COL_RANK + COL_GAP + COL_MOVE)).into_node(),
            flexbox().style(style! { flex: 1; min-width: 0px; }).children(caption(d("player"))).into_node(),
            flexbox().style(style! { flex-shrink: 0; }).width(Size::Px(COL_LANGUAGE)).children(caption(d("rank-language"))).into_node(),
            right(d("accuracy"), COL_ACCURACY),
            right(d("plays"), COL_PLAYS),
            right(d("followers"), COL_FOLLOWERS),
            right(Prop::Static("RKS".into()), COL_RKS),
        ))
        .into_node()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Rks,
    Followers,
}

#[derive(Clone, Copy)]
struct Board {
    tab: Signal<usize>,
    query: Signal<String>,
    order: Signal<Order>,
    language: Signal<Option<Rc<str>>>,
    /// When each tab's list last changed, for the rows' rise.
    shown: Signal<f32>,
}

/// `players` ranked by the order, then searched (ranks stay as ranked).
fn ranked(board: Board, players: &[Rc<User>]) -> Vec<(usize, Rc<User>)> {
    let mut list: Vec<Rc<User>> = players.to_vec();
    match board.order.get() {
        Order::Rks => list.sort_by(|a, b| b.rks.total_cmp(&a.rks)),
        Order::Followers => list.sort_by(|a, b| b.follower_count.cmp(&a.follower_count)),
    }
    let query = board.query.get_clone().to_lowercase();
    list.into_iter()
        .enumerate()
        .map(|(k, user)| (k + 1, user))
        .filter(|(_, user)| query.is_empty() || user.name.to_lowercase().contains(&query))
        .collect()
}

/// The podium, the table, and your row, for one list of players.
fn table(board: Board, players: ReadSignal<Load<Rc<[Rc<User>]>>>, filter: impl Fn(&User) -> bool + 'static) -> Node {
    let filter = Rc::new(filter);
    let list = computed(move |_| {
        players.get_clone().ready().map(|all| {
            let kept: Vec<Rc<User>> = all.iter().filter(|u| filter(u)).cloned().collect();
            Rc::<[(usize, Rc<User>)]>::from(ranked(board, &kept))
        })
    });
    let limit = signal(BATCH);
    watch(list, move |_| {
        limit.set(BATCH);
        board.shown.set(now());
        animate_for(1.2);
    });
    let searching = board.query.map(|q| !q.is_empty());
    let podium = computed(move |_| {
        if searching.get() {
            return Vec::new();
        }
        list.get_clone().map_or_else(Vec::new, |l| l.iter().take(3).cloned().collect::<Vec<_>>())
    });
    let rows = computed(move |_| {
        let skip = if searching.get() { 0 } else { 3 };
        let limit = limit.get();
        list.get_clone()
            .map_or_else(Vec::new, |l| l.iter().skip(skip).take(limit).cloned().enumerate().collect::<Vec<_>>())
    });
    let me = data::store().me;
    let my_row = computed(move |_| {
        let me = me.get_clone()?;
        let place = list.get_clone().and_then(|l| l.iter().find(|(_, u)| u.id == me.id).map(|(rank, _)| *rank));
        Some((place.unwrap_or(0), me))
    });
    let loading = players.map(|p| matches!(p, Load::Loading));
    let failed = players.map(|p| match p {
        Load::Failed(error) => Some(error),
        _ => None,
    });
    let empty = computed(move |_| list.get_clone().is_some_and(|l| l.is_empty()));
    let shown = board.shown;
    let body = fade_scroll()
        .style(style! { flex: 1; min-height: 0px; width: 100%; })
        .on_reach_end(400., move || limit.update(|l| *l += BATCH))
        .children(
            flexbox().style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(7.), Size::Px(3.), Size::Px(17.), Size::Px(7.))}; gap: {Size::Px(2.)}; }).children((
                keyed(podium, move |top| {
                    if top.is_empty() {
                        return flexbox().into_node();
                    }
                    // Second, first, third, as on a podium.
                    let mut slots: Vec<(usize, Rc<User>)> = top.clone();
                    if slots.len() >= 2 {
                        slots.swap(0, 1);
                    }
                    flexbox()
                        .style(style! { flex-direction: row; align-items: stretch; justify-content: center; width: 100%; flex-shrink: 0; })
                        .style(style! { gap: {Size::Px(13.)}; padding: {(Size::Px(45.), Size::Px(9.), Size::Px(13.), Size::Px(45.))}; })
                        .height(Size::Px(168.))
                        .children(slots.into_iter().enumerate().map(|(k, (rank, user))| podium_card(rank, user, k, shown)).collect::<Vec<_>>())
                        .into_node()
                }),
                when(computed(move |_| list.get_clone().is_some_and(|l| !l.is_empty())), columns),
                map_keyed(
                    rows.map(|r| Rc::<[(usize, (usize, Rc<User>))]>::from(r)),
                    |(order, (_, user))| (*order, user.id),
                    move |(order, (rank, user))| player_row(*rank, user.clone(), *order, shown, false),
                ),
            )),
        );
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; })
        .children((
            body.into_node(),
            // Your row, pinned.
            keyed(my_row, |row| match row {
                Some((rank, me)) => flexbox()
                    .style(style! { flex-shrink: 0; width: 100%; padding: {(Size::Px(7.), Size::Px(4.))}; })
                    .background(shade(0.25))
                    .children(player_row(*rank, me.clone(), 0, signal(-10.), true))
                    .into_node(),
                None => flexbox().into_node(),
            }),
            // While the players load: the table's shape.
            when(loading, || {
                flexbox()
                    .style(style! { position: absolute; inset: 0px; flex-direction: column; overflow: hidden; padding: {(Size::Px(17.), Size::Px(17.))}; gap: {Size::Px(12.)}; })
                    .children(
                        (0..8)
                            .map(|_| {
                                flexbox()
                                    .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
                                    .gap(Size::Px(11.))
                                    .children((skeleton(Some(28.), 15.), skeleton_circle(13.), skeleton(Some(134.), 15.), flexbox().style(style! { flex: 1; }), skeleton(Some(50.), 19.)))
                                    .into_node()
                            })
                            .collect::<Vec<_>>(),
                    )
            }),
            when(empty, || {
                flexbox()
                    .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                    .children(notice("users", t("common", "list-empty")))
            }),
            keyed(failed, |failed| match failed {
                Some(error) => flexbox()
                    .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
                    .children(notice("refresh", error.clone()))
                    .into_node(),
                None => flexbox().into_node(),
            }),
        ))
        .into_node()
}

fn global(board: Board) -> Node {
    table(board, *pool(), |_| true)
}

fn followed(board: Board) -> Node {
    let me = data::store().me;
    // Read again when signing in or out, or when a follow changes here.
    let key = computed(move |_| (me.get_clone().map(|me| me.id), data::store().following.get_clone()));
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .children(keyed(key, move |(signed_in, follows)| {
            let players = following();
            if signed_in.is_some() {
                return table(board, *players, |_| true);
            }
            let sign_in = || {
                super::text_button(t("login", "login"), 21., true)
                    .style(style! { padding: {(Size::Px(20.), Size::Px(7.))}; })
                    .on_activate(super::login::open)
            };
            // Signed out: follows made here, if any, under the sign-in.
            if !follows.values().any(|on| *on) {
                return flexbox()
                    .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: {Size::Px(11.)}; })
                    .children((icon("users", 34., ink(0.5)), sign_in()))
                    .into_node();
            }
            flexbox()
                .style(style! { position: absolute; inset: 0px; flex-direction: column; })
                .children((
                    flexbox()
                        .style(style! { flex-direction: row; justify-content: flex-end; flex-shrink: 0; })
                        .style(style! { padding: {(Size::Px(17.), Size::Px(7.))}; })
                        .children(sign_in()),
                    flexbox().style(style! { flex: 1; min-height: 0px; position: relative; }).children(table(board, *players, |_| true)),
                ))
                .into_node()
        }))
        .into_node()
}

/// The players by the language they play in, one language at a time.
fn by_language(board: Board) -> Node {
    let players = pool();
    let languages = computed(move |_| {
        let mut counts: Vec<(Rc<str>, usize)> = Vec::new();
        if let Some(all) = players.get_clone().ready() {
            for user in all.iter() {
                match counts.iter_mut().find(|(code, _)| **code == *user.language) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((Rc::from(user.language.as_str()), 1)),
                }
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1));
        counts
    });
    watch(languages, move |languages| {
        if board.language.get_clone_untracked().is_none()
            && let Some((code, _)) = languages.get_clone().first()
        {
            board.language.set(Some(code.clone()));
        }
    });
    let chips = keyed(languages, move |languages| {
        flexbox()
            .style(style! { flex-direction: row; flex-wrap: wrap; flex-shrink: 0; })
            .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(17.), Size::Px(7.), Size::Px(2.), Size::Px(17.))}; })
            .children(
                languages
                    .iter()
                    .map(|(code, n)| {
                        let pick = code.clone();
                        let on = board.language.map({
                            let code = code.clone();
                            move |chosen| chosen.as_deref() == Some(&*code)
                        });
                        card()
                            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
                            .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(10.), Size::Px(0.))}; })
                            .height(Size::Px(31.))
                            .background(on.map(|on| if on { ink(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.07)) }))
                            .on_activate(move || board.language.set(Some(pick.clone())))
                            .children((
                                label(language_name(code), 19.).color(on.map(|on| if on { super::on_accent() } else { ink(0.78) })),
                                label(Rc::<str>::from(n.to_string()), 16.).color(on.map(|on| if on { super::on_accent() } else { ink(0.5) })),
                            ))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            )
            .into_node()
    });
    let chosen = board.language;
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; })
        .children((
            chips,
            flexbox()
                .style(style! { flex: 1; min-height: 0px; position: relative; })
                .children(table(board, *players, move |user| chosen.get_clone().is_none_or(|code| *code == *user.language))),
        ))
        .into_node()
}

/// `build` once `page` is first on top: a segmented control placed while
/// its page is still hidden keeps a highlight of no width.
fn once_on_top(page: Page, build: impl FnOnce() -> Node + 'static) -> Node {
    let s = super::shell();
    let on_top = computed(move |_| s.stack.get_clone().last() == Some(&page));
    let ever = signal(on_top.get_untracked());
    watch(on_top, move |top| {
        if top.get() {
            ever.set(true);
        }
    });
    let mut build = Some(build);
    flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; })
        .children(keyed(ever, move |&on| match if on { build.take() } else { None } {
            Some(build) => build(),
            None => flexbox().into_node(),
        }))
        .into_node()
}

/// The search field and the order, over every tab.
fn header(board: Board) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(17.), Size::Px(11.), Size::Px(2.), Size::Px(17.))}; height: {Size::Px(56.)}; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; })
                .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(8.), Size::Px(0.))}; })
                .width(Size::Px(224.))
                .height(Size::Px(34.))
                .background(ink(0.07))
                .children((
                    icon("search", 15., ink(0.6)),
                    input()
                        .model(board.query)
                        .placeholder(d("search-players"))
                        .variant(InputVariant::Unstyled)
                        .style(style! { flex: 1; min-width: 0px; color: {ink(1.)}; })
                        .style(style! { font-size: {FontSize::Px(14.)}; }),
                    when(board.query.map(|q| !q.is_empty()), move || card().on_activate(move || board.query.set(String::new())).children(icon("close", 12., ink(0.7)))),
                )),
            flexbox().style(style! { flex: 1; }),
            once_on_top(Page::Ranking, move || segmented(vec![(Prop::Static("RKS".into()), Order::Rks), (d("followers"), Order::Followers)], board.order, 19.)),
        ))
        .into_node()
}

pub fn view() -> Node {
    let board = Board {
        tab: signal(0usize),
        query: signal(String::new()),
        order: signal(Order::Rks),
        language: signal(None),
        shown: signal(now()),
    };
    let s = super::shell();
    watch(*s.stack, move |stack| {
        if stack.get_clone().last() == Some(&Page::Ranking) {
            board.shown.set(now());
            animate_for(1.2);
        }
    });
    watch(*board.tab, move |_| {
        board.shown.set(now());
        animate_for(1.2);
    });
    let tabs = vec![d("rank-global"), d("rank-following"), d("rank-language")];
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(block(
            Page::Ranking,
            0,
            tabs_view_with_header(board.tab, tabs, Some(header(board)), move |tab| match tab {
                0 => global(board),
                1 => followed(board),
                _ => by_language(board),
            }),
        ))
        .into_node()
}
