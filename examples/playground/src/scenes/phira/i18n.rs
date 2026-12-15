//! Phira's own translations (its Fluent files, 15 languages) through
//! mue-i18n, and a `demo` namespace for the screens Phira does not have.
//! A message missing in the chosen language shows in English.
use mue_core::prelude::*;
use mue_i18n::{CatalogBuilder, FluentArgs, I18n, Translator, langid};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Phira's languages and their names (prpr-l10n's list).
pub const LANGUAGES: [(&str, &str); 15] = [
    ("en-US", "English"),
    ("zh-CN", "简体中文"),
    ("zh-TW", "繁體中文"),
    ("ja-JP", "日本語"),
    ("ko-KR", "한국어"),
    ("de-DE", "Deutsch"),
    ("fr-FR", "Français"),
    ("id-ID", "Bahasa Indonesia"),
    ("mn-MN", "Монгол"),
    ("pl-PL", "Polski"),
    ("pt-BR", "Português (Brasil)"),
    ("ru-RU", "Русский"),
    ("th-TH", "แบบไทย"),
    ("tr-TR", "Türkçe"),
    ("vi-VN", "Tiếng Việt"),
];

macro_rules! ftl {
    ($lang:literal, [$($ns:literal),*]) => {
        &[$(($ns, include_str!(concat!("../../../assets/phira/locales/", $lang, "/", $ns, ".ftl")))),*]
    };
}

macro_rules! phira_locales {
    ($($lang:literal),*) => {
        &[$(($lang, ftl!($lang, [
            "home", "library", "song", "settings", "profile", "chart_order", "common", "login", "tags", "rate",
            "cali", "local", "ending", "chart_info", "respack", "message", "event", "multiplayer"
        ]))),*]
    };
}

type Locale = (&'static str, &'static [(&'static str, &'static str)]);

const PHIRA: &[Locale] = phira_locales!(
    "en-US", "zh-CN", "zh-TW", "ja-JP", "ko-KR", "de-DE", "fr-FR", "id-ID", "mn-MN", "pl-PL", "pt-BR", "ru-RU",
    "th-TH", "tr-TR", "vi-VN"
);

/// Strings of the demo's own screens.
const DEMO: [(&str, &str); 2] = [
    ("en-US", include_str!("locales/en-US.ftl")),
    ("zh-CN", include_str!("locales/zh-CN.ftl")),
];

struct State {
    i18n: I18n,
    translators: RefCell<HashMap<&'static str, Translator>>,
}

mue::core::local! {
    static STATE: Rc<State> = Rc::new(build());
}

fn build() -> State {
    let mut catalog = CatalogBuilder::new();
    let mut add = |lang: &str, ns: &str, source: &str| {
        let Ok(locale) = lang.parse() else { return };
        // A resource the checker refuses only loses that file's messages.
        if let Err(error) = catalog.add_ftl(locale, ns, source) {
            #[cfg(debug_assertions)]
            eprintln!("phira i18n: skipped {lang}/{ns}: {error}");
            let _ = error;
        }
    };
    for (lang, files) in PHIRA {
        for (ns, source) in *files {
            add(lang, ns, source);
        }
    }
    for (lang, source) in DEMO {
        add(lang, "demo", source);
    }
    let catalog = catalog.build().expect("the English resources load");
    let i18n = Scope::null().run(|| I18n::new(catalog, langid!("en-US")).expect("English is registered"));
    State { i18n, translators: RefCell::default() }
}

fn translator(ns: &'static str) -> Translator {
    STATE.with(|state| {
        state
            .translators
            .borrow_mut()
            .entry(ns)
            .or_insert_with(|| state.i18n.translator(ns).expect("a registered namespace"))
            .clone()
    })
}

/// A message of namespace `ns`, following the language.
pub fn t(ns: &'static str, key: &'static str) -> Prop<Rc<str>> {
    translator(ns).text(key)
}

/// A message of the demo's own namespace.
pub fn d(key: &'static str) -> Prop<Rc<str>> {
    t("demo", key)
}

/// A message with arguments.
pub fn tf(ns: &'static str, key: &'static str, args: impl Fn() -> FluentArgs<'static> + 'static) -> Prop<Rc<str>> {
    translator(ns).text_with(key, args)
}

/// A one-time snapshot, for toasts.
pub fn now(ns: &'static str, key: &'static str) -> Rc<str> {
    translator(ns).format(key, None).text
}

/// A message with arguments, formatted now: for values computed from
/// other state (a form's problem). Tracks the language.
pub fn now_with(ns: &'static str, key: &'static str, args: &FluentArgs<'_>) -> Rc<str> {
    let _ = language();
    translator(ns).format(key, Some(args)).text
}

/// The chosen language's index in [`LANGUAGES`]. Tracked.
pub fn language() -> usize {
    let locale = STATE.with(|state| state.i18n.locale()).get_clone().to_string();
    LANGUAGES.iter().position(|(id, _)| *id == locale).unwrap_or(0)
}

pub fn set_language(index: usize) {
    let Ok(locale) = LANGUAGES[index].0.parse() else { return };
    STATE.with(|state| {
        let _ = state.i18n.set_locale(locale);
    });
}
