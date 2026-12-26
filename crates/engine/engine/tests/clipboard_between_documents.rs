//! What is cut in one presentation and pasted into another comes whole: the parts of an object kept
//! as its file has it, and those of a slide's notes page, whatever ids and names the other
//! presentation uses for its own. A link to a slide goes to that slide or its copy, never to
//! another slide with its id, and a picture whose bytes have not come yet still gets them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;

use kition_slide_engine::{DocState, MemoryBlobs, Session, UiRequest};
use kition_slide_geom::Xfrm;
use kition_slide_model::table::{Cell, Row, Table};
use kition_slide_model::text::{Hyperlink, TextBody, slide_action};
use kition_slide_model::{KeptPart, KeptRel, MediaId, Shape, ShapeId, ShapeKind, Slide, SlideFile, SlideId};
use serde_json::{Value, json};

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const FUNNEL: &str = r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><mc:Choice xmlns:cx1="http://schemas.microsoft.com/office/drawing/2015/9/8/chartex" Requires="cx1"><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Funnel"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chart xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex" r:id="rId1"/></a:graphicData></a:graphic></p:graphicFrame></mc:Choice><mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id="4" name="Funnel"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>"#;
const CHART: &[u8] = br#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData><cx:externalData xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></cx:chartData></cx:chartSpace>"#;
const SKETCH: &str = "ppt/media/sketch.png";

/// A picture of its own for each `n`.
fn png(n: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(2, 2, image::Rgb([n; 3])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A notes page with the picture `SKETCH` on it.
fn page() -> String {
    format!(
        r#"<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{REL}"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/></p:txBody></p:sp><p:pic><p:nvPicPr><p:cNvPr id="4" name="Sketch"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{REL}/image part:{SKETCH}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr/></p:pic></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#
    )
}

fn sketch(p: &mut SlideFile, n: u8) {
    let media = p.add_media("sketch.png", "image/png", png(n));
    p.kept_parts.push(KeptPart {
        name: SKETCH.into(),
        content_type: "image/png".into(),
        media,
        from: String::new(),
        rel_type: format!("{REL}/image"),
        rels: None,
    });
}

/// Two slides; the second has a funnel chart, kept with its workbook and its picture, and notes on
/// a page with a sketch.
fn from() -> SlideFile {
    let mut p = SlideFile::default();
    let picture = p.add_media("funnel.png", "image/png", png(1));
    let chart = p.add_media("chartEx1.xml", "application/vnd.ms-office.chartex+xml", CHART.to_vec());
    let book = p.add_media("book.xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", b"the workbook".to_vec());
    sketch(&mut p, 2);
    let mut slide = p.slides[0].as_ref().clone();
    slide.id = p.alloc_slide_id();
    let rel = |id: &str, rel_type: &str, media: MediaId, rels| KeptRel { id: id.into(), rel_type: rel_type.into(), media: media.key(), rels };
    let workbook = rel("rId1", &format!("{REL}/package"), book, vec![]);
    slide.shapes = vec![Shape {
        id: ShapeId(p.alloc_id()),
        name: "Funnel".into(),
        xfrm: Some(Xfrm::new(10.0, 20.0, 100.0, 50.0)),
        kind: ShapeKind::Opaque {
            xml: FUNNEL.into(),
            preview: Some(picture),
            preview_adjust: None,
            label: "Chart".into(),
            rels: vec![
                rel("rId1", "http://schemas.microsoft.com/office/2014/relationships/chartEx", chart, vec![workbook]),
                rel("rId2", &format!("{REL}/image"), picture, vec![]),
            ],
        },
        ..Default::default()
    }];
    slide.notes = TextBody::plain("Say this");
    slide.notes_page = Some(page());
    p.slides.push(Arc::new(slide));
    p
}

/// A presentation whose media have the ids of the other's, and whose notes page has another
/// sketch of the same name.
fn to() -> SlideFile {
    let mut p = SlideFile::default();
    for n in 10..13 {
        p.add_media(&format!("own{n}.png"), "image/png", png(n));
    }
    sketch(&mut p, 13);
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.notes = TextBody::plain("Its own notes");
    slide.notes_page = Some(page());
    p
}

fn session() -> (Session, usize, usize) {
    let mut s = Session::new();
    let first = s.add_document(DocState::new(from(), None, "From".into()));
    let second = s.add_document(DocState::new(to(), None, "To".into()));
    s.set_active(first);
    let st = s.doc_mut().unwrap();
    st.selection.slide = 1;
    (s, first, second)
}

/// The kept chart on slide `at` of `p` has its own parts and picture.
fn assert_funnel(p: &SlideFile, at: usize) {
    let shape = p.slides[at].shapes.iter().find(|shape| shape.name == "Funnel").expect("the chart");
    let ShapeKind::Opaque { preview, rels, .. } = &shape.kind else { panic!("{:?}", shape.kind) };
    let bytes = |id: MediaId| p.media(id).unwrap_or_else(|| panic!("no media {id}")).data.as_ref().clone();
    let named = |rel: &KeptRel| bytes(MediaId::parse(&rel.media));
    assert_eq!(bytes(preview.expect("a picture")), png(1));
    let chart = rels.iter().find(|rel| rel.rel_type.ends_with("/chartEx")).expect("its chart part");
    assert_eq!((named(chart), named(&chart.rels[0])), (CHART.to_vec(), b"the workbook".to_vec()));
}

/// The notes page of slide `at` has its text and its own sketch.
fn assert_page(p: &SlideFile, at: usize, notes: &str, n: u8) {
    let slide = &p.slides[at];
    let page = slide.notes_page.as_deref().expect("its page");
    let parts = kition_slide_pptx::notes_page::parts(&p.kept_parts, page);
    assert_eq!((slide.notes.text().as_str(), parts.len()), (notes, 1));
    assert_eq!(*p.media(parts[0].media).unwrap().data, png(n));
}

#[test]
fn a_slide_cut_into_another_presentation_keeps_its_objects_and_its_notes_page() {
    let (mut s, first, second) = session();
    s.execute("edit.cut", &json!({"scope": "slides"})).unwrap();
    assert_eq!(s.doc().unwrap().doc.slides.len(), 1);
    s.set_active(second);
    s.execute("edit.paste", &json!({})).unwrap();
    let held = s.doc().unwrap().doc.clone();
    let saved = kition_slide_pptx::import(&kition_slide_pptx::export(&held).unwrap()).unwrap();
    for p in [&*held, &saved] {
        assert_eq!(p.slides.len(), 2);
        assert_page(p, 0, "Its own notes", 13);
        assert_funnel(p, 1);
        assert_page(p, 1, "Say this", 2);
    }
    // Pasted once more, it brings nothing twice.
    s.execute("edit.paste", &json!({})).unwrap();
    let twice = s.doc().unwrap().doc.clone();
    assert_eq!((twice.media.len(), twice.kept_parts.len()), (held.media.len(), held.kept_parts.len()));
    assert_funnel(&twice, 2);
    assert_page(&twice, 2, "Say this", 2);

    // Where it was cut, everything is there already.
    s.set_active(first);
    let media = s.doc().unwrap().doc.media.len();
    s.execute("edit.paste", &json!({})).unwrap();
    let back = s.doc().unwrap().doc.clone();
    assert_eq!((back.media.len(), back.kept_parts.len()), (media, 1));
    assert_funnel(&back, 1);
    assert_page(&back, 1, "Say this", 2);
}

#[test]
fn an_object_copied_into_another_presentation_keeps_its_parts() {
    let (mut s, _, second) = session();
    let st = s.doc_mut().unwrap();
    st.selection.shapes = vec![st.doc.slides[1].shapes[0].id];
    s.execute("edit.copy", &json!({})).unwrap();
    s.set_active(second);
    s.execute("edit.paste", &json!({})).unwrap();
    let held = s.doc().unwrap().doc.clone();
    assert_funnel(&held, 0);
    assert_funnel(&kition_slide_pptx::import(&kition_slide_pptx::export(&held).unwrap()).unwrap(), 0);
}

fn to_slide(id: SlideId) -> Option<Hyperlink> {
    Some(Hyperlink { action: slide_action(id), tooltip: String::new(), highlight_click: false })
}

fn linked_text(id: SlideId) -> TextBody {
    let mut body = TextBody::plain("Go there");
    body.paragraphs[0].runs[0].props.link = to_slide(id);
    body
}

/// Three slides. What is on the second goes to the third from a shape, its text, a member of a
/// group, a table's cell and the notes, and to the first from the shape under the pointer.
fn linked() -> SlideFile {
    let mut p = SlideFile::default();
    let first = p.slides[0].id;
    for _ in 0..2 {
        let slide = Slide { id: p.alloc_slide_id(), layout: p.slides[0].layout, ..Default::default() };
        p.slides.push(Arc::new(slide));
    }
    let third = p.slides[2].id;
    let mut shape = |name: &str, kind| Shape {
        id: ShapeId(p.alloc_id()),
        name: name.into(),
        xfrm: Some(Xfrm::new(10.0, 20.0, 100.0, 50.0)),
        kind,
        ..Default::default()
    };
    let button = Shape { click: to_slide(third), hover: to_slide(first), text: Some(linked_text(third)), ..shape("Button", ShapeKind::Shape) };
    let member = Shape { click: to_slide(third), ..shape("Member", ShapeKind::Shape) };
    let group = shape("Group", ShapeKind::Group { children: vec![member], child: Xfrm::new(10.0, 20.0, 100.0, 50.0) });
    let row = Row { cells: vec![Cell { text: linked_text(third), ..Cell::new("") }], height: 20.0, ..Default::default() };
    let table = shape("Table", ShapeKind::Table(Table { cols: vec![100.0], rows: vec![row], ..Default::default() }));
    let slide = Arc::make_mut(&mut p.slides[1]);
    slide.shapes = vec![button, group, table];
    slide.notes = linked_text(third);
    p
}

/// The slides that what is on `slide` links to.
fn goes_to(slide: &Slide) -> Vec<SlideId> {
    fn find(value: &Value, out: &mut Vec<SlideId>) {
        match value {
            Value::Object(map) => {
                if map.get("kind").and_then(Value::as_str) == Some("slide") {
                    out.push(SlideId(map["slide"].as_str().unwrap().strip_prefix("slide:").unwrap().parse().unwrap()));
                }
                map.values().for_each(|child| find(child, out));
            }
            Value::Array(items) => items.iter().for_each(|child| find(child, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    find(&serde_json::to_value(slide).unwrap(), &mut out);
    out
}

/// Runs a paste; the slides of the document it went into, and what it says of links left out.
fn pasted(s: &mut Session) -> (Vec<Arc<Slide>>, Option<String>) {
    s.ui_requests.clear();
    let answer = s.execute("edit.paste", &json!({})).unwrap();
    let warning = answer.get("warning").map(|text| text.as_str().unwrap().to_owned());
    let told: Vec<&str> =
        s.ui_requests.iter().filter_map(|request| if let UiRequest::Message { text } = request { Some(text.as_str()) } else { None }).collect();
    assert_eq!(told, warning.as_deref().into_iter().collect::<Vec<_>>(), "the person is told what the answer says");
    (s.doc().unwrap().doc.slides.clone(), warning)
}

/// Regression (issue-pasted-links-to-slides): the other presentation has a slide with the id of the
/// one a link goes to, and the pasted link went there.
#[test]
fn links_to_slides_go_to_the_slides_pasted_with_them_or_nowhere() {
    let mut s = Session::new();
    let first = s.add_document(DocState::new(linked(), None, "From".into()));
    let second = s.add_document(DocState::new(linked(), None, "To".into()));
    s.set_active(first);
    let from = s.doc().unwrap().doc.clone();
    let [one, two, three] = [0, 1, 2].map(|at| from.slides[at].id);
    assert_eq!(linked().slides[2].id, three, "the two presentations use the same ids");

    // The slide alone: nothing it links to is there.
    s.doc_mut().unwrap().selection.slides = vec![two];
    s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
    s.set_active(second);
    let (slides, warning) = pasted(&mut s);
    assert_eq!((slides.len(), goes_to(&slides[1])), (4, vec![]));
    assert_eq!(warning.as_deref(), Some("6 links were left out: the slides they go to are not in this presentation"));
    assert_eq!(slides[1].shapes[0].text.as_ref().unwrap().text(), "Go there", "the text stays");

    // With the slide it goes to.
    s.set_active(first);
    s.doc_mut().unwrap().selection.slides = vec![two, three];
    s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
    s.set_active(second);
    s.doc_mut().unwrap().selection.slide = 3;
    let (slides, warning) = pasted(&mut s);
    assert_eq!(slides.len(), 6);
    assert_eq!(goes_to(&slides[4]), vec![slides[5].id; 5], "to the copy pasted after it");
    assert_eq!(warning.as_deref(), Some("A link was left out: the slide it goes to is not in this presentation"));

    // A shape, and text.
    s.set_active(first);
    let st = s.doc_mut().unwrap();
    st.selection.slide = 1;
    st.selection.shapes = vec![from.slides[1].shapes[1].id];
    s.execute("edit.copy", &json!({})).unwrap();
    s.set_active(second);
    s.doc_mut().unwrap().selection.slide = 0;
    let (slides, warning) = pasted(&mut s);
    assert!(warning.is_some() && slides[0].shapes.iter().any(|shape| shape.is_group()) && goes_to(&slides[0]).is_empty());
    s.set_active(first);
    s.execute("text.edit", &json!({"id": from.slides[1].shapes[0].id})).unwrap();
    s.execute("text.selectAll", &json!({})).unwrap();
    s.execute("edit.copy", &json!({})).unwrap();
    s.set_active(second);
    let made = s.execute("textBox.insert", &json!({"frame": {"x": 10, "y": 10, "width": 200, "height": 40}, "text": "Here: "})).unwrap();
    s.execute("text.edit", &json!({"id": made["id"]})).unwrap();
    s.execute("text.selectAll", &json!({})).unwrap();
    let (slides, warning) = pasted(&mut s);
    assert!(warning.is_some() && goes_to(&slides[0]).is_empty());
    assert!(slides[0].shapes.iter().any(|shape| shape.text.as_ref().is_some_and(|text| text.text().contains("Go there"))));

    // Where it was copied, the links stay as they are; those to a slide cut with it go to its copy.
    s.set_active(first);
    let st = s.doc_mut().unwrap();
    st.selection = Default::default();
    st.selection.slide = 1;
    st.selection.slides = vec![two];
    s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
    let (slides, warning) = pasted(&mut s);
    assert_eq!((goes_to(&slides[2]), warning), (goes_to(&from.slides[1]), None));
    assert!(goes_to(&slides[2]).contains(&one));
    s.doc_mut().unwrap().selection.slides = vec![two, three];
    s.execute("edit.cut", &json!({"scope": "slides"})).unwrap();
    s.doc_mut().unwrap().selection.slide = 0;
    let (slides, warning) = pasted(&mut s);
    let links = goes_to(&slides[1]);
    assert_eq!((links.iter().filter(|id| **id == slides[2].id).count(), links.iter().filter(|id| **id == one).count()), (5, 1));
    assert_eq!(warning, None);
}

/// Regression (issue-pasted-links-to-slides): a link the text's own list levels give its paragraphs
/// goes where the others do, or nowhere. It was left as it was, to a slide of the other
/// presentation, and so written into the file.
#[test]
fn a_link_of_a_list_level_goes_to_the_slide_pasted_with_it_or_nowhere() {
    use kition_slide_model::text::{LevelStyle, RunProps};
    let mut p = linked();
    let third = p.slides[2].id;
    let level = || LevelStyle { run: RunProps { link: to_slide(third), ..Default::default() }, ..Default::default() };
    let mut body = TextBody::plain("Go there");
    body.list_style.default_level = Some(Box::new(level()));
    body.list_style.set(0, level());
    body.list_style.set(2, level());
    let xfrm = Some(Xfrm::new(10.0, 20.0, 100.0, 50.0));
    let id = ShapeId(p.alloc_id());
    Arc::make_mut(&mut p.slides[1]).shapes = vec![Shape { id, name: "List".into(), xfrm, text: Some(body), ..Default::default() }];
    Arc::make_mut(&mut p.slides[1]).notes = TextBody::default();
    let mut s = Session::new();
    let first = s.add_document(DocState::new(p.clone(), None, "From".into()));
    let second = s.add_document(DocState::new(linked(), None, "To".into()));
    for (copied, links) in [(vec![p.slides[1].id], 0), (vec![p.slides[1].id, third], 3)] {
        s.set_active(first);
        s.doc_mut().unwrap().selection.slides = copied;
        s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
        s.set_active(second);
        s.doc_mut().unwrap().selection.slide = 0;
        let (slides, warning) = pasted(&mut s);
        assert_eq!((goes_to(&slides[1]), warning.is_some()), (vec![slides[2].id; links], links == 0));
        let saved = kition_slide_pptx::import(&s.document_bytes("pptx").unwrap()).unwrap();
        assert_eq!(goes_to(&saved.slides[1]), vec![saved.slides[2].id; links], "and so in the file");
    }
}

/// A presentation with a picture of `png(n)` alone on its slide, as its KDM state: it holds no bytes.
fn with_a_picture(n: u8) -> Vec<u8> {
    let mut s = Session::with_new();
    let data = kition_slide_engine::cmd::base64_encode(&png(n));
    s.execute("image.insert", &json!({"data": data, "name": format!("photo{n}.png"), "frame": {"x": 10, "y": 10, "width": 40, "height": 40}}))
        .unwrap();
    let id = s.doc().unwrap().selection.shapes[0];
    Arc::make_mut(&mut Arc::make_mut(&mut s.doc_mut().unwrap().doc).slides[0]).shapes.retain(|shape| shape.id == id);
    s.snapshot().unwrap()
}

/// The bytes of the pictures on slide `at` of `p`.
fn pictures(p: &SlideFile, at: usize) -> Vec<Vec<u8>> {
    let named = p.slides[at]
        .shapes
        .iter()
        .filter_map(|shape| if let ShapeKind::Picture { fill } = &shape.kind { Some(MediaId::parse(&fill.media)) } else { None });
    named.map(|id| p.media(id).unwrap_or_else(|| panic!("no media {id}")).data.as_ref().clone()).collect()
}

/// Regression (issue-pasted-picture-awaited): a picture whose bytes had not come when it was copied
/// waits for them where it is pasted. It was an empty picture there, for good.
#[test]
fn a_picture_pasted_before_its_bytes_came_gets_them_when_they_come() {
    let (from, to) = (with_a_picture(201), with_a_picture(202));
    let mut s = Session::new();
    let first = s.open_snapshot(&from, MemoryBlobs::default()).unwrap();
    let theirs = s.wanted_assets();
    let second = s.open_snapshot(&to, MemoryBlobs::default()).unwrap();
    let mut wanted = s.wanted_assets();
    assert_eq!((theirs.len(), wanted.len()), (1, 1), "neither picture is here");
    let own = wanted[0].clone();
    let copy = |s: &mut Session| {
        s.set_active(first);
        let st = s.doc_mut().unwrap();
        st.selection.shapes = vec![st.doc.slides[0].shapes[0].id];
        s.execute("edit.copy", &json!({})).unwrap();
        s.set_active(second);
    };
    copy(&mut s);
    s.execute("edit.paste", &json!({})).unwrap();
    wanted.extend(theirs.clone());
    wanted.sort();
    assert_eq!(s.wanted_assets(), wanted, "the pasted picture's bytes are asked for with the other's");
    let refused = s.document_bytes("pptx").unwrap_err().to_string();
    assert!(refused.contains("missing-media: 2"), "no file is written without them: {refused}");

    s.add_blobs(&MemoryBlobs([(theirs[0].clone(), png(201).into()), (own, png(202).into())].into())).unwrap();
    assert_eq!(s.wanted_assets(), Vec::<String>::new());
    let held = s.doc().unwrap().doc.clone();
    assert_eq!(pictures(&held, 0), [png(202), png(201)], "each its own picture");
    let saved = kition_slide_pptx::import(&s.document_bytes("pptx").unwrap()).unwrap();
    assert_eq!(pictures(&saved, 0), [png(202), png(201)]);

    // Come since to the presentation it was copied in: pasted with them.
    copy(&mut s);
    s.set_active(first);
    s.add_blobs(&MemoryBlobs([(theirs[0].clone(), png(201).into())].into())).unwrap();
    s.set_active(second);
    let media = s.doc().unwrap().doc.media.len();
    s.execute("edit.paste", &json!({})).unwrap();
    let held = s.doc().unwrap().doc.clone();
    assert_eq!((pictures(&held, 0), held.media.len()), (vec![png(202), png(201), png(201)], media), "the picture that is there already");
}

/// Regression (issue-pasted-picture-awaited): the bytes come only to the presentation the picture was
/// copied in. Pasted again they are in both pictures, the one pasted before they came too; and a
/// picture copied before they came has them after that presentation is closed.
#[test]
fn bytes_that_come_where_a_picture_was_copied_reach_what_was_pasted_before_them() {
    let (from, to) = (with_a_picture(205), with_a_picture(206));
    let copied = || {
        let mut s = Session::new();
        let first = s.open_snapshot(&from, MemoryBlobs::default()).unwrap();
        let theirs = s.wanted_assets();
        let second = s.open_snapshot(&to, MemoryBlobs::default()).unwrap();
        s.set_active(first);
        let st = s.doc_mut().unwrap();
        st.selection.shapes = vec![st.doc.slides[0].shapes[0].id];
        s.execute("edit.copy", &json!({})).unwrap();
        (s, first, second, theirs)
    };
    let come = |theirs: &[String]| MemoryBlobs([(theirs[0].clone(), png(205).into())].into());

    let (mut s, first, second, theirs) = copied();
    s.set_active(second);
    s.execute("edit.paste", &json!({})).unwrap();
    assert_eq!(s.wanted_assets().len(), 2);
    s.set_active(first);
    s.add_blobs(&come(&theirs)).unwrap();
    s.set_active(second);
    s.execute("edit.paste", &json!({})).unwrap();
    let held = s.doc().unwrap().doc.clone();
    assert_eq!(pictures(&held, 0), [vec![], png(205), png(205)], "the document's own is still awaited");
    assert_eq!((s.wanted_assets().len(), held.media.len()), (1, 2));
    // Bytes some slides of the process still hold are here for all.
    drop((s, held));

    let (mut s, first, second, theirs) = copied();
    s.add_blobs(&come(&theirs)).unwrap();
    s.close_document(first);
    s.set_active(second.saturating_sub(1));
    s.execute("edit.paste", &json!({})).unwrap();
    assert_eq!(pictures(&s.doc().unwrap().doc, 0), [vec![], png(205)]);
}

/// Regression (issue-awaited-pictures-told-apart): another program puts another picture of the same
/// name into the saved file, and the bytes of neither are here. Read again, the document names the
/// picture the file has now, with undo steps of its own and without. The two were taken for one, both
/// being empty here, and the next save put the old picture back.
#[test]
fn a_file_read_again_names_the_picture_it_has_now_though_neither_is_here() {
    let (first, second) = {
        let mut s = Session::with_new();
        let data = kition_slide_engine::cmd::base64_encode(&png(203));
        s.execute("image.insert", &json!({"data": data, "name": "photo.png", "frame": {"x": 10, "y": 10, "width": 40, "height": 40}})).unwrap();
        let first = s.document_bytes("kslide").unwrap();
        Arc::make_mut(&mut s.doc_mut().unwrap().doc).media[0].data = Arc::new(png(204));
        (first, s.document_bytes("kslide").unwrap())
    };
    let open = |file: &[u8]| {
        let mut s = Session::new();
        s.open_kslide("Deck.kslide", file, None).unwrap();
        s
    };
    for edited in [true, false] {
        let mut s = open(&first);
        if edited {
            s.execute("slide.new", &json!({})).unwrap();
        }
        let fresh = open(&second);
        let theirs = fresh.wanted_assets();
        assert_eq!((s.wanted_assets().len(), theirs.len()), (1, 1), "neither picture is here");
        assert_ne!(s.wanted_assets(), theirs);
        assert!(s.reread_file(fresh.active().unwrap(), &Default::default()).unwrap());
        assert_eq!(s.wanted_assets(), theirs, "edited {edited}: the picture of the file is asked for");
        assert_eq!(s.doc_id(), fresh.doc_id(), "edited {edited}: the same document");
        assert_eq!(open(&s.document_bytes("kslide").unwrap()).wanted_assets(), theirs, "edited {edited}: and named in the next save");
        s.add_blobs(&MemoryBlobs([(theirs[0].clone(), png(204).into())].into())).unwrap();
        let held = s.doc().unwrap().doc.clone();
        assert!(held.media.iter().any(|item| *item.data == png(204)), "edited {edited}: it is shown when it comes");
    }
}
