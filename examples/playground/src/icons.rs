//! The playground's icons: Lucide's SVGs (assets/icons), registered by name.
//!
//! Glyphs such as `→` or `≡` sit on the text baseline, so a centered text box
//! leaves them low. These are drawn centered in a 24-unit square instead and
//! follow the foreground color like text.
use mue_components::*;

/// Outlined icons: name, then the SVG.
const STROKED: &[(&str, &str)] = &[
    ("arrow-right", include_str!("../assets/icons/arrow-right.svg")),
    ("arrow-left", include_str!("../assets/icons/arrow-left.svg")),
    ("chevron-left", include_str!("../assets/icons/chevron-left.svg")),
    ("chevron-right", include_str!("../assets/icons/chevron-right.svg")),
    ("chevron-down", include_str!("../assets/icons/chevron-down.svg")),
    ("arrow-up", include_str!("../assets/icons/arrow-up.svg")),
    ("arrow-down", include_str!("../assets/icons/arrow-down.svg")),
    ("check", include_str!("../assets/icons/check.svg")),
    ("close", include_str!("../assets/icons/x.svg")),
    ("menu", include_str!("../assets/icons/menu.svg")),
    ("plus", include_str!("../assets/icons/plus.svg")),
    ("minus", include_str!("../assets/icons/minus.svg")),
    ("pause", include_str!("../assets/icons/pause.svg")),
    ("settings", include_str!("../assets/icons/settings.svg")),
    ("flag", include_str!("../assets/icons/flag.svg")),
    ("log-out", include_str!("../assets/icons/log-out.svg")),
    ("clock", include_str!("../assets/icons/clock.svg")),
    ("panel-left-close", include_str!("../assets/icons/panel-left-close.svg")),
    ("panel-left-open", include_str!("../assets/icons/panel-left-open.svg")),
    ("user-plus", include_str!("../assets/icons/user-plus.svg")),
    ("user-check", include_str!("../assets/icons/user-check.svg")),
    ("users", include_str!("../assets/icons/users.svg")),
    ("upload", include_str!("../assets/icons/upload.svg")),
    ("download", include_str!("../assets/icons/download.svg")),
    ("pencil", include_str!("../assets/icons/pencil.svg")),
    ("brush", include_str!("../assets/icons/brush.svg")),
    ("refresh", include_str!("../assets/icons/refresh-cw.svg")),
    ("layers", include_str!("../assets/icons/layers.svg")),
    ("shuffle", include_str!("../assets/icons/shuffle.svg")),
    ("link", include_str!("../assets/icons/link.svg")),
    ("grid", include_str!("../assets/icons/layout-grid.svg")),
    ("list", include_str!("../assets/icons/list.svg")),
    ("globe", include_str!("../assets/icons/globe.svg")),
    ("heart-line", include_str!("../assets/icons/heart.svg")),
    ("search", include_str!("../assets/icons/search.svg")),
    ("music", include_str!("../assets/icons/eighth-notes.svg")),
    ("info", include_str!("../assets/icons/info.svg")),
    ("check-circle", include_str!("../assets/icons/circle-check.svg")),
    ("x-circle", include_str!("../assets/icons/circle-x.svg")),
    ("help", include_str!("../assets/icons/circle-question-mark.svg")),
    ("alert", include_str!("../assets/icons/triangle-exclamation-point.svg")),
    ("medal", include_str!("../assets/icons/medal.svg")),
    ("crown", include_str!("../assets/icons/crown.svg")),
    ("send", include_str!("../assets/icons/send.svg")),
    ("repeat", include_str!("../assets/icons/repeat.svg")),
    ("server", include_str!("../assets/icons/server.svg")),
    ("circle-dashed", include_str!("../assets/icons/circle-dashed.svg")),
    ("target", include_str!("../assets/icons/target.svg")),
    ("award", include_str!("../assets/icons/award.svg")),
    ("library-big", include_str!("../assets/icons/library-big.svg")),
    ("palette", include_str!("../assets/icons/palette.svg")),
    ("pen-tool", include_str!("../assets/icons/pen-tool.svg")),
    ("folder", include_str!("../assets/icons/folder.svg")),
    ("podium", include_str!("../assets/icons/trophy.svg")),
    ("mail", include_str!("../assets/icons/mail.svg")),
    ("monitor", include_str!("../assets/icons/monitor.svg")),
    ("smartphone", include_str!("../assets/icons/smartphone.svg")),
    ("paperclip", include_str!("../assets/icons/paperclip.svg")),
    ("message", include_str!("../assets/icons/message-square.svg")),
    ("lock", include_str!("../assets/icons/lock.svg")),
    ("trash", include_str!("../assets/icons/trash.svg")),
    ("image", include_str!("../assets/icons/image.svg")),
    ("shield", include_str!("../assets/icons/shield.svg")),
    ("copy", include_str!("../assets/icons/copy.svg")),
    ("ban", include_str!("../assets/icons/ban.svg")),
    ("waveform", include_str!("../assets/icons/audio-waveform.svg")),
    ("file", include_str!("../assets/icons/file-text.svg")),
    ("eye", include_str!("../assets/icons/eye.svg")),
    ("eye-off", include_str!("../assets/icons/eye-off.svg")),
    ("inbox", include_str!("../assets/icons/inbox.svg")),
    ("sort", include_str!("../assets/icons/arrow-down-up.svg")),
    ("history", include_str!("../assets/icons/history.svg")),
];

/// Icons drawn solid: their outline filled with the text color.
const FILLED: &[(&str, &str)] = &[
    ("star", include_str!("../assets/icons/star.svg")),
    ("heart", include_str!("../assets/icons/heart.svg")),
    ("play", include_str!("../assets/icons/play.svg")),
];

/// Lucide's license, for the licenses page.
pub const NOTICE: &str = include_str!("../assets/icons/LICENSE-Lucide.txt");

/// Register every playground icon. Call once before building pages.
pub fn register() {
    for (name, svg) in STROKED {
        register_icon(*name, SvgDocument::parse(svg).expect("valid icon"));
    }
    for (name, svg) in FILLED {
        let svg = svg.replacen(r#"fill="none""#, r#"fill="currentColor""#, 1);
        register_icon(*name, SvgDocument::parse(&svg).expect("valid icon"));
    }
}

/// A registered playground icon, 1em square in the current text color.
pub fn ico(name: &str) -> IconBuilder {
    icon_named(name)
}
