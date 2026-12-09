//! A 100% stacked area chart and a series with three sets of error bars read into the stored
//! chart's members (`percentStacked`, `errorBars` and `moreErrorBars`), draw from them without the
//! kept chart part, and come back the same from a saved file.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use kition_slide_engine::render::{Image, RenderOpts, render_slide};
use kition_slide_model::chart::{BarType, Chart, ChartExt, ChartKind, Grouping, PlotKind, SeriesExt};
use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideFile, Xfrm};

/// Three sets along the values, in the part's order. Each one shows on the 100% plot: a
/// standard-deviation set would not, since its bar is centred on the mean of every series' source
/// values (about 3.5 here) and reaches one deviation of them (about 1), all above the 0–100% axis,
/// so it is clipped away (the renderer keeps source-value statistics for every mode but standard
/// error on a 100% stack, `percent_error_tests::ordinary_stacks_non_stacked_and_other_error_modes_keep_source_statistics`).
const ERROR_BARS: &str = r#"<c:errBars><c:errDir val="y"/><c:errBarType val="both"/><c:errValType val="fixedVal"/><c:val val="0.05"/></c:errBars><c:errBars><c:errDir val="y"/><c:errBarType val="plus"/><c:errValType val="percentage"/><c:val val="20"/></c:errBars><c:errBars><c:errDir val="y"/><c:errBarType val="minus"/><c:errValType val="fixedVal"/><c:val val="0.3"/></c:errBars>"#;

fn chart(p: &SlideFile) -> &Chart {
    let ShapeKind::Chart(c) = &p.slides[0].shapes[0].kind else { panic!("chart missing") };
    c
}

fn chart_mut(p: &mut SlideFile) -> &mut Chart {
    let ShapeKind::Chart(c) = &mut Arc::make_mut(&mut p.slides[0]).shapes[0].kind else { panic!("chart missing") };
    c
}

/// A file whose chart part is a 100% stacked area chart, its first series with three sets of
/// error bars.
fn percent_area() -> SlideFile {
    let mut p = SlideFile::default();
    Arc::make_mut(&mut p.slides[0]).shapes = vec![Shape {
        id: ShapeId(910),
        xfrm: Some(Xfrm::new(0.0, 0.0, 400.0, 300.0)),
        kind: ShapeKind::Chart(Box::new(kition_slide_model::chart::sample(PlotKind::StackedArea))),
        ..Default::default()
    }];
    let bytes = kition_slide_pptx::export(&p).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if entry.name() == "ppt/charts/chart1.xml" {
            let mut text = String::from_utf8(data).unwrap();
            assert!(text.contains(r#"<c:grouping val="stacked"/>"#), "{text}");
            text = text.replace(r#"<c:grouping val="stacked"/>"#, r#"<c:grouping val="percentStacked"/>"#);
            // errBars precede the series' categories and values in CT_AreaSer.
            let series = text.find("<c:ser>").unwrap();
            let at = series + text[series..].find("<c:cat>").unwrap();
            text.insert_str(at, ERROR_BARS);
            data = text.into_bytes();
        }
        writer.start_file(entry.name(), zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(&data).unwrap();
    }
    kition_slide_pptx::import(&writer.finish().unwrap().into_inner()).unwrap()
}

/// The error bars of the first series: (kind, value, bar type) of the first set and the further ones.
fn sets(c: &Chart) -> Vec<(String, Option<f64>, BarType)> {
    let s = &c.series[0];
    s.error_bars.iter().chain(&s.more_error_bars).map(|e| (e.kind.clone(), e.value, e.bar_type)).collect()
}

fn expected_sets() -> Vec<(String, Option<f64>, BarType)> {
    vec![
        ("fixedValue".into(), Some(0.05), BarType::Both),
        ("percentage".into(), Some(0.2), BarType::Plus),
        ("fixedValue".into(), Some(0.3), BarType::Minus),
    ]
}

fn check(c: &Chart) {
    assert_eq!(c.kind, ChartKind::Area);
    assert_eq!(c.grouping, Grouping::PercentStacked, "the 100% grouping is the stored member");
    assert!(c.percent(c.main_plot()));
    assert_eq!(sets(c), expected_sets());
    assert!(c.series[0].x_error_bars.is_none() && c.series[0].more_x_error_bars.is_empty());
    assert_eq!(c.series[0].all_error_bars().count(), 3);
    assert!(c.series[1..].iter().all(|s| s.all_error_bars().next().is_none()));
}

fn render(p: &SlideFile) -> Image {
    render_slide(p, 0, &RenderOpts { scale: 1.0, ..Default::default() })
}

#[test]
fn a_percent_stacked_area_and_every_error_bar_set_read_into_the_stored_chart() {
    let p = percent_area();
    check(chart(&p));
    // The stored JSON names them.
    let json = serde_json::to_value(chart(&p)).unwrap();
    assert_eq!(json["grouping"], serde_json::json!("percentStacked"));
    assert_eq!(json["series"][0]["errorBars"], serde_json::json!({ "kind": "fixedValue", "value": 0.05 }));
    assert_eq!(
        json["series"][0]["moreErrorBars"],
        serde_json::json!([{ "kind": "percentage", "value": 0.2, "direction": "plus" }, { "kind": "fixedValue", "value": 0.3, "direction": "minus" }])
    );
}

#[test]
fn a_percent_stacked_area_draws_from_the_stored_member_without_the_kept_part() {
    let mut p = percent_area();
    chart_mut(&mut p).kept.xml = None;
    for s in &mut chart_mut(&mut p).series {
        s.error_bars = None;
        s.more_error_bars.clear();
    }
    // Stacked to 100%, the same shares draw the same whatever their scale.
    let mut doubled = p.clone();
    for s in &mut chart_mut(&mut doubled).series {
        for v in s.vals_mut().iter_mut().flatten() {
            *v *= 2.0;
        }
    }
    assert_eq!(render(&p).pixels, render(&doubled).pixels, "a 100% stack draws shares");
    // Stacking the values themselves, the scale shows.
    for q in [&mut p, &mut doubled] {
        chart_mut(q).grouping = Grouping::Stacked;
    }
    assert_ne!(render(&p).pixels, render(&doubled).pixels, "a stack of values draws the values");
}

#[test]
fn every_error_bar_set_is_drawn() {
    let mut p = percent_area();
    chart_mut(&mut p).kept.xml = None;
    let all = render(&p);
    let mut fewer = p.clone();
    chart_mut(&mut fewer).series[0].more_error_bars.pop();
    assert_ne!(all.pixels, render(&fewer).pixels, "the third set is drawn");
    chart_mut(&mut fewer).series[0].more_error_bars.clear();
    let first_only = render(&fewer);
    assert_ne!(all.pixels, first_only.pixels, "the further sets are drawn");
    chart_mut(&mut fewer).series[0].error_bars = None;
    assert_ne!(first_only.pixels, render(&fewer).pixels, "the first set is drawn");
}

#[test]
fn a_percent_stacked_area_with_three_error_bar_sets_round_trips() {
    // Unchanged: the kept part is written back.
    let p = percent_area();
    let back = kition_slide_pptx::import(&kition_slide_pptx::export(&p).unwrap()).unwrap();
    check(chart(&back));
    // Edited: the kept part is patched to the new values, and keeps every set.
    let mut edited = back.clone();
    chart_mut(&mut edited).series[1].vals_mut()[0] = Some(9.0);
    let again = kition_slide_pptx::import(&kition_slide_pptx::export(&edited).unwrap()).unwrap();
    check(chart(&again));
    assert_eq!(chart(&again).series[1].vals()[0], Some(9.0));
    // Written from the stored chart (no kept part): the plot is stacked to 100%.
    let mut fresh = back;
    chart_mut(&mut fresh).kept.xml = None;
    let written = kition_slide_pptx::import(&kition_slide_pptx::export(&fresh).unwrap()).unwrap();
    assert_eq!(chart(&written).grouping, Grouping::PercentStacked);
    assert_eq!(chart(&written).kind, ChartKind::Area);
}
