//! The covers your profile shows: a banner, which may be any chart's
//! cover, and a background, which may be one of your own charts or one of
//! the official covers. Once you are signed in, your background is behind
//! every page except other players' profiles (Settings can turn that off).
//! Both are chosen while editing your profile and stay on this device.
use super::data::{self, ApiChart, Chart, Page as ApiPage};
use super::i18n::{d, t};
use super::net::{self, Load};
use super::widgets::{blurred_cover, caption, card, cover, field, notice, sheet, skeleton};
use super::{ink, label, paper};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputKind,
    style::{Styleable, StyleableExt, px},
};
use std::rc::Rc;

/// What your profile shows. `None` leaves the banner to your first chart
/// (or best play) and the background to the shell's own.
#[derive(Clone, Copy)]
pub struct Looks {
    pub banner: Signal<Option<Rc<Chart>>>,
    pub backdrop: Signal<Option<Rc<Chart>>>,
    /// Whether your background shows behind every page.
    pub everywhere: Signal<bool>,
}

mue::core::local! {
    static LOOKS: Looks = Scope::null().run(|| Looks { banner: signal(None), backdrop: signal(None), everywhere: signal(true) });
}

pub fn mine() -> Looks {
    LOOKS.with(|l| *l)
}

/// Forget the chosen covers (a new visit, or signing out).
pub fn reset() {
    let looks = mine();
    looks.banner.set(None);
    looks.backdrop.set(None);
}

/// The background behind the pages: yours while you are signed in, faded
/// out while another player's profile shows.
pub fn layer() -> Node {
    let looks = mine();
    let me = data::store().me;
    let chart = computed(move |_| {
        if me.get_clone().is_some() && looks.everywhere.get() { looks.backdrop.get_clone() } else { None }
    });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .opacity(computed(|_| 0.45 * (1. - super::profile::foreign_alpha())))
        .children(fading(chart, |chart| blurred_cover(chart, 0.35)))
        .into_node()
}

/// `build`'s node for the chart `chart` names, cross-fading from the one
/// before when it changes; with no chart, the one before fades out.
pub fn fading(chart: ReadSignal<Option<Rc<Chart>>>, build: impl Fn(&Chart) -> Node + Clone + 'static) -> Node {
    let top = signal(chart.get_clone_untracked());
    let bottom = signal(None::<Rc<Chart>>);
    let at = signal(-10_f32);
    watch(chart, move |chart| {
        let chart = chart.get_clone();
        if top.get_clone_untracked().map(|c| c.id) == chart.as_ref().map(|c| c.id) {
            return;
        }
        batch(|| {
            bottom.set(top.get_clone_untracked());
            top.set(chart);
            at.set(super::now());
        });
        super::animate_for(0.5);
    });
    let p = computed(move |_| super::cubic_out(super::progress(at.get(), 0.45)));
    let layer = move |chart: Signal<Option<Rc<Chart>>>| {
        let build = build.clone();
        keyed(chart, move |chart| match chart {
            Some(chart) => build(chart),
            None => flexbox().into_node(),
        })
    };
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .opacity(computed(move |_| if top.get_clone().is_none() { 1. - p.get() } else { 1. }))
                .children(layer(bottom)),
            flexbox().style(style! { position: absolute; inset: 0px; }).opacity(p).children(layer(top)),
        ))
        .into_node()
}

/// A cover to pick (four to a row), ringed while it is `chosen`.
fn tile(chart: Option<Rc<Chart>>, chosen: Signal<Option<Rc<Chart>>>) -> Node {
    let id = chart.as_ref().map(|c| c.id);
    let ringed = chosen.map(move |c| c.as_ref().map(|c| c.id) == id);
    let pick = chart.clone();
    card()
        .style(style! { position: relative; overflow: hidden; align-items: center; justify-content: center; border-radius: 6px; width: 23.8%; height: 77px; transition: 160ms ease-out; })
        .background(ink(0.06))
        .outline(ringed.map(|on| px(if on { 2.5 } else { 0. })), paper(0.95), px(-2.5))
        .on_activate(move || chosen.set(pick.clone()))
        .children(match &chart {
            Some(chart) => cover(chart, false),
            None => label(d("cover-default"), 17.).color(ink(0.6)).into_node(),
        })
        .into_node()
}

fn tiles(charts: Vec<Option<Rc<Chart>>>, chosen: Signal<Option<Rc<Chart>>>) -> Node {
    if charts.is_empty() {
        return notice("image", t("common", "list-empty"));
    }
    flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: 9px; })
        .children(charts.into_iter().map(|chart| tile(chart, chosen)).collect::<Vec<_>>())
        .into_node()
}

fn tiles_loading() -> Node {
    flexbox()
        .style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; gap: 9px; })
        .children((0..4).map(|_| flexbox().style(style! { width: 23.8%; }).children(skeleton(None, 77.)).into_node()).collect::<Vec<_>>())
        .into_node()
}

/// A titled group of tiles that loads.
fn group(title: Prop<std::rc::Rc<str>>, charts: ReadSignal<Load<Vec<Option<Rc<Chart>>>>>, chosen: Signal<Option<Rc<Chart>>>) -> Node {
    flexbox()
        .style(style! { flex-direction: column; width: 100%; gap: 8px; })
        .children((
            caption(title),
            keyed(charts, move |charts| match charts {
                Load::Loading => tiles_loading(),
                Load::Failed(error) => notice("refresh", error.clone()),
                Load::Ready(charts) => tiles(charts.clone(), chosen),
            }),
        ))
        .into_node()
}

fn encoded(query: &str) -> String {
    query
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Charts from `path`, remembered for their song screens.
fn charts_from(path: &str) -> Signal<Load<Vec<Option<Rc<Chart>>>>> {
    let state = signal(Load::Loading);
    net::get(path, move |page: Result<ApiPage<ApiChart>, String>| {
        let _ = state.try_set(match page {
            Ok(page) => {
                let charts: Vec<Rc<Chart>> = page.results.iter().map(|c| Rc::new(Chart::from_api(c))).collect();
                data::remember(charts.iter().cloned());
                Load::Ready(charts.into_iter().map(Some).collect())
            }
            Err(error) => Load::Failed(error.into()),
        });
    });
    state
}

/// The banner sheet: your best plays' covers, or any chart's by search.
pub fn banner_sheet(open: Signal<bool>, id: i32) -> Node {
    sheet(open, 616., "image", d("cover-banner"), move || {
        let chosen = mine().banner;
        let query = signal(String::new());
        // Searched once typing pauses.
        let searched = signal(String::new());
        let typed_at = signal(0_f32);
        watch(*query, move |_| typed_at.set(super::now()));
        use_interval(0.2, move || {
            let typed = query.get_clone_untracked().trim().to_string();
            if typed != searched.get_clone_untracked() && super::now() - typed_at.get_untracked() > 0.4 {
                searched.set(typed);
            }
        });
        let results = keyed(searched, move |searched| {
            if searched.is_empty() {
                let best = super::profile::load_best(id);
                let charts = best.map(|best| match best {
                    Load::Ready(plays) => Load::Ready(plays.iter().take(8).map(|p| Some(p.chart.clone())).collect()),
                    Load::Failed(error) => Load::Failed(error.clone()),
                    Load::Loading => Load::Loading,
                });
                group(d("cover-from-best"), charts, chosen)
            } else {
                let found = charts_from(&format!("/chart?search={}&division=regular&page=1&pageNum=8", encoded(searched)));
                group(d("cover-found"), *found, chosen)
            }
        });
        flexbox()
            .style(style! { flex-direction: column; width: 100%; gap: 12px; })
            .children((field(query, d("cover-search"), TextInputKind::Text), results))
            .into_node()
    })
}

/// The background sheet: the official covers and your own charts.
pub fn backdrop_sheet(open: Signal<bool>, id: i32) -> Node {
    sheet(open, 616., "image", d("cover-backdrop"), move || {
        let chosen = mine().backdrop;
        let official: Vec<Option<Rc<Chart>>> = std::iter::once(None).chain(data::local_charts().iter().take(11).cloned().map(Some)).collect();
        let own = charts_from(&format!("/chart?uploader={id}&order=-updated&page=1&pageNum=12"));
        flexbox()
            .style(style! { flex-direction: column; width: 100%; gap: 14px; })
            .children((
                group(d("cover-official"), computed(move |_| Load::Ready(official.clone())), chosen),
                group(d("cover-own"), *own, chosen),
            ))
            .into_node()
    })
}
