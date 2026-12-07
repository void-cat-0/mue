//! The panels over the canvas: the palette of parts, the inspector for the
//! selection, the toolbar for the view and the history, and the eye button
//! that hides them.

use super::kinds::{GROUPS, ICONS, Kind};
use super::{Lab, Part};
use super::super::widgets::{action, caption, card, danger_action, dark_acrylic, dropdown, fade_scroll, field, icon, icon_button, select_field, switch};
use super::super::{ink, label, paper, text_button};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::{hit_test::PointerEvents, text_input::TextInputKind},
    math::Vector,
    style::{Styleable, StyleableExt, px},
};
use std::rc::Rc;

/// A column at one side of the screen, as tall as the space between the
/// top bar and the toolbar allows, that scrolls when its panel is taller.
fn column(left: bool, width: f32, content: impl IntoNode + 'static) -> FlexboxBuilder {
    let side = flexbox().style(style! { position: absolute; top: 84px; bottom: 84px; flex-direction: column; pointer-events: box-none; }).width(width);
    let side = if left { side.inset_left(px(17.)) } else { side.inset_right(px(17.)) };
    side.children(fade_scroll().style(style! { flex-shrink: 1; min-height: 0px; max-height: 100%; }).children(content.into_node()))
}

fn palette(lab: Lab) -> Node {
    let sections = GROUPS.iter().map(|&(name, kinds)| {
        flexbox()
            .style(style! { flex-direction: column; gap: 5px; })
            .children((
                caption(name),
                flexbox()
                    .style(style! { flex-direction: row; flex-wrap: wrap; gap: 5px; })
                    .children(
                        kinds
                            .iter()
                            .map(|&kind| text_button(kind.name(), 16., false).style(style! { padding: 5px 9px; }).on_activate(move || lab.add(kind)).into_node())
                            .collect::<Vec<_>>(),
                    ),
            ))
            .into_node()
    });
    column(true, 210., glass().style(style! { padding: 11px; gap: 11px; }).children(sections.collect::<Vec<_>>())).into_node()
}

/// The side panels' surface: dark glass, so parts under it never show
/// through as clutter.
fn glass() -> FlexboxBuilder {
    dark_acrylic().style(style! { flex-direction: column; border-radius: 9px; })
}

/// A labeled row in the inspector.
fn row(name: &'static str, content: impl IntoNode + 'static) -> Node {
    flexbox()
        .style(style! { flex-direction: column; gap: 4px; })
        .children((label(name, 16.).color(paper(0.55)), content.into_node()))
        .into_node()
}

/// The icon a part shows, picked from a grid.
fn icon_grid(part: Part, lab: Lab) -> Node {
    let names = if part.kind == Kind::Chip { std::iter::once("none").chain(ICONS.iter().copied()).collect::<Vec<_>>() } else { ICONS.to_vec() };
    flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; gap: 3px; })
        .children(
            names
                .into_iter()
                .map(|name| {
                    let on = part.icon.map(move |i| i == name);
                    super::super::pressable()
                        .style(style! { align-items: center; justify-content: center; border-radius: 5px; width: 30px; height: 30px; })
                        .background(on.map(|on| if on { ink(0.22) } else { ink(0.04) }))
                        .on_activate(move || {
                            lab.commit();
                            part.icon.set(name);
                        })
                        .children(if name == "none" { label("–", 16.).into_node() } else { icon(name, 16., ink(0.9)) })
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node()
}

fn readout(part: Part) -> Node {
    label(
        computed(move |_| {
            let (x, y) = (part.x.get(), part.y.get());
            let mut text = format!("{x:.0}, {y:.0}");
            if part.kind.resize() != super::kinds::Resize::Scale {
                text += &format!(" · {:.0} × {:.0}", part.w.get(), part.h.get());
            }
            let (scale, angle) = (part.scale.get(), part.angle.get());
            if (scale - 1.).abs() > 0.005 {
                text += &format!(" · {:.0}%", scale * 100.);
            }
            if angle != 0. {
                text += &format!(" · {angle:.0}°");
            }
            Rc::<str>::from(text)
        }),
        16.,
    )
    .color(paper(0.55))
    .into_node()
}

fn layer_actions(lab: Lab) -> Node {
    flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; gap: 6px; margin-top: 4px; })
        .children((
            action("arrow-up", "Front", move || lab.restack(true)),
            action("arrow-down", "Back", move || lab.restack(false)),
            action("copy", "Duplicate", move || lab.duplicate()),
            danger_action("trash", "Delete", move || lab.delete()),
        ))
        .into_node()
}

fn single(part: Part, lab: Lab) -> Node {
    let mut rows: Vec<Node> = vec![
        flexbox()
            .style(style! { flex-direction: column; gap: 2px; })
            .children((caption(part.kind.name()), readout(part)))
            .into_node(),
    ];
    if let Some(hint) = part.kind.text_hint() {
        rows.push(row(hint, field(part.text, hint, TextInputKind::Text)));
    }
    if let Some(hint) = part.kind.value_hint() {
        rows.push(row(hint, field(part.value, hint, TextInputKind::Text)));
    }
    let variants = part.kind.variants();
    if !variants.is_empty() {
        rows.push(row("Variant", select_field(part.variant, variants.into_iter().map(Prop::from).collect(), 236.)));
    }
    if part.kind.icon().is_some() {
        rows.push(row("Icon", icon_grid(part, lab)));
    }
    rows.push(
        flexbox()
            .style(style! { flex-direction: row; flex-wrap: wrap; gap: 6px; })
            .children((
                action("refresh", "Straighten", move || {
                    lab.commit();
                    part.angle.set(0.);
                }),
                action("minus", "Actual size", move || {
                    lab.commit();
                    part.scale.set(1.);
                }),
            ))
            .into_node(),
    );
    rows.push(layer_actions(lab));
    glass().style(style! { padding: 11px; gap: 9px; }).children(rows).into_node()
}

fn several(count: usize, lab: Lab) -> Node {
    let align = |text: &'static str, axis: usize, at: f32| text_button(text, 16., false).style(style! { padding: 5px 9px; }).on_activate(move || lab.align(axis, at)).into_node();
    let spread = |text: &'static str, axis: usize| text_button(text, 16., false).style(style! { padding: 5px 9px; }).on_activate(move || lab.distribute(axis)).into_node();
    let buttons = |list: Vec<Node>| flexbox().style(style! { flex-direction: row; flex-wrap: wrap; gap: 5px; }).children(list).into_node();
    glass()
        .style(style! { padding: 11px; gap: 9px; })
        .children((
            caption(Rc::<str>::from(format!("{count} parts"))),
            row("Align", buttons(vec![align("Left", 0, 0.), align("Center", 0, 0.5), align("Right", 0, 1.), align("Top", 1, 0.), align("Middle", 1, 0.5), align("Bottom", 1, 1.)])),
            row("Spread evenly", buttons(vec![spread("Across", 0), spread("Down", 1)])),
            layer_actions(lab),
        ))
        .into_node()
}

/// Fields for the selection: one part's text, value, variant, and icon,
/// or what can be done to several at once.
fn inspector(lab: Lab) -> Node {
    let chosen = computed(move |_| lab.chosen());
    let content = keyed(chosen, move |parts| match parts.as_slice() {
        [] => flexbox().into_node(),
        [part] => single(*part, lab),
        many => several(many.len(), lab),
    });
    column(false, 270., flexbox().node_handle(lab.inspector).style(style! { flex-direction: column; }).children(content)).into_node()
}

/// A labeled switch in the toolbar.
fn toggle(name: &'static str, on: Signal<bool>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; gap: 7px; })
        .children((label(name, 17.), switch(on)))
        .into_node()
}

const SHORTCUTS: [(&str, &str); 14] = [
    ("Drag on empty space", "Select with a box; Shift adds"),
    ("Middle, right, or Space drag; wheel", "Pan"),
    ("Ctrl + wheel, pinch", "Zoom"),
    ("Ctrl + Z, Ctrl + Y", "Undo, redo"),
    ("Ctrl + C, X, V", "Copy, cut, paste"),
    ("Ctrl + D", "Duplicate"),
    ("Ctrl + A, Esc", "Select all, none"),
    ("Delete", "Delete"),
    ("Arrows, Shift + arrows", "Nudge 1 px, one grid step"),
    ("[ and ]", "Send back, bring to front"),
    ("R, Shift + R", "Turn 15°"),
    ("Shift on the turn knob", "Turn in 15° steps"),
    ("G, T, H", "Grid, try it out, hide the panels"),
    ("Ctrl + 0, Ctrl + = and −", "Reset view, zoom"),
];

fn shortcuts(shown: Signal<bool>) -> Node {
    let list = SHORTCUTS.iter().map(|&(keys, what)| {
        flexbox()
            .style(style! { flex-direction: row; gap: 11px; })
            .children((label(keys, 16.).width(190.), label(what, 16.).color(paper(0.65))))
            .into_node()
    });
    dark_acrylic()
        .style(style! { position: absolute; bottom: 74px; left: 50%; margin-left: -230px; width: 460px; flex-direction: column; gap: 5px; padding: 13px; border-radius: 9px; transition: 180ms ease-out; })
        .opacity(shown.map(|on| if on { 1. } else { 0. }))
        .style(style! { pointer-events: none; })
        .children(list.collect::<Vec<_>>())
        .into_node()
}

/// A pill with the canvas's backdrop that drops down the others.
fn backdrop_picker(lab: Lab) -> Node {
    let (chosen, open) = (lab.backdrop, signal(false));
    // Its panel is in the overlay layer, which hiding the panels misses.
    watch(*lab.bare, move |_| open.set(false));
    let trigger = card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; gap: 7px; padding: 0px 12px; height: 36px; })
        .children((
            icon("image", 15., ink(0.9)),
            label(chosen.map(|c| super::BACKDROPS[c].0), 17.),
            icon("chevron-down", 13., ink(0.6)),
        ));
    dropdown(trigger, open, 180., move || {
        let rows = super::BACKDROPS.iter().enumerate().map(|(i, &(name, _))| {
            let on = chosen.map(move |c| c == i);
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 4px; flex-shrink: 0; padding: 0px 9px; gap: 6px; height: 39px; })
                .on_activate(move || {
                    chosen.set(i);
                    open.set(false);
                })
                .children((label(name, 19.).style(style! { flex: 1; }), icon("check", 14., on.map(|on| if on { ink(1.) } else { ink(0.) }))))
                .into_node()
        });
        flexbox().style(style! { flex-direction: column; padding: 6px; }).children(rows.collect::<Vec<_>>()).into_node()
    })
}

fn toolbar(lab: Lab, help: Signal<bool>) -> Node {
    let percent = lab.zoom.map(|z| Rc::<str>::from(format!("{:.0}%", z * 100.)));
    let divider = || flexbox().style(style! { width: 1px; height: 22px; }).background(ink(0.15)).into_node();
    dark_acrylic()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
        .style(style! { gap: 9px; padding: 6px 13px 6px 6px; })
        .children((
            icon_button("arrow-left", 36., move || lab.undo()),
            icon_button("arrow-right", 36., move || lab.redo()),
            divider(),
            icon_button("minus", 36., move || lab.zoom_by(0.8)),
            text_button(percent, 17., false).style(style! { width: 60px; height: 36px; border-radius: 999px; }).on_activate(move || lab.reset_view()),
            icon_button("plus", 36., move || lab.zoom_by(1.25)),
            divider(),
            toggle("Grid", lab.grid),
            toggle("Try it", lab.trying),
            divider(),
            backdrop_picker(lab),
            divider(),
            icon_button("help", 36., move || help.toggle()),
        ))
        .into_node()
}

/// How long the mouse rests before the bare canvas's eye button fades.
const IDLE: f32 = 1.5;

/// The button that hides the panels and shows them again. While they are
/// hidden it fades too once the mouse rests, and comes back as it moves.
fn bare_toggle(lab: Lab) -> Node {
    let awake = signal(true);
    let mut last = (Vector::ZERO, 0_f32);
    let shown = computed(move |_| !lab.bare.get() || awake.get());
    flexbox()
        .style(style! { position: absolute; right: 17px; top: 22px; transition: 260ms ease-out; })
        .opacity(shown.map(|on| if on { 1. } else { 0. }))
        .on_update(move |_: &f32| {
            let (x, y) = macroquad::input::mouse_position();
            let (at, now) = (Vector::new(x, y), super::super::now());
            if at != last.0 {
                last = (at, now);
            }
            let moving = now - last.1 < IDLE;
            if moving != awake.get_untracked() {
                awake.set(moving);
            }
        })
        .children(keyed(lab.bare, move |&bare| icon_button(if bare { "eye" } else { "eye-off" }, 45., move || lab.bare.toggle())))
        .into_node()
}

pub fn view(lab: Lab) -> Node {
    let help = signal(false);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((panels(lab, help), bare_toggle(lab)))
        .into_node()
}

/// Everything over the canvas but the eye button, faded out (and letting
/// presses through) while the canvas is bare.
fn panels(lab: Lab, help: Signal<bool>) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; transition: 220ms ease-out; })
        .style(style! { pointer-events: {lab.bare.map(|bare| if bare { PointerEvents::None } else { PointerEvents::BoxNone })}; })
        .opacity(lab.bare.map(|bare| if bare { 0. } else { 1. }))
        .children((
            palette(lab),
            inspector(lab),
            shortcuts(help),
            // Centered by a row, not a transform: the backdrop's dropdown
            // is placed by the layout box, which a transform does not move.
            flexbox()
                .style(style! { position: absolute; left: 0px; right: 0px; bottom: 17px; flex-direction: row; justify-content: center; pointer-events: box-none; })
                .children(toolbar(lab, help)),
            flexbox()
                .style(style! { position: absolute; left: 17px; top: 22px; width: 45px; height: 45px; })
                .on_activate(|| super::super::super::request(|ctx| super::super::super::pop(ctx, None)))
                .children(super::super::glyph(&super::super::icons().back, 45., ink(1.))),
            label("Drag to move, corners to resize, the knob to turn; ? lists the keys", 17.)
                .color(paper(0.55))
                .style(style! { position: absolute; left: 80px; top: 36px; pointer-events: none; }),
        ))
        .into_node()
}

