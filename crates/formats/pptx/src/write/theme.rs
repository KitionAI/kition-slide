//! Theme parts.

use kition_slide_color::SchemeSlot;
use kition_slide_model::style::{Color, ColorBase, Effects, Fill};
use kition_slide_model::theme::{FontSet, Theme, default_format};

use super::{Exp, Out, dml};
use crate::opc::{NS_A, NS_R};
use crate::xml::{A, W};

fn font_set(w: &mut W, tag: &str, f: &FontSet) {
    w.open0(tag);
    w.empty("a:latin", A::new().a("typeface", &f.latin));
    w.empty("a:ea", A::new().a("typeface", &f.east_asian));
    w.empty("a:cs", A::new().a("typeface", &f.complex_script));
    for sf in &f.scripts {
        w.empty("a:font", A::new().a("script", &sf.script).a("typeface", &sf.font_family));
    }
    w.close(tag);
}

fn style_fill(f: &Fill) -> Fill {
    match f {
        Fill::Background | Fill::Group => Fill::solid(Color::theme(SchemeSlot::Placeholder)),
        f => f.clone(),
    }
}

pub fn theme_xml(x: &mut Exp, o: &mut Out, t: &Theme) -> Vec<u8> {
    let mut w = W::new();
    w.open("a:theme", A::new().a("xmlns:a", NS_A).a("xmlns:r", NS_R).a("name", if t.name.is_empty() { "Theme" } else { &t.name }));
    w.open0("a:themeElements");
    // The scheme's own name, empty if the file left it empty (it is listed so).
    w.open("a:clrScheme", A::new().a("name", &t.colors.name));
    for slot in SchemeSlot::SCHEME {
        let tag = format!("a:{}", kition_office_core::drawingml::scheme_slot_ooxml(slot));
        w.open0(&tag);
        // Each slot's colour as stored (a system colour as `a:sysClr`); a scheme colour cannot
        // name a scheme slot, so one that does is written as the colour it shows.
        match t.colors.get(slot) {
            Some(c) if !matches!(c.base, ColorBase::Theme(_)) => dml::color(&mut w, c),
            _ => w.val("a:srgbClr", kition_slide_color::SchemeExt::rgba(&t.colors, slot).hex()),
        }
        w.close(&tag);
    }
    w.close("a:clrScheme");
    w.open("a:fontScheme", A::new().a("name", if t.fonts.name.is_empty() { &t.name } else { &t.fonts.name }));
    font_set(&mut w, "a:majorFont", &t.fonts.major);
    font_set(&mut w, "a:minorFont", &t.fonts.minor);
    w.close("a:fontScheme");
    let d = default_format();
    let f = &t.format;
    w.open("a:fmtScheme", A::new().a("name", if f.name.is_empty() { &t.name } else { &f.name }));
    let three = |v: &[Fill], d: &[Fill]| -> Vec<Fill> {
        let mut out: Vec<Fill> = v.iter().map(style_fill).collect();
        while out.len() < 3 {
            out.push(d.get(out.len()).cloned().unwrap_or(Fill::solid(Color::theme(SchemeSlot::Placeholder))));
        }
        out
    };
    w.open0("a:fillStyleLst");
    for fl in three(&f.fills, &d.fills) {
        dml::fill(&mut w, x, o, &fl);
    }
    w.close("a:fillStyleLst");
    w.open0("a:lnStyleLst");
    let mut lines = f.lines.clone();
    while lines.len() < 3 {
        lines.push(d.lines.get(lines.len()).cloned().unwrap_or_default());
    }
    for l in &lines {
        let mut l = l.clone();
        if l.fill.is_none() {
            l.fill = Some(Fill::solid(Color::theme(SchemeSlot::Placeholder)));
        }
        if let Some(fl) = &l.fill {
            l.fill = Some(style_fill(fl));
        }
        dml::line(&mut w, x, o, "a:ln", &l);
    }
    w.close("a:lnStyleLst");
    w.open0("a:effectStyleLst");
    let mut fx = f.effects.clone();
    while fx.len() < 3 {
        fx.push(Effects::default());
    }
    for e in &fx {
        w.open0("a:effectStyle");
        dml::effects(&mut w, e);
        if let Some(raw) = &e.raw3d {
            w.raw(raw);
        }
        w.close("a:effectStyle");
    }
    w.close("a:effectStyleLst");
    w.open0("a:bgFillStyleLst");
    for fl in three(&f.bg_fills, &d.bg_fills) {
        dml::fill(&mut w, x, o, &fl);
    }
    w.close("a:bgFillStyleLst");
    w.close("a:fmtScheme");
    w.close("a:themeElements");
    // The kept extras in schema order, with the two lists always written (empty when
    // the file had nothing in them).
    let kept = t.raw_extra.as_deref().and_then(|raw| crate::xml::parse(format!("<x>{raw}</x>").as_bytes()).ok());
    if let (Some(raw), None) = (&t.raw_extra, &kept) {
        if !raw.contains("objectDefaults") {
            w.empty0("a:objectDefaults");
        }
        w.raw(raw);
        w.close("a:theme");
        return w.finish();
    }
    let kept: Vec<&crate::xml::El> = kept.as_ref().map(|d| d.root.elements().collect()).unwrap_or_default();
    let named = |n: &str| kept.iter().filter(|e| e.is(n)).map(|e| e.to_xml()).collect::<String>();
    for (n, tag) in [("objectDefaults", "a:objectDefaults"), ("extraClrSchemeLst", "a:extraClrSchemeLst"), ("custClrLst", ""), ("extLst", "")] {
        let raw = named(n);
        if !raw.is_empty() {
            w.raw(&raw);
        } else if !tag.is_empty() {
            w.empty0(tag);
        }
    }
    w.close("a:theme");
    w.finish()
}
