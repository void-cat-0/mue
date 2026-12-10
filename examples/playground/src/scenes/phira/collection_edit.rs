//! Your own collections: making one (name, description, who sees it),
//! editing it on its own page as Studio edits a chart (Info: the same;
//! Cover: picked from its charts; Submit: Save and Delete, with Back
//! guarding unsaved changes), arranging its charts (dragged into a new
//! place, or taken out), and deleting it (after asking).
//!
//! Nothing is sent: changes stay on this device, as the rest of the demo
//! does, and each says it was not sent. Signed out, a few collections
//! stand in for yours so the tools can be tried.
use super::super::data::{self, Chart};
use super::super::i18n::{self, d};
use super::super::widgets::{caption, card, confirm_delete, cover, danger_action, fade_scroll, icon, icon_button, limited_field, primary, segmented, sheet, text_area, text_link};
use super::super::{Page, Tabs, block, bold, ink, label, note, paper, shell, tabs_view_with_header};
use super::{Collection, DETAILS, Item, Summary, detail, remember};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    paint::{color::Color, shader::Brush},
    style::{Styleable, StyleableExt, px},
};
use std::{cell::Cell, rc::Rc};

mue::core::local! {
    /// Collections made here, newest first.
    static CREATED: Signal<Rc<[i32]>> = Scope::null().run(|| signal(Rc::from([])));
    /// Collections deleted here.
    static DELETED: Signal<Rc<[i32]>> = Scope::null().run(|| signal(Rc::from([])));
    static MOCKED: Cell<bool> = const { Cell::new(false) };
    static NEXT: Cell<i32> = const { Cell::new(-200) };
    /// The collection the edit page shows, and how many times a page was
    /// opened, so opening the same one again builds the page afresh.
    static EDITING: Signal<Option<(i32, u32)>> = Scope::null().run(|| signal(None));
}

/// The stand-ins for your collections while signed out.
const MOCKS: [i32; 3] = [-101, -102, -103];

/// Forget what a previous visit made and deleted.
pub fn reset() {
    CREATED.with(|c| c.set(Rc::from([])));
    DELETED.with(|d| d.set(Rc::from([])));
    MOCKED.with(|m| m.set(false));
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
            let slot = super::super::net::cache_scope().run(|| signal(loaded));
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

/// A caption over its control.
fn labeled(name: Prop<Rc<str>>, control: Node) -> Node {
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; gap: 6px; })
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

// Making one.

/// The sheet that makes a collection, then opens it.
pub fn create_sheet(open: Signal<bool>) -> Node {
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
            .style(style! { flex-direction: column; width: 100%; gap: 13px; })
            .children((
                labeled(d("coll-name"), limited_field(name, d("coll-name"), 40)),
                labeled(d("coll-description"), text_area(description, d("coll-description-hint"), 3, Some(300))),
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
        .style(style! { position: relative; overflow: hidden; width: 100%; border-radius: 4px; transition: 160ms ease-out; })
        .aspect_ratio(Some(99. / 55.))
        .outline(px(2.), on.map(|on| if on { ink(0.95) } else { ink(0.) }), px(-2.))
        .on_activate(move || picked.set(id))
        .children((
            art,
            flexbox()
                .style(style! { position: absolute; right: 4px; top: 4px; align-items: center; justify-content: center; border-radius: 999px; transition: 160ms ease-out; width: 18px; height: 18px; })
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
                flexbox().style(style! { flex-direction: row; width: 100%; gap: 7px; }).children(row.into_iter().chain(gaps).collect::<Vec<_>>()).into_node()
            })
        })
        .collect();
        flexbox().style(style! { flex-direction: column; width: 100%; gap: 7px; }).children(rows)
    });
    let none = computed(move |_| found.get_clone().is_empty());
    flexbox()
        .style(style! { flex-direction: column; width: 100%; gap: 9px; })
        .children((
            limited_field(query, d("search"), 40),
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

/// Open the edit page for collection `id`.
fn open_edit(id: i32) {
    EDITING.with(|e| {
        let serial = e.get_clone_untracked().map_or(0, |(_, serial)| serial + 1);
        e.set(Some((id, serial)));
    });
    shell().push(Page::CollectionEdit);
}

/// Delete collection `id`, leaving its pages.
fn delete(id: i32) {
    DELETED.with(|d| d.update(|list| *list = list.iter().copied().chain(std::iter::once(id)).collect()));
    let s = shell();
    // The collection's page under the edit page goes too, so Back lands
    // where the collection was opened from.
    if s.stack.get_clone_untracked().last() == Some(&Page::CollectionEdit) {
        s.stack.update(|stack| {
            if stack.len() > 2 && stack[stack.len() - 2] == Page::Collection {
                stack.remove(stack.len() - 2);
            }
        });
    }
    if matches!(s.stack.get_clone_untracked().last(), Some(Page::Collection | Page::CollectionEdit)) {
        s.pop();
    }
    not_sent(i18n::now("demo", "coll-deleted"));
}

/// A tab's scrolling column, as Edit Chart's.
fn column(children: impl IntoChildren) -> Node {
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: 17px 34px 28px 34px; gap: 13px; }).children(children))
        .into_node()
}

/// "12 charts" for collection `id`, as it is now.
fn current_count(id: i32) -> Prop<Rc<str>> {
    let n = detail(id).get_clone_untracked().ready().map_or(0, |c| c.charts.len()) as i64;
    i18n::tf("demo", "coll-count", move || {
        let mut args = mue_i18n::FluentArgs::new();
        args.set("count", n);
        args
    })
}

/// The edit page for collection `id`.
fn page(id: i32) -> Node {
    let Some(current) = detail(id).get_clone_untracked().ready().cloned() else { return flexbox().into_node() };
    let info = current.info.clone();
    let name = signal(info.name.clone());
    let description = signal(info.description.clone().unwrap_or_default());
    let public = signal(info.public);
    let picked = signal(info.cover_chart);
    let values = move || (name.get_clone(), description.get_clone(), public.get(), picked.get());
    let saved = signal(untracked(values));
    let dirty = computed(move |_| values() != saved.get_clone());
    let tab = signal(0_usize);
    let nudged = super::super::studio::unsaved_guard(Page::CollectionEdit, dirty, tab, 2);
    let save: Rc<dyn Fn()> = Rc::new(move || {
        // A collection needs a name: back to it.
        if name.get_clone_untracked().trim().is_empty() {
            tab.set(0);
            return;
        }
        change(id, |info, _| {
            info.name = name.get_clone_untracked().trim().to_string();
            let text = description.get_clone_untracked();
            info.description = (!text.trim().is_empty()).then(|| text.trim().to_string());
            info.public = public.get_untracked();
            info.cover_chart = picked.get_untracked();
        });
        saved.set(untracked(values));
        nudged.set(0.);
        not_sent(i18n::now("demo", "coll-saved"));
    });
    let charts: Rc<[Rc<Chart>]> = current.charts.iter().map(|item| item.chart.clone()).collect();
    let delete_open = signal(false);
    tabs_view_with_header(tab, vec![d("edit-info"), d("coll-cover"), d("edit-submit")], None, Tabs::Kept, move |i| match i {
        0 => column((
            labeled(d("coll-name"), limited_field(name, d("coll-name"), 40)),
            labeled(d("coll-description"), text_area(description, d("coll-description-hint"), 5, Some(300))),
            labeled(d("coll-visibility"), visibility(public)),
        )),
        1 => column(cover_picker(info.clone(), charts.clone(), picked)),
        _ => {
            // The collection as it will show, edits and all: its cover
            // across the card, the name, how many charts, who sees it.
            let count = current_count(id);
            let preview = keyed(computed(move |_| values()), move |(name, description, public, cover_chart)| {
                let Some(current) = detail(id).get_clone_untracked().ready().cloned() else { return flexbox().into_node() };
                let shown = Summary { cover_chart: *cover_chart, ..(*current.info).clone() };
                let mut facts: Vec<Node> = vec![label(count.clone(), 17.).color(paper(0.8)).into_node()];
                if !*public {
                    facts.push(icon("lock", 13., paper(0.8)));
                }
                let mut text: Vec<Node> = vec![
                    bold(Rc::<str>::from(name.trim()), 29.).color(paper(1.)).style(style! { text-overflow: ellipsis; }).into_node(),
                    flexbox().style(style! { flex-direction: row; align-items: center; gap: 6px; }).children(facts).into_node(),
                ];
                if !description.trim().is_empty() {
                    text.insert(1, label(Rc::<str>::from(description.trim()), 17.).color(paper(0.7)).style(style! { text-overflow: ellipsis; }).into_node());
                }
                flexbox()
                    .style(style! { position: relative; overflow: hidden; flex-direction: column; justify-content: flex-end; flex-shrink: 0; border-radius: 7px; height: 150px; padding: 13px; })
                    .children((
                        flexbox().style(style! { position: absolute; inset: 0px; }).children(super::art(&shown, detail(id))),
                        flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).background(super::super::widgets::card_shade()),
                        flexbox().style(style! { position: relative; flex-direction: column; gap: 3px; }).children(text),
                    ))
                    .into_node()
            });
            let name_now: Rc<str> = info.name.as_str().into();
            // Then, as Settings' rows: keeping the edits, and deleting it.
            super::super::settings::list((
                flexbox().style(style! { flex-direction: column; flex-shrink: 0; padding: 11px 28px 13px 34px; }).children(preview),
                super::super::settings::row_with(d("edits-title"), Some(super::super::studio::save_note(dirty, nudged, d("kept-here"))), super::super::studio::save_pill(dirty, nudged, save.clone())),
                super::super::settings::row(d("coll-delete-row"), Some(d("coll-delete-note")), danger_action("trash", d("delete"), move || delete_open.set(true))),
                confirm_delete(
                    *delete_open,
                    d("coll-delete-title"),
                    i18n::tf("demo", "coll-delete-forever", move || {
                        let mut args = mue_i18n::FluentArgs::new();
                        args.set("name", name_now.to_string());
                        args
                    }),
                    move || delete_open.set(false),
                    move || {
                        delete_open.set(false);
                        delete(id);
                    },
                ),
            ))
        }
    })
}

/// The edit page, for the collection last opened in it.
pub fn edit_view() -> Node {
    let editing = EDITING.with(|e| *e);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(block(
            Page::CollectionEdit,
            0,
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
                .children(keyed(editing, |editing| match editing {
                    Some((id, _)) => page(*id),
                    None => flexbox().into_node(),
                })),
        ))
        .into_node()
}

/// Edit, for a collection of yours, on its banner: opens the edit page.
pub fn banner_actions(info: Rc<Summary>) -> Vec<Node> {
    if !untracked(|| owns(&info)) {
        return Vec::new();
    }
    let id = info.id;
    vec![icon_button("pencil", 36., move || open_edit(id))]
}

// Arranging.

/// Move the charts `ids` of collection `id` (in their order there) before
/// chart `target`, or after it. Only the order changes, so the page keeps
/// its cards and they slide into their new places.
pub fn place(id: i32, ids: &[i32], target: i32, after: bool) {
    let slot = detail(id);
    let super::super::net::Load::Ready(current) = slot.get_clone_untracked() else { return };
    let mut items = current.charts.to_vec();
    let moved: Vec<Item> = items.iter().filter(|item| ids.contains(&item.chart.id)).cloned().collect();
    items.retain(|item| !ids.contains(&item.chart.id));
    let Some(k) = items.iter().position(|item| item.chart.id == target) else { return };
    let k = if after { k + 1 } else { k };
    items.splice(k..k, moved);
    // Called on every move of a drag: only a new order moves the cards.
    if items.iter().map(|item| item.chart.id).eq(current.charts.iter().map(|item| item.chart.id)) {
        return;
    }
    for (place, item) in items.iter_mut().enumerate() {
        item.place = place;
    }
    slot.set(super::super::net::Load::Ready(Rc::new(Collection { info: current.info.clone(), charts: items.into() })));
}

/// Take the charts `ids` out of collection `id`.
pub fn remove(id: i32, ids: &[i32]) {
    if ids.is_empty() {
        return;
    }
    change(id, |_, items| items.retain(|item| !ids.contains(&item.chart.id)));
    not_sent(i18n::now("demo", "coll-removed"));
}
