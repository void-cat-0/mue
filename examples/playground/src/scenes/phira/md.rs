//! A small Markdown renderer in Phira's style, for chart descriptions,
//! player bios, and ticket messages: headings, paragraphs with bold,
//! italic, code, and links, bullet and numbered lists (nested by two
//! spaces), quotes, code blocks, rules, and images.
//!
//! An image alone in its paragraph fills the width (up to a height);
//! images side by side in one paragraph share a row at one height, each as
//! wide as its picture. `http(s)` images load through [`net::image`];
//! `cover:<id>` shows a demo chart's cover, so the samples work
//! offline. Text takes the color it is built under ([`super::text_color`]),
//! so the same source reads on the page and on artwork.
use super::data;
use super::net;
use super::widgets::{cover, skeleton};
use super::{text_color};
use cosmic_text::Weight;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    font::FamilyOwned,
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt, px},
};
use std::rc::Rc;

/// One styled piece of a line.
#[derive(Clone, Debug, PartialEq)]
enum Inline {
    Text { text: String, bold: bool, italic: bool, code: bool, link: bool },
    Image { url: String },
}

#[derive(Clone, Debug, PartialEq)]
enum Block {
    Heading(u8, Vec<Inline>),
    Paragraph(Vec<Inline>),
    Item { depth: usize, marker: Rc<str>, content: Vec<Inline> },
    Quote(Vec<Inline>),
    Code(String),
    Rule,
}

/// Inline Markdown: `**bold**`, `*italic*` (or `_italic_` between
/// words), `` `code` ``, `[label](url)`, `![alt](url)`, and `\` escapes.
fn inline(source: &str) -> Vec<Inline> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut text = String::new();
    let (mut bold, mut italic) = (false, false);
    let flush = |text: &mut String, out: &mut Vec<Inline>, bold: bool, italic: bool| {
        if !text.is_empty() {
            out.push(Inline::Text { text: std::mem::take(text), bold, italic, code: false, link: false });
        }
    };
    // `[label](url)` from `at` (the `[`): the label and the index after `)`.
    let bracket = |at: usize| -> Option<(String, String, usize)> {
        let close = (at + 1..chars.len()).find(|&i| chars[i] == ']')?;
        if chars.get(close + 1) != Some(&'(') {
            return None;
        }
        let end = (close + 2..chars.len()).find(|&i| chars[i] == ')')?;
        let label: String = chars[at + 1..close].iter().collect();
        let url: String = chars[close + 2..end].iter().collect();
        Some((label, url.trim().to_string(), end + 1))
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                text.push(next.unwrap_or_default());
                i += 2;
            }
            '*' | '_' if next == Some(c) => {
                flush(&mut text, &mut out, bold, italic);
                bold = !bold;
                i += 2;
            }
            '*' => {
                flush(&mut text, &mut out, bold, italic);
                italic = !italic;
                i += 1;
            }
            '_' if {
                let before = i.checked_sub(1).map(|b| chars[b]);
                // Only between words, so snake_case stays as it is.
                let opening = !italic && !before.is_some_and(char::is_alphanumeric) && next.is_some_and(|n| !n.is_whitespace());
                let closing = italic && !next.is_some_and(char::is_alphanumeric);
                opening || closing
            } =>
            {
                flush(&mut text, &mut out, bold, italic);
                italic = !italic;
                i += 1;
            }
            '`' => match (i + 1..chars.len()).find(|&j| chars[j] == '`') {
                Some(end) => {
                    flush(&mut text, &mut out, bold, italic);
                    out.push(Inline::Text { text: chars[i + 1..end].iter().collect(), bold, italic, code: true, link: false });
                    i = end + 1;
                }
                None => {
                    text.push(c);
                    i += 1;
                }
            },
            '!' if next == Some('[') => match bracket(i + 1) {
                Some((_, url, after)) => {
                    flush(&mut text, &mut out, bold, italic);
                    out.push(Inline::Image { url });
                    i = after;
                }
                None => {
                    text.push(c);
                    i += 1;
                }
            },
            '[' => match bracket(i) {
                Some((label, _, after)) => {
                    flush(&mut text, &mut out, bold, italic);
                    out.push(Inline::Text { text: label, bold, italic, code: false, link: true });
                    i = after;
                }
                None => {
                    text.push(c);
                    i += 1;
                }
            },
            _ => {
                text.push(c);
                i += 1;
            }
        }
    }
    flush(&mut text, &mut out, bold, italic);
    out
}

/// A list item's marker and content, with its nesting depth.
fn item(line: &str) -> Option<(usize, Rc<str>, &str)> {
    let depth = line.chars().take_while(|c| *c == ' ').count() / 2;
    let rest = line.trim_start();
    for bullet in ["- ", "* ", "+ "] {
        if let Some(content) = rest.strip_prefix(bullet) {
            return Some((depth, Rc::from("•"), content));
        }
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && rest[digits..].starts_with(". ") {
        return Some((depth, Rc::from(&rest[..digits + 1]), &rest[digits + 2..]));
    }
    None
}

/// Markdown in blocks, line by line.
fn blocks(source: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut quote: Vec<String> = Vec::new();
    let mut code: Option<String> = None;
    // A paragraph keeps its line breaks where a line ends in two spaces
    // or a backslash; other breaks are spaces.
    let join = |lines: &mut Vec<String>| -> String {
        let mut text = String::new();
        let n = lines.len();
        for (k, line) in lines.drain(..).enumerate() {
            let hard = line.ends_with("  ") || line.ends_with('\\');
            text.push_str(line.trim_end_matches('\\').trim());
            if k + 1 < n {
                text.push(if hard { '\n' } else { ' ' });
            }
        }
        text
    };
    let end_text = |out: &mut Vec<Block>, paragraph: &mut Vec<String>, quote: &mut Vec<String>| {
        if !paragraph.is_empty() {
            out.push(Block::Paragraph(inline(&join(paragraph))));
        }
        if !quote.is_empty() {
            out.push(Block::Quote(inline(&join(quote))));
        }
    };
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(body) = code.as_mut() {
            if trimmed.starts_with("```") {
                out.push(Block::Code(std::mem::take(body).trim_end().to_string()));
                code = None;
            } else {
                body.push_str(line);
                body.push('\n');
            }
            continue;
        }
        if trimmed.starts_with("```") {
            end_text(&mut out, &mut paragraph, &mut quote);
            code = Some(String::new());
            continue;
        }
        if trimmed.is_empty() {
            end_text(&mut out, &mut paragraph, &mut quote);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            if !paragraph.is_empty() {
                end_text(&mut out, &mut paragraph, &mut Vec::new());
            }
            quote.push(rest.trim().to_string());
            continue;
        }
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            end_text(&mut out, &mut paragraph, &mut quote);
            out.push(Block::Heading(hashes as u8, inline(trimmed[hashes..].trim())));
            continue;
        }
        if trimmed.len() >= 3 && (trimmed.chars().all(|c| c == '-') || trimmed.chars().all(|c| c == '*')) {
            end_text(&mut out, &mut paragraph, &mut quote);
            out.push(Block::Rule);
            continue;
        }
        if let Some((depth, marker, content)) = item(line) {
            end_text(&mut out, &mut paragraph, &mut quote);
            out.push(Block::Item { depth, marker, content: inline(content.trim()) });
            continue;
        }
        if !quote.is_empty() {
            // A line after a quote without `>` continues it.
            quote.push(trimmed.to_string());
            continue;
        }
        paragraph.push(line.to_string());
    }
    if let Some(body) = code {
        out.push(Block::Code(body.trim_end().to_string()));
    }
    end_text(&mut out, &mut paragraph, &mut quote);
    out
}

/// The first line of text in `source`, without its Markdown: a bio's
/// one-line preview.
pub fn first_line(source: &str) -> String {
    blocks(source)
        .into_iter()
        .find_map(|block| {
            let parts = match block {
                Block::Heading(_, parts) | Block::Paragraph(parts) | Block::Quote(parts) | Block::Item { content: parts, .. } => parts,
                _ => return None,
            };
            let text: String = parts
                .iter()
                .filter_map(|part| match part {
                    Inline::Text { text, .. } => Some(text.as_str()),
                    Inline::Image { .. } => None,
                })
                .collect();
            let text = text.lines().next().unwrap_or("").trim().to_string();
            (!text.is_empty()).then_some(text)
        })
        .unwrap_or_default()
}

/// Whether `source` uses any Markdown beyond plain paragraphs.
pub fn is_rich(source: &str) -> bool {
    blocks(source).iter().any(|block| match block {
        Block::Paragraph(parts) => parts.iter().any(|part| match part {
            Inline::Text { bold, italic, code, link, .. } => *bold || *italic || *code || *link,
            Inline::Image { .. } => true,
        }),
        _ => true,
    })
}

/// Link blue that reads on the text's own background: light on dark
/// pages and artwork, deeper on a light page.
fn link_color(text: &Prop<Brush>) -> cosmic_text::Color {
    let light_text = match text.get_clone_untracked() {
        Brush::Solid(c) => 0.299 * c.r + 0.587 * c.g + 0.114 * c.b > 0.5,
        _ => true,
    };
    if light_text { cosmic_text::Color::rgb(0x7C, 0xB8, 0xFF) } else { cosmic_text::Color::rgb(0x2F, 0x6F, 0xDB) }
}

/// Line height over Phira's text `size` (the font is `size / 1.362`): 1.5
/// times the font, as body text reads.
const LINE: f32 = 1.5 / 1.362;

/// Runs of text as one wrapping paragraph at Phira `size`.
fn paragraph(parts: &[Inline], size: f32, weight: Option<Weight>, color: Prop<Brush>) -> Node {
    let link = link_color(&color);
    let spans = parts
        .iter()
        .filter_map(|part| match part {
            Inline::Text { text, bold, italic, code, link: is_link } => {
                let mut span = Span::new(text.clone());
                if *bold || weight.is_some() {
                    span.style.weight = Some(weight.unwrap_or(Weight::BOLD));
                }
                span.style.italic = *italic;
                if *code {
                    span.style.family = Some(FamilyOwned::Monospace);
                }
                if *is_link {
                    span.style.color = Some(link);
                }
                Some(span)
            }
            Inline::Image { .. } => None,
        })
        .collect::<Vec<_>>();
    document(Document::rich(spans))
        .font_size(size / 1.362)
        .line_height(size * LINE)
        .color(color)
        .style(style! { width: 100%; flex-shrink: 0; })
        .into_node()
}

/// An image filling the width (`row` false) or `row` px tall beside
/// others.
fn picture(url: &str, row: Option<f32>, max_height: f32) -> Node {
    let frame = move |ratio: f32| {
        let frame = flexbox().style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 4px; });
        match row {
            Some(height) => frame.height(height).style(style! { aspect-ratio: {Some(ratio)}; }),
            None => frame.style(style! { width: 100%; aspect-ratio: {Some(ratio)}; max-height: {max_height}; }),
        }
    };
    if let Some(id) = url.strip_prefix("cover:").and_then(|id| id.trim().parse::<i32>().ok()) {
        return match data::local_charts().iter().find(|c| c.id == id) {
            Some(chart) => frame(16. / 9.).children(cover(chart, false)).into_node(),
            None => flexbox().into_node(),
        };
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return flexbox().into_node();
    }
    let texture = net::image(url, 1200);
    let shown = keyed(texture, move |texture| match texture {
        Some(texture) => {
            let ratio = texture.width() / texture.height().max(1.);
            // It fades in over its placeholder's place.
            let shown = super::Anim::new(0.);
            shown.go(1., 0.3);
            frame(ratio)
                .children(image(texture.clone()).object_contain().opacity(computed(move |_| shown.get())).style(style! { position: absolute; inset: 0px; }))
                .into_node()
        }
        None => match row {
            Some(height) => skeleton(Some(height * 16. / 9.), height),
            None => skeleton(None, max_height * 0.6),
        },
    });
    // The placeholder's height eases to the picture's.
    let holder = flexbox().style(style! { flex-direction: column; flex-shrink: 0; width: 100%; }).children(shown);
    match row {
        Some(_) => holder.style(style! { width: auto; }).into_node(),
        None => auto_height(holder).style(style! { width: 100%; flex-shrink: 0; }).into_node(),
    }
}

/// Images and text of one paragraph, in order: text runs as paragraphs,
/// each run of images (spaces between them aside) as one picture or a row.
fn mixed(parts: &[Inline], size: f32, color: Prop<Brush>) -> Vec<Node> {
    enum Group<'a> {
        Text(Vec<Inline>),
        Images(Vec<&'a str>),
    }
    let mut groups: Vec<Group> = Vec::new();
    for part in parts {
        match (part, groups.last_mut()) {
            (Inline::Image { url }, Some(Group::Images(urls))) => urls.push(url),
            (Inline::Image { url }, _) => groups.push(Group::Images(vec![url])),
            (Inline::Text { text, .. }, Some(Group::Images(_))) if text.trim().is_empty() => {}
            (text, Some(Group::Text(run))) => run.push(text.clone()),
            (text, _) => groups.push(Group::Text(vec![text.clone()])),
        }
    }
    groups
        .into_iter()
        .filter_map(|group| match group {
            Group::Text(run) => run
                .iter()
                .any(|p| matches!(p, Inline::Text { text, .. } if !text.trim().is_empty()))
                .then(|| paragraph(&run, size, None, color.clone())),
            Group::Images(urls) if urls.len() == 1 => Some(picture(urls[0], None, size * 13.75)),
            Group::Images(urls) => Some(
                flexbox()
                    .style(style! { flex-direction: row; flex-wrap: wrap; flex-shrink: 0; width: 100%; gap: 6px; })
                    .children(urls.iter().map(|url| picture(url, Some(size * 5.), 0.)).collect::<Vec<_>>())
                    .into_node(),
            ),
        })
        .collect()
}

/// `source` rendered at Phira text `size` (body text; headings scale up).
pub fn markdown(source: &str, size: f32) -> Node {
    let color = text_color();
    let muted = color.clone().map(|brush| match brush {
        Brush::Solid(c) => Brush::Solid(Color { a: c.a * 0.72, ..c }),
        other => other,
    });
    let faint = color.clone().map(|brush| match brush {
        Brush::Solid(c) => Brush::Solid(Color { a: c.a * 0.16, ..c }),
        other => other,
    });
    let blocks = blocks(source);
    let nodes = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| {
            let before = index.checked_sub(1).map_or(0., |i| space_between(&blocks[i], block, size));
            let parts: Vec<Node> = match block.clone() {
                Block::Heading(level, parts) => {
                    let scale = match level {
                        1 => 1.45,
                        2 => 1.25,
                        3 => 1.1,
                        _ => 1.,
                    };
                    vec![paragraph(&parts, size * scale, Some(Weight::BOLD), color.clone())]
                }
                Block::Paragraph(parts) => mixed(&parts, size, color.clone()),
                Block::Item { depth, marker, content } => {
                    let ordered = marker.as_ref() != "•";
                    vec![
                        flexbox()
                            .style(style! { flex-direction: row; align-items: flex-start; width: 100%; flex-shrink: 0; })
                            .style(style! { padding-left: {px(17. * depth as f32)}; gap: 4px; })
                            .children((
                                text(marker)
                                    .font_size(size / 1.362)
                                    .line_height(size * LINE)
                                    .color(if ordered { muted.clone() } else { color.clone() })
                                    .text_wrap(false)
                                    .style(style! { flex-shrink: 0; text-align: right; })
                                    .width(size * if ordered { 0.875 } else { 0.5 }),
                                flexbox()
                                    .style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: 4px; })
                                    .children(mixed(&content, size, color.clone())),
                            ))
                            .into_node(),
                    ]
                }
                Block::Quote(parts) => vec![
                    flexbox()
                        .style(style! { flex-direction: row; width: 100%; flex-shrink: 0; gap: 9px; })
                        .children((
                            flexbox().style(style! { flex-shrink: 0; border-radius: 999px; width: 3px; }).background(faint.clone().map(|b| match b {
                                Brush::Solid(c) => Brush::Solid(Color { a: (c.a * 2.5).min(1.), ..c }),
                                other => other,
                            })),
                            flexbox()
                                .style(style! { flex: 1; min-width: 0px; flex-direction: column; })
                                .style(style! { padding: 2px 0px; })
                                .children(mixed(&parts, size, muted.clone())),
                        ))
                        .into_node(),
                ],
                Block::Code(body) => vec![
                    flexbox()
                        .style(style! { width: 100%; flex-shrink: 0; border-radius: 4px; })
                        .style(style! { padding: 8px 9px; })
                        .background(Brush::Solid(Color::new(0., 0., 0., 0.28)))
                        .children(
                            text(body)
                                .font_family(FamilyOwned::Monospace)
                                .font_size(size * 0.9 / 1.362)
                                .line_height(size * 1.1)
                                .color(muted.clone())
                                .text_wrap(true)
                                .style(style! { width: 100%; }),
                        )
                        .into_node(),
                ],
                Block::Rule => vec![
                    flexbox()
                        .style(style! { width: 100%; flex-shrink: 0; margin: 3px 0px; height: 1px; })
                        .background(faint.clone())
                        .into_node(),
                ],
            };
            flexbox()
                .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
                .gap(size * 0.4)
                .style(style! { margin-top: {before}; })
                .children(parts)
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
        .children(nodes)
        .into_node()
}

/// The space above `block` after `previous`: items of one list sit close,
/// a heading keeps more room above than below, paragraphs part by most of
/// a line.
fn space_between(previous: &Block, block: &Block, size: f32) -> f32 {
    match (previous, block) {
        (_, Block::Heading(level, _)) => size * if *level <= 2 { 1.1 } else { 0.9 },
        (Block::Heading(..), _) => size * 0.3,
        (Block::Item { .. }, Block::Item { .. }) => size * 0.2,
        _ => size * 0.7,
    }
}

