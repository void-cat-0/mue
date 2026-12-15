//! Signing in: email and password, sent to the Phira API's `/login`. The
//! session token stays in memory until the scene closes; with it, the
//! library shows your clears and bests, and Studio shows your charts.
//!
//! The same sheet resets a forgotten password and registers an account, as
//! Phira's login panel and website do: an email, then "check your email"
//! with a countdown before the email can be sent again. Those requests are
//! built but never sent; only signing in talks to the API.
use super::data;
use super::i18n::{d, t, tf};
use super::widgets::{modal, primary, problem, steps, text_link};
use super::{bold, ink, label};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::{TextInputAction, TextInputKind},
    style::Styleable,
};
use std::rc::Rc;

/// Phira's limits on names and passwords (its `login.rs`).
pub const NAME_LEN: (usize, usize) = (2, 14);
pub const PASSWORD_LEN: (usize, usize) = (8, 32);

/// The sheet's steps.
const SIGN_IN: usize = 0;
const FORGOT: usize = 1;
const RESET_SENT: usize = 2;
const REGISTER: usize = 3;
const ACTIVATE: usize = 4;

/// Seconds before an email can be sent again.
pub const RESEND_AFTER: u32 = 60;

mue::core::local! {
    static OPEN: Signal<bool> = Scope::null().run(|| signal(false));
    static STEP: Signal<usize> = Scope::null().run(|| signal(SIGN_IN));
}

fn open_state() -> Signal<bool> {
    OPEN.with(|o| *o)
}

fn step_state() -> Signal<usize> {
    STEP.with(|s| *s)
}

/// Open the sheet on its sign-in step.
pub fn open() {
    step_state().set(SIGN_IN);
    open_state().set(true);
}

/// Whether the sign-in sheet is open. Untracked.
pub fn is_open() -> bool {
    open_state().get_untracked()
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

/// A text field in Phira's dark style (as [`super::widgets::field`]) whose
/// Enter key, or the soft keyboard's action key, does `action`: Next moves
/// on to the following field, Go runs `submit`.
pub fn entry(
    model: Signal<String>,
    placeholder: impl Into<Prop<Rc<str>>>,
    kind: TextInputKind,
    action: TextInputAction,
    submit: impl Fn() + 'static,
) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 7px; })
        .style(style! { padding: 0px 11px; height: 48px; })
        .background(ink(0.07))
        .children(
            input()
                .model(model)
                .kind(kind)
                .placeholder(placeholder)
                .action(action)
                .on_submit(move |pressed| {
                    if matches!(pressed, TextInputAction::Go | TextInputAction::Done | TextInputAction::Send) {
                        submit();
                    }
                })
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {super::text_color()}; })
                .style(style! { font-size: 16px; }),
        )
        .into_node()
}

/// An [`entry`] that moves on to the next field.
pub fn next(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>, kind: TextInputKind) -> Node {
    entry(model, placeholder, kind, TextInputAction::Next, || {})
}

/// An [`entry`] that ends a form: its key runs `submit` while `ready`.
pub fn last(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>, kind: TextInputKind, ready: ReadSignal<bool>, submit: impl Fn() + 'static) -> Node {
    entry(model, placeholder, kind, TextInputAction::Go, move || {
        if ready.get_untracked() {
            submit();
        }
    })
}

/// Whether `email` looks like an address.
pub fn valid_email(email: &str) -> bool {
    let email = email.trim();
    email.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.') && !host.ends_with('.') && !email.contains(' '))
}

fn length_rule(key: &'static str, (min, max): (usize, usize)) -> Rc<str> {
    let mut args = mue_i18n::FluentArgs::new();
    args.set("min", min);
    args.set("max", max);
    super::i18n::now_with("login", key, &args)
}

/// What is wrong with a player name, by Phira's rules.
pub fn name_problem(name: &str) -> Option<Rc<str>> {
    if !(NAME_LEN.0..=NAME_LEN.1).contains(&name.chars().count()) {
        return Some(length_rule("name-length-req", NAME_LEN));
    }
    if name.chars().any(|c| c != '_' && c != '-' && !c.is_alphanumeric()) {
        return Some(super::i18n::now("login", "name-has-illegal-char"));
    }
    None
}

/// What is wrong with a new password and its confirmation.
pub fn password_problem(password: &str, again: &str) -> Option<Rc<str>> {
    if !(PASSWORD_LEN.0..=PASSWORD_LEN.1).contains(&password.chars().count()) {
        return Some(length_rule("pwd-length-req", PASSWORD_LEN));
    }
    if !again.is_empty() && again != password {
        return Some(super::i18n::now("demo", "password-mismatch"));
    }
    None
}

/// A countdown in whole seconds, ticking while the sheet lives.
pub fn countdown() -> Signal<u32> {
    let left = signal(0_u32);
    use_interval(1., move || {
        if left.get_untracked() > 0 {
            left.update(|n| *n -= 1);
        }
    });
    left
}

/// "Check your email": the address it went to, why nothing arrives, and a
/// resend button that counts down first.
pub fn check_email(sent_to: Signal<String>, line: &'static str, left: Signal<u32>, back: impl Fn() + 'static) -> Node {
    let resend = d("resend");
    let wait = tf("demo", "resend-in", move || {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("seconds", left.get());
        args
    });
    let resend_text = computed(move |_| if left.get() == 0 { resend.get_clone() } else { wait.get_clone() });
    let to = tf("demo", line, move || {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("email", sent_to.get_clone());
        args
    });
    let ready = left.map(|n| n == 0);
    flexbox()
        .style(style! { flex-direction: column; align-items: center; gap: 10px; })
        .children((
            flexbox()
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; margin-top: 6px; width: 67px; height: 67px; })
                .background(ink(0.07))
                .children(super::widgets::icon("mail", 31., ink(0.95))),
            bold(d("check-email"), 32.),
            label(to, 19.).color(ink(0.7)).text_wrap(true).style(style! { text-align: center; }),
            flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children((
                super::widgets::icon("upload", 15., ink(0.5)),
                label(d("not-sent"), 16.).color(ink(0.55)),
            )),
            flexbox().style(style! { flex-direction: column; width: 100%; margin-top: 6px; }).children(primary(resend_text, ready, computed(|_| false), move || {
                left.set(RESEND_AFTER);
                super::note(format!("{} · {}", super::i18n::now("demo", "resend"), super::i18n::now("demo", "not-sent")));
            })),
            text_link(t("login", "back-login"), back),
        ))
        .into_node()
}

fn sheet() -> Node {
    let step = step_state();
    let email = signal(String::new());
    let password = signal(String::new());
    let busy = signal(false);
    let error = signal(None::<Rc<str>>);
    let ready = computed(move |_| valid_email(&email.get_clone()) && !password.get_clone().is_empty());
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
                        super::note_done(format!("{} · {}", super::i18n::now("demo", "signed-in"), me.name));
                    }
                }
                Err(message) => {
                    let _ = error.try_set(Some(message.into()));
                }
            }
        });
    };
    let sign_in = flexbox()
        .style(style! { flex-direction: column; gap: 11px; })
        .children((
            label(t("login", "login-sub"), 19.).text_wrap(true).color(ink(0.6)),
            next(email, t("login", "email"), TextInputKind::Email),
            last(password, t("login", "password"), TextInputKind::Password, ready, submit),
            problem(error, 11.),
            primary(t("login", "login"), ready, *busy, submit),
            flexbox().style(style! { flex-direction: row; justify-content: space-between; align-items: center; }).children((
                text_link(t("login", "forget-password"), move || {
                    error.set(None);
                    step.set(FORGOT);
                }),
                text_link(t("login", "register"), move || {
                    error.set(None);
                    step.set(REGISTER);
                }),
            )),
        ))
        .into_node();

    // Forgot password: the same email, then "check your email".
    let reset_left = countdown();
    let reset_to = signal(String::new());
    let email_problem = computed(move |_| {
        let e = email.get_clone();
        (!e.trim().is_empty() && !valid_email(&e)).then(|| super::i18n::now("login", "illegal-email"))
    });
    let email_ok = computed(move |_| valid_email(&email.get_clone()));
    let send_reset = move || {
        reset_to.set(email.get_clone_untracked().trim().to_string());
        reset_left.set(RESEND_AFTER);
        step.set(RESET_SENT);
    };
    let forgot = flexbox()
        .style(style! { flex-direction: column; gap: 11px; })
        .children((
            last(email, t("login", "email"), TextInputKind::Email, email_ok, send_reset),
            problem(email_problem, 11.),
            primary(d("send-reset"), email_ok, computed(|_| false), send_reset),
            flexbox().style(style! { flex-direction: row; }).children(text_link(t("login", "back-login"), move || step.set(SIGN_IN))),
        ))
        .into_node();
    let reset_sent = check_email(reset_to, "reset-sent-to", reset_left, move || step.set(SIGN_IN));

    // Registration: email, name, and password twice, then activation.
    let name = signal(String::new());
    let new_password = signal(String::new());
    let again = signal(String::new());
    let register_problem = computed(move |_| {
        let (e, n, p, a) = (email.get_clone(), name.get_clone(), new_password.get_clone(), again.get_clone());
        if !e.trim().is_empty() && !valid_email(&e) {
            return Some(super::i18n::now("login", "illegal-email"));
        }
        if !n.is_empty() {
            if let Some(problem) = name_problem(&n) {
                return Some(problem);
            }
        }
        if !p.is_empty() { password_problem(&p, &a) } else { None }
    });
    let register_ready = computed(move |_| {
        valid_email(&email.get_clone())
            && name_problem(&name.get_clone()).is_none()
            && password_problem(&new_password.get_clone(), &again.get_clone()).is_none()
            && again.get_clone() == new_password.get_clone()
    });
    let activate_left = countdown();
    let activate_to = signal(String::new());
    let register_now = move || {
        activate_to.set(email.get_clone_untracked().trim().to_string());
        activate_left.set(RESEND_AFTER);
        new_password.set(String::new());
        again.set(String::new());
        step.set(ACTIVATE);
    };
    let register = flexbox()
        .style(style! { flex-direction: column; gap: 11px; })
        .children((
            next(email, t("login", "email"), TextInputKind::Email),
            next(name, t("login", "username"), TextInputKind::Text),
            next(new_password, t("login", "password"), TextInputKind::Password),
            last(again, d("confirm-password"), TextInputKind::Password, register_ready, register_now),
            problem(register_problem, 11.),
            primary(t("login", "register"), register_ready, computed(|_| false), register_now),
            flexbox().style(style! { flex-direction: row; }).children(text_link(t("login", "back-login"), move || step.set(SIGN_IN))),
        ))
        .into_node();
    let activate = check_email(activate_to, "activation-sent-to", activate_left, move || step.set(SIGN_IN));

    steps(step, vec![sign_in, forgot, reset_sent, register, activate])
}

pub fn view() -> Node {
    // The title names the step, rolling to the next one.
    let titles = [t("login", "login"), d("reset-password"), t("login", "register")];
    let step = step_state();
    let title = computed(move |_| {
        let index = match step.get() {
            SIGN_IN => 0,
            FORGOT | RESET_SENT => 1,
            _ => 2,
        };
        titles[index].get_clone()
    });
    modal(*open_state(), 448., "user-check", title, || {
        close();
    }, sheet)
}
