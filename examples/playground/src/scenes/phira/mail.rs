//! Messages: the announcements Phira sends signed-in players, in a list
//! and a reader beside it, and the way into Feedback at the top right.
use super::i18n::{d, t, tf};
use super::net::{self, Load};
use super::widgets::{card, fade_scroll, notice, panel, skeleton};
use super::{Page, block, bold, ink, label, u};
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
        .style(style! { position: absolute; left: {u(0.12)}; top: {u(0.17)}; bottom: {u(0.03)}; width: {u(0.6)}; })
        .children(
            flexbox().style(style! { flex-direction: column; width: 100%; }).gap(u(0.008)).children(
                messages
                    .iter()
                    .enumerate()
                    .map(|(k, message)| {
                        let on = chosen.map(move |c| c == k);
                        card()
                            .style(style! { flex-direction: column; border-radius: {u(0.01)}; flex-shrink: 0; })
                            .style(style! { gap: {u(0.004)}; padding: {(u(0.02), u(0.016))}; })
                            .background(on.map(|on| if on { ink(0.12) } else { ink(0.04) }))
                            .on_activate(move || chosen.set(k))
                            .children((
                                bold(Rc::<str>::from(message.title.as_str()), 0.5).style(style! { text-overflow: ellipsis; }),
                                label(subtitle(message), 0.34).color(ink(0.55)).style(style! { text-overflow: ellipsis; }),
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
            .gap(u(0.014))
            .children((
                bold(Rc::<str>::from(message.title.as_str()), 0.8).text_wrap(true),
                label(subtitle(message), 0.38).color(ink(0.55)),
                flexbox().style(style! { width: 100%; }).height(mue_macroquad::style::Size::Px(1.)).background(ink(0.1)),
                label(Rc::<str>::from(message.content.as_str()), 0.46).text_wrap(true).color(ink(0.85)),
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
                    .style(style! { position: absolute; left: {u(0.77)}; right: {u(0.06)}; top: {u(0.17)}; bottom: {u(0.03)}; padding: {(u(0.03),)}; })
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
                    .gap(u(0.02))
                    .children((
                        notice("user-plus", d("mail-sign-in")),
                        super::text_button(t("login", "login"), 0.5, true)
                            .style(style! { padding: {(u(0.03), u(0.012))}; })
                            .on_activate(super::login::open),
                    )),
            );
        }
        let messages: Signal<Load<Vec<Message>>> = net::fetch("/message/list");
        let list = keyed(messages, move |messages| match messages {
            Load::Loading => flexbox()
                .style(style! { position: absolute; left: {u(0.12)}; top: {u(0.17)}; flex-direction: column; })
                .gap(u(0.01))
                .children((0..5).map(|_| skeleton(Some(0.6), 0.1)).collect::<Vec<_>>())
                .into_node(),
            Load::Failed(error) => notice("refresh", error.clone()),
            Load::Ready(list) if list.is_empty() => notice("clock", t("message", "no-msg")),
            Load::Ready(list) => reader(list.iter().cloned().collect(), chosen),
        });
        flexbox().style(style! { position: absolute; inset: 0px; pointer-events: box-none; }).children(list).into_node()
    });
    // Feedback, beside the messages whether signed in or not.
    let feedback = flexbox()
        .style(style! { position: absolute; flex-direction: row; right: {u(0.06)}; top: {u(0.055)}; })
        .children(super::settings::action("help", d("feedback"), super::feedback::open));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((body, block(Page::Mail, 2, feedback)))
        .into_node()
}
