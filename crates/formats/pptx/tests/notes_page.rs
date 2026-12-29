//! What a slide's notes page holds beside the notes stays on it: the notes are written in the page
//! the file had.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::sync::Arc;

use common::{Parts, parts, png, repack, text};
use kition_slide_model::SlideFile;
use kition_slide_model::text::TextBody;

const PAGE: &str = "ppt/notesSlides/notesSlide1.xml";
const RELS: &str = "ppt/notesSlides/_rels/notesSlide1.xml.rels";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A date the page has, where it moved it.
const DATE: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="9" name="Date Placeholder 8"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="dt" idx="4"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="111" y="222"/><a:ext cx="333" cy="444"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Friday</a:t></a:r></a:p></p:txBody></p:sp>"#;
/// A picture and a drawing that opens an address and one that opens the second slide.
const DRAWN: &str = r#"<p:pic><p:nvPicPr><p:cNvPr id="10" name="Sketch"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId7"/></p:blipFill><p:spPr/></p:pic><p:sp><p:nvSpPr><p:cNvPr id="11" name="Source"><a:hlinkClick r:id="rId8"/></p:cNvPr><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id="12" name="Next"><a:hlinkClick r:id="rId9" action="ppaction://hlinksldjump"/></p:cNvPr><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/></p:sp>"#;

fn edit(parts: &mut Parts, name: &str, change: impl Fn(&str) -> String) {
    let part = parts.iter_mut().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}"));
    part.1 = change(std::str::from_utf8(&part.1).unwrap()).into_bytes();
}

/// Two slides, the first with notes, on a page that also has `more`, in `notes_box` the notes.
fn deck(notes: &str, more: &str) -> Vec<u8> {
    let mut p = SlideFile::default();
    let mut second = p.slides[0].as_ref().clone();
    second.id = p.alloc_slide_id();
    p.slides.push(Arc::new(second));
    Arc::make_mut(&mut p.slides[0]).notes = TextBody::plain("KEPT");
    repack(&kition_slide_pptx::export(&p).unwrap(), |parts| {
        edit(parts, PAGE, |xml| xml.replace("KEPT", notes).replace("</p:spTree>", &format!("{more}</p:spTree>")));
        edit(parts, RELS, |xml| {
            let add = [
                ("7", "image", "../media/notes.png", ""),
                ("8", "hyperlink", "https://example.com/a?b=1", " TargetMode=\"External\""),
                ("9", "slide", "../slides/slide2.xml", ""),
            ]
            .map(|(id, kind, target, mode)| format!(r#"<Relationship Id="rId{id}" Type="{REL}/{kind}" Target="{target}"{mode}/>"#));
            xml.replace("</Relationships>", &format!("{}</Relationships>", add.concat()))
        });
        parts.push(("ppt/media/notes.png".into(), png(7)));
    })
}

/// The target of the relationship that the attribute `attr` of the element after `mark` names.
fn target(bytes: &[u8], mark: &str, attr: &str) -> String {
    let page = text(bytes, PAGE);
    let after = page.split(mark).nth(1).unwrap_or_else(|| panic!("no {mark} in {page}"));
    let id = after.split(&format!("{attr}=\"")).nth(1).and_then(|rest| rest.split('"').next()).unwrap();
    let rels = text(bytes, RELS);
    let rel = rels.split("<Relationship ").find(|rel| rel.contains(&format!("Id=\"{id}\""))).unwrap_or_else(|| panic!("no {id} in {rels}"));
    rel.split("Target=\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_string()
}

fn notes(p: &mut SlideFile, notes: &str) {
    Arc::make_mut(&mut p.slides[0]).notes = if notes.is_empty() { TextBody::default() } else { TextBody::plain(notes) };
}

#[test]
fn changed_notes_are_written_in_the_page_the_file_had() {
    let mut p = kition_slide_pptx::import(&deck("What to say", &format!("{DATE}{DRAWN}"))).unwrap();
    assert_eq!(p.slides[0].notes.text(), "What to say");
    for (now, was) in [("What to say", "Said better"), ("Said better", "What to say"), ("", "Said better")] {
        notes(&mut p, now);
        let saved = kition_slide_pptx::export(&p).unwrap();
        let page = text(&saved, PAGE);
        assert!(page.contains(r#"<a:off x="111" y="222"/>"#) && page.contains("Friday"), "{page}");
        assert!(page.contains(now) && !page.contains(was), "{page}");
        let picture = target(&saved, "name=\"Sketch\"", "r:embed").replace("../", "ppt/");
        assert_eq!(parts(&saved).into_iter().find(|(name, _)| *name == picture).map(|(_, data)| data), Some(png(7)));
        assert_eq!(target(&saved, "name=\"Source\"", "r:id"), "https://example.com/a?b=1");
        assert!(target(&saved, "name=\"Next\"", "r:id").ends_with("slides/slide2.xml"));
        // Read again, the page is the one kept, and the notes are the slide's.
        let again = kition_slide_pptx::import(&saved).unwrap();
        assert_eq!(again.slides[0].notes, p.slides[0].notes);
        p = again;
    }
}

/// Notes typed on a page that had none leave what is drawn on it.
#[test]
fn notes_typed_on_a_page_with_a_drawing_leave_it() {
    let mut p = kition_slide_pptx::import(&deck("", DRAWN)).unwrap();
    assert!(p.slides[0].notes.is_empty());
    notes(&mut p, "Typed later");
    let saved = kition_slide_pptx::export(&p).unwrap();
    let page = text(&saved, PAGE);
    assert!(page.contains("Typed later") && page.contains("name=\"Sketch\""), "{page}");
    assert_eq!(kition_slide_pptx::import(&saved).unwrap().slides[0].notes.text(), "Typed later");
}

/// Two slides with the same page have the picture once; one whose page names a slide that is gone
/// has its notes on a page built for them.
#[test]
fn a_page_follows_its_slide() {
    let mut p = kition_slide_pptx::import(&deck("What to say", DRAWN)).unwrap();
    let mut copy = p.slides[0].as_ref().clone();
    copy.id = p.alloc_slide_id();
    p.slides.push(Arc::new(copy));
    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_eq!(parts(&saved).iter().filter(|(_, data)| *data == png(7)).count(), 1);
    assert!(text(&saved, "ppt/notesSlides/notesSlide3.xml").contains("name=\"Sketch\""));

    p.slides.remove(1);
    let saved = kition_slide_pptx::export(&p).unwrap();
    let page = text(&saved, PAGE);
    assert!(page.contains("What to say") && !page.contains("slide:"), "{page}");
    kition_slide_pptx::import(&saved).unwrap();
}

/// A page as Kition writes it says nothing to keep.
#[test]
fn a_page_with_only_the_notes_is_not_kept() {
    let mut p = SlideFile::default();
    notes(&mut p, "Only notes");
    let read = kition_slide_pptx::import(&kition_slide_pptx::export(&p).unwrap()).unwrap();
    assert_eq!((read.slides[0].notes.text().as_str(), &read.slides[0].notes_page), ("Only notes", &None));
}

#[test]
fn a_notes_page_past_what_is_kept_refuses_the_file() {
    let long = DATE.replace("Friday", &"x".repeat(1 << 20));
    let refused = kition_slide_pptx::import(&deck("What to say", &long)).map(|_| ()).expect_err("refused").to_string();
    assert!(refused.starts_with("too-large: ") && refused.contains("notes page"), "{refused}");
}

/// The page itself is small: what it comes to is its links' one long address, written at each.
#[test]
fn a_notes_page_whose_links_come_to_more_than_is_kept_refuses_the_file() {
    let page = deck("What to say", &DRAWN.repeat(20));
    let long = |bytes: usize| {
        repack(&page, |parts| {
            edit(parts, RELS, |xml| xml.replace("https://example.com/a?b=1", &format!("https://example.com/{}", "x".repeat(bytes))))
        })
    };
    assert!(kition_slide_pptx::import(&long(1 << 10)).unwrap().slides[0].notes_page.is_some());
    let refused = kition_slide_pptx::import(&long(100 << 10)).map(|_| ()).expect_err("refused").to_string();
    assert!(refused.starts_with("too-large: ") && refused.contains("notes page"), "{refused}");
}

/// Notes that are a slide number alone, with no text saved for it, were read as no notes.
#[test]
fn notes_that_are_only_a_field_are_notes() {
    use kition_slide_model::text::RunKind;
    let field = r#"</a:t></a:r><a:fld id="{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}" type="slidenum"><a:rPr/><a:t></a:t></a:fld><a:r><a:t>"#;
    let p = kition_slide_pptx::import(&deck(field, "")).unwrap();
    let runs: Vec<_> = p.slides[0].notes.paragraphs.iter().flat_map(|paragraph| &paragraph.runs).collect();
    assert!(runs.iter().any(|run| matches!(&run.kind, RunKind::Field { field, .. } if field == "slideNumber")), "{runs:?}");
}
