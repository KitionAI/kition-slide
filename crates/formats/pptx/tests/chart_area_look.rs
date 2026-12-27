//! A chart's fill, line and shadow are those of its chart area, one value in one place:
//! `drawing.format`, `shape.fill`, `shape.line`, `shape.effects` and the format painter write them
//! there, `drawing.describe` and `slide.inspect` read them there, a `.pptx` holds them in the chart
//! part's own `c:spPr`, and a chart whose look did not change keeps its part as it is.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Cursor, Read, Write};

use kition_slide_engine::{DocState, Session};
use kition_slide_model::{Fill, Shape, ShapeKind, SlideFile};
use serde_json::{Value, json};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A new deck with a column chart; its shape id.
fn deck() -> (Session, Value) {
    let mut s = Session::new();
    run(&mut s, "file.new", json!({}));
    let made = run(
        &mut s,
        "drawing.insert",
        json!({ "kind": "chart", "frame": { "x": 60, "y": 80, "width": 480, "height": 300 }, "chart": {
            "kind": "column", "title": "Sales", "categories": ["Q1", "Q2"], "series": [{ "name": "Plan", "values": [1, 2] }] } }),
    );
    let id = made["id"].clone();
    (s, id)
}

fn save(s: &Session) -> Vec<u8> {
    kition_slide_pptx::export(s.doc().unwrap().doc.as_ref()).unwrap()
}

fn open(bytes: &[u8]) -> Session {
    let mut s = Session::new();
    s.add_document(DocState::new(kition_slide_pptx::import(bytes).unwrap(), None, "Deck".into()));
    s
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

/// What `drawing.describe` reads of the deck's chart.
fn described(s: &mut Session) -> Value {
    let all = run(s, "drawing.describe", json!({}));
    all["objects"]
        .as_array()
        .and_then(|objects| objects.iter().find(|o| o["kind"] == "chart"))
        .cloned()
        .unwrap_or_else(|| panic!("no chart in {all}"))
}

fn chart_shape(doc: &SlideFile) -> &Shape {
    doc.slides[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Chart(_))).unwrap()
}

/// The chart space's own shape properties: what follows `</c:chart>` up to `</c:spPr>`.
fn area_xml(xml: &str) -> &str {
    let after = xml.split("</c:chart>").nth(1).unwrap();
    after.strip_prefix("<c:spPr>").and_then(|rest| rest.split("</c:spPr>").next()).unwrap_or("")
}

#[test]
fn a_charts_fill_line_and_shadow_are_saved_and_read_back() {
    let (mut s, id) = deck();
    run(
        &mut s,
        "drawing.format",
        json!({ "ids": [id], "fill": { "color": { "rgb": "#3366CC" } }, "stroke": { "color": { "rgb": "#112233" }, "width": 3, "dash": "dash" },
            "effects": { "shadow": { "color": { "rgb": "#000000", "alpha": 0.4 }, "blur": 6, "distance": 4, "angle": 45 } } }),
    );
    // One value in one place: the chart area holds it, the object itself holds nothing.
    let shape = chart_shape(&s.doc().unwrap().doc).clone();
    assert!(shape.fill.is_none() && shape.line.is_none() && shape.effects.is_none(), "{shape:?}");
    let ShapeKind::Chart(chart) = &shape.kind else { panic!("a chart") };
    assert!(matches!(chart.chart_area.fill, Some(Fill::Solid(_))) && chart.chart_area.stroke.width == Some(3.0), "{:?}", chart.chart_area);
    let before = described(&mut s);
    assert_eq!(before["fill"], json!({ "color": { "rgb": "#3366CC" } }), "{before}");

    let bytes = save(&s);
    let xml = chart_xml(&bytes);
    let area = area_xml(&xml);
    assert!(area.contains(r#"<a:solidFill><a:srgbClr val="3366CC"/></a:solidFill>"#), "{xml}");
    assert!(area.contains(r#"<a:ln w="38100">"#) && area.contains(r#"<a:prstDash val="dash"/>"#) && area.contains("<a:outerShdw"), "{area}");

    let mut again = open(&bytes);
    let after = described(&mut again);
    for member in ["fill", "stroke", "effects"] {
        assert_eq!(after[member], before[member], "{member}");
    }
    let listed = run(&mut again, "slide.inspect", json!({}));
    let chart = listed["shapes"].as_array().and_then(|shapes| shapes.iter().find(|x| x["kind"] == "chart")).cloned();
    assert_eq!(chart.unwrap_or_else(|| panic!("no chart in {listed}"))["fill"], json!({ "color": { "rgb": "#3366CC" } }));
}

#[test]
fn a_changed_look_reaches_the_kept_chart_part_and_an_unchanged_one_leaves_it() {
    // A part from another program: what the model does not hold (a language, a glow, a border's
    // alignment) beside a fill, a border and a shadow.
    let (s, _) = deck();
    let bytes = save(&s);
    let own = chart_xml(&bytes);
    assert!(area_xml(&own).is_empty(), "{own}");
    let kept = own.replace("<c:date1904", r#"<c:lang val="de-DE"/><c:date1904"#).replace(
        "</c:chart>",
        "</c:chart><c:spPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill>\
         <a:ln w=\"9525\" algn=\"ctr\"><a:solidFill><a:srgbClr val=\"808080\"/></a:solidFill><a:custDash><a:ds d=\"100000\" sp=\"200000\"/></a:custDash></a:ln>\
         <a:effectLst><a:glow rad=\"63500\"><a:srgbClr val=\"FF0000\"/></a:glow>\
         <a:outerShdw blurRad=\"50800\" dist=\"38100\" dir=\"2700000\" algn=\"tl\" rotWithShape=\"0\"><a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst></c:spPr>",
    );
    let bytes = with_chart_xml(&bytes, &kept);

    // Opened and saved, nothing of the part changes.
    let mut s = open(&bytes);
    let unchanged = chart_xml(&save(&s));
    assert_eq!(area_xml(&unchanged), area_xml(&kept));
    assert!(unchanged.contains(r#"<c:lang val="de-DE"/>"#), "{unchanged}");

    // A new fill and a wider border: the rest of the border, the shadow and the glow stay.
    let id = described(&mut s)["id"].clone();
    run(&mut s, "drawing.format", json!({ "ids": [id], "fill": { "color": { "rgb": "#3366CC" } }, "stroke": { "width": 2 } }));
    let xml = chart_xml(&save(&s));
    let area = area_xml(&xml);
    assert!(area.contains(r#"<a:solidFill><a:srgbClr val="3366CC"/></a:solidFill>"#) && !area.contains("FFFFFF"), "{area}");
    assert!(area.contains(r#"w="25400""#) && area.contains(r#"algn="ctr""#) && area.contains(r#"sp="200000""#) && area.contains("808080"), "{area}");
    assert!(area.contains("<a:glow") && area.contains("<a:outerShdw"), "{area}");
    assert!(xml.contains(r#"<c:lang val="de-DE"/>"#), "{xml}");

    // The shadow taken away: the glow stays, the fill given before too.
    run(&mut s, "shape.effects", json!({ "id": id, "shadow": "none" }));
    let xml = chart_xml(&save(&s));
    let area = area_xml(&xml);
    assert!(area.contains("<a:glow") && !area.contains("outerShdw") && area.contains("3366CC"), "{area}");

    // The look and the title changed together: both are in the kept part.
    run(&mut s, "drawing.chart", json!({ "ids": [id], "title": "Results" }));
    let xml = chart_xml(&save(&s));
    assert!(xml.contains("Results") && xml.contains(r#"<c:lang val="de-DE"/>"#) && area_xml(&xml).contains("3366CC"), "{xml}");

    // Back to no fill of its own.
    run(&mut s, "shape.fill", json!({ "id": id, "reset": true }));
    let xml = chart_xml(&save(&s));
    let area = area_xml(&xml);
    assert!(!area.contains("3366CC") && area.contains("<a:ln"), "{area}");
    assert!(described(&mut open(&save(&s)))["fill"].is_null());
}

#[test]
fn a_picture_fill_of_a_chart_is_saved_with_its_picture() {
    let png = |rgb: [u8; 3]| {
        let mut out = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(4, 4, image::Rgb(rgb)).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let pictures = |bytes: &[u8]| {
        let z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        z.file_names().filter(|name| name.starts_with("ppt/media/")).count()
    };
    let shown = |s: &Session| {
        let doc = &s.doc().unwrap().doc;
        let Some(Fill::Picture(picture)) = chart_shape(doc).own_fill().cloned() else { panic!("a picture fill") };
        doc.media(kition_slide_model::style::picture_media(&picture)).unwrap().data.to_vec()
    };
    let (mut s, id) = deck();
    let (red, blue) = (png([255, 0, 0]), png([0, 0, 255]));
    run(&mut s, "shape.fill", json!({ "id": id, "picture": kition_slide_engine::cmd::base64_encode(&red) }));
    let first = save(&s);
    let mut s = open(&first);
    assert_eq!(shown(&s), red);
    // Another picture in the part kept from the file: the first one is not saved any more.
    let id = described(&mut s)["id"].clone();
    run(&mut s, "shape.fill", json!({ "id": id, "picture": kition_slide_engine::cmd::base64_encode(&blue) }));
    let second = save(&s);
    assert_eq!(shown(&open(&second)), blue);
    assert_eq!((pictures(&first), pictures(&second)), (1, 1));
    // Saved again unchanged, the part is the same.
    assert_eq!(chart_xml(&save(&open(&second))), chart_xml(&second));
}

#[test]
fn the_format_painter_carries_a_look_to_a_chart_and_from_one() {
    let (mut s, chart) = deck();
    // A shape drawn in the theme's style has no fill of its own: the chart takes the one it shows.
    let styled = run(&mut s, "shape.insert", json!({ "preset": "rect", "frame": { "x": 600, "y": 80, "width": 80, "height": 60 } }))["id"].clone();
    run(&mut s, "format.painter", json!({ "id": styled }));
    run(&mut s, "format.painterApply", json!({ "ids": [chart] }));
    let doc = s.doc().unwrap().doc.clone();
    let painted = chart_shape(&doc).own_fill().cloned();
    assert!(matches!(painted, Some(Fill::Solid(_))), "{painted:?}");
    assert!(chart_shape(&doc).style.is_none(), "a chart has no style");

    // A chart's own look goes to a shape.
    run(&mut s, "shape.fill", json!({ "id": chart, "color": { "rgb": "#00AA55" } }));
    run(&mut s, "shape.line", json!({ "id": chart, "color": { "rgb": "#AA0055" }, "width": 2 }));
    run(&mut s, "format.painter", json!({ "id": chart }));
    run(&mut s, "format.painterApply", json!({ "ids": [styled] }));
    let all = run(&mut s, "drawing.describe", json!({}));
    let shape = all["objects"].as_array().unwrap().iter().find(|o| o["frame"]["x"] == json!(600.0)).unwrap().clone();
    assert_eq!(shape["fill"], json!({ "color": { "rgb": "#00AA55" } }), "{shape}");
    assert_eq!((shape["stroke"]["color"].clone(), shape["stroke"]["width"].clone()), (json!({ "rgb": "#AA0055" }), json!(2.0)), "{shape}");
}

#[test]
fn what_a_chart_has_no_place_for_is_refused() {
    let (mut s, id) = deck();
    let before = s.doc().unwrap().doc.clone();
    for (command, params) in [
        ("shape.fill", json!({ "id": id, "group": true })),
        ("shape.fill", json!({ "id": id, "background": true })),
        ("shape.effects", json!({ "id": id, "glow": 6 })),
        ("shape.effects", json!({ "id": id, "shadow": "inner" })),
        ("shape.effects", json!({ "id": id, "softEdges": 4 })),
        ("shape.effects", json!({ "id": id, "reflection": "half" })),
        ("shape.effects", json!({ "id": id, "bevel": "circle" })),
        ("shape.quickStyle", json!({ "id": id, "index": 2 })),
        ("drawing.format", json!({ "ids": [id], "effects": { "glow": { "color": { "rgb": "#5645D4" }, "size": 6 } } })),
    ] {
        let refused = s.execute(command, &params).err().unwrap_or_else(|| panic!("{command} {params} went through"));
        assert!(refused.to_string().contains("chart"), "{command}: {refused}");
    }
    assert_eq!(*chart_shape(&s.doc().unwrap().doc), *chart_shape(&before));
}
