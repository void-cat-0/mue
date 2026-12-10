//! Optional Fluent localization for mue applications.
//!
//! # Build a catalog and select a language
//!
//! Register complete Fluent (FTL) resources with [`CatalogBuilder`] before
//! constructing localized views. A (locale, namespace) pair can contain
//! several resources. Different namespaces may reuse message IDs. Every
//! namespace needs an [`en-US`](FALLBACK_LOCALE) resource, but other languages
//! may omit messages or entire namespaces. File loading, directory layout,
//! locale preferences, and system-language negotiation belong to the app.
//! Pass a source string or use `include_str!` to embed a resource.
//!
//! [`I18n`] owns the language-changing capability. [`I18n::set_locale`] accepts
//! exact identifiers from [`I18n::available_locales`] and preserves the current
//! locale on error. The initial locale may be any registered identifier.
//! Each cloneable [`Translator`] selects a namespace and keeps the catalog and
//! selector alive, even after the [`I18n`] handle is dropped. You can pass a
//! translator explicitly or share it through [mue scope context](mue_core::scope)
//! using [`provide`](mue_core::scope::provide) and [`inject`](mue_core::scope::inject).
//! Context lookup follows the scope chain. The catalog and service are confined
//! to the reactive runtime's thread.
//!
//! ```
//! use mue_core::{OwnedScope, signal::{Access, signal}};
//! use mue_i18n::{CatalogBuilder, I18n, fluent_args, langid, tl};
//!
//! let mut builder = CatalogBuilder::new();
//! builder.add_ftl(
//!     langid!("en-US"),
//!     "app",
//!     "greeting = Hello, { $name }\nitems = { $count } items\n",
//! )?;
//! builder.add_ftl(langid!("fr"), "app", "greeting = Bonjour, { $name }\n")?;
//! let i18n = I18n::new(builder.build()?, langid!("fr"))?;
//! let app = i18n.translator("app")?;
//!
//! let fallback = app.format("items", Some(&fluent_args!["count" => 2]));
//! // Fluent adds bidirectional isolation marks around interpolated values.
//! assert_eq!(fallback.text.as_ref(), "\u{2068}2\u{2069} items");
//! assert_eq!(fallback.resolved_locale, Some(langid!("en-US")));
//!
//! let owner = OwnedScope::new();
//! let (greeting, name) = owner.run(|| {
//!     let name = signal(String::from("Ada"));
//!     let greeting = tl!(app, "greeting", "name" => name.get_clone());
//!     (greeting, name)
//! });
//! assert_eq!(greeting.get_clone().as_ref(), "Bonjour, \u{2068}Ada\u{2069}");
//! i18n.set_locale(langid!("en-US"))?;
//! assert_eq!(greeting.get_clone().as_ref(), "Hello, \u{2068}Ada\u{2069}");
//! name.set(String::from("Grace"));
//! assert_eq!(greeting.get_clone().as_ref(), "Hello, \u{2068}Grace\u{2069}");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Reactive text
//!
//! [`Translator::format`] returns an untracked snapshot; [`Translator::text`],
//! [`Translator::text_with`], [`Translator::bind`], and [`tl!`] create reactive
//! text in the current live scope. The i18n reference in mue's guide
//! (`docs/reference/i18n.md`) covers lookup and fallback, diagnostics, and the
//! accepted numeric arguments and `NUMBER` options.

mod catalog;
mod error;
mod number;
mod translator;

pub use catalog::{Catalog, CatalogBuilder};
pub use error::{CatalogError, I18nError, TranslationIssue};
pub use fluent::{FluentArgs, fluent_args};
pub use translator::{I18n, Translation, Translator};
pub use unic_langid::{LanguageIdentifier, langid};

/// The default missing-message fallback, independent of the initial language.
pub const FALLBACK_LOCALE: &str = "en-US";

/// Bind a translated UI string using an explicit namespace translator.
///
/// `tl!(tr, "title")` calls [`Translator::text`]. Named arguments use a `move`
/// provider passed to [`Translator::text_with`] and are evaluated once for each
/// formatting evaluation. The translator and key expressions are evaluated
/// once when the binding is created.
///
/// Create bindings in a live consumer scope and pass owned dynamic strings,
/// for example `tl!(tr, "greeting", "name" => name.get_clone().to_string())`.
/// Tracked reads remain reactive. Keys and arguments are checked at runtime.
#[macro_export]
macro_rules! tl {
    ($translator:expr, $key:expr $(,)?) => {
        ($translator).text($key)
    };
    ($translator:expr, $key:expr, $($name:expr => $value:expr),+ $(,)?) => {
        ($translator).text_with($key, move || {
            let mut args = $crate::FluentArgs::new();
            $(args.set($name, $value);)+
            args
        })
    };
}
