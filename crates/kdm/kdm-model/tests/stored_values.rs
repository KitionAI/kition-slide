//! What a `.kslide`'s `content.json` holds of a slide's values (plan 2026-12-05-office-shared-types,
//! step 2): colours, fills, lines, effects, geometry, styles, themes and asset references are
//! kition-office-core's stored types and kition-kdm's asset reference, written as their pages
//! say; the kit's own values follow `KitModel` M28 and M29 (no `null`, camelCase, points, degrees
//! and fractions).

mod common;

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::sync::Arc;

use common::{shape, slide_file};
use kdm_model::kslide;
use kition_slide_model::anim::{Animation, Transition};
use kition_slide_model::chart::{PlotKind, sample};
use kition_slide_model::style::{
    Color, Dash, DashPreset, Effects, Fill, Glow, Gradient, GradientStop, Line, LineCap, LineEnd, LineEndKind, LineEndSize, LineJoin, PatternFill,
    Reflection, Shadow, accent_style, tx,
};
use kition_slide_model::table::Table;
use kition_slide_model::text::{
    Align, Autofit, Bullet, Hyperlink, LevelStyle, ParaProps, Paragraph, Run, RunKind, RunProps, Spacing, TextBody, TextDirection, Underline,
    VerticalAlign, Warp,
};
use kition_slide_model::{
    Background, Bookmark, ColorMap, InkTool, MediaClip, PropValue, Rgb, Rgba, SchemeSlot, Section, ShapeKind, SlideFile, Xfrm, ink_stroke,
    preset_with,
};
use serde_json::{Value, json};

/// The `content.json` a `.kslide` of `p` holds.
fn content(p: &SlideFile) -> Value {
    let bytes = kslide::encode(p).unwrap_or_else(|error| panic!("save: {error}"));
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap_or_else(|error| panic!("zip: {error}"));
    let mut entry = zip.by_name("content.json").unwrap_or_else(|error| panic!("content.json: {error}"));
    let mut text = String::new();
    entry.read_to_string(&mut text).unwrap_or_else(|error| panic!("read: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("json: {error}"))
}

/// The objects of `content` of type `ty`.
fn objects<'a>(content: &'a Value, ty: &str) -> Vec<(&'a String, &'a Value)> {
    content["objects"].as_object().map(|map| map.iter().filter(|(_, o)| o["$type"] == ty).collect()).unwrap_or_default()
}

fn object_named<'a>(content: &'a Value, ty: &str, name: &str) -> &'a Value {
    objects(content, ty).into_iter().map(|(_, o)| o).find(|o| o["name"] == name).unwrap_or_else(|| panic!("no {ty} named {name}"))
}

/// A shape using every shared type the slides store.
fn shared_shape(p: &mut SlideFile) -> kition_slide_model::Shape {
    let mut s = shape(p, "Shared", 40.0);
    s.geom = preset_with("roundRect", &[16667.0]);
    s.fill = Some(Fill::Gradient(Gradient::linear(
        vec![
            GradientStop { pos: 0.0, color: Color::theme(SchemeSlot::Accent1).with(tx("lumMod", 0.75)) },
            GradientStop { pos: 1.0, color: Color::rgb(Rgb(0xFF, 0xFF, 0xFF)).with_alpha(0.5) },
        ],
        90.0,
    )));
    s.line = Some(Line {
        dash: Some(Dash::Preset(DashPreset::ShortDot)),
        cap: Some(LineCap::Round),
        join: Some(LineJoin::Miter),
        miter_limit: Some(8.0),
        head: Some(LineEnd { kind: LineEndKind::Triangle, width: LineEndSize::Large, ..Default::default() }),
        ..Line::solid(Color::theme(SchemeSlot::Accent2), 1.5)
    });
    s.effects = Some(Effects {
        shadow: Some(Shadow {
            blur: 6.0,
            distance: 3.0,
            angle: 90.0,
            rotate_with_shape: false,
            ..Shadow::new(Color::rgb(Rgb(0, 0, 0)).with_alpha(0.4))
        }),
        inner_shadow: Some(Shadow { blur: 2.0, ..Shadow::new(Color::rgb(Rgb(0, 0, 0))) }),
        glow: Some(Glow { color: Color::theme(SchemeSlot::Accent1).with_alpha(0.6), size: 5.0 }),
        soft_edge: Some(2.5),
        reflection: Some(Reflection { end_pos: 0.5, distance: 1.0, ..Default::default() }),
        ..Default::default()
    });
    s.style = Some(accent_style(SchemeSlot::Accent1));
    let mut body = TextBody::plain("");
    body.paragraphs[0].runs = vec![
        Run::with("Red", RunProps { fill: Some(Fill::solid(Color::rgb(Rgb(0xC0, 0, 0)))), ..Default::default() }),
        Run::with(
            "Graded",
            RunProps {
                fill: Some(Fill::Gradient(Gradient::linear(
                    vec![
                        GradientStop { pos: 0.0, color: Color::theme(SchemeSlot::Accent1) },
                        GradientStop { pos: 1.0, color: Color::theme(SchemeSlot::Accent2) },
                    ],
                    0.0,
                ))),
                ..Default::default()
            },
        ),
    ];
    s.text = Some(body);
    s
}

#[test]
fn a_shape_stores_the_shared_types_as_their_pages_write_them() {
    let mut p = slide_file();
    let s = shared_shape(&mut p);
    Arc::make_mut(&mut p.slides[0]).shapes.push(s);
    let content = content(&p);
    let shape = object_named(&content, "Shape", "Shared");
    // What the shape is: its register, in KitDrawing's words; its outline is its geometry.
    assert_eq!(shape["kind"], json!("shape"));
    let look = shape;
    assert_eq!(look["geometry"], json!({ "preset": "roundRect", "adjust": { "adj": 16667 } }));
    assert_eq!(
        look["fill"],
        json!({ "gradient": { "angle": 90, "stops": [
            { "position": 0, "color": { "theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}] } },
            { "position": 1, "color": { "rgb": "#FFFFFF", "alpha": 0.5 } }
        ] } })
    );
    assert_eq!(
        look["stroke"],
        json!({ "color": { "theme": "accent2" }, "width": 1.5, "dash": "shortDot", "cap": "round", "join": "miter",
                "head": { "kind": "triangle", "width": "large" }, "miterLimit": 8 })
    );
    assert_eq!(
        look["effects"],
        json!({
            "shadow": { "color": { "rgb": "#000000", "alpha": 0.4 }, "blur": 6, "distance": 3, "angle": 90, "rotateWithShape": false },
            "innerShadow": { "color": { "rgb": "#000000" }, "blur": 2, "distance": 0, "angle": 0 },
            "glow": { "color": { "theme": "accent1", "alpha": 0.6 }, "size": 5 },
            "softEdge": 2.5,
            "reflection": { "endPosition": 0.5, "distance": 1 }
        })
    );
    assert_eq!(
        look["style"],
        json!({
            "strokeRef": { "index": 2, "color": { "theme": "accent1", "mods": [{"kind": "shade", "amount": 0.5}] } },
            "fillRef": { "index": 1, "color": { "theme": "accent1" } },
            "effectRef": { "index": 0, "color": { "theme": "accent1" } },
            "fontRef": { "index": "minor", "color": { "theme": "light1" } }
        })
    );
    assert!(look.get("textBox").is_none(), "one place says what the shape is: {look}");

    // A run's one colour is the mark `color`; any other paint the mark `fill`.
    let body = shape["text"].as_str().unwrap_or_else(|| panic!("a text body"));
    let paragraph_id = content["objects"][body]["paragraphs"][0].as_str().unwrap_or_else(|| panic!("a paragraph"));
    let runs = content["objects"][paragraph_id]["text"].as_array().cloned().unwrap_or_default();
    let red = runs.iter().find(|r| r["insert"] == "Red").unwrap_or_else(|| panic!("the red run: {runs:?}"));
    assert_eq!(red["attributes"], json!({ "color": { "rgb": "#C00000" } }));
    let graded = runs.iter().find(|r| r["insert"] == "Graded").unwrap_or_else(|| panic!("the graded run: {runs:?}"));
    assert_eq!(
        graded["attributes"],
        json!({ "fill": { "gradient": { "angle": 0, "stops": [
            { "position": 0, "color": { "theme": "accent1" } }, { "position": 1, "color": { "theme": "accent2" } }
        ] } } })
    );

    // A picture names its media object; the media object names its bytes by an asset reference.
    let picture = object_named(&content, "Shape", "Picture");
    assert_eq!(picture["kind"], json!("picture"));
    let media_id = picture["media"].as_str().unwrap_or_else(|| panic!("the picture's media"));
    assert_eq!(picture["picture"], json!({ "media": media_id }));
    let media = &content["objects"][media_id];
    let hash = kition_kit::session::sha256_hex(&[0x89, b'P', b'N', b'G', 1, 2, 3, 4]);
    assert_eq!(media["blob"]["asset"], json!(format!("kition-asset:{hash}")));
    assert_eq!((&media["blob"]["mime"], &media["blob"]["name"]), (&json!("image/png"), &json!("image1.png")));
    assert!(media.get("props").is_none_or(|props| props.get("contentType").is_none() && props.get("name").is_none()), "{media}");

    // A connector's ends are fields of their own, each `{shape, site}`.
    let connector = object_named(&content, "Shape", "Connector");
    assert_eq!(connector["kind"], json!("connector"));
    let a = objects(&content, "Shape").into_iter().find(|(_, o)| o["name"] == "A").map(|(id, _)| id.clone()).unwrap_or_default();
    assert_eq!(connector["start"], json!({ "shape": a, "site": 1 }));

    // The theme is kition-office-core's: its twelve colours by slot, its fonts, its style matrix.
    let master = objects(&content, "Master").into_iter().map(|(_, o)| o).next().unwrap_or_else(|| panic!("a master"));
    let theme = &master["theme"];
    assert_eq!(theme["colors"]["accent1"], json!({ "rgb": "#2E6FD8" }));
    assert_eq!(theme["fonts"]["major"], json!({ "latin": "Inter" }));
    assert_eq!(theme["format"]["fills"][0], json!({ "color": { "theme": "placeholder" } }));
    assert_eq!(
        theme["format"]["effects"][2],
        json!({ "shadow": { "color": { "rgb": "#000000", "alpha": 0.4 }, "blur": 6, "distance": 3, "angle": 90, "align": "top", "rotateWithShape": false } })
    );
    assert!(master.get("colorMap").is_none(), "the default colour map is left out: {master}");
}

/// A chart is the shared stored chart (`KitDrawing` 10.9): each of its members is one entry of its
/// `Chart` object's `parts`, written as the shared type writes it.
#[test]
fn a_chart_stores_the_shared_chart_member_by_member() {
    use kition_slide_model::chart::{Axis, AxisKind, AxisPos, ChartTextExt, DataLabels, DataPoint, LabelPos, NumberData};
    let mut p = slide_file();
    let mut chart = shape(&mut p, "Chart", 400.0);
    chart.text = None;
    let mut c = sample(PlotKind::Column);
    c.series.truncate(2);
    c.series[1].values = NumberData::Values(vec![Some(2.6), None, Some(1.9), Some(3.0)]);
    c.series[0].points = vec![DataPoint { index: 1, fill: Some(Fill::solid(Color::theme(SchemeSlot::Accent2))), ..Default::default() }];
    c.series[0].labels = Some(DataLabels { value: true, position: Some(LabelPos::OutsideEnd), ..Default::default() });
    c.series[0].axes = vec![1, 2];
    c.axes = vec![
        Axis { id: 1, kind: AxisKind::Category, position: AxisPos::Bottom, cross_axis: 2, ..Default::default() },
        Axis { id: 2, kind: AxisKind::Value, position: AxisPos::Left, cross_axis: 1, major: Some(1.0), hidden: true, ..Default::default() },
    ];
    c.gap_width = Some(1.5);
    c.text.props.font_size = Some(12.0);
    c.text.set_color(Some(Color::rgb(Rgb(0xC0, 0, 0))));
    c.kept.xml = Some("<c:chartSpace/>".into());
    chart.kind = ShapeKind::Chart(Box::new(c));
    Arc::make_mut(&mut p.slides[0]).shapes.push(chart);
    let content = content(&p);
    let shape = object_named(&content, "Shape", "Chart");
    let object = shape["chart"].as_str().unwrap_or_else(|| panic!("the chart's object: {shape}"));
    assert_eq!(
        content["objects"][object]["parts"],
        json!({
            "kind": "column",
            "title": "Chart Title",
            "categories": ["Q1", "Q2", "Q3", "Q4"],
            "series": [
                { "name": "Series 1", "values": [4.2, 2.8, 3.6, 4.7], "axes": [1, 2], "labels": { "value": true, "position": "outsideEnd" },
                  "points": [{ "index": 1, "fill": { "color": { "theme": "accent2" } } }] },
                { "name": "Series 2", "values": [2.6, null, 1.9, 3] }
            ],
            "legend": "bottom",
            "axes": [
                { "id": 1, "kind": "category", "position": "bottom", "crossAxis": 2 },
                { "id": 2, "kind": "value", "position": "left", "hidden": true, "major": 1, "crossAxis": 1 }
            ],
            "gapWidth": 1.5,
            "text": { "fontSize": 12, "color": { "rgb": "#C00000" } },
            "kept": { "xml": "<c:chartSpace/>" }
        })
    );
}

/// A 100% stacked area chart whose first series has several sets of error bars along the values
/// (`KitDrawing` 10.9): its `grouping` and `moreErrorBars` are entries of its parts like the rest.
fn percent_area() -> kition_slide_model::chart::Chart {
    use kition_slide_model::chart::{BarType, ErrorBars};
    let mut c = sample(PlotKind::StackedArea);
    c.grouping = kition_slide_model::chart::Grouping::PercentStacked;
    c.series[0].error_bars = Some(ErrorBars { kind: "fixedValue".into(), value: Some(0.05), ..Default::default() });
    c.series[0].more_error_bars = vec![
        ErrorBars { kind: "percentage".into(), value: Some(0.2), bar_type: BarType::Plus, ..Default::default() },
        ErrorBars { kind: "standardDeviation".into(), value: Some(1.0), bar_type: BarType::Minus, ..Default::default() },
    ];
    c
}

#[test]
fn a_percent_stacked_chart_stores_its_grouping_and_every_error_bar_set() {
    let mut p = slide_file();
    let mut chart = shape(&mut p, "Percent area", 400.0);
    chart.text = None;
    chart.kind = ShapeKind::Chart(Box::new(percent_area()));
    Arc::make_mut(&mut p.slides[0]).shapes.push(chart);
    let content = content(&p);
    let shape = object_named(&content, "Shape", "Percent area");
    let object = shape["chart"].as_str().unwrap_or_else(|| panic!("the chart's object: {shape}"));
    let parts = &content["objects"][object]["parts"];
    assert_eq!(parts["kind"], json!("area"));
    assert_eq!(parts["grouping"], json!("percentStacked"));
    assert_eq!(parts["series"][0]["errorBars"], json!({ "kind": "fixedValue", "value": 0.05 }));
    assert_eq!(
        parts["series"][0]["moreErrorBars"],
        json!([{ "kind": "percentage", "value": 0.2, "direction": "plus" }, { "kind": "standardDeviation", "value": 1, "direction": "minus" }])
    );
    assert!(parts["series"][1].get("moreErrorBars").is_none(), "an empty list is left out: {parts}");
}

/// A shape's text is the shared stored text (`KitDrawing` 10.8): the `TextBody` object's `props`
/// is its frame, a `Paragraph` object's `props` the paragraph without its runs, and its `text`
/// field's marks are the shared run marks (10.8.1) with Slide's structural `inline` mark.
#[test]
fn a_text_body_stores_the_shared_frame_paragraph_and_run_marks() {
    let mut p = slide_file();
    let mut s = shape(&mut p, "Text", 40.0);
    let mut body = TextBody {
        vertical_align: Some(VerticalAlign::Center),
        insets: [Some(7.2), None, Some(7.2), None],
        wrap: Some(true),
        autofit: Some(Autofit::Shrink { font_scale: 0.9, line_spacing_reduction: 0.1 }),
        warp: Some(Warp { preset: "textArchUp".into(), adjust: BTreeMap::from([("adj".to_string(), 10_800_000.0)]) }),
        direction: Some(TextDirection::EastAsianVertical),
        columns: Some(2),
        column_spacing: Some(9.0),
        ..Default::default()
    };
    body.list_style.set(
        0,
        LevelStyle {
            para: ParaProps { align: Some(Align::Left), ..Default::default() },
            run: RunProps { font_size: Some(18.0), ..Default::default() },
        },
    );
    let lang = || RunProps { lang: Some("en-US".into()), ..Default::default() };
    body.paragraphs = vec![Paragraph {
        props: ParaProps {
            align: Some(Align::Center),
            margin_left: Some(18.0),
            indent: Some(-18.0),
            line_spacing: Some(Spacing::Lines { value: 1.2 }),
            space_after: Some(Spacing::Points { value: 6.0 }),
            bullet: Some(Bullet::Char { char: "•".into() }),
            ..Default::default()
        },
        level: 1,
        runs: vec![
            Run::with(
                "Revenue ",
                RunProps {
                    font_size: Some(18.0),
                    bold: Some(true),
                    fill: Some(Fill::solid(Color::theme(SchemeSlot::Accent1))),
                    ..Default::default()
                },
            ),
            Run::with("up 12%", RunProps { italic: Some(true), underline: Some(Underline::Double), ..Default::default() }),
            Run { text: "3".into(), kind: RunKind::Field { field: "slideNumber".into(), format: None }, props: RunProps::default() },
            Run { text: String::new(), kind: RunKind::Break, props: lang() },
            Run::with("Q3", RunProps { link: Some(Hyperlink { tooltip: "Kition".into(), ..Hyperlink::url("https://kition.ai") }), ..lang() }),
        ],
        end_props: RunProps { font_size: Some(18.0), ..Default::default() },
    }];
    s.text = Some(body);
    Arc::make_mut(&mut p.slides[0]).shapes.push(s);
    let content = content(&p);
    let shape = object_named(&content, "Shape", "Text");
    let body = &content["objects"][shape["text"].as_str().unwrap_or_else(|| panic!("a text body: {shape}"))];
    assert_eq!(
        body["props"],
        json!({
            "verticalAlign": "center",
            "insets": { "left": 7.2, "right": 7.2 },
            "wrap": true,
            "autofit": { "kind": "shrink", "fontScale": 0.9, "lineSpacingReduction": 0.1 },
            "warp": { "preset": "textArchUp", "adjust": { "adj": 10800000 } },
            "textDirection": "eastAsianVertical",
            "columns": 2,
            "columnSpacing": 9,
            "listStyle": { "levels": { "1": { "paragraph": { "align": "left" }, "marks": { "fontSize": 18 } } } }
        })
    );
    let paragraph = &content["objects"][body["paragraphs"][0].as_str().unwrap_or_else(|| panic!("a paragraph: {body}"))];
    assert_eq!(
        paragraph["props"],
        json!({
            "align": "center",
            "indentLeft": 18,
            "indentFirstLine": -18,
            "lineSpacing": 1.2,
            "spaceAfter": { "points": 6 },
            "bullet": { "kind": "character", "character": "•" },
            "level": 1,
            "endMarks": { "fontSize": 18 }
        })
    );
    assert_eq!(
        paragraph["text"],
        json!([
            { "insert": "Revenue ", "attributes": { "fontSize": 18, "bold": true, "color": { "theme": "accent1" } } },
            { "insert": "up 12%", "attributes": { "italic": true, "underline": "double" } },
            { "insert": "\u{fffc}", "attributes": { "inline": { "text": "3", "kind": "field", "field": "slideNumber" } } },
            { "insert": "\u{b}", "attributes": { "language": "en-US" } },
            { "insert": "Q3", "attributes": { "language": "en-US", "link": { "kind": "url", "url": "https://kition.ai", "tooltip": "Kition" } } }
        ])
    );
}

/// Every feature the slides store, so the scan below sees each value's form.
fn every_feature() -> SlideFile {
    let mut p = slide_file();
    let shared = shared_shape(&mut p);
    let mut pattern = shape(&mut p, "Pattern", 200.0);
    pattern.fill = Some(Fill::Pattern(PatternFill {
        preset: "darkDownwardDiagonal".into(),
        fg: Color::theme(SchemeSlot::Accent1).with(tx("hueOff", 30.0)),
        bg: Color::preset("white"),
    }));
    pattern.line = Some(Line::none());
    let mut text_box = shape(&mut p, "Text box", 300.0);
    text_box.text_box = true;
    let mut highlighted = TextBody::plain("");
    highlighted.paragraphs[0].runs = vec![Run::with(
        "Marked",
        RunProps {
            highlight: Some(Color::rgb(Rgb(0xFF, 0xFF, 0))),
            underline: Some(kition_slide_model::text::Underline::Single),
            underline_color: Some(Color::theme(SchemeSlot::Accent3)),
            stroke: Some(Line::solid(Color::theme(SchemeSlot::Text1), 0.5)),
            effects: Some(Effects {
                shadow: Some(Shadow { blur: 1.0, ..Shadow::new(Color::rgb(Rgb(0, 0, 0))) }),
                glow: Some(Glow { color: Color::theme(SchemeSlot::Accent4), size: 2.0 }),
                ..Default::default()
            }),
            ..Default::default()
        },
    )];
    text_box.text = Some(highlighted);
    let mut chart = shape(&mut p, "Chart", 400.0);
    chart.text = None;
    chart.kind = ShapeKind::Chart(Box::new(sample(PlotKind::Column)));
    let mut percent_chart = shape(&mut p, "Percent area", 450.0);
    percent_chart.text = None;
    percent_chart.kind = ShapeKind::Chart(Box::new(percent_area()));
    let clip_media = p.add_media("clip.mp4", "video/mp4", b"\x00\x00\x00\x18ftypmp42".to_vec());
    let mut clip = shape(&mut p, "Clip", 500.0);
    clip.text = None;
    clip.kind = ShapeKind::Media(MediaClip {
        media: clip_media,
        video: true,
        volume: 1.0,
        bookmarks: vec![Bookmark { name: "Start".into(), time_ms: 0 }],
        ..Default::default()
    });
    let mut ink = shape(&mut p, "Ink", 600.0);
    ink.text = None;
    ink.kind = ShapeKind::Ink { strokes: vec![ink_stroke(InkTool::Pen, Rgba::rgb(0, 0, 255), 2.0, vec![[1.0, 2.0, 0.5], [3.0, 4.0, 0.5]])] };
    let mut group = shape(&mut p, "Group", 700.0);
    group.text = None;
    let member = shape(&mut p, "Member", 0.0);
    group.kind = ShapeKind::Group { children: vec![member], child: Xfrm::new(0.0, 0.0, 100.0, 60.0) };
    let mut table = shape(&mut p, "Bordered", 100.0);
    table.text = None;
    let mut grid = Table::new(2, 2, 200.0, 30.0);
    if let Some(cell) = grid.cell_mut(0, 0) {
        cell.fill = Some(Fill::solid(Color::theme(SchemeSlot::Accent5)));
        cell.borders[3] = Some(Line::solid(Color::rgb(Rgb(0, 0, 0)), 1.0));
        cell.margins = Some([7.2, 7.2, 3.6, 3.6]);
    }
    table.kind = ShapeKind::Table(grid);
    {
        let s = Arc::make_mut(&mut p.slides[0]);
        s.shapes.extend([shared, pattern, text_box, chart, percent_chart, clip, ink, group, table]);
        s.background = Some(Background::Fill { fill: Fill::solid(Color::theme(SchemeSlot::Background2)) });
        s.transition = Some(Transition { kind: "fade".into(), ..Default::default() });
        let first = s.shapes[0].id;
        s.animations.push(Animation { shape: first, color: Some(Color::theme(SchemeSlot::Accent6)), amount: Some(1.5), ..Default::default() });
    }
    let master = Arc::make_mut(&mut p.masters[0]);
    master.color_map = ColorMap { background1: SchemeSlot::Dark1, text1: SchemeSlot::Light1, ..ColorMap::default() };
    p.props.title = "Every feature".into();
    p.props.custom = BTreeMap::from([("Project".to_string(), PropValue::Text("Shared types".into()))]);
    p.sections = vec![Section { name: "Intro".into(), slides: vec![p.slides[0].id], ..Default::default() }];
    p
}

/// Maps whose keys are data (object ids, names, guide names, cells), not member names.
const DATA_MAPS: &[&str] = &["objects", "cells", "slides", "custom", "adjust", "levels", "inkStrokes", "parts", "prompts"];

/// The one place a stored value holds `null` (`KitDrawing` DR15): a missing point of a chart
/// series' numbers (`values`, `xValues`, `sizes`, and custom error amounts `plus`, `minus`).
fn allowed_null(path: &[String]) -> bool {
    let [.., list, index] = path else { return false };
    matches!(list.as_str(), "values" | "xValues" | "sizes" | "plus" | "minus") && index.parse::<usize>().is_ok()
}

fn scan(v: &Value, path: &mut Vec<String>, found: &mut Vec<String>) {
    match v {
        Value::Null if !allowed_null(path) => found.push(format!("null at {}", path.join("."))),
        Value::Object(map) => {
            let data = path.last().is_some_and(|key| DATA_MAPS.contains(&key.as_str()));
            for (key, child) in map {
                let member = key.starts_with('$')
                    || key.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && key.chars().all(|c| c.is_ascii_alphanumeric());
                if !data && !member {
                    found.push(format!("member `{key}` at {} is not lower camel case", path.join(".")));
                }
                // An angle in 1/60,000 degree is far past a turn.
                if matches!(key.as_str(), "angle" | "rot" | "fadeAngle" | "kx" | "ky") && child.as_f64().is_some_and(|a| a.abs() > 360.0) {
                    found.push(format!("angle `{key}` {child} at {}", path.join(".")));
                }
                // An opacity in 1/1000 percent is far past 1.
                if key == "alpha" && child.as_f64().is_some_and(|a| !(0.0..=1.0).contains(&a)) {
                    found.push(format!("alpha {child} at {}", path.join(".")));
                }
                // A colour transform in DrawingML's units (75000) rather than a fraction or degrees.
                if key == "mods"
                    && let Some(mods) = child.as_array()
                {
                    for m in mods {
                        let (name, amount) = (m[0].as_str().unwrap_or_default(), m.get(1).and_then(Value::as_f64));
                        let limit = if matches!(name, "hue" | "hueOff") { 360.0 } else { 10.0 };
                        if amount.is_some_and(|a| a.abs() > limit) {
                            found.push(format!("transform {m} at {}", path.join(".")));
                        }
                    }
                }
                path.push(key.clone());
                scan(child, path, found);
                path.pop();
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                path.push(i.to_string());
                scan(item, path, found);
                path.pop();
            }
        }
        _ => {}
    }
}

#[test]
fn a_presentation_using_every_feature_stores_no_null_no_snake_case_and_no_file_units() {
    let content = content(&every_feature());
    let mut found = Vec::new();
    scan(&content, &mut Vec::new(), &mut found);
    assert!(found.is_empty(), "values not in the stored form:\n{}", found.join("\n"));
    // The document properties are `KitCommon` CM-P1's, in the root's `properties`.
    let root = &content["objects"]["slide-file"];
    assert_eq!(root["properties"], json!({ "title": "Every feature", "custom": { "Project": "Shared types" } }));
    // A changed colour map is written as the entries that differ.
    let master = objects(&content, "Master").into_iter().map(|(_, o)| o).next().unwrap_or_else(|| panic!("a master"));
    assert_eq!(master["colorMap"], json!({ "background1": "dark1", "text1": "light1" }));
    let text_box = object_named(&content, "Shape", "Text box");
    assert_eq!(text_box["kind"], json!("textBox"));
}

/// Every value a deck stores beyond [`every_feature`]'s: text with every kind of run, notes,
/// comments, the notes and handout masters, embedded fonts, kept parts, a kept timing tree, a
/// smart graphic's kept diagram, an opaque object, a clip with its poster, a linked clip, and the
/// slide file's show, header and footer settings, so the conformance checks below see every
/// field's form.
fn every_stored_value() -> SlideFile {
    use kition_slide_model::anim::{KeptTiming, TimingTarget};
    use kition_slide_model::style::{KeptRel, PictureAdjust, picture_fill};
    use kition_slide_model::text::{Action, TextDirection};
    use kition_slide_model::{Comment, CommentKept, CustomShow, FontFace, KeptDiagram, KeptPart, MediaId, MediaItem, PhType, Placeholder};

    let mut p = every_feature();
    let rel =
        |id: &str, media: kition_slide_model::MediaId| KeptRel { id: id.into(), rel_type: format!("urn:rel/{id}"), media: media.key(), rels: vec![] };
    let tags = |k: &str| vec![vec![(format!("{k}_TAG"), format!("{k} value"))]];
    let picture = p.add_media("image9.png", "image/png", vec![0x89, b'P', b'N', b'G', 9, 9]);
    let sound = p.add_media("sound1.wav", "audio/wav", b"RIFF0000WAVE".to_vec());
    let font = p.add_media("font1.fntdata", "application/x-fontdata", b"font bytes".to_vec());
    let part = p.add_media("item1.xml", "application/xml", b"<data/>".to_vec());
    let ole = p.add_media("oleObject1.bin", "application/vnd.openxmlformats-officedocument.oleObject", b"ole".to_vec());
    let linked = MediaId(p.alloc_id());
    p.media.push(MediaItem {
        id: linked,
        name: "talk.mp4".into(),
        content_type: "video/mp4".into(),
        link: Some("https://example.com/talk.mp4".into()),
        ..Default::default()
    });

    // The slide file's own settings and kept parts.
    p.show.range = Some((1, 2));
    p.show.custom_show = Some("Short".into());
    p.header_footer.footer = true;
    p.header_footer.footer_text = "Footer".into();
    p.header_footer.date_format = "MMMM d, yyyy".into();
    p.tags = tags("DECK");
    p.font_faces = vec![FontFace {
        slot: "latin".into(),
        typeface: "Test Sans".into(),
        panose: Some("020B0604020202020204".into()),
        charset: Some("0".into()),
        pitch_family: Some("34".into()),
    }];
    p.pres_props = Some("<p:presentationPr/>".into());
    p.custom_props = Some("<Properties/>".into());
    p.raw_ext = Some("<p:extLst/>".into());
    p.embedded_fonts = vec![("Test Sans".into(), font)];
    p.embedded_font_list = Some("<p:embeddedFontLst/>".into());
    p.embedded_font_rels = vec![rel("rId20", font)];
    p.kept_parts = vec![KeptPart {
        name: "customXml/item1.xml".into(),
        content_type: "application/xml".into(),
        media: part,
        from: "package".into(),
        rel_type: "urn:rel/customXml".into(),
        rels: Some("<Relationships/>".into()),
    }];
    p.custom_shows = vec![CustomShow { name: "Short".into(), slides: vec![p.slides[0].id, p.slides[1].id, p.slides[0].id] }];

    // The master and a layout, and the notes and handout masters as whole copies of it.
    {
        let m = Arc::make_mut(&mut p.masters[0]);
        m.background = Some(Background::ThemeStyle { index: 1, color: Color::theme(SchemeSlot::Background1) });
        m.preserve = true;
        m.tags = tags("MASTER");
        m.raw_ext = Some("<p:extLst/>".into());
        m.hf = Some("<p:hf/>".into());
        let l = &mut m.layouts[0];
        l.background = Some(Background::Fill { fill: Fill::solid(Color::theme(SchemeSlot::Accent2)) });
        l.user_drawn = true;
        l.tags = tags("LAYOUT");
        l.raw_ext = Some("<p:extLst/>".into());
        l.hf = Some("<p:hf/>".into());
    }
    p.notes_master = Some(p.masters[0].clone());
    p.handout_master = Some(p.masters[0].clone());

    // Slide 2: text with every kind of run, every member of a shape, and the kept objects.
    let mut text = shape(&mut p, "Runs", 20.0);
    let plain = RunProps { font_size: Some(20.0), ..Default::default() };
    let mut body = TextBody::plain("");
    body.paragraphs[0].runs = vec![
        Run::with("Same ", plain.clone()),
        // A run with the same properties as the one before: kept apart by a `seg` mark.
        Run::with("marks", plain.clone()),
        Run { text: "7".into(), kind: RunKind::Field { field: "slideNumber".into(), format: None }, props: RunProps::default() },
        Run { text: String::new(), kind: RunKind::Break, props: RunProps::default() },
        Run::with("", RunProps::default()),
        Run::with(
            "Next",
            RunProps {
                link: Some(Hyperlink { action: Action::Slide { slide: format!("slide:{}", p.slides[1].id.0) }, ..Hyperlink::url("") }),
                ..Default::default()
            },
        ),
        Run::with(
            "Kerned",
            RunProps {
                kern: Some(12.0),
                spacing: Some(1.5),
                baseline: Some(0.3),
                caps: Some(kition_slide_model::text::Caps::Small),
                ..Default::default()
            },
        ),
    ];
    text.text = Some(body);
    text.autofit_saved = Some(true);
    text.autofit_input = Some("v1:0123456789abcdef".into());
    text.ph = Some(Placeholder { kind: PhType::Body, idx: 1, size: Some("half".into()), ..Default::default() });
    text.click = Some(Hyperlink::url("https://kition.ai"));
    text.hover = Some(Hyperlink { tooltip: "Next slide".into(), ..Hyperlink { action: Action::NextSlide, ..Hyperlink::url("") } });
    text.hidden = true;
    text.locked = true;
    text.alt_text = "Alternative text".into();
    text.title = "Title".into();
    text.decorative = true;
    text.tags = tags("SHAPE");
    text.raw_ext = Some("<p:extLst/>".into());
    let mut opaque = shape(&mut p, "Object", 120.0);
    opaque.text = None;
    opaque.kind = ShapeKind::Opaque {
        xml: "<p:graphicFrame/>".into(),
        preview: Some(picture),
        preview_adjust: Some(PictureAdjust { grayscale: true, ..Default::default() }),
        label: "Object".into(),
        rels: vec![rel("rId1", ole)],
    };
    let mut photo = shape(&mut p, "Photo", 220.0);
    photo.text = None;
    photo.kind = ShapeKind::Picture { fill: picture_fill(picture) };
    let mut clip = shape(&mut p, "Talk", 320.0);
    clip.text = None;
    clip.kind = ShapeKind::Media(MediaClip {
        media: linked,
        video: true,
        poster: Some(picture),
        trim_start_ms: 100,
        fade_in_ms: 250,
        volume: 0.5,
        autoplay: true,
        bookmarks: vec![Bookmark { name: "Middle".into(), time_ms: 1500 }],
        duration_ms: 3000,
        width: 640,
        height: 360,
        ..Default::default()
    });
    let mut smart = shape(&mut p, "Smart graphic", 420.0);
    smart.text = None;
    let node = shape(&mut p, "Node", 0.0);
    smart.kind = ShapeKind::Group { children: vec![node], child: Xfrm::new(0.0, 0.0, 100.0, 60.0) };
    smart.diagram = Some(Box::new(KeptDiagram {
        frame: "<p:graphicFrame/>".into(),
        parts: vec![rel("rId2", part)],
        drawing: Some(rel("rId3", part)),
        drawing_ref: "rId7".into(),
        fingerprint: 0xFEDC_BA98_7654_3210,
    }));
    smart.prompts = vec![None, Some("[Text]".into())];
    let mut grid = shape(&mut p, "Merged", 520.0);
    grid.text = None;
    let mut table = Table::new(2, 2, 200.0, 30.0);
    if let Some(cell) = table.cell_mut(0, 0) {
        cell.grid_span = 2;
        cell.diagonal_down = Some(Line::solid(Color::rgb(Rgb(0, 0, 0)), 0.5));
        cell.diagonal_up = Some(Line::solid(Color::rgb(Rgb(0, 0, 0)), 0.5));
        cell.vertical_align = Some(VerticalAlign::Center);
        cell.vertical = Some(TextDirection::Vertical);
    }
    if let Some(cell) = table.cell_mut(0, 1) {
        cell.h_merge = true;
    }
    grid.kind = ShapeKind::Table(table);
    {
        let s = Arc::make_mut(&mut p.slides[2]);
        s.shapes.extend([text, opaque, photo, clip, smart, grid]);
        let (runs, object) = (s.shapes[s.shapes.len() - 6].id, s.shapes[s.shapes.len() - 5].id);
        s.name = "Everything".into();
        s.hidden = true;
        s.show_master_shapes = false;
        s.tags = tags("SLIDE");
        s.raw_ext = Some("<p:extLst/>".into());
        s.notes_page = Some("<p:notes/>".into());
        s.notes = TextBody::plain("Speaker notes");
        s.background = Some(Background::ThemeStyle { index: 2, color: Color::theme(SchemeSlot::Accent3) });
        s.transition = Some(Transition {
            kind: "push".into(),
            option: "left".into(),
            duration_ms: 750,
            advance_on_click: false,
            advance_after_ms: Some(5000),
            sound: Some(sound),
            raw: Some("<p:transition/>".into()),
        });
        s.animations.push(Animation {
            shape: runs,
            trigger: Some(object),
            paragraph: Some(0),
            path: Some("M 0 0 L 0.25 0".into()),
            preset_id: Some(42),
            preset_subtype: Some(0),
            after: Some("hide".into()),
            sound: Some(sound),
            ..Default::default()
        });
        s.animations.push(Animation {
            shape: object,
            after: Some("dim".into()),
            after_color: Some(Color::theme(SchemeSlot::Accent2)),
            ..Default::default()
        });
        let targets = vec![TimingTarget { spid: 9, shape: runs }];
        s.timing = Some(KeptTiming { xml: "<p:timing/>".into(), targets, digest: "0000000000000000:2".into() });
        let reply = Comment {
            author: "Bob".into(),
            text: "A reply".into(),
            date: "2026-12-05T10:01:00Z".into(),
            x: 12.0,
            y: 24.0,
            kept: Some(Box::new(CommentKept { tz: Some(-480), ext_xml: Some("<p:extLst/>".into()), ..Default::default() })),
            ..Default::default()
        };
        s.comments.push(Comment {
            author: "Ann".into(),
            initials: "A".into(),
            text: "On the runs".into(),
            date: "2026-12-05T10:00:00Z".into(),
            x: 30.0,
            y: 40.0,
            resolved: true,
            shape: Some(runs),
            replies: vec![reply],
            author_id: "user:ann".into(),
            kept: Some(Box::new(CommentKept { modern: true, guid: "{0}".into(), status: "closed".into(), ..Default::default() })),
            ..Default::default()
        });
    }
    p.fill_comment_ids(&mut || kition_kit::kdm::ObjectId::new().as_str().to_owned());
    p
}

/// What the conformance check reports of `kdm_state`, and whether it is clean: the schema describes
/// every value, every type it names resolves, and the content holds what it describes.
fn conforms(kdm_state: &kition_kit::kdm::KdmState) -> (bool, String) {
    let report = kition_kit::kdm::testing::conformance(kdm_state).unwrap_or_else(|error| panic!("conformance: {error}"));
    (report.is_clean(), report.to_string())
}

/// The schema describes every value a deck stores (`KitModel` M31), and a deck using every
/// feature conforms to it: each field holds its kind's value and each described value has the
/// described shape, the shared types (`office.Fill`, `office.Chart`, …) as kition-sdk publishes
/// them. Split and merge anchors are written by edits, so the deck is edited once in a session.
#[test]
fn a_presentation_using_every_feature_conforms_to_the_schema() {
    let p = every_stored_value();
    let bytes = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    let kdm_state = kslide::open(&bytes, common::actor(3)).unwrap_or_else(|error| panic!("open: {error}"));
    let (clean, report) = conforms(&kdm_state);
    assert!(clean, "{report}");

    // A paragraph split and a merge leave their anchors in the paragraphs' text.
    let blobs = common::SharedBlobs::default();
    let mut session = common::first(&p, &blobs);
    common::edit(&mut session, &blobs, |q| {
        let s = Arc::make_mut(&mut q.slides[0]);
        let a = s.shapes.iter_mut().find(|x| x.name == "A").unwrap_or_else(|| panic!("shape A"));
        a.text = Some(TextBody::plain("Hello world"));
        let b = s.shapes.iter_mut().find(|x| x.name == "B").unwrap_or_else(|| panic!("shape B"));
        let mut two = TextBody::plain("One");
        two.paragraphs.push(Paragraph { runs: vec![Run::with("Two", RunProps::default())], ..Default::default() });
        b.text = Some(two);
    });
    common::edit(&mut session, &blobs, |q| {
        let s = Arc::make_mut(&mut q.slides[0]);
        let a = s.shapes.iter_mut().find(|x| x.name == "A").unwrap_or_else(|| panic!("shape A"));
        let mut split = TextBody::plain("Hello ");
        split.paragraphs.push(Paragraph { runs: vec![Run::with("world", RunProps::default())], ..Default::default() });
        a.text = Some(split);
        let b = s.shapes.iter_mut().find(|x| x.name == "B").unwrap_or_else(|| panic!("shape B"));
        b.text = Some(TextBody::plain("OneTwo"));
    });
    let content: Value = serde_json::from_slice(&session.kdm_state().content_snapshot().unwrap_or_else(|error| panic!("{error}")))
        .unwrap_or_else(|error| panic!("{error}"));
    let anchors = objects(&content, "Paragraph").into_iter().filter(|(_, o)| o["text"].to_string().contains("\"anchor\"")).count();
    assert!(anchors >= 2, "a split and a merge anchor: {content}");
    let (clean, report) = conforms(session.kdm_state());
    assert!(clean, "{report}");
}

/// A notes master holding a smart graphic, alone and inside a group, and a handout master's layout
/// holding one, store its fingerprint as a slide's shape does (16 hexadecimal digits, not a number
/// past 2^53), read back to the same masters, and conform to the schema.
#[test]
fn a_notes_master_holding_a_smart_graphic_round_trips_and_conforms() {
    let mut p = every_stored_value();
    let smart = p.slides[2].shapes.iter().find(|s| s.name == "Smart graphic").cloned().unwrap_or_else(|| panic!("the smart graphic"));
    let mut outer = shape(&mut p, "Outer group", 0.0);
    outer.text = None;
    outer.kind = ShapeKind::Group { children: vec![smart.clone()], child: Xfrm::new(0.0, 0.0, 200.0, 120.0) };
    let notes = p.notes_master.as_mut().unwrap_or_else(|| panic!("the notes master"));
    Arc::make_mut(notes).shapes.extend([smart.clone(), outer]);
    let handout = p.handout_master.as_mut().unwrap_or_else(|| panic!("the handout master"));
    Arc::make_mut(handout).layouts[0].shapes.push(smart);

    let stored = content(&p);
    let root = objects(&stored, "SlideFile").into_iter().map(|(_, o)| o).next().unwrap_or_else(|| panic!("the root"));
    let digits = json!("fedcba9876543210");
    let notes = root["notesMaster"]["shapes"].as_array().cloned().unwrap_or_default();
    let fingerprints: Vec<&Value> = notes
        .iter()
        .flat_map(|s| std::iter::once(s).chain(s["children"].as_array().into_iter().flatten()))
        .filter_map(|s| s.pointer("/diagram/fingerprint"))
        .collect();
    assert_eq!(fingerprints, [&digits, &digits], "the notes master's smart graphics: {notes:?}");
    assert_eq!(
        root["handoutMaster"]["layouts"][0]["shapes"].as_array().and_then(|s| s.last()).and_then(|s| s.pointer("/diagram/fingerprint")),
        Some(&digits)
    );

    let bytes = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    let q = kslide::decode(&bytes).unwrap_or_else(|error| panic!("load: {error}"));
    let (before, after) = (common::canonical(&p), common::canonical(&q));
    assert_eq!(after["notesMaster"], before["notesMaster"], "the notes master reads back");
    assert_eq!(after["handoutMaster"], before["handoutMaster"], "the handout master reads back");
    let kdm_state = kslide::open(&bytes, common::actor(5)).unwrap_or_else(|error| panic!("open: {error}"));
    let (clean, report) = conforms(&kdm_state);
    assert!(clean, "{report}");
}

/// Every committed `.kslide` (the conformance decks, the sample and the agent cases' inputs)
/// conforms to the schema.
#[test]
fn every_committed_deck_conforms_to_the_schema() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files = Vec::new();
    let mut folders = vec![root.join("conformance"), root.join("cases"), root.join("web/public/sample")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display())) {
            let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ext| ext == "kslide") {
                files.push(path);
            }
        }
    }
    assert!(files.len() >= 20, "the committed decks: {files:?}");
    for file in files {
        let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let kdm_state = kslide::open(&bytes, common::actor(4)).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let (clean, report) = conforms(&kdm_state);
        assert!(clean, "{}:\n{report}", file.display());
    }
}

/// The text's run marks are kition-office-core's shared marks, each declared as
/// `RunMark::complete_definition` says, so a mark's value is described as doc and sheet describe
/// it; and a chart's `parts` entries are the members of the shared `office.Chart` and nothing else,
/// so the parts a chart stores, read as one object, are a value of it.
#[test]
fn the_schema_declares_the_shared_marks_and_chart_members() {
    let schema: Value = serde_json::from_str(include_str!("../model/schema.json")).unwrap_or_else(|error| panic!("{error}"));
    let marks = &schema["types"]["Paragraph"]["fields"]["text"]["marks"];
    for mark in kition_slide_model::text::RUN_MARKS {
        assert_eq!(marks[mark.name], mark.complete_definition(), "mark {}", mark.name);
    }
    use kition_kit::session::KitModel;
    let shared = kition_kit::kdm::conformance::SharedTypes::published().unwrap_or_else(|error| panic!("{error}"));
    let model = kdm_model::SlideModel::schema();
    let parts = model.field("Chart", "parts").unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(parts.entries_type.as_deref(), Some("office.Chart"), "Chart.parts' entries are office.Chart's members");
    assert!(parts.entries.is_empty() && parts.prefixes.is_empty() && parts.members.is_empty(), "and no keys of the kit's own: {parts:?}");
    // The parts every chart of a deck using every feature stores (a column chart, a 100% stacked
    // area with several sets of error bars) are a value of office.Chart, member by member.
    let chart = kition_kit::kdm::NumberLimits { value_type: Some("office.Chart".into()), ..Default::default() };
    let stored = content(&every_stored_value());
    let charts = objects(&stored, "Chart");
    assert!(charts.len() >= 2, "the deck's charts");
    for (key, object) in charts {
        assert!(object["parts"].get("kind").is_some(), "chart {key} stores its parts: {object}");
        assert_eq!(shared.check(&chart, &object["parts"]), [], "chart {key}: {}", object["parts"]);
    }
}

/// A theme colour of every base (a system colour in its slot, a preset, CMYK, Lab, a spot ink…, with
/// its opacity and transforms) is stored as the colour object it is and reads back as written.
#[test]
fn theme_colours_of_every_base_are_stored_as_colour_objects_and_read_back() {
    let mut p = slide_file();
    let colours = [
        (SchemeSlot::Dark1, Color::system("windowText", Rgb(0x10, 0x10, 0x10)), json!({ "system": "windowText", "last": "#101010" })),
        (
            SchemeSlot::Light1,
            Color::rgb(Rgb(0xFA, 0xFA, 0xFA)).with(tx("lumMod", 0.75)),
            json!({ "rgb": "#FAFAFA", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}] }),
        ),
        (SchemeSlot::Dark2, Color::preset("lightGray"), json!({ "preset": "lightGray" })),
        (SchemeSlot::Light2, Color::gray(0.5), json!({ "gray": 0.5 })),
        (SchemeSlot::Accent1, Color::rgb_float(0.25, 0.5, 1.5), json!({ "rgbFloat": [0.25, 0.5, 1.5] })),
        (SchemeSlot::Accent2, Color::cmyk(0.1, 0.5, 0.9, 0.2).with_alpha(0.5), json!({ "cmyk": [0.1, 0.5, 0.9, 0.2], "alpha": 0.5 })),
        (SchemeSlot::Accent3, Color::lab(53.2, 80.1, 67.2), json!({ "lab": [53.2, 80.1, 67.2] })),
        (
            SchemeSlot::Accent4,
            Color::spot("PANTONE 185 C", Color::cmyk(0.05, 0.91, 0.76, 0.1)),
            json!({ "spot": "PANTONE 185 C", "fallback": { "cmyk": [0.05, 0.91, 0.76, 0.1] } }),
        ),
        (SchemeSlot::Accent5, Color::auto(), json!({ "auto": true })),
        (SchemeSlot::Accent6, Color::index(1), json!({ "index": 1 })),
        (SchemeSlot::Hyperlink, Color::by_layer(), json!({ "byLayer": true })),
        (SchemeSlot::FollowedHyperlink, Color::by_block(), json!({ "byBlock": true })),
    ];
    let m = Arc::make_mut(&mut p.masters[0]);
    for (slot, colour, _) in &colours {
        m.theme.colors.set(*slot, colour.clone());
    }
    let content = content(&p);
    let master = objects(&content, "Master").into_iter().map(|(_, o)| o).next().unwrap_or_else(|| panic!("a master"));
    for (slot, _, stored) in &colours {
        assert_eq!(master["theme"]["colors"][slot.name()], *stored, "{}", slot.name());
    }
    assert!(master["theme"].get("systemColors").is_none(), "{}", master["theme"]);
    let bytes = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    let q = kslide::decode(&bytes).unwrap_or_else(|error| panic!("load: {error}"));
    assert_eq!(q.masters[0].theme.colors, p.masters[0].theme.colors);
}

/// A line spacing of at least n points is stored `{"atLeast": n}` beside a number of lines and
/// `{"points": n}`, and reads back as written.
#[test]
fn an_at_least_line_spacing_is_stored_and_read_back() {
    let mut p = slide_file();
    let mut s = shape(&mut p, "Text", 40.0);
    let para = |line_spacing: Spacing| Paragraph {
        props: ParaProps { line_spacing: Some(line_spacing), ..Default::default() },
        runs: vec![Run::with("Line", RunProps::default())],
        ..Default::default()
    };
    s.text = Some(TextBody {
        paragraphs: vec![para(Spacing::AtLeast { value: 14.0 }), para(Spacing::Points { value: 18.0 }), para(Spacing::Lines { value: 1.5 })],
        ..Default::default()
    });
    Arc::make_mut(&mut p.slides[0]).shapes.push(s);
    let content = content(&p);
    let shape = object_named(&content, "Shape", "Text");
    let body = &content["objects"][shape["text"].as_str().unwrap_or_else(|| panic!("a text body: {shape}"))];
    let spacings: Vec<&Value> = body["paragraphs"]
        .as_array()
        .unwrap_or_else(|| panic!("paragraphs: {body}"))
        .iter()
        .map(|id| &content["objects"][id.as_str().unwrap_or_default()]["props"]["lineSpacing"])
        .collect();
    assert_eq!(spacings, [&json!({ "atLeast": 14 }), &json!({ "points": 18 }), &json!(1.5)], "{body}");
    let bytes = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    let q = kslide::decode(&bytes).unwrap_or_else(|error| panic!("load: {error}"));
    let body = |f: &SlideFile| f.slides[0].shapes.iter().find(|s| s.name == "Text").and_then(|s| s.text.clone());
    assert_eq!(
        body(&q).map(|b| b.paragraphs.iter().map(|p| p.props.line_spacing).collect::<Vec<_>>()),
        body(&p).map(|b| b.paragraphs.iter().map(|p| p.props.line_spacing).collect::<Vec<_>>())
    );
}

/// The effects a stored animation may name are the ones the kit plays, in the gallery's order.
#[test]
fn the_schema_names_every_animation_effect() {
    let schema: Value = serde_json::from_str(include_str!("../model/schema.json")).unwrap_or_else(|error| panic!("{error}"));
    let effects: Vec<&str> = kition_slide_model::anim::ANIMATIONS.iter().map(|effect| effect.0).collect();
    assert_eq!(schema["types"]["Animation"]["fields"]["props"]["members"]["effect"]["values"], json!(effects));
}
