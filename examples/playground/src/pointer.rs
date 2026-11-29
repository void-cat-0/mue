use super::controls::*;
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::gesture::{Gesture, GesturePhase},
    input::pointer::{ClaimToken, PointerAction, PointerEvent, PointerId, PointerType},
    math::{Rect, Vector},
    node::{BuildNode, NodeContext, add_gesture, flexbox::use_container, use_rect},
    style::{Size, Style, Styleable, StyleableExt, Transform, TransformOp},
};
use std::rc::Rc;

const PAGE: &str = "Pointer & gestures";

type Touches = Rc<[(PointerId, Vector, PointerType)]>;

/// A surface that claims every pointer pressed on it and publishes their
/// positions, so the page does not scroll while fingers are down.
struct TouchPad {
    touches: Signal<Touches>,
    peak: Signal<usize>,
    style: Style,
}

impl Styleable for TouchPad {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for TouchPad {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self {
            touches,
            peak,
            style,
        } = self;
        ctx.push_style(style);
        ctx.finish(Style::new(), move |style| {
            use_container(style);
            let rect = use_rect();
            add_gesture(TouchTracker {
                rect,
                touches,
                peak,
            });
        })
    }
}

struct TouchTracker {
    rect: ReadSignal<Rect>,
    touches: Signal<Touches>,
    peak: Signal<usize>,
}

impl TouchTracker {
    fn set(&self, id: PointerId, position: Option<(Vector, PointerType)>) {
        let origin = self.rect.get_untracked();
        let mut list = self.touches.get_clone_untracked().to_vec();
        match position {
            Some((position, kind)) => {
                let local = position - Vector::new(origin.x, origin.y);
                match list.iter_mut().find(|entry| entry.0 == id) {
                    Some(entry) => entry.1 = local,
                    None => list.push((id, local, kind)),
                }
            }
            None => list.retain(|entry| entry.0 != id),
        }
        if list.len() > self.peak.get_untracked() {
            self.peak.set(list.len());
        }
        self.touches.set(list.into());
    }
}

impl Gesture for TouchTracker {
    fn on_event(&mut self, event: &PointerEvent, token: &ClaimToken) {
        match event.action() {
            PointerAction::Down => {
                if token.claim() {
                    self.set(
                        event.pointer_id(),
                        Some((event.position(), event.pointer_type())),
                    );
                }
            }
            PointerAction::Move => {
                if self
                    .touches
                    .get_clone_untracked()
                    .iter()
                    .any(|entry| entry.0 == event.pointer_id())
                {
                    self.set(
                        event.pointer_id(),
                        Some((event.position(), event.pointer_type())),
                    );
                }
            }
            PointerAction::Up | PointerAction::Cancel => self.set(event.pointer_id(), None),
        }
    }

    fn on_rejected(&mut self, pointer_id: PointerId) {
        self.set(pointer_id, None);
    }
}

fn touch_card() -> Node {
    let touches: Signal<Touches> = signal(Rc::from(Vec::new()));
    let peak = signal(0usize);
    let dots = map_keyed(
        touches.map(|list| {
            list.iter()
                .map(|entry| entry.0)
                .collect::<Rc<[PointerId]>>()
        }),
        |id| *id,
        move |id| {
            let id = *id;
            let position = touches.map(move |list| {
                list.iter()
                    .find(|entry| entry.0 == id)
                    .map_or(Vector::ZERO, |entry| entry.1)
            });
            let index =
                touches.map(move |list| list.iter().position(|entry| entry.0 == id).unwrap_or(0));
            center()
                .absolute()
                .inset_left(position.map(|p| Size::Px(p.x - 28.)))
                .inset_top(position.map(|p| Size::Px(p.y - 28.)))
                .style(mue_macroquad::style! {
                    width: 56px; height: 56px;
                    border-radius: 28px;
                    background: {index.map(|i| mue_macroquad::paint::shader::Brush::Solid(if i % 2 == 0 { BLUE } else { CORAL }))};
                })
                .children(text(index.map(|i| Rc::<str>::from(format!("{}", i + 1)))).style(
                    mue_macroquad::style! { font-size: 18px; line-height: 24px; color: #131720; },
                ))
        },
    );
    let readout = computed(move |_| {
        let list = touches.get_clone();
        let mut lines = vec![format!("{} active · peak {}", list.len(), peak.get())];
        for (index, (_, position, kind)) in list.iter().enumerate() {
            lines.push(format!(
                "#{} {:?} at {:.0}, {:.0}",
                index + 1,
                kind,
                position.x,
                position.y
            ));
        }
        Rc::<str>::from(lines.join("\n"))
    });
    card(
        "Multi-touch",
        (
            TouchPad {
                touches,
                peak,
                style: Style::new(),
            }
            .style(mue_macroquad::style! {
                position: relative;
                width: 100%;
                height: {u(260.)};
                border-radius: {mue_components::system::radius::MD};
                background: {raised()};
                overflow: hidden;
                align-items: center;
                justify-content: center;
            })
            .children((
                text("Touch with several fingers")
                    .style(mue_macroquad::style! {
                        font-size: {f(13.)}; line-height: {u(19.)};
                        color: {muted()};
                    })
                    .show_if(touches.map(|list| list.is_empty())),
                dots,
            )),
            mono(readout),
            row((button("Reset peak")
                .on_activate(move || peak.set(touches.get_clone_untracked().len())),)),
        ),
    )
}

fn press_card() -> Node {
    let taps = signal(0u32);
    let holds = signal(0u32);
    let pressed = signal(false);
    let child = signal(0u32);
    card(
        "Tap, long press, hover, and press state",
        link_overlay()
            .style(mue_macroquad::style! {
                width: 100%; min-width: 0px;
                padding: {(u(16.),)};
                gap: {u(6.)};
                border-radius: {mue_components::system::radius::MD};
                background: {raised()};
            })
            .use_pressed(pressed)
            .on_activate(move || {
                taps.update(|n| *n += 1);
                log_event("panel tap");
            })
            .on_long_press(move |_| {
                holds.update(|n| *n += 1);
                log_event("panel long press");
            })
            .with_hovered(move |view, hover| {
                view.style(mue_macroquad::style! {
                    border-width: 2px;
                    border-color: {hover.map(|on| mue_macroquad::paint::shader::Brush::Solid(if on { BLUE } else { mue_macroquad::paint::color::Color::TRANSPARENT }))};
                })
                .children((
                    mono(computed(move |_| {
                        Rc::<str>::from(format!(
                            "taps {} · long presses {} · pressed {} · hovered {}",
                            taps.get(),
                            holds.get(),
                            pressed.get(),
                            hover.get()
                        ))
                    })),
                    link(child.map(|n| Rc::<str>::from(format!("Nested link ({n}×)"))))
                        .style(mue_macroquad::style! { font-size: {f(14.)}; line-height: {u(20.)}; })
                        .on_activate(move || {
                            child.update(|n| *n += 1);
                            log_event("nested link tap");
                        }),
                ))
            }),
    )
}

fn gestures_card() -> Node {
    let swipe = signal(String::from("–"));
    let pinch = signal(1f32);
    let rotate = signal(0f32);
    let pan = signal(Vector::ZERO);
    let pad = |label: &'static str| {
        center()
            .style(mue_macroquad::style! {
                flex: 1;
                min-width: {u(150.)};
                height: {u(120.)};
                border-radius: {mue_components::system::radius::MD};
                background: {raised()};
            })
            .children(text(label).style(mue_macroquad::style! {
                font-size: {f(15.)}; line-height: {u(22.)};
                color: {muted()};
            }))
    };
    card(
        "Recognizers",
        (
            row((
                pad("Swipe").on_swipe(move |event| {
                    swipe.set(format!("{:?}", event.direction));
                    log_event(format!("swipe {:?}", event.direction));
                }),
                pad("Pan").on_pan(move |event| pan.set(event.translation)),
                pad("Pinch").on_pinch(move |event| pinch.set(event.scale)),
                pad("Rotate").on_rotate(move |event| rotate.set(event.rotation)),
            )),
            mono(computed(move |_| {
                let pan = pan.get();
                Rc::<str>::from(format!(
                    "swipe {} · pan {:.0}, {:.0} · pinch {:.2}× · rotate {:.0}°",
                    swipe.get_clone(),
                    pan.x,
                    pan.y,
                    pinch.get(),
                    rotate.get().to_degrees()
                ))
            })),
        ),
    )
}

fn map_card() -> Node {
    let deer = super::assets::background_texture(include_bytes!("../../../deer.png"));
    let offset = signal(Vector::ZERO);
    let scale = signal(1f32);
    let rotation = signal(0f32);
    let start_scale = signal(1f32);
    let start_rotation = signal(0f32);
    let transform = computed(move |_| {
        let offset = offset.get();
        let scale = scale.get();
        Transform(vec![
            TransformOp::Translate(Size::Px(offset.x), Size::Px(offset.y)),
            TransformOp::Rotate(rotation.get()),
            TransformOp::Scale(scale, scale),
        ])
    });
    card(
        "Map-style transform",
        (
            scroll_area()
                .style(mue_macroquad::style! {
                    width: 100%;
                    height: {u(300.)};
                    border-radius: {mue_components::system::radius::MD};
                    background: {raised()};
                })
                .options(ScrollOptions {
                    touch: false,
                    wheel: false,
                    scrollbars: false,
                    chain: false,
                    ..Default::default()
                })
                .content_style(mue_macroquad::style! {
                    width: 100%; height: 100%;
                    align-items: center; justify-content: center;
                })
                .on_transform(move |event| {
                    if event.phase == GesturePhase::Start {
                        start_scale.set(scale.get_untracked());
                        start_rotation.set(rotation.get_untracked());
                    }
                    if matches!(
                        event.phase,
                        GesturePhase::Start | GesturePhase::Update | GesturePhase::End
                    ) {
                        scale.set((start_scale.get_untracked() * event.scale).clamp(0.5, 4.));
                        rotation.set(start_rotation.get_untracked() + event.rotation);
                        if event.phase != GesturePhase::Start {
                            offset.update(|value| *value += event.translation_delta);
                        }
                    }
                })
                .children(
                    image(deer)
                        .object_contain()
                        .style(mue_macroquad::style! { width: 70%; height: 70%; flex: none; })
                        .transform_list(transform),
                ),
            row((
                button("Reset view").on_activate(move || {
                    offset.set(Vector::ZERO);
                    scale.set(1.);
                    rotation.set(0.);
                }),
                mono(computed(move |_| {
                    Rc::<str>::from(format!(
                        "{:.2}× · {:.0}°",
                        scale.get(),
                        rotation.get().to_degrees()
                    ))
                })),
            )),
        ),
    )
}

/// Cursors, wheel events, enlarged hit areas, stacking, and transform
/// origins.
fn cursor_card() -> Node {
    use mue_macroquad::input::cursor::Cursor;
    use mue_macroquad::style::TransformOrigin;
    let cursors = [
        ("Default", Cursor::Default),
        ("Pointer", Cursor::Pointer),
        ("Text", Cursor::Text),
        ("Crosshair", Cursor::Crosshair),
        ("Move", Cursor::Move),
        ("Not allowed", Cursor::NotAllowed),
        ("Wait", Cursor::Wait),
        ("Help", Cursor::Help),
        ("EW resize", Cursor::EwResize),
        ("NS resize", Cursor::NsResize),
        ("NESW resize", Cursor::NeswResize),
        ("NWSE resize", Cursor::NwseResize),
    ];
    let tiles = cursors
        .into_iter()
        .map(|(label, cursor)| {
            surface()
                .style(mue_macroquad::style! { padding: {(u(10.), u(8.))}; align-items: center; })
                .cursor(cursor)
                .children(text(label).style(mue_macroquad::style! { font-size: {f(12.)}; color: {muted()}; }))
        })
        .collect::<Vec<_>>();
    // Wheel: the box takes vertical scrolling for itself, the rest goes on.
    let wheel = signal(Vector::ZERO);
    let wheel_box = surface()
        .style(mue_macroquad::style! { width: 100%; height: {u(70.)}; justify-content: center; align-items: center; })
        .on_wheel_event(move |event| {
            wheel.update(|total| *total += event.delta);
            event.consume_delta(Vector::new(0., event.delta.y));
        })
        .children(mono(wheel.map(|total| {
            Rc::<str>::from(format!("wheel here: x {:.0} y {:.0} (vertical is consumed)", total.x, total.y))
        })));
    // A 10-pixel dot with a 16-pixel hit slop on every side.
    let taps = signal(0u32);
    let dot = flexbox()
        .style(mue_macroquad::style! {
            width: 10px; height: 10px; border-radius: 9999px; background: {accent_brush()};
        })
        .hit_slop(16.)
        .cursor(Cursor::Pointer)
        .on_tap(move |_| taps.update(|n| *n += 1));
    // Two overlapping cards; the raised one draws and hits on top.
    let front = signal(0usize);
    let layered = |index: usize, x: f32, color: mue_macroquad::paint::color::Color| {
        flexbox()
            .absolute()
            .style(mue_macroquad::style! {
                top: {u(x * 0.4)}; left: {u(x)}; width: {u(110.)}; height: {u(60.)};
                border-radius: {mue_components::system::radius::MD};
                padding: {(u(8.),)};
            })
            .background(mue_macroquad::paint::shader::Brush::Solid(color))
            .z_index(front.map(move |front| if front == index { 1 } else { 0 }))
            .on_tap(move |_| front.set(index))
            .children(text(if index == 0 { "A: tap to raise" } else { "B: tap to raise" }).style(
                mue_macroquad::style! { font-size: {f(12.)}; color: #ffffff; },
            ))
    };
    let stacked = flexbox()
        .style(mue_macroquad::style! { position: relative; width: {u(200.)}; height: {u(100.)}; })
        .children((layered(0, 0., BLUE), layered(1, 60., CORAL)));
    // Rotation around different origins on hover.
    let pivot = |label: &'static str, origin: TransformOrigin| {
        surface()
            .style(mue_macroquad::style! { width: {u(70.)}; height: {u(44.)}; justify-content: center; align-items: center; })
            .transform_origin(origin)
            .with_hovered(|view, hovered| {
                view.transform(hovered.map(|on| Transform(vec![TransformOp::Rotate(if on { 0.35 } else { 0. })])))
                    .transition(mue_macroquad::motion::transition::Transition::spring(0.4, 0.3))
            })
            .children(text(label).style(mue_macroquad::style! { font-size: {f(12.)}; color: {muted()}; }))
    };
    card(
        "Cursors, wheel, hit areas, and stacking",
        (
            hint("Hover each tile for its cursor (desktop). The tiles sit in a simple_grid."),
            simple_grid().min_child_width(Some(110.)).children(tiles),
            wheel_box,
            row((
                dot,
                mono(taps.map(|n| Rc::<str>::from(format!("tiny dot taps {n} (hit slop 16 px)")))),
            )),
            row((stacked, mono(front.map(|f| Rc::<str>::from(format!("on top: {}", if f == 0 { "A" } else { "B" })))))),
            hint("Hover to rotate around the center, the top-left corner, and the bottom edge."),
            row((
                pivot("center", TransformOrigin::default()),
                pivot("top left", TransformOrigin(Size::Percent(0.), Size::Percent(0.))),
                pivot("bottom", TransformOrigin(Size::Percent(50.), Size::Percent(100.))),
            )),
        ),
    )
}

pub fn page() -> Node {
    page_body(
        (
            touch_card(),
            press_card(),
            gestures_card(),
            map_card(),
            cursor_card(),
            card("Events", event_log()),
            checklist(
                PAGE,
                &[
                    "Each finger on the pad gets its own dot, even 5 or more",
                    "Lifting a finger removes its dot",
                    "Tap and long press count once each",
                    "The nested link does not tap the panel",
                    "Hover never sticks after a touch",
                    "Swipe reports the right direction",
                    "Pinch and rotate track two fingers",
                    "The map image pans, zooms, and rotates together",
                    "Each cursor tile shows its cursor; the wheel box counts and keeps vertical scrolling",
                    "The tiny dot is easy to hit; tapping A or B raises it above the other",
                ],
            ),
        ),
    )
}
