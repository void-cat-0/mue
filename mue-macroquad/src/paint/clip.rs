//! Rounded and sector clipping for immediate UI subtrees.
//!
//! A clip is a material scope: it replaces the current pipeline with an alpha
//! mask while the subtree draws. Retained geometry is used only while the current
//! material has a matching retained shader; otherwise nodes draw immediate geometry.
//!
//! While mue batches (see [`crate::paint::material::begin_batching`]), the
//! innermost rounded clip under an axis-aligned transform is not a uniform:
//! immediate geometry carries it in its vertices. Siblings with their own
//! rounded clips (cards in a grid, say) then share one draw call, and only
//! the clips around them (a list's edge fade) select a material.

use std::cell::{Cell, RefCell};

use macroquad::{math::vec4, retained::RetainedMaterial};
use mue_core::prop::PropValue;

use crate::{
    math::{Matrix, Rect, Vector, model_matrix},
    paint::current_transform,
};

const TAU: f32 = std::f32::consts::TAU;

const CLIP_FRAGMENT_PREFIX: &str = r#"#version 100
precision highp float;

varying highp vec2 v_pos;
varying lowp vec2 v_uv;
varying lowp vec4 v_color;
uniform sampler2D Texture;
"#;

const CLIP_FRAGMENT_SUFFIX: &str = r#"
void main() {
    vec4 tex = texture2D(Texture, v_uv);
    gl_FragColor = tex * v_color;
    gl_FragColor.a *= combined_clip_mask(v_pos);
}
"#;

#[derive(Clone, Copy)]
struct ClipMask {
    data: [f32; 4],
    shape: [f32; 4],
    inverse: macroquad::math::Mat4,
}

#[derive(Clone)]
struct ClipMaterials {
    /// The batch pipeline with this many uniform clips.
    immediate: macroquad::material::Material,
    /// The retained partner of the same clips, all as uniforms.
    retained: Option<RetainedMaterial>,
}

/// A rounded clip carried by vertices: its rectangle in window space (the
/// space of `v_pos`) and corner radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VertexClip {
    pub rect: Rect,
    pub radius: f32,
}

impl VertexClip {
    /// Whether `inner`'s rounded shape lies inside this clip's, so this clip
    /// does nothing to geometry clipped to `inner`. Checked at the ends and
    /// middle of each of `inner`'s corner arcs (its corner itself when
    /// square): a node clipped to the same rounded box as its parent, or to
    /// a pill inside a card, is inside.
    fn contains(self, inner: VertexClip) -> bool {
        let inset = 0.01;
        let rect = Rect::new(inner.rect.x + inset, inner.rect.y + inset, inner.rect.w - 2. * inset, inner.rect.h - 2. * inset);
        let r = inner.radius.max(0.).min(rect.w.min(rect.h) * 0.5);
        let diagonal = r * (1. - std::f32::consts::FRAC_1_SQRT_2);
        [(rect.x, rect.y, 1., 1.), (rect.right(), rect.y, -1., 1.), (rect.x, rect.bottom(), 1., -1.), (rect.right(), rect.bottom(), -1., -1.)]
            .into_iter()
            .flat_map(|(x, y, sx, sy)| {
                [Vector::new(x + sx * r, y), Vector::new(x, y + sy * r), Vector::new(x + sx * diagonal, y + sy * diagonal)]
            })
            .all(|point| contains_rounded(self.rect, self.radius, point))
    }

    /// Put this clip in `vertex` (see the batch vertex shader).
    pub(crate) fn apply(self, vertex: &mut macroquad::models::Vertex) {
        let r = self.rect;
        let radius = (self.radius * 4.).round().max(0.);
        vertex.normal = vec4(r.x, r.y, r.right(), radius * 16.);
        vertex.position.z = r.bottom();
    }
}

mue_core::local! {
    /// Every clip around the subtree drawing now, outermost first.
    static CLIP_STACK: RefCell<Vec<ClipMask>> = const { RefCell::new(Vec::new()) };
    /// Set when immediate geometry carries the last clip of the stack in
    /// its vertices instead of a uniform.
    static VERTEX_CLIP: Cell<Option<VertexClip>> = const { Cell::new(None) };
    static CLIP_MATERIALS: RefCell<Vec<Option<ClipMaterials>>> = const { RefCell::new(Vec::new()) };
}

/// Every clip around the current subtree: custom materials apply all of
/// them as uniforms.
pub(crate) fn active_clip_depth() -> usize {
    CLIP_STACK.with_borrow(|stack| stack.len())
}

/// The clip immediate geometry should carry in its vertices, if any.
pub(crate) fn vertex_clip() -> Option<VertexClip> {
    VERTEX_CLIP.get()
}

pub(crate) fn clip_uniforms(depth: usize) -> Vec<macroquad::miniquad::UniformDesc> {
    let mut uniforms = Vec::with_capacity(depth * 3);
    for index in 0..depth {
        uniforms.push(macroquad::miniquad::UniformDesc::new(
            &format!("clip_shape_{index}"),
            macroquad::miniquad::UniformType::Float4,
        ));
        uniforms.push(macroquad::miniquad::UniformDesc::new(
            &format!("clip_data_{index}"),
            macroquad::miniquad::UniformType::Float4,
        ));
        uniforms.push(macroquad::miniquad::UniformDesc::new(
            &format!("clip_inverse_{index}"),
            macroquad::miniquad::UniformType::Mat4,
        ));
    }
    uniforms
}

pub(crate) fn clip_shader_helpers(depth: usize) -> String {
    let mut source = String::from("const float CLIP_TAU = 6.28318530718;\n");
    for index in 0..depth {
        source.push_str(&format!(
            "uniform highp vec4 clip_shape_{index};\nuniform highp vec4 clip_data_{index};\nuniform highp mat4 clip_inverse_{index};\n"
        ));
    }
    source.push_str("float combined_clip_mask(vec2 global_pos) {\n    float combined = 1.0;\n");
    for index in 0..depth {
        source.push_str(&format!(
            "    vec4 local_h_{index} = clip_inverse_{index} * vec4(global_pos, 0.0, 1.0);\n    vec2 local_{index} = local_h_{index}.xy / local_h_{index}.w;\n    float mask_{index};\n    if (clip_shape_{index}.x < 0.5) {{\n        vec2 half_size = (clip_data_{index}.zw - clip_data_{index}.xy) * 0.5;\n        vec2 center = clip_data_{index}.xy + half_size;\n        vec2 q = abs(local_{index} - center) - half_size + vec2(clip_shape_{index}.y);\n        float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - clip_shape_{index}.y;\n        mask_{index} = 1.0 - smoothstep(-0.5, 0.5, d);\n    }} else if (clip_shape_{index}.x > 1.5) {{\n        vec2 lo = clip_data_{index}.xy;\n        vec2 hi = clip_data_{index}.zw;\n        float p = clip_shape_{index}.x < 2.5 ? local_{index}.y : local_{index}.x;\n        float a0 = clip_shape_{index}.x < 2.5 ? lo.y : lo.x;\n        float a1 = clip_shape_{index}.x < 2.5 ? hi.y : hi.x;\n        float start = clip_shape_{index}.y > 0.0 ? clamp((p - a0) / clip_shape_{index}.y, 0.0, 1.0) : 1.0;\n        float end = clip_shape_{index}.z > 0.0 ? clamp((a1 - p) / clip_shape_{index}.z, 0.0, 1.0) : 1.0;\n        mask_{index} = start * end;\n    }} else {{\n        float a = atan(local_{index}.y - clip_data_{index}.y, local_{index}.x - clip_data_{index}.x);\n        float span = mod(clip_shape_{index}.z - clip_shape_{index}.y, CLIP_TAU);\n        float rel = mod(a - clip_shape_{index}.y, CLIP_TAU);\n        float edge = min(rel, span - rel);\n        mask_{index} = clip_shape_{index}.w > 0.0 ? smoothstep(0.0, clip_shape_{index}.w, edge) : step(0.0, edge);\n    }}\n    combined *= mask_{index};\n"
        ));
    }
    source.push_str("    return combined;\n}\n");
    source
}

/// Upload the first `depth` clips to the immediate material and all of
/// them to the retained one.
fn apply_active_clip_uniforms(
    immediate: &macroquad::material::Material,
    depth: usize,
    retained: Option<&RetainedMaterial>,
) {
    CLIP_STACK.with_borrow(|stack| {
        for (index, clip) in stack.iter().enumerate() {
            let shape_name = format!("clip_shape_{index}");
            let data_name = format!("clip_data_{index}");
            let inverse_name = format!("clip_inverse_{index}");
            let shape = vec4(clip.shape[0], clip.shape[1], clip.shape[2], clip.shape[3]);
            let data = vec4(clip.data[0], clip.data[1], clip.data[2], clip.data[3]);
            if index < depth {
                immediate.set_uniform(&shape_name, shape);
                immediate.set_uniform(&data_name, data);
                immediate.set_uniform(&inverse_name, clip.inverse);
            }
            if let Some(retained) = retained {
                retained.set_vec4(&shape_name, shape);
                retained.set_vec4(&data_name, data);
                retained.set_mat4(&inverse_name, clip.inverse);
            }
        }
    });
}

/// Upload the active clips to a clip-aware variant of a custom material.
pub(crate) fn apply_clip_uniforms(material: &macroquad::material::Material) {
    CLIP_STACK.with_borrow(|stack| {
        for (index, clip) in stack.iter().enumerate() {
            let shape = vec4(clip.shape[0], clip.shape[1], clip.shape[2], clip.shape[3]);
            let data = vec4(clip.data[0], clip.data[1], clip.data[2], clip.data[3]);
            material.set_uniform(&format!("clip_shape_{index}"), shape);
            material.set_uniform(&format!("clip_data_{index}"), data);
            material.set_uniform(&format!("clip_inverse_{index}"), clip.inverse);
        }
    });
}

fn clip_material(depth: usize) -> ClipMaterials {
    CLIP_MATERIALS.with_borrow_mut(|materials| {
        if materials.len() < depth {
            materials.resize_with(depth, || None);
        }
        materials[depth - 1]
            .get_or_insert_with(|| {
                let uniforms = clip_uniforms(depth);
                let mut fragment = String::from(CLIP_FRAGMENT_PREFIX);
                fragment.push_str(&clip_shader_helpers(depth));
                fragment.push_str(CLIP_FRAGMENT_SUFFIX);
                let retained = RetainedMaterial::new(&fragment, &uniforms, &[]);
                let immediate =
                    crate::paint::material::load_batch_material(depth, uniforms).expect("clip material");
                ClipMaterials {
                    immediate,
                    retained,
                }
            })
            .clone()
    })
}

struct ClipStackGuard {
    /// The vertex clip this one replaced, restored to the stack.
    replaced: Option<ClipMask>,
    vertex: Option<VertexClip>,
}

impl Drop for ClipStackGuard {
    fn drop(&mut self) {
        CLIP_STACK.with_borrow_mut(|stack| {
            stack.pop();
            if let Some(replaced) = self.replaced.take() {
                stack.push(replaced);
            }
        });
        VERTEX_CLIP.set(self.vertex);
    }
}

/// Draw inside `clip`. `vertex` is the same clip as vertices can carry it,
/// when it is a rounded rectangle under an axis-aligned transform.
fn with_clip_mask<R>(clip: ClipMask, vertex: Option<VertexClip>, draw: impl FnOnce() -> R) -> R {
    let vertex = vertex.filter(|_| crate::paint::material::batching());
    let outer = VERTEX_CLIP.get();
    // A vertex clip inside the outer vertex clip's shape makes the outer
    // one redundant: it takes its place, and the uniforms stay the same.
    let replace = matches!((vertex, outer), (Some(inner), Some(outer)) if outer.contains(inner));
    let replaced = CLIP_STACK.with_borrow_mut(|stack| {
        let replaced = if replace { stack.pop() } else { None };
        stack.push(clip);
        replaced
    });
    VERTEX_CLIP.set(vertex);
    let _stack_guard = ClipStackGuard { replaced, vertex: outer };
    let depth = active_clip_depth() - usize::from(vertex.is_some());
    if depth == 0 {
        return crate::paint::material::with_default_material(draw);
    }
    let materials = clip_material(depth);
    let retained = if vertex.is_none() { materials.retained.clone() } else { None };
    apply_active_clip_uniforms(&materials.immediate, depth, retained.as_ref());
    crate::paint::material::with_material_and_retained(&materials.immediate, retained, draw)
}

/// The clip as vertices carry it, when `transform` only scales (evenly) and
/// moves.
fn vertex_clip_for(transform: Matrix, rect: Rect, radius: f32) -> Option<VertexClip> {
    let c = transform.to_cols_array();
    let (sx, sy) = (c[0], c[4]);
    let axis_aligned = c[1].abs() < 1e-6
        && c[3].abs() < 1e-6
        && c[2].abs() < 1e-9
        && c[5].abs() < 1e-9
        && (c[8] - 1.).abs() < 1e-6;
    if !axis_aligned || sx <= 0. || (sx - sy).abs() > sx.max(sy) * 1e-3 {
        return None;
    }
    Some(VertexClip {
        rect: Rect::new(rect.x * sx + c[6], rect.y * sy + c[7], rect.w * sx, rect.h * sy),
        radius: radius * sx,
    })
}

/// Draw a subtree clipped to a rounded rect.
///
/// rect is in the node's layout coordinates. The shader maps global v_pos back
/// through the inverse model, so rotation and scale are exact for the mask.
pub fn with_clip_radius<R>(rect: Rect, radius: f32, draw: impl FnOnce() -> R) -> R {
    if radius <= 0. || rect.w <= 0. || rect.h <= 0. {
        return draw();
    }

    let transform = current_transform();
    let inverse = transform.inverse();
    if !inverse.is_finite() || inverse.determinant().abs() < f32::EPSILON {
        return draw();
    }

    let radius = radius.min(rect.w.min(rect.h) * 0.5);
    if radius <= 0. {
        return draw();
    }

    with_clip_mask(
        ClipMask {
            data: [rect.x, rect.y, rect.right(), rect.bottom()],
            shape: [0., radius, 0., 0.],
            inverse: model_matrix(inverse),
        },
        vertex_clip_for(transform, rect, radius),
        draw,
    )
}

/// Fade a subtree out toward two edges of `rect`: over `start` logical
/// pixels at the top (or left, when `vertical` is false) and `end` at the
/// bottom (or right). A zero length leaves that edge sharp. Text, shapes,
/// and images inside all fade; nested clips combine.
pub fn with_clip_fade<R>(rect: Rect, fade: EdgeFade, draw: impl FnOnce() -> R) -> R {
    if (fade.start <= 0. && fade.end <= 0.) || rect.w <= 0. || rect.h <= 0. {
        return draw();
    }
    let transform = current_transform();
    let inverse = transform.inverse();
    if !inverse.is_finite() || inverse.determinant().abs() < f32::EPSILON {
        return draw();
    }
    with_clip_mask(
        ClipMask {
            data: [rect.x, rect.y, rect.right(), rect.bottom()],
            shape: [if fade.vertical { 2. } else { 3. }, fade.start.max(0.), fade.end.max(0.), 0.],
            inverse: model_matrix(inverse),
        },
        None,
        draw,
    )
}

/// How a node's content fades toward its edges; see [`with_clip_fade`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeFade {
    /// Fade along y (top and bottom) rather than x (left and right).
    pub vertical: bool,
    /// Length of the fade at the top or left edge, in logical pixels.
    pub start: f32,
    /// Length of the fade at the bottom or right edge.
    pub end: f32,
}

impl PropValue for EdgeFade {}

/// An angular sector clip.
///
/// center is relative to the node's layout origin; start/end are radians in
/// local layout space (0 is +x, positive is +y/down). feather softens both
/// angular edges. The node transform applies to the sector shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sector {
    pub center: Vector,
    pub start: f32,
    pub end: f32,
    pub feather: f32,
}

impl Default for Sector {
    fn default() -> Self {
        Self {
            center: Vector::ZERO,
            start: 0.,
            end: 0.,
            feather: 0.,
        }
    }
}

impl Sector {
    pub fn new(center: Vector, start: f32, end: f32) -> Self {
        Self {
            center,
            start,
            end,
            feather: 0.,
        }
    }

    pub fn feather(mut self, feather: f32) -> Self {
        self.feather = feather.max(0.);
        self
    }

    /// Normalized clockwise span in [0, TAU).
    pub fn span(self) -> f32 {
        let mut span = (self.end - self.start) % TAU;
        if span < 0. {
            span += TAU;
        }
        span
    }

    /// A zero or full-circle span draws everything and is not a clip.
    pub fn is_visible(self) -> bool {
        let span = self.span();
        span > 0. && span < TAU - 1e-4
    }
}

impl PropValue for Sector {}

/// Whether point is inside the node's rounded/sector clip.
///
/// point is in the node's local layout coordinates. A visible sector takes
/// precedence over a rounded radius, matching render order.
pub(crate) fn contains_point(
    rect: Rect,
    radius: Option<f32>,
    sector: Option<Sector>,
    point: Vector,
) -> bool {
    if let Some(sector) = sector
        && sector.is_visible()
    {
        return contains_sector(rect, sector, point);
    }
    if let Some(radius) = radius
        && radius > 0.
    {
        return contains_rounded(rect, radius, point);
    }
    true
}

fn contains_rounded(rect: Rect, radius: f32, point: Vector) -> bool {
    if !rect.contains(&point) {
        return false;
    }
    let radius = radius.max(0.).min(rect.w.min(rect.h) * 0.5);
    if radius <= 0. {
        return true;
    }
    // With the radius at half the side (a circle, a pill), rounding can put
    // `x + r` a hair past `right - r`; `clamp` panics on that.
    let (left, top) = (rect.x + radius, rect.y + radius);
    let cx = point.x.clamp(left, (rect.right() - radius).max(left));
    let cy = point.y.clamp(top, (rect.bottom() - radius).max(top));
    let dx = point.x - cx;
    let dy = point.y - cy;
    dx * dx + dy * dy <= radius * radius
}

fn contains_sector(rect: Rect, sector: Sector, point: Vector) -> bool {
    let center = rect.min() + sector.center;
    let angle = (point.y - center.y).atan2(point.x - center.x);
    let span = sector.span();
    let rel = (angle - sector.start).rem_euclid(TAU);
    if rel > span {
        return false;
    }
    let edge = rel.min(span - rel);
    edge > 0.
}

/// Draw a subtree clipped to an angular sector.
///
/// rect is the node's layout rect; center is relative to its origin. The shader
/// maps global v_pos back through the inverse model, so rotation, scale, and
/// shear apply to the sector shape.
pub(crate) fn with_clip_sector<R>(rect: Rect, sector: Sector, draw: impl FnOnce() -> R) -> R {
    if !sector.is_visible() {
        return draw();
    }

    let transform = current_transform();
    let inverse = transform.inverse();
    if !inverse.is_finite() || inverse.determinant().abs() < f32::EPSILON {
        return draw();
    }

    let center = rect.min() + sector.center;
    let span = sector.span();
    let feather = sector.feather.clamp(0., span * 0.5);

    with_clip_mask(
        ClipMask {
            data: [center.x, center.y, 0., 0.],
            shape: [1., sector.start, sector.end, feather],
            inverse: model_matrix(inverse),
        },
        None,
        draw,
    )
}
