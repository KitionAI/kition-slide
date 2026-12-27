//! Ordered server batches carried through Slide's KDM state port, two and three engines driven
//! directly (the development host has no ordering transport): every writer's screen is the agreed
//! deck plus its own pending edits, and once everything is acknowledged every engine holds the same
//! bytes, also after a cold reopen of a saved checkpoint.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::kdm::live_port::LiveRequest;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const FILE: &str = "Writers.kslide";

fn write(doc: &mut SlideDocument, request: LiveRequest) {
    request.through(|ticket| doc.import_changes(ticket).map(|_| ()), str::to_owned).unwrap();
}

fn read(doc: &mut SlideDocument, request: LiveRequest) -> Vec<u8> {
    request.through(|ticket| doc.export_changes(ticket), str::to_owned).unwrap()
}

/// Saves `doc` with its KDM state and opens that checkpoint cold: the same version, snapshot and file
/// bytes, nothing to save.
fn checkpoint(doc: &mut SlideDocument) -> SlideDocument {
    let file = doc.save(None).unwrap();
    let snapshot = doc.snapshot().unwrap();
    let blobs = doc.blobs().unwrap();
    let mut back = SlideDocument::open_with_kdm_state(FILE, &file, &snapshot, &blobs).unwrap();
    assert_eq!(back.version().unwrap(), doc.version().unwrap(), "reopening the checkpoint moved its version");
    assert!(back.snapshot().unwrap() == snapshot, "the checkpoint reopens with other snapshot bytes");
    assert!(back.save(None).unwrap() == file, "the checkpoint reopens with other file bytes");
    assert!(!back.dirty(), "the reopened checkpoint has something to save");
    back
}

/// Starts each engine at `seq`: none of them has anything to submit.
fn start(docs: &mut [SlideDocument], seq: u64) {
    for doc in docs.iter_mut() {
        let version = doc.version().unwrap();
        write(doc, LiveRequest::Start(seq));
        assert_eq!(doc.version().unwrap(), version, "starting live editing changed the version");
        assert!(read(doc, LiveRequest::Export).is_empty(), "a writer that edited nothing has something to submit");
    }
}

/// The assets `doc` names with their bytes, as its editor keeps them in the host's store.
fn host_store(doc: &SlideDocument) -> std::collections::BTreeMap<String, Vec<u8>> {
    doc.assets()
        .as_array()
        .unwrap()
        .iter()
        .map(|asset| asset["asset"].as_str().unwrap().to_owned())
        .map(|reference| {
            let bytes = doc.asset_bytes(&reference);
            (reference, bytes)
        })
        .collect()
}

/// `who` submits what it has pending; the host accepts it at the next sequence, acknowledges it to
/// its author and sends the same bytes to everyone else, in order. A batch carries no media bytes:
/// each receiver's editor reads the assets its engine wants from the host's store.
fn submit(docs: &mut [SlideDocument], who: usize, seq: &mut u64) {
    let changes = read(&mut docs[who], LiveRequest::Export);
    if changes.is_empty() {
        return;
    }
    assert!(docs[who].blobs().unwrap().is_empty(), "a batch carries no media bytes");
    let store = host_store(&docs[who]);
    *seq += 1;
    for (index, doc) in docs.iter_mut().enumerate() {
        if index == who {
            write(doc, LiveRequest::Accept(*seq, changes.clone()));
        } else {
            let receive = kition_kit::session::__live_receive(&*doc, *seq, &changes);
            write(doc, receive);
            for reference in doc.wanted_assets() {
                if let Some(bytes) = store.get(&reference) {
                    doc.add_asset(&reference, bytes).unwrap();
                }
            }
        }
    }
}

/// Every writer submits until nobody has anything pending; then all hold the same snapshot.
fn settle(docs: &mut [SlideDocument], seq: &mut u64) -> Vec<u8> {
    for _ in 0..8 {
        for who in 0..docs.len() {
            submit(docs, who, seq);
        }
        if docs.iter_mut().all(|doc| read(doc, LiveRequest::Export).is_empty()) {
            break;
        }
    }
    let agreed = docs[0].snapshot().unwrap();
    for (index, doc) in docs.iter_mut().enumerate() {
        assert!(read(doc, LiveRequest::Export).is_empty(), "writer {index} still has edits pending");
        assert!(doc.snapshot().unwrap() == agreed, "writer {index} holds other snapshot bytes");
    }
    agreed
}

fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    KitDocument::execute(doc, command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// The id of the slide at `at` (from 0), as commands take it.
fn slide_id(doc: &mut SlideDocument, at: usize) -> Value {
    run(doc, "file.inspect", json!({}))["slides"][at]["id"].clone()
}

fn shapes(doc: &mut SlideDocument, slide: usize) -> Vec<Value> {
    run(doc, "slide.inspect", json!({ "index": slide, "select": false }))["shapes"].as_array().unwrap().clone()
}

fn shape(doc: &mut SlideDocument, slide: usize, id: &Value) -> Value {
    shapes(doc, slide).into_iter().find(|shape| &shape["id"] == id).unwrap_or(Value::Null)
}

fn text(doc: &mut SlideDocument, slide: usize, id: &Value) -> String {
    shape(doc, slide, id)["text"].as_str().unwrap_or_default().to_owned()
}

fn fill(doc: &mut SlideDocument, slide: usize, id: &Value) -> String {
    shape(doc, slide, id)["fill"].to_string().to_ascii_lowercase()
}

fn rect(doc: &mut SlideDocument, x: i64, y: i64, words: &str) -> Value {
    let id = run(doc, "shape.insert", json!({ "preset": "rect", "frame": {"x": x, "y": y, "width": 120, "height": 80} }))["id"].clone();
    run(doc, "text.set", json!({ "id": id, "text": words }));
    run(doc, "text.exit", json!({}));
    id
}

fn type_at(doc: &mut SlideDocument, id: &Value, at: [usize; 2], words: &str) {
    run(doc, "text.edit", json!({ "id": id, "at": at }));
    run(doc, "text.insert", json!({ "text": words }));
}

/// A deck of one blank slide with three text rectangles, and a second writer opened on its saved
/// checkpoint.
fn pair() -> (Vec<SlideDocument>, [Value; 3]) {
    let mut a = SlideDocument::create(FILE, 960, 540).unwrap();
    run(&mut a, "slide.new", json!({ "layout": "blank" }));
    let first = slide_id(&mut a, 0);
    run(&mut a, "slide.delete", json!({ "ids": [first] }));
    let ids = [rect(&mut a, 40, 40, "ab"), rect(&mut a, 300, 40, "cd"), rect(&mut a, 560, 40, "ef")];
    let b = checkpoint(&mut a);
    let mut docs = vec![a, b];
    start(&mut docs, 0);
    (docs, ids)
}

#[test]
fn live_editing_two_writers_keep_their_edits_of_different_shapes() {
    let (mut docs, [first, second, _]) = pair();
    let mut seq = 0;
    run(&mut docs[0], "shape.fill", json!({ "ids": [first], "color": {"rgb": "#ff0000"} }));
    // The host can ask which objects a batch touched, on a KDM state at the batch's base.
    let batch = read(&mut docs[0], LiveRequest::Export);
    let touched: Vec<Vec<String>> = serde_json::from_slice(&read(&mut docs[1], LiveRequest::TouchedObjects(vec![batch]))).unwrap();
    run(&mut docs[0], "edit.select", json!({ "ids": [first] }));
    let object = run(&mut docs[0], "presence.selection", json!({}))["objects"][0].as_str().map(str::to_owned).expect("the shape's object id");
    assert!(touched[0].contains(&object), "the fill touched its shape: {touched:?}");
    run(&mut docs[1], "shape.fill", json!({ "ids": [second], "color": {"rgb": "#0000ff"} }));
    run(&mut docs[1], "shape.move", json!({ "ids": [second], "dx": 15, "dy": 5 }));
    // The second writer's edits are pending when the first's arrive: they are carried over them.
    submit(&mut docs, 0, &mut seq);
    submit(&mut docs, 1, &mut seq);
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert!(fill(doc, 0, &first).contains("ff0000"), "the first writer's fill: {}", fill(doc, 0, &first));
        assert!(fill(doc, 0, &second).contains("0000ff"), "the second writer's fill: {}", fill(doc, 0, &second));
        assert_eq!(shape(doc, 0, &second)["frame"]["x"].as_f64(), Some(315.0), "the second writer's move");
    }
}

#[test]
fn live_editing_two_writers_typing_in_one_shape_keep_both_and_the_caret_follows() {
    let (mut docs, [first, ..]) = pair();
    let mut seq = 0;
    type_at(&mut docs[0], &first, [0, 1], "雪");
    type_at(&mut docs[1], &first, [0, 1], "🌙");
    submit(&mut docs, 0, &mut seq);
    // The second writer's caret is still after its own character: it goes on typing there.
    run(&mut docs[1], "text.insert", json!({ "text": "!" }));
    submit(&mut docs, 1, &mut seq);
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert_eq!(text(doc, 0, &first), "a雪🌙!b", "both writers' characters, the agreed one first");
    }
    // Personal undo: the second writer's typing goes, the first writer's stays.
    assert!(docs[1].undo().unwrap().0);
    submit(&mut docs, 1, &mut seq);
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert_eq!(text(doc, 0, &first), "a雪b");
    }
}

#[test]
fn live_editing_reordering_slides_against_an_edit_keeps_both() {
    let (mut docs, [first, ..]) = pair();
    let mut seq = 0;
    run(&mut docs[0], "slide.new", json!({ "layout": "blank" }));
    run(&mut docs[0], "slide.new", json!({ "layout": "blank" }));
    submit(&mut docs, 0, &mut seq);
    // The first writer moves the shapes' slide last; the second restyles a shape on it meanwhile.
    let moved = slide_id(&mut docs[0], 0);
    run(&mut docs[0], "slide.move", json!({ "ids": [moved], "to": 3 }));
    run(&mut docs[1], "slide.go", json!({ "index": 0 }));
    run(&mut docs[1], "shape.fill", json!({ "ids": [first], "color": {"rgb": "#00ff00"} }));
    submit(&mut docs, 1, &mut seq);
    submit(&mut docs, 0, &mut seq);
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert_eq!(shapes(doc, 0).len(), 0, "the moved slide left the front");
        assert!(fill(doc, 2, &first).contains("00ff00"), "the edit followed its slide: {}", fill(doc, 2, &first));
    }
}

#[test]
fn live_editing_a_deleted_shape_takes_a_concurrent_edit_with_it() {
    for deleted_first in [true, false] {
        let (mut docs, [first, second, _]) = pair();
        let mut seq = 0;
        run(&mut docs[0], "shape.delete", json!({ "ids": [first] }));
        // The second writer restyles the shape and is typing in it when the deletion arrives.
        run(&mut docs[1], "shape.fill", json!({ "ids": [first], "color": {"rgb": "#123456"} }));
        type_at(&mut docs[1], &first, [0, 2], "z");
        if deleted_first {
            submit(&mut docs, 0, &mut seq);
            let inspected = docs[1].inspect().unwrap();
            assert_ne!(inspected["editingText"], json!(true), "the deleted shape's text is no longer being edited: {inspected}");
            // The writer goes on working.
            run(&mut docs[1], "shape.fill", json!({ "ids": [second], "color": {"rgb": "#654321"} }));
        }
        settle(&mut docs, &mut seq);
        for doc in &mut docs {
            assert!(shape(doc, 0, &first).is_null(), "the deletion takes effect");
            assert_eq!(shapes(doc, 0).len(), 2);
        }
    }
}

#[test]
fn live_editing_undo_takes_back_only_ones_own_multi_shape_step() {
    let (mut docs, [first, second, third]) = pair();
    let mut seq = 0;
    let before = [fill(&mut docs[0], 0, &first), fill(&mut docs[0], 0, &second)];
    run(&mut docs[0], "shape.fill", json!({ "ids": [first, second], "color": {"rgb": "#ff0000"} }));
    submit(&mut docs, 0, &mut seq);
    run(&mut docs[1], "shape.fill", json!({ "ids": [third], "color": {"rgb": "#0000ff"} }));
    type_at(&mut docs[1], &first, [0, 0], ">");
    submit(&mut docs, 1, &mut seq);
    assert!(docs[0].undo().unwrap().0, "the first writer has its own step to undo");
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert_eq!([fill(doc, 0, &first), fill(doc, 0, &second)], before, "both shapes of the undone step are back");
        assert!(fill(doc, 0, &third).contains("0000ff"), "the other writer's fill stays");
        assert_eq!(text(doc, 0, &first), ">ab", "the other writer's typing stays");
    }
    // Redo brings the step back for everyone.
    assert!(docs[0].redo().unwrap().0);
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert!(fill(doc, 0, &second).contains("ff0000"));
    }
}

#[test]
fn live_editing_three_writers_late_join_soak_and_cold_reopen() {
    let (mut docs, ids) = pair();
    let mut seq = 0;
    type_at(&mut docs[0], &ids[0], [0, 0], "join ");
    submit(&mut docs, 0, &mut seq);
    // A late writer opens the checkpoint saved at the agreed head.
    let mut late = checkpoint(&mut docs[1]);
    write(&mut late, LiveRequest::Start(seq));
    assert!(read(&mut late, LiveRequest::Export).is_empty(), "a late writer starts with nothing to submit");
    docs.push(late);
    run(&mut docs[2], "shape.fill", json!({ "ids": [ids[2]], "color": {"rgb": "#abcdef"} }));
    submit(&mut docs, 2, &mut seq);
    let mut seed = 2_026_u32;
    for round in 0..60 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let who = (seed >> 16) as usize % 3;
        let id = &ids[(seed >> 8) as usize % 3];
        let doc = &mut docs[who];
        match (seed >> 4) % 7 {
            0 => {
                type_at(doc, id, [0, 0], "x");
                run(doc, "text.exit", json!({}));
            }
            1 => {
                run(doc, "shape.fill", json!({ "ids": [id], "color": { "rgb": format!("#{:06x}", seed & 0xff_ffff) } }));
            }
            2 => {
                run(doc, "shape.move", json!({ "ids": [id], "dx": (seed % 7) as i64 - 3, "dy": 1 }));
            }
            3 => {
                run(doc, "shape.insert", json!({ "preset": "ellipse", "frame": {"x": 20 + (round % 9) * 40, "y": 400, "width": 30, "height": 30} }));
            }
            4 => {
                run(doc, "slide.new", json!({ "layout": "blank" }));
                run(doc, "slide.go", json!({ "index": 0 }));
            }
            5 => {
                let first = slide_id(doc, 0);
                run(doc, "slide.rename", json!({ "id": first, "name": format!("Round {round}") }));
            }
            _ => {
                let _ = doc.undo().unwrap();
                run(doc, "slide.go", json!({ "index": 0 }));
            }
        }
        if seed & 1 == 0 {
            submit(&mut docs, (seed >> 24) as usize % 3, &mut seq);
        }
    }
    let agreed = settle(&mut docs, &mut seq);
    let version = docs[0].version().unwrap();
    for doc in &mut docs {
        assert_eq!(doc.version().unwrap(), version, "every writer is at the agreed version");
        let mut cold = checkpoint(doc);
        assert!(cold.snapshot().unwrap() == agreed, "a cold reopen holds the agreed snapshot");
        write(&mut cold, LiveRequest::Start(seq));
        assert!(read(&mut cold, LiveRequest::Export).is_empty(), "a cold reopen has nothing to submit");
    }
}

#[test]
fn live_editing_concurrent_new_slides_keep_distinct_file_ids_on_every_writer() {
    let (mut docs, _) = pair();
    let mut seq = 0;
    run(&mut docs[0], "slide.new", json!({ "layout": "blank" }));
    run(&mut docs[1], "slide.new", json!({ "layout": "blank" }));
    submit(&mut docs, 0, &mut seq);
    submit(&mut docs, 1, &mut seq);
    let agreed = settle(&mut docs, &mut seq);
    for doc in &mut docs {
        let slides = run(doc, "file.inspect", json!({}))["slides"].as_array().unwrap().len();
        assert_eq!(slides, 3, "both new slides are kept");
        let mut cold = checkpoint(doc);
        assert!(cold.snapshot().unwrap() == agreed);
        let saved = SlideDocument::open(FILE, &cold.save(None).unwrap()).unwrap();
        assert!(!saved.dirty());
    }
}

/// Three writers on a deck whose first shape holds `words` (`\n` between paragraphs).
fn three(words: &str) -> (Vec<SlideDocument>, Value) {
    let mut a = SlideDocument::create(FILE, 960, 540).unwrap();
    run(&mut a, "slide.new", json!({ "layout": "blank" }));
    let first = slide_id(&mut a, 0);
    run(&mut a, "slide.delete", json!({ "ids": [first] }));
    let id = rect(&mut a, 40, 40, words);
    let b = checkpoint(&mut a);
    let c = checkpoint(&mut a);
    let mut docs = vec![a, b, c];
    start(&mut docs, 0);
    (docs, id)
}

#[test]
fn live_editing_typing_in_a_paragraph_another_writer_splits_follows_its_half() {
    for order in [[0, 1, 2], [1, 2, 0], [2, 0, 1]] {
        let (mut docs, id) = three("hello world");
        let mut seq = 0;
        // Enter after "hello"; meanwhile one writer types at the end, another at the start and in
        // the first half.
        type_at(&mut docs[0], &id, [0, 5], "\n");
        type_at(&mut docs[1], &id, [0, 11], "!");
        type_at(&mut docs[2], &id, [0, 0], ">");
        run(&mut docs[2], "text.select", json!({ "anchor": [0, 3], "caret": [0, 3] }));
        run(&mut docs[2], "text.insert", json!({ "text": "l" }));
        for who in order {
            submit(&mut docs, who, &mut seq);
        }
        settle(&mut docs, &mut seq);
        for doc in &mut docs {
            assert_eq!(text(doc, 0, &id), ">helllo\n world!", "order {order:?}: the end's typing follows the second half");
        }
        for doc in &mut docs {
            let mut cold = checkpoint(doc);
            assert_eq!(text(&mut cold, 0, &id), ">helllo\n world!");
        }
    }
}

#[test]
fn live_editing_typing_in_paragraphs_another_writer_merges_keeps_every_character() {
    for order in [[0, 1, 2], [1, 2, 0], [2, 0, 1]] {
        let (mut docs, id) = three("hello\nworld");
        let mut seq = 0;
        // Backspace at the second paragraph's start; meanwhile one writer types at its end and in
        // it, another at the end of the first.
        run(&mut docs[0], "text.edit", json!({ "id": id, "at": [1, 0] }));
        run(&mut docs[0], "text.delete", json!({ "direction": "backward" }));
        type_at(&mut docs[1], &id, [1, 5], "!");
        run(&mut docs[1], "text.select", json!({ "anchor": [1, 2], "caret": [1, 2] }));
        run(&mut docs[1], "text.insert", json!({ "text": "-" }));
        type_at(&mut docs[2], &id, [0, 5], ",");
        for who in order {
            submit(&mut docs, who, &mut seq);
        }
        settle(&mut docs, &mut seq);
        for doc in &mut docs {
            assert_eq!(text(doc, 0, &id), "hello,wo-rld!", "order {order:?}: both paragraphs' typing stays, in place");
        }
        // The merge is undone: the two paragraphs are back, with everyone's characters.
        assert!(docs[0].undo().unwrap().0);
        settle(&mut docs, &mut seq);
        for doc in &mut docs {
            assert_eq!(text(doc, 0, &id), "hello,\nwo-rld!", "order {order:?}: undoing the merge");
        }
        for doc in &mut docs {
            let mut cold = checkpoint(doc);
            assert_eq!(text(&mut cold, 0, &id), "hello,\nwo-rld!");
        }
    }
}

/// What the others agreed to at once is one step of its writer: Undo takes all of it back and is then
/// not offered. The editor offered an undo for each edit, and the later ones changed nothing.
#[test]
fn live_editing_edits_submitted_together_are_one_undo() {
    let (mut docs, ids) = pair();
    let mut seq = 0;
    let xs = |doc: &mut SlideDocument| ids.iter().map(|id| shape(doc, 0, id)["frame"]["x"].as_f64().unwrap()).collect::<Vec<_>>();
    let before = xs(&mut docs[0]);
    for id in &ids {
        run(&mut docs[0], "shape.move", json!({ "ids": [id], "dx": 10, "dy": 0 }));
    }
    let moved = xs(&mut docs[0]);
    submit(&mut docs, 0, &mut seq);
    assert!(docs[0].undo().unwrap().0);
    assert_eq!(xs(&mut docs[0]), before, "one undo takes the three back");
    assert!(!docs[0].can_undo(), "nothing is left to undo");
    assert!(docs[0].redo().unwrap().0);
    assert_eq!(xs(&mut docs[0]), moved);
    assert!(!docs[0].can_redo() && docs[0].can_undo());
    settle(&mut docs, &mut seq);
    assert_eq!(xs(&mut docs[1]), moved, "the other writer sees them");
}

/// A word whose first letter the others agree to while the rest is typed is one step: one undo takes
/// all of it back.
#[test]
fn live_editing_typing_agreed_to_in_part_is_undone_whole() {
    let (mut docs, [first, ..]) = pair();
    let mut seq = 1;
    run(&mut docs[0], "text.edit", json!({ "id": first, "at": [0, 2] }));
    KitTools::text(&mut docs[0], "x", 1.0).unwrap();
    let changes = read(&mut docs[0], LiveRequest::Export);
    KitTools::text(&mut docs[0], "y", 1.0).unwrap();
    write(&mut docs[0], LiveRequest::Accept(seq, changes.clone()));
    let receive = kition_kit::session::__live_receive(&docs[1], seq, &changes);
    write(&mut docs[1], receive);
    KitTools::text(&mut docs[0], "z", 1.0).unwrap();
    assert_eq!(text(&mut docs[0], 0, &first), "abxyz");
    assert!(docs[0].undo().unwrap().0);
    assert_eq!(text(&mut docs[0], 0, &first), "ab", "the whole word is taken back");
    assert!(!docs[0].can_undo(), "nothing is left to undo");
    settle(&mut docs, &mut seq);
    assert_eq!(text(&mut docs[1], 0, &first), "ab");
}

/// A pointer event at (`x`, `y`) of the slide shown, whose canvas has a margin of 40 around it.
fn point(doc: &mut SlideDocument, action: PointerAction, x: f64, y: f64) {
    let (x, y) = (x + 40.0, y + 40.0);
    let event = ToolPointer { action, x, y, mods: ToolMods::default(), pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 };
    doc.pointer(&event).unwrap();
}

/// Presses the third shape of [`pair`] above its word and drags it by `by`; the pointer stays down.
fn drag_third(doc: &mut SlideDocument, by: f64) {
    point(doc, PointerAction::Down, 620.0, 52.0);
    point(doc, PointerAction::Drag, 620.0 + by, 52.0);
}

fn left(doc: &mut SlideDocument, id: &Value) -> Option<f64> {
    shape(doc, 0, id)["frame"]["x"].as_f64()
}

fn escape(doc: &mut SlideDocument) {
    KitTools::key(doc, "Escape", ToolMods::default(), 1.0).unwrap();
}

/// Regression (issue-undo-follows-the-steps): the others agree to the first letter of a word while a
/// shape is dragged after it was typed. The word is two steps of its writer then; the second was
/// taken for the drag's, and Escape took the last letter back with the drag, for good.
#[test]
fn live_editing_escape_in_a_drag_leaves_typing_agreed_to_in_part_meanwhile() {
    let (mut docs, [first, _, third]) = pair();
    let mut seq = 1;
    run(&mut docs[0], "text.edit", json!({ "id": first, "at": [0, 2] }));
    KitTools::text(&mut docs[0], "x", 1.0).unwrap();
    let changes = read(&mut docs[0], LiveRequest::Export);
    KitTools::text(&mut docs[0], "y", 1.0).unwrap();
    drag_third(&mut docs[0], 60.0);
    write(&mut docs[0], LiveRequest::Accept(seq, changes.clone()));
    let receive = kition_kit::session::__live_receive(&docs[1], seq, &changes);
    write(&mut docs[1], receive);
    assert_ne!(left(&mut docs[0], &third), Some(560.0), "the shape is dragged");
    escape(&mut docs[0]);
    assert_eq!(left(&mut docs[0], &third), Some(560.0), "Escape puts it back");
    assert_eq!(text(&mut docs[0], 0, &first), "abxy", "and takes nothing else back");
    assert!(docs[0].undo().unwrap().0);
    assert_eq!(text(&mut docs[0], 0, &first), "ab", "the whole word is one step to undo");
    assert!(!docs[0].can_undo());
    assert!(docs[0].redo().unwrap().0);
    assert_eq!(text(&mut docs[0], 0, &first), "abxy");
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert_eq!((text(doc, 0, &first), left(doc, &third)), ("abxy".into(), Some(560.0)));
    }
}

/// Regression (issue-undo-follows-the-steps): somebody deletes the shape being dragged, and the drag
/// has nothing left. The typing before it was taken for gone instead: Escape took it back.
#[test]
fn live_editing_a_drag_of_a_shape_another_deletes_leaves_the_steps_before_it() {
    for let_go in [false, true] {
        let (mut docs, [first, _, third]) = pair();
        let mut seq = 0;
        type_at(&mut docs[0], &first, [0, 2], "x");
        drag_third(&mut docs[0], 60.0);
        run(&mut docs[1], "shape.delete", json!({ "ids": [third] }));
        submit(&mut docs, 1, &mut seq);
        assert!(shape(&mut docs[0], 0, &third).is_null(), "the shape is gone");
        if let_go {
            point(&mut docs[0], PointerAction::Up, 680.0, 52.0);
        } else {
            escape(&mut docs[0]);
        }
        assert_eq!(text(&mut docs[0], 0, &first), "abx", "the typing stays");
        assert!(docs[0].undo().unwrap().0, "and is what Undo takes");
        assert_eq!(text(&mut docs[0], 0, &first), "ab");
        assert!(!docs[0].can_undo());
        assert!(docs[0].redo().unwrap().0);
        settle(&mut docs, &mut seq);
        for doc in &mut docs {
            assert_eq!(text(doc, 0, &first), "abx");
        }
    }
}

/// Regression (issue-undo-follows-the-steps): the others agree to typing and to the drag after it at
/// once, which makes them one step. Escape takes the drag back alone and leaves the typing, to undo.
#[test]
fn live_editing_escape_in_a_drag_agreed_to_with_the_typing_before_it_leaves_the_typing() {
    let (mut docs, [first, second, third]) = pair();
    let mut seq = 0;
    type_at(&mut docs[0], &first, [0, 2], "x");
    drag_third(&mut docs[0], 60.0);
    // Another's change comes in, and the drag is written so far before it.
    run(&mut docs[1], "shape.fill", json!({ "ids": [second], "color": {"rgb": "#0000ff"} }));
    submit(&mut docs, 1, &mut seq);
    submit(&mut docs, 0, &mut seq);
    escape(&mut docs[0]);
    assert_eq!(text(&mut docs[0], 0, &first), "abx", "the typing stays");
    assert_eq!(left(&mut docs[0], &third), Some(560.0), "the drag is gone, what they agreed to of it too");
    assert!(!docs[0].can_redo(), "and is not left to redo");
    assert!(docs[0].undo().unwrap().0);
    assert_eq!((text(&mut docs[0], 0, &first), left(&mut docs[0], &third)), ("ab".into(), Some(560.0)), "one step, undone whole");
    assert!(!docs[0].can_undo());
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert_eq!((text(doc, 0, &first), left(doc, &third)), ("ab".into(), Some(560.0)));
        assert!(fill(doc, 0, &second).contains("0000ff"), "the other writer's fill stays");
    }
}

/// The others agree to the first part of a drag, and somebody then moves another shape: Escape takes
/// the whole drag back and nothing else, and the other shape stays where they put it.
#[test]
fn live_editing_escape_in_a_drag_agreed_to_in_part_leaves_what_others_moved_since() {
    let (mut docs, [first, second, third]) = pair();
    let mut seq = 0;
    type_at(&mut docs[0], &first, [0, 2], "x");
    submit(&mut docs, 0, &mut seq);
    let was = left(&mut docs[1], &second).unwrap();
    drag_third(&mut docs[0], 60.0);
    // Another's change comes in, and the drag is written so far before it.
    run(&mut docs[1], "shape.fill", json!({ "ids": [second], "color": {"rgb": "#0000ff"} }));
    submit(&mut docs, 1, &mut seq);
    submit(&mut docs, 0, &mut seq);
    assert_ne!(left(&mut docs[1], &third), Some(560.0), "the others have the first part of the drag");
    point(&mut docs[0], PointerAction::Drag, 700.0, 52.0);
    run(&mut docs[1], "shape.move", json!({ "ids": [second], "dx": 30, "dy": 40 }));
    submit(&mut docs, 1, &mut seq);
    escape(&mut docs[0]);
    let here = (text(&mut docs[0], 0, &first), left(&mut docs[0], &second), left(&mut docs[0], &third));
    assert_eq!(here, ("abx".into(), Some(was + 30.0), Some(560.0)), "the drag alone is taken back");
    assert!(!docs[0].can_redo(), "and is not left to redo");
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        let here = (text(doc, 0, &first), left(doc, &second), left(doc, &third));
        assert_eq!(here, ("abx".into(), Some(was + 30.0), Some(560.0)));
        assert!(fill(doc, 0, &second).contains("0000ff"), "the other writer's fill stays");
    }
    assert!(docs[0].undo().unwrap().0);
    assert_eq!(text(&mut docs[0], 0, &first), "ab", "Undo takes the typing before the drag");
    assert!(!docs[0].can_undo());
}

/// Regression (issue-undo-follows-the-steps): what the others agree to while a drag lasts ends a step
/// each time. After a hundred of them the drag was not to be undone.
#[test]
fn live_editing_a_drag_agreed_to_in_many_parts_is_one_undo() {
    let (mut docs, [first, second, third]) = pair();
    let mut seq = 0;
    type_at(&mut docs[0], &first, [0, 2], "x");
    submit(&mut docs, 0, &mut seq);
    drag_third(&mut docs[0], 60.0);
    for step in 1..=120 {
        point(&mut docs[0], PointerAction::Drag, if step % 2 == 0 { 700.0 } else { 740.0 }, 52.0);
        // Another's change comes in, and the drag is written so far before it.
        run(&mut docs[1], "shape.fill", json!({ "ids": [second], "color": {"rgb": format!("#0000{step:02x}")} }));
        submit(&mut docs, 1, &mut seq);
        submit(&mut docs, 0, &mut seq);
    }
    assert_eq!(seq, 241, "the others agreed to the drag 120 times");
    point(&mut docs[0], PointerAction::Up, 800.0, 52.0);
    let moved = left(&mut docs[0], &third);
    assert_ne!(moved, Some(560.0));
    assert!(docs[0].undo().unwrap().0);
    assert_eq!((left(&mut docs[0], &third), text(&mut docs[0], 0, &first)), (Some(560.0), "abx".into()), "the whole drag");
    assert!(docs[0].undo().unwrap().0);
    assert_eq!(text(&mut docs[0], 0, &first), "ab", "then the typing");
    assert!(docs[0].redo().unwrap().0 && docs[0].redo().unwrap().0);
    settle(&mut docs, &mut seq);
    for doc in &mut docs {
        assert_eq!((left(doc, &third), text(doc, 0, &first)), (moved, "abx".into()));
    }
}

/// Regression (issue-steps-agreed-at-once): what the others agreed to at once is one step to undo. A
/// reply that is taken back alone leaves the word typed before it, which is the step to undo again.
/// Undo then went on to the step before the word, and took both.
#[test]
fn a_reply_taken_back_leaves_the_word_agreed_with_it_a_step() {
    let (mut docs, [first, _, last]) = pair();
    let mut seq = 0;
    let page = slide_id(&mut docs[0], 0);
    let thread = run(&mut docs[0], "comment.add", json!({ "anchor": { "page": page }, "body": "Look" }))["id"].clone();
    settle(&mut docs, &mut seq);
    type_at(&mut docs[0], &last, [0, 1], "before");
    settle(&mut docs, &mut seq);
    type_at(&mut docs[0], &first, [0, 1], "word");
    run(&mut docs[0], "comment.reply", json!({ "id": thread, "body": "Seen" }));
    submit(&mut docs, 0, &mut seq);
    let replies = |doc: &mut SlideDocument| run(doc, "comment.list", json!({}))["threads"][0]["comments"].as_array().unwrap().len() - 1;
    assert_eq!((text(&mut docs[0], 0, &first), replies(&mut docs[0])), ("awordb".to_owned(), 1));
    let step = docs[0].undo_step().unwrap();
    assert!(docs[0].take_back_step(step).unwrap());
    assert_eq!((text(&mut docs[0], 0, &first), replies(&mut docs[0])), ("awordb".to_owned(), 0), "the reply alone");
    assert!(docs[0].undo().unwrap().0);
    let shown = |doc: &mut SlideDocument| (text(doc, 0, &first), text(doc, 0, &last));
    assert_eq!(shown(&mut docs[0]), ("ab".to_owned(), "ebeforef".to_owned()), "then the word alone");
    settle(&mut docs, &mut seq);
    assert_eq!(shown(&mut docs[1]), ("ab".to_owned(), "ebeforef".to_owned()));
    assert!(docs[0].undo().unwrap().0);
    assert_eq!(shown(&mut docs[0]), ("ab".to_owned(), "ef".to_owned()));
}
