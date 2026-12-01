//! Settings: Phira's tab column and rows. A switch is a pill that reads On
//! (white) or Off (dark); a slider has its value, "−" and "+" buttons, a
//! track whose filled part is dark, and a white knob.
use super::{
    Page, block, bold, chosen_text, icons, label, pressable, slate, tabs_view, text_button, u,
    white,
};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::pointer::PointerAction,
    node::NodeHandle,
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

const TABS: [&str; 5] = ["General", "Audio", "Chart", "Debug", "Info"];

/// A row: title (and subtitle) on the left, `control` on the right.
fn row(title: &'static str, subtitle: Option<&'static str>, control: impl IntoNode + 'static) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .height(u(0.15))
        .style(style! { padding-left: {u(0.06)}; padding-right: {u(0.04)}; })
        .style(style! { border-width: {(Size::Px(0.), Size::Px(0.), Size::Px(1.), Size::Px(0.))}; border-color: {white(0.06)}; })
        .children((
            flexbox()
                .style(style! { flex: 1; min-width: 0px; flex-direction: column; gap: {u(0.01)}; })
                .children((
                    flexbox()
                        .style(style! { flex-direction: row; align-items: center; gap: {u(0.01)}; })
                        .children((
                            label(title, 0.6),
                            // Phira marks the language row with a globe.
                            mue_macroquad::node::when(title == "Language", || {
                                image(icons().language.clone()).object_cover().width(u(0.06)).height(u(0.06))
                            }),
                        )),
                    mue_macroquad::node::when(subtitle.is_some(), move || {
                        label(subtitle.unwrap_or_default(), 0.35).color(white(0.6)).style(style! { text-overflow: ellipsis; })
                    }),
                )),
            control.into_node(),
        ))
        .into_node()
}

fn switch_pill(on: Signal<bool>) -> Node {
    text_button(on.map(|on| Rc::<str>::from(if on { "On" } else { "Off" })), 0.5, on)
        .width(u(0.26))
        .height(u(0.1))
        .on_activate(move || on.toggle())
        .into_node()
}

fn action(text: &'static str, message: &'static str) -> Node {
    text_button(text, 0.5, true)
        .width(u(0.26))
        .height(u(0.1))
        .on_activate(move || super::note(message))
        .into_node()
}

/// Phira's settings slider.
fn slider_control(value: Signal<f32>, (min, max, step): (f32, f32, f32), decimals: usize) -> Node {
    let track = NodeHandle::new();
    let dragging = Rc::new(std::cell::Cell::new(false));
    let set_from = move |x: f32| {
        let Some(rect) = track.rect() else { return };
        let t = ((x - rect.x) / rect.w.max(1.)).clamp(0., 1.);
        let v = ((min + t * (max - min)) / step).round() * step;
        value.set(v.clamp(min, max));
    };
    let fraction = value.map(move |v| ((v - min) / (max - min)).clamp(0., 1.));
    let nudge = move |delta: f32| {
        move || value.set(((value.get_untracked() + delta) / step).round().mul_add(step, 0.).clamp(min, max))
    };
    let square = |sign: &'static str| {
        pressable()
            .style(style! { align-items: center; justify-content: center; flex-shrink: 0; border-radius: {u(0.005)}; background: {white(1.)}; })
            .width(u(0.052))
            .height(u(0.052))
            .children(label(sign, 0.7).color(chosen_text()))
    };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; gap: {u(0.04)}; flex-shrink: 0; })
        .children((
            label(value.map(move |v| Rc::<str>::from(format!("{v:.decimals$}"))), 0.6)
                .style(style! { text-align: right; })
                .width(u(0.12)),
            square("-").on_activate(nudge(-step)),
            flexbox()
                .node_handle(track)
                .style(style! { position: relative; justify-content: center; flex-shrink: 0; })
                .width(u(0.312))
                .height(u(0.06))
                .on_pointer_event(move |event| match event.action() {
                    PointerAction::Down => {
                        dragging.set(true);
                        set_from(event.position().x);
                    }
                    PointerAction::Move if dragging.get() => set_from(event.position().x),
                    PointerAction::Up | PointerAction::Cancel => dragging.set(false),
                    _ => {}
                })
                .children((
                    // Remaining part (light) under the filled part (dark).
                    flexbox().style(style! { position: absolute; left: 0px; width: 100%; border-radius: 999px; background: {white(0.8)}; })
                        .inset_top(u(0.02))
                        .height(u(0.02)),
                    flexbox().style(style! { position: absolute; left: 0px; border-radius: 999px; background: {slate(0.8)}; })
                        .inset_top(u(0.02))
                        .height(u(0.02))
                        .width(fraction.map(|f| Size::Percent(f * 100.))),
                    flexbox()
                        .style(style! {
                            position: absolute; border-radius: 999px; background: {white(1.)};
                            box-shadow: 0px 1px 5px rgba(0, 0, 0, 0.7);
                            margin-left: {u(-0.028)};
                        })
                        .inset_left(fraction.map(|f| Size::Percent(f * 100.)))
                        .inset_top(u(0.002))
                        .width(u(0.056))
                        .height(u(0.056)),
                )),
            square("+").on_activate(nudge(step)),
        ))
        .into_node()
}

/// A group heading between rows (an addition: Phira's lists are flat).
fn heading(title: &'static str) -> Node {
    label(title, 0.34)
        .letter_spacing(u(0.004))
        .color(white(0.45))
        .style(style! { flex-shrink: 0; })
        .style(style! { padding: {(u(0.06), u(0.03), u(0.008), u(0.06))}; })
        .into_node()
}

fn list(rows: impl IntoChildren) -> Node {
    super::widgets::fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(0.), u(0.01))}; }).children(rows))
        .into_node()
}

fn general() -> Node {
    let language = signal(0usize);
    let languages = ["English", "简体中文", "日本語", "한국어", "Русский"];
    list((
        heading("INTERFACE"),
        row(
            "Language",
            None,
            text_button(language.map(move |i| Rc::<str>::from(languages[i])), 0.6, false)
                .width(u(0.26))
                .height(u(0.1))
                .on_activate(move || language.update(|i| *i = (*i + 1) % languages.len())),
        ),
        heading("NETWORK"),
        row("Offline Mode", Some("Disable all online functionality."), switch_pill(signal(false))),
        row("Server Status", Some("Open the server status page in your browser."), action("Open", "Opens status.phira.cn")),
        row("Multiplayer", Some("Enable multiplayer functionality."), switch_pill(signal(true))),
        heading("PERFORMANCE"),
        row("Prefer Reduced Motion", Some("Reduce animations and visual effects"), switch_pill(signal(false))),
        row("Low Resolution Mode", Some("Lower the quality of the UI, increasing performance."), switch_pill(signal(false))),
        row("Clear Cache", Some("Cache size: 48.2 MB"), action("Clear", "Cache cleared")),
        row("Insecure Connection", Some("Enable old devices to use online functionality."), switch_pill(signal(false))),
    ))
}

fn audio() -> Node {
    list((
        heading("TIMING"),
        row("Automatic Time Adjustment", Some("Adjust the audio and chart offset dynamically."), switch_pill(signal(true))),
        heading("VOLUME"),
        row("Music Volume", None, slider_control(signal(1.), (0., 2., 0.05), 2)),
        row("SFX Volume", None, slider_control(signal(0.8), (0., 2., 0.05), 2)),
        row("BGM Volume", None, slider_control(signal(0.6), (0., 2., 0.05), 2)),
        row("Adjust Offset", None, action("-12ms", "Calibration opens here")),
    ))
}

fn chart() -> Node {
    list((
        heading("DISPLAY"),
        row("Real-Time Accuracy", None, switch_pill(signal(true))),
        row("AP/FC Indicator", Some("Use line color to indicate AP/FC status."), switch_pill(signal(true))),
        row("Show AVG FPS", Some("Display the average FPS on the results screen."), switch_pill(signal(false))),
        heading("GAMEPLAY"),
        row("Double-Tap to Pause", None, switch_pill(signal(true))),
        row("Simultaneous Hint", Some("Highlight notes that are meant to be hit at the same time."), switch_pill(signal(true))),
        row("Chart Optimization", Some("Significantly increase performance while playing."), switch_pill(signal(true))),
        row("Speed", None, slider_control(signal(1.), (0.5, 2., 0.05), 2)),
        row("Note Size", None, slider_control(signal(1.), (0.8, 1.2, 0.005), 3)),
    ))
}

fn debug() -> Node {
    list((
        row("Show Line ID", Some("Display the IDs and orientation of lines."), switch_pill(signal(false))),
        row("Show Touch Points", Some("Display user touch points."), switch_pill(signal(false))),
        row("Export Logs", Some("Export logs from the last seven days as a ZIP archive for feedback."), action("Export", "Exporting logs…")),
    ))
}

fn about() -> Node {
    scroll_area()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .options(ScrollOptions { touch: true, scrollbars: false, ..Default::default() })
        .children(
            flexbox()
                .style(style! { flex-direction: column; align-items: center; width: 100%; padding: {(u(0.04), u(0.05))}; gap: {u(0.03)}; })
                .children((
                    image(icons().icon.clone())
                        .object_cover()
                        .style(style! { border-radius: {u(0.02)}; })
                        .width(u(0.2))
                        .height(u(0.2)),
                    bold("Phira v0.6.7", 0.6),
                    label(
                        "Phira is an open-source rhythm game made with love.\nThis page is a mue rebuild of its interface: \
                         the layout, motion, fonts, and icons follow the original, \
                         with demo data in place of real charts.",
                        0.55,
                    )
                    .text_wrap(true)
                    .style(style! { text-align: center; width: 100%; }),
                    label("Development · Operations · Documentation · Art · Music · Localization", 0.45)
                        .color(white(0.6))
                        .text_wrap(true)
                        .style(style! { text-align: center; width: 100%; }),
                )),
        )
        .into_node()
}

pub fn view() -> Node {
    let selected = signal(0usize);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(block(
            Page::Settings,
            0,
            tabs_view(selected, &TABS, |tab| match tab {
                0 => general(),
                1 => audio(),
                2 => chart(),
                3 => debug(),
                _ => about(),
            }),
        ))
        .into_node()
}
