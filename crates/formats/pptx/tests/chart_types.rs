//! A chart part has no elements for a waterfall, a funnel and the other types that are written as
//! columns, bars, lines, areas or a ring, and none for a colour palette by its name. Both are said
//! in Kition's extension of the part, so that a chart opened again is the one that was saved.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use kition_slide_engine::Session;
use kition_slide_engine::cmd::base64_encode;
use kition_slide_model::chart::{Chart, ChartExt, PlotKind};
use kition_slide_model::{ShapeKind, SlideFile};
use serde_json::{Value, json};

const PART: &str = "ppt/charts/chart1.xml";

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A presentation with the chart `chart` (as `chart.insert` takes it), and the chart's id.
fn deck(chart: Value) -> (Session, Value) {
    let mut s = Session::new();
    run(&mut s, "file.new", json!({}));
    let id = run(&mut s, "chart.insert", chart)["id"].clone();
    (s, id)
}

fn saved(s: &Session) -> Vec<u8> {
    kition_slide_pptx::export(&s.doc().unwrap().doc).expect("export")
}

/// The chart of the first slide.
fn chart(file: &SlideFile) -> Chart {
    let mut charts = file.slides[0].shapes.iter().filter_map(|shape| match &shape.kind {
        ShapeKind::Chart(chart) => Some((**chart).clone()),
        _ => None,
    });
    charts.next().expect("a chart")
}

/// `bytes` opened, with the chart selected.
fn opened(bytes: &[u8]) -> Session {
    let mut s = Session::new();
    run(&mut s, "file.openBytes", json!({ "name": "Deck.pptx", "data": base64_encode(bytes) }));
    let shapes = s.doc().unwrap().doc.slides[0].shapes.clone();
    let id = shapes.iter().find(|shape| matches!(shape.kind, ShapeKind::Chart(_))).expect("a chart").id.0;
    run(&mut s, "edit.select", json!({ "ids": [id] }));
    s
}

#[test]
fn every_type_of_chart_and_its_palette_are_there_in_a_pptx_opened_again() {
    for kind in PlotKind::ALL {
        let (mut s, id) = deck(json!({ "kind": kind.word() }));
        let bytes = saved(&s);
        let again = kition_slide_pptx::import(&bytes).expect("import");
        assert_eq!((chart(&again).plot(), chart(&again).palette), (kind, None), "{}", kind.word());
        run(&mut s, "chart.options", json!({ "id": id, "palette": "monochrome2" }));
        let bytes = saved(&s);
        let again = kition_slide_pptx::import(&bytes).expect("import");
        assert_eq!((chart(&again).plot(), chart(&again).palette.as_deref()), (kind, Some("monochrome2")), "{}", kind.word());
        let part = common::text(&bytes, PART);
        assert_eq!(common::text(&kition_slide_pptx::export(&again).expect("export"), PART), part, "{}: the part saved again", kind.word());
    }
}

#[test]
fn a_waterfall_opened_from_a_pptx_is_edited_as_one() {
    let series = |values: [f64; 4]| json!([{ "name": "Cash", "values": values, "totals": [0, 3] }]);
    let (s, _) = deck(json!({ "kind": "waterfall", "categories": ["Start", "In", "Out", "End"], "series": series([10.0, 5.0, -3.0, 12.0]) }));
    let bytes = saved(&s);
    let part = common::text(&bytes, PART);
    assert!(part.contains("<c:barDir val=\"col\"/>") && part.contains("</c:extLst></c:chartSpace>"), "columns for other programs: {part}");
    let read = chart(&kition_slide_pptx::import(&bytes).expect("import"));
    assert_eq!((read.plot(), read.series[0].totals.as_slice()), (PlotKind::Waterfall, [0, 3].as_slice()));

    // Its numbers change: it stays a waterfall.
    let mut s = opened(&bytes);
    run(&mut s, "chart.data", json!({ "series": [{ "name": "Cash", "values": [10, 6, -2, 14] }] }));
    let read = chart(&kition_slide_pptx::import(&saved(&s)).expect("import"));
    assert_eq!((read.plot(), read.series[0].totals.as_slice()), (PlotKind::Waterfall, [0, 3].as_slice()));
    assert_eq!(serde_json::to_value(&read.series[0].values).unwrap(), json!([10.0, 6.0, -2.0, 14.0]));

    // Another type picked is the one it has, and the part says no other.
    for (kind, plot) in [("column", PlotKind::Column), ("pie", PlotKind::Pie), ("funnel", PlotKind::Funnel)] {
        let mut s = opened(&bytes);
        run(&mut s, "chart.type", json!({ "kind": kind }));
        let bytes = saved(&s);
        assert_eq!(chart(&kition_slide_pptx::import(&bytes).expect("import")).plot(), plot);
        assert!(!common::text(&bytes, PART).contains("waterfall"), "{kind}");
    }
}

/// Another program that keeps the extension and makes the chart one of another type has the word.
#[test]
fn a_chart_another_program_gave_another_type_has_that_type() {
    let (s, _) = deck(json!({ "kind": "waterfall" }));
    let bars = common::repack(&saved(&s), |parts| {
        let part = &mut parts.iter_mut().find(|(name, _)| name == PART).expect("the chart's part").1;
        *part = String::from_utf8(part.clone()).unwrap().replace("<c:barDir val=\"col\"/>", "<c:barDir val=\"bar\"/>").into_bytes();
    });
    assert_eq!(chart(&kition_slide_pptx::import(&bars).expect("import")).plot(), PlotKind::Bar);
}

#[test]
fn a_chart_its_part_says_all_of_is_written_without_an_extension() {
    for kind in ["column", "stackedBar", "lineMarkers", "pie", "combo"] {
        let (s, _) = deck(json!({ "kind": kind }));
        let part = common::text(&saved(&s), PART);
        assert!(!part.contains("kition.ai"), "{kind}: {part}");
    }
}
