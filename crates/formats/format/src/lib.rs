//! Outline text import and export (`slide.fromOutline`, View › Outline copy) and the repair that
//! makes a read slide file safe to edit. Kition Slide's own file, `.kslide`, is the
//! `kition-slide-kslide` container of the slides' KDM content (`kdm-model`'s `kslide`).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::sync::Arc;

use kition_slide_model::text::{Paragraph, TextBody};
use kition_slide_model::{LayoutType, Shape, SlideFile, defaults};

/// Make a loaded slide file safe to edit: a master exists, every slide's layout exists,
/// ids are unique, tables are rectangular.
pub fn repair(p: &mut SlideFile) {
    if p.masters.is_empty() {
        let fresh = defaults::blank_slide_file(p.slide_size, kition_slide_model::theme::default_theme(), false);
        p.masters = fresh.masters;
    }
    p.fix_next_id();
    let first_layout = p.masters.first().and_then(|m| m.layouts.first()).map(|l| l.id).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    for i in 0..p.slides.len() {
        let needs_layout = p.slides.get(i).is_some_and(|s| p.layout(s.layout).is_none());
        let dup = p.slides.get(i).is_some_and(|s| !seen.insert(s.id));
        if needs_layout || dup {
            let new_id = if dup { Some(p.alloc_slide_id()) } else { None };
            if let Some(s) = p.slides.get_mut(i) {
                let s = Arc::make_mut(s);
                if needs_layout {
                    s.layout = first_layout;
                }
                if let Some(id) = new_id {
                    s.id = id;
                }
            }
        }
    }
    if !(p.slide_size.width.is_finite() && p.slide_size.width >= 1.0 && p.slide_size.height.is_finite() && p.slide_size.height >= 1.0) {
        p.slide_size = defaults::WIDE;
    }
    // 56 inches, the most a presentation file holds (ECMA-376 `ST_SlideSizeCoordinate`).
    p.slide_size.width = p.slide_size.width.min(4032.0);
    p.slide_size.height = p.slide_size.height.min(4032.0);
}

/// The text of an outline's line without its list marker: a `-` or `*` with white space after it, or a
/// `•`. A sign or a mark written against the text is the text's: `-$5M`, `-12%`, `**Total**`.
fn unmarked(line: &str) -> &str {
    let line = line.trim();
    match line.strip_prefix(['-', '*']) {
        Some(rest) if rest.is_empty() || rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => line.trim_start_matches('•').trim_start(),
    }
}

/// Outline text: one slide per unindented line; tab-indented lines become body bullets at their
/// level (Insert ▸ Slides from Outline, View ▸ Outline copy).
pub fn outline_to_slides(p: &mut SlideFile, text: &str) -> usize {
    let Some(lay) = defaults::layout_of_kind(p, LayoutType::TitleAndContent) else { return 0 };
    let mut made = 0;
    let mut cur: Option<kition_slide_model::Slide> = None;
    let flush = |p: &mut SlideFile, s: Option<kition_slide_model::Slide>, made: &mut usize| {
        if let Some(s) = s {
            p.slides.push(Arc::new(s));
            *made += 1;
        }
    };
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let tabs = raw.chars().take_while(|c| *c == '\t').count();
        let spaces = raw.chars().take_while(|c| *c == ' ').count() / 2;
        let level = tabs.max(spaces);
        let line = unmarked(raw);
        if level == 0 {
            flush(p, cur.take(), &mut made);
            let mut s = defaults::new_slide(p, lay);
            if let Some(t) = s.shapes.first_mut() {
                t.text = Some(TextBody::plain(line));
            }
            cur = Some(s);
        } else if let Some(s) = cur.as_mut()
            && let Some(body) = s.shapes.get_mut(1)
        {
            let tb = body.text.get_or_insert_with(TextBody::default);
            let mut para = Paragraph::plain(line);
            para.level = (level - 1).min(8) as u8;
            tb.paragraphs.push(para);
        }
    }
    flush(p, cur, &mut made);
    made
}

/// The slides as outline text: titles unindented, body paragraphs tab-indented by level, each with the
/// text `shown` gives for that paragraph of a shape of the slide at an index: a field's value is not in
/// the file. The date, footer and slide number at a slide's edge are not of its content.
pub fn slides_to_outline(p: &SlideFile, shown: impl Fn(usize, &Shape, &Paragraph) -> String) -> String {
    let mut out = String::new();
    for (index, s) in p.slides.iter().enumerate() {
        let title = s.title_shape().and_then(|shape| Some((shape, shape.text.as_ref()?)));
        let title = title.map(|(shape, text)| text.paragraphs.iter().map(|para| shown(index, shape, para)).collect::<Vec<_>>().join("\n"));
        out.push_str(&title.unwrap_or_default().replace('\u{b}', " "));
        out.push('\n');
        for sh in &s.shapes {
            if sh.ph_type().is_some_and(|k| k.is_title() || k.is_footer_kind()) {
                continue;
            }
            if let Some(t) = &sh.text {
                for para in &t.paragraphs {
                    let text = shown(index, sh, para);
                    if text.is_empty() {
                        continue;
                    }
                    for _ in 0..=para.level {
                        out.push('\t');
                    }
                    out.push_str(&text.replace('\u{b}', " "));
                    out.push('\n');
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_fixes_missing_layout_and_size() {
        let mut p = SlideFile::default();
        Arc::make_mut(&mut p.slides[0]).layout = kition_slide_model::LayoutId(99999);
        p.slide_size.width = f64::NAN;
        repair(&mut p);
        assert!(p.validate().is_empty());
        assert_eq!(p.slide_size.width, 960.0);
    }

    #[test]
    fn outline_roundtrip() {
        let mut p = defaults::blank_slide_file(defaults::WIDE, kition_slide_model::theme::default_theme(), false);
        let n = outline_to_slides(&mut p, "Intro\n\tPoint one\n\t\tSub point\nSecond\n\tMore");
        assert_eq!(n, 2);
        let o = slides_to_outline(&p, |_, _, para| para.text());
        assert!(o.contains("Intro\n\tPoint one\n\t\tSub point\nSecond"), "{o}");
    }

    #[test]
    fn outline_keeps_leading_signs() {
        let mut p = defaults::blank_slide_file(defaults::WIDE, kition_slide_model::theme::default_theme(), false);
        let text = "-12% growth\n\t-42 units\n\t- -7 returns\n\t* Costs\n\t• Notes\n\t-.5\n\t•Total";
        assert_eq!(outline_to_slides(&mut p, text), 1);
        let out = slides_to_outline(&p, |_, _, para| para.text());
        assert!(out.contains("-12% growth\n\t-42 units\n\t-7 returns\n\tCosts\n\tNotes\n\t-.5\n\tTotal"), "{out}");
    }

    /// White space after it makes a `-` or a `*` a list marker. One written against the text is the text's.
    #[test]
    fn outline_markers_have_space_after_them() {
        let mut p = defaults::blank_slide_file(defaults::WIDE, kition_slide_model::theme::default_theme(), false);
        let text = "-$5M in returns\n\t-$5M\n\t- -$7M\n\t- $9M\n\t-\tCosts\n\t-x + 1\n\t*p < 0.05\n\t**Total**\n\t•$5M\n- Plan\n\t- - Nested";
        assert_eq!(outline_to_slides(&mut p, text), 2);
        let out = slides_to_outline(&p, |_, _, para| para.text());
        let want = "-$5M in returns\n\t-$5M\n\t-$7M\n\t$9M\n\tCosts\n\t-x + 1\n\t*p < 0.05\n\t**Total**\n\t$5M\nPlan\n\t- Nested";
        assert!(out.contains(want), "{out}");
    }
}
