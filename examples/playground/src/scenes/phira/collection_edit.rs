//! Your own collections: making one (name, description, who sees it),
//! editing it (the same, and the cover, picked from its charts), arranging
//! its charts (moved up or down, or taken out), and deleting it.
//!
//! Nothing is sent: changes stay on this device, as the rest of the demo
//! does, and each says it was not sent. Signed out, a few collections
//! stand in for yours so the tools can be tried.
use super::super::data::{self, Chart};
use super::super::i18n::{self, d};
use super::super::widgets::{caption, card, cover, fade_scroll, icon, icon_button, level_pill, primary, segmented, sheet, text_link};
use super::super::{bold, digits, ink, label, note, paper, shell};
use super::{Collection, DETAILS, Item, Summary, detail, remember};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{FontSize, Size, Styleable, StyleableExt},
};
use std::{cell::Cell, rc::Rc};

mue::core::local! {
    /// Collections made here, newest first.
    static CREATED: Signal<Rc<[i32]>> = Scope::null().run(|| signal(Rc::from([])));
    /// Collections deleted here.
    static DELETED: Signal<Rc<[i32]>> = Scope::null().run(|| signal(Rc::from([])));
    static MOCKED: Cell<bool> = const { Cell::new(false) };
    static NEXT: Cell<i32> = const { Cell::new(-200) };
    static ICONS: Cell<bool> = const { Cell::new(false) };
}

/// The stand-ins for your collections while signed out.
const MOCKS: [i32; 3] = [-101, -102, -103];

/// Forget what a previous visit made and deleted.
pub fn reset() {
    CREATED.with(|c| c.set(Rc::from([])));
    DELETED.with(|d| d.set(Rc::from([])));
    MOCKED.with(|m| m.set(false));
}

/// The icons these tools draw that the playground lacks.
pub fn register_icons() {
    if ICONS.with(|i| i.replace(true)) {
        return;
    }
    let stroke = r#"fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""#;
    for (name, body) in [
        ("lock", r#"<rect x="5" y="10.5" width="14" height="10" rx="2"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5"/>"#),
        ("trash", r#"<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 12.5h9l1-12.5M10 11v5M14 11v5"/>"#),
        ("image", r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><circle cx="9" cy="10" r="1.8"/><path d="M4 17.5l5-4.5 4 3.5 3-2.5 4 3.5"/>"#),
    ] {
        let svg = format!(r#"<svg viewBox="0 0 24 24" {stroke}>{body}</svg>"#);
        register_icon(name, SvgDocument::parse(&svg).expect("a valid icon"));
    }
}

fn iso_now() -> String {
    format!("{}T00:00:00Z", data::today())
}

/// Keep `info` with `charts` as a loaded collection.
fn put(info: Summary, charts: &[Rc<Chart>]) {
    let info = Rc::new(info);
    remember(info.clone());
    let charts: Rc<[Item]> = charts.iter().enumerate().map(|(place, chart)| Item { chart: chart.clone(), hidden: false, place }).collect();
    let loaded = super::super::net::Load::Ready(Rc::new(Collection { info: info.clone(), charts }));
    let known = DETAILS.with_borrow(|details| details.get(&info.id).copied());
    match known {
        Some(slot) => slot.set(loaded),
        None => {
            let slot = Scope::null().run(|| signal(loaded));
            DETAILS.with_borrow_mut(|details| details.insert(info.id, slot));
        }
    }
}

fn summary_of(id: i32, owner: i32, name: &str, description: &str, public: bool) -> Summary {
    Summary {
        id,
        owner,
        name: name.to_string(),
        description: (!description.trim().is_empty()).then(|| description.trim().to_string()),
        created: iso_now(),
        updated: iso_now(),
        cover: None,
        public,
        likes: 0,
        cover_chart: None,
    }
}

fn ensure_mocks() {
    if MOCKED.with(|m| m.replace(true)) {
        return;
    }
    let charts = data::local_charts();
    let pick = |from: usize, n: usize| charts.iter().cycle().skip(from).take(n.min(charts.len())).cloned().collect::<Vec<_>>();
    let mocks = [
        ("Warm-up", "Short and steady, before the hard ones", true, pick(0, 6)),
        ("Flick practice", "", true, pick(3, 4)),
        ("To clear next", "", false, pick(6, 5)),
    ];
    for (id, (name, description, public, list)) in MOCKS.into_iter().zip(mocks) {
        put(summary_of(id, 0, name, description, public), &list);
    }
}

/// Whether collection `id` was deleted here. Tracked.
pub fn is_deleted(id: i32) -> bool {
    DELETED.with(|d| d.get_clone()).contains(&id)
}

/// Whether the collection is yours: made here, or the signed-in player's.
/// Tracked.
pub fn owns(info: &Summary) -> bool {
    info.id < 0 || data::store().me.get_clone().is_some_and(|me| me.id == info.owner)
}

/// Your collections kept here: those made here, and while signed out the
/// stand-ins, as edited. Tracked.
pub fn mine(signed_in: bool) -> Rc<[Rc<Summary>]> {
    ensure_mocks();
    let created = CREATED.with(|c| c.get_clone());
    let mocks: &[i32] = if signed_in { &[] } else { &MOCKS };
    created
        .iter()
        .chain(mocks)
        .filter(|id| !is_deleted(**id))
        .filter_map(|id| detail(*id).get_clone().ready().map(|c| c.info.clone()))
        .collect()
}

/// Change collection `id` (once loaded): its summary and its charts, in
/// their order.
fn change(id: i32, f: impl FnOnce(&mut Summary, &mut Vec<Item>)) {
    let slot = detail(id);
    let super::super::net::Load::Ready(current) = slot.get_clone_untracked() else { return };
    let mut info = (*current.info).clone();
    let mut items = current.charts.to_vec();
    f(&mut info, &mut items);
    for (place, item) in items.iter_mut().enumerate() {
        item.place = place;
    }
    info.updated = iso_now();
    let info = Rc::new(info);
    remember(info.clone());
    slot.set(super::super::net::Load::Ready(Rc::new(Collection { info, charts: items.into() })));
}

fn not_sent(what: Rc<str>) {
    note(format!("{what} · {}", i18n::now("demo", "not-sent")));
}

// Parts.

/// A text field in the page's tint.
fn field(model: Signal<String>, placeholder: Prop<Rc<str>>, max: usize) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; width: 100%; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(11.), Size::Px(0.))}; })
        .height(Size::Px(42.))
        .background(ink(0.07))
        .children(
            input()
                .model(model)
                .placeholder(placeholder)
                .max_length(Some(max))
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {super::super::text_color()}; })
                .style(style! { font-size: {FontSize::Px(16.)}; }),
        )
        .into_node()
}

/// A few lines of text in the page's tint.
fn area(model: Signal<String>, placeholder: Prop<Rc<str>>, max: usize) -> Node {
    flexbox()
        .style(style! { flex-direction: column; border-radius: {Size::Px(4.)}; width: 100%; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(11.), Size::Px(9.))}; gap: {Size::Px(3.)}; })
        .background(ink(0.07))
        .children((
            textarea()
                .model(model)
                .rows(3)
                .max_length(Some(max))
                .placeholder(placeholder)
                .variant(InputVariant::Unstyled)
                .style(style! { width: 100%; color: {super::super::text_color()}; })
                .style(style! { font-size: {FontSize::Px(14.)}; }),
            label(model.map(move |t| Rc::<str>::from(format!("{} / {max}", t.chars().count()))), 14.).color(ink(0.45)).style(style! { align-self: flex-end; }),
        ))
        .into_node()
}

/// A caption over its control.
fn labeled(name: Prop<Rc<str>>, control: Node) -> Node {
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
        .gap(Size::Px(6.))
        .children((caption(name), control))
        .into_node()
}

/// Public or private.
fn visibility(public: Signal<bool>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; })
        .children(segmented(vec![(d("coll-public"), true), (d("private"), false)], public, 19.))
        .into_node()
}

/// The red pill of an action that cannot be undone.
fn danger(name: &'static str, text: Prop<Rc<str>>, run: impl Fn() + 'static) -> Node {
    let red = Color::from_rgba(0xE5, 0x48, 0x4D, 255);
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(22.), Size::Px(0.))}; })
        .height(Size::Px(48.))
        .background(Brush::Solid(red))
        .ripple_color(paper(1.))
        .on_activate(run)
        .children((icon(name, 16., paper(1.)), bold(text, 22.).color(paper(1.))))
        .into_node()
}

/// The quiet red text button that leads to a destructive action.
fn danger_link(name: &'static str, text: Prop<Rc<str>>, run: impl Fn() + 'static) -> Node {
    let red = Brush::Solid(Color::from_rgba(0xFF, 0x8A, 0x8A, 255));
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; align-self: flex-start; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(0.))}; })
        .height(Size::Px(36.))
        .background(Brush::Solid(Color::new(0.9, 0.3, 0.3, 0.14)))
        .on_activate(run)
        .children((icon(name, 15., red.clone()), label(text, 19.).color(red)))
        .into_node()
}

// Making one.

/// The sheet that makes a collection, then opens it.
pub fn create_sheet(open: Signal<bool>) -> Node {
    register_icons();
    sheet(open, 504., "plus", d("coll-new"), move || {
        let name = signal(String::new());
        let description = signal(String::new());
        let public = signal(true);
        let ready = name.map(|n| !n.trim().is_empty());
        let make = move || {
            let id = NEXT.with(|n| {
                let id = n.get();
                n.set(id - 1);
                id
            });
            let owner = data::store().me.get_clone_untracked().map_or(0, |me| me.id);
            put(summary_of(id, owner, name.get_clone_untracked().trim(), &description.get_clone_untracked(), public.get_untracked()), &[]);
            CREATED.with(|c| c.update(|list| *list = std::iter::once(id).chain(list.iter().copied()).collect()));
            open.set(false);
            not_sent(i18n::now("demo", "coll-created"));
            super::open(id);
        };
        flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(13.))
            .children((
                labeled(d("coll-name"), field(name, d("coll-name"), 40)),
                labeled(d("coll-description"), area(description, d("coll-description-hint"), 300)),
                labeled(d("coll-visibility"), visibility(public)),
                primary(d("coll-create"), ready, computed(|_| false), make),
            ))
            .into_node()
    })
}

// Editing.

/// A cover to pick: the collection's own art (`None`) or a chart's cover.
fn cover_tile(choice: Option<Rc<Chart>>, info: Rc<Summary>, picked: Signal<Option<i32>>) -> Node {
    let id = choice.as_ref().map(|c| c.id);
    let on = picked.map(move |p| p == id);
    let art = match &choice {
        Some(chart) => cover(chart, false),
        None => {
            let auto = Summary { cover_chart: None, ..(*info).clone() };
            super::art(&auto, detail(info.id))
        }
    };
    let tile = card()
        .style(style! { position: relative; overflow: hidden; width: 100%; border-radius: {Size::Px(4.)}; transition: 160ms ease-out; })
        .aspect_ratio(Some(99. / 55.))
        .outline(Size::Px(2.), on.map(|on| if on { ink(0.95) } else { ink(0.) }), Size::Px(-2.))
        .on_activate(move || picked.set(id))
        .children((
            art,
            flexbox()
                .style(style! { position: absolute; right: {Size::Px(4.)}; top: {Size::Px(4.)}; align-items: center; justify-content: center; border-radius: 999px; transition: 160ms ease-out; })
                .width(Size::Px(18.))
                .height(Size::Px(18.))
                .background(paper(1.))
                .opacity(on.map(|on| if on { 1. } else { 0. }))
                .children(icon("check", 11., Brush::Solid(Color::new(0.16, 0.17, 0.2, 1.)))),
        ));
    flexbox().style(style! { flex: 1; min-width: 0px; }).children(tile).into_node()
}

/// The covers to pick from: the collection's own art, the picked cover,
/// then the rest, found by name, composer, or charter. Two rows show at
/// first and each tap on the count below adds two more, so a collection
/// of hundreds of charts opens as quickly as one of ten.
fn cover_picker(info: Rc<Summary>, charts: Rc<[Rc<Chart>]>, picked: Signal<Option<i32>>) -> Node {
    const ROW: usize = 5;
    let query = signal(String::new());
    let rows = signal(2);
    watch(*query, move |_| rows.set(2));
    let first = picked.get_untracked();
    let found = {
        let charts = charts.clone();
        computed(move |_| {
            let query = query.get_clone();
            let chosen = |c: &&Rc<Chart>| query.is_empty() && Some(c.id) == first;
            let rest = charts.iter().filter(|c| !chosen(c) && super::super::library::finds(&query, c));
            charts.iter().filter(chosen).chain(rest).map(|c| c.id).collect::<Rc<[i32]>>()
        })
    };
    // The collection's own art takes the first place while not searching.
    let shown = computed(move |_| {
        let all = query.get_clone().is_empty();
        let found = found.get_clone();
        let room = (rows.get() * ROW).saturating_sub(all as usize).min(found.len());
        (all, Rc::<[i32]>::from(&found[..room]))
    });
    let left = computed(move |_| found.get_clone().len() - shown.get_clone().1.len());
    let grid = keyed(shown, move |(all, ids)| {
        let mut tiles = Vec::with_capacity(ids.len() + 1);
        if *all {
            tiles.push(cover_tile(None, info.clone(), picked));
        }
        tiles.extend(ids.iter().filter_map(|id| charts.iter().find(|c| c.id == *id)).map(|chart| cover_tile(Some(chart.clone()), info.clone(), picked)));
        // Rows of five equal tiles; the last row's gaps keep its tiles in
        // their columns.
        let mut tiles = tiles.into_iter();
        let rows: Vec<Node> = std::iter::from_fn(|| {
            let row: Vec<Node> = tiles.by_ref().take(ROW).collect();
            (!row.is_empty()).then(|| {
                let gaps = (row.len()..ROW).map(|_| flexbox().style(style! { flex: 1; }).into_node());
                flexbox().style(style! { flex-direction: row; width: 100%; }).gap(Size::Px(7.)).children(row.into_iter().chain(gaps).collect::<Vec<_>>()).into_node()
            })
        })
        .collect();
        flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(7.)).children(rows)
    });
    let none = computed(move |_| found.get_clone().is_empty());
    flexbox()
        .style(style! { flex-direction: column; width: 100%; })
        .gap(Size::Px(9.))
        .children((
            field(query, d("search"), 40),
            flexbox().style(style! { flex-direction: column; width: 100%; }).children(grid),
            mue_macroquad::node::when(none, || label(i18n::t("common", "list-empty"), 16.).color(ink(0.5))),
            mue_macroquad::node::when(left.map(|n| n > 0), move || {
                text_link(
                    i18n::tf("demo", "coll-more", move || {
                        let mut args = mue_i18n::FluentArgs::new();
                        args.set("count", left.get() as i64);
                        args
                    }),
                    move || rows.update(|r| *r += 2),
                )
            }),
        ))
        .into_node()
}

/// The sheet that edits collection `id`; its end leads to deleting it.
fn edit_sheet(open: Signal<bool>, delete_open: Signal<bool>, id: i32) -> Node {
    sheet(open, 560., "pencil", d("coll-edit"), move || {
        let Some(current) = detail(id).get_clone_untracked().ready().cloned() else { return flexbox().into_node() };
        let info = current.info.clone();
        let name = signal(info.name.clone());
        let description = signal(info.description.clone().unwrap_or_default());
        let public = signal(info.public);
        let picked = signal(info.cover_chart);
        let ready = name.map(|n| !n.trim().is_empty());
        let save = move || {
            change(id, |info, _| {
                info.name = name.get_clone_untracked().trim().to_string();
                let text = description.get_clone_untracked();
                info.description = (!text.trim().is_empty()).then(|| text.trim().to_string());
                info.public = public.get_untracked();
                info.cover_chart = picked.get_untracked();
            });
            open.set(false);
            not_sent(i18n::now("demo", "coll-saved"));
        };
        let charts: Rc<[Rc<Chart>]> = current.charts.iter().map(|item| item.chart.clone()).collect();
        flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(13.))
            .children((
                labeled(d("coll-name"), field(name, d("coll-name"), 40)),
                labeled(d("coll-description"), area(description, d("coll-description-hint"), 300)),
                labeled(d("coll-visibility"), visibility(public)),
                labeled(d("coll-cover"), cover_picker(info.clone(), charts, picked)),
                primary(d("save"), ready, computed(|_| false), save),
                flexbox().height(Size::Px(2.)).into_node(),
                danger_link("trash", d("coll-delete"), move || {
                    open.set(false);
                    delete_open.set(true);
                }),
            ))
            .into_node()
    })
}

/// The confirmation before collection `id` is deleted.
fn delete_sheet(open: Signal<bool>, id: i32) -> Node {
    sheet(open, 448., "trash", d("coll-delete"), move || {
        let name: Rc<str> = super::summary(id).map_or_else(|| Rc::from(""), |s| Rc::from(s.name.as_str()));
        let warn = Brush::Solid(Color::from_rgba(0xFF, 0xA0, 0xA0, 255));
        flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(13.))
            .children((
                flexbox()
                    .style(style! { flex-direction: row; align-items: flex-start; width: 100%; })
                    .gap(Size::Px(7.))
                    .children((
                        flexbox().style(style! { flex-shrink: 0; margin-top: {Size::Px(2.)}; }).children(icon("alert", 17., warn.clone())),
                        label(
                            super::super::i18n::tf("demo", "coll-delete-forever", move || {
                                let mut args = mue_i18n::FluentArgs::new();
                                args.set("name", name.to_string());
                                args
                            }),
                            19.,
                        )
                        .text_wrap(true)
                        .color(warn)
                        .style(style! { flex: 1; min-width: 0px; }),
                    )),
                danger("trash", d("coll-delete"), move || {
                    DELETED.with(|d| d.update(|list| *list = list.iter().copied().chain(std::iter::once(id)).collect()));
                    open.set(false);
                    let s = shell();
                    if s.stack.get_clone_untracked().last() == Some(&super::super::Page::Collection) {
                        s.pop();
                    }
                    not_sent(i18n::now("demo", "coll-deleted"));
                }),
            ))
            .into_node()
    })
}

/// Edit, for a collection of yours, on its banner (with its sheets).
pub fn banner_actions(info: Rc<Summary>) -> Vec<Node> {
    if !untracked(|| owns(&info)) {
        return Vec::new();
    }
    register_icons();
    let id = info.id;
    let edit_open = signal(false);
    let delete_open = signal(false);
    vec![
        icon_button("pencil", 36., move || edit_open.set(true)),
        edit_sheet(edit_open, delete_open, id),
        delete_sheet(delete_open, id),
    ]
}

// Arranging.

/// Arrange: a pill in the chart panel's toolbar, white while on.
pub fn arrange_toggle(on: Signal<bool>) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(4.)}; padding: {(Size::Px(10.), Size::Px(0.))}; })
        .height(Size::Px(28.))
        .background(on.map(|on| if on { ink(1.) } else { ink(0.07) }))
        .on_activate(move || on.toggle())
        .children((
            flexbox().children(keyed(*on, |&on| icon(if on { "check" } else { "list" }, 12., if on { super::super::on_accent() } else { ink(0.85) }))),
            label(d("coll-arrange"), 19.).color(on.map(|on| if on { super::super::on_accent() } else { ink(0.85) })),
        ))
        .into_node()
}

/// A small round button in a row; dim and inert while `enabled` is false.
fn row_button(name: &'static str, enabled: ReadSignal<bool>, run: impl Fn() + 'static) -> Node {
    card()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .width(Size::Px(31.))
        .height(Size::Px(31.))
        .background(ink(0.07))
        .opacity(enabled.map(|on| if on { 1. } else { 0.3 }))
        .pointer_events(enabled.map(|on| if on { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None }))
        .on_activate(run)
        .children(icon(name, 13., ink(0.9)))
        .into_node()
}

/// Collection `id`'s charts in its order: each moves up or down, or comes
/// out; the rest slide into their new places.
pub fn arrange_list(id: i32) -> Node {
    let collection = detail(id);
    let items = collection.map(|c| c.ready().map_or_else(|| Rc::from([]), |c| c.charts.clone()));
    let count = items.map(|i| i.len());
    let rows = transition_group(items, |item: &Item| item.chart.id, move |item| {
        let chart = item.chart.clone();
        let chart_id = chart.id;
        let place = computed(move |_| items.get_clone().iter().position(|i| i.chart.id == chart_id).unwrap_or(0));
        let shift = move |by: isize| {
            move || {
                change(id, |_, items| {
                    let Some(k) = items.iter().position(|i| i.chart.id == chart_id) else { return };
                    let to = k as isize + by;
                    if to >= 0 && (to as usize) < items.len() {
                        items.swap(k, to as usize);
                    }
                });
            }
        };
        flexbox()
            .style(style! { flex-direction: row; align-items: center; width: 100%; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
            .style(style! { gap: {Size::Px(9.)}; padding: {(Size::Px(7.), Size::Px(6.))}; })
            .children((
                digits(place.map(|k| Rc::<str>::from((k + 1).to_string())), 19.).color(ink(0.45)).width(Size::Px(22.)),
                flexbox()
                    .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(4.)}; })
                    .width(Size::Px(62.))
                    .height(Size::Px(35.))
                    .children(cover(&chart, false)),
                flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children((
                    bold(chart.name.clone(), 22.).style(style! { text-overflow: ellipsis; }),
                    flexbox().style(style! { flex-direction: row; align-items: center; }).gap(Size::Px(7.)).children((
                        level_pill(&chart, 14., true),
                        label(chart.charter.clone(), 16.).color(ink(0.55)).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }),
                    )),
                )),
                row_button("arrow-up", place.map(|k| k > 0), shift(-1)),
                row_button("arrow-down", computed(move |_| place.get() + 1 < count.get()), shift(1)),
                row_button("close", computed(|_| true), move || {
                    change(id, |_, items| items.retain(|i| i.chart.id != chart_id));
                    not_sent(i18n::now("demo", "coll-removed"));
                }),
            ))
            .into_node()
    })
    .animation(PresenceAnimation::fade().slide(-12., 0.))
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
    .move_transition(mue_macroquad::motion::transition::Transition::ease_out(0.28))
    .style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(6.), Size::Px(2.), Size::Px(17.), Size::Px(6.))}; gap: {Size::Px(2.)}; });
    fade_scroll().style(style! { position: absolute; inset: 0px; }).children(rows).into_node()
}
