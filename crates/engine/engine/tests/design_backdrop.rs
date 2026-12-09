//! Design advice measures text contrast against what is drawn behind it: a full-slide picture in
//! the slide's layout (its average colour), not the background colour under that picture; and its
//! messages give the advice only.
use kition_slide_engine::Session;
use kition_slide_model::{Shape, ShapeKind};
use serde_json::{Value, json};

fn dark_png() -> Vec<u8> {
    let image = image::RgbImage::from_pixel(8, 8, image::Rgb([0x24, 0x14, 0x04]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn advice(s: &Session) -> Vec<Value> {
    let st = s.doc().unwrap();
    kition_slide_engine::design::slide_advice(&st.doc, st.selection.slide)
}

fn low_contrast(s: &Session) -> bool {
    advice(s).iter().any(|a| a["code"] == "design.low-contrast")
}

#[test]
fn text_on_a_dark_layout_picture_is_measured_against_the_picture() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
    s.execute("slide.background", &json!({ "color": {"rgb": "#FFFFFF"} })).unwrap();
    let id =
        s.execute("textBox.insert", &json!({ "frame": {"x": 80, "y": 200, "width": 600, "height": 60}, "text": "WorkBuddy" })).unwrap()["id"].clone();
    s.execute("format.color", &json!({ "ids": [id], "color": {"rgb": "#22F4CB"} })).unwrap();
    assert!(low_contrast(&s), "light green on white is too faint: {:?}", advice(&s));
    // The layout draws a dark picture over the whole slide.
    let size = s.doc().unwrap().doc.slide_size;
    s.edit(|doc, sel| {
        let layout = doc.slides[sel.slide].layout;
        let media = doc.add_media("bg.png", "image/png", dark_png());
        let picture = Shape {
            name: "Background picture".into(),
            xfrm: Some(kition_slide_geom::Xfrm::new(0.0, 0.0, size.width, size.height)),
            kind: ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(media) },
            ..Default::default()
        };
        for master in &mut doc.masters {
            let master = std::sync::Arc::make_mut(master);
            if let Some(l) = master.layouts.iter_mut().find(|l| l.id == layout) {
                l.shapes.insert(0, picture.clone());
            }
        }
        Ok(())
    })
    .unwrap();
    assert!(!low_contrast(&s), "light green on the dark picture reads well: {:?}", advice(&s));
}

#[test]
fn advice_states_the_advice_only() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
    s.execute("textBox.insert", &json!({ "frame": {"x": 80, "y": 60, "width": 700, "height": 80}, "text": "Quarterly review" })).unwrap();
    let id = s.doc().unwrap().selection.shapes.first().copied();
    if let Some(id) = id {
        s.execute("format.fontSize", &json!({ "ids": [id.0], "fontSize": 40 })).unwrap();
    }
    for a in advice(&s) {
        let message = a["message"].as_str().unwrap().to_ascii_lowercase();
        assert!(!message.contains("judge"), "{message}");
    }
    assert!(advice(&s).iter().any(|a| a["code"] == "design.thin-type"), "{:?}", advice(&s));
}
