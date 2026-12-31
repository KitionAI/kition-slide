use super::*;
use kition_kit::testing::check_contract;
use kition_kit::tools::PointerButton;

#[test]
fn master_view_draws_and_edits_the_layout_instead_of_the_current_slide() {
    let mut doc = SlideDocument::create("Master.pptx", 960, 540).unwrap();
    doc.set_single(true);
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 80, "height": 80} })).unwrap();
    doc.execute("shape.fill", json!({ "color": {"rgb": "#0000ff"} })).unwrap();
    let before = pixel(&doc, 180.0, 180.0);
    doc.execute("view.slideMaster", json!({})).unwrap();
    assert_eq!(doc.inspect().unwrap()["target"]["kind"], "layout");
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 80, "height": 80} })).unwrap();
    doc.execute("shape.fill", json!({ "color": {"rgb": "#ff0000"} })).unwrap();
    let master_pixel = pixel(&doc, 180.0, 180.0);
    assert!(master_pixel[0] > 200 && master_pixel[1] < 50, "the master's rectangle is visible");
    assert_eq!(doc.inspect().unwrap()["selectedKinds"][0], "shape");
    assert!(!doc.inspect().unwrap()["masters"].as_array().unwrap().is_empty());
    doc.execute("view.closeMaster", json!({})).unwrap();
    assert_eq!(doc.inspect().unwrap()["target"]["kind"], "slides");
    assert_eq!(pixel(&doc, 180.0, 180.0), before);
    doc.execute("view.slideMaster", json!({ "master": 0, "layout": null })).unwrap();
    assert_eq!(doc.inspect().unwrap()["target"]["kind"], "master");
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 80, "height": 80} })).unwrap();
    doc.execute("shape.fill", json!({ "color": {"rgb": "#00ff00"} })).unwrap();
    let master_pixel = pixel(&doc, 180.0, 180.0);
    assert!(master_pixel[1] > 200 && master_pixel[0] < 50);
}

#[test]
fn theme_previews_never_change_the_open_document_or_its_history() {
    let doc = SlideDocument::create("Themes.pptx", 960, 540).unwrap();
    let before = doc.save(Some("Themes.pptx")).unwrap();
    let info = doc.inspect().unwrap();
    let theme = kition_slide_model::theme::builtin_themes().first().unwrap().name.clone();
    assert_eq!(doc.render_theme(&theme, 0, 160).unwrap().len(), 160 * 90 * 4);
    assert_eq!(doc.save(Some("Themes.pptx")).unwrap(), before);
    assert_eq!(doc.inspect().unwrap(), info);
    assert!(doc.render_theme("missing-theme", 0, 160).is_err());
    assert!(doc.media_data(99999).is_err());
}

#[test]
fn a_new_slide_is_pictured_as_slide_new_adds_it() {
    let mut doc = SlideDocument::create("Layouts.pptx", 960, 540).unwrap();
    doc.execute("theme.set", json!({ "name": "Nocturne" })).unwrap();
    doc.execute("slide.headerFooter", json!({ "footer": true, "footerText": "Kition", "slideNumber": true, "all": true })).unwrap();
    let before = doc.save(Some("Layouts.pptx")).unwrap();
    let info = doc.inspect().unwrap();
    let layouts = doc.execute("file.inspect", json!({})).unwrap()["layouts"].as_array().unwrap().clone();
    assert_eq!(layouts.len(), 11);
    let mut pictures = Vec::new();
    for layout in &layouts {
        let layout = layout["id"].as_str().unwrap();
        let picture = doc.render_new_slide(layout, 160).unwrap();
        assert_eq!(picture.len(), 160 * 90 * 4, "{layout}");
        assert!(picture[0] < 80 && picture[1] < 80 && picture[2] < 80, "{layout}: on the theme's dark background");
        assert!(!pictures.contains(&picture), "{layout}: a picture of its own");
        pictures.push(picture);
    }
    assert_eq!(doc.save(Some("Layouts.pptx")).unwrap(), before);
    assert_eq!(doc.inspect().unwrap(), info);
    assert!(doc.render_new_slide("Title Slide", 160).is_err(), "a name is not a layout");
    // Each is the slide the command then adds.
    for (layout, picture) in layouts.iter().zip(&pictures) {
        doc.execute("slide.new", json!({ "layout": layout["id"] })).unwrap();
        let index = doc.current_slide();
        let opts = RenderOpts { scale: 160.0 / 960.0, edit: true, size: Some((160, 90)), ..RenderOpts::default() };
        let added = kition_slide_render::render_slide(doc.pres().unwrap(), index, &opts).to_straight();
        assert_eq!(&added, picture, "{layout}");
        doc.execute("edit.undo", json!({})).unwrap();
    }
}

#[test]
fn the_native_pen_variants_keep_their_color_and_tool_identity() {
    let mut doc = SlideDocument::create("Pens.pptx", 960, 540).unwrap();
    for id in ["redPen", "bluePen", "pencil"] {
        doc.select_tool(id, 1.0).unwrap();
        assert_eq!(doc.tool(), id);
        assert!(doc.tools().iter().any(|tool| tool.id == id));
    }
}

/// Two slides: a title slide and a blank slide with a red rectangle.
fn fixture() -> Vec<u8> {
    let mut doc = SlideDocument::create("Slide.kslide", 0, 0).unwrap();
    doc.execute("slide.new", json!({})).unwrap();
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 380, "y": 170, "width": 200, "height": 200} })).unwrap();
    doc.save(Some("Slide.kslide")).unwrap()
}

#[test]
fn the_summary_is_the_decks_slide_size_not_the_canvas() {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    assert_eq!((doc.width(), doc.height()), (1040, 620), "the canvas adds the margins");
    assert_eq!(doc.summary(), "1 slide, 960 × 540 pt");
    doc.execute("slide.new", json!({})).unwrap();
    assert_eq!(doc.summary(), "2 slides, 960 × 540 pt");
}

#[test]
fn a_missing_font_without_a_metric_twin_is_a_warning() {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    doc.execute("theme.fonts", json!({"major": "No Such Family 123", "minor": "No Such Family 123"})).unwrap();
    let found = doc.check();
    let font = found.iter().find(|d| d.code == "slide.font-substituted").expect("the missing font is said");
    assert_eq!(font.severity, kition_kit::diagnostics::Severity::Warning, "{:?}", font.message);
    assert!(font.message.contains("use an installed family"), "{}", font.message);
}

/// Hack Regular named "Qzxk" (its `name` strings patched in place): a family no machine has.
fn unknown_family_font() -> Vec<u8> {
    let mut font = kition_slide_fonts::HACK_REGULAR.to_vec();
    let be32 = |b: &[u8], at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
    let record = (0..usize::from(u16::from_be_bytes([font[4], font[5]]))).map(|i| 12 + 16 * i).find(|r| &font[*r..*r + 4] == b"name").unwrap();
    let (start, length) = (be32(&font, record + 8), be32(&font, record + 12));
    let (from, to) = (
        "Hack".encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>(),
        "Qzxk".encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>(),
    );
    let mut at = start;
    while at + from.len() <= start + length {
        if font[at..at + from.len()] == from[..] {
            font[at..at + from.len()].copy_from_slice(&to);
        }
        at += 1;
    }
    font
}

#[test]
fn an_embedded_font_is_drawn_and_not_reported_substituted() {
    let substituted = |doc: &SlideDocument| doc.check().iter().any(|d| d.code == "slide.font-substituted" && d.message.contains("\"Qzxk\""));
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    doc.execute("theme.fonts", json!({"major": "Qzxk", "minor": "Qzxk"})).unwrap();
    assert!(substituted(&doc), "a family the deck lacks is reported");
    let data = kition_slide_engine::cmd::base64_encode(&unknown_family_font());
    let answer = doc.execute("font.embed", json!({ "name": "Qzxk.ttf", "data": data })).unwrap();
    assert_eq!(answer, json!({ "families": ["Qzxk"] }));
    assert!(!substituted(&doc), "the embedded family is drawn with its own face");
    let face = kition_slide_fonts::FontDb::global().face("Qzxk", "Regular");
    assert_eq!(face.data(), unknown_family_font().as_slice());
}

#[test]
fn keeps_the_kit_contract() {
    check_contract::<SlideDocument>(&fixture(), "Slide.kslide", |doc| {
        doc.execute("textBox.insert", json!({ "frame": {"x": 100, "y": 100, "width": 300, "height": 80}, "text": "Hello" })).map(|_| ())
    })
    .unwrap();
}

fn event(action: PointerAction, x: f64, y: f64) -> ToolPointer {
    ToolPointer { action, x, y, mods: ToolMods::default(), pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 }
}

fn drag(doc: &mut SlideDocument, from: (f64, f64), to: (f64, f64)) -> ToolResponse {
    doc.pointer(&event(PointerAction::Down, from.0, from.1)).unwrap();
    for step in 1..=4 {
        let t = f64::from(step) / 4.0;
        doc.pointer(&event(PointerAction::Drag, from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)).unwrap();
    }
    doc.pointer(&event(PointerAction::Up, to.0, to.1)).unwrap()
}

fn click(doc: &mut SlideDocument, x: f64, y: f64) -> ToolResponse {
    doc.pointer(&event(PointerAction::Down, x, y)).unwrap();
    doc.pointer(&event(PointerAction::Up, x, y)).unwrap()
}

fn pixel(doc: &SlideDocument, x: f64, y: f64) -> [u8; 4] {
    let rgba = doc.render(x, y, 1.0, 1, 1).unwrap();
    [rgba[0], rgba[1], rgba[2], rgba[3]]
}

#[test]
fn stacks_the_slides_and_draws_them_in_place() {
    let doc = SlideDocument::open("Slide.kslide", &fixture()).unwrap();
    assert_eq!((doc.width(), doc.height()), (1040, 40 + 540 + 40 + 540 + 40));
    // The second slide's red square, and the gap between the slides.
    let square = pixel(&doc, 40.0 + 480.0, 620.0 + 270.0);
    let paper = pixel(&doc, 40.0 + 20.0, 620.0 + 20.0);
    assert_eq!((square[3], paper[3]), (255, 255), "slides are opaque");
    assert_ne!(square, paper, "the square is drawn on the second slide");
    assert_eq!(pixel(&doc, 500.0, 600.0), PASTEBOARD, "the gap is the pasteboard");
    // Zoomed in, the same place is drawn at that scale, not enlarged.
    let sharp = doc.render(519.0, 889.0, 4.0, 8, 8).unwrap();
    assert_eq!(sharp.len(), 8 * 8 * 4);
}

#[test]
fn a_click_on_another_slide_makes_it_current_and_selects_there() {
    let mut doc = SlideDocument::open("Slide.kslide", &fixture()).unwrap();
    assert_eq!(doc.inspect().unwrap()["slide"], 0);
    let response = click(&mut doc, 40.0 + 480.0, 620.0 + 270.0);
    assert_eq!(doc.inspect().unwrap()["slide"], 1);
    assert_eq!(doc.inspect().unwrap()["selection"], 1);
    assert!(response.busy, "editing keys go to the engine while a shape is selected");
    assert!(response.overlays.iter().any(|overlay| matches!(overlay, ToolOverlay::Anchor { .. })), "the selection shows its handles");
    // Delete removes it; undo brings it back.
    doc.key("Delete", ToolMods::default(), 1.0).unwrap();
    assert_eq!(doc.inspect().unwrap()["selection"], 0);
    assert!(doc.dirty());
    doc.execute("edit.undo", json!({})).unwrap();
    assert!(!doc.dirty());
}

#[test]
fn draws_a_shape_then_returns_to_select_and_types_into_it() {
    let mut doc = SlideDocument::open("Slide.kslide", &fixture()).unwrap();
    doc.select_tool("ellipse", 1.0).unwrap();
    assert_eq!(doc.tool(), "ellipse");
    let drawn = drag(&mut doc, (100.0, 100.0), (300.0, 250.0));
    assert_eq!(doc.tool(), "select");
    assert!(drawn.requests.iter().any(|request| matches!(request, ToolRequest::SwitchTool { id } if id == "select")));
    assert_eq!(doc.inspect().unwrap()["selection"], 1);
    assert!(drawn.wants_text, "typing goes to the one selected shape");
    // Typing on a selected shape gives it that text.
    let typed = KitTools::text(&mut doc, "Hi", 1.0).unwrap();
    assert!(typed.wants_text);
    assert!(typed.overlays.iter().any(|overlay| matches!(overlay, ToolOverlay::Line { .. })), "the caret");
    doc.key("Escape", ToolMods::default(), 1.0).unwrap();
    assert_eq!(doc.inspect().unwrap()["editingText"], false);
    // .pptx round trip.
    let pptx = doc.save(Some("Slide.pptx")).unwrap();
    assert_eq!(&pptx[..2], b"PK");
    let reopened = SlideDocument::open("Slide.pptx", &pptx).unwrap();
    assert_eq!(reopened.inspect().unwrap()["slides"].as_array().map(Vec::len), Some(2));
}

#[test]
fn creates_a_document_with_one_slide() {
    let doc = SlideDocument::create("New.kslide", 0, 0).unwrap();
    assert!(!doc.dirty());
    assert_eq!(doc.inspect().unwrap()["slides"].as_array().map(Vec::len), Some(1));
    assert!(doc.disabled_commands().contains(&"edit.undo".to_owned()));
    assert!(doc.tools().iter().any(|tool| tool.id == "textBox"));
}

#[test]
fn the_single_slide_view_shows_the_current_slide_and_thumbnails_render() {
    let mut doc = SlideDocument::open("Slide.kslide", &fixture()).unwrap();
    let stacked = doc.height();
    doc.set_single(true);
    assert_eq!(doc.height(), 40 + 540 + 40, "one slide");
    assert!(stacked > doc.height());
    let first = doc.render(40.0 + 480.0, 40.0 + 270.0, 1.0, 1, 1).unwrap();
    // The second slide (the red square) becomes the canvas when it is current.
    doc.execute("slide.go", json!({ "index": 1 })).unwrap();
    let second = doc.render(40.0 + 480.0, 40.0 + 270.0, 1.0, 1, 1).unwrap();
    assert_ne!(first, second);
    assert_eq!(doc.inspect().unwrap()["slides"][0]["area"], Value::Null);
    assert!(doc.inspect().unwrap()["slides"][1]["area"].is_object());
    // A click lands on the current slide.
    click(&mut doc, 40.0 + 480.0, 40.0 + 270.0);
    assert_eq!(doc.inspect().unwrap()["selection"], 1);
    doc.set_backdrop("#f6f5f4").unwrap();
    assert_eq!(doc.render(5.0, 5.0, 1.0, 1, 1).unwrap(), [0xf6, 0xf5, 0xf4, 255], "the editor's canvas color");
    assert!(doc.set_backdrop("purple").is_err());
    let thumbnail = doc.render_slide(1, 192).unwrap();
    assert_eq!(thumbnail.len(), 192 * 108 * 4);
    assert!(doc.render_slide(5, 192).is_err());
    // The clean render for measurement: the requested size exactly, straight RGBA, no editor
    // marks (an empty placeholder's prompt and outline are absent, so blank slides are white).
    let clean = doc.render_slide_clean(1, 200, 100, None).unwrap();
    assert_eq!(clean.len(), 200 * 100 * 4);
    let centre = &clean[(50 * 200 + 100) * 4..][..4];
    assert!(centre[3] == 255 && centre[..3] != [255, 255, 255], "the square: {centre:?}");
    assert!(doc.render_slide_clean(5, 200, 100, None).is_err());
}

#[test]
fn takes_a_font_for_text_its_own_faces_do_not_cover() {
    assert_eq!(add_font(b"not a font"), 0);
    // Hack Regular: a file of crates/support/fonts (assets/fonts, docs/attribution.md) that it never
    // loads as a bundled face, unlike kition-resources' families, so this is deterministically new
    // regardless of what KITION_RESOURCES_DIR points at.
    let bytes = kition_slide_fonts::HACK_REGULAR;
    assert!(add_font(bytes) > 0);
    // A face it already has is not added twice.
    assert_eq!(add_font(bytes), 0);
}

#[test]
fn the_catalog_flags_as_mutating_exactly_what_changes_the_slide_file() {
    let doc = SlideDocument::create("Flags.kslide", 0, 0).unwrap();
    let mutates = |id: &str| doc.commands().into_iter().find(|command| command.id == id).unwrap_or_else(|| panic!("no {id}")).mutates;
    for id in ["slide.new", "shape.insert", "edit.undo", "edit.redo", "file.new", "file.open", "file.revert", "file.save"] {
        assert!(mutates(id), "{id} changes the slide");
    }
    for id in [
        "slide.next",
        "edit.selectAll",
        "edit.copy",
        "view.slideMaster",
        "file.export",
        "file.saveCopy",
        "file.print",
        "file.saveBytes",
        "show.fromStart",
    ] {
        assert!(!mutates(id), "{id} does not change the slide");
    }
}

#[test]
fn commands_flagged_as_not_mutating_never_commit_to_the_kdm_state() {
    let bytes = fixture();
    let commands = SlideDocument::open("Slide.kslide", &bytes).unwrap().commands();
    // Commands that write files are left out: the test must not write any.
    for command in commands.iter().filter(|command| !command.mutates && (!command.id.starts_with("file.") || command.id == "file.inspect")) {
        let mut doc = SlideDocument::open("Slide.kslide", &bytes).unwrap();
        doc.execute("edit.selectAll", json!({})).unwrap();
        let before = doc.version().unwrap();
        let _ = doc.execute(&command.id, json!({}));
        assert_eq!(doc.version().unwrap(), before, "{} committed to the KDM state", command.id);
    }
}

#[test]
fn a_long_stacked_slide_file_draws_and_keeps_only_the_slides_in_view() {
    let mut doc = SlideDocument::create("Long.pptx", 960, 540).unwrap();
    while doc.slide_count() < 120 {
        doc.execute("slide.new", json!({})).unwrap();
    }
    let cached = |doc: &SlideDocument| {
        let mut indexes: Vec<usize> = doc.cache.borrow().keys().copied().collect();
        indexes.sort_unstable();
        indexes
    };
    let pixels_of = |doc: &SlideDocument, index: usize| doc.cache.borrow().get(&index).map(|cached| cached.image.pixels.as_ptr() as usize);
    // The top of the slide file at a quarter of its size: only the slides it shows are drawn.
    doc.render(0.0, 0.0, 0.25, 300, 600).unwrap();
    let top = cached(&doc);
    assert!(!top.is_empty() && top.len() < 10, "only the slides in view: {top:?}");
    assert_eq!(top[0], 0);
    let first = pixels_of(&doc, 0);
    // The end of the slide, then the top again: the top's images were kept, not drawn again.
    let (_, h) = doc.slide_size();
    let end = doc.area(117).y;
    doc.render(0.0, end, 0.25, 300, 600).unwrap();
    assert!(cached(&doc).contains(&118), "the end of the slide is drawn: {:?}", cached(&doc));
    assert!(cached(&doc).contains(&0), "the top stays cached");
    doc.render(0.0, 0.0, 0.25, 300, 600).unwrap();
    assert_eq!(pixels_of(&doc, 0), first, "slide 1 is not drawn again");
    assert!(h > 0.0);
}

#[test]
fn eviction_drops_the_least_recently_drawn_and_never_the_frame_being_drawn() {
    let image = |bytes: usize| Image { width: 1, height: 1, pixels: vec![0; bytes] };
    let mut cache: HashMap<usize, Cached> = HashMap::new();
    for (index, used) in [(0, 1), (1, 2), (2, 3), (3, 3)] {
        cache.insert(index, Cached { key: (index, 0, 0, None), image: image(100), used });
    }
    evict(&mut cache, 3, 250);
    let mut left: Vec<usize> = cache.keys().copied().collect();
    left.sort_unstable();
    assert_eq!(left, vec![2, 3], "the oldest go first, until the budget holds");
    // The current frame keeps what it drew even over the budget.
    evict(&mut cache, 3, 50);
    assert_eq!(cache.len(), 2);
}

/// `onSlide` (from 1) names the slide a command's `ids` are on: it goes there first, and a number
/// past the deck is an error, never another slide; commands that take `ids` say so in their schema.
#[test]
fn on_slide_names_the_slide_the_ids_are_on() {
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    doc.execute("slide.new", json!({})).unwrap();
    let id = doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 80, "height": 80} })).unwrap()["id"]
        .as_u64()
        .unwrap();
    doc.execute("slide.go", json!({ "index": 0 })).unwrap();
    assert!(doc.execute("edit.delete", json!({ "ids": [id] })).is_err(), "slide 1 has no such shape");
    let error = doc.execute("edit.delete", json!({ "ids": [id], "onSlide": 9 })).unwrap_err();
    assert!(error.contains("onSlide"), "{error}");
    doc.execute("edit.delete", json!({ "ids": [id], "onSlide": 2 })).unwrap();
    let delete = doc.commands().into_iter().find(|command| command.id == "edit.delete").unwrap();
    assert!(delete.schema.as_ref().is_some_and(|schema| schema.get("onSlide").is_some()), "{:?}", delete.schema);
    let commands = doc.commands();
    let has = |id: &str| {
        commands
            .iter()
            .find(|command| command.id == id)
            .and_then(|command| command.schema.as_ref())
            .is_some_and(|schema| schema.get("onSlide").is_some())
    };
    assert!(has("text.set"), "a single shape `id` too");
    assert!(!has("slide.delete"), "slide ids are not on a slide");
    let comment = commands.iter().find(|command| command.id == "shape.inspect").and_then(|command| command.params.clone()).unwrap();
    let arrow = comment.find('→').unwrap_or(comment.len());
    assert!(comment[..arrow].contains("onSlide"), "onSlide is a parameter, not part of the result: {comment}");
}

/// The selection frame, handles' line and text highlight are drawn in the slide kit's own brand
/// (`ui.brand.light` in `kit.json`), not the host's purple; the highlight keeps its alpha.
#[test]
fn editor_chrome_is_drawn_in_the_kits_brand() {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let brand = manifest["ui"]["brand"]["light"].as_str().unwrap().trim_start_matches('#');
    let rgb: Vec<u8> = (0..3).map(|i| u8::from_str_radix(&brand[i * 2..i * 2 + 2], 16).unwrap()).collect();
    assert_eq!(ACCENT, [rgb[0], rgb[1], rgb[2], 255]);
    assert_eq!(TEXT_SELECTION, [rgb[0], rgb[1], rgb[2], 64]);
    let mut doc = SlideDocument::create("Brand.kslide", 0, 0).unwrap();
    doc.set_single(true);
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 200, "height": 100} })).unwrap();
    let shown = KitTools::state(&mut doc, 0.0, 0.0, ToolMods::default(), 1.0);
    assert!(shown.overlays.iter().any(|overlay| matches!(overlay, ToolOverlay::Path { color, .. } if *color == ACCENT)), "the frame");
    assert!(!shown.overlays.iter().any(|overlay| matches!(overlay,
        ToolOverlay::Path { color, .. } | ToolOverlay::Line { color, .. } | ToolOverlay::Anchor { color, .. } | ToolOverlay::Highlight { color, .. }
            if color[..3] == [86, 69, 212])));
}

/// A text box placed in a single-slide view at (100, 100) slide points, 300 × 80, deselected:
/// the canvas point of its first characters.
fn text_box_doc() -> (SlideDocument, (f64, f64)) {
    let mut doc = SlideDocument::create("Cursor.kslide", 0, 0).unwrap();
    doc.set_single(true);
    doc.execute("textBox.insert", json!({ "frame": {"x": 100, "y": 100, "width": 300, "height": 80}, "text": "alpha beta gamma delta" })).unwrap();
    doc.key("Escape", ToolMods::default(), 1.0).unwrap();
    click(&mut doc, MARGIN + 700.0, MARGIN + 450.0);
    assert_eq!(doc.inspect().unwrap()["selection"], 0);
    (doc, (MARGIN + 112.0, MARGIN + 112.0))
}

/// The pointer is the I-beam over text a click puts the caret in (a text box, the text being
/// edited, the words of a selected shape) and not elsewhere: a shape shows move, selected or not
/// when it has no text, and the empty slide keeps the arrow.
#[test]
fn the_pointer_is_the_text_cursor_over_editable_text_only() {
    let (mut doc, at) = text_box_doc();
    let moved = |doc: &mut SlideDocument, (x, y): (f64, f64)| doc.pointer(&event(PointerAction::Move, x, y)).unwrap().cursor;
    assert_eq!(moved(&mut doc, at), "text", "a text box takes the caret on a click");
    assert_eq!(moved(&mut doc, (MARGIN + 700.0, MARGIN + 450.0)), "default", "the empty slide");
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 500, "y": 300, "width": 100, "height": 100} })).unwrap();
    doc.key("Escape", ToolMods::default(), 1.0).unwrap();
    click(&mut doc, MARGIN + 700.0, MARGIN + 450.0);
    assert_eq!(moved(&mut doc, (MARGIN + 550.0, MARGIN + 350.0)), "move", "an unselected shape is selected and moved, not typed in");
    click(&mut doc, MARGIN + 550.0, MARGIN + 350.0);
    assert_eq!(moved(&mut doc, (MARGIN + 550.0, MARGIN + 350.0)), "move", "a selected shape without text has no text to point at");
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 500, "y": 100, "width": 200, "height": 100}, "text": "Words" })).unwrap();
    click(&mut doc, MARGIN + 700.0, MARGIN + 450.0);
    click(&mut doc, MARGIN + 520.0, MARGIN + 110.0);
    assert_eq!(moved(&mut doc, (MARGIN + 600.0, MARGIN + 150.0)), "text", "the words of the selected shape take the caret");
    doc.key("Escape", ToolMods::default(), 1.0).unwrap();
    // While its text is edited: the I-beam inside the box, the arrow far from it.
    click(&mut doc, at.0, at.1);
    click(&mut doc, at.0, at.1);
    assert_eq!(doc.inspect().unwrap()["editingText"], true);
    assert_eq!(moved(&mut doc, at), "text");
    assert_eq!(moved(&mut doc, (MARGIN + 700.0, MARGIN + 450.0)), "default", "away from the text being edited");
    doc.select_tool("rect", 1.0).unwrap();
    assert_eq!(moved(&mut doc, at), "crosshair", "a drawing tool keeps its cross");
}

/// A drag that selects characters changes the selection (and so repaints the view) only when
/// the caret moves to another character.
#[test]
fn a_text_selecting_drag_repaints_only_when_the_caret_moves() {
    let (mut doc, (x, y)) = text_box_doc();
    click(&mut doc, x, y);
    assert_eq!(doc.inspect().unwrap()["editingText"], true);
    doc.pointer(&event(PointerAction::Down, x, y)).unwrap();
    let held = doc.pointer(&event(PointerAction::Drag, x + 30.0, y)).unwrap();
    assert_eq!(held.cursor, "text", "selecting keeps the text cursor");
    let before = doc.revision();
    doc.pointer(&event(PointerAction::Drag, x + 30.2, y)).unwrap();
    assert_eq!(doc.revision(), before, "the caret stayed put");
    let far = doc.pointer(&event(PointerAction::Drag, x + 120.0, y)).unwrap();
    assert!(doc.revision() > before, "the caret moved");
    assert!(far.overlays.iter().any(|overlay| matches!(overlay, ToolOverlay::Highlight { .. })), "the selection is shown");
    doc.pointer(&event(PointerAction::Up, x + 120.0, y)).unwrap();
}

/// The caret spans the line of text it is in, wherever the box anchors its text (top, middle,
/// bottom): the drawn letters lie within the caret's height.
#[test]
fn the_caret_lines_up_with_the_text_at_every_vertical_anchor() {
    for anchor in ["top", "center", "bottom"] {
        let mut doc = SlideDocument::create("Caret.kslide", 0, 0).unwrap();
        doc.set_single(true);
        doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 300, "height": 200} })).unwrap();
        KitTools::text(&mut doc, "HHHH", 1.0).unwrap();
        doc.execute("format.verticalAlign", json!({ "verticalAlign": anchor })).unwrap();
        let shown = KitTools::state(&mut doc, 0.0, 0.0, ToolMods::default(), 1.0);
        let (top, bottom) = shown
            .overlays
            .iter()
            .find_map(|overlay| match overlay {
                ToolOverlay::Line { ay, by, color, .. } if *color == CARET => Some((ay.min(*by), ay.max(*by))),
                _ => None,
            })
            .unwrap();
        // The rows where the left of the box (where the text is) differs from its right (bare).
        let (x0, y0, w, h) = (MARGIN + 100.0, MARGIN + 100.0, 300u32, 200u32);
        let px = doc.render(x0, y0, 1.0, w, h).unwrap();
        let inked: Vec<f64> = (5..h - 5)
            .filter(|&row| {
                let bare = ((row * w + w - 20) * 4) as usize;
                (8..120).any(|col| {
                    let i = ((row * w + col) * 4) as usize;
                    (0..3).any(|c| (i32::from(px[i + c]) - i32::from(px[bare + c])).abs() > 60)
                })
            })
            .map(|row| y0 + f64::from(row))
            .collect();
        let (first, last) = (inked[0], inked[inked.len() - 1]);
        assert!(top <= first && last <= bottom, "{anchor}: caret {top}..{bottom}, text {first}..{last}");
        assert!((first - top) < 8.0 && (bottom - last) < 8.0, "{anchor}: the caret hugs the line");
    }
}

#[test]
fn a_right_click_chooses_the_menu_in_the_engine_and_opens_it_where_it_was_pressed() {
    let mut doc = SlideDocument::create("Menu.kslide", 960, 540).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let id = doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 200, "height": 100} })).unwrap()["id"]
        .as_u64()
        .unwrap();
    doc.execute("edit.deselectAll", json!({})).unwrap();
    // The slides stacked: the second one's area, below the first.
    let area = doc.area(1);
    let answer = doc.context_menu(Some((area.x + 150.0, area.y + 120.0)), 1.0).unwrap();
    assert_eq!(answer["menu"], "objects", "{answer}");
    assert_eq!(answer["ids"], json!([id]));
    assert_eq!(answer["at"], json!([area.x + 150.0, area.y + 120.0]));
    // Shift+F10: the selection as it is, the menu in the middle of it.
    let answer = doc.context_menu(None, 1.0).unwrap();
    assert_eq!(answer["ids"], json!([id]));
    assert_eq!(answer["at"], json!([area.x + 200.0, area.y + 150.0]));
    // A right-click on the first slide makes it the current one, with nothing selected there.
    let first = doc.area(0);
    let answer = doc.context_menu(Some((first.x + 900.0, first.y + 500.0)), 1.0).unwrap();
    assert_eq!(answer["menu"], "slide", "{answer}");
    assert_eq!(doc.inspect().unwrap()["slide"], 0);
}

#[test]
fn the_floating_toolbar_follows_the_selection() {
    // Selected words have the text toolbar, over their highlight;
    // two or more objects the align bar, over their bounds; one object, a caret, nothing.
    let mut doc = SlideDocument::create("Bar.kslide", 960, 540).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let area = doc.area(1);
    let a = doc
        .execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 200, "height": 100}, "text": "Hello world" }))
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    assert_eq!(doc.floating_bar(), None, "one object has no bar beside it");
    doc.execute("text.edit", json!({ "id": a, "end": true })).unwrap();
    assert_eq!(doc.floating_bar(), None, "a caret has none");
    doc.execute("text.selectWord", json!({ "at": [0, 8] })).unwrap();
    let bar = doc.floating_bar().unwrap();
    assert_eq!(bar["kind"], "text", "{bar}");
    let b: Vec<f64> = bar["box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!(b[0] < b[2] && b[1] < b[3], "{bar}");
    assert!(b[0] >= area.x + 100.0 && b[2] <= area.x + 300.0 && b[1] >= area.y + 100.0 && b[3] <= area.y + 200.0, "inside the shape: {bar}");
    doc.execute("edit.deselectAll", json!({})).unwrap();
    let c = doc.execute("shape.insert", json!({ "preset": "ellipse", "frame": {"x": 400, "y": 300, "width": 100, "height": 50} })).unwrap()["id"]
        .as_u64()
        .unwrap();
    doc.execute("edit.select", json!({ "ids": [a, c] })).unwrap();
    let bar = doc.floating_bar().unwrap();
    assert_eq!(bar["kind"], "objects", "{bar}");
    assert_eq!(bar["box"], json!([area.x + 100.0, area.y + 100.0, area.x + 500.0, area.y + 350.0]));
    assert_eq!(bar["ids"], json!([a, c]));
}

/// The stamp of each slide in `stamps` (`[id, stamp, …]`), in deck order.
fn stamps_of(stamps: &[u32]) -> Vec<u32> {
    stamps.chunks(2).map(|pair| pair[1]).collect()
}

#[test]
fn a_thumbnails_stamp_changes_only_when_its_slide_does() {
    // The slide panel draws again only the thumbnails that changed.
    let mut doc = SlideDocument::create("Stamps.kslide", 960, 540).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let first = doc.slide_stamps();
    assert_eq!(first.len(), 6, "an id and a stamp per slide");
    assert_eq!(doc.slide_stamps(), first, "nothing changed, nothing to draw");
    // A shape on the current (third) slide: its stamp alone changes.
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 80, "height": 80} })).unwrap();
    let edited = doc.slide_stamps();
    let (before, after) = (stamps_of(&first), stamps_of(&edited));
    assert_eq!((before[0], before[1]), (after[0], after[1]));
    assert_ne!(before[2], after[2]);
    // Selecting changes no picture.
    doc.execute("slide.go", json!({ "index": 0 })).unwrap();
    assert_eq!(doc.slide_stamps(), edited);
    // A theme changes every slide's picture.
    let theme = kition_slide_model::theme::builtin_themes().get(1).unwrap().name.clone();
    doc.execute("theme.set", json!({ "name": theme })).unwrap();
    let themed = stamps_of(&doc.slide_stamps());
    assert!(themed.iter().zip(&after).all(|(a, b)| a != b), "{themed:?} {after:?}");
}

#[test]
fn the_slide_panel_selection_is_in_the_editor_state_and_thumbnails_have_no_prompts() {
    let mut doc = SlideDocument::create("Panel.kslide", 960, 540).unwrap();
    doc.execute("slide.new", json!({})).unwrap();
    doc.execute("slide.new", json!({})).unwrap();
    assert_eq!(doc.inspect().unwrap()["selectedSlides"], json!([2]), "the current slide alone");
    doc.execute("slide.selectSlides", json!({ "indices": [2, 0] })).unwrap();
    assert_eq!(doc.inspect().unwrap()["selectedSlides"], json!([0, 2]), "in deck order");
    assert_eq!(doc.inspect().unwrap()["slide"], 0, "the last one chosen is current");
    // The new slides' placeholders are empty: their prompts and outlines are the canvas's marks,
    // not the thumbnail's, so the thumbnail is one color.
    let thumbnail = doc.render_slide(1, 192).unwrap();
    let first = &thumbnail[..4];
    assert!(thumbnail.chunks(4).all(|pixel| pixel == first), "an empty slide's thumbnail shows no prompt");
}

/// Case regressions/issue-preset-drag: every preset in the gallery and the freeform tools are
/// drawing tools, each preset has an icon drawn from its own geometry, and a shape tool locks.
#[test]
fn every_gallery_shape_is_a_tool_with_an_icon_and_shape_tools_lock() {
    let mut doc = SlideDocument::create("Gallery.kslide", 960, 540).unwrap();
    let icons = crate::gallery::preset_icons(20.0);
    for info in kition_slide_geom::preset::CATALOG {
        assert!(tool_kind(info.name).is_some(), "{} is a tool", info.name);
        let paths = icons[info.name]["paths"].as_array().unwrap_or_else(|| panic!("{} has an icon", info.name));
        let view = icons[info.name]["view"].as_array().unwrap();
        assert!(view[2].as_f64().unwrap() >= 20.0 && view[2] == view[3], "{} is seen whole, square", info.name);
        assert!(paths.iter().any(|path| path["d"].as_str().is_some_and(|d| d.starts_with('M'))), "{} is drawn", info.name);
    }
    assert!(icons["heart"]["paths"][0]["fill"].as_bool().unwrap(), "a closed shape is filled");
    assert!(!icons["line"]["paths"][0]["fill"].as_bool().unwrap(), "a line is not");
    for name in ["curve", "freeform", "scribble"] {
        assert!(matches!(tool_kind(name), Some(ToolKind::Shape { .. })), "{name} draws");
    }
    assert!(tool_kind("noSuchShape").is_none());
    // Lock drawing mode: the heart stays chosen; chosen again plainly, it is not locked.
    assert!(doc.set_tool_lock("heart", true).unwrap());
    assert_eq!(doc.tool(), "heart");
    assert!(doc.session.tool.sticky);
    assert!(!doc.set_tool_lock("heart", false).unwrap());
    assert!(!doc.session.tool.sticky);
    assert!(!doc.set_tool_lock("textBox", true).unwrap(), "only shapes lock");
    assert!(doc.set_tool_lock("noSuchShape", true).is_err());
}

/// One shape on the current slide of a one-slide canvas, nothing selected: its centre in canvas points.
fn one_shape_doc() -> (SlideDocument, (f64, f64)) {
    let mut doc = SlideDocument::create("Damage.kslide", 960, 540).unwrap();
    doc.set_single(true);
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 380, "y": 170, "width": 200, "height": 120} })).unwrap();
    click(&mut doc, MARGIN + 900.0, MARGIN + 520.0);
    doc.take_damage();
    (doc, (MARGIN + 480.0, MARGIN + 230.0))
}

/// A click that only selects changes no pixel; a move
/// changes where the shape was and is, not the whole slide; its release draws the whole move's
/// area again with a new revision.
#[test]
fn a_tool_event_names_the_pixels_it_changed() {
    let (mut doc, at) = one_shape_doc();
    doc.pointer(&event(PointerAction::Down, at.0, at.1)).unwrap();
    assert_eq!(doc.take_damage(), Some(NO_PIXELS), "selecting is drawn over the slide");
    doc.pointer(&event(PointerAction::Up, at.0, at.1)).unwrap();
    assert_eq!(doc.take_damage(), Some(NO_PIXELS), "a click changes no pixel");
    doc.pointer(&event(PointerAction::Move, at.0 + 300.0, at.1)).unwrap();
    assert_eq!(doc.take_damage(), Some(NO_PIXELS), "a hover changes no pixel");

    doc.pointer(&event(PointerAction::Down, at.0, at.1)).unwrap();
    doc.take_damage();
    let mut areas = vec![];
    for step in 1..=3 {
        doc.pointer(&event(PointerAction::Drag, at.0 + 40.0 * f64::from(step), at.1)).unwrap();
        areas.push(doc.take_damage().expect("a move names its area"));
    }
    let last = areas.last().unwrap();
    // The shape is now about 120 pt right of where it began (snapping may move it a few points):
    // the area holds where it was one step before and where it is.
    assert!(last.x0 <= MARGIN + 470.0 && last.x1 >= MARGIN + 690.0, "{last:?}");
    assert!(last.y0 <= MARGIN + 175.0 && last.y1 >= MARGIN + 285.0, "{last:?}");
    assert!(last.x1 - last.x0 < 400.0 && last.y1 - last.y0 < 200.0, "not the whole slide: {last:?}");
    let revision = doc.revision();
    doc.pointer(&event(PointerAction::Up, at.0 + 120.0, at.1)).unwrap();
    let end = doc.take_damage().expect("the release names the move's area");
    assert!(end.x0 <= areas[0].x0 && end.x1 >= last.x1, "the whole move's area: {end:?}");
    assert!(doc.revision() > revision, "with a new revision, so the canvas takes it");

    // Entering the text: drawn whole (an edited shape shows its empty bullets).
    doc.pointer(&event(PointerAction::DoubleClick, at.0 + 120.0, at.1)).unwrap();
    let edited = doc.inspect().unwrap()["editingText"] == true;
    let damage = doc.take_damage();
    if edited {
        assert_eq!(damage, None, "editing starts: the whole slide");
    }
}

/// At a scale other than 1:1 the whole canvas is drawn once and its areas copied
/// from it, until the slide file changes.
#[test]
fn the_canvas_kept_at_a_scale_gives_its_areas_until_the_slides_change() {
    let (mut doc, at) = one_shape_doc();
    let scale = 2.5;
    let (w, h) = ((f64::from(doc.width()) * scale) as u32, (f64::from(doc.height()) * scale) as u32);
    let whole = doc.render(0.0, 0.0, scale, w, h).unwrap();
    // An area on the same pixel grid: the same pixels as the whole canvas there.
    let (px, py, aw, ah) = (1250u32, 650u32, 120u32, 80u32);
    let part = doc.render(f64::from(px) / scale, f64::from(py) / scale, scale, aw, ah).unwrap();
    for row in 0..ah as usize {
        let from = ((py as usize + row) * w as usize + px as usize) * 4;
        assert_eq!(&part[row * aw as usize * 4..(row + 1) * aw as usize * 4], &whole[from..from + aw as usize * 4], "row {row}");
    }
    assert!(doc.scaled.borrow().is_some(), "kept");
    // The shape moves away: the area shows the slide's background now.
    drag(&mut doc, at, (at.0 - 300.0, at.1 + 200.0));
    let moved = doc.render(f64::from(px) / scale, f64::from(py) / scale, scale, aw, ah).unwrap();
    assert_ne!(moved, part, "drawn from the slides as they are");
}

/// A text shape whose wrapped lines run into the next one is `slide.text-overlap`, naming the
/// slide and both shapes; boxes stacked apart, text on a filled card and a hidden shape are not.
#[test]
fn overlapping_text_is_reported_and_neighbours_are_not() {
    let overlaps = |doc: &SlideDocument| doc.check().into_iter().filter(|d| d.code == "slide.text-overlap").collect::<Vec<_>>();
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({"layout": "blank"})).unwrap();
    // Stacked with room between them, and text on a filled card (the card holds no text).
    doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 420, "height": 40}, "text": "Agenda" })).unwrap();
    doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 110, "width": 420, "height": 40}, "text": "Review the results" })).unwrap();
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 520, "y": 60, "width": 360, "height": 200} })).unwrap();
    doc.execute("shape.fill", json!({ "color": {"rgb": "#EEEEEE"} })).unwrap();
    doc.execute("textBox.insert", json!({ "frame": {"x": 540, "y": 80, "width": 320, "height": 40}, "text": "On the card" })).unwrap();
    // Text a filled shape with text of its own covers whole is not shown.
    doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 440, "width": 200, "height": 40}, "text": "Covered" })).unwrap();
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 50, "y": 430, "width": 260, "height": 70}, "text": "Cover" })).unwrap();
    doc.execute("shape.fill", json!({ "color": {"rgb": "#203040"} })).unwrap();
    assert!(overlaps(&doc).is_empty(), "{:?}", overlaps(&doc));
    // A heading that wraps to two lines over the box set under it.
    let heading = "Quarterly results across every region and product line this year";
    let a =
        doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 300, "width": 420, "height": 40}, "text": heading })).unwrap()["id"].clone();
    let b = doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 322, "width": 420, "height": 40}, "text": "Revenue grew" })).unwrap()["id"]
        .clone();
    let found = overlaps(&doc);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, kition_kit::diagnostics::Severity::Warning);
    let second = doc.execute("file.inspect", json!({})).unwrap()["slides"][1]["id"].as_str().map(str::to_owned);
    assert_eq!(found[0].target.part, second, "the finding names its slide by id");
    // Each shape by its id, as an agent names it.
    let listed = doc.execute("slide.inspect", json!({ "index": 1, "select": false })).unwrap()["shapes"].clone();
    let tool = |id: &Value| listed.as_array().unwrap().iter().find(|shape| shape["id"] == *id).unwrap()["toolId"].as_str().unwrap().to_owned();
    let (a, b) = (tool(&a), tool(&b));
    assert!(found[0].message.contains(&format!("(id {a})")) && found[0].message.contains(&format!("(id {b})")), "{}", found[0].message);
    // Hidden, the lower box overlaps nothing.
    doc.execute("shape.hide", json!({ "ids": [b], "hidden": true })).unwrap();
    assert!(overlaps(&doc).is_empty(), "{:?}", overlaps(&doc));
}

/// Each step through a deck of photos waited for the next photo to be decoded. Whatever the zoom,
/// the slide shows what was decoded ahead.
#[test]
fn a_slide_made_ready_ahead_decodes_nothing_when_it_shows() {
    let mut seed = 7u32;
    let photo = image::RgbImage::from_fn(900, 600, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        image::Rgb([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    photo.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = kition_slide_engine::cmd::base64_encode(png.get_ref());
    for zoom in [0.7, 1.0, 2.0] {
        let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
        doc.set_single(true);
        let draw = |doc: &SlideDocument| {
            let before = kition_slide_render::decoded();
            doc.render(0.0, 0.0, zoom, 1200, 900).unwrap();
            kition_slide_render::decoded() - before
        };
        doc.execute("slide.new", json!({})).unwrap();
        doc.execute("slide.go", json!({ "index": 0 })).unwrap();
        draw(&doc);
        assert_eq!(doc.prepare_slide(1), 0, "nothing to make ready without a large picture");

        doc.execute("slide.go", json!({ "index": 1 })).unwrap();
        doc.execute("image.insert", json!({ "name": "photo.png", "data": png })).unwrap();
        doc.execute("slide.go", json!({ "index": 0 })).unwrap();
        assert_eq!(draw(&doc), 0);
        assert_eq!(doc.prepare_slide(1), 1);
        assert_eq!(doc.prepare_slide(1), 0, "it is ready");
        assert_eq!(doc.prepare_slide(9), 0, "no such slide");
        doc.execute("slide.go", json!({ "index": 1 })).unwrap();
        assert_eq!(draw(&doc), 0, "the slide shows what was decoded ahead at zoom {zoom}");
    }
}

/// With a placeholder selected that is only a slide number, with no text saved for it, a picture is a
/// new shape: it rests on how many there are and on the slide's size, as any other does.
#[test]
fn a_picture_beside_a_slide_number_rests_on_what_a_new_shape_does() {
    use kition_slide_model::PhType;
    use kition_slide_model::text::{Paragraph, Run, RunKind, TextBody};
    let mut doc = SlideDocument::create("Number.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({ "layout": "titleAndContent" })).unwrap();
    let content = doc.session.doc().unwrap().shapes().iter().find(|shape| shape.ph_type() == Some(PhType::Obj)).unwrap().id;
    let fields = |doc: &mut SlideDocument| -> Vec<String> {
        doc.execute("edit.select", json!({ "ids": [content.0] })).unwrap();
        let dot = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGNgYPgPRAAFAgH/wSuWnwAAAABJRU5ErkJggg==";
        let under = doc.under("image.insert", &json!({ "name": "dot.png", "data": dot })).unwrap().unwrap();
        under.premises.into_iter().flat_map(|premise| premise.fields.into_iter().flatten()).collect()
    };
    let new_shape = |fields: &[String]| ["~shapeCount", "props.slideSize"].map(|field| fields.iter().any(|held| held == field));
    assert_eq!(new_shape(&fields(&mut doc)), [false; 2], "an empty one takes the picture");
    let number = Run { kind: RunKind::Field { field: "slideNumber".into(), format: None }, ..Run::default() };
    let text = TextBody { paragraphs: vec![Paragraph { runs: vec![number], ..Paragraph::default() }], ..TextBody::default() };
    doc.session
        .edit(|file, selection| {
            let shapes = &mut std::sync::Arc::make_mut(&mut file.slides[selection.slide]).shapes;
            shapes.iter_mut().find(|shape| shape.id == content).unwrap().text = Some(text);
            Ok(())
        })
        .unwrap();
    assert_eq!(new_shape(&fields(&mut doc)), [true; 2]);
}

#[test]
fn characters_no_font_has_are_reported() {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    let text = "Go \u{200d}\u{378}\u{378}\u{379}";
    doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 400, "height": 40}, "text": text })).unwrap();
    let found: Vec<_> = doc.check().into_iter().filter(|d| d.code == "slide.missing-glyph").collect();
    let [one] = &found[..] else { panic!("{found:?}") };
    assert!(one.message.contains("has 3 characters") && one.message.contains("(\"\u{378}\u{379}\")"), "{}", one.message);
    assert!(one.target.path.is_some() || one.target.part.is_some(), "it says where: {one:?}");
}
