//! A saved PowerPoint file keeps what nobody changed as it was (`slide.file.presentations`,
//! kition-sdk `kition_office_core::original`): the very file when nothing was changed, and the very
//! bytes of the other slides, their pictures and their layouts when one slide was, also in a file
//! another program wrote with names, ids and content this kit does not know.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const NAME: &str = "Deck.pptx";
const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";

type Parts = BTreeMap<String, Vec<u8>>;

fn parts(bytes: &[u8]) -> Parts {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (entry.name().to_string(), data)
        })
        .collect()
}

fn package(parts: &Parts) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        out.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn text(parts: &Parts, name: &str) -> String {
    String::from_utf8(parts.get(name).unwrap_or_else(|| panic!("no {name} in {:?}", parts.keys())).clone()).unwrap()
}

fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// Four slides: a title, a text box, a picture beside its text, a chart beside its text.
fn deck() -> Vec<u8> {
    let mut doc = SlideDocument::create(NAME, 960, 540).unwrap();
    for n in 1..=4 {
        if n > 1 {
            run(&mut doc, "slide.new", json!({"layout": "blank"}));
        }
        run(&mut doc, "textBox.insert", json!({"text": format!("Words {n}"), "frame": {"x": 20, "y": 20, "width": 200, "height": 40}}));
        if n == 3 {
            run(&mut doc, "image.insert", json!({"name": "red.png", "data": RED, "frame": {"x": 100, "y": 100, "width": 50, "height": 50}}));
        }
        if n == 4 {
            let series = json!([{"name": "S", "values": [1, 2]}]);
            let frame = json!({"x": 100, "y": 100, "width": 300, "height": 200});
            run(&mut doc, "chart.insert", json!({"kind": "column", "categories": ["A", "B"], "series": series, "frame": frame}));
        }
    }
    doc.save(Some(NAME)).unwrap()
}

/// The deck as another program has it: its slides, picture and chart under other names, other
/// relationship ids, a comment in each slide and layout that no kit keeps, a part of its own and a
/// property of its own.
fn foreign() -> Vec<u8> {
    let renamed = |text: String| {
        text.replace("slides/slide", "slides/page")
            .replace("slides/_rels/slide", "slides/_rels/page")
            .replace("rId", "link")
            .replace("media/", "media/by-hand-")
            .replace("charts/chart", "charts/graph")
            .replace("charts/_rels/chart", "charts/_rels/graph")
    };
    let mut out = Parts::new();
    for (name, data) in parts(&deck()) {
        let text = String::from_utf8(data);
        let data = match text {
            Ok(text) if name.ends_with(".xml") || name.ends_with(".rels") => {
                let mut text = renamed(text);
                for root in ["</p:sld>", "</p:sldLayout>", "</p:sldMaster>", "</a:theme>", "</p:presentation>"] {
                    text = text.replace(root, &format!("<!-- by hand -->\n{root}"));
                }
                if name == "docProps/app.xml" {
                    text = text.replace("</Properties>", "<Manager>R. Lee</Manager></Properties>");
                }
                if name == "ppt/_rels/presentation.xml.rels" {
                    text = text.replace(
                        "</Relationships>",
                        "<Relationship Id=\"own\" Type=\"http://example.com/relationships/own\" Target=\"own/state.xml\"/></Relationships>",
                    );
                }
                text.into_bytes()
            }
            Ok(text) => text.into_bytes(),
            Err(binary) => binary.into_bytes(),
        };
        out.insert(renamed(name), data);
    }
    out.insert("ppt/own/state.xml".into(), b"<state xmlns=\"urn:example\">kept</state>".to_vec());
    package(&out)
}

/// What is not the same in two packages: the parts of both that differ, those only the first has,
/// those only the second has.
fn differences(before: &[u8], after: &[u8]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (before, after) = (parts(before), parts(after));
    let changed = before.iter().filter(|(name, data)| after.get(*name).is_some_and(|other| other != *data)).map(|(name, _)| name.clone()).collect();
    let gone = before.keys().filter(|name| !after.contains_key(*name)).cloned().collect();
    let new = after.keys().filter(|name| !before.contains_key(*name)).cloned().collect();
    (changed, gone, new)
}

/// The parts that differ, but for the statistics the file's properties give.
fn changed(before: &[u8], after: &[u8]) -> Vec<String> {
    let (changed, gone, new) = differences(before, after);
    assert_eq!((gone, new), (vec![], vec![]), "no part comes or goes");
    changed.into_iter().filter(|name| name != "docProps/app.xml").collect()
}

fn open(bytes: &[u8]) -> SlideDocument {
    SlideDocument::open(NAME, bytes).unwrap()
}

fn save(doc: &SlideDocument) -> Vec<u8> {
    doc.save(Some(NAME)).unwrap()
}

/// The words of every slide, in order.
fn words(bytes: &[u8]) -> Vec<Vec<String>> {
    let mut doc = open(bytes);
    let count = run(&mut doc, "file.inspect", json!({}))["slides"].as_array().unwrap().len();
    (0..count)
        .map(|index| {
            let seen = run(&mut doc, "slide.inspect", json!({"index": index}));
            seen["shapes"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|shape| shape["text"].as_str())
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .collect()
}

/// Writes `text` in the shape of slide `n` (from 1) that says `was`.
fn write(doc: &mut SlideDocument, n: usize, was: &str, text: &str) {
    let id = shape(doc, n, was);
    run(doc, "text.set", json!({"id": id, "text": text}));
}

fn shape(doc: &mut SlideDocument, n: usize, text: &str) -> Value {
    run(doc, "slide.go", json!({"index": n - 1}));
    let seen = run(doc, "slide.inspect", json!({"index": n - 1}));
    seen["shapes"].as_array().unwrap().iter().find(|shape| shape["text"] == text).unwrap_or_else(|| panic!("no {text} on slide {n}"))["toolId"]
        .clone()
}

fn slide(doc: &mut SlideDocument, n: usize) -> Value {
    run(doc, "file.inspect", json!({}))["slides"][n - 1]["id"].clone()
}

#[test]
fn a_file_nobody_changed_is_saved_as_it_is() {
    for file in [deck(), foreign()] {
        let mut doc = open(&file);
        assert!(save(&doc) == file, "opened and saved");
        // Reading changes nothing, and what was undone is not there.
        run(&mut doc, "slide.inspect", json!({"index": 2}));
        write(&mut doc, 2, "Words 2", "Other words");
        assert!(save(&doc) != file);
        run(&mut doc, "edit.undo", json!({}));
        assert!(save(&doc) == file, "changed and undone");
    }
}

#[test]
fn a_slide_changed_leaves_every_other_part_as_it_was() {
    let file = foreign();
    let mut doc = open(&file);
    write(&mut doc, 2, "Words 2", "Other words");
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), ["ppt/slides/page2.xml"]);
    assert!(text(&parts(&saved), "docProps/app.xml").contains("<Manager>R. Lee</Manager>"), "a property the kit does not know stays");
    let words = words(&saved);
    assert_eq!(words[1], ["Other words"]);
    assert_eq!((words[2].as_slice(), words[3].as_slice()), (["Words 3".to_owned()].as_slice(), ["Words 4".to_owned()].as_slice()));
}

/// A slide that changed is not written anew: its other shapes, and what this kit does not know of the
/// one that changed, are as the file has them.
#[test]
fn in_a_changed_slide_the_rest_is_as_it_was() {
    const PAGE: &str = "ppt/slides/page3.xml";
    let own = |tag: &str| format!("<{tag}:ext uri=\"{{0B5E2D1C-own}}\"><own:mark xmlns:own=\"urn:example\"/></{tag}:ext>");
    let mut all = parts(&foreign());
    let page = text(&all, PAGE)
        .replace("<p:sp>", "<!-- the words -->\n<p:sp>")
        .replace("<a:rPr/>", "<a:rPr dirty=\"0\" err=\"1\"/>")
        .replace("<a:blip ", "<a:blip cstate=\"print\" ")
        .replace("<p:pic>", "\n  <p:pic>")
        .replace("<!-- by hand -->", &format!("<p:extLst>{}</p:extLst>", own("p")));
    for piece in ["<!-- the words -->", "err=\"1\"", "cstate=\"print\"", "own:mark"] {
        assert!(page.contains(piece), "{piece}: {page}");
    }
    all.insert(PAGE.into(), page.clone().into_bytes());
    let file = package(&all);

    let mut doc = open(&file);
    assert!(save(&doc) == file);
    write(&mut doc, 3, "Words 3", "Words three");
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), [PAGE]);
    assert_eq!(text(&parts(&saved), PAGE), page.replace(">Words 3<", ">Words three<"));

    // The picture is moved: the words stay, and so does what is said of the picture.
    let mut doc = open(&file);
    let picture = run(&mut doc, "slide.inspect", json!({"index": 2}))["shapes"][1]["toolId"].clone();
    run(&mut doc, "slide.go", json!({"index": 2}));
    run(&mut doc, "shape.setFrame", json!({"ids": [picture], "frame": {"x": 200, "y": 100, "width": 50, "height": 50}}));
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), [PAGE]);
    assert_eq!(text(&parts(&saved), PAGE), page.replace("<a:off x=\"1270000\"", "<a:off x=\"2540000\""));
}

#[test]
fn slides_keep_their_parts_when_others_go_come_or_move() {
    let file = foreign();
    let list = ["[Content_Types].xml", "ppt/_rels/presentation.xml.rels", "ppt/presentation.xml"];
    let but = |mut changed: Vec<String>| {
        changed.retain(|name| name != "docProps/app.xml" && !list.contains(&name.as_str()));
        changed
    };

    // The second goes: its part does, and the third and fourth are the parts they were.
    let mut doc = open(&file);
    let second = slide(&mut doc, 2);
    run(&mut doc, "slide.delete", json!({"ids": [second]}));
    let saved = save(&doc);
    let (differ, gone, new) = differences(&file, &saved);
    assert_eq!(but(differ), Vec::<String>::new());
    assert_eq!(gone.iter().filter(|name| !name.ends_with(".rels")).collect::<Vec<_>>(), ["ppt/slides/page2.xml"]);
    assert_eq!(new, Vec::<String>::new());
    assert!(!text(&parts(&saved), "[Content_Types].xml").contains("page2.xml"));
    assert_eq!(words(&saved)[1..], [["Words 3"], ["Words 4"]]);
    // Taken back, the file is the one it was.
    run(&mut doc, "edit.undo", json!({}));
    assert!(save(&doc) == file);

    // The last comes first.
    let mut doc = open(&file);
    let last = slide(&mut doc, 4);
    run(&mut doc, "slide.move", json!({"ids": [last], "to": 1}));
    let saved = save(&doc);
    let (differ, gone, new) = differences(&file, &saved);
    assert_eq!((but(differ), gone, new), (vec![], vec![], vec![]));
    assert_eq!(words(&saved)[0], ["Words 4"]);

    // A copy is a part of its own; the slide it is of stays as it was.
    let mut doc = open(&file);
    let second = slide(&mut doc, 2);
    run(&mut doc, "slide.duplicate", json!({"ids": [second]}));
    let saved = save(&doc);
    let (differ, gone, new) = differences(&file, &saved);
    assert_eq!((but(differ), gone), (vec![], vec![]));
    assert_eq!(new.iter().filter(|name| !name.ends_with(".rels")).count(), 1, "{new:?}");
    assert_eq!(words(&saved)[1..], [["Words 2"], ["Words 2"], ["Words 3"], ["Words 4"]]);
}

#[test]
fn a_slide_hidden_or_with_its_first_notes_is_written_and_no_other() {
    let file = foreign();
    let mut doc = open(&file);
    let third = slide(&mut doc, 3);
    run(&mut doc, "slide.hide", json!({"ids": [third], "hidden": true}));
    let saved = save(&doc);
    assert_eq!(changed(&file, &saved), ["ppt/slides/page3.xml"]);
    assert!(text(&parts(&saved), "ppt/slides/page3.xml").contains("show=\"0\""));

    let mut doc = open(&file);
    let second = slide(&mut doc, 2);
    run(&mut doc, "slide.notes", json!({"id": second, "text": "Say hello"}));
    let saved = save(&doc);
    let (differ, gone, new) = differences(&file, &saved);
    assert_eq!(gone, Vec::<String>::new());
    assert!(new.iter().any(|name| name.starts_with("ppt/notesSlides/")), "{new:?}");
    for page in ["ppt/slides/page1.xml", "ppt/slides/page3.xml", "ppt/slides/page4.xml", "ppt/slideMasters/slideMaster1.xml"] {
        assert!(!differ.iter().any(|name| name == page), "{page} is as it was");
    }
    let mut again = open(&saved);
    let seen = run(&mut again, "slide.inspect", json!({"index": 1}));
    assert_eq!(seen["notes"], "Say hello");
}

/// The words of a link do not say where it leads: its address is in the slide's relationships.
#[test]
fn a_link_that_leads_elsewhere_is_written() {
    let link = |doc: &mut SlideDocument, url: &str| {
        let id = shape(doc, 2, "Words 2");
        run(doc, "link.insert", json!({"ids": [id], "url": url}));
    };
    let mut doc = open(&deck());
    link(&mut doc, "https://example.com/old");
    let file = save(&doc);
    let mut doc = open(&file);
    link(&mut doc, "https://example.com/new");
    let saved = save(&doc);
    let part = parts(&saved).into_iter().find(|(_, data)| String::from_utf8_lossy(data).contains("example.com")).unwrap();
    let relationships = String::from_utf8(part.1).unwrap();
    assert!(relationships.contains("https://example.com/new") && !relationships.contains("https://example.com/old"), "{relationships}");
    assert_eq!(changed(&file, &saved).iter().filter(|name| !name.contains("slide2.xml")).count(), 0);
}

#[test]
fn a_save_that_did_not_reach_the_file_is_no_file() {
    let file = foreign();
    let mut doc = open(&file);
    write(&mut doc, 2, "Words 2", "Other words");
    // Given to the host, which could not write it: the next save is over the file still.
    assert_eq!(changed(&file, &save(&doc)), ["ppt/slides/page2.xml"]);
    run(&mut doc, "edit.undo", json!({}));
    assert!(save(&doc) == file);

    // Written: the next is over the new one, which has all the first had.
    write(&mut doc, 2, "Words 2", "Other words");
    let first = save(&doc);
    doc.mark_saved();
    assert!(save(&doc) == first, "saved again with nothing changed");
    write(&mut doc, 3, "Words 3", "More words");
    let second = save(&doc);
    assert_eq!(changed(&first, &second), ["ppt/slides/page3.xml"]);
    assert_eq!(changed(&file, &second), ["ppt/slides/page2.xml", "ppt/slides/page3.xml"]);
    doc.mark_saved();
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(words(&save(&doc))[2], ["Words 3"], "undone after a save");
}

/// A copy is no file of this presentation, though it is made while a save is on its way to the host:
/// the next save is over the file that was saved, which has a slide the copy lacks.
#[test]
fn a_copy_made_during_a_save_is_not_the_file() {
    for export in [false, true] {
        let mut doc = open(&foreign());
        write(&mut doc, 2, "Words 2", "Other words");
        let saved = save(&doc);
        let third = slide(&mut doc, 3);
        run(&mut doc, "slide.delete", json!({"ids": [third]}));
        let copy = if export {
            let answer = run(&mut doc, "file.export", json!({"format": "pptx"}));
            kition_slide_engine::cmd::base64_decode(answer["data"].as_str().unwrap()).unwrap()
        } else {
            doc.copy_as("Copy.pptx").unwrap()
        };
        assert_eq!(words(&copy).len(), 3);
        doc.mark_saved();
        run(&mut doc, "edit.undo", json!({}));
        assert!(save(&doc) == saved, "exported: {export}");
    }
}

#[test]
fn a_template_of_a_presentation_has_its_slides_as_they_were() {
    let file = foreign();
    let saved = open(&file).save(Some("Deck.potx")).unwrap();
    let (mut differ, gone, new) = differences(&file, &saved);
    differ.retain(|name| !["[Content_Types].xml", "ppt/presentation.xml", "ppt/_rels/presentation.xml.rels"].contains(&name.as_str()));
    assert_eq!((differ, gone, new), (vec![], vec![], vec![]));
    assert!(text(&parts(&saved), "[Content_Types].xml").contains("presentationml.template.main+xml"));
    assert!(text(&parts(&file), "[Content_Types].xml").contains("presentationml.presentation.main+xml"));
}

/// As Kition Desktop opens a file it has seen before: with the KDM state stored beside it.
#[test]
fn a_file_opened_with_its_kdm_state_is_saved_over_it() {
    let file = foreign();
    let mut first = open(&file);
    let (snapshot, blobs) = (first.snapshot().unwrap(), first.blobs().unwrap());
    for unchanged in [true, false] {
        let mut doc = SlideDocument::open_with_kdm_state_keeping(NAME, &file, &snapshot, &blobs, unchanged).unwrap();
        assert!(save(&doc) == file, "nothing changed");
        write(&mut doc, 2, "Words 2", "Other words");
        assert_eq!(changed(&file, &save(&doc)), ["ppt/slides/page2.xml"]);
    }
    // Changed by another program since: that file is the one saved over.
    let mut other = open(&file);
    write(&mut other, 4, "Words 4", "Their words");
    let newer = save(&other);
    let mut doc = SlideDocument::open_with_kdm_state_keeping(NAME, &newer, &snapshot, &blobs, false).unwrap();
    write(&mut doc, 2, "Words 2", "Other words");
    let saved = save(&doc);
    assert_eq!(changed(&newer, &saved), ["ppt/slides/page2.xml"]);
    assert_eq!(words(&saved)[3], ["Their words"]);
}

/// A file read again while it is open is the one saved over from then on.
#[test]
fn a_file_read_again_is_saved_over() {
    for edited in [false, true] {
        let file = foreign();
        let mut doc = open(&file);
        let mut file = file;
        if edited {
            write(&mut doc, 2, "Words 2", "My words");
            file = save(&doc);
            doc.mark_saved();
        }
        let mut other = open(&file);
        write(&mut other, 4, "Words 4", "Their words");
        let newer = save(&other);
        let fresh = open(&newer);
        assert_eq!(doc.reconcile_reread(&fresh), Ok(true));
        assert!(save(&doc) == newer, "read again and saved (edited before: {edited})");
        write(&mut doc, 3, "Words 3", "More words");
        assert_eq!(changed(&newer, &save(&doc)), ["ppt/slides/page3.xml"], "edited before: {edited}");
    }
}

/// Two slides with one number, as a careless program writes them: each is the part it was.
#[test]
fn two_slides_with_one_number_stay_two() {
    let mut damaged = parts(&foreign());
    let list = text(&damaged, "ppt/presentation.xml");
    let numbers: Vec<&str> = list.split("<p:sldId id=\"").skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
    assert_eq!(numbers.len(), 4);
    let twice = list.replace(&format!("<p:sldId id=\"{}\"", numbers[2]), &format!("<p:sldId id=\"{}\"", numbers[1]));
    damaged.insert("ppt/presentation.xml".into(), twice.into_bytes());
    let file = package(&damaged);
    let mut doc = open(&file);
    assert!(save(&doc) == file);
    write(&mut doc, 1, "Words 1", "Other words");
    let saved = save(&doc);
    assert!(
        !changed(&file, &saved).iter().any(|name| ["ppt/slides/page2.xml", "ppt/slides/page3.xml", "ppt/slides/page4.xml"].contains(&name.as_str()))
    );
    assert_eq!(words(&saved)[1..], [["Words 2"], ["Words 3"], ["Words 4"]]);
}

/// A new presentation made from a file has its slides as they are, and nothing of the file's past.
#[test]
fn a_new_presentation_from_a_file_has_its_slides_as_they_were() {
    let file = foreign();
    let params = serde_json::from_value(json!({"now": "2026-12-26T10:00:00Z"})).unwrap();
    let made = SlideDocument::instantiate_format(&file, "pptx", &params).unwrap().bytes;
    let (differ, gone, new) = differences(&file, &made);
    assert_eq!((gone, new), (vec![], vec![]));
    let of_the_file = ["[Content_Types].xml", "ppt/presentation.xml", "ppt/_rels/presentation.xml.rels"];
    assert!(
        differ.iter().all(|name| name.starts_with("docProps/") || name.starts_with("_rels/") || of_the_file.contains(&name.as_str())),
        "{differ:?}"
    );
    let made = parts(&made);
    assert!(text(&made, "docProps/core.xml").contains("2026-12-26T10:00:00Z"));
    assert!(!text(&made, "docProps/app.xml").contains("R. Lee"), "what the file's properties said besides stays behind");
}
