//! A bar chart: [`bar_chart`], with one group of bars per category, side by side or stacked,
//! over grid lines and value ticks, with a tooltip for the category under
//! the pointer. Bars grow in when the chart appears and when its data
//! changes. It takes the same [`ChartData`] as [`line_chart`](super::line_chart).
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_components::system::Palette;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let data = chart_data(["Q1", "Q2", "Q3", "Q4"])
//!     .series(chart_series("Online", [42., 51., 63., 70.]))
//!     .series(chart_series("Stores", [30., 28., 34., 31.]).palette(Palette::Teal));
//! let _chart = bar_chart(data).stacked(true).style(style! { height: 220px; });
//! # });
//! ```

use std::rc::Rc;

use mue_core::prelude::*;
use mue_macroquad::{
    input::pointer::PointerAction,
    node::{BuildNode, IntoNode, Node, NodeContext, NodeHandle, flexbox, keyed},
    paint::shader::Brush,
    style::{Size, Style, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};

use super::chart::{ChartData, caption, draw_in, layer, nice_step, series_color, swatch};
use crate::style;
use crate::system;

type Format = Rc<dyn Fn(f32) -> String>;

/// Builder returned by [`bar_chart`]. Category labels thin out to every
/// few when they would crowd.
pub struct BarChartBuilder {
    data: Prop<ChartData>,
    stacked: bool,
    ticks: usize,
    legend: Option<bool>,
    animate: bool,
    format: Format,
    grid_color: Option<Prop<Brush>>,
    label_color: Option<Prop<Brush>>,
    surface: Option<Prop<Brush>>,
    style: Style,
}

/// A bar chart of `data`. It fills its width; give it a height.
pub fn bar_chart(data: impl Into<Prop<ChartData>>) -> BarChartBuilder {
    BarChartBuilder {
        data: data.into(),
        stacked: false,
        ticks: 4,
        legend: None,
        animate: true,
        format: Rc::new(|value| {
            if value.fract().abs() < 1e-4 {
                format!("{value:.0}")
            } else {
                format!("{value:.1}")
            }
        }),
        grid_color: None,
        label_color: None,
        surface: None,
        style: Style::new(),
    }
}

impl BarChartBuilder {
    /// Stack each category's series in one bar instead of side by side.
    pub fn stacked(mut self, stacked: bool) -> Self {
        self.stacked = stacked;
        self
    }

    /// About how many intervals the value axis has (4 by default).
    pub fn ticks(mut self, ticks: usize) -> Self {
        self.ticks = ticks.max(1);
        self
    }

    /// Show the series names above the chart. By default only with more than
    /// one series.
    pub fn legend(mut self, legend: bool) -> Self {
        self.legend = Some(legend);
        self
    }

    /// Grow the bars in when the chart appears and when its data changes
    /// (on by default).
    pub fn animate(mut self, animate: bool) -> Self {
        self.animate = animate;
        self
    }

    /// How values read on the axis and in the tooltip.
    pub fn format(mut self, format: impl Fn(f32) -> String + 'static) -> Self {
        self.format = Rc::new(format);
        self
    }

    /// The grid lines' color (the border color by default).
    pub fn grid_color(mut self, brush: impl Into<Prop<Brush>>) -> Self {
        self.grid_color = Some(brush.into());
        self
    }

    /// The axis labels' color (the muted text color by default).
    pub fn label_color(mut self, brush: impl Into<Prop<Brush>>) -> Self {
        self.label_color = Some(brush.into());
        self
    }

    /// The tooltip's background (the panel color by default).
    pub fn tooltip_background(mut self, brush: impl Into<Prop<Brush>>) -> Self {
        self.surface = Some(brush.into());
        self
    }
}

impl Styleable for BarChartBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// The top of the value axis (from 0) and its ticks.
fn bar_scale(data: &ChartData, stacked: bool, ticks: usize) -> (f32, Vec<f32>) {
    let count = data.labels.len().max(data.series.iter().map(|s| s.values.len()).max().unwrap_or(0));
    let value = |series: usize, i: usize| data.series[series].values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.).max(0.);
    let high = (0..count)
        .map(|i| {
            let values = (0..data.series.len()).map(|s| value(s, i));
            if stacked { values.sum::<f32>() } else { values.fold(0., f32::max) }
        })
        .fold(0., f32::max);
    let high = if high <= 0. { 1. } else { high };
    let step = nice_step(high, ticks);
    let top = (high / step).ceil() * step;
    let marks = (0..=((top / step).round() as usize)).map(|k| step * k as f32).collect();
    (top, marks)
}

impl BuildNode for BarChartBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            data,
            stacked,
            ticks,
            legend,
            animate,
            format,
            grid_color,
            label_color,
            surface,
            style,
        } = self;
        let grid_color = grid_color.unwrap_or_else(system::border);
        let label_color = label_color.unwrap_or_else(system::fg_muted);
        let surface = surface.unwrap_or_else(system::bg_panel);
        let (grow, tick) = if animate {
            let (progress, tick) = draw_in(data.clone());
            (Prop::from(progress), Some(tick))
        } else {
            (Prop::Static(1.), None)
        };
        let scaled = {
            let data = data.clone();
            computed(move |_| {
                let data = data.get_clone();
                let (top, marks) = bar_scale(&data, stacked, ticks);
                (data, top, marks)
            })
        };
        let hover: Signal<Option<usize>> = signal(None);
        let plot = NodeHandle::new();
        let pick = move |x: f32| {
            let Some(rect) = plot.rect() else { return };
            let count = scaled.get_clone_untracked().0.labels.len();
            if count == 0 || rect.w <= 0. {
                return;
            }
            let index = (((x - rect.x) / rect.w) * count as f32).floor().clamp(0., count as f32 - 1.) as usize;
            hover.set(Some(index));
        };
        let ticks_view = {
            let format = format.clone();
            let label_color = label_color.clone();
            keyed(scaled.map(|(_, top, marks)| (top, marks)), move |(top, marks)| {
                let labels = marks
                    .iter()
                    .map(|mark| {
                        caption(Rc::<str>::from(format(*mark)), label_color.clone())
                            .style(style! { position: absolute; right: 0px; })
                            .inset_top(Size::Percent((1. - mark / top) * 100.))
                            .transform_list(Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Percent(-50.))]))
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                let widest = marks.iter().map(|mark| format(*mark).chars().count()).max().unwrap_or(1);
                flexbox()
                    .style(style! { position: relative; flex: 1; })
                    .width(Size::Rem(0.45 * widest as f32 + 0.25))
                    .children(labels)
                    .into_node()
            })
        };
        let grid_view = {
            let grid_color = grid_color.clone();
            keyed(scaled.map(|(_, top, marks)| (top, marks)), move |(top, marks)| {
                let lines = marks
                    .iter()
                    .map(|mark| {
                        flexbox()
                            .style(style! { position: absolute; left: 0px; right: 0px; height: 1px; pointer-events: none; })
                            .inset_top(Size::Percent((1. - mark / top) * 100.))
                            .background(grid_color.clone())
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                layer(lines)
            })
        };
        // One band per category, its bars growing from the bottom.
        let dark = system::is_dark();
        let bars = keyed(computed(move |_| (scaled.get_clone(), dark.get())), move |((data, top, _), _)| {
            let count = data.labels.len();
            let bands = (0..count)
                .map(|i| {
                    let segments = data
                        .series
                        .iter()
                        .enumerate()
                        .map(|(k, series)| {
                            let value = series.values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.).max(0.);
                            let color = untracked(|| series_color(series, k));
                            let share = value / top;
                            let bar = flexbox()
                                .style(style! { flex-shrink: 0; })
                                .background(Brush::Solid(color))
                                .height(grow.map(move |g| Size::Percent(share * g * 100.)));
                            if stacked {
                                bar.style(style! { width: 100%; }).into_node()
                            } else {
                                bar.style(style! { flex: 1; border-radius: 3px 3px 0px 0px; max-width: 2rem; }).into_node()
                            }
                        })
                        .collect::<Vec<_>>();
                    let group = if stacked {
                        // Bottom to top: the first series at the bottom.
                        flexbox()
                            .style(style! { flex-direction: column-reverse; height: 100%; width: 60%; max-width: 3rem; overflow: hidden; border-radius: 3px 3px 0px 0px; })
                            .children(segments)
                            .into_node()
                    } else {
                        flexbox()
                            .style(style! { flex-direction: row; align-items: flex-end; justify-content: center; height: 100%; width: 80%; gap: 3px; })
                            .children(segments)
                            .into_node()
                    };
                    let on = hover.map(move |h| h == Some(i));
                    flexbox()
                        .style(style! { flex: 1; height: 100%; flex-direction: row; align-items: flex-end; justify-content: center; border-radius: 4px; transition: 150ms ease-out; })
                        .background(on.map(|on| if on { Brush::Solid(mue_macroquad::paint::color::Color::new(0.5, 0.5, 0.5, 0.12)) } else { Brush::Solid(mue_macroquad::paint::color::Color::TRANSPARENT) }))
                        .children(group)
                        .into_node()
                })
                .collect::<Vec<_>>();
            flexbox()
                .style(style! { position: absolute; inset: 0px; flex-direction: row; align-items: flex-end; pointer-events: none; })
                .children(bands)
                .into_node()
        });
        // The tooltip, built once: it fades in, glides between bars, and
        // fades out (see `HoverMotion`).
        let motion = super::chart::HoverMotion::new();
        let tooltip = {
            let format = format.clone();
            let content = keyed(motion.index, move |&index| {
                let Some(index) = index else { return flexbox().into_node() };
                let (data, _, _) = scaled.get_clone_untracked();
                if index >= data.labels.len() {
                    return flexbox().into_node();
                }
                let mut children = vec![
                    caption(data.labels[index].clone(), system::fg()).font_weight(cosmic_text::Weight::SEMIBOLD).into_node(),
                ];
                for (k, series) in data.series.iter().enumerate() {
                    let value = series.values.get(index).copied().unwrap_or(0.);
                    let color = untracked(|| series_color(series, k));
                    children.push(
                        flexbox()
                            .style(style! { flex-direction: row; align-items: center; gap: 0.5rem; })
                            .children((
                                swatch(color),
                                caption(series.name.clone(), system::fg_muted()).style(style! { flex: 1; }),
                                caption(Rc::<str>::from(format(value)), system::fg())
                                    .font_weight(cosmic_text::Weight::MEDIUM)
                                    .style(style! { margin-left: 0.75rem; }),
                            ))
                            .into_node(),
                    );
                }
                flexbox().style(style! { flex-direction: column; gap: 0.25rem; }).children(children).into_node()
            });
            // Beside the bar's band, on the side with more room.
            let place = computed(move |_| {
                let (x, side, shown) = (motion.x.get(), motion.side.get(), motion.shown.get());
                let count = scaled.get_clone().0.labels.len().max(1) as f32;
                let width = plot.rect().map_or(0., |r| r.w);
                let gap = width / count * 0.5 + 6.;
                let scale = 0.96 + 0.04 * shown;
                Transform(vec![
                    TransformOp::Translate(Size::Px(x * width + gap * (1. - 2. * side)), Size::Px(0.)),
                    TransformOp::Translate(Size::Percent(-100. * side), Size::Px(0.)),
                    TransformOp::Scale(scale, scale),
                ])
            });
            flexbox()
                .style(style! {
                    position: absolute; left: 0px; top: 0px; flex-direction: column;
                    padding: 0.375rem 0.625rem; border-radius: 0.375rem;
                    border-width: 1px; pointer-events: none; min-width: 7rem;
                })
                .background(surface.clone())
                .border_color(system::border())
                .box_shadow(mue_macroquad::BoxShadows::elevation(6.))
                .opacity(motion.shown)
                .transform_list(place)
                .children(content)
                .into_node()
        };
        let plot_view = flexbox()
            .node_handle(plot)
            .style(style! { position: relative; flex: 1; min-width: 0px; })
            .with_hovered(move |view, hovered| {
                view.on_update(move |dt: &f32| {
                    if hovered.get_untracked() {
                        let (x, _) = macroquad::input::mouse_position();
                        pick(x);
                    } else if hover.get_untracked().is_some() {
                        hover.set(None);
                    }
                    let count = scaled.get_clone_untracked().0.labels.len();
                    let target = hover.get_untracked().filter(|&i| i < count).map(|i| (i, (i as f32 + 0.5) / count as f32, Vec::new()));
                    motion.step(*dt, target);
                })
            })
            .on_pointer_event(move |event| match event.action() {
                PointerAction::Down | PointerAction::Move => pick(event.position().x),
                PointerAction::Up | PointerAction::Cancel => hover.set(None),
            })
            .children((
                flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).children(grid_view),
                bars,
                tooltip,
            ));
        let x_labels = {
            let label_color = label_color.clone();
            // Every few labels when they would touch, again whenever the
            // plot's width changes.
            let width = super::chart::tracked_width(plot);
            let shown = computed(move |_| {
                let names = scaled.get_clone().0.labels.clone();
                let cell = width.get() / names.len().max(1) as f32;
                let every = if cell > 0. { (super::chart::label_room(&names) / cell).ceil() as usize } else { names.len() };
                (names, every.max(1))
            });
            keyed(shown, move |(names, every)| {
                let every = *every;
                flexbox()
                    .style(style! { flex-direction: row; width: 100%; })
                    .children(
                        names
                            .iter()
                            .enumerate()
                            .map(|(i, name)| {
                                let shown = if i % every == 0 { name.clone() } else { Rc::from("") };
                                flexbox()
                                    .style(style! { flex: 1; min-width: 0px; justify-content: center; flex-direction: row; overflow: visible; })
                                    .children(caption(shown, label_color.clone()))
                                    .into_node()
                            })
                            .collect::<Vec<_>>(),
                    )
                    .into_node()
            })
        };
        let show_legend = {
            let data = data.clone();
            computed(move |_| legend.unwrap_or_else(|| data.get_clone().series.len() > 1))
        };
        let legend_view = keyed(computed(move |_| (data.get_clone(), dark.get())), move |(data, _)| {
            flexbox()
                .style(style! { flex-direction: row; flex-wrap: wrap; gap: 1rem; margin-bottom: 0.75rem; })
                .children(
                    data.series
                        .iter()
                        .enumerate()
                        .map(|(k, series)| {
                            let color = untracked(|| series_color(series, k));
                            flexbox()
                                .style(style! { flex-direction: row; align-items: center; gap: 0.375rem; })
                                .children((swatch(color), caption(series.name.clone(), system::fg())))
                                .into_node()
                        })
                        .collect::<Vec<_>>(),
                )
                .into_node()
        });
        let mut tick = tick;
        flexbox()
            .flex_column()
            .on_update(move |dt: &f32| {
                if let Some(tick) = tick.as_mut() {
                    tick(*dt);
                }
            })
            .style(style! { width: 100%; min-height: 8rem; })
            .style(style)
            .children((
                flexbox()
                    .style(style! { display: {show_legend.map(|on| if on { Display::Flex } else { Display::None })}; })
                    .children(legend_view),
                flexbox()
                    .style(style! { flex-direction: row; flex: 1; min-height: 0px; padding-top: 0.5rem; })
                    .children((
                        flexbox()
                            .style(style! { flex-direction: column; flex-shrink: 0; margin-right: 0.5rem; })
                            .children((flexbox().style(style! { flex: 1; flex-direction: row; }).children(ticks_view), flexbox().height(Size::Rem(1.5)))),
                        flexbox()
                            .style(style! { flex-direction: column; flex: 1; min-width: 0px; })
                            .children((plot_view, flexbox().style(style! { height: 1.5rem; padding-top: 0.375rem; }).children(x_labels))),
                    )),
            ))
            .build(ctx)
    }
}
