//! What drawing.insert, drawing.transform and drawing.text answer about the object they made or
//! changed when it leaves the slide or its text does not fit (`check`, as slide_check reports it),
//! and that the fix they give clears it.
use kition_slide_engine::Session;
use serde_json::{Value, json};

fn codes(answer: &Value) -> Vec<String> {
    answer["check"].as_array().map(|list| list.iter().map(|d| d["code"].as_str().unwrap().to_owned()).collect()).unwrap_or_default()
}

fn finding<'a>(answer: &'a Value, code: &str) -> &'a Value {
    answer["check"].as_array().and_then(|list| list.iter().find(|d| d["code"] == code)).unwrap_or_else(|| panic!("no {code} in {answer}"))
}

/// Runs a finding's fix as the engine takes it (on the slide being edited).
fn apply_fix(s: &mut Session, found: &Value) -> Value {
    let mut params = found["fix"]["params"].clone();
    params.as_object_mut().unwrap().remove("onSlide");
    s.execute(found["fix"]["command"].as_str().unwrap(), &params).unwrap()
}

#[test]
fn a_small_text_box_with_long_text_is_said_to_overflow_and_reads_back_its_fit() {
    let mut s = Session::with_new();
    let text = json!({ "wrap": true, "paragraphs": [{ "runs": [{ "text": "A long sentence that cannot fit in this small box at all, really, it is far too long", "fontSize": 24 }] }] });
    let answer = s
        .execute("drawing.insert", &json!({ "kind": "textBox", "frame": { "x": 100, "y": 100, "width": 120, "height": 30 }, "text": text }))
        .unwrap();
    assert_eq!(finding(&answer, "slide.text-overflow")["severity"], "warning");
    // What describe reads (no autofit given: none) is what the box does: it keeps its frame.
    let object = s.execute("drawing.describe", &json!({ "ids": [answer["id"]] })).unwrap()["objects"][0].clone();
    assert_eq!((object["text"]["autofit"].clone(), object["frame"]["height"].clone()), (json!({ "kind": "none" }), json!(30.0)));
    // A box that fits its text answers no finding.
    let fits = s
        .execute("drawing.insert", &json!({ "kind": "textBox", "frame": { "x": 100, "y": 300, "width": 600, "height": 60 }, "text": {"paragraphs": [{"runs": [{"text": "Fits"}]}]} }))
        .unwrap();
    assert_eq!(codes(&fits), Vec::<String>::new());
}

#[test]
fn text_past_the_slide_edge_is_a_warning_whose_fix_brings_it_inside() {
    let mut s = Session::with_new();
    let answer = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "textBox", "frame": { "x": 900, "y": 20, "width": 200, "height": 80 }, "text": {"paragraphs": [{"runs": [{"text": "Text off the right edge"}]}]} }),
        )
        .unwrap();
    let found = finding(&answer, "slide.text-off-slide");
    assert_eq!(found["severity"], "warning");
    assert!(found["message"].as_str().unwrap().contains("past the right edge"), "{found}");
    assert_eq!(found["fix"]["params"]["frame"]["x"], json!(760.0), "{found}");
    // The fix names the shape by its tool id, which names its slide too.
    assert_eq!(found["fix"]["params"]["ids"], json!([answer["id"]]), "{found}");
    assert!(found["fix"]["params"].get("onSlide").is_none(), "{found}");
    let fixed = apply_fix(&mut s, found);
    assert_eq!(codes(&fixed), Vec::<String>::new(), "{fixed}");
}

#[test]
fn a_shape_partly_off_the_slide_is_a_note_saying_how_far_and_where() {
    let mut s = Session::with_new();
    let answer = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "shape", "geometry": { "preset": "ellipse" }, "frame": { "x": 850, "y": 400, "width": 300, "height": 300 } }),
        )
        .unwrap();
    let found = finding(&answer, "slide.partly-off-slide");
    assert_eq!(found["severity"], "info");
    assert!(found["message"].as_str().unwrap().contains("190 pt past the right edge and 160 pt past the bottom edge"), "{found}");
    // Moving it back inside answers nothing; moving it out again says so.
    let id = answer["id"].clone();
    let inside = s.execute("drawing.transform", &json!({ "ids": [id], "frame": { "x": 600, "y": 200, "width": 300, "height": 300 } })).unwrap();
    assert_eq!(codes(&inside), Vec::<String>::new(), "{inside}");
    let out = s.execute("drawing.transform", &json!({ "ids": [id], "dx": 100 })).unwrap();
    assert_eq!(codes(&out), ["slide.partly-off-slide"], "{out}");
}

#[test]
fn text_set_into_a_small_box_answers_the_overflow() {
    let mut s = Session::with_new();
    let id = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "shape", "frame": { "x": 100, "y": 100, "width": 120, "height": 40 }, "fill": { "color": { "rgb": "#EEEEEE" } } }),
        )
        .unwrap()["id"]
        .clone();
    let answer = s
        .execute("drawing.text", &json!({ "ids": [id], "text": {"paragraphs": [{"runs": [{"text": "A long sentence that cannot fit in this small card at all, really ".repeat(3)}]}]} }))
        .unwrap();
    assert_eq!(finding(&answer, "slide.text-overflow")["fix"]["command"], "drawing.text", "{answer}");
}

/// Applies the fix of `answer`'s `slide.text-off-slide` finding and says what is then found.
fn after_the_text_fix(s: &mut Session, answer: &Value) -> (Value, Vec<String>) {
    let found = finding(answer, "slide.text-off-slide").clone();
    let fixed = apply_fix(s, &found);
    (found["fix"].clone(), codes(&fixed))
}

/// The fix of text drawn past the slide's edge changes something and brings the text back, also
/// when the box is on the slide and only its text runs out of it (problems-1223): it gave the
/// frame the box already had.
#[test]
fn text_running_out_of_a_box_on_the_slide_is_brought_back_by_the_fix() {
    let mut s = Session::with_new();
    let mut insert = |frame: Value, text: Value| {
        let answer = s.execute("drawing.insert", &json!({ "kind": "textBox", "frame": frame, "text": text })).unwrap();
        let (fix, left) = after_the_text_fix(&mut s, &answer);
        assert!(!left.iter().any(|code| code == "slide.text-off-slide"), "{fix} left {left:?}");
        (fix, left)
    };
    let runs = |text: &str| json!([{ "runs": [{ "text": text, "fontSize": 24 }] }]);
    let long = "A sentence that is a good deal longer than the box it was put into";
    // One line that does not wrap runs past the right edge from a box on the slide.
    let (fix, left) = insert(json!({ "x": 700, "y": 100, "width": 220, "height": 160 }), json!({ "wrap": false, "paragraphs": runs(long) }));
    assert_eq!(fix["params"]["text"], json!({ "wrap": true }), "{fix}");
    assert_eq!(left, Vec::<String>::new());
    // A box near the bottom whose text is taller than it.
    let (fix, left) = insert(json!({ "x": 60, "y": 480, "width": 300, "height": 50 }), json!({ "wrap": true, "paragraphs": runs(long) }));
    assert_eq!(fix["params"]["text"], json!({ "autofit": { "kind": "shrink" } }), "{fix}");
    assert_eq!(left, Vec::<String>::new());
}

/// A box that grows to its text, made elsewhere shorter than its text, is given its text's height
/// and moved up.
#[test]
fn a_box_that_grows_to_its_text_is_moved_up_with_the_height_of_its_text() {
    let mut s = Session::with_new();
    let text = json!({ "wrap": true, "autofit": { "kind": "resize" }, "paragraphs": [{ "runs": [{ "text": "A sentence that is a good deal longer than the box it was put into", "fontSize": 24 }] }] });
    let id = s
        .execute("drawing.insert", &json!({ "kind": "textBox", "frame": { "x": 60, "y": 100, "width": 300, "height": 50 }, "text": text }))
        .unwrap()["id"]
        .clone();
    let answer = s.execute("drawing.transform", &json!({ "ids": [id], "frame": { "x": 60, "y": 500, "width": 300, "height": 30 } })).unwrap();
    let (fix, left) = after_the_text_fix(&mut s, &answer);
    assert!(fix["params"]["frame"]["height"].as_f64().unwrap() > 60.0, "{fix}");
    assert_eq!(left, Vec::<String>::new(), "{fix}");
}

/// The fix keeps a mirrored shape mirrored, and moves a turned one by the box it covers.
#[test]
fn the_fix_keeps_a_shape_mirrored_and_moves_a_turned_one_by_what_it_covers() {
    let mut s = Session::with_new();
    let mirrored = json!({ "x": 900, "y": 100, "width": 200, "height": 80, "flipH": true });
    let answer = s.execute("drawing.insert", &json!({ "kind": "shape", "geometry": { "preset": "rightArrow" }, "frame": mirrored })).unwrap();
    apply_fix(&mut s, finding(&answer, "slide.partly-off-slide"));
    let frame = s.execute("drawing.describe", &json!({ "ids": [answer["id"]] })).unwrap()["objects"][0]["frame"].clone();
    assert_eq!((frame["x"].clone(), frame["flipH"].clone()), (json!(760.0), json!(true)), "{frame}");
    // Turned by 90 degrees, the box on the slide covers more than the slide is high there.
    let turned = json!({ "x": 100, "y": 440, "width": 300, "height": 60, "rotation": 90 });
    let answer = s.execute("drawing.insert", &json!({ "kind": "shape", "frame": turned })).unwrap();
    let fixed = apply_fix(&mut s, finding(&answer, "slide.partly-off-slide"));
    assert_eq!(codes(&fixed), Vec::<String>::new(), "{fixed}");
}
