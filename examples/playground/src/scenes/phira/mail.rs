//! Messages: the announcements Phira sends signed-in players, in a list
//! and a reader beside it, and the way into Feedback at the top right.
use mue_macroquad::style::Size;
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{card, fade_scroll, notice, panel, skeleton};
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

fn reader(messages: Rc<[Message]>, chosen: Signal<usize>) -> Node {
    let list = fade_scroll()
        .style(style! { position: absolute; left: {Size::Px(68.)}; top: {Size::Px(96.)}; bottom: {Size::Px(16.)}; width: {Size::Px(336.)}; })
        .children(
            flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(4.)).children(
                messages
                    .iter()
                    .enumerate()
                    .map(|(k, message)| {
                        let on = chosen.map(move |c| c == k);
                        card()
                            .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; flex-shrink: 0; })
                            .style(style! { gap: {Size::Px(2.)}; padding: {(Size::Px(12.), Size::Px(9.))}; })
                            .background(on.map(|on| if on { ink(0.12) } else { ink(0.04) }))
                            .on_activate(move || chosen.set(k))
                            .children((
                                bold(Rc::<str>::from(message.title.as_str()), 16.).style(style! { text-overflow: ellipsis; }),
                                label(subtitle(message), 12.).color(ink(0.55)).style(style! { text-overflow: ellipsis; }),
                            ))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            ),
        );
    let shown = keyed(chosen, move |&k| {
        let Some(message) = messages.get(k) else { return flexbox().into_node() };
        flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(8.))
            .children((
                bold(Rc::<str>::from(message.title.as_str()), 28.).text_wrap(true),
                label(subtitle(message), 12.).color(ink(0.55)),
                flexbox().style(style! { width: 100%; }).height(mue_macroquad::style::Size::Px(1.)).background(ink(0.1)),
                label(Rc::<str>::from(message.content.as_str()), 16.).text_wrap(true).color(ink(0.85)),
            ))
            .into_node()
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Mail, 0, list),
            block(
                Page::Mail,
                1,
                panel()
                    .style(style! { position: absolute; left: {Size::Px(432.)}; right: {Size::Px(34.)}; top: {Size::Px(96.)}; bottom: {Size::Px(16.)}; padding: {(Size::Px(16.),)}; })
                    .children(fade_scroll().style(style! { flex: 1; min-height: 0px; width: 100%; }).children(shown)),
            ),
        ))
        .into_node()
}

/// The messages page. Phira only sends messages to signed-in players.
pub fn view() -> Node {
    let me = super::data::store().me;
    let chosen = signal(0usize);
    let body = keyed(me.map(|me| me.is_some()), move |&signed_in| {
        if !signed_in {
            return block(
                Page::Mail,
                0,
                flexbox()
                    .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                    .gap(Size::Px(12.))
                    .children((
                        notice("user-plus", d("mail-sign-in")),
                        super::text_button(t("login", "login"), 16., true)
                            .style(style! { padding: {(Size::Px(16.), Size::Px(7.))}; })
                            .on_activate(super::login::open),
                    )),
            );
        }
        let messages: Signal<Load<Vec<Message>>> = net::fetch("/message/list");
        let list = keyed(messages, move |messages| match messages {
            Load::Loading => flexbox()
                .style(style! { position: absolute; left: {Size::Px(68.)}; top: {Size::Px(96.)}; flex-direction: column; })
                .gap(Size::Px(6.))
                .children((0..5).map(|_| skeleton(Some(336.), 56.)).collect::<Vec<_>>())
                .into_node(),
            Load::Failed(error) => notice("refresh", error.clone()),
            Load::Ready(list) if list.is_empty() => notice("clock", t("message", "no-msg")),
            Load::Ready(list) => reader(list.iter().cloned().collect(), chosen),
        });
        flexbox().style(style! { position: absolute; inset: 0px; pointer-events: box-none; }).children(list).into_node()
    });
    // Feedback, beside the messages whether signed in or not.
    let feedback = flexbox()
        .style(style! { position: absolute; flex-direction: row; right: {Size::Px(34.)}; top: {Size::Px(30.)}; })
        .children(super::settings::action("help", d("feedback"), super::feedback::open));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((body, block(Page::Mail, 2, feedback)))
        .into_node()
}
