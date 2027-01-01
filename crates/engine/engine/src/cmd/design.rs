//! Design tab and masters: themes, colours, fonts, backgrounds, slide size, header & footer,
//! Slide Master view.

use std::sync::Arc;

use kition_slide_geom::Size;
use kition_slide_model::text::{Run, RunKind, TextBody};
use kition_slide_model::theme::{builtin_color_schemes, builtin_font_schemes, builtin_themes};
use kition_slide_model::{Background, Fill, PhType, Shape, ShapeId, SlideFile, defaults};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session, Target};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!("theme.set", "Themes", ["Design", "Themes"], None, "{name} (see theme.list)", has_doc, theme),
        cmd!(query "theme.list", "Theme Gallery", [], None, "{} → themes, colour schemes and font schemes", always, themes),
        cmd!(
            "theme.colors",
            "Colors",
            ["Design", "Variants"],
            None,
            "{name?: text (a colour scheme of theme.list, or with colors a name of your own for them), colors?: {accent1: colour object ({rgb: #RRGGBB}, {system, last}, {preset}, {cmyk}…, not {theme}), …} (slots dark1, light1, dark2, light2, accent1…accent6, hyperlink, followedHyperlink)} → {name, colors, colorMap?} (the theme's colour scheme after the change; colorMap: the slots text1, background1, text2, background2 name when they are not the usual ones; {} only reads it)",
            has_doc,
            colors
        ),
        cmd!("theme.fonts", "Fonts", ["Design", "Variants"], None, "{name} | {major, minor}", has_doc, fonts),
        cmd!(
            "slide.background",
            "Format Background",
            ["Design", "Customize"],
            None,
            "{color?, none?: true, gradient?: {stops: [{position: 0..1, color}], angle?: deg, path?: circle|rectangle|shape, focus?}, picture?: base64, pattern?: {preset, fg, bg}, style?: 1..12, reset?, all?: bool (Apply to All: the masters and layouts take it, so new slides do too), id?: slide id} (one of color, none, gradient, picture, pattern, style or reset; the background slide.inspect reads is written back as it reads)",
            has_slide,
            background
        ),
        cmd!(
            "slide.hideBackgroundGraphics",
            "Hide Background Graphics",
            ["Format Background"],
            None,
            "{hidden?: bool (else it toggles), id?: slide id (else the current one)}",
            has_slide,
            hide_bg_graphics
        ),
        cmd!(
            "slide.size",
            "Slide Size",
            ["Design", "Customize"],
            None,
            "{preset?: widescreen|standard|onScreenShow|letter|ledger|a3|a4|b4|b5|slides35mm|overhead|banner|square|portrait, width?: pt, height?: pt (width and height instead of preset), scale?: maximize|ensureFit|none}",
            has_doc,
            slide_size
        ),
        cmd!(
            "slide.headerFooter",
            "Header and Footer…",
            ["Insert", "Text"],
            None,
            "{date?: bool, dateText?: fixed text, slideNumber?: bool, footer?: bool, footerText?, hideOnTitle?: bool, all?: bool (default true)}",
            has_doc,
            header_footer
        ),
        cmd!(noundo "view.slideMaster", "Slide Master", ["View", "Master Views"], None, "{layout?: a layout type or \"layout:<identity>\", as slide_inspect reads it|null (null opens the master itself; left out, the current slide's layout), master?: index (from 0; the master opened with layout null)}", has_doc, master_view),
        cmd!(noundo "view.closeMaster", "Close Master View", ["Slide Master", "Close"], None, "{}", has_doc, close_master),
        cmd!("master.insertLayout", "Insert Layout", ["Slide Master", "Edit Master"], None, "{name?} → {id}", has_doc, insert_layout),
        cmd!(
            "master.renameLayout",
            "Rename Layout",
            ["Slide Master", "Edit Master"],
            None,
            "{name, layout?: a layout type or \"layout:<identity>\", as slide_inspect reads it (else the layout open in Slide Master view, or the current master's first)}",
            has_doc,
            rename_layout
        ),
        cmd!(
            "master.deleteLayout",
            "Delete Layout",
            ["Slide Master", "Edit Master"],
            None,
            "{layout?: a layout type or \"layout:<identity>\", as slide_inspect reads it (else the layout open in Slide Master view, or the current master's first)}",
            has_doc,
            delete_layout
        ),
        cmd!(
            "master.insertPlaceholder",
            "Insert Placeholder",
            ["Slide Master", "Master Layout"],
            None,
            "{kind?: content|text|picture|chart|table|media (default content), frame?: {x: pt, y: pt, width: pt, height: pt}, layout?: a layout type or \"layout:<identity>\", as slide_inspect reads it (else the layout open in Slide Master view)}",
            has_doc,
            insert_placeholder
        ),
    ]
}

fn theme(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("theme.set", "missing `name`"))?;
    let t = builtin_themes().into_iter().find(|t| t.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
        bad(
            "theme.set",
            format!(
                "`name` is `{name}`: give one of {} (theme.list)",
                builtin_themes().iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")
            ),
        )
    })?;
    s.edit(|doc, sel| {
        let mi = master_index(doc, sel);
        let m = doc.masters.get_mut(mi).ok_or_else(|| bad("theme.set", "no master"))?;
        let m = Arc::make_mut(m);
        m.theme = t.clone();
        m.name = t.name.clone();
        m.color_map = kition_slide_model::theme::builtin_color_map(&t.name);
        Ok(())
    })?;
    Ok(json!({"theme": name}))
}

fn master_index(doc: &SlideFile, sel: &crate::Selection) -> usize {
    match sel.target {
        Target::Master { master } | Target::Layout { master, .. } => master,
        Target::Slides => doc.slides.get(sel.slide).and_then(|s| doc.masters.iter().position(|m| m.layout(s.layout).is_some())).unwrap_or(0),
    }
}

fn themes(_s: &mut Session, _p: &Value) -> Result<Value> {
    // A scheme's twelve colours in the scheme's order (dark1, light1, dark2, light2, accent1…).
    let listed = |scheme: &kition_slide_color::ColorScheme| {
        kition_slide_color::SchemeSlot::SCHEME.iter().filter_map(|slot| serde_json::to_value(scheme.get(*slot)?).ok()).collect::<Vec<_>>()
    };
    Ok(json!({
        "themes": builtin_themes().iter().map(|t| json!({"name": t.name, "major": t.fonts.major.latin, "minor": t.fonts.minor.latin, "colors": listed(&t.colors)})).collect::<Vec<_>>(),
        "colorSchemes": builtin_color_schemes().iter().map(|c| json!({"name": c.name, "colors": listed(c)})).collect::<Vec<_>>(),
        "fontSchemes": builtin_font_schemes().iter().map(|f| json!({"name": f.name, "major": f.major.latin, "minor": f.minor.latin})).collect::<Vec<_>>(),
    }))
}

/// The twelve colours of `scheme` by slot name, each the colour object it stores.
fn scheme_colours(scheme: &kition_slide_color::ColorScheme) -> serde_json::Map<String, Value> {
    kition_slide_color::SchemeSlot::SCHEME
        .iter()
        .filter_map(|slot| Some((slot.name().to_string(), serde_json::to_value(scheme.get(*slot)?).ok()?)))
        .collect()
}

fn colors(s: &mut Session, p: &Value) -> Result<Value> {
    let given = p.get("colors").filter(|v| !v.is_null());
    // The name of a set of one's own: any name no built-in scheme has, given with its colours. (A
    // scheme without a name reads back as `""`: with its colours, that is no name given.)
    let mut own_name = None;
    let scheme = match str_param(p, "name").map(str::trim).filter(|name| !name.is_empty() || given.is_none()) {
        Some(name) => match builtin_color_schemes().into_iter().find(|c| c.name.eq_ignore_ascii_case(name)) {
            None if given.is_some() => {
                own_name = Some(name.to_string());
                None
            }
            None => {
                let names: Vec<String> = builtin_color_schemes().into_iter().map(|c| c.name).collect();
                return Err(bad(
                    "theme.colors",
                    format!(
                        "no colour scheme `{name}`: give one of {} (theme.list lists them), or give `colors` with a name of your own",
                        names.join(", ")
                    ),
                ));
            }
            found => found,
        },
        None => None,
    };
    let mut custom = vec![];
    if let Some(given) = given {
        let map = given.as_object().ok_or_else(|| {
            bad("theme.colors", format!("`colors` is {given}: {{slot: colour object}}, for example {{\"accent1\": {{\"rgb\": \"#1F6F54\"}}}}"))
        })?;
        for (k, v) in map {
            let slot =
                kition_slide_color::SchemeSlot::parse(k).filter(|slot| kition_slide_color::SchemeSlot::SCHEME.contains(slot)).ok_or_else(|| {
                    bad(
                        "theme.colors",
                        format!("no colour slot `{k}`: dark1, light1, dark2, light2, accent1 … accent6, hyperlink, followedHyperlink"),
                    )
                })?;
            // A scheme colour is a colour object, as theme.colors reads it (an RGB, system, preset,
            // CMYK… colour with its opacity and transforms); it cannot name a scheme slot.
            let c = colour("theme.colors", &format!("colors.{k}"), v)?;
            if matches!(c.base, kition_slide_model::ColorBase::Theme(_)) {
                return Err(bad(
                    "theme.colors",
                    format!(
                        "`colors.{k}` is {v}: a scheme colour cannot name a scheme slot; give its own colour, for example {{\"{k}\": {{\"rgb\": \"#1F6F54\"}}}}"
                    ),
                ));
            }
            custom.push((slot, c));
        }
    }
    // A colour the scheme already has is no change: the scheme `theme.colors` reads goes back as it
    // is, with or without its name.
    let mut renamed = false;
    if let Some(scheme) = &scheme {
        custom.retain(|(slot, c)| scheme.get(*slot) != Some(c));
    } else {
        let st = s.doc()?;
        if let Some(m) = st.doc.masters.get(master_index(&st.doc, &st.selection)) {
            custom.retain(|(slot, c)| m.theme.colors.get(*slot) != Some(c));
            renamed = own_name.as_ref().is_some_and(|name| *name != m.theme.colors.name);
        }
    }
    if scheme.is_some() || renamed || !custom.is_empty() {
        s.edit(|doc, sel| {
            let mi = master_index(doc, sel);
            let m = Arc::make_mut(doc.masters.get_mut(mi).ok_or_else(|| bad("theme.colors", "no master"))?);
            if let Some(sc) = &scheme {
                m.theme.colors = sc.clone();
            }
            for (slot, c) in &custom {
                m.theme.colors.set(*slot, c.clone());
            }
            if let Some(name) = &own_name {
                m.theme.colors.name = name.clone();
            } else if !custom.is_empty() {
                m.theme.colors.name = "Custom".into();
            }
            Ok(())
        })?;
    }
    let st = s.doc()?;
    let m = st.doc.masters.get(master_index(&st.doc, &st.selection)).ok_or_else(|| bad("theme.colors", "no master"))?;
    let c = &m.theme.colors;
    let mut answer = json!({"name": c.name, "colors": scheme_colours(c)});
    // What `text1`, `background1`… name on this master, when it is not the usual slot (a dark theme).
    if !m.color_map.is_default() {
        answer["colorMap"] = json!(m.color_map);
    }
    Ok(answer)
}

fn fonts(s: &mut Session, p: &Value) -> Result<Value> {
    // Each is a font family's name, a string: `{"latin": …}` or any other form is refused, never
    // read as left out (a `minor` left out is `major`).
    const FAMILY: &str = "a font family's name, a string such as \"Arial\"";
    let major = text_param(p, "major", "theme.fonts", FAMILY)?;
    let minor = text_param(p, "minor", "theme.fonts", FAMILY)?;
    let name = text_param(p, "name", "theme.fonts", "a theme font scheme's name, a string such as \"Office\"")?;
    if name.is_some() && (major.is_some() || minor.is_some()) {
        return Err(bad("theme.fonts", "give `name` (a theme font scheme), or `major` and `minor` (font families), not both"));
    }
    let scheme = if let Some(name) = name {
        builtin_font_schemes()
            .into_iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                let names: Vec<String> = builtin_font_schemes().into_iter().map(|f| f.name).collect();
                bad("theme.fonts", format!("no font scheme `{name}`: `name` is a theme font scheme ({}); for a font family pass `major` and `minor`, e.g. {{\"major\": \"{name}\", \"minor\": \"{name}\"}}", names.join(", ")))
            })?
    } else {
        let major = major.ok_or_else(|| bad("theme.fonts", "give `name`, or `major` and `minor`"))?;
        let minor = minor.unwrap_or(major);
        // The theme's own sets with their Latin font changed: their East Asian, complex-script and
        // per-script fonts stay, and an East Asian family becomes the East Asian font too (with
        // only the Latin one, a .pptx reader draws Han text in the old East Asian font; format.fontName).
        let current = {
            let st = s.doc()?;
            st.doc.masters.get(master_index(&st.doc, &st.selection)).map(|m| m.theme.fonts.clone()).unwrap_or_default()
        };
        let set = |mut f: kition_slide_model::theme::FontSet, family: &str| {
            f.latin = family.into();
            if !kition_slide_fonts::east_asian_substitutes(family).is_empty() {
                f.east_asian = family.into();
            }
            f
        };
        kition_slide_model::theme::FontScheme { name: "Custom".into(), major: set(current.major, major), minor: set(current.minor, minor) }
    };
    let mut families = vec![scheme.major.latin.clone(), scheme.minor.latin.clone()];
    families.dedup();
    s.edit(|doc, sel| {
        let mi = master_index(doc, sel);
        Arc::make_mut(doc.masters.get_mut(mi).ok_or_else(|| bad("theme.fonts", "no master"))?).theme.fonts = scheme;
        Ok(())
    })?;
    // A family this machine lacks is said, as format.fontName says it.
    let notes: Vec<Value> = families.iter().filter_map(|family| super::format::font_note(family)).collect();
    if notes.is_empty() { ok() } else { Ok(json!({ "fonts": notes })) }
}

/// The colours of the background styles: `style` 1 to 12 are the theme's three background fills
/// (rows) times these four colours (columns).
pub(crate) const BACKGROUND_STYLE_SLOTS: [kition_slide_color::SchemeSlot; 4] = [
    kition_slide_color::SchemeSlot::Background1,
    kition_slide_color::SchemeSlot::Background2,
    kition_slide_color::SchemeSlot::Text2,
    kition_slide_color::SchemeSlot::Text1,
];

fn background(s: &mut Session, p: &Value) -> Result<Value> {
    let bg: Option<Background> = if bool_or(p, "reset", false) {
        None
    } else if bool_or(p, "none", false) {
        Some(Background::Fill { fill: Fill::None })
    } else if let Some(c) = p.get("color") {
        Some(Background::Fill { fill: Fill::solid(colour("slide.background", "color", c)?) })
    } else if let Some(i) = index_param(p, "style", "slide.background")? {
        if !(1..=12).contains(&i) {
            return Err(bad("slide.background", format!("`style` is {i}: a background style from 1 to 12")));
        }
        let i = i - 1;
        Some(Background::ThemeStyle {
            index: 1 + (i / 4) as u32,
            color: kition_slide_model::Color::theme(
                BACKGROUND_STYLE_SLOTS.get(i % 4).copied().unwrap_or(kition_slide_color::SchemeSlot::Background1),
            ),
        })
    } else if let Some(g) = p.get("gradient") {
        Some(Background::Fill { fill: Fill::Gradient(super::shape::gradient_param(g, "slide.background")?) })
    } else if let Some(pt) = p.get("pattern") {
        Some(Background::Fill { fill: Fill::Pattern(pattern_param(pt, "slide.background")?) })
    } else if p.get("picture").is_some() {
        let picture = with_param(p, "data", p.get("picture").cloned().unwrap_or_default());
        let (name, bytes) = super::insert::media_bytes(s, &picture, "slide.background")?;
        let ct = super::insert::content_type(&name, &bytes);
        let media = s.edit(|doc, _| Ok(doc.add_media(&name, ct, bytes)))?;
        Some(Background::Fill { fill: Fill::Picture(Box::new(kition_slide_model::style::picture_fill(media))) })
    } else {
        return Err(bad("slide.background", "give `color`, `none`, `gradient`, `pattern`, `picture`, `style` or `reset`"));
    };
    let all = bool_or(p, "all", false);
    let index =
        if p.get("id").is_some_and(|v| !v.is_null()) || p.get("index").is_some() { Some(slide_param(s, p, "slide.background")?) } else { None };
    s.edit(|doc, sel| {
        match sel.target {
            Target::Master { master } => {
                if let Some(m) = doc.masters.get_mut(master) {
                    Arc::make_mut(m).background = bg.clone();
                }
            }
            Target::Layout { master, layout } => {
                if let Some(l) = doc.masters.get_mut(master).and_then(|m| Arc::make_mut(m).layouts.get_mut(layout)) {
                    l.background = bg.clone();
                }
            }
            Target::Slides if all => {
                // Apply to All: the background goes on the slide masters
                // and their layouts, and the slides drop their own, so slides added later take
                // it too. Reset with `all` only drops the slides' own backgrounds.
                if bg.is_some() {
                    for m in doc.masters.iter_mut() {
                        let m = Arc::make_mut(m);
                        m.background = bg.clone();
                        for l in m.layouts.iter_mut() {
                            l.background = None;
                        }
                    }
                }
                for sl in doc.slides.iter_mut() {
                    if sl.background.is_some() {
                        Arc::make_mut(sl).background = None;
                    }
                }
            }
            Target::Slides => {
                if let Some(sl) = doc.slides.get_mut(index.unwrap_or(sel.slide)) {
                    Arc::make_mut(sl).background = bg.clone();
                }
            }
        }
        Ok(())
    })?;
    ok()
}

fn hide_bg_graphics(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "slide.hideBackgroundGraphics";
    let at = slide_param(s, p, CMD)?;
    s.edit(|doc, _| {
        let sl = doc.slides.get_mut(at).ok_or_else(|| bad(CMD, "no slide"))?;
        let sl = Arc::make_mut(sl);
        sl.show_master_shapes = !bool_param(p, "hidden").unwrap_or(sl.show_master_shapes);
        Ok(())
    })?;
    ok()
}

fn scale_shapes(shapes: &mut [Shape], sx: f64, sy: f64, k: f64, ox: f64, oy: f64) {
    for sh in shapes {
        if let Some(x) = sh.xfrm.as_mut() {
            x.x = x.x * sx + ox;
            x.y = x.y * sy + oy;
            x.width *= sx;
            x.height *= sy;
        }
        if let Some(t) = sh.text.as_mut() {
            kition_slide_model::edit::format_all(t, &|r| {
                if let Some(sz) = r.font_size.as_mut() {
                    *sz = (*sz * k).max(1.0);
                }
            });
        }
    }
}

fn slide_size(s: &mut Session, p: &Value) -> Result<Value> {
    let size = if let Some(pre) = str_param(p, "preset") {
        let found = defaults::SLIDE_SIZES.iter().find(|(word, _, _)| *word == pre);
        let (_, w, h) = found.ok_or_else(|| {
            bad(
                "slide.size",
                format!(
                    "`preset` is `{pre}`: give one of {}, or `width` and `height` in points",
                    defaults::SLIDE_SIZES.iter().map(|(l, _, _)| *l).collect::<Vec<_>>().join(", ")
                ),
            )
        })?;
        Size::new(*w, *h)
    } else {
        Size::new(
            f64_param(p, "width").ok_or_else(|| bad("slide.size", "missing `width`"))?.clamp(SLIDE_SIDE.0, SLIDE_SIDE.1),
            f64_param(p, "height").ok_or_else(|| bad("slide.size", "missing `height`"))?.clamp(SLIDE_SIDE.0, SLIDE_SIDE.1),
        )
    };
    let mode = word_param(p, "scale", "slide.size", &["maximize", "ensureFit", "none"])?.unwrap_or("ensureFit").to_string();
    s.edit(|doc, _| {
        resize(doc, size, &mode);
        Ok(())
    })?;
    Ok(json!({"width": size.width, "height": size.height}))
}

/// Gives `doc` slides of `size`: its masters and layouts stretch to it, and what is on its slides
/// scales by `mode` (`slide.size`'s `scale`).
fn resize(doc: &mut SlideFile, size: Size, mode: &str) {
    let old = doc.slide_size;
    let (msx, msy) = (size.width / old.width.max(1.0), size.height / old.height.max(1.0));
    let (sx, sy, k, ox, oy) = match mode {
        "none" => (1.0, 1.0, 1.0, 0.0, 0.0),
        "maximize" => {
            let k = msx.max(msy);
            (k, k, k, (size.width - old.width * k) / 2.0, (size.height - old.height * k) / 2.0)
        }
        _ => {
            let k = msx.min(msy);
            (k, k, k, (size.width - old.width * k) / 2.0, (size.height - old.height * k) / 2.0)
        }
    };
    for m in &mut doc.masters {
        let m = Arc::make_mut(m);
        scale_shapes(&mut m.shapes, msx, msy, 1.0, 0.0, 0.0);
        for l in &mut m.layouts {
            scale_shapes(&mut l.shapes, msx, msy, 1.0, 0.0, 0.0);
        }
    }
    for sl in &mut doc.slides {
        scale_shapes(&mut Arc::make_mut(sl).shapes, sx, sy, k, ox, oy);
    }
    doc.slide_size = size;
}

/// The least and the most points a side of a slide has.
pub const SLIDE_SIDE: (f64, f64) = (72.0, 4032.0);

/// Gives the new document `doc` slides of `width` × `height` points, as `slide.size` does, with no
/// undo step: it is the size the document starts with.
pub fn new_size(doc: &mut SlideFile, width: f64, height: f64) -> Result<()> {
    let (least, most) = SLIDE_SIDE;
    if ![width, height].iter().all(|side| (least..=most).contains(side)) {
        return Err(crate::EngineError::Other(format!(
            "a slide of {width} × {height} pt cannot be made: each side is {least} to {most} pt (960 × 540 is 16:9, 720 × 540 is 4:3)"
        )));
    }
    let size = Size::new(width, height);
    if doc.slide_size != size {
        resize(doc, size, "ensureFit");
    }
    Ok(())
}

fn header_footer(s: &mut Session, p: &Value) -> Result<Value> {
    let date = str_param(p, "dateText").map(|v| super::table::lines("slide.headerFooter", v)).transpose()?;
    let footer = str_param(p, "footerText").map(|v| super::table::lines("slide.headerFooter", v)).transpose()?;
    s.edit(|doc, sel| {
        let hf = &mut doc.header_footer;
        if let Some(v) = bool_param(p, "date") {
            hf.date = v;
        }
        if let Some(v) = date.as_deref() {
            hf.date_text = v.into();
        }
        if let Some(v) = bool_param(p, "slideNumber") {
            hf.slide_number = v;
        }
        if let Some(v) = bool_param(p, "footer") {
            hf.footer = v;
        }
        if let Some(v) = footer.as_deref() {
            hf.footer_text = v.into();
            hf.footer = hf.footer || !v.is_empty();
        }
        if let Some(v) = bool_param(p, "hideOnTitle") {
            hf.hide_on_title = v;
        }
        let hf = hf.clone();
        let (date_text, footer_text) = (date.is_some(), footer.is_some());
        let asked = FootersAsked {
            date: date_text || bool_param(p, "date").is_some(),
            footer: footer_text || bool_param(p, "footer").is_some(),
            slide_number: bool_param(p, "slideNumber").is_some(),
            // Whatever the deck's own setting said before: it may have been given for one slide alone,
            // and a file's slides may differ from what it says.
            title_slides: bool_param(p, "hideOnTitle").is_some(),
            date_text,
            footer_text,
        };
        let all = bool_or(p, "all", true);
        let list: Vec<usize> = if all { (0..doc.slides.len()).collect() } else { vec![sel.slide] };
        for i in list {
            place_footers(doc, i, &hf, asked);
        }
        Ok(())
    })?;
    ok()
}

/// What of the footer row a change asks for. The slides of one deck may show different footers,
/// so what is not asked for stays as each slide has it.
#[derive(Clone, Copy)]
pub(crate) struct FootersAsked {
    pub date: bool,
    pub footer: bool,
    pub slide_number: bool,
    /// The whole row of the title slides: whether they hide it is said.
    pub title_slides: bool,
    /// The date, or the footer, already shown takes the deck's text.
    pub date_text: bool,
    pub footer_text: bool,
}

impl FootersAsked {
    /// The whole row, on a slide that has none yet.
    pub(crate) const NEW_SLIDE: Self = Self { date: true, footer: true, slide_number: true, title_slides: true, date_text: false, footer_text: true };
}

/// Slide `i`'s date, footer and slide number placeholders, those `asked` for, as `hf` has them:
/// each one shown is placed from its layout (a slide number as its field, a date as today's field
/// or the fixed text), each hidden one removed.
pub(crate) fn place_footers(doc: &mut SlideFile, i: usize, hf: &kition_slide_model::HeaderFooter, asked: FootersAsked) {
    let Some(layout) = doc.slides.get(i).map(|x| x.layout) else { return };
    let lay = doc.layout(layout).map(|(_, l)| l.clone());
    let is_title = lay.as_ref().is_some_and(|l| l.kind == kition_slide_model::LayoutType::Title);
    let want = |k: PhType| {
        !(hf.hide_on_title && is_title)
            && match k {
                PhType::Date => hf.date,
                PhType::SlideNum => hf.slide_number,
                PhType::Footer => hf.footer,
                _ => false,
            }
    };
    let asked_for = |k: PhType| {
        (asked.title_slides && is_title)
            || match k {
                PhType::Date => asked.date,
                PhType::SlideNum => asked.slide_number,
                _ => asked.footer,
            }
    };
    let mut new_ids = vec![];
    for _ in 0..3 {
        new_ids.push(ShapeId(doc.alloc_id()));
    }
    let Some(sl) = doc.slides.get_mut(i) else { return };
    let sl = Arc::make_mut(sl);
    for (n, k) in [PhType::Date, PhType::Footer, PhType::SlideNum].into_iter().enumerate().filter(|(_, k)| asked_for(*k)) {
        let has = sl.shapes.iter().position(|x| x.ph_type() == Some(k));
        match (has, want(k)) {
            (Some(pos), false) => {
                sl.shapes.remove(pos);
            }
            (None, true) => {
                let lp = lay.as_ref().and_then(|l| l.shapes.iter().find(|x| x.ph_type() == Some(k)).cloned());
                let Some(lp) = lp else { continue };
                let body = match k {
                    PhType::SlideNum => TextBody {
                        paragraphs: vec![kition_slide_model::Paragraph {
                            runs: vec![Run {
                                text: "‹#›".into(),
                                props: Default::default(),
                                kind: RunKind::Field { field: "slideNumber".into(), format: None },
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    PhType::Date if hf.date_text.is_empty() => TextBody {
                        paragraphs: vec![kition_slide_model::Paragraph {
                            runs: vec![Run {
                                text: today(),
                                props: Default::default(),
                                kind: RunKind::Field { field: "dateTime".into(), format: None },
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    PhType::Date => TextBody::plain(&hf.date_text),
                    _ => TextBody::plain(&hf.footer_text),
                };
                sl.shapes.push(Shape {
                    id: new_ids.get(n).copied().unwrap_or_default(),
                    name: lp.name.clone(),
                    ph: lp.ph.clone(),
                    text: Some(body),
                    ..Default::default()
                });
            }
            (Some(pos), true) if k == PhType::Footer && asked.footer_text => {
                if let Some(sh) = sl.shapes.get_mut(pos) {
                    sh.text = Some(TextBody::plain(&hf.footer_text));
                }
            }
            (Some(pos), true) if k == PhType::Date && asked.date_text => {
                if let Some(sh) = sl.shapes.get_mut(pos) {
                    set_date(sh, &hf.date_text);
                }
            }
            _ => {}
        }
    }
}

/// Point a slide's date placeholder at a fixed date (its own plain text) or, for an empty
/// `fixed`, at an automatic date field (one it already has keeps its format).
fn set_date(sh: &mut Shape, fixed: &str) {
    let runs = || sh.text.iter().flat_map(|t| &t.paragraphs).flat_map(|p| &p.runs);
    let has_field = runs().any(|r| matches!(&r.kind, RunKind::Field { field, .. } if kition_slide_text::datetime::is_date_field(field)));
    let props = runs().next().map(|r| r.props.clone()).unwrap_or_default();
    let (text, kind) = match fixed {
        "" if has_field => return,
        "" => (today(), RunKind::Field { field: "dateTime".into(), format: None }),
        _ if !has_field && sh.text.as_ref().is_some_and(|t| t.text() == fixed) => return,
        _ => (fixed.to_string(), RunKind::Text),
    };
    let mut paragraphs = TextBody::plain(&text).paragraphs;
    for run in paragraphs.iter_mut().flat_map(|p| &mut p.runs) {
        run.props = props.clone();
        run.kind = kind.clone();
    }
    sh.text = Some(TextBody { paragraphs, ..sh.text.clone().unwrap_or_default() });
}

/// Today's local date as a date field without a format shows it (the short date, M/d/yyyy):
/// the saved text of a new date field.
pub fn today() -> String {
    date_field_text(None, None)
}

/// What a date field with pattern `format` shows now in text of the language `lang`; in English
/// where the kit has no names for that language, and empty if the pattern is not one it can write.
pub fn date_field_text(format: Option<&str>, lang: Option<&str>) -> String {
    use kition_slide_text::datetime::{DateTime, field_text};
    let now = DateTime::now_local();
    field_text("dateTime", format, lang, now).or_else(|| field_text("dateTime", format, None, now)).unwrap_or_default()
}

/// Days since 1970-01-01 → (year, month, day) (Howard Hinnant's algorithm).
pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn master_view(s: &mut Session, p: &Value) -> Result<Value> {
    let st = s.doc()?;
    let mut mi = index_param(p, "master", "view.slideMaster")?.unwrap_or_else(|| master_index(&st.doc, &st.selection));
    let layout = if p.get("layout").is_some_and(Value::is_null) {
        None
    } else if let Some((m, l)) = layout_param(st, p, "view.slideMaster")? {
        mi = m;
        Some(l)
    } else {
        st.current_slide().and_then(|sl| st.doc.masters.get(mi).and_then(|m| m.layouts.iter().position(|l| l.id == sl.layout)))
    };
    let target = match layout {
        Some(l) => Target::Layout { master: mi, layout: l },
        None => Target::Master { master: mi },
    };
    let layout_id = layout.and_then(|l| st.doc.masters.get(mi).and_then(|m| m.layouts.get(l)).map(|l| l.id));
    s.select(|_, sel| {
        sel.target = target;
        sel.shapes.clear();
        sel.text = None;
    })?;
    // What it opened: the layout by its id, as `layout` takes it, or the master.
    Ok(match layout_id {
        Some(id) => json!({"kind": "layout", "master": mi, "layout": super::slide::layout_ref(&s.doc()?.doc, id)}),
        None => json!({"kind": "master", "master": mi}),
    })
}

fn close_master(s: &mut Session, _p: &Value) -> Result<Value> {
    s.select(|_, sel| {
        sel.target = Target::Slides;
        sel.shapes.clear();
        sel.text = None;
    })?;
    ok()
}

fn insert_layout(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").unwrap_or("Custom Layout").to_string();
    s.edit(|doc, sel| {
        let mi = master_index(doc, sel);
        let id = kition_slide_model::LayoutId(doc.alloc_id());
        let tid = ShapeId(doc.alloc_id());
        let size = doc.slide_size;
        let m = Arc::make_mut(doc.masters.get_mut(mi).ok_or_else(|| bad("master.insertLayout", "no master"))?);
        let title = m.shapes.iter().find(|x| x.ph_type() == Some(PhType::Title)).cloned().map(|mut t| {
            t.id = tid;
            t.text = Some(TextBody::default());
            t
        });
        let _ = size;
        let at = match sel.target {
            Target::Layout { layout, .. } => layout + 1,
            _ => m.layouts.len(),
        };
        m.layouts.insert(
            at.min(m.layouts.len()),
            kition_slide_model::Layout {
                id,
                identity: kition_slide_model::identity::fresh(),
                name,
                kind: kition_slide_model::LayoutType::Custom,
                shapes: title.into_iter().collect(),
                background: None,
                show_master_shapes: true,
                preserve: true,
                // Made by a person: a layout made in Slide Master view is marked so.
                user_drawn: true,
                tags: vec![],
                raw_ext: None,
                hf: None,
            },
        );
        sel.target = Target::Layout { master: mi, layout: at.min(m.layouts.len().saturating_sub(1)) };
        Ok(json!({"id": super::slide::layout_ref(doc, id)}))
    })
}

/// The layout parameter `layout` names, as (master, layout) places: a layout type or \"layout:<identity>\", as slide_inspect reads it
/// ([`super::slide::find_layout`]); `None` when it is not given.
fn layout_param(st: &crate::DocState, p: &Value, cmd: &str) -> Result<Option<(usize, usize)>> {
    let Some(key) = p.get("layout").filter(|v| !v.is_null()) else { return Ok(None) };
    let master = master_index(&st.doc, &st.selection);
    let id = super::slide::find_layout(&st.doc, key, master).ok_or_else(|| super::slide::no_layout(&st.doc, master, cmd, key))?;
    let place = st.doc.masters.iter().enumerate().find_map(|(mi, m)| m.layouts.iter().position(|l| l.id == id).map(|li| (mi, li)));
    place.map(Some).ok_or_else(|| super::slide::no_layout(&st.doc, master, cmd, key))
}

/// The layout `layout` names; without it, the layout open in Slide Master view, else the current
/// master's first.
fn layout_target(s: &Session, p: &Value, cmd: &str) -> Result<(usize, usize)> {
    let st = s.doc()?;
    if let Some(place) = layout_param(st, p, cmd)? {
        return Ok(place);
    }
    Ok(match st.selection.target {
        Target::Layout { master, layout } => (master, layout),
        _ => (master_index(&st.doc, &st.selection), 0),
    })
}

fn rename_layout(s: &mut Session, p: &Value) -> Result<Value> {
    let (mi, li) = layout_target(s, p, "master.renameLayout")?;
    let name = str_param(p, "name").ok_or_else(|| bad("master.renameLayout", "missing `name`"))?.to_string();
    s.edit(|doc, _| {
        let l =
            doc.masters.get_mut(mi).and_then(|m| Arc::make_mut(m).layouts.get_mut(li)).ok_or_else(|| bad("master.renameLayout", "no such layout"))?;
        l.name = name;
        Ok(())
    })?;
    ok()
}

fn delete_layout(s: &mut Session, p: &Value) -> Result<Value> {
    let (mi, li) = layout_target(s, p, "master.deleteLayout")?;
    s.edit(|doc, sel| {
        let id = doc.masters.get(mi).and_then(|m| m.layouts.get(li)).map(|l| l.id).ok_or_else(|| bad("master.deleteLayout", "no such layout"))?;
        if doc.slides.iter().any(|x| x.layout == id) {
            return Err(bad("master.deleteLayout", "slides use this layout"));
        }
        let m = Arc::make_mut(doc.masters.get_mut(mi).ok_or_else(|| bad("master.deleteLayout", "no master"))?);
        if m.layouts.len() <= 1 {
            return Err(bad("master.deleteLayout", "a master needs at least one layout"));
        }
        m.layouts.remove(li);
        sel.target = Target::Layout { master: mi, layout: li.min(m.layouts.len().saturating_sub(1)) };
        Ok(())
    })?;
    ok()
}

fn insert_placeholder(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "master.insertPlaceholder";
    const KINDS: [&str; 6] = ["content", "text", "picture", "chart", "table", "media"];
    let kind = match p.get("kind").filter(|v| !v.is_null()) {
        None => PhType::Obj,
        Some(v) => match v.as_str() {
            Some("content") => PhType::Obj,
            Some("text") => PhType::Body,
            Some("picture") => PhType::Picture,
            Some("chart") => PhType::Chart,
            Some("table") => PhType::Table,
            Some("media") => PhType::Media,
            _ => return Err(bad(CMD, format!("`kind` is {v}: one of {}", KINDS.join(", ")))),
        },
    };
    // The layout: `layout` names it; without it, the layout open in Slide Master view.
    let st = s.doc()?;
    let viewed = match st.selection.target {
        Target::Layout { master, layout } => Some((master, layout)),
        _ => None,
    };
    let (mi, li) = match layout_param(st, p, CMD)? {
        Some(place) => place,
        None => viewed.ok_or_else(|| {
            bad(CMD, "no layout named: give `layout` (a layout's id, as file.inspect lists them), or open a layout in Slide Master view (view.slideMaster)")
        })?,
    };
    let size = st.doc.slide_size;
    let rect =
        frame_param(p, CMD)?.unwrap_or(kition_slide_geom::Xfrm::new(size.width * 0.25, size.height * 0.3, size.width * 0.5, size.height * 0.4));
    let idx = st.doc.masters[mi].layouts[li].shapes.iter().filter_map(|x| x.ph.as_ref().map(|p| p.idx)).max().unwrap_or(0) + 1;
    let shape = Shape {
        xfrm: Some(rect),
        ph: Some(kition_slide_model::Placeholder { kind, idx, ..Default::default() }),
        text: Some(TextBody::default()),
        ..Default::default()
    };
    let id = super::insert::add_shape_on(s, shape, true, Some(Target::Layout { master: mi, layout: li }))?;
    Ok(json!({"id": id}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_dates() {
        assert_eq!(super::civil(0), (1970, 1, 1));
        assert_eq!(super::civil(20_734), (2026, 10, 8));
    }
}
