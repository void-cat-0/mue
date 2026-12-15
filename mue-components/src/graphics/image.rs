use mue_core::{prelude::Access, prop::PropValue};
use mue_macroquad::node::{Node, NodeContext};
use taffy::{AvailableSpace, Size};

use mue_macroquad::{
    layout::use_layout,
    math::{Rect, Vector, vec2},
    paint::shader::SharedTexture,
    paint::use_background,
    paint::use_paint,
    style::Style,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// How an image scales within the node's content area.
pub enum ObjectFit {
    /// Stretch to the content area, ignoring the aspect ratio.
    #[default]
    Fill,
    /// Scale uniformly to cover the content area; the overflow is cropped.
    Cover,
    /// Scale uniformly so the whole image fits in the content area.
    Contain,
    /// Like `Contain`, but never larger than the natural size.
    ScaleDown,
    /// Keep the natural size; the overflow is cropped.
    None,
}

impl PropValue for ObjectFit {}

/// Display a texture with reactive sizing, cropping, fit, and foreground tint.
/// Without an explicit size, the node uses the texture region's natural size.
#[mue_macros::node]
pub fn image(
    ctx: NodeContext,
    texture: SharedTexture,
    #[default] object_fit: ObjectFit,
    #[default(vec2(0.5, 0.5))] object_position: Vector,
    #[default] region: Option<Rect>,
) -> Node {
    ctx.finish(Style::new(), move |style| {
        let layout = use_layout(style);
        let rect = layout.rect;
        let border = layout.border;
        let paint = use_paint(style);
        // Read before the background takes them: the picture is clipped to
        // the same rounded corners, inside the border.
        let radii = mue_macroquad::paint::declared_corner_radii(style);
        use_background(style, rect);
        // The picture fills the box inside the border.
        let inner = mue_core::effect::computed(move |_| {
            let rect = rect.get();
            let border = border.get();
            Rect::new(
                rect.x + border.left,
                rect.y + border.top,
                (rect.w - border.left - border.right).max(0.),
                (rect.h - border.top - border.bottom).max(0.),
            )
        });
        // The same box relative to the node, for geometry drawn at its position.
        let local_inner = mue_core::effect::computed(move |_| {
            let rect = rect.get();
            let border = border.get();
            Rect::new(
                border.left,
                border.top,
                (rect.w - border.left - border.right).max(0.),
                (rect.h - border.top - border.bottom).max(0.),
            )
        });
        let color = style.take_color();

        layout.set_measure_fn({
            let texture = texture.clone();
            move |known_dimensions: Size<Option<f32>>, available_space: Size<AvailableSpace>| {
                let texture = texture.get_clone();
                let region = region
                    .get_clone()
                    .unwrap_or_else(|| Rect::new(0., 0., texture.width(), texture.height()));

                let Rect { w, h, .. } = region;
                let aspect_ratio = w / h;
                match (known_dimensions.width, known_dimensions.height) {
                    (Some(width), Some(height)) => Size { width, height },
                    (Some(width), None) => Size {
                        width,
                        height: width / aspect_ratio,
                    },
                    (None, Some(height)) => Size {
                        width: height * aspect_ratio,
                        height,
                    },
                    // Measured again with the image's box as the space: the texture's
                    // own size would count as overflow and stretch a scroll area.
                    (None, None) => match (available_space.width, available_space.height) {
                        (AvailableSpace::Definite(max_w), AvailableSpace::Definite(max_h))
                            if w > 0. && h > 0. =>
                        {
                            let scale = (max_w / w).min(max_h / h).min(1.);
                            Size {
                                width: w * scale,
                                height: h * scale,
                            }
                        }
                        _ => Size {
                            width: w,
                            height: h,
                        },
                    },
                }
            }
        });

        let shapes = paint.build(move |p| {
            let texture = texture.get_clone();
            let region = region
                .get_clone()
                .unwrap_or_else(|| Rect::new(0., 0., texture.width(), texture.height()));

            let uv_region = Rect::new(
                region.x / texture.width(),
                region.y / texture.height(),
                region.w / texture.width(),
                region.h / texture.height(),
            );
            let (draw_rect, adjusted_uv) = calculate_draw_rect_and_uv(
                object_fit.get(),
                object_position.get(),
                local_inner.get(),
                region.w,
                region.h,
                uv_region,
            );

            p.draw_texture(
                draw_rect,
                texture,
                adjusted_uv,
                color.get_clone().shader(local_inner.get()),
            );
        });

        style.on_render.append(move |_| {
            let outer = rect.get_untracked();
            let inner = inner.get_untracked();
            let border = border.get_untracked();
            // The inner corners: the box's radius less the border width.
            let radius = radii.get_untracked().fit(outer).top_left
                - border.left.max(border.top);
            let shapes = shapes.get_clone();
            let origin = outer.min();
            if radius > 0. {
                mue_macroquad::paint::clip::with_clip_radius(inner, radius, || shapes.draw_at(origin));
            } else {
                shapes.draw_at(origin);
            }
        });
    })
}

fn calculate_draw_rect_and_uv(
    object_fit: ObjectFit,
    object_position: Vector,
    container: Rect,
    image_width: f32,
    image_height: f32,
    uv_region: Rect,
) -> (Rect, Rect) {
    let container_aspect = container.w / container.h;
    let image_aspect = image_width / image_height;

    let (draw_width, draw_height) = match object_fit {
        ObjectFit::Fill => (container.w, container.h),
        ObjectFit::Cover => {
            if image_aspect > container_aspect {
                let h = container.h;
                (h * image_aspect, h)
            } else {
                let w = container.w;
                (w, w / image_aspect)
            }
        }
        ObjectFit::Contain => {
            if image_aspect > container_aspect {
                let w = container.w;
                (w, w / image_aspect)
            } else {
                let h = container.h;
                (h * image_aspect, h)
            }
        }
        ObjectFit::ScaleDown => {
            if image_aspect > container_aspect {
                let w = container.w.min(image_width);
                (w, w / image_aspect)
            } else {
                let h = container.h.min(image_height);
                (h * image_aspect, h)
            }
        }
        ObjectFit::None => (image_width, image_height),
    };

    let offset_x = (container.w - draw_width) * object_position.x;
    let offset_y = (container.h - draw_height) * object_position.y;
    let draw_rect = Rect::new(
        container.x + offset_x,
        container.y + offset_y,
        draw_width,
        draw_height,
    );
    // An empty box (not laid out yet, or collapsed) shows nothing.
    let Some(draw_rect_clamped) = draw_rect.intersect(&container) else {
        return (Rect::new(container.x, container.y, 0., 0.), uv_region);
    };
    let uv_rect = Rect::new(
        uv_region.x + (draw_rect_clamped.x - draw_rect.x) / draw_rect.w * uv_region.w,
        uv_region.y + (draw_rect_clamped.y - draw_rect.y) / draw_rect.h * uv_region.h,
        draw_rect_clamped.w / draw_rect.w * uv_region.w,
        draw_rect_clamped.h / draw_rect.h * uv_region.h,
    );
    (draw_rect_clamped, uv_rect)
}

impl ImageBuilder {
    /// Shorthand for `object_fit(ObjectFit::Fill)`.
    pub fn object_fill(self) -> Self {
        self.object_fit(ObjectFit::Fill)
    }

    /// Shorthand for `object_fit(ObjectFit::Cover)`.
    pub fn object_cover(self) -> Self {
        self.object_fit(ObjectFit::Cover)
    }

    /// Shorthand for `object_fit(ObjectFit::Contain)`.
    pub fn object_contain(self) -> Self {
        self.object_fit(ObjectFit::Contain)
    }

    /// Shorthand for `object_fit(ObjectFit::ScaleDown)`.
    pub fn object_scale_down(self) -> Self {
        self.object_fit(ObjectFit::ScaleDown)
    }

    /// Shorthand for `object_fit(ObjectFit::None)`.
    pub fn object_none(self) -> Self {
        self.object_fit(ObjectFit::None)
    }
}
