//! Events: Phira's list of events, and an event's page, which the server
//! writes in Phira's layout language (see [`super::uml`]) and the demo
//! draws with mue nodes placed again every frame.
use super::i18n::t;
use super::net::{self, Load};
use super::uml::{self, Doc, Item, Placed, Var};
use super::widgets::{card, fade_scroll, notice, skeleton};
use super::{Page, block, bold, dim, glyph, icons, label, now, on_art, paper, u};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    node::NodeHandle,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt, values::Display},
};
use serde::Deserialize;
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Event {
    pub id: i32,
    pub name: String,
    pub illustration: String,
    pub time_start: String,
    pub time_end: String,
    pub locked: bool,
}

mue::core::local! {
    /// The event whose page is open.
    static OPEN: Signal<Option<Rc<Event>>> = Scope::null().run(|| signal(None));
}

fn open_event() -> Signal<Option<Rc<Event>>> {
    OPEN.with(|o| *o)
}

/// Close an open event page; false when none is open.
pub fn close() -> bool {
    if open_event().get_clone_untracked().is_none() {
        return false;
    }
    open_event().set(None);
    true
}

/// Not started, ongoing, or ended, from the event's dates.
fn status(event: &Event) -> Prop<Rc<str>> {
    let today = super::data::today();
    let day = |time: &str| time.get(..10).unwrap_or("").to_string();
    if today < day(&event.time_start) {
        t("event", "btn-not-started")
    } else if today > day(&event.time_end) {
        t("event", "btn-ended")
    } else {
        t("event", "btn-ongoing")
    }
}

fn event_card(event: Rc<Event>) -> Node {
    let open = event.clone();
    let texture = net::image(&event.illustration, 800);
    on_art(move || {
        card()
            .style(style! { flex-direction: column; justify-content: flex-end; border-radius: {u(0.012)}; overflow: hidden; })
            .style(style! { padding: {(u(0.022), u(0.018))}; gap: {u(0.006)}; })
            .width(u(0.8))
            .height(u(0.45))
            .background(Brush::Solid(Color::from_rgba(40, 46, 58, 255)))
            .on_activate(move || open_event().set(Some(open.clone())))
            .children((
                keyed(texture, |texture| match texture {
                    Some(texture) => image(texture.clone())
                        .object_cover()
                        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                        .into_node(),
                    None => flexbox().into_node(),
                }),
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                    .background(mue_macroquad::paint::shader::linear_gradient(
                        (0.5, 0.3),
                        (0.5, 1.),
                        [
                            mue_macroquad::paint::shader::ColorStop::new(0., Color::new(0., 0., 0., 0.)),
                            mue_macroquad::paint::shader::ColorStop::new(1., Color::new(0., 0., 0., 0.85)),
                        ],
                    )),
                flexbox()
                    .style(style! { position: absolute; border-radius: 999px; padding: {(u(0.014), u(0.004))}; })
                    .style(style! { right: {u(0.016)}; top: {u(0.016)}; })
                    .background(dim(0.55))
                    .children(label(status(&event), 0.36)),
                bold(Rc::<str>::from(event.name.as_str()), 0.62).style(style! { text-overflow: ellipsis; }),
                label(
                    Rc::<str>::from(format!(
                        "{} – {}",
                        event.time_start.get(..10).unwrap_or(""),
                        event.time_end.get(..10).unwrap_or("")
                    )),
                    0.36,
                )
                .color(paper(0.7)),
            ))
            .into_node()
    })
}

/// The events page: Phira's events, newest first.
pub fn view() -> Node {
    let events: Signal<Load<super::data::Page<Event>>> = net::fetch("/event?page=1&pageNum=24");
    let body = keyed(events, |events| match events {
        Load::Loading => flexbox()
            .style(style! { flex-direction: row; flex-wrap: wrap; gap: {u(0.03)}; })
            .children((0..6).map(|_| skeleton(Some(0.8), 0.45)).collect::<Vec<_>>())
            .into_node(),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(page) if page.results.is_empty() => notice("star", t("common", "list-empty")),
        Load::Ready(page) => fade_scroll()
            .style(style! { position: absolute; inset: 0px; })
            .children(
                flexbox()
                    .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: {u(0.03)}; padding: {(u(0.01), u(0.01), u(0.05), u(0.01))}; })
                    .children(page.results.iter().map(|event| event_card(Rc::new(event.clone()))).collect::<Vec<_>>()),
            )
            .into_node(),
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(block(
            Page::Event,
            0,
            flexbox()
                .style(style! { position: absolute; left: {u(0.12)}; right: {u(0.06)}; top: {u(0.17)}; bottom: {u(0.0)}; })
                .children(body),
        ))
        .into_node()
}

/// One element of a page, drawn as a node that follows its frame.
fn element(
    k: usize,
    item: &Item,
    frame: ReadSignal<Rc<(Vec<Placed>, f32)>>,
    measured: Rc<RefCell<Vec<Option<[f32; 2]>>>>,
    buttons: Rc<RefCell<Vec<Var>>>,
    start: f32,
    header: f32,
) -> Option<Node> {
    let placed = frame.map(move |f| f.0.get(k).copied().unwrap_or_default());
    let shown = placed.map(|p| if p.visible { Display::Flex } else { Display::None });
    let left = placed.map(|p| u(p.rect[0]));
    let top = placed.map(move |p| u(p.rect[1] + header));
    let alpha = placed.map(|p| p.alpha);
    let box_of = || {
        flexbox()
            .style(style! { position: absolute; display: {shown}; })
            .inset_left(left)
            .inset_top(top)
            .width(placed.map(|p| u(p.rect[2].max(0.))))
            .height(placed.map(|p| u(p.rect[3].max(0.))))
            .opacity(alpha)
    };
    let color_of = |config: &uml::Config| {
        let [r, g, b, a] = uml::str_of(config, "c").map_or([1., 1., 1., 1.], uml::color);
        Brush::Solid(Color::new(r, g, b, a))
    };
    Some(match item {
        Item::Text(config, text) => {
            let handle = NodeHandle::new();
            let first = placed.get_untracked();
            let size = if first.size > 0. { first.size } else { 1. };
            let multiline = uml::bool_of(config, "ml").unwrap_or(false);
            let mut words = label(text.clone(), size).color(color_of(config));
            if multiline {
                words = words.text_wrap(true);
            }
            if let Some(width) = first.max_width {
                words = words.width(u(width.max(0.)));
            }
            // Its size, in units, for the next frame's rectangle.
            let rect = computed(move |_| handle.rect());
            watch(rect, move |rect| {
                if let Some(r) = rect.get_clone() {
                    let unit = super::unit_px(mue_macroquad::app::viewport::use_viewport().get_untracked()).max(1.);
                    let mut measured = measured.borrow_mut();
                    if measured.len() <= k {
                        measured.resize(k + 1, None);
                    }
                    measured[k] = Some([r.w / unit, r.h / unit]);
                }
            });
            flexbox()
                .node_handle(handle)
                .style(style! { position: absolute; display: {shown}; pointer-events: none; })
                .inset_left(left)
                .inset_top(top)
                .opacity(alpha)
                .children(words)
                .into_node()
        }
        Item::Image(config) => {
            let url = uml::str_of(config, "url").unwrap_or("").to_string();
            let fit = uml::str_of(config, "t").unwrap_or("cropCenter").to_string();
            let texture = net::image(&url, 1600);
            let tint = color_of(config);
            box_of()
                .style(style! { pointer-events: none; })
                .children(keyed(texture, move |texture| match texture {
                    Some(texture) => {
                        let picture = image(texture.clone()).color(tint.clone()).style(style! { width: 100%; height: 100%; });
                        match fit.as_str() {
                            "fit" => picture.object_fill(),
                            "inside" => picture.object_contain(),
                            _ => picture.object_cover(),
                        }
                        .into_node()
                    }
                    None => flexbox().into_node(),
                }))
                .into_node()
        }
        Item::Rect(config) => {
            let radius = uml::expr_of(config, "rad")
                .and_then(|e| uml::eval(&e, &uml::Vars::new()).ok())
                .and_then(|v| if let Var::Num(n) = v { Some(n) } else { None })
                .unwrap_or(0.);
            box_of()
                .style(style! { pointer-events: none; border-radius: {u(radius)}; })
                .background(color_of(config))
                .into_node()
        }
        Item::Button(config) => {
            let action = uml::str_of(config, "action").map(str::to_string);
            box_of()
                .on_activate(move || {
                    let mut buttons = buttons.borrow_mut();
                    if buttons.len() <= k {
                        buttons.resize(k + 1, Var::Button { last: -1., count: 0., touching: 0. });
                    }
                    if let Var::Button { last, count, .. } = &mut buttons[k] {
                        *last = now() - start;
                        *count += 1.;
                    }
                    match action.as_deref() {
                        Some("exit") => {
                            close();
                        }
                        Some(other) => super::note(format!("{other} · {}", super::i18n::now("demo", "not-sent"))),
                        None => {}
                    }
                })
                .into_node()
        }
        Item::Collection(config) => {
            let cid = uml::expr_of(config, "cid")
                .and_then(|e| uml::eval(&e, &uml::Vars::new()).ok())
                .and_then(|v| if let Var::Num(n) = v { Some(n as i32) } else { None })
                .unwrap_or(0);
            box_of()
                .style(style! { align-items: center; justify-content: center; border-radius: {u(0.012)}; flex-direction: column; })
                .style(style! { gap: {u(0.01)}; })
                .background(dim(0.5))
                .outline(Size::Px(1.), paper(0.12), Size::Px(-1.))
                .children((
                    glyph(&icons().respack, 0.06, paper(0.8)),
                    label(Rc::<str>::from(format!("Collection #{cid}")), 0.42).color(paper(0.8)),
                ))
                .into_node()
        }
        _ => return None,
    })
}

/// An event's page over everything, with its UML drawn below a first
/// screen that carries its name.
pub fn page_view() -> Node {
    let open = open_event();
    let key = open.map(|e| e.map(|e| e.id));
    flexbox()
        .style(style! { position: absolute; inset: 0px; display: {open.map(|e| if e.is_some() { Display::Flex } else { Display::None })}; })
        .children(keyed(key, move |key| {
            let Some(_) = key else { return flexbox().into_node() };
            let Some(event) = open.get_clone_untracked() else { return flexbox().into_node() };
            on_art(move || detail(event))
        }))
        .into_node()
}

fn detail(event: Rc<Event>) -> Node {
    let doc: Signal<Load<Rc<Doc>>> = signal(Load::Loading);
    net::get_text(&format!("/event/{}/uml?version=0.6.7", event.id), move |text| {
        let _ = doc.try_set(match text.and_then(|text| uml::parse(&text)) {
            Ok(parsed) => Load::Ready(Rc::new(parsed)),
            Err(error) => Load::Failed(error.into()),
        });
    });
    let start = now();
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let offset = signal(mue_macroquad::math::Vector::ZERO);
    let time = use_time();
    let background = net::image(&event.illustration, 800);
    let page = keyed(doc, move |doc| match doc {
        Load::Loading => flexbox().style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; }).children(spinner()).into_node(),
        Load::Failed(error) => notice("refresh", error.clone()),
        Load::Ready(doc) => {
            let doc = doc.clone();
            let inputs = move || {
                let v = viewport.get();
                let unit = super::unit_px(v).max(1.);
                let top = v.height / 2. / unit;
                [("t", time.get() - start), ("o", offset.get().y / unit), ("top", top), ("joined", -1.)]
            };
            let mut globals = uml::globals(&doc, &inputs());
            let measured: Rc<RefCell<Vec<Option<[f32; 2]>>>> = Rc::default();
            let buttons: Rc<RefCell<Vec<Var>>> = Rc::default();
            let frame = {
                let (doc, measured, buttons) = (doc.clone(), measured.clone(), buttons.clone());
                computed(move |_| {
                    let inputs = inputs();
                    Rc::new(uml::frame(&doc, &mut globals, &inputs, &measured.borrow(), &buttons.borrow()))
                })
            };
            // The page's first screen is the header; the layout starts below.
            let header = viewport.get_untracked().height / super::unit_px(viewport.get_untracked()).max(1.);
            let mut nodes: Vec<Node> = doc
                .items
                .iter()
                .enumerate()
                .filter_map(|(k, item)| element(k, item, frame, measured.clone(), buttons.clone(), start, header))
                .collect();
            // The content's height, for scrolling.
            nodes.push(
                flexbox()
                    .style(style! { width: 1px; })
                    .height(frame.map(move |f| u(f.1 + header + 0.04)))
                    .into_node(),
            );
            fade_scroll()
                .offset(offset)
                .style(style! { position: absolute; inset: 0px; })
                .children(
                    flexbox()
                        .style(style! { position: relative; width: 100%; })
                        .children((
                            bold(Rc::<str>::from(event.name.as_str()), 1.5)
                                .style(style! { position: absolute; })
                                .inset_left(u(0.08))
                                .inset_top(u(header - 0.25)),
                            flexbox().style(style! { position: relative; width: 100%; }).children(nodes),
                        )),
                )
                .into_node()
        }
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; })
        .background(Brush::Solid(Color::new(0.05, 0.06, 0.09, 1.)))
        .children((
            keyed(background, |texture| match texture {
                Some(texture) => image(texture.clone()).object_cover().style(style! { position: absolute; inset: 0px; }).into_node(),
                None => flexbox().into_node(),
            }),
            flexbox().style(style! { position: absolute; inset: 0px; }).background(dim(0.55)),
            page,
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(u(0.03))
                .inset_top(u(0.04))
                .on_activate(|| {
                    close();
                })
                .children(glyph(&icons().back, 0.08, paper(1.))),
        ))
        .into_node()
}
