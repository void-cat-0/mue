use super::controls::*;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    BoxShadows,
    input::back::{can_go_back, dispatch_back, use_back_handler},
    input::cursor::Cursor,
    node::NodeHandle,
    overlay::layer::{Layer, teleport},
    paint::color::Color,
    paint::shader::Brush,
    style::{Styleable, StyleableExt},
};
use mue_components::overlay::anchor::{AnchorTarget, Placement, anchored};
use mue_components::motion::presence::{PresenceAnimation, presence};
use std::rc::Rc;

const PAGE: &str = "Overlays & focus";

fn dialog_card() -> Node {
    let open = signal(false);
    let (dismissible, dismissible_control) = option_switch("Dismissible", true);
    let name = signal(String::new());
    let dialog = keyed(dismissible, move |dismissible| {
        overlay_host(
            open,
            stack()
                .style(mue_macroquad::style! {
                    width: {u(340.)};
                    font-size: {f(15.)};
                    padding: {(u(20.),)};
                    gap: {u(12.)};
                    border-radius: {mue_components::system::radius::LG};
                    border-width: 1px;
                    border-color: {border()};
                    background: {panel_brush()};
                })
                .box_shadow(BoxShadows::elevation(8.))
                .children((
                    heading("Dialog")
                        .level(HeadingLevel::H4)
                        .style(mue_macroquad::style! {
                            font-size: {f(18.)}; line-height: {u(24.)};
                            color: {foreground()};
                        }),
                    input().model(name).placeholder("Type something"),
                    row((
                        button("Cancel").on_activate(move || open.set(false)),
                        button("Save").primary(true).on_activate(move || {
                            log_event(format!("dialog saved {:?}", name.get_clone_untracked()));
                            open.set(false);
                        }),
                    )),
                )),
        )
        .dismissible(*dismissible)
        .on_dismiss(move || {
            log_event("dialog dismissed");
            open.set(false);
        })
        .into_node()
    });
    card(
        "Modal dialog",
        (
            dismissible_control,
            row((button("Open dialog")
                .primary(true)
                .on_activate(move || open.set(true)),)),
            dialog,
        ),
    )
}

fn menu_item(label: &'static str, open: Signal<bool>) -> Node {
    link_overlay()
        .focusable(true)
        .cursor(Cursor::Pointer)
        .with_hovered(|view, hovered| {
            let tint = hover_tint();
            view.style(mue_macroquad::style! {
                background: {computed(move |_| if hovered.get() { tint.get_clone() } else { Brush::Solid(Color::TRANSPARENT) })};
            })
        })
        .focus_ring(2., mue_components::system::Palette::Blue.shade(400), -2.)
        .style(mue_macroquad::style! {
            padding: {(u(12.), u(8.))};
            border-radius: {u(6.)};
        })
        .on_activate(move || {
            log_event(format!("menu {label}"));
            open.set(false);
        })
        .children(text(label).style(mue_macroquad::style! {
            font-size: {f(14.)}; line-height: {u(20.)};
            color: {foreground()};
        }))
        .into_node()
}

fn popover_card() -> Node {
    let open = signal(false);
    let trigger = NodeHandle::new();
    let (placement, placement_control) = segmented(
        "Placement",
        vec![
            ("Bottom start", Placement::BottomStart),
            ("Bottom end", Placement::BottomEnd),
            ("Top start", Placement::TopStart),
            ("Right", Placement::Right),
        ],
    );
    let tip_trigger = NodeHandle::new();
    let tip_visible = signal(false);
    card(
        "Popover and tooltip from primitives",
        (
            placement_control,
            row((
                button("Menu ▾")
                    .node_handle(trigger)
                    .on_activate(move || open.set(true)),
                flexbox()
                    .node_handle(tip_trigger)
                    .style(mue_macroquad::style! {
                        padding: {(u(12.), u(8.))};
                        border-radius: {mue_components::system::radius::MD};
                        background: {raised()};
                    })
                    .with_hovered(move |view, hovered| {
                        watch(hovered, move |hovered| tip_visible.set(hovered.get()));
                        view.children(text("Hover here").style(mue_macroquad::style! {
                            font-size: {f(14.)}; line-height: {u(20.)};
                            color: {foreground()};
                        }))
                    }),
            )),
            teleport(Layer::Popover, move || {
                use_back_handler(open, move || open.set(false));
                presence(open, move || {
                    anchored(trigger)
                        .placement(placement)
                        .offset(6.)
                        .directive(ClickOutside::new(move || open.set(false)).enabled(open))
                        .style(mue_macroquad::style! {
                            padding: {(u(6.),)};
                            min-width: {u(180.)};
                            flex-direction: column;
                            border-radius: {mue_components::system::radius::MD};
                            border-width: 1px;
                            border-color: {border()};
                            background: {panel_brush()};
                        })
                        .box_shadow(BoxShadows::elevation(4.))
                        .children((
                            menu_item("Rename", open),
                            menu_item("Duplicate", open),
                            menu_item("Delete", open),
                        ))
                })
                .animation(PresenceAnimation::fade().slide(0., -6.))
            }),
            teleport(Layer::Popover, move || {
                presence(tip_visible, move || {
                    anchored(tip_trigger)
                        .placement(Placement::Top)
                        .offset(6.)
                        .style(mue_macroquad::style! {
                            padding: {(u(10.), u(6.))};
                            border-radius: {u(6.)};
                            background: #000000;
                        })
                        .children(
                            text("A tooltip above its anchor").style(mue_macroquad::style! {
                                font-size: {f(12.)}; line-height: {u(16.)};
                                color: #ffffff;
                            }),
                        )
                })
                .animation(PresenceAnimation::fade())
            }),
        ),
    )
}

fn focus_card() -> Node {
    let item = |label: &'static str, tab_index: i32| {
        button(label)
            .tab_index(tab_index)
            .on_focus(move |_| log_event(format!("focus {label}")))
            .on_activate(move || log_event(format!("activate {label}")))
    };
    card(
        "Keyboard focus",
        row((
            item("One", 0),
            item("Two", 0),
            item("Not in tab order", -1),
            item("Three", 0),
        )),
    )
}

fn back_card() -> Node {
    let first = signal(false);
    let second = signal(false);
    // Handlers enabled later win, like Android's OnBackPressedDispatcher.
    use_back_handler(first, move || {
        first.set(false);
        log_event("back closed level 1");
    });
    use_back_handler(second, move || {
        second.set(false);
        log_event("back closed level 2");
    });
    let status = computed(move |_| {
        Rc::<str>::from(format!(
            "level 1 {} · level 2 {}",
            if first.get() { "open" } else { "closed" },
            if second.get() { "open" } else { "closed" },
        ))
    });
    card(
        "Back navigation",
        (
            row((
                button("Open level 1").on_activate(move || first.set(true)),
                button("Open level 2").on_activate(move || second.set(true)),
                button("Back").primary(true).on_activate(move || {
                    let any = can_go_back();
                    let handled = dispatch_back();
                    log_event(format!(
                        "dispatch_back handled {handled}, can_go_back was {any}"
                    ));
                }),
            )),
            mono(status),
            back_swipe()
                .mouse(true)
                .style(mue_macroquad::style! {
                    width: 100%;
                    height: {u(80.)};
                    border-radius: {mue_components::system::radius::MD};
                    background: {raised()};
                    justify-content: center;
                    padding-left: {u(16.)};
                })
                .children(hint("Swipe right from the left edge")),
        ),
    )
}

/// Raw key hooks, focus helpers, and a menu anchored to a point.
fn keyboard_card() -> Node {
    let last_down = signal(Rc::<str>::from("none"));
    let last_up = signal(Rc::<str>::from("none"));
    let typed = signal(String::new());
    let has_focus = signal(false);
    let visible = mue_macroquad::input::focus::focus_visible();
    let pad = stack()
        .style(mue_macroquad::style! {
            width: 100%;
            padding: {(u(14.),)};
            gap: {u(4.)};
            border-radius: {mue_components::system::radius::MD};
            border-width: 1px;
            border-color: {border()};
            background: {raised()};
        })
        .focusable(true)
        .focus_ring(2., mue_components::system::focus_ring(), 2.)
        .cursor(Cursor::Text)
        .on_focus(move |_| has_focus.set(true))
        .on_blur(move |_| has_focus.set(false))
        .on_key_down(move |event| {
            last_down.set(Rc::from(format!("{:?}{}", event.key, if event.repeat { " (repeat)" } else { "" })));
            if event.key == mue_macroquad::input::keyboard::KeyCode::Backspace {
                typed.update(|text| {
                    text.pop();
                });
                event.stop_propagation();
            }
        })
        .on_key_up(move |event| last_up.set(Rc::from(format!("{:?}", event.key))))
        .on_char(move |event| {
            if !event.character.is_control() {
                typed.update(|text| text.push(event.character));
            }
        })
        .children((
            text(computed(move |_| {
                Rc::<str>::from(if has_focus.get() {
                    if visible.get() { "focused (keyboard: ring shown)" } else { "focused (pointer)" }
                } else {
                    "click or Tab here, then type"
                })
            }))
            .style(mue_macroquad::style! { font-size: {f(13.)}; color: {muted()}; }),
            mono(computed(move |_| {
                Rc::<str>::from(format!("down {} · up {}", last_down.get_clone(), last_up.get_clone()))
            })),
            mono(typed.map(|text| Rc::<str>::from(format!("typed \"{text}\"")))),
        ));
    // A context menu at the pointer: anchored to a point, not a node.
    let menu_at = signal(None::<mue_macroquad::math::Vector>);
    let point = menu_at.map(|at| at.unwrap_or_default());
    let shown = menu_at.map(|at| at.is_some());
    let target = surface()
        .style(mue_macroquad::style! { width: 100%; height: {u(90.)}; justify-content: center; align-items: center; })
        .on_pointer_event(move |event| {
            if event.action() == mue_macroquad::input::pointer::PointerAction::Up {
                menu_at.set(Some(event.position()));
            }
        })
        .children(text("Tap anywhere here: a menu opens at that point").style(mue_macroquad::style! {
            font-size: {f(13.)}; color: {muted()};
        }));
    mue_macroquad::input::back::use_back_handler(shown, move || menu_at.set(None));
    // A press outside the open menu closes it.
    let panel = NodeHandle::new();
    mue_macroquad::input::pointer::use_pointer_down_observer(move |_, path| {
        let inside = panel
            .get_untracked()
            .is_some_and(|node| path.iter().any(|hit| node.contains(*hit)));
        if shown.get_untracked() && !inside {
            menu_at.set(None);
        }
    });
    let context_menu = teleport(Layer::Popover, move || {
        presence(shown, move || {
            anchored(AnchorTarget::Point(point.into()))
                .placement(Placement::BottomStart)
                .boundary_padding(8.)
                .children(
                    stack()
                        .node_handle(panel)
                        .style(mue_macroquad::style! {
                            min-width: {u(160.)};
                            padding: {(u(6.),)};
                            gap: {u(2.)};
                            border-radius: {mue_components::system::radius::MD};
                            border-width: 1px;
                            border-color: {border()};
                            background: {panel_brush()};
                        })
                        .box_shadow(BoxShadows::elevation(8.))
                        .children(
                            ["Copy", "Paste", "Inspect"]
                                .into_iter()
                                .map(|label| {
                                    button(label)
                                        .variant(ButtonVariant::Ghost)
                                        .size(mue_components::system::ControlSize::Sm)
                                        .style(mue_macroquad::style! { justify-content: flex-start; })
                                        .on_activate(move || {
                                            log_event(format!("context menu {label}"));
                                            menu_at.set(None);
                                        })
                                })
                                .collect::<Vec<_>>(),
                        ),
                )
        })
        .animation(PresenceAnimation::fade())
    });
    card(
        "Keys, focus helpers, and a point anchor",
        (
            pad,
            row((
                button("Previous").on_activate(|| {
                    mue_macroquad::input::focus::move_focus(false);
                }),
                button("Next").on_activate(|| {
                    mue_macroquad::input::focus::move_focus(true);
                }),
                button("Blur").variant(ButtonVariant::Ghost).on_activate(mue_macroquad::input::focus::blur),
            )),
            hint("on_key_down, on_key_up, and on_char reach the focused node; Previous and Next call move_focus like Tab and Shift+Tab."),
            target,
            context_menu,
        ),
    )
}

pub fn page() -> Node {
    page_body(
        (
            dialog_card(),
            popover_card(),
            focus_card(),
            keyboard_card(),
            back_card(),
            card("Events", event_log()),
            checklist(
                PAGE,
                &[
                    "Tab stays inside the dialog and returns to its button",
                    "Back and backdrop close the dialog only when dismissible",
                    "The menu stays in the window and closes on an outside press",
                    "The tooltip never sticks after a touch",
                    "Tab skips the Not in tab order button",
                    "The key pad shows key down, up, and typed text; the ring shows only for keyboard focus",
                    "Previous and Next move focus like Shift+Tab and Tab",
                    "The point menu opens where you tap and stays inside the window",
                    "Back closes level 2, then level 1, then the page",
                    "The edge swipe triggers back",
                ],
            ),
        ),
    )
}
