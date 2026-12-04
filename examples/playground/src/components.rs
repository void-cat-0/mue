//! Every control of mue-components in its variants, sizes, and palettes,
//! with live readouts of what the controls report.

use super::controls::*;
use super::icons::ico;
use mue_components::system::{ControlSize, Palette};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::style::{Size, Styleable};
use std::rc::Rc;

const PAGE: &str = "Components";

const PALETTES: [(&str, Palette); 10] = [
    ("Gray", Palette::Gray),
    ("Red", Palette::Red),
    ("Orange", Palette::Orange),
    ("Yellow", Palette::Yellow),
    ("Green", Palette::Green),
    ("Teal", Palette::Teal),
    ("Blue", Palette::Blue),
    ("Cyan", Palette::Cyan),
    ("Purple", Palette::Purple),
    ("Pink", Palette::Pink),
];

const SIZES: [(&str, ControlSize); 4] = [
    ("xs", ControlSize::Xs),
    ("sm", ControlSize::Sm),
    ("md", ControlSize::Md),
    ("lg", ControlSize::Lg),
];

fn show<T: Clone + 'static>(
    value: ReadSignal<T>,
    format: impl Fn(&T) -> String + 'static,
) -> Prop<Rc<str>> {
    value
        .map(move |value| Rc::<str>::from(format(&value)))
        .into()
}

/// A small caption above a group of examples.
fn caption(label: &'static str) -> Node {
    text(label)
        .style(style! {
            font-size: 0.75rem; line-height: 1rem;
            font-weight: 600;
            color: {muted()};
        })
        .into_node()
}

/// A column of captioned groups.
fn groups(children: impl IntoChildren) -> Node {
    stack()
        .style(style! { width: 100%; min-width: 0px; gap: 0.75rem; })
        .children(children)
        .into_node()
}

fn buttons_card() -> Node {
    let palette = signal(Palette::Blue);
    let size = signal(ControlSize::Md);
    let loading = signal(false);
    let disabled = signal(false);
    let clicks = signal(0u32);
    let last = signal(Rc::<str>::from("none"));
    let press = move |name: &'static str| {
        move || {
            clicks.update(|n| *n += 1);
            last.set(Rc::from(name));
        }
    };
    let variants = keyed(
        computed(move |_| (palette.get(), size.get())),
        move |(palette, size)| {
            let (palette, size) = (*palette, *size);
            let variant = |name: &'static str, variant: ButtonVariant| {
                button(name)
                    .variant(variant)
                    .palette(palette)
                    .size(size)
                    .loading(loading)
                    .disabled(disabled)
                    .on_activate(press(name))
            };
            row((
                variant("Solid", ButtonVariant::Solid),
                variant("Subtle", ButtonVariant::Subtle),
                variant("Outline", ButtonVariant::Outline),
                variant("Ghost", ButtonVariant::Ghost),
                variant("Link", ButtonVariant::Link),
            ))
        },
    );
    card(
        "Buttons",
        groups((
            field("Palette", picker(PALETTES.to_vec(), palette)),
            field("Size", picker(SIZES.to_vec(), size)),
            row((
                switch().checked(loading).label("Loading").size(ControlSize::Sm),
                switch().checked(disabled).label("Disabled").size(ControlSize::Sm),
            )),
            variants,
            caption("Icons and loading"),
            row((
                button("Star").left_icon(ico("star")).palette(Palette::Yellow).on_activate(press("Star")),
                button("Next").right_icon(ico("arrow-right")).variant(ButtonVariant::Outline).palette(Palette::Teal).on_activate(press("Next")),
                button("Save")
                    .primary(true)
                    .loading(true)
                    .loading_text("Saving…"),
                icon_button(ico("close")).on_activate(press("close")),
                icon_button(ico("heart")).variant(ButtonVariant::Solid).palette(Palette::Pink).on_activate(press("heart")),
                icon_button(ico("menu")).variant(ButtonVariant::Outline).on_activate(press("menu")),
            )),
            button("Full width").full_width(true).variant(ButtonVariant::Subtle).palette(Palette::Purple).on_activate(press("Full width")),
            caption("Groups"),
            stack().style(style! { gap: 0.625rem; align-items: flex-start; }).children((
                button_group(vec![
                    button("Day").on_activate(press("Day")),
                    button("Week").on_activate(press("Week")),
                    button("Month").on_activate(press("Month")),
                ])
                .attached(true)
                .variant(ButtonVariant::Outline)
                .size(ControlSize::Sm),
                button_group(vec![
                    button("Save").on_activate(press("Save")),
                    button("Cancel").variant(ButtonVariant::Ghost).on_activate(press("Cancel")),
                ])
                .palette(Palette::Teal)
                .size(ControlSize::Sm),
            )),
            mono(computed(move |_| {
                Rc::<str>::from(format!("{} presses · last {}", clicks.get(), last.get_clone()))
            })),
        )),
    )
}

fn inputs_card() -> Node {
    let variant = signal(InputVariant::Outline);
    let invalid = signal(false);
    let name = signal(String::new());
    let domain = signal(String::from("mue"));
    let fields = keyed(variant, move |variant| {
        let variant = *variant;
        groups((
            row(SIZES
                .iter()
                .map(|(label, size)| {
                    flexbox()
                        .style(style! { flex: 1; min-width: 8.75rem; })
                        .children(
                            input()
                                .model(name)
                                .variant(variant)
                                .size(*size)
                                .invalid(invalid)
                                .placeholder(Rc::<str>::from(format!("Size {label}"))),
                        )
                        .into_node()
                })
                .collect::<Vec<_>>()),
            input_group(input().model(domain).variant(variant).invalid(invalid))
                .left_addon(text("https://"))
                .right_addon(text(".dev")),
        ))
    });
    card(
        "Inputs",
        groups((
            field(
                "Variant",
                picker(
                    vec![
                        ("Outline", InputVariant::Outline),
                        ("Filled", InputVariant::Filled),
                        ("Flushed", InputVariant::Flushed),
                        ("Unstyled", InputVariant::Unstyled),
                    ],
                    variant,
                ),
            ),
            switch().checked(invalid).label("Invalid").palette(Palette::Red).size(ControlSize::Sm),
            fields,
            mono(computed(move |_| {
                Rc::<str>::from(format!("name {:?} · url https://{}.dev", name.get_clone(), domain.get_clone()))
            })),
        )),
    )
}

fn choices_card() -> Node {
    let items = [signal(true), signal(false), signal(true)];
    let all = computed(move |_| items.iter().all(|item| item.get()));
    let some = computed(move |_| items.iter().any(|item| item.get()));
    let parent = signal(false);
    watch(all, move |all| parent.set(all.get()));
    let plan = signal(Rc::<str>::from("pro"));
    let size = signal(ControlSize::Md);
    let notifications = signal(true);
    let sized = keyed(size, move |size| {
        let size = *size;
        groups((
            row((
                checkbox().size(size).default_checked(true).label("Checked"),
                checkbox().size(size).label("Unchecked"),
                checkbox().size(size).indeterminate(true).label("Indeterminate"),
                checkbox().size(size).invalid(true).label("Invalid"),
                checkbox().size(size).disabled(true).default_checked(true).label("Disabled"),
            )),
            row(PALETTES
                .iter()
                .skip(1)
                .map(|(name, palette)| {
                    checkbox().size(size).palette(*palette).default_checked(true).label(*name).into_node()
                })
                .collect::<Vec<_>>()),
            radio_group()
                .value(plan)
                .size(size)
                .horizontal(true)
                .palette(Palette::Teal)
                .children((
                    radio("free").label("Free"),
                    radio("pro").label("Pro"),
                    radio("team").label("Team"),
                    radio("enterprise").label("Enterprise").disabled(true),
                )),
            row(PALETTES
                .iter()
                .map(|(name, palette)| {
                    switch().size(size).palette(*palette).default_checked(true).label(*name).into_node()
                })
                .collect::<Vec<_>>()),
            row((
                switch().size(size).checked(notifications).label("Notifications"),
                switch().size(size).disabled(true).label("Disabled"),
            )),
        ))
    });
    let labels = ["Photos", "Music", "Documents"];
    card(
        "Checkbox, radio, and switch",
        groups((
            field("Size", picker(SIZES.to_vec(), size)),
            caption("Select all"),
            checkbox()
                .checked(parent)
                .indeterminate(computed(move |_| some.get() && !all.get()))
                .label("Back up everything")
                .on_change(move |on: &bool| {
                    for item in items {
                        item.set(*on);
                    }
                }),
            stack()
                .style(style! { padding-left: 1.5rem; gap: 0.375rem; })
                .children(
                    items
                        .iter()
                        .zip(labels)
                        .map(|(item, label)| checkbox().checked(*item).label(label).into_node())
                        .collect::<Vec<_>>(),
                ),
            caption("States and palettes"),
            sized,
            mono(computed(move |_| {
                let checked: Vec<&str> = items
                    .iter()
                    .zip(labels)
                    .filter(|(item, _)| item.get())
                    .map(|(_, label)| label)
                    .collect();
                Rc::<str>::from(format!(
                    "backup [{}] · plan {} · notifications {}",
                    checked.join(", "),
                    plan.get_clone(),
                    if notifications.get() { "on" } else { "off" }
                ))
            })),
        )),
    )
}

fn slider_card() -> Node {
    let volume = signal(40_f32);
    let committed = signal(40_f32);
    let palette = signal(Palette::Blue);
    let opacity = signal(0.8_f32);
    let sliders = keyed(palette, move |palette| {
        let palette = *palette;
        groups(
            SIZES
                .iter()
                .skip(1)
                .map(|(label, size)| {
                    field(
                        &format!("Size {label}"),
                        slider()
                            .value(volume)
                            .palette(palette)
                            .size(*size)
                            .on_change_end(move |value: &f32| committed.set(*value)),
                    )
                })
                .collect::<Vec<_>>(),
        )
    });
    card(
        "Slider",
        groups((
            field("Palette", picker(PALETTES.to_vec(), palette)),
            sliders,
            field(
                "Step 0.05",
                slider().range(0., 1.).step(0.05).value(opacity).palette(Palette::Purple),
            ),
            field("Disabled", slider().default_value(60.).disabled(true)),
            row((
                mono(show(*volume, |v| format!("value {v:.0}"))),
                mono(show(*committed, |v| format!("on_change_end {v:.0}"))),
                mono(show(*opacity, |v| format!("opacity {v:.2}"))),
            )),
            flexbox()
                .style(style! {
                    width: 100%; height: 1.75rem;
                    border-radius: {mue_components::system::radius::MD};
                    opacity: {opacity};
                })
                .background(Palette::Blue.shade(500)),
        )),
    )
}

fn progress_card() -> Node {
    let value = signal(65_f32);
    let stripe = signal(true);
    let moving = signal(true);
    let size = signal(ControlSize::Md);
    let bars = keyed(size, move |size| {
        let size = *size;
        groups((
            progress().value(value).size(size).has_stripe(stripe).is_animated(moving),
            progress().value(value).size(size).palette(Palette::Green),
            progress().value(value).size(size).palette(Palette::Pink).has_stripe(true),
            progress().indeterminate(true).size(size).palette(Palette::Purple),
        ))
    });
    card(
        "Progress and spinners",
        groups((
            field("Value", slider().value(value).palette(Palette::Green)),
            field("Size", picker(SIZES.to_vec(), size)),
            row((
                switch().checked(stripe).label("Stripes").size(ControlSize::Sm),
                switch().checked(moving).label("Animated stripes").size(ControlSize::Sm),
            )),
            bars,
            caption("Circular"),
            row((
                circular_progress()
                    .value(value)
                    .diameter(Size::Rem(4.))
                    .label(text(show(*value, |v| format!("{v:.0}%")))),
                circular_progress().value(value).palette(Palette::Orange).diameter(Size::Rem(3.)).thickness(0.2),
                circular_progress().value(value).palette(Palette::Teal).diameter(Size::Rem(2.)),
                circular_progress().indeterminate(true).palette(Palette::Purple).diameter(Size::Rem(3.)),
            )),
            caption("Spinners"),
            row((
                spinner().size(ControlSize::Xs),
                spinner().size(ControlSize::Sm),
                spinner().size(ControlSize::Md).color(accent(Palette::Teal)),
                spinner().size(ControlSize::Lg).color(accent(Palette::Pink)).speed(0.6),
                spinner().size(ControlSize::Lg).color(accent(Palette::Orange)).thickness(0.25).speed(2.),
            )),
        )),
    )
}

fn accent(palette: Palette) -> Prop<mue_macroquad::paint::shader::Brush> {
    mue_components::system::accent(palette)
}

/// A closable tag: id, label, and palette.
type Tag = (u32, &'static str, Palette);

fn badges_card() -> Node {
    let tags: Signal<Rc<[Tag]>> = signal(Rc::from(vec![
        (0, "Rust", Palette::Orange),
        (1, "UI", Palette::Blue),
        (2, "Android", Palette::Green),
        (3, "Animation", Palette::Purple),
        (4, "Design", Palette::Pink),
    ]));
    let reset = move || {
        tags.set(Rc::from(vec![
            (0, "Rust", Palette::Orange),
            (1, "UI", Palette::Blue),
            (2, "Android", Palette::Green),
            (3, "Animation", Palette::Purple),
            (4, "Design", Palette::Pink),
        ]))
    };
    let badge_row = |variant: BadgeVariant| {
        row(PALETTES
            .iter()
            .map(|(name, palette)| badge(*name).variant(variant).palette(*palette).into_node())
            .collect::<Vec<_>>())
    };
    let closable = transition_group(
        tags,
        |tag| tag.0,
        move |tag| {
            let id = tag.0;
            mue_components::tag(tag.1)
                .palette(tag.2)
                .variant(BadgeVariant::Solid)
                .on_close(move || {
                    let list: Rc<[_]> = tags
                        .get_clone_untracked()
                        .iter()
                        .copied()
                        .filter(|entry| entry.0 != id)
                        .collect();
                    tags.set(list);
                })
        },
    )
    .animation(PresenceAnimation::fade().scale(0.6))
    .style(style! { width: 100%; flex-direction: row; flex-wrap: wrap; gap: 0.375rem; align-items: center; });
    card(
        "Badges and tags",
        groups((
            caption("Badges"),
            badge_row(BadgeVariant::Subtle),
            badge_row(BadgeVariant::Solid),
            badge_row(BadgeVariant::Outline),
            caption("Tags"),
            row((
                mue_components::tag("Small").size(ControlSize::Sm).palette(Palette::Teal),
                mue_components::tag("Medium").size(ControlSize::Md).palette(Palette::Teal),
                mue_components::tag("Large").size(ControlSize::Lg).palette(Palette::Teal),
                mue_components::tag("Outline").variant(BadgeVariant::Outline).palette(Palette::Cyan),
                mue_components::tag("With icon").left_icon(ico("star")).palette(Palette::Yellow),
            )),
            caption("Closable tags"),
            closable,
            row((button("Restore tags").size(ControlSize::Xs).variant(ButtonVariant::Outline).on_activate(reset),)),
            caption("Tags input"),
            tags_input(signal(vec![Rc::<str>::from("rust"), Rc::from("ui")]))
                .placeholder("Add a tag, Enter or comma")
                .suggestions(["gpu", "layout", "text", "animation"])
                .palette(Palette::Teal)
                .max(8),
        )),
    )
}

fn tabs_card() -> Node {
    let selected = signal(0usize);
    let names = ["Account", "Security", "Billing"];
    let make = |variant: TabsVariant, palette: Palette, fitted: bool| {
        tabs()
            .index(selected)
            .variant(variant)
            .palette(palette)
            .fitted(fitted)
            .children((
                tab_list().children((tab(names[0]), tab(names[1]), tab(names[2]), tab("Archived").disabled(true))),
                tab_panels().children((
                    tab_panel().children(hint("Name, email, and avatar.")),
                    tab_panel().children(hint("Password and two-factor sign-in.")),
                    tab_panel().children(hint("Plan, invoices, and payment method.")),
                    tab_panel().children(hint("Nothing here.")),
                )),
            ))
    };
    card(
        "Tabs",
        groups((
            caption("Line"),
            make(TabsVariant::Line, Palette::Blue, false),
            caption("Enclosed, fitted"),
            make(TabsVariant::Enclosed, Palette::Purple, true),
            caption("Soft rounded"),
            make(TabsVariant::SoftRounded, Palette::Teal, false),
            mono(show(*selected, move |index| format!("selected tab {index} ({})", names.get(*index).unwrap_or(&"?")))),
            separator(),
            caption("Uncontrolled, default_index(2)"),
            tabs().default_index(2).variant(TabsVariant::SoftRounded).children((
                tab_list().children((tab("One"), tab("Two"), tab("Three"))),
                tab_panels().children((
                    tab_panel().children(hint("First")),
                    tab_panel().children(hint("Second")),
                    tab_panel().children(hint("Starts here: the third")),
                )),
            )),
        )),
    )
}

fn popups_card() -> Node {
    let action = signal(Rc::<str>::from("none"));
    let pick = move |name: &'static str| move || action.set(Rc::from(name));
    let tip = |placement: Placement, label: &'static str| {
        tooltip(Rc::<str>::from(format!("Tooltip on the {label}")), button(label).size(ControlSize::Sm).variant(ButtonVariant::Outline))
            .placement(placement)
            .has_arrow(true)
    };
    card(
        "Tooltips and menus",
        groups((
            caption("Tooltips"),
            row((
                tip(Placement::Top, "Top"),
                tip(Placement::Bottom, "Bottom"),
                tip(Placement::Left, "Left"),
                tip(Placement::Right, "Right"),
                tooltip("Opens at once", icon_button(text("?")).variant(ButtonVariant::Subtle)).open_delay(0.),
                tooltip("Lingers for a second after you leave", button("Slow close").size(ControlSize::Sm).variant(ButtonVariant::Ghost))
                    .close_delay(1.),
            )),
            caption("Menus"),
            row((
                menu().children((
                    menu_button("Actions").palette(Palette::Blue).variant(ButtonVariant::Solid),
                    menu_list().children((
                        menu_item("Add file").command("Ctrl+N").icon(ico("plus")).on_select(pick("Add file")),
                        menu_item("Duplicate").command("Ctrl+D").on_select(pick("Duplicate")),
                        menu_item("Rename").on_select(pick("Rename")),
                        menu_divider(),
                        menu_group("Danger zone").children((
                            menu_item("Archive").on_select(pick("Archive")),
                            menu_item("Delete").disabled(true),
                        )),
                    )),
                )),
                menu().close_on_select(false).children((
                    menu_button("Stays open").variant(ButtonVariant::Ghost),
                    menu_list().children((
                        menu_item("Bold").on_select(pick("Bold")),
                        menu_item("Italic").on_select(pick("Italic")),
                        menu_item("Underline").on_select(pick("Underline")),
                    )),
                )),
                menu().placement(Placement::TopStart).children((
                    menu_button("Sort by").variant(ButtonVariant::Outline),
                    menu_list().children((
                        menu_item("Name").on_select(pick("Sort by name")),
                        menu_item("Date").on_select(pick("Sort by date")),
                        menu_item("Size").on_select(pick("Sort by size")),
                    )),
                )),
            )),
            mono(show(*action, |action| format!("last action {action}"))),
        )),
    )
}

fn alerts_card() -> Node {
    let variant = signal(AlertVariant::Subtle);
    let dismissed = signal(false);
    let alerts = keyed(variant, move |variant| {
        let variant = *variant;
        groups((
            alert(AlertStatus::Info).variant(variant).children((
                alert_title("Update available"),
                alert_description("Version 0.2 adds sliders, tabs, and menus."),
            )),
            alert(AlertStatus::Success).variant(variant).children(alert_title("Your settings were saved")),
            alert(AlertStatus::Warning).variant(variant).children((
                alert_title("Storage almost full"),
                alert_description("Free some space to keep syncing."),
            )),
            alert(AlertStatus::Error).variant(variant).children(alert_title("Could not reach the server")),
        ))
    });
    card(
        "Alerts",
        groups((
            field(
                "Variant",
                picker(
                    vec![
                        ("Subtle", AlertVariant::Subtle),
                        ("Solid", AlertVariant::Solid),
                        ("Left accent", AlertVariant::LeftAccent),
                        ("Top accent", AlertVariant::TopAccent),
                    ],
                    variant,
                ),
            ),
            alerts,
            presence(dismissed.map(|gone| !gone), move || {
                alert(AlertStatus::Info)
                    .variant(variant)
                    .palette(Palette::Purple)
                    .on_close(move || dismissed.set(true))
                    .children((
                        alert_title("Dismissible"),
                        alert_description("Close it with the button on the right."),
                    ))
            })
            .animation(PresenceAnimation::fade().slide(16., 0.))
            .collapse(true)
            .style(style! { width: 100%; }),
            row((button("Restore alert")
                .size(ControlSize::Sm)
                .disabled(dismissed.map(|gone| !gone))
                .on_activate(move || dismissed.set(false)),)),
        )),
    )
}

/// A card of the app's own, as `ToastBuilder::render` draws it: a dark
/// strip with a bar that shrinks with the remaining time, closed by a tap.
fn custom_toast(view: ToastView) -> mue_macroquad::node::FlexboxBuilder {
    use mue_macroquad::{paint::color::Color, style::{StyleableExt, Transform, TransformOp, TransformOrigin}};
    let accent = system::accent(view.status.palette());
    let remaining = view.remaining;
    let title = view.title.clone();
    let line = match &view.description {
        Some(description) => Rc::from(format!("{title}: {description}")),
        None => title,
    };
    mue_macroquad::node::flexbox()
        .flex_column()
        .max_width(Size::Rem(20.))
        .background(Color::new(0.08, 0.08, 0.1, 0.92))
        .color(Color::WHITE)
        .on_activate(move || view.close())
        .children((
            mue_macroquad::node::text(line).style(style! {
                padding: {(Size::Rem(0.75), Size::Rem(0.5))};
                font-size: 0.875rem;
            }),
            mue_macroquad::node::flexbox()
                .height(Size::Px(3.))
                .background(accent)
                .transform_origin(TransformOrigin(Size::Percent(0.), Size::Percent(50.)))
                .transform(remaining.map(|left| Transform(vec![TransformOp::Scale(left, 1.)]))),
        ))
}

fn toasts_card() -> Node {
    let position = signal(ToastPosition::Bottom);
    let variant = signal(AlertVariant::Surface);
    let side = signal(None::<ToastSide>);
    let countdown = signal(true);
    let custom = signal(false);
    let pill = signal(true);
    // Every option of the card, applied to a toast.
    let configure = move |builder: ToastBuilder| {
        let mut builder = builder
            .variant(variant.get_untracked())
            .position(position.get_untracked())
            .countdown(countdown.get_untracked())
            .pill(pill.get_untracked());
        if let Some(side) = side.get_untracked() {
            builder = builder.enter_from(side);
        }
        if custom.get_untracked() {
            builder = builder.render(custom_toast);
        }
        builder
    };
    let show = move |status: AlertStatus, title: &'static str, description: &'static str| {
        move || {
            configure(toast(title).description(description).status(status)).show();
        }
    };
    // A toast that stays until closed from code.
    let sticky = signal(None::<ToastId>);
    let sticky_row = row((
        button("Sticky toast").size(ControlSize::Sm).variant(ButtonVariant::Outline).on_activate(move || {
            if sticky.get_untracked().is_none() {
                let id = configure(toast("Sticky"))
                    .description("duration(None): it stays until closed.")
                    .closable(false)
                    .duration(None)
                    .show();
                sticky.set(Some(id));
            }
        }),
        button("Close sticky").size(ControlSize::Sm).variant(ButtonVariant::Ghost).disabled(sticky.map(|id| id.is_none())).on_activate(move || {
            if let Some(id) = sticky.get_untracked() {
                close_toast(id);
                sticky.set(None);
            }
        }),
        button("Close all").size(ControlSize::Sm).variant(ButtonVariant::Ghost).on_activate(move || {
            close_all_toasts();
            sticky.set(None);
        }),
    ));
    // Three toasts within 100 ms, a tall one, and one closed while it
    // is still entering.
    let stress_row = row((
        button("Three at once").size(ControlSize::Sm).variant(ButtonVariant::Outline).on_activate(move || {
            configure(toast("First of three")).show();
            mue_macroquad::app::runtime::set_timeout(0.05, move || {
                configure(toast("Second of three")).status(AlertStatus::Success).show();
            });
            mue_macroquad::app::runtime::set_timeout(0.1, move || {
                configure(toast("Third of three")).status(AlertStatus::Warning).show();
            });
        }),
        button("Long text").size(ControlSize::Sm).variant(ButtonVariant::Outline).on_activate(move || {
            configure(toast("A long toast")).description(
                "Its description wraps over several lines, so the stack makes room for its measured height and closes the gap by the same amount.",
            ).show();
        }),
        button("Close while entering").size(ControlSize::Sm).variant(ButtonVariant::Outline).on_activate(move || {
            let id = configure(toast("Gone at once")).status(AlertStatus::Error).show();
            mue_macroquad::app::runtime::set_timeout(0.12, move || close_toast(id));
        }),
    ));
    card(
        "Toasts",
        groups((
            sticky_row,
            stress_row,
            field(
                "Position",
                picker(
                    vec![
                        ("Top", ToastPosition::Top),
                        ("Top left", ToastPosition::TopLeft),
                        ("Top right", ToastPosition::TopRight),
                        ("Bottom", ToastPosition::Bottom),
                        ("Bottom left", ToastPosition::BottomLeft),
                        ("Bottom right", ToastPosition::BottomRight),
                    ],
                    position,
                ),
            ),
            field(
                "Enter from",
                picker(
                    vec![
                        ("Position", None),
                        ("Top", Some(ToastSide::Top)),
                        ("Bottom", Some(ToastSide::Bottom)),
                        ("Left", Some(ToastSide::Left)),
                        ("Right", Some(ToastSide::Right)),
                    ],
                    side,
                ),
            ),
            field(
                "Variant",
                picker(
                    vec![
                        ("Surface", AlertVariant::Surface),
                        ("Solid", AlertVariant::Solid),
                        ("Subtle", AlertVariant::Subtle),
                        ("Left accent", AlertVariant::LeftAccent),
                    ],
                    variant,
                ),
            ),
            row((
                switch().checked(pill).label("Pill").size(ControlSize::Sm),
                switch().checked(countdown).label("Countdown bar").size(ControlSize::Sm),
                switch().checked(custom).label("Custom card (render)").size(ControlSize::Sm),
            )),
            row((
                button("Info").size(ControlSize::Sm).on_activate(show(
                    AlertStatus::Info,
                    "Update available",
                    "Restart to install version 0.3.",
                )),
                button("Success").size(ControlSize::Sm).palette(Palette::Green).on_activate(show(
                    AlertStatus::Success,
                    "Profile saved",
                    "Your changes are live.",
                )),
                button("Warning").size(ControlSize::Sm).palette(Palette::Orange).on_activate(show(
                    AlertStatus::Warning,
                    "Battery low",
                    "Connect a charger soon.",
                )),
                button("Error").size(ControlSize::Sm).palette(Palette::Red).on_activate(show(
                    AlertStatus::Error,
                    "Upload failed",
                    "Check the connection and try again.",
                )),
                button("Close all")
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Outline)
                    .on_activate(close_all_toasts),
            )),
        )),
    )
}

fn people_card() -> Node {
    let loaded = signal(false);
    let people = ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Linus Torvalds", "Margaret Hamilton", "Dennis Ritchie"];
    card(
        "Avatars and skeletons",
        groups((
            caption("Sizes"),
            row((
                avatar().name("Ada Lovelace").size(AvatarSize::Xs),
                avatar().name("Ada Lovelace").size(AvatarSize::Sm),
                avatar().name("Ada Lovelace").size(AvatarSize::Md).badge(Palette::Green),
                avatar().name("Ada Lovelace").size(AvatarSize::Lg).badge(Palette::Orange),
                avatar().name("Ada Lovelace").size(AvatarSize::Xl).show_border(true),
                avatar().size(AvatarSize::Lg),
            )),
            caption("Names"),
            row(people
                .iter()
                .map(|name| tooltip(*name, avatar().name(*name)).into_node())
                .collect::<Vec<_>>()),
            caption("Skeleton"),
            switch().checked(loaded).label("Loaded").size(ControlSize::Sm),
            hstack()
                .style(style! { width: 100%; gap: 0.875rem; align-items: flex-start; })
                .children((
                    skeleton_circle(AvatarSize::Lg.rem()).loaded(loaded).children(avatar().name("Grace Hopper").size(AvatarSize::Lg)),
                    stack()
                        .style(style! { flex: 1; min-width: 0px; gap: 0.5rem; })
                        .children((
                            skeleton().loaded(loaded).children(text("Grace Hopper").style(style! {
                                font-size: 1rem; line-height: 1.375rem; font-weight: 700; color: {foreground()};
                            })),
                            skeleton_text().lines(3).loaded(loaded).children(hint(
                                "Computer scientist and United States Navy rear admiral. She wrote the first compiler and helped design COBOL.",
                            )),
                        )),
                )),
        )),
    )
}

fn dialog_card() -> Node {
    let open = signal(false);
    let name = signal(String::new());
    let newsletter = signal(true);
    let result = signal(Rc::<str>::from(""));
    let dialog = overlay_host(
        open,
        stack()
            .style(style! {
                width: 22.5rem;
                max-width: 92vw;
                padding: 1.375rem;
                gap: 0.875rem;
                border-radius: {mue_components::system::radius::LG};
                border-width: 1px;
                border-color: {border()};
                background: {panel_brush()};
                font-size: 0.9375rem;
            })
            .box_shadow(mue_macroquad::BoxShadows::elevation(8.))
            .children((
                hstack()
                    .style(style! { width: 100%; gap: 0.625rem; align-items: center; })
                    .children((
                        avatar().name(name.map(|name| Rc::<str>::from(name.as_str()))).size(AvatarSize::Md),
                        heading("Profile").level(HeadingLevel::H4).style(style! {
                            flex: 1; font-size: 1.125rem; line-height: 1.5rem; color: {foreground()};
                        }),
                        icon_button(ico("close")).size(ControlSize::Sm).on_activate(move || open.set(false)),
                    )),
                input().model(name).placeholder("Your name"),
                checkbox().checked(newsletter).label("Send me the newsletter"),
                hstack()
                    .style(style! { width: 100%; gap: 0.5rem; justify-content: flex-end; })
                    .children((
                        button("Cancel").variant(ButtonVariant::Ghost).on_activate(move || open.set(false)),
                        button("Save profile")
                            .primary(true)
                            .disabled(name.map(|name| name.trim().is_empty()))
                            .on_activate(move || {
                                result.set(Rc::from(format!(
                                    "saved {:?}, newsletter {}",
                                    name.get_clone_untracked(),
                                    if newsletter.get_untracked() { "on" } else { "off" }
                                )));
                                open.set(false);
                            }),
                    )),
            )),
    )
    .dismissible(true)
    .on_dismiss(move || open.set(false));
    card(
        "Dialog",
        groups((
            row((
                button("Edit profile").primary(true).on_activate(move || open.set(true)),
                mono(show(*result, |result| result.to_string())),
            )),
            dialog,
        )),
    )
}

fn disclosure_card() -> Node {
    let open = signal(vec![0usize]);
    let multiple = signal(false);
    let flavor = signal("vanilla");
    let quantity = signal(2.0f64);
    let price = signal(9.5f64);
    let drawer_open = signal(false);
    let side = signal(DrawerPlacement::Right);
    let items = move || {
        (
            accordion_item("What is a Scene?")
                .children(text("A screen with its own UI, drawing, and input, kept on a stack.")),
            accordion_item("Can items open together?")
                .children(text("Turn on Allow multiple above; then each item toggles on its own.")),
            accordion_item("Disabled section").disabled(true).children(text("Hidden.")),
            accordion_item("Long answer").children((
                text("Panels of any height ease open and closed,"),
                text("and the content below glides along."),
                button("A button inside").size(ControlSize::Sm),
            )),
        )
    };
    let summary = computed(move |_| {
        Rc::<str>::from(format!(
            "open {:?} · flavor {} · quantity {} · price {:.2}",
            open.get_clone(),
            flavor.get(),
            quantity.get(),
            price.get()
        ))
    });
    card(
        "Disclosure, pickers, and panels",
        groups((
            caption("Accordion"),
            mue_components::switch().checked(multiple).label("Allow multiple").size(ControlSize::Sm),
            // Rebuilt when the mode changes.
            mue_macroquad::node::keyed(*multiple, move |multiple| {
                accordion().allow_multiple(*multiple).open(open).children(items())
            }),
            caption("Select and number input"),
            row((
                select([("Vanilla", "vanilla"), ("Chocolate", "chocolate"), ("Strawberry", "strawberry"), ("Pistachio", "pistachio")])
                    .value(flavor)
                    .style(style! { width: 12.5rem; }),
                number_input(quantity).min(0.).max(10.)
                    .style(style! { width: 7.5rem; }),
                number_input(price).min(0.).step(0.25).precision(2)
                    .style(style! { width: 8.75rem; }),
            )),
            caption("Popover"),
            row((
                popover(button("Details").variant(ButtonVariant::Outline))
                    .has_arrow(true)
                    .children((
                        text("Shipping").style(style! { font-weight: 600; }),
                        text("Arrives Tuesday. Press outside, Escape, or the button again to close."),
                        button("Track parcel").size(ControlSize::Sm).primary(true),
                    )),
                popover(button("Above").variant(ButtonVariant::Ghost))
                    .placement(Placement::Top)
                    .children(text("A popover placed above, without an arrow.")),
            )),
            caption("Drawer"),
            row((
                picker(
                    vec![
                        ("Left", DrawerPlacement::Left),
                        ("Right", DrawerPlacement::Right),
                        ("Top", DrawerPlacement::Top),
                        ("Bottom", DrawerPlacement::Bottom),
                    ],
                    side,
                ),
                button("Open drawer").primary(true).on_activate(move || drawer_open.set(true)),
            )),
            mue_macroquad::node::keyed(*side, move |placement| {
                let placement = *placement;
                drawer(
                    drawer_open,
                    stack().style(style! { gap: 0.75rem; }).children((
                        heading("Filters").level(HeadingLevel::H4).style(style! {
                            font-size: 1.125rem; line-height: 1.5rem;
                        }),
                        checkbox().label("In stock only"),
                        checkbox().label("Free shipping"),
                        button("Apply").primary(true).on_activate(move || drawer_open.set(false)),
                    )),
                )
                .placement(placement)
                .size(if matches!(placement, DrawerPlacement::Top | DrawerPlacement::Bottom) { 14. } else { 20. })
                .on_dismiss(move || drawer_open.set(false))
            }),
            caption("Stat and kbd"),
            row((
                stat("Sales", "£ 340.20").help("Feb 12 – Feb 28").change(StatChange::Increase, "23.4%"),
                separator().orientation(Orientation::Vertical).style(style! { height: 3.5rem; }),
                stat("Returns", "12").change(StatChange::Decrease, "4.1%"),
                hstack()
                    .style(style! { gap: 0.25rem; align-items: center; })
                    .children((kbd("Ctrl"), text("+"), kbd("Shift"), text("+"), kbd("K"))),
            )),
            mono(summary),
        )),
    )
}

/// A chart and a timeline: Chakra's data display.
fn data_card() -> Node {
    let area = signal(true);
    let second = signal(true);
    let week = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let data = computed(move |_| {
        let mut data = chart_data(week)
            .series(chart_series("Visitors", [120., 180., 150., 220., 260., 240., 310.]).area(area.get()));
        if second.get() {
            data = data.series(
                chart_series("Sign-ups", [40., 64., 58., 90., 120., 104., 150.])
                    .palette(Palette::Teal)
                    .area(area.get()),
            );
        }
        data
    });
    // Draw again mounts the charts afresh: they animate in on mount.
    let round = signal(0_u32);
    let variant = signal(TimelineVariant::Subtle);
    card(
        "Chart and timeline",
        (
            keyed(round, move |_| {
                flexbox()
                    .style(style! { flex-direction: column; gap: 1rem; width: 100%; })
                    .children((
                        line_chart(data).style(style! { height: 15rem; }),
                        bar_chart(data).stacked(true).style(style! { height: 12rem; }),
                    ))
                    .into_node()
            }),
            row((
                checkbox().label("Area").checked(area),
                checkbox().label("Second series").checked(second),
                button("Draw again").variant(ButtonVariant::Outline).size(ControlSize::Sm).on_activate(move || round.update(|r| *r += 1)),
            )),
            field(
                "Timeline variant",
                picker(
                    vec![
                        ("Subtle", TimelineVariant::Subtle),
                        ("Solid", TimelineVariant::Solid),
                        ("Outline", TimelineVariant::Outline),
                        ("Plain", TimelineVariant::Plain),
                    ],
                    variant,
                ),
            ),
            keyed(variant, |&variant| {
                timeline()
                    .variant(variant)
                    .item(timeline_item("Chart uploaded").description("Mar 3, 09:12").indicator(ico("plus")))
                    .item(
                        timeline_item("Review passed")
                            .description("Mar 4, 16:40")
                            .indicator(ico("check"))
                            .palette(Palette::Green),
                    )
                    .item(
                        timeline_item("Changes requested")
                            .description("Mar 5, 11:02")
                            .indicator(ico("close"))
                            .palette(Palette::Red)
                            .body(para("Offset drifts 20 ms late after the bridge.")),
                    )
                    .item(timeline_item("Ranked").description("Mar 9").indicator(ico("star")).palette(Palette::Yellow))
            }),
        ),
    )
}

pub fn page() -> Node {
    page_body(
        (
            buttons_card(),
            inputs_card(),
            choices_card(),
            slider_card(),
            progress_card(),
            badges_card(),
            tabs_card(),
            popups_card(),
            disclosure_card(),
            alerts_card(),
            toasts_card(),
            people_card(),
            data_card(),
            dialog_card(),
            checklist(
                PAGE,
                &[
                    "Buttons react to hover and press in both modes",
                    "Loading buttons keep their width and ignore presses",
                    "Select all turns indeterminate with some items checked",
                    "Sliders follow drags, track presses, and arrow keys",
                    "Bars and rings glide to the slider value",
                    "Removing a tag slides the others into place",
                    "Tab indicators slide on click and arrow keys",
                    "Tooltips and menus stay inside the window",
                    "Accordion panels ease open and closed; one at a time unless multiple",
                    "Select, number input steppers, and Up/Down keys change the summary",
                    "Popovers toggle on their button and close on an outside press or Escape",
                    "The drawer slides in from each edge and closes on the backdrop",
                    "The dismissed alert fades out and returns",
                    "Toasts slide in from their side (corners) or edge (centers) after the stack makes room, and leave before it closes the gap",
                    "Three at once slide in one after another without overlapping; Long text makes room for its height",
                    "Close while entering turns back from where it is drawn; Close all empties every stack",
                    "Pill cards are capsules as wide as their text; the countdown bar follows the capsule's bottom curve",
                    "The countdown bar shrinks over the duration; the custom card closes on a tap",
                    "The sticky toast stays until Close sticky; toasts stay put while the window resizes",
                    "Slow close lingers a second; Stays open keeps its menu open after a pick",
                    "The charts draw in on mount and on Draw again; their tooltips follow the pointer",
                    "Timeline indicators change with the variant; the last item has no connector",
                    "The dialog keeps focus and closes on Escape, back, and backdrop",
                    "Controls fit at every zoom level and on a phone",
                ],
            ),
        ),
    )
}
