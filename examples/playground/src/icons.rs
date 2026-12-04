//! The playground's icons: small SVG drawings registered by name.
//!
//! Glyphs such as `→` or `≡` sit on the text baseline, so a centered text box
//! leaves them low. These are drawn centered in a 24-unit square instead and
//! follow the foreground color like text.
use mue_components::*;

const STROKE: &str = r#"fill="none" stroke="currentColor" stroke-width="2"
    stroke-linecap="round" stroke-linejoin="round""#;

const STROKED: [(&str, &str); 47] = [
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
    ("arrow-up", r#"<path d="M12 19V5M6 11l6-6 6 6"/>"#),
    ("arrow-down", r#"<path d="M12 5v14M6 13l6 6 6-6"/>"#),
    ("chevron-down", r#"<path d="M6 9l6 6 6-6"/>"#),
    ("minus", r#"<path d="M5 12h14"/>"#),
    ("flag", r#"<path d="M5 21V4M5 4h11l-2 4 2 4H5"/>"#),
    ("log-out", r#"<path d="M15 4h3a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-3M10 17l-5-5 5-5M5 12h11"/>"#),
    ("clock", r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>"#),
    ("user-plus", r#"<circle cx="10" cy="8" r="3.5"/><path d="M3.5 19.5a6.5 6.5 0 0 1 13 0M19 8v6M16 11h6"/>"#),
    ("user-check", r#"<circle cx="10" cy="8" r="3.5"/><path d="M3.5 19.5a6.5 6.5 0 0 1 13 0M16 11.5l2 2 4-4"/>"#),
    ("upload", r#"<path d="M12 16V4M7 9l5-5 5 5M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3"/>"#),
    ("pencil", r#"<path d="M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4"/>"#),
    ("refresh", r#"<path d="M20 11a8 8 0 0 0-14.6-4.5L4 8M4 4v4h4M4 13a8 8 0 0 0 14.6 4.5L20 16M20 20v-4h-4"/>"#),
    ("layers", r#"<path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/>"#),
    ("shuffle", r#"<path d="M4 7h3c4 0 6 10 10 10h3M4 17h3c1.6 0 2.9-1.6 4-3.6M13 9.6C14.1 8.1 15.4 7 17 7h3M17 4l3 3-3 3M17 14l3 3-3 3"/>"#),
    ("link", r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#),
    ("grid", r#"<path d="M4 4h6.5v6.5H4zM13.5 4H20v6.5h-6.5zM4 13.5h6.5V20H4zM13.5 13.5H20V20h-6.5z"/>"#),
    ("list", r#"<path d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01"/>"#),
    ("globe", r#"<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.5 2.6 3.6 5.4 3.6 8.5s-1.1 5.9-3.6 8.5c-2.5-2.6-3.6-5.4-3.6-8.5S9.5 6.1 12 3.5z"/>"#),
    ("users", r#"<circle cx="9" cy="8" r="3.5"/><path d="M2.5 19.5a6.5 6.5 0 0 1 13 0M16 4.7a3.5 3.5 0 0 1 0 6.6M18.5 14.2a6.5 6.5 0 0 1 3 5.3"/>"#),
    ("heart-line", r#"<path d="M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z"/>"#),
    ("search", r#"<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>"#),
    ("music", r#"<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>"#),
    ("info", r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 7.5v.5"/>"#),
    ("check-circle", r#"<circle cx="12" cy="12" r="8.5"/><path d="M8.5 12.5l2.5 2.5 4.5-5"/>"#),
    ("alert", r#"<path d="M12 4l9 15.5H3zM12 10v4M12 17v.5"/>"#),
    ("medal", r#"<path d="M8 3h8l-2.5 6h-3zM9.5 3L12 9M14.5 3L12 9"/><circle cx="12" cy="15" r="5.5"/><path d="M12 12.5l.9 1.8 2 .3-1.45 1.4.35 2-1.8-.95-1.8.95.35-2-1.45-1.4 2-.3z"/>"#),
    ("folder", r#"<path d="M3.5 6.5a1.5 1.5 0 0 1 1.5-1.5h4.2l2 2.2H19a1.5 1.5 0 0 1 1.5 1.5v9.3a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5z"/>"#),
    ("podium", r#"<path d="M9 20V9h6v11M3 20v-7h6M15 20v-4h6v4M2.5 20h19"/>"#),
    ("mail", r#"<rect x="3.5" y="5.5" width="17" height="13" rx="1.5"/><path d="M4 7l8 6 8-6"/>"#),
    ("x-circle", r#"<circle cx="12" cy="12" r="8.5"/><path d="M9 9l6 6M15 9l-6 6"/>"#),
    ("monitor", r#"<rect x="3" y="4.5" width="18" height="12" rx="2"/><path d="M8.5 20h7M12 16.5V20"/>"#),
    ("smartphone", r#"<rect x="6.5" y="3" width="11" height="18" rx="2.5"/><path d="M11 17.5h2"/>"#),
    ("globe", r#"<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.5 2.6 3.5 5.4 3.5 8.5s-1 5.9-3.5 8.5c-2.5-2.6-3.5-5.4-3.5-8.5s1-5.9 3.5-8.5z"/>"#),
    ("download", r#"<path d="M12 4v11M7 10.5l5 5 5-5M5 19.5h14"/>"#),
    ("help", r#"<circle cx="12" cy="12" r="8.5"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6v.6M12 17h.01"/>"#),
    ("paperclip", r#"<path d="M20 11.5l-7.8 7.8a4.6 4.6 0 0 1-6.5-6.5l8.1-8.1a3 3 0 0 1 4.3 4.3l-8 8a1.5 1.5 0 0 1-2.1-2.1l7.3-7.3"/>"#),
    ("message", r#"<path d="M5 18.5V7a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H8.5z"/>"#),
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
