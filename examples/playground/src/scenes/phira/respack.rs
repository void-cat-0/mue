//! Resource packs: the skins notes and hit effects are drawn with. The
//! demo has Phira's built-in pack; importing one is not part of it.
use super::i18n::{d, t, tf};
use super::widgets::{card, icon, panel};
use super::{Page, block, bold, ink, label, shade};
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
        .style(style! { border-radius: {Size::Px(4.)}; flex-shrink: 0; })
        .width(Size::Px(width))
        .height(Size::Px(12.))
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
        .style(style! { position: relative; align-items: center; justify-content: center; border-radius: {Size::Px(7.)}; overflow: hidden; })
        .height(Size::Px(280.))
        .background(Brush::Solid(Color::new(0.02, 0.025, 0.04, 1.)))
        .children((
            // The judge line.
            flexbox().style(style! { position: absolute; left: 0px; right: 0px; }).inset_top(Size::Px(202.)).height(Size::Px(3.)).background(Brush::Solid(Color::from_rgba(0xFE, 0xFF, 0xA9, 255))),
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: flex-end; })
                .inset_top(Size::Px(56.))
                .gap(Size::Px(45.))
                .children((
                    note(tap, 90.),
                    note(drag, 90.),
                    note(flick, 90.),
                    flexbox().style(style! { border-radius: {Size::Px(4.)}; }).width(Size::Px(17.)).height(Size::Px(112.)).background(Brush::Solid(tap)),
                )),
            // A perfect hit and a good one.
            flexbox().style(style! { position: absolute; border-radius: 999px; }).inset_left(Size::Px(235.)).inset_top(Size::Px(174.)).width(Size::Px(56.)).height(Size::Px(56.)).outline(Size::Px(3.), Brush::Solid(Color::from_rgba(0xFF, 0xEC, 0xA0, 230)), Size::Px(0.)),
            flexbox().style(style! { position: absolute; border-radius: 999px; }).inset_left(Size::Px(448.)).inset_top(Size::Px(174.)).width(Size::Px(56.)).height(Size::Px(56.)).outline(Size::Px(3.), Brush::Solid(Color::from_rgba(0xB4, 0xE1, 0xFF, 230)), Size::Px(0.)),
        ))
        .into_node()
}

fn action(name: &'static str, text: Prop<Rc<str>>, act: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(7.))}; })
        .background(shade(0.3))
        .outline(Size::Px(1.), ink(0.12), Size::Px(-1.))
        .on_activate(act)
        .children((icon(name, 15., ink(0.85)), label(text, 19.)))
        .into_node()
}

/// The respack page: the packs on the left, the chosen one on the right.
pub fn view() -> Node {
    let list = panel()
        .style(style! { position: absolute; flex-direction: column; })
        .style(style! { left: {Size::Px(67.)}; top: {Size::Px(95.)}; width: {Size::Px(308.)}; padding: {(Size::Px(9.),)}; gap: {Size::Px(4.)}; })
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; })
                .style(style! { gap: {Size::Px(8.)}; padding: {(Size::Px(11.), Size::Px(9.))}; })
                .background(ink(0.1))
                .children((icon("check", 15., ink(0.9)), bold(t("respack", "default"), 22.))),
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; })
                .style(style! { gap: {Size::Px(8.)}; padding: {(Size::Px(11.), Size::Px(9.))}; })
                .on_activate(|| super::note(super::i18n::now("demo", "not-sent")))
                .children((icon("plus", 15., ink(0.6)), label(d("respack-import"), 22.).color(ink(0.6)))),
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
        .style(style! { left: {Size::Px(403.)}; right: {Size::Px(34.)}; top: {Size::Px(95.)}; padding: {(Size::Px(17.), Size::Px(15.))}; gap: {Size::Px(12.)}; })
        .children((
            bold(t("respack", "default"), 36.),
            preview(),
            flexbox().style(style! { flex-direction: column; }).gap(Size::Px(3.)).children((
                label(t("respack", "info"), 16.).color(ink(0.5)),
                label(info, 19.).text_wrap(true).color(ink(0.85)),
            )),
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; }).gap(Size::Px(8.)).children((
                action("upload", t("respack", "export"), || super::note(super::i18n::now("demo", "not-sent"))),
                action("close", t("common", "delete"), || super::note(super::i18n::now("respack", "cant-delete-builtin"))),
            )),
        ));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((block(Page::Respack, 0, list), block(Page::Respack, 1, detail)))
        .into_node()
}
