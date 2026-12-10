//! A line series' colour is drawn on its line: `drawing.insert` of a line chart with a series
//! `color` saves that colour inside the series' line (`c:spPr/a:ln/a:solidFill`, keeping its
//! width) and on its markers (fill and outline), with no shape fill beside a bare line, so every
//! reader draws the line in it; opening the file again, `drawing.describe` reads the same `color`
//! and `lineWidth`. A column series keeps its colour as its fill; a line colour from another
//! producer reads as the series' `color`; a line with a colour of its own besides a shape fill
//! keeps both.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Cursor, Read, Write};

use kition_slide_engine::{DocState, Session};
use kition_slide_model::ShapeKind;
use kition_slide_model::chart::Chart;
use kition_slide_model::style::Fill;
use serde_json::{Value, json};

const TEAL: &str = "007B72";

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A new deck with the chart `chart` inserted, saved as .pptx.
fn saved(chart: Value) -> Vec<u8> {
    let mut s = Session::new();
    run(&mut s, "file.new", json!({}));
    run(&mut s, "drawing.insert", json!({ "kind": "chart", "frame": { "x": 60, "y": 80, "width": 480, "height": 300 }, "chart": chart }));
    kition_slide_pptx::export(s.doc().unwrap().doc.as_ref()).unwrap()
}

fn chart_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    z.by_name("ppt/charts/chart1.xml").unwrap().read_to_string(&mut text).unwrap();
    text
}

/// `bytes` with its chart part replaced by `xml`.
fn with_chart_xml(bytes: &[u8], xml: &str) -> Vec<u8> {
    let mut input = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..input.len() {
        let mut part = input.by_index(i).unwrap();
        let name = part.name().to_owned();
        let mut data = Vec::new();
        part.read_to_end(&mut data).unwrap();
        output.start_file(&name, zip::write::SimpleFileOptions::default()).unwrap();
        output.write_all(if name == "ppt/charts/chart1.xml" { xml.as_bytes() } else { &data }).unwrap();
    }
    output.finish().unwrap().into_inner()
}

/// The `c:ser` elements of a chart part, as text.
fn series_xml(xml: &str) -> Vec<&str> {
    xml.split("<c:ser>").skip(1).map(|s| s.split("</c:ser>").next().unwrap()).collect()
}

/// What `drawing.describe` reads of the first chart of the opened file `bytes`.
fn described(bytes: &[u8]) -> Value {
    let doc = kition_slide_pptx::import(bytes).unwrap();
    let mut s = Session::new();
    s.add_document(DocState::new(doc, None, "Deck".into()));
    let all = run(&mut s, "drawing.describe", json!({}));
    let chart = all["objects"].as_array().and_then(|objects| objects.iter().find(|o| o["kind"] == "chart")).map(|o| o["chart"].clone());
    chart.unwrap_or_else(|| panic!("no chart in {all}"))
}

fn first_chart(bytes: &[u8]) -> Chart {
    let doc = kition_slide_pptx::import(bytes).unwrap();
    doc.slides[0]
        .shapes
        .iter()
        .find_map(|s| match &s.kind {
            ShapeKind::Chart(c) => Some(c.as_ref().clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_line_series_colour_is_saved_on_its_line_and_markers_and_reads_back() {
    let bytes = saved(json!({ "kind": "line", "categories": ["Q1", "Q2", "Q3"], "series": [
        { "name": "Plan", "values": [1, 2, 3] },
        { "name": "Actual", "values": [2, 3, 5], "color": { "rgb": "#007B72" }, "lineWidth": 4, "marker": "circle" } ] }));
    let xml = chart_xml(&bytes);
    let sers = series_xml(&xml);
    assert_eq!(sers.len(), 2, "{xml}");
    let ser = sers[1];
    // The line holds its width and its colour; no shape fill carries the colour.
    assert!(ser.contains(&format!(r#"<c:spPr><a:ln w="50800"><a:solidFill><a:srgbClr val="{TEAL}"/></a:solidFill></a:ln></c:spPr>"#)), "{ser}");
    let own = ser.split("<c:marker>").next().unwrap();
    assert!(!own.contains("<c:spPr><a:solidFill>"), "{ser}");
    // The markers are the line's colour, filled and outlined.
    let marker = ser.split("<c:marker>").nth(1).and_then(|m| m.split("</c:marker>").next()).expect("a marker");
    assert!(marker.contains(r#"<c:symbol val="circle"/>"#), "{marker}");
    assert!(
        marker.contains(&format!(r#"<c:spPr><a:solidFill><a:srgbClr val="{TEAL}"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="{TEAL}"/></a:solidFill></a:ln></c:spPr>"#)),
        "{marker}"
    );
    // A series without a colour of its own is written as before: no colour on its line.
    assert!(!sers[0].contains("solidFill"), "{}", sers[0]);

    // Opened again, describe reads the colour and width that were given.
    let chart = described(&bytes);
    let actual = &chart["series"][1];
    assert_eq!(
        (actual["color"].clone(), actual["lineWidth"].clone(), actual["marker"].clone()),
        (json!({"rgb": "#007B72"}), json!(4.0), json!("circle")),
        "{chart}"
    );
    assert!(chart["series"][0].get("color").is_none(), "{chart}");
    // The stored colour is the series' fill again, its line and markers without a colour of their own.
    let stored = first_chart(&bytes);
    let s = &stored.series[1];
    assert!(matches!(s.fill, Some(Fill::Solid(_))) && s.stroke.fill.is_none() && s.marker_fill.is_none() && s.marker_stroke.is_none(), "{s:?}");
    // Saved again, the part is the same.
    let again = kition_slide_pptx::export(&kition_slide_pptx::import(&bytes).unwrap()).unwrap();
    assert_eq!(series_xml(&chart_xml(&again)), sers);
}

#[test]
fn a_colour_given_by_drawing_chart_and_a_point_colour_go_on_the_line_and_markers() {
    let mut s = Session::new();
    run(&mut s, "file.new", json!({}));
    let id = run(
        &mut s,
        "drawing.insert",
        json!({ "kind": "chart", "chart": { "kind": "lineMarkers", "categories": ["A", "B", "C"],
        "series": [{ "name": "S", "values": [1, 3, 2] }] } }),
    )["id"]
        .clone();
    run(
        &mut s,
        "drawing.chart",
        json!({ "ids": [id], "series": [{ "name": "S", "values": [1, 3, 2], "color": { "rgb": "#007B72" }, "points": [{ "index": 1, "fill": { "color": { "rgb": "#C00000" } } }] }] }),
    );
    let bytes = kition_slide_pptx::export(s.doc().unwrap().doc.as_ref()).unwrap();
    let xml = chart_xml(&bytes);
    let ser = series_xml(&xml)[0];
    assert!(ser.contains(&format!(r#"<a:ln w="28575"><a:solidFill><a:srgbClr val="{TEAL}"/></a:solidFill></a:ln>"#)), "{ser}");
    assert!(!ser.split("<c:marker>").next().unwrap().contains("<c:spPr><a:solidFill>"), "{ser}");
    let point = ser.split("<c:dPt>").nth(1).and_then(|p| p.split("</c:dPt>").next()).expect("a point");
    assert!(point.contains(r#"<c:idx val="1"/>"#), "{point}");
    assert!(
        point.contains(r#"<c:marker><c:spPr><a:solidFill><a:srgbClr val="C00000"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln></c:spPr></c:marker>"#),
        "{point}"
    );
    let chart = described(&bytes);
    assert_eq!(chart["series"][0]["color"], json!({"rgb": "#007B72"}), "{chart}");
    assert_eq!(chart["series"][0]["points"], json!([{ "index": 1, "fill": { "color": { "rgb": "#C00000" } } }]), "{chart}");
}

#[test]
fn a_column_series_colour_stays_its_fill() {
    let bytes =
        saved(json!({ "kind": "column", "categories": ["Q1", "Q2"], "series": [{ "name": "S", "values": [1, 2], "color": { "rgb": "#007B72" } }] }));
    let xml = chart_xml(&bytes);
    let ser = series_xml(&xml)[0];
    assert!(ser.contains(&format!(r#"<c:spPr><a:solidFill><a:srgbClr val="{TEAL}"/></a:solidFill></c:spPr>"#)), "{ser}");
    assert!(!ser.contains("<a:ln") && !ser.contains("<c:marker>"), "{ser}");
    assert_eq!(described(&bytes)["series"][0]["color"], json!({"rgb": "#007B72"}));
}

#[test]
fn a_line_colour_from_another_producer_reads_as_the_series_colour() {
    let bytes = saved(json!({ "kind": "line", "categories": ["Q1", "Q2"], "series": [{ "name": "S", "values": [1, 2] }] }));
    let part = |sppr: &str| {
        format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
            <c:chart><c:plotArea><c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>
            <c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>S</c:v></c:tx>{sppr}<c:marker><c:symbol val="none"/></c:marker>
            <c:cat><c:strLit><c:ptCount val="2"/><c:pt idx="0"><c:v>Q1</c:v></c:pt><c:pt idx="1"><c:v>Q2</c:v></c:pt></c:strLit></c:cat>
            <c:val><c:numLit><c:ptCount val="2"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt></c:numLit></c:val></c:ser>
            <c:marker val="1"/><c:axId val="1"/><c:axId val="2"/></c:lineChart>
            <c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx>
            <c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>
            </c:plotArea></c:chart></c:chartSpace>"#
        )
    };
    // Its line's colour, with the line's width, cap and join.
    let other = with_chart_xml(
        &bytes,
        &part(r#"<c:spPr><a:ln w="28575" cap="rnd"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:round/></a:ln></c:spPr>"#),
    );
    let chart = described(&other);
    assert_eq!((chart["series"][0]["color"].clone(), chart["series"][0]["lineWidth"].clone()), (json!({"theme": "accent2"}), json!(2.25)), "{chart}");
    // A shape fill and a line colour of its own: the line's colour is what is drawn and read, and
    // both are saved as they were.
    let both = with_chart_xml(
        &bytes,
        &part(
            r#"<c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:ln w="28575"><a:solidFill><a:srgbClr val="00B050"/></a:solidFill></a:ln></c:spPr>"#,
        ),
    );
    let chart = described(&both);
    assert_eq!(chart["series"][0]["color"], json!({"rgb": "#00B050"}), "{chart}");
    let mut doc = kition_slide_pptx::import(&both).unwrap();
    // Edited (a value), the chart is written from the model: both colours stay.
    if let ShapeKind::Chart(c) =
        &mut std::sync::Arc::make_mut(&mut doc.slides[0]).shapes.iter_mut().find(|s| matches!(s.kind, ShapeKind::Chart(_))).unwrap().kind
    {
        c.kept = Default::default();
    }
    let ser = series_xml(&chart_xml(&kition_slide_pptx::export(&doc).unwrap()))[0].to_string();
    assert!(
        ser.contains(r#"<c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:ln w="28575"><a:solidFill><a:srgbClr val="00B050"/></a:solidFill></a:ln></c:spPr>"#),
        "{ser}"
    );
}
