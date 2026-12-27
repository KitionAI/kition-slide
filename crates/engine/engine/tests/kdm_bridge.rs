//! The command bridge to each slide's KDM state: every
//! mutating command (or pointer gesture) replicates as one transaction that reproduces the slide in
//! a peer, undo after a later edit from elsewhere keeps that edit, a drag is one undo step,
//! selection-only changes write nothing, the history limit never loses an edit, a deletion from
//! elsewhere of the selected slide moves the selection on, and two sessions taking turns at random
//! commands on one line of changes keep the engine's slide equal to its own KDM state after every
//! step.

use kition_slide_engine::model::{ShapeKind, SlideFile};
use kition_slide_engine::{MemoryBlobs, Mods, Origin, PointerEvent, PointerKind, Session, Version};
use serde_json::{Value, json};

/// The id of the slide at `at` (from 0), as commands take it.
fn slide_id(s: &Session, at: impl TryInto<usize>) -> String {
    let at: usize = at.try_into().unwrap_or(usize::MAX);
    kition_slide_engine::cmd::inspect::slide_tool_id(s.active().unwrap().doc.slides[at].id)
}

/// A session with a three-slide slide file: a title slide, a slide with two shapes, a slide with a table.
/// The tests' drags press on the rectangle at y 110, above its word "A" (a press on the word edits
/// the text).
fn new_session() -> Session {
    let mut s = Session::with_new();
    s.prefs.snap_to_grid = false;
    s.prefs.smart_guides = false;
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 100, "y": 100, "width": 100, "height": 80}, "text": "A"})).unwrap();
    s.execute("shape.insert", &json!({"preset": "ellipse", "frame": {"x": 300, "y": 100, "width": 100, "height": 80}, "text": "B"})).unwrap();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("table.insert", &json!({"rows": 2, "columns": 2, "frame": {"x": 100.0, "y": 100.0, "width": 300.0, "height": 80.0}})).unwrap();
    s.execute("slide.go", &json!({"index": 1})).unwrap();
    s
}

/// A second session holding a KDM state of `a`'s active slide.
fn peer(a: &mut Session) -> Session {
    let mut b = Session::new();
    b.prefs.snap_to_grid = false;
    b.prefs.smart_guides = false;
    let blobs = a.blobs().unwrap();
    b.open_snapshot(&a.snapshot().unwrap(), blobs).unwrap();
    b
}

/// Sends `from`'s changes that `to` lacks, with the bytes `from` holds (the host's asset store).
fn send(from: &mut Session, to: &mut Session) {
    let since = to.version().unwrap();
    let blobs = from.blobs().unwrap();
    to.add_blobs(&blobs).unwrap();
    let bytes = from.export_changes(&since).unwrap();
    to.import_changes(&bytes).unwrap();
}

fn sync(a: &mut Session, b: &mut Session) {
    for _ in 0..8 {
        send(a, b);
        send(b, a);
        if a.version().unwrap() == b.version().unwrap() {
            return;
        }
    }
    panic!("the KDM states did not converge");
}

fn doc(s: &Session) -> &SlideFile {
    &s.active().unwrap().doc
}

fn canonical(p: &SlideFile) -> Value {
    serde_json::to_value(kdm_model::normalize(p)).unwrap()
}

/// `a` and `b` hold the same replicated state and the same slide (ids aside).
fn assert_same(a: &mut Session, b: &mut Session, what: &str) {
    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap(), "{what}: KDM states differ");
    assert!(canonical(doc(a)) == canonical(doc(b)), "{what}: slides differ:\n{:#?}", differences(&canonical(doc(a)), &canonical(doc(b))));
}

/// The slide as read back fresh from the session's KDM state, without flushing anything.
fn kdm_state_doc(s: &Session) -> SlideFile {
    let kdm = s.kdm().expect("an edit made the KDM state");
    kdm_model::read_document(kdm.kdm_state(), kdm.blobs()).unwrap().0
}

/// The engine's slide is exactly what its KDM state holds.
fn assert_holds(s: &Session, what: &str) {
    let (mine, held) = (canonical(doc(s)), canonical(&kdm_state_doc(s)));
    assert!(mine == held, "{what}: the slide is not what its KDM state holds:\n{:#?}", differences(&mine, &held));
}

/// The KDM state's own undo steps (one per undoable transaction).
fn kdm_state_steps(s: &Session) -> usize {
    s.kdm().map_or(0, |k| k.steps().0)
}

fn last_steps(s: &Session) -> u32 {
    s.active().unwrap().history.undo.last().unwrap().steps
}

fn ev(kind: PointerKind, x: f64, y: f64) -> PointerEvent {
    PointerEvent { kind, x, y, mods: Mods::default(), tol: 3.0 }
}

fn shape_ids(s: &Session) -> Vec<u64> {
    s.active().unwrap().shapes().iter().map(|x| x.id.0 as u64).collect()
}

fn png() -> String {
    png_of([200, 30, 30, 255])
}

/// A picture of one colour. The bytes of a picture are the process's while any session holds them, so
/// a test that waits for them has a picture no other test here has.
fn png_of(color: [u8; 4]) -> String {
    let mut bytes = Vec::new();
    image::RgbaImage::from_pixel(4, 4, image::Rgba(color)).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    kition_slide_engine::cmd::base64_encode(&bytes)
}

fn first_table(s: &Session) -> u64 {
    doc(s).slides[2].shapes.iter().find(|x| matches!(x.kind, ShapeKind::Table(_))).unwrap().id.0 as u64
}

#[test]
fn one_command_one_transaction_reproduces_in_a_peer() {
    let cases: Vec<(&str, fn(&mut Session))> = vec![
        ("text typing", |s| {
            let id = shape_ids(s)[0];
            s.execute("text.edit", &json!({"id": id})).unwrap();
            s.type_text("x").unwrap();
        }),
        ("shape move (drag)", |s| {
            s.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
            s.pointer(ev(PointerKind::Drag, 160.0, 120.0)).unwrap();
            s.pointer(ev(PointerKind::Drag, 170.0, 130.0)).unwrap();
            s.pointer(ev(PointerKind::Up, 170.0, 130.0)).unwrap();
        }),
        ("table row insert", |s| {
            let id = first_table(s);
            s.execute("slide.go", &json!({"index": 2})).unwrap();
            s.execute("table.insertRowBelow", &json!({"id": id, "row": 0})).unwrap();
        }),
        ("slide reorder", |s| {
            s.execute("slide.move", &json!({"ids": [slide_id(s, 2)], "to": 1})).unwrap();
        }),
        ("layout apply", |s| {
            s.execute("slide.layout", &json!({"layout": "twoContent"})).unwrap();
        }),
        ("theme change", |s| {
            s.execute("theme.set", &json!({"name": "Ember"})).unwrap();
        }),
        ("paste with an image", |s| {
            s.execute("image.insert", &json!({"data": png(), "name": "red.png", "frame": {"x": 10, "y": 10, "width": 40, "height": 40}})).unwrap();
            s.execute("edit.copy", &json!({})).unwrap();
            s.execute("slide.go", &json!({"index": 0})).unwrap();
            s.execute("edit.paste", &json!({})).unwrap();
        }),
        ("group", |s| {
            s.execute("edit.select", &json!({"ids": shape_ids(s)})).unwrap();
            s.execute("arrange.group", &json!({})).unwrap();
        }),
        ("ungroup", |s| {
            s.execute("edit.select", &json!({"ids": shape_ids(s)})).unwrap();
            s.execute("arrange.group", &json!({})).unwrap();
            s.execute("arrange.ungroup", &json!({})).unwrap();
        }),
        ("fit_text_box", |s| {
            s.execute("textBox.insert", &json!({"frame": {"x": 50, "y": 300, "width": 120, "height": 20}, "text": "short"})).unwrap();
            s.type_text(" and then a much longer line of text that wraps over several lines").unwrap();
        }),
    ];
    for (name, run) in cases {
        let mut a = new_session();
        let mut b = peer(&mut a);
        let steps = kdm_state_steps(&a);
        let entries = a.active().unwrap().history.undo.len();
        run(&mut a);
        let commands = a.active().unwrap().history.undo.len() - entries;
        assert!(commands >= 1, "{name}: an undo step");
        assert_eq!(last_steps(&a), 1, "{name}: exactly one transaction for the last step");
        assert_eq!(kdm_state_steps(&a) - steps, commands, "{name}: one transaction per step, nothing else");
        assert_holds(&a, name);
        send(&mut a, &mut b);
        assert_same(&mut a, &mut b, name);
    }
}

#[test]
fn a_drag_is_one_undo_step() {
    let mut s = new_session();
    let before = canonical(doc(&s));
    let entries = s.active().unwrap().history.undo.len();
    s.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    for i in 1..6 {
        s.pointer(ev(PointerKind::Drag, 150.0 + 10.0 * i as f64, 110.0)).unwrap();
    }
    s.pointer(ev(PointerKind::Up, 200.0, 110.0)).unwrap();
    assert_eq!(s.active().unwrap().history.undo.len(), entries + 1, "one history step");
    assert_eq!(last_steps(&s), 1, "one KDM state step");
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(canonical(doc(&s)) == before, "one undo takes the whole drag back");
    assert_holds(&s, "after the undo");
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(s.active().unwrap().shapes()[0].xfrm.unwrap().x, 150.0);
}

/// The KDM state steps the history holds per scope are those the KDM state holds (person, agent), no
/// more and no less.
fn assert_histories_agree(s: &Session, what: &str) {
    use kdm_model::kition_kit::kdm::UndoScope;
    let history = &s.active().unwrap().history;
    let sum =
        |steps: &[kition_slide_engine::HistoryEntry], agent: bool| steps.iter().filter(|e| e.agent == agent).map(|e| e.steps as usize).sum::<usize>();
    let kdm = s.kdm().unwrap();
    for (agent, scope) in [(false, UndoScope::Person), (true, UndoScope::Agent)] {
        let steps = (sum(&history.undo, agent), sum(&history.redo, agent));
        assert_eq!(steps, kdm.steps_in(scope), "{what}: {scope:?}");
        let held = kdm.kdm_state();
        assert_eq!(steps, (held.undo_depth(scope), held.redo_depth(scope)), "{what}: {scope:?}, the KDM state's own");
    }
}

fn first_x(s: &Session) -> f64 {
    s.active().unwrap().shapes()[0].xfrm.unwrap().x
}

/// Changes made on this line while the person drags (an agent's object-model batch, read before
/// the drag was written): they come in as an import, both are kept, and the whole drag is still
/// one undo step that leaves them.
#[test]
fn a_remote_edit_in_the_middle_of_a_drag_keeps_both() {
    let mut a = new_session();
    let mut b = peer(&mut a);
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    b.execute("slide.rename", &json!({"name": "Remote", "id": slide_id(&b, 1)})).unwrap();
    send(&mut b, &mut a);
    assert_eq!(doc(&a).slides[1].name, "Remote");
    a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Up, 190.0, 110.0)).unwrap();
    assert_holds(&a, "after the drag");
    assert_eq!(first_x(&a), 140.0);
    assert_eq!(doc(&a).slides[1].name, "Remote");
    assert_histories_agree(&a, "after the drag");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 100.0, "the whole drag undoes");
    assert_eq!(doc(&a).slides[1].name, "Remote", "the remote edit stays");
    assert_holds(&a, "after the undo");
    assert_histories_agree(&a, "after the undo");
    a.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 140.0);
    assert_holds(&a, "after the redo");
}

/// An agent's command while the person drags (one person, an agent running beside them): it is
/// the agent's own undo step, the whole drag stays the person's one step, and each undo takes back
/// only its own.
#[test]
fn an_agents_edit_in_the_middle_of_a_drag_is_its_own_step() {
    let mut a = new_session();
    let agent = Origin::agent("test");
    let name = doc(&a).slides[1].name.clone();
    let entries = a.active().unwrap().history.undo.len();
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    a.execute_as("slide.rename", &json!({"name": "Agent", "id": slide_id(&a, 1)}), &agent).unwrap();
    assert_eq!(doc(&a).slides[1].name, "Agent");
    a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Up, 190.0, 110.0)).unwrap();
    assert_holds(&a, "after the drag");
    assert_eq!(first_x(&a), 140.0);
    let history = &a.active().unwrap().history;
    assert_eq!(history.undo.len(), entries + 2, "the agent's step and the drag's");
    assert_eq!(history.undo.iter().rev().take(2).map(|e| e.agent).collect::<Vec<_>>(), [false, true], "the drag on top, the agent's below");
    assert_histories_agree(&a, "after the drag");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 100.0, "the person's undo takes the whole drag back");
    assert_eq!(doc(&a).slides[1].name, "Agent", "and leaves the agent's edit");
    assert_holds(&a, "after the person's undo");
    assert_histories_agree(&a, "after the person's undo");
    a.execute_as("edit.undo", &json!({}), &agent).unwrap();
    assert_eq!(doc(&a).slides[1].name, name, "the agent's undo takes its edit back");
    assert_eq!(first_x(&a), 100.0);
    assert_holds(&a, "after the agent's undo");
    a.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 140.0);
    assert_eq!(doc(&a).slides[1].name, name, "the person's redo leaves the agent's undone edit");
    a.execute_as("edit.redo", &json!({}), &agent).unwrap();
    assert_eq!(doc(&a).slides[1].name, "Agent");
    assert_holds(&a, "after both redos");
    assert_histories_agree(&a, "after both redos");
}

/// A draft merged while the person drags: the drag ends where it is, as its own step below the
/// merge's, and its later pointer events move nothing.
#[test]
fn a_draft_merged_in_the_middle_of_a_drag_ends_the_drag_as_its_own_step() {
    let mut a = new_session();
    let name = doc(&a).slides[1].name.clone();
    let base = a.version().unwrap();
    let mut draft = peer(&mut a);
    draft.execute("slide.rename", &json!({"name": "Draft", "id": slide_id(&draft, 1)})).unwrap();
    let changes = draft.export_changes(&base).unwrap();
    let entries = a.active().unwrap().history.undo.len();
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    let moved = first_x(&a);
    assert_ne!(moved, 100.0, "the drag moved the shape");
    a.merge_changes(&changes, &Origin::agent("agent:drafter")).unwrap();
    assert_eq!(doc(&a).slides[1].name, "Draft");
    a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Up, 190.0, 110.0)).unwrap();
    assert_eq!(first_x(&a), moved, "the drag ended at the merge");
    assert_holds(&a, "after the merge");
    let history = &a.active().unwrap().history;
    assert_eq!(history.undo.len(), entries + 2, "the drag's step and the merge's");
    assert_eq!(history.undo.last().map(|e| (e.label.as_str(), e.agent)), Some(("Merge Draft", false)));
    assert_histories_agree(&a, "after the merge");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(doc(&a).slides[1].name, name, "the first undo takes the merge back");
    assert_eq!(first_x(&a), moved);
    assert_holds(&a, "after the first undo");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 100.0, "the second the drag");
    assert_holds(&a, "after the second undo");
    assert_histories_agree(&a, "after both undos");
    a.execute("edit.redo", &json!({})).unwrap();
    a.execute("edit.redo", &json!({})).unwrap();
    assert_eq!((first_x(&a), doc(&a).slides[1].name.as_str()), (moved, "Draft"));
    assert_holds(&a, "after both redos");
}

/// Types `text` one key at a time, as the editor's text sink sends it.
fn type_keys(s: &mut Session, text: &str) {
    for c in text.chars() {
        s.type_text(&c.to_string()).unwrap();
    }
}

/// A run of typing is one undo step and one KDM state step, and an agent's
/// command in the middle of it is the agent's own step: the person's undo takes back only their
/// typing, the agent's undo only its command, and the histories agree with the KDM state's.
#[test]
fn an_agents_edit_in_the_middle_of_typing_is_its_own_step() {
    let mut a = new_session();
    let agent = Origin::agent("test");
    let name = doc(&a).slides[1].name.clone();
    let id = shape_ids(&a)[0];
    a.execute("text.edit", &json!({"id": id})).unwrap();
    let (entries, kdm_state) = (a.active().unwrap().history.undo.len(), kdm_state_steps(&a));
    type_keys(&mut a, "bcd");
    assert_eq!(first_text(&a), "Abcd");
    assert_eq!(a.active().unwrap().history.undo.len(), entries + 1, "one history step");
    assert_eq!(kdm_state_steps(&a), kdm_state + 1, "one KDM state step");
    assert_histories_agree(&a, "after typing");
    a.execute_as("slide.rename", &json!({"name": "Agent", "id": slide_id(&a, 1)}), &agent).unwrap();
    type_keys(&mut a, "ef");
    assert_eq!(first_text(&a), "Abcdef");
    assert_holds(&a, "after the second run");
    assert_histories_agree(&a, "after the second run");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(
        (first_text(&a).as_str(), doc(&a).slides[1].name.as_str()),
        ("Abcd", "Agent"),
        "the person's undo: their typing after the agent's edit"
    );
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!((first_text(&a).as_str(), doc(&a).slides[1].name.as_str()), ("A", "Agent"), "then their typing before it, never the agent's edit");
    assert_holds(&a, "after the person's undos");
    assert_histories_agree(&a, "after the person's undos");
    a.execute_as("edit.undo", &json!({}), &agent).unwrap();
    assert_eq!(doc(&a).slides[1].name, name, "the agent's undo takes its edit back");
    a.execute("edit.redo", &json!({})).unwrap();
    a.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(first_text(&a), "Abcdef");
    assert_holds(&a, "after the redos");
    assert_histories_agree(&a, "after the redos");
}

/// A draft merged in the middle of a run of typing ends the run where it is: the typing before
/// the merge, the merge and the typing after it are three steps of the person's undo.
#[test]
fn a_draft_merged_in_the_middle_of_typing_ends_the_run() {
    let mut a = new_session();
    let name = doc(&a).slides[1].name.clone();
    let base = a.version().unwrap();
    let mut draft = peer(&mut a);
    draft.execute("slide.rename", &json!({"name": "Draft", "id": slide_id(&draft, 1)})).unwrap();
    let changes = draft.export_changes(&base).unwrap();
    let id = shape_ids(&a)[0];
    a.execute("text.edit", &json!({"id": id})).unwrap();
    let entries = a.active().unwrap().history.undo.len();
    type_keys(&mut a, "bc");
    a.merge_changes(&changes, &Origin::agent("agent:drafter")).unwrap();
    type_keys(&mut a, "de");
    assert_eq!((first_text(&a).as_str(), doc(&a).slides[1].name.as_str()), ("Abcde", "Draft"));
    assert_eq!(a.active().unwrap().history.undo.len(), entries + 3, "the typing, the merge, the typing");
    assert_holds(&a, "after the merge");
    assert_histories_agree(&a, "after the merge");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!((first_text(&a).as_str(), doc(&a).slides[1].name.as_str()), ("Abc", "Draft"));
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!((first_text(&a).as_str(), doc(&a).slides[1].name.as_str()), ("Abc", name.as_str()));
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(first_text(&a), "A");
    assert_holds(&a, "after the undos");
    assert_histories_agree(&a, "after the undos");
}

/// A collaborator's change that comes in while the person types: both are kept, the person's typing
/// before and after it are their own steps, and undo leaves the collaborator's change.
#[test]
fn a_remote_edit_in_the_middle_of_typing_keeps_both() {
    let mut a = new_session();
    let mut b = peer(&mut a);
    let id = shape_ids(&a)[0];
    a.execute("text.edit", &json!({"id": id})).unwrap();
    type_keys(&mut a, "bc");
    // The typing so far reaches the collaborator (sending it changes nothing here), whose rename
    // comes in while the run is open.
    send(&mut a, &mut b);
    b.execute("slide.rename", &json!({"name": "Remote", "id": slide_id(&b, 1)})).unwrap();
    send(&mut b, &mut a);
    type_keys(&mut a, "de");
    assert_eq!((first_text(&a).as_str(), doc(&a).slides[1].name.as_str()), ("Abcde", "Remote"));
    assert_holds(&a, "after the typing");
    assert_histories_agree(&a, "after the typing");
    a.execute("edit.undo", &json!({})).unwrap();
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!((first_text(&a).as_str(), doc(&a).slides[1].name.as_str()), ("A", "Remote"), "two undos take the typing back, not the remote edit");
    assert_holds(&a, "after the undos");
    assert_histories_agree(&a, "after the undos");
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "after the undos");
}

#[test]
fn undo_back_to_the_saved_slide_file_is_clean() {
    let mut s = new_session();
    let st = s.active_mut().unwrap();
    st.saved_doc = st.doc.clone();
    s.execute("slide.rename", &json!({"name": "Dirty"})).unwrap();
    assert!(s.active().unwrap().is_dirty());
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(!s.active().unwrap().is_dirty(), "the KDM state's undo result is the saved slide");
}

#[test]
fn undo_after_a_remote_edit_keeps_it() {
    let mut a = new_session();
    let mut b = peer(&mut a);
    a.execute("shape.move", &json!({"ids": [shape_ids(&a)[0]], "dx": 20, "dy": 0})).unwrap();
    sync(&mut a, &mut b);
    b.execute("slide.go", &json!({"index": 2})).unwrap();
    b.execute("table.insertRowBelow", &json!({"id": first_table(&b), "row": 0})).unwrap();
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "exchanged");
    assert!(a.execute("edit.undo", &json!({})).is_ok());
    assert_eq!(a.active().unwrap().shapes()[0].xfrm.unwrap().x, 100.0, "the local move is undone");
    let rows = |s: &Session| doc(s).slides[2].shapes.iter().find_map(|x| if let ShapeKind::Table(t) = &x.kind { Some(t.rows.len()) } else { None });
    assert_eq!(rows(&a), Some(3), "the remote row insert survives the local undo");
    assert_holds(&a, "after the undo");
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "after the undo");
}

#[test]
fn selection_only_changes_write_nothing() {
    let mut a = new_session();
    let mut b = peer(&mut a);
    let version = a.version().unwrap();
    a.execute("edit.select", &json!({"ids": shape_ids(&a)})).unwrap();
    a.execute("slide.go", &json!({"index": 0})).unwrap();
    a.execute("edit.selectAll", &json!({})).unwrap();
    a.pointer(ev(PointerKind::Down, 700.0, 500.0)).unwrap();
    a.pointer(ev(PointerKind::Up, 700.0, 500.0)).unwrap();
    assert_eq!(a.version().unwrap(), version, "no transaction");
    assert_eq!(b.active().unwrap().selection.slide, 0, "the peer's own selection is untouched");
    send(&mut a, &mut b);
    assert_same(&mut a, &mut b, "nothing to send");
}

#[test]
fn every_edit_replicates_at_the_history_limit() {
    let mut s = new_session();
    s.active_mut().unwrap().history.limit = 3;
    for i in 0..8 {
        s.execute("slide.rename", &json!({"name": format!("N{i}")})).unwrap();
        assert_eq!(kdm_state_doc(&s).slides[1].name, format!("N{i}"), "edit {i} replicated");
        assert_eq!(last_steps(&s), 1, "edit {i}: one KDM state step");
    }
    assert_eq!(s.kdm().unwrap().steps().0, 3, "the KDM state keeps only the steps the history can take");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(doc(&s).slides[1].name, "N6", "undo reverts the last edit only");
    assert_holds(&s, "after the undo");
    for _ in 0..5 {
        let _ = s.execute("edit.undo", &json!({}));
    }
    assert_eq!(doc(&s).slides[1].name, "N4", "undo stops where the history does");
    assert_holds(&s, "at the bottom of the history");
}

#[test]
fn a_remote_deletion_of_the_selected_slide_fixes_the_selection() {
    let mut a = new_session();
    let mut b = peer(&mut a);
    a.execute("slide.go", &json!({"index": 2})).unwrap();
    a.execute("edit.select", &json!({"ids": [first_table(&a)]})).unwrap();
    b.execute("slide.delete", &json!({"ids": [slide_id(&b, 2)]})).unwrap();
    b.execute("slide.delete", &json!({"ids": [slide_id(&b, 1)]})).unwrap();
    send(&mut b, &mut a);
    let st = a.active().unwrap();
    assert_eq!(doc(&a).slides.len(), 1);
    assert_eq!(st.selection.slide, 0, "the selection moved to a slide that exists");
    assert!(st.selection.shapes.is_empty(), "the deleted table is no longer selected");
    // A slide before the current one deleted remotely: the selection follows the same slide.
    let mut a = new_session();
    let mut b = peer(&mut a);
    a.execute("slide.go", &json!({"index": 2})).unwrap();
    let current = doc(&a).slides[2].id;
    b.execute("slide.delete", &json!({"ids": [slide_id(&b, 0)]})).unwrap();
    send(&mut b, &mut a);
    assert_eq!(doc(&a).slides[a.active().unwrap().selection.slide].id, current, "still on the same slide");
    a.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 10, "y": 10, "width": 20, "height": 20}})).unwrap();
    assert_holds(&a, "an edit after the import");
}

/// KitModel 1.1 M12a and engine contract 2 E14a: an agent's edits are the agent's undo steps. The
/// person's undo leaves them; the agent's (or `scope: agent`) takes them back.
#[test]
fn agent_edits_record_their_origin_and_undo_on_this_kdm_state() {
    let mut s = new_session();
    let agent = Origin::agent("test");
    s.execute_as("slide.rename", &json!({"name": "Agent"}), &agent).unwrap();
    assert_eq!(s.origin(), kition_slide_engine::kdm_bridge::local_person(), "the origin is restored after the call");
    assert_eq!(doc(&s).slides[1].name, "Agent");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(doc(&s).slides[1].name, "Agent", "the person's undo keeps the agent's step");
    s.execute_as("edit.undo", &json!({}), &agent).unwrap();
    assert_ne!(doc(&s).slides[1].name, "Agent", "the agent's undo takes it back");
    s.execute_as("edit.redo", &json!({}), &agent).unwrap();
    assert_eq!(doc(&s).slides[1].name, "Agent", "and the agent's redo brings it back");
    s.execute("edit.undo", &json!({"scope": "agent"})).unwrap();
    assert_ne!(doc(&s).slides[1].name, "Agent", "`scope: agent` names the agent's steps");
    assert!(s.execute("edit.undo", &json!({"scope": "robot"})).is_err());
}

/// An agent's undo takes back its own last step though the person edited after it: the person's
/// later edit stays (the KDM state keeps it, as it keeps another KDM state's).
#[test]
fn an_agents_undo_keeps_the_persons_later_edit() {
    let mut s = new_session();
    let agent = Origin::agent("test");
    s.execute_as("slide.rename", &json!({"name": "By the agent"}), &agent).unwrap();
    s.execute("slide.go", &json!({"index": 0})).unwrap();
    s.execute("slide.rename", &json!({"name": "By the person"})).unwrap();
    s.execute_as("edit.undo", &json!({}), &agent).unwrap();
    let names: Vec<String> = doc(&s).slides.iter().map(|slide| slide.name.clone()).collect();
    assert!(!names.iter().any(|name| name == "By the agent"), "{names:?}");
    assert!(names.iter().any(|name| name == "By the person"), "the person's later edit stays: {names:?}");
    s.execute("edit.undo", &json!({})).unwrap();
    let names: Vec<String> = doc(&s).slides.iter().map(|slide| slide.name.clone()).collect();
    assert!(!names.iter().any(|name| name == "By the person"), "the person's own undo takes theirs: {names:?}");
    assert_holds(&s, "the KDM state and the document agree after both undos");
}

/// A person's redo whose slide an agent deleted since: the KDM state has nothing of it left to redo,
/// and the document keeps its KDM state and shows what the KDM state holds.
#[test]
fn a_redo_whose_slide_is_gone_keeps_the_kdm_state() {
    let mut s = new_session();
    let doc_id = s.doc_id();
    assert!(doc_id.is_some(), "the edits made the KDM state");
    s.execute("slide.rename", &json!({"name": "Renamed"})).unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    s.execute_as("slide.delete", &json!({"ids": [slide_id(&s, 1)]}), &Origin::agent("test")).unwrap();
    let _ = s.execute("edit.redo", &json!({}));
    assert_eq!(s.kdm_resets(), 0, "the KDM state stays");
    assert_eq!(s.doc_id(), doc_id, "the same document");
    assert_holds(&s, "after the redo");
    assert!(doc(&s).slides.iter().all(|slide| slide.name != "Renamed"), "the deleted slide does not come back");
    s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 10, "y": 10, "width": 20, "height": 20}})).unwrap();
    assert_holds(&s, "an edit after the redo");
}

/// A person's undo whose last step's slide an agent deleted since: the KDM state passes that step
/// over and takes back the one below in the same call, so the history takes both steps back
/// together, the KDM state's undo steps and the history's stay in line, and the redo brings the
/// step below back. The blob index follows the KDM state's stacks.
#[test]
fn an_undo_that_passes_over_a_step_takes_the_one_below_with_it() {
    let mut s = new_session();
    let original = doc(&s).slides[0].name.clone();
    s.execute("slide.rename", &json!({"name": "D", "id": slide_id(&s, 0)})).unwrap();
    s.execute("slide.rename", &json!({"name": "E"})).unwrap();
    s.execute_as("slide.delete", &json!({"ids": [slide_id(&s, 1)]}), &Origin::agent("test")).unwrap();
    let person = |s: &Session| s.active().unwrap().history.undo.iter().filter(|e| !e.agent).count();
    let (entries, (undo, redo)) = (person(&s), s.kdm().unwrap().steps());
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(doc(&s).slides[0].name, original, "the step below is taken back");
    assert_eq!(person(&s), entries - 2, "both history steps are taken back together");
    assert_eq!(s.kdm().unwrap().steps(), (undo - 2, redo + 1), "the KDM state's steps, as the index counts them");
    assert_eq!(s.kdm_resets(), 0);
    assert_holds(&s, "after the undo");
    // The next undo takes back the step below those, exactly.
    let shapes = |s: &Session| doc(s).slides.iter().map(|slide| slide.shapes.len()).sum::<usize>();
    let below = shapes(&s);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_ne!(shapes(&s), below, "the table inserted last is taken back");
    assert_holds(&s, "after the second undo");
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(shapes(&s), below, "the redo brings the table back");
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(doc(&s).slides[0].name, "D", "the redo brings the step below back");
    assert!(s.active().unwrap().history.redo.iter().all(|e| e.agent), "nothing of the person's is left to redo");
    assert_holds(&s, "after the redos");
}

/// A new step clears only its own scope's redo steps, as the KDM state does.
#[test]
fn a_new_agent_step_keeps_the_persons_redo() {
    let mut s = new_session();
    let agent = Origin::agent("test");
    s.execute("slide.rename", &json!({"name": "Person"})).unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    s.execute_as("slide.go", &json!({"index": 0}), &agent).unwrap();
    s.execute_as("slide.rename", &json!({"name": "Agent"}), &agent).unwrap();
    s.execute("edit.redo", &json!({})).unwrap();
    let names: Vec<String> = doc(&s).slides.iter().map(|slide| slide.name.clone()).collect();
    assert!(names.iter().any(|name| name == "Person") && names.iter().any(|name| name == "Agent"), "{names:?}");
}

/// The `.kslide` bytes `s` saves now.
fn saved(s: &mut Session) -> Vec<u8> {
    let file = s.execute("file.saveBytes", &json!({})).unwrap();
    kition_slide_engine::cmd::base64_decode(file["data"].as_str().unwrap()).unwrap()
}

/// Two sessions that open the same `.kslide` and save without editing write byte-identical files,
/// and the very file they opened; so does a session that opens it with its stored KDM state.
#[test]
fn two_sessions_that_open_the_same_kslide_save_it_unchanged_byte_for_byte() {
    let mut a = new_session();
    a.execute("slide.rename", &json!({"name": "Named"})).unwrap();
    let original = saved(&mut a);
    let open = |bytes: &[u8]| {
        let mut s = Session::new();
        s.execute("file.openBytes", &json!({"name": "Deck.kslide", "data": kition_slide_engine::cmd::base64_encode(bytes)})).unwrap();
        s
    };
    let (mut one, mut two) = (open(&original), open(&original));
    let (first, second) = (saved(&mut one), saved(&mut two));
    assert!(first == second, "two sessions' unchanged saves differ");
    assert!(first == original, "an unchanged save differs from the file it opened");

    // Opened with the KDM state stored with that file (every reopen in Kition Desktop): the same
    // file again, with the file's slide, shape, layout, master and media ids.
    let snapshot = a.snapshot().unwrap();
    let blobs = a.blobs().unwrap();
    let mut kept = Session::new();
    kept.open_with_kdm_state(&original, &snapshot, blobs).unwrap();
    let again = saved(&mut kept);
    let (file, kdm_state) = (serde_json::to_value(doc(&one)).unwrap(), serde_json::to_value(doc(&kept)).unwrap());
    assert!(again == original, "opened with its stored KDM state, an unchanged save differs from the file: {:#?}", differences(&file, &kdm_state));
    assert_eq!(kept.doc_id(), a.doc_id(), "the stored KDM state opened");
    // Reopened, the document keeps every object id: opening the unchanged file wrote nothing.
    assert_eq!(kept.version().unwrap(), a.version().unwrap(), "opening the unchanged file wrote a change");
    assert_eq!(kept.state_hash().unwrap(), a.state_hash().unwrap(), "the reopened KDM state holds the same objects");
    assert_holds(&kept, "the file's ids map onto the KDM state's objects");

    // Its edits still reach a peer of that KDM state.
    let mut peer = Session::new();
    peer.open_snapshot(&snapshot, a.blobs().unwrap()).unwrap();
    kept.execute("slide.rename", &json!({"name": "Renamed"})).unwrap();
    kept.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 500, "y": 300, "width": 80, "height": 60}, "text": "C"})).unwrap();
    send(&mut kept, &mut peer);
    assert_same(&mut kept, &mut peer, "an edit after opening with the stored KDM state");
}

/// regressions/issue-same-words-other-thread: the file changed since its KDM state was stored, and
/// only by what a reading of its words does not show: a thread made anew with the same words, and a
/// picture of the same name.
#[test]
fn a_file_with_another_thread_or_picture_than_its_stored_kdm_state_wins_on_open() {
    let mut a = new_session();
    a.execute("comment.add", &json!({"body": "Same words", "author": "user:ann", "name": "Ann"})).unwrap();
    a.execute("image.insert", &json!({"name": "logo.png", "data": png()})).unwrap();
    let (snapshot, blobs, file) = (a.snapshot().unwrap(), a.blobs().unwrap(), saved(&mut a));
    let made = |change: &dyn Fn(&mut SlideFile)| {
        let mut other = kdm_model::kslide::decode(&file).unwrap();
        change(&mut other);
        // Kept, for a file names its pictures and the process holds their bytes.
        (kdm_model::kslide::encode(&other).unwrap(), other)
    };
    let opened = |file: &[u8]| {
        let mut b = Session::new();
        b.open_with_kdm_state(file, &snapshot, blobs.clone()).unwrap();
        assert_holds(&b, "recorded onto the KDM state");
        assert!(!b.active().unwrap().is_dirty(), "opening is clean");
        doc(&b).clone()
    };
    let slide = doc(&a).slides.iter().position(|slide| !slide.comments.is_empty()).unwrap();
    let mine = doc(&a).slides[slide].comments[0].id.clone();
    assert_eq!(opened(&file).slides[slide].comments[0].id, mine, "the file it was stored with");

    let (thread, _) = made(&|deck| std::sync::Arc::make_mut(&mut deck.slides[slide]).comments[0].id = "thread-made-anew".into());
    assert_eq!(opened(&thread).slides[slide].comments[0].id, "thread-made-anew");

    let other = std::sync::Arc::new(b"another picture".to_vec());
    let (picture, _kept) = made(&|deck| deck.media.iter_mut().filter(|media| media.name == "logo.png").for_each(|media| media.data = other.clone()));
    let deck = opened(&picture);
    assert_eq!(deck.media.iter().find(|media| media.name == "logo.png").unwrap().data, other);
}

#[test]
fn a_file_newer_than_its_stored_kdm_state_wins_on_open() {
    let mut a = new_session();
    let snapshot = a.snapshot().unwrap();
    let blobs = a.blobs().unwrap();
    let doc_id = a.doc_id().unwrap();
    a.execute("slide.rename", &json!({"name": "Newer"})).unwrap();
    let file = a.execute("file.saveBytes", &json!({})).unwrap();
    let file = kition_slide_engine::cmd::base64_decode(file["data"].as_str().unwrap()).unwrap();

    let mut b = Session::new();
    b.open_with_kdm_state(&file, &snapshot, blobs.clone()).unwrap();
    assert_eq!(doc(&b).slides[1].name, "Newer", "the file's content");
    assert!(canonical(doc(&b)) == canonical(doc(&a)), "the whole file");
    assert_holds(&b, "recorded onto the KDM state");
    assert_eq!(b.doc_id().unwrap(), doc_id, "the KDM state's own identity");
    assert!(!b.active().unwrap().is_dirty(), "opening is clean");
    assert!(b.active().unwrap().history.undo.is_empty(), "opening is not an undo step");

    let mut c = Session::new();
    c.open_with_kdm_state(&[], &snapshot, blobs).unwrap();
    send(&mut b, &mut c);
    assert_same(&mut b, &mut c, "a peer of the older KDM state gets the file's content");
}

#[test]
fn passthroughs_answer_before_any_edit() {
    let mut s = Session::with_new();
    assert!(s.doc_id().is_none(), "no KDM state before anything asks for one");
    let version = s.version().unwrap();
    assert!(s.doc_id().is_some());
    assert_eq!(s.kdm_resets(), 0);
    assert!(s.export_changes(&Version::empty()).unwrap().len() > 1);
    assert_eq!(s.version().unwrap(), version, "asking writes nothing");
    let blobs: MemoryBlobs = s.blobs().unwrap();
    assert!(blobs.0.is_empty(), "a new slide has no media");
}

/// The text of slide 1's first shape.
fn first_text(s: &Session) -> String {
    doc(s).slides[1].shapes[0].text.as_ref().map(|t| t.text()).unwrap_or_default()
}

/// Two people typing into the same text box in turn: one at its end, then the other at its start;
/// both texts stay, and the first one's undo takes back only their own.
#[test]
fn two_people_typing_into_one_text_box_keep_both_texts() {
    let mut a = new_session();
    let mut b = peer(&mut a);
    b.execute("slide.go", &json!({"index": 1})).unwrap();
    let (ia, ib) = (shape_ids(&a)[0], shape_ids(&b)[0]);
    a.execute("text.edit", &json!({"id": ia})).unwrap();
    a.type_text(" from a").unwrap();
    sync(&mut a, &mut b);
    b.execute("text.edit", &json!({"id": ib})).unwrap();
    b.execute("text.move", &json!({"to": "start"})).unwrap();
    b.type_text("b: ").unwrap();
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "typed");
    assert_eq!(first_text(&a), "b: A from a");
    assert_holds(&a, "a after the exchange");
    assert_holds(&b, "b after the exchange");
    a.execute("text.exit", &json!({})).unwrap();
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(first_text(&a), "b: A", "a's undo keeps b's typing");
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "after the undo");
}

/// A tiny deterministic generator (no extra dependency).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// One random command: typing, drags, table rows, slide moves, layouts, themes, paste with an
/// image, group/ungroup, text boxes that fit their text, deletions, undo and redo.
fn random_command(s: &mut Session, rng: &mut Rng, picture: &str) -> String {
    let slides = doc(s).slides.len() as u64;
    let ids = shape_ids(s);
    let pick = |rng: &mut Rng| ids.get(rng.below(ids.len() as u64) as usize).copied();
    let themes = kition_slide_engine::model::theme::builtin_themes();
    let (id, params): (&str, Value) = match rng.below(20) {
        0 => ("slide.go", json!({"index": rng.below(slides)})),
        1 => match pick(rng) {
            Some(id) => {
                let _ = s.execute("text.edit", &json!({"id": id}));
                // In-text edits (K7): at the end, at the start, a new paragraph, or bold over the
                // first characters.
                let r = match rng.below(4) {
                    0 => {
                        let _ = s.execute("text.move", &json!({"to": "start"}));
                        s.type_text("<")
                    }
                    1 => {
                        let _ = s.execute("text.move", &json!({"to": "left"}));
                        s.type_text("\n")
                    }
                    2 => {
                        let _ = s.execute("text.select", &json!({"anchor": [0, 0], "caret": [0, 1]}));
                        s.execute("format.bold", &json!({"on": true}))
                    }
                    _ => s.type_text(["a", "bc ", "Hello world. "][rng.below(3) as usize]),
                };
                return format!("type into {id} -> {}", r.is_ok());
            }
            None => ("slide.new", json!({"layout": "blank"})),
        },
        2 => {
            let Some(x) = s.active().unwrap().shapes().first().and_then(|x| x.xfrm) else { return "no shape to drag".into() };
            let (cx, cy) = (x.x + x.width / 2.0, x.y + x.height / 2.0);
            let (dx, dy) = (rng.below(60) as f64 - 30.0, rng.below(60) as f64 - 30.0);
            s.pointer(ev(PointerKind::Down, cx, cy)).unwrap();
            s.pointer(ev(PointerKind::Drag, cx + dx / 2.0, cy + dy / 2.0)).unwrap();
            s.pointer(ev(PointerKind::Drag, cx + dx, cy + dy)).unwrap();
            s.pointer(ev(PointerKind::Up, cx + dx, cy + dy)).unwrap();
            return format!("drag by {dx},{dy}");
        }
        3 => {
            let table = s.active().unwrap().shapes().iter().find(|x| matches!(x.kind, ShapeKind::Table(_))).map(|x| x.id.0);
            match table {
                Some(id) => ("table.insertRowBelow", json!({"id": id, "row": 0})),
                None => ("table.insert", json!({"rows": 2, "columns": 2, "frame": {"x": 50.0, "y": 300.0, "width": 200.0, "height": 60.0}})),
            }
        }
        4 => ("slide.move", json!({"ids": [slide_id(s, rng.below(slides))], "to": rng.below(slides) + 1})),
        5 => {
            let layout = ["twoContent", "blank", "titleAndContent"][rng.below(3) as usize];
            ("slide.layout", json!({ "layout": layout }))
        }
        6 => {
            let name = themes[rng.below(themes.len() as u64) as usize].name.clone();
            ("theme.set", json!({ "name": name }))
        }
        7 => {
            let _ = s.execute(
                "image.insert",
                &json!({"data": picture, "name": "p.png", "frame": {"x": rng.below(400), "y": 20, "width": 30, "height": 30}}),
            );
            let _ = s.execute("edit.copy", &json!({}));
            let _ = s.execute("slide.go", &json!({"index": rng.below(slides)}));
            ("edit.paste", json!({}))
        }
        8 => {
            let _ = s.execute("edit.select", &json!({"ids": ids}));
            ("arrange.group", json!({}))
        }
        9 => match pick(rng) {
            Some(id) => {
                let _ = s.execute("edit.select", &json!({"ids": [id]}));
                ("arrange.ungroup", json!({}))
            }
            None => ("edit.undo", json!({})),
        },
        10 => (
            "textBox.insert",
            json!({"frame": {"x": rng.below(500), "y": rng.below(300), "width": 80, "height": 20}, "text": "Fit me to a few more words"}),
        ),
        11 => {
            ("shape.insert", json!({"preset": "rect", "frame": {"x": rng.below(500), "y": rng.below(300), "width": 60, "height": 40}, "text": "S"}))
        }
        12 => match pick(rng) {
            Some(id) => ("edit.delete", json!({"ids": [id]})),
            None => ("slide.new", json!({})),
        },
        13 if slides > 1 => ("slide.delete", json!({"ids": [slide_id(s, rng.below(slides))]})),
        13 => ("slide.new", json!({})),
        14 => ("slide.rename", json!({"name": format!("S{}", rng.below(100))})),
        15 | 16 => ("edit.redo", json!({})),
        _ => ("edit.undo", json!({})),
    };
    let r = s.execute(id, &params);
    format!("{id} {params} -> {}", if r.is_ok() { "ok" } else { "refused" })
}

/// Two sessions take turns at ~250 random commands with a history limit small enough to wrap,
/// each taking the other's changes before its own command (one line of changes). After every
/// command the slide is exactly what its own KDM state holds; after every exchange both hold the same
/// replicated state and the same slide.
#[test]
fn random_commands_keep_slide_file_and_kdm_state_equal() {
    let picture = png();
    for seed in [3u64, 11, 2026] {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut a = new_session();
        a.active_mut().unwrap().history.limit = 4;
        let mut b = peer(&mut a);
        b.active_mut().unwrap().history.limit = 4;
        let mut log: Vec<String> = Vec::new();
        for step in 0..63 {
            for turn in 0..2 {
                let (name, s, other) = if turn == 0 { ("a", &mut a, &mut b) } else { ("b", &mut b, &mut a) };
                let what = random_command(s, &mut rng, &picture);
                log.push(format!("{name}: {what}"));
                let context = || format!("seed {seed}, step {step}, {name}; last commands:\n{}", log[log.len().saturating_sub(6)..].join("\n"));
                assert_eq!(s.kdm_resets(), 0, "{}", context());
                let (mine, held) = (canonical(doc(s)), canonical(&kdm_state_doc(s)));
                assert!(mine == held, "the slide is not what its KDM state holds: {}\n{:#?}", context(), differences(&mine, &held));
                let st = s.active().unwrap();
                assert!(st.selection.slide < st.doc.slides.len().max(1), "selection out of range: {}", context());
                sync(s, other);
                assert_same(s, other, &context());
            }
        }
        let mut c = peer(&mut a);
        assert_same(&mut a, &mut c, &format!("seed {seed}: a fresh peer matches"));
    }
}

/// The first few paths at which two JSON values differ (for a readable failure).
fn differences(a: &Value, b: &Value) -> Vec<String> {
    fn walk(a: &Value, b: &Value, path: String, out: &mut Vec<String>) {
        if out.len() >= 5 || a == b {
            return;
        }
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                    walk(x.get(key).unwrap_or(&Value::Null), y.get(key).unwrap_or(&Value::Null), format!("{path}.{key}"), out);
                }
            }
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
                for (i, (p, q)) in x.iter().zip(y).enumerate() {
                    walk(p, q, format!("{path}[{i}]"), out);
                }
            }
            _ => out.push(format!("{path}: {} vs {}", short(a), short(b))),
        }
    }
    fn short(v: &Value) -> String {
        let s = v.to_string();
        if s.len() > 300 { format!("{}…", s.chars().take(300).collect::<String>()) } else { s }
    }
    let mut out = Vec::new();
    walk(a, b, String::new(), &mut out);
    out
}

// --- Comment threads (Kition Kit Standard 2.0 rule M23) ------------------------------------------

/// The objects (with their types) that importing `bytes` into a KDM state of `base` changes: the
/// containers the change's operations write.
fn touched_by(base: &[u8], bytes: &[u8]) -> Vec<(String, String)> {
    use kdm_model::kition_kit::kdm::{ActorId, KdmState};
    use kdm_model::kition_kit::session::KitModel;
    let schema = <kdm_model::SlideModel as KitModel>::schema();
    let mut kdm_state = KdmState::load(schema.clone(), base, ActorId::from_u64(99).unwrap()).unwrap();
    let before = KdmState::load(schema, base, ActorId::from_u64(98).unwrap()).unwrap();
    let min = kdm_state.min_schema_version();
    let changed = kdm_state.import_changes(bytes).unwrap();
    assert_eq!(kdm_state.min_schema_version(), min, "the change raises no schema version");
    changed
        .into_iter()
        .map(|object| {
            (kdm_state.object_type(&object).or_else(|_| before.object_type(&object)).unwrap_or_else(|_| "?".into()), object.as_str().to_owned())
        })
        .collect()
}

fn threads(s: &mut Session) -> Vec<Value> {
    s.execute("comment.list", &json!({})).unwrap()["threads"].as_array().cloned().unwrap()
}

#[test]
fn comment_threads_open_reply_resolve_delete_and_replicate() {
    let mut a = new_session();
    let shape = shape_ids(&a)[0];
    a.execute("edit.select", &json!({"ids": [shape]})).unwrap();
    let opened =
        a.execute("comment.add", &json!({"body": "Is this right?", "author": "user:ann", "name": "Ann", "created": "2026-10-19T10:00:00Z"})).unwrap();
    let thread = opened["id"].as_str().unwrap().to_owned();
    assert_holds(&a, "after comment.add");
    let mut b = peer(&mut a);
    let replied = b.execute("comment.reply", &json!({"id": thread, "body": "Yes.", "author": "user:bob", "name": "Bob"})).unwrap();
    let reply = replied["id"].as_str().unwrap().to_owned();
    sync(&mut a, &mut b);
    a.execute("comment.resolve", &json!({"id": thread, "resolved": true})).unwrap();
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "after a reply and a resolve");
    let listed = threads(&mut a);
    assert_eq!(listed.len(), 1);
    let t = &listed[0];
    assert_eq!(t["id"], json!(thread));
    assert_eq!(t["resolved"], json!(true));
    assert_eq!(t["anchor"]["page"], json!(slide_id(&a, 1)));
    let on =
        a.active().unwrap().shape(kition_slide_engine::model::ShapeId(shape as u32)).map(kition_slide_engine::cmd::inspect::shape_tool_id).unwrap();
    assert_eq!(t["anchor"]["ids"], json!([on]));
    assert!(t["anchor"]["frame"]["width"].as_f64().unwrap() > 0.0);
    let people: Vec<(Value, Value, Value)> =
        t["comments"].as_array().unwrap().iter().map(|c| (c["author"].clone(), c["name"].clone(), c["body"].clone())).collect();
    assert_eq!(people, vec![(json!("user:ann"), json!("Ann"), json!("Is this right?")), (json!("user:bob"), json!("Bob"), json!("Yes."))]);
    assert!(t["comments"][1]["created"].as_str().unwrap().ends_with('Z'), "a reply without `created` is stamped now");

    // Deleting the thread's first comment leaves its reply opening it.
    let head = t["comments"][0]["id"].as_str().unwrap().to_owned();
    b.execute("comment.delete", &json!({"id": head})).unwrap();
    sync(&mut a, &mut b);
    let t = threads(&mut a).remove(0);
    assert_eq!((t["comments"].as_array().unwrap().len(), t["comments"][0]["id"].clone()), (1, json!(reply)));
    assert_holds(&a, "after deleting the first comment");
    b.execute("comment.delete", &json!({"id": reply})).unwrap();
    sync(&mut a, &mut b);
    assert!(threads(&mut a).is_empty());
    assert_same(&mut a, &mut b, "after deleting the thread");
    // Undo is per person: B's deletes come back on B.
    b.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(threads(&mut b).len(), 1);
    assert_holds(&b, "after undo");
}

#[test]
fn a_commenter_comments_but_cannot_edit_and_writes_only_comment_objects() {
    let mut a = new_session();
    a.execute("comment.add", &json!({"body": "Ann's thread", "author": "user:ann", "name": "Ann"})).unwrap();
    let mut b = peer(&mut a);
    b.set_comment_only(Some("user:bob".into()));
    let before = doc(&b).clone();
    for (command, params) in [
        ("shape.insert", json!({"preset": "rect", "frame": {"x": 10, "y": 10, "width": 50, "height": 50}})),
        ("slide.new", json!({})),
        ("slide.delete", json!({"ids": [slide_id(&b, 0)]})),
        ("comment.delete", json!({"all": true})),
    ] {
        let refused = b.execute(command, &params).unwrap_err().to_string();
        assert!(refused.contains("only comment") || refused.contains("name the comment"), "{command}: {refused}");
    }
    assert!(canonical(doc(&b)) == canonical(&before), "nothing changed");
    let base = b.snapshot().unwrap();
    let since = b.version().unwrap();
    let thread = threads(&mut b)[0]["id"].as_str().unwrap().to_owned();
    // Whatever author the call names, a commenter writes as themselves.
    b.execute("comment.reply", &json!({"id": thread, "body": "From Bob", "author": "user:mallory", "name": "Bob"})).unwrap();
    b.execute("comment.add", &json!({"body": "Bob's own thread", "name": "Bob"})).unwrap();
    b.execute("comment.resolve", &json!({"id": thread})).unwrap();
    // Two threads of the same moment are listed by their ids: Ann's is found by its own.
    let anns = threads(&mut b).into_iter().find(|listed| listed["id"] == thread.as_str()).unwrap();
    let ann = anns["comments"][0]["id"].as_str().unwrap().to_owned();
    assert!(b.execute("comment.delete", &json!({"id": ann})).is_err(), "only its author deletes a comment");
    let touched = touched_by(&base, &b.export_changes(&since).unwrap());
    assert!(!touched.is_empty());
    for (ty, object) in &touched {
        assert!(ty == "CommentThread" || ty == "Comment", "a commenter's change touched {ty} {object}");
    }
    let listed = threads(&mut b);
    let mut authors: Vec<String> =
        listed.iter().flat_map(|t| t["comments"].as_array().unwrap().iter().map(|c| c["author"].as_str().unwrap().to_owned())).collect();
    authors.sort();
    assert_eq!(authors, vec!["user:ann", "user:bob", "user:bob"]);
    // Their own steps undo.
    b.execute("edit.undo", &json!({})).unwrap();
    assert!(threads(&mut b)[0]["resolved"] == json!(false));
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "the commenter's comments reach the editor");
}

/// The first comment of each thread, sorted.
fn thread_bodies(s: &mut Session) -> Vec<String> {
    let mut bodies: Vec<String> = threads(s).iter().map(|t| t["comments"][0]["body"].as_str().unwrap().to_owned()).collect();
    bodies.sort();
    bodies
}

// regressions/issue-commenter-reopen: a commenter's thread lives in the stored KDM state alone
// (a read-only document's file is never written, Kit UI protocol UI-R7). Reopened with the file
// unchanged since, the thread stays; with a file changed since, the file wins, its comments with it.
#[test]
fn a_commenters_thread_in_the_stored_kdm_state_stays_while_the_file_is_unchanged() {
    for format in ["kslide", "pptx"] {
        let mut a = new_session();
        a.execute("comment.add", &json!({"body": "Ann's thread", "author": "user:ann", "name": "Ann"})).unwrap();
        let file = a.execute("file.saveBytes", &json!({"format": format})).unwrap();
        let file = kition_slide_engine::cmd::base64_decode(file["data"].as_str().unwrap()).unwrap();
        let (snapshot, blobs) = (a.snapshot().unwrap(), a.blobs().unwrap());

        // The commenter opens the file with the KDM state stored with it and comments.
        let mut b = Session::new();
        b.open_with_kdm_state_keeping(&file, &snapshot, blobs.clone(), true).unwrap();
        b.set_comment_only(Some("user:bob".into()));
        b.execute("comment.add", &json!({"body": "Bob's thread", "name": "Bob"})).unwrap();
        let (theirs, their_blobs) = (b.snapshot().unwrap(), b.blobs().unwrap());

        // Reopened with that KDM state, the file unchanged: both threads, nothing recorded.
        let mut kept = Session::new();
        kept.open_with_kdm_state_keeping(&file, &theirs, their_blobs.clone(), true).unwrap();
        assert_eq!(thread_bodies(&mut kept), vec!["Ann's thread", "Bob's thread"], "{format}: the commenter's thread stays");
        assert_eq!(kept.doc_id(), a.doc_id(), "{format}: the stored KDM state opened");
        assert_eq!(kept.version().unwrap(), b.version().unwrap(), "{format}: opening the unchanged file wrote a change");
        assert!(!kept.active().unwrap().is_dirty(), "{format}: opening is clean");
        assert_holds(&kept, &format!("{format}: the document is the KDM state's"));
        // An editor's save then writes the commenter's thread into the file.
        let written = kept.execute("file.saveBytes", &json!({"format": format})).unwrap();
        let written = written["data"].as_str().unwrap().to_owned();
        let mut back = Session::new();
        back.execute("file.openBytes", &json!({"name": format!("Deck.{format}"), "data": written})).unwrap();
        assert_eq!(thread_bodies(&mut back), vec!["Ann's thread", "Bob's thread"], "{format}: the save carries the commenter's thread");

        // The file changed since (or the host cannot tell): the file wins, its comments with it.
        let mut fresh = Session::new();
        fresh.open_with_kdm_state_keeping(&file, &theirs, their_blobs.clone(), false).unwrap();
        assert_eq!(thread_bodies(&mut fresh), vec!["Ann's thread"], "{format}: the file's comments");
        let mut plain = Session::new();
        plain.open_with_kdm_state(&file, &theirs, their_blobs).unwrap();
        assert_eq!(thread_bodies(&mut plain), vec!["Ann's thread"], "{format}: the four-argument open lets the file win");
    }
}

#[test]
fn comments_copied_with_a_slide_are_their_own_threads() {
    let mut a = new_session();
    a.execute("comment.add", &json!({"body": "Copy me", "author": "user:ann", "name": "Ann"})).unwrap();
    a.execute("slide.duplicate", &json!({})).unwrap();
    let listed = threads(&mut a);
    let ids: std::collections::HashSet<&str> = listed.iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(listed.len(), 2, "the copy carries the comment");
    assert_eq!(ids.len(), 2, "each copy has its own id");
    assert_eq!(a.kdm().unwrap().kdm_state().objects_of_type("CommentThread").len(), 2);
    assert_holds(&a, "after duplicating a slide with a comment");
    let mut b = peer(&mut a);
    assert_same(&mut a, &mut b, "a peer of it");
}

#[test]
fn table_format_undo_keeps_later_cell_text_from_elsewhere_and_a_merge_from_elsewhere_retargets_caret() {
    let mut a = new_session();
    a.execute("slide.go", &json!({"index": 2})).unwrap();
    a.execute("text.edit", &json!({"id": first_table(&a), "cell": [0, 1]})).unwrap();
    let mut b = peer(&mut a);
    b.execute("slide.go", &json!({"index": 2})).unwrap();
    b.execute("edit.select", &json!({"ids": [first_table(&b)]})).unwrap();
    a.execute("table.cellFormat", &json!({"verticalAlign": "bottom"})).unwrap();
    sync(&mut a, &mut b);
    b.execute("text.edit", &json!({"cell": [1, 1]})).unwrap();
    b.execute("text.insert", &json!({"text": "Remote content"})).unwrap();
    sync(&mut a, &mut b);
    a.execute("edit.undo", &json!({})).unwrap();
    sync(&mut a, &mut b);
    assert_same(&mut a, &mut b, "undo table formatting keeps remote content");
    let ShapeKind::Table(table) = &doc(&a).slides[2].shapes[0].kind else { panic!("table") };
    assert_eq!(table.cell(1, 1).unwrap().text.text(), "Remote content");
    assert_eq!(table.cell(0, 1).unwrap().vertical_align, None);
    b.execute("table.merge", &json!({"from": [0, 0], "to": [0, 1]})).unwrap();
    sync(&mut a, &mut b);
    assert_eq!(a.active().unwrap().selection.text.as_ref().unwrap().cell, Some((0, 0)));
    assert_same(&mut a, &mut b, "remote merge keeps both KDM states aligned");
}

/// A `.pptx` with no slides, its few shape ids low (as one saved from a presentation whose slides were
/// all deleted, or made with no slides), opened in a session of its own.
fn opened_empty_pptx() -> Session {
    let mut maker = Session::with_new();
    maker.execute("slide.delete", &json!({"ids": [slide_id(&maker, 0)]})).unwrap();
    assert!(doc(&maker).slides.is_empty());
    let file = maker.execute("file.saveBytes", &json!({"format": "pptx"})).unwrap();
    let mut s = Session::new();
    s.execute("file.openBytes", &json!({"name": "Empty.pptx", "data": file["data"]})).unwrap();
    assert!(doc(&s).slides.is_empty());
    s
}

/// Regression (issue-empty-presentation-new-slide): the first slide added to a presentation with no slides is held
/// in its KDM state. Its id, which it is written with (`p:sldId/@id`, the KDM state's `slideId`), was
/// drawn from the file's low id counter, below 256: the KDM state refused the slide and none could be
/// made of the presentation again, so every later call on the document failed. Every way of adding slides
/// works, and the slides save with ids from 256 up.
#[test]
fn slides_added_to_a_pptx_with_no_slides_are_held_in_its_kdm_state() {
    let mut s = opened_empty_pptx();
    s.execute("slide.new", &json!({})).unwrap();
    assert!(doc(&s).slides[0].id.0 >= 256, "a new slide's id is one it can be written with: {}", doc(&s).slides[0].id.0);
    s.version().expect("the presentation is held in a KDM state after its first slide");
    assert_holds(&s, "after the first slide");
    s.execute("slide.fromOutline", &json!({"text": "One\nTwo"})).unwrap();
    s.execute("slide.duplicate", &json!({})).unwrap();
    s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
    s.execute("edit.paste", &json!({"scope": "slides"})).unwrap();
    assert_eq!(s.kdm_resets(), 0, "the KDM state never refused a slide");
    assert_holds(&s, "after slides from an outline, a duplicate and a paste");
    assert!(doc(&s).slides.len() >= 5, "{}", doc(&s).slides.len());
    let mut b = peer(&mut s);
    assert_same(&mut s, &mut b, "a peer of it");
    s.execute("edit.undo", &json!({})).unwrap();
    s.execute("edit.redo", &json!({})).unwrap();
    assert_holds(&s, "after undo and redo");

    // Saved and read again, each slide keeps the id it was given.
    let ids: Vec<u32> = doc(&s).slides.iter().map(|slide| slide.id.0).collect();
    let file = s.execute("file.saveBytes", &json!({"format": "pptx"})).unwrap();
    let mut again = Session::new();
    again.execute("file.openBytes", &json!({"name": "Again.pptx", "data": file["data"]})).unwrap();
    assert_eq!(doc(&again).slides.iter().map(|slide| slide.id.0).collect::<Vec<_>>(), ids);
}

/// Regression (issue-empty-presentation-new-slide): an edit whose result no KDM state can hold (here a
/// pasted slide whose text has a list level out of range) is taken back and fails, saying why; the
/// document stays as it was, held in a KDM state, and later reads and edits work. Before, the edit
/// was kept and every later call on the document failed with "no KDM state".
#[test]
fn an_edit_no_kdm_state_can_hold_is_taken_back_and_later_calls_work() {
    let mut s = new_session();
    let before = doc(&s).clone();
    let undo = s.active().unwrap().history.undo.len();
    // The slide with the rectangle "A" (`new_session`).
    let mut slide = (*doc(&s).slides[1]).clone();
    let shape = slide.shapes.iter_mut().find(|shape| shape.text.as_ref().is_some_and(|t| !t.paragraphs.is_empty())).expect("a shape with text");
    let text = shape.text.as_mut().expect("text");
    text.paragraphs.first_mut().expect("a paragraph").level = 20;
    s.clipboard.slides = vec![slide];
    let error = s.execute("edit.paste", &json!({"scope": "slides"})).unwrap_err().to_string();
    assert!(error.contains("kept as it was") && error.contains("can't be held in a KDM state"), "{error}");
    assert!(canonical(doc(&s)) == canonical(&before), "the slide is as it was");
    assert_eq!(s.active().unwrap().history.undo.len(), undo, "no undo step of the refused edit");
    s.version().expect("the document is held in a KDM state again");
    s.execute("slide.inspect", &json!({"index": 0})).unwrap();
    assert_holds(&s, "after the refused edit");
    s.execute("slide.new", &json!({})).unwrap();
    assert_eq!(doc(&s).slides.len(), before.slides.len() + 1);
    assert_holds(&s, "after an edit that follows it");
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(canonical(doc(&s)) == canonical(&before), "undo of the next edit");
}

/// Undo is offered as long as it takes something back and no longer: the KDM state keeps the newest
/// hundred steps, and the engine offered its own, longer history, whose older steps changed nothing.
#[test]
fn undo_is_offered_as_long_as_it_takes_something_back() {
    let mut s = new_session();
    let id = shape_ids(&s)[0];
    for _ in 0..130 {
        s.execute("shape.move", &json!({"ids": [id], "dx": 1, "dy": 0})).unwrap();
    }
    let steps = |s: &Session| (s.active().unwrap().history.undo.len(), s.active().unwrap().history.redo.len());
    assert_eq!((first_x(&s), steps(&s)), (230.0, (100, 0)), "the steps the KDM state holds");
    assert_histories_agree(&s, "after the moves");
    for taken in 1..=100 {
        let done = s.execute("edit.undo", &json!({})).unwrap();
        assert!(done["label"].is_string(), "undo {taken}: {done}");
        assert_eq!((first_x(&s), steps(&s)), (230.0 - f64::from(taken), (100 - taken as usize, taken as usize)), "undo {taken}");
    }
    assert_histories_agree(&s, "after the undos");
    let error = s.execute("edit.undo", &json!({})).unwrap_err().to_string();
    assert!(error.contains("nothing to undo"), "{error}");
    assert_eq!((first_x(&s), steps(&s)), (130.0, (0, 100)), "nothing is left to undo");
    for taken in 1..=100 {
        s.execute("edit.redo", &json!({})).unwrap();
        assert_eq!((first_x(&s), steps(&s)), (130.0 + f64::from(taken), (taken as usize, 100 - taken as usize)), "redo {taken}");
    }
    assert_holds(&s, "after the redos");
    assert_histories_agree(&s, "after the redos");
    assert_eq!(s.kdm_resets(), 0);
}

/// Drags "A" by 20, then 1 further for each of `others` changes somebody else makes meanwhile (a new
/// name of the first slide). The pointer is still down after it.
fn drag_while_others_change(a: &mut Session, others: usize) {
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    for i in 1..=others {
        let base = a.version().unwrap();
        let mut other = peer(a);
        other.execute("slide.rename", &json!({"name": format!("Other {i}"), "id": slide_id(&other, 0)})).unwrap();
        let changes = other.export_changes(&base).unwrap();
        a.pointer(ev(PointerKind::Drag, 170.0 + i as f64, 110.0)).unwrap();
        a.import_changes(&changes).unwrap();
    }
}

/// A drag is written in a part before each change that comes in while it lasts: more parts than the
/// KDM state keeps steps are one step all the same, which Undo takes back whole.
#[test]
fn a_drag_with_more_changes_in_between_than_the_kdm_state_keeps_steps_is_one_step() {
    let mut a = new_session();
    let entries = a.active().unwrap().history.undo.len();
    drag_while_others_change(&mut a, 130);
    a.pointer(ev(PointerKind::Up, 300.0, 110.0)).unwrap();
    assert_eq!((first_x(&a), doc(&a).slides[0].name.as_str()), (250.0, "Other 130"));
    assert_eq!(a.active().unwrap().history.undo.len(), entries + 1, "one history step");
    assert_eq!(last_steps(&a), 1, "one KDM state step");
    assert_histories_agree(&a, "after the drag");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!((first_x(&a), doc(&a).slides[0].name.as_str()), (100.0, "Other 130"), "the whole drag undoes, the others' changes stay");
    assert_holds(&a, "after the undo");
    a.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 250.0);
    assert_holds(&a, "after the redo");
    assert_histories_agree(&a, "after the redo");
}

/// Regression (issue-cancelled-drag-keeps-others-edits): Escape in a drag puts the shape back and
/// leaves what somebody else changed since the press, an agent's command too; there is nothing of
/// the drag to undo or to redo. The slide went back to what it was at the press, their change with it.
#[test]
fn escape_in_a_drag_keeps_what_others_changed_meanwhile() {
    for others in [1, 130] {
        let mut a = new_session();
        let entries = a.active().unwrap().history.undo.len();
        drag_while_others_change(&mut a, others);
        // A part of the drag no change has come in since.
        a.pointer(ev(PointerKind::Drag, 400.0, 110.0)).unwrap();
        assert!(a.cancel_gesture());
        assert_eq!((first_x(&a), doc(&a).slides[0].name.clone()), (100.0, format!("Other {others}")));
        let history = &a.active().unwrap().history;
        assert_eq!((history.undo.len(), history.redo.len()), (entries, 0), "no step of the drag");
        assert_holds(&a, "after Escape");
        assert_histories_agree(&a, "after Escape");
        a.execute("edit.undo", &json!({})).unwrap();
        assert!(doc(&a).slides[2].shapes.iter().all(|x| !matches!(x.kind, ShapeKind::Table(_))), "Undo takes the step before the drag");
        assert_holds(&a, "after an undo");
    }
    let mut a = new_session();
    let agent = Origin::agent("test");
    let name = doc(&a).slides[0].name.clone();
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    a.execute_as("slide.rename", &json!({"name": "Agent", "id": slide_id(&a, 0)}), &agent).unwrap();
    a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
    assert!(a.cancel_gesture());
    assert_eq!((first_x(&a), doc(&a).slides[0].name.as_str()), (100.0, "Agent"));
    assert_holds(&a, "after Escape");
    assert_histories_agree(&a, "after Escape");
    a.execute_as("edit.undo", &json!({}), &agent).unwrap();
    assert_eq!((first_x(&a), doc(&a).slides[0].name.clone()), (100.0, name), "the agent's step is its own to undo");
    assert_histories_agree(&a, "after the agent's undo");
}

/// Regression (issue-command-in-a-drag): a command while the person drags is a step of its own, under
/// the drag, whoever runs it: Escape takes the drag back alone, and so does Undo. A reply went with the
/// drag, and had no step.
#[test]
fn a_command_in_the_middle_of_a_drag_is_a_step_of_its_own() {
    let replies = |s: &Session| doc(s).slides[1].comments[0].replies.len();
    for (others, escape) in [(false, true), (false, false), (true, true), (true, false)] {
        let what = format!("a part of the drag written: {others}, Escape: {escape}");
        let mut a = new_session();
        let thread = a.execute("comment.add", &json!({"body": "Look", "anchor": {"page": slide_id(&a, 1)}})).unwrap()["id"].clone();
        let mut steps = labels(&a);
        let mut b = peer(&mut a);
        a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
        a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
        if others {
            b.execute("slide.rename", &json!({"name": "Remote", "id": slide_id(&b, 0)})).unwrap();
            send(&mut b, &mut a);
        }
        a.execute("comment.reply", &json!({"id": thread, "body": "Seen"})).unwrap();
        assert_eq!((first_x(&a), replies(&a)), (120.0, 1), "{what}: the shape stays under the pointer");
        a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
        steps.push("Reply".into());
        if escape {
            assert!(a.cancel_gesture());
        } else {
            a.pointer(ev(PointerKind::Up, 190.0, 110.0)).unwrap();
            assert_eq!((first_x(&a), replies(&a)), (140.0, 1), "{what}");
            assert_holds(&a, &what);
            assert_histories_agree(&a, &what);
            steps.push("Move".into());
            assert_eq!(labels(&a), steps, "{what}");
            a.execute("edit.undo", &json!({})).unwrap();
            steps.pop();
        }
        assert_eq!((first_x(&a), replies(&a), labels(&a)), (100.0, 1, steps), "{what}: the drag alone is taken back");
        if others {
            assert_eq!(doc(&a).slides[0].name, "Remote", "{what}");
        }
        assert_holds(&a, &what);
        assert_histories_agree(&a, &what);
        a.execute("edit.undo", &json!({})).unwrap();
        assert_eq!((first_x(&a), replies(&a)), (100.0, 0), "{what}: then the reply");
        assert_histories_agree(&a, &what);
    }
}

/// Regression (issue-command-in-a-drag): what the host changes in the middle of a drag stays after
/// Escape and is no step, and a command on the very shape that is dragged is a part of the drag.
#[test]
fn a_hosts_command_and_one_on_the_dragged_shape_in_the_middle_of_a_drag() {
    let mut a = new_session();
    let steps = labels(&a);
    let shape = shape_ids(&a)[0];
    let look = |s: &Session| s.active().unwrap().shapes()[0].fill.clone();
    let before = look(&a);
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    a.execute_as("slide.rename", &json!({"name": "Host", "id": slide_id(&a, 0)}), &Origin::system("host")).unwrap();
    a.execute("shape.fill", &json!({"ids": [shape], "color": {"rgb": "#cc0000"}})).unwrap();
    a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
    assert_ne!(look(&a), before);
    assert!(a.cancel_gesture());
    assert_eq!((first_x(&a), doc(&a).slides[0].name.as_str(), labels(&a)), (100.0, "Host", steps));
    assert_eq!(look(&a), before);
    assert_holds(&a, "after Escape");
    assert_histories_agree(&a, "after Escape");
}

/// Regression (issue-command-in-a-drag): a comment on the copy that an Alt-drag moves is a part of the
/// drag, for there is no copy without it: it is on the copy when the file is opened again, and goes with
/// it on Escape. It was written before the copy was, and so on the slide.
#[test]
fn a_comment_on_the_copy_that_is_dragged_stays_on_the_copy() {
    for escape in [false, true] {
        let mut a = new_session();
        let (shapes, mut steps) = (shape_ids(&a), labels(&a));
        let alt = |kind, x| PointerEvent { mods: Mods { alt: true, ..Mods::default() }, ..ev(kind, x, 110.0) };
        a.pointer(alt(PointerKind::Down, 150.0)).unwrap();
        a.pointer(alt(PointerKind::Drag, 170.0)).unwrap();
        let copy = a.active().unwrap().selection.shapes[0];
        assert!(!shapes.contains(&u64::from(copy.0)), "a new shape is dragged");
        a.execute("comment.add", &json!({"body": "On the copy", "anchor": {"ids": [copy.0]}})).unwrap();
        a.pointer(alt(PointerKind::Drag, 190.0)).unwrap();
        if escape {
            assert!(a.cancel_gesture());
            assert_eq!((shape_ids(&a), doc(&a).slides[1].comments.len(), labels(&a)), (shapes, 0, steps));
            assert_histories_agree(&a, "after Escape");
            continue;
        }
        a.pointer(alt(PointerKind::Up, 190.0)).unwrap();
        steps.push("Duplicate".into());
        assert_eq!(labels(&a), steps, "one step");
        assert_eq!(doc(&a).slides[1].comments[0].shape, Some(copy));
        assert_holds(&a, "after the drag");
        assert_histories_agree(&a, "after the drag");
        let mut again = Session::new();
        again.open_kslide("Deck.kslide", &saved(&mut a), None).unwrap();
        let slide = &doc(&again).slides[1];
        let on = slide.comments[0].shape.and_then(|id| slide.shape(id)).expect("the comment is on a shape");
        assert_eq!((slide.shapes.len(), on.xfrm.unwrap().x), (3, 140.0), "the copy");
    }
}

/// Drags "A" by 20, then 1 further after each of `commands` commands an agent runs meanwhile (a new
/// name of the first slide). The pointer is still down after it.
fn drag_beside_an_agent(a: &mut Session, commands: usize) {
    let agent = Origin::agent("test");
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    for i in 1..=commands {
        a.execute_as("slide.rename", &json!({"name": format!("Agent {i}"), "id": slide_id(a, 0)}), &agent).unwrap();
        a.pointer(ev(PointerKind::Drag, 170.0 + i as f64, 110.0)).unwrap();
    }
}

/// Regression (issue-undo-follows-the-steps): each command of an agent in the middle of a drag ends
/// the KDM state step the drag is written in. After a hundred of them the drag needed more steps than
/// the KDM state keeps, and could not be undone at all.
#[test]
fn a_drag_with_more_agent_commands_in_between_than_the_kdm_state_keeps_steps_is_one_step() {
    let mut a = new_session();
    let agent = Origin::agent("test");
    let name = doc(&a).slides[2].name.clone();
    a.execute("slide.rename", &json!({"name": "Mine", "id": slide_id(&a, 2)})).unwrap();
    let before = labels(&a);
    drag_beside_an_agent(&mut a, 130);
    a.pointer(ev(PointerKind::Up, 300.0, 110.0)).unwrap();
    let shown = |s: &Session| (first_x(s), doc(s).slides[0].name.clone(), doc(s).slides[2].name.clone());
    assert_eq!(shown(&a), (250.0, "Agent 130".into(), "Mine".into()));
    assert_eq!(labels(&a).len(), before.len() + 1, "one history step");
    assert!(last_steps(&a) <= 8, "in a few KDM state steps: {}", last_steps(&a));
    assert_histories_agree(&a, "after the drag");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(shown(&a), (100.0, "Agent 130".into(), "Mine".into()), "the whole drag undoes, the agent's edits stay");
    assert_holds(&a, "after the undo");
    assert_histories_agree(&a, "after the undo");
    a.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 250.0);
    assert_holds(&a, "after the redo");
    a.execute("edit.undo", &json!({})).unwrap();
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(shown(&a), (100.0, "Agent 130".into(), name), "then the edit before the drag");
    a.execute_as("edit.undo", &json!({}), &agent).unwrap();
    assert_eq!(doc(&a).slides[0].name, "Agent 129", "the agent's steps are its own");
    assert_histories_agree(&a, "after the agent's undo");

    // Escape instead of letting go.
    let mut a = new_session();
    let before = labels(&a);
    drag_beside_an_agent(&mut a, 130);
    assert!(a.cancel_gesture());
    assert_eq!((first_x(&a), doc(&a).slides[0].name.as_str()), (100.0, "Agent 130"));
    assert_eq!(labels(&a), before, "nothing of the drag to undo, and nothing before it lost");
    assert!(a.active().unwrap().history.redo.is_empty());
    assert_holds(&a, "after Escape");
}

/// Regression (issue-undo-follows-the-steps): Undo before the pointer is let go ends the drag and
/// takes it back, and nothing else. What was dragged so far was counted with the step before it, and
/// both were taken back together.
#[test]
fn undo_in_the_middle_of_ones_own_drag_takes_the_drag_back() {
    let mut a = new_session();
    a.execute("slide.rename", &json!({"name": "Mine", "id": slide_id(&a, 0)})).unwrap();
    let before = labels(&a);
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    let shown = |s: &Session| (first_x(s), doc(s).slides[0].name.clone());
    assert_eq!(shown(&a), (120.0, "Mine".into()));
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(shown(&a), (100.0, "Mine".into()), "the drag is taken back, the name stays");
    assert_eq!(labels(&a), before);
    assert_histories_agree(&a, "after the undo");
    // The drag is over: the rest of it moves nothing.
    a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Up, 190.0, 110.0)).unwrap();
    assert_eq!((shown(&a), labels(&a)), ((100.0, "Mine".into()), before.clone()));
    a.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(shown(&a), (120.0, "Mine".into()), "Redo brings back what was dragged");
    a.execute("edit.undo", &json!({})).unwrap();
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 100.0);
    assert_ne!(doc(&a).slides[0].name, "Mine", "the next undo takes the name back");
    assert_histories_agree(&a, "after the undos");

    // With nothing to undo before it.
    let mut a = peer(&mut new_session());
    a.execute("slide.go", &json!({"index": 1})).unwrap();
    assert!(a.execute("edit.undo", &json!({})).is_err(), "nothing to undo");
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(first_x(&a), 100.0);
    assert_holds(&a, "after the undo of the first step");
}

/// Regression (issue-undo-follows-the-steps): what could be redone still can after an edit that
/// changes nothing, and after one of the host's, which is no step of the person's either. Both ended
/// the redo steps, and Undo offered the person what the host had done.
#[test]
fn an_edit_that_changes_nothing_or_is_the_hosts_ends_no_redo() {
    let mut s = new_session();
    s.execute("slide.rename", &json!({"name": "First", "id": slide_id(&s, 0)})).unwrap();
    s.execute("slide.rename", &json!({"name": "Renamed", "id": slide_id(&s, 1)})).unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    let redo = |s: &Session| s.active().unwrap().history.redo.len();
    let version = s.version().unwrap();
    assert_eq!(redo(&s), 1);
    s.execute("slide.rename", &json!({"name": "First", "id": slide_id(&s, 0)})).unwrap();
    assert_eq!((s.version().unwrap(), redo(&s)), (version, 1), "the name it has already");
    assert_histories_agree(&s, "after the edit that changes nothing");
    let before = labels(&s);
    s.execute_as("slide.rename", &json!({"name": "By the host", "id": slide_id(&s, 0)}), &Origin::system("host")).unwrap();
    assert_eq!((doc(&s).slides[0].name.as_str(), labels(&s), redo(&s)), ("By the host", before, 1));
    assert_histories_agree(&s, "after both");
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(doc(&s).slides[1].name, "Renamed", "the redo is still there");
    assert_histories_agree(&s, "after the redo");
    // An edit that does change something ends it.
    s.execute("edit.undo", &json!({})).unwrap();
    s.execute("slide.rename", &json!({"name": "Last", "id": slide_id(&s, 0)})).unwrap();
    assert_eq!(redo(&s), 0);
    assert_histories_agree(&s, "after an edit");
}

/// Regression (issue-undo-follows-the-steps): nudges that come back to where they began are no step,
/// and the next nudge is one of its own: it does not join the step before them.
#[test]
fn a_run_that_comes_back_to_where_it_began_is_no_step() {
    let mut s = new_session();
    s.execute("slide.rename", &json!({"name": "First", "id": slide_id(&s, 0)})).unwrap();
    s.execute("edit.select", &json!({"ids": [shape_ids(&s)[0]]})).unwrap();
    let before = labels(&s);
    s.key("ArrowRight", Mods::default()).unwrap();
    assert_eq!(labels(&s).len(), before.len() + 1);
    s.key("ArrowLeft", Mods::default()).unwrap();
    assert_eq!((first_x(&s), labels(&s)), (100.0, before.clone()), "nothing to undo of the two");
    assert_histories_agree(&s, "after the two");
    s.key("ArrowRight", Mods::default()).unwrap();
    s.key("ArrowRight", Mods::default()).unwrap();
    assert_eq!(labels(&s).len(), before.len() + 1, "a step of its own");
    assert_histories_agree(&s, "after two more");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!((first_x(&s), doc(&s).slides[0].name.as_str()), (100.0, "First"), "the step before it stays");
}

/// Regression (issue-undo-follows-the-steps): the bytes of a picture that come while a shape is
/// dragged show the picture and leave the drag. What had been dragged and not written yet was gone,
/// and the drag ended without a step to undo.
#[test]
fn a_picture_that_comes_in_the_middle_of_a_drag_leaves_the_drag() {
    let (snapshot, bytes) = {
        let mut a = new_session();
        a.execute(
            "image.insert",
            &json!({"data": png_of([30, 120, 60, 255]), "name": "green.png", "frame": {"x": 600, "y": 300, "width": 40, "height": 40}}),
        )
        .unwrap();
        // Copies: what this session holds goes with it, as a picture nobody has here yet.
        let bytes: Vec<(String, Vec<u8>)> = a.blobs().unwrap().0.iter().map(|(hash, bytes)| (hash.clone(), bytes.to_vec())).collect();
        (a.snapshot().unwrap(), bytes)
    };
    for escape in [false, true] {
        let mut a = Session::new();
        a.prefs.snap_to_grid = false;
        a.prefs.smart_guides = false;
        a.open_snapshot(&snapshot, MemoryBlobs::default()).unwrap();
        a.execute("slide.go", &json!({"index": 1})).unwrap();
        assert_eq!(a.wanted_assets().len(), 1, "the picture is not here yet");
        a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
        a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
        a.add_blobs(&MemoryBlobs(bytes.iter().map(|(hash, bytes)| (hash.clone(), bytes.clone().into())).collect())).unwrap();
        assert!(a.wanted_assets().is_empty() && doc(&a).media.iter().all(|item| !item.data.is_empty()), "the picture is shown");
        assert_eq!(first_x(&a), 120.0, "the shape stays under the pointer");
        if escape {
            assert!(a.cancel_gesture());
            assert_eq!((first_x(&a), labels(&a).len()), (100.0, 0));
        } else {
            a.pointer(ev(PointerKind::Up, 170.0, 110.0)).unwrap();
            assert_eq!((first_x(&a), labels(&a).len()), (120.0, 1), "the drag is a step");
            assert_histories_agree(&a, "after the drag");
            a.execute("edit.undo", &json!({})).unwrap();
            assert_eq!(first_x(&a), 100.0);
        }
        assert!(doc(&a).media.iter().all(|item| !item.data.is_empty()), "and the picture stays shown");
        assert_holds(&a, "at the end");
    }
}

/// A handle pressed and let go where it was, while somebody else's change came in, is no step.
#[test]
fn a_press_that_moves_nothing_is_no_step_though_a_change_came_in() {
    let mut a = new_session();
    a.execute("edit.select", &json!({"ids": [shape_ids(&a)[0]]})).unwrap();
    let base = a.version().unwrap();
    let mut other = peer(&mut a);
    other.execute("slide.rename", &json!({"name": "Other", "id": slide_id(&other, 0)})).unwrap();
    let entries = a.active().unwrap().history.undo.len();
    a.pointer(ev(PointerKind::Down, 200.0, 180.0)).unwrap();
    assert!(a.active().unwrap().interaction.is_some(), "the press took the handle");
    a.import_changes(&other.export_changes(&base).unwrap()).unwrap();
    a.pointer(ev(PointerKind::Up, 200.0, 180.0)).unwrap();
    assert_eq!(doc(&a).slides[0].name, "Other");
    assert_eq!(a.active().unwrap().history.undo.len(), entries, "no step");
    assert_histories_agree(&a, "after the press");
}

/// An agent's undo while the person drags takes the agent's step and leaves the drag under way.
#[test]
fn an_agents_undo_leaves_the_persons_drag_under_way() {
    let mut a = new_session();
    let agent = Origin::agent("test");
    let name = doc(&a).slides[0].name.clone();
    a.execute_as("slide.rename", &json!({"name": "Agent", "id": slide_id(&a, 0)}), &agent).unwrap();
    a.pointer(ev(PointerKind::Down, 150.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Drag, 170.0, 110.0)).unwrap();
    a.execute_as("edit.undo", &json!({}), &agent).unwrap();
    assert_eq!((first_x(&a), doc(&a).slides[0].name.clone()), (120.0, name.clone()));
    a.pointer(ev(PointerKind::Drag, 190.0, 110.0)).unwrap();
    a.pointer(ev(PointerKind::Up, 190.0, 110.0)).unwrap();
    assert_eq!(first_x(&a), 140.0, "the drag went on");
    assert_holds(&a, "after the drag");
    assert_histories_agree(&a, "after the drag");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!((first_x(&a), doc(&a).slides[0].name.clone()), (100.0, name), "the person's undo takes the whole drag");
    assert_histories_agree(&a, "after the person's undo");
}

/// The labels of the person's steps to undo, the next one last.
fn labels(s: &Session) -> Vec<String> {
    s.active().unwrap().history.undo.iter().filter(|e| !e.agent).map(|e| e.label.clone()).collect()
}

/// Regression (issue-undo-of-a-gone-step): an undo that passes over a step whose slide is gone says
/// which step it took back, and the steps below keep their own names.
#[test]
fn an_undo_that_passes_over_a_step_names_the_one_it_took() {
    let mut s = new_session();
    s.execute("slide.rename", &json!({"name": "D", "id": slide_id(&s, 0)})).unwrap();
    s.execute("shape.move", &json!({"ids": [shape_ids(&s)[0]], "dx": 5, "dy": 0})).unwrap();
    s.execute_as("slide.delete", &json!({"ids": [slide_id(&s, 1)]}), &Origin::agent("test")).unwrap();
    let named = labels(&s);
    let [.., table, rename, moved] = named.as_slice() else { panic!("{named:?}") };
    assert!(rename != moved && table != rename, "{named:?}");
    let done = s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(done, json!({"label": rename}), "the move is gone with its slide; the new name is taken back");
    assert_eq!(labels(&s).last(), Some(table));
    let redo: Vec<&str> = s.active().unwrap().history.redo.iter().filter(|e| !e.agent).map(|e| e.label.as_str()).collect();
    assert_eq!(redo, [rename.as_str()], "only what was taken back can be redone");
    assert_histories_agree(&s, "after the undo");
    let done = s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(done, json!({"label": table}));
    assert_histories_agree(&s, "after the second undo");
}

/// A step written in two parts, one of whose slides is gone since: Undo takes back what is left of
/// it, whichever part that is, and not the step below.
#[test]
fn an_undo_of_a_step_partly_gone_leaves_the_step_below() {
    for gone_last in [true, false] {
        let mut s = new_session();
        let name = doc(&s).slides[2].name.clone();
        s.execute("slide.rename", &json!({"name": "D", "id": slide_id(&s, 0)})).unwrap();
        let (first, second) = if gone_last { (2, 1) } else { (1, 2) };
        s.execute("slide.rename", &json!({"name": "E", "id": slide_id(&s, first)})).unwrap();
        // The rest of the step, written into the document as a panel does.
        let st = s.active_mut().unwrap();
        let slide = std::sync::Arc::make_mut(&mut st.doc).slides.get_mut(second).unwrap();
        std::sync::Arc::make_mut(slide).name = "E".into();
        s.version().unwrap();
        assert_eq!(last_steps(&s), 2, "two KDM state steps");
        s.execute_as("slide.delete", &json!({"ids": [slide_id(&s, 1)]}), &Origin::agent("test")).unwrap();
        s.execute("edit.undo", &json!({})).unwrap();
        let names = |s: &Session| doc(s).slides.iter().map(|slide| slide.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&s), ["D".to_owned(), name.clone()], "gone last {gone_last}: the part left is taken back, the step below stays");
        assert_holds(&s, "after the undo");
        assert_histories_agree(&s, "after the undo");
        s.execute("edit.redo", &json!({})).unwrap();
        assert_eq!(names(&s), ["D", "E"], "gone last {gone_last}: and comes back");
        assert_histories_agree(&s, "after the redo");
        s.execute("edit.undo", &json!({})).unwrap();
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(names(&s).last(), Some(&name));
        assert_ne!(names(&s)[0], "D", "the next undo takes the step below");
        assert_histories_agree(&s, "after two more undos");
    }
}

/// An undo with nothing left to change changes nothing, says so, and is not offered again; nor is
/// there anything to redo.
#[test]
fn an_undo_with_nothing_left_to_change_is_over() {
    let mut s = peer(&mut new_session());
    s.execute("slide.rename", &json!({"name": "Renamed", "id": slide_id(&s, 1)})).unwrap();
    s.execute_as("slide.delete", &json!({"ids": [slide_id(&s, 1)]}), &Origin::agent("test")).unwrap();
    let version = s.version().unwrap();
    assert_eq!(s.execute("edit.undo", &json!({})).unwrap(), json!({"label": null}));
    assert_eq!(s.version().unwrap(), version, "nothing changed");
    let history = &s.active().unwrap().history;
    assert_eq!((labels(&s).len(), history.redo.len()), (0, 0), "nothing of the person's to undo or to redo");
    assert_holds(&s, "after the undo");
    assert_histories_agree(&s, "after the undo");
}

/// A newer snapshot of the document taken in ends the KDM state's histories, and the engine's with
/// them: neither Undo nor Redo is offered for a step that could change nothing. The next edit is
/// the first step again.
#[test]
fn a_newer_snapshot_taken_in_ends_both_histories() {
    let mut a = new_session();
    a.execute("slide.rename", &json!({"name": "Mine", "id": slide_id(&a, 0)})).unwrap();
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(a.active().unwrap().history.redo.len(), 1);
    let mut b = peer(&mut a);
    b.execute("slide.rename", &json!({"name": "Theirs", "id": slide_id(&b, 0)})).unwrap();
    a.import_changes(&b.snapshot().unwrap()).unwrap();
    assert_eq!(doc(&a).slides[0].name, "Theirs");
    let history = &a.active().unwrap().history;
    assert_eq!((history.undo.len(), history.redo.len()), (0, 0));
    assert_histories_agree(&a, "after the snapshot");
    a.execute("slide.rename", &json!({"name": "Mine", "id": slide_id(&a, 0)})).unwrap();
    assert_eq!(a.active().unwrap().history.undo.len(), 1);
    assert_histories_agree(&a, "after an edit");
    a.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(doc(&a).slides[0].name, "Theirs");
    assert_holds(&a, "after its undo");
    assert_eq!(a.kdm_resets(), 0);
}

/// After an edit no KDM state can hold is taken back, Undo takes the edit before it: the document
/// keeps its KDM state with its steps. It got a new one, whose Undo changed nothing.
#[test]
fn undo_goes_on_after_an_edit_no_kdm_state_can_hold() {
    let mut s = new_session();
    let name = doc(&s).slides[0].name.clone();
    s.execute("slide.rename", &json!({"name": "Before", "id": slide_id(&s, 0)})).unwrap();
    let mut slide = (*doc(&s).slides[1]).clone();
    let text = slide.shapes.iter_mut().find_map(|shape| shape.text.as_mut().filter(|t| !t.paragraphs.is_empty())).expect("a shape with text");
    text.paragraphs.first_mut().expect("a paragraph").level = 20;
    s.clipboard.slides = vec![slide];
    assert!(s.execute("edit.paste", &json!({"scope": "slides"})).is_err());
    assert_eq!(s.kdm_resets(), 0, "the KDM state the document had");
    assert_histories_agree(&s, "after the refused edit");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(doc(&s).slides[0].name, name, "the edit before it is taken back");
    assert_holds(&s, "after the undo");
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(doc(&s).slides[0].name, "Before");
    assert_histories_agree(&s, "after the redo");
}
