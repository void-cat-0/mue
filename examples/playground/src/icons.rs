//! The playground's icons: small SVG drawings registered by name.
//!
//! Glyphs such as `→` or `≡` sit on the text baseline, so a centered text box
//! leaves them low. These are drawn centered in a 24-unit square instead and
//! follow the foreground color like text.
use mue_components::*;

const STROKE: &str = r#"fill="none" stroke="currentColor" stroke-width="2"
    stroke-linecap="round" stroke-linejoin="round""#;

const STROKED: [(&str, &str); 10] = [
    ("arrow-right", r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#),
    ("arrow-left", r#"<path d="M19 12H5M11 6l-6 6 6 6"/>"#),
    ("chevron-left", r#"<path d="M15 6l-6 6 6 6"/>"#),
    ("chevron-right", r#"<path d="M9 6l6 6-6 6"/>"#),
    ("check", r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#),
    ("close", r#"<path d="M6 6l12 12M18 6L6 18"/>"#),
    ("menu", r#"<path d="M4 7h16M4 12h16M4 17h16"/>"#),
    ("plus", r#"<path d="M12 5v14M5 12h14"/>"#),
    ("pause", r#"<path d="M9 6v12M15 6v12"/>"#),
    ("settings", r#"<circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/>"#),
];

const FILLED: [(&str, &str); 3] = [
    ("star", "M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"),
    ("heart", "M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z"),
    ("play", "M8 5.5v13l10.5-6.5z"),
];

/// Register every playground icon. Call once before building pages.
pub fn register() {
    for (name, body) in STROKED {
        let svg = format!(r#"<svg viewBox="0 0 24 24" {STROKE}>{body}</svg>"#);
        register_icon(name, SvgDocument::parse(&svg).expect("valid icon"));
    }
    for (name, path) in FILLED {
        let svg = format!(r#"<svg viewBox="0 0 24 24"><path d="{path}" fill="currentColor"/></svg>"#);
        register_icon(name, SvgDocument::parse(&svg).expect("valid icon"));
    }
}

/// A registered playground icon, 1em square in the current text color.
pub fn ico(name: &str) -> IconBuilder {
    icon_named(name)
}
