//! The page has most of the kit's fonts as files (Kition platform E9c): a deck asks for the files its
//! text needs and no others, before anything is measured with them, since a text box that fits its
//! text keeps its height in the deck (regressions/issue-package-fonts). A test binary of its own, in
//! one test: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_slide_fonts::package;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const DROID: &str = "DroidSansFallbackFull.ttf";
const NANUM: &str = "NanumGothic-Regular.ttf";
const BIZ: &str = "BIZUDPGothic-Regular.ttf";
const CARLITO: &str = "Carlito-Regular.ttf";
const CARLITO_BOLD: &str = "Carlito-Bold.ttf";

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for SlideDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    SlideDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

/// "Plan of the quarter", and enough of it to take more than one line in a narrow box.
const CHINESE: &str = "\u{5b63}\u{5ea6}\u{8ba1}\u{5212} Q3 \u{5b63}\u{5ea6}\u{8ba1}\u{5212}\u{5b63}\u{5ea6}\u{8ba1}\u{5212}";
const KOREAN: &str = "\u{c548}\u{b155}\u{d558}\u{c138}\u{c694}";

fn read(file: &str) -> Option<Vec<u8>> {
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-fonts/fonts");
    ["droid-sans-fallback", "nanum-gothic", "carlito", "caladea", "arimo", "tinos", "cousine", "biz-udpgothic"]
        .iter()
        .find_map(|folder| std::fs::read(fonts.join(folder).join(file)).ok())
}

fn give(file: &str) {
    assert!(give_font(file, read(file).unwrap()), "{file}");
}

fn families(doc: &SlideDocument, command: &str, params: &Value) -> Vec<String> {
    doc.command_fonts(command, params).into_iter().map(|font| font.font_family).collect()
}

/// Runs a command as the page's worker does: the fonts it needs are read before it runs, then those
/// the deck asks for. Answers the files read before and after.
fn run(doc: &mut SlideDocument, command: &str, params: &Value) -> (Vec<String>, Vec<String>) {
    let before = if families(doc, command, params).is_empty() { Vec::new() } else { doc.fonts_wanted() };
    before.iter().for_each(|file| give(file));
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command}: {error}"));
    let after = doc.fonts_wanted();
    after.iter().for_each(|file| give(file));
    (before, after)
}

/// What the deck stores of its slides, their boxes among it, and the slides as drawn.
fn stored_and_drawn(doc: &SlideDocument) -> (Value, Vec<Vec<u8>>) {
    let slides = doc.inspect().unwrap()["slides"].clone();
    let count = slides.as_array().unwrap().len();
    (slides, (0..count).map(|index| doc.render_slide_clean(index, 480, 270, None).unwrap()).collect())
}

fn text_box(text: &str, y: u32) -> Value {
    json!({ "text": text, "frame": { "x": 20, "y": y, "width": 120, "height": 30 } })
}

/// Two slides: text boxes that fit their text, then a table and a chart.
fn write() -> (SlideDocument, Vec<(Vec<String>, Vec<String>)>) {
    let mut doc = SlideDocument::create("Fonts.kslide", 960, 540).unwrap();
    let blank = ("slide.new", json!({ "layout": "blank" }));
    let steps = [
        blank.clone(),
        ("textBox.insert", text_box("Quarterly report: \u{201C}fine\u{201D}", 20)),
        ("textBox.insert", text_box(CHINESE, 120)),
        ("textBox.insert", text_box("Quarterly report, set in another face", 220)),
        ("format.fontName", json!({ "fontFamily": "Calibri" })),
        ("format.bold", json!({ "on": true })),
        blank,
        ("chart.insert", json!({ "kind": "column", "title": KOREAN })),
    ];
    let read = steps.iter().map(|(command, params)| run(&mut doc, command, params)).collect();
    (doc, read)
}

#[test]
fn a_deck_asks_for_the_fonts_its_text_needs_before_it_measures_it() {
    if [DROID, NANUM, CARLITO].iter().any(|file| read(file).is_none()) || kition_slide_fonts::KITION_FONTS.is_empty() {
        eprintln!("skipped: no kition-fonts checkout beside the repository, or built without it");
        return;
    }

    // What an engine with every font from the start makes.
    package::as_in_a_page();
    [DROID, NANUM, CARLITO, CARLITO_BOLD].into_iter().for_each(give);
    let (every, asked) = write();
    assert!(asked.iter().all(|(before, after)| before.is_empty() && after.is_empty()), "{asked:?}");
    let every_font = stored_and_drawn(&every);
    let file = every.save(None).unwrap();

    // A page reads each file with the command that first needs it: before it runs when it measures
    // the text, after it when the text is only drawn.
    package::as_in_a_page();
    let (doc, asked) = write();
    let none = Vec::<String>::new();
    let one = |file: &str| vec![file.to_owned()];
    assert_eq!(asked[1], (none.clone(), none.clone()), "Latin text in the deck's own font");
    assert_eq!(asked[2], (one(DROID), none.clone()), "Chinese");
    assert_eq!(asked[4], (one(CARLITO), none.clone()), "the stand-in of Calibri");
    assert_eq!(asked[5], (one(CARLITO_BOLD), none.clone()), "its bold");
    assert_eq!(asked[7], (none.clone(), one(NANUM)), "a chart's title is drawn, never measured into the deck");
    assert_eq!(stored_and_drawn(&doc), every_font);

    // The file asks for all of them once it is open, before it is drawn, and stores the same boxes.
    package::as_in_a_page();
    let mut opened = SlideDocument::open("Fonts.kslide", &file).unwrap();
    let files = opened.fonts_wanted();
    assert_eq!(files, [DROID, CARLITO_BOLD, NANUM]);
    let stamps = opened.slide_stamps();
    let without = stored_and_drawn(&opened);
    assert_eq!(without.0, every_font.0, "the boxes are the file's");
    assert!(without.1 != every_font.1, "text whose font is on its way is not drawn");
    files.iter().for_each(|file| give(file));
    opened.resources_came();
    assert_eq!(stored_and_drawn(&opened), every_font);
    assert_eq!(opened.fonts_wanted(), none);
    assert!(opened.slide_stamps() != stamps, "the thumbnails are drawn again");

    // A file that could not be read is not asked for again: the next font that has its text is.
    package::as_in_a_page();
    let opened = SlideDocument::open("Fonts.kslide", &file).unwrap();
    assert_eq!(opened.fonts_wanted().len(), 3);
    for file in [DROID, CARLITO_BOLD, NANUM] {
        assert!(!give_font(file, Vec::new()), "{file}");
    }
    assert_eq!(opened.fonts_wanted(), [CARLITO, BIZ], "the family's other style, and the next font with Chinese characters");
    assert_eq!(opened.fonts_wanted(), [CARLITO, BIZ], "asked again until they came");
    drop(opened);

    // Commands that leave the text alone, only read, or only write a family's name wait for nothing;
    // one that cannot run by itself is asked about by what it says.
    package::as_in_a_page();
    let mut doc = SlideDocument::create("Fonts.kslide", 960, 540).unwrap();
    let id = doc.execute("textBox.insert", text_box("Report", 20)).unwrap()["id"].clone();
    let cases = [
        ("arrange.nudge", json!({ "dx": 3, "dy": 0 }), vec![]),
        ("slide.inspect", json!({}), vec![]),
        ("text.set", json!({ "id": id, "text": "caf\u{e9} \u{2014} \u{201C}x\u{201D}" }), vec![]),
        ("text.set", json!({ "id": id, "text": KOREAN }), vec!["NanumGothic"]),
        ("text.set", json!({ "id": 99999, "text": KOREAN }), vec!["NanumGothic"]),
        (
            "model.batch",
            json!({ "ops": [{ "op": "set", "props": { "text": CHINESE, "fontFamily": "Calibri", "bold": true } }] }),
            vec!["Droid Sans Fallback", "Carlito"],
        ),
    ];
    for (command, params, needed) in cases {
        package::forget_wanted();
        assert_eq!(families(&doc, command, &params), needed, "{command} {params}");
    }

    // The families a command brings in that the host can lend are asked for before it runs too, with
    // the face that stands in for one: the text is measured in it, should the host not have the family.
    let lendable = |family: &str| kition_kit::fonts::FontFamilyEntry { font_family: family.into(), local_name: None };
    SlideDocument::set_font_families(&[lendable("Kition Lent")]);
    assert_eq!(families(&doc, "theme.fonts", &json!({ "major": "Kition Lent", "minor": "Inter" })), ["Kition Lent", "Arimo"]);
    assert!(families(&doc, "slide.new", &json!({ "layout": "blank" })).is_empty());
}
