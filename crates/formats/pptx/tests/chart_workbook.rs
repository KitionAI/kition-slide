//! A chart made or whose data were edited is saved with a workbook of its data, which its series
//! name (`c:externalData`), so Edit Data opens them as cells; an unchanged chart
//! keeps the workbook it came with.

use std::io::{Cursor, Read};
use std::sync::Arc;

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
