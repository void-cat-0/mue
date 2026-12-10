//! Messages: the announcements Phira sends signed-in players, in a list
//! and a reader, laid out as Feedback is ([`split`]), and the way into
//! Feedback at the top right.
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{Picker, caption, fade_scroll, notice, panel, skeleton, split};
use super::{Page, block, bold, ink, label};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::style::{Styleable, StyleableExt};
use serde::Deserialize;
use std::rc::Rc;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Message {
    pub id: i32,
    pub title: String,
    pub content: String,
    pub author: String,
    pub time: String,
}

mue::core::local! {
    /// The newest message's time when Messages last showed the list; the
    /// home button's red dot is for messages after it.
    static READ_UP_TO: Signal<String> = Scope::null().run(|| signal(String::new()));
}

/// Whether a message came after Messages was last open. Asks the API for
/// the list when called signed in, and again on each sign-in.
pub fn unread() -> ReadSignal<bool> {
    let me = super::data::store().me;
    let newest = signal(None::<String>);
    let ask = move |signed_in: bool| {
        newest.set(None);
        if signed_in {
            net::get("/message/list", move |list: Result<Vec<Message>, String>| {
                let _ = newest.try_set(list.ok().and_then(|list| list.into_iter().map(|m| m.time).max()));
            });
        }
    };
    let signed_in = me.map(|me| me.is_some());
    ask(signed_in.get_untracked());
    watch(signed_in, move |on| ask(on.get_untracked()));
    let read = READ_UP_TO.with(|r| *r);
    computed(move |_| newest.get_clone().is_some_and(|time| time > read.get_clone()))
}

fn subtitle(message: &Message) -> Prop<Rc<str>> {
    let author = message.author.clone();
    let time = super::data::ago(&message.time).to_string();
    tf("message", "subtitle", move || {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("author", author.clone());
        args.set("time", time.clone());
        args
    })
}

fn reader(messages: Rc<[Message]>) -> Node {
    if let Some(newest) = messages.iter().map(|m| &m.time).max() {
        READ_UP_TO.with(|r| r.set(newest.clone()));
    }
    let pick = Picker::new(messages.first().map(|m| m.id));
    let rows = messages
        .iter()
        .map(|message| {
            pick.row(message.id, (
                bold(Rc::<str>::from(message.title.as_str()), 22.).style(style! { text-overflow: ellipsis; }),
                label(subtitle(message), 16.).color(ink(0.55)).style(style! { text-overflow: ellipsis; }),
            ))
            .style(style! { flex-direction: column; width: 100%; })
            .style(style! { gap: 6px; padding: 10px 12px; })
            .into_node()
        })
        .collect::<Vec<_>>();
    let list = panel()
        .style(style! { padding: 12px 7px 0px 7px; gap: 7px; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; }).style(style! { padding: 0px 10px; height: 40px; }).children(caption(d("inbox"))),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; padding-bottom: 7px; gap: 2px; }).children(rows)),
        ));
    let page = panel().style(style! { padding: 17px; }).children(pick.page(move |id| {
        let Some(message) = messages.iter().find(|m| Some(m.id) == *id) else { return flexbox().into_node() };
        fade_scroll()
            .style(style! { position: absolute; inset: 0px; })
            .children(
                flexbox()
                    .style(style! { flex-direction: column; width: 100%; gap: 8px; })
                    .children((
                        bold(Rc::<str>::from(message.title.as_str()), 36.).text_wrap(true),
                        label(subtitle(message), 16.).color(ink(0.55)),
                        flexbox().style(style! { width: 100%; height: 1px; }).background(ink(0.1)),
                        super::md::markdown(&message.content, 22.),
                    )),
            )
            .into_node()
    }));
    split(Page::Mail, 0, 336., || true, pick, list, page)
}

/// The messages page. Phira only sends messages to signed-in players.
pub fn view() -> Node {
    let me = super::data::store().me;
    // Signed out, or a session the server no longer takes: the same
    // prompt to sign in.
    let sign_in = || {
        block(
            Page::Mail,
            0,
            flexbox()
                .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: 11px; })
                .children((
                    notice("user-plus", d("mail-sign-in")),
                    super::text_button(t("login", "login"), 22., true)
                        .style(style! { padding: 7px 17px; })
                        .on_activate(super::login::open),
                )),
        )
    };
    let retry = signal(0_u32);
    let body = keyed(computed(move |_| me.get_clone().is_some().then(|| retry.get())), move |&attempt| {
        if attempt.is_none() {
            return sign_in();
        }
        let messages: Signal<Load<Vec<Message>>> = net::fetch("/message/list");
        let list = keyed(messages, move |messages| match messages {
            Load::Loading => flexbox()
                .style(style! { position: absolute; left: 34px; top: 84px; flex-direction: column; gap: 6px; })
                .children((0..5).map(|_| skeleton(Some(336.), 66.)).collect::<Vec<_>>())
                .into_node(),
            Load::Failed(error) if error.starts_with("HTTP 401") => sign_in(),
            Load::Failed(error) => flexbox()
                .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; gap: 11px; })
                .children((
                    notice("alert", error.clone()),
                    super::text_button(d("try-again"), 22., true)
                        .style(style! { padding: 7px 17px; })
                        .on_activate(move || retry.update(|r| *r += 1)),
                ))
                .into_node(),
            Load::Ready(list) if list.is_empty() => notice("clock", t("message", "no-msg")),
            Load::Ready(list) => reader(list.iter().cloned().collect()),
        });
        flexbox().style(style! { position: absolute; inset: 0px; pointer-events: box-none; }).children(list).into_node()
    });
    // Feedback, beside the messages whether signed in or not.
    let feedback = flexbox()
        .style(style! { position: absolute; flex-direction: row; right: 34px; top: 31px; })
        .children(super::widgets::action("help", d("feedback"), super::feedback::open));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((body, block(Page::Mail, 2, feedback)))
        .into_node()
}
