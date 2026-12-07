//! Shared parts of the Phira screens: covers, avatars, level and state
//! badges, rank badges, the rating, the clear strip, switches, chips,
//! rippling cards, skeletons, edge-fading lists, and a screen's list and
//! page panels. Lengths are in px;
//! text sizes are the height of the line, in px.
use super::data::{self, Chart, Clear, Cover, Grade, State, class_color, difficulty_color};
use super::net::Load;
use super::{Anim, Page, block, bold, chosen_text, dim, glyph, icons, ink, label, net, on_accent, paper, shade, shell};
use super::super::super::icons::ico;
use mue_components::{system::ControlSize, *};
use mue_core::prelude::*;
use mue_macroquad::{
    input::hit_test::PointerEvents,
    node::NodeHandle,
    paint::{
        color::Color,
        shader::Brush,
    },
    style::{Styleable, StyleableExt, Transform, TransformOp, percent, px, values::Display},
};
use std::rc::Rc;


/// The demo charts' covers: art made for the playground, one per chart
/// (`assets/phira/covers`), as JPEG.
const ART: [&[u8]; 20] = [
    include_bytes!("../../../assets/phira/covers/1.jpg"),
    include_bytes!("../../../assets/phira/covers/2.jpg"),
    include_bytes!("../../../assets/phira/covers/3.jpg"),
    include_bytes!("../../../assets/phira/covers/4.jpg"),
    include_bytes!("../../../assets/phira/covers/5.jpg"),
    include_bytes!("../../../assets/phira/covers/6.jpg"),
    include_bytes!("../../../assets/phira/covers/7.jpg"),
    include_bytes!("../../../assets/phira/covers/8.jpg"),
    include_bytes!("../../../assets/phira/covers/9.jpg"),
    include_bytes!("../../../assets/phira/covers/10.jpg"),
    include_bytes!("../../../assets/phira/covers/11.jpg"),
    include_bytes!("../../../assets/phira/covers/12.jpg"),
    include_bytes!("../../../assets/phira/covers/13.jpg"),
    include_bytes!("../../../assets/phira/covers/14.jpg"),
    include_bytes!("../../../assets/phira/covers/15.jpg"),
    include_bytes!("../../../assets/phira/covers/16.jpg"),
    include_bytes!("../../../assets/phira/covers/17.jpg"),
    include_bytes!("../../../assets/phira/covers/18.jpg"),
    include_bytes!("../../../assets/phira/covers/19.jpg"),
    include_bytes!("../../../assets/phira/covers/20.jpg"),
];

/// Demo covers share one atlas, so a grid of them batches into one draw
/// call: the texture, and each cover's region in it.
struct Atlas {
    texture: mue_macroquad::paint::shader::SharedTexture,
    slots: std::collections::HashMap<u8, mue_macroquad::math::Rect>,
}

/// What is made of a demo cover: its copy for a card (in the atlas), the
/// whole art for a screen, or the art blurred.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Made {
    Card,
    Full,
    Blurred,
}

/// A made cover once it is ready: the texture and, for a card, its
/// region in the atlas.
type Ready = Option<(mue_macroquad::paint::shader::SharedTexture, Option<mue_macroquad::math::Rect>)>;

mue::core::local! {
    static ATLAS_COVERS: std::cell::RefCell<Option<Atlas>> = const { std::cell::RefCell::new(None) };
    /// Every cover asked for, ready or still decoding; kept for the scene.
    static MADE: std::cell::RefCell<std::collections::HashMap<(u8, Made), Signal<Ready>>> = std::cell::RefCell::default();
    /// Covers to decode, one a frame, where there is no worker thread.
    #[cfg(target_arch = "wasm32")]
    static PENDING: std::cell::RefCell<std::collections::VecDeque<(u8, Made)>> = std::cell::RefCell::default();
}

/// The atlas's size: 4 × 7 covers, with a pixel between them.
const ATLAS: (usize, usize) = (2048, 2048);

/// A cover's size in the atlas: half the art, enough for a card on a
/// 1.5x screen.
const CARD_ART: (usize, usize) = (480, 270);

/// Demo cover `art` decoded, at half size when `half` (the decoder scales
/// it down as it decodes, which is quicker than decoding it whole).
fn decode_art(art: u8, half: bool) -> ::image::RgbaImage {
    let mut decoder = ::image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(ART[art as usize % ART.len()])).expect("demo cover");
    if half {
        let _ = decoder.scale(CARD_ART.0 as u16, CARD_ART.1 as u16);
    }
    ::image::DynamicImage::from_decoder(decoder).expect("demo cover").to_rgba8()
}

/// The pixels of `made` for cover `art`: the whole art, or half of it,
/// blurred as Phira's ending screen blurs an illustration.
fn make(art: u8, made: Made) -> ::image::RgbaImage {
    let mut image = decode_art(art, made != Made::Full);
    if made == Made::Blurred {
        let radius = (image.width() as f32 * 50. / 2048.).round().max(2.) as usize;
        net::blur(&mut image, radius);
    }
    image
}

/// Decoding a JPEG takes a few milliseconds, and a grid shows twenty: a
/// worker decodes them while frames go on, and [`pump_covers`] hands
/// them over.
#[cfg(not(target_arch = "wasm32"))]
mod decoder {
    use super::Made;
    use std::sync::{Mutex, OnceLock, mpsc};

    type Done = Vec<(u8, Made, ::image::RgbaImage)>;

    static DONE: Mutex<Done> = Mutex::new(Vec::new());

    fn jobs() -> &'static Mutex<mpsc::Sender<(u8, Made)>> {
        static JOBS: OnceLock<Mutex<mpsc::Sender<(u8, Made)>>> = OnceLock::new();
        JOBS.get_or_init(|| {
            let (send, receive) = mpsc::channel::<(u8, Made)>();
            std::thread::spawn(move || {
                while let Ok((art, made)) = receive.recv() {
                    let image = super::make(art, made);
                    DONE.lock().unwrap().push((art, made, image));
                }
            });
            Mutex::new(send)
        })
    }

    pub fn ask(art: u8, made: Made) {
        let _ = jobs().lock().unwrap().send((art, made));
    }

    pub fn take() -> Done {
        std::mem::take(&mut *DONE.lock().unwrap())
    }
}

fn texture_of(image: &::image::RgbaImage) -> mue_macroquad::paint::shader::SharedTexture {
    let texture = macroquad::texture::Texture2D::from_rgba8(image.width() as u16, image.height() as u16, image.as_raw());
    texture.set_filter(macroquad::texture::FilterMode::Linear);
    texture.into()
}

/// Put card cover `art` in the shared atlas: the texture, and its region.
fn place_in_atlas(art: u8, image: ::image::RgbaImage) -> (mue_macroquad::paint::shader::SharedTexture, mue_macroquad::math::Rect) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    ATLAS_COVERS.with_borrow_mut(|d| {
        let atlas = d.get_or_insert_with(|| {
            let texture = macroquad::texture::Texture2D::from_rgba8(ATLAS.0 as u16, ATLAS.1 as u16, &vec![0; ATLAS.0 * ATLAS.1 * 4]);
            texture.set_filter(macroquad::texture::FilterMode::Linear);
            Atlas { texture: texture.into(), slots: Default::default() }
        });
        if let Some(region) = atlas.slots.get(&art) {
            return (atlas.texture.clone(), *region);
        }
        let columns = ATLAS.0 / (CARD_ART.0 + 2);
        let index = atlas.slots.len();
        let (x, y) = ((index % columns) * (CARD_ART.0 + 2) + 1, (index / columns) * (CARD_ART.1 + 2) + 1);
        // Inset by half a pixel so linear filtering stays inside the cover.
        let region = mue_macroquad::math::Rect::new(x as f32 + 0.5, y as f32 + 0.5, w as f32 - 1., h as f32 - 1.);
        let image = macroquad::texture::Image { bytes: image.into_raw(), width: w as u16, height: h as u16 };
        atlas.texture.update_part(&image, x as i32, y as i32, w as i32, h as i32);
        atlas.slots.insert(art, region);
        (atlas.texture.clone(), region)
    })
}

/// Cover `art` made as `made`: ready at once when it was made before,
/// otherwise once decoded.
fn made(art: u8, made: Made) -> ReadSignal<Ready> {
    if let Some(found) = MADE.with_borrow(|m| m.get(&(art, made)).copied()) {
        return *found;
    }
    let slot = Scope::null().run(|| signal(None));
    MADE.with_borrow_mut(|m| m.insert((art, made), slot));
    #[cfg(not(target_arch = "wasm32"))]
    decoder::ask(art, made);
    #[cfg(target_arch = "wasm32")]
    PENDING.with_borrow_mut(|p| p.push_back((art, made)));
    *slot
}

/// Hand decoded covers to what shows them; call once a frame.
pub fn pump_covers() {
    #[cfg(not(target_arch = "wasm32"))]
    let done = decoder::take();
    #[cfg(target_arch = "wasm32")]
    let done: Vec<_> = PENDING.with_borrow_mut(|p| p.pop_front()).map(|(art, made)| (art, made, make(art, made))).into_iter().collect();
    for (art, made, image) in done {
        let ready = match made {
            Made::Card => {
                let (texture, region) = place_in_atlas(art, image);
                (texture, Some(region))
            }
            _ => (texture_of(&image), None),
        };
        if let Some(slot) = MADE.with_borrow(|m| m.get(&(art, made)).copied()) {
            slot.set(Some(ready));
        }
    }
}

/// Cover `art` made as `made`, as a texture alone (the whole or blurred art).
fn made_texture(art: u8, kind: Made) -> ReadSignal<Option<mue_macroquad::paint::shader::SharedTexture>> {
    made(art, kind).map(|ready| ready.as_ref().map(|(texture, _)| texture.clone()))
}

/// A demo cover filling its parent, cropped to it: from the atlas on a
/// card, or whole for a screen (`full`), over the card's copy the screen
/// grew from. Each fades in once decoded.
fn art(art: u8, full: bool) -> Node {
    if full {
        return flexbox()
            .style(style! { position: absolute; inset: 0px; pointer-events: none; })
            .children((made_art(art, Made::Card), made_art(art, Made::Full)))
            .into_node();
    }
    made_art(art, Made::Card)
}

fn made_art(art: u8, kind: Made) -> Node {
    let ready = made(art, kind);
    let loaded = ready.map(|r| r.is_some());
    let shown = Anim::new(if loaded.get_untracked() { 1. } else { 0. });
    watch(loaded, move |loaded| shown.go(if loaded.get() { 1. } else { 0. }, 0.2));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .opacity(computed(move |_| shown.get()))
        .children(keyed(ready, |ready| match ready {
            Some((texture, region)) => image(texture.clone())
                .region(*region)
                .object_cover()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .into_node(),
            None => flexbox().into_node(),
        }))
        .into_node()
}

/// A chart card's darkening over its cover, toward the title at its
/// bottom (the song screen's art meets a card through the same).
pub fn card_shade() -> Brush {
    mue_macroquad::paint::shader::linear_gradient(
        (0.5, 0.),
        (0.5, 1.),
        [
            mue_macroquad::paint::shader::ColorStop::new(0., Color::new(0., 0., 0., 0.15)),
            mue_macroquad::paint::shader::ColorStop::new(0.45, Color::new(0., 0., 0., 0.3)),
            mue_macroquad::paint::shader::ColorStop::new(1., Color::new(0., 0., 0., 0.88)),
        ],
    )
}

/// A chart's cover filling its parent: a demo chart's art, or its
/// illustration (the small version unless `full`), over a quiet
/// placeholder while it loads.
pub fn cover(chart: &Chart, full: bool) -> Node {
    match &chart.cover {
        Cover::Art(k) => art(*k, full),
        Cover::Url(url) => {
            // The full picture comes in over the thumbnail the card already
            // showed, not over grey.
            let thumbnail = net::thumbnail(url);
            let full = full.then(|| net::image(url, 1600));
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .background(Brush::Solid(Color::from_rgba(40, 46, 58, 255)))
                .children(std::iter::once(fade_in_image(thumbnail)).chain(full.map(fade_in_image)).collect::<Vec<_>>())
                .into_node()
        }
    }
}

/// `texture` filling its parent once it has loaded, fading in over 0.2 s
/// (at once when it was loaded already), so a picture never pops in.
fn fade_in_image(texture: ReadSignal<Option<mue_macroquad::paint::shader::SharedTexture>>) -> Node {
    let ready = texture.map(|t| t.is_some());
    let shown = super::Anim::new(if ready.get_untracked() { 1. } else { 0. });
    watch(ready, move |ready| shown.go(if ready.get() { 1. } else { 0. }, 0.2));
    let opacity = computed(move |_| shown.get());
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; opacity: {opacity}; })
        .children(keyed(texture, |texture| match texture {
            Some(texture) => image(texture.clone())
                .object_cover()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .into_node(),
            None => flexbox().into_node(),
        }))
        .into_node()
}

/// A chart's cover blurred (on a worker), once it is ready.
fn blurred_texture(chart: &Chart) -> ReadSignal<Option<mue_macroquad::paint::shader::SharedTexture>> {
    match &chart.cover {
        Cover::Art(art) => made_texture(*art, Made::Blurred),
        Cover::Url(url) => net::blurred(&format!("{url}.thumbnail"), 480),
    }
}

/// A chart's cover filling its parent, blurred as Phira's ending screen
/// blurs it and darkened by `darken` (0 none, 1 black): the illustration
/// is blurred once on a worker, and the darkening is the quad's color, so
/// drawing it is one textured quad, with no dark layer filled over it.
pub fn blurred_cover(chart: &Chart, darken: f32) -> Node {
    let k = (1. - darken).clamp(0., 1.);
    let texture = blurred_texture(chart);
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; overflow: hidden; })
        .background(Brush::Solid(Color::new(30. / 255. * k, 34. / 255. * k, 44. / 255. * k, 1.)))
        .children(keyed(texture, move |texture| match texture {
            Some(texture) => image(texture.clone())
                .object_cover()
                .color(Brush::Solid(Color::new(k, k, k, 1.)))
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .into_node(),
            None => flexbox().into_node(),
        }))
        .into_node()
}

/// A chart's cover as frosted glass behind a list row: blurred (once, on
/// a worker), darkened and a little see-through, fading in once loaded.
pub fn cover_glass(chart: &Chart) -> Node {
    let tint = Brush::Solid(Color::new(0.4, 0.4, 0.4, 0.88));
    let texture = blurred_texture(chart);
    let ready = texture.map(|t| t.is_some());
    let shown = Anim::new(if ready.get_untracked() { 1. } else { 0. });
    watch(ready, move |ready| shown.go(if ready.get() { 1. } else { 0. }, 0.2));
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; overflow: hidden; })
        .opacity(computed(move |_| shown.get()))
        .children(keyed(texture, move |texture| match texture {
            Some(texture) => image(texture.clone())
                .object_cover()
                .color(tint.clone())
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .into_node(),
            None => flexbox().into_node(),
        }))
        .into_node()
}

/// A plain round avatar: the player's picture, or Phira's user icon on a
/// dark circle.
pub fn avatar(picture: Option<Rc<str>>, radius: f32) -> Node {
    let frame = flexbox()
        .style(style! {
            align-items: center; justify-content: center; flex-shrink: 0; overflow: hidden;
            border-radius: 999px;
        })
        .width(radius * 2.)
        .height(radius * 2.)
        .background(Brush::Solid(Color::from_rgba(58, 66, 80, 255)))
        .outline(px(1.), paper(0.18), px(-1.));
    let fallback = move || glyph(&icons().user, radius * 1.1, paper(0.75));
    match picture {
        Some(url) => frame
            .children(keyed(net::image(&url, 256), move |texture| match texture {
                Some(texture) => image(texture.clone())
                    .object_cover()
                    .style(style! { width: 100%; height: 100%; })
                    .into_node(),
                None => fallback(),
            }))
            .into_node(),
        None => frame.children(fallback()).into_node(),
    }
}

/// The avatar of player `id`, once loaded; tapping it opens their profile.
pub fn player_avatar(id: i32, radius: f32) -> Node {
    let user = data::user(id);
    card()
        .style(style! { border-radius: 999px; flex-shrink: 0; })
        .on_activate(move || super::profile::open(id))
        .children(keyed(user.map(|u| u.ready().and_then(|u| u.avatar.clone())), move |picture| {
            avatar(picture.as_deref().map(Rc::from), radius)
        }))
        .into_node()
}

/// A player's name, once loaded; tapping it opens their profile.
pub fn player_name(id: i32, size: f32) -> mue_macroquad::node::TextBuilder {
    let user = data::user(id);
    label(
        user.map(move |u| match u {
            Load::Ready(user) => Rc::<str>::from(user.name.as_str()),
            Load::Loading => Rc::from("…"),
            Load::Failed(_) => Rc::from(format!("#{id}")),
        }),
        size,
    )
}

/// "IN Lv.14" on its class color, optionally followed by the difficulty
/// ("14.6") on the difficulty scale's color, the two blending across a
/// slanted band; white text on both (SP's name in the rainbow), the fills
/// deepened where they are too light for it.
pub fn level_pill(chart: &Chart, size: f32, with_difficulty: bool) -> Node {
    let class = data::deepen(class_color(&chart.class), PILL_LIGHTNESS);
    let height = size * 0.9375;
    let band = SlantBand::new(height);
    let gap = size * 0.3;
    let segment = |text: Rc<str>, fill: Option<Color>, ink: Brush, left: f32, right: f32, blend: Option<Node>| {
        // Onest has no CJK: such levels use the CJK face, whose metrics
        // differ, so either face is centered on the pill's own line height.
        let words = if text.is_ascii() { bold(text, size) } else { label(text, size * 0.92).font_weight(cosmic_text::Weight::BOLD) };
        flexbox()
            .style(style! { flex-direction: row; align-items: center; justify-content: center; })
            .style(style! { position: relative; padding-left: {px(left)}; padding-right: {px(right)}; })
            .background(fill.map_or(Brush::Solid(Color::new(0., 0., 0., 0.)), Brush::Solid))
            .children(blend.into_iter().chain([words.color(ink).line_height(height).into_node()]).collect::<Vec<_>>())
            .into_node()
    };
    let white = paper(1.);
    let ends = size * 0.5;
    let inner = band.lean * 0.5 + gap;
    let level = chart.level_text();
    // SP's name is the rainbow on its black.
    let level_ink = if chart.class.as_ref() == "SP" { data::class_brush("SP") } else { white.clone() };
    let parts = if with_difficulty {
        // The band, drawn under the level's text, runs on under the
        // difficulty's to the pill's end, so it may be wider than the gap.
        let scale = data::deepen(difficulty_color(chart.difficulty), PILL_LIGHTNESS);
        vec![
            segment(level, Some(class), level_ink, ends, inner, Some(band.node(class, scale))),
            segment(Rc::from(format!("{:.1}", chart.difficulty)), None, white, inner, ends, None),
        ]
    } else {
        vec![segment(level, Some(class), level_ink, ends, ends, None)]
    };
    flexbox()
        .style(style! { flex-direction: row; overflow: hidden; flex-shrink: 0; border-radius: 999px; })
        .height(height)
        .children(parts)
        .into_node()
}

/// The difficulty scale as a 7 px bar with a marker at `difficulty`, laid
/// out as the color scale is; past its end the marker creeps along a short
/// black tail, so even absurd constants stay on it.
pub fn difficulty_bar(difficulty: f32) -> FlexboxBuilder {
    use mue_macroquad::paint::shader::{ColorStop, linear_gradient};
    let stops = (0..=72).map(|k| {
        let at = k as f32 / 72.;
        ColorStop::new(at, difficulty_color(bar_difficulty(at)))
    });
    let marker = bar_position(difficulty);
    flexbox().style(style! { position: relative; flex-direction: row; flex-shrink: 0; height: 7px; }).children((
        flexbox().style(style! { width: 100%; height: 100%; border-radius: 999px; }).background(linear_gradient((0., 0.5), (1., 0.5), stops.collect::<Vec<_>>())),
        // Shifted back by its own width as it goes, so it never hangs past either end.
        flexbox()
            .style(style! { position: absolute; border-radius: 999px; background: #ffffff; })
            .style(style! { left: {percent(marker * 100.)}; top: -4px; width: 4px; height: 15px; })
            .transform_list(Transform(vec![TransformOp::Translate(percent(-100. * marker), px(0.))])),
    ))
}

/// Where along [`difficulty_bar`] `difficulty` sits, from 0 to 1: the
/// color scale up to [`BAR_TAIL`], then the tail.
fn bar_position(difficulty: f32) -> f32 {
    if difficulty <= data::SCALE_END {
        data::scale_position(difficulty) * BAR_TAIL
    } else {
        BAR_TAIL + (1. - BAR_TAIL) * (difficulty - data::SCALE_END) / (difficulty - data::SCALE_END + 8.)
    }
}

/// The difficulty at `position` along the bar; the inverse of [`bar_position`].
fn bar_difficulty(position: f32) -> f32 {
    if position <= BAR_TAIL {
        data::scale_difficulty(position / BAR_TAIL)
    } else {
        let u = ((position - BAR_TAIL) / (1. - BAR_TAIL)).min(0.99);
        data::SCALE_END + 8. * u / (1. - u)
    }
}

/// Where the color scale ends along the bar; the rest is the tail.
const BAR_TAIL: f32 = 0.94;

/// The most OKLCH lightness a level pill's fill keeps, so white text reads
/// on yellow and lime.
const PILL_LIGHTNESS: f32 = 0.7;

/// The band where a level pill's two colors meet: a soft blend along a
/// line leaning [`SlantBand::ANGLE`] from upright, centered on the edge
/// between the two segments.
struct SlantBand {
    height: f32,
    /// How far the line leans across the pill's height.
    lean: f32,
    /// The band's width: the lean plus the blend's width across a row.
    width: f32,
}

impl SlantBand {
    const ANGLE: f32 = 30f32.to_radians();
    /// The blend's width across the line, in pill heights.
    const SOFTNESS: f32 = 2.4;
    /// How far the fill runs on past the band, beyond any difficulty's text;
    /// the pill clips the rest.
    const RUN_ON: f32 = 240.;

    fn new(height: f32) -> Self {
        let lean = height * Self::ANGLE.tan();
        Self { height, lean, width: lean + height * Self::SOFTNESS / Self::ANGLE.cos() }
    }

    /// A box at the right edge of the segment it is in: `from` left of the
    /// line, then `to` to the box's far end, past the next segment.
    fn node(&self, from: Color, to: Color) -> Node {
        use mue_macroquad::paint::shader::{ColorStop, linear_gradient};
        let (across, down) = (Self::ANGLE.cos(), Self::ANGLE.sin());
        let half = self.height * Self::SOFTNESS * 0.5;
        // The gradient runs across the line through the box's middle; its
        // ends are fractions of the box, its direction is in pixels.
        let full = self.width + Self::RUN_ON;
        let at = |sign: f32| ((self.width * 0.5 + sign * across * half) / full, (self.height * 0.5 + sign * down * half) / self.height);
        let stops = (0..=6).map(|k| {
            let t = k as f32 / 6.;
            ColorStop::new(t, data::mix_oklch(from, to, t * t * (3. - 2. * t)))
        });
        flexbox()
            .style(style! { position: absolute; top: 0px; right: {px(self.width * 0.5 - full)}; pointer-events: none; })
            .width(full)
            .height(self.height)
            .background(linear_gradient(at(-1.), at(1.), stops.collect::<Vec<_>>()))
            .into_node()
    }
}

/// A chart's review state: Ranked in the chosen style, the others outlined.
pub fn state_badge(state: State, size: f32) -> Node {
    let (background, foreground, outline) = match state {
        State::Ranked => (paper(1.), chosen_text(), None),
        State::Special => (dim(0.35), paper(1.), Some(Color::from_rgba(0xB4, 0x6C, 0xF0, 255))),
        State::Unstable => (dim(0.35), paper(0.8), Some(Color::new(1., 1., 1., 0.55))),
        State::Unreviewed => (dim(0.35), paper(0.6), Some(Color::new(1., 1., 1., 0.3))),
    };
    let mut badge = flexbox()
        .style(style! { align-items: center; justify-content: center; flex-shrink: 0; border-radius: 999px; })
        .style(style! { padding: {(px(size * 0.35), px(0.))}; })
        .height(size * 0.9375)
        .background(background);
    if let Some(color) = outline {
        badge = badge.outline(px(1.), Brush::Solid(color), px(-1.));
    }
    badge
        .children(bold(state.text(), size * 0.92).color(foreground).line_height(size * 0.9375))
        .into_node()
}

/// Phira's rank badge for a grade, `side` px square.
pub fn rank_badge(grade: Grade, side: f32) -> Node {
    // White on a card's art, the theme's ink in a list on the page.
    glyph(&icons().ranks[grade.badge()], side, super::text_color())
}

/// A star icon, centered on the line, and the rating out of 5; with
/// `votes`, the vote count after it. Unrated charts show a dash.
pub fn rating(chart: &Chart, size: f32, votes: bool) -> Node {
    let side = size * 0.75;
    let mut row: Vec<Node> = vec![
        glyph(&icons().star, side, Brush::Solid(Color::from_rgba(0xFF, 0xD5, 0x6A, 255))),
        label(
            Rc::<str>::from(chart.rating.map_or("–".to_string(), |r| format!("{r:.1}"))),
            size,
        )
        .color(paper(0.85))
        .into_node(),
    ];
    if votes && chart.votes > 0 {
        row.push(label(data::compact(chart.votes as u64), size).color(paper(0.5)).into_node());
    }
    flexbox()
        .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; })
        .gap(size * 0.15)
        .children(row)
        .into_node()
}

/// A strip along a card's left edge: gold for an all perfect, blue for a
/// full combo, faint for a clear, nothing before the first play. Tracked.
pub fn clear_strip(chart: i32, width: f32) -> Node {
    let clear = computed(move |_| data::best(chart).map(|best| Clear::of(&best)));
    flexbox()
        .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; pointer-events: none; })
        .width(width)
        .background(clear.map(|clear| Brush::Solid(clear.map_or(Color::TRANSPARENT, Clear::color))))
        .into_node()
}

/// A 40 %-black panel, Phira's surface.
pub fn panel() -> FlexboxBuilder {
    flexbox().style(style! {
        flex-direction: column;
        border-radius: 7px;
        background: {shade(0.4)};
    })
}

/// A pressable surface that ripples and shrinks a little, as Phira's
/// buttons do.
pub fn card() -> RippleSurface {
    ripple_surface().ripple_color(ink(1.)).style(style! {
        transition: 160ms ease-out;
        pressed { transform: scale(0.97); }
    })
}

/// A Phira icon or a playground icon, `side` px square.
pub fn icon(name: &str, side: f32, tint: impl Into<Prop<Brush>>) -> Node {
    ico(name).size(side).color(tint).style(style! { flex-shrink: 0; }).into_node()
}

/// A round icon button.
pub fn icon_button(name: &str, side: f32, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .width(side)
        .height(side)
        .background(shade(0.4))
        .on_activate(action)
        .children(icon(name, side * 0.5, ink(0.95)))
        .into_node()
}

/// Grid or rows: two icons in a pill, the chosen one white.
pub fn mode_switch(mode: Signal<usize>) -> Node {
    flexbox()
        .style(style! { flex-direction: row; flex-shrink: 0; border-radius: 999px; })
        .style(style! { padding: 2px; gap: 2px; })
        .background(Brush::Solid(Color::new(1., 1., 1., 0.07)))
        .children(
            ["grid", "list"]
                .into_iter()
                .enumerate()
                .map(|(k, name)| {
                    let on = mode.map(move |m| m == k);
                    card()
                        .style(style! { align-items: center; justify-content: center; border-radius: 999px; transition: 160ms ease-out; width: 28px; height: 24px; })
                        .background(on.map(|on| if on { ink(1.) } else { shade(0.) }))
                        .on_activate(move || mode.set(k))
                        .children(icon(name, 13., on.map(|on| if on { on_accent() } else { ink(0.8) })))
                        .into_node()
                })
                .collect::<Vec<_>>(),
        )
        .into_node()
}

/// A switch: a short track with a knob, quiet while off and white while on.
pub fn switch(on: Signal<bool>) -> Node {
    let track = on.map(|on| if on { ink(0.92) } else { ink(0.16) });
    // On, the knob takes the color of text on the accent, so it shows on
    // the white track of the dark theme and the dark one of the light.
    let knob = on.map(|on| if on { on_accent() } else { ink(0.7) });
    card()
        .style(style! {
            flex-shrink: 0; border-radius: 999px;
            transition: 180ms ease-out;
            width: 45px; height: 25px;
        })
        .background(track)
        .on_activate(move || on.toggle())
        .children(
            flexbox()
                .style(style! { position: absolute; border-radius: 999px; transition: 180ms ease-out; top: 3px; })
                .inset_left(on.map(|on| px(if on { 24. } else { 3. })))
                .width(18.)
                .height(18.)
                .background(knob),
        )
        .into_node()
}

/// A toggle chip: dark when off, the white chosen style when on.
pub fn chip(text: impl Into<Prop<Rc<str>>>, on: Signal<bool>, dot: Option<Brush>) -> Node {
    let text: Prop<Rc<str>> = text.into();
    chip_with(*on, move || on.toggle(), move |ink_of, _| {
        let mut row: Vec<Node> = Vec::new();
        if let Some(brush) = dot {
            row.push(
                flexbox()
                    .style(style! { border-radius: 999px; flex-shrink: 0; width: 8px; height: 8px; })
                    .background(brush)
                    .into_node(),
            );
        }
        row.push(label(text, 19.).color(ink_of).into_node());
        row
    })
}

/// A [`chip`] with an icon before its name.
pub fn icon_chip(name: &'static str, text: impl Into<Prop<Rc<str>>>, on: Signal<bool>) -> Node {
    let text: Prop<Rc<str>> = text.into();
    chip_with(*on, move || on.toggle(), move |ink_of, _| vec![icon(name, 15., ink_of.clone()), label(text, 19.).color(ink_of).into_node()])
}

/// A chip that is one of a choice: white while `on`; pressing it runs
/// `choose`.
pub fn choice_chip(text: impl Into<Prop<Rc<str>>>, on: ReadSignal<bool>, choose: impl Fn() + 'static) -> Node {
    let text: Prop<Rc<str>> = text.into();
    chip_with(on, choose, move |ink_of, _| vec![label(text, 19.).color(ink_of).into_node()])
}

/// The chip every choice, filter, and toggle is drawn as: 31 px tall,
/// dark when off and white while `on`. `parts` builds what it holds from
/// the text's ink and a quieter ink for secondary text (a count), both
/// following `on`.
pub fn chip_with(on: ReadSignal<bool>, run: impl Fn() + 'static, parts: impl FnOnce(Prop<Brush>, Prop<Brush>) -> Vec<Node>) -> Node {
    let main = on.map(|on| if on { on_accent() } else { ink(0.8) });
    let quiet = on.map(|on| if on { on_accent() } else { ink(0.5) });
    card()
        .style(style! {
            flex-direction: row; align-items: center; flex-shrink: 0;
            border-radius: 999px; transition: 140ms ease-out;
            background: {on.map(|on| if on { ink(1.) } else { ink(0.07) })};
        })
        .style(style! { gap: 4px; padding: 0px 10px; height: 31px; })
        .on_activate(run)
        .children(parts(main.into(), quiet.into()))
        .into_node()
}

/// A bar or highlight that follows the chosen one of `handles` (laid out
/// in `row`): it slides there in 0.3 s when the choice changes, and jumps
/// when the layout moves them (the first layout, a new window size). With
/// nothing chosen it shrinks away. The position and width, in pixels from
/// the row's left, an update to run every frame, and where each handle lies.
pub fn follower(row: NodeHandle, handles: Rc<[NodeHandle]>, selected: ReadSignal<Option<usize>>) -> (super::Anim, super::Anim, impl Fn(&f32) + 'static, impl Fn(usize) -> Option<(f32, f32)> + Clone + 'static) {
    let x = super::Anim::new(0.);
    let w = super::Anim::new(0.);
    let place = move |k: usize| -> Option<(f32, f32)> {
        let (r, b) = (row.rect()?, handles.get(k)?.rect()?);
        // Not laid out yet.
        (b.w > 0.5).then_some((b.x - r.x, b.w))
    };
    let target = Rc::new(std::cell::Cell::new(None::<(f32, f32)>));
    {
        let (place, target) = (place.clone(), target.clone());
        watch(selected, move |selected| {
            let Some(k) = selected.get() else {
                w.go(0., 0.2);
                target.set(None);
                return;
            };
            let Some(to) = place(k) else { return };
            let time = if target.get().is_some() { 0.3 } else { 0. };
            x.go(to.0, time);
            w.go(to.1, time);
            target.set(Some(to));
        });
    }
    let update = {
        let place = place.clone();
        move |_: &f32| {
            let Some(to) = selected.get_untracked().and_then(&place) else { return };
            if target.get().is_none_or(|(tx, tw)| (tx - to.0).abs() > 0.5 || (tw - to.1).abs() > 0.5) {
                x.go(to.0, 0.);
                w.go(to.1, 0.);
                target.set(Some(to));
            }
        }
    };
    (x, w, update, place)
}

/// How much of the span `(px, pw)` the span `(hx, hw)` covers, 0 to 1.
pub fn coverage((px, pw): (f32, f32), hx: f32, hw: f32) -> f32 {
    ((px + pw).min(hx + hw) - px.max(hx)).max(0.) / pw.max(1.)
}

/// A choice among `options`: a pill sized to its labels (in a column, put
/// it in a row so it is not stretched), the white highlight sliding to the
/// chosen one and each label darkening as the highlight covers it.
pub fn segmented<T: Copy + PartialEq + 'static>(options: Vec<(Prop<Rc<str>>, T)>, value: Signal<T>, size: f32) -> Node {
    segmented_with(options.into_iter().map(|(name, v)| (Face::Text(name), v)).collect(), value, size)
}

/// A [`segmented`] choice shown as icons (by name), `size` px, for a
/// narrow row where words would not fit.
pub fn segmented_icons<T: Copy + PartialEq + 'static>(options: Vec<(&'static str, T)>, value: Signal<T>, size: f32) -> Node {
    segmented_with(options.into_iter().map(|(name, v)| (Face::Icon(name), v)).collect(), value, size)
}

/// What a segment shows.
enum Face {
    Text(Prop<Rc<str>>),
    Icon(&'static str),
}

fn segmented_with<T: Copy + PartialEq + 'static>(options: Vec<(Face, T)>, value: Signal<T>, size: f32) -> Node {
    let row = NodeHandle::new();
    let handles: Rc<[NodeHandle]> = options.iter().map(|_| NodeHandle::new()).collect();
    let values: Rc<[T]> = options.iter().map(|(_, v)| *v).collect();
    let chosen = computed(move |_| {
        let v = value.get();
        values.iter().position(|o| *o == v)
    });
    let (x, w, update, place) = follower(row, handles.clone(), chosen);
    let cells = options
        .into_iter()
        .enumerate()
        .map(|(k, (face, option))| {
            let place = place.clone();
            let covered = computed(move |_| {
                let (hx, hw) = (x.get(), w.get());
                place(k).map_or(if chosen.get() == Some(k) { 1. } else { 0. }, |p| coverage(p, hx, hw))
            });
            let (on, off) = (on_accent(), ink(0.8));
            let tint = covered.map(move |c| match (on.clone(), off.clone()) {
                (Brush::Solid(a), Brush::Solid(b)) => {
                    let mix = |p: f32, q: f32| q + (p - q) * c;
                    Brush::Solid(Color::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a)))
                }
                (a, b) => if c > 0.5 { a } else { b },
            });
            let (pad, content) = match face {
                Face::Text(name) => (size * 0.5625, label(name, size).color(tint).into_node()),
                Face::Icon(name) => (size * 0.5, icon(name, size, tint)),
            };
            card()
                .node_handle(handles[k])
                .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
                .style(style! { padding: {(px(pad), px(0.))}; })
                .height(size * 1.375)
                .on_activate(move || value.set(option))
                .children(content)
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .node_handle(row)
        .style(style! { position: relative; flex-direction: row; flex-shrink: 0; border-radius: 999px; })
        .style(style! { padding: 2px; gap: 2px; })
        .background(ink(0.07))
        .on_update(update)
        .children((
            flexbox()
                .style(style! { position: absolute; border-radius: 999px; pointer-events: none; })
                .style(style! { top: 2px; bottom: 2px; box-shadow: 0px 1px 4px rgba(0, 0, 0, 0.3); })
                .background(ink(1.))
                .opacity(computed(move |_| if w.get() > 0. { 1. } else { 0. }))
                .inset_left(computed(move |_| px(x.get())))
                .width(computed(move |_| px(w.get()))),
            cells,
        ))
        .into_node()
}

/// A loading placeholder `width` by `height` px, with a shimmer.
pub fn skeleton(width: Option<f32>, height: f32) -> Node {
    let mut block = flexbox()
        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; })
        .radius(height.min(7.))
        .height(height)
        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)));
    block = match width {
        Some(width) => block.width(width),
        None => block.style(style! { width: 100%; }),
    };
    block.children(shimmer().color(Color::new(1., 1., 1., 0.12))).into_node()
}

/// A loading placeholder filling its parent, for one sized by the window.
pub fn skeleton_fill() -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; overflow: hidden; })
        .radius(7.)
        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)))
        .children(shimmer().color(Color::new(1., 1., 1., 0.12)))
        .into_node()
}

/// A round loading placeholder.
pub fn skeleton_circle(radius: f32) -> Node {
    flexbox()
        .style(style! { position: relative; overflow: hidden; flex-shrink: 0; border-radius: 999px; })
        .width(radius * 2.)
        .height(radius * 2.)
        .background(Brush::Solid(Color::new(1., 1., 1., 0.08)))
        .children(shimmer().color(Color::new(1., 1., 1., 0.12)))
        .into_node()
}

/// A vertical list that fades its edges where more lies beyond.
pub fn fade_scroll() -> ScrollAreaBuilder {
    scroll_area().options(ScrollOptions { touch: true, scrollbars: false, fade_edges: 28., ..Default::default() })
}

/// A round Back to Top button for the scroll area `handle` drives, at the
/// bottom right of its parent (put it beside the area, over it). It shows
/// once the list is a screen down, and goes near the top or while its own
/// scroll to the top runs.
pub fn back_to_top(handle: ScrollAreaHandle) -> Node {
    let shown = signal(false);
    // Set while its own scroll to the top runs.
    let returning = Rc::new(std::cell::Cell::new(false));
    let back = returning.clone();
    let area = NodeHandle::new();
    flexbox()
        .node_handle(area)
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .on_update({
            let handle = handle.clone();
            move |_: &f32| {
                let y = handle.offset().y;
                let screen = area.rect().map_or(0., |r| r.h);
                if y < screen {
                    returning.set(false);
                }
                let show = !returning.get() && screen > 0. && y >= screen;
                if show != shown.get_untracked() {
                    shown.set(show);
                }
            }
        })
        .children(
            // Placed here: presence wraps what it shows.
            flexbox()
                .style(style! { position: absolute; right: 17px; bottom: 17px; })
                .children(presence(shown, move || {
                let handle = handle.clone();
                let back = back.clone();
                acrylic()
                    .style(style! { border-radius: 999px; width: 50px; height: 50px; })
                    .children(
                        card()
                            .style(style! { width: 100%; height: 100%; align-items: center; justify-content: center; border-radius: 999px; })
                            .on_activate(move || {
                                back.set(true);
                                handle.scroll_to_top(true);
                                shown.set(false);
                            })
                            .children(icon("arrow-up", 22., ink(0.95))),
                    )
            })
            .animation(PresenceAnimation::fade().scale(0.8).slide(0., 12.))
            .transition(mue_macroquad::motion::transition::Transition::ease_out(0.2))),
        )
        .into_node()
}

/// A small muted caption over a value or a group.
pub fn caption(text: impl Into<Prop<Rc<str>>>) -> mue_macroquad::node::TextBuilder {
    label(text, 16.).color(ink(0.55))
}

/// A muted caption over a value in Phira's score digits.
pub fn stat(name: impl Into<Prop<Rc<str>>>, value: impl Into<Prop<Rc<str>>>, size: f32) -> Node {
    flexbox()
        .style(style! { flex-direction: column; min-width: 0px; gap: 2px; })
        .children((caption(name), super::bold(value, size)))
        .into_node()
}

/// A full-width message with an icon, for an empty or failed list.
pub fn notice(icon_name: &str, text: impl Into<Prop<Rc<str>>>) -> Node {
    flexbox()
        .style(style! { flex-direction: column; align-items: center; justify-content: center; width: 100%; })
        .style(style! { gap: 9px; padding: 22px; })
        .children((icon(icon_name, 34., ink(0.5)), label(text, 22.).color(ink(0.6)).text_wrap(true).style(style! { text-align: center; })))
        .into_node()
}

/// A slider over `min..=max` (both may change) in `step`s: a thin track,
/// the filled part white, and a white knob. Dragging anywhere on it moves
/// the value.
pub fn range_slider(value: Signal<f32>, min: impl Into<Prop<f32>>, max: impl Into<Prop<f32>>, step: f32) -> Node {
    use mue_macroquad::input::pointer::PointerAction;
    let (min, max): (Prop<f32>, Prop<f32>) = (min.into(), max.into());
    let track = NodeHandle::new();
    let dragging = Rc::new(std::cell::Cell::new(false));
    let set_from = move |x: f32| {
        let Some(rect) = track.rect() else { return };
        let (lo, hi) = (min.get_untracked(), max.get_untracked().max(min.get_untracked()));
        let t = ((x - rect.x) / rect.w.max(1.)).clamp(0., 1.);
        let v = lo + ((t * (hi - lo)) / step).round() * step;
        value.set(v.min(hi).max(lo));
    };
    let fraction = computed(move |_| {
        let (lo, hi) = (min.get(), max.get());
        if hi <= lo { 1. } else { ((value.get() - lo) / (hi - lo)).clamp(0., 1.) }
    });
    flexbox()
        .node_handle(track)
        .style(style! { position: relative; justify-content: center; flex: 1; min-width: 0px; height: 28px; })
        .on_pointer_event(move |event| match event.action() {
            PointerAction::Down => {
                dragging.set(true);
                set_from(event.position().x);
            }
            PointerAction::Move if dragging.get() => set_from(event.position().x),
            PointerAction::Up | PointerAction::Cancel => dragging.set(false),
            _ => {}
        })
        .children((
            flexbox()
                .style(style! { position: absolute; left: 0px; right: 0px; border-radius: 999px; top: 12px; height: 4px; })
                .background(ink(0.16)),
            flexbox()
                .style(style! { position: absolute; left: 0px; border-radius: 999px; top: 12px; height: 4px; })
                .width(fraction.map(|f| percent(f * 100.)))
                .background(ink(0.85)),
            flexbox()
                .style(style! { position: absolute; border-radius: 999px; box-shadow: 0px 1px 4px rgba(0, 0, 0, 0.6); })
                .style(style! { margin-left: -8px; })
                .inset_left(fraction.map(|f| percent(f * 100.)))
                .inset_top(6.)
                .width(16.)
                .height(16.)
                .background(ink(1.)),
        ))
        .into_node()
}

/// A dialog: a sheet `width` px wide over a darkened screen, with an
/// icon and title, a close button, and `content`. It scales up and fades
/// in while `open`, and back out. Tapping outside, or Close, runs
/// `dismiss`.
/// Acrylic: the glass every layer above the page shares (dropdowns,
/// dialogs, toasts, the song screen's panel). What lies below shows
/// through blurred under a dark tint, with a hairline edge and a soft
/// shadow, so every raised layer reads as one material. In low quality
/// it is a solid panel: no blur, no shadow.
pub fn acrylic() -> FlexboxBuilder {
    if super::theme::low_quality() {
        return flexbox().background(super::surface(1.)).outline(px(1.), super::line(), px(-1.));
    }
    flexbox()
        .style(style! { backdrop-filter: blur(26px); })
        .background(super::acrylic_tint(1.))
        .outline(px(1.), super::line(), px(-1.))
        .box_shadow(mue_macroquad::BoxShadows::elevation(16.))
}

/// The toast's glass: dark in the light theme too, since a small black
/// pill reads at once over a light page, where pale glass with pale text
/// and a wide shadow turned into a gray smudge. Frosted like `acrylic`.
pub fn dark_acrylic() -> FlexboxBuilder {
    let tint = super::theme::dark("acrylic");
    if super::theme::low_quality() {
        return flexbox().background(Brush::Solid(super::theme::dark("surface"))).outline(px(1.), super::paper(0.1), px(-1.));
    }
    flexbox()
        .style(style! { backdrop-filter: blur(26px); })
        .background(Brush::Solid(Color { a: 0.82, ..tint }))
        .outline(px(1.), super::paper(0.1), px(-1.))
        .box_shadow(mue_macroquad::BoxShadows::from([mue_macroquad::BoxShadow::new(0., 4., 14., Color::new(0., 0., 0., 0.28))]))
}

/// The panel of a dropdown: acrylic, rounded.
pub fn overlay_panel() -> FlexboxBuilder {
    acrylic().style(style! { flex-direction: column; border-radius: 7px; })
}

/// `trigger` with a panel that drops down from it into the overlay layer
/// (above every list and clip), `width` px wide. Pressing the trigger
/// toggles `open`; pressing outside the panel, or Back, closes it. The
/// panel opens downward when it fits there, else upward when it fits
/// there, else downward, scrolling what the room does not hold.
pub fn dropdown(
    trigger: impl IntoNode,
    open: Signal<bool>,
    width: f32,
    content: impl FnOnce() -> Node + 'static,
) -> Node {
    use mue_macroquad::{input::{back::use_back_handler, pointer::use_pointer_down_observer}, overlay::layer::{Layer, teleport}};
    let anchor = NodeHandle::new();
    let panel = NodeHandle::new();
    let list = NodeHandle::new();
    // Where the panel opens and how tall it may be, from the list's whole
    // height (the panel's own is capped by the last choice).
    let fit = signal((true, f32::INFINITY));
    let viewport = mue_macroquad::app::viewport::use_viewport();
    use_back_handler(open, move || open.set(false));
    // The panel is in the overlay layer, not under the page: it closes when
    // the page changes or a song screen opens.
    let s = super::shell();
    watch(computed(move |_| (s.stack.get_clone().len(), s.song.get())), move |_| open.set(false));
    use_pointer_down_observer(move |_, path| {
        let inside = |handle: NodeHandle| handle.get_untracked().is_some_and(|node| path.iter().any(|hit| node.contains(*hit)));
        if inside(anchor) {
            open.toggle();
        } else if open.get_untracked() && !inside(panel) {
            open.set(false);
        }
    });
    let mut content = Some(content);
    let layer = teleport(Layer::Dropdown, move || {
        presence(open, move || {
            let content = content.take();
            let placement = fit.map(|(down, _)| if down { Placement::BottomEnd } else { Placement::TopEnd });
            let room = fit.map(|(_, room)| if room.is_finite() { px(room) } else { mue_macroquad::style::Size::Auto });
            let content = content.map_or_else(|| flexbox().into_node(), |content| content());
            anchored(anchor).placement(placement).flip(false).offset(DROP_GAP).children(
                overlay_panel()
                    .node_handle(panel)
                    .width(width)
                    .style(style! { max-height: {room}; })
                    .on_tap(|_| {})
                    .children(
                        fade_scroll()
                            .style(style! { flex-shrink: 1; min-height: 0px; })
                            .children(flexbox().node_handle(list).style(style! { flex-direction: column; flex-shrink: 0; }).children(content)),
                    ),
            )
        })
        .keep_mounted(true)
        .animation(PresenceAnimation::fade().slide(0., -8.))
        .transition(mue_macroquad::motion::transition::Transition::ease_out(0.18))
    });
    flexbox()
        .node_handle(anchor)
        .style(style! { flex-direction: row; flex-shrink: 0; })
        .on_update(move |_: &f32| {
            let (Some(at), Some(whole)) = (anchor.rect(), list.rect()) else {
                return;
            };
            let edge = DROP_GAP + DROP_MARGIN;
            let below = viewport.get_untracked().height - at.bottom() - edge;
            let above = at.y - edge;
            // Down when it fits, else up when it fits there, else down,
            // scrolling.
            let down = whole.h <= below || whole.h > above;
            let next = (down, if down { below } else { above }.max(0.));
            if fit.get_untracked() != next {
                fit.set(next);
            }
        })
        .children((trigger.into_node(), layer))
        .into_node()
}

/// The gap between a dropdown's trigger and its panel.
const DROP_GAP: f32 = 7.;
/// The least room a dropdown's panel leaves to the window's edge.
const DROP_MARGIN: f32 = 8.;

/// A vote's two sides, counted in dots: on the left `left`'s votes (one
/// filled dot each, in its color), on the right `right`'s, each padded with
/// hollow dots up to `need` (the votes that decide it; 0 for none), and its
/// count under its name.
pub fn tally(left: (Prop<Rc<str>>, ReadSignal<Vec<Color>>), right: (Prop<Rc<str>>, ReadSignal<Vec<Color>>), need: usize) -> Node {
    let side = move |(name, votes): (Prop<Rc<str>>, ReadSignal<Vec<Color>>), end: bool| {
        let dots = keyed(votes, move |votes| {
            let shown = votes.len().max(need);
            let dots = (0..shown).map(|i| {
                let dot = flexbox().style(style! { border-radius: 999px; flex-shrink: 0; width: 10px; height: 10px; });
                match votes.get(i) {
                    Some(&color) => dot.background(Brush::Solid(color)),
                    None => dot.outline(px(1.5), ink(0.3), px(-1.5)),
                }
                .into_node()
            });
            let mut dots: Vec<Node> = dots.collect();
            if end {
                dots.reverse();
            }
            flexbox().style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 4px; }).children(dots).into_node()
        });
        let count = votes.map(move |v| Rc::<str>::from(if need > 0 { format!("{}/{need}", v.len()) } else { v.len().to_string() }));
        flexbox()
            .style(style! { flex-direction: column; flex: 1; min-width: 0px; gap: 5px; })
            .style(style! { align-items: {Some(if end { taffy::AlignItems::FlexEnd } else { taffy::AlignItems::FlexStart })}; })
            .children((
                flexbox()
                    .style(style! { flex-direction: row; align-items: center; gap: 6px; })
                    .children(if end {
                        vec![super::digits(count, 18.).into_node(), label(name, 17.).color(ink(0.6)).into_node()]
                    } else {
                        vec![label(name, 17.).color(ink(0.6)).into_node(), super::digits(count, 18.).into_node()]
                    }),
                dots,
            ))
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: row; align-items: flex-start; width: 100%; gap: 17px; })
        .children((side(left, false), side(right, true)))
        .into_node()
}

/// One entry of a [`menu`]: an icon and its text, in red for an action
/// that cannot be undone.
pub struct MenuItem {
    pub icon: &'static str,
    pub text: Prop<Rc<str>>,
    pub danger: bool,
    pub run: Rc<dyn Fn()>,
}

impl MenuItem {
    pub fn new(icon: &'static str, text: impl Into<Prop<Rc<str>>>, run: impl Fn() + 'static) -> Self {
        Self { icon, text: text.into(), danger: false, run: Rc::new(run) }
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

/// A round "more" button that drops down `items`; pressing one closes the
/// menu and runs it. A divider sets the dangerous items apart.
pub fn menu(side: f32, items: Vec<MenuItem>) -> Node {
    let open = signal(false);
    let trigger = card()
        .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; })
        .width(side)
        .height(side)
        .background(Brush::Solid(Color::new(0., 0., 0., 0.45)))
        .children(icon("menu", side * 0.46, super::paper(1.)));
    dropdown(trigger, open, 252., move || {
        let red = Brush::Solid(Color::from_rgba(0xFF, 0x8A, 0x8A, 255));
        let mut rows: Vec<Node> = Vec::new();
        let mut last_danger = false;
        for (i, item) in items.into_iter().enumerate() {
            if item.danger && !last_danger && i > 0 {
                rows.push(flexbox().style(style! { flex-shrink: 0; height: 1px; margin: 4px 6px; }).background(ink(0.1)).into_node());
            }
            last_danger = item.danger;
            let tint = if item.danger { red.clone() } else { ink(0.9) };
            let run = item.run.clone();
            rows.push(
                card()
                    .style(style! { flex-direction: row; align-items: center; border-radius: 7px; flex-shrink: 0; })
                    .style(style! { gap: 10px; padding: 0px 10px; height: 41px; })
                    .on_activate(move || {
                        open.set(false);
                        run();
                    })
                    .children((icon(item.icon, 16., tint.clone()), label(item.text, 19.).color(tint)))
                    .into_node(),
            );
        }
        flexbox().style(style! { flex-direction: column; padding: 6px; }).children(rows).into_node()
    })
}

/// A field that drops down a choice of `options`, `width` px wide: the
/// chosen one in it, as a text field shows its text.
pub fn select_field(chosen: Signal<usize>, options: Vec<Prop<Rc<str>>>, width: f32) -> Node {
    let open = signal(false);
    let names = options.clone();
    let trigger = card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 7px; flex-shrink: 0; })
        .style(style! { padding: 0px 11px; gap: 6px; height: 48px; })
        .width(width)
        .background(ink(0.07))
        .children((
            label(computed(move |_| names[chosen.get().min(names.len() - 1)].get_clone()), 19.).style(style! { flex: 1; min-width: 0px; text-overflow: ellipsis; }),
            icon("chevron-down", 14., ink(0.6)),
        ));
    dropdown(trigger, open, width, move || {
        flexbox()
            .style(style! { flex-direction: column; padding: 6px; })
            .children(
                options
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let on = chosen.map(move |c| c == i);
                        card()
                            .style(style! { flex-direction: row; align-items: center; border-radius: 4px; flex-shrink: 0; })
                            .style(style! { padding: 0px 9px; gap: 6px; height: 39px; })
                            .on_activate(move || {
                                chosen.set(i);
                                open.set(false);
                            })
                            .children((label(name, 19.).style(style! { flex: 1; }), icon("check", 14., on.map(|on| if on { ink(1.) } else { ink(0.) }))))
                            .into_node()
                    })
                    .collect::<Vec<_>>(),
            )
            .into_node()
    })
}

/// A pill with the chosen language that drops down Phira's languages;
/// picking one runs `pick` with its index.
pub fn language_picker(chosen: ReadSignal<usize>, pick: impl Fn(usize) + Clone + 'static) -> Node {
    let open = signal(false);
    let items = super::i18n::LANGUAGES
        .iter()
        .enumerate()
        .map(|(i, (_, name))| {
            let on = chosen.map(move |c| c == i);
            let pick = pick.clone();
            card()
                .style(style! { flex-direction: row; align-items: center; border-radius: 4px; flex-shrink: 0; })
                .style(style! { padding: 0px 11px; gap: 6px; height: 36px; })
                .background(on.map(|on| if on { ink(0.08) } else { Brush::Solid(Color::TRANSPARENT) }))
                .on_activate(move || {
                    pick(i);
                    open.set(false);
                })
                .children((
                    label(*name, 19.).style(style! { flex: 1; }),
                    keyed(on, |&on| if on { icon("check", 15., ink(0.9)) } else { flexbox().into_node() }),
                ))
                .into_node()
        })
        .collect::<Vec<_>>();
    let trigger = card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
        .style(style! { gap: 6px; padding: 0px 13px; height: 36px; })
        .background(ink(0.1))
        .children((
            image(super::icons().language.clone()).object_cover().width(19.).height(19.).color(ink(1.)),
            label(chosen.map(|i| Rc::<str>::from(super::i18n::LANGUAGES[i].1)), 19.),
            icon("chevron-down", 13., ink(0.7)),
        ));
    dropdown(trigger, open, 224., move || {
        fade_scroll()
            .style(style! { height: 280px; width: 100%; padding: 4px; })
            .children(flexbox().style(style! { flex-direction: column; width: 100%; }).children(items))
            .into_node()
    })
}

pub fn modal(
    open: ReadSignal<bool>,
    width: f32,
    icon_name: &'static str,
    title: impl Into<Prop<Rc<str>>>,
    dismiss: impl Fn() + 'static,
    mut content: impl FnMut() -> Node + 'static,
) -> Node {
    let dismiss = Rc::new(dismiss);
    let title: Prop<Rc<str>> = title.into();
    let shown = computed(move |_| open.get());
    let started = signal(-10_f32);
    watch(shown, move |shown| {
        let _ = shown.get();
        started.set(super::now());
        super::animate_for(0.45);
    });
    // Opening, the scrim leads and the panel follows, rising and growing
    // into place; its title and then its body settle in a block's stagger
    // later, as a page's blocks do. Closing is quicker and accelerates:
    // the panel goes first, the scrim trails it.
    let scrim = computed(move |_| {
        let start = started.get();
        if shown.get() {
            super::cubic_out(super::progress(start, 0.24))
        } else {
            let p = super::progress(start + 0.04, 0.26);
            1. - p * p * (3. - 2. * p)
        }
    });
    // Opacity, scale, and offset in px.
    let panel = computed(move |_| {
        let start = started.get();
        if shown.get() {
            let p = super::progress(start + 0.03, 0.32);
            (super::cubic_out(p), 0.95 + 0.05 * super::quart_out(p), 14. * (1. - p).powi(3))
        } else {
            let k = super::progress(start, 0.18).powi(2);
            (1. - k, 1. - 0.03 * k, 8. * k)
        }
    });
    // A part of the panel `delay` s into the opening: opacity and offset.
    let settle = move |delay: f32| {
        computed(move |_| {
            if !shown.get() {
                return (1., 0.);
            }
            let p = super::progress(started.get() + delay, 0.3);
            (super::cubic_out(p), 6. * (1. - p).powi(3))
        })
    };
    let (head, rest) = (settle(0.07), settle(0.11));
    let part = move |motion: ReadSignal<(f32, f32)>| {
        flexbox()
            .opacity(motion.map(|(alpha, _)| alpha))
            .transform_list(motion.map(|(_, dy)| mue_macroquad::style::Transform(vec![mue_macroquad::style::TransformOp::Translate(px(0.), px(dy))])))
    };
    let close = dismiss.clone();
    // Built on opening, kept while the sheet animates out.
    let alive = computed(move |_| shown.get() || scrim.get() > 0.);
    let body = keyed(alive, move |&on| {
        if !on {
            return flexbox().into_node();
        }
        let close = close.clone();
        flexbox()
            .style(style! { flex-direction: column; flex-shrink: 1; min-height: 0px; gap: 12px; })
            .children((
                part(head)
                    .style(style! { flex-direction: row; align-items: center; flex-shrink: 0; gap: 8px; })
                    .children((
                        flexbox()
                            .style(style! { align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; width: 36px; height: 36px; })
                            .background(ink(0.07))
                            .outline(px(1.), ink(0.08), px(-1.))
                            .children(icon(icon_name, 18., ink(0.95))),
                        rolling_title(title.clone(), 32.),
                        icon_button("close", 36., move || close()),
                    )),
                // The body scrolls when the dialog would not fit (a short
                // screen, the keyboard open): the buttons at its end stay
                // reachable.
                part(rest)
                    .style(style! { flex-direction: column; flex-shrink: 1; min-height: 0px; width: 100%; })
                    .children(fade_scroll().style(style! { flex-shrink: 1; min-height: 0px; width: 100%; }).children(content())),
            ))
            .into_node()
    });
    // Above the soft keyboard: the dialog is centered in what it leaves.
    let keyboard = use_keyboard().inset;
    flexbox()
        .style(style! { position: absolute; inset: 0px; align-items: center; justify-content: center; })
        .display(alive.map(|on| if on { mue_macroquad::style::values::Display::Flex } else { mue_macroquad::style::values::Display::None }))
        .style(style! { padding-bottom: {keyboard}; })
        .children((
            flexbox()
                .style(style! { position: absolute; inset: 0px; })
                .background(scrim.map(super::scrim))
                .on_activate(move || dismiss()),
            // Neutral frosted glass: the page shows through, blurred.
            acrylic()
                .style(style! { flex-direction: column; border-radius: 11px; max-height: 94%; overflow: hidden; })
                .style(style! { padding: 19px 20px; })
                .width(width)
                .box_shadow(super::theme::shadow(mue_macroquad::BoxShadows::elevation(18.)))
                .opacity(panel.map(|(alpha, _, _)| alpha))
                .transform_list(panel.map(|(_, s, dy)| {
                    mue_macroquad::style::Transform(vec![
                        mue_macroquad::style::TransformOp::Translate(px(0.), px(dy)),
                        mue_macroquad::style::TransformOp::Scale(s, s),
                    ])
                }))
                .children(body),
        ))
        .into_node()
}

/// A one-line title that rolls to its new text when `title` changes: the
/// old text leaves upward through a clipped band while the new one rises
/// into place (a dialog whose title names its current step).
pub fn rolling_title(title: Prop<Rc<str>>, size: f32) -> Node {
    let current = computed(move |_| title.get_clone());
    let first = current.get_clone_untracked();
    // The text shown before the change, and when the change started.
    let rolled = signal((first, -10_f32));
    let previous = Rc::new(std::cell::RefCell::new(current.get_clone_untracked()));
    watch(current, move |text| {
        let text = text.get_clone();
        let old = previous.replace(text.clone());
        if old != text {
            rolled.set((old, super::now()));
            super::animate_for(0.5);
        }
    });
    let p = computed(move |_| super::cubic_out(super::progress(rolled.get_clone().1, 0.42)));
    let line = move |text: Prop<Rc<str>>, offset: ReadSignal<f32>, alpha: ReadSignal<f32>| {
        bold(text, size)
            .style(style! { position: absolute; left: 0px; top: 0px; right: 0px; text-overflow: ellipsis; })
            .opacity(alpha)
            .transform_list(offset.map(|dy| mue_macroquad::style::Transform(vec![mue_macroquad::style::TransformOp::Translate(px(0.), px(dy))])))
    };
    let old_text = rolled.map(|(text, _)| text.clone());
    flexbox()
        .style(style! { position: relative; flex: 1; min-width: 0px; overflow: hidden; })
        .height(size)
        .children((
            line(old_text.into(), p.map(move |p| -size * p), p.map(|p| if p < 1. { 1. - p } else { 0. })),
            line(current.into(), p.map(move |p| size * (1. - p)), p.map(|p| p)),
        ))
        .into_node()
}

/// A Markdown text's first line, on one line; tapping it opens the whole
/// text, pictures and all, in a sheet titled `title` (a bio, a
/// description).
pub fn text_line(title: Rc<str>, icon_name: &'static str, source: Rc<str>) -> Node {
    let open = signal(false);
    let preview: Rc<str> = super::md::first_line(&source).into();
    let sheet = sheet(open, 616., icon_name, title, move || super::md::markdown(&source, 21.));
    card()
        .style(style! { flex-direction: row; align-items: center; align-self: flex-start; max-width: 100%; border-radius: 4px; })
        .style(style! { gap: 4px; padding: 2px 4px; margin-left: -4px; })
        .on_activate(move || open.set(true))
        .children((
            // The text's own color (white on artwork, ink on the page),
            // dimmed.
            label(preview, 19.).color(super::text_color()).opacity(0.8).style(style! { flex-shrink: 1; min-width: 0px; text-overflow: ellipsis; }),
            flexbox().opacity(0.6).children(icon("chevron-right", 15., super::text_color())),
            sheet,
        ))
        .into_node()
}

/// A [`modal`] raised into the dialog layer from anywhere on a page: it
/// sits above the title and back arrow, closes with Back, and closes when
/// the page changes or a song screen opens.
pub fn sheet(
    open: Signal<bool>,
    width: f32,
    icon_name: &'static str,
    title: impl Into<Prop<Rc<str>>>,
    content: impl FnMut() -> Node + 'static,
) -> Node {
    use mue_macroquad::{input::back::use_back_handler, overlay::layer::{Layer, teleport}};
    use_back_handler(open, move || open.set(false));
    let s = super::shell();
    watch(computed(move |_| (s.stack.get_clone().len(), s.song.get())), move |_| open.set(false));
    let title: Prop<Rc<str>> = title.into();
    teleport(Layer::Modal, move || modal(*open, width, icon_name, title, move || open.set(false), content)).into_node()
}

/// Steps of a flow in one place (a sheet's sign-in, reset, and
/// registration): the step `step` names is shown; switching slides the old
/// one out and the new one in from the side it lies on, cross-fading, while
/// the height eases to the new step's.
pub fn steps(step: impl Into<Prop<usize>>, panels: Vec<Node>) -> Node {
    use std::cell::Cell;
    let step: Prop<usize> = step.into();
    let initial = step.get_untracked();
    let switched = signal((-10_f32, initial, initial));
    let previous = Rc::new(Cell::new(initial));
    let current = computed(move |_| step.get());
    watch(current, move |current| {
        let to = current.get();
        let from = previous.replace(to);
        if from != to {
            switched.set((super::now(), from, to));
            super::animate_for(0.45);
        }
    });
    let layers = panels
        .into_iter()
        .enumerate()
        .map(|(index, panel)| {
            // Offset in px, opacity, and whether it holds the height.
            let motion = computed(move |_| {
                let (start, from, to) = switched.get();
                let p = super::cubic_out(super::progress(start, 0.38));
                let sign = if to > from { 1. } else { -1. };
                if index == to {
                    (45. * (1. - p) * sign, p, true)
                } else if index == from && p < 1. {
                    (-45. * p * sign, 1. - p, false)
                } else {
                    (0., 0., false)
                }
            });
            flexbox()
                .style(style! { flex-direction: column; width: 100%; top: 0px; left: 0px; })
                .position(motion.map(|(_, _, held)| if held { taffy::Position::Relative } else { taffy::Position::Absolute }))
                .opacity(motion.map(|(_, alpha, _)| alpha))
                .transform_list(motion.map(|(dx, _, _)| mue_macroquad::style::Transform(vec![mue_macroquad::style::TransformOp::Translate(px(dx), px(0.))])))
                .display(motion.map(|(_, alpha, _)| if alpha > 0. { mue_macroquad::style::values::Display::Flex } else { mue_macroquad::style::values::Display::None }))
                .pointer_events(motion.map(|(_, _, held)| if held { mue_macroquad::input::hit_test::PointerEvents::Auto } else { mue_macroquad::input::hit_test::PointerEvents::None }))
                .children(panel)
                .into_node()
        })
        .collect::<Vec<_>>();
    // Clipped vertically: a taller panel leaving must not overflow into the
    // scroll area around the steps, which would fade at its edge.
    auto_height(flexbox().style(style! { position: relative; flex-direction: column; width: 100%; overflow-y: clip; }).children(layers))
        .transition(mue_macroquad::motion::transition::Transition::ease_out(0.38))
        .style(style! { width: 100%; flex-shrink: 0; })
        .into_node()
}

/// A warning line that grows in under a form while `message` holds one,
/// and shrinks away (still showing the last one) when it clears. `gap` is
/// the form's gap above it, which grows and shrinks with it.
pub fn problem(message: impl Into<Prop<Option<Rc<str>>>>, gap: f32) -> Node {
    let message: Prop<Option<Rc<str>>> = message.into();
    let last = signal(Rc::<str>::from(""));
    let current = computed(move |_| message.get_clone());
    let shown = computed(move |_| current.get_clone().is_some());
    watch(current, move |m| {
        if let Some(text) = m.get_clone() {
            last.set(text);
        }
    });
    let warn = Brush::Solid(Color::from_rgba(0xFF, 0xB0, 0xB0, 255));
    presence(shown, move || {
        flexbox()
            .style(style! { flex-direction: row; align-items: center; width: 100%; gap: 6px; })
            .children((
                glyph(&icons().warn, 17., Brush::Solid(Color::from_rgba(0xFF, 0x9A, 0x9A, 255))),
                label(last, 19.).text_wrap(true).color(warn.clone()).style(style! { flex: 1; min-width: 0px; }),
            ))
    })
    .collapse_gap(gap)
    .animation(PresenceAnimation::fade().slide(0., -4.))
    .transition(mue_macroquad::motion::transition::Transition::ease_out(0.22))
    .style(style! { width: 100%; flex-shrink: 0; })
    .into_node()
}

/// A quiet text button (a link in a form): `text` in muted ink.
pub fn text_link(text: impl Into<Prop<Rc<str>>>, action: impl Fn() + 'static) -> Node {
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 4px; flex-shrink: 0; })
        .style(style! { padding: 4px 6px; })
        .on_activate(action)
        .children(label(text, 19.).color(ink(0.7)))
        .into_node()
}

/// A text field in Phira's dark style.
pub fn field(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>, kind: mue_macroquad::input::text_input::TextInputKind) -> Node {
    field_with(model, placeholder, kind, mue_macroquad::input::text_input::TextInputAction::Unspecified, None)
}

/// [`field`] for plain text of at most `max` characters.
pub fn limited_field(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>, max: usize) -> Node {
    field_box(input_of(model, placeholder).max_length(Some(max)))
}

/// A few lines of text in [`field`]'s style (a light fill, no outline);
/// with `max`, the count of characters at its bottom right.
pub fn text_area(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>, rows: usize, max: Option<usize>) -> Node {
    let area = textarea()
        .model(model)
        .rows(rows)
        .max_length(max)
        .placeholder(placeholder)
        .variant(InputVariant::Unstyled)
        .style(style! { width: 100%; color: {super::text_color()}; })
        .style(style! { font-size: 16px; });
    let mut parts = vec![area.into_node()];
    if let Some(max) = max {
        parts.push(label(model.map(move |t| Rc::<str>::from(format!("{} / {max}", t.chars().count()))), 16.).color(ink(0.45)).style(style! { align-self: flex-end; }).into_node());
    }
    flexbox()
        .style(style! { flex-direction: column; border-radius: 7px; width: 100%; flex-shrink: 0; })
        .style(style! { padding: 11px 11px; gap: 3px; })
        .background(ink(0.07))
        .children(parts)
        .into_node()
}

fn input_of(model: Signal<String>, placeholder: impl Into<Prop<Rc<str>>>) -> InputBuilder {
    input()
        .model(model)
        .placeholder(placeholder)
        .variant(InputVariant::Unstyled)
        .style(style! { flex: 1; min-width: 0px; color: {super::text_color()}; })
        .style(style! { font-size: 16px; })
}

fn field_box(entry: InputBuilder) -> Node {
    flexbox()
        .style(style! { flex-direction: row; align-items: center; border-radius: 7px; flex-shrink: 0; })
        .style(style! { padding: 0px 11px; height: 48px; })
        .background(ink(0.07))
        .children(entry)
        .into_node()
}

/// [`field`] with the keyboard's action key: `Next` moves on to the next
/// field; another action (Go, Send, Done) runs `submit`, as Enter does.
pub fn field_with(
    model: Signal<String>,
    placeholder: impl Into<Prop<Rc<str>>>,
    kind: mue_macroquad::input::text_input::TextInputKind,
    action: mue_macroquad::input::text_input::TextInputAction,
    submit: Option<Rc<dyn Fn()>>,
) -> Node {
    field_box(entry_with(input_of(model, placeholder).kind(kind), action, submit))
}

/// [`field_with`] for plain text of at most `max` characters.
pub fn limited_field_with(
    model: Signal<String>,
    placeholder: impl Into<Prop<Rc<str>>>,
    max: usize,
    action: mue_macroquad::input::text_input::TextInputAction,
    submit: Option<Rc<dyn Fn()>>,
) -> Node {
    field_box(entry_with(input_of(model, placeholder).max_length(Some(max)), action, submit))
}

fn entry_with(entry: InputBuilder, action: mue_macroquad::input::text_input::TextInputAction, submit: Option<Rc<dyn Fn()>>) -> InputBuilder {
    use mue_macroquad::input::text_input::TextInputAction;
    let mut entry = entry.action(action);
    if let Some(submit) = submit {
        entry = entry.on_submit(move |action| {
            if !matches!(action, TextInputAction::Next | TextInputAction::Previous) {
                submit();
            }
        });
    }
    entry
}

/// A pill with an icon, for a row's or a panel's action.
pub fn action(name: &'static str, text: impl Into<Prop<Rc<str>>>, run: impl Fn() + 'static) -> Node {
    action_when(name, text, true, run)
}

/// [`action`], dim and inert while `enabled` is false.
pub fn action_when(name: &'static str, text: impl Into<Prop<Rc<str>>>, enabled: impl Into<Prop<bool>>, run: impl Fn() + 'static) -> Node {
    pill(Icon::Fixed(name), text, enabled.into(), PillKind::Plain, run)
}

/// [`action`] whose icon follows a state, as its text does (Hide and Show).
pub fn state_action(name: ReadSignal<&'static str>, text: impl Into<Prop<Rc<str>>>, run: impl Fn() + 'static) -> Node {
    pill(Icon::Following(name), text, Prop::Static(true), PillKind::Plain, run)
}

/// The white pill of a page's main action, dim and inert while `enabled`
/// is false.
pub fn main_action(name: &'static str, text: impl Into<Prop<Rc<str>>>, enabled: impl Into<Prop<bool>>, run: impl Fn() + 'static) -> Node {
    pill(Icon::Fixed(name), text, enabled.into(), PillKind::Main, run)
}

/// The quiet red pill of a row that leads to a destructive action (which a
/// sheet then confirms with [`danger`]).
pub fn danger_action(name: &'static str, text: impl Into<Prop<Rc<str>>>, run: impl Fn() + 'static) -> Node {
    pill(Icon::Fixed(name), text, Prop::Static(true), PillKind::Danger, run)
}

/// A pill's icon: one name, or one that follows a state.
enum Icon {
    Fixed(&'static str),
    Following(ReadSignal<&'static str>),
}

#[derive(Clone, Copy, PartialEq)]
enum PillKind {
    Plain,
    Main,
    Danger,
}

fn pill(name: Icon, text: impl Into<Prop<Rc<str>>>, enabled: Prop<bool>, kind: PillKind, run: impl Fn() + 'static) -> Node {
    let red = Brush::Solid(Color::from_rgba(0xFF, 0x8A, 0x8A, 255));
    let (fill, ink_of) = match kind {
        PillKind::Plain => (ink(0.1), ink(0.9)),
        PillKind::Main => (ink(1.), on_accent()),
        PillKind::Danger => (Brush::Solid(Color::new(0.9, 0.3, 0.3, 0.16)), red),
    };
    let on = enabled.clone();
    card()
        .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .style(style! { gap: 6px; padding: 0px 12px; height: 36px; })
        .background(fill)
        .opacity(enabled.map(|on| if on { 1. } else { 0.4 }))
        .ripple_color(if kind == PillKind::Main { Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)) } else { paper(0.3) })
        .on_activate(move || {
            if on.get_untracked() {
                run();
            }
        })
        .children((
            match name {
                Icon::Fixed(name) => icon(name, 15., ink_of.clone()),
                Icon::Following(name) => {
                    let tint = ink_of.clone();
                    flexbox().style(style! { flex-shrink: 0; }).children(keyed(name, move |&name| icon(name, 15., tint.clone()))).into_node()
                }
            },
            label(text, 19.).color(ink_of),
        ))
        .into_node()
}

/// The red button of an action that cannot be undone, beside or in place
/// of [`primary`]; dim and inert while `enabled` is false.
pub fn danger(name: &'static str, text: impl Into<Prop<Rc<str>>>, enabled: impl Into<Prop<bool>>, run: impl Fn() + 'static) -> Node {
    let red = Color::from_rgba(0xE5, 0x48, 0x4D, 255);
    let enabled: Prop<bool> = enabled.into();
    let on = enabled.clone();
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; flex-shrink: 0; transition: 160ms ease-out; })
        .style(style! { gap: 7px; padding: 0px 22px; height: 48px; })
        .background(enabled.map(move |on| Brush::Solid(if on { red } else { Color { a: 0.18, ..red } })))
        .ripple_color(paper(1.))
        .on_activate(move || {
            if on.get_untracked() {
                run();
            }
        })
        .children((icon(name, 16., paper(1.)), bold(text, 22.).color(enabled.map(|on| paper(if on { 1. } else { 0.45 })))))
        .into_node()
}

/// Asks before deleting: `title` over what it takes away (`note`), and the
/// red Delete. Over the whole window while `open`; `dismiss` closes it,
/// Delete runs `confirm` and closes it.
pub fn confirm_delete(
    open: ReadSignal<bool>,
    title: impl Into<Prop<Rc<str>>>,
    note: impl Into<Prop<Rc<str>>>,
    dismiss: impl Fn() + 'static,
    confirm: impl Fn() + 'static,
) -> Node {
    let (title, note): (Prop<Rc<str>>, Prop<Rc<str>>) = (title.into(), note.into());
    let dismiss = Rc::new(dismiss);
    let confirm = Rc::new(confirm);
    mue_macroquad::overlay::layer::teleport(mue_macroquad::overlay::layer::Layer::Modal, move || {
        let (dismiss, confirm, note) = (dismiss.clone(), confirm.clone(), note.clone());
        let close = dismiss.clone();
        modal(open, 448., "trash", title.clone(), move || close(), move || {
            let (dismiss, confirm) = (dismiss.clone(), confirm.clone());
            flexbox()
                .style(style! { flex-direction: column; gap: 13px; })
                .children((
                    label(note.clone(), 19.).color(ink(0.75)).text_wrap(true),
                    danger("trash", super::i18n::d("delete"), true, move || {
                        confirm();
                        dismiss();
                    }),
                ))
                .into_node()
        })
    })
    .into_node()
}

/// The white pill of a sheet's main action; dim and inert while `enabled`
/// is false, with a spinner while `busy`.
pub fn primary(text: impl Into<Prop<Rc<str>>>, enabled: ReadSignal<bool>, busy: ReadSignal<bool>, action: impl Fn() + 'static) -> Node {
    let (fill, idle, rim, label_on, quiet) = (ink(1.), ink(0.1), ink(0.12), on_accent(), ink(0.4));
    card()
        .style(style! { flex-direction: row; align-items: center; justify-content: center; border-radius: 999px; })
        .style(style! { gap: 7px; padding: 0px 22px; height: 48px; })
        .background(enabled.map(move |on| if on { fill.clone() } else { idle.clone() }))
        .outline(px(1.), enabled.map(move |on| if on { Brush::Solid(Color::TRANSPARENT) } else { rim.clone() }), px(-1.))
        .ripple_color(Brush::Solid(Color::new(0.2, 0.2, 0.2, 1.)))
        .on_activate(move || {
            if enabled.get_untracked() && !busy.get_untracked() {
                action();
            }
        })
        .children((
            mue_macroquad::node::when(busy, || spinner().size(ControlSize::Sm).style(style! { color: #444444; })),
            bold(text, 22.).color(enabled.map(move |on| if on { label_on.clone() } else { quiet.clone() })),
        ))
        .into_node()
}

/// Panels that slide as `selected` changes, as the tabs and the song
/// screen's side panel do: the old one slides toward the side it lies on
/// and clears out while the new one comes in from the other side. Each
/// panel is built the first time it shows, then kept. Fills its parent,
/// clipped.
pub fn sliding(selected: Signal<usize>, panels: Vec<Box<dyn FnOnce() -> Node>>) -> Node {
    use mue_macroquad::style::{Transform, TransformOp, values::Display};
    let initial = selected.get_untracked();
    let switched = signal((-10_f32, initial, initial));
    let previous = std::cell::Cell::new(initial);
    watch(*selected, move |selected| {
        let to = selected.get();
        let from = previous.replace(to);
        if from != to {
            switched.set((super::now(), from, to));
            super::animate_for(0.4);
        }
    });
    let layers = panels
        .into_iter()
        .enumerate()
        .map(|(index, build)| {
            let motion = computed(move |_| {
                let (start, from, to) = switched.get();
                let e = super::cubic_out(super::progress(start, 0.34));
                let sign = if to > from { 1. } else { -1. };
                if from != to && e < 1. {
                    if index == to {
                        return Some((45. * (1. - e) * sign, ((e - 0.25) / 0.75).clamp(0., 1.)));
                    }
                    if index == from {
                        return Some((-45. * e * sign, (1. - e / 0.4).max(0.)));
                    }
                }
                (selected.get() == index).then_some((0., 1.))
            });
            let shown = motion.map(|m| m.is_some());
            // The panel shown first is built at once; the others when they
            // first show.
            let opened = signal(index == initial);
            watch(shown, move |shown| {
                if shown.get() {
                    opened.set(true);
                }
            });
            let mut build = Some(build);
            let body = keyed(opened, move |&on| match (on, build.take()) {
                (true, Some(build)) => build(),
                (false, kept) => {
                    build = kept;
                    flexbox().into_node()
                }
                (true, None) => flexbox().into_node(),
            });
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px; flex-direction: column;
                    display: {shown.map(|on| if on { Display::Flex } else { Display::None })};
                })
                .opacity(motion.map(|m| m.map_or(0., |(_, a)| a)))
                .transform_list(motion.map(|m| Transform(vec![TransformOp::Translate(px(m.map_or(0., |(dx, _)| dx)), px(0.))])))
                .children(body)
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox()
        .style(style! { position: relative; flex: 1; min-height: 0px; width: 100%; overflow: hidden; })
        .children(layers)
        .into_node()
}

/// Phira's tag editor: the tags as chips inside a field like [`field`],
/// typed tags added with Enter or a comma, and suggestions under it that
/// add themselves when tapped. Chips grow in and shrink out; the others
/// slide over.
pub fn tag_editor(tags: Signal<Vec<Rc<str>>>, suggestions: Rc<[Rc<str>]>, max: usize) -> Node {
    use mue_components::motion::{presence::PresenceAnimation, transition_group::transition_group};
    use mue_macroquad::motion::transition::Transition;
    let typed = signal(String::new());
    let add = move |tag: &str| {
        let tag = tag.trim().trim_matches(',').trim();
        if tag.is_empty() {
            return;
        }
        tags.update(|tags| {
            if tags.len() < max && !tags.iter().any(|t| &**t == tag) {
                tags.push(Rc::from(tag));
            }
        });
    };
    // A comma ends a tag as Enter does.
    watch(*typed, move |typed_now| {
        let text = typed_now.get_clone();
        if text.contains(',') {
            for part in text.split(',') {
                add(part);
            }
            typed.set(String::new());
        }
    });
    let chip = move |tag: &Rc<str>| {
        let gone = tag.clone();
        flexbox()
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
            .style(style! { gap: 3px; padding-left: 9px; padding-right: 3px; margin-right: 4px; margin-bottom: 3px; margin-top: 3px; height: 28px; })
            .background(ink(0.1))
            .children((
                label(Rc::<str>::from(format!("#{tag}")), 19.),
                card()
                    .style(style! { align-items: center; justify-content: center; border-radius: 999px; width: 21px; height: 21px; })
                    .on_activate(move || tags.update(|tags| tags.retain(|t| *t != gone)))
                    .children(icon("close", 10., ink(0.7))),
            ))
            .into_node()
    };
    let chips = transition_group(tags.map(|t| Rc::<[Rc<str>]>::from(t)), |tag: &Rc<str>| tag.clone(), chip)
        .animation(PresenceAnimation::fade().scale(0.8))
        .transition(Transition::ease_out(0.2))
        .move_transition(Transition::ease_out(0.24))
        .animate_height(false)
        .style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; });
    let open_suggestions = computed(move |_| {
        let tags = tags.get_clone();
        suggestions.iter().filter(|s| !tags.contains(s)).cloned().collect::<Rc<[Rc<str>]>>()
    });
    let suggestion = move |tag: &Rc<str>| {
        let picked = tag.clone();
        card()
            .style(style! { flex-direction: row; align-items: center; border-radius: 999px; flex-shrink: 0; })
            .style(style! { gap: 2px; padding-left: 7px; padding-right: 9px; margin-right: 4px; margin-bottom: 4px; height: 26px; })
            .outline(px(1.), ink(0.14), px(-1.))
            .on_activate(move || add(&picked))
            .children((icon("plus", 10., ink(0.6)), label(tag.clone(), 19.).color(ink(0.75))))
            .into_node()
    };
    flexbox()
        .style(style! { flex-direction: column; flex-shrink: 0; gap: 7px; })
        .children((
            flexbox()
                // As the other fields: the same fill, no rim.
                .style(style! { flex-direction: row; flex-wrap: wrap; align-items: center; border-radius: 7px; })
                .style(style! { padding-left: 7px; padding-right: 11px; padding-top: 6px; padding-bottom: 6px; min-height: 48px; })
                .background(ink(0.07))
                .children((
                    chips,
                    input()
                        .model(typed)
                        .placeholder(super::i18n::t("tags", "edit"))
                        .variant(InputVariant::Unstyled)
                        .on_submit(move |_| {
                            add(&typed.get_clone_untracked());
                            typed.set(String::new());
                        })
                        .style(style! { flex: 1; min-width: 112px; color: {super::text_color()}; })
                        .style(style! { font-size: 16px; }),
                )),
            transition_group(open_suggestions, |tag: &Rc<str>| tag.clone(), suggestion)
                .animation(PresenceAnimation::fade().scale(0.85))
                .transition(Transition::ease_out(0.2))
                .move_transition(Transition::ease_out(0.24))
                .style(style! { flex-direction: row; flex-wrap: wrap; }),
        ))
        .into_node()
}

/// Below this window width a [`split`] shows its list and its page one at
/// a time.
pub const NARROW: f32 = 900.;

/// What a [`split`]'s list has chosen, and whether its page is open over
/// the list in a narrow window.
#[derive(Clone, Copy)]
pub struct Picker {
    pub chosen: Signal<Option<i32>>,
    open: Signal<bool>,
    /// Whether the page is on screen.
    seen: Signal<bool>,
    /// Whether the list and the page show one at a time.
    narrow: Signal<bool>,
}

impl Picker {
    pub fn new(first: Option<i32>) -> Self {
        Self { chosen: signal(first), open: signal(false), seen: signal(true), narrow: signal(false) }
    }

    /// A row of the list that picks `id`: tinted while chosen, with a slim
    /// bar at its left edge as the tab column marks its tab. In a narrow
    /// window the list is a plain list that opens its rows: none is marked.
    pub fn row(self, id: i32, children: impl IntoChildren) -> RippleSurface {
        let narrow = self.narrow;
        let on = computed(move |_| !narrow.get() && self.chosen.get() == Some(id));
        card()
            .style(style! { position: relative; flex-shrink: 0; border-radius: 7px; transition: 160ms ease-out; })
            .on_activate(move || self.pick(Some(id)))
            .children((
                children,
                // The tint and the bar lie over the row's own background (a
                // frosted cover, in Studio).
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; transition: 160ms ease-out; })
                    .background(on.map(|on| if on { ink(0.1) } else { ink(0.) })),
                flexbox()
                    .style(style! { position: absolute; left: 0px; border-radius: 999px; transition: 160ms ease-out; })
                    .style(style! { top: 17px; bottom: 17px; width: 3px; })
                    .background(ink(0.9))
                    .opacity(on.map(|on| if on { 1. } else { 0. })),
            ))
    }

    /// The page: `build(chosen)`, crossfading as the choice changes, or
    /// switching at once while the page is off screen.
    pub fn page(self, build: impl Fn(&Option<i32>) -> Node + 'static) -> Node {
        crossfade(*self.chosen, move || !self.seen.get_untracked(), build)
    }

    /// Choose `id` in the list: in a narrow window its page comes in.
    pub fn pick(self, id: Option<i32>) {
        self.chosen.set(id);
        self.open.set(true);
    }
}

/// A screen's two panels, `list` and the chosen item's `page`, entering
/// as blocks `first` and `first + 1` of `at`. Side by side in a wide
/// window, the list `list_width` wide; in a narrow one the list takes the
/// width and the page slides in over it when an item is picked, leaving
/// again with Back while `active` (a screen with several splits says
/// which one is showing; one that stops showing closes its page).
pub fn split(at: Page, first: usize, list_width: f32, active: impl Fn() -> bool + 'static, pick: Picker, list: FlexboxBuilder, page: FlexboxBuilder) -> Node {
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let narrow = viewport.map(|v| v.width < NARROW);
    pick.narrow.set(narrow.get_untracked());
    watch(narrow, move |narrow| pick.narrow.set(narrow.get()));
    let open = computed(move |_| narrow.get() && pick.open.get());
    let shown = Anim::new(0.);
    watch(open, move |open| shown.go(if open.get() { 1. } else { 0. }, 0.32));
    let active = computed(move |_| active());
    watch(active, move |active| {
        if !active.get() {
            pick.open.set(false);
        }
    });
    let on_top = computed(move |_| shell().stack.get_clone().last() == Some(&at) && active.get());
    mue_macroquad::input::back::use_back_handler(computed(move |_| open.get() && on_top.get()), move || pick.open.set(false));
    let p = computed(move |_| shown.get());
    let seen = computed(move |_| !narrow.get() || p.get() > 0.);
    pick.seen.set(seen.get_untracked());
    watch(seen, move |seen| pick.seen.set(seen.get()));
    let full = viewport.map(|v| v.width - 68.);
    let list = list
        .style(style! { position: absolute; left: 34px; top: 84px; bottom: 17px; })
        .width(computed(move |_| px(if narrow.get() { full.get() } else { list_width })))
        // Under an open page it steps back and fades: the panels are glass.
        .opacity(p.map(|p| 1. - p))
        .transform_list(p.map(|p| Transform(vec![TransformOp::Translate(px(-28. * p), px(0.))])))
        .style(style! { pointer-events: {open.map(|open| if open { PointerEvents::None } else { PointerEvents::Auto })}; });
    let page = page
        .style(style! { position: absolute; right: 34px; top: 84px; bottom: 17px; })
        .inset_left(narrow.map(move |narrow| px(if narrow { 34. } else { 34. + list_width + 22. })))
        .opacity(computed(move |_| if narrow.get() { p.get() } else { 1. }))
        .transform_list(computed(move |_| {
            let dx = if narrow.get() { (1. - p.get()) * 60. } else { 0. };
            Transform(vec![TransformOp::Translate(px(dx), px(0.))])
        }))
        .style(style! { display: {computed(move |_| if !narrow.get() || p.get() > 0. { Display::Flex } else { Display::None })}; });
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: box-none; })
        .children((block(at, first, list), block(at, first + 1, page)))
        .into_node()
}

/// `build(key)` in a layer that fills the parent; when `key` changes, the
/// new layer rises in while the old one fades out (0.32 s), or replaces it
/// at once while `hidden` (nothing on screen to fade from).
fn crossfade<K: Clone + PartialEq + 'static>(key: ReadSignal<K>, hidden: impl Fn() -> bool + 'static, build: impl Fn(&K) -> Node + 'static) -> Node {
    let slots = [signal(Some(key.get_clone_untracked())), signal(None::<K>)];
    let front = signal(0_usize);
    let started = signal(-10_f32);
    watch(key, move |key| {
        let key = key.get_clone();
        let f = front.get_untracked();
        if slots[f].get_clone_untracked().as_ref() == Some(&key) {
            return;
        }
        let next = 1 - f;
        let at = if hidden() { -10. } else { super::now() };
        batch(|| {
            slots[next].set(Some(key));
            front.set(next);
            started.set(at);
        });
        super::animate_for(0.4);
    });
    let build = Rc::new(build);
    let layers = (0..2)
        .map(|i| {
            let motion = computed(move |_| {
                let p = super::cubic_out(super::progress(started.get(), 0.32));
                if front.get() == i { (13. * (1. - p), p, true) } else { (0., 1. - p, false) }
            });
            let content = computed(move |_| if motion.get().1 > 0. { slots[i].get_clone() } else { None });
            let build = build.clone();
            flexbox()
                .style(style! {
                    position: absolute; inset: 0px; flex-direction: column;
                    opacity: {motion.map(|(_, alpha, _)| alpha)};
                    transform: {motion.map(|(dy, _, _)| Transform(vec![TransformOp::Translate(px(0.), px(dy))]))};
                    display: {motion.map(|(_, alpha, _)| if alpha > 0. { Display::Flex } else { Display::None })};
                    pointer-events: {motion.map(|(_, _, on)| if on { PointerEvents::BoxNone } else { PointerEvents::None })};
                })
                .children(keyed(content, move |key| match key {
                    Some(key) => build(key),
                    None => flexbox().into_node(),
                }))
                .into_node()
        })
        .collect::<Vec<_>>();
    flexbox().style(style! { position: relative; flex: 1; min-height: 0px; width: 100%; }).children(layers).into_node()
}
