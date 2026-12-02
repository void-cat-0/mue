//! Signing in: email and password, sent to the Phira API's `/login`. The
//! session token stays in memory until the scene closes; with it, the
//! library shows your clears and bests, and Studio shows your charts.
use super::data;
use super::widgets::{field, modal, primary};
use super::{bold, glyph, icons, label, u};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputKind,
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt},
};
use std::rc::Rc;

thread_local! {
    static OPEN: Signal<bool> = Scope::null().run(|| signal(false));
}

fn open_state() -> Signal<bool> {
    OPEN.with(|o| *o)
}

pub fn open() {
    open_state().set(true);
}

/// Close the sheet; false when it was not open.
pub fn close() -> bool {
    let open = open_state();
    if !open.get_untracked() {
        return false;
    }
    open.set(false);
    true
}

fn sheet() -> Node {
    let email = signal(String::new());
    let password = signal(String::new());
    let busy = signal(false);
    let error = signal(None::<Rc<str>>);
    let ready = computed(move |_| email.get_clone().contains('@') && !password.get_clone().is_empty());
    let submit = move || {
        busy.set(true);
        error.set(None);
        data::sign_in(email.get_clone_untracked(), password.get_clone_untracked(), move |result| {
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    password.set(String::new());
                    open_state().set(false);
                    if let Some(me) = data::store().me.get_clone_untracked() {
                        super::note(format!("Signed in as {}", me.name));
                    }
                }
                Err(message) => {
                    let _ = error.try_set(Some(message.into()));
                }
            }
        });
    };
    flexbox()
        .style(style! { flex-direction: column; })
        .gap(u(0.02))
        .children((
            flexbox().style(style! { flex-direction: row; align-items: center; }).gap(u(0.016)).children((
                image(icons().icon.clone()).object_cover().style(style! { border-radius: {u(0.01)}; }).width(u(0.07)).height(u(0.07)),
                bold("Sign in to Phira", 0.75),
            )),
            field(email, "Email", TextInputKind::Email),
            field(password, "Password", TextInputKind::Password),
            keyed(error, |error| match error {
                Some(message) => flexbox()
                    .style(style! { flex-direction: row; align-items: center; })
                    .gap(u(0.01))
                    .children((
                        glyph(&icons().warn, 0.03, Brush::Solid(Color::from_rgba(0xFF, 0x9A, 0x9A, 255))),
                        label(message.clone(), 0.4).text_wrap(true).color(Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0xB0, 255))),
                    ))
                    .into_node(),
                None => flexbox().into_node(),
            }),
            primary("Sign in", ready, *busy, submit),
        ))
        .into_node()
}

pub fn view() -> Node {
    modal(*open_state(), 0.8, || { close(); }, sheet)
}
