//! `file.render` with `click` draws a slide as the slide show shows it after that many clicks of
//! its animations, and answers how many clicks the slide has.
use kition_slide_engine::Session;
use serde_json::{Value, json};

fn render(s: &mut Session, params: Value) -> Value {
    s.execute("file.render", &params).unwrap()
}

#[test]
fn a_render_after_a_click_shows_what_that_click_brought_in() {
    let mut s = Session::with_new();
    let shape = json!({ "kind": "shape", "frame": { "x": 100, "y": 100, "width": 200, "height": 100 }, "geometry": { "preset": "rect" }, "fill": { "color": { "rgb": "#DC1414" } } });
    let first = s.execute("drawing.insert", &shape).unwrap()["id"].clone();
    s.execute("animation.add", &json!({ "ids": [first], "effect": "appear", "start": "onClick" })).unwrap();
    let built = render(&mut s, json!({ "scale": 0.25 }));
    assert_eq!(built["clicks"], 1);
    let before = render(&mut s, json!({ "scale": 0.25, "click": 0 }));
    let after = render(&mut s, json!({ "scale": 0.25, "click": 1 }));
    assert_ne!(before["png"], built["png"], "before its click the shape is not drawn");
    assert_eq!(after["png"], built["png"], "after it the slide is drawn built");
    let error = s.execute("file.render", &json!({ "click": 2 })).unwrap_err().to_string();
    assert!(error.contains("slide 1 has 1 click of animations") && error.contains("0 (as it comes up) to 1"), "{error}");
    // A slide without animations has no clicks, and click 0 is the slide as it is.
    s.execute("animation.remove", &json!({ "ids": [first] })).unwrap();
    let plain = render(&mut s, json!({ "scale": 0.25, "click": 0 }));
    assert_eq!(plain["clicks"], 0);
    assert_eq!(plain["png"], built["png"]);
}
