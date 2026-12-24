//! Reusable GPUI trend card. Screens supply ordered samples, series and optional tools.

mod plot;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::Palette;

struct Series {
    label: SharedString,
    color: Hsla,
    total: f64,
}

struct Sample {
    label: SharedString,
    caption: SharedString,
    values: Vec<f64>,
}

/// Non-negative counts, in the same order as the legend and tooltip rows.
pub struct ChartData {
    series: Vec<Series>,
    points: Vec<Sample>,
    peak: f64,
}

#[derive(Clone)]
pub(super) struct ChartAnimation {
    pub(super) alpha: Vec<f32>,
    target_alpha: Vec<f32>,
    pub(super) peak: f64,
    target_peak: f64,
    last_tick: Instant,
}

impl ChartAnimation {
    fn new(series_count: usize, peak: f64, hidden: &HashSet<usize>) -> Self {
        let target_alpha = (0..series_count)
            .map(|index| if hidden.contains(&index) { 0. } else { 1. })
            .collect::<Vec<_>>();
        Self {
            alpha: target_alpha.clone(),
            target_alpha,
            peak,
            target_peak: peak,
            last_tick: Instant::now(),
        }
    }
}

impl ChartData {
    pub fn new<L: Into<SharedString>>(series: impl IntoIterator<Item = (L, Hsla)>) -> Self {
        Self {
            series: series
                .into_iter()
                .map(|(label, color)| Series {
                    label: label.into(),
                    color,
                    total: 0.,
                })
                .collect(),
            points: Vec::new(),
            peak: 0.,
        }
    }

    /// Missing values are zero. Extra values never affect the visible scale or totals.
    pub fn push(
        &mut self,
        label: impl Into<SharedString>,
        caption: impl Into<SharedString>,
        values: impl Into<Vec<f64>>,
    ) {
        let mut values = values.into();
        values.resize(self.series.len(), 0.);
        for (series, value) in self.series.iter_mut().zip(&mut values) {
            if !value.is_finite() || *value < 0. {
                *value = 0.;
            }
            series.total += *value;
            self.peak = self.peak.max(*value);
        }
        self.points.push(Sample {
            label: label.into(),
            caption: caption.into(),
            values,
        });
    }

    fn visible_peak(&self, hidden: &HashSet<usize>) -> f64 {
        self.series
            .iter()
            .enumerate()
            .filter(|(index, _)| !hidden.contains(index))
            .flat_map(|(index, _)| self.points.iter().map(move |point| point.values[index]))
            .fold(0., f64::max)
    }
}

/// A trend card with a stable identity independent of its display title.
#[derive(IntoElement)]
pub struct TrendChart {
    id: ElementId,
    title: SharedString,
    data: Arc<ChartData>,
    palette: Palette,
    compact: bool,
    tools: Option<AnyElement>,
    empty_title: SharedString,
    empty_hint: Option<SharedString>,
}

impl TrendChart {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        data: impl Into<Arc<ChartData>>,
        palette: Palette,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            data: data.into(),
            palette,
            compact: false,
            tools: None,
            empty_title: "暂无数据".into(),
            empty_hint: None,
        }
    }

    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn tools(mut self, tools: impl IntoElement) -> Self {
        self.tools = Some(tools.into_any_element());
        self
    }

    pub fn empty_title(mut self, title: impl Into<SharedString>) -> Self {
        self.empty_title = title.into();
        self
    }

    pub fn empty_hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.empty_hint = Some(hint.into());
        self
    }
}

impl RenderOnce for TrendChart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = self.palette;
        let compact = self.compact;
        let hidden = window.use_keyed_state((self.id.clone(), "hidden-series"), cx, |_, _| {
            HashSet::<usize>::new()
        });
        let header = h_flex()
            .w_full()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(if compact { 11.5 } else { 12.5 }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if compact { p.ink2 } else { p.ink })
                    .child(self.title),
            )
            .children(self.tools);

        let legend = legend(
            &self.data.series,
            hidden.clone(),
            format!("trend-legend-{}", self.id),
            p,
            cx,
        );
        let hidden_snapshot = hidden.read(cx).clone();
        let visible_peak = self.data.visible_peak(&hidden_snapshot);
        let animation =
            window.use_keyed_state((self.id.clone(), "series-transition"), cx, |_, _| {
                ChartAnimation::new(self.data.series.len(), visible_peak, &hidden_snapshot)
            });
        let animated_peak = animation.read(cx).peak;
        let body = if visible_peak == 0. {
            empty_plot(self.empty_title, self.empty_hint, p)
        } else {
            let height = if compact { 170. } else { 218. };
            plot::render(
                self.id,
                self.data,
                hidden,
                animation,
                animated_peak,
                visible_peak,
                height - 26.,
                p,
            )
        };

        v_flex()
            .flex_1()
            .min_w_0()
            .when(compact, |card| {
                card.gap(px(6.))
                    .p(px(14.))
                    .pt(px(12.))
                    .rounded(px(10.))
                    .bg(p.cockpit_header)
            })
            .when(!compact, |card| {
                card.h(px(272.))
                    .gap(px(14.))
                    .py(px(12.))
                    .px(px(16.))
                    .rounded(px(12.))
                    .bg(if p.is_dark {
                        p.surface
                    } else {
                        p.cockpit_header
                    })
            })
            .child(header)
            .child(v_flex().w_full().child(body).child(legend))
    }
}

fn empty_plot(title: SharedString, hint: Option<SharedString>, p: Palette) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .child(
            img(PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/empty-state.png"
            )))
            .w(px(61.))
            .h(px(72.))
            .opacity(0.78)
            .mb(px(4.)),
        )
        .child(div().text_size(px(12.5)).text_color(p.muted).child(title))
        .when_some(hint, |this, hint| {
            this.child(
                div()
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .opacity(0.85)
                    .child(hint),
            )
        })
        .into_any_element()
}

fn legend(
    series: &[Series],
    hidden: Entity<HashSet<usize>>,
    id_prefix: String,
    p: Palette,
    cx: &mut App,
) -> Div {
    let series_count = series.len();
    h_flex()
        .w_full()
        .justify_center()
        .flex_wrap()
        .gap_x(px(14.))
        .gap_y(px(4.))
        .pt(px(4.))
        .min_h(px(22.))
        .children(series.iter().enumerate().map(|(index, series)| {
            let is_hidden = hidden.read(cx).contains(&index);
            let only_visible = series_count - hidden.read(cx).len() <= 1;
            let can_toggle = is_hidden || !only_visible;
            let state = hidden.clone();
            h_flex()
                .id(SharedString::from(format!("{id_prefix}-{index}")))
                .when(can_toggle, |item| {
                    item.cursor_pointer()
                        .hover(|style| style.bg(p.fill_hover))
                        .on_click(move |_, _, cx| {
                            state.update(cx, |hidden, cx| {
                                if hidden.contains(&index) {
                                    hidden.remove(&index);
                                } else if hidden.len() + 1 < series_count {
                                    hidden.insert(index);
                                }
                                cx.notify();
                            });
                        })
                })
                .when(is_hidden, |item| item.opacity(0.42))
                .gap(px(6.))
                .items_center()
                .px(px(4.))
                .py(px(2.))
                .child(div().w(px(14.)).h(px(2.5)).rounded(px(2.)).bg(series.color))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(p.ink2)
                        .child(series.label.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(p.muted)
                        .child(format!("{:.0}", series.total)),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::{ChartData, Palette};

    #[test]
    fn samples_follow_the_series_definition_and_do_not_leak_into_the_scale() {
        let p = Palette::light();
        let mut data = ChartData::new([("A", p.type_req), ("B", p.type_bug)]);
        data.push("1", "", [1., 2., 1000.]);
        data.push("2", "", [3.]);
        assert_eq!(data.peak, 3.);
        assert_eq!(data.series[0].total, 4.);
        assert_eq!(data.series[1].total, 2.);
        assert_eq!(data.points[1].values, [3., 0.]);
    }

    #[test]
    fn charts_can_have_more_than_three_series_and_no_valid_samples() {
        let p = Palette::dark();
        let mut data = ChartData::new([
            ("A", p.type_req),
            ("B", p.type_bug),
            ("C", p.type_ins),
            ("D", p.type_ver),
        ]);
        data.push("1", "", [0., -1., f64::NAN, f64::INFINITY]);
        assert_eq!(data.peak, 0.);
        data.push("2", "", [1., 2., 3., 4.]);
        assert_eq!(data.peak, 4.);
        assert_eq!(data.series[3].total, 4.);
    }

    #[test]
    fn hidden_series_are_removed_from_the_visible_scale() {
        let p = Palette::light();
        let mut data = ChartData::new([("A", p.type_req), ("B", p.type_bug)]);
        data.push("1", "", [100., 5.]);
        data.push("2", "", [80., 3.]);
        let hidden = std::collections::HashSet::from([0usize]);
        assert_eq!(data.visible_peak(&hidden), 5.);
        assert_eq!(data.visible_peak(&std::collections::HashSet::new()), 100.);
    }
}
