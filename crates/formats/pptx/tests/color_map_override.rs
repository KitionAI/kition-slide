//! A slide or layout with its own colour mapping (`a:overrideClrMapping`) shows its colours through
//! it and is written with it.

mod common;

use common::{repack, text};
use kition_slide_model::resolve::Ctx;
use kition_slide_model::{Color, Rgba, SchemeSlot, SlideFile};

const SLIDE: &str = "ppt/slides/slide1.xml";
const LAYOUT: &str = "ppt/slideLayouts/slideLayout1.xml";
/// Light text on a dark background, with the last two accents swapped.
const DARK: &str = r#"<a:overrideClrMapping bg1="dk1" tx1="lt1" bg2="dk2" tx2="lt2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent6" accent6="accent5" hlink="hlink" folHlink="folHlink"/>"#;

fn deck() -> Vec<u8> {
    let mut p = SlideFile::default();
    let mut second = p.slides[0].as_ref().clone();
    second.id = kition_slide_model::SlideId(p.alloc_id());
    p.slides.push(second.into());
    kition_slide_pptx::export(&p).unwrap()
}

fn with_override(bytes: &[u8], part: &str) -> Vec<u8> {
    repack(bytes, |parts| {
        let (_, data) = parts.iter_mut().find(|(name, _)| name == part).unwrap();
        let xml = String::from_utf8(data.clone()).unwrap();
        assert!(xml.contains("<a:masterClrMapping/>"));
        *data = xml.replace("<a:masterClrMapping/>", DARK).into_bytes();
    })
}

fn background(p: &SlideFile, slide: usize) -> Rgba {
    Ctx::for_slide(p, &p.slides[slide]).unwrap().color(&Color::theme(SchemeSlot::Background1), None)
}

/// The attributes of the mapping in `part`.
fn mapping(bytes: &[u8], part: &str) -> Option<Vec<String>> {
    let xml = text(bytes, part);
    let (_, tag) = xml.split_once("<a:overrideClrMapping ")?;
    let (attrs, _) = tag.split_once("/>")?;
    Some(attrs.split_whitespace().filter(|attr| !attr.starts_with("xmlns")).map(String::from).collect())
}

#[test]
fn a_slide_keeps_and_uses_its_own_colour_mapping() {
    let bytes = with_override(&deck(), SLIDE);
    let p = kition_slide_pptx::import(&bytes).unwrap();
    let (light, dark) = (background(&p, 1), background(&p, 0));
    assert_ne!(light, dark, "the slide's background is its mapping's dark colour");
    assert_eq!(dark, Ctx::for_slide(&p, &p.slides[1]).unwrap().color(&Color::theme(SchemeSlot::Text1), None));

    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_eq!(mapping(&saved, SLIDE), mapping(&bytes, SLIDE));
    assert!(mapping(&saved, SLIDE).is_some());
    let again = kition_slide_pptx::import(&saved).unwrap();
    assert_eq!(again.slides, p.slides);
}

#[test]
fn a_layout_keeps_its_own_colour_mapping_and_its_slides_use_it() {
    let bytes = with_override(&deck(), LAYOUT);
    let p = kition_slide_pptx::import(&bytes).unwrap();
    let master = &p.masters[0];
    let layout = &master.layouts[0];
    let used = p.slides.iter().filter(|s| s.layout == layout.id).count();
    assert_eq!(used, 2);
    let of_master = Ctx::for_master(&p, master).color(&Color::theme(SchemeSlot::Background1), None);
    let of_layout = Ctx::for_layout(&p, master, layout).color(&Color::theme(SchemeSlot::Background1), None);
    assert_ne!(of_master, of_layout);
    assert_eq!(background(&p, 0), of_layout);

    let saved = kition_slide_pptx::export(&p).unwrap();
    assert_eq!(mapping(&saved, LAYOUT), mapping(&bytes, LAYOUT));
    assert_eq!(kition_slide_pptx::import(&saved).unwrap().masters, p.masters);
}

/// Every entry of the mapping counts, each looked up in the master's own scheme: with the
/// background given the first accent and the first accent the third, what is drawn in the first
/// accent stands out from the background, and is no invisible shape in the same colour.
#[test]
fn a_colour_mapping_maps_the_accents_and_links_too() {
    let p = kition_slide_pptx::import(&with_override(&deck(), SLIDE)).unwrap();
    let of = |ctx: &Ctx, slot| ctx.color(&Color::theme(slot), None);
    let (own, masters) = (Ctx::for_slide(&p, &p.slides[0]).unwrap(), Ctx::for_slide(&p, &p.slides[1]).unwrap());
    assert_ne!(of(&masters, SchemeSlot::Accent5), of(&masters, SchemeSlot::Accent6));
    assert_eq!(of(&own, SchemeSlot::Accent5), of(&masters, SchemeSlot::Accent6), "the last two are swapped");
    assert_eq!(of(&own, SchemeSlot::Accent6), of(&masters, SchemeSlot::Accent5), "the last two are swapped");
    assert_eq!(of(&own.of_master(), SchemeSlot::Accent5), of(&masters, SchemeSlot::Accent6), "in the master's drawings on it too");
    assert_eq!(of(&own, SchemeSlot::Dark1), of(&masters, SchemeSlot::Dark1), "dk1 names itself");

    let mapping = DARK
        .replace("bg1=\"dk1\"", "bg1=\"accent1\"")
        .replace("accent1=\"accent1\"", "accent1=\"accent3\"")
        .replace(" hlink=\"hlink\"", " hlink=\"accent2\"");
    let bytes = repack(&with_override(&deck(), SLIDE), |parts| {
        let (_, data) = parts.iter_mut().find(|(name, _)| name == SLIDE).unwrap();
        *data = String::from_utf8(data.clone()).unwrap().replace(DARK, &mapping).into_bytes();
    });
    let p = kition_slide_pptx::import(&bytes).unwrap();
    let own = Ctx::for_slide(&p, &p.slides[0]).unwrap();
    assert_eq!(of(&own, SchemeSlot::Background1), of(&masters, SchemeSlot::Accent1));
    assert_eq!(of(&own, SchemeSlot::Accent1), of(&masters, SchemeSlot::Accent3));
    assert_ne!(of(&own, SchemeSlot::Accent1), of(&own, SchemeSlot::Background1));
    assert_eq!(of(&own, SchemeSlot::Hyperlink), of(&masters, SchemeSlot::Accent2));
}

/// The extensions kept in the same field stay beside the mapping, and are not taken for one.
#[test]
fn a_colour_mapping_and_extensions_are_kept_together() {
    const EXT: &str = r#"<p:extLst><p:ext uri="{BB962C8B-B14F-4D97-AF65-F5344CB8AC3E}"><p14:creationId xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" val="77"/></p:ext></p:extLst>"#;
    for part in [SLIDE, LAYOUT] {
        let with_ext = |bytes: &[u8]| {
            repack(bytes, |parts| {
                let (_, data) = parts.iter_mut().find(|(name, _)| name == part).unwrap();
                let xml = String::from_utf8(data.clone()).unwrap();
                let end = if part == SLIDE { "</p:sld>" } else { "</p:sldLayout>" };
                let from = xml.find("<p:extLst>").unwrap_or_else(|| xml.find(end).unwrap());
                *data = format!("{}{EXT}{end}", &xml[..from]).into_bytes();
            })
        };
        let plain = with_ext(&deck());
        let saved = kition_slide_pptx::export(&kition_slide_pptx::import(&plain).unwrap()).unwrap();
        assert!(text(&saved, part).contains("val=\"77\""), "{part}");
        assert_eq!(mapping(&saved, part), None, "{part}");

        let both = with_ext(&with_override(&deck(), part));
        let saved = kition_slide_pptx::export(&kition_slide_pptx::import(&both).unwrap()).unwrap();
        assert!(text(&saved, part).contains("val=\"77\""), "{part}");
        assert!(mapping(&saved, part).is_some(), "{part}");
    }
}
