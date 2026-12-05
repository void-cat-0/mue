//! Resource packs: the skins notes and hit effects are drawn with. The
//! demo has Phira's built-in pack; importing one is not part of it.
use super::i18n::{d, t, tf};
use super::widgets::{action, card, fade_scroll, icon, panel};
use super::{Page, block, bold, ink, label};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt, px},
};

/// A note as the default pack draws it: a bar with a light edge.
fn note(color: Color, width: f32) -> Node {
    flexbox()
        .style(style! { border-radius: 4px; flex-shrink: 0; })
        .width(width)
        .height(12.)
        .background(Brush::Solid(color))
        .outline(px(1.), Brush::Solid(Color::new(1., 1., 1., 0.6)), px(-1.))
        .into_node()
}

/// The pack's preview: tap, drag, flick, and hold notes on a judge line,
/// with the perfect and good hit colors.
fn preview() -> Node {
    let tap = Color::from_rgba(0x0A, 0xC3, 0xFF, 255);
    let drag = Color::from_rgba(0xF0, 0xED, 0x69, 255);
    let flick = Color::from_rgba(0xFE, 0x43, 0x65, 255);
    flexbox()
        .style(style! { position: relative; align-items: center; justify-content: center; border-radius: 7px; overflow: hidden; height: 280px; })
        .background(Brush::Solid(Color::new(0.02, 0.025, 0.04, 1.)))
        .children((
            // The judge line.
            flexbox().style(style! { position: absolute; left: 0px; right: 0px; top: 202px; height: 3px; }).background(Brush::Solid(Color::from_rgba(0xFE, 0xFF, 0xA9, 255))),
            flexbox()
                .style(style! { position: absolute; flex-direction: row; align-items: flex-end; top: 56px; gap: 45px; })
                .children((
                    note(tap, 90.),
                    note(drag, 90.),
                    note(flick, 90.),
                    flexbox().style(style! { border-radius: 4px; width: 17px; height: 112px; }).background(Brush::Solid(tap)),
                )),
            // A perfect hit and a good one.
            flexbox().style(style! { position: absolute; border-radius: 999px; left: 235px; top: 174px; width: 56px; height: 56px; }).outline(px(3.), Brush::Solid(Color::from_rgba(0xFF, 0xEC, 0xA0, 230)), px(0.)),
            flexbox().style(style! { position: absolute; border-radius: 999px; left: 448px; top: 174px; width: 56px; height: 56px; }).outline(px(3.), Brush::Solid(Color::from_rgba(0xB4, 0xE1, 0xFF, 230)), px(0.)),
        ))
        .into_node()
}

/// A row of the pack list.
const ROW_H: f32 = 44.;
/// The pack list: its two rows and padding.
const LIST_H: f32 = 2. * ROW_H + 4. + 2. * 9.;

/// The respack page: the packs on the left, the chosen one on the right;
/// on a narrow window, the chosen one under them.
pub fn view() -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    // Under the list on a phone held upright.
    let narrow = viewport.map(|v| v.width < 700.);
    let list = panel()
        .style(style! { position: absolute; flex-direction: column; })
        .style(style! { left: 34px; top: 84px; padding: 9px; gap: 4px; })
        .style(style! { width: {narrow.map(|n| if n { Size::Auto } else { px(308.) })}; right: {narrow.map(|n| if n { px(34.) } else { Size::Auto })}; })
        .children((
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 7px; })
                .style(style! { gap: 8px; padding: 0px 11px; })
                .height(ROW_H)
                .background(ink(0.1))
                .children((icon("check", 15., ink(0.9)), bold(t("respack", "default"), 22.))),
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 7px; })
                .style(style! { gap: 8px; padding: 0px 11px; })
                .height(ROW_H)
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
    let top = narrow.map(|n| if n { 84. + LIST_H + 17. } else { 84. });
    // It scrolls when the window is too short for it (a phone held
    // sideways).
    let detail = panel()
        .style(style! { position: absolute; flex-direction: column; overflow: hidden; })
        .style(style! { left: {narrow.map(|n| px(if n { 34. } else { 34. + 308. + 22. }))}; top: {top}; right: 34px; })
        .style(style! { max-height: {computed(move |_| px(viewport.get().height - top.get() - 17.))}; })
        .children(
            fade_scroll().style(style! { flex-shrink: 1; min-height: 0px; width: 100%; }).children(
                flexbox()
                    .style(style! { flex-direction: column; width: 100%; padding: 15px 17px; gap: 12px; })
                    .children((
                        bold(t("respack", "default"), 36.),
                        preview(),
                        flexbox().style(style! { flex-direction: column; gap: 3px; }).children((
                            label(t("respack", "info"), 16.).color(ink(0.5)),
                            label(info, 19.).text_wrap(true).color(ink(0.85)),
                        )),
                        flexbox().style(style! { flex-direction: row; flex-wrap: wrap; gap: 8px; }).children((
                            action("upload", t("respack", "export"), || super::note(super::i18n::now("demo", "not-sent"))),
                            action("close", t("common", "delete"), || super::note(super::i18n::now("respack", "cant-delete-builtin"))),
                        )),
                    )),
            ),
        );
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((block(Page::Respack, 0, list), block(Page::Respack, 1, detail)))
        .into_node()
}
