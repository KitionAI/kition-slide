#![allow(clippy::unwrap_used)]

use kition_kit::KitDocument;
use kition_kit::diagnostics::Severity;
use kition_slide_kit::SlideDocument;
use serde_json::json;

#[test]
fn handmade_body_use_measures_the_comparison_between_heading_and_footer() {
    let mut doc = SlideDocument::create("Comparison.kslide", 960, 540).unwrap();
    // Each slide has the same furniture. Only the body frames change.
    for (body_count, body_height) in [(2, 160), (2, 240), (1, 120), (0, 0)] {
        doc.execute("slide.new", json!({"layout":"blank"})).unwrap();
        for [x, y, width, height] in [[0, 0, 960, 540], [40, 480, 880, 2], [1100, 360, 200, 100]] {
            doc.execute("shape.insert", json!({"preset":"rect", "frame":{"x":x, "y":y, "width":width, "height":height}})).unwrap();
        }
        for (y, height, text) in [(40, 40, "Two approaches"), (490, 30, "Review | 02")] {
            doc.execute(
                "drawing.insert",
                json!({"kind":"textBox", "frame":{"x":40,"y":y,"width":880,"height":height},
                "text": {"paragraphs":[{"runs":[{"text":text}]}]}}),
            )
            .unwrap();
        }
        for x in [40, 500].into_iter().take(body_count) {
            doc.execute("shape.insert", json!({"preset":"rect", "frame":{"x": x, "y": 120, "width": 420, "height": body_height}})).unwrap();
        }
    }
    let findings: Vec<_> = doc.check().into_iter().filter(|d| d.code == "slide.body-underuse").collect();
    assert_eq!(findings.len(), 1, "only the short comparison should report body underuse");
    let d = &findings[0];
    let second = doc.execute("file.inspect", serde_json::json!({})).unwrap()["slides"][1]["id"].as_str().map(str::to_owned);
    assert_eq!(d.target.part, second);
    assert!(d.target.path.is_none());
    assert_eq!(d.severity, Severity::Info);
    assert!(d.message.contains("40%") && d.message.contains("60%"), "{}", d.message);
}
