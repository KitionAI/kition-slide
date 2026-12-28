//! DrawingML writing: colours, fills, lines, effects, transforms and text.

use kition_slide_geom::{Xfrm, stored};
use kition_slide_model::style::{
    Color, ColorBase, Dash, Effects, Fill, Line, LineCap, LineJoin, PictureFill, PictureMode, compound_xml, line_end_kind_xml, line_end_size_xml,
    pen_align_xml, rect_align_xml, tile_flip_xml,
};
use kition_slide_model::text::{
    Action, Autofit, Bullet, Caps, Hyperlink, ListStyle, ParaProps, Paragraph, RunKind, RunProps, Spacing, Strikethrough, TabAlign, TextBody,
    TextDirection, Underline, VerticalAlign,
};

use super::{Exp, Out};
use crate::xml::{A, W};

pub fn emu(pt: f64) -> i64 {
    stored::length_units(pt)
}

/// Positive coordinate extent (ST_PositiveCoordinate).
pub fn emu_pos(pt: f64) -> i64 {
    emu(pt).max(0)
}

/// Fraction → 1/100 000.
pub fn pct(v: f64) -> i64 {
    stored::fraction_units(v)
}

/// Degrees → 1/60 000 degree, normalised to 0..360.
pub fn ang(deg: f64) -> i64 {
    stored::angle_units(deg)
}

/// `#RRGGBB` as DrawingML writes it (`RRGGBB`).
fn hex(c: kition_slide_color::Rgb) -> String {
    kition_slide_color::Rgba::from(c).hex()
}

/// A colour element: its base, its transforms in their DrawingML units (1/1000 percent, 1/60,000
/// degree for `hueOff`), then its opacity as `a:alpha`.
pub fn color(w: &mut W, c: &Color) {
    let (tag, a) = match &c.base {
        ColorBase::Rgb(rgb) => ("a:srgbClr", A::new().a("val", hex(*rgb))),
        // A floating-point colour is written as the 8-bit sRGB colour nearest to it.
        ColorBase::RgbFloat(rgb) => ("a:srgbClr", A::new().a("val", hex(kition_slide_color::Rgb::from_float(*rgb)))),
        // A grey level is the sRGB grey of that level.
        ColorBase::Gray(level) => ("a:srgbClr", A::new().a("val", hex(kition_slide_color::Rgb::from_float([*level; 3])))),
        ColorBase::Theme(slot) => ("a:schemeClr", A::new().a("val", kition_office_core::drawingml::scheme_slot_ooxml(*slot))),
        ColorBase::Preset(name) => (
            "a:prstClr",
            A::new().a("val", if name.is_empty() { "black".to_string() } else { kition_office_core::drawingml::preset_color_ooxml(name) }),
        ),
        ColorBase::System { name, last } => {
            ("a:sysClr", A::new().a("val", if name.is_empty() { "windowText" } else { name }).a("lastClr", hex(*last)))
        }
        // The application's colour (a word processor's or a spreadsheet's automatic colour) is
        // window text in DrawingML.
        // So are a drawing's index and layer colours, which a slide never stores.
        ColorBase::Auto | ColorBase::Index(_) | ColorBase::ByLayer | ColorBase::ByBlock => {
            ("a:sysClr", A::new().a("val", "windowText").a("lastClr", "000000"))
        }
        // Print colours DrawingML has no element for are written as the sRGB colour they show.
        ColorBase::Cmyk(_) | ColorBase::Lab(_) | ColorBase::Spot { .. } => {
            let plain = Color { base: c.base.clone(), alpha: None, mods: Vec::new() };
            let rgb = kition_slide_color::resolve(&plain, &kition_slide_color::ColorScheme::default(), None).to_rgb();
            ("a:srgbClr", A::new().a("val", hex(rgb)))
        }
    };
    if c.mods.is_empty() && c.alpha.is_none() {
        w.empty(tag, a);
        return;
    }
    w.open(tag, a);
    for m in &c.mods {
        let name = format!("a:{}", m.name());
        match kition_slide_color::transform_units(m) {
            Some(v) => w.val(&name, v),
            None => w.empty0(&name),
        }
    }
    if let Some(al) = c.alpha {
        w.val("a:alpha", pct(al.clamp(0.0, 1.0)));
    }
    w.close(tag);
}

pub fn solid(w: &mut W, c: &Color) {
    w.open0("a:solidFill");
    color(w, c);
    w.close("a:solidFill");
}

/// Write a fill. `Fill::Background` (only meaningful on `p:sp`) writes nothing.
pub fn fill(w: &mut W, x: &mut Exp, o: &mut Out, f: &Fill) {
    match f {
        Fill::None => w.empty0("a:noFill"),
        Fill::Solid(c) => solid(w, c),
        Fill::Gradient(g) => {
            w.open("a:gradFill", A::new().a("rotWithShape", if g.rotate_with_shape { "1" } else { "0" }));
            w.open0("a:gsLst");
            let mut stops = g.stops.clone();
            if stops.is_empty() {
                stops.push(kition_slide_model::style::GradientStop { pos: 0.0, color: Color::from(kition_slide_color::Rgba::WHITE) });
            }
            if stops.len() == 1 {
                let mut s = stops[0].clone();
                s.pos = 1.0;
                stops.push(s);
            }
            for s in &stops {
                w.open("a:gs", A::new().a("pos", pct(s.pos.clamp(0.0, 1.0))));
                color(w, &s.color);
                w.close("a:gs");
            }
            w.close("a:gsLst");
            match g.path {
                None => w.empty("a:lin", A::new().a("ang", ang(g.angle)).a("scaled", if g.scaled { "1" } else { "0" })),
                Some(path) => {
                    let focus = g.focus;
                    w.open("a:path", A::new().a("path", path.ooxml()));
                    w.empty("a:fillToRect", A::new().a("l", pct(focus[0])).a("t", pct(focus[1])).a("r", pct(focus[2])).a("b", pct(focus[3])));
                    w.close("a:path");
                }
            }
            if let Some(rect) = g.tile_rect.filter(|rect| rect.iter().all(|v| v.is_finite())) {
                w.empty("a:tileRect", A::new().a("l", pct(rect[0])).a("t", pct(rect[1])).a("r", pct(rect[2])).a("b", pct(rect[3])));
            }
            w.close("a:gradFill");
        }
        Fill::Picture(pf) => blip_fill(w, x, o, "a:blipFill", pf),
        Fill::Pattern(p) => {
            w.open("a:pattFill", A::new().a("prst", kition_office_core::drawingml::pattern_preset_ooxml(&p.preset).unwrap_or("pct5")));
            w.open0("a:fgClr");
            color(w, &p.fg);
            w.close("a:fgClr");
            w.open0("a:bgClr");
            color(w, &p.bg);
            w.close("a:bgClr");
            w.close("a:pattFill");
        }
        Fill::Group => w.empty0("a:grpFill"),
        Fill::Background => {}
    }
}

/// `a:blipFill` / `p:blipFill`.
pub fn blip_fill(w: &mut W, x: &mut Exp, o: &mut Out, tag: &str, pf: &PictureFill) {
    let rid = x.media_rel(o, kition_slide_model::style::picture_media(pf), "image").unwrap_or_else(|| x.placeholder_rel(o));
    let adj = &pf.adjust;
    // Kept blip extensions, their references renumbered for this part, then Kition's own.
    let kept = pf
        .ext
        .as_deref()
        .and_then(|xml| crate::xml::parse(xml.as_bytes()).ok())
        .and_then(|mut doc| (doc.root.local() == "extLst" && super::shapes::relink(x, o, &mut doc.root, &pf.ext_rels)).then_some(doc.root));
    let called = x.own_name(kition_slide_model::style::picture_media(pf));
    let ext = crate::picture_ext::list(kept, adj.saturation, called).map(|list| list.to_xml());
    w.open(tag, A::new().a("rotWithShape", if pf.rotate_with_shape { "1" } else { "0" }));
    let alpha = (adj.opacity != 1.0).then_some(adj.opacity);
    let has_kids = alpha.is_some()
        || adj.brightness != 0.0
        || adj.contrast != 0.0
        || adj.grayscale
        || adj.bi_level.is_some_and(f64::is_finite)
        || adj.duotone.is_some()
        || adj.clear_color.is_some()
        || ext.is_some();
    let a = A::new().a("r:embed", &rid);
    if has_kids {
        w.open("a:blip", a);
        if let Some(c) = &adj.clear_color {
            w.open0("a:clrChange");
            w.open0("a:clrFrom");
            color(w, c);
            w.close("a:clrFrom");
            w.open0("a:clrTo");
            color(w, &c.clone().with_alpha(0.0));
            w.close("a:clrTo");
            w.close("a:clrChange");
        }
        if let Some(al) = alpha {
            w.empty("a:alphaModFix", A::new().a("amt", pct(al.clamp(0.0, 1.0))));
        }
        if let Some([d, l]) = &adj.duotone {
            w.open0("a:duotone");
            color(w, d);
            color(w, l);
            w.close("a:duotone");
        }
        if adj.grayscale {
            w.empty0("a:grayscl");
        }
        if adj.brightness != 0.0 || adj.contrast != 0.0 {
            w.empty("a:lum", A::new().a("bright", pct(adj.brightness.clamp(-1.0, 1.0))).a("contrast", pct(adj.contrast.clamp(-1.0, 1.0))));
        }
        if let Some(threshold) = adj.bi_level.filter(|v| v.is_finite()) {
            w.empty("a:biLevel", A::new().a("thresh", pct(threshold.clamp(0.0, 1.0))));
        }
        if let Some(ext) = &ext {
            w.raw(ext);
        }
        w.close("a:blip");
    } else {
        w.empty("a:blip", a);
    }
    let c = pf.crop;
    if c.iter().any(|v| *v != 0.0) {
        w.empty("a:srcRect", A::new().a("l", pct(c[0])).a("t", pct(c[1])).a("r", pct(c[2])).a("b", pct(c[3])));
    }
    match &pf.mode {
        PictureMode::Stretch { fill_rect: r } => {
            w.open0("a:stretch");
            if r.iter().any(|v| *v != 0.0) {
                w.empty("a:fillRect", A::new().a("l", pct(r[0])).a("t", pct(r[1])).a("r", pct(r[2])).a("b", pct(r[3])));
            } else {
                w.empty0("a:fillRect");
            }
            w.close("a:stretch");
        }
        PictureMode::Tile { tx, ty, sx, sy, flip, align } => {
            w.empty(
                "a:tile",
                A::new()
                    .a("tx", emu(*tx))
                    .a("ty", emu(*ty))
                    .a("sx", pct(*sx))
                    .a("sy", pct(*sy))
                    .a("flip", tile_flip_xml(*flip))
                    .a("algn", rect_align_xml(*align)),
            );
        }
    }
    w.close(tag);
}

pub fn line(w: &mut W, x: &mut Exp, o: &mut Out, tag: &str, l: &Line) {
    let a = A::new()
        .o("w", l.width.map(|v| emu(v.clamp(0.0, 1584.0))))
        .o(
            "cap",
            l.cap.map(|c| match c {
                LineCap::Round => "rnd",
                LineCap::Square => "sq",
                LineCap::Flat => "flat",
            }),
        )
        .o("cmpd", l.compound.map(compound_xml))
        .o("algn", l.pen_align.map(pen_align_xml));
    w.open(tag, a);
    if let Some(f) = &l.fill {
        match f {
            Fill::None | Fill::Solid(_) | Fill::Gradient(_) | Fill::Pattern(_) => fill(w, x, o, f),
            _ => {}
        }
    }
    match &l.dash {
        Some(Dash::Preset(name)) => w.val("a:prstDash", name.ooxml()),
        Some(Dash::Custom(pattern)) if !pattern.is_empty() => {
            w.open0("a:custDash");
            for [d, s] in pattern.iter().take(64) {
                w.empty("a:ds", A::new().a("d", pct(*d).max(0)).a("sp", pct(*s).max(0)));
            }
            w.close("a:custDash");
        }
        _ => {}
    }
    match l.join {
        Some(LineJoin::Round) => w.empty0("a:round"),
        Some(LineJoin::Bevel) => w.empty0("a:bevel"),
        Some(LineJoin::Miter) => match l.miter_limit {
            Some(lim) => w.empty("a:miter", A::new().a("lim", pct(lim.clamp(0.0, 10_000.0)).max(0))),
            None => w.empty0("a:miter"),
        },
        None => {}
    }
    for (t, e) in [("a:headEnd", &l.head), ("a:tailEnd", &l.tail)] {
        if let Some(e) = e {
            w.empty(t, A::new().a("type", line_end_kind_xml(e.kind)).a("w", line_end_size_xml(e.width)).a("len", line_end_size_xml(e.length)));
        }
    }
    w.close(tag);
}

fn shadow(w: &mut W, tag: &str, s: &kition_slide_model::style::Shadow) {
    let mut a = A::new().a("blurRad", emu(s.blur).max(0)).a("dist", emu(s.distance).max(0)).a("dir", ang(s.angle));
    if tag == "a:outerShdw" {
        if s.sx != 1.0 {
            a = a.a("sx", pct(s.sx));
        }
        if s.sy != 1.0 {
            a = a.a("sy", pct(s.sy));
        }
        if s.kx != 0.0 {
            a = a.a("kx", (s.kx.clamp(-89.0, 89.0) * 60_000.0).round() as i64);
        }
        if s.ky != 0.0 {
            a = a.a("ky", (s.ky.clamp(-89.0, 89.0) * 60_000.0).round() as i64);
        }
        let algn = s.align.map_or("b", rect_align_xml);
        a = a.a("algn", algn).a("rotWithShape", if s.rotate_with_shape { "1" } else { "0" });
    }
    w.open(tag, a);
    color(w, &s.color);
    w.close(tag);
}

pub fn effects(w: &mut W, fx: &Effects) {
    w.open0("a:effectLst");
    if let Some(g) = &fx.glow {
        w.open("a:glow", A::new().a("rad", emu(g.size).max(0)));
        color(w, &g.color);
        w.close("a:glow");
    }
    if let Some(s) = &fx.inner_shadow {
        shadow(w, "a:innerShdw", s);
    }
    if let Some(s) = &fx.shadow {
        shadow(w, "a:outerShdw", s);
    }
    if let Some(r) = &fx.reflection {
        let align = rect_align_xml(r.align);
        w.empty(
            "a:reflection",
            A::new()
                .a("blurRad", emu(r.blur).max(0))
                .a("stA", pct(r.start_alpha.clamp(0.0, 1.0)))
                .a("stPos", pct(r.start_pos.clamp(0.0, 1.0)))
                .a("endA", pct(r.end_alpha.clamp(0.0, 1.0)))
                .a("endPos", pct(r.end_pos.clamp(0.0, 1.0)))
                .a("dist", emu(r.distance).max(0))
                .a("dir", ang(r.angle))
                .a("fadeDir", ang(r.fade_angle))
                .a("sx", pct(r.sx))
                .a("sy", pct(r.sy))
                .a("kx", ((r.kx * 60_000.0).round() as i64).clamp(-5_399_999, 5_399_999))
                .a("ky", ((r.ky * 60_000.0).round() as i64).clamp(-5_399_999, 5_399_999))
                .a("algn", align)
                .a("rotWithShape", if r.rotate_with_shape { "1" } else { "0" }),
        );
    }
    if let Some(r) = fx.soft_edge {
        w.empty("a:softEdge", A::new().a("rad", emu(r).max(0)));
    }
    w.close("a:effectLst");
}

pub fn xfrm(w: &mut W, tag: &str, x: &Xfrm, child: Option<&Xfrm>) {
    let x = if x.is_finite() { *x } else { Xfrm::default() };
    let rot = ang(x.rotation);
    w.open(tag, A::new().o("rot", (rot != 0).then_some(rot)).t("flipH", x.flip_h).t("flipV", x.flip_v));
    w.empty("a:off", A::new().a("x", emu(x.x)).a("y", emu(x.y)));
    w.empty("a:ext", A::new().a("cx", emu_pos(x.width)).a("cy", emu_pos(x.height)));
    if let Some(c) = child {
        let c = if c.is_finite() { *c } else { Xfrm::default() };
        w.empty("a:chOff", A::new().a("x", emu(c.x)).a("y", emu(c.y)));
        w.empty("a:chExt", A::new().a("cx", emu_pos(c.width)).a("cy", emu_pos(c.height)));
    }
    w.close(tag);
}

// ---------------------------------------------------------------------------------------------
// Text

pub fn hyperlink(w: &mut W, x: &mut Exp, o: &mut Out, tag: &str, h: &Hyperlink) {
    let (rid, action) = match &h.action {
        Action::Url { url } => {
            if url.is_empty() {
                return;
            }
            (o.rels.add("hyperlink", url, true), None)
        }
        Action::Slide { .. } => match kition_slide_model::text::action_slide(&h.action).and_then(|slide| x.slide_parts.get(&slide)) {
            Some(target) => {
                let rel = crate::opc::relative(&o.name, target);
                (o.rels.add("slide", &rel, false), Some("ppaction://hlinksldjump".to_string()))
            }
            None => return,
        },
        Action::NextSlide => (String::new(), Some("ppaction://hlinkshowjump?jump=nextslide".into())),
        Action::PreviousSlide => (String::new(), Some("ppaction://hlinkshowjump?jump=previousslide".into())),
        Action::FirstSlide => (String::new(), Some("ppaction://hlinkshowjump?jump=firstslide".into())),
        Action::LastSlide => (String::new(), Some("ppaction://hlinkshowjump?jump=lastslide".into())),
        Action::EndShow => (String::new(), Some("ppaction://hlinkshowjump?jump=endshow".into())),
        Action::LastViewed => (String::new(), Some("ppaction://hlinkshowjump?jump=lastslideviewed".into())),
        Action::CustomShow { name } => {
            let id = x.p.custom_shows.iter().position(|c| c.name == *name).unwrap_or(0);
            (String::new(), Some(format!("ppaction://customshow?id={id}&return=true")))
        }
        Action::Program { path } => {
            if path.is_empty() {
                return;
            }
            (o.rels.add("hyperlink", path, true), Some("ppaction://program".into()))
        }
        Action::PlayMedia => (String::new(), Some("ppaction://media".into())),
        // A document's page and a workbook's place are no slide's links.
        Action::Page { .. } | Action::Place { .. } => return,
    };
    w.empty(
        tag,
        A::new()
            .a("r:id", rid)
            .o("action", action)
            .o("tooltip", (!h.tooltip.is_empty()).then_some(h.tooltip.as_str()))
            .t("highlightClick", h.highlight_click),
    );
}

/// `bodyPr/@anchor`.
pub(crate) fn anchor_xml(a: VerticalAlign) -> &'static str {
    match a {
        VerticalAlign::Top => "t",
        VerticalAlign::Center => "ctr",
        VerticalAlign::Bottom => "b",
        VerticalAlign::Justified => "just",
        VerticalAlign::Distributed => "dist",
    }
}

/// `bodyPr/@vert`.
pub(crate) fn direction_xml(d: TextDirection) -> &'static str {
    match d {
        TextDirection::Horizontal => "horz",
        TextDirection::Vertical => "vert",
        TextDirection::Vertical270 => "vert270",
        TextDirection::Stacked => "wordArtVert",
        TextDirection::StackedRtl => "wordArtVertRtl",
        TextDirection::EastAsianVertical => "eaVert",
        TextDirection::MongolianVertical => "mongolianVert",
    }
}

/// `a:bodyPr` of a text body's frame; `saved`: whether its shrink result is a saved one (the
/// shape's `autofit_saved`, `crate::autofit_ext`).
pub fn body_pr(w: &mut W, b: &TextBody, saved: Option<bool>) {
    let a = A::new()
        .o("rot", b.rotation.map(|r| (r * 60_000.0).round().clamp(-21_600_000.0, 21_600_000.0) as i64))
        .o("vert", b.direction.map(direction_xml))
        .o("wrap", b.wrap.map(|v| if v { "square" } else { "none" }))
        .o("lIns", b.insets[0].map(emu))
        .o("tIns", b.insets[1].map(emu))
        .o("rIns", b.insets[2].map(emu))
        .o("bIns", b.insets[3].map(emu))
        .o("numCol", b.columns.map(|c| c.clamp(1, 16)))
        .o("spcCol", b.column_spacing.map(|v| emu(v).max(0)))
        .b("rtlCol", b.rtl_columns)
        .o("anchor", b.vertical_align.map(anchor_xml))
        .b("anchorCtr", b.horizontal_center)
        .b("upright", b.upright);
    let warp = b.warp.as_ref().filter(|w| !w.preset.is_empty() && w.preset.chars().all(|c| c.is_ascii_alphanumeric()));
    let fit = crate::autofit_ext::written(b.autofit, saved);
    if warp.is_none() && b.autofit.is_none() && b.raw_scene3d.is_none() && b.raw_text3d.is_none() && fit.is_none() {
        w.empty("a:bodyPr", a);
        return;
    }
    w.open("a:bodyPr", a);
    if let Some(warp) = warp {
        w.open("a:prstTxWarp", A::new().a("prst", warp.preset.as_str()));
        let gds: Vec<(&String, &f64)> =
            warp.adjust.iter().filter(|(n, v)| v.is_finite() && !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric())).collect();
        if gds.is_empty() {
            w.empty0("a:avLst");
        } else {
            w.open("a:avLst", A::new());
            for (n, v) in gds {
                w.empty("a:gd", A::new().a("name", n.as_str()).a("fmla", format!("val {}", v.round() as i64)));
            }
            w.close("a:avLst");
        }
        w.close("a:prstTxWarp");
    }
    match b.autofit {
        Some(Autofit::None) => w.empty0("a:noAutofit"),
        Some(Autofit::Resize) => w.empty0("a:spAutoFit"),
        Some(Autofit::Shrink { font_scale, line_spacing_reduction }) => {
            let fs = pct(font_scale.clamp(0.01, 1.0));
            let lr = pct(line_spacing_reduction.clamp(0.0, 1.0));
            w.empty("a:normAutofit", A::new().o("fontScale", (fs != 100_000).then_some(fs)).o("lnSpcReduction", (lr != 0).then_some(lr)));
        }
        None => {}
    }
    if let Some(scene) = &b.raw_scene3d {
        w.raw(scene);
    }
    if let Some(text) = &b.raw_text3d {
        w.raw(text);
    }
    if let Some(saved) = fit {
        w.open0("a:extLst");
        w.open("a:ext", A::new().a("uri", crate::autofit_ext::URI));
        w.empty("k:autofit", A::new().a("xmlns:k", crate::autofit_ext::NS).a("saved", saved));
        w.close("a:ext");
        w.close("a:extLst");
    }
    w.close("a:bodyPr");
}

fn spacing(w: &mut W, tag: &str, s: &Spacing) {
    w.open0(tag);
    // DrawingML has no least line spacing: `{"atLeast": n}` is written as exactly n points.
    let clamped = match *s {
        Spacing::Lines { value } => Spacing::Lines { value: value.clamp(0.0, 132.0) },
        Spacing::Points { value } => Spacing::Points { value: value.clamp(0.0, 1584.0) },
        Spacing::AtLeast { value } => Spacing::AtLeast { value: value.clamp(0.0, 1584.0) },
        Spacing::Auto => Spacing::Auto,
    };
    let (element, val) = kition_office_core::drawingml::spacing_ooxml(clamped);
    w.val(&format!("a:{element}"), val);
    w.close(tag);
}

pub fn is_default_ppr(p: &ParaProps) -> bool {
    *p == ParaProps::default()
}

/// `a:pPr` / `a:lvlNpPr`.
pub fn ppr(w: &mut W, x: &mut Exp, o: &mut Out, tag: &str, level: Option<u8>, p: &ParaProps, def: Option<&RunProps>) {
    let a = A::new()
        .o("marL", p.margin_left.map(|v| emu(v.clamp(0.0, 4032.0))))
        .o("marR", p.margin_right.map(|v| emu(v.clamp(0.0, 4032.0))))
        .o("lvl", level.filter(|l| *l > 0).map(|l| l.min(8)))
        .o("indent", p.indent.map(|v| emu(v.clamp(-4032.0, 4032.0))))
        .o("algn", kition_office_core::drawingml::paragraph_align_ooxml(p.align, p.align_last, p.justify_by, p.rtl.unwrap_or(false)))
        .o("defTabSz", p.default_tab.map(|v| emu(v).max(0)))
        .b("rtl", p.rtl)
        .b("eaLnBrk", p.east_asian_line_break)
        .b("latinLnBrk", p.latin_line_break)
        .b("hangingPunct", p.hanging_punct)
        .o("fontAlgn", p.font_align.map(kition_slide_model::text::FontAlign::ooxml));
    let has_kids = p.line_spacing.is_some()
        || p.space_before.is_some()
        || p.space_after.is_some()
        || p.bullet.is_some()
        || p.bullet_font_family.is_some()
        || p.bullet_color.is_some()
        || p.bullet_size.is_some()
        || p.tabs.is_some()
        || def.is_some();
    if !has_kids {
        w.empty(tag, a);
        return;
    }
    w.open(tag, a);
    if let Some(s) = &p.line_spacing {
        spacing(w, "a:lnSpc", s);
    }
    if let Some(s) = &p.space_before {
        spacing(w, "a:spcBef", s);
    }
    if let Some(s) = &p.space_after {
        spacing(w, "a:spcAft", s);
    }
    if let Some(c) = &p.bullet_color {
        w.open0("a:buClr");
        color(w, c);
        w.close("a:buClr");
    }
    if let Some(s) = p.bullet_size {
        w.val("a:buSzPct", pct(s.clamp(0.25, 4.0)));
    }
    typeface(w, x, "a:buFont", &p.bullet_font_family);
    match &p.bullet {
        Some(Bullet::None) => w.empty0("a:buNone"),
        Some(Bullet::Char { char }) => w.empty("a:buChar", A::new().a("char", if char.is_empty() { "•" } else { char })),
        Some(Bullet::AutoNum { scheme, start_at }) => {
            let s = kition_office_core::drawingml::numbering_style_ooxml(scheme).unwrap_or("arabicPeriod");
            w.empty("a:buAutoNum", A::new().a("type", s).o("startAt", (*start_at != 1).then_some((*start_at).clamp(1, 32767))));
        }
        Some(Bullet::Picture { media }) => match x.media_rel(o, kition_slide_model::MediaId::parse(media), "image") {
            Some(rid) => {
                w.open0("a:buBlip");
                w.empty("a:blip", A::new().a("r:embed", rid));
                w.close("a:buBlip");
            }
            None => w.empty("a:buChar", A::new().a("char", "•")),
        },
        None => {}
    }
    if let Some(t) = &p.tabs {
        w.open0("a:tabLst");
        for tab in t.iter().take(32) {
            let al = match tab.align {
                TabAlign::Left => "l",
                TabAlign::Center => "ctr",
                TabAlign::Right => "r",
                TabAlign::Decimal => "dec",
            };
            w.empty("a:tab", A::new().a("pos", emu(tab.pos)).a("algn", al));
        }
        w.close("a:tabLst");
    }
    if let Some(d) = def {
        rpr(w, x, o, "a:defRPr", d);
    }
    w.close(tag);
}

/// `a:latin`, `a:buFont`…: the typeface, with the face attributes the file gave it in that slot.
fn typeface(w: &mut W, x: &Exp, tag: &str, f: &Option<String>) {
    if let Some(f) = f {
        let slot = tag.strip_prefix("a:").unwrap_or(tag);
        let mut a = A::new().a("typeface", f);
        if let Some(face) = x.font_face(slot, f) {
            a = a.o("panose", face.panose.as_deref()).o("pitchFamily", face.pitch_family.as_deref()).o("charset", face.charset.as_deref());
        }
        w.empty(tag, a);
    }
}

/// `a:rPr`, `a:defRPr`, `a:endParaRPr`.
pub fn rpr(w: &mut W, x: &mut Exp, o: &mut Out, tag: &str, r: &RunProps) {
    let a = A::new()
        .o("lang", r.lang.as_deref().filter(|l| !l.is_empty()))
        .o("sz", r.font_size.map(|s| (s.clamp(1.0, 4000.0) * 100.0).round() as i64))
        .b("b", r.bold)
        .b("i", r.italic)
        .o("u", r.underline.map(Underline::ooxml))
        .o(
            "strike",
            r.strikethrough.map(|s| match s {
                Strikethrough::None => "noStrike",
                Strikethrough::Single => "sngStrike",
                Strikethrough::Double => "dblStrike",
            }),
        )
        .o("kern", r.kern.map(|k| (k.clamp(0.0, 4000.0) * 100.0).round() as i64))
        .o(
            "cap",
            r.caps.map(|c| match c {
                Caps::None => "none",
                Caps::Small => "small",
                Caps::All => "all",
            }),
        )
        .o("spc", r.spacing.map(|s| (s.clamp(-4000.0, 4000.0) * 100.0).round() as i64))
        .o("baseline", r.baseline.map(|b| pct(b.clamp(-10.0, 10.0))))
        .b("noProof", r.no_proof);
    let has_kids = r.stroke.is_some()
        || r.fill.is_some()
        || r.effects.is_some()
        || r.highlight.is_some()
        || r.underline_color.is_some()
        || r.font_family.is_some()
        || r.font_family_east_asian.is_some()
        || r.font_family_complex_script.is_some()
        || r.font_family_symbol.is_some()
        || r.link.is_some();
    if !has_kids {
        w.empty(tag, a);
        return;
    }
    w.open(tag, a);
    if let Some(l) = &r.stroke {
        line(w, x, o, "a:ln", l);
    }
    if let Some(f) = &r.fill {
        match f {
            Fill::Background => {}
            f => fill(w, x, o, f),
        }
    }
    if let Some(e) = &r.effects {
        effects(w, e);
    }
    if let Some(h) = &r.highlight {
        w.open0("a:highlight");
        color(w, h);
        w.close("a:highlight");
    }
    if let Some(c) = &r.underline_color {
        w.open0("a:uFill");
        solid(w, c);
        w.close("a:uFill");
    }
    typeface(w, x, "a:latin", &r.font_family);
    typeface(w, x, "a:ea", &r.font_family_east_asian);
    typeface(w, x, "a:cs", &r.font_family_complex_script);
    typeface(w, x, "a:sym", &r.font_family_symbol);
    if let Some(h) = &r.link {
        hyperlink(w, x, o, "a:hlinkClick", h);
    }
    w.close(tag);
}

/// `a:lstStyle`-like element (`a:lstStyle`, `p:titleStyle`, `p:defaultTextStyle`…).
pub fn list_style(w: &mut W, x: &mut Exp, o: &mut Out, tag: &str, ls: &ListStyle) {
    if ls.is_empty() {
        w.empty0(tag);
        return;
    }
    w.open0(tag);
    if let Some(l) = &ls.default_level {
        let def = (l.run != RunProps::default()).then_some(&l.run);
        ppr(w, x, o, "a:defPPr", None, &l.para, def);
    }
    for (i, l) in ls.levels.iter().enumerate().take(9) {
        if let Some(l) = l {
            let t = format!("a:lvl{}pPr", i + 1);
            let def = (l.run != RunProps::default()).then_some(&l.run);
            ppr(w, x, o, &t, None, &l.para, def);
        }
    }
    w.close(tag);
}

/// Write `<tag>` text body (`p:txBody`, `a:txBody`). `math` selects the OMML form of equations;
/// `saved`: whether its shrink result is a saved one (the shape's `autofit_saved`).
pub fn text_body(w: &mut W, x: &mut Exp, o: &mut Out, tag: &str, tb: &TextBody, math: bool, saved: Option<bool>) {
    if tb.paragraphs.len() > crate::MAX_PARAGRAPHS {
        x.refused
            .get_or_insert_with(|| crate::PptxError::TooLarge(format!("more than {} paragraphs in one text in {}", crate::MAX_PARAGRAPHS, o.name)));
        return;
    }
    w.open0(tag);
    body_pr(w, tb, saved);
    list_style(w, x, o, "a:lstStyle", &tb.list_style);
    if tb.paragraphs.is_empty() {
        w.empty0("a:p");
    }
    for (pi, p) in tb.paragraphs.iter().enumerate() {
        paragraph(w, x, o, p, math, pi);
    }
    w.close(tag);
}

fn run_text(w: &mut W, x: &mut Exp, o: &mut Out, text: &str, props: &RunProps) {
    for (i, piece) in text.split(['\n', '\u{b}']).enumerate() {
        if i > 0 {
            w.open0("a:br");
            rpr(w, x, o, "a:rPr", props);
            w.close("a:br");
        }
        if piece.is_empty() && i > 0 {
            continue;
        }
        w.open0("a:r");
        rpr(w, x, o, "a:rPr", props);
        w.elt("a:t", piece);
        w.close("a:r");
    }
}

pub fn paragraph(w: &mut W, x: &mut Exp, o: &mut Out, p: &Paragraph, math: bool, index: usize) {
    w.open0("a:p");
    if p.level > 0 || !is_default_ppr(&p.props) {
        ppr(w, x, o, "a:pPr", Some(p.level), &p.props, None);
    }
    for (ri, r) in p.runs.iter().enumerate() {
        match &r.kind {
            RunKind::Text => run_text(w, x, o, &r.text, &r.props),
            RunKind::Break => {
                w.open0("a:br");
                rpr(w, x, o, "a:rPr", &r.props);
                w.close("a:br");
            }
            RunKind::Field { field, format } => {
                let id = crate::tables::guid(&format!("{}:{index}:{ri}:{field}", o.name));
                // A date field is written as the DrawingML code of its pattern in the run's language.
                let field = kition_office_core::drawingml::field_ooxml(field, format.as_deref(), r.props.lang.as_deref());
                let ty = (!field.is_empty() && field.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(field.as_str());
                w.open("a:fld", A::new().a("id", id).o("type", ty));
                rpr(w, x, o, "a:rPr", &r.props);
                w.elt("a:t", &r.text);
                w.close("a:fld");
            }
            RunKind::Math(equation) => {
                let omml = &equation.omml;
                if math && !omml.is_empty() {
                    w.open("a14:m", A::new().a("xmlns:a14", crate::opc::NS_A14));
                    w.raw(omml);
                    w.close("a14:m");
                } else {
                    run_text(w, x, o, &r.text, &r.props);
                }
            }
        }
    }
    if p.end_props != RunProps::default() {
        rpr(w, x, o, "a:endParaRPr", &p.end_props);
    }
    w.close("a:p");
}

pub fn has_math(tb: &TextBody) -> bool {
    tb.paragraphs.iter().flat_map(|p| &p.runs).any(|r| matches!(&r.kind, RunKind::Math(m) if !m.omml.is_empty()))
}
