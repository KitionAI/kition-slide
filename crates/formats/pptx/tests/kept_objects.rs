//! An object the reader does not model is kept whole: every form its file gives it
//! (`mc:AlternateContent`) and the parts they name, shown as the picture given to other readers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::sync::Arc;

use common::{Parts, parts, png, repack, text};
use kition_slide_geom::Xfrm;
use kition_slide_model::{Shape, ShapeKind, SlideFile};

const SLIDE: &str = "ppt/slides/slide1.xml";
const RELS: &str = "ppt/slides/_rels/slide1.xml.rels";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CHART_EX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";

const PICTURE: &str = r#"<p:pic><p:nvPicPr><p:cNvPr id="4" name="Funnel"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId71"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"/></p:spPr></p:pic>"#;
const FUNNEL: &str = r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Funnel" descr="Sales"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chart xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex" r:id="rId70"/></a:graphicData></a:graphic></p:graphicFrame>"#;
const CHART_PART: &str = r#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData><cx:externalData xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></cx:chartData></cx:chartSpace>"#;

/// The `mc:AlternateContent` of `choice` for the readers of `requires`, and `fallback` for others.
fn alternate(requires: &str, choice: &str, fallback: &str) -> String {
    format!(r#"<mc:AlternateContent><mc:Choice Requires="{requires}">{choice}</mc:Choice>{fallback}</mc:AlternateContent>"#)
}

fn relationship(id: &str, ty: &str, target: &str) -> String {
    format!(r#"<Relationship Id="{id}" Type="{ty}" Target="{target}"/>"#)
}

fn edit(parts: &mut Parts, name: &str, change: impl Fn(&str) -> String) {
    let part = parts.iter_mut().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}"));
    part.1 = change(std::str::from_utf8(&part.1).unwrap()).into_bytes();
}

/// Two slides, `objects` on the first, which names a chart part with its workbook, a picture, an
/// ink part and the second slide.
fn deck(objects: &str) -> Vec<u8> {
    let mut p = SlideFile::default();
    Arc::make_mut(&mut p.slides[0]).shapes.clear();
    let mut second = p.slides[0].as_ref().clone();
    second.id = p.alloc_slide_id();
    p.slides.push(Arc::new(second));
    repack(&kition_slide_pptx::export(&p).unwrap(), |parts| {
        edit(parts, SLIDE, |xml| {
            let (before, _) = xml.split_once("</p:spTree>").unwrap();
            let before = before.replacen(
                "<p:sld ",
                r#"<p:sld xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:cx1="http://schemas.microsoft.com/office/drawing/2015/9/8/chartex" xmlns:pslz="http://schemas.microsoft.com/office/powerpoint/2016/slidezoom" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" "#,
                1,
            );
            format!("{before}{objects}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>")
        });
        edit(parts, RELS, |xml| {
            let rels = [
                relationship("rId70", CHART_EX, "../charts/chartEx1.xml"),
                relationship("rId71", &format!("{REL}/image"), "../media/funnel.png"),
                relationship("rId72", &format!("{REL}/slide"), "slide2.xml"),
                relationship("rId73", &format!("{REL}/customXml"), "../ink/ink1.xml"),
            ];
            xml.replace("</Relationships>", &format!("{}</Relationships>", rels.concat()))
        });
        let named =
            |rels: String| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#);
        parts.push(("ppt/charts/chartEx1.xml".into(), CHART_PART.into()));
        parts.push((
            "ppt/charts/_rels/chartEx1.xml.rels".into(),
            named(relationship("rId1", &format!("{REL}/package"), "../embeddings/book.xlsx")).into(),
        ));
        parts.push(("ppt/embeddings/book.xlsx".into(), b"the workbook".to_vec()));
        parts.push(("ppt/media/funnel.png".into(), png(9)));
        parts.push((
            "ppt/ink/ink1.xml".into(),
            br#"<i:ink xmlns:i="http://www.w3.org/2003/InkML"><i:trace>1 2, 3 4</i:trace><i:trace>5 6</i:trace></i:ink>"#.to_vec(),
        ));
        edit(parts, "[Content_Types].xml", |xml| {
            xml.replace("</Types>", r#"<Override PartName="/ppt/charts/chartEx1.xml" ContentType="application/vnd.ms-office.chartex+xml"/></Types>"#)
        });
    })
}

fn only(p: &SlideFile) -> &Shape {
    let shapes = &p.slides[0].shapes;
    assert_eq!(shapes.len(), 1, "{shapes:?}");
    &shapes[0]
}

/// The bytes of the part that relationship `id` of `part` names.
fn named(bytes: &[u8], part: &str, id: &str) -> (String, Vec<u8>) {
    let (dir, file) = part.rsplit_once('/').unwrap();
    let rels = text(bytes, &format!("{dir}/_rels/{file}.rels"));
    let rel = rels.split("<Relationship ").find(|rel| rel.contains(&format!("Id=\"{id}\""))).unwrap_or_else(|| panic!("no {id} in {rels}"));
    let target = rel.split("Target=\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap();
    let name = match target.strip_prefix("../") {
        Some(rest) => format!("ppt/{rest}"),
        None => format!("{dir}/{target}"),
    };
    let data = parts(bytes).into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no {name}")).1;
    (name, data)
}

fn attr_after<'a>(xml: &'a str, mark: &str, attr: &str) -> &'a str {
    let after = xml.split_once(mark).unwrap_or_else(|| panic!("no {mark} in {xml}")).1;
    after.split_once(&format!("{attr}=\"")).and_then(|(_, rest)| rest.split('"').next()).unwrap()
}

/// The slide has the chart in its own form with its parts, and the picture for other readers.
fn assert_funnel(bytes: &[u8]) {
    let xml = text(bytes, SLIDE);
    assert_eq!(xml.matches("<mc:AlternateContent").count(), 1, "{xml}");
    assert!(xml.contains("Requires=\"cx1\"") && xml.contains("xmlns:cx1="), "{xml}");
    let (chart, data) = named(bytes, SLIDE, attr_after(&xml, "<cx:chart ", "r:id"));
    assert_eq!(data, CHART_PART.as_bytes());
    assert!(text(bytes, "[Content_Types].xml").contains(&format!(r#"PartName="/{chart}" ContentType="application/vnd.ms-office.chartex+xml""#)));
    assert_eq!(named(bytes, &chart, "rId1").1, b"the workbook");
    assert_eq!(named(bytes, SLIDE, attr_after(&xml, "<mc:Fallback", "r:embed")).1, png(9));
}

#[test]
fn a_chart_of_an_unknown_kind_keeps_its_own_form_and_its_picture() {
    let bytes = deck(&alternate("cx1", FUNNEL, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>")));
    let p = kition_slide_pptx::import(&bytes).unwrap();
    let shape = only(&p);
    assert_eq!((shape.id.0, shape.name.as_str(), shape.alt_text.as_str()), (4, "Funnel", "Sales"));
    assert_eq!(shape.xfrm.map(|x| (x.x, x.y, x.width, x.height)), Some((10.0, 20.0, 100.0, 50.0)));
    let ShapeKind::Opaque { preview: Some(preview), label, .. } = &shape.kind else { panic!("{:?}", shape.kind) };
    assert_eq!((label.as_str(), p.media(*preview).unwrap().data.as_slice()), ("Chart", png(9).as_slice()));

    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_funnel(&saved);
    let again = kition_slide_pptx::import(&saved).unwrap();
    let kinds = |p: &SlideFile| match &only(p).kind {
        ShapeKind::Opaque { xml, label, .. } => (xml.clone(), label.clone()),
        other => panic!("{other:?}"),
    };
    let twice = kition_slide_pptx::import(&kition_slide_pptx::export(&again).unwrap()).unwrap();
    assert_eq!(kinds(&twice), kinds(&again));
}

#[test]
fn an_object_with_no_picture_for_other_readers_is_kept() {
    let p = kition_slide_pptx::import(&deck(&alternate("cx1", FUNNEL, ""))).unwrap();
    assert!(matches!(only(&p).kind, ShapeKind::Opaque { preview: None, .. }));
    let saved = kition_slide_pptx::export(&p).unwrap();
    assert!(text(&saved, SLIDE).contains("<cx:chart "));
}

#[test]
fn a_moved_object_moves_in_every_form() {
    let mut p = kition_slide_pptx::import(&deck(&alternate("cx1", FUNNEL, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>")))).unwrap();
    Arc::make_mut(&mut p.slides[0]).shapes[0].xfrm = Some(Xfrm::new(30.0, 40.0, 200.0, 100.0));
    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_funnel(&saved);
    let xml = text(&saved, SLIDE);
    assert_eq!(xml.matches(r#"<a:off x="381000" y="508000"/><a:ext cx="2540000" cy="1270000"/>"#).count(), 2, "{xml}");
}

#[test]
fn an_unknown_object_in_a_group_stays_in_it() {
    let group = format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="3" name="Both"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/><a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="635000"/></a:xfrm></p:grpSpPr>{}</p:grpSp>"#,
        alternate("cx1", FUNNEL, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>"))
    );
    let p = kition_slide_pptx::import(&deck(&group)).unwrap();
    assert!(
        matches!(&only(&p).kind, ShapeKind::Group { children, .. } if matches!(children.as_slice(), [Shape { kind: ShapeKind::Opaque { .. }, .. }]))
    );
    assert_funnel(&kition_slide_pptx::export(&p).unwrap());
}

/// A zoom into another slide keeps the link to it, and is a picture once that slide is gone.
#[test]
fn a_zoom_follows_the_slide_it_shows() {
    let second = kition_slide_pptx::import(&deck("")).unwrap().slides[1].id.0;
    let zoom = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Zoom"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/powerpoint/2016/slidezoom"><pslz:sldZm><pslz:sldZmObj sldId="{second}" cId="1"><pslz:zmPr><p166:blipFill xmlns:p166="http://schemas.microsoft.com/office/powerpoint/2016/6/main"><a:blip r:embed="rId71"/></p166:blipFill></pslz:zmPr></pslz:sldZmObj></pslz:sldZm></a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let picture = PICTURE.replace(r#"name="Funnel"/>"#, r#"name="Zoom"><a:hlinkClick r:id="rId72" action="ppaction://hlinksldjump"/></p:cNvPr>"#);
    let mut p = kition_slide_pptx::import(&deck(&alternate("pslz", &zoom, &format!("<mc:Fallback>{picture}</mc:Fallback>")))).unwrap();
    assert!(only(&p).click.is_some());
    let saved = kition_slide_pptx::export(&p).unwrap();
    let xml = text(&saved, SLIDE);
    assert!(xml.contains("<pslz:sldZmObj ") && !xml.contains("slide:"), "{xml}");
    assert_eq!(named(&saved, SLIDE, attr_after(&xml, "<a:hlinkClick ", "r:id")).0, "ppt/slides/slide2.xml");

    p.slides.remove(1);
    let saved = kition_slide_pptx::export(&p).unwrap();
    let xml = text(&saved, SLIDE);
    assert!(!xml.contains("sldZmObj") && !xml.contains("slide:") && xml.contains("<p:pic>"), "{xml}");
}

/// Ink of a pen the reader does not draw is written back as ink.
#[test]
fn ink_the_reader_does_not_draw_is_kept_as_ink() {
    let ink = r#"<p14:contentPart r:id="rId73"><p14:nvContentPartPr><p14:cNvPr id="4" name="Pen"/><p14:cNvContentPartPr/><p14:nvPr/></p14:nvContentPartPr><p14:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></p14:xfrm></p14:contentPart>"#;
    let p = kition_slide_pptx::import(&deck(&alternate("p14", ink, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>")))).unwrap();
    assert_eq!(only(&p).name, "Pen");
    let saved = kition_slide_pptx::export(&p).unwrap();
    let xml = text(&saved, SLIDE);
    let (_, data) = named(&saved, SLIDE, attr_after(&xml, "<p14:contentPart ", "r:id"));
    assert!(std::str::from_utf8(&data).unwrap().contains("<i:trace>5 6</i:trace>"));
}

/// An object whose parts name others deeper than are carried is not left out quietly.
#[test]
fn an_object_that_cannot_be_kept_refuses_the_file() {
    let bytes = repack(&deck(&alternate("cx1", FUNNEL, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>"))), |parts| {
        let rels = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,
            relationship("rId1", &format!("{REL}/image"), "../media/funnel.png")
        );
        parts.push(("ppt/embeddings/_rels/book.xlsx.rels".into(), rels.into_bytes()));
    });
    let refused = kition_slide_pptx::import(&bytes).map(|_| ()).expect_err("refused").to_string();
    assert!(refused.starts_with("damaged: ") && refused.contains(SLIDE), "{refused}");
}
