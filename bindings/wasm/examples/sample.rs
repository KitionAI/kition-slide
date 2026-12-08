//! Makes the editor's sample presentation (`web/public/sample/Sample.kslide`) natively, with no
//! WebAssembly build. It mirrors `web/scripts/sample.mjs` step for step and does nothing the script
//! does not: a title slide and a process slide. Change the two together.
//!
//! `cargo run -p kition-slide-kit --example sample -- web/public/sample/Sample.kslide`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("usage: sample <path of the .kslide to write>")?;
    let mut doc = SlideDocument::create("Sample.kslide", 960, 540)?;
    let mut run = |command: &str, params: Value| doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    let title = run("slide.inspect", json!({ "index": 0 }))["shapes"].clone();
    run("text.edit", json!({ "id": title[0]["id"] }));
    run("text.insert", json!({ "text": "Northern Lights" }));
    run("text.exit", json!({}));
    run("slide.new", json!({ "layout": "titleOnly" }));
    let shapes = [
        ("rect", "Solar wind", "#F26B1D"),
        ("rect", "Magnetosphere", "#2E6FD8"),
        ("rect", "Particles collide", "#8A56D8"),
        ("star5", "Light!", "#2E9E6B"),
    ];
    for (index, (preset, text, color)) in shapes.into_iter().enumerate() {
        run("shape.insert", json!({ "preset": preset, "frame": {"x": 60 + index * 220, "y": 220, "width": 190, "height": 120}, "text": text }));
        run("shape.fill", json!({ "color": { "rgb": color } }));
    }
    run("slide.go", json!({ "index": 0 }));
    std::fs::write(&out, doc.save(None)?)?;
    println!("wrote {out}");
    Ok(())
}
