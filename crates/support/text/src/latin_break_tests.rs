use super::*;
use kition_slide_model::{LayoutType, SlideFile, Xfrm, defaults};

fn sample(text: &str, latin_break: Option<bool>, width: f64) -> (TextLayout, ParaShaped) {
    sample_in(SlideFile::default(), text, latin_break, width)
}

fn sample_in(mut pres: SlideFile, text: &str, latin_break: Option<bool>, width: f64) -> (TextLayout, ParaShaped) {
    let layout_id = defaults::layout_of_kind(&pres, LayoutType::TitleAndContent).unwrap();
    let mut slide = defaults::new_slide(&mut pres, layout_id);
    let mut shape = slide.shapes.remove(1);
    shape.xfrm = Some(Xfrm::new(0.0, 0.0, width, 400.0));
    let mut body = TextBody::plain(text);
    body.autofit = Some(Autofit::None);
    body.wrap = Some(true);
    body.insets[0] = Some(0.0);
    body.insets[2] = Some(0.0);
    let para = &mut body.paragraphs[0];
    para.props.bullet = Some(Bullet::None);
    para.props.align = Some(Align::Left);
    para.props.margin_left = Some(0.0);
    para.props.indent = Some(0.0);
    para.props.latin_line_break = latin_break;
    para.runs[0].props = RunProps { font_family: Some("Inter".into()), font_size: Some(24.0), ..Default::default() };
    shape.text = Some(body);
    slide.shapes = vec![shape.clone()];
    pres.slides = vec![Arc::new(slide)];
    let ctx = Ctx::for_slide(&pres, &pres.slides[0]).unwrap();
    let opts = Opts { rect: Rect::new(0.0, 0.0, width, 400.0), fields: &NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
    let body = shape.text.as_ref().unwrap();
    (layout(&ctx, &shape, body, &opts), shape_para(&ctx, &shape, body, 0, 1.0, &opts, None, false))
}

fn ranges(layout: &TextLayout) -> Vec<(usize, usize)> {
    layout.lines.iter().map(|line| (line.start, line.end)).collect()
}

#[test]
fn enabled_latin_wrapping_uses_available_space_inside_a_word() {
    let text = "AA BBBBBB";
    let (wide, _) = sample(text, None, 1000.0);
    let width = wide.lines[0].caret_x[5] + 0.1;
    let (enabled, _) = sample(text, Some(true), width);
    let (disabled, _) = sample(text, Some(false), width);
    let (absent, _) = sample(text, None, width);
    assert_eq!(enabled.lines[0].end, 5);
    assert_eq!(disabled.lines[0].end, 2);
    assert_eq!(ranges(&disabled), ranges(&absent));
    assert_eq!(enabled.lines[1].start, 5);
    let pos = Pos { para: 0, ch: 4 };
    let (x, top, bottom) = enabled.caret(pos).unwrap();
    assert_eq!(enabled.hit(Point::new(x, (top + bottom) / 2.0)), pos);
}

#[test]
fn enabled_latin_wrapping_preserves_graphemes_and_shaping_clusters() {
    let accent = char::from_u32(0x301).unwrap();
    let text = format!("AA e{accent}e{accent} office");
    let (_, shaped) = sample(&text, Some(true), 1000.0);
    assert!(shaped.cells.iter().enumerate().any(|(i, cell)| !cell.breakable(i)));
    // Sweep across cluster widths, including a combining sequence and any font ligature.
    for width in [40.0, 55.0, 70.0, 85.0, 100.0] {
        let (layout, _) = sample(&text, Some(true), width);
        for line in &layout.lines {
            for boundary in [line.start, line.end] {
                assert!(shaped.cells.get(boundary).is_none_or(|cell| cell.breakable(boundary)), "boundary {boundary}");
            }
        }
    }
}

#[test]
fn latin_wrapping_does_not_add_breaks_inside_other_scripts_or_at_word_joiners() {
    let greek: String = [0x391, 0x392, 0x393, 0x394, 0x395, 0x396].into_iter().map(|cp| char::from_u32(cp).unwrap()).collect();
    let joiner = char::from_u32(0x2060).unwrap();
    for text in [format!("AA {greek}"), format!("AA B{joiner}B")] {
        let (wide, _) = sample(&text, None, 1000.0);
        let width = wide.lines[0].caret_x[4] + 0.1;
        let (enabled, _) = sample(&text, Some(true), width);
        let (disabled, _) = sample(&text, Some(false), width);
        assert_eq!(ranges(&enabled), ranges(&disabled));
    }
}

#[test]
fn dotted_latin_tokens_stay_whole_when_they_fit() {
    for text in [".kfilm / .kmotion / .kscene / .dxf", "north/pier/.dxf"] {
        let (wide, _) = sample(text, None, 1000.);
        let start = text.find(".dxf").unwrap();
        let width = wide.lines[0].caret_x[start + 3] + 0.1;
        for setting in [None, Some(false), Some(true)] {
            let (wrapped, _) = sample(text, setting, width);
            assert_eq!(wrapped.lines[1].start, start, "{text} {setting:?}");
        }
    }
}

#[test]
fn cjk_wrap_measures_the_full_stop_inside_the_line() {
    let text = "\u{6267}\u{884c}\u{5177}\u{4f53}\u{4fee}\u{6539}\u{3002}\u{518d}\u{4fdd}\u{5b58}\u{4e0e}\u{5bfc}\u{51fa}\u{3002}";
    let (wide, _) = sample(text, None, 1000.);
    let width = wide.lines[0].caret_x[6] + 0.1;
    let (wrapped, _) = sample(text, None, width);
    for line in wrapped.lines {
        assert!(line.extent.1 <= width + 0.01);
        assert_ne!(text.chars().nth(line.start), Some('\u{3002}'));
    }
}

#[test]
fn cjk_wrap_prefers_the_clause_to_a_partial_word() {
    let text =
        "\u{4ece}\u{4e00}\u{4e2a}\u{76ee}\u{6807}\u{ff0c}\u{5230}\u{4e00}\u{4efd}\u{53ef}\u{7ee7}\u{7eed}\u{6253}\u{78e8}\u{7684}\u{4f5c}\u{54c1}";
    let (wide, _) = sample(text, None, 1000.);
    let (wrapped, _) = sample(text, None, wide.lines[0].caret_x[13] + 0.1);
    assert_eq!(ranges(&wrapped), [(0, 6), (6, 17)]);
}

#[test]
fn cjk_wrap_leaves_content_with_final_punctuation() {
    let text = "\u{68c0}\u{67e5}\u{5bf9}\u{8c61}\u{548c}\u{5df2}\u{6709}\u{5185}\u{5bb9}\u{ff0c}\u{8c03}\u{6574}\u{98ce}\u{683c}\u{3002}";
    let (wide, _) = sample(text, None, 1000.);
    let width = wide.lines[0].caret_x[13] + 0.1;
    let (wrapped, _) = sample(text, None, width);
    let tail = wrapped.lines.last().unwrap();
    assert!(text.chars().skip(tail.start).filter(|c| c.is_alphanumeric()).count() >= 3);
}

#[test]
fn cjk_wrap_keeps_dictionary_words_together() {
    for word in ["\u{6253}\u{78e8}", "\u{98ce}\u{683c}", "\u{8bca}\u{65ad}", "\u{4ea4}\u{4ed8}"] {
        let text = format!("\u{68c0}\u{67e5}{word}\u{662f}\u{5426}\u{6b63}\u{786e}");
        let (wide, _) = sample(&text, None, 1000.);
        let (wrapped, _) = sample(&text, None, wide.lines[0].caret_x[3] + 0.1);
        assert_eq!(wrapped.lines[0].end, 2, "{word}");
    }
}

#[test]
fn cjk_wrap_keeps_audience_together_before_a_list_separator() {
    let text = "\u{8bf4}\u{660e}\u{53d7}\u{4f17}\u{3001}\u{7d20}\u{6750}";
    let (wide, _) = sample(text, None, 1000.);
    let (wrapped, _) = sample(text, None, wide.lines[0].caret_x[3] + 0.1);
    assert_eq!(wrapped.lines[0].end, 2);
}

#[test]
fn cjk_wrap_keeps_audience_tailoring_out_of_longer_dictionary_words() {
    let text = "\u{63a5}\u{53d7}\u{4f17}\u{591a}";
    assert_eq!(word_boundaries(text).collect::<Vec<_>>(), [0, 6, 12]);
}

#[test]
fn cjk_dictionary_coverage() {
    let japanese = "\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}\u{4e16}\u{754c}";
    assert_eq!(word_boundaries(japanese).collect::<Vec<_>>(), [0, 15, 21]);
    let thai = "\u{e17}\u{e38}\u{e01}\u{e2a}\u{e2d}\u{e07}\u{e2a}\u{e31}\u{e1b}\u{e14}\u{e32}\u{e2b}\u{e4c}";
    assert_eq!(word_boundaries(thai).collect::<Vec<_>>(), [0, thai.len()]);
}

#[test]
fn cjk_text_whose_styles_say_how_lines_break_fills_each_line() {
    let text =
        "\u{4ece}\u{4e00}\u{4e2a}\u{76ee}\u{6807}\u{ff0c}\u{5230}\u{4e00}\u{4efd}\u{53ef}\u{7ee7}\u{7eed}\u{6253}\u{78e8}\u{7684}\u{4f5c}\u{54c1}";
    let deck = |line_break| {
        let mut pres = SlideFile::default();
        let mut level = pres.default_text_style.level(0).cloned().unwrap_or_default();
        level.para.east_asian_line_break = line_break;
        pres.default_text_style.set(0, level);
        pres
    };
    let (wide, _) = sample(text, None, 1000.);
    let width = wide.lines[0].caret_x[13] + 0.1;
    // Another program's deck gives the property in its own defaults, as true or as false.
    for said in [true, false] {
        let (wrapped, _) = sample_in(deck(Some(said)), text, None, width);
        assert_eq!(ranges(&wrapped), [(0, 13), (13, 17)], "{said}");
    }
    let (wrapped, _) = sample_in(deck(None), text, None, width);
    assert_eq!(ranges(&wrapped), [(0, 6), (6, 17)]);
}

#[test]
fn chinese_marks_stay_with_their_text_and_quotation_marks_part_from_it() {
    // The characters a line may start at.
    let starts = |text: &str| -> Vec<usize> { break_opportunities(text).0.iter().enumerate().filter_map(|(i, a)| a.then_some(i)).collect() };
    // At an opening quotation mark and after a closing one.
    assert_eq!(starts("\u{4e00}\u{201c}\u{4e8c}\u{4e09}\u{201d}\u{56db}"), [1, 3, 5, 6]);
    assert_eq!(starts("\u{4e00}\u{201c}\u{4e8c}\u{201d}\u{ff0c}\u{56db}"), [1, 5, 6]);
    // Not at a wave, a dash or a middle dot, and not after an opening bracket.
    for mark in ["\u{ff5e}", "\u{2014}\u{2014}"] {
        let n = mark.chars().count();
        assert_eq!(starts(&format!("\u{4e00}\u{4e8c}{mark}\u{4e09}")), [1, 2 + n, 3 + n], "{mark}");
    }
    assert_eq!(starts("\u{4e00}\u{b7}\u{4e8c}\u{4e09}"), [3, 4]);
    assert_eq!(starts("\u{4e00}\u{ff08}\n\u{4e8c}"), [1, 3, 4]);
    // Latin text has the Unicode rules alone.
    assert_eq!((starts("a %b"), starts("\u{4e00} %b")), (vec![2, 4], vec![4]));
    // And the lines follow.
    let deck = || {
        let mut pres = SlideFile::default();
        let mut level = pres.default_text_style.level(0).cloned().unwrap_or_default();
        level.para.east_asian_line_break = Some(true);
        pres.default_text_style.set(0, level);
        pres
    };
    let text = "\u{4e00}\u{4e8c}\u{4e09}\u{ff5e}\u{56db}\u{4e94}";
    let width = sample_in(deck(), text, None, 1000.0).0.lines[0].caret_x[3] + 0.1;
    assert_eq!(ranges(&sample_in(deck(), text, None, width).0), [(0, 2), (2, 5), (5, 6)]);
}
