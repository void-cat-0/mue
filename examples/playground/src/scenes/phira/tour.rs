//! Tips: once Settings asks for them, the next time each page opens a
//! spotlight walks through a few of its parts, each with a short card, as
//! on a first visit. They do not show by themselves.
//!
//! Pages mark what a tip points at with [`spot`], a node handle kept by
//! name; a tip whose part is not on screen is skipped.
use super::i18n::d;
use super::widgets::{acrylic, icon};
use super::{Anim, Page, animate_for, bold, cubic_out, ink, label, now, progress, shell};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    math::Rect,
    paint::{color::Color, shader::Brush},
    style::{Size, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// One tip: the part it points at, its title, and a line or two, each
/// led by an icon (message keys of the demo strings).
struct Tip {
    spot: &'static str,
    title: &'static str,
    lines: &'static [(&'static str, &'static str)],
}

/// Every tour.
const ALL: [&str; 4] = ["home", "library", "song", "profile"];

/// The tips of each tour.
fn tips(tour: &str) -> &'static [Tip] {
    match tour {
        "home" => &[
            Tip { spot: "home.play", title: "tip-play", lines: &[("play", "tip-play-1"), ("star", "tip-play-2")] },
            Tip { spot: "home.continue", title: "tip-continue", lines: &[("refresh", "tip-continue-1")] },
            Tip { spot: "home.tiles", title: "tip-tiles", lines: &[("medal", "tip-tiles-1"), ("layers", "tip-tiles-2")] },
            Tip { spot: "home.player", title: "tip-player", lines: &[("user-plus", "tip-player-1")] },
        ],
        "library" => &[
            Tip { spot: "library.tools", title: "tip-find", lines: &[("search", "tip-find-1")] },
            Tip { spot: "library.grid", title: "tip-pick", lines: &[("check", "tip-pick-1")] },
        ],
        "song" => &[
            Tip { spot: "song.play", title: "tip-best", lines: &[("podium", "tip-best-1")] },
            Tip { spot: "song.tabs", title: "tip-tabs", lines: &[("alert", "tip-tabs-1")] },
            Tip { spot: "song.tools", title: "tip-tools", lines: &[("play", "tip-tools-1"), ("clock", "tip-tools-2")] },
        ],
        "profile" => &[Tip { spot: "profile.rks", title: "tip-rks", lines: &[("podium", "tip-rks-1"), ("check", "tip-rks-2")] }],
        _ => &[],
    }
}

mue::core::local! {
    static SPOTS: RefCell<HashMap<&'static str, NodeHandle>> = RefCell::default();
    /// Tours already shown, or not to show: all of them until Settings
    /// asks for the tips again.
    static SEEN: Signal<Vec<&'static str>> = Scope::null().run(|| signal(ALL.to_vec()));
    /// The tour showing and its tip, and when it last changed.
    static ACTIVE: Signal<Option<(&'static str, usize)>> = Scope::null().run(|| signal(None));
    static CHANGED: Signal<f32> = Scope::null().run(|| signal(-10.));
    /// A tour waiting for its page to settle, and since when.
    static PENDING: Signal<Option<(&'static str, f32)>> = Scope::null().run(|| signal(None));
}

/// The handle of a part tips can point at.
pub fn spot(name: &'static str) -> NodeHandle {
    SPOTS.with_borrow_mut(|spots| *spots.entry(name).or_insert_with(|| Scope::null().run(NodeHandle::new)))
}

fn spot_rect(name: &str) -> Option<Rect> {
    let rect = SPOTS.with_borrow(|spots| spots.get(name).copied())?.rect()?;
    (rect.w > 1. && rect.h > 1.).then_some(rect)
}

/// Show every tip again, as on a first visit.
pub fn reset() {
    SEEN.with(|s| s.set(Vec::new()));
}

fn active() -> Signal<Option<(&'static str, usize)>> {
    ACTIVE.with(|a| *a)
}

/// Move to tip `index` of the active tour (skipping parts not on screen),
/// or end it.
pub fn go(tour: &'static str, index: usize) {
    let list = tips(tour);
    let next = (index..list.len()).find(|&k| spot_rect(list[k].spot).is_some());
    match next {
        Some(k) => active().set(Some((tour, k))),
        None => {
            active().set(None);
        }
    }
    CHANGED.with(|c| c.set(now()));
    animate_for(0.4);
}

/// Which tour belongs to what is on screen.
fn current_tour() -> Option<&'static str> {
    if super::song::showing() {
        return Some("song");
    }
    match shell().stack.get_clone().last().copied()? {
        Page::Home => Some("home"),
        Page::Library => Some("library"),
        Page::Profile => Some("profile"),
        _ => None,
    }
}

/// The spotlight and its card, over everything. A tour starts once its
/// page has been on screen for a moment.
pub fn view() -> Node {
    let active = active();
    let seen = SEEN.with(|s| *s);
    let pending = PENDING.with(|p| *p);
    let tour_here = computed(|_| current_tour());
    let wait_for = move |tour: Option<&'static str>| {
        pending.set(tour.filter(|t| !seen.get_clone_untracked().contains(t)).map(|t| (t, now())));
    };
    // The page shown first, and every page after it.
    wait_for(tour_here.get_untracked());
    watch(tour_here, move |tour| wait_for(tour.get()));
    // The spotlight's rectangle (pixels) and how shown the whole is.
    let (x, y, w, h) = (Anim::new(0.), Anim::new(0.), Anim::new(0.), Anim::new(0.));
    let shown = Anim::new(0.);
    let place = move |rect: Rect, jump: bool| {
        let pad = 8.;
        let time = if jump { 0. } else { 0.38 };
        x.go(rect.x - pad, time);
        y.go(rect.y - pad, time);
        w.go(rect.w + 2. * pad, time);
        h.go(rect.h + 2. * pad, time);
    };
    watch(*active, move |a| match a.get() {
        Some((tour, k)) => {
            if let Some(rect) = spot_rect(tips(tour)[k].spot) {
                let first = untracked(|| shown.get()) < 0.05;
                place(rect, first);
            }
            shown.go(1., 0.3);
        }
        None => shown.go(0., 0.25),
    });
    let alpha = computed(move |_| shown.get());
    let spot = computed(move |_| Rect::new(x.get(), y.get(), w.get(), h.get()));
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let card_shown = computed(move |_| {
        let at = CHANGED.with(|c| c.get());
        cubic_out(progress(at + 0.12, 0.3))
    });
    // The card under the spotlight, or above it when it would not fit.
    let card_at = computed(move |_| {
        let (r, v) = (spot.get(), viewport.get());
        let width = 360_f32.min(v.width - 24.);
        let below = r.y + r.h + 14.;
        let top = if below + 200. < v.height { below } else { (r.y - 14. - 200.).max(12.) };
        let left = (r.x + r.w / 2. - width / 2.).clamp(12., (v.width - width - 12.).max(12.));
        (left, top)
    });
    let card = keyed(active, move |a| {
        let Some((tour, k)) = *a else { return flexbox().into_node() };
        let tip = &tips(tour)[k];
        let last = k + 1 >= tips(tour).len();
        let count = tips(tour).len();
        let lines = tip
            .lines
            .iter()
            .map(|&(name, key)| {
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; })
                    .gap(Size::Px(7.))
                    .children((icon(name, 14., ink(0.7)), label(d(key), 14.).color(ink(0.85)).text_wrap(true).style(style! { flex: 1; min-width: 0px; })))
                    .into_node()
            })
            .collect::<Vec<_>>();
        let dots = (0..count)
            .map(|i| {
                flexbox()
                    .style(style! { border-radius: 999px; flex-shrink: 0; })
                    .width(Size::Px(if i == k { 14. } else { 6. }))

                    .height(Size::Px(6.))
                    .background(ink(if i == k { 0.9 } else { 0.25 }))
                    .into_node()
            })
            .collect::<Vec<_>>();
        acrylic()
            .style(style! { flex-direction: column; border-radius: {Size::Px(12.)}; })
            .style(style! { padding-left: {Size::Px(16.)}; padding-right: {Size::Px(16.)}; padding-top: {Size::Px(14.)}; padding-bottom: {Size::Px(14.)}; gap: {Size::Px(8.)}; })
            .width(Size::Px(368.))
            .children((
                bold(d(tip.title), 20.),
                flexbox().style(style! { flex-direction: column; }).gap(Size::Px(4.)).children(lines),
                flexbox().style(style! { flex-direction: row; align-items: center; margin-top: {Size::Px(3.)}; }).gap(Size::Px(7.)).children((
                    flexbox().style(style! { flex-direction: row; align-items: center; flex: 1; }).gap(Size::Px(3.)).children(dots),
                    card_button(d("tip-skip"), false, move || {
                        SEEN.with(|s| s.update(|s| s.push(tour)));
                        go(tour, usize::MAX);
                    }),
                    card_button(d(if last { "tip-done" } else { "tip-next" }), true, move || {
                        if last {
                            SEEN.with(|s| s.update(|s| s.push(tour)));
                        }
                        go(tour, k + 1);
                    }),
                )),
            ))
            .into_node()
    });
    let on = computed(move |_| alpha.get() > 0.001);
    flexbox()
        .style(style! { position: absolute; inset: 0px; display: {on.map(|on| if on { Display::Flex } else { Display::None })}; })
        .opacity(alpha)
        .children((
            // The page dims around a rounded hole: a box on the spotlight
            // with a vast outline in the scrim's color, one shape.
            flexbox()
                .style(style! { position: absolute; border-radius: 14px; pointer-events: none; })
                .inset_left(spot.map(|r| Size::Px(r.x)))
                .inset_top(spot.map(|r| Size::Px(r.y)))
                .width(spot.map(|r| Size::Px(r.w)))
                .height(spot.map(|r| Size::Px(r.h)))
                .outline(Size::Px(4000.), Brush::Solid(Color::new(0., 0., 0., 0.62)), Size::Px(0.))
                .box_shadow(mue_macroquad::BoxShadows::elevation(12.)),
            // Taps outside the card go nowhere while a tip shows.
            flexbox().style(style! { position: absolute; inset: 0px; }).on_activate(|| {}),
            flexbox()
                .style(style! { position: absolute; })
                .inset_left(card_at.map(|(l, _)| Size::Px(l)))
                .inset_top(card_at.map(|(_, t)| Size::Px(t)))
                .opacity(card_shown)
                .transform_list(card_shown.map(|p| Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Px(8. * (1. - p)))])))
                .children(card),
        ))
        .into_node()
}

/// Starts a pending tour; called every frame by the scene.
pub fn pump() {
    let Some((tour, since)) = PENDING.with(|p| p.get_untracked()) else { return };
    if ACTIVE.with(|a| a.get_untracked().is_some()) || now() - since < 0.9 {
        return;
    }
    PENDING.with(|p| p.set(None));
    if SEEN.with(|s| s.get_clone_untracked().contains(&tour)) {
        return;
    }
    go(tour, 0);
}

fn card_button(text: Prop<Rc<str>>, main: bool, action: impl Fn() + 'static) -> Node {
    super::widgets::card()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { padding-left: {Size::Px(14.)}; padding-right: {Size::Px(14.)}; })
        .height(Size::Px(34.))
        .background(if main { ink(1.) } else { ink(0.08) })
        .on_activate(action)
        .children(label(text, 14.).color(if main { super::on_accent() } else { ink(0.85) }))
        .into_node()
}
