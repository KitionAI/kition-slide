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
    let pages = plan(&p, &opts(PageLayout::Notes), &[0, 1]);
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
        let pages = plan(&p, &opts(PageLayout::Notes), &[0, 1]);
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
    let pages = plan(&p, &opts(PageLayout::Notes), &[0, 1, 0, 1, 0]);
    let parts: Vec<&NotesPart> = pages.iter().filter_map(|page| page.notes.as_ref()).collect();
    let of = |slide: usize| parts.iter().filter(move |part| part.slide == slide);
    for slide in [0, 1] {
        let first = of(slide).next().unwrap();
        assert!(of(slide).all(|part| Rc::ptr_eq(&part.text, &first.text) && Rc::ptr_eq(&part.paragraphs, &first.paragraphs)));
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
        assert_eq!(copies[0].paragraphs[run.para].between(run.chars), said);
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
    let placed = kition_slide_render::place_slide(&p, 0);
    let pt = placed.texts.first().unwrap();
    let glyphs: Vec<_> = pt.layout.runs.iter().filter(|r| r.upright).flat_map(|r| &r.glyphs).collect();
    assert_eq!(glyphs.len(), 2);
    let options = opts(PageLayout::Slides);
    let mut exporter = Exporter { pres: &p, opts: &options, fonts: HashMap::new() };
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
