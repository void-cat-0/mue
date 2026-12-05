//! Your account, as phira-web's settings manage it: the profile (avatar,
//! name, language, character, and a Markdown bio), security (email,
//! password, the linked 3839 Games account, moving an old account),
//! email notices, privacy, signed-in devices, and your data (an export and
//! deleting the account).
//!
//! Opened from your profile's banner or from Settings. Nothing is sent:
//! the profile's changes stay on this device (your profile and the home
//! page show them), and what would go to the server says it was not sent.
use super::data::{self, User};
use super::i18n::{self, d, t, tf};
use super::login::{RESEND_AFTER, check_email, countdown, name_problem, password_problem, valid_email};
use super::settings::action;
use super::widgets::{
    avatar, card, caption, cover, dropdown, fade_scroll, icon, primary, problem, range_slider, segmented,
    sheet, steps, switch, text_link,
};
use super::{Page, bold, ink, label, net, note, tabs_view};
use mue_components::*;
use mue_core::prelude::*;
use mue_macroquad::{
    input::text_input::TextInputKind,
    node::{NodeHandle, circle},
    paint::{color::Color, shader::Brush},
    style::{FontSize, Size, Styleable, StyleableExt},
};
use std::rc::Rc;

// What changed here.

/// Where an avatar's picture comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    /// An image on the web (the account's current avatar).
    Url(Rc<str>),
    /// A demo chart's drawn cover, standing in for a photo on the device.
    Cover(i32),
}

impl Picture {
    /// Width over height.
    fn aspect(&self) -> f32 {
        match self {
            Self::Url(_) => 1.,
            Self::Cover(_) => 16. / 9.,
        }
    }
}

/// A picture cropped to a circle: `zoom` times the size that covers the
/// circle, moved by `x` and `y` (fractions of the circle's width).
#[derive(Clone, Debug, PartialEq)]
pub struct Crop {
    pub picture: Picture,
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
}

impl Crop {
    fn new(picture: Picture) -> Self {
        Self { picture, zoom: 1., x: 0., y: 0. }
    }

    /// The same crop with its offset kept inside the picture.
    fn clamped(mut self) -> Self {
        let (w, h) = self.size();
        let (sx, sy) = (((w - 1.) / 2.).max(0.), ((h - 1.) / 2.).max(0.));
        self.x = self.x.clamp(-sx, sx);
        self.y = self.y.clamp(-sy, sy);
        self
    }

    /// The picture's size in circle widths.
    fn size(&self) -> (f32, f32) {
        let a = self.picture.aspect();
        if a >= 1. { (self.zoom * a, self.zoom) } else { (self.zoom, self.zoom / a) }
    }
}

/// The profile as edited here, over what the API says.
#[derive(Clone, Copy)]
pub struct Edits {
    pub name: Signal<Option<Rc<str>>>,
    pub bio: Signal<Option<Rc<str>>>,
    pub avatar: Signal<Option<Crop>>,
}

mue::core::local! {
    static EDITS: Edits = Scope::null().run(|| Edits { name: signal(None), bio: signal(None), avatar: signal(None) });
}

pub fn edits() -> Edits {
    EDITS.with(|e| *e)
}

/// Forget the edits (a new visit, or signing out).
pub fn reset() {
    let e = edits();
    e.name.set(None);
    e.bio.set(None);
    e.avatar.set(None);
}

/// Your name as edited here, or the account's. Tracked.
pub fn name_of(user: &User) -> Rc<str> {
    edits().name.get_clone().unwrap_or_else(|| user.name.as_str().into())
}

/// A picture filling its parent as `crop` places it.
fn cropped_picture(crop: ReadSignal<Crop>) -> Node {
    let size = crop.map(|c| c.clone().clamped().size());
    let placed = crop.map(|c| {
        let c = c.clone().clamped();
        let (w, h) = c.size();
        ((1. - w) / 2. + c.x, (1. - h) / 2. + c.y)
    });
    let picture = crop.map(|c| c.picture.clone());
    flexbox()
        .style(style! { position: absolute; pointer-events: none; })
        .width(size.map(|(w, _)| Size::Percent(w * 100.)))
        .height(size.map(|(_, h)| Size::Percent(h * 100.)))
        .inset_left(placed.map(|(x, _)| Size::Percent(x * 100.)))
        .inset_top(placed.map(|(_, y)| Size::Percent(y * 100.)))
        .children(keyed(picture, |picture| match picture {
            Picture::Cover(id) => match data::local_charts().iter().find(|c| c.id == *id) {
                Some(chart) => cover(chart, false),
                None => flexbox().into_node(),
            },
            Picture::Url(url) => flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .children(keyed(net::image(url, 512), |texture| match texture {
                    Some(texture) => image(texture.clone()).object_cover().style(style! { position: absolute; inset: 0px; }).into_node(),
                    None => flexbox().into_node(),
                }))
                .into_node(),
        }))
        .into_node()
}

/// A round avatar of `radius` units showing `crop`.
fn cropped(crop: ReadSignal<Crop>, radius: f32) -> Node {
    flexbox()
        .style(style! { position: relative; flex-shrink: 0; overflow: hidden; border-radius: 999px; })
        .width(Size::Px(radius * 2.))
        .height(Size::Px(radius * 2.))
        .background(Brush::Solid(Color::from_rgba(58, 66, 80, 255)))
        .outline(Size::Px(1.), super::paper(0.18), Size::Px(-1.))
        .children(cropped_picture(crop))
        .into_node()
}

/// Your avatar as edited here, or the account's. Tracked.
pub fn avatar_of(user: &User, radius: f32) -> Node {
    let picture = user.avatar.as_deref().map(Rc::<str>::from);
    flexbox()
        .style(style! { flex-shrink: 0; })
        .children(keyed(edits().avatar, move |crop| match crop {
            Some(crop) => cropped(computed({
                let crop = crop.clone();
                move |_| crop.clone()
            }), radius),
            None => avatar(picture.clone(), radius),
        }))
        .into_node()
}

// Parts.

/// The side padding of every row, heading, and group in the tabs.
const PAD: f32 = 24.;

/// A row: its title (with a note under it) and its control at the right
/// edge, over a hairline inset as far as the text.
fn row(title: Prop<Rc<str>>, note: Option<Prop<Rc<str>>>, control: impl IntoNode + 'static) -> Node {
    row_with(None, title, note, control)
}

/// [`row`] led by an icon.
fn row_with(lead: Option<&'static str>, title: Prop<Rc<str>>, note: Option<Prop<Rc<str>>>, control: impl IntoNode + 'static) -> Node {
    let mut text: Vec<Node> = vec![label(title, 20.).style(style! { text-overflow: ellipsis; }).into_node()];
    if let Some(note) = note {
        text.push(label(note, 12.).color(ink(0.55)).into_node());
    }
    let mut parts: Vec<Node> = Vec::new();
    if let Some(name) = lead {
        parts.push(icon(name, 22., ink(0.8)));
    }
    parts.push(flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(3.)).children(text).into_node());
    parts.push(control.into_node());
    flexbox()
        .style(style! { position: relative; flex-direction: row; align-items: center; flex-shrink: 0; width: 100%; })
        .style(style! { min-height: {Size::Px(72.)}; padding: {(Size::Px(PAD), Size::Px(12.))}; gap: {Size::Px(16.)}; })
        .children((
            parts,
            flexbox()
                .style(style! { position: absolute; bottom: 0px; height: 1px; pointer-events: none; })
                .style(style! { left: {Size::Px(PAD)}; right: {Size::Px(PAD)}; })
                .background(ink(0.06)),
        ))
        .into_node()
}

/// A group's heading, aligned with the rows' titles.
fn heading(title: Prop<Rc<str>>) -> Node {
    label(title, 12.)
        .letter_spacing(Size::Px(2.))
        .color(ink(0.45))
        .style(style! { flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(PAD), Size::Px(28.), Size::Px(3.), Size::Px(PAD))}; })
        .into_node()
}

fn list(rows: impl IntoChildren) -> Node {
    fade_scroll()
        .style(style! { position: absolute; inset: 0px; })
        .children(flexbox().style(style! { flex-direction: column; width: 100%; padding: {(Size::Px(0.), Size::Px(0.), Size::Px(22.), Size::Px(0.))}; }).children(rows))
        .into_node()
}

/// A text field in the panel's tint.
fn entry(model: Signal<String>, placeholder: Prop<Rc<str>>, kind: TextInputKind, submit: Option<Rc<dyn Fn()>>) -> Node {
    use mue_macroquad::input::text_input::TextInputAction;
    let action = if submit.is_some() { TextInputAction::Go } else { TextInputAction::Next };
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; width: 100%; flex-shrink: 0; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(0.))}; })
        .height(Size::Px(44.))
        .background(ink(0.07))
        .children(
            input()
                .model(model)
                .kind(kind)
                .placeholder(placeholder)
                .action(action)
                .on_submit(move |pressed| {
                    if let Some(submit) = submit.as_ref().filter(|_| !matches!(pressed, TextInputAction::Next | TextInputAction::Previous)) {
                        submit();
                    }
                })
                .variant(InputVariant::Unstyled)
                .style(style! { flex: 1; min-width: 0px; color: {super::text_color()}; })
                .style(style! { font-size: {FontSize::Px(16.)}; }),
        )
        .into_node()
}

/// A field that moves on to the next.
fn next(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>, kind: TextInputKind) -> Node {
    entry(model, placeholder.into(), kind, None)
}

/// A field that ends a form: Enter runs `submit` while `ready`.
fn last(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>, kind: TextInputKind, ready: ReadSignal<bool>, submit: impl Fn() + 'static) -> Node {
    entry(
        model,
        placeholder.into(),
        kind,
        Some(Rc::new(move || {
            if ready.get_untracked() {
                submit();
            }
        })),
    )
}

/// The red button of an action that cannot be undone.
fn danger(text: impl Into<Prop<Rc<str>>>, enabled: ReadSignal<bool>, run: impl Fn() + 'static) -> Node {
    let red = Color::from_rgba(0xE5, 0x4B, 0x4B, 255);
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; transition: 160ms ease-out; })
        .style(style! { gap: {Size::Px(7.)}; padding: {(Size::Px(22.), Size::Px(0.))}; })
        .height(Size::Px(48.))
        .background(enabled.map(move |on| Brush::Solid(if on { red } else { Color { a: 0.18, ..red } })))
        .ripple_color(super::paper(1.))
        .on_activate(move || {
            if enabled.get_untracked() {
                run();
            }
        })
        .children(bold(text, 16.).color(enabled.map(|on| super::paper(if on { 1. } else { 0.45 }))))
        .into_node()
}

/// The quiet red pill of a row that leads to a destructive action.
fn danger_action(name: &'static str, text: impl Into<Prop<Rc<str>>>, run: impl Fn() + 'static) -> Node {
    let red = Color::from_rgba(0xFF, 0x8A, 0x8A, 255);
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(12.), Size::Px(0.))}; })
        .height(Size::Px(36.))
        .background(Brush::Solid(Color::new(0.9, 0.3, 0.3, 0.16)))
        .on_activate(run)
        .children((icon(name, 14., Brush::Solid(red)), label(text, 14.).color(Brush::Solid(red))))
        .into_node()
}

/// A line led by an icon, for what a sheet must say.
fn fact_line(name: &'static str, text: impl Into<Prop<Rc<str>>>, tint: Brush) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: flex-start; width: 100%; })
        .gap(Size::Px(7.))
        .children((
            flexbox().style(style! { flex-shrink: 0; margin-top: {Size::Px(2.)}; }).children(icon(name, 16., tint.clone())),
            label(text, 14.).text_wrap(true).color(tint).style(style! { flex: 1; min-width: 0px; }),
        ))
        .into_node()
}

/// A labeled field on its own line, for the forms.
fn labeled(name: Prop<Rc<str>>, control: Node) -> Node {
    flexbox()
        .style(style! { flex-direction: column; width: 100%; flex-shrink: 0; })
        .gap(Size::Px(4.))
        .children((caption(name), control))
        .into_node()
}

/// A save button that grows in under a group while it has changes.
fn save_bar(changed: ReadSignal<bool>, valid: ReadSignal<bool>, text: Prop<Rc<str>>, save: impl Fn() + 'static) -> Node {
    let save = Rc::new(save);
    presence(changed, move || {
        let save = save.clone();
        flexbox()
            .style(style! { flex-direction: row; justify-content: flex-end; width: 100%; })
            .style(style! { padding: {(Size::Px(PAD), Size::Px(16.), Size::Px(6.), Size::Px(PAD))}; })
            .children(flexbox().style(style! { flex-direction: column; }).width(Size::Px(224.)).children(primary(text.clone(), valid, computed(|_| false), move || save())))
    })
    .collapse(true)
    .animation(PresenceAnimation::fade().slide(0., -6.))
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
    .style(style! { width: 100%; flex-shrink: 0; })
    .into_node()
}

fn kept(what: Rc<str>) {
    note(format!("{what} · {}", i18n::now("demo", "kept-here")));
}

fn not_sent(what: Rc<str>) {
    note(format!("{what} · {}", i18n::now("demo", "not-sent")));
}

// Profile.

/// The avatar sheet: pick a picture, then move and zoom it in the circle.
fn avatar_sheet(open: Signal<bool>, user: Rc<User>) -> Node {
    sheet(open, 616., "user-check", d("change-avatar"), move || {
        let step = signal(0usize);
        let start = edits().avatar.get_clone_untracked().unwrap_or_else(|| {
            Crop::new(user.avatar.as_deref().map_or(Picture::Cover(-1), |url| Picture::Url(url.into())))
        });
        let picture = signal(start.picture.clone());
        let zoom = signal(start.zoom);
        let offset = signal((start.x, start.y));
        let crop = computed(move |_| {
            let (x, y) = offset.get();
            Crop { picture: picture.get_clone(), zoom: zoom.get(), x, y }.clamped()
        });
        // Pick: the current avatar and the "photos" (demo covers).
        let mut choices: Vec<Picture> = Vec::new();
        if let Some(url) = user.avatar.as_deref() {
            choices.push(Picture::Url(url.into()));
        }
        choices.extend([-1, -3, -4, -6, -10, -12, -13, -17].map(Picture::Cover));
        let tiles = choices
            .into_iter()
            .map(|choice| {
                let chosen = picture.map({
                    let choice = choice.clone();
                    move |p| p == choice
                });
                let shown = computed({
                    let choice = choice.clone();
                    move |_| Crop::new(choice.clone())
                });
                card()
                    .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(7.)}; transition: 160ms ease-out; })
                    .width(Size::Px(108.))
                    .height(Size::Px(108.))
                    .outline(Size::Px(2.), chosen.map(|on| if on { ink(0.9) } else { ink(0.) }), Size::Px(-2.))
                    .on_activate(move || {
                        if picture.get_clone_untracked() != choice {
                            picture.set(choice.clone());
                            zoom.set(1.);
                            offset.set((0., 0.));
                        }
                        step.set(1);
                    })
                    .children(cropped_picture(shown))
                    .into_node()
            })
            .collect::<Vec<_>>();
        let pick = flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(9.))
            .children((
                caption(d("choose-picture")),
                flexbox().style(style! { flex-direction: row; flex-wrap: wrap; width: 100%; }).gap(Size::Px(9.)).children(tiles),
            ))
            .into_node();
        // Crop: drag to move, the slider to zoom.
        let frame = NodeHandle::new();
        let grab = Rc::new(std::cell::Cell::new(None::<((f32, f32), (f32, f32))>));
        let side = 236.;
        let viewer = flexbox()
            .node_handle(frame)
            .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: {Size::Px(7.)}; })
            .width(Size::Px(side))
            .height(Size::Px(side))

            .background(Brush::Solid(Color::from_rgba(30, 34, 44, 255)))
            .on_pointer_event({
                use mue_macroquad::input::pointer::PointerAction;
                move |event| {
                    let p = event.position();
                    match event.action() {
                        PointerAction::Down => grab.set(Some(((p.x, p.y), offset.get_untracked()))),
                        PointerAction::Move => {
                            if let (Some(((x0, y0), (ox, oy))), Some(rect)) = (grab.get(), frame.rect()) {
                                let w = rect.w.max(1.);
                                let moved = Crop { picture: picture.get_clone_untracked(), zoom: zoom.get_untracked(), x: ox + (p.x - x0) / w, y: oy + (p.y - y0) / w }.clamped();
                                offset.set((moved.x, moved.y));
                            }
                        }
                        PointerAction::Up | PointerAction::Cancel => grab.set(None),
                    }
                }
            })
            .children((
                cropped_picture(crop),
                // Dimmed outside the circle: the square with the circle cut out.
                mue_macroquad::node::path(
                    mue_macroquad::paint::path::PathData::parse("M0 0H100V100H0Z M50 0A50 50 0 1 0 50 100A50 50 0 1 0 50 0Z").expect("a valid path"),
                )
                .view_box(mue_macroquad::math::Rect::new(0., 0., 100., 100.))
                .fill_rule(mue_macroquad::paint::path::FillRule::EvenOdd)
                .fill(Brush::Solid(Color::new(0., 0., 0., 0.55)))
                .style(style! { position: absolute; inset: 0px; pointer-events: none; }),
                circle()
                    .stroke(super::paper(0.85))
                    .stroke_width(1.5)
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; }),
            ))
            .into_node();
        let save = {
            let crop = crop;
            move || {
                edits().avatar.set(Some(crop.get_clone_untracked()));
                open.set(false);
                kept(i18n::now("profile", "edit-avatar-success"));
            }
        };
        let adjust = flexbox()
            .style(style! { flex-direction: row; width: 100%; })
            .gap(Size::Px(22.))
            .children((
                viewer,
                flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; justify-content: space-between; }).gap(Size::Px(12.)).children((
                    flexbox().style(style! { flex-direction: row; align-items: flex-end; }).gap(Size::Px(14.)).children((
                        cropped(crop, 40.),
                        cropped(crop, 26.),
                        cropped(crop, 14.),
                    )),
                    labeled(d("zoom"), flexbox().style(style! { flex-direction: row; align-items: center; width: 100%; }).gap(Size::Px(9.)).children((
                        icon("minus", 14., ink(0.6)),
                        range_slider(zoom, 1., 3., 0.01),
                        icon("plus", 14., ink(0.6)),
                    )).into_node()),
                    flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(6.)).children((
                        primary(d("save-avatar"), computed(|_| true), computed(|_| false), save),
                        flexbox().style(style! { flex-direction: row; }).children(text_link(d("choose-another"), move || step.set(0))),
                    )),
                )),
            ))
            .into_node();
        steps(step, vec![pick, adjust])
    })
}

/// The account's language: Phira's languages in a dropdown.
fn language_choice(chosen: Signal<usize>) -> Node {
    let open = signal(false);
    let items = i18n::LANGUAGES
        .iter()
        .enumerate()
        .map(|(i, (_, name))| {
            let on = chosen.map(move |c| c == i);
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(4.)}; flex-shrink: 0; })
                .style(style! { padding: {(Size::Px(12.), Size::Px(0.))}; gap: {Size::Px(6.)}; })
                .height(Size::Px(36.))
                .background(on.map(|on| if on { ink(0.08) } else { Brush::Solid(Color::TRANSPARENT) }))
                .on_activate(move || {
                    chosen.set(i);
                    open.set(false);
                })
                .children((
                    label(*name, 14.).style(style! { flex: 1; }),
                    keyed(on, |&on| if on { icon("check", 14., ink(0.9)) } else { flexbox().into_node() }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let trigger = card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: {Size::Px(6.)}; padding: {(Size::Px(14.), Size::Px(0.))}; })
        .height(Size::Px(36.))
        .background(ink(0.1))
        .children((
            image(super::icons().language.clone()).object_cover().width(Size::Px(20.)).height(Size::Px(20.)).color(ink(1.)),
            label(chosen.map(|i| Rc::<str>::from(i18n::LANGUAGES[i].1)), 14.),
            icon("chevron-down", 14., ink(0.7)),
        ));
    dropdown(trigger, open, 224., move || {
        fade_scroll()
            .style(style! { height: {Size::Px(280.)}; width: 100%; padding: {(Size::Px(4.),)}; })
            .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(items))
            .into_node()
    })
}

/// Phira's characters (the one shown on your results), from the API when
/// it answers, else a few made up.
fn character_choice(chosen: Signal<usize>) -> Node {
    #[derive(Clone, Debug, Default, serde::Deserialize, PartialEq)]
    #[serde(default)]
    struct Character {
        id: String,
        name: String,
    }
    let locale = i18n::LANGUAGES[untracked(i18n::language)].0;
    let fetched: Signal<net::Load<Vec<Character>>> = net::fetch(&format!("/me/chars?locale={locale}"));
    let names = fetched.map(|load| -> Rc<[Rc<str>]> {
        match load {
            net::Load::Ready(list) if !list.is_empty() => list.iter().map(|c| Rc::from(c.name.as_str())).collect(),
            _ => ["Mivi", "Rena", "Sorin", "Talo"].map(Rc::from).into(),
        }
    });
    flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; })
        .children(keyed(names, move |names| {
            segmented(names.iter().enumerate().map(|(i, name)| (Prop::Static(name.clone()), i)).collect(), chosen, 14.)
        }))
        .into_node()
}

fn profile_tab(user: Rc<User>) -> Node {
    let e = edits();
    let saved_name = name_of(&user);
    let saved_bio = e.bio.get_clone_untracked().or_else(|| user.bio.clone().map(Rc::from)).unwrap_or_else(|| "".into());
    let name = signal(saved_name.to_string());
    let bio = signal(saved_bio.to_string());
    let language = signal(untracked(i18n::language));
    let initial_language = language.get_untracked();
    let character = signal(0usize);
    let baseline = signal((saved_name.to_string(), saved_bio.to_string(), initial_language, 0usize));
    let changed = computed(move |_| (name.get_clone(), bio.get_clone(), language.get(), character.get()) != baseline.get_clone());
    let name_issue = computed(move |_| name_problem(name.get_clone().trim()));
    let valid = computed(move |_| name_issue.get_clone().is_none() && bio.get_clone().chars().count() <= 2000);
    let avatar_open = signal(false);
    // The bio: written, or previewed as the profile shows it.
    let preview = signal(0usize);
    let editor = flexbox()
        .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; width: 100%; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(9.))}; gap: {Size::Px(3.)}; })
        .background(ink(0.07))
        .children((
            textarea()
                .model(bio)
                .rows(7)
                .max_length(Some(2000))
                .placeholder(d("bio-hint"))
                .variant(InputVariant::Unstyled)
                .style(style! { width: 100%; color: {super::text_color()}; })
                .style(style! { font-size: {FontSize::Px(14.)}; }),
            label(bio.map(|t| Rc::<str>::from(format!("{} / 2000", t.chars().count()))), 11.).color(ink(0.45)).style(style! { align-self: flex-end; }),
        ))
        .into_node();
    let rendered = flexbox()
        .style(style! { flex-direction: column; border-radius: {Size::Px(7.)}; width: 100%; })
        .style(style! { padding: {(Size::Px(12.), Size::Px(12.))}; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.04)))
        .children(keyed(computed(move |_| (preview.get(), bio.get_clone())), |(on, source)| {
            if *on == 1 { super::md::markdown(source, 0.44) } else { flexbox().into_node() }
        }))
        .into_node();
    let save_user = user.clone();
    let save = move || {
        let user = &save_user;
        let new_name: Rc<str> = name.get_clone_untracked().trim().into();
        let new_bio: Rc<str> = bio.get_clone_untracked().trim().into();
        e.name.set((&*new_name != user.name.as_str()).then_some(new_name.clone()));
        e.bio.set(Some(new_bio.clone()));
        if language.get_untracked() != untracked(i18n::language) {
            i18n::set_language(language.get_untracked());
        }
        baseline.set((name.get_clone_untracked(), bio.get_clone_untracked(), language.get_untracked(), character.get_untracked()));
        kept(i18n::now("demo", "profile-updated"));
    };
    let save = Rc::new(save);
    let enter_ready = computed(move |_| changed.get() && valid.get());
    let avatar_user = {
        let user = (*user).clone();
        move || avatar_of(&user, 40.)
    };
    list((
        flexbox()
            .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
            .style(style! { padding: {(Size::Px(PAD), Size::Px(28.), Size::Px(12.), Size::Px(PAD))}; gap: {Size::Px(16.)}; })
            .children((
                avatar_user(),
                flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(4.)).children({
                    let mut lines = vec![bold(name.map(|n| Rc::<str>::from(n.as_str())), 28.).style(style! { text-overflow: ellipsis; }).into_node()];
                    if let Some(email) = user.email.clone().filter(|e| !e.is_empty()) {
                        lines.push(label(Rc::<str>::from(email), 12.).color(ink(0.55)).into_node());
                    }
                    lines
                }),
                action("pencil", d("change-avatar"), move || avatar_open.set(true)),
                avatar_sheet(avatar_open, user.clone()),
            )),
        heading(d("h-profile")),
        row(t("login", "username"), None, flexbox().style(style! { flex-shrink: 0; flex-direction: column; }).width(Size::Px(336.)).children(last(name, t("login", "username"), TextInputKind::Text, enter_ready, {
            let save = save.clone();
            move || save()
        }))),
        flexbox()
            .style(style! { flex-shrink: 0; padding: {(Size::Px(PAD), Size::Px(0.))}; })
            .children(problem(name_issue)),
        row(t("settings", "item-lang"), None, language_choice(language)),
        row(d("character"), None, character_choice(character)),
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; })
            .style(style! { padding: {(Size::Px(PAD), Size::Px(16.), Size::Px(6.), Size::Px(PAD))}; gap: {Size::Px(8.)}; })
            .children((
                flexbox().style(style! { flex-direction: row; align-items: center; }).children((
                    label(d("bio"), 20.).style(style! { flex: 1; }),
                    segmented(vec![(d("write"), 0), (d("preview"), 1)], preview, 12.),
                )),
                steps(preview, vec![editor, rendered]),
            )),
        save_bar(changed, valid, d("save-profile"), move || save()),
        flexbox().height(Size::Px(22.)),
    ))
}

// Security.

/// The sheet behind an email action: the email (and your password where
/// asked), then "check your email" with a countdown.
fn email_sheet(open: Signal<bool>, title: &'static str, with_password: bool, line: &'static str, done: Rc<str>) -> Node {
    sheet(open, 448., "mail", d(title), move || {
        let step = signal(0usize);
        let email = signal(String::new());
        let password = signal(String::new());
        let left = countdown();
        let sent_to = signal(String::new());
        let issue = computed(move |_| {
            let e = email.get_clone();
            (!e.trim().is_empty() && !valid_email(&e)).then(|| i18n::now("login", "illegal-email"))
        });
        let ready = computed(move |_| valid_email(&email.get_clone()) && (!with_password || !password.get_clone().is_empty()));
        let send = {
            let done = done.clone();
            Rc::new(move || {
                sent_to.set(email.get_clone_untracked().trim().to_string());
                password.set(String::new());
                left.set(RESEND_AFTER);
                step.set(1);
                not_sent(done.clone());
            })
        };
        let enter = {
            let send = send.clone();
            move || send()
        };
        let mut form: Vec<Node> = Vec::new();
        if with_password {
            form.push(next(email, t("login", "email"), TextInputKind::Email));
            form.push(last(password, d("current-password"), TextInputKind::Password, ready, enter));
        } else {
            form.push(last(email, t("login", "email"), TextInputKind::Email, ready, enter));
        }
        form.push(problem(issue));
        form.push(primary(d("send-confirmation"), ready, computed(|_| false), move || send()));
        let form = flexbox().style(style! { flex-direction: column; width: 100%; }).gap(Size::Px(12.)).children(form).into_node();
        let sent = check_email(sent_to, line, left, move || open.set(false));
        steps(step, vec![form, sent])
    })
}

/// Unlinking 3839 Games: what it costs, then a confirmation.
fn unlink_sheet(open: Signal<bool>, linked: Signal<Option<u32>>) -> Node {
    sheet(open, 448., "close", d("unlink-title"), move || {
        let warn = Brush::Solid(Color::from_rgba(0xFF, 0xC0, 0x90, 255));
        flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(12.))
            .children((
                fact_line("log-out", d("unlink-cost"), warn.clone()),
                fact_line("mail", d("unlink-keep-email"), ink(0.75)),
                danger(d("unlink"), computed(|_| true), move || {
                    linked.set(None);
                    open.set(false);
                    not_sent(i18n::now("demo", "unlinked"));
                }),
            ))
            .into_node()
    })
}

fn security_tab(user: Rc<User>) -> Node {
    let email_open = signal(false);
    let transfer_open = signal(false);
    let unlink_open = signal(false);
    // Made up: a linked 3839 Games account.
    let linked = signal(Some(31_415_926_u32));
    let old = signal(String::new());
    let new = signal(String::new());
    let again = signal(String::new());
    let issue = computed(move |_| {
        let (n, a) = (new.get_clone(), again.get_clone());
        if n.is_empty() { None } else { password_problem(&n, &a) }
    });
    let ready = computed(move |_| {
        !old.get_clone().is_empty() && password_problem(&new.get_clone(), &again.get_clone()).is_none() && new.get_clone() == again.get_clone()
    });
    let change = move || {
        old.set(String::new());
        new.set(String::new());
        again.set(String::new());
        not_sent(i18n::now("demo", "password-updated"));
    };
    let link_status = linked.map(|uid| match uid {
        Some(uid) => {
            let mut args = mue_i18n::FluentArgs::new();
            args.set("uid", uid);
            i18n::now_with("demo", "linked-uid", &args)
        }
        None => i18n::now("demo", "not-linked"),
    });
    let email: Rc<str> = user.email.clone().unwrap_or_default().into();
    list((
        flexbox().height(Size::Px(12.)),
        row(t("login", "email"), (!email.is_empty()).then(|| Prop::Static(email.clone())), action("mail", d("change-email"), move || email_open.set(true))),
        heading(d("h-password")),
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 0; })
            .style(style! { padding: {(Size::Px(PAD), Size::Px(12.), Size::Px(16.), Size::Px(PAD))}; gap: {Size::Px(9.)}; })
            .children((
                next(old, d("current-password"), TextInputKind::Password),
                next(new, d("new-password"), TextInputKind::Password),
                last(again, d("confirm-password"), TextInputKind::Password, ready, change),
                problem(issue),
                flexbox().style(style! { flex-direction: row; justify-content: flex-end; }).children(flexbox().style(style! { flex-direction: column; }).width(Size::Px(224.)).children(primary(d("change-password"), ready, computed(|_| false), change))),
            )),
        heading(d("h-linked")),
        row(
            d("hykb"),
            Some(link_status.into()),
            flexbox().style(style! { flex-direction: row; }).children(keyed(linked.map(|l| l.is_some()), move |&on| {
                if on {
                    danger_action("close", d("unlink"), move || unlink_open.set(true))
                } else {
                    action("plus", d("link"), move || {
                        linked.set(Some(31_415_926));
                        not_sent(i18n::now("demo", "link"));
                    })
                }
            })),
        ),
        row(t("profile", "hykb-transfer"), None, action("arrow-right", d("transfer"), move || transfer_open.set(true))),
        flexbox().height(Size::Px(22.)),
        email_sheet(email_open, "change-email", true, "confirm-sent-to", i18n::now("demo", "change-email")),
        email_sheet(transfer_open, "transfer", false, "confirm-sent-to", i18n::now("profile", "hykb-transfer")),
        unlink_sheet(unlink_open, linked),
    ))
}

// Email and privacy: switches with a save button while changed.

fn switches_tab(groups: Vec<(Prop<Rc<str>>, Vec<(Prop<Rc<str>>, bool)>)>, done: &'static str) -> Node {
    let mut rows: Vec<Node> = Vec::new();
    let mut values: Vec<(Signal<bool>, Signal<bool>)> = Vec::new();
    for (title, items) in groups {
        rows.push(heading(title));
        for (name, on) in items {
            let value = signal(on);
            let saved = signal(on);
            values.push((value, saved));
            rows.push(row(name, None, switch(value)));
        }
    }
    let values: Rc<[(Signal<bool>, Signal<bool>)]> = values.into();
    let changed = computed({
        let values = values.clone();
        move |_| values.iter().any(|(v, s)| v.get() != s.get())
    });
    rows.push(save_bar(changed, computed(|_| true), d("save"), move || {
        for (v, s) in values.iter() {
            s.set(v.get_untracked());
        }
        not_sent(i18n::now("demo", done));
    }));
    list(rows)
}

// Devices.

/// Made-up sessions: device, where, and when.
const SESSIONS: [(&str, &str, &str, &str); 4] = [
    ("monitor", "Windows · Phira 0.6.7", "Shanghai", ""),
    ("smartphone", "Pixel 8 · Phira 0.6.7", "Hangzhou", "2026-12-01T09:12:00Z"),
    ("smartphone", "iPad · Phira 0.6.6", "Shanghai", "2026-11-27T21:40:00Z"),
    ("globe", "Chrome · phira.moe", "Beijing", "2026-11-12T13:05:00Z"),
];

fn devices_tab() -> Node {
    let gone: Vec<Signal<bool>> = (0..SESSIONS.len()).map(|_| signal(false)).collect();
    let all_open = signal(false);
    let others: Rc<[Signal<bool>]> = gone[1..].into();
    let rows = SESSIONS
        .iter()
        .zip(gone.iter().copied())
        .enumerate()
        .map(|(k, (&(glyph, device, place, time), gone))| {
            let when: Prop<Rc<str>> = if time.is_empty() { d("this-device") } else { Prop::Static(data::ago(time)) };
            let control: Node = if k == 0 {
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; border-radius: 999px; })
                    .style(style! { padding: {(Size::Px(12.), Size::Px(0.))}; gap: {Size::Px(4.)}; })
                    .height(Size::Px(28.))
                    .background(Brush::Solid(Color::new(0.42, 0.84, 0.54, 0.16)))
                    .children((icon("check", 12., Brush::Solid(Color::from_rgba(0x6B, 0xD6, 0x8A, 255))), label(d("current"), 12.).color(Brush::Solid(Color::from_rgba(0x9B, 0xE6, 0xB0, 255)))))
                    .into_node()
            } else {
                action("log-out", t("profile", "logout"), move || {
                    gone.set(true);
                    not_sent(Rc::from(device));
                })
            };
            let mut control = Some(control);
            presence(gone.map(|g| !g), move || {
                let control = control.take().unwrap_or_else(|| flexbox().into_node());
                let place: Rc<str> = place.into();
                let note = computed({
                    let when = when.clone();
                    move |_| Rc::<str>::from(format!("{place} · {}", when.get_clone()))
                });
                row_with(Some(glyph), Prop::Static(Rc::from(device)), Some(note.into()), control)
            })
            .collapse(true)
            .animation(PresenceAnimation::fade().slide(-12., 0.))
            .transition(mue_macroquad::motion::transition::Transition::ease_out(0.28))
            .style(style! { width: 100%; flex-shrink: 0; })
            .into_node()
        })
        .collect::<Vec<_>>();
    let any_other = computed({
        let others = others.clone();
        move |_| others.iter().any(|g| !g.get())
    });
    let sign_out_all = {
        let others = others.clone();
        sheet(all_open, 448., "log-out", d("sign-out-others"), move || {
            let others = others.clone();
            flexbox()
                .style(style! { flex-direction: column; width: 100%; })
                .gap(Size::Px(12.))
                .children((
                    fact_line("monitor", d("keeps-this-device"), ink(0.75)),
                    danger(d("sign-out-others"), computed(|_| true), move || {
                        for g in others.iter() {
                            g.set(true);
                        }
                        all_open.set(false);
                        not_sent(i18n::now("demo", "sign-out-others"));
                    }),
                ))
                .into_node()
        })
    };
    let mut children = vec![heading(d("h-devices"))];
    children.extend(rows);
    children.push(
        presence(any_other, move || {
            flexbox()
                .style(style! { flex-direction: row; justify-content: flex-end; width: 100%; })
                .style(style! { padding: {(Size::Px(PAD), Size::Px(16.), Size::Px(6.), Size::Px(PAD))}; })
                .children(danger_action("log-out", d("sign-out-others"), move || all_open.set(true)))
        })
        .collapse(true)
        .transition(mue_macroquad::motion::transition::Transition::ease_out(0.24))
        .style(style! { width: 100%; flex-shrink: 0; })
        .into_node(),
    );
    children.push(sign_out_all);
    list(children)
}

// Data.

/// The export sheet: what to include and the format, then a mock
/// preparation, then the file.
fn export_sheet(open: Signal<bool>) -> Node {
    sheet(open, 504., "download", d("export-data"), move || {
        let step = signal(0usize);
        let parts = [("export-profile", true), ("export-plays", true), ("export-charts", true), ("export-messages", false)].map(|(key, on)| (key, signal(on)));
        let json = signal(true);
        let any = computed(move |_| parts.iter().any(|(_, on)| on.get()));
        let started = signal(-10_f32);
        let progress = computed(move |_| super::progress(started.get(), 2.2));
        watch(progress, move |p| {
            if p.get() >= 1. && step.get_untracked() == 1 {
                step.set(2);
            }
        });
        let choose = flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(12.))
            .children((
                caption(d("export-include")),
                flexbox()
                    .style(style! { flex-direction: row; flex-wrap: wrap; })
                    .gap(Size::Px(6.))
                    .children(parts.iter().map(|(key, on)| super::widgets::chip(d(key), *on, None)).collect::<Vec<_>>()),
                caption(d("export-format")),
                flexbox().style(style! { flex-direction: row; }).children(segmented(vec![(Prop::Static("JSON".into()), true), (Prop::Static("CSV".into()), false)], json, 14.)),
                primary(d("export-prepare"), any, computed(|_| false), move || {
                    started.set(super::now());
                    super::animate_for(2.4);
                    step.set(1);
                }),
            ))
            .into_node();
        let preparing = flexbox()
            .style(style! { flex-direction: column; align-items: center; width: 100%; })
            .style(style! { padding: {(Size::Px(0.), Size::Px(22.))}; gap: {Size::Px(14.)}; })
            .children((
                spinner().size(mue_components::system::ControlSize::Lg).style(style! { color: {super::text_color()}; }),
                label(d("export-preparing"), 16.).color(ink(0.75)),
                flexbox()
                    .style(style! { width: 100%; border-radius: 999px; overflow: hidden; })
                    .height(Size::Px(6.))
                    .background(ink(0.12))
                    .children(flexbox().style(style! { height: 100%; border-radius: 999px; }).width(progress.map(|p| Size::Percent(super::cubic_out(p) * 100.))).background(ink(0.85))),
            ))
            .into_node();
        let file = json.map(|json| Rc::<str>::from(format!("phira-export-{}.{}", &data::today()[..10.min(data::today().len())], if json { "zip" } else { "csv.zip" })));
        let ready = flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(12.))
            .children((
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; border-radius: {Size::Px(7.)}; width: 100%; })
                    .style(style! { gap: {Size::Px(12.)}; padding: {(Size::Px(12.), Size::Px(12.))}; })
                    .background(ink(0.06))
                    .children((
                        icon("download", 28., ink(0.9)),
                        flexbox().style(style! { flex: 1; min-width: 0px; flex-direction: column; }).gap(Size::Px(2.)).children((
                            bold(file, 16.).style(style! { text-overflow: ellipsis; }),
                            label("1.2 MB", 12.).color(ink(0.55)),
                        )),
                    )),
                primary(d("export-save"), computed(|_| true), computed(|_| false), move || {
                    open.set(false);
                    not_sent(i18n::now("demo", "export-save"));
                }),
            ))
            .into_node();
        steps(step, vec![choose, preparing, ready])
    })
}

/// Deleting the account: what it costs, then your name to confirm.
fn delete_sheet(open: Signal<bool>, user: Rc<User>) -> Node {
    sheet(open, 504., "close", t("profile", "delete"), move || {
        let typed = signal(String::new());
        let name: Rc<str> = name_of(&user);
        let matches = computed({
            let name = name.clone();
            move |_| typed.get_clone().trim() == &*name
        });
        let red = Brush::Solid(Color::from_rgba(0xFF, 0xA0, 0xA0, 255));
        let delete = move || {
            open.set(false);
            not_sent(i18n::now("profile", "delete-req-sent"));
        };
        let prompt = tf("demo", "type-name", {
            let name = name.clone();
            move || {
                let mut args = mue_i18n::FluentArgs::new();
                args.set("name", name.to_string());
                args
            }
        });
        flexbox()
            .style(style! { flex-direction: column; width: 100%; })
            .gap(Size::Px(12.))
            .children((
                fact_line("close", d("delete-forever"), red),
                fact_line("clock", d("delete-pending"), ink(0.75)),
                labeled(prompt, last(typed, Prop::Static(name.clone()), TextInputKind::Text, matches, delete)),
                danger(t("profile", "delete"), matches, delete),
            ))
            .into_node()
    })
}

fn data_tab(user: Rc<User>) -> Node {
    let export_open = signal(false);
    let delete_open = signal(false);
    list((
        heading(d("h-data")),
        row(d("export-data"), None, action("download", d("export-prepare"), move || export_open.set(true))),
        heading(d("h-danger")),
        row(t("profile", "delete"), None, danger_action("close", t("profile", "delete"), move || delete_open.set(true))),
        export_sheet(export_open),
        delete_sheet(delete_open, user),
    ))
}

fn body(user: Rc<User>) -> Node {
    let selected = signal(0usize);
    tabs_view(
        selected,
        vec![d("account-profile"), d("security"), t("login", "email"), d("privacy"), d("devices"), d("your-data-tab")],
        move |tab| match tab {
            0 => profile_tab(user.clone()),
            1 => security_tab(user.clone()),
            2 => switches_tab(
                vec![(d("h-notices"), vec![(d("notice-review"), true), (d("notice-stb"), true), (d("notice-messages"), false)])],
                "notices-saved",
            ),
            3 => switches_tab(
                vec![
                    (d("h-visibility"), vec![(d("show-plays"), true), (d("show-online"), false), (d("allow-follows"), true)]),
                    (d("h-messages"), vec![(d("messages-anyone"), false)]),
                ],
                "privacy-saved",
            ),
            4 => devices_tab(),
            _ => data_tab(user.clone()),
        },
    )
}

/// The account page; signed out, it offers to sign in.
pub fn view() -> Node {
    let me = data::store().me;
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children(keyed(me.map(|me| me.as_ref().map(|me| me.id)), move |id| match id {
            Some(_) => match me.get_clone_untracked() {
                Some(user) => super::block(Page::Account, 0, body(user)),
                None => flexbox().into_node(),
            },
            None => super::block(
                Page::Account,
                0,
                flexbox()
                    .style(style! { position: absolute; inset: 0px; flex-direction: column; align-items: center; justify-content: center; })
                    .gap(Size::Px(12.))
                    .children((
                        icon("user-plus", 34., ink(0.5)),
                        super::text_button(t("login", "login"), 16., true)
                            .style(style! { padding: {(Size::Px(16.), Size::Px(7.))}; })
                            .on_activate(super::login::open),
                    )),
            ),
        }))
        .into_node()
}

