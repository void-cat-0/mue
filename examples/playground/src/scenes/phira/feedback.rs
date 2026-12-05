//! Feedback, as phira-web's tickets (问题反馈): your tickets with their
//! status on the left, and on the right a ticket with its replies, or a new
//! one: what it is about (feedback, a feature request, or a report with
//! its category and target), a title, a description in Markdown with a
//! preview, attachments, the device filled in, and a contact email.
//!
//! Opened from Messages. The tickets are made up and nothing is sent: new
//! tickets and replies stay on this device.
use super::data;
use super::i18n::{self, d, t};
use super::widgets::{caption, card, fade_scroll, icon, panel, primary, problem, segmented, steps};
use super::{Page, bold, digits, ink, label, note, on_accent};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputKind,
    paint::{color::Color, shader::Brush},
    style::{FontSize, Size, Styleable, StyleableExt, Transform, TransformOp},
};
use std::rc::Rc;

/// Where a ticket stands (phira-web's `IssueOperation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Open,
    WaitingUser,
    Resolved,
    Rejected,
    Duplicated,
}

impl Status {
    fn text(self) -> Prop<Rc<str>> {
        d(match self {
            Self::Open => "status-open",
            Self::WaitingUser => "status-waiting",
            Self::Resolved => "status-resolved",
            Self::Rejected => "status-rejected",
            Self::Duplicated => "status-duplicated",
        })
    }

    /// The badge color: phira-web's info, accent, success, error, warning.
    fn color(self) -> Color {
        match self {
            Self::Open => Color::from_rgba(0x5C, 0xA8, 0xFF, 255),
            Self::WaitingUser => Color::from_rgba(0xB4, 0x8C, 0xFF, 255),
            Self::Resolved => Color::from_rgba(0x5C, 0xD6, 0x8A, 255),
            Self::Rejected => Color::from_rgba(0xFF, 0x7A, 0x7A, 255),
            Self::Duplicated => Color::from_rgba(0xFF, 0xC0, 0x5C, 255),
        }
    }
}

/// phira-web's report categories, in its order: message key and the
/// API's name.
const CATEGORIES: [(&str, &str); 10] = [
    ("report-plagiarism", "plagiarism"),
    ("report-rights", "rightsInfringement"),
    ("report-sexual", "pornographic"),
    ("report-political", "political"),
    ("report-conflict", "provokingConflict"),
    ("report-illegal", "illegal"),
    ("report-harassment", "insultOrHarassment"),
    ("report-profile", "badValues"),
    ("report-cheating", "cheatingOrDisruption"),
    ("report-other", "other"),
];

/// What a ticket is about: phira-web's three intents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Question,
    Feature,
    /// A report, with its category (an index in [`CATEGORIES`]).
    Report(usize),
}

impl Kind {
    fn text(self) -> Prop<Rc<str>> {
        match self {
            Self::Question => d("intent-question"),
            Self::Feature => d("intent-feature"),
            Self::Report(k) => d(CATEGORIES[k].0),
        }
    }
}

const TARGETS: [&str; 3] = ["target-chart", "target-collection", "target-user"];

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// Who wrote it: you, or a staff member by name.
    pub staff: Option<Rc<str>>,
    pub text: Rc<str>,
    pub time: Rc<str>,
    /// The status this reply set, if it changed it.
    pub operation: Option<Status>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ticket {
    pub id: i32,
    pub kind: Kind,
    pub title: Rc<str>,
    pub status: Status,
    pub created: Rc<str>,
    pub email: Rc<str>,
    /// The target's kind (an index in [`TARGETS`]) and id.
    pub target: Option<(usize, i32)>,
    pub attachments: Rc<[Rc<str>]>,
    pub device: Rc<[(Rc<str>, Rc<str>)]>,
    pub records: Rc<[Record]>,
}

fn record(staff: Option<&str>, time: &str, operation: Option<Status>, text: &str) -> Record {
    Record { staff: staff.map(Rc::from), text: text.trim().into(), time: time.into(), operation }
}

/// The made-up tickets.
fn samples() -> Vec<Ticket> {
    let device = |os: &str| -> Rc<[(Rc<str>, Rc<str>)]> {
        [("device-os", os), ("device-app", "Phira 0.6.6"), ("device-screen", "2400 × 1080"), ("device-language", "zh-CN")]
            .map(|(k, v)| (Rc::from(k), Rc::from(v)))
            .into()
    };
    vec![
        Ticket {
            id: 1103,
            kind: Kind::Report(0),
            title: "Midnight Arcade copies another chart".into(),
            status: Status::Open,
            created: "2026-12-01T14:20:00Z".into(),
            email: "me@example.com".into(),
            target: Some((0, 41_870)),
            attachments: ["compare-0m42s.png", "original-chart.zip"].map(Rc::from).into(),
            device: device("Windows 11"),
            records: [record(None, "2026-12-01T14:20:00Z", None, r#"
The notes from **0:42 to 1:10** match another chart note for note.

- Same flick pattern at 0:48
- Same speed changes, shifted by 4 beats

Side by side comparison attached.
"#)]
            .into(),
        },
        Ticket {
            id: 1077,
            kind: Kind::Feature,
            title: "Show the judgment line's speed in the editor".into(),
            status: Status::WaitingUser,
            created: "2026-11-24T09:05:00Z".into(),
            email: "me@example.com".into(),
            target: None,
            attachments: Rc::from([]),
            device: device("Android 14"),
            records: [
                record(None, "2026-11-24T09:05:00Z", None, "It would help to see each line's speed next to its timeline, like `1.25×`, while placing notes."),
                record(Some("fennel"), "2026-11-26T11:30:00Z", Some(Status::WaitingUser), r#"
Thanks! Do you mean the speed **at the cursor**, or a graph over the whole chart?

A screenshot of where you'd like it would help.
"#),
            ]
            .into(),
        },
        Ticket {
            id: 1042,
            kind: Kind::Question,
            title: "Offset resets after updating".into(),
            status: Status::Resolved,
            created: "2026-11-10T20:41:00Z".into(),
            email: "me@example.com".into(),
            target: None,
            attachments: ["settings.png"].map(Rc::from).into(),
            device: device("iOS 18"),
            records: [
                record(None, "2026-11-10T20:41:00Z", None, "After updating to 0.6.6 my offset went back to **0 ms**. It was +35 ms before."),
                record(Some("q.e.d."), "2026-11-11T08:02:00Z", None, "Could you check whether *Auto adjust* is on? It can reset the offset after an update."),
                record(None, "2026-11-11T12:15:00Z", None, "It was on. Turned it off and set +35 again, it stays now."),
                record(Some("q.e.d."), "2026-11-12T09:40:00Z", Some(Status::Resolved), r#"
Great. Fixed for good in **0.6.7**:

> The offset is kept across updates.
"#),
            ]
            .into(),
        },
        Ticket {
            id: 1011,
            kind: Kind::Report(6),
            title: "Rude comments under my chart".into(),
            status: Status::Rejected,
            created: "2026-10-20T19:33:00Z".into(),
            email: "me@example.com".into(),
            target: Some((2, 31_204)),
            attachments: Rc::from([]),
            device: device("Windows 11"),
            records: [
                record(None, "2026-10-20T19:33:00Z", None, "This player keeps leaving rude comments on my charts."),
                record(Some("tamsin"), "2026-10-22T15:10:00Z", Some(Status::Rejected), "We looked through the comments and found nothing against the rules. Report again with links to the comments if it continues."),
            ]
            .into(),
        },
        Ticket {
            id: 988,
            kind: Kind::Question,
            title: "Can't log in with 3839 Games".into(),
            status: Status::Duplicated,
            created: "2026-10-02T17:12:00Z".into(),
            email: "me@example.com".into(),
            target: None,
            attachments: Rc::from([]),
            device: device("Android 13"),
            records: [
                record(None, "2026-10-02T17:12:00Z", None, "The 3839 Games login window closes right after it opens."),
                record(Some("gale"), "2026-10-03T10:00:00Z", Some(Status::Duplicated), "Same as #975; follow that ticket for the fix."),
            ]
            .into(),
        },
    ]
}

mue::core::local! {
    static TICKETS: Signal<Rc<[Ticket]>> = Scope::null().run(|| signal(samples().into()));
}

fn tickets() -> Signal<Rc<[Ticket]>> {
    TICKETS.with(|t| *t)
}

/// Start a visit with the made-up tickets.
pub fn reset() {
    tickets().set(samples().into());
}

/// Open the feedback page.
pub fn open() {
    super::shell().push(Page::Feedback);
}

fn now_iso() -> Rc<str> {
    Rc::from(format!("{}T00:00:00Z", data::today()))
}

// Parts.

fn pill(text: Prop<Rc<str>>, color: Color) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(7.), Size::Px(0.))}; gap: {Size::Px(3.)}; })
        .height(Size::Px(20.))
        .background(Brush::Solid(Color { a: 0.2, ..color }))
        .children(label(text, 12.).color(Brush::Solid(Color { r: color.r * 0.5 + 0.5, g: color.g * 0.5 + 0.5, b: color.b * 0.5 + 0.5, a: 1. })))
        .into_node()
}

fn status_badge(status: Status) -> Node {
    pill(status.text(), status.color())
}

fn kind_badge(kind: Kind) -> Node {
    let color = match kind {
        Kind::Question => Color::from_rgba(0x9A, 0xA8, 0xBC, 255),
        Kind::Feature => Color::from_rgba(0x6A, 0xD0, 0xD8, 255),
        Kind::Report(_) => Color::from_rgba(0xFF, 0x9A, 0x6A, 255),
    };
    pill(kind.text(), color)
}

fn messages_count(n: usize) -> Prop<Rc<str>> {
    i18n::tf("demo", "ticket-messages", move || {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("count", n);
        args
    })
}

fn ticket_card(ticket: &Ticket, chosen: Signal<Option<i32>>) -> Node {
    let id = ticket.id;
    let on = chosen.map(move |c| c == Some(id));
    let when: Rc<str> = data::ago(ticket.records.last().map_or(&ticket.created, |r| &r.time));
    let count = messages_count(ticket.records.len());
    let tail = computed(move |_| Rc::<str>::from(format!("{when} · {}", count.get_clone())));
    card()
        .style(style! { position: relative; flex-direction: column; border-radius: {Size::Px(7.)}; flex-shrink: 0; width: 100%; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(10.))}; })
        .background(on.map(|on| if on { ink(0.09) } else { ink(0.) }))
        .on_activate(move || chosen.set(Some(id)))
        .children((
            // The chosen ticket's slim bar, as the tab column marks its tab.
            flexbox()
                .style(style! { position: absolute; left: 0px; border-radius: 999px; transition: 160ms ease-out; })
                .style(style! { top: {Size::Px(16.)}; bottom: {Size::Px(16.)}; })
                .width(Size::Px(3.))
                .background(ink(0.9))
                .opacity(on.map(|on| if on { 1. } else { 0. })),
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                digits(Rc::<str>::from(format!("#{id}")), 14.).color(ink(0.5)),
                bold(ticket.title.clone(), 16.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
            )),
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((
                kind_badge(ticket.kind),
                status_badge(ticket.status),
                flexbox().style(style! { flex: 1; }),
                label(tail, 12.).color(ink(0.5)),
            )),
        ))
        .into_node()
}

/// A caption over a value, in a row of facts.
fn fact(name: Prop<Rc<str>>, value: Node) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; width: 100%; })
        .style(style! { gap: {Size::Px(12.)}; min-height: {Size::Px(26.)}; })
        .children((
            label(name, 14.).color(ink(0.55)).width(Size::Px(100.)).style(style! { flex-shrink: 0; }),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: row; align-items: center; flex-wrap: wrap; }).gap(Size::Px(4.)).children(value),
        ))
        .into_node()
}

fn file_chip(name: Rc<str>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(8.), Size::Px(0.))}; gap: {Size::Px(4.)}; })
        .height(Size::Px(24.))
        .background(ink(0.08))
        .children((icon("paperclip", 12., ink(0.7)), label(name, 12.).color(ink(0.85))))
        .into_node()
}

fn target_text(target: Option<(usize, i32)>) -> Prop<Rc<str>> {
    match target {
        Some((kind, id)) => {
            let name = d(TARGETS[kind]);
            computed(move |_| Rc::<str>::from(format!("{} #{id}", name.get_clone()))).into()
        }
        None => d("target-none"),
    }
}

/// A box with a header that opens and closes what it holds.
fn disclosure(title: Prop<Rc<str>>, open: Signal<bool>, content: impl Fn() -> Node + 'static) -> Node {
    let turn = super::Anim::new(if open.get_untracked() { 1. } else { 0. });
    watch(*open, move |o| turn.go(if o.get() { 1. } else { 0. }, 0.24));
    panel()
        .style(style! { flex-shrink: 0; width: 100%; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(8.))}; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; })
                .style(style! { padding: {(Size::Px(0.), Size::Px(3.))}; })
                .on_activate(move || open.toggle())
                .children((
                    caption(title).style(style! { flex: 1; }),
                    flexbox()
                        .transform_list(computed(move |_| Transform(vec![TransformOp::Rotate(turn.get() * std::f32::consts::PI)])))
                        .children(icon("chevron-down", 14., ink(0.6))),
                )),
            presence(open, move || flexbox().style(style! { flex-direction: column; width: 100%; padding-top: {Size::Px(4.)}; }).children(content()))
                .collapse(true)
                .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
                .style(style! { width: 100%; }),
        ))
        .into_node()
}

/// A Markdown editor: write, or preview it as it will show.
/// A caption over its control.
fn group(title: Node, control: Node) -> Node {
    flexbox().style(style! { flex-direction: column; width: 100%; flex-shrink: 0; }).gap(Size::Px(7.)).children((title, control)).into_node()
}

fn markdown_editor(text: Signal<String>, title: Option<Prop<Rc<str>>>, placeholder: Prop<Rc<str>>, rows: usize, max: usize) -> Node {
    let preview = signal(0usize);
    let editor = flexbox()
        .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; width: 100%; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(9.))}; gap: {Size::Px(3.)}; })
        .background(ink(0.07))
        .children((
            textarea()
                .model(text)
                .rows(rows)
                .max_length(Some(max))
                .placeholder(placeholder)
                .variant(InputVariant::Unstyled)
                .style(style! { width: 100%; color: {super::text_color()}; })
                .style(style! { font-size: {FontSize::Px(14.)}; }),
            label(text.map(move |t| Rc::<str>::from(format!("{} / {max}", t.chars().count()))), 11.).color(ink(0.45)).style(style! { align-self: flex-end; }),
        ))
        .into_node();
    let rendered = flexbox()
        .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; width: 100%; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(10.))}; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
        .children(keyed(computed(move |_| (preview.get(), text.get_clone())), |(on, source)| {
            if *on == 1 { super::md::markdown(source, 0.44) } else { flexbox().into_node() }
        }))
        .into_node();
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
        .gap(Size::Px(6.))
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).children((
                match title {
                    Some(title) => caption(title).style(style! { flex: 1; }).into_node(),
                    None => flexbox().style(style! { flex: 1; }).into_node(),
                },
                segmented(vec![(d("write"), 0), (d("preview"), 1)], preview, 12.),
            )),
            steps(preview, vec![editor, rendered]),
        ))
        .into_node()
}

/// A text field in the panel's tint; Enter runs `submit` when given.
fn entry(model: Signal<String>, placeholder: Prop<Rc<str>>, kind: TextInputKind, submit: Option<Rc<dyn Fn()>>) -> Node {
    use mue_macroquad::input::text_input::TextInputAction;
    let action = if submit.is_some() { TextInputAction::Go } else { TextInputAction::Next };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; width: 100%; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(0.))}; })
        .height(Size::Px(44.))
        .background(ink(0.07))
        .children(
            input()
                .model(model)
                .kind(kind)
                .placeholder(placeholder)
                .action(action)
                .on_submit(move |pressed| {
                    if let Some(submit) = submit.as_ref().filter(|_| !matches!(pressed, TextInputAction::Next | TextInputAction::Previous)) {
                        submit();
                    }
                })
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {super::text_color()}; })
                .style(style! { font-size: {FontSize::Px(16.)}; }),
        )
        .into_node()
}

// A ticket.

fn record_card(record: &Record) -> Node {
    let mine = record.staff.is_none();
    let who: Prop<Rc<str>> = match &record.staff {
        Some(name) => {
            let staff = d("staff");
            let name = name.clone();
            computed(move |_| Rc::<str>::from(format!("{} · {name}", staff.get_clone()))).into()
        }
        None => d("you"),
    };
    let mut head: Vec<Node> = vec![
        icon(if mine { "user-check" } else { "message" }, 14., ink(0.7)),
        bold(who, 14.).into_node(),
    ];
    if let Some(op) = record.operation {
        head.push(
            flexbox()
                .style(style! { flex-direction: row; align-items: center; })
                .gap(Size::Px(3.))
                .children((icon("refresh", 12., ink(0.55)), status_badge(op)))
                .into_node(),
        );
    }
    head.push(flexbox().style(style! { flex: 1; }).into_node());
    head.push(label(data::ago(&record.time), 12.).color(ink(0.5)).into_node());
    panel()
        .style(style! { flex-shrink: 0; width: 100%; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(10.))}; gap: {Size::Px(7.)}; })
        .background(if mine { Brush::Solid(Color::new(0.36, 0.48, 0.98, 0.16)) } else { ink(0.06) })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; width: 100%; }).gap(Size::Px(6.)).children(head),
            super::md::markdown(&record.text, 0.42),
        ))
        .into_node()
}

fn detail(id: i32) -> Node {
    let all = tickets();
    let Some(ticket) = all.get_clone_untracked().iter().find(|t| t.id == id).cloned() else { return flexbox().into_node() };
    let device_open = signal(false);
    let records = all.map(move |list| -> Rc<[Record]> { list.iter().find(|t| t.id == id).map_or(Rc::from([]), |t| t.records.clone()) });
    let status = all.map(move |list| list.iter().find(|t| t.id == id).map_or(Status::Open, |t| t.status));
    let reply = signal(String::new());
    let length = reply.map(|t| t.trim().chars().count());
    let ready = computed(move |_| (1..=2000).contains(&length.get()));
    let send = move || {
        let text: Rc<str> = reply.get_clone_untracked().trim().into();
        all.update(|list| {
            let mut next: Vec<Ticket> = list.iter().cloned().collect();
            if let Some(t) = next.iter_mut().find(|t| t.id == id) {
                let mut records: Vec<Record> = t.records.iter().cloned().collect();
                records.push(Record { staff: None, text: text.clone(), time: now_iso(), operation: None });
                t.records = records.into();
                // Your reply puts a ticket waiting for you back in the queue.
                if t.status == Status::WaitingUser {
                    t.status = Status::Open;
                }
            }
            *list = next.into();
        });
        reply.set(String::new());
        note(format!("{} · {}", i18n::now("demo", "replied"), i18n::now("demo", "not-sent")));
    };
    let mut facts = vec![
        fact(d("submitted"), label(data::day(&ticket.created), 14.).into_node()),
        fact(d("contact"), label(ticket.email.clone(), 14.).style(style! { text-overflow: ellipsis; }).into_node()),
    ];
    if matches!(ticket.kind, Kind::Report(_)) {
        facts.push(fact(d("target"), label(target_text(ticket.target), 14.).into_node()));
    }
    if !ticket.attachments.is_empty() {
        facts.push(fact(
            d("attachments"),
            flexbox()
                .style(style! { flex-direction: row; flex-wrap: wrap; })
                .gap(Size::Px(4.))
                .children(ticket.attachments.iter().map(|name| file_chip(name.clone())).collect::<Vec<_>>())
                .into_node(),
        ));
    }
    let device = ticket.device.clone();
    let body = flexbox()
        .style(style! { flex-direction: column; width: 100%; })
        .style(style! { gap: {Size::Px(10.)}; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(16.), Size::Px(0.))}; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: flex-start; width: 100%; }).gap(Size::Px(8.)).children((
                digits(Rc::<str>::from(format!("#{id}")), 28.).color(ink(0.5)),
                bold(ticket.title.clone(), 28.).text_wrap(true).style(style! { flex: 1; min-width: 0px; }),
            )),
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(4.)).children((
                kind_badge(ticket.kind),
                flexbox().children(keyed(status, |&s| status_badge(s))),
            )),
            panel()
                .style(style! { flex-shrink: 0; width: 100%; })
                .style(style! { padding: {(Size::Px(12.), Size::Px(8.))}; })
                .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
                .children(facts),
            disclosure(d("device-info"), device_open, move || {
                flexbox()
                    .style(style! { flex-direction: column; width: 100%; })
                    .children(device.iter().map(|(k, v)| fact(device_key(k), label(v.clone(), 14.).into_node())).collect::<Vec<_>>())
                    .into_node()
            }),
            transition_group(records, |r: &Record| (r.time.clone(), r.text.clone()), record_card)
                .animation(PresenceAnimation::fade().slide(0., 12.))
                .style(style! { flex-direction: column; width: 100%; gap: {Size::Px(7.)}; }),
            markdown_editor(reply, None, d("reply-hint"), 3, 2000),
            flexbox()
                .style(style! { flex-direction: row; justify-content: flex-end; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; }).width(Size::Px(168.)).children(primary(d("send"), ready, computed(|_| false), send))),
        ))
        .into_node();
    fade_scroll().style(style! { position: absolute; inset: 0px; }).children(body).into_node()
}

fn device_key(key: &str) -> Prop<Rc<str>> {
    match key {
        "device-os" => d("device-os"),
        "device-app" => d("device-app"),
        "device-screen" => d("device-screen"),
        _ => d("device-language"),
    }
}

/// An attachment of a new ticket: a number, its name, and whether its
/// upload finished.
#[derive(Clone)]
struct Upload {
    n: u32,
    name: Rc<str>,
    up: Signal<bool>,
}

impl PartialEq for Upload {
    fn eq(&self, other: &Self) -> bool {
        self.n == other.n
    }
}

/// This device, as a new ticket fills it in.
fn this_device() -> Rc<[(Rc<str>, Rc<str>)]> {
    let v = mue_macroquad::app::viewport::use_viewport().get_untracked();
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        "android" => "Android",
        "ios" => "iOS",
        other => other,
    };
    let dpi = macroquad::miniquad::window::dpi_scale();
    [
        ("device-os", os.to_string()),
        ("device-app", "Phira 0.6.7 · mue".to_string()),
        ("device-screen", format!("{} × {}", (v.width * dpi).round(), (v.height * dpi).round())),
        ("device-language", i18n::LANGUAGES[untracked(i18n::language)].0.to_string()),
    ]
    .map(|(k, v)| (Rc::from(k), Rc::from(v)))
    .into()
}

// A new ticket.

fn new_ticket(chosen: Signal<Option<i32>>) -> Node {
    let intent = signal(0usize);
    let category = signal(None::<usize>);
    let target_kind = signal(0usize);
    let target_id = signal(String::new());
    let title = signal(String::new());
    let text = signal(String::new());
    let email = signal(data::store().me.get_clone_untracked().and_then(|me| me.email.clone()).unwrap_or_default());
    let device_open = signal(false);
    let device = this_device();
    // Attachments: a name, whether it was removed, and whether it is up.
    let files: Signal<Rc<[Upload]>> = signal(Rc::from([]));
    let next_file = Rc::new(std::cell::Cell::new(1_u32));
    let length = text.map(|t| t.trim().chars().count());
    let report = intent.map(|i| i == 2);
    let target_needed = computed(move |_| report.get() && category.get() != Some(CATEGORIES.len() - 1));
    let issue = computed(move |_| {
        let id = target_id.get_clone();
        if !id.trim().is_empty() && id.trim().parse::<i32>().is_err() {
            return Some(i18n::now("demo", "target-id-number"));
        }
        let e = email.get_clone();
        if !e.trim().is_empty() && !super::login::valid_email(&e) {
            return Some(i18n::now("login", "illegal-email"));
        }
        let n = length.get();
        (n > 0 && n < 10).then(|| i18n::now("demo", "detail-length"))
    });
    let ready = computed(move |_| {
        let uploading = files.get_clone().iter().any(|f| !f.up.get());
        (!report.get() || category.get().is_some())
            && (!target_needed.get() || target_id.get_clone().trim().parse::<i32>().is_ok())
            && !title.get_clone().trim().is_empty()
            && (10..=2000).contains(&length.get())
            && super::login::valid_email(&email.get_clone())
            && !uploading
    });
    let submit = {
        let device = device.clone();
        Rc::new(move || {
            let kind = match intent.get_untracked() {
                0 => Kind::Question,
                1 => Kind::Feature,
                _ => Kind::Report(category.get_untracked().unwrap_or(CATEGORIES.len() - 1)),
            };
            let target = matches!(kind, Kind::Report(_)).then(|| target_id.get_clone_untracked().trim().parse::<i32>().ok().map(|id| (target_kind.get_untracked(), id))).flatten();
            let all = tickets();
            let id = all.get_clone_untracked().iter().map(|t| t.id).max().unwrap_or(1000) + 1;
            let time = now_iso();
            let ticket = Ticket {
                id,
                kind,
                title: title.get_clone_untracked().trim().into(),
                status: Status::Open,
                created: time.clone(),
                email: email.get_clone_untracked().trim().into(),
                target,
                attachments: files.get_clone_untracked().iter().map(|f| f.name.clone()).collect(),
                device: device.clone(),
                records: [Record { staff: None, text: text.get_clone_untracked().trim().into(), time, operation: None }].into(),
            };
            all.update(|list| {
                let mut next = vec![ticket];
                next.extend(list.iter().cloned());
                *list = next.into();
            });
            chosen.set(Some(id));
            note(format!("{} · {}", i18n::now("demo", "ticket-submitted"), i18n::now("demo", "not-sent")));
        })
    };
    // What it is about: three cards, the chosen one lit.
    let intents = [("help", "intent-question"), ("star", "intent-feature"), ("flag", "intent-report")]
        .into_iter()
        .enumerate()
        .map(|(k, (glyph, key))| {
            let on = intent.map(move |i| i == k);
            card()
                .style(style! { flex: 1; min-width: 0px; flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; transition: 160ms ease-out; })
                .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(12.), Size::Px(12.))}; })
                .background(on.map(|on| if on { ink(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.06)) }))
                .on_activate(move || intent.set(k))
                .children((
                    flexbox().children(keyed(on, move |&on| icon(glyph, 16., if on { on_accent() } else { ink(0.8) }))),
                    label(d(key), 14.).color(on.map(|on| if on { on_accent() } else { ink(0.9) })).style(style! { text-overflow: ellipsis; min-width: 0px; }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let chips = CATEGORIES
        .iter()
        .enumerate()
        .map(|(k, (key, _))| {
            let on = category.map(move |c| c == Some(k));
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 140ms ease-out; })
                .style(style! { padding: {(Size::Px(10.), Size::Px(0.))}; })
                .height(Size::Px(30.))
                .background(on.map(|on| if on { ink(1.) } else { Brush::Solid(Color::new(1., 1., 1., 0.08)) }))
                .on_activate(move || category.set(Some(k)))
                .children(label(d(key), 14.).color(on.map(|on| if on { on_accent() } else { ink(0.85) })))
                .into_node()
        })
        .collect::<Vec<_>>();
    let mut chips = Some(chips);
    let report_part = presence(report, move || {
        let chips = chips.take().unwrap_or_default();
        flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(14.))
            .children((
                group(caption(d("report-reason")).into_node(), flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; }).gap(Size::Px(6.)).children(chips).into_node()),
                group(caption(d("target")).into_node(), flexbox().style(style! { flex-direction: row; align-items: center; width: 100%; }).gap(Size::Px(8.)).children((
                    segmented(TARGETS.iter().enumerate().map(|(k, key)| (d(key), k)).collect(), target_kind, 14.),
                    flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).children(entry(target_id, d("target-id"), TextInputKind::Number, None)),
                )).into_node()),
            ))
    })
    .collapse(true)
    .animation(PresenceAnimation::fade().slide(0., -8.))
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.26))
    .style(style! { width: 100%; flex-shrink: 0; });
    let attach = {
        let next_file = next_file.clone();
        move || {
            let n = next_file.get();
            next_file.set(n + 1);
            let up = signal(false);
            // The upload finishes a moment later.
            mue_macroquad::app::runtime::set_timeout(0.9, move || {
                let _ = up.try_set(true);
            });
            super::animate_for(1.);
            let name: Rc<str> = Rc::from(format!("screenshot-{n}.png"));
            files.update(|list| {
                let mut next: Vec<_> = list.iter().cloned().collect();
                next.push(Upload { n, name, up });
                *list = next.into();
            });
        }
    };
    let file_list = transition_group(files, |f: &Upload| f.n, move |f| {
        let (n, name, up) = (f.n, &f.name, f.up);
        flexbox()
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
            .style(style! { padding: {(Size::Px(8.), Size::Px(0.))}; gap: {Size::Px(4.)}; })
            .height(Size::Px(26.))
            .background(ink(0.08))
            .children((
                flexbox().children(keyed(up, |&up| {
                    if up {
                        icon("check", 12., Brush::Solid(Color::from_rgba(0x6B, 0xD6, 0x8A, 255)))
                    } else {
                        spinner().size(mue_components::system::ControlSize::Sm).width(Size::Px(12.)).height(Size::Px(12.)).style(style! { color: {super::text_color()}; }).into_node()
                    }
                })),
                label(name.clone(), 12.).color(ink(0.85)),
                card()
                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; })
                    .width(Size::Px(20.))
                    .height(Size::Px(20.))
                    .on_activate(move || {
                        files.update(|list| *list = list.iter().filter(|f| f.n != n).cloned().collect());
                    })
                    .children(icon("close", 10., ink(0.7))),
            ))
            .into_node()
    })
    .animation(PresenceAnimation::fade().scale(0.9))
    .style(style! { flex-direction: row; flex-wrap: wrap; gap: {Size::Px(6.)}; width: 100%; });
    let body = flexbox()
        .style(style! { flex-direction: column; width: 100%; })
        .style(style! { gap: {Size::Px(14.)}; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(16.), Size::Px(0.))}; })
        .children((
            bold(d("new-ticket"), 28.),
            flexbox().style(style! { flex-direction: row; width: 100%; }).gap(Size::Px(7.)).children(intents),
            report_part,
            group(caption(d("ticket-title")).into_node(), entry(title, d("ticket-title"), TextInputKind::Text, None)),
            markdown_editor(text, Some(d("details")), d("detail-hint"), 6, 2000),
            group(
                caption(d("attachments")).into_node(),
                flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(7.)).children((
                    file_list,
                    flexbox().style(style! { flex-direction: row; }).children(super::settings::action("paperclip", d("attach"), attach)),
                )).into_node(),
            ),
            disclosure(d("device-info"), device_open, {
                let device = device.clone();
                move || {
                    flexbox()
                        .style(style! { flex-direction: column; width: 100%; })
                        .children(device.iter().map(|(k, v)| fact(device_key(k), label(v.clone(), 14.).into_node())).collect::<Vec<_>>())
                        .into_node()
                }
            }),
            group(caption(d("contact")).into_node(), entry(email, t("login", "email"), TextInputKind::Email, Some(Rc::new({
                let submit = submit.clone();
                move || {
                    if ready.get_untracked() {
                        submit();
                    }
                }
            })))),
            problem(issue),
            primary(d("submit-ticket"), ready, computed(|_| false), move || submit()),
        ))
        .into_node();
    fade_scroll().style(style! { position: absolute; inset: 0px; }).children(body).into_node()
}

/// Two places for one panel's content: when `key` changes, the old
/// content fades and drifts up while the new one rises into place.
fn swap<K: Clone + PartialEq + 'static>(key: ReadSignal<K>, build: impl Fn(&K) -> Node + 'static) -> Node {
    let build = Rc::new(build);
    let slots = [signal(Some(key.get_clone_untracked())), signal(None::<K>)];
    let active = signal(0usize);
    let switched = signal(-10_f32);
    watch(key, move |key| {
        let next = 1 - active.get_untracked();
        slots[next].set(Some(key.get_clone()));
        active.set(next);
        switched.set(super::now());
        super::animate_for(0.45);
    });
    let layers = (0..2)
        .map(|i| {
            let motion = computed(move |_| {
                let p = super::cubic_out(super::progress(switched.get(), 0.4));
                if active.get() == i { (28. * (1. - p), p) } else if p < 1. { (-16. * p, 1. - p) } else { (0., 0.) }
            });
            let build = build.clone();
            flexbox()
                .style(style! { position: absolute; inset: 0px; flex-direction: column; })
                .opacity(motion.map(|(_, a)| a))
                .transform_list(motion.map(|(dy, _)| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(dy))])))
                .display(motion.map(|(_, a)| if a > 0. { mue_macroquad::style::values::Display::Flex } else { mue_macroquad::style::values::Display::None }))
                .pointer_events(computed(move |_| if active.get() == i { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None }))
                .children(keyed(slots[i], move |k| match k {
                    Some(k) => build(k),
                    None => flexbox().into_node(),
                }))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox().style(style! { position: absolute; inset: 0px; }).children(layers).into_node()
}

pub fn view() -> Node {
    let all = tickets();
    // The ticket shown on the right; none for a new one.
    let chosen = signal(all.get_clone_untracked().first().map(|t| t.id));
    let list = transition_group(all, |t: &Ticket| t.id, move |t| ticket_card(t, chosen))
        .animation(PresenceAnimation::fade().slide(0., -12.))
        .style(style! { flex-direction: column; width: 100%; gap: {Size::Px(2.)}; padding-bottom: {Size::Px(7.)}; });
    // The list on a panel of its own, as the ticket is: its rows are
    // quiet, the chosen one tinted and marked.
    let left = panel()
        .style(style! { position: absolute; left: {Size::Px(34.)}; top: {Size::Px(84.)}; bottom: {Size::Px(16.)}; width: {Size::Px(336.)}; })
        .style(style! { padding: {(Size::Px(7.), Size::Px(12.), Size::Px(0.), Size::Px(7.))}; gap: {Size::Px(7.)}; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; }).style(style! { padding: {(Size::Px(10.), Size::Px(0.))}; }).children((
                caption(d("my-tickets")).style(style! { flex: 1; }),
                super::settings::action("plus", d("new-ticket"), move || chosen.set(None)),
            )),
            fade_scroll().style(style! { flex: 1; min-height: 0px; width: 100%; }).children(list),
        ));
    let right = panel()
        .style(style! { position: absolute; left: {Size::Px(392.)}; right: {Size::Px(34.)}; top: {Size::Px(84.)}; bottom: {Size::Px(16.)}; padding: {(Size::Px(16.),)}; })
        .children(
            flexbox()
                .style(style! { position: relative; flex: 1; min-height: 0px; width: 100%; overflow: hidden; })
                .children(swap(*chosen, move |c| match c {
                    Some(id) => detail(*id),
                    None => new_ticket(chosen),
                })),
        );
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((super::block(Page::Feedback, 0, left), super::block(Page::Feedback, 1, right)))
        .into_node()
}
