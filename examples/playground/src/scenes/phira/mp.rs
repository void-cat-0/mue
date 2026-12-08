//! Multiplayer: Phira's rooms, where players pick one chart, get ready,
//! play it at the same time, and see each other's results. Phira opens
//! them from a floating button; here they are a page with a Home tile.
//!
//! The page follows the session: signed out, a way to sign in; then
//! Connect, to the server set in Settings; then the lobby, to create a room
//! or join one by its ID; then the room. The room shows its ID, whether it
//! is locked, whether the host passes on after each game (cycle mode), its
//! players and who is ready, the chart, and the room's messages and chat,
//! in Phira's own words. The host picks the chart from the online charts
//! (the song screen's Play reads Select then, and the screen closes into
//! the room) and starts; once everyone is ready, the chart plays, and each
//! result comes in as a message.
//!
//! The rules are those of Phira's server, phira-mp: a room takes 8
//! players; a locked room, one in a game, or a full one cannot be joined,
//! and a taken ID cannot be created (the server's own messages say so);
//! the host alone picks the chart (online only), locks, cycles, and
//! starts, and is ready at once; a host's Cancel calls the game off; a
//! host who leaves hands the room to a random player; chat messages are
//! up to 200 characters, room IDs up to 20.
//!
//! The demo has no multiplayer server: the other players are made up. They
//! join, chat, pick charts (from the ranked charts online) while they host,
//! get ready, and play on a schedule that [`pump`] runs.
use super::data::{self, Chart};
use super::i18n::{self, d, t, tf};
use super::studio::initial;
use super::widgets::{action, avatar, chip_with, fade_scroll, icon, icon_button, level_pill, limited_field_with, main_action, notice, panel, primary, problem};
use super::{Page, block, bold, digits, ink, label, note, note_done, note_error, shell};
use macroquad::miniquad::window::clipboard_set;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputAction,
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt},
};
use std::{cell::RefCell, rc::Rc};

/// Phira's default server (`mp_address`).
pub const SERVER: &str = "mp2.phira.cn:12345";

/// The players the demo makes up.
const PEERS: [&str; 4] = ["Saki", "wren.", "fennel", "gale"];

/// The most players a room takes (phira-mp's `ROOM_MAX_USERS`).
const ROOM_MAX_USERS: usize = 8;

/// Rooms the made-up players hold on the server, and the server's reason
/// a join fails (its `join-*` messages): these IDs cannot be created, and
/// joining them shows each refusal. Any other ID joins a room of three.
const TAKEN: [(&str, &str); 3] = [("night-owls", "mp-room-locked"), ("marathon", "mp-game-ongoing"), ("full-house", "mp-room-full")];

/// What the peers say in the chat.
const CHATTER: [&str; 6] = ["hi!", "gg", "one more?", "ready when you are", "that drop though", "ok!"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Link {
    Off,
    Connecting,
    Online,
}

/// Phira's room states: the host picks a chart, then everyone gets ready,
/// then everyone plays.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Select,
    Ready,
    Playing,
}

#[derive(Clone, PartialEq, Debug)]
struct Member {
    name: Rc<str>,
    me: bool,
    ready: bool,
    /// Score, accuracy (0 to 1), and full combo of the last game.
    score: Option<(u32, f32, bool)>,
}

#[derive(Clone, PartialEq, Debug)]
struct Room {
    id: Rc<str>,
    members: Vec<Member>,
    host: Rc<str>,
    chart: Option<Rc<Chart>>,
    phase: Phase,
    locked: bool,
    cycle: bool,
}

impl Room {
    fn hosting(&self) -> bool {
        self.members.iter().any(|m| m.me && m.name == self.host)
    }

    fn me(&self) -> Option<&Member> {
        self.members.iter().find(|m| m.me)
    }
}

/// A line of the room's messages.
#[derive(Clone, PartialEq, Debug)]
enum Line {
    /// One of Phira's `msg-*` messages and its arguments.
    System(&'static str, Rc<[(&'static str, Rc<str>)]>),
    Chat { name: Rc<str>, text: Rc<str>, me: bool },
}

mue::core::local! {
    static LINK: Signal<Link> = Scope::null().run(|| signal(Link::Off));
    static ROOM: Signal<Option<Room>> = Scope::null().run(|| signal(None));
    /// The room's lines, numbered.
    static LOG: Signal<Vec<(u32, Line)>> = Scope::null().run(|| signal(Vec::new()));
    /// The server, as Settings sets it.
    static ADDRESS: Signal<String> = Scope::null().run(|| signal(SERVER.to_string()));
}

type Task = Box<dyn FnOnce()>;

mue::core::local! {
    /// What the made-up players do next, and when (seconds of
    /// `get_time`).
    static QUEUE: RefCell<Vec<(f64, Task)>> = const { RefCell::new(Vec::new()) };
    /// Whether a game you play is open (it is over once the play closes).
    static IN_GAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Games played in this room.
    static GAMES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// Counts the made-up hosts' turns: a turn handed on (the host left, or
    /// cycled) drops the picks still pending from the turn before.
    static TURN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The room's chart card: a game's results close into it.
    static CARD: NodeHandle = Scope::null().run(NodeHandle::new);
    /// The room's chart, or the panel in its place.
    static AREA: NodeHandle = Scope::null().run(NodeHandle::new);
}

fn link() -> Signal<Link> {
    LINK.with(|l| *l)
}

fn room() -> Signal<Option<Room>> {
    ROOM.with(|r| *r)
}

fn current() -> Option<Room> {
    room().get_clone_untracked()
}

fn log() -> Signal<Vec<(u32, Line)>> {
    LOG.with(|l| *l)
}

/// The server address Settings edits.
pub fn address() -> Signal<String> {
    ADDRESS.with(|a| *a)
}

fn clock() -> f64 {
    macroquad::time::get_time()
}

/// Run `task` in `seconds`.
fn after(seconds: f64, task: impl FnOnce() + 'static) {
    QUEUE.with_borrow_mut(|queue| queue.push((clock() + seconds, Box::new(task))));
}

/// Run what is due: the made-up players' moves, and the end of a game you
/// played. Called once a frame.
pub fn pump() {
    let now = clock();
    let due: Vec<Task> = QUEUE.with_borrow_mut(|queue| {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(queue).into_iter().partition(|(at, _)| *at <= now);
        *queue = later;
        due.into_iter().map(|(_, task)| task).collect()
    });
    for task in due {
        task();
    }
    if IN_GAME.get() && !super::play::active() {
        IN_GAME.set(false);
        finished(super::play::last_record());
    }
}

/// Forget the session a previous visit left.
pub fn reset() {
    QUEUE.with_borrow_mut(Vec::clear);
    IN_GAME.set(false);
    link().set(Link::Off);
    room().set(None);
    log().set(Vec::new());
}

fn my_name() -> Rc<str> {
    data::store().me.get_clone_untracked().map_or_else(|| Rc::from("You"), |user| super::account::name_of(&user))
}

fn say(line: Line) {
    log().update(|log| {
        let n = log.last().map_or(0, |(n, _)| n + 1);
        log.push((n, line));
    });
}

fn system(key: &'static str, args: &[(&'static str, Rc<str>)]) {
    say(Line::System(key, args.into()));
}

fn update(change: impl FnOnce(&mut Room)) {
    room().update(|room| {
        if let Some(room) = room {
            change(room);
        }
    });
}

fn member(name: &str) -> Member {
    Member { name: name.into(), me: false, ready: false, score: None }
}

/// Whether `id` is a room ID Phira takes: 1 to 20 of A-Z, a-z, 0-9, -, _.
fn valid_id(id: &str) -> bool {
    (1..=20).contains(&id.chars().count()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A room ID to start from.
fn random_id() -> String {
    let seed = (clock() * 1000.) as u32;
    let n = (data::noise(seed) * 9000.) as u32 + 1000;
    format!("room-{n}")
}

// The session.

fn connect() {
    if data::store().me.get_clone_untracked().is_none() {
        note_error(i18n::now("multiplayer", "connect-must-login"));
        super::login::open();
        return;
    }
    link().set(Link::Connecting);
    after(0.8, || {
        if link().get_untracked() == Link::Connecting {
            link().set(Link::Online);
            note_done(i18n::now("multiplayer", "connect-success"));
        }
    });
}

fn disconnect() {
    reset();
}

/// Create room `id`, or the server's reason not to (a demo message key).
fn create(id: &str) -> Result<(), &'static str> {
    if TAKEN.iter().any(|(taken, _)| *taken == id) {
        return Err("mp-id-occupied");
    }
    GAMES.set(0);
    let me = my_name();
    room().set(Some(Room {
        id: id.into(),
        members: vec![Member { me: true, ..member(&me) }],
        host: me.clone(),
        chart: None,
        phase: Phase::Select,
        locked: false,
        cycle: false,
    }));
    log().set(Vec::new());
    system("msg-create-room", &[("user", me)]);
    note_done(i18n::now("multiplayer", "create-room-success"));
    after(1.6, || peer_joins(0));
    after(2.8, || peer_says(0, 0));
    after(4.2, || peer_joins(1));
    after(9.0, || peer_joins(2));
    Ok(())
}

/// Join room `id`, or the server's reason not to (a demo message key).
fn join(id: &str) -> Result<(), &'static str> {
    if let Some((_, refusal)) = TAKEN.iter().find(|(taken, _)| *taken == id) {
        return Err(refusal);
    }
    GAMES.set(0);
    let me = my_name();
    room().set(Some(Room {
        id: id.into(),
        members: vec![member(PEERS[0]), member(PEERS[1]), member(PEERS[3]), Member { me: true, ..member(&me) }],
        host: PEERS[0].into(),
        chart: None,
        phase: Phase::Select,
        locked: false,
        cycle: false,
    }));
    log().set(Vec::new());
    system("msg-join-room", &[("user", me)]);
    after(1.4, || peer_says(1, 0));
    peer_hosts();
    Ok(())
}

fn leave() {
    QUEUE.with_borrow_mut(Vec::clear);
    room().set(None);
    log().set(Vec::new());
}

fn chat(text: &str) {
    let text = text.trim();
    if text.is_empty() {
        note_error(i18n::now("multiplayer", "chat-empty"));
        return;
    }
    say(Line::Chat { name: my_name(), text: text.into(), me: true });
    // Every other message gets an answer.
    let said = log().get_clone_untracked().iter().filter(|(_, line)| matches!(line, Line::Chat { me: true, .. })).count();
    if said % 2 == 1 {
        let who = said / 2 % 3;
        after(1.8, move || peer_says(who, said % CHATTER.len()));
    }
}

// The made-up players.

fn peer_joins(k: usize) {
    let Some(r) = current() else { return };
    if r.locked || r.phase != Phase::Select || r.members.len() >= ROOM_MAX_USERS || r.members.iter().any(|m| &*m.name == PEERS[k]) {
        return;
    }
    update(|r| r.members.push(member(PEERS[k])));
    system("msg-join-room", &[("user", PEERS[k].into())]);
}

/// The `k`th member other than you says line `line` of [`CHATTER`].
fn peer_says(k: usize, line: usize) {
    let Some(r) = current() else { return };
    let Some(peer) = r.members.iter().filter(|m| !m.me).nth(k) else { return };
    say(Line::Chat { name: peer.name.clone(), text: CHATTER[line % CHATTER.len()].into(), me: false });
}

/// A made-up host picks a chart (one of the ranked charts online: a room
/// plays only online charts), then starts the game.
fn peer_hosts() {
    let turn = TURN.get() + 1;
    TURN.set(turn);
    let current_turn = move || TURN.get() == turn;
    after(2.6, move || {
        let Some(r) = current() else { return };
        if r.hosting() || r.phase != Phase::Select || !current_turn() {
            return;
        }
        super::net::get("/chart?type=0&order=-rating&page=1&pageNum=30", move |page: Result<data::Page<data::ApiChart>, String>| {
            let Some(r) = current() else { return };
            if r.hosting() || r.phase != Phase::Select || !current_turn() {
                return;
            }
            let Ok(page) = page else { return };
            let seed = r.members.iter().map(|m| m.name.len() as u32).sum::<u32>() + log().get_clone_untracked().len() as u32;
            let Some(api) = page.results.get((data::noise(seed) * page.results.len() as f32) as usize % page.results.len().max(1)) else { return };
            let chart = Rc::new(Chart::from_api(api));
            data::remember([chart.clone()]);
            update(|r| r.chart = Some(chart.clone()));
            system("msg-select-chart", &[("user", r.host.clone()), ("chart", chart.name.clone()), ("id", chart.id.to_string().into())]);
            after(4.5, move || {
                let Some(r) = current() else { return };
                if r.hosting() || r.phase != Phase::Select || r.chart.is_none() || !current_turn() {
                    return;
                }
                begin_ready(r.host.clone());
            });
        });
    });
}

/// The host starts the game: everyone gets ready, the host already is.
fn begin_ready(host: Rc<str>) {
    update(|r| {
        r.phase = Phase::Ready;
        for m in &mut r.members {
            m.ready = m.name == r.host;
            m.score = None;
        }
    });
    system("msg-game-start", &[("user", host)]);
    let peers: Vec<Rc<str>> = current().map_or_else(Vec::new, |r| r.members.iter().filter(|m| !m.me && !m.ready).map(|m| m.name.clone()).collect());
    for (k, name) in peers.into_iter().enumerate() {
        after(1.2 + k as f64 * 0.9, move || set_ready(&name, true));
    }
}

fn set_ready(name: &str, ready: bool) {
    let Some(r) = current() else { return };
    if r.phase != Phase::Ready || !r.members.iter().any(|m| &*m.name == name && m.ready != ready) {
        return;
    }
    update(|r| {
        if let Some(m) = r.members.iter_mut().find(|m| &*m.name == name) {
            m.ready = ready;
        }
    });
    system(if ready { "msg-ready" } else { "msg-cancel-ready" }, &[("user", name.into())]);
    if current().is_some_and(|r| r.members.iter().all(|m| m.ready)) {
        after(0.5, start_playing);
    }
}

/// Everyone is ready: the chart plays.
fn start_playing() {
    let Some(r) = current() else { return };
    if r.phase != Phase::Ready || !r.members.iter().all(|m| m.ready) {
        return;
    }
    let Some(chart) = r.chart.clone() else { return };
    update(|r| r.phase = Phase::Playing);
    system("msg-start-playing", &[]);
    super::play::start_in_room(chart, CARD.with(|card| *card));
    IN_GAME.set(true);
}

/// Your play closed: your result (or none, if you left it), then the
/// others', then the game ends.
fn finished(record: Option<data::Record>) {
    let Some(r) = current() else { return };
    let me = my_name();
    match record {
        Some(record) => {
            update(|r| {
                if let Some(m) = r.members.iter_mut().find(|m| m.me) {
                    m.score = Some((record.score, record.accuracy, record.full_combo));
                }
            });
            played(&me, record.score, record.accuracy, record.full_combo);
        }
        None => system("msg-abort", &[("user", me)]),
    }
    let peers: Vec<Rc<str>> = r.members.iter().filter(|m| !m.me).map(|m| m.name.clone()).collect();
    let count = peers.len();
    for (k, name) in peers.into_iter().enumerate() {
        after(0.6 + k as f64 * 0.8, move || {
            let seed = name.bytes().map(u32::from).sum::<u32>() + log().get_clone_untracked().len() as u32 * 7;
            let accuracy = 0.94 + data::noise(seed) * 0.06;
            let score = (accuracy.powi(2) * 1_000_000.) as u32;
            let full_combo = accuracy > 0.985;
            update(|r| {
                if let Some(m) = r.members.iter_mut().find(|m| m.name == name) {
                    m.score = Some((score, accuracy, full_combo));
                }
            });
            played(&name, score, accuracy, full_combo);
        });
    }
    after(0.6 + count as f64 * 0.8 + 0.4, game_ends);
}

fn played(name: &str, score: u32, accuracy: f32, full_combo: bool) {
    system(
        "msg-played",
        &[
            ("user", name.into()),
            ("score", format!("{score:07}").into()),
            ("accuracy", format!("{:.2}%", accuracy * 100.).into()),
            ("full-combo", full_combo.to_string().into()),
        ],
    );
}

/// Back to picking a chart; in cycle mode the next player hosts.
fn game_ends() {
    let Some(r) = current() else { return };
    system("msg-game-end", &[]);
    update(|r| {
        r.phase = Phase::Select;
        for m in &mut r.members {
            m.ready = false;
        }
    });
    if r.cycle {
        let at = r.members.iter().position(|m| m.name == r.host).unwrap_or(0);
        let next = r.members[(at + 1) % r.members.len()].name.clone();
        update(|r| r.host = next.clone());
        system("msg-new-host", &[("user", next)]);
        peer_hosts();
    } else if !r.hosting() {
        peer_hosts();
    }
    // After the first game someone leaves: the host if it is not you (the
    // server then hands the room to a random player), else the newest.
    GAMES.set(GAMES.get() + 1);
    if GAMES.get() == 1 && r.members.len() > 2 {
        let host = current().map(|r| r.host).unwrap_or_else(|| r.host.clone());
        let leaving = if host != my_name() { host } else { r.members.iter().rfind(|m| !m.me).map(|m| m.name.clone()).unwrap_or_default() };
        after(3.0, move || peer_leaves(&leaving));
    }
}

/// A made-up player leaves; a host that leaves hands the room to a random
/// player (phira-mp's `on_user_leave`).
fn peer_leaves(name: &str) {
    let Some(r) = current() else { return };
    if !r.members.iter().any(|m| &*m.name == name && !m.me) {
        return;
    }
    update(|r| r.members.retain(|m| &*m.name != name));
    system("msg-leave-room", &[("user", name.into())]);
    if &*r.host == name {
        let Some(r) = current() else { return };
        let pick = (data::noise(r.members.len() as u32 * 31 + GAMES.get()) * r.members.len() as f32) as usize % r.members.len();
        let next = r.members[pick].name.clone();
        update(|r| r.host = next.clone());
        system("msg-new-host", &[("user", next)]);
        peer_hosts();
    }
    // The one who left may have been the last not ready.
    if current().is_some_and(|r| r.phase == Phase::Ready && r.members.iter().all(|m| m.ready)) {
        after(0.5, start_playing);
    }
}

// What you do in a room.

fn request_start() {
    let Some(r) = current() else { return };
    if r.chart.is_none() {
        note_error(i18n::now("multiplayer", "request-start-no-chart"));
        return;
    }
    begin_ready(r.host.clone());
    if r.members.len() == 1 {
        after(0.5, start_playing);
    }
}

fn cancel_game() {
    update(|r| {
        r.phase = Phase::Select;
        for m in &mut r.members {
            m.ready = false;
        }
    });
    system("msg-cancel-game", &[("user", my_name())]);
}

fn toggle_lock() {
    let Some(r) = current() else { return };
    update(|r| r.locked = !r.locked);
    system("msg-room-lock", &[("lock", (!r.locked).to_string().into())]);
}

fn toggle_cycle() {
    let Some(r) = current() else { return };
    update(|r| r.cycle = !r.cycle);
    system("msg-room-cycle", &[("cycle", (!r.cycle).to_string().into())]);
}

/// Whether you host a room that is picking its chart: the song screen's
/// Play then picks it.
pub fn picking() -> bool {
    current().is_some_and(|r| r.hosting() && r.phase == Phase::Select)
}

/// Set `chart` as the room's (from the song screen), and go back to the
/// room if the library was opened from it.
pub fn choose(chart: Rc<Chart>) {
    if chart.local() {
        note_error(i18n::now("multiplayer", "select-chart-local"));
        return;
    }
    if !picking() {
        note_error(i18n::now("multiplayer", "select-chart-not-now"));
        return;
    }
    update(|r| r.chart = Some(chart.clone()));
    system("msg-select-chart", &[("user", my_name()), ("chart", chart.name.clone()), ("id", chart.id.to_string().into())]);
    note_done(i18n::now("demo", "mp-picked"));
    // Opened from the room, the library goes at once and the song screen
    // shrinks into the room's chart card, once the room is laid out again.
    let stack = shell().stack.get_clone_untracked();
    if stack.ends_with(&[Page::Multiplayer, Page::Library]) && shell().pop() {
        close_into_room(4);
    } else {
        super::song::close();
    }
}

/// Close the song screen into the room's chart, waiting up to `frames`
/// frames for the room page to be laid out.
fn close_into_room(frames: u32) {
    match AREA.with(|area| area.rect()).filter(|rect| rect.w > 0.) {
        Some(area) => super::song::close_into(area),
        None if frames > 0 => {
            mue_macroquad::app::runtime::set_timeout(0., move || close_into_room(frames - 1));
        }
        None => super::song::close(),
    }
}

// The page.

/// Fills its parent, centered.
fn centered(content: impl IntoChildren) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: 13px; })
        .children(content)
        .into_node()
}

/// The server's address with a dot: green once connected.
fn server_line(on: bool) -> Node {
    let address = address();
    flexbox()
        .style(style! { flex-direction: row; align-items: center; gap: 7px; })
        .children((
            flexbox()
                .style(style! { border-radius: 999px; width: 8px; height: 8px; flex-shrink: 0; })
                .background(Brush::Solid(if on { Color::new(0.4, 0.8, 0.45, 1.) } else { Color::new(0.6, 0.6, 0.6, 0.6) })),
            icon("server", 15., ink(0.6)),
            label(address.map(|a| Rc::<str>::from(a.as_str())), 19.).color(ink(0.7)),
        ))
        .into_node()
}

fn signed_out() -> Node {
    centered((
        notice("users", t("multiplayer", "connect-must-login")),
        super::text_button(t("login", "login"), 22., true).style(style! { padding: 7px 17px; }).on_activate(super::login::open),
    ))
}

fn offline() -> Node {
    let busy = link().map(|l| l == Link::Connecting);
    centered((
        icon("users", 56., ink(0.5)),
        server_line(false),
        flexbox().style(style! { width: 220px; flex-direction: column; margin-top: 9px; }).children(primary(t("multiplayer", "connect"), *signal(true), busy, connect)),
    ))
}

/// A field that takes the row's room, with a button after it (the
/// buttons of two rows end in line, the fields as wide).
fn field_row(model: Signal<String>, placeholder: Prop<Rc<str>>, button: Node, submit: Rc<dyn Fn()>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; gap: 9px; width: 100%; })
        .children((
            flexbox()
                .style(style! { flex: 1; min-width: 0px; flex-direction: column; })
                .children(limited_field_with(model, placeholder, 20, TextInputAction::Go, Some(submit))),
            flexbox().style(style! { flex-direction: row; justify-content: flex-end; width: 170px; flex-shrink: 0; }).children(button),
        ))
        .into_node()
}

fn lobby() -> Node {
    let create_id = signal(random_id());
    let join_id = signal(String::new());
    let problem_text = signal(None::<Rc<str>>);
    watch(*create_id, move |_| problem_text.set(None));
    watch(*join_id, move |_| problem_text.set(None));
    let do_create = move || {
        let id = create_id.get_clone_untracked();
        if valid_id(&id) {
            if let Err(refusal) = create(&id) {
                problem_text.set(Some(i18n::now("demo", refusal)));
            }
        } else {
            problem_text.set(Some(i18n::now("multiplayer", "create-invalid-id")));
        }
    };
    let do_join = move || {
        let id = join_id.get_clone_untracked();
        if valid_id(&id) {
            if let Err(refusal) = join(&id) {
                problem_text.set(Some(i18n::now("demo", refusal)));
            }
        } else {
            problem_text.set(Some(i18n::now("multiplayer", "join-room-invalid-id")));
        }
    };
    centered(
        panel()
            .style(style! { width: 480px; padding: 17px 20px; gap: 11px; })
            .children((
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; justify-content: space-between; height: 36px; })
                    .children((server_line(true), action("log-out", t("multiplayer", "disconnect"), disconnect))),
                flexbox().style(style! { width: 100%; height: 1px; margin: 4px 0px; }).background(ink(0.1)),
                field_row(create_id, d("mp-room-id"), main_action("plus", t("multiplayer", "create-room"), true, do_create), Rc::new(do_create)),
                field_row(join_id, d("mp-room-id"), action("arrow-right", t("multiplayer", "join-room"), do_join), Rc::new(do_join)),
                problem(problem_text, 11.),
            )),
    )
}

/// A chip that shows a room setting; only the host can change it.
fn setting_chip(name: &'static str, text: Prop<Rc<str>>, on: ReadSignal<bool>, host: ReadSignal<bool>, run: fn()) -> Node {
    flexbox()
        .style(style! { flex-shrink: 0; transition: 160ms ease-out; })
        .opacity(host.map(|h| if h { 1. } else { 0.55 }))
        .style(style! { pointer-events: {host.map(|h| if h { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None })}; })
        .children(chip_with(on, run, move |ink_of, _| vec![icon(name, 15., ink_of.clone()), label(text, 19.).color(ink_of).into_node()]))
        .into_node()
}

/// A player's row, built once while they are in the room: who hosts, who
/// is ready, and the last game's scores fade as they change.
fn member_row(name: Rc<str>) -> Node {
    let r = room();
    let state = {
        let name = name.clone();
        computed(move |_| r.get_clone().and_then(|r| r.members.iter().find(|m| m.name == name).cloned().map(|m| (m, r.host == name, r.phase))))
    };
    let me = state.get_clone_untracked().is_some_and(|(m, _, _)| m.me);
    let face = if me {
        let picture = data::store().me.get_clone_untracked().and_then(|u| u.avatar.as_deref().map(Rc::from));
        avatar(picture, 16.)
    } else {
        initial(&name, 16.)
    };
    let mut name_row: Vec<Node> = vec![bold(name.clone(), 21.).style(style! { text-overflow: ellipsis; flex-shrink: 1; min-width: 0px; }).into_node()];
    if me {
        name_row.push(label(d("you"), 16.).color(ink(0.5)).into_node());
    }
    let hosting = state.map(|s| s.is_some_and(|(_, host, _)| host));
    let ready = state.map(|s| s.is_some_and(|(m, _, phase)| phase == Phase::Ready && m.ready));
    let score = state.map(|s| s.and_then(|(m, _, phase)| m.score.filter(|_| phase != Phase::Ready)));
    let fade = || PresenceAnimation::fade();
    // A row that joins fades in.
    let shown = super::Anim::new(0.);
    shown.go(1., 0.3);
    flexbox()
        .style(style! { flex-direction: row; align-items: center; gap: 11px; width: 100%; padding: 7px 10px; border-radius: 7px; })
        .background(if me { ink(0.05) } else { ink(0.) })
        .opacity(computed(move |_| shown.get()))
        .children((
            face,
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 2px; }).children((
                flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; min-width: 0px; }).children(name_row),
                presence(hosting, || {
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: 4px; })
                        .children((icon("crown", 13., Brush::Solid(Color::new(0.96, 0.78, 0.35, 1.))), label(d("mp-host"), 16.).color(ink(0.6))))
                })
                .animation(fade()),
            )),
            flexbox().style(style! { position: relative; flex-shrink: 0; flex-direction: column; align-items: flex-end; }).children((
                presence(ready, || {
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: 4px; })
                        .children((icon("check-circle", 15., Brush::Solid(Color::new(0.4, 0.8, 0.45, 1.))), label(t("multiplayer", "ready"), 17.).color(ink(0.8))))
                })
                .animation(fade()),
                presence(score.map(|s| s.is_some()), move || {
                    let (score, accuracy, fc) = score.get_untracked().unwrap_or_default();
                    flexbox()
                        .style(style! { flex-direction: column; align-items: flex-end; gap: 1px; })
                        .children((
                            digits(Rc::<str>::from(format!("{score:07}")), 20.),
                            label(Rc::<str>::from(format!("{:.2}%{}", accuracy * 100., if fc { " FC" } else { "" })), 15.).color(ink(0.55)),
                        ))
                })
                .animation(fade()),
            )),
        ))
        .into_node()
}

/// The room's ID, its settings, its players, and what you can do now.
fn room_side() -> Node {
    let r = room();
    let id = computed(move |_| r.get_clone().map_or_else(|| Rc::from(""), |r| r.id));
    let host = computed(move |_| r.get_clone().is_some_and(|r| r.hosting()));
    let locked = computed(move |_| r.get_clone().is_some_and(|r| r.locked));
    let cycle = computed(move |_| r.get_clone().is_some_and(|r| r.cycle));
    let names = computed(move |_| r.get_clone().map_or_else(|| Rc::from([]), |r| r.members.iter().map(|m| m.name.clone()).collect::<Rc<[Rc<str>]>>()));
    let count = computed(move |_| r.get_clone().map_or(0, |r| r.members.len()));
    // What the button at the bottom does now.
    #[derive(Clone, Copy, PartialEq)]
    enum Main {
        Start,
        Cancel,
        Ready,
        Unready,
        Wait,
    }
    let main = computed(move |_| match r.get_clone() {
        Some(r) => match (r.phase, r.hosting(), r.me().is_some_and(|m| m.ready)) {
            (Phase::Select, true, _) => Main::Start,
            (Phase::Ready, true, _) => Main::Cancel,
            (Phase::Ready, false, false) => Main::Ready,
            (Phase::Ready, false, true) => Main::Unready,
            _ => Main::Wait,
        },
        None => Main::Wait,
    });
    let has_chart = computed(move |_| r.get_clone().is_some_and(|r| r.chart.is_some()));
    panel()
        .style(style! { width: 340px; flex-shrink: 0; padding: 15px 12px 12px 12px; gap: 11px; })
        .children((
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 9px; padding: 0px 6px; })
                .children((
                    flexbox()
                        .style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 2px; })
                        .children((label(d("mp-room-id"), 16.).color(ink(0.55)), bold(id, 31.).style(style! { text-overflow: ellipsis; }))),
                    icon_button("copy", 38., move || {
                        clipboard_set(&id.get_clone_untracked());
                        note(i18n::now("demo", "mp-copied"));
                    }),
                )),
            flexbox()
                .style(style! { flex-direction: row; flex-wrap: wrap; gap: 7px; padding: 0px 6px; })
                .children((
                    setting_chip("lock", d("mp-locked"), locked, host, toggle_lock),
                    setting_chip("repeat", i18n::tf("multiplayer", "cycle-room", || {
                        let mut args = mue_i18n::FluentArgs::new();
                        args.set("current", "true");
                        args
                    }), cycle, host, toggle_cycle),
                )),
            flexbox().style(style! { height: 1px; flex-shrink: 0; margin: 0px 6px; }).background(ink(0.1)),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 7px; padding: 0px 6px; })
                .children((
                    label(t("multiplayer", "user-list"), 16.).color(ink(0.55)),
                    bold(count.map(|n| Rc::<str>::from(format!("{n}/{ROOM_MAX_USERS}"))), 16.).color(ink(0.55)),
                )),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(
                    flexbox()
                        .style(style! { flex-direction: column; width: 100%; gap: 2px; })
                        .children(map_keyed(names, |name| name.clone(), |name| member_row(name.clone()))),
                ),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 8px; flex-shrink: 0; })
                .children((
                    flexbox().style(style! { flex-direction: row; }).children(keyed(main, move |main| match main {
                        Main::Start => main_action("play", t("multiplayer", "request-start"), has_chart, request_start),
                        Main::Cancel => action("close", t("multiplayer", "cancel-ready"), cancel_game),
                        Main::Ready => main_action("check", t("multiplayer", "ready"), true, || set_ready(&my_name(), true)),
                        Main::Unready => action("close", t("multiplayer", "cancel-ready"), || set_ready(&my_name(), false)),
                        Main::Wait => flexbox().into_node(),
                    })),
                    flexbox().style(style! { flex: 1; }),
                    action("log-out", t("multiplayer", "leave-room"), leave),
                )),
        ))
        .into_node()
}

/// The room's chart, or a way to pick one.
fn chart_area() -> Node {
    let r = room();
    let chart = computed(move |_| r.get_clone().and_then(|r| r.chart));
    let picking = computed(move |_| r.get_clone().is_some_and(|r| r.hosting() && r.phase == Phase::Select));
    let ready = computed(move |_| r.get_clone().filter(|r| r.phase == Phase::Ready).map(|r| (r.members.iter().filter(|m| m.ready).count(), r.members.len())));
    let choose = move || shell().push(Page::Library);
    let count = move || {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; gap: 6px; })
            .children(keyed(ready, |ready| match *ready {
                Some((ready, total)) => label(
                    i18n::tf("demo", "mp-ready-count", move || {
                        let mut args = mue_i18n::FluentArgs::new();
                        args.set("ready", ready);
                        args.set("total", total);
                        args
                    }),
                    19.,
                )
                .color(super::paper(0.85))
                .into_node(),
                None => flexbox().into_node(),
            }))
            .into_node()
    };
    flexbox()
        .node_handle(AREA.with(|area| *area))
        .style(style! { position: relative; flex-direction: column; flex-shrink: 0; height: 160px; })
        .children(keyed(chart, move |chart| match chart {
            Some(chart) => flexbox()
                .style(style! { position: absolute; inset: 0px; flex-direction: column; })
                .children((
                    flexbox().node_handle(CARD.with(|card| *card)).style(style! { flex: 1; flex-direction: column; }).children(super::studio::chart_card(
                        chart,
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; gap: 6px; })
                            .children((level_pill(chart, 16., true), label(chart.composer.clone(), 17.).color(super::paper(0.8)).style(style! { text-overflow: ellipsis; })))
                            .into_node(),
                        count(),
                    )),
                    // Another chart, while the host may pick.
                    flexbox()
                        .style(style! { position: absolute; top: 11px; right: 11px; })
                        .children(presence(picking, move || action("refresh", d("mp-choose"), choose)).animation(PresenceAnimation::fade())),
                ))
                .into_node(),
            None => panel()
                .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; gap: 11px; })
                .children(keyed(picking, move |&picking| {
                    if picking {
                        flexbox()
                            .style(style! { flex-direction: column; align-items: center; gap: 11px; })
                            .children((label(d("mp-no-chart"), 22.).color(ink(0.6)), main_action("music", d("mp-choose"), true, choose)))
                            .into_node()
                    } else {
                        flexbox()
                            .style(style! { flex-direction: column; align-items: center; gap: 9px; })
                            .children((icon("music", 30., ink(0.45)), label(d("mp-host-picks"), 22.).color(ink(0.6))))
                            .into_node()
                    }
                }))
                .into_node(),
        }))
        .into_node()
}

/// A line of the room's messages: Phira's, quiet; chat, with its sender.
fn line_row(line: &Line) -> Node {
    match line {
        Line::System(key, args) => {
            let args = args.clone();
            let text = tf("multiplayer", key, move || {
                let mut fluent = mue_i18n::FluentArgs::new();
                for (name, value) in args.iter() {
                    fluent.set(*name, value.to_string());
                }
                fluent
            })
            .map(|text| Rc::<str>::from(text.replace('`', "")));
            flexbox()
                .style(style! { flex-direction: row; width: 100%; padding: 3px 4px; })
                .children(label(text, 18.).color(ink(0.5)).text_wrap(true).style(style! { flex: 1; min-width: 0px; }))
                .into_node()
        }
        Line::Chat { name, text, me } => {
            let face = if *me {
                let picture = data::store().me.get_clone_untracked().and_then(|u| u.avatar.as_deref().map(Rc::from));
                avatar(picture, 13.)
            } else {
                initial(name, 13.)
            };
            flexbox()
                .style(style! { flex-direction: row; align-items: flex-start; gap: 9px; width: 100%; padding: 5px 4px; })
                .children((
                    face,
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 1px; }).children((
                        bold(name.clone(), 17.).color(ink(0.6)),
                        label(text.clone(), 21.).text_wrap(true),
                    )),
                ))
                .into_node()
        }
    }
}

/// The room's messages and chat, scrolled to the newest.
fn messages() -> Node {
    let lines = log();
    let scroll = ScrollAreaHandle::new();
    {
        let scroll = scroll.clone();
        watch(lines.map(|l| l.len()), move |_| {
            let scroll = scroll.clone();
            mue_macroquad::app::runtime::set_timeout(0.05, move || scroll.scroll_to_end(true));
        });
    }
    let draft = signal(String::new());
    let send = move || {
        let text = draft.get_clone_untracked();
        chat(&text);
        if !text.trim().is_empty() {
            draft.set(String::new());
        }
    };
    let rows = keyed(lines, |lines| {
        flexbox()
            .style(style! { flex-direction: column; width: 100%; gap: 2px; })
            .children(lines.iter().map(|(_, line)| line_row(line)).collect::<Vec<_>>())
            .into_node()
    });
    panel()
        .style(style! { flex: 1; min-height: 0px; padding: 11px 12px 12px 12px; gap: 9px; })
        .children((
            fade_scroll()
                .handle(scroll)
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: 4px 0px; }).children(rows)),
            flexbox()
                .style(style! { flex-direction: row; align-items: center; gap: 9px; flex-shrink: 0; })
                .children((
                    flexbox()
                        .style(style! { flex: 1; min-width: 0px; flex-direction: column; })
                        .children(limited_field_with(draft, t("multiplayer", "chat-placeholder"), 200, TextInputAction::Send, Some(Rc::new(send)))),
                    icon_button("send", 44., send),
                )),
        ))
        .into_node()
}

fn in_room() -> Node {
    flexbox()
        .style(style! { position: absolute; left: 34px; right: 34px; top: 84px; bottom: 17px; flex-direction: row; gap: 22px; })
        .children((
            room_side(),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 14px; }).children((chart_area(), messages())),
        ))
        .into_node()
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    SignedOut,
    Off,
    Lobby,
    Room,
}

/// The multiplayer page.
pub fn view() -> Node {
    let me = data::store().me;
    let link = link();
    let room = room();
    // Signing out ends the session.
    watch(me.map(|me| me.is_some()), |on| {
        if !on.get_untracked() {
            reset();
        }
    });
    let screen = computed(move |_| {
        if me.get_clone().is_none() {
            Screen::SignedOut
        } else if link.get() != Link::Online {
            Screen::Off
        } else if room.get_clone().is_none() {
            Screen::Lobby
        } else {
            Screen::Room
        }
    });
    // Each screen fades into the next.
    let layer = |which: Screen, build: fn() -> Node| {
        presence(screen.map(move |s| s == which), build)
            .animation(PresenceAnimation::fade())
            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
            .into_node()
    };
    block(
        Page::Multiplayer,
        0,
        flexbox()
            .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
            .children((
                layer(Screen::SignedOut, signed_out),
                layer(Screen::Off, offline),
                layer(Screen::Lobby, lobby),
                layer(Screen::Room, in_room),
            )),
    )
}
