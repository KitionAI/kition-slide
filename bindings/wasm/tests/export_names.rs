use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::json;

#[test]
fn numbered_pictures_use_the_document_stem() -> Result<(), String> {
    for (name, stem) in [(".kslide", "Slides"), (".draft.kslide", ".draft"), ("Deck.v2.pptx", "Deck.v2")] {
        let mut fresh = SlideDocument::create(name, 960, 540)?;
        fresh.execute("slide.new", json!({}))?;
        let bytes = fresh.save(Some(name))?;
        let opened = SlideDocument::open(name, &bytes)?;
        let reopened = SlideDocument::open_with_kdm_state(name, &bytes, &fresh.snapshot()?, &fresh.blobs()?)?;
        for mut doc in [fresh, opened, reopened] {
            let result = doc.execute("file.export", json!({"format": "png", "pages": "1-2", "scale": 0.05}))?;
            assert_eq!(result["outputs"][0]["suggestedName"], format!("{stem} 1.png"), "{name}");
            assert_eq!(result["outputs"][1]["suggestedName"], format!("{stem} 2.png"), "{name}");
        }
    }
    Ok(())
}
