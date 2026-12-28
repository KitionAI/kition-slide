//! A chart made or whose data were edited is saved with a workbook of its data, which its series
//! name (`c:externalData`), so Edit Data opens them as cells; an unchanged chart
//! keeps the workbook it came with.

mod common;

use std::io::{Cursor, Read};
use std::sync::Arc;

use kition_office_core::original::Source;
use kition_slide_model::chart::{Chart, NumberData, PlotKind, SeriesExt};
use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideFile};

fn parts_like(bytes: &[u8], like: &str) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).unwrap();
    let names: Vec<String> = z.file_names().filter(|n| n.contains(like)).map(str::to_string).collect();
    names
        .into_iter()
        .map(|n| {
            let mut b = Vec::new();
            z.by_name(&n).unwrap().read_to_end(&mut b).unwrap();
            (n, b)
        })
        .collect()
}

fn sheet_of(book: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(Cursor::new(book.to_vec())).unwrap();
    let mut s = String::new();
    z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

fn chart_of(p: &SlideFile) -> &Chart {
    p.slides[0].shapes.iter().find_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some(c.as_ref()) } else { None }).unwrap()
}

#[test]
fn new_and_edited_charts_are_saved_with_a_workbook_of_their_data() {
    let mut pres = SlideFile::default();
    let mut chart = kition_slide_model::chart::sample(PlotKind::Column);
    chart.categories = vec!["North".into(), "South".into()];
    chart.series.truncate(1);
    chart.series[0].name = kition_slide_model::chart::SeriesName::Text("Sales".into());
    chart.series[0].values = NumberData::Values(vec![Some(3.0), Some(4.0)]);
    Arc::make_mut(&mut pres.slides[0]).shapes = vec![Shape { id: ShapeId(900), kind: ShapeKind::Chart(Box::new(chart)), ..Default::default() }];
    let bytes = kition_slide_pptx::export(&pres).unwrap();
    let part = String::from_utf8(parts_like(&bytes, "ppt/charts/chart1.xml").remove(0).1).unwrap();
    assert!(part.contains("<c:externalData") && part.contains("<c:f>Sheet1!$B$2:$B$3</c:f>"), "{part}");
    let rels = String::from_utf8(parts_like(&bytes, "ppt/charts/_rels/chart1.xml.rels").remove(0).1).unwrap();
    assert!(rels.contains("relationships/package") && rels.contains("../embeddings/"), "{rels}");
    let books = parts_like(&bytes, "ppt/embeddings/");
    assert_eq!(books.len(), 1);
    let sheet = sheet_of(&books[0].1);
    assert!(sheet.contains("North") && sheet.contains("Sales") && sheet.contains("<v>4</v>"), "{sheet}");

    // Reopened unchanged, it keeps its workbook; with its data edited, it gets a new one.
    let back = kition_slide_pptx::import(&bytes).unwrap();
    assert_eq!(chart_of(&back).series[0].vals(), vec![Some(3.0), Some(4.0)]);
    let same = kition_slide_pptx::export(&back).unwrap();
    assert_eq!(parts_like(&same, "ppt/embeddings/").len(), 1);
    let mut edited = back.clone();
    if let ShapeKind::Chart(c) = &mut Arc::make_mut(&mut edited.slides[0]).shapes[0].kind {
        c.series[0].values = NumberData::Values(vec![Some(30.0), Some(40.0)]);
    }
    let again = kition_slide_pptx::export(&edited).unwrap();
    let books = parts_like(&again, "ppt/embeddings/");
    assert_eq!(books.len(), 1, "{:?}", books.iter().map(|b| &b.0).collect::<Vec<_>>());
    let sheet = sheet_of(&books[0].1);
    assert!(sheet.contains("<v>40</v>") && !sheet.contains("<v>4</v>"), "{sheet}");
    let rels = String::from_utf8(parts_like(&again, "ppt/charts/_rels/chart1.xml.rels").remove(0).1).unwrap();
    assert_eq!(rels.matches("relationships/package").count(), 1, "{rels}");
    assert_eq!(chart_of(&kition_slide_pptx::import(&again).unwrap()).series[0].vals(), vec![Some(30.0), Some(40.0)]);
}

/// What each chart part of a package names, by the parts' paths from the chart.
fn named_by_charts(bytes: &[u8]) -> Vec<String> {
    parts_like(bytes, "ppt/charts/_rels/")
        .iter()
        .flat_map(|(_, x)| {
            String::from_utf8_lossy(x).split("Target=\"").skip(1).filter_map(|t| t.split('"').next()).map(str::to_string).collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn a_copied_chart_is_saved_with_parts_of_its_own() {
    // A chart with a workbook of its data and, as PowerPoint writes it, a style and a colour
    // style part.
    let mut pres = SlideFile::default();
    let mut chart = kition_slide_model::chart::sample(PlotKind::Column);
    for (rel, root) in [("chartStyle", "chartStyle"), ("chartColorStyle", "colorStyle")] {
        let part = format!(r#"<cs:{root} xmlns:cs="http://schemas.microsoft.com/office/drawing/2012/chartStyle"/>"#);
        let media = pres.add_media("", "application/xml", part.into_bytes());
        let rel_type = format!("http://schemas.microsoft.com/office/2011/relationships/{rel}");
        chart.kept.rels.push(kition_slide_model::KeptRel { id: format!("rId{}", media.key()), rel_type, media: media.key(), rels: vec![] });
    }
    Arc::make_mut(&mut pres.slides[0]).shapes = vec![Shape { id: ShapeId(900), kind: ShapeKind::Chart(Box::new(chart)), ..Default::default() }];
    // Read back, the chart keeps those parts as media items, which a copy of the chart names too.
    let mut deck = kition_slide_pptx::import(&kition_slide_pptx::export(&pres).unwrap()).unwrap();
    assert_eq!(chart_of(&deck).kept.rels.len(), 3);
    let slide = Arc::make_mut(&mut deck.slides[0]);
    let mut copy = slide.shapes.iter().find(|s| matches!(s.kind, ShapeKind::Chart(_))).unwrap().clone();
    copy.id = ShapeId(901);
    slide.shapes.push(copy);
    // PowerPoint does not open a file in which two charts name one of these parts.
    let distinct = |bytes: &[u8]| {
        let named = named_by_charts(bytes);
        assert_eq!(named.len(), 6, "{named:?}");
        assert_eq!(named.iter().collect::<std::collections::HashSet<_>>().len(), 6, "{named:?}");
    };
    let bytes = kition_slide_pptx::export(&deck).unwrap();
    distinct(&bytes);
    // And so it stays, saved again.
    distinct(&kition_slide_pptx::export(&kition_slide_pptx::import(&bytes).unwrap()).unwrap());
}

const STYLE: &str = "application/vnd.ms-office.chartstyle+xml";
const COLORS: &str = "application/vnd.ms-office.chartcolorstyle+xml";
const BOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// A chart with a workbook, two style parts and a drawing over the chart.
fn file_with_a_chart() -> Vec<u8> {
    let mut pres = SlideFile::default();
    let mut chart = kition_slide_model::chart::sample(PlotKind::Column);
    for (rel, root, content_type) in [("chartStyle", "chartStyle", STYLE), ("chartColorStyle", "colorStyle", COLORS)] {
        let part = format!(r#"<cs:{root} xmlns:cs="http://schemas.microsoft.com/office/drawing/2012/chartStyle"/>"#);
        let media = pres.add_media("", content_type, part.into_bytes());
        let rel_type = format!("http://schemas.microsoft.com/office/2011/relationships/{rel}");
        chart.kept.rels.push(kition_slide_model::KeptRel { id: format!("rId{}", media.key()), rel_type, media: media.key(), rels: vec![] });
    }
    Arc::make_mut(&mut pres.slides[0]).shapes = vec![Shape { id: ShapeId(900), kind: ShapeKind::Chart(Box::new(chart)), ..Default::default() }];
    common::repack(&kition_slide_pptx::export(&pres).unwrap(), |parts| {
        for (name, data) in parts.iter_mut() {
            let (end, more) = match name.as_str() {
                "ppt/charts/chart1.xml" => ("</c:chartSpace>", r#"<c:userShapes r:id="rId90"/>"#),
                "ppt/charts/_rels/chart1.xml.rels" => (
                    "</Relationships>",
                    r#"<Relationship Id="rId90" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartUserShapes" Target="../drawings/drawing1.xml"/>"#,
                ),
                "[Content_Types].xml" => (
                    "</Types>",
                    r#"<Override PartName="/ppt/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chartshapes+xml"/>"#,
                ),
                _ => continue,
            };
            let text = String::from_utf8(data.clone()).unwrap();
            assert_eq!(text.matches(end).count(), 1, "{name}");
            *data = text.replace(end, &format!("{more}{end}")).into_bytes();
        }
        let drawing = r#"<c:userShapes xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"/>"#;
        parts.push(("ppt/drawings/drawing1.xml".into(), drawing.as_bytes().to_vec()));
    })
}

/// The content type a package gives the part `name`.
fn type_of(package: &common::Parts, name: &str) -> String {
    let types = String::from_utf8(package.iter().find(|(n, _)| n == "[Content_Types].xml").unwrap().1.clone()).unwrap();
    let said =
        |mark: String| types.split(&mark).nth(1).map(|rest| rest.split("ContentType=\"").nth(1).unwrap().split('"').next().unwrap().to_owned());
    let by_name = said(format!("PartName=\"/{name}\""));
    by_name.or_else(|| said(format!("Extension=\"{}\"", name.rsplit('.').next().unwrap()))).unwrap_or_else(|| panic!("{name}: {types}"))
}

/// A copy of a chart put before it is written before it, and still takes nothing of the chart's: in
/// the file saved over the one it was read from, the chart, its drawing, its workbook and its
/// styles are the bytes they were under the names they had, and each copy has parts of its own.
#[test]
fn a_copy_put_before_its_chart_leaves_the_chart_as_the_file_has_it() {
    let mut file = file_with_a_chart();
    let original = common::parts(&file);
    let of_the_chart: Vec<_> = original
        .iter()
        .filter(|(name, _)| ["ppt/charts/", "ppt/embeddings/", "ppt/drawings/"].iter().any(|folder| name.starts_with(folder)))
        .cloned()
        .collect();
    assert_eq!(of_the_chart.len(), 6, "a chart, its relationships, its workbook, its two styles and its drawing");
    let book = &of_the_chart.iter().find(|(name, _)| name.starts_with("ppt/embeddings/")).unwrap().1;

    let (mut now, mut names) = kition_slide_pptx::import_named(&file).unwrap();
    // The first save has a copy of the slide before it, the second a copy of the chart below it, too.
    for charts in [2, 3] {
        let was = now.clone();
        if charts == 2 {
            let id = now.alloc_slide_id();
            let mut copy = now.slides[0].clone();
            Arc::make_mut(&mut copy).id = id;
            now.slides.insert(0, copy);
        } else {
            let shapes = &mut Arc::make_mut(&mut now.slides[1]).shapes;
            let at = shapes.iter().position(|shape| matches!(shape.kind, ShapeKind::Chart(_))).unwrap();
            let copy = Shape { id: ShapeId(901), ..shapes[at].clone() };
            shapes.insert(at, copy);
        }
        let source = Source::read(names.format(), file, ());
        (file, names) = kition_slide_pptx::export_over(&now, &was, source.file().unwrap(), &names, "pptx").unwrap();

        let saved = common::parts(&file);
        for (name, data) in &of_the_chart {
            let is = saved.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}"));
            assert!(is.1 == *data, "{name}: {}", String::from_utf8_lossy(&is.1));
        }
        let rels: Vec<String> = saved
            .iter()
            .filter(|(name, _)| name.starts_with("ppt/charts/_rels/"))
            .map(|(_, data)| String::from_utf8(data.clone()).unwrap())
            .collect();
        assert_eq!(rels.len(), charts);
        let mut taken = std::collections::HashSet::new();
        for rels in &rels {
            for (kind, content_type) in [("/package", BOOK), ("/chartStyle", STYLE), ("/chartColorStyle", COLORS)] {
                let rel = rels.split("<Relationship ").find(|rel| rel.contains(&format!("{kind}\""))).unwrap_or_else(|| panic!("no {kind}: {rels}"));
                let target = rel.split("Target=\"").nth(1).unwrap().split('"').next().unwrap();
                let part = target.strip_prefix("../").map_or_else(|| format!("ppt/charts/{target}"), |rest| format!("ppt/{rest}"));
                let data = &saved.iter().find(|(name, _)| *name == part).unwrap_or_else(|| panic!("no {part}")).1;
                assert_eq!(type_of(&saved, &part), content_type, "{part}");
                assert!(kind != "/package" || data == book, "{part}");
                assert!(taken.insert(part.clone()), "two charts name {part}");
            }
        }
        // Read again, every chart shows its data.
        let back = kition_slide_pptx::import(&file).unwrap();
        let shown = back.slides.iter().flat_map(|slide| &slide.shapes).filter_map(|shape| match &shape.kind {
            ShapeKind::Chart(chart) => Some(chart.series.iter().map(|series| series.vals()).collect::<Vec<_>>()),
            _ => None,
        });
        let shown: Vec<_> = shown.collect();
        assert!(shown.len() == charts && shown.iter().all(|values| *values == shown[0]), "{shown:?}");
    }
}

#[test]
fn chart_drawings_survive_a_new_package() {
    let drawing = "ppt/drawings/drawing1.xml";
    let picture = common::png(36);
    let original = common::repack(&file_with_a_chart(), |parts| {
        let xml = r#"<cdr:userShapes xmlns:cdr="http://schemas.openxmlformats.org/drawingml/2006/chartDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <cdr:relSizeAnchor><cdr:pic><cdr:blipFill><a:blip r:embed="rId7"/></cdr:blipFill></cdr:pic></cdr:relSizeAnchor>
</cdr:userShapes>"#;
        parts.iter_mut().find(|(name, _)| name == drawing).unwrap().1 = xml.into();
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/figure.png"/></Relationships>"#;
        parts.push(("ppt/drawings/_rels/drawing1.xml.rels".into(), rels.into()));
        parts.push(("ppt/media/figure.png".into(), picture.clone()));
    });
    let data = common::text(&original, drawing);
    let mut doc = kition_slide_pptx::import(&original).unwrap();
    for _ in 0..2 {
        let bytes = kition_slide_pptx::export(&doc).unwrap();
        let chart = common::text(&bytes, "ppt/charts/chart1.xml");
        let id = chart.split_once("<c:userShapes r:id=\"").unwrap().1.split('"').next().unwrap();
        let rels = common::text(&bytes, "ppt/charts/_rels/chart1.xml.rels");
        let rel = rels.split("<Relationship ").find(|rel| rel.contains(&format!("Id=\"{id}\""))).unwrap();
        assert!(rel.contains("/chartUserShapes\"") && rel.contains("../drawings/drawing1.xml"), "{rel}");
        assert_eq!(common::text(&bytes, drawing), data);
        let child = common::text(&bytes, "ppt/drawings/_rels/drawing1.xml.rels");
        assert!(child.contains("Id=\"rId7\"") && child.contains("../media/figure.png"), "{child}");
        assert!(common::parts(&bytes).iter().any(|(name, data)| name == "ppt/media/figure.png" && data == &picture));
        assert_eq!(type_of(&common::parts(&bytes), drawing), "application/vnd.openxmlformats-officedocument.drawingml.chartshapes+xml");
        doc = kition_slide_pptx::import(&bytes).unwrap();
    }
    let broken = common::repack(&original, |parts| parts.retain(|(name, _)| name != drawing));
    let why = kition_slide_pptx::import(&broken).expect_err("missing drawing").to_string();
    assert!(why.contains("drawing") && why.contains("chart1.xml"), "{why}");
}
