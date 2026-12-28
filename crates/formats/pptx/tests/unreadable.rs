//! What a presentation holds and the reader cannot read refuses the file, by its name: the editor
//! saves what it read over the person's file, so a part left out would be gone from it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::sync::Arc;

use common::{Parts, png, repack, text};
use kition_slide_model::{ShapeKind, Slide, SlideFile, defaults};

/// Three slides, each with a picture of its own on it.
fn deck() -> Vec<u8> {
    let mut p = defaults::new_slide_file(None);
    let layout = p.slides[0].layout;
    p.slides.clear();
    for n in 0..3u8 {
        let media = p.add_media(&format!("photo{n}.png"), "image/png", png(n));
        let shape = kition_slide_model::Shape {
            id: kition_slide_model::ShapeId(p.alloc_id()),
            name: format!("Photo {n}"),
            xfrm: Some(kition_slide_geom::Xfrm::new(10.0, 10.0, 100.0, 80.0)),
            kind: ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(media) },
            ..Default::default()
        };
        let id = p.alloc_slide_id();
        p.slides.push(Arc::new(Slide { id, layout, name: format!("Slide {n}"), shapes: vec![shape], ..Default::default() }));
    }
    kition_slide_pptx::export(&p).unwrap()
}

fn refusal(bytes: &[u8]) -> String {
    let refused = kition_slide_pptx::import(bytes).map(|p: SlideFile| p.slides.len()).expect_err("refused").to_string();
    assert!(refused.starts_with("damaged: "), "{refused}");
    refused
}

fn replaced(parts: &mut Parts, name: &str, from: &str, to: &str) {
    let part = parts.iter_mut().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}"));
    let was = String::from_utf8(part.1.clone()).unwrap();
    assert!(was.contains(from), "{name} has no {from}: {was}");
    part.1 = was.replacen(from, to, 1).into_bytes();
}

#[test]
fn too_many_paragraphs_refuse_the_whole_file() {
    let bytes = repack(&deck(), |parts| {
        let paragraphs = "<a:p/>".repeat(kition_slide_pptx::MAX_PARAGRAPHS);
        let shape = format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="44" name="Text"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/>{paragraphs}<a:p><a:r><a:t>last</a:t></a:r></a:p></p:txBody></p:sp>"#
        );
        replaced(parts, "ppt/slides/slide1.xml", "</p:spTree>", &format!("{shape}</p:spTree>"));
    });
    let why = kition_slide_pptx::import(&bytes).expect_err("refused").to_string();
    assert!(why.starts_with("too-large:") && why.contains("100000 paragraphs") && why.contains("slide1.xml"), "{why}");
}

#[test]
fn a_listed_slide_that_names_no_part_refuses_the_file() {
    let bytes = repack(&deck(), |parts| replaced(parts, "ppt/_rels/presentation.xml.rels", "Target=\"slides/slide2.xml\"", ""));
    let refused = refusal(&bytes);
    assert!(refused.contains("slide 2"), "{refused}");
}

#[test]
fn a_slide_layout_or_master_the_file_does_not_hold_refuses_it() {
    for name in ["ppt/slides/slide2.xml", "ppt/slideLayouts/slideLayout2.xml", "ppt/slideMasters/slideMaster1.xml"] {
        let refused = refusal(&repack(&deck(), |parts| parts.retain(|(n, _)| n != name)));
        assert!(refused.contains(name), "{refused}");
    }
}

#[test]
fn a_part_that_is_not_whole_xml_refuses_the_file() {
    for name in [
        "ppt/slides/slide2.xml",
        "ppt/slides/_rels/slide2.xml.rels",
        "ppt/slideLayouts/slideLayout2.xml",
        "ppt/slideMasters/slideMaster1.xml",
        "ppt/theme/theme1.xml",
    ] {
        // Cut short in the middle, nested past what is read, and not XML at all.
        let cut = repack(&deck(), |parts| {
            let part = parts.iter_mut().find(|(n, _)| n == name).unwrap();
            let end = part.1.iter().rposition(|b| *b == b'<').unwrap();
            part.1.truncate(end);
        });
        let deep = format!("<p:sld xmlns:p=\"x\">{}{}</p:sld>", "<a>".repeat(300), "</a>".repeat(300));
        let nested = repack(&deck(), |parts| parts.iter_mut().find(|(n, _)| n == name).unwrap().1 = deep.clone().into_bytes());
        let garbage = repack(&deck(), |parts| parts.iter_mut().find(|(n, _)| n == name).unwrap().1 = b"\0\0\0\0".to_vec());
        for bytes in [cut, nested, garbage] {
            let refused = refusal(&bytes);
            assert!(refused.contains(name), "{refused}");
        }
    }
}

#[test]
fn a_slide_part_that_holds_no_slide_refuses_the_file() {
    let bytes = repack(&deck(), |parts| parts.iter_mut().find(|(n, _)| n == "ppt/slides/slide2.xml").unwrap().1 = b"<html/>".to_vec());
    assert!(refusal(&bytes).contains("ppt/slides/slide2.xml"));
}

/// One byte of the part changed in the file: its checksum no longer fits.
#[test]
fn a_slide_or_picture_whose_bytes_are_damaged_refuses_the_file() {
    for name in ["ppt/slides/slide2.xml", "ppt/media/photo1.png"] {
        let mut bytes = common::stored(&deck());
        let at = common::data_at(&bytes, name);
        bytes[at + 60] ^= 0x55;
        let refused = refusal(&bytes);
        assert!(refused.contains(name), "{refused}");
    }
}

#[test]
fn a_picture_packed_in_a_way_the_reader_does_not_know_refuses_the_file() {
    let mut bytes = common::stored(&deck());
    common::set_method(&mut bytes, "ppt/media/photo1.png", 98);
    let refused = refusal(&bytes);
    assert!(refused.contains("ppt/media/photo1.png"), "{refused}");
}

/// The thumbnail is left out on purpose: a damaged one costs nothing.
#[test]
fn a_damaged_part_the_presentation_does_not_use_is_no_reason_to_refuse() {
    let mut bytes = common::stored(&repack(&deck(), |parts| parts.push(("docProps/thumbnail.jpeg".into(), vec![7; 200]))));
    let at = common::data_at(&bytes, "docProps/thumbnail.jpeg");
    bytes[at + 60] ^= 0x55;
    assert_eq!(kition_slide_pptx::import(&bytes).unwrap().slides.len(), 3);
}

/// The picture was read as an empty rectangle, and written as one.
#[test]
fn a_picture_whose_image_the_file_does_not_hold_stays_a_picture() {
    let bytes = repack(&deck(), |parts| parts.retain(|(n, _)| n != "ppt/media/photo1.png"));
    let p = kition_slide_pptx::import(&bytes).unwrap();
    let ShapeKind::Picture { fill } = &p.slides[1].shapes[0].kind else { panic!("{:?}", p.slides[1].shapes[0].kind) };
    let item = p.media(kition_slide_model::style::picture_media(fill)).unwrap();
    assert_eq!((item.name.as_str(), item.data.len()), ("photo1.png", 0));
    let out = kition_slide_pptx::export(&p).unwrap();
    assert!(text(&out, "ppt/slides/slide2.xml").contains("<p:pic>"));
}

/// An element closed by another's name left the ones after it where they are not, or closed the slide
/// early and lost the rest; a second root was not read.
#[test]
fn a_part_whose_elements_do_not_close_in_order_refuses_the_file() {
    let name = "ppt/slides/slide2.xml";
    let whole = text(&deck(), name);
    let end = whole.rfind("</p:sld>").unwrap();
    for part in [
        whole.replacen("</p:pic>", "</p:sp>", 1),
        format!("{}<p:extLst></p:sld></p:extLst>", &whole[..end]),
        whole.replacen("<p:pic>", "</p:spTree></p:cSld></p:sld><p:pic>", 1),
        format!("{whole}{}", &whole[whole.find("<p:sld").unwrap()..]),
    ] {
        assert_ne!(part, whole);
        let bytes = repack(&deck(), |parts| parts.iter_mut().find(|(n, _)| n == name).unwrap().1 = part.clone().into_bytes());
        let refused = refusal(&bytes);
        assert!(refused.contains(name), "{refused}");
    }
}

/// `parts` with layout 2 listed by no master any more: only slide 2 names it.
fn only_slide_2_names_layout_2(parts: &mut Parts) {
    let rels = text(&deck(), "ppt/slideMasters/_rels/slideMaster1.xml.rels");
    let entry = rels.split("<Relationship ").find(|r| r.contains("slideLayout2.xml")).unwrap().split("/>").next().unwrap().to_string();
    let id = entry.split("Id=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    replaced(parts, "ppt/slideMasters/_rels/slideMaster1.xml.rels", &format!("<Relationship {entry}/>"), "");
    let master = text(&deck(), "ppt/slideMasters/slideMaster1.xml");
    let item = master.split("<p:sldLayoutId ").find(|e| e.contains(&format!("r:id=\"{id}\""))).unwrap().split("/>").next().unwrap().to_string();
    replaced(parts, "ppt/slideMasters/slideMaster1.xml", &format!("<p:sldLayoutId {item}/>"), "");
    let slide = "ppt/slides/_rels/slide2.xml.rels";
    let uses = text(&deck(), slide).split("slideLayouts/").nth(1).unwrap().split('"').next().unwrap().to_string();
    replaced(parts, slide, &format!("slideLayouts/{uses}"), "slideLayouts/slideLayout2.xml");
}

/// A layout a slide uses and no master lists: the slide was given the first layout instead.
#[test]
fn a_layout_only_its_slide_names_is_read_with_the_master_it_names() {
    let name = kition_slide_pptx::import(&deck()).unwrap().masters[0].layouts[1].name.clone();
    let p = kition_slide_pptx::import(&repack(&deck(), only_slide_2_names_layout_2)).unwrap();
    assert_eq!(p.layout(p.slides[1].layout).unwrap().1.name, name);
    // Its master is not the presentation's either: the slide's look is not known.
    let lost = repack(&deck(), |parts| {
        only_slide_2_names_layout_2(parts);
        parts.retain(|(n, _)| n != "ppt/slideLayouts/_rels/slideLayout2.xml.rels");
    });
    let refused = refusal(&lost);
    assert!(refused.contains("ppt/slideLayouts/slideLayout2.xml"), "{refused}");
}

/// A slide that names a layout the file does not hold was given one that is there for another slide
/// alone, where the master lists none. It has a blank one then, and the master's first one otherwise.
#[test]
fn a_slide_whose_layout_is_not_there_does_not_get_another_slides() {
    let slide_3_names_none = |parts: &mut Parts| {
        let slide = "ppt/slides/_rels/slide3.xml.rels";
        let uses = text(&deck(), slide).split("slideLayouts/").nth(1).unwrap().split('"').next().unwrap().to_string();
        replaced(parts, slide, &format!("slideLayouts/{uses}"), "slideLayouts/slideLayout99.xml");
    };
    let listed = kition_slide_pptx::import(&repack(&deck(), slide_3_names_none)).unwrap();
    assert_eq!(listed.slides[2].layout, listed.masters[0].layouts[0].id);

    let unlisted = repack(&deck(), |parts| {
        only_slide_2_names_layout_2(parts);
        slide_3_names_none(parts);
        for (name, part) in parts.iter_mut() {
            let was = String::from_utf8_lossy(part).into_owned();
            if name.as_str() == "ppt/slideMasters/slideMaster1.xml" {
                let (before, list) = was.split_once("<p:sldLayoutIdLst>").unwrap();
                *part = format!("{before}{}", list.split_once("</p:sldLayoutIdLst>").unwrap().1).into_bytes();
            } else if name.as_str() == "ppt/slideMasters/_rels/slideMaster1.xml.rels" {
                let kept: Vec<&str> = was.split("<Relationship ").filter(|rel| !rel.contains("slideLayouts/")).collect();
                let kept = kept.join("<Relationship ");
                *part = format!("{}</Relationships>", kept.trim_end().trim_end_matches("</Relationships>")).into_bytes();
            }
        }
    });
    let p = kition_slide_pptx::import(&unlisted).unwrap();
    let layouts: Vec<_> = p.slides.iter().map(|slide| slide.layout).collect();
    assert!(layouts[2] != layouts[0] && layouts[2] != layouts[1], "{layouts:?}");
    let blank = p.layout(layouts[2]).unwrap().1;
    assert!(blank.kind == kition_slide_model::LayoutType::Blank && blank.shapes.is_empty(), "{}", blank.name);
    assert_eq!(kition_slide_pptx::import(&kition_slide_pptx::export(&p).unwrap()).unwrap().slides.len(), 3);
}

/// Two pictures named `Logo.png` and `logo.png` were one after the file was opened again.
#[test]
fn pictures_whose_names_differ_only_in_case_stay_two() {
    let mut p = defaults::new_slide_file(None);
    let layout = p.slides[0].layout;
    p.slides.clear();
    for (n, name) in [(1u8, "Logo.png"), (2, "logo.png")] {
        let media = p.add_media(name, "image/png", png(n));
        let shape = kition_slide_model::Shape {
            id: kition_slide_model::ShapeId(p.alloc_id()),
            kind: ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(media) },
            ..Default::default()
        };
        let id = p.alloc_slide_id();
        p.slides.push(Arc::new(Slide { id, layout, shapes: vec![shape], ..Default::default() }));
    }
    let shown = |p: &SlideFile| -> Vec<Vec<u8>> {
        p.slides
            .iter()
            .map(|s| {
                let ShapeKind::Picture { fill } = &s.shapes[0].kind else { panic!("no picture") };
                p.media(kition_slide_model::style::picture_media(fill)).unwrap().data.to_vec()
            })
            .collect()
    };
    let bytes = kition_slide_pptx::export(&p).unwrap();
    assert_eq!(shown(&kition_slide_pptx::import(&bytes).unwrap()), [png(1), png(2)]);
    let mut names: Vec<String> = common::parts(&bytes).into_iter().map(|(n, _)| n.to_ascii_lowercase()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), common::parts(&bytes).len(), "no two part names differ only in case");

    // A file another program wrote so: each relationship names its own part.
    let second = text(&bytes, "ppt/slides/_rels/slide2.xml.rels").split("../media/").nth(1).unwrap().split('"').next().unwrap().to_string();
    let twins = repack(&bytes, |parts| {
        replaced(parts, "ppt/slides/_rels/slide2.xml.rels", &format!("../media/{second}"), "../media/logo.png");
        parts.iter_mut().find(|(n, _)| *n == format!("ppt/media/{second}")).unwrap().0 = "ppt/media/logo.png".into();
    });
    let read = kition_slide_pptx::import(&twins).unwrap();
    assert_eq!(shown(&read), [png(1), png(2)]);
    assert_eq!(shown(&kition_slide_pptx::import(&kition_slide_pptx::export(&read).unwrap()).unwrap()), [png(1), png(2)]);
}
