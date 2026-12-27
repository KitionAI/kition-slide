//! A presentation written over the file it was read from ([`kition_slide_pptx::export_over`]): its
//! properties are changed one by one, and what each part is called stays.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{parts, repack, text};
use kition_office_core::original::Source;
use kition_slide_model::{SlideFile, defaults};

/// `bytes` read, changed by `edit` and written over itself.
fn over(bytes: &[u8], edit: impl Fn(&mut SlideFile)) -> Vec<u8> {
    let (read, names) = kition_slide_pptx::import_named(bytes).unwrap();
    let source = Source::read(names.format(), bytes.to_vec(), ());
    let mut now = read.clone();
    edit(&mut now);
    kition_slide_pptx::export_over(&now, &read, source.file().unwrap(), &names, "pptx").unwrap().0
}

fn differ(before: &[u8], after: &[u8]) -> Vec<String> {
    let (before, after) = (parts(before), parts(after));
    let names = |parts: &common::Parts| parts.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&before), names(&after));
    before.iter().zip(&after).filter(|(was, is)| was != is).map(|((name, _), _)| name.clone()).collect()
}

/// A deck with properties this kit does not know, laid out as no kit writes them.
fn deck() -> Vec<u8> {
    let mut p = defaults::new_slide_file(None);
    p.props.title = "Plan".into();
    p.props.author = "Lee".into();
    repack(&kition_slide_pptx::export(&p).unwrap(), |parts| {
        for (name, data) in parts {
            let text = |data: &[u8]| String::from_utf8(data.to_vec()).unwrap();
            if name == "docProps/core.xml" {
                *data =
                    text(data).replace("</cp:coreProperties>", "\n  <cp:contentStatus>Draft</cp:contentStatus>\n</cp:coreProperties>").into_bytes();
            }
            if name == "docProps/app.xml" {
                *data = text(data).replace("</Properties>", "\n  <Manager>R. Lee</Manager>\n</Properties>").into_bytes();
            }
        }
    })
}

#[test]
fn a_new_title_changes_the_title_alone() {
    let file = deck();
    assert!(over(&file, |_| {}) == file, "nothing changed: the very file");
    let saved = over(&file, |p| p.props.title = "Budget".into());
    assert_eq!(differ(&file, &saved), ["docProps/core.xml"]);
    assert_eq!(text(&saved, "docProps/core.xml"), text(&file, "docProps/core.xml").replace(">Plan<", ">Budget<"));
    assert_eq!(kition_slide_pptx::import(&saved).unwrap().props.title, "Budget");
}

/// What a kit's own writing gives for the same presentation, read again, is what the file saved
/// over the original gives.
#[test]
fn written_over_its_file_a_presentation_reads_as_written_alone() {
    let file = deck();
    let edit = |p: &mut SlideFile| {
        let copy = p.slides.first().unwrap().clone();
        let id = p.alloc_slide_id();
        p.slides.push(copy);
        std::sync::Arc::make_mut(p.slides.last_mut().unwrap()).id = id;
        p.props.author.clear();
    };
    let mut alone = kition_slide_pptx::import(&file).unwrap();
    edit(&mut alone);
    let alone = kition_slide_pptx::import(&kition_slide_pptx::export(&alone).unwrap()).unwrap();
    let saved = kition_slide_pptx::import(&over(&file, edit)).unwrap();
    assert_eq!(serde_json::to_value(&saved.slides).unwrap(), serde_json::to_value(&alone.slides).unwrap());
    assert_eq!((saved.props.author.as_str(), saved.props.title.as_str()), ("", "Plan"));
}

/// The reader gives a slide whose layout the file does not hold a layout of its own; written with
/// it, the slide's master lists it.
#[test]
fn a_layout_made_for_a_slide_is_one_its_master_lists() {
    let file = repack(&deck(), |parts| {
        parts.retain(|(name, _)| !name.contains("/slideLayouts/"));
        for (name, data) in parts {
            let mut text = String::from_utf8(data.clone()).unwrap();
            if name == "[Content_Types].xml" || name.ends_with("slideMaster1.xml.rels") {
                let kept = |piece: &&str| !piece.contains("slideLayout");
                text = text.split_inclusive('>').filter(kept).collect();
            } else if name.ends_with("slideMaster1.xml") {
                let (before, rest) = text.split_once("<p:sldLayoutIdLst>").unwrap();
                text = format!("{before}{}", rest.split_once("</p:sldLayoutIdLst>").unwrap().1);
            }
            *data = text.into_bytes();
        }
    });
    assert!(over(&file, |_| {}) == file, "nothing changed: the very file");
    let saved = over(&file, |p| std::sync::Arc::make_mut(p.slides.first_mut().unwrap()).hidden = true);
    let leads = |name: &str| {
        let rels = text(&saved, name);
        let to: Vec<String> = rels.split("slideLayouts/").skip(1).map(|rest| rest.split('"').next().unwrap().to_owned()).collect();
        to
    };
    let layout = leads("ppt/slides/_rels/slide1.xml.rels");
    assert_eq!(layout.len(), 1);
    assert!(leads("ppt/slideMasters/_rels/slideMaster1.xml.rels").contains(layout.first().unwrap()));
    assert!(text(&saved, "ppt/slideMasters/slideMaster1.xml").contains("<p:sldLayoutIdLst>"));
}

/// Whether the title slides hide the footer row is the presentation part's to say
/// (`showSpecialPlsOnTitleSld`): it is written there, read again, and taken out when they show it.
#[test]
fn title_slides_that_hide_their_footers_say_so_in_the_file() {
    let file = deck();
    assert!(!kition_slide_pptx::import(&file).unwrap().header_footer.hide_on_title);
    let hidden = over(&file, |p| p.header_footer.hide_on_title = true);
    for (name, was) in parts(&file) {
        let is = parts(&hidden).into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no {name}")).1;
        assert_eq!(was == is, name != "ppt/presentation.xml", "{name}: {}", String::from_utf8_lossy(&is));
    }
    assert_eq!(text(&hidden, "ppt/presentation.xml").matches(r#" showSpecialPlsOnTitleSld="0""#).count(), 1);
    assert!(kition_slide_pptx::import(&hidden).unwrap().header_footer.hide_on_title);
    let shown = over(&hidden, |p| p.header_footer.hide_on_title = false);
    assert_eq!(text(&shown, "ppt/presentation.xml"), text(&file, "ppt/presentation.xml"));
}
