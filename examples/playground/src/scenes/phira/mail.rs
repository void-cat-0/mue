//! Messages: the announcements Phira sends signed-in players, in a list
//! and a reader, laid out as Feedback is ([`split`]), and the way into
//! Feedback at the top right.
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{Picker, caption, fade_scroll, notice, panel, skeleton, split};
use super::{Page, block, bold, ink, label};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::style::{Size, Styleable, StyleableExt};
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
    let pick = Picker::new(messages.first().map(|m| m.id));
    let rows = messages
        .iter()
        .map(|message| {
            pick.row(message.id, (
                bold(Rc::<str>::from(message.title.as_str()), 22.).style(style! { text-overflow: ellipsis; }),
                label(subtitle(message), 16.).color(ink(0.55)).style(style! { text-overflow: ellipsis; }),
            ))
            .style(style! { flex-direction: column; width: 100%; })
            .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(10.))}; })
            .into_node()
        })
        .collect::<Vec<_>>();
    let list = panel()
        .style(style! { padding: {(Size::Px(7.), Size::Px(12.), Size::Px(0.), Size::Px(7.))}; gap: {Size::Px(7.)}; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; flex-shrink: 0; }).style(style! { padding: {(Size::Px(10.), Size::Px(9.))}; }).children(caption(d("inbox"))),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; padding-bottom: {Size::Px(7.)}; }).gap(Size::Px(2.)).children(rows)),
        ));
    let page = panel().style(style! { padding: {(Size::Px(17.),)}; }).children(pick.page(move |id| {
        let Some(message) = messages.iter().find(|m| Some(m.id) == *id) else { return flexbox().into_node() };
        fade_scroll()
            .style(style! { position: absolute; inset: 0px; })
            .children(
                flexbox()
                    .style(style! { flex-direction: column; width: 100%; })
                    .gap(Size::Px(8.))
                    .children((
                        bold(Rc::<str>::from(message.title.as_str()), 36.).text_wrap(true),
                        label(subtitle(message), 16.).color(ink(0.55)),
                        flexbox().style(style! { width: 100%; }).height(Size::Px(1.)).background(ink(0.1)),
                        label(Rc::<str>::from(message.content.as_str()), 22.).text_wrap(true).color(ink(0.85)),
                    )),
            )
            .into_node()
    }));
    split(Page::Mail, 0, 336., || true, pick, list, page)
}

/// The messages page. Phira only sends messages to signed-in players.
pub fn view() -> Node {
    let me = super::data::store().me;
    let body = keyed(me.map(|me| me.is_some()), move |&signed_in| {
        if !signed_in {
            return block(
                Page::Mail,
                0,
                flexbox()
                    .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                    .gap(Size::Px(11.))
                    .children((
                        notice("user-plus", d("mail-sign-in")),
                        super::text_button(t("login", "login"), 22., true)
                            .style(style! { padding: {(Size::Px(17.), Size::Px(7.))}; })
                            .on_activate(super::login::open),
                    )),
            );
        }
        let messages: Signal<Load<Vec<Message>>> = net::fetch("/message/list");
        let list = keyed(messages, move |messages| match messages {
            Load::Loading => flexbox()
                .style(style! { position: absolute; left: {Size::Px(34.)}; top: {Size::Px(84.)}; flex-direction: column; })
                .gap(Size::Px(6.))
                .children((0..5).map(|_| skeleton(Some(336.), 66.)).collect::<Vec<_>>())
                .into_node(),
            Load::Failed(error) => notice("refresh", error.clone()),
            Load::Ready(list) if list.is_empty() => notice("clock", t("message", "no-msg")),
            Load::Ready(list) => reader(list.iter().cloned().collect()),
        });
        flexbox().style(style! { position: absolute; inset: 0px; pointer-events: box-none; }).children(list).into_node()
    });
    // Feedback, beside the messages whether signed in or not.
    let feedback = flexbox()
        .style(style! { position: absolute; flex-direction: row; right: {Size::Px(34.)}; top: {Size::Px(31.)}; })
        .children(super::settings::action("help", d("feedback"), super::feedback::open));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((body, block(Page::Mail, 2, feedback)))
        .into_node()
}
