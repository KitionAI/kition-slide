//! Text drawn with a font of the page's system until the kit's came (engine contract E9c). A test binary of
//! its own, in one test: fonts are the process's.

use kition_fontbook::interim::EM;
use kition_slide_fonts::package::{add, add_interim_glyphs, fonts_from_package, interim_text, wanted};
use kition_slide_fonts::{FontDb, ShapeParams, ShapedGlyph, shape_range};
use kurbo::Shape;

const INTER: &str = "inter/Inter-Variable.ttf";
const DROID: &str = "droid-sans-fallback/DroidSansFallbackFull.ttf";

/// Each character as the page draws it: a box half an em high, half an em wide.
fn drawn(characters: &str) -> Vec<i32> {
    let half = EM / 2;
    characters.chars().flat_map(|c| [i32::try_from(u32::from(c)).unwrap(), half, 1, 4, 0, 0, 0, half, half, half, half, 0]).collect()
}

fn asked() -> Vec<(&'static str, u16, String)> {
    interim_text().into_iter().map(|text| (text.file, text.weight, text.characters)).collect()
}

fn shape(family: &str, style: &str, text: &str) -> Vec<ShapedGlyph> {
    let face = FontDb::global().face(family, style);
    shape_range(&face, text, 0..text.len(), &ShapeParams::default(), |c| c)
}

#[test]
fn a_text_is_drawn_before_its_font_came() {
    fonts_from_package();
    let db = FontDb::global();
    let (inter, bold, droid) = (db.face("Inter", "Regular"), db.face("Inter", "Bold"), db.face("Droid Sans Fallback", "Regular"));
    let guess = shape("Inter", "Regular", "Hi");
    assert!(guess.iter().all(|glyph| db.outline(&inter, glyph.gid).elements().is_empty()));
    shape("Inter", "Bold", "H");
    shape("Droid Sans Fallback", "Regular", "\u{4e2d}");
    let mut texts = asked();
    texts.sort_unstable();
    assert_eq!(texts, [(DROID, 400, "\u{4e2d}".to_owned()), (INTER, 400, "Hi".to_owned()), (INTER, 700, "H".to_owned())]);

    assert!(
        add_interim_glyphs(INTER, 400, &drawn("Hi"))
            && add_interim_glyphs(INTER, 700, &drawn("H"))
            && add_interim_glyphs(DROID, 400, &drawn("\u{4e2d}"))
    );
    assert_eq!(asked(), []);
    let mut files = wanted();
    files.sort_unstable();
    assert_eq!(files, [DROID, INTER], "the files are wanted as before");

    // As wide as the font to come has them, and drawn: half an em high, y down.
    let text = shape("Inter", "Regular", "Hi");
    assert_ne!(text, guess);
    let advance = f64::from(text[0].x_advance);
    assert_eq!(advance, inter.advance(inter.glyph_for('H')));
    let bounds = db.outline(&inter, text[0].gid).bounding_box();
    assert_eq!((bounds.y0, bounds.y1, bounds.x1), (-inter.upem / 2.0, 0.0, advance));
    let heavy = shape("Inter", "Bold", "H");
    assert!(f64::from(heavy[0].x_advance) > advance, "bold is as wide as it will be");
    assert!(!db.outline(&bold, heavy[0].gid).elements().is_empty());
    let chinese = shape("Droid Sans Fallback", "Regular", "\u{4e2d}");
    assert_eq!(f64::from(chinese[0].x_advance), droid.upem, "Chinese fills its square");
    let bounds = db.outline(&droid, chinese[0].gid).bounding_box();
    assert_eq!((bounds.y0, bounds.y1), (-droid.upem / 2.0, 0.0), "in the font's own units");

    // What was not drawn holds its room, and is asked for.
    let more = shape("Inter", "Regular", "Ho");
    assert!(more[1].x_advance > 0 && db.outline(&inter, more[1].gid).elements().is_empty());
    assert_eq!(asked(), [(INTER, 400, "o".to_owned())]);

    // The font itself takes its place, and nothing moves.
    let checkout = std::env::var_os("KITION_RESOURCES_DIR")
        .map_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../kition-resources").into(), std::path::PathBuf::from);
    let Ok(file) = std::fs::read(checkout.join("fonts").join(INTER)) else {
        eprintln!("skipped the rest: no kition-resources checkout (set KITION_RESOURCES_DIR)");
        return;
    };
    let boxes = db.outline(&inter, text[0].gid);
    assert!(add(INTER, file) > 0);
    let real = shape("Inter", "Regular", "Hi");
    assert_eq!(real.iter().map(|glyph| glyph.x_advance).collect::<Vec<_>>(), text.iter().map(|glyph| glyph.x_advance).collect::<Vec<_>>());
    assert_ne!(db.outline(&db.face("Inter", "Regular"), real[0].gid), boxes, "drawn with the font itself");
    assert!(!add_interim_glyphs(INTER, 400, &drawn("x")), "too late");
}
