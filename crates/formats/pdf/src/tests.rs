use std::sync::Arc;

use super::*;
use kition_slide_model::text::TextBody;

fn slide_file(n: usize) -> SlideFile {
    let mut p = kition_slide_model::defaults::new_slide_file(None);
    let layout = p.slides[0].layout;
    while p.slides.len() < n {
        let s = kition_slide_model::defaults::new_slide(&mut p, layout);
        p.slides.push(Arc::new(s));
    }
    for (i, s) in p.slides.iter_mut().enumerate() {
        let s = Arc::make_mut(s);
        if let Some(sh) = s.shapes.first_mut() {
            sh.text = Some(TextBody::plain(&format!("Slide title {i}")));
        }
        s.notes = TextBody::plain("Speaker notes that wrap across the page width to test line breaking of long notes.");
    }
    p
}

fn opts(layout: PageLayout) -> PdfOptions {
    PdfOptions { layout, dpi: 48.0, ..Default::default() }
}

#[test]
fn exports_slides_notes_and_handouts() {
    let p = slide_file(5);
    for layout in [PageLayout::Slides, PageLayout::Notes, PageLayout::Handouts { per_page: 3 }, PageLayout::Handouts { per_page: 6 }] {
        let bytes = export(&p, &opts(layout)).expect("export");
        assert!(bytes.starts_with(b"%PDF-"), "{layout:?}");
        assert!(bytes.len() > 1000);
    }
}

/// The words of the notes on each page of `pages`, checked to stand on the paper, below the slide.
fn notes_on(pages: &[Page]) -> Vec<String> {
    let mut out = vec![];
    for page in pages {
        let Some(part) = &page.notes else { continue };
        let lines = &part.text.layout.lines[part.lines.clone()];
        assert!(part.area.x0 >= 0.0 && part.area.x1 <= 612.0 && part.area.y1 <= 792.0);
        assert!(lines.last().unwrap().bottom - lines[0].top <= part.area.height(), "the lines fit the page");
        assert!(lines.iter().all(|line| line.extent.1 <= part.area.width() + 1.0), "the lines fit its width");
        assert!(page.slides.iter().all(|(_, slide)| slide.y1 < part.area.y0 && slide.x0 >= 72.0 && slide.x1 <= 540.0));
        let said = |line: &kition_slide_text::LineInfo| -> String {
            let text: String = part.text.body.paragraphs[line.para].runs.iter().map(|run| run.text.as_str()).collect();
            text.chars().skip(line.start).take(line.end - line.start).collect()
        };
        out.push(lines.iter().map(said).collect());
    }
    out
}

fn page_count(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    let counts = text.split("/Count ").skip(1).filter_map(|rest| rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok());
    counts.max().unwrap()
}

/// The notes of a portrait deck are on its notes pages.
#[test]
fn a_portrait_slide_leaves_room_for_its_notes() {
    let mut p = slide_file(2);
    p.slide_size = kition_slide_model::Size::new(540.0, 960.0);
    let pages = plan(&p, &opts(PageLayout::Notes), &[0, 1], &RenderOpts::default());
    assert_eq!(pages.len(), 2);
    let notes = notes_on(&pages);
    assert_eq!(notes.len(), 2);
    assert!(notes[0].starts_with("Speaker notes") && notes[0].ends_with("long notes."), "{notes:?}");
    export(&p, &opts(PageLayout::Notes)).unwrap();
}

/// Notes longer than their page go on on the next, in words and in Chinese, which has no spaces.
#[test]
fn long_notes_take_more_pages() {
    let mut p = slide_file(2);
    let words: String = (0..900).map(|n| format!("word{n} ")).collect();
    let chinese: String = (0..3000u32).map(|n| char::from_u32(0x4e00 + n % 200).unwrap()).collect();
    for text in [words.trim_end(), chinese.as_str()] {
        Arc::make_mut(&mut p.slides[0]).notes = TextBody::plain(text);
        let pages = plan(&p, &opts(PageLayout::Notes), &[0, 1], &RenderOpts::default());
        let notes = notes_on(&pages);
        assert_eq!(notes.len(), pages.len());
        assert!(pages.len() > 2 && notes.last().unwrap().starts_with("Speaker notes"));
        let whole = |text: &str| text.replace(' ', "");
        assert_eq!(whole(&notes[..notes.len() - 1].concat()), whole(text));
        // The second slide is on the page after the first one's last.
        assert_eq!(pages.iter().map(|page| page.slides.len()).sum::<usize>(), 2);
        assert_eq!(pages.last().unwrap().slides[0].0, 1);
        assert_eq!(page_count(&export(&p, &opts(PageLayout::Notes)).unwrap()), pages.len());
    }
}

/// Every copy of a slide laid out its notes anew and kept them until the file was finished, and each
/// page looked through all of their runs.
#[test]
fn copies_of_a_notes_page_share_the_notes_and_each_page_has_its_own_lines_runs() {
    let mut p = slide_file(2);
    let words: String = (0..3000).map(|n| if n % 7 == 0 { format!("字{n} ") } else { format!("word{n} ") }).collect();
    Arc::make_mut(&mut p.slides[0]).notes = TextBody::plain(&format!("{words}\n\n{}", words.trim_end()));
    let pages = plan(&p, &opts(PageLayout::Notes), &[0, 1, 0, 1, 0], &RenderOpts::default());
    let parts: Vec<&NotesPart> = pages.iter().filter_map(|page| page.notes.as_ref()).collect();
    let of = |slide: usize| parts.iter().filter(move |part| part.slide == slide);
    for slide in [0, 1] {
        let first = of(slide).next().unwrap();
        assert!(of(slide).all(|part| Rc::ptr_eq(&part.text, &first.text)));
    }
    let copies: Vec<&&NotesPart> = of(0).collect();
    assert!(copies.len() > 6 && copies.len().is_multiple_of(3));
    let layout = &copies[0].text.layout;
    let (mut line, mut run) = (0, 0);
    for part in &copies[..copies.len() / 3] {
        assert_eq!((part.lines.start, part.runs.start), (line, run), "each goes on where the last one ends");
        (line, run) = (part.lines.end, part.runs.end);
        let (first, last) = (&layout.lines[part.lines.start], &layout.lines[part.lines.end - 1]);
        let baselines: Vec<f64> = layout.runs[part.runs.clone()].iter().filter_map(|run| run.glyphs.first().map(|glyph| glyph.2)).collect();
        assert!(!baselines.is_empty() && baselines.iter().all(|y| (first.top..last.bottom).contains(y)), "{baselines:?}");
    }
    assert_eq!((line, run), (layout.lines.len(), layout.runs.len()));
    for run in &layout.runs {
        let whole: String = copies[0].text.body.paragraphs[run.para].runs.iter().map(|run| run.text.as_str()).collect();
        let said: String = whole.chars().skip(run.chars.0).take(run.chars.1 - run.chars.0).collect();
        assert_eq!(layout.shown[run.para].between(run.chars), said);
    }
}

#[test]
fn empty_range_is_an_error() {
    let p = slide_file(1);
    let o = PdfOptions { slides: Some(vec![7]), ..opts(PageLayout::Slides) };
    assert!(matches!(export(&p, &o), Err(PdfError::NoPages)));
}

#[test]
fn hidden_slides_skipped_unless_asked() {
    let mut p = slide_file(2);
    Arc::make_mut(&mut p.slides[1]).hidden = true;
    let a = export(&p, &opts(PageLayout::Slides)).unwrap();
    let b = export(&p, &PdfOptions { include_hidden: true, ..opts(PageLayout::Slides) }).unwrap();
    assert!(b.len() > a.len());
}

#[test]
fn handout_boxes_fit_the_paper() {
    for n in [1, 2, 3, 4, 6, 9] {
        let v = handout_boxes(n, (612.0, 792.0), 16.0 / 9.0);
        assert_eq!(v.len(), n as usize);
        for r in &v {
            assert!(r.x0 >= 0.0 && r.y0 >= 0.0 && r.x1 <= 612.0 && r.y1 <= 792.0, "{n}: {r:?}");
            assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 1e-6);
        }
        for (i, a) in v.iter().enumerate() {
            for b in &v[i + 1..] {
                assert!(a.intersect(*b).area() <= 0.0, "{n}: overlap");
            }
        }
    }
}

#[test]
fn east_asian_vertical_text_layer_uses_each_upright_glyph_origin() {
    use kition_slide_model::text::{Autofit, Bullet, TextDirection};
    let text: String = [0x4e00, 0x4e8c].into_iter().map(|c| char::from_u32(c).unwrap()).collect();
    let mut p = slide_file(1);
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.shapes.truncate(1);
    let shape = &mut slide.shapes[0];
    shape.text = Some(TextBody::plain(&text));
    let body = shape.text.as_mut().unwrap();
    body.direction = Some(TextDirection::EastAsianVertical);
    body.autofit = Some(Autofit::None);
    body.paragraphs[0].props.bullet = Some(Bullet::None);
    body.paragraphs[0].runs[0].props.font_family_east_asian = Some(kition_slide_fonts::CJK_FALLBACK_FAMILY.into());
    let placed = kition_slide_render::place_slide(&p, 0, &RenderOpts::default());
    let pt = placed.texts.first().unwrap();
    let glyphs: Vec<_> = pt.layout.runs.iter().filter(|r| r.upright).flat_map(|r| &r.glyphs).collect();
    assert_eq!(glyphs.len(), 2);
    let options = opts(PageLayout::Slides);
    let mut exporter = Exporter { pres: &p, opts: &options, drawn: &RenderOpts::default(), fonts: HashMap::new() };
    let mut pdf = krilla::Document::new_with(krilla::SerializeSettings { compress_content_streams: false, ..Default::default() });
    let mut page = pdf.start_page_with(PageSettings::from_wh(960.0, 540.0).unwrap());
    let mut surface = page.surface();
    exporter.text_layer(&mut surface, pt, Affine::IDENTITY);
    surface.finish();
    page.finish();
    let bytes = pdf.finish().unwrap();
    let content = String::from_utf8_lossy(&bytes);
    let matrices: Vec<Vec<f64>> = content
        .lines()
        .filter_map(|line| line.strip_prefix("q ")?.split_once(" cm").map(|(matrix, _)| matrix))
        .filter_map(|line| line.split_whitespace().map(str::parse).collect::<std::result::Result<Vec<f64>, _>>().ok())
        .collect();
    for glyph in glyphs {
        let origin = pt.transform * kurbo::Point::new(glyph.1, glyph.2);
        assert!(
            matrices.iter().any(|m| m.len() == 6
                && (m[0] - 1.0).abs() < 1e-5
                && m[1].abs() < 1e-5
                && m[2].abs() < 1e-5
                // PDF page coordinates start at the bottom left; Krilla flips the surface.
                && (m[3] + 1.0).abs() < 1e-5
                && (m[4] - origin.x).abs() < 0.01
                && (m[5] - (540.0 - origin.y)).abs() < 0.01),
            "missing upright glyph origin {origin:?}: {matrices:?}"
        );
    }
    assert_eq!(content.matches(")Tj").count(), 2);
}

/// A slide file of `n` slides with one text box on the last one, whose paragraphs hold `runs`.
fn with_box(n: usize, paragraphs: Vec<Vec<kition_slide_model::text::Run>>) -> SlideFile {
    use kition_slide_model::text::{Autofit, Paragraph};
    let mut p = slide_file(n);
    let slide = Arc::make_mut(p.slides.last_mut().unwrap());
    slide.shapes.clear();
    let mut body =
        TextBody { paragraphs: paragraphs.into_iter().map(|runs| Paragraph { runs, ..Default::default() }).collect(), ..Default::default() };
    body.autofit = Some(Autofit::None);
    slide.shapes.push(kition_slide_model::Shape {
        id: kition_slide_model::ShapeId(900),
        xfrm: Some(kition_slide_model::Xfrm::new(50.0, 50.0, 700.0, 300.0)),
        text: Some(body),
        ..Default::default()
    });
    p
}

fn run(text: &str) -> kition_slide_model::text::Run {
    kition_slide_model::text::Run { text: text.into(), ..Default::default() }
}

/// The slide's number, with `saved` as the text the file keeps for it.
fn number(saved: &str) -> kition_slide_model::text::Run {
    let kind = kition_slide_model::text::RunKind::Field { field: "slideNumber".into(), format: None };
    kition_slide_model::text::Run { text: saved.into(), kind, ..Default::default() }
}

/// What the text layer of slide `index` says for each run of glyphs, in the order they are drawn.
fn said(p: &SlideFile, index: usize) -> Vec<String> {
    let placed = kition_slide_render::place_slide(p, index, &RenderOpts::default());
    let of = |pt: &PlacedText| -> Vec<String> {
        let drawn = pt.layout.runs.iter().filter(|run| !run.glyphs.is_empty());
        drawn.map(|run| pt.layout.shown[run.para].between(run.chars).to_string()).collect()
    };
    placed.texts.iter().flat_map(of).collect()
}

/// A file, uncompressed, of the text layer `texts` alone.
fn text_layer_file(p: &SlideFile, texts: &[PlacedText]) -> String {
    let options = opts(PageLayout::Slides);
    let mut exporter = Exporter { pres: p, opts: &options, drawn: &RenderOpts::default(), fonts: HashMap::new() };
    let mut pdf = krilla::Document::new_with(krilla::SerializeSettings { compress_content_streams: false, ..Default::default() });
    let mut page = pdf.start_page_with(PageSettings::from_wh(960.0, 540.0).unwrap());
    let mut surface = page.surface();
    for pt in texts {
        exporter.text_layer(&mut surface, pt, Affine::IDENTITY);
    }
    surface.finish();
    page.finish();
    String::from_utf8_lossy(&pdf.finish().unwrap()).into_owned()
}

/// The strings (`true`) of a content stream, and the names, numbers and operators between them.
fn tokens(content: &str) -> Vec<(bool, Vec<u8>)> {
    let mut out: Vec<(bool, Vec<u8>)> = vec![];
    let mut bytes = content.bytes().peekable();
    let mut word = false;
    while let Some(byte) = bytes.next() {
        let was_word = std::mem::replace(&mut word, byte.is_ascii_alphanumeric() || b"/.-*".contains(&byte));
        match byte {
            b'(' => {
                let (mut text, mut depth) = (vec![], 0);
                while let Some(byte) = bytes.next().filter(|byte| *byte != b')' || depth > 0) {
                    depth += i32::from(byte == b'(') - i32::from(byte == b')');
                    let escaped = (byte == b'\\').then(|| bytes.next().unwrap());
                    text.push(match escaped {
                        None => byte,
                        Some(first @ b'0'..=b'7') => {
                            [first, bytes.next().unwrap(), bytes.next().unwrap()].iter().fold(0, |n, digit| n * 8 + digit - b'0')
                        }
                        Some(letter) => b"\n\r\t\x08\x0c".get(b"nrtbf".iter().position(|c| *c == letter).unwrap_or(9)).copied().unwrap_or(letter),
                    });
                }
                out.push((true, text));
            }
            b'<' if bytes.next_if_eq(&b'<').is_none() => {
                let hex: String = bytes.by_ref().take_while(|byte| *byte != b'>').map(char::from).collect();
                out.push((true, (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()));
            }
            _ if word && was_word && byte != b'/' => out.last_mut().unwrap().1.push(byte),
            _ if word => out.push((false, vec![byte])),
            _ => {}
        }
    }
    out
}

fn utf16(bytes: &[u8]) -> String {
    String::from_utf16(&bytes.as_chunks().0.iter().map(|unit| u16::from_be_bytes(*unit)).collect::<Vec<_>>()).unwrap()
}

/// The object `id` of the uncompressed `file`.
fn object<'a>(file: &'a str, id: &str) -> &'a str {
    file.split(&format!("\n{id} 0 obj")).nth(1).unwrap().split("endobj").next().unwrap()
}

/// The object `key` names in `text`.
fn refers(text: &str, key: &str) -> Option<String> {
    let key = format!("{key} ");
    let rests = text.split(&key).skip(1);
    rests.filter_map(|rest| rest.split_once(" 0 R").map(|(id, _)| id.to_owned())).find(|id| id.bytes().all(|byte| byte.is_ascii_digit()))
}

/// What is copied out of the text layer `texts`, in the order it is written: the text a marked part
/// says it stands for, else what each glyph's font says it is.
fn copied(p: &SlideFile, texts: &[PlacedText]) -> String {
    let file = text_layer_file(p, texts);
    let content = file
        .split("endstream")
        .filter_map(|part| part.split_once("stream\n"))
        .map(|(_, stream)| stream)
        .find(|stream| stream.contains("BT") && stream.contains(" Tf"));
    copied_out(&file, &file, content.unwrap())
}

/// What is copied out of `content`, a content stream of `file` whose fonts `resources` names.
fn copied_out(file: &str, resources: &str, content: &str) -> String {
    let content = tokens(content);
    let (mut out, mut map, mut marks) = (String::new(), HashMap::new(), vec![]);
    for (at, (is_text, token)) in content.iter().enumerate() {
        let before = |back: usize| content.get(at.wrapping_sub(back)).map(|(_, token)| token.as_slice()).unwrap_or_default();
        match token.as_slice() {
            text if *is_text && before(1) == b"/ActualText" => {
                out.push_str(&text.strip_prefix(b"\xfe\xff").map_or_else(|| String::from_utf8(text.to_vec()).unwrap(), utf16));
            }
            codes if *is_text && !marks.contains(&true) => {
                for code in codes.as_chunks::<2>().0 {
                    out.push_str(map.get(code).map_or("?", String::as_str));
                }
            }
            _ if *is_text => {}
            b"Tf" => {
                let font = refers(resources, std::str::from_utf8(before(2)).unwrap()).unwrap();
                let entries = tokens(object(file, &refers(object(file, &font), "/ToUnicode").unwrap()));
                let entries: Vec<_> =
                    entries.split(|(_, word)| word == b"beginbfchar").skip(1).flat_map(|part| part.split(|(is_text, _)| !is_text).next()).collect();
                let pairs = entries.iter().flat_map(|part| part.as_chunks::<2>().0);
                map = pairs.map(|[(_, code), (_, text)]| (<[u8; 2]>::try_from(code.as_slice()).unwrap(), utf16(text))).collect();
            }
            b"BDC" => marks.push(before(2) == b"/ActualText"),
            b"BMC" => marks.push(false),
            b"EMC" => drop(marks.pop()),
            _ => {}
        }
    }
    out
}

/// What is copied out of each page of `file`.
fn copied_pages(file: &str) -> Vec<String> {
    let kids = file.split("/Kids").nth(1).unwrap().split(']').next().unwrap();
    let ids = kids.split(" 0 R").filter_map(|kid| kid.rsplit(|c: char| !c.is_ascii_digit()).next().filter(|id| !id.is_empty()));
    let page = |id: &str| {
        let page = object(file, id);
        let stream = object(file, &refers(page, "/Contents").unwrap());
        let resources = refers(page, "/Resources").map_or(page, |id| object(file, &id));
        copied_out(file, resources, stream.split_once("stream\n").unwrap().1)
    };
    ids.map(page).collect()
}

/// [`copied`] out of the text layer of the slide at `index`.
fn copied_from(p: &SlideFile, index: usize) -> String {
    copied(p, &kition_slide_render::place_slide(p, index, &RenderOpts::default()).texts)
}

/// The characters the fonts of slide `index`'s text layer say their glyphs are.
fn characters_in_the_file(p: &SlideFile, index: usize) -> Vec<char> {
    let file = text_layer_file(p, &kition_slide_render::place_slide(p, index, &RenderOpts::default()).texts);
    let maps = file.split("beginbfchar").skip(1).filter_map(|rest| rest.split("endbfchar").next());
    let texts = maps.flat_map(str::lines).filter_map(|line| line.rsplit_once('<')?.1.strip_suffix('>'));
    let mut found: Vec<char> = texts.filter_map(|hex| char::from_u32(u32::from_str_radix(hex, 16).ok()?)).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The text layer said what the file keeps for a field, cut by the lengths of what is drawn: page 13
/// read as the first two characters of the placeholder, and the words after a field as other letters.
#[test]
fn the_text_layer_says_the_slide_number_that_is_drawn() {
    for saved in ["<#>", "4", ""] {
        let mut p = with_box(13, vec![vec![run("Page "), number(saved), run(" of ten")]]);
        assert_eq!(said(&p, 12).concat(), "Page 13 of ten", "{saved:?}");
        assert_eq!(copied_from(&p, 12), "Page 13 of ten", "{saved:?}");
        let found = characters_in_the_file(&p, 12);
        assert_eq!(found, [' ', '1', '3', 'P', 'a', 'e', 'f', 'g', 'n', 'o', 't'], "{saved:?}");
        p.first_slide_number = 88;
        assert_eq!(said(&p, 12).concat(), "Page 100 of ten", "{saved:?}");
    }
    // A field alone, with nothing kept for it, is drawn too.
    assert_eq!(said(&with_box(10, vec![vec![number("")]]), 9), ["10"]);
}

/// A whole deck written as one file, whose pages share their fonts: each page has its own number, and
/// the cells of a table on one of them the words they show.
#[test]
fn the_text_layer_of_each_page_of_a_deck_is_what_its_slide_shows() {
    use kition_slide_model::{ShapeKind, table::Table};
    let mut p = slide_file(13);
    for (at, slide) in p.slides.iter_mut().enumerate() {
        let shapes = &mut Arc::make_mut(slide).shapes;
        shapes.clear();
        let runs = vec![run("Page "), number(if at % 2 == 0 { "<#>" } else { "4" }), run(" of the deck")];
        let paragraphs = vec![kition_slide_model::text::Paragraph { runs, ..Default::default() }];
        shapes.push(kition_slide_model::Shape {
            id: kition_slide_model::ShapeId(900),
            xfrm: Some(kition_slide_model::Xfrm::new(50.0, 50.0, 700.0, 100.0)),
            text: Some(TextBody { paragraphs, ..Default::default() }),
            ..Default::default()
        });
    }
    let mut table = Table::new(1, 3, 600.0, 40.0);
    for (column, text) in ["Q1", "Q2", "Q3"].into_iter().enumerate() {
        table.cell_mut(0, column).unwrap().text = TextBody::plain(text);
    }
    Arc::make_mut(&mut p.slides[3]).shapes.push(kition_slide_model::Shape {
        id: kition_slide_model::ShapeId(901),
        xfrm: Some(kition_slide_model::Xfrm::new(50.0, 200.0, 600.0, 40.0)),
        kind: ShapeKind::Table(table),
        ..Default::default()
    });
    let plain = krilla::Document::new_with(krilla::SerializeSettings { compress_content_streams: false, ..Default::default() });
    let file = String::from_utf8_lossy(&write(plain, &p, &PdfOptions { dpi: 36.0, ..Default::default() }).unwrap()).into_owned();
    let pages = copied_pages(&file);
    let shown = |at: usize| format!("Page {} of the deck{}", at + 1, if at == 3 { "Q1Q2Q3" } else { "" });
    assert_eq!(pages, (0..13).map(shown).collect::<Vec<_>>());
}

/// After a line break inside a paragraph, each letter was read as the one after it.
#[test]
fn the_text_layer_keeps_its_place_after_a_line_break() {
    let p = with_box(1, vec![vec![run("First"), kition_slide_model::text::Run::line_break(), run("second")], vec![run("Third")]]);
    assert_eq!(said(&p, 0), ["First", "second", "Third"]);
    assert_eq!(characters_in_the_file(&p, 0), ['F', 'T', 'c', 'd', 'e', 'h', 'i', 'n', 'o', 'r', 's', 't']);
}

/// Letters drawn as capitals are capitals in the text: a glyph has one text in the whole file, so
/// real capitals further on read as small letters.
#[test]
fn the_text_layer_has_the_capitals_that_are_drawn() {
    use kition_slide_model::text::Caps;
    for caps in [Caps::All, Caps::Small] {
        let mut small = run("quick fox");
        small.props.caps = Some(caps);
        let p = with_box(1, vec![vec![small], vec![run("QUICK FOX")]]);
        assert_eq!(said(&p, 0).concat().replace(' ', ""), "QUICKFOXQUICKFOX", "{caps:?}");
        assert!(characters_in_the_file(&p, 0).iter().all(|c| !c.is_lowercase()), "{caps:?}");
    }
}

/// A slide number in a table's cell is in the text layer as it is drawn.
#[test]
fn the_text_layer_has_the_slide_numbers_of_a_table() {
    use kition_slide_model::{ShapeKind, table::Table};
    let mut p = with_box(12, vec![]);
    let mut table = Table::new(1, 2, 300.0, 40.0);
    for (column, runs) in [vec![number("")], vec![run("No. "), number("<#>")]].into_iter().enumerate() {
        table.cell_mut(0, column).unwrap().text.paragraphs = vec![kition_slide_model::text::Paragraph { runs, ..Default::default() }];
    }
    let slide = Arc::make_mut(&mut p.slides[11]);
    slide.shapes[0].text = None;
    slide.shapes[0].kind = ShapeKind::Table(table);
    assert_eq!(said(&p, 11).concat(), "12No. 12");
    assert_eq!(characters_in_the_file(&p, 11), [' ', '.', '1', '2', 'N', 'o']);
}

/// A run with a ligature gave its first glyph all of its text, and a right-to-left one, whose glyphs
/// stand from right to left, each glyph another's letter.
#[test]
fn each_glyph_has_the_characters_it_draws() {
    let laid_out = |text: &str| {
        let p = with_box(1, vec![vec![run("Before")], vec![run(text)]]);
        kition_slide_render::place_slide(&p, 0, &RenderOpts::default()).texts.remove(0).layout
    };
    let mut layout = laid_out("office");
    let mut drawn = layout.runs[1].clone();
    assert_eq!(glyph_ranges(&drawn, &layout, &layout.shown[1]), [0..1, 1..2, 2..3, 3..4, 4..5, 5..6]);
    // One glyph for "ffi", then a letter drawn with two.
    layout.lines[1].cluster_heads = vec![0, 1, 1, 1, 4, 5];
    drawn.cells = vec![(0, 'o'), (1, 'f'), (4, 'c'), (4, 'c'), (5, 'e')];
    assert_eq!(glyph_ranges(&drawn, &layout, &layout.shown[1]), [0..1, 1..4, 4..5, 4..5, 5..6]);
    // Letters of two bytes from the right, from the third character of their paragraph on.
    let layout = laid_out("a \u{5D0}\u{5D1}\u{5D2}");
    drawn.chars = (2, 5);
    drawn.cells = vec![(4, '\u{5D2}'), (3, '\u{5D1}'), (2, '\u{5D0}')];
    assert_eq!(glyph_ranges(&drawn, &layout, &layout.shown[1]), [6..8, 4..6, 2..4]);
}

/// A mark in another style than its letter is drawn with the letter, and was in no glyph's text.
#[test]
fn a_mark_in_another_style_is_in_the_text_layer() {
    let mut mark = run("\u{301}");
    mark.props.bold = Some(true);
    let p = with_box(1, vec![vec![run("cafe"), mark, run(" noir")]]);
    assert_eq!(copied_from(&p, 0), "cafe\u{301} noir");
}

/// Each upright glyph is written on its own, and a letter drawn with two of them was there twice.
#[test]
fn a_letter_of_two_upright_glyphs_is_in_the_text_layer_once() {
    use kition_slide_model::text::TextDirection;
    let mut p = with_box(1, vec![vec![run("\u{FF21}\u{FF22}")]]);
    let body = Arc::make_mut(&mut p.slides[0]).shapes[0].text.as_mut().unwrap();
    body.direction = Some(TextDirection::EastAsianVertical);
    let mut texts = kition_slide_render::place_slide(&p, 0, &RenderOpts::default()).texts;
    assert_eq!(copied(&p, &texts), "\u{FF21}\u{FF22}");
    let drawn = texts[0].layout.runs.iter_mut().find(|run| run.upright).unwrap();
    drawn.glyphs.insert(1, drawn.glyphs[0]);
    drawn.cells.insert(1, drawn.cells[0]);
    assert_eq!(copied(&p, &texts), "\u{FF21}\u{FF22}");
}

/// A formula set in capitals is drawn as it is, and is in the text layer once, not for every font
/// and style it is drawn in.
#[test]
fn a_formula_is_in_the_text_layer_as_it_is_drawn() {
    use kition_slide_model::text::{Caps, Math, RunKind};
    let mut formula = run("x+1/2");
    formula.kind = RunKind::Math(Box::new(Math {
        omml: r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:f><m:num><m:r><m:t>x+1</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath>"#.into(),
        ..Default::default()
    }));
    formula.props.caps = Some(Caps::All);
    let mut word = run("so ");
    word.props.caps = Some(Caps::All);
    let p = with_box(1, vec![vec![word, formula]]);
    let parts = said(&p, 0);
    assert_eq!(parts[0], "SO ");
    assert!(parts.len() > 2 && parts[1..].iter().all(|part| part == "x+1/2"), "{parts:?}");
    assert_eq!(copied_from(&p, 0), "SO x+1/2");
}

/// A link after a slide number was looked for by the length of the text the file keeps for the
/// number, and went to the run before it or to none.
#[test]
fn a_link_after_a_slide_number_is_where_its_words_are() {
    use kition_slide_model::text::Hyperlink;
    for saved in ["<#>", ""] {
        let mut linked = run("next");
        linked.props.link = Some(Hyperlink::url("https://example.com/next"));
        let mut before = run("back");
        before.props.link = Some(Hyperlink::url("https://example.com/back"));
        let p = with_box(10, vec![vec![before, run(" "), number(saved), linked, run(" and more")]]);
        let links = kition_slide_render::place_slide(&p, 9, &RenderOpts::default()).links;
        let to: Vec<_> = links.iter().map(|l| l.link.action.clone()).collect();
        let url = |url: &str| ClickAction::Url { url: url.into() };
        assert_eq!(to, [url("https://example.com/back"), url("https://example.com/next")], "{saved:?}");
        assert!(links[1].rect.x0 > links[0].rect.x1 && links[1].rect.width() > 10.0, "{saved:?}");
    }
}

/// A link that starts where a line wraps was looked for on the line before, where it has no width.
#[test]
fn a_link_that_starts_a_wrapped_line_is_on_that_line() {
    use kition_slide_model::text::Hyperlink;
    // Words without spaces wrap between any two characters.
    let wide = |count: usize| run(&"\u{FF21}".repeat(count));
    let first = kition_slide_render::place_slide(&with_box(1, vec![vec![wide(200)]]), 0, &RenderOpts::default()).texts.remove(0).layout.lines[0].end;
    let mut linked = wide(3);
    linked.props.link = Some(Hyperlink::url("https://example.com/"));
    let placed = kition_slide_render::place_slide(&with_box(1, vec![vec![wide(first), linked]]), 0, &RenderOpts::default());
    let lines = &placed.texts[0].layout.lines;
    assert_eq!((lines.len(), lines[1].start), (2, first));
    assert_eq!(placed.links.len(), 1);
    let area = placed.links[0].rect;
    let second = (placed.texts[0].transform * kurbo::Point::new(0.0, lines[1].top)).y;
    assert!(area.width() > 10.0 && (area.y0 - second).abs() < 0.01, "on the second line, at {second}: {area:?}");
}

/// A link its list style gives a text is drawn as one, and was no link in the file.
#[test]
fn a_link_of_the_list_style_is_a_link() {
    use kition_slide_model::text::{Hyperlink, LevelStyle, RunProps};
    let mut p = with_box(1, vec![vec![run("Go there")]]);
    let link = Some(Hyperlink::url("https://example.com/"));
    let body = Arc::make_mut(&mut p.slides[0]).shapes[0].text.as_mut().unwrap();
    body.list_style.set(0, LevelStyle { run: RunProps { link, ..Default::default() }, ..Default::default() });
    let links = kition_slide_render::place_slide(&p, 0, &RenderOpts::default()).links;
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].link.action, ClickAction::Url { url: "https://example.com/".into() });
}

/// A bookmark has the title as the slide shows it.
#[test]
fn a_bookmark_has_the_slide_number_its_title_shows() {
    let mut p = slide_file(2);
    let title = Arc::make_mut(&mut p.slides[1]).shapes.first_mut().unwrap();
    title.text.as_mut().unwrap().paragraphs[0].runs = vec![run("Part "), number("<#>")];
    let file = export(&p, &opts(PageLayout::Slides)).unwrap();
    let file = String::from_utf8_lossy(&file);
    assert!(file.contains("(2. Part 2)"), "the second slide's bookmark");
}
