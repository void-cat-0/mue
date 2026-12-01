//! The player's profile (an addition: Phira shows a small user dialog):
//! a header with the avatar, name, and RKS; stat tiles; an RKS trend that
//! draws itself in; and the best plays behind the rating, each opening its
//! song screen.
use super::data::{CHARTS, Grade, noise, rks};
use super::widgets::{card, fade_scroll, grade_badge, level_pill, panel, stat};
use super::{
    Page, avatar_circle, block, bold, cubic_out, digits, illustration, illustration_art, label, progress, shell, u,
    white,
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::{NodeHandle, polygon, polyline},
    paint::{
        color::Color,
        path::StrokeStyle,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

/// A chart's contribution to RKS (as `data::rks` weighs it).
fn contribution(chart: usize) -> Option<f32> {
    let best = CHARTS[chart].best?;
    Some(CHARTS[chart].difficulty * ((best.accuracy - 55.) / 45.).clamp(0., 1.).powi(2))
}

/// Thirty days of RKS ending at today's.
fn trend() -> Vec<f32> {
    let end = rks();
    (0..30)
        .map(|day| {
            let behind = (29 - day) as f32;
            end - behind * 0.035 + noise(day as u32 * 7 + 3) * 0.12 * (behind / 29.)
        })
        .collect()
}

fn header() -> Node {
    let played = CHARTS.iter().filter(|c| c.best.is_some()).count();
    let fcs = CHARTS.iter().filter(|c| c.best.is_some_and(|b| b.full_combo)).count();
    let phis = CHARTS.iter().filter(|c| c.best.is_some_and(|b| b.score >= 1_000_000)).count();
    let tile = |caption: &'static str, value: String| {
        panel()
            .style(style! { flex: 1; min-width: 0px; })
            .style(style! { padding: {(u(0.018), u(0.014))}; })
            .children(stat(caption, Rc::<str>::from(value), 0.6))
            .into_node()
    };
    flexbox()
        .style(style! { position: absolute; flex-direction: column; })
        .style(style! { left: {u(0.06)}; top: {u(0.16)}; width: {u(0.62)}; gap: {u(0.016)}; })
        .children((
            panel()
                .style(style! { flex-direction: row; align-items: center; overflow: hidden; })
                .style(style! { gap: {u(0.024)}; padding: {(u(0.024),)}; })
                .background(linear_gradient(
                    (0., 0.),
                    (1., 1.),
                    [ColorStop::new(0., Color::new(0.35, 0.45, 0.75, 0.55)), ColorStop::new(1., Color::new(0., 0., 0., 0.4))],
                ))
                .children((
                    avatar_circle(0.07),
                    flexbox().style(style! { flex-direction: column; gap: {u(0.006)}; min-width: 0px; }).children((
                        bold("Nova", 0.9),
                        label("Joined March 2024  ·  #2,184 global", 0.38).color(white(0.65)),
                        flexbox().style(style! { flex-direction: row; align-items: flex-end; gap: {u(0.01)}; }).children((
                            label("RKS", 0.42).color(white(0.65)),
                            digits(Rc::<str>::from(format!("{:.2}", rks())), 0.8),
                        )),
                    )),
                )),
            flexbox().style(style! { flex-direction: row; gap: {u(0.016)}; }).children((
                tile("PLAYED", played.to_string()),
                tile("FULL COMBO", fcs.to_string()),
                tile("φ", phis.to_string()),
            )),
            flexbox().style(style! { flex-direction: row; gap: {u(0.016)}; }).children((
                tile("PLAY TIME", "41h".into()),
                tile("TOTAL PLAYS", "1,284".into()),
            )),
        ))
        .into_node()
}

/// The RKS line over 30 days, with an area under it, drawn in from the left
/// as the page opens.
fn graph() -> Node {
    let values = trend();
    let (low, high) = values.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let span = (high - low).max(0.1);
    let points: Vec<(f32, f32)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| (i as f32 / 29., 0.9 - (v - low) / span * 0.8))
        .collect();
    let mut area = points.clone();
    area.push((1., 1.));
    area.push((0., 1.));
    let s = shell();
    let drawn = computed(move |_| {
        let (start, back) = s.transition.get();
        let top = s.stack.get_clone().last().copied();
        if top == Some(Page::Profile) && !back { cubic_out(progress(start + 0.2, 1.1)) } else { 1. }
    });
    let accent = Color::from_rgba(0x7C, 0xB8, 0xFF, 255);
    panel()
        .style(style! { position: absolute; })
        .style(style! { left: {u(0.74)}; right: {u(0.06)}; top: {u(0.16)}; height: {u(0.36)}; padding: {(u(0.024),)}; gap: {u(0.012)}; })
        .children((
            flexbox().style(style! { flex-direction: row; align-items: flex-end; }).children((
                label("RKS · LAST 30 DAYS", 0.34).letter_spacing(u(0.003)).color(white(0.55)).style(style! { flex: 1; }),
                label(Rc::<str>::from(format!("+{:.2}", values[29] - values[0])), 0.42)
                    .color(Brush::Solid(Color::from_rgba(0x6B, 0xD6, 0x8A, 255))),
            )),
            flexbox()
                .style(style! { position: relative; flex: 1; overflow: hidden; })
                .children((
                    polygon(area)
                        .fill(linear_gradient(
                            (0.5, 0.),
                            (0.5, 1.),
                            [ColorStop::new(0., Color::new(accent.r, accent.g, accent.b, 0.35)), ColorStop::new(1., Color::new(accent.r, accent.g, accent.b, 0.))],
                        ))
                        .style(style! { position: absolute; inset: 0px; })
                        .style(style! { opacity: {drawn.map(|d| d)}; }),
                    polyline(points)
                        .stroke(Brush::Solid(accent))
                        .stroke_style(StrokeStyle::round(2.5))
                        .trim(0., drawn)
                        .style(style! { position: absolute; inset: 0px; }),
                )),
            flexbox().style(style! { flex-direction: row; justify-content: space-between; }).children((
                label("30d ago", 0.32).color(white(0.45)),
                label("Today", 0.32).color(white(0.45)),
            )),
        ))
        .into_node()
}

fn best_row(rank: usize, chart: usize) -> Node {
    let c = &CHARTS[chart];
    let best = c.best.unwrap();
    let handle = NodeHandle::new();
    card()
        .node_handle(handle)
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; border-radius: {u(0.01)}; })
        .style(style! { gap: {u(0.018)}; padding: {(u(0.014), u(0.01))}; })
        .on_activate(move || {
            if let Some(rect) = handle.rect() {
                super::song::open(chart, rect);
            }
        })
        .children((
            digits(Rc::<str>::from(format!("#{rank}")), 0.45).color(white(0.6)).width(u(0.06)),
            flexbox()
                .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {u(0.006)}; })
                .width(u(0.14))
                .height(u(0.08))
                .background(illustration(chart))
                .children(illustration_art(chart)),
            flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: {u(0.006)}; }).children((
                bold(c.name, 0.55).style(style! { text-overflow: ellipsis; }),
                flexbox().style(style! { flex-direction: row; align-items: center; gap: {u(0.01)}; }).children((
                    level_pill(c, 0.34, true),
                    label(c.composer, 0.36).color(white(0.55)).style(style! { text-overflow: ellipsis; }),
                )),
            )),
            grade_badge(Grade::of(best.score, best.full_combo), 0.05),
            flexbox().style(style! { flex-direction: column; align-items: flex-end; gap: {u(0.004)}; }).width(u(0.22)).children((
                digits(Rc::<str>::from(format!("{:07}", best.score)), 0.55),
                label(Rc::<str>::from(format!("{:.2}%", best.accuracy)), 0.36).color(white(0.65)),
            )),
            label(Rc::<str>::from(format!("{:.2}", contribution(chart).unwrap_or(0.))), 0.48)
                .color(Brush::Solid(Color::from_rgba(0x7C, 0xB8, 0xFF, 255)))
                .style(style! { text-align: right; })
                .width(u(0.1)),
        ))
        .into_node()
}

fn best_plays() -> Node {
    let mut charts: Vec<usize> = (0..CHARTS.len()).filter(|&i| CHARTS[i].best.is_some()).collect();
    charts.sort_by(|a, b| contribution(*b).unwrap_or(0.).total_cmp(&contribution(*a).unwrap_or(0.)));
    let rows = charts.iter().enumerate().map(|(i, &c)| best_row(i + 1, c)).collect::<Vec<_>>();
    panel()
        .style(style! { position: absolute; })
        .style(style! { left: {u(0.74)}; right: {u(0.06)}; top: {u(0.54)}; bottom: {u(0.03)}; padding: {(u(0.012), u(0.02))}; gap: {u(0.008)}; })
        .children((
            flexbox().style(style! { flex-direction: row; }).style(style! { padding: {(u(0.012), Size::Px(0.))}; }).children((
                label("BEST PLAYS", 0.34).letter_spacing(u(0.003)).color(white(0.55)).style(style! { flex: 1; }),
                label("RKS", 0.34).letter_spacing(u(0.003)).color(white(0.55)),
            )),
            fade_scroll()
                .style(style! { flex: 1; min-height: 0px; width: 100%; })
                .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(rows)),
        ))
        .into_node()
}

pub fn view() -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((
            block(Page::Profile, 0, header()),
            block(Page::Profile, 1, graph()),
            block(Page::Profile, 2, best_plays()),
        ))
        .into_node()
}
