//! A line or area chart: [`line_chart`], with horizontal grid lines, value ticks on the
//! left, category labels below, and a tooltip with a crosshair that follows
//! the pointer (hover, or press and drag on a touch screen).
//!
//! ```
//! use mue_components::prelude::*;
//! use mue_components::system::Palette;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! let data = chart_data(["Mon", "Tue", "Wed", "Thu", "Fri"])
//!     .series(chart_series("Visitors", [120., 180., 150., 220., 260.]).area(true))
//!     .series(chart_series("Sales", [40., 64., 58., 90., 120.]).palette(Palette::Teal));
//! let _chart = line_chart(data)
//!     .format(|value| format!("{value:.0}"))
//!     .style(style! { height: 240px; });
//! # });
//! ```

use std::rc::Rc;

use mue_core::prelude::*;
use mue_macroquad::{
    input::pointer::PointerAction,
    node::{BuildNode, IntoNode, Node, NodeContext, NodeHandle, flexbox, keyed, polygon, polyline, text},
    paint::{
        color::Color,
        path::StrokeStyle,
        shader::{Brush, ColorStop, linear_gradient},
    },
    style::{Size, Style, Styleable, StyleableExt, Transform, TransformOp, values::Display},
};

use crate::style;
use crate::system::{self, Palette};

/// One line of a chart: a name for the tooltip and legend, one value per
/// label, and its color.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSeries {
    /// Shown in the tooltip and the legend.
    pub name: Rc<str>,
    /// One value per category label, in order.
    pub values: Rc<[f32]>,
    /// The palette the line takes its color from (its 500 shade in the light
    /// mode, 300 in the dark mode). Unset, series take Blue, Teal, Purple,
    /// Orange, and Pink in turn.
    pub palette: Option<Palette>,
    /// An exact color, over the palette.
    pub color: Option<Color>,
    /// Fill the area under the line with a fading tint.
    pub area: bool,
}

/// A series named `name` with `values`.
pub fn chart_series(name: impl Into<Rc<str>>, values: impl IntoIterator<Item = f32>) -> ChartSeries {
    ChartSeries {
        name: name.into(),
        values: values.into_iter().collect(),
        palette: None,
        color: None,
        area: false,
    }
}

impl ChartSeries {
    /// Take the line color from `palette`.
    pub fn palette(mut self, palette: Palette) -> Self {
        self.palette = Some(palette);
        self
    }

    /// Draw the line in exactly `color`, over the palette.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Fill the area under the line with a fading tint.
    pub fn area(mut self, area: bool) -> Self {
        self.area = area;
        self
    }
}

/// What a chart shows: category labels along the bottom and the series
/// drawn over them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartData {
    /// The category labels, left to right.
    pub labels: Rc<[Rc<str>]>,
    /// The lines, drawn in order.
    pub series: Vec<ChartSeries>,
}

impl PropValue for ChartData {}

/// Chart data with these category labels and no series yet.
pub fn chart_data<L: Into<Rc<str>>>(labels: impl IntoIterator<Item = L>) -> ChartData {
    ChartData {
        labels: labels.into_iter().map(Into::into).collect(),
        series: Vec::new(),
    }
}

impl ChartData {
    /// Add a line.
    pub fn series(mut self, series: ChartSeries) -> Self {
        self.series.push(series);
        self
    }

    fn len(&self) -> usize {
        self.series
            .iter()
            .map(|series| series.values.len())
            .max()
            .unwrap_or(0)
            .max(self.labels.len())
    }
}

const ROTATION: [Palette; 5] = [
    Palette::Blue,
    Palette::Teal,
    Palette::Purple,
    Palette::Orange,
    Palette::Pink,
];

/// The color of series `index`. Tracked (follows the color mode).
pub(crate) fn series_color(series: &ChartSeries, index: usize) -> Color {
    if let Some(color) = series.color {
        return color;
    }
    let palette = series.palette.unwrap_or(ROTATION[index % ROTATION.len()]);
    system::pick(palette.shade(500), palette.shade(300))
}

/// A step of 1, 2, or 5 times a power of ten near `span / count`.
pub(crate) fn nice_step(span: f32, count: usize) -> f32 {
    let raw = (span / count.max(1) as f32).max(f32::EPSILON);
    let power = 10f32.powf(raw.log10().floor());
    let fraction = raw / power;
    let nice = if fraction <= 1. {
        1.
    } else if fraction <= 2. {
        2.
    } else if fraction <= 5. {
        5.
    } else {
        10.
    };
    nice * power
}

/// The value range and its tick values.
fn scale(data: &ChartData, domain: Option<(f32, f32)>, ticks: usize) -> (f32, f32, Vec<f32>) {
    let values = data.series.iter().flat_map(|series| series.values.iter().copied());
    let (low, high) = domain.unwrap_or_else(|| {
        values
            .filter(|value| value.is_finite())
            .fold((f32::MAX, f32::MIN), |(low, high), value| (low.min(value), high.max(value)))
    });
    let (low, high) = if low > high {
        (0., 1.)
    } else if (high - low).abs() < f32::EPSILON {
        (low - 1., high + 1.)
    } else {
        (low, high)
    };
    if domain.is_some() {
        let step = (high - low) / ticks.max(1) as f32;
        let marks = (0..=ticks).map(|k| low + step * k as f32).collect();
        return (low, high, marks);
    }
    let step = nice_step(high - low, ticks);
    let (low, high) = ((low / step).floor() * step, (high / step).ceil() * step);
    let count = ((high - low) / step).round() as usize;
    let marks = (0..=count).map(|k| low + step * k as f32).collect();
    (low, high, marks)
}

type Format = Rc<dyn Fn(f32) -> String>;

/// Builder returned by [`line_chart`].
pub struct LineChartBuilder {
    data: Prop<ChartData>,
    domain: Option<(f32, f32)>,
    ticks: usize,
    labels: usize,
    grid: bool,
    tooltip: bool,
    legend: Option<bool>,
    dots: bool,
    reveal: Option<Prop<f32>>,
    animate: bool,
    format: Format,
    grid_color: Option<Prop<Brush>>,
    label_color: Option<Prop<Brush>>,
    surface: Option<Prop<Brush>>,
    style: Style,
}

/// A chart of `data`. It fills its width; give it a height.
pub fn line_chart(data: impl Into<Prop<ChartData>>) -> LineChartBuilder {
    LineChartBuilder {
        data: data.into(),
        domain: None,
        ticks: 4,
        labels: 6,
        grid: true,
        tooltip: true,
        legend: None,
        dots: false,
        reveal: None,
        animate: true,
        format: Rc::new(|value| {
            if value.fract().abs() < 1e-4 {
                format!("{value:.0}")
            } else {
                format!("{value:.2}")
            }
        }),
        grid_color: None,
        label_color: None,
        surface: None,
        style: Style::new(),
    }
}

impl LineChartBuilder {
    /// The value range, instead of one rounded out from the data.
    pub fn domain(mut self, min: f32, max: f32) -> Self {
        self.domain = Some((min.min(max), max.max(min)));
        self
    }

    /// About how many intervals the value axis has (4 by default).
    pub fn ticks(mut self, ticks: usize) -> Self {
        self.ticks = ticks.max(1);
        self
    }

    /// At most this many category labels along the bottom (6 by default);
    /// with more categories, every few are labeled, and fewer when they
    /// would touch at the chart's width. The last is always labeled.
    pub fn labels(mut self, labels: usize) -> Self {
        self.labels = labels.max(2);
        self
    }

    /// Draw horizontal grid lines behind the series (on by default).
    pub fn grid(mut self, grid: bool) -> Self {
        self.grid = grid;
        self
    }

    /// Show the hovered category's values in a tooltip (on by default).
    pub fn tooltip(mut self, tooltip: bool) -> Self {
        self.tooltip = tooltip;
        self
    }

    /// Show the series names above the chart. By default only with more than
    /// one series.
    pub fn legend(mut self, legend: bool) -> Self {
        self.legend = Some(legend);
        self
    }

    /// Mark every point with a dot.
    pub fn dots(mut self, dots: bool) -> Self {
        self.dots = dots;
        self
    }

    /// How much of each line is drawn, 0 to 1: animate it to draw the lines
    /// in from the left.
    pub fn reveal(mut self, reveal: impl Into<Prop<f32>>) -> Self {
        self.reveal = Some(reveal.into());
        self
    }

    /// Draw the lines in from the left when the chart appears and when its
    /// data changes (on by default; ignored with [`reveal`](Self::reveal)).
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

impl Styleable for LineChartBuilder {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// The room one category label takes along the axis, in logical pixels:
/// the widest label's estimated width at the axis' font size (a wide
/// character counts as one em, another as 0.6) and a gap of one em.
pub(crate) fn label_room(names: &[Rc<str>]) -> f32 {
    let em = 0.75 * mue_macroquad::style::units::root_font_size().get();
    let ems = |name: &Rc<str>| name.chars().map(|c| if c.len_utf8() > 2 { 1. } else { 0.6 }).sum::<f32>();
    (names.iter().map(ems).fold(0., f32::max) + 1.) * em
}

/// The plot's tracked width, 0 until it is laid out.
pub(crate) fn tracked_width(plot: NodeHandle) -> ReadSignal<f32> {
    computed(move |_| plot.signal().get().and_then(|node| node.rect()).map_or(0., |rect| rect.get().w))
}

pub(crate) fn caption(content: impl Into<Prop<Rc<str>>>, color: Prop<Brush>) -> mue_macroquad::node::TextBuilder {
    text(content)
        .font_size(system::font_size::XS)
        .line_height(Size::Rem(1.))
        .color(color)
        .text_wrap(false)
}

pub(crate) fn swatch(color: Color) -> Node {
    flexbox()
        .style(style! { width: 0.625rem; height: 0.625rem; border-radius: 2px; flex-shrink: 0; })
        .background(Brush::Solid(color))
        .into_node()
}

impl BuildNode for LineChartBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        let Self {
            data,
            domain,
            ticks,
            labels,
            grid,
            tooltip,
            legend,
            dots,
            reveal,
            animate,
            format,
            grid_color,
            label_color,
            surface,
            style,
        } = self;
        let (reveal, tick) = match reveal {
            Some(reveal) => (reveal, None),
            None if animate => {
                let (progress, tick) = draw_in(data.clone());
                (Prop::from(progress), Some(tick))
            }
            None => (Prop::Static(1.), None),
        };
        let grid_color = grid_color.unwrap_or_else(system::border);
        let label_color = label_color.unwrap_or_else(system::fg_muted);
        let surface = surface.unwrap_or_else(system::bg_panel);
        let scaled = {
            let data = data.clone();
            computed(move |_| {
                let data = data.get_clone();
                let (low, high, marks) = scale(&data, domain, ticks);
                (data, low, high, marks)
            })
        };
        // The category under the pointer.
        let hover: Signal<Option<usize>> = signal(None);
        let plot = NodeHandle::new();
        let pick = move |x: f32| {
            let Some(rect) = plot.rect() else { return };
            let count = scaled.get_clone_untracked().0.len();
            if count == 0 || rect.w <= 0. {
                return;
            }
            let t = ((x - rect.x) / rect.w).clamp(0., 1.);
            let index = if count == 1 { 0 } else { (t * (count - 1) as f32).round() as usize };
            hover.set(Some(index));
        };
        let x_at = move |index: usize, count: usize| {
            if count <= 1 { 0.5 } else { index as f32 / (count - 1) as f32 }
        };

        // Value ticks: labels on the left, grid lines across the plot.
        let ticks_view = {
            let format = format.clone();
            let label_color = label_color.clone();
            keyed(scaled.map(|(_, low, high, marks)| (low, high, marks)), move |(low, high, marks)| {
                let span = (high - low).max(f32::EPSILON);
                let labels = marks
                    .iter()
                    .map(|mark| {
                        let top = (1. - (mark - low) / span) * 100.;
                        caption(Rc::<str>::from(format(*mark)), label_color.clone())
                            .style(style! { position: absolute; right: 0px; })
                            .inset_top(Size::Percent(top))
                            .transform_list(Transform(vec![TransformOp::Translate(Size::Px(0.), Size::Percent(-50.))]))
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                // The widest label sets the axis width.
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
            keyed(scaled.map(|(_, low, high, marks)| (low, high, marks)), move |(low, high, marks)| {
                let span = (high - low).max(f32::EPSILON);
                let lines = marks
                    .iter()
                    .map(|mark| {
                        let top = (1. - (mark - low) / span) * 100.;
                        flexbox()
                            .style(style! { position: absolute; left: 0px; right: 0px; height: 1px; pointer-events: none; })
                            .inset_top(Size::Percent(top))
                            .background(grid_color.clone())
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                layer(lines)
            })
        };
        // Lines and areas, rebuilt when the data or the color mode changes.
        let lines = {
            let dark = system::is_dark();
            keyed(computed(move |_| (scaled.get_clone(), dark.get())), move |((data, low, high, _), _)| {
                let span = (high - low).max(f32::EPSILON);
                let count = data.len();
                let mut layers: Vec<Node> = Vec::new();
                for (index, series) in data.series.iter().enumerate() {
                    let color = untracked(|| series_color(series, index));
                    let points: Vec<(f32, f32)> = series
                        .values
                        .iter()
                        .enumerate()
                        .filter(|(_, value)| value.is_finite())
                        .map(|(i, value)| (x_at(i, count), 1. - (value - low) / span))
                        .collect();
                    if points.is_empty() {
                        continue;
                    }
                    if series.area && points.len() > 1 {
                        let mut outline = points.clone();
                        outline.push((points.last().unwrap().0, 1.));
                        outline.push((points[0].0, 1.));
                        layers.push(
                            polygon(outline)
                                .fill(linear_gradient(
                                    (0.5, 0.),
                                    (0.5, 1.),
                                    [
                                        ColorStop::new(0., Color { a: 0.35, ..color }),
                                        ColorStop::new(1., Color { a: 0., ..color }),
                                    ],
                                ))
                                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                                .opacity(reveal)
                                .into_node(),
                        );
                    }
                    if points.len() > 1 {
                        layers.push(
                            polyline(points.clone())
                                .stroke(Brush::Solid(color))
                                .stroke_style(StrokeStyle::round(2.))
                                .trim(0., reveal)
                                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                                .into_node(),
                        );
                    }
                    if dots || points.len() == 1 {
                        for &(x, y) in &points {
                            layers.push(dot(x, y, color));
                        }
                    }
                }
                layer(layers)
            })
        };
        // The crosshair, the dots under it, and the tooltip, built once and
        // moved by `motion`.
        let motion = HoverMotion::new();
        let hover_view = {
            let format = format.clone();
            let crosshair = flexbox()
                .style(style! { position: absolute; left: 0px; top: 0px; bottom: 0px; width: 1px; pointer-events: none; })
                .background(grid_color.clone())
                .transform_list(computed(move |_| {
                    let width = plot.rect().map_or(0., |r| r.w);
                    Transform(vec![TransformOp::Translate(Size::Px(motion.x.get() * width), Size::Px(0.))])
                }));
            // The dots, one per series, rebuilt only when the series change.
            let dots = keyed(scaled.map(|(data, ..)| data.series.len()), move |&count| {
                let nodes = (0..count)
                    .map(|k| {
                        let color = untracked(|| {
                            let data = scaled.get_clone_untracked().0;
                            data.series.get(k).map_or(Color::WHITE, |series| series_color(series, k))
                        });
                        dot_builder(color)
                            .transform_list(computed(move |_| {
                                let rect = plot.rect().unwrap_or_default();
                                let y = motion.ys.get_clone().get(k).copied().unwrap_or(-10.);
                                Transform(vec![TransformOp::Translate(Size::Px(motion.x.get() * rect.w), Size::Px(y * rect.h))])
                            }))
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                layer(nodes)
            });
            let panel = keyed(motion.index, move |&index| {
                let Some(index) = index else { return flexbox().into_node() };
                let (data, _, _, _) = scaled.get_clone_untracked();
                if index >= data.len() {
                    return flexbox().into_node();
                }
                let mut rows: Vec<Node> = vec![caption(data.labels.get(index).cloned().unwrap_or_default(), system::fg()).font_weight(cosmic_text::Weight::SEMIBOLD).into_node()];
                for (k, series) in data.series.iter().enumerate() {
                    let Some(value) = series.values.get(index).copied().filter(|v| v.is_finite()) else { continue };
                    let color = untracked(|| series_color(series, k));
                    rows.push(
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
                flexbox().style(style! { flex-direction: column; gap: 0.25rem; }).children(rows).into_node()
            });
            let mut nodes = vec![crosshair.into_node(), flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).children(dots).into_node()];
            if tooltip {
                nodes.push(
                    flexbox()
                        .style(style! {
                            position: absolute; left: 0px; top: 0px; flex-direction: column;
                            padding: 0.375rem 0.625rem; border-radius: 0.375rem;
                            border-width: 1px; pointer-events: none; min-width: 7rem;
                        })
                        .background(surface.clone())
                        .border_color(system::border())
                        .box_shadow(mue_macroquad::BoxShadows::elevation(6.))
                        .transform_list(motion.panel_transform(plot, 10.))
                        .children(panel)
                        .into_node(),
                );
            }
            flexbox()
                .style(style! { position: absolute; inset: 0px; pointer-events: none; })
                .opacity(motion.shown)
                .children(nodes)
                .into_node()
        };
        let hovered_plot = flexbox()
            .node_handle(plot)
            .style(style! { position: relative; flex: 1; min-width: 0px; })
            .with_hovered(move |view, hovered| {
                view.on_update(move |dt: &f32| {
                    if hovered.get_untracked() {
                        let (x, _) = macroquad::input::mouse_position();
                        pick(x);
                    } else if hover.get_untracked().is_some() && !TOUCHING.get() {
                        hover.set(None);
                    }
                    // Where the tooltip is headed.
                    let target = hover.get_untracked().and_then(|index| {
                        let (data, low, high, _) = scaled.get_clone_untracked();
                        let count = data.len();
                        (index < count).then(|| {
                            let span = (high - low).max(f32::EPSILON);
                            let ys = data
                                .series
                                .iter()
                                .map(|series| series.values.get(index).copied().filter(|v| v.is_finite()).map_or(-10., |v| 1. - (v - low) / span))
                                .collect();
                            (index, x_at(index, count), ys)
                        })
                    });
                    motion.step(*dt, target);
                })
            })
            .on_pointer_event(move |event| match event.action() {
                PointerAction::Down | PointerAction::Move => {
                    TOUCHING.set(true);
                    pick(event.position().x);
                }
                PointerAction::Up | PointerAction::Cancel => {
                    TOUCHING.set(false);
                    hover.set(None);
                }
            })
            .children((
                flexbox()
                    .style(style! { position: absolute; inset: 0px; pointer-events: none; display: {if grid { Display::Flex } else { Display::None }}; })
                    .children(grid_view),
                flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).children(lines),
                flexbox().style(style! { position: absolute; inset: 0px; pointer-events: none; }).children(hover_view),
            ));
        // As many category labels as fit the width without touching (at most
        // `labels`), evenly spaced, the last always shown.
        let x_labels = {
            let label_color = label_color.clone();
            let width = tracked_width(plot);
            let shown = computed(move |_| {
                let names = scaled.get_clone().0.labels.clone();
                let count = names.len();
                let room = label_room(&names);
                // The width one step between categories takes.
                let step = width.get() / count.saturating_sub(1).max(1) as f32;
                let fits = if step > 0. { (room / step).ceil() as usize } else { 1 };
                let every = count.div_ceil(labels).max(fits).max(1);
                let mut picked: Vec<usize> = (0..count).step_by(every).collect();
                // The end labels sit inside the plot, flush with its edges, so
                // the labels next to them need half a label more room.
                let apart = |a: usize, b: usize| (b - a) as f32 * step >= room * 1.5;
                if count > 1 && picked.last() != Some(&(count - 1)) {
                    picked.push(count - 1);
                }
                if picked.len() > 2 && !apart(0, picked[1]) {
                    picked.remove(1);
                }
                // The last label is always shown: it replaces the one before
                // it when the two would touch.
                if let [.., before, last] = picked[..]
                    && picked.len() > 2
                    && !apart(before, last)
                {
                    picked.remove(picked.len() - 2);
                }
                (names, Rc::<[usize]>::from(picked))
            });
            keyed(shown, move |(names, picked)| {
                let count = names.len();
                let nodes = picked
                    .iter()
                    .map(|&i| {
                        let x = x_at(i, count);
                        // The end labels stay inside the plot.
                        let shift = if count > 1 && i == 0 {
                            0.
                        } else if count > 1 && i + 1 == count {
                            -100.
                        } else {
                            -50.
                        };
                        caption(names[i].clone(), label_color.clone())
                            .style(style! { position: absolute; top: 0px; })
                            .inset_left(Size::Percent(x * 100.))
                            .transform_list(Transform(vec![TransformOp::Translate(Size::Percent(shift), Size::Px(0.))]))
                            .into_node()
                    })
                    .collect::<Vec<_>>();
                layer(nodes)
            })
        };
        let show_legend = {
            let data = data.clone();
            computed(move |_| legend.unwrap_or_else(|| data.get_clone().series.len() > 1))
        };
        let legend_view = {
            let dark = system::is_dark();
            keyed(computed(move |_| (data.get_clone(), dark.get())), move |(data, _)| {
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
            })
        };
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
                        // Value labels, beside the plot only.
                        flexbox()
                            .style(style! { flex-direction: column; flex-shrink: 0; margin-right: 0.5rem; })
                            .children((flexbox().style(style! { flex: 1; flex-direction: row; }).children(ticks_view), flexbox().height(Size::Rem(1.5)))),
                        flexbox()
                            .style(style! { flex-direction: column; flex: 1; min-width: 0px; })
                            .children((
                                hovered_plot,
                                flexbox().style(style! { position: relative; height: 1.5rem; padding-top: 0.375rem; }).children(x_labels),
                            )),
                    )),
            ))
            .build(ctx)
    }
}

/// A 0..1 progress that eases in over 0.9 s from when the chart appears and
/// again whenever `data` changes; advance it with the returned tick.
pub(crate) fn draw_in<T: Clone + PartialEq + 'static>(data: Prop<T>) -> (ReadSignal<f32>, impl FnMut(f32) + 'static) {
    let progress = signal(0_f32);
    let elapsed = Rc::new(std::cell::Cell::new(0_f32));
    let watched = computed(move |_| data.get_clone());
    {
        let elapsed = elapsed.clone();
        let first = std::cell::Cell::new(true);
        watch(watched, move |_| {
            if !first.replace(false) {
                elapsed.set(0.);
                progress.set(0.);
            }
        });
    }
    let tick = move |dt: f32| {
        if progress.get_untracked() >= 1. {
            return;
        }
        let t = (elapsed.get() + dt) / 0.9;
        elapsed.set(elapsed.get() + dt);
        progress.set(if t >= 1. { 1. } else { 1. - (1. - t).powi(3) });
    };
    (*progress, tick)
}

mue_core::local! {
    /// Whether a touch is pressing a chart, so the tooltip stays put.
    static TOUCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A full-size layer that lets the pointer through.
pub(crate) fn layer(children: Vec<Node>) -> Node {
    flexbox()
        .style(style! { position: absolute; inset: 0px; pointer-events: none; })
        .children(children)
        .into_node()
}

/// A dot at a fraction of the plot, ringed in the surface color.
fn dot(x: f32, y: f32, color: Color) -> Node {
    dot_builder(color).inset_left(Size::Percent(x * 100.)).inset_top(Size::Percent(y * 100.)).into_node()
}

/// A dot centered on the plot's top left corner, to be moved there.
fn dot_builder(color: Color) -> mue_macroquad::node::FlexboxBuilder {
    flexbox()
        .style(style! {
            position: absolute; left: 0px; top: 0px; width: 8px; height: 8px; margin-left: -4px; margin-top: -4px;
            border-radius: 999px; border-width: 2px; pointer-events: none;
        })
        .background(Brush::Solid(color))
        .border_color(system::bg())
}

/// The tooltip's motion, shared by the charts: it fades in where the
/// pointer is, glides from category to category (and to the other side of
/// its crosshair past the middle), and fades out where it was, instead of
/// being rebuilt at each new place.
#[derive(Clone, Copy)]
pub(crate) struct HoverMotion {
    /// 0 hidden to 1 shown.
    pub shown: Signal<f32>,
    /// The category shown; kept while fading out.
    pub index: Signal<Option<usize>>,
    /// The crosshair, as a fraction of the plot's width.
    pub x: Signal<f32>,
    /// 0 with the tooltip right of the crosshair, 1 left of it.
    pub side: Signal<f32>,
    /// Each series' dot, as a fraction of the plot's height.
    pub ys: Signal<Rc<[f32]>>,
}

impl HoverMotion {
    pub fn new() -> Self {
        Self {
            shown: signal(0.),
            index: signal(None),
            x: signal(0.),
            side: signal(0.),
            ys: signal(Rc::from([])),
        }
    }

    /// Advance by `dt` toward `target`: the category, its x, and its dots'
    /// heights (None while nothing is hovered).
    pub fn step(self, dt: f32, target: Option<(usize, f32, Vec<f32>)>) {
        const FADE: f32 = 0.14;
        let dt = dt.clamp(0., 0.05);
        let shown = self.shown.get_untracked();
        let ease = 1. - (-dt * 22.).exp();
        let approach = |signal: Signal<f32>, to: f32, jump: bool| {
            let now = signal.get_untracked();
            let next = if jump || (to - now).abs() < 1e-4 { to } else { now + (to - now) * ease };
            if next != now {
                signal.set(next);
            }
        };
        match target {
            Some((index, x, ys)) => {
                self.index.set(Some(index));
                // Appearing: start where the pointer is, not where it left.
                let jump = shown < 0.02;
                approach(self.x, x, jump);
                approach(self.side, if x <= 0.5 { 0. } else { 1. }, jump);
                let before = self.ys.get_clone_untracked();
                let next: Rc<[f32]> = if jump || before.len() != ys.len() {
                    ys.into()
                } else {
                    before.iter().zip(&ys).map(|(a, b)| if (b - a).abs() < 1e-4 { *b } else { a + (b - a) * ease }).collect()
                };
                if *next != *before {
                    self.ys.set(next);
                }
                if shown < 1. {
                    self.shown.set((shown + dt / FADE).min(1.));
                }
            }
            None => {
                if shown > 0. {
                    self.shown.set((shown - dt / FADE).max(0.));
                }
            }
        }
    }

    /// Where the tooltip panel goes: beside the crosshair at `x_px`, on the
    /// side with more room, `gap` pixels away; scaled up a little as it
    /// appears.
    pub fn panel_transform(self, plot: NodeHandle, gap: f32) -> ReadSignal<Transform> {
        computed(move |_| {
            let (x, side, shown) = (self.x.get(), self.side.get(), self.shown.get());
            let width = plot.rect().map_or(0., |r| r.w);
            let scale = 0.96 + 0.04 * shown;
            Transform(vec![
                TransformOp::Translate(Size::Px(x * width + gap * (1. - 2. * side)), Size::Px(0.)),
                TransformOp::Translate(Size::Percent(-100. * side), Size::Px(0.)),
                TransformOp::Scale(scale, scale),
            ])
        })
    }
}
