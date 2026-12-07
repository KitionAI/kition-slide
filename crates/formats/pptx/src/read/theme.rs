//! Theme parts (`a:theme`).

use kition_slide_color::{ColorScheme, Rgb, SchemeSlot};
use kition_slide_model::style::{ColorBase, Effects};
use kition_slide_model::theme::{FontScheme, FontSet, FormatScheme, ScriptFont, SystemColor, Theme, default_format};

use super::{Imp, Part, dml};
use crate::xml::El;

fn font_set(e: Option<&El>) -> FontSet {
    let tf = |n: &str| e.and_then(|e| e.child(n)).and_then(|c| c.attr("typeface")).unwrap_or("").to_string();
    let scripts = e
        .map(|e| {
            e.children_named("font")
                .filter_map(|f| Some(ScriptFont { script: f.attr("script")?.to_string(), font_family: f.attr("typeface").unwrap_or("").to_string() }))
                .take(256)
                .collect()
        })
        .unwrap_or_default();
    FontSet { latin: tf("latin"), east_asian: tf("ea"), complex_script: tf("cs"), scripts }
}

pub fn read_theme(imp: &mut Imp, part: &Part, root: &El) -> Theme {
    let mut t = Theme { name: root.attr("name").unwrap_or("Theme").to_string(), ..kition_slide_model::theme::default_theme() };
    let Some(te) = root.child("themeElements") else { return t };
    if let Some(cs) = te.child("clrScheme") {
        let mut scheme = ColorScheme { name: cs.attr("name").unwrap_or("").to_string(), ..t.colors.clone() };
        for slot in SchemeSlot::SCHEME {
            if let Some(c) = cs.child(kition_office_core::drawingml::scheme_slot_ooxml(slot)).and_then(dml::color) {
                let rgb = match c.base {
                    ColorBase::Rgb(rgb) => rgb,
                    ColorBase::System { name, last } => {
                        // Kept as the system colour it names, not only the colour it had.
                        t.system_colors.push(SystemColor { slot, name, last });
                        last
                    }
                    ColorBase::Preset(name) => kition_slide_color::preset_rgb(&name).unwrap_or(Rgb(0, 0, 0)),
                    _ => continue,
                };
                scheme.set(slot, rgb);
            }
        }
        t.colors = scheme;
    }
    if let Some(fs) = te.child("fontScheme") {
        t.fonts = FontScheme {
            name: fs.attr("name").unwrap_or("").to_string(),
            major: font_set(fs.child("majorFont")),
            minor: font_set(fs.child("minorFont")),
        };
    }
    if let Some(fm) = te.child("fmtScheme") {
        let dflt = default_format();
        let mut f = FormatScheme { name: fm.attr("name").unwrap_or("").to_string(), ..Default::default() };
        if let Some(l) = fm.child("fillStyleLst") {
            f.fills = l.elements().take(16).filter_map(|e| dml::fill_el(imp, part, e)).collect();
        }
        if let Some(l) = fm.child("lnStyleLst") {
            f.lines = l.children_named("ln").take(16).map(|e| dml::line(imp, part, e)).collect();
        }
        if let Some(l) = fm.child("effectStyleLst") {
            f.effects = l
                .children_named("effectStyle")
                .take(16)
                .map(|e| {
                    let mut fx = e.child("effectLst").map(dml::effects).unwrap_or_default();
                    let raw: String = e.elements().filter(|c| c.is("scene3d") || c.is("sp3d")).map(|c| part.keep(c)).collect();
                    if !raw.is_empty() {
                        fx.raw3d = Some(raw);
                    }
                    fx
                })
                .collect();
        }
        if let Some(l) = fm.child("bgFillStyleLst") {
            f.bg_fills = l.elements().take(16).filter_map(|e| dml::fill_el(imp, part, e)).collect();
        }
        // The style matrix needs three entries of each kind.
        pad(&mut f.fills, &dflt.fills);
        pad(&mut f.lines, &dflt.lines);
        pad(&mut f.bg_fills, &dflt.bg_fills);
        while f.effects.len() < 3 {
            f.effects.push(Effects::default());
        }
        t.format = f;
    }
    let extra: String = root
        .elements()
        // Empty ones are what the writer writes anyway: not worth keeping.
        // (and the custom colours and extensions, such as the theme family it is named by).
        .filter(|e| matches!(e.local(), "objectDefaults" | "extraClrSchemeLst" | "custClrLst" | "extLst") && e.elements().next().is_some())
        .filter(|e| !super::has_rel_refs(e))
        .map(|e| part.keep(e))
        .collect();
    if !extra.is_empty() {
        t.raw_extra = Some(extra);
    }
    t
}

fn pad<T: Clone>(v: &mut Vec<T>, d: &[T]) {
    while v.len() < 3 {
        match d.get(v.len()) {
            Some(x) => v.push(x.clone()),
            None => break,
        }
    }
}
