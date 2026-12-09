//! Chart tracking survives regenerated text containers and spacing-only edits.

use kition_slide_color::Rgba;
use kition_slide_model::chart::{
    Axis, AxisKind, AxisPos, Chart, ChartExt, ChartText, ChartTextExt, DataLabels, ElementFormat, LabelFormat, LabelsExt, LegendPos, PlotKind,
    PointLabels, SeriesExt, sample,
};
use kition_slide_model::style::Color;
use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideFile};
use std::sync::Arc;

fn chart(presentation: &SlideFile) -> &Chart {
    let ShapeKind::Chart(chart) = &presentation.slides[0].shapes[0].kind else { panic!("missing chart") };
    chart
}

fn chart_mut(presentation: &mut SlideFile) -> &mut Chart {
    let ShapeKind::Chart(chart) = &mut Arc::make_mut(&mut presentation.slides[0]).shapes[0].kind else { panic!("missing chart") };
    chart
}

fn style(spacing: f64) -> ChartText {
    let mut t = ChartText::default();
    t.props.spacing = Some(spacing);
    t.props.font_family = Some("Inter".into());
    t.props.font_size = Some(14.0);
    t.props.bold = Some(true);
    t.set_color(Some(Color::from(Rgba::rgb(86, 69, 212))));
    t
}

fn titled(text: ChartText) -> ElementFormat {
    ElementFormat { text, ..Default::default() }
}

fn fixture() -> SlideFile {
    let mut chart = sample(PlotKind::Column);
    chart.title = Some("Synthetic title".into());
    chart.legend = Some(LegendPos::Bottom);
    chart.text = style(0.25);
    chart.title_format.text = style(1.25);
    chart.legend_format.text = style(-0.25);
    chart.axes = vec![
        Axis {
            id: 1,
            kind: AxisKind::Category,
            position: AxisPos::Bottom,
            cross_axis: 2,
            text: style(0.5),
            title: Some("Categories".into()),
            title_format: titled(style(0.75)),
            ..Default::default()
        },
        Axis {
            id: 2,
            kind: AxisKind::Value,
            position: AxisPos::Left,
            cross_axis: 1,
            text: style(-0.5),
            title: Some("Values".into()),
            title_format: titled(style(0.0)),
            ..Default::default()
        },
    ];
    let point = DataLabels { value: true, format: LabelFormat { text: style(0.0), ..Default::default() }, ..Default::default() };
    chart.series[0].labels = Some(DataLabels {
        value: true,
        format: LabelFormat { text: style(1.5), points: vec![PointLabels { index: 0, labels: point }], ..Default::default() },
        ..Default::default()
    });
    let mut presentation = SlideFile::default();
    Arc::make_mut(&mut presentation.slides[0]).shapes =
        vec![Shape { id: ShapeId(900), kind: ShapeKind::Chart(Box::new(chart)), ..Default::default() }];
    presentation
}

fn roundtrip(presentation: &SlideFile) -> SlideFile {
    kition_slide_pptx::import(&kition_slide_pptx::export(presentation).unwrap()).unwrap()
}

#[test]
fn regenerated_primary_chart_text_keeps_tracking_and_other_typography() {
    let mut presentation = roundtrip(&fixture());
    assert!(chart(&presentation).kept.xml.is_some());
    chart_mut(&mut presentation).kept.xml = None;
    chart_mut(&mut presentation).series[0].vals_mut()[0] = Some(19.0);
    let restored = roundtrip(&presentation);
    let chart = chart(&restored);
    assert_eq!(chart.text, style(0.25));
    assert_eq!(chart.title_format.text, style(1.25));
    assert_eq!(chart.legend_format.text, style(-0.25));
    let category = chart.axes.iter().find(|axis| axis.kind == AxisKind::Category).unwrap();
    let value = chart.axes.iter().find(|axis| axis.kind == AxisKind::Value).unwrap();
    assert_eq!(category.text, style(0.5));
    assert_eq!(category.title_format.text, style(0.75));
    assert_eq!(value.text, style(-0.5));
    assert_eq!(value.title_format.text, style(0.0));
    let labels = chart.series[0].labels.as_ref().unwrap();
    assert_eq!(labels.format.text, style(1.5));
    assert_eq!(labels.point(0).unwrap().format.text, style(0.0));
    assert_eq!(chart.series[0].vals()[0], Some(19.0));
}

#[test]
fn spacing_only_edits_do_not_reuse_the_old_chart_part() {
    let mut presentation = roundtrip(&fixture());
    chart_mut(&mut presentation).title_format.text.props.spacing = Some(-1.25);
    chart_mut(&mut presentation).series[0].labels.as_mut().unwrap().format.text.props.spacing = Some(0.0);
    let restored = roundtrip(&presentation);
    assert_eq!(chart(&restored).title_format.text.props.spacing, Some(-1.25));
    assert_eq!(chart(&restored).series[0].labels.as_ref().unwrap().format.text.props.spacing, Some(0.0));
}

#[test]
fn regenerated_axis_tracking_follows_axis_identity_for_bars_and_scatter() {
    for kind in [PlotKind::Bar, PlotKind::Scatter] {
        let mut presentation = fixture();
        let authored = chart_mut(&mut presentation);
        authored.set_plot(kind);
        for series in &mut authored.series {
            series.axes.clear();
        }
        let horizontal = kind == PlotKind::Bar;
        authored.axes[0].kind = if horizontal { AxisKind::Category } else { AxisKind::Value };
        authored.axes[0].position = if horizontal { AxisPos::Left } else { AxisPos::Bottom };
        authored.axes[1].position = if horizontal { AxisPos::Bottom } else { AxisPos::Left };
        // XML/model order must not make the value-axis typography become category/x text.
        authored.axes.swap(0, 1);
        let restored = roundtrip(&presentation);
        let restored = chart(&restored);
        let category = restored.axes.iter().find(|axis| axis.position == if horizontal { AxisPos::Left } else { AxisPos::Bottom }).unwrap();
        let value = restored.axes.iter().find(|axis| axis.id == category.cross_axis).unwrap();
        assert_eq!(category.text.props.spacing, Some(0.5), "{kind:?}");
        assert_eq!(category.title_format.text.props.spacing, Some(0.75), "{kind:?}");
        assert_eq!(value.text.props.spacing, Some(-0.5), "{kind:?}");
        assert_eq!(value.title_format.text.props.spacing, Some(0.0), "{kind:?}");
    }
}

#[test]
fn regenerated_axis_typography_follows_first_series_binding_before_secondary_axis_order() {
    for kind in [PlotKind::Column, PlotKind::Bar, PlotKind::Scatter] {
        let mut presentation = fixture();
        let authored = chart_mut(&mut presentation);
        authored.set_plot(kind);
        let horizontal = kind == PlotKind::Bar;
        authored.axes[0].kind = if kind == PlotKind::Scatter { AxisKind::Value } else { AxisKind::Category };
        authored.axes[0].position = if horizontal { AxisPos::Left } else { AxisPos::Bottom };
        authored.axes[1].position = if horizontal { AxisPos::Bottom } else { AxisPos::Left };
        let mut secondary_category = authored.axes[0].clone();
        secondary_category.id = 3;
        secondary_category.cross_axis = 4;
        secondary_category.position = if horizontal { AxisPos::Right } else { AxisPos::Top };
        secondary_category.text = style(3.0);
        secondary_category.title_format.text = style(3.5);
        secondary_category.text.props.font_size = Some(28.0);
        secondary_category.title_format.text.props.bold = Some(false);
        let mut secondary_value = authored.axes[1].clone();
        secondary_value.id = 4;
        secondary_value.cross_axis = 3;
        secondary_value.position = if horizontal { AxisPos::Top } else { AxisPos::Right };
        secondary_value.text = style(4.0);
        secondary_value.title_format.text = style(4.5);
        secondary_value.text.set_color(Some(Color::from(Rgba::rgb(20, 140, 60))));
        secondary_value.title_format.text.props.font_family = Some("DejaVu Sans".into());
        authored.axes.splice(0..0, [secondary_category, secondary_value]);
        // Bind the first series to the primary pair in reverse ID order; the secondary pair is serialized first.
        authored.series[0].axes = vec![2, 1];
        for series in authored.series.iter_mut().skip(1) {
            series.axes = vec![3, 4];
        }
        assert_eq!(authored.drawn_axes(), Some((1, 2)), "{kind:?}");
        assert!(authored.kept.xml.is_none());
        let restored = roundtrip(&presentation);
        let restored = chart(&restored);
        let (category_id, value_id) = restored.drawn_axes().unwrap();
        let category = restored.axis(category_id).unwrap();
        let value = restored.axis(value_id).unwrap();
        assert_eq!(category.text, style(0.5), "{kind:?}");
        assert_eq!(category.title_format.text, style(0.75), "{kind:?}");
        assert_eq!(value.text, style(-0.5), "{kind:?}");
        assert_eq!(value.title_format.text, style(0.0), "{kind:?}");
    }
}
