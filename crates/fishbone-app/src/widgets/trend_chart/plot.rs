//! Plot geometry, painting and hover readout for the shared trend card.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{ChartAnimation, ChartData, Sample, Series};
use crate::theme::Palette;

const LEFT: f32 = 38.;
const RIGHT: f32 = 16.;
const TOP: f32 = 10.;
const BOTTOM: f32 = 24.;
const HIT_PAD: f32 = 10.;
const TIP_GAP: f32 = 12.;

/// 曲线、命中区和浮窗共用绘图区的窗口坐标。
#[derive(Clone, Copy)]
struct Plot {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    count: usize,
}

impl Plot {
    fn new(bounds: Bounds<Pixels>, count: usize) -> Self {
        Self {
            left: bounds.left().as_f32() + LEFT,
            top: bounds.top().as_f32() + TOP,
            width: (bounds.size.width.as_f32() - LEFT - RIGHT).max(1.),
            height: (bounds.size.height.as_f32() - TOP - BOTTOM).max(1.),
            count,
        }
    }

    fn hit_bounds(self) -> Bounds<Pixels> {
        Bounds::new(
            point(px(self.left - HIT_PAD), px(self.top)),
            size(px(self.width + 2. * HIT_PAD), px(self.height)),
        )
    }

    fn x(self, index: usize) -> f32 {
        let fraction = if self.count <= 1 {
            0.5
        } else {
            index as f32 / (self.count - 1) as f32
        };
        self.left + self.width * fraction
    }

    fn nearest(self, x: Pixels) -> usize {
        let fraction = ((x.as_f32() - self.left) / self.width).clamp(0., 1.);
        (fraction * self.count.saturating_sub(1) as f32).round() as usize
    }

    // 从末尾反推间距，保证最后一个时间标签始终可见。
    fn label_indices(self) -> impl Iterator<Item = usize> {
        let spacing = self.width / self.count.saturating_sub(1).max(1) as f32;
        let stride = (46. / spacing.max(1.)).ceil() as usize;
        (0..self.count).rev().step_by(stride.max(1)).rev()
    }

    fn tip_left(self, index: usize, tip_width: f32) -> f32 {
        let x = self.x(index);
        let left = if x > self.left + self.width / 2. {
            x - TIP_GAP - tip_width
        } else {
            x + TIP_GAP
        };
        left.clamp(self.left, self.left + (self.width - tip_width).max(0.))
    }
}

fn tooltip(point: &Sample, series: &[Series], hidden: &HashSet<usize>, p: Palette) -> AnyElement {
    let shadow = black().opacity(if p.is_dark { 0.5 } else { 0.12 });
    v_flex()
        .min_w(px(108.))
        .px(px(10.))
        .py(px(8.))
        .border_1()
        .border_color(p.line)
        .rounded(px(8.))
        .bg(p.surface)
        .shadow(vec![
            BoxShadow::new(px(0.), px(8.), shadow).blur_radius(px(12.)),
        ])
        .text_size(px(11.5))
        .text_color(p.ink2)
        .child(
            h_flex()
                .gap(px(6.))
                .mb(px(5.))
                .line_height(px(14.))
                .child(
                    div()
                        .text_color(p.ink)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(point.label.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child(point.caption.clone()),
                ),
        )
        .children(
            series
                .iter()
                .enumerate()
                .filter(|(index, _)| !hidden.contains(index))
                .map(|(index, series)| {
                    let value = point.values[index];
                    h_flex()
                        .gap(px(6.))
                        .line_height(relative(1.7))
                        .when(value == 0., |row| row.text_color(p.muted))
                        .child(
                            div()
                                .flex_none()
                                .size(px(8.))
                                .rounded(px(2.))
                                .bg(series.color),
                        )
                        .child(div().flex_grow(1.).child(series.label.clone()))
                        .child(
                            div()
                                .when(value != 0., |cell| {
                                    cell.font_weight(FontWeight::SEMIBOLD).text_color(p.ink)
                                })
                                .child(format!("{value:.0}")),
                        )
                }),
        )
        .into_any_element()
}

fn track_pointer(window: &mut Window, hitbox: Hitbox, plot: Plot, hover: Entity<Option<usize>>) {
    window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
    let on_exit = hover.clone();
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && on_exit.read(cx).is_some() {
            on_exit.update(cx, |value, cx| {
                *value = None;
                cx.notify();
            });
        }
    });
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let index = hitbox
            .is_hovered(window)
            .then(|| plot.nearest(event.position.x));
        if *hover.read(cx) != index {
            hover.update(cx, |value, cx| {
                *value = index;
                cx.notify();
            });
        }
    });
}

/// Old yScale(): 整数步长 1 / 2 / 2.5 / 5 / 10 档，刻度段数 ≤ 4。
fn y_scale(max: f64) -> (f64, Vec<f64>) {
    let target = max.max(1.0);
    let rough = target / 4.0;
    let magnitude = 10f64.powf(rough.log10().floor());
    let mut step = magnitude;
    for factor in [1.0, 2.0, 2.5, 5.0, 10.0] {
        step = magnitude * factor;
        if step >= rough {
            break;
        }
    }
    let step = step.round().max(1.0);
    let top = step * (max / step).ceil().max(1.0);
    let mut ticks = Vec::new();
    let mut value = 0.0;
    while value <= top + 1e-9 {
        ticks.push(value);
        value += step;
    }
    (top, ticks)
}

struct Cubic {
    to: (f32, f32),
    c1: (f32, f32),
    c2: (f32, f32),
}

/// Fritsch–Carlson 单调三次（移植自老端 `monotonePath`）。
fn monotone_cubics(points: &[(f32, f32)]) -> Vec<Cubic> {
    let count = points.len();
    if count < 2 {
        return Vec::new();
    }
    let mut dx = vec![0.0_f32; count - 1];
    let mut slope = vec![0.0_f32; count - 1];
    for i in 0..count - 1 {
        dx[i] = points[i + 1].0 - points[i].0;
        slope[i] = if dx[i] == 0.0 {
            0.0
        } else {
            (points[i + 1].1 - points[i].1) / dx[i]
        };
    }
    let mut tangent = vec![0.0_f32; count];
    tangent[0] = slope[0];
    for i in 1..count - 1 {
        if slope[i - 1] * slope[i] <= 0.0 {
            tangent[i] = 0.0;
        } else {
            let w1 = 2.0 * dx[i] + dx[i - 1];
            let w2 = dx[i] + 2.0 * dx[i - 1];
            tangent[i] = (w1 + w2) / (w1 / slope[i - 1] + w2 / slope[i]);
        }
    }
    tangent[count - 1] = slope[count - 2];
    (0..count - 1)
        .map(|i| Cubic {
            to: points[i + 1],
            c1: (
                points[i].0 + dx[i] / 3.0,
                points[i].1 + (tangent[i] * dx[i]) / 3.0,
            ),
            c2: (
                points[i + 1].0 - dx[i] / 3.0,
                points[i + 1].1 - (tangent[i + 1] * dx[i]) / 3.0,
            ),
        })
        .collect()
}

fn curve_paths(points: &[(f32, f32)], baseline: f32) -> (Option<Path>, Option<Path>) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return (None, None);
    };
    let mut area = PathBuilder::fill();
    let mut line = PathBuilder::stroke(px(2.2));
    line.style = PathStyle::Stroke(StrokeOptions {
        line_width: 2.2,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    });
    let start = point(px(first.0), px(first.1));
    area.move_to(start);
    line.move_to(start);
    for cubic in monotone_cubics(points) {
        let to = point(px(cubic.to.0), px(cubic.to.1));
        let c1 = point(px(cubic.c1.0), px(cubic.c1.1));
        let c2 = point(px(cubic.c2.0), px(cubic.c2.1));
        area.cubic_bezier_to(to, c1, c2);
        line.cubic_bezier_to(to, c1, c2);
    }
    area.line_to(point(px(last.0), px(baseline)));
    area.line_to(point(px(first.0), px(baseline)));
    area.close();
    (area.build().ok(), line.build().ok())
}

fn area_gradient_with_opacity(color: Hsla, dark: bool, opacity: f32) -> Background {
    let mut top = color;
    top.a = (if dark { 0.16 } else { 0.34 }) * opacity;
    let mut bottom = color;
    bottom.a = (if dark { 0.0 } else { 0.01 }) * opacity;
    linear_gradient(
        180.,
        linear_color_stop(top, 0.),
        linear_color_stop(bottom, 1.),
    )
}

pub(super) fn render(
    id: ElementId,
    data: Arc<ChartData>,
    hidden: Entity<HashSet<usize>>,
    animation: Entity<ChartAnimation>,
    animated_peak: f64,
    visible_peak: f64,
    plot_height: f32,
    p: Palette,
) -> AnyElement {
    let (top, ticks) = y_scale(animated_peak);
    let count = data.points.len();
    let drawable = canvas(
        move |bounds, window, cx| {
            let plot = Plot::new(bounds, count);
            let hitbox = window.insert_hitbox(plot.hit_bounds(), HitboxBehavior::Normal);
            let hover = window.use_keyed_state((id, "hover"), cx, |_, _| None::<usize>);
            let hidden = hidden.clone();
            let animation = animation.clone();
            let now = Instant::now();
            let hidden_snapshot = hidden.read(cx).clone();
            animation.update(cx, |state, cx| {
                let targets = (0..data.series.len())
                    .map(|index| {
                        if hidden_snapshot.contains(&index) {
                            0.
                        } else {
                            1.
                        }
                    })
                    .collect::<Vec<_>>();
                if state.target_alpha != targets
                    || (state.target_peak - visible_peak).abs() > f64::EPSILON
                {
                    state.target_alpha = targets;
                    state.target_peak = visible_peak;
                    state.last_tick = now;
                }
                let progress =
                    (now.duration_since(state.last_tick).as_secs_f32() / 0.18).clamp(0., 1.);
                let eased = 1. - (1. - progress).powi(3);
                for (current, target) in state.alpha.iter_mut().zip(&state.target_alpha) {
                    *current += (*target - *current) * eased;
                }
                state.peak += (state.target_peak - state.peak) * eased as f64;
                state.last_tick = now;
                let animating = state
                    .alpha
                    .iter()
                    .zip(&state.target_alpha)
                    .any(|(current, target)| (current - target).abs() > 0.001)
                    || (state.peak - state.target_peak).abs() > 0.01;
                if animating {
                    cx.notify();
                } else {
                    state.alpha.clone_from(&state.target_alpha);
                    state.peak = state.target_peak;
                }
            });
            let animation_frame = animation.read_with(cx, |state, _| state.clone());
            let (frame_top, frame_ticks) = y_scale(animation_frame.peak);
            let animating = animation_frame
                .alpha
                .iter()
                .zip(&animation_frame.target_alpha)
                .any(|(current, target)| (current - target).abs() > 0.001)
                || (animation_frame.peak - animation_frame.target_peak).abs() > 0.01;
            if animating {
                window.request_animation_frame();
            }
            let mut labels = x_labels(plot, &data.points, p);
            labels.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
            let mouse = window.mouse_position();
            // 滚动或调整窗口尺寸后，按当前绘图区重新定位，不沿用旧帧的坐标。
            let tip = (hover.read(cx).is_some() && hitbox.bounds.contains(&mouse)).then(|| {
                let index = plot.nearest(mouse.x);
                let mut tip = tooltip(&data.points[index], &data.series, &hidden_snapshot, p);
                let size = tip.layout_as_root(
                    size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                    window,
                    cx,
                );
                let left = plot.tip_left(index, size.width.as_f32());
                tip.prepaint_at(point(px(left), px(plot.top)), window, cx);
                (index, tip)
            });
            (
                plot,
                hitbox,
                hover,
                tip,
                data,
                labels,
                animation_frame,
                frame_top,
                frame_ticks,
            )
        },
        move |_,
              (plot, hitbox, hover, tip, data, mut labels, animation_frame, top, tick_values),
              window,
              cx| {
            let ChartData { points, series, .. } = data.as_ref();
            let tip = tip.filter(|_| hitbox.is_hovered(window));
            let focus = tip.as_ref().map(|(index, _)| *index);
            track_pointer(window, hitbox, plot, hover);
            let baseline = plot.top + plot.height;
            let x_at = |index: usize| plot.x(index);
            let y_at = |value: f64| -> f32 {
                let ratio = (value.max(0.0) / top).min(1.0) as f32;
                baseline - ratio * plot.height
            };

            // 横向网格（含顶线与基线）。
            let mut grid = PathBuilder::stroke(px(1.0));
            for tick in &tick_values {
                let y = y_at(*tick);
                grid.move_to(point(px(plot.left), px(y)));
                grid.line_to(point(px(plot.left + plot.width), px(y)));
            }
            if let Ok(path) = grid.build() {
                window.paint_path(path, p.line);
            }

            // 竖向网格：只画有日期标签的点（首尾除外），opacity .6。
            let mut vgrid = PathBuilder::stroke(px(1.0));
            let mut any_vgrid = false;
            for index in plot.label_indices() {
                if index > 0 && index + 1 < count {
                    let x = x_at(index);
                    vgrid.move_to(point(px(x), px(plot.top)));
                    vgrid.line_to(point(px(x), px(baseline)));
                    any_vgrid = true;
                }
            }
            if any_vgrid {
                if let Ok(path) = vgrid.build() {
                    let mut color = p.line;
                    color.a *= 0.6;
                    window.paint_path(path, color);
                }
            }

            if let Some(index) = focus {
                let x = px(x_at(index));
                let mut guide = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(3.)]);
                guide.move_to(point(x, px(plot.top)));
                guide.line_to(point(x, px(baseline)));
                if let Ok(path) = guide.build() {
                    window.paint_path(path, p.muted.opacity(0.55));
                }
            }

            // 只计算一次坐标和控制点；先铺所有面积，再画曲线和点。
            let mut curves = Vec::with_capacity(series.len());
            for (index, series) in series.iter().enumerate() {
                let opacity = animation_frame.alpha.get(index).copied().unwrap_or(1.);
                if opacity <= 0.001 || series.total <= 0.0 {
                    continue;
                }
                let coords: Vec<(f32, f32)> = (0..count)
                    .map(|i| (x_at(i), y_at(points[i].values[index])))
                    .collect();
                let (area, line) = curve_paths(&coords, baseline);
                if let Some(path) = area {
                    window.paint_path(
                        path,
                        area_gradient_with_opacity(series.color, p.is_dark, opacity),
                    );
                }
                curves.push((index, series.color.opacity(opacity), line, coords));
            }
            for (index, color, line, coords) in curves {
                if let Some(path) = line {
                    window.paint_path(path, color);
                }
                let radius = if count > 18 { 2.4 } else { 3.2 };
                for (i, (x, y)) in coords.into_iter().enumerate() {
                    let focused = focus == Some(i);
                    if !focused && points[i].values[index] <= 0.0 {
                        continue;
                    }
                    // Quad 的边框向内绘制；外半径补回原 2px 居中描边的一半。
                    let outer = radius + 1. + if focused { 1.4 } else { 0. };
                    let bounds = Bounds::new(
                        point(px(x - outer), px(y - outer)),
                        size(px(2. * outer), px(2. * outer)),
                    );
                    window.paint_quad(
                        fill(
                            bounds,
                            if focused {
                                color
                            } else {
                                p.surface.opacity(animation_frame.alpha[index])
                            },
                        )
                        .corner_radii(px(outer))
                        .border_widths(px(2.))
                        .border_color(color),
                    );
                }
            }
            if let Some((_, mut tip)) = tip {
                tip.paint(window, cx);
            }
            // Keep the tooltip shadow behind the time labels, outside the plot.
            labels.paint(window, cx);
        },
    )
    .absolute()
    .inset_0();

    // 给「全部」范围的四位数刻度留出空间，保持右侧对齐位置不变。
    let y_labels = div()
        .absolute()
        .left(px(-10.))
        .top(px(TOP))
        .w(px(LEFT))
        .whitespace_nowrap()
        .h(px(plot_height - TOP - BOTTOM))
        .children(ticks.iter().map(|tick| {
            let fraction = if top > 0.0 {
                (1.0 - tick / top) as f32
            } else {
                0.0
            };
            div()
                .absolute()
                .top(relative(fraction))
                .mt(px(-7.))
                .w_full()
                .pr(px(2.))
                .text_right()
                .text_size(px(11.))
                .text_color(p.muted)
                .child(format!("{tick:.0}"))
        }));

    div()
        .relative()
        .w_full()
        .h(px(plot_height))
        .child(drawable)
        .child(y_labels)
        .into_any_element()
}

fn x_labels(plot: Plot, points: &[Sample], p: Palette) -> AnyElement {
    div()
        .relative()
        .size_full()
        .children(plot.label_indices().map(|index| {
            div()
                .absolute()
                .left(px(LEFT + plot.x(index) - plot.left - 24.))
                .top(px(TOP + plot.height + 2.))
                .w(px(48.))
                .text_center()
                .text_size(px(11.))
                .text_color(p.muted)
                .child(points[index].label.clone())
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Plot, point, px, size};

    fn plot(count: usize) -> Plot {
        Plot::new(
            Bounds::new(point(px(200.), px(300.)), size(px(554.), px(144.))),
            count,
        )
    }

    #[test]
    fn label_spacing_adapts_to_the_panel_and_keeps_the_last_bucket() {
        let mut plot = plot(8);
        assert_eq!(
            plot.label_indices().collect::<Vec<_>>(),
            (0..8).collect::<Vec<_>>()
        );
        plot.width = 250.;
        assert_eq!(plot.label_indices().collect::<Vec<_>>(), vec![1, 3, 5, 7]);
    }

    #[test]
    fn hover_snaps_to_nearest_bucket_including_edges() {
        let plot = plot(6);
        assert_eq!(plot.nearest(px(228.)), 0);
        assert_eq!(plot.nearest(px(287.)), 0);
        assert_eq!(plot.nearest(px(288.)), 1);
        assert_eq!(plot.nearest(px(748.)), 5);
        assert!(!plot.hit_bounds().contains(&point(px(400.), px(430.))));
    }

    #[test]
    fn tooltip_flips_at_the_midpoint_and_single_bucket_is_centered() {
        let multiple = plot(6);
        assert_eq!(multiple.tip_left(0, 108.), multiple.x(0) + 12.);
        assert_eq!(multiple.tip_left(5, 108.), multiple.x(5) - 120.);
        let single = plot(1);
        assert_eq!(single.x(0), 488.);
        assert_eq!(single.nearest(px(733.)), 0);
        assert_eq!(single.tip_left(0, 108.), 500.);
    }
}
