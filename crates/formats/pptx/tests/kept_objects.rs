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

/// What is said of an object besides its look is said in every form of it: a hidden one is not
/// shown by a reader that knows the chart, nor by one that shows its picture.
#[test]
fn a_hidden_renamed_and_turned_object_is_so_in_every_form() {
    let mut p = kition_slide_pptx::import(&deck(&alternate("cx1", FUNNEL, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>")))).unwrap();
    let frame = Xfrm { rotation: 30.0, flip_h: true, ..Xfrm::new(30.0, 40.0, 200.0, 100.0) };
    let shape = &mut Arc::make_mut(&mut p.slides[0]).shapes[0];
    shape.name = "Pipeline".into();
    shape.alt_text = "Leads & deals".into();
    shape.hidden = true;
    shape.locked = true;
    shape.xfrm = Some(frame);
    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_funnel(&saved);
    let xml = text(&saved, SLIDE);
    for said in [
        r#"name="Pipeline""#,
        r#"descr="Leads &amp; deals""#,
        r#"hidden="1""#,
        r#"noMove="1" noResize="1""#,
        r#"rot="1800000" flipH="1"><a:off x="381000" y="508000"/><a:ext cx="2540000" cy="1270000"/>"#,
    ] {
        assert_eq!(xml.matches(said).count(), 2, "{said} in {xml}");
    }
    let mut again = kition_slide_pptx::import(&saved).unwrap();
    let shape = only(&again);
    assert_eq!((shape.name.as_str(), shape.alt_text.as_str()), ("Pipeline", "Leads & deals"));
    assert_eq!((shape.hidden, shape.locked, shape.xfrm), (true, true, Some(frame)));

    let shape = &mut Arc::make_mut(&mut again.slides[0]).shapes[0];
    (shape.hidden, shape.locked, shape.xfrm) = (false, false, Some(Xfrm::new(30.0, 40.0, 200.0, 100.0)));
    shape.alt_text.clear();
    let xml = text(&kition_slide_pptx::export(&again).unwrap(), SLIDE);
    assert!(!["hidden=", "noMove=", "rot=", "flipH=", "descr="].iter().any(|said| xml.contains(said)), "{xml}");
}

/// The link of an object is written in every form of it, and taken out of every form.
#[test]
fn a_link_given_to_an_object_is_in_every_form() {
    use kition_slide_model::text::{Action, Hyperlink};
    let mut p = kition_slide_pptx::import(&deck(&alternate("cx1", FUNNEL, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>")))).unwrap();
    let link = Hyperlink { action: Action::Url { url: "https://example.com/funnel".into() }, tooltip: "More".into(), highlight_click: false };
    Arc::make_mut(&mut p.slides[0]).shapes[0].click = Some(link.clone());
    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_funnel(&saved);
    assert_eq!(text(&saved, SLIDE).matches("<a:hlinkClick ").count(), 2);
    let mut again = kition_slide_pptx::import(&saved).unwrap();
    assert_eq!(only(&again).click, Some(link));
    assert_eq!(text(&kition_slide_pptx::export(&again).unwrap(), SLIDE).matches("<a:hlinkClick ").count(), 2);

    Arc::make_mut(&mut again.slides[0]).shapes[0].click = None;
    let saved = kition_slide_pptx::export(&again).unwrap();
    assert!(!text(&saved, SLIDE).contains("hlinkClick") && !text(&saved, RELS).contains("example.com"));
}

/// The picture other readers are given is shown as they show it: cropped, faded and framed.
#[test]
fn an_object_is_shown_as_its_cropped_picture() {
    let picture = PICTURE
        .replace(
            r#"<a:blip r:embed="rId71"/><a:stretch>"#,
            r#"<a:blip r:embed="rId71"><a:alphaModFix amt="60000"/><a:lum bright="20000"/></a:blip><a:srcRect l="25000" t="10000" r="5000" b="15000"/><a:stretch>"#,
        )
        .replace(r#"<a:prstGeom prst="rect"/>"#, r#"<a:prstGeom prst="ellipse"/><a:ln w="25400"><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:ln>"#);
    let p = kition_slide_pptx::import(&deck(&alternate("cx1", FUNNEL, &format!("<mc:Fallback>{picture}</mc:Fallback>")))).unwrap();
    let shape = only(&p);
    let shown = shape.kept_picture().unwrap();
    assert_eq!(shown.crop, [0.25, 0.1, 0.05, 0.15]);
    assert_eq!((shown.adjust.opacity, shown.adjust.brightness), (0.6, 0.2));
    assert_eq!((shape.geom.preset_name(), shape.line.as_ref().and_then(|line| line.width)), (Some("ellipse"), Some(2.0)));
    // Its own form is written back, with the picture as its file has it.
    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_funnel(&saved);
    assert!(text(&saved, SLIDE).contains(r#"<a:srcRect l="25000" t="10000" r="5000" b="15000"/>"#));
}

/// An object other readers are given as several shapes is shown as those, not as the first
/// picture among them.
#[test]
fn an_object_given_to_other_readers_as_shapes_is_read_as_those() {
    let both = format!("{PICTURE}{}", PICTURE.replace(r#"id="4" name="Funnel""#, r#"id="5" name="Second""#));
    let group = format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="3" name="Summary"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/><a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="635000"/></a:xfrm></p:grpSpPr>{both}</p:grpSp>"#
    );
    let p = kition_slide_pptx::import(&deck(&alternate("cx1", FUNNEL, &format!("<mc:Fallback>{group}</mc:Fallback>")))).unwrap();
    let names: Vec<&str> = only(&p).children().iter().map(|child| child.name.as_str()).collect();
    assert_eq!(names, ["Funnel", "Second"]);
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

#[test]
fn a_pasted_zoom_uses_only_the_slide_pasted_with_it() {
    use kition_slide_engine::{DocState, Session};
    use serde_json::json;
    let to = kition_slide_pptx::import(&deck("")).unwrap();
    let old = to.slides[1].id.0;
    let zoom = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Zoom"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData uri="slidezoom"><pslz:sldZm><pslz:sldZmObj sldId="{old}"/></pslz:sldZm></a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let picture = PICTURE.replace(r#"name="Funnel"/>"#, r#"name="Zoom"><a:hlinkClick r:id="rId72" action="ppaction://hlinksldjump"/></p:cNvPr>"#);
    let from = kition_slide_pptx::import(&deck(&alternate("pslz", &zoom, &format!("<mc:Fallback>{picture}</mc:Fallback>")))).unwrap();
    for count in [1, 2] {
        let mut s = Session::new();
        let a = s.add_document(DocState::new(from.clone(), None, "From".into()));
        let b = s.add_document(DocState::new(to.clone(), None, "To".into()));
        s.set_active(a);
        s.doc_mut().unwrap().selection.slides = from.slides[..count].iter().map(|page| page.id).collect();
        s.execute("edit.copy", &json!({"scope":"slides"})).unwrap();
        s.set_active(b);
        s.execute("edit.paste", &json!({})).unwrap();
        let saved = kition_slide_pptx::export(&s.doc().unwrap().doc).unwrap();
        let page = "ppt/slides/slide2.xml";
        let xml = text(&saved, page);
        if count == 1 {
            assert!(xml.contains("<p:pic>") && !xml.contains("sldZmObj") && !xml.contains("hlinkClick"), "{xml}");
        } else {
            let ids = text(&saved, "ppt/presentation.xml");
            let target = ids.split("<p:sldId ").nth(3).unwrap();
            assert_eq!(attr_after(&xml, "<pslz:sldZmObj ", "sldId"), attr_after(target, "", "id"));
            assert_eq!(named(&saved, page, attr_after(&xml, "<a:hlinkClick ", "r:id")).0, "ppt/slides/slide3.xml");
        }
    }
}

/// A zoom whose picture has no link names its slide by a number of its own presentation alone.
#[test]
fn a_pasted_zoom_without_a_link_goes_to_the_slide_pasted_with_it_or_nowhere() {
    use kition_slide_engine::{DocState, Session};
    use serde_json::json;
    let to = kition_slide_pptx::import(&deck("")).unwrap();
    let old = to.slides[1].id.0;
    let zoom = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Zoom"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData uri="slidezoom"><pslz:sldZm><pslz:sldZmObj sldId="{old}"/></pslz:sldZm></a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let from = kition_slide_pptx::import(&deck(&alternate("pslz", &zoom, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>")))).unwrap();
    // Where it is, it stays as it is.
    let kept = text(&kition_slide_pptx::export(&from).unwrap(), SLIDE);
    assert_eq!(attr_after(&kept, "<pslz:sldZmObj ", "sldId"), old.to_string());
    for (scope, count) in [("slides", 1), ("slides", 2), ("shapes", 1)] {
        let mut s = Session::new();
        let a = s.add_document(DocState::new(from.clone(), None, "From".into()));
        let b = s.add_document(DocState::new(to.clone(), None, "To".into()));
        s.set_active(a);
        let zoom = only(&from).id;
        let selection = &mut s.doc_mut().unwrap().selection;
        selection.slides = from.slides[..count].iter().map(|page| page.id).collect();
        if scope == "shapes" {
            selection.shapes = vec![zoom];
        }
        s.execute("edit.copy", &json!({"scope": scope})).unwrap();
        s.set_active(b);
        let answer = s.execute("edit.paste", &json!({})).unwrap();
        assert_eq!(answer["warning"].is_string(), count == 1, "{scope} {count}: {answer}");
        let saved = kition_slide_pptx::export(&s.doc().unwrap().doc).unwrap();
        let page = if scope == "shapes" { SLIDE } else { "ppt/slides/slide2.xml" };
        let xml = text(&saved, page);
        if count == 1 {
            assert!(xml.contains("<p:pic>") && !xml.contains("sldZmObj") && !xml.contains("hlinkClick"), "{scope}: {xml}");
        } else {
            let ids = text(&saved, "ppt/presentation.xml");
            let target = ids.split("<p:sldId ").nth(3).unwrap();
            assert_eq!(attr_after(&xml, "<pslz:sldZmObj ", "sldId"), attr_after(target, "", "id"));
        }
    }
}

/// A zoom with a link of its own kind keeps it, and one that lost its slide stays lost however often
/// it is pasted.
#[test]
fn a_pasted_zoom_keeps_another_link_and_never_takes_a_slide_of_the_same_number() {
    use kition_slide_engine::{DocState, Session};
    use kition_slide_model::text::Action;
    use serde_json::json;
    let to = kition_slide_pptx::import(&deck("")).unwrap();
    let old = to.slides[1].id.0;
    let zoom = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Zoom"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData uri="slidezoom"><pslz:sldZm><pslz:sldZmObj sldId="{old}"/></pslz:sldZm></a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let picture = PICTURE.replace(r#"name="Funnel"/>"#, r#"name="Zoom"><a:hlinkClick r:id="rId72" action="ppaction://hlinksldjump"/></p:cNvPr>"#);
    let linked = kition_slide_pptx::import(&deck(&alternate("pslz", &zoom, &format!("<mc:Fallback>{picture}</mc:Fallback>")))).unwrap();
    let mut address = linked.clone();
    let click = &mut Arc::make_mut(&mut address.slides[0]).shapes[0].click;
    let url = Action::Url { url: "https://example.org/".into() };
    click.as_mut().unwrap().action = url.clone();
    for (from, kept) in [(linked, None), (address, Some(url))] {
        let mut s = Session::new();
        let mut last = s.add_document(DocState::new(from.clone(), None, "From".into()));
        // Twice into a presentation with a slide of the old number, the second time beside that slide.
        for _ in 0..2 {
            let next = s.add_document(DocState::new(to.clone(), None, "To".into()));
            s.set_active(last);
            let page = s.doc().unwrap().doc.slides.iter().position(|page| !page.shapes.is_empty()).unwrap();
            let doc = s.doc_mut().unwrap();
            let slides: Vec<_> = doc.doc.slides.iter().map(|page| page.id).collect();
            doc.selection.slides = if page == 0 { vec![slides[0]] } else { slides };
            s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
            s.set_active(next);
            s.execute("edit.paste", &json!({})).unwrap();
            let pasted = &s.doc().unwrap().doc;
            let shape = pasted.slides.iter().flat_map(|page| &page.shapes).next().unwrap();
            assert_eq!(shape.click.as_ref().map(|link| &link.action), kept.as_ref());
            let saved = kition_slide_pptx::export(pasted).unwrap();
            let at = pasted.slides.iter().position(|page| !page.shapes.is_empty()).unwrap();
            let xml = text(&saved, &format!("ppt/slides/slide{}.xml", at + 1));
            assert!(xml.contains("<p:pic>") && !xml.contains("sldZmObj"), "{xml}");
            last = next;
        }
    }
}

/// The number a zoom keeps may be another slide's once the slide it shows is gone, in the same
/// presentation too. A zoom with a link of another kind says why it became its picture.
#[test]
fn a_pasted_zoom_whose_slide_was_deleted_stays_a_picture() {
    use kition_slide_engine::{DocState, Session};
    use kition_slide_model::text::Action;
    use serde_json::json;
    let to = kition_slide_pptx::import(&deck("")).unwrap();
    let old = to.slides[1].id.0;
    let zoom = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Zoom"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData uri="slidezoom"><pslz:sldZm><pslz:sldZmObj sldId="{old}"/></pslz:sldZm></a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let picture = PICTURE.replace(r#"name="Funnel"/>"#, r#"name="Zoom"><a:hlinkClick r:id="rId72" action="ppaction://hlinksldjump"/></p:cNvPr>"#);
    let from = kition_slide_pptx::import(&deck(&alternate("pslz", &zoom, &format!("<mc:Fallback>{picture}</mc:Fallback>")))).unwrap();
    let mut address = from.clone();
    let url = Action::Url { url: "https://example.org/".into() };
    Arc::make_mut(&mut address.slides[0]).shapes[0].click.as_mut().unwrap().action = url.clone();
    for (from, own_link) in [(from, false), (address, true)] {
        let mut s = Session::new();
        let a = s.add_document(DocState::new(from.clone(), None, "From".into()));
        let b = s.add_document(DocState::new(to.clone(), None, "To".into()));
        s.set_active(a);
        s.doc_mut().unwrap().selection.slides = from.slides.iter().map(|page| page.id).collect();
        s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
        s.set_active(b);
        let answer = s.execute("edit.paste", &json!({})).unwrap();
        if own_link {
            let warning = answer["warning"].as_str().unwrap();
            assert!(warning.contains("became a picture") && !warning.contains("not in this presentation"), "{warning}");
            let shapes = s.doc().unwrap().doc.slides.iter().flat_map(|page| &page.shapes);
            assert!(shapes.filter_map(|shape| shape.click.as_ref()).any(|link| link.action == url));
            continue;
        }
        assert!(answer["warning"].is_null(), "{answer}");
        // The zoom alone, copied again; then its slide goes.
        let doc = s.doc_mut().unwrap();
        let at = doc.doc.slides.iter().position(|page| !page.shapes.is_empty()).unwrap();
        doc.selection.slide = at;
        doc.selection.shapes = vec![doc.doc.slides[at].shapes[0].id];
        let target = doc.doc.slides[at + 1].id;
        s.execute("edit.copy", &json!({"scope": "shapes"})).unwrap();
        s.execute("slide.delete", &json!({"ids": [format!("slide:{}", target.0)]})).unwrap();
        let answer = s.execute("edit.paste", &json!({})).unwrap();
        assert!(answer["warning"].is_string(), "{answer}");
        let saved = kition_slide_pptx::export(&s.doc().unwrap().doc).unwrap();
        for page in 1..=s.doc().unwrap().doc.slides.len() {
            assert!(!text(&saved, &format!("ppt/slides/slide{page}.xml")).contains("sldZmObj"), "slide {page}");
        }
    }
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

#[test]
fn copied_objects_have_separate_parts() {
    let chart = alternate("cx1", FUNNEL, &format!("<mc:Fallback>{PICTURE}</mc:Fallback>"));
    let ole = r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="8" name="Object"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/presentationml/2006/ole"><p:oleObj r:id="rId80"><p:embed/></p:oleObj></a:graphicData></a:graphic></p:graphicFrame>"#;
    let bytes = repack(&deck(&format!("{chart}{ole}")), |parts| {
        let rel = relationship("rId80", &format!("{REL}/oleObject"), "../embeddings/object.bin");
        edit(parts, RELS, |xml| xml.replace("</Relationships>", &format!("{rel}</Relationships>")));
        parts.push(("ppt/embeddings/object.bin".into(), b"object data".to_vec()));
    });
    let mut p = kition_slide_pptx::import(&bytes).unwrap();
    let shapes = &mut Arc::make_mut(&mut p.slides[0]).shapes;
    for i in 0..2 {
        shapes.push(Shape { id: kition_slide_model::ShapeId(90 + i as u32), ..shapes[i].clone() });
    }
    for _ in 0..2 {
        let bytes = kition_slide_pptx::export(&p).unwrap();
        let slide = text(&bytes, SLIDE);
        let mut targets = std::collections::HashSet::new();
        for (mark, expected) in [("<cx:chart ", CHART_PART), ("<p:oleObj ", "object data")] {
            let forms: Vec<_> = slide.split(mark).skip(1).collect();
            assert_eq!(forms.len(), 2);
            for form in forms {
                let (name, data) = named(&bytes, SLIDE, attr_after(form, "", "r:id"));
                assert_eq!(data, expected.as_bytes());
                if mark == "<cx:chart " {
                    let (book, bytes) = named(&bytes, &name, "rId1");
                    assert_eq!(bytes, b"the workbook");
                    assert!(targets.insert(book));
                }
                assert!(targets.insert(name));
            }
        }
        assert_eq!(parts(&bytes).iter().filter(|(_, data)| *data == png(9)).count(), 1);
        p = kition_slide_pptx::import(&bytes).unwrap();
    }
}
