//! Parts Kition does not model are written back byte for byte (S6, owner 2026-12-03): custom XML
//! data with its properties part, a revision log the presentation names, an add-in's part the
//! package names; and a smart graphic's diagram parts while its group is as read.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::{Cursor, Read, Write};

use kition_slide_model::defaults;

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            (f.name().to_string(), data)
        })
        .collect()
}

fn entry(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    entries(bytes).into_iter().find(|(n, _)| n == name).map(|(_, d)| d)
}

fn text(bytes: &[u8], name: &str) -> String {
    String::from_utf8(entry(bytes, name).unwrap_or_else(|| panic!("no {name}"))).unwrap()
}

/// `bytes` with `edit` applied to each entry and `extra` entries added.
fn repack(bytes: &[u8], edit: impl Fn(&str, Vec<u8>) -> Vec<u8>, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, data) in entries(bytes) {
        out.start_file(name.as_str(), options).unwrap();
        out.write_all(&edit(&name, data)).unwrap();
    }
    for (name, data) in extra {
        out.start_file(*name, options).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn insert_before(data: Vec<u8>, end: &str, add: &str) -> Vec<u8> {
    let s = String::from_utf8(data).unwrap();
    s.replacen(end, &format!("{add}{end}"), 1).into_bytes()
}

const ITEM: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\r\n<b:Sources xmlns:b=\"http://schemas.openxmlformats.org/officeDocument/2006/bibliography\" SelectedStyle=\"\"/>";
const ITEM_PROPS: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\r\n<ds:datastoreItem ds:itemID=\"{0B2E43C5-6C02-4F57-8FD0-3C5C5C1A2B3D}\" xmlns:ds=\"http://schemas.openxmlformats.org/officeDocument/2006/customXml\"><ds:schemaRefs/></ds:datastoreItem>";
const ITEM_RELS: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps\" Target=\"itemProps1.xml\"/></Relationships>";
const REVISION: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<p188:revInfo xmlns:p188=\"http://schemas.microsoft.com/office/powerpoint/2018/8/main\"><p188:revLst/></p188:revInfo>";
const ADDIN: &[u8] = &[0, 1, 2, 3, 254, 255, 7, 7];

/// A package written by Kition with three parts it does not model added, as another program would.
fn package_with_unknown_parts() -> Vec<u8> {
    let p = defaults::new_slide_file(None);
    let bytes = kition_slide_pptx::export(&p).unwrap();
    repack(
        &bytes,
        |name, data| match name {
            "[Content_Types].xml" => insert_before(
                data,
                "</Types>",
                "<Override PartName=\"/customXml/itemProps1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.customXmlProperties+xml\"/><Override PartName=\"/ppt/revisionInfo.xml\" ContentType=\"application/vnd.ms-powerpoint.revisioninfo+xml\"/><Default Extension=\"bin\" ContentType=\"application/x-addin\"/>",
            ),
            "ppt/_rels/presentation.xml.rels" => insert_before(
                data,
                "</Relationships>",
                "<Relationship Id=\"rId90\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml\" Target=\"../customXml/item1.xml\"/><Relationship Id=\"rId91\" Type=\"http://schemas.microsoft.com/office/2015/10/relationships/revisionInfo\" Target=\"revisionInfo.xml\"/>",
            ),
            "_rels/.rels" => insert_before(
                data,
                "</Relationships>",
                "<Relationship Id=\"rId90\" Type=\"http://example.com/relationships/addin\" Target=\"addin/state.bin\"/>",
            ),
            _ => data,
        },
        &[
            ("customXml/item1.xml", ITEM),
            ("customXml/itemProps1.xml", ITEM_PROPS),
            ("customXml/_rels/item1.xml.rels", ITEM_RELS),
            ("ppt/revisionInfo.xml", REVISION),
            ("addin/state.bin", ADDIN),
        ],
    )
}

#[test]
fn parts_kition_does_not_model_are_written_back_byte_for_byte() {
    let input = package_with_unknown_parts();
    let p = kition_slide_pptx::import(&input).unwrap();
    assert_eq!(p.kept_parts.len(), 4, "item, its properties, the revision log and the add-in's part: {:?}", p.kept_parts);
    let out = kition_slide_pptx::export(&p).unwrap();
    for (name, bytes) in [
        ("customXml/item1.xml", ITEM),
        ("customXml/itemProps1.xml", ITEM_PROPS),
        ("customXml/_rels/item1.xml.rels", ITEM_RELS),
        ("ppt/revisionInfo.xml", REVISION),
        ("addin/state.bin", ADDIN),
    ] {
        assert_eq!(entry(&out, name).as_deref(), Some(bytes), "{name} is written back as read");
    }
    let pres = text(&out, "ppt/_rels/presentation.xml.rels");
    assert!(pres.contains("relationships/customXml\" Target=\"../customXml/item1.xml\""), "{pres}");
    assert!(pres.contains("relationships/revisionInfo\" Target=\"revisionInfo.xml\""), "{pres}");
    let root = text(&out, "_rels/.rels");
    assert!(root.contains("Type=\"http://example.com/relationships/addin\" Target=\"addin/state.bin\""), "{root}");
    let types = text(&out, "[Content_Types].xml");
    assert!(
        types
            .contains("PartName=\"/customXml/itemProps1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.customXmlProperties+xml\""),
        "{types}"
    );
    assert!(types.contains("PartName=\"/ppt/revisionInfo.xml\" ContentType=\"application/vnd.ms-powerpoint.revisioninfo+xml\""), "{types}");
    // Read again, the same parts; written again, the same bytes.
    let again = kition_slide_pptx::import(&out).unwrap();
    assert_eq!(again.kept_parts.len(), 4);
    assert_eq!(kition_slide_pptx::export(&again).unwrap(), out, "a second save writes the same package");
}

#[test]
fn a_thumbnail_and_signatures_are_not_kept() {
    let p = defaults::new_slide_file(None);
    let bytes = kition_slide_pptx::export(&p).unwrap();
    let input = repack(
        &bytes,
        |name, data| match name {
            "_rels/.rels" => insert_before(
                data,
                "</Relationships>",
                "<Relationship Id=\"rId90\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail\" Target=\"docProps/thumbnail.jpeg\"/><Relationship Id=\"rId91\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin\" Target=\"_xmlsignatures/origin.sigs\"/>",
            ),
            _ => data,
        },
        &[("docProps/thumbnail.jpeg", &[0xff, 0xd8, 0xff]), ("_xmlsignatures/origin.sigs", b"")],
    );
    let p = kition_slide_pptx::import(&input).unwrap();
    assert!(p.kept_parts.is_empty(), "{:?}", p.kept_parts);
}

const DGM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const DATA: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<dgm:dataModel xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><dgm:ptLst><dgm:pt modelId=\"{N1}\"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:p><a:r><a:t>Node</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst><dgm:extLst><a:ext uri=\"http://schemas.microsoft.com/office/drawing/2008/diagram\"><dsp:dataModelExt xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\" relId=\"rId66\" minVer=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"/></a:ext></dgm:extLst></dgm:dataModel>";
const LAYOUT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<dgm:layoutDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"urn:example/layout\"/>";
const STYLE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<dgm:styleDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"urn:example/style\"/>";
const COLORS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<dgm:colorsDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"urn:example/colors\"/>";
const DRAWING: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<dsp:drawing xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/><dsp:sp modelId=\"{N1}\"><dsp:nvSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"914400\" cy=\"914400\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></dsp:spPr><dsp:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Node</a:t></a:r></a:p></dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>";

/// A package with a smart graphic on its first slide whose data part names its drawing `rId66`.
fn package_with_smart_graphic() -> Vec<u8> {
    let mut p = defaults::new_slide_file(None);
    if p.slides.is_empty() {
        let layout = p.masters[0].layouts[0].id;
        let s = defaults::new_slide(&mut p, layout);
        p.slides.push(std::sync::Arc::new(s));
    }
    let bytes = kition_slide_pptx::export(&p).unwrap();
    let ct = "application/vnd.openxmlformats-officedocument.drawingml.";
    repack(
        &bytes,
        |name, data| match name {
            "[Content_Types].xml" => insert_before(
                data,
                "</Types>",
                &format!(
                    "<Override PartName=\"/ppt/diagrams/data1.xml\" ContentType=\"{ct}diagramData+xml\"/><Override PartName=\"/ppt/diagrams/layout1.xml\" ContentType=\"{ct}diagramLayout+xml\"/><Override PartName=\"/ppt/diagrams/quickStyle1.xml\" ContentType=\"{ct}diagramStyle+xml\"/><Override PartName=\"/ppt/diagrams/colors1.xml\" ContentType=\"{ct}diagramColors+xml\"/><Override PartName=\"/ppt/diagrams/drawing1.xml\" ContentType=\"application/vnd.ms-office.drawingml.diagramDrawing+xml\"/>"
                ),
            ),
            "ppt/slides/_rels/slide1.xml.rels" => {
                let rt = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
                insert_before(
                    data,
                    "</Relationships>",
                    &format!(
                        "<Relationship Id=\"rId61\" Type=\"{rt}diagramData\" Target=\"../diagrams/data1.xml\"/><Relationship Id=\"rId62\" Type=\"{rt}diagramLayout\" Target=\"../diagrams/layout1.xml\"/><Relationship Id=\"rId63\" Type=\"{rt}diagramQuickStyle\" Target=\"../diagrams/quickStyle1.xml\"/><Relationship Id=\"rId64\" Type=\"{rt}diagramColors\" Target=\"../diagrams/colors1.xml\"/><Relationship Id=\"rId66\" Type=\"http://schemas.microsoft.com/office/2007/relationships/diagramDrawing\" Target=\"../diagrams/drawing1.xml\"/>"
                    ),
                )
            }
            "ppt/slides/slide1.xml" => insert_before(
                data,
                "</p:spTree>",
                &format!(
                    "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"40\" name=\"Diagram 1\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"914400\" y=\"914400\"/><a:ext cx=\"914400\" cy=\"914400\"/></p:xfrm><a:graphic><a:graphicData uri=\"{DGM}\"><dgm:relIds xmlns:dgm=\"{DGM}\" r:dm=\"rId61\" r:lo=\"rId62\" r:qs=\"rId63\" r:cs=\"rId64\"/></a:graphicData></a:graphic></p:graphicFrame>"
                ),
            ),
            _ => data,
        },
        &[
            ("ppt/diagrams/data1.xml", DATA.as_bytes()),
            ("ppt/diagrams/layout1.xml", LAYOUT.as_bytes()),
            ("ppt/diagrams/quickStyle1.xml", STYLE.as_bytes()),
            ("ppt/diagrams/colors1.xml", COLORS.as_bytes()),
            ("ppt/diagrams/drawing1.xml", DRAWING.as_bytes()),
        ],
    )
}

#[test]
fn a_smart_graphics_diagram_parts_are_written_back_byte_for_byte() {
    let input = package_with_smart_graphic();
    let p = kition_slide_pptx::import(&input).unwrap();
    assert!(p.slides[0].shapes.iter().any(|s| s.diagram.is_some()), "the smart graphic is read as a group with its diagram");
    let out = kition_slide_pptx::export(&p).unwrap();
    let diagrams: Vec<(String, Vec<u8>)> = entries(&out).into_iter().filter(|(n, _)| n.starts_with("ppt/diagrams/")).collect();
    assert_eq!(diagrams.len(), 5, "{:?}", diagrams.iter().map(|(n, _)| n).collect::<Vec<_>>());
    for part in [DATA, LAYOUT, STYLE, COLORS, DRAWING] {
        assert!(diagrams.iter().any(|(_, d)| d == part.as_bytes()), "a diagram part is written back as read:\n{part}");
    }
    let rels = text(&out, "ppt/slides/_rels/slide1.xml.rels");
    assert!(rels.split("<Relationship ").any(|r| r.contains("Id=\"rId66\"") && r.contains("diagramDrawing")), "{rels}");
}

#[test]
fn copied_diagrams_have_separate_parts() {
    use std::sync::Arc;
    let mut p = kition_slide_pptx::import(&package_with_smart_graphic()).unwrap();
    let shapes = &mut Arc::make_mut(&mut p.slides[0]).shapes;
    let diagram = shapes.iter().find(|s| s.diagram.is_some()).unwrap().clone();
    for id in [91, 92] {
        let mut copy = diagram.clone();
        copy.id = kition_slide_model::ShapeId(id);
        shapes.push(copy);
    }
    let saved = kition_slide_pptx::export(&p).unwrap();
    let back = kition_slide_pptx::import(&saved).unwrap();
    let diagrams: Vec<_> = back.slides[0].shapes.iter().filter_map(|s| s.diagram.as_ref()).collect();
    assert_eq!(diagrams.len(), 3);
    let mut used = std::collections::HashSet::new();
    for diagram in diagrams {
        assert_eq!(diagram.parts.len(), 4);
        for part in diagram.parts.iter().chain([diagram.drawing.as_ref().unwrap()]) {
            assert!(used.insert(part.media.clone()), "shared {}", part.rel_type);
        }
    }
}

#[test]
fn custom_table_styles_survive_a_save_and_another_style() {
    use kition_office_core::original::Source;
    use kition_slide_model::{Shape, ShapeId, ShapeKind, Table};
    use std::sync::Arc;
    let style = "{ABCDEF00-0000-0000-0000-000000000000}";
    let custom = format!(
        r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" def="{style}">
  <a:tblStyle styleId="{style}" styleName="Custom">
    <a:wholeTbl><a:tcStyle><a:fill><a:solidFill><a:srgbClr val="873456"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>
    <a:firstRow><a:tcStyle><a:fill><a:blipFill><a:blip r:embed="rId9"/></a:blipFill></a:fill></a:tcStyle></a:firstRow>
  </a:tblStyle>
</a:tblStyleLst>"#
    );
    let table = |id, name: &str| {
        let mut table = Table::new(2, 2, 180.0, 24.0);
        table.style = name.into();
        Shape { id: ShapeId(id), kind: ShapeKind::Table(table), ..Default::default() }
    };
    let mut p = defaults::new_slide_file(None);
    Arc::make_mut(&mut p.slides[0]).shapes = vec![table(90, style)];
    let path = "ppt/tableStyles.xml";
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#;
    let mut picture = Cursor::new(Vec::new());
    image::RgbImage::new(2, 2).write_to(&mut picture, image::ImageFormat::Png).unwrap();
    let file = repack(
        &kition_slide_pptx::export(&p).unwrap(),
        |name, data| if name == path { custom.as_bytes().to_vec() } else { data },
        &[("ppt/_rels/tableStyles.xml.rels", rels.as_bytes()), ("ppt/media/image1.png", picture.get_ref())],
    );
    let (base, names) = kition_slide_pptx::import_named(&file).unwrap();
    let source = Source::read(names.format(), file, ());
    let mut p = base.clone();
    Arc::make_mut(&mut p.slides[0]).name = "Summary".into();
    let (over, _) = kition_slide_pptx::export_over(&p, &base, source.file().unwrap(), &names, "pptx").unwrap();
    assert_eq!(text(&over, path), custom);
    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_eq!(text(&saved, path), custom);
    assert_eq!(text(&saved, "ppt/_rels/tableStyles.xml.rels"), rels);
    assert_eq!(entry(&saved, "ppt/media/image1.png").unwrap(), picture.into_inner());
    assert!(text(&saved, "ppt/slides/slide1.xml").contains(style));
    assert_eq!(text(&saved, "ppt/_rels/presentation.xml.rels").matches("/tableStyles\"").count(), 1);
    Arc::make_mut(&mut p.slides[0]).shapes.push(table(91, "light2Accent3"));
    let both = kition_slide_pptx::export(&p).unwrap();
    let styles = text(&both, path);
    assert!(styles.contains("873456") && styles.contains(style));
    assert_eq!(styles.matches("styleId=").count(), 2);
    let back = kition_slide_pptx::import(&both).unwrap();
    assert_eq!(text(&kition_slide_pptx::export(&back).unwrap(), path), styles);
}

#[test]
fn diagram_links_follow_edits() {
    use kition_slide_model::text::{Action, Hyperlink};
    use std::sync::Arc;
    let mut deck = kition_slide_pptx::import(&package_with_smart_graphic()).unwrap();
    let url =
        |name: &str| Hyperlink { action: Action::Url { url: format!("https://example.org/{name}") }, tooltip: name.into(), highlight_click: false };
    for (click, hover) in [(Some(url("first")), None), (Some(url("second")), Some(url("over"))), (None, None)] {
        let shape = Arc::make_mut(&mut deck.slides[0]).shapes.iter_mut().find(|s| s.diagram.is_some()).unwrap();
        shape.click = click.clone();
        shape.hover = hover.clone();
        let file = kition_slide_pptx::export(&deck).unwrap();
        let rels = text(&file, "ppt/slides/_rels/slide1.xml.rels");
        assert_eq!(rels.matches("https://example.org/").count(), usize::from(click.is_some()) + usize::from(hover.is_some()));
        deck = kition_slide_pptx::import(&file).unwrap();
        let shape = deck.slides[0].shapes.iter().find(|s| s.diagram.is_some()).unwrap();
        assert_eq!((&shape.click, &shape.hover), (&click, &hover));
    }
}
