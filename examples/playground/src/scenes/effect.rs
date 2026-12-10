//! The transitions the Scenes page offers between the playground and Phira:
//! composites that draw complete pictures of both Scenes (Slide, Crossfade,
//! Blur, Turbulence) and an overlay drawn over the live Scenes (Sweep).

use macroquad::material::{Material, MaterialParams, gl_use_default_material, gl_use_material, load_material};
use macroquad::miniquad::{ShaderSource, UniformDesc, UniformType};
use macroquad::models::{Mesh, Vertex, draw_mesh};
use macroquad::prelude::{Color as MqColor, DrawTextureParams, Texture2D, draw_texture_ex, vec2};
use mue_macroquad::{
    SceneTransition, TransitionPhase, TransitionTiming, math::Rect, motion::transition::Transition,
};

/// How a push or pop is animated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Instant,
    Crossfade,
    Slide,
    Blur,
    Turbulence,
    Sweep,
}

impl Effect {
    /// The effects with their names, in the order the page lists them.
    pub const ALL: [(&'static str, Effect); 6] = [
        ("Slide", Effect::Slide),
        ("Crossfade", Effect::Crossfade),
        ("Blur", Effect::Blur),
        ("Turbulence", Effect::Turbulence),
        ("Sweep", Effect::Sweep),
        ("None", Effect::Instant),
    ];

    /// The effect for a push (`forward`) or the pop that undoes it.
    pub fn transition(self, forward: bool) -> Option<SceneTransition> {
        match self {
            Self::Instant => None,
            Self::Crossfade => Some(SceneTransition::crossfade(Transition::ease(0.3))),
            Self::Slide => Some(slide(forward)),
            Self::Blur => Some(shaded(BLUR, Transition::ease_in_out(0.55))),
            Self::Turbulence => Some(shaded(TURBULENCE, Transition::ease_in_out(0.8))),
            Self::Sweep => Some(sweep(forward)),
        }
    }
}

/// The new Scene slides in over the old one, which drifts a third of the
/// way and dims; a pop plays the same motion backward, the top Scene
/// sliding off the one it uncovers.
fn slide(forward: bool) -> SceneTransition {
    SceneTransition::composite(Transition::ease_out(0.4), move |frame, pictures| {
        let v = frame.viewport;
        let (under, over, cover) = if forward {
            (pictures.from, pictures.to, frame.progress)
        } else {
            (pictures.to, pictures.from, 1. - frame.progress)
        };
        draw_picture(under, v, -0.3 * v.w * cover, 1. - 0.4 * cover);
        draw_picture(over, v, v.w * (1. - cover), 1.);
        Ok(())
    })
}

/// A composite drawn by one fragment shader that reads both pictures. The
/// material is compiled on the first frame and lives as long as the
/// transition.
fn shaded(fragment: &'static str, curve: Transition) -> SceneTransition {
    let mut material: Option<Material> = None;
    SceneTransition::composite(curve, move |frame, pictures| {
        let material = match &mut material {
            Some(material) => material,
            None => material.insert(load_material(
                ShaderSource::Glsl { vertex: VERTEX, fragment },
                MaterialParams {
                    uniforms: vec![
                        UniformDesc::new("Progress", UniformType::Float1),
                        UniformDesc::new("Texel", UniformType::Float2),
                    ],
                    textures: vec!["From".to_owned()],
                    ..Default::default()
                },
            )?),
        };
        material.set_uniform("Progress", frame.progress);
        material.set_uniform("Texel", vec2(1. / pictures.to.width(), 1. / pictures.to.height()));
        material.set_texture("From", pictures.from.clone());
        gl_use_material(material);
        draw_picture(pictures.to, frame.viewport, 0., 1.);
        gl_use_default_material();
        Ok(())
    })
}

/// A slanted band with soft edges crosses the window: it covers the old
/// Scene, the switch happens under it, and it moves on off the new one. A
/// pop crosses the other way.
fn sweep(forward: bool) -> SceneTransition {
    SceneTransition::overlay(
        TransitionTiming::AroundSwitch {
            exit: Transition::ease_in(0.3),
            enter: Transition::ease_out(0.4),
        },
        move |frame| {
            let v = frame.viewport;
            let slant = 0.35 * v.h;
            let travel = v.w + slant + FEATHER;
            // Where the band's tail and lead cross the bottom edge, from the
            // side it enters; the soft edges start and end out of sight.
            let (tail, lead) = match frame.phase {
                TransitionPhase::BeforeSwitch => (-travel, -slant - FEATHER + frame.progress * travel),
                TransitionPhase::AfterSwitch => (-slant + frame.progress * travel, v.w + FEATHER),
            };
            draw_band(v, slant, tail, lead, forward);
            Ok(())
        },
    )
}

/// Width of the band's soft edges, in logical pixels.
const FEATHER: f32 = 120.;

/// The band between `tail` and `lead` (measured along the bottom edge, its
/// top edge `slant` further on), mirrored for a pop.
fn draw_band(v: Rect, slant: f32, tail: f32, lead: f32, forward: bool) {
    let body = MqColor::from_rgba(24, 28, 40, 255);
    let glow = MqColor::from_rgba(56, 112, 214, 255);
    let clear = |color: MqColor| MqColor { a: 0., ..color };
    // Columns along the band, with the color at each.
    let columns = [
        (tail - FEATHER, clear(body)),
        (tail, body),
        (lead, body),
        (lead + FEATHER * 0.25, glow),
        (lead + FEATHER, clear(glow)),
    ];
    let x = |at: f32| if forward { v.x + at } else { v.x + v.w - at };
    let mut vertices = Vec::with_capacity(columns.len() * 2);
    for (at, color) in columns {
        vertices.push(Vertex::new(x(at), v.y + v.h, 0., 0., 0., color));
        vertices.push(Vertex::new(x(at + slant), v.y, 0., 0., 0., color));
    }
    let indices = (0..columns.len() as u16 - 1)
        .flat_map(|i| {
            let k = i * 2;
            [k, k + 1, k + 2, k + 1, k + 3, k + 2]
        })
        .collect();
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

/// Draw `picture` over the viewport, moved `dx` to the side and darkened
/// to `tint`. Pictures are render targets, so they are drawn flipped.
fn draw_picture(picture: &Texture2D, v: Rect, dx: f32, tint: f32) {
    draw_texture_ex(
        picture,
        v.x + dx,
        v.y,
        MqColor::new(tint, tint, tint, 1.),
        DrawTextureParams {
            dest_size: Some(vec2(v.w, v.h)),
            flip_y: true,
            ..Default::default()
        },
    );
}

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
uniform mat4 Model;
uniform mat4 Projection;
varying mediump vec2 uv;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
}
"#;

/// Both pictures blur toward the middle of the run, where one fades into
/// the other; the old one recedes a little and the new one settles in.
const BLUR: &str = r#"#version 100
precision mediump float;
uniform sampler2D Texture;
uniform sampler2D From;
uniform float Progress;
uniform vec2 Texel;
varying mediump vec2 uv;

vec3 blurred(sampler2D picture, vec2 at, float radius) {
    vec3 sum = texture2D(picture, at).rgb;
    float angle = 0.0;
    for (int i = 1; i < 40; i++) {
        angle += 2.39996;
        float r = radius * sqrt(float(i) / 39.0);
        sum += texture2D(picture, at + vec2(cos(angle), sin(angle)) * r * Texel).rgb;
    }
    return sum / 40.0;
}

void main() {
    float radius = 32.0 * sin(3.14159 * Progress);
    vec2 from = 0.5 + (uv - 0.5) / (1.0 + 0.05 * Progress);
    vec2 to = 0.5 + (uv - 0.5) / (1.0 + 0.05 * (1.0 - Progress));
    float share = smoothstep(0.25, 0.75, Progress);
    vec3 color = mix(blurred(From, from, radius), blurred(Texture, to, radius), share);
    gl_FragColor = vec4(color, 1.0);
}
"#;

/// A turbulent flow displaces both pictures, strongest in the middle of
/// the run, and the new one floods in along the flow's own contours.
const TURBULENCE: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D Texture;
uniform sampler2D From;
uniform float Progress;
uniform vec2 Texel;
varying vec2 uv;

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p) {
    float sum = 0.0;
    float weight = 0.5;
    for (int i = 0; i < 5; i++) {
        sum += weight * noise(p);
        p = p * 2.03 + vec2(17.0, 9.0);
        weight *= 0.5;
    }
    return sum;
}

void main() {
    float strength = sin(3.14159 * Progress);
    vec2 p = uv * vec2(Texel.y / Texel.x, 1.0) * 3.0;
    vec2 flow = vec2(fbm(p + Progress * 1.5), fbm(p + vec2(5.2, 1.3) - Progress * 1.5)) - 0.5;
    vec2 offset = flow * 0.12 * strength;
    float edge = fbm(p * 1.3 + flow * 2.0);
    float reveal = smoothstep(edge - 0.08, edge + 0.08, Progress * 1.3 - 0.15);
    vec3 from = texture2D(From, uv + offset).rgb;
    vec3 to = texture2D(Texture, uv - offset).rgb;
    gl_FragColor = vec4(mix(from, to, reveal), 1.0);
}
"#;
