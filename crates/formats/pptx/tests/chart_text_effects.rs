//! Authored chart-label effects survive regeneration and effect-only edits.

use std::sync::Arc;

use kition_slide_color::Rgba;
use kition_slide_model::chart::{Chart, ChartText, DataLabels, LabelFormat, LabelsExt, PlotKind, PointLabels, SeriesExt, sample, text_effects};
use kition_slide_model::style::{Color, Glow, Shadow};
use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideFile};

fn chart(p: &SlideFile) -> &Chart {
    let ShapeKind::Chart(c) = &p.slides[0].shapes[0].kind else { panic!("chart missing") };
    c
}

fn shadow() -> Shadow {
    let color = Color::from(Rgba::BLACK).with_alpha(0.4);
    Shadow {
        color,
        blur: 4.0,
        distance: 3.0,
        angle: 45.0,
        sx: 1.0,
        sy: 1.0,
        kx: 0.0,
        ky: 0.0,
        align: Some(kition_slide_model::style::RectAlign::TopLeft),
        rotate_with_shape: false,
    }
}

#[test]
fn regenerated_labels_keep_shadow_glow_and_explicit_empty_lists() {
    let glow = Glow { color: Color::from(Rgba::BLACK), size: 2.0 };
    let with = |shadow: Option<Shadow>, glow: Option<Glow>| {
        let mut t = ChartText::default();
        t.props.effects = text_effects(shadow, glow, true);
        t
    };
    let text = with(Some(shadow()), Some(glow.clone()));
    let empty = with(None, None);
    let glow_only = with(None, Some(glow));
    let point = |text: ChartText| DataLabels { value: true, format: LabelFormat { text, ..Default::default() }, ..Default::default() };
    let mut c = sample(PlotKind::Column);
    c.series[0].labels = Some(DataLabels {
        value: true,
        format: LabelFormat {
            text: text.clone(),
            points: vec![PointLabels { index: 0, labels: point(empty.clone()) }, PointLabels { index: 1, labels: point(glow_only.clone()) }],
            ..Default::default()
        },
        ..Default::default()
    });
    let mut p = SlideFile::default();
    Arc::make_mut(&mut p.slides[0]).shapes = vec![Shape { id: ShapeId(900), kind: ShapeKind::Chart(Box::new(c)), ..Default::default() }];
    let mut p = kition_slide_pptx::import(&kition_slide_pptx::export(&p).unwrap()).unwrap();
    let ShapeKind::Chart(c) = &mut Arc::make_mut(&mut p.slides[0]).shapes[0].kind else { unreachable!() };
    assert!(c.kept.xml.is_some());
    c.series[0].vals_mut()[0] = Some(19.0);
    c.kept.xml = None;
    let restored = kition_slide_pptx::import(&kition_slide_pptx::export(&p).unwrap()).unwrap();
    let labels = chart(&restored).series[0].labels.as_ref().unwrap();
    assert_eq!(labels.format.text, text);
    assert_eq!(labels.point(0).unwrap().format.text, empty);
    assert_eq!(labels.point(1).unwrap().format.text, glow_only);
    assert_eq!(chart(&restored).series[0].vals()[0], Some(19.0));

    // Editing only an effect must also invalidate the kept chart comparison.
    let mut edited = restored;
    let ShapeKind::Chart(c) = &mut Arc::make_mut(&mut edited.slides[0]).shapes[0].kind else { unreachable!() };
    assert!(c.kept.xml.is_some());
    let label_text = &mut c.series[0].labels.as_mut().unwrap().format.text;
    label_text.props.effects.as_mut().unwrap().shadow.as_mut().unwrap().distance = 7.0;
    let edited = kition_slide_pptx::import(&kition_slide_pptx::export(&edited).unwrap()).unwrap();
    let labels = chart(&edited).series[0].labels.as_ref().unwrap();
    assert_eq!(labels.format.text.props.effects.as_ref().unwrap().shadow.as_ref().unwrap().distance, 7.0);
    assert_eq!(labels.point(0).unwrap().format.text, empty);
}
