use super::*;
use kition_slide_model::chart::DataPoint;
use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideFile, Xfrm};

/// A pie or bar of pie with four points, the last two (6 of 20) in the second plot, drawn after `change`.
fn drawn(of: &str, change: impl FnOnce(&mut Series)) -> crate::Image {
    let mut chart = kition_slide_model::chart::sample(PlotKind::Pie);
    chart.of_pie = Some(of.into());
    chart.vary_colors = true;
    chart.categories = ["A", "B", "C", "D"].map(String::from).to_vec();
    let series = &mut chart.series[0];
    series.values = NumberData::Values([9.0, 5.0, 4.0, 2.0].map(Some).to_vec());
    series.labels = Some(DataLabels::default());
    change(series);
    let mut deck = SlideFile::default();
    std::sync::Arc::make_mut(&mut deck.slides[0]).shapes = vec![Shape {
        id: ShapeId(900),
        xfrm: Some(Xfrm::new(0.0, 0.0, 960.0, 540.0)),
        kind: ShapeKind::Chart(Box::new(chart)),
        ..Default::default()
    }];
    crate::render_slide(&deck, 0, &crate::RenderOpts { scale: 1.0, ..Default::default() })
}

fn point(index: usize, fill: Color) -> DataPoint {
    DataPoint { index, fill: Some(Fill::solid(fill)), ..Default::default() }
}

#[test]
fn the_combined_slice_is_the_point_after_the_last_one() {
    for of in ["pie", "bar"] {
        let plain = drawn(of, |_| {});
        // Without a colour of its own it has the fifth automatic one, which no other point has.
        let fifth = drawn(of, |s| s.points = vec![point(4, Color::theme(SchemeSlot::Accent5))]);
        assert!(plain.pixels == fifth.pixels, "{of}: the automatic colour of a fifth point");
        let red = |image: &crate::Image| image.pixels.as_chunks::<4>().0.iter().filter(|p| **p == [255, 0, 0, 255]).count();
        let own = drawn(of, |s| s.points = vec![point(4, Color::from(Rgba::rgb(255, 0, 0)))]);
        assert!(red(&plain) == 0 && red(&own) > 5_000, "{of}: its own colour: {} pixels", red(&own));
        // Its label is drawn on it, with a category name of its own.
        let labelled = |category: bool| {
            drawn(of, |s| {
                s.points = vec![point(4, Color::from(Rgba::rgb(255, 0, 0)))];
                s.labels = Some(DataLabels { value: !category, format: LabelFormat { category, ..Default::default() }, ..Default::default() });
            })
        };
        let (value, name) = (red(&labelled(false)), red(&labelled(true)));
        assert!(value < red(&own) && name < value, "{of}: the slice under no label, 6 and Other: {} {value} {name}", red(&own));
    }
}
