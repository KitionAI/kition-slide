use super::*;
use crate::resolve::Ctx;
use kition_slide_color::SchemeExt;

#[test]
fn new_slide_file_is_valid() {
    let p = SlideFile::default();
    assert_eq!(p.slides.len(), 1);
    assert_eq!(p.masters.len(), 1);
    assert_eq!(p.masters[0].layouts.len(), 11);
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let s = &p.slides[0];
    let (m, l) = p.master_for(s).unwrap();
    assert_eq!(l.unwrap().kind, LayoutType::Title);
    assert_eq!(m.theme.name, "Kition Slide");
    // Title slide has a centred title and a subtitle.
    let kinds: Vec<_> = s.shapes.iter().filter_map(|x| x.ph_type()).collect();
    assert_eq!(kinds, vec![PhType::CtrTitle, PhType::SubTitle]);
}

#[test]
fn placeholder_inherits_position_and_styles() {
    let p = SlideFile::default();
    let s = &p.slides[0];
    let ctx = Ctx::for_slide(&p, s).unwrap();
    let title = &s.shapes[0];
    let x = resolve::xfrm(&ctx, title);
    assert!((x.x - 120.0).abs() < 1e-9 && (x.width - 720.0).abs() < 1e-9);
    let lvl = resolve::level_style(&ctx, title, 0);
    assert_eq!(lvl.run.font_size, Some(60.0)); // layout overrides the master's 44
    assert_eq!(lvl.para.align, Some(text::Align::Center));
    assert_eq!(resolve::font_family(&ctx, &lvl.run), "Inter");
    let body = resolve::body(&ctx, title);
    assert_eq!(body.vertical_align, Some(text::VerticalAlign::Bottom));
}

#[test]
fn body_levels_from_master() {
    let mut p = SlideFile::default();
    let lay = defaults::layout_of_kind(&p, LayoutType::TitleAndContent).unwrap();
    let s = defaults::new_slide(&mut p, lay);
    let ctx = Ctx::for_slide(&p, &s).unwrap();
    let body = &s.shapes[1];
    assert_eq!(body.ph_type(), Some(PhType::Obj));
    let l0 = resolve::level_style(&ctx, body, 0);
    let l1 = resolve::level_style(&ctx, body, 1);
    assert_eq!(l0.run.font_size, Some(28.0));
    assert_eq!(l1.run.font_size, Some(24.0));
    assert!(matches!(l0.para.bullet, Some(text::Bullet::Char { .. })));
}

#[test]
fn shape_style_fill_resolves_through_theme() {
    let p = SlideFile::default();
    let s = &p.slides[0];
    let ctx = Ctx::for_slide(&p, s).unwrap();
    let sh =
        Shape { style: Some(crate::style::accent_style(SchemeSlot::Accent1)), xfrm: Some(Xfrm::new(0.0, 0.0, 10.0, 10.0)), ..Default::default() };
    let (f, ph) = resolve::fill(&ctx, &sh);
    let Some(Fill::Solid(color)) = f else { panic!("expected solid") };
    assert_eq!(ctx.color(&color, ph), p.masters[0].theme.colors.rgba(SchemeSlot::Accent1));
    let (l, ph) = resolve::line(&ctx, &sh);
    assert!(l.width.is_some());
    assert!(ph.is_some());
}

#[test]
fn serde_roundtrip() {
    let p = SlideFile::default();
    let j = serde_json::to_string(&p).unwrap();
    let q: SlideFile = serde_json::from_str(&j).unwrap();
    assert_eq!(p, q);
    // Unknown and missing fields are tolerated.
    let q: SlideFile = serde_json::from_str(r#"{"slides":[],"zzz":1}"#).unwrap();
    assert!(q.slides.is_empty());
}

#[test]
fn ids_are_unique_and_fix_next_id() {
    let mut p = SlideFile::default();
    let a = p.alloc_id();
    let b = p.alloc_id();
    assert!(b > a);
    p.next_id = 0;
    p.fix_next_id();
    assert!(p.next_id >= b.min(p.next_id));
    let c = p.alloc_id();
    let mut all = vec![];
    for s in &p.slides {
        all.push(s.id.0);
        walk(&s.shapes, &mut |sh, _| all.push(sh.id.0));
    }
    assert!(!all.contains(&c));
}

#[test]
fn group_find_and_walk() {
    let child = Shape { id: ShapeId(900), ..Default::default() };
    let g = Shape { id: ShapeId(901), kind: ShapeKind::Group { children: vec![child], child: Xfrm::new(0.0, 0.0, 1.0, 1.0) }, ..Default::default() };
    let mut slide = Slide { shapes: vec![g], ..Default::default() };
    assert!(slide.shape(ShapeId(900)).is_some());
    assert!(slide.shape_mut(ShapeId(900)).is_some());
    let mut n = 0;
    walk(&slide.shapes, &mut |_, _| n += 1);
    assert_eq!(n, 2);
}

#[test]
fn text_body_helpers() {
    let mut t = TextBody::plain("Hello\nWorld");
    assert_eq!(t.text(), "Hello\nWorld");
    assert_eq!(t.char_len(), 11);
    t.paragraphs[0].runs.push(Run::new(" there"));
    t.paragraphs[0].normalize();
    assert_eq!(t.paragraphs[0].runs.len(), 1);
    assert_eq!(t.paragraphs[0].text(), "Hello there");
}

#[test]
fn builtin_themes_have_distinct_names() {
    let t = theme::builtin_themes();
    let mut names: Vec<_> = t.iter().map(|t| t.name.clone()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), t.len());
    assert!(t.len() >= 8);
}

#[test]
fn four_by_three_master_scales() {
    let p = defaults::blank_slide_file(defaults::STANDARD, theme::default_theme(), true);
    let m = &p.masters[0];
    let title = m.shapes.iter().find(|s| s.ph_type() == Some(PhType::Title)).unwrap();
    let x = title.xfrm.unwrap();
    assert!(x.x + x.width <= 720.0 + 1e-6);
}

#[test]
fn hyperlinked_runs_take_the_theme_hyperlink_look() {
    use crate::text::{Action, Hyperlink, Paragraph, RunProps, Underline};
    let p = SlideFile::default();
    let s = &p.slides[0];
    let ctx = Ctx::for_slide(&p, s).unwrap();
    let title = &s.shapes[0];
    let para = Paragraph::default();
    let link = Some(Hyperlink { action: Action::Url { url: "https://example.org".into() }, tooltip: String::new(), highlight_click: false });
    let hlink = Some(Fill::solid(Color::theme(SchemeSlot::Hyperlink)));
    // The title's master style colours its text tx1; a link is hlink and underlined instead.
    assert_eq!(resolve::run(&ctx, title, &para, &RunProps::default()).fill, Some(Fill::solid(Color::theme(SchemeSlot::Text1))));
    let r = resolve::run(&ctx, title, &para, &RunProps { link: link.clone(), ..Default::default() });
    assert_eq!((r.fill, r.underline), (hlink.clone(), Some(Underline::Single)));
    assert_eq!(ctx.color(&Color::theme(SchemeSlot::Hyperlink), None), p.masters[0].theme.colors.rgba(SchemeSlot::Hyperlink));
    // A slide link looks the same.
    let slide = Some(Hyperlink { action: crate::text::slide_action(s.id), tooltip: String::new(), highlight_click: false });
    assert_eq!(resolve::run(&ctx, title, &para, &RunProps { link: slide, ..Default::default() }).fill, hlink);
    // The run's own colour and underline win; u="none" removes the underline.
    let red = Some(Fill::solid(Color::from(kition_slide_color::Rgba::rgb(255, 0, 0))));
    let own = RunProps { link: link.clone(), fill: red.clone(), underline: Some(Underline::None), ..Default::default() };
    let r = resolve::run(&ctx, title, &para, &own);
    assert_eq!((r.fill, r.underline), (red, Some(Underline::None)));
    let dbl = resolve::run(&ctx, title, &para, &RunProps { link, underline: Some(Underline::Double), ..Default::default() });
    assert_eq!((dbl.fill, dbl.underline), (hlink, Some(Underline::Double)));
}

#[test]
fn shapes_fingerprint_ignores_ids_but_not_edits() {
    let mut a = Shape { id: ShapeId(5), name: "Box".into(), text: Some(text::TextBody::plain("Kept")), ..Default::default() };
    let before = shapes_fingerprint(std::slice::from_ref(&a), &[]);
    a.id = ShapeId(99);
    assert_eq!(shapes_fingerprint(std::slice::from_ref(&a), &[]), before, "ids are renumbered on reading");
    a.text = Some(text::TextBody::plain("Edited"));
    assert_ne!(shapes_fingerprint(std::slice::from_ref(&a), &[]), before, "an edit shows");
}

#[test]
fn a_show_goes_through_what_is_set_up_for_it_without_the_hidden_slides() {
    let slides = (1..=5).map(|id| std::sync::Arc::new(Slide { id: SlideId(id), hidden: id == 3, ..Default::default() })).collect();
    let mut p = SlideFile { slides, ..Default::default() };
    assert_eq!(p.show_order(), [0, 1, 3, 4]);
    p.show.range = Some((2, 4));
    assert_eq!(p.show_order(), [1, 3]);
    p.show.range = Some((3, 3));
    assert_eq!(p.show_order(), [0, 1, 3, 4], "a range of hidden slides is no range");
    p.custom_shows = vec![CustomShow { name: "Short".into(), slides: [5, 1, 3, 9, 1].map(SlideId).to_vec() }];
    p.show.custom_show = Some("Short".into());
    assert_eq!(p.show_order(), [4, 0, 0], "in its own order, a slide as often as it is in it");
    p.show.custom_show = Some("Gone".into());
    p.show.range = None;
    assert_eq!(p.show_order(), [0, 1, 3, 4]);
}
