//! Resource packs: the skins notes and hit effects are drawn with. The
//! demo has Phira's built-in pack; importing one is not part of it.
use super::i18n::{d, t, tf};
use super::widgets::{card, icon, panel};
use super::{Page, block, bold, ink, label, shade, u};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

/// A note as the default pack draws it: a bar with a light edge.
fn note(color: Color, width: f32) -> Node {
    flexbox()
        .style(style! { border-radius: {u(0.008)}; flex-shrink: 0; })
        .width(u(width))
        .height(u(0.022))
        .background(Brush::Solid(color))
        .outline(Size::Px(1.), Brush::Solid(Color::new(1., 1., 1., 0.6)), Size::Px(-1.))
        .into_node()
}

/// The pack's preview: tap, drag, flick, and hold notes on a judge line,
/// with the perfect and good hit colors.
fn preview() -> Node {
    let tap = Color::from_rgba(0x0A, 0xC3, 0xFF, 255);
    let drag = Color::from_rgba(0xF0, 0xED, 0x69, 255);
    let flick = Color::from_rgba(0xFE, 0x43, 0x65, 255);
    flexbox()
        .style(style! { position: relative; align-items: center; justify-content: center; border-radius: {u(0.012)}; overflow: hidden; })
        .height(u(0.5))
        .background(Brush::Solid(Color::new(0.02, 0.025, 0.04, 1.)))
        .children((
            // The judge line.
            flexbox().style(style! { position: absolute; left: 0px; right: 0px; }).inset_top(u(0.36)).height(u(0.006)).background(Brush::Solid(Color::from_rgba(0xFE, 0xFF, 0xA9, 255))),
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: flex-end; })
                .inset_top(u(0.1))
                .gap(u(0.08))
                .children((
                    note(tap, 0.16),
                    note(drag, 0.16),
                    note(flick, 0.16),
                    flexbox().style(style! { border-radius: {u(0.008)}; }).width(u(0.03)).height(u(0.2)).background(Brush::Solid(tap)),
                )),
            // A perfect hit and a good one.
            flexbox().style(style! { position: absolute; border-radius: 999px; }).inset_left(u(0.42)).inset_top(u(0.31)).width(u(0.1)).height(u(0.1)).outline(Size::Px(3.), Brush::Solid(Color::from_rgba(0xFF, 0xEC, 0xA0, 230)), Size::Px(0.)),
            flexbox().style(style! { position: absolute; border-radius: 999px; }).inset_left(u(0.8)).inset_top(u(0.31)).width(u(0.1)).height(u(0.1)).outline(Size::Px(3.), Brush::Solid(Color::from_rgba(0xB4, 0xE1, 0xFF, 230)), Size::Px(0.)),
        ))
        .into_node()
}

fn action(name: &'static str, text: Prop<Rc<str>>, act: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {u(0.01)}; padding: {(u(0.022), u(0.012))}; })
        .background(shade(0.3))
        .outline(Size::Px(1.), ink(0.12), Size::Px(-1.))
        .on_activate(act)
        .children((icon(name, 0.026, ink(0.85)), label(text, 0.42)))
        .into_node()
}

/// The respack page: the packs on the left, the chosen one on the right.
pub fn view() -> Node {
    let list = panel()
        .style(style! { position: absolute; flex-direction: column; })
        .style(style! { left: {u(0.12)}; top: {u(0.17)}; width: {u(0.55)}; padding: {(u(0.016),)}; gap: {u(0.008)}; })
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.012)}; })
                .style(style! { gap: {u(0.014)}; padding: {(u(0.02), u(0.016))}; })
                .background(ink(0.1))
                .children((icon("check", 0.026, ink(0.9)), bold(t("respack", "default"), 0.5))),
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {u(0.012)}; })
                .style(style! { gap: {u(0.014)}; padding: {(u(0.02), u(0.016))}; })
                .on_activate(|| super::note(super::i18n::now("demo", "not-sent")))
                .children((icon("plus", 0.026, ink(0.6)), label(d("respack-import"), 0.5).color(ink(0.6)))),
        ));
    let info = tf("respack", "info-content", || {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("name", "Default");
        args.set("author", "TeamFlos");
        args.set("desc", "Phira's built-in notes and hit effects");
        args
    });
    let detail = panel()
        .style(style! { position: absolute; flex-direction: column; })
        .style(style! { left: {u(0.72)}; right: {u(0.06)}; top: {u(0.17)}; padding: {(u(0.03), u(0.026))}; gap: {u(0.022)}; })
        .children((
            bold(t("respack", "default"), 0.8),
            preview(),
            flexbox().style(style! { flex-direction: column; }).gap(u(0.006)).children((
                label(t("respack", "info"), 0.36).color(ink(0.5)),
                label(info, 0.42).text_wrap(true).color(ink(0.85)),
            )),
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).gap(u(0.014)).children((
                action("upload", t("respack", "export"), || super::note(super::i18n::now("demo", "not-sent"))),
                action("close", t("common", "delete"), || super::note(super::i18n::now("respack", "cant-delete-builtin"))),
            )),
        ));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((block(Page::Respack, 0, list), block(Page::Respack, 1, detail)))
        .into_node()
}
