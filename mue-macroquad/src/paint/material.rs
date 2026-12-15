//! Immediate-mode UI materials.
//!
//! A UiMaterial pairs a fragment shader with the fixed vertex shader that
//! exposes mue's global position (v_pos), texture coordinate (v_uv), and
//! color (v_color). Use with_material or UiMaterial::with around the draws
//! that should use it.
//!
//! # Built-in uniforms
//!
//! Every UiMaterial also declares these uniforms, which [`UiMaterial::with`]
//! and [`UiMaterial::with_rect`] fill before drawing. Declare the ones you use
//! in the fragment shader; unused ones cost nothing.
//!
//! | Uniform | Type | Value |
//! | --- | --- | --- |
//! | `u_time` | `float` | Seconds since the host started (macroquad time) |
//! | `u_resolution` | `vec2` | Window size in logical pixels (the range of `v_pos`) |
//! | `u_dpi` | `float` | Physical pixels per logical pixel |
//! | `u_rect` | `vec4` | `x, y, w, h` of the drawn rectangle, set by `with_rect` or [`shader_box`](fn@crate::node::shader_box) |
//!
//! # Clipping
//!
//! Inside rounded or sector clips (`overflow: hidden` with a radius), a
//! UiMaterial draws with a variant of its fragment shader that multiplies the
//! alpha by the clip mask, like mue's own shapes. The variant is compiled the
//! first time it is needed for a clip depth; uniforms and textures set on the
//! material reach every variant.

use std::{cell::RefCell, ops::Range, rc::Rc};

use macroquad::{
    Error,
    material::{Material, MaterialParams, gl_use_default_material, gl_use_material, load_material},
    math::{Mat4, Vec2, Vec3, Vec4},
    miniquad::{
        BlendFactor, BlendState, BlendValue, Equation, PipelineParams, ShaderSource, UniformDesc,
        UniformType,
    },
    prelude::GlPipeline,
    retained::{self, RetainedMaterial, RetainedMesh},
    texture::Texture2D,
    window::get_internal_gl,
};

/// Uniforms every UiMaterial declares; see the module documentation.
pub const GLOBAL_UNIFORMS: [(&str, UniformType); 4] = [
    ("u_time", UniformType::Float1),
    ("u_resolution", UniformType::Float2),
    ("u_dpi", UniformType::Float1),
    ("u_rect", UniformType::Float4),
];

/// Vertex shader shared by every UiMaterial.
///
/// v_pos is the position after Model, i.e. macroquad's global UI space.
/// Phira's pos0 = position.xy assumes vertices are already global; mue keeps
/// vertices local and applies Model, so a material must use this varying.
///
/// Under a perspective transform the position after Model is homogeneous,
/// and only its division by w is the point on screen. A varying of the
/// divided point would be interpolated wrongly (GLSL ES 1.0 has no
/// `noperspective`), so the shader passes the homogeneous parts, and each
/// fragment shader's `varying .. v_pos;` declaration is rewritten into a
/// macro that divides them (see [`UiMaterial::new`]).
pub const UI_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying highp vec2 v_pos_h;
varying highp float v_pos_w;
varying lowp vec2 v_uv;
varying lowp vec4 v_color;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    vec4 world = Model * vec4(position, 1.0);
    gl_Position = Projection * world;
    v_pos_h = world.xy;
    v_pos_w = world.w;
    v_uv = texcoord;
    v_color = color0 / 255.0;
}
"#;

/// How many textures one batched draw call samples (GLES 2 guarantees 8
/// texture units).
pub(crate) const BATCH_TEXTURE_SLOTS: usize = 8;

/// Vertex shader of mue's batch pipelines: [`UI_VERTEX`] plus a texture slot
/// and an optional rounded clip carried by each vertex.
///
/// A vertex's clip rectangle (in the space of `v_pos`) is
/// `normal.x, normal.y` to `normal.z, position.z`; an empty one (all zero,
/// as macroquad's own vertices are) clips nothing. `normal.w` holds the
/// corner radius in quarter pixels times 16, plus the texture slot the
/// batcher adds.
const BATCH_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

varying highp vec2 v_pos_h;
varying highp float v_pos_w;
varying mediump vec2 v_uv;
varying lowp vec4 v_color;
varying highp vec4 v_clip;
varying highp float v_radius;
varying mediump float v_slot;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    vec4 world = Model * vec4(position.xy, 0.0, 1.0);
    gl_Position = Projection * world;
    v_pos_h = world.xy;
    v_pos_w = world.w;
    v_uv = texcoord;
    v_color = color0 / 255.0;
    v_clip = vec4(normal.xyz, position.z);
    v_slot = mod(normal.w, 16.0);
    v_radius = floor(normal.w / 16.0) * 0.25;
}
"#;

/// The fragment shader of the batch pipeline inside `depth` clips given
/// by uniforms (the innermost rounded clip may come from the vertices).
pub(crate) fn batch_fragment(depth: usize) -> String {
    let mut source = String::from(
        "#version 100\nprecision highp float;\n\nvarying highp vec2 v_pos;\nvarying mediump vec2 v_uv;\nvarying lowp vec4 v_color;\nvarying highp vec4 v_clip;\nvarying highp float v_radius;\nvarying mediump float v_slot;\nuniform sampler2D Texture;\n",
    );
    for slot in 1..BATCH_TEXTURE_SLOTS {
        source.push_str(&format!("uniform sampler2D Tex{slot};\n"));
    }
    if depth > 0 {
        source.push_str(&crate::paint::clip::clip_shader_helpers(depth));
    }
    // GLSL ES 1.0 indexes samplers only with constants: a chain of tests.
    source.push_str("vec4 sample_slot() {\n    if (v_slot < 0.5) return texture2D(Texture, v_uv);\n");
    for slot in 1..BATCH_TEXTURE_SLOTS - 1 {
        source.push_str(&format!(
            "    if (v_slot < {}.5) return texture2D(Tex{slot}, v_uv);\n",
            slot
        ));
    }
    source.push_str(&format!(
        "    return texture2D(Tex{}, v_uv);\n}}\n",
        BATCH_TEXTURE_SLOTS - 1
    ));
    source.push_str(
        "float vertex_clip(vec2 p) {\n    if (v_clip.z <= v_clip.x) return 1.0;\n    vec2 half_size = (v_clip.zw - v_clip.xy) * 0.5;\n    vec2 q = abs(p - v_clip.xy - half_size) - half_size + vec2(v_radius);\n    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - v_radius;\n    return 1.0 - smoothstep(-0.5, 0.5, d);\n}\n",
    );
    source.push_str("void main() {\n    gl_FragColor = sample_slot() * v_color;\n    gl_FragColor.a *= vertex_clip(v_pos)");
    if depth > 0 {
        source.push_str(" * combined_clip_mask(v_pos)");
    }
    source.push_str(";\n}\n");
    macroquad::retained::with_screen_position(&source)
}

/// Build the batch pipeline for `depth` uniform clips (`uniforms` are
/// theirs) and let it sample [`BATCH_TEXTURE_SLOTS`] textures per draw call.
pub(crate) fn load_batch_material(depth: usize, uniforms: Vec<UniformDesc>) -> Result<Material, Error> {
    let material = load_material(
        ShaderSource::Glsl {
            vertex: BATCH_VERTEX,
            fragment: &batch_fragment(depth),
        },
        MaterialParams {
            pipeline_params: ui_pipeline_params(),
            uniforms,
            textures: (1..BATCH_TEXTURE_SLOTS).map(|slot| format!("Tex{slot}")).collect(),
        },
    )?;
    let gl = unsafe { get_internal_gl() }.quad_gl;
    let previous = gl.get_pipeline();
    gl_use_material(&material);
    let pipeline = gl.get_pipeline().expect("material pipeline");
    gl.pipeline(previous);
    gl.set_texture_slots(pipeline, BATCH_TEXTURE_SLOTS);
    Ok(material)
}

mue_core::local! {
    /// The batch pipeline outside clips, built on first use (`None` if it
    /// failed to compile).
    static BATCH: std::cell::OnceCell<Option<(Material, GlPipeline)>> = const { std::cell::OnceCell::new() };
}

/// Draw mue's own geometry with the batch pipeline: until [`end_batching`],
/// it replaces macroquad's default triangle pipeline. Returns false when
/// the pipeline is unavailable (and nothing changed).
pub(crate) fn begin_batching() -> bool {
    let pipeline = BATCH.with(|batch| {
        batch
            .get_or_init(|| match load_batch_material(0, Vec::new()) {
                Ok(material) => {
                    let gl = unsafe { get_internal_gl() }.quad_gl;
                    let previous = gl.get_pipeline();
                    gl_use_material(&material);
                    let pipeline = gl.get_pipeline().expect("material pipeline");
                    gl.pipeline(previous);
                    Some((material, pipeline))
                }
                Err(error) => {
                    macroquad::miniquad::warn!("mue: no batch pipeline ({error:?})");
                    None
                }
            })
            .as_ref()
            .map(|(_, pipeline)| *pipeline)
    });
    let Some(pipeline) = pipeline else {
        return false;
    };
    unsafe { get_internal_gl() }.quad_gl.set_default_pipeline(Some(pipeline));
    true
}

/// Go back to macroquad's default pipeline; see [`begin_batching`].
pub(crate) fn end_batching() {
    unsafe { get_internal_gl() }.quad_gl.set_default_pipeline(None);
}

/// Whether [`begin_batching`] is in effect, so vertices may carry clips.
pub(crate) fn batching() -> bool {
    unsafe { get_internal_gl() }.quad_gl.default_pipeline().is_some()
}

fn ui_pipeline_params() -> PipelineParams {
    PipelineParams {
        color_blend: Some(BlendState::new(
            Equation::Add,
            BlendFactor::Value(BlendValue::SourceAlpha),
            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
        )),
        // "Over" for alpha too, so a window cleared opaque stays opaque
        // under translucent draws.
        alpha_blend: Some(BlendState::new(
            Equation::Add,
            BlendFactor::One,
            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
        )),
        ..Default::default()
    }
}

/// A fragment-shader material for mue's immediate Shapes draws.
///
/// The fragment shader can declare v_pos, v_uv, and v_color; the vertex shader
/// is fixed. Uniforms and textures are supplied by the caller.
#[derive(Clone, Debug)]
pub struct UiMaterial {
    material: Material,
    clipped: Rc<ClipVariants>,
}

type Setter = Rc<dyn Fn(&Material)>;

/// The source a material was built from, its variants for clip depths 1, 2,
/// ..., and every uniform and texture set so far, to replay into a variant
/// built later.
struct ClipVariants {
    fragment: String,
    uniforms: Vec<UniformDesc>,
    textures: Vec<String>,
    /// `None` until built; `Some(None)` when the variant failed to compile.
    variants: RefCell<Vec<Option<Option<Material>>>>,
    values: RefCell<Vec<(String, Setter)>>,
}

impl std::fmt::Debug for ClipVariants {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipVariants")
            .field("variants", &self.variants.borrow().len())
            .finish_non_exhaustive()
    }
}

fn load_ui_material(
    fragment: &str,
    uniforms: Vec<UniformDesc>,
    textures: Vec<String>,
) -> Result<Material, Error> {
    let fragment = macroquad::retained::with_screen_position(fragment);
    load_material(
        ShaderSource::Glsl {
            vertex: UI_VERTEX,
            fragment: &fragment,
        },
        MaterialParams {
            pipeline_params: ui_pipeline_params(),
            uniforms,
            textures,
        },
    )
}

/// `fragment` with its `main` renamed and a new `main` that applies `depth`
/// clip masks after it, or `None` when it has no `main` to rename or applies
/// clip masks itself (a shadow's material, built for one clip depth).
fn clip_variant_source(fragment: &str, depth: usize) -> Option<String> {
    if fragment.contains("combined_clip_mask") {
        return None;
    }
    let at = fragment.find("void main")?;
    let mut source = String::with_capacity(fragment.len() + 2048);
    source.push_str(&fragment[..at]);
    source.push_str("void mue_material_main");
    source.push_str(&fragment[at + "void main".len()..]);
    source.push('\n');
    if !fragment.contains("v_pos") {
        source.push_str("varying highp vec2 v_pos;\n");
    }
    source.push_str(&crate::paint::clip::clip_shader_helpers(depth));
    source.push_str(
        "void main() {\n    mue_material_main();\n    gl_FragColor.a *= combined_clip_mask(v_pos);\n}\n",
    );
    Some(source)
}

impl ClipVariants {
    /// The material for drawing inside `depth` clips, built on first use.
    fn variant(&self, depth: usize) -> Option<Material> {
        let mut variants = self.variants.borrow_mut();
        if variants.len() < depth {
            variants.resize(depth, None);
        }
        variants[depth - 1]
            .get_or_insert_with(|| {
                let source = clip_variant_source(&self.fragment, depth)?;
                let mut uniforms = self.uniforms.clone();
                uniforms.extend(crate::paint::clip::clip_uniforms(depth));
                match load_ui_material(&source, uniforms, self.textures.clone()) {
                    Ok(material) => {
                        for (_, set) in self.values.borrow().iter() {
                            set(&material);
                        }
                        Some(material)
                    }
                    Err(error) => {
                        macroquad::miniquad::warn!(
                            "UiMaterial: no clipped variant ({error:?}); drawing unclipped"
                        );
                        None
                    }
                }
            })
            .clone()
    }

    /// Remember `set` under `name` and apply it to the variants built so far.
    fn record(&self, name: &str, set: Setter) {
        for material in self.variants.borrow().iter().flatten().flatten() {
            set(material);
        }
        let mut values = self.values.borrow_mut();
        match values.iter_mut().find(|(key, _)| key == name) {
            Some(slot) => slot.1 = set,
            None => values.push((name.to_string(), set)),
        }
    }
}

impl UiMaterial {
    /// Build a material from a fragment shader and its uniform/texture list.
    ///
    /// The pipeline uses standard alpha blending. Shader compilation errors are
    /// returned as macroquad::Error. The shader is GLSL; a Metal/MSL variant is
    /// not provided yet.
    pub fn new(
        fragment: &str,
        uniforms: Vec<UniformDesc>,
        textures: Vec<String>,
    ) -> Result<Self, Error> {
        let mut uniforms = uniforms;
        for (name, ty) in GLOBAL_UNIFORMS {
            if !uniforms.iter().any(|uniform| uniform.name == name) {
                uniforms.push(UniformDesc::new(name, ty));
            }
        }
        let material = load_ui_material(fragment, uniforms.clone(), textures.clone())?;
        Ok(Self {
            material,
            clipped: Rc::new(ClipVariants {
                fragment: fragment.to_string(),
                uniforms,
                textures,
                variants: RefCell::default(),
                values: RefCell::default(),
            }),
        })
    }

    /// The underlying macroquad material, for APIs not covered here.
    pub fn material(&self) -> &Material {
        &self.material
    }

    /// Set a uniform value.
    pub fn set_uniform<V: UniformValue + 'static>(&self, name: &str, value: V) {
        value.apply(&self.material, name);
        let key = name.to_string();
        self.clipped
            .record(name, Rc::new(move |material: &Material| value.apply(material, &key)));
    }

    /// Bind a named texture.
    pub fn set_texture(&self, name: &str, texture: Texture2D) {
        self.material.set_texture(name, texture.clone());
        let key = name.to_string();
        self.clipped.record(
            &format!("texture:{name}"),
            Rc::new(move |material: &Material| material.set_texture(&key, texture.clone())),
        );
    }

    /// Draw f with this material, restoring the previous pipeline afterwards.
    /// Text and shape nodes use immediate geometry while this material is active.
    /// Fills `u_time`, `u_resolution`, and `u_dpi` first.
    pub fn with<R>(&self, f: impl FnOnce() -> R) -> R {
        self.set_globals();
        let depth = crate::paint::clip::active_clip_depth();
        if depth > 0
            && let Some(variant) = self.clipped.variant(depth)
        {
            crate::paint::clip::apply_clip_uniforms(&variant);
            return with_material(&variant, f);
        }
        with_material(&self.material, f)
    }

    /// Like [`Self::with`], also setting `u_rect` to `rect`.
    pub fn with_rect<R>(&self, rect: crate::math::Rect, f: impl FnOnce() -> R) -> R {
        self.set_uniform("u_rect", Vec4::new(rect.x, rect.y, rect.w, rect.h));
        self.with(f)
    }

    /// Fill the built-in time, resolution, and DPI uniforms.
    pub fn set_globals(&self) {
        self.set_uniform("u_time", macroquad::time::get_time() as f32);
        self.set_uniform(
            "u_resolution",
            Vec2::new(
                macroquad::window::screen_width(),
                macroquad::window::screen_height(),
            ),
        );
        self.set_uniform("u_dpi", macroquad::window::screen_dpi_scale());
    }

}

/// A value that can be uploaded to a material uniform.
pub trait UniformValue: Copy {
    #[doc(hidden)]
    fn apply(self, material: &Material, name: &str);
}

macro_rules! impl_uniform_value {
    ($($ty:ty),* $(,)?) => {
        $(
            impl UniformValue for $ty {
                fn apply(self, material: &Material, name: &str) {
                    material.set_uniform(name, self);
                }
            }
        )*
    };
}

impl_uniform_value!(f32, i32, Vec2, Vec3, Vec4, Mat4);

/// Draw f with `material` and its retained partner, restoring both after.
pub(crate) fn with_material_and_retained<R>(
    material: &Material,
    retained: Option<RetainedMaterial>,
    f: impl FnOnce() -> R,
) -> R {
    let _guard = MaterialGuard::enter(material, retained);
    f()
}

/// Draw f with no material (the default pipeline) and no retained partner,
/// restoring both after.
pub(crate) fn with_default_material<R>(f: impl FnOnce() -> R) -> R {
    let previous = unsafe { get_internal_gl() }.quad_gl.get_pipeline();
    gl_use_default_material();
    let previous_retained = ACTIVE_RETAINED.with(|active| active.replace(None));
    let _guard = MaterialGuard {
        previous,
        previous_retained,
    };
    f()
}

/// Draw f with material, restoring the previous pipeline afterwards.
/// Text and shape nodes fall back to immediate geometry; arbitrary macroquad
/// materials do not share the retained vertex layout or shader contract.
///
/// This forces a batch break on entry and exit. QuadGl::pipeline only breaks
/// batching when the pipeline changes; two scopes using the same material with
/// different uniforms would otherwise batch together and reuse the first
/// scope's uniform snapshot.
///
/// Nested scopes restore the pipeline, but not the outer material's uniforms:
/// re-set them after the inner scope if the outer draw continues.
pub fn with_material<R>(material: &Material, f: impl FnOnce() -> R) -> R {
    let _guard = MaterialGuard::enter(material, None);
    f()
}

struct RetainedBinding {
    pipeline: GlPipeline,
    material: RetainedMaterial,
}

mue_core::local! {
    static ACTIVE_RETAINED: RefCell<Option<RetainedBinding>> = const { RefCell::new(None) };
}

/// Only the default pipeline or the current scope's matching shader can use retained geometry.
pub(crate) fn retained_material_matches() -> bool {
    let pipeline = unsafe { get_internal_gl() }.quad_gl.get_pipeline();
    pipeline.is_none()
        || ACTIVE_RETAINED.with(|active| {
            active
                .borrow()
                .as_ref()
                .is_some_and(|binding| Some(binding.pipeline) == pipeline)
        })
}

/// Call only after retained_enabled has checked the backend and current material.
pub(crate) fn draw_retained_meshes_ranges(
    meshes: &[RetainedMesh],
    ranges: &[Option<Range<u32>>],
    model: Mat4,
    alpha: f32,
) {
    let pipeline = unsafe { get_internal_gl() }.quad_gl.get_pipeline();
    if pipeline.is_none() {
        retained::draw_meshes_ranges(meshes, ranges, model, alpha);
    } else {
        ACTIVE_RETAINED.with(|active| {
            let active = active.borrow();
            let binding = active
                .as_ref()
                .filter(|binding| Some(binding.pipeline) == pipeline)
                .expect("retained draw requires a matching material");
            retained::draw_meshes_ranges_with_material(
                meshes,
                ranges,
                model,
                alpha,
                &binding.material,
            );
        });
    }
}

pub(crate) fn draw_retained_meshes(meshes: &[RetainedMesh], model: Mat4, alpha: f32) {
    draw_retained_meshes_ranges(meshes, &[], model, alpha);
}

struct MaterialGuard {
    previous: Option<GlPipeline>,
    previous_retained: Option<RetainedBinding>,
}

impl MaterialGuard {
    fn enter(material: &Material, retained: Option<RetainedMaterial>) -> Self {
        let previous = unsafe { get_internal_gl() }.quad_gl.get_pipeline();
        // Toggle through the default pipeline so entering the same material
        // still starts a new draw call.
        gl_use_default_material();
        gl_use_material(material);
        let binding = retained.map(|material| RetainedBinding {
            pipeline: unsafe { get_internal_gl() }
                .quad_gl
                .get_pipeline()
                .expect("material pipeline"),
            material,
        });
        // None deliberately hides an outer partner, even when the pipeline is unchanged.
        let previous_retained = ACTIVE_RETAINED.with(|active| active.replace(binding));
        Self {
            previous,
            previous_retained,
        }
    }
}

impl Drop for MaterialGuard {
    fn drop(&mut self) {
        gl_use_default_material();
        if let Some(previous) = self.previous {
            unsafe { get_internal_gl() }
                .quad_gl
                .pipeline(Some(previous));
        }
        ACTIVE_RETAINED.with(|active| active.replace(self.previous_retained.take()));
    }
}
