//! Offscreen layers: group opacity, filters, and backdrop blur.
//!
//! [`offscreen`] renders its subtree into a render target and composites the
//! result once. That gives true group opacity (overlapping children do not
//! show through each other) and lets [`Filter`]s such as blur and grayscale
//! process the whole subtree. Content keeps its normal screen position, and
//! ancestor transforms and clips still apply.
//!
//! A node with `backdrop_blur` blurs whatever was drawn behind it, inside the
//! nearest offscreen ancestor (frosted glass). [`layer_host`](crate::overlay::layer::layer_host),
//! and therefore every [`App::new`](crate::App::new) root, becomes that
//! ancestor automatically while a backdrop-blurred node is drawn. Give the
//! root an opaque background so the backdrop has something to sample.
//! Under an opacity below 1, a backdrop blur scales its radius by the opacity
//! and draws opaque, so fading glass frosts and clears instead of showing the
//! page sharp through a translucent blur.
//!
//! Requirements and limits:
//!
//! - OpenGL only; on other backends offscreen layers draw directly and
//!   backdrop blur draws nothing.
//! - Each active layer costs a render target covering its content on screen
//!   and one extra composite of that area per frame; blur adds two passes at
//!   reduced resolution. A layer host renders the whole window offscreen only
//!   while a backdrop blur inside it is drawn. The App overlay's host is
//!   drawn straight onto the window instead: each backdrop blur in it copies
//!   only the window area behind it, Scenes included, so its glass frosts
//!   the page beneath.
//! - Content is drawn into a transparent target with mue's blending, which
//!   composes alpha with "over": a texel holds premultiplied color and the
//!   exact coverage, so translucent content composites as if drawn directly.
//!
//! ```
//! use mue_macroquad::{paint::offscreen::{Filter, offscreen}, node::flexbox, style::Styleable};
//!
//! let _faded_group = offscreen()
//!     .opacity(0.5)
//!     .filter(Filter::Blur(4.))
//!     .children((flexbox().width(40.).height(40.), flexbox().width(40.).height(40.)));
//! ```

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use macroquad::{
    color::{BLACK, WHITE},
    math::{Vec2, Vec4},
    miniquad::{UniformDesc, UniformType},
    prelude::{
        Camera2D, DrawTextureParams, FilterMode, RenderTarget, Texture2D, clear_background,
        draw_rectangle, draw_texture_ex, pop_camera_state, push_camera_state, render_target,
        set_camera,
    },
    window::{get_internal_gl, screen_dpi_scale, screen_height, screen_width},
};
use mue_core::{
    prop::{Prop, PropValue},
    signal::Access,
};

use crate::{
    math::Rect,
    node::{BuildNode, Node, NodeContext, NodeInner, flexbox::use_container},
    paint::material::UiMaterial,
    paint::render::RenderStateGuard,
    style::{Style, Styleable},
};

/// A whole-layer effect applied when an offscreen layer is composited.
#[derive(Clone, Debug)]
pub enum Filter {
    /// Gaussian-like blur with this radius in logical pixels.
    Blur(f32),
    /// Desaturate: 0 keeps colors, 1 is fully gray.
    Grayscale(f32),
    /// Multiply color: 1 keeps colors, 0 is black, above 1 brightens.
    Brightness(f32),
    /// Composite with a custom material instead of the built-in one. The
    /// fragment shader samples `Texture` at `v_uv` and receives `u_opacity`
    /// and the built-in uniforms. A texel stores premultiplied color:
    /// `rgb = color * a` and `alpha = a` (see the module notes).
    Custom(Rc<UiMaterial>),
}

impl PartialEq for Filter {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Blur(a), Self::Blur(b))
            | (Self::Grayscale(a), Self::Grayscale(b))
            | (Self::Brightness(a), Self::Brightness(b)) => a == b,
            (Self::Custom(a), Self::Custom(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}
impl PropValue for Filter {}

/// Per-node offscreen configuration.
pub(crate) struct OffscreenState {
    filters: Prop<Vec<Filter>>,
    opacity: Prop<f32>,
    /// Only render offscreen while a backdrop-blurred node inside it draws.
    backdrop_root: bool,
    /// A backdrop blur inside this root asked for a source since the root
    /// last rendered.
    backdrop_wanted: Cell<bool>,
    /// The root draws straight onto the window (the App overlay): a backdrop
    /// blur inside copies the window area behind it instead of the root
    /// rendering offscreen.
    over_window: bool,
}

impl OffscreenState {
    pub(crate) fn backdrop_root(over_window: bool) -> Rc<Self> {
        Rc::new(Self {
            filters: Prop::Static(Vec::new()),
            opacity: Prop::Static(1.),
            backdrop_root: true,
            backdrop_wanted: Cell::new(false),
            over_window,
        })
    }
}

/// A render target and the logical window rectangle its texture covers.
#[derive(Clone)]
struct Layer {
    target: RenderTarget,
    rect: Rect,
}

mue_core::local! {
    static POOL: RefCell<Vec<((u32, u32), RenderTarget)>> = const { RefCell::new(Vec::new()) };
    /// Layers currently receiving an offscreen subtree, innermost last.
    static SOURCES: RefCell<Vec<Layer>> = const { RefCell::new(Vec::new()) };
    /// Backdrop roots currently rendering, innermost last.
    static BACKDROP_ROOTS: RefCell<Vec<Rc<OffscreenState>>> = const { RefCell::new(Vec::new()) };
    static BACKDROP_USERS: Cell<usize> = const { Cell::new(0) };
    static MATERIALS: RefCell<Option<Materials>> = const { RefCell::new(None) };
    /// The window area behind a backdrop blur in the App overlay, and its
    /// size in pixels.
    static WINDOW_COPY: RefCell<Option<(miniquad::TextureId, (i32, i32))>> = const { RefCell::new(None) };
}

fn supported() -> bool {
    unsafe { get_internal_gl() }.quad_context.info().backend == miniquad::Backend::OpenGl
}

fn window_pixels(scale: f32) -> (u32, u32) {
    let dpi = screen_dpi_scale();
    (
        ((screen_width() * dpi * scale).ceil() as u32).max(1),
        ((screen_height() * dpi * scale).ceil() as u32).max(1),
    )
}

fn window_rect() -> Rect {
    Rect::new(0., 0., screen_width(), screen_height())
}

/// The device-pixel-aligned rectangle covering `bounds` at `scale` of the
/// window's resolution, and its size in pixels. Sizes are rounded up to 32
/// pixels so pooled targets are reused while the bounds move or animate.
fn layer_pixels(bounds: Rect, scale: f32) -> (Rect, (u32, u32)) {
    let px = screen_dpi_scale() * scale;
    let x0 = (bounds.x * px).floor();
    let y0 = (bounds.y * px).floor();
    let w = ((bounds.right() * px).ceil() - x0).max(1.) as u32;
    let h = ((bounds.bottom() * px).ceil() - y0).max(1.) as u32;
    let (w, h) = (w.div_ceil(32) * 32, h.div_ceil(32) * 32);
    (
        Rect::new(x0 / px, y0 / px, w as f32 / px, h as f32 / px),
        (w, h),
    )
}

fn acquire(size: (u32, u32)) -> RenderTarget {
    POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        if let Some(index) = pool.iter().position(|(s, _)| *s == size) {
            return pool.swap_remove(index).1;
        }
        let target = render_target(size.0, size.1);
        target.texture.set_filter(FilterMode::Linear);
        target
    })
}

fn release(target: RenderTarget) {
    let size = (
        target.texture.width() as u32,
        target.texture.height() as u32,
    );
    POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        // Keep a small pool; drop targets larger than the window allows
        // (older window sizes).
        let current = window_pixels(1.);
        pool.retain(|((w, h), _)| *w <= current.0 + 32 && *h <= current.1 + 32);
        if pool.len() < 8 {
            pool.push((size, target));
        }
    });
}

/// Drop pooled render targets, for example after a large resize.
pub fn clear_pool() {
    POOL.with(|pool| pool.borrow_mut().clear());
}

const COMPOSITE: &str = r#"#version 100
precision mediump float;
varying lowp vec2 v_uv;
varying lowp vec4 v_color;
uniform sampler2D Texture;
uniform float u_opacity;
uniform float u_grayscale;
uniform float u_brightness;

void main() {
    vec4 c = texture2D(Texture, v_uv);
    // Content was blended onto transparent black with "over" for alpha:
    // rgb = color * a (premultiplied) and alpha = a. Recover the color.
    float a = clamp(c.a, 0.0, 1.0);
    vec3 rgb = a > 0.0001 ? c.rgb / a : vec3(0.0);
    float gray = dot(rgb, vec3(0.2126, 0.7152, 0.0722));
    rgb = mix(rgb, vec3(gray), clamp(u_grayscale, 0.0, 1.0)) * u_brightness;
    gl_FragColor = vec4(rgb, a * u_opacity);
}
"#;

const BACKDROP: &str = r#"#version 100
precision mediump float;
varying highp vec2 v_pos;
varying lowp vec4 v_color;
uniform sampler2D Texture;
// The logical window rectangle the blurred texture covers.
uniform vec4 u_source;

void main() {
    vec2 uv = vec2(
        (v_pos.x - u_source.x) / u_source.z,
        1.0 - (v_pos.y - u_source.y) / u_source.w
    );
    vec4 c = texture2D(Texture, uv);
    float a = clamp(c.a, 0.0, 1.0);
    vec3 rgb = a > 0.0001 ? c.rgb / a : vec3(0.0);
    gl_FragColor = vec4(rgb, a * v_color.a);
}
"#;

/// The blur passes' vertex shader: [`UI_VERTEX`](crate::paint::material::UI_VERTEX)
/// with full-precision texture coordinates (a low-precision varying steps
/// visibly across a large blurred region on phones).
const BLUR_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;

varying highp vec2 v_uv;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    v_uv = texcoord;
}
"#;

// Four bilinear taps at the corners of a destination texel, each averaging
// a 2 x 2 block: a box filter over the source pixels that texel covers.
const DOWNSAMPLE: &str = r#"#version 100
precision highp float;
varying highp vec2 v_uv;
uniform sampler2D Texture;
uniform vec2 u_step;

void main() {
    vec4 sum = texture2D(Texture, v_uv + vec2(-u_step.x, -u_step.y));
    sum += texture2D(Texture, v_uv + vec2(u_step.x, -u_step.y));
    sum += texture2D(Texture, v_uv + vec2(-u_step.x, u_step.y));
    sum += texture2D(Texture, v_uv + vec2(u_step.x, u_step.y));
    gl_FragColor = sum * 0.25;
}
"#;

// Nine-tap separable kernel; offsets are multiplied by u_step.
const BLUR: &str = r#"#version 100
precision highp float;
varying highp vec2 v_uv;
uniform sampler2D Texture;
uniform vec2 u_step;

void main() {
    vec4 sum = texture2D(Texture, v_uv) * 0.2270270270;
    sum += texture2D(Texture, v_uv + u_step * 1.0) * 0.1945945946;
    sum += texture2D(Texture, v_uv - u_step * 1.0) * 0.1945945946;
    sum += texture2D(Texture, v_uv + u_step * 2.0) * 0.1216216216;
    sum += texture2D(Texture, v_uv - u_step * 2.0) * 0.1216216216;
    sum += texture2D(Texture, v_uv + u_step * 3.0) * 0.0540540541;
    sum += texture2D(Texture, v_uv - u_step * 3.0) * 0.0540540541;
    sum += texture2D(Texture, v_uv + u_step * 4.0) * 0.0162162162;
    sum += texture2D(Texture, v_uv - u_step * 4.0) * 0.0162162162;
    gl_FragColor = sum;
}
"#;

struct Materials {
    composite: UiMaterial,
    backdrop: UiMaterial,
    blur: macroquad::material::Material,
    downsample: macroquad::material::Material,
}

fn with_materials<R>(f: impl FnOnce(&Materials) -> R) -> R {
    MATERIALS.with(|materials| {
        let mut materials = materials.borrow_mut();
        let materials = materials.get_or_insert_with(|| Materials {
            composite: UiMaterial::new(
                COMPOSITE,
                vec![
                    UniformDesc::new("u_opacity", UniformType::Float1),
                    UniformDesc::new("u_grayscale", UniformType::Float1),
                    UniformDesc::new("u_brightness", UniformType::Float1),
                ],
                Vec::new(),
            )
            .expect("offscreen composite material"),
            backdrop: UiMaterial::new(
                BACKDROP,
                vec![UniformDesc::new("u_source", UniformType::Float4)],
                Vec::new(),
            )
            .expect("backdrop material"),
            // Blur passes overwrite their target, so they use no blending.
            blur: macroquad::material::load_material(
                macroquad::miniquad::ShaderSource::Glsl {
                    vertex: BLUR_VERTEX,
                    fragment: BLUR,
                },
                macroquad::material::MaterialParams {
                    uniforms: vec![UniformDesc::new("u_step", UniformType::Float2)],
                    ..Default::default()
                },
            )
            .expect("blur material"),
            downsample: macroquad::material::load_material(
                macroquad::miniquad::ShaderSource::Glsl {
                    vertex: BLUR_VERTEX,
                    fragment: DOWNSAMPLE,
                },
                macroquad::material::MaterialParams {
                    uniforms: vec![UniformDesc::new("u_step", UniformType::Float2)],
                    ..Default::default()
                },
            )
            .expect("downsample material"),
        });
        f(materials)
    })
}

fn layer_camera(target: &RenderTarget, rect: Rect) -> Camera2D {
    Camera2D {
        render_target: Some(target.clone()),
        // Negative zoom.y agrees with mue's top-left scissor coordinates.
        ..Camera2D::from_display_rect(macroquad::math::Rect::new(rect.x, rect.y, rect.w, rect.h))
    }
}

fn reset_draw_state() {
    macroquad::material::gl_use_default_material();
    let gl = unsafe { get_internal_gl() }.quad_gl;
    gl.scissor(None);
    gl.viewport(None);
    gl.draw_mode(macroquad::prelude::DrawMode::Triangles);
}

/// Draw `texture` over the logical window rectangle `rect`, whatever the
/// current node transform is.
fn draw_layer_quad(texture: &Texture2D, rect: Rect) {
    let transform = crate::paint::current_transform();
    let gl = unsafe { get_internal_gl() }.quad_gl;
    let inverse = transform.inverse();
    let neutralize = transform != crate::math::Matrix::IDENTITY && inverse.is_finite();
    if neutralize {
        gl.push_model_matrix(crate::math::model_matrix(inverse));
    }
    draw_texture_ex(
        texture,
        rect.x,
        rect.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(Vec2::new(rect.w, rect.h)),
            flip_y: true,
            ..Default::default()
        },
    );
    if neutralize {
        unsafe { get_internal_gl() }.quad_gl.pop_model_matrix();
    }
}

/// Render `draw` into a fresh target covering `bounds` (logical window
/// coordinates). The caller's camera and draw state are restored
/// afterwards; the node transform stack is kept, so content lands at its
/// normal screen position.
fn capture(bounds: Rect, draw: impl FnOnce()) -> Layer {
    let (rect, size) = layer_pixels(bounds, 1.);
    let target = acquire(size);
    let outer_scissor = unsafe { get_internal_gl() }.quad_gl.get_scissor();
    let outer_origin = crate::paint::target_origin();
    unsafe { get_internal_gl() }.flush();
    push_camera_state();
    let state = RenderStateGuard::enter();
    set_camera(&layer_camera(&target, rect));
    reset_draw_state();
    // Apply the all-channel default pipeline before clearing (see scene pictures).
    draw_rectangle(0., 0., 0., 0., BLACK);
    unsafe { get_internal_gl() }.flush();
    clear_background(macroquad::color::Color::new(0., 0., 0., 0.));
    // Scissors are in target pixels: move the enclosing clip into this one.
    let dpi = screen_dpi_scale();
    let origin = (rect.x * dpi, rect.y * dpi);
    let shift = (
        (outer_origin.0 - origin.0).round() as i32,
        (outer_origin.1 - origin.1).round() as i32,
    );
    unsafe { get_internal_gl() }
        .quad_gl
        .scissor(outer_scissor.map(|(x, y, w, h)| (x + shift.0, y + shift.1, w, h)));
    crate::paint::set_target_origin(origin);
    let layer = Layer { target, rect };
    SOURCES.with(|sources| sources.borrow_mut().push(layer.clone()));
    draw();
    SOURCES.with(|sources| sources.borrow_mut().pop());
    unsafe { get_internal_gl() }.flush();
    crate::paint::set_target_origin(outer_origin);
    drop(state);
    pop_camera_state();
    layer
}

/// Copy the window's pixels under `bounds` (logical window coordinates,
/// clipped to the window) into a reused texture: the source of a backdrop
/// blur drawn straight onto the window. Only valid while the window's
/// framebuffer is bound, with batched draws flushed.
fn copy_window(bounds: Rect) -> Option<(Texture2D, Rect)> {
    let dpi = screen_dpi_scale();
    let (width, height) = macroquad::miniquad::window::screen_size();
    let x0 = (bounds.x * dpi).floor().max(0.);
    let y0 = (bounds.y * dpi).floor().max(0.);
    let x1 = (bounds.right() * dpi).ceil().min(width.round());
    let y1 = (bounds.bottom() * dpi).ceil().min(height.round());
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let ctx = unsafe { get_internal_gl() }.quad_context;
    let size = ((x1 - x0) as i32, (y1 - y0) as i32);
    let (id, reuse) = WINDOW_COPY.with(|copy| {
        let mut copy = copy.borrow_mut();
        let (id, allocated) = copy.get_or_insert_with(|| {
            // RGB: copying alpha from a window without an alpha channel
            // fails on OpenGL ES and WebGL; sampled, RGB reads as opaque.
            let id = ctx.new_render_texture(miniquad::TextureParams {
                format: miniquad::TextureFormat::RGB8,
                width: 1,
                height: 1,
                min_filter: miniquad::FilterMode::Linear,
                mag_filter: miniquad::FilterMode::Linear,
                ..Default::default()
            });
            (id, (0, 0))
        });
        let same = *allocated == size;
        *allocated = size;
        (*id, same)
    });
    #[allow(unreachable_patterns)] // Metal exists on Apple targets only.
    let raw = match unsafe { ctx.texture_raw_id(id) } {
        miniquad::RawId::OpenGl(raw) => raw,
        _ => return None,
    };
    unsafe {
        use miniquad::gl::*;
        let mut previous = 0;
        glGetIntegerv(GL_TEXTURE_BINDING_2D, &mut previous);
        glBindTexture(GL_TEXTURE_2D, raw);
        // GL rows count up from the bottom of the window. Redefining the
        // storage stalls mobile drivers, so a copy of the same size reuses it.
        let (x, y) = (x0 as _, (height.round() - y1) as _);
        if reuse {
            glCopyTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, x, y, size.0, size.1);
        } else {
            glCopyTexImage2D(GL_TEXTURE_2D, 0, GL_RGB, x, y, size.0, size.1, 0);
        }
        glBindTexture(GL_TEXTURE_2D, previous as _);
    }
    // Unmanaged wrapper: the slot owns the texture.
    Some((
        Texture2D::from_miniquad_texture(id),
        Rect::new(x0 / dpi, y0 / dpi, (x1 - x0) / dpi, (y1 - y0) / dpi),
    ))
}

/// Blur `texture`, which covers `source_rect` (logical window coordinates),
/// into a new layer. Only `region` (grown by the blur's reach) is processed
/// when given.
fn blur(texture: &Texture2D, source_rect: Rect, radius: f32, region: Option<Rect>) -> Layer {
    let dpi = screen_dpi_scale();
    let radius_px = radius.max(0.) * dpi;
    // Halve the resolution until the radius spans at most 6 pixels of it:
    // four taps a side then sit at most 1.5 pixels apart, which bilinear
    // sampling still smooths. Wider gaps show the taps as a grid of copies
    // (a radius animating through the middle values did).
    let mut scale = 1.;
    while radius_px * scale > 6. && scale > 0.0625 {
        scale *= 0.5;
    }
    let reach = radius.max(0.) + 1.;
    let bounds = region
        .and_then(|region| {
            Rect::new(
                region.x - reach,
                region.y - reach,
                region.w + 2. * reach,
                region.h + 2. * reach,
            )
            .intersect(&source_rect)
        })
        .unwrap_or(source_rect);
    let (rect, size) = layer_pixels(bounds, scale);
    let first = acquire(size);
    let second = acquire(size);
    let outer_origin = crate::paint::target_origin();
    let state = RenderStateGuard::enter();
    push_camera_state();
    let pass = |down: bool, target: &RenderTarget, input: &Texture2D, input_rect: Rect, step: Vec2| {
        set_camera(&layer_camera(target, rect));
        reset_draw_state();
        with_materials(|materials| {
            let material = if down { &materials.downsample } else { &materials.blur };
            material.set_uniform("u_step", step);
            macroquad::material::gl_use_material(material);
        });
        draw_layer_quad(input, input_rect);
        unsafe { get_internal_gl() }.flush();
        macroquad::material::gl_use_default_material();
    };
    crate::paint::set_target_origin((0., 0.));
    // At a reduced resolution, box-filter the source down first: sampled
    // straight from full resolution with wide steps, the blur would alias
    // into visible copies and blocks.
    let low_px = rect.w * dpi * scale;
    let low_py = rect.h * dpi * scale;
    let (input, input_rect, input_px) = if scale < 1. {
        let reach = 0.25 / scale;
        pass(
            true,
            &second,
            texture,
            source_rect,
            Vec2::new(reach / (source_rect.w * dpi), reach / (source_rect.h * dpi)),
        );
        (&second.texture, rect, Vec2::new(low_px, low_py))
    } else {
        (
            texture,
            source_rect,
            Vec2::new(source_rect.w * dpi, source_rect.h * dpi),
        )
    };
    // Four taps on each side cover the radius, in pixels of the pass's
    // resolution, so both axes reach the same distance.
    let tap = (radius_px * scale / 4.).max(1.);
    pass(false, &first, input, input_rect, Vec2::new(tap / input_px.x, 0.));
    pass(false, &second, &first.texture, rect, Vec2::new(0., tap / low_py));
    crate::paint::set_target_origin(outer_origin);
    pop_camera_state();
    drop(state);
    release(first);
    Layer {
        target: second,
        rect,
    }
}

fn composite(layer: &Layer, filters: &[Filter], opacity: f32) {
    let mut grayscale = 0.;
    let mut brightness = 1.;
    let mut blur_radius = 0.;
    let mut custom = None;
    for filter in filters {
        match filter {
            Filter::Blur(radius) => blur_radius += radius.max(0.),
            Filter::Grayscale(amount) => grayscale = f32::max(grayscale, *amount),
            Filter::Brightness(factor) => brightness *= factor.max(0.),
            Filter::Custom(material) => custom = Some(material.clone()),
        }
    }
    let blurred = (blur_radius > 0.).then(|| blur(&layer.target.texture, layer.rect, blur_radius, None));
    let shown = blurred.as_ref().unwrap_or(layer);
    let (texture, rect) = (&shown.target.texture, shown.rect);
    match custom {
        Some(material) => {
            material.set_uniform("u_opacity", opacity);
            material.with(|| draw_layer_quad(texture, rect));
        }
        None => with_materials(|materials| {
            let material = &materials.composite;
            material.set_uniform("u_opacity", opacity);
            material.set_uniform("u_grayscale", grayscale);
            material.set_uniform("u_brightness", brightness);
            material.with(|| draw_layer_quad(texture, rect));
        }),
    }
    unsafe { get_internal_gl() }.flush();
    if let Some(blurred) = blurred {
        release(blurred.target);
    }
}

/// Total blur radius of `filters`: how far the layer's content spreads.
fn blur_reach(filters: &[Filter]) -> f32 {
    filters
        .iter()
        .map(|filter| match filter {
            Filter::Blur(radius) => radius.max(0.),
            _ => 0.,
        })
        .sum()
}

fn grow(rect: Rect, by: f32) -> Rect {
    Rect::new(rect.x - by, rect.y - by, rect.w + 2. * by, rect.h + 2. * by)
}

/// Render a node body through its offscreen state, or directly when
/// inactive. `ink` is the subtree's extent in logical window coordinates
/// when known; the layer covers only that (and what a blur spreads it to),
/// within the window and the active clip.
pub(crate) fn render(state: &Rc<OffscreenState>, ink: Option<Rect>, body: impl FnOnce()) {
    if !supported() {
        body();
        return;
    }
    if state.backdrop_root && state.over_window {
        // Drawn straight onto the window: a backdrop blur inside copies the
        // area behind it from there.
        BACKDROP_ROOTS.with(|roots| roots.borrow_mut().push(state.clone()));
        body();
        BACKDROP_ROOTS.with(|roots| roots.borrow_mut().pop());
        return;
    }
    if state.backdrop_root {
        // Capture the whole window only while a backdrop blur inside drew
        // last frame. Mounted but hidden blurs (retained pages, culled
        // subtrees) cost nothing.
        let wanted =
            state.backdrop_wanted.replace(false) && BACKDROP_USERS.with(Cell::get) > 0;
        BACKDROP_ROOTS.with(|roots| roots.borrow_mut().push(state.clone()));
        if wanted {
            let layer = capture(window_rect(), body);
            composite(&layer, &[], 1.);
            release(layer.target);
        } else {
            body();
        }
        BACKDROP_ROOTS.with(|roots| roots.borrow_mut().pop());
        return;
    }
    let opacity = state.opacity.get();
    if opacity <= 0. {
        return;
    }
    let filters = state.filters.get_clone();
    let reach = blur_reach(&filters);
    let bounds = grow(ink.unwrap_or_else(window_rect), reach);
    let visible = window_rect().intersect(&bounds).and_then(|bounds| {
        // A blur pulls in content from up to `reach` outside the clip.
        match crate::paint::current_clip_logical() {
            Some(clip) => grow(clip, reach).intersect(&bounds),
            None => Some(bounds),
        }
    });
    let Some(bounds) = visible.filter(|bounds| bounds.w > 0. && bounds.h > 0.) else {
        return;
    };
    let layer = capture(bounds, body);
    composite(&layer, &filters, opacity);
    release(layer.target);
}

/// Register a node that uses backdrop blur for its lifetime.
pub(crate) fn backdrop_user() -> BackdropUser {
    BACKDROP_USERS.with(|users| users.set(users.get() + 1));
    BackdropUser
}

pub(crate) struct BackdropUser;

impl Drop for BackdropUser {
    fn drop(&mut self) {
        let _ = BACKDROP_USERS.try_with(|users| users.set(users.get().saturating_sub(1)));
    }
}

/// Fill `shape` (built in the node's local space) with a blurred copy of what
/// the nearest offscreen ancestor has drawn so far. `region` is the shape's
/// extent in logical window coordinates; only it is blurred.
pub(crate) fn draw_backdrop(radius: f32, region: Rect, shape: impl FnOnce(&Texture2D)) {
    if !supported() {
        return;
    }
    // Ask the enclosing backdrop root to capture from the next frame on;
    // one drawn over the window needs no capture.
    let over_window = BACKDROP_ROOTS.with(|roots| {
        let roots = roots.borrow();
        let root = roots.last();
        if let Some(root) = root {
            root.backdrop_wanted.set(true);
        }
        root.is_some_and(|root| root.over_window)
    });
    let source = SOURCES.with(|sources| sources.borrow().last().cloned());
    unsafe { get_internal_gl() }.flush();
    let blurred = match source {
        Some(source) => blur(&source.target.texture, source.rect, radius, Some(region)),
        None if over_window => {
            let Some((texture, rect)) = copy_window(grow(region, radius + 1.)) else {
                return;
            };
            blur(&texture, rect, radius, Some(region))
        }
        None => return,
    };
    with_materials(|materials| {
        let material = &materials.backdrop;
        let rect = blurred.rect;
        material.set_uniform("u_source", Vec4::new(rect.x, rect.y, rect.w, rect.h));
        material.with(|| shape(&blurred.target.texture));
    });
    unsafe { get_internal_gl() }.flush();
    release(blurred.target);
}

/// Builder returned by [`offscreen`].
pub struct OffscreenBuilder {
    filters: Vec<Filter>,
    dynamic_filters: Option<Prop<Vec<Filter>>>,
    style: Style,
}

/// A flex container whose subtree is rendered offscreen and composited with
/// its `opacity` and filters.
pub fn offscreen() -> OffscreenBuilder {
    OffscreenBuilder {
        filters: Vec::new(),
        dynamic_filters: None,
        style: Style::new(),
    }
}

impl OffscreenBuilder {
    /// Append a filter.
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filters.push(filter);
        self
    }

    /// Replace all filters with a reactive list.
    pub fn filters(mut self, filters: impl Into<Prop<Vec<Filter>>>) -> Self {
        self.dynamic_filters = Some(filters.into());
        self
    }
}

impl Styleable for OffscreenBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for OffscreenBuilder {
    fn build(self, mut ctx: NodeContext) -> Node {
        let Self {
            filters,
            dynamic_filters,
            mut style,
        } = self;
        // The layer applies opacity once when compositing; children draw opaque.
        let opacity = style.declared_opacity().unwrap_or(Prop::Static(1.));
        let _ = style.take_opacity();
        let filters = dynamic_filters.unwrap_or(Prop::Static(filters));
        ctx.push_style(style);
        ctx.finish(Style::new(), move |style| {
            use_container(style);
            NodeInner::with_mut(|node| {
                node.offscreen = Some(Rc::new(OffscreenState {
                    filters,
                    opacity,
                    backdrop_root: false,
                    backdrop_wanted: Cell::new(false),
                    over_window: false,
                }));
            });
        })
    }
}
