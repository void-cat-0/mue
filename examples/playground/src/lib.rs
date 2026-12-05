//! An interactive tour and test bench for mue on every platform.
//!
//! Each page demonstrates one area, shows live readouts of what the platform
//! reports, and ends with a checklist of what to verify by hand. The Overview
//! page summarizes the device and the checklist results; Self tests runs
//! automated checks on the device itself.
//!
//! Run with `cargo run --manifest-path examples/Cargo.toml --example playground`.
use mue_components::*;
use mue_components::system::{self, ControlSize};
mod assets;
mod components;
mod controls;
mod feedback;
mod files;
mod fonts;
mod graphics;
mod icons;
#[path = "../../shared/halftone.rs"]
mod halftone;
mod layout;
mod markup;
mod motion;
mod overlays;
mod overview;
mod perf;
mod pointer;
#[path = "../../shared/responsive.rs"]
mod responsive;
mod scenes;
mod scrolling;
mod selftest;
mod stress;
mod styles;
mod text_input;
mod theming;
mod typography;
use controls::*;
use macroquad::prelude::{clear_background, get_time, next_frame};
use mue_core::prelude::*;
use mue_macroquad::{
    App,
    font::{self, fontdb},
    motion::transition::Transition,
    node::NodeHandle,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt},
};
use std::rc::Rc;

/// Every page: its title and the section of the navigation it belongs to.
const PAGES: [(&str, &str); 19] = [
    ("Overview", "Start"),
    ("Self tests", "Start"),
    ("Components", "Components"),
    ("Layout", "Rendering"),
    ("Typography", "Rendering"),
    ("Graphics", "Rendering"),
    ("Motion", "Rendering"),
    ("Text input", "Input"),
    ("Pointer & gestures", "Input"),
    ("Scrolling", "Input"),
    ("Overlays & focus", "Input"),
    ("Feedback & directives", "Input"),
    ("Files", "Input"),
    ("Theme & media", "App"),
    ("Scenes", "App"),
    ("Style declarations", "App"),
    ("View markup", "App"),
    ("Performance", "App"),
    ("Font licenses", "App"),
];

mue::core::local! {
    static FPS: Signal<u32> = Scope::null().run(|| signal(0));
    static SELECTED: Signal<usize> = Scope::null().run(|| signal(0));
    static FROSTED: Signal<bool> = Scope::null().run(|| signal(true));
    /// Each page's scroll area, for the benchmark.
    static SCROLLERS: Vec<ScrollAreaHandle> = (0..PAGES.len()).map(|_| ScrollAreaHandle::new()).collect();
}

/// Scroll page `index` by `delta` logical pixels, or to the top with
/// `None`. Returns whether it can keep scrolling that way.
pub fn scroll_page(index: usize, delta: Option<f32>) -> bool {
    SCROLLERS.with(|scrollers| perf::scroll(&scrollers[index], delta))
}

/// Whether the header blurs the page under it. The blur renders the whole
/// window to an off-screen image every frame; turning it off makes the
/// header opaque and removes that pass.
pub fn frosted_header() -> Signal<bool> {
    FROSTED.with(|frosted| *frosted)
}

/// Frames per second, averaged over half a second.
pub fn fps() -> ReadSignal<u32> {
    FPS.with(|fps| **fps)
}

/// The Performance page's index.
pub const PERFORMANCE: usize = 17;

/// The open page's index.
/// Pick a stress scene on the Performance page (see `stress::select`).
pub fn select_stress(name: &str, size: usize) {
    stress::select(name, size);
}

pub fn current_page() -> usize {
    SELECTED.with(|selected| selected.get_untracked())
}

/// Open a page by index.
pub fn open_page(index: usize) {
    SELECTED.with(|selected| selected.set(index.min(PAGES.len() - 1)));
}

/// Space above a page's content: the header floats over it.
fn header_inset(header: ReadSignal<f32>) -> Prop<Size> {
    let compact = responsive::compact();
    computed(move |_| {
        let gap = if compact.get() { 16. } else { 24. };
        Size::Px(header.get() + gap * responsive::scale())
    })
    .into()
}

fn destination(index: usize, header: ReadSignal<f32>) -> Node {
    let title = PAGES[index].0;
    let page_header = heading(title).style(style! {
        font-size: 1.5rem;
        line-height: 2rem;
        font-weight: 600;
        color: {foreground()};
    });
    let content = match index {
        0 => overview::page(),
        1 => selftest::page(),
        2 => components::page(),
        3 => layout::page(),
        4 => typography::page(),
        5 => graphics::page(),
        6 => motion::page(),
        7 => text_input::page(),
        8 => pointer::page(),
        9 => scrolling::page(),
        10 => overlays::page(),
        11 => feedback::page(),
        12 => files::page(),
        13 => theming::page(),
        14 => scenes::page(),
        15 => styles::page(),
        16 => markup::page(),
        17 => perf::page(),
        _ => fonts::licenses(),
    };
    let compact = responsive::compact();
    let side = computed(move |_| Size::Px(responsive::scale() * if compact.get() { 16. } else { 24. }));
    scroll_area()
        .handle(SCROLLERS.with(|scrollers| scrollers[index].clone()))
        .style(style! { width: 100%; height: 100%; })
        .options(ScrollOptions {
            touch: true,
            ..Default::default()
        })
        // The page scrolls under the header; its scrollbar starts below it.
        .scrollbar_insets(header.map(|height| mue_macroquad::math::Edges { top: height, ..Default::default() }))
        .children(
            container()
                .style(style! {
                    width: 100%;
                    max-width: 60rem;
                    min-width: 0px;
                    padding-left: {side};
                    padding-right: {side};
                    padding-top: {header_inset(header)};
                    padding-bottom: 3rem;
                    gap: 1rem;
                    // Components without their own size (buttons, inputs) inherit this.
                    font-size: 0.875rem;
                })
                .children((page_header, content)),
        )
        .into_node()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn quad_main() {
    macroquad::Window::from_config(
        macroquad::window::Conf {
            window_title: "mue - playground".into(),
            high_dpi: true,
            ..Default::default()
        },
        run(),
    );
}

/// Advance the animation clock only while a page that animates from it is
/// open. Hidden pages stay mounted, and a clock ticking for them would
/// re-run their effects (and the app's layout check) on every frame.
fn advance_clock() {
    const MOTION: usize = 6;
    const STYLES: usize = 14;
    if matches!(SELECTED.with(|selected| selected.get_untracked()), MOTION | STYLES) {
        styles::update_animation_time(get_time() as f32);
    }
}

pub async fn run() {
    responsive::sync();
    // Font parsing is CPU-heavy. Build the database on a blocking thread and
    // keep a text-free loading screen until it is ready.
    let mut font_db = Some(AsyncResource::<fontdb::Database, String>::new_blocking(
        || Ok(fonts::database()),
    ));
    let mut loading_app = Some(App::new(loading_screen()));
    let mut real_app: Option<App> = None;
    let mut frames = 0;
    let mut sampled_at = get_time();
    loop {
        responsive::sync();
        advance_clock();
        clear_background(background_color().into());
        if real_app.is_none() {
            let ready = font_db.as_ref().and_then(|resource| {
                match resource.state().get_clone_untracked() {
                    AsyncState::Ready(Ok(db)) => Some(db),
                    _ => None,
                }
            });
            if let Some(db) = ready {
                font::initialize("zh-CN", db)
                    .expect("initialize bundled fonts before creating text");
                // The playground is one Scene; the Scenes page pushes others.
                // Toasts live in the App's overlay, above every Scene.
                let mut app = App::with_scene(scenes::UiScene::new(build_ui()));
                app.set_overlay(themed_root(|| {
                    stack()
                        .style(style! { width: 100%; height: 100%; gap: 0px; })
                        .children((toaster(), perf::hud()))
                        .into_node()
                }));
                if std::env::var_os("MUE_BENCH").is_some() {
                    perf::start_bench(true);
                }
                // `MUE_STRESS=Rows,3` opens the Performance page with that
                // stress scene and size (0 small to 3 huge) mounted.
                if let Ok(stress) = std::env::var("MUE_STRESS")
                    && let Some((name, size)) = stress.split_once(',')
                {
                    select_stress(name, size.trim().parse().unwrap_or(0));
                    open_page(PAGES.iter().position(|(title, _)| *title == "Performance").unwrap_or(0));
                }
                real_app = Some(app);
                loading_app = None;
                font_db = None;
            }
        }
        if let Some(app) = real_app.as_mut() {
            app.frame();
            perf::after_draw();
        } else if let Some(app) = loading_app.as_mut() {
            app.frame();
        }
        next_frame().await;
        if real_app.is_some() {
            perf::tick();
        }
        frames += 1;
        let now = get_time();
        let elapsed = now - sampled_at;
        if elapsed >= 0.5 {
            FPS.with(|fps| fps.set((frames as f64 / elapsed).round() as u32));
            frames = 0;
            sampled_at = now;
        }
    }
}

/// One navigation entry. The selection is drawn by [`nav_list`]
/// underneath; the entry itself only tints while hovered.
fn nav_item(index: usize, selected: Signal<usize>, handle: NodeHandle, compact: bool) -> Node {
    let active = selected.map(move |page| page == index);
    let ink = foreground();
    let (_, selected_ink) = nav_selected();
    let label = computed(move |_| {
        if active.get() {
            selected_ink.get_clone()
        } else {
            ink.get_clone()
        }
    });
    link_overlay()
        .node_handle(handle)
        .style(style! {
            flex: none;
            padding: {(system::space(3.), system::space(1.5))};
            min-height: 2rem;
            border-radius: {system::radius::MD};
            align-items: center;
            flex-direction: row;
            transition: 150ms ease-out;
        })
        .style(if compact {
            style! {}
        } else {
            style! { width: 100%; }
        })
        .with_hovered(move |view, hovered| {
            let tint = hover_tint();
            view.style(style! {
                background: {computed(move |_| {
                    if hovered.get() && !active.get() {
                        tint.get_clone()
                    } else {
                        Brush::Solid(Color::TRANSPARENT)
                    }
                })};
            })
        })
        .on_activate(move || selected.set(index))
        .children(text(PAGES[index].0).style(style! {
            font-size: 0.875rem;
            line-height: 1.25rem;
            font-weight: {active.select(cosmic_text::Weight::SEMIBOLD, cosmic_text::Weight::NORMAL)};
            color: {label};
            text-wrap: {false};
        }))
        .into_node()
}

/// The navigation entries over a selection that slides to the selected
/// entry: a tinted pill with a bar on its left in the sidebar, an underline
/// in the tab strip. Vertical lists group the entries under their section
/// names.
fn nav_list(selected: Signal<usize>, horizontal: bool) -> (Node, Rc<Vec<NodeHandle>>) {
    let list = NodeHandle::new();
    let handles: Rc<Vec<NodeHandle>> = Rc::new((0..PAGES.len()).map(|_| NodeHandle::new()).collect());
    // The selected entry's box relative to the list (tracked, so the
    // selection follows every layout change).
    let geometry = {
        let handles = handles.clone();
        computed(move |_| {
            let own = list.get()?.rect()?.get();
            let entry = handles.get(selected.get())?.get()?.rect()?.get();
            (entry.w > 0.).then_some((entry.x - own.x, entry.y - own.y, entry.w, entry.h))
        })
    };
    let part = move |pick: fn((f32, f32, f32, f32)) -> f32| {
        geometry.map(move |geometry| Size::Px(geometry.map_or(0., pick)))
    };
    // Slide only once the selection has been placed, so it does not fly in.
    let ready = signal(false);
    let (fill, _) = nav_selected();
    let mark = flexbox()
        .absolute()
        .background(accent_brush())
        .style(if horizontal {
            style! {
                left: 0.75rem; right: 0.75rem; bottom: 0px;
                height: 2px;
                border-radius: 1px;
            }
        } else {
            style! {
                left: 0px; top: 0.5rem; bottom: 0.5rem;
                width: 3px;
                border-radius: 2px;
            }
        });
    let indicator = flexbox()
        .absolute()
        .inset_left(part(|g| g.0))
        .inset_top(part(|g| g.1))
        .width(part(|g| g.2))
        .height(part(|g| g.3))
        .opacity(ready.map(|ready| if ready { 1. } else { 0. }))
        .transition(ready.map(|ready| if ready { QUICK } else { Transition::Instant }))
        .on_update(move |_| {
            if !ready.get_untracked() && geometry.get_untracked().is_some() {
                ready.set(true);
            }
        })
        .style(if horizontal {
            style! {}
        } else {
            style! {
                border-radius: {system::radius::MD};
                background: {fill};
            }
        })
        .children(mark);
    let mut children: Vec<Node> = vec![indicator.into_node()];
    let mut section = "";
    for (index, (_, group)) in PAGES.iter().enumerate() {
        if !horizontal && *group != section {
            section = group;
            // A section of one page needs no heading of the same name.
            if *group == PAGES[index].0 {
                children.push(flexbox().style(style! { height: 0.875rem; }).into_node());
                children.push(nav_item(index, selected, handles[index], horizontal));
                continue;
            }
            children.push(
                text(*group)
                    .style(style! {
                        padding: {(system::space(3.), system::space(1.))};
                        margin-top: {u(if index == 0 { 0. } else { 14. })};
                        font-size: 0.75rem;
                        line-height: 1rem;
                        font-weight: 600;
                        color: {muted()};
                    })
                    .into_node(),
            );
        }
        children.push(nav_item(index, selected, handles[index], horizontal));
    }
    let node = flexbox()
        .node_handle(list)
        .style(style! {
            position: relative;
            gap: 0.0625rem;
        })
        .style(if horizontal {
            style! { height: 100%; flex-direction: row; align-items: center; }
        } else {
            style! { width: 100%; flex-direction: column; }
        })
        .children(children)
        .into_node();
    (node, handles)
}

/// The sidebar for wide windows, grouped by section.
fn sidebar(selected: Signal<usize>, header: ReadSignal<f32>) -> Node {
    let (list, _) = nav_list(selected, false);
    scroll_area()
        .style(style! {
            width: 13.75rem;
            height: 100%;
            flex: none;
            background: {chrome()};
            border-right-width: 1px;
            border-color: {border()};
        })
        .content_style(style! {
            padding: {(system::space(3.), system::space(3.))};
            padding-top: {computed(move |_| Size::Px(header.get() + 12. * responsive::scale()))};
        })
        .children(list)
        .into_node()
}

/// Horizontally scrolling navigation for narrow windows; it keeps the
/// selected entry in view.
fn tab_strip(selected: Signal<usize>) -> Node {
    let (list, handles) = nav_list(selected, true);
    let strip = ScrollAreaHandle::new();
    {
        let strip = strip.clone();
        watch(*selected, move |selected| {
            if let Some(rect) = handles.get(selected.get()).and_then(|handle| handle.rect()) {
                strip.scroll_into_view(rect, true);
            }
        });
    }
    scroll_area()
        .axis(ScrollAxis::Horizontal)
        .handle(strip)
        .style(style! {
            width: 100%;
            height: 2.75rem;
            flex: none;
        })
        .options(ScrollOptions {
            scrollbars: false,
            axis: ScrollAxis::Horizontal,
            // Tabs cut off at an edge fade out instead of ending mid-letter.
            fade_edges: 32.,
            ..Default::default()
        })
        .content_style(style! {
            height: 100%;
            padding: {(system::space(2.), u(0.))};
            align-items: stretch;
        })
        .children(list)
        .into_node()
}

/// The app's mark: a small tile in the text color.
fn logo() -> Node {
    center()
        .style(style! {
            flex: none;
            width: 1.5rem; height: 1.5rem;
            border-radius: {system::radius::MD};
            background: {foreground()};
        })
        .children(text("m").style(style! {
            font-size: 0.875rem; line-height: 1.125rem;
            font-weight: 700;
            color: {background()};
        }))
        .into_node()
}

fn top_bar(selected: Signal<usize>, compact: ReadSignal<bool>) -> Node {
    let zoom = responsive::zoom();
    let color = use_color_mode();
    let wide = compact.map(|compact| !compact);
    // The switch and the color mode follow each other.
    let dark = signal(color.scheme.get_untracked() == ColorScheme::Dark);
    watch(color.scheme, move |scheme| {
        let on = scheme.get() == ColorScheme::Dark;
        if dark.get_untracked() != on {
            dark.set(on);
        }
    });
    hstack()
        .style(style! {
            width: 100%;
            flex: none;
            min-height: 3.25rem;
            padding: {(system::space(4.), system::space(2.))};
            gap: {system::space(2.)};
            align-items: center;
        })
        .children((
            logo(),
            hstack()
                .style(style! { flex: none; gap: 0.375rem; align-items: baseline; })
                .children((
                    text("mue").style(style! {
                        font-size: 0.9375rem;
                        line-height: 1.25rem;
                        font-weight: 600;
                        color: {foreground()};
                    }),
                    text("playground")
                        .style(style! {
                            font-size: 0.9375rem;
                            line-height: 1.25rem;
                            color: {muted()};
                        })
                        .show_if(wide),
                )),
            flexbox().style(style! { flex: 1; min-width: 0px; }),
            // Tapping the readout toggles the frame-cost HUD.
            text(rstr!("{} fps", fps()))
                .style(style! {
                    flex: none;
                    font-size: 0.75rem; line-height: 1rem;
                    font-family: monospace;
                    color: {muted()};
                    text-wrap: {false};
                    min-hit-size: 44px;
                    cursor: pointer;
                })
                .on_activate(|| perf::hud_visible().update(|on| *on = !*on)),
            // Narrow windows navigate with the tabs and back.
            hstack()
                .style(style! { flex: none; gap: 0.125rem; align-items: center; })
                .children((
                    tooltip(
                        "Previous page",
                        icon_button(icons::ico("chevron-left"))
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_activate(move || selected.update(|index| *index = index.saturating_sub(1))),
                    ),
                    tooltip(
                        "Next page",
                        icon_button(icons::ico("chevron-right"))
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_activate(move || {
                                selected.update(|index| *index = (*index + 1).min(PAGES.len() - 1))
                            }),
                    ),
                ))
                .show_if(wide),
            tooltip(
                "Zoom",
                button(zoom.map(|zoom| Rc::<str>::from(format!("{:.0}%", zoom * 100.))))
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_activate(responsive::cycle_zoom),
            ),
            switch()
                .checked(dark)
                .label("Dark")
                .size(ControlSize::Sm)
                .on_change(move |on: &bool| {
                    color.mode.set(if *on { ColorMode::Dark } else { ColorMode::Light })
                }),
        ))
        .into_node()
}

/// Builds a view when it is converted into a node, not when it is created.
struct Deferred<F>(F);

impl<F: FnOnce() -> Node> IntoNode for Deferred<F> {
    fn into_node(self) -> Node {
        (self.0)()
    }
}

/// A Scene root with the playground's theme, text color, and `rem` base.
///
/// A layer host makes each of its children a `rem` root, and its layer
/// surfaces have the default font size, so a teleported overlay there would
/// reset the `rem` base. Each root therefore brings its own layer host,
/// below the node that sets the root font size, and builds `view` inside it
/// (`Deferred`), so teleports find that host.
pub fn themed_root(view: impl FnOnce() -> Node + 'static) -> Node {
    mue_macroquad::inherit::provide_foreground(foreground(), || {
        Theme::install(&theme());
        flexbox()
            .style(style! {
                width: 100%; height: 100%;
                font-size: {responsive::root_font()};
            })
            .children(layer_host(Deferred(view)))
            .into_node()
    })
    .into_node()
}

/// The whole playground UI, as the root of its Scene.
fn build_ui() -> Node {
    icons::register();
    // The app follows use_color_mode (light, dark, or the system scheme).
    let color = use_color_mode();
    watch(color.scheme, |scheme| set_dark(scheme.get() == ColorScheme::Dark));
    themed_root(app_shell)
}

/// The navigation chrome around the pages: a translucent header (top bar,
/// plus tabs on narrow windows) that the pages scroll under, and a sidebar
/// on wide windows.
fn app_shell() -> Node {
    let selected = SELECTED.with(|selected| *selected);
    // Tabs replace the sidebar when it would leave the page less than
    // 540 design units (narrow phones, or a high zoom setting).
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let zoom = responsive::zoom();
    let compact = computed(move |_| {
        let viewport = viewport.get();
        viewport.width / zoom.get() < 760.
    });
    let header = NodeHandle::new();
    let header_height = computed(move |_| {
        header
            .get()
            .and_then(|node| node.rect())
            .map_or(0., |rect| rect.get().h)
    });
    let page_view = pages(
        selected,
        (0..PAGES.len()).map(|index| destination(index, header_height)),
    )
    .page_transition(PagesTransition::Slide)
    .transition_curve(Transition::ease_out(0.2))
    .into_node();
    // Back steps to the previous page before the app closes.
    mue_macroquad::input::back::use_back_handler(selected.map(|index| index > 0), move || {
        selected.update(|index| *index = index.saturating_sub(1))
    });
    stack()
        .style(style! {
            position: relative;
            width: 100%; height: 100%;
            gap: 0px;
            background: {background()};
        })
        .children((
            hstack()
                .style(style! {
                    width: 100%;
                    height: 100%;
                    min-width: 0px;
                    min-height: 0px;
                    gap: 0px;
                    align-items: stretch;
                })
                .children((
                    sidebar(selected, header_height).show_if(compact.map(|compact| !compact)),
                    flexbox()
                        .style(style! {
                            flex: 1;
                            min-width: 0px;
                            min-height: 0px;
                            height: 100%;
                        })
                        .children(page_view),
                )),
            stack()
                .node_handle(header)
                .style(style! {
                    position: absolute;
                    left: 0px; top: 0px;
                    width: 100%;
                    gap: 0px;
                    background: {header_fill()};
                    backdrop-filter: {frosted_header().map(|on| Size::Px(if on { 12. } else { 0. }))};
                    border-bottom-width: 1px;
                    border-color: {border()};
                })
                .children((top_bar(selected, compact), tab_strip(selected).show_if(compact))),
        ))
        .into_node()
}

/// The header's fill: translucent over the blur, opaque without it.
fn header_fill() -> Prop<Brush> {
    let frosted = frosted_header();
    let glass = header_brush();
    let solid = chrome();
    computed(move |_| {
        if frosted.get() {
            glass.get_clone()
        } else {
            solid.get_clone()
        }
    })
    .into()
}

fn loading_screen() -> Node {
    stack()
        .style(style! {
            width: 100%; height: 100%;
            background: {background()};
        })
        .into_node()
}
