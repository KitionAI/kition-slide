//! Shape trees: autoshapes, pictures, groups, connectors, tables, charts, media, ink and kept objects.

use std::collections::{HashMap, HashSet};

use kition_slide_geom::Xfrm;
use kition_slide_model::style::Fill;
use kition_slide_model::table::Table;
use kition_slide_model::{Geom, PhType, Shape, ShapeId, ShapeKind, ShapeStyle, walk};

use super::dml::{self, emu, emu_pos};
use super::{Exp, Out};
use crate::opc::NS_MC;
use crate::xml::{A, W};

/// cNvPr ids for one part.
pub struct IdMap {
    pub map: HashMap<ShapeId, u32>,
    next: u32,
}

impl IdMap {
    pub fn build(shapes: &[Shape]) -> Self {
        let mut map = HashMap::new();
        let mut used = HashSet::new();
        let mut max = 1u32;
        walk(shapes, &mut |s, _| {
            if s.id.0 >= 2 && s.id.0 < i32::MAX as u32 {
                max = max.max(s.id.0);
            }
        });
        let mut next = max;
        walk(shapes, &mut |s, _| {
            let id = if s.id.0 >= 2 && s.id.0 < i32::MAX as u32 && !used.contains(&s.id.0) {
                s.id.0
            } else {
                next = next.saturating_add(1);
                next
            };
            used.insert(id);
            map.entry(s.id).or_insert(id);
        });
        IdMap { map, next }
    }
    pub fn get(&self, id: ShapeId) -> Option<u32> {
        self.map.get(&id).copied()
    }
    pub fn fresh(&mut self) -> u32 {
        self.next = self.next.saturating_add(1);
        self.next
    }
}

pub struct Ctx<'a> {
    pub ids: &'a mut IdMap,
    /// The shape id written for the shape currently being written (duplicate model ids get fresh ones).
    pub written: HashSet<u32>,
}

impl Ctx<'_> {
    fn id_for(&mut self, s: &Shape) -> u32 {
        let id = self.ids.get(s.id).unwrap_or(0);
        if id >= 2 && self.written.insert(id) {
            return id;
        }
        let f = self.ids.fresh();
        self.written.insert(f);
        f
    }
}

fn preset_name(name: &str) -> &str {
    if name == "textBox" || name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) { "rect" } else { name }
}

/// Non-adjust shape guides some presets carry in their `avLst` (ECMA-376 default values).
fn extra_guides(name: &str) -> &'static [(&'static str, i64)] {
    match name {
        "star5" | "pentagon" => &[("hf", 105_146), ("vf", 110_557)],
        "star7" | "heptagon" => &[("hf", 102_572), ("vf", 105_210)],
        "star6" => &[("hf", 115_470)],
        "star10" => &[("hf", 105_146)],
        "hexagon" => &[("vf", 115_470)],
        "decagon" => &[("vf", 105_146)],
        _ => &[],
    }
}

/// A shape's size in EMU as custom geometry guides see it (the import's default without a box).
fn guide_size(xfrm: Option<&Xfrm>) -> (f64, f64) {
    xfrm.map(|x| (kition_slide_geom::pt_to_emu(x.width) as f64, kition_slide_geom::pt_to_emu(x.height) as f64)).unwrap_or((21600.0, 21600.0))
}

pub fn geometry(w: &mut W, g: &Geom, size: (f64, f64)) {
    match g {
        Geom::Preset { preset, adjust } => {
            let name = preset_name(preset);
            w.open("a:prstGeom", A::new().a("prst", name));
            if adjust.is_empty() {
                w.empty0("a:avLst");
            } else {
                // A reader wants the complete guide list once any is given.
                let defaults = kition_slide_geom::preset::info(name).map(|i| i.defaults).unwrap_or(&[]);
                let mut vals: Vec<f64> = g.adjust_values().into_iter().take(16).collect();
                while vals.len() < defaults.len() {
                    vals.push(defaults.get(vals.len()).copied().unwrap_or(0.0));
                }
                w.open0("a:avLst");
                let single = if defaults.is_empty() { vals.len() == 1 } else { defaults.len() == 1 };
                for (i, v) in vals.iter().enumerate() {
                    // The guide's name as the file gave it, else the preset's.
                    let given = adjust.keys().find(|k| kition_office_core::model::guide_index(k) == Some(i));
                    let n = match given {
                        Some(k) => k.clone(),
                        None if single && i == 0 => "adj".to_string(),
                        None => format!("adj{}", i + 1),
                    };
                    let v = if v.is_finite() { v.round().clamp(-2.0e9, 2.0e9) as i64 } else { 0 };
                    w.empty("a:gd", A::new().a("name", n).a("fmla", format!("val {v}")));
                }
                for (n, v) in extra_guides(name) {
                    w.empty("a:gd", A::new().a("name", *n).a("fmla", format!("val {v}")));
                }
                w.close("a:avLst");
            }
            w.close("a:prstGeom");
        }
        Geom::Custom { paths, source } => {
            if let Some(src) = source.as_deref().and_then(|src| kition_office_core::custgeom::source_if_current(src, paths, size.0, size.1)) {
                w.raw(src);
            } else if paths.is_empty() {
                w.open("a:prstGeom", A::new().a("prst", "rect"));
                w.empty0("a:avLst");
                w.close("a:prstGeom");
            } else {
                kition_office_core::custgeom::write_cust_geom(&mut w.s, paths);
            }
        }
    }
}

fn cnvpr(w: &mut W, x: &mut Exp, o: &mut Out, id: u32, s: &Shape) {
    let a = A::new()
        .a("id", id)
        .a("name", if s.name.is_empty() { format!("Shape {id}") } else { s.name.clone() })
        .o("descr", (!s.alt_text.is_empty()).then_some(s.alt_text.as_str()))
        .t("hidden", s.hidden)
        .o("title", (!s.title.is_empty()).then_some(s.title.as_str()));
    let identity = kition_slide_model::identity::guid(&s.identity);
    if s.click.is_none() && s.hover.is_none() && !s.decorative && identity.is_none() {
        w.empty("p:cNvPr", a);
        return;
    }
    w.open("p:cNvPr", a);
    if let Some(h) = &s.click {
        dml::hyperlink(w, x, o, "a:hlinkClick", h);
    }
    if let Some(h) = &s.hover {
        dml::hyperlink(w, x, o, "a:hlinkHover", h);
    }
    if s.decorative || identity.is_some() {
        w.open0("a:extLst");
        if let Some(identity) = identity {
            w.open("a:ext", A::new().a("uri", "{FF2B5EF4-FFF2-40B4-BE49-F238E27FC236}"));
            w.empty("a16:creationId", A::new().a("xmlns:a16", "http://schemas.microsoft.com/office/drawing/2014/main").a("id", identity));
            w.close("a:ext");
        }
        if s.decorative {
            w.open("a:ext", A::new().a("uri", "{C183D7F6-B498-43B3-948B-1728B52AA6E4}"));
            w.empty("adec:decorative", A::new().a("xmlns:adec", "http://schemas.microsoft.com/office/drawing/2017/decorative").a("val", "1"));
            w.close("a:ext");
        }
        w.close("a:extLst");
    }
    w.close("p:cNvPr");
}

fn nv_pr(w: &mut W, x: &mut Exp, o: &mut Out, s: &Shape) {
    match &s.ph {
        None if s.tags.is_empty() => w.empty0("p:nvPr"),
        None => {
            w.open0("p:nvPr");
            super::cust_data(w, x, o, &s.tags);
            w.close("p:nvPr");
        }
        Some(ph) => {
            w.open0("p:nvPr");
            let ty = match ph.kind {
                PhType::Obj => None,
                k => Some(k.xml()),
            };
            let sz = ph.size.as_deref().filter(|z| matches!(*z, "full" | "half" | "quarter"));
            w.empty(
                "p:ph",
                A::new()
                    .o("type", ty)
                    .o("orient", ph.vertical.then_some("vert"))
                    .o("sz", sz)
                    .o("idx", (ph.idx != 0).then_some(ph.idx))
                    .t("hasCustomPrompt", ph.has_custom_prompt),
            );
            super::cust_data(w, x, o, &s.tags);
            w.close("p:nvPr");
        }
    }
}

fn locks(w: &mut W, tag: &str, s: &Shape, extra: A) {
    let a = extra.t("noGrp", s.ph.is_some()).t("noMove", s.locked).t("noResize", s.locked);
    if a.v.is_empty() {
        return;
    }
    w.empty(tag, a);
}

fn style(w: &mut W, st: &ShapeStyle) {
    w.open0("p:style");
    for (tag, r) in [("a:lnRef", &st.line_ref), ("a:fillRef", &st.fill_ref), ("a:effectRef", &st.effect_ref)] {
        w.open(tag, A::new().a("idx", r.idx));
        dml::color(w, &r.color);
        w.close(tag);
    }
    let idx = kition_slide_model::style::font_collection_xml(st.font_ref.idx);
    match &st.font_ref.color {
        Some(c) => {
            w.open("a:fontRef", A::new().a("idx", idx));
            dml::color(w, c);
            w.close("a:fontRef");
        }
        None => w.empty("a:fontRef", A::new().a("idx", idx)),
    }
    w.close("p:style");
}

/// `p:spPr` contents (also used for pictures and connectors).
fn sp_pr(w: &mut W, x: &mut Exp, o: &mut Out, s: &Shape, geom: bool) {
    w.open0("p:spPr");
    if let Some(xf) = &s.xfrm {
        dml::xfrm(w, "a:xfrm", xf, None);
    }
    if geom && (s.xfrm.is_some() || s.ph.is_none() || !kition_slide_model::plain_rect(&s.geom)) {
        geometry(w, &s.geom, guide_size(s.xfrm.as_ref()));
    }
    if let Some(f) = &s.fill {
        dml::fill(w, x, o, f);
    }
    if let Some(l) = &s.line {
        dml::line(w, x, o, "a:ln", l);
    }
    if let Some(fx) = &s.effects {
        dml::effects(w, fx);
        if let Some(raw) = &fx.raw3d {
            w.raw(raw);
        }
    }
    w.close("p:spPr");
}

/// Write the children of a shape tree.
pub fn shapes(w: &mut W, x: &mut Exp, o: &mut Out, cx: &mut Ctx, list: &[Shape], depth: usize) {
    if depth > 32 {
        return;
    }
    for s in list {
        shape(w, x, o, cx, s, depth);
    }
}

pub fn shape(w: &mut W, x: &mut Exp, o: &mut Out, cx: &mut Ctx, s: &Shape, depth: usize) {
    match &s.kind {
        ShapeKind::Shape => {
            if s.text.as_ref().is_some_and(dml::has_math) {
                // Equations: OMML for readers that know it, plain text otherwise.
                w.open("mc:AlternateContent", A::new().a("xmlns:mc", NS_MC));
                w.open("mc:Choice", A::new().a("xmlns:a14", crate::opc::NS_A14).a("Requires", "a14"));
                let id = cx.id_for(s);
                sp(w, x, o, id, s, true);
                w.close("mc:Choice");
                w.open0("mc:Fallback");
                // The file's own fallback (a picture of the equation) while the shape is as read.
                if !s.fallback.as_deref().is_some_and(|kept| fallback(w, x, o, id, s, kept)) {
                    sp(w, x, o, id, s, false);
                }
                w.close("mc:Fallback");
                w.close("mc:AlternateContent");
            } else {
                let id = cx.id_for(s);
                sp(w, x, o, id, s, false);
            }
        }
        ShapeKind::Picture { fill } => {
            let id = cx.id_for(s);
            w.open0("p:pic");
            w.open0("p:nvPicPr");
            cnvpr(w, x, o, id, s);
            w.open0("p:cNvPicPr");
            locks(w, "a:picLocks", s, A::new().a("noChangeAspect", "1"));
            w.close("p:cNvPicPr");
            nv_pr(w, x, o, s);
            w.close("p:nvPicPr");
            dml::blip_fill(w, x, o, "p:blipFill", fill);
            let mut s2 = s.clone();
            if matches!(s2.fill, Some(Fill::Picture(_) | Fill::Background | Fill::Group)) {
                s2.fill = None;
            }
            sp_pr(w, x, o, &s2, true);
            if let Some(st) = &s.style {
                style(w, st);
            }
            w.close("p:pic");
        }
        ShapeKind::Group { children, child } => {
            // A smart graphic group nobody has edited is written back as the diagram it was read from.
            if let Some(d) = &s.diagram
                && d.fingerprint == kition_slide_model::shapes_fingerprint(children, &x.p.media)
                && diagram(w, x, o, cx, s, d)
            {
                return;
            }
            let id = cx.id_for(s);
            w.open0("p:grpSp");
            w.open0("p:nvGrpSpPr");
            cnvpr(w, x, o, id, s);
            w.open0("p:cNvGrpSpPr");
            locks(w, "a:grpSpLocks", s, A::new());
            w.close("p:cNvGrpSpPr");
            nv_pr(w, x, o, s);
            w.close("p:nvGrpSpPr");
            w.open0("p:grpSpPr");
            let xf = s.xfrm.unwrap_or(*child);
            dml::xfrm(w, "a:xfrm", &xf, Some(child));
            if let Some(f) = &s.fill {
                dml::fill(w, x, o, f);
            }
            if let Some(fx) = &s.effects {
                dml::effects(w, fx);
            }
            w.close("p:grpSpPr");
            shapes(w, x, o, cx, children, depth + 1);
            w.close("p:grpSp");
        }
        ShapeKind::Connector { start, end } => {
            let id = cx.id_for(s);
            w.open0("p:cxnSp");
            w.open0("p:nvCxnSpPr");
            cnvpr(w, x, o, id, s);
            let st = start.and_then(|c| cx.ids.get(c.shape).map(|i| (i, c.site)));
            let en = end.and_then(|c| cx.ids.get(c.shape).map(|i| (i, c.site)));
            if st.is_none() && en.is_none() && !s.locked {
                w.empty0("p:cNvCxnSpPr");
            } else {
                w.open0("p:cNvCxnSpPr");
                locks(w, "a:cxnSpLocks", s, A::new());
                if let Some((i, site)) = st {
                    w.empty("a:stCxn", A::new().a("id", i).a("idx", site));
                }
                if let Some((i, site)) = en {
                    w.empty("a:endCxn", A::new().a("id", i).a("idx", site));
                }
                w.close("p:cNvCxnSpPr");
            }
            nv_pr(w, x, o, s);
            w.close("p:nvCxnSpPr");
            let mut s2 = s.clone();
            if matches!(s2.fill, Some(Fill::Background)) {
                s2.fill = None;
            }
            if s2.geom.preset_name() == Some("rect") {
                s2.geom = Geom::preset("line");
            }
            sp_pr(w, x, o, &s2, true);
            if let Some(st) = &s.style {
                style(w, st);
            }
            w.close("p:cxnSp");
        }
        ShapeKind::Table(t) => {
            let id = cx.id_for(s);
            frame_open(w, x, o, id, s);
            w.open("a:graphicData", A::new().a("uri", "http://schemas.openxmlformats.org/drawingml/2006/table"));
            table(w, x, o, t);
            w.close("a:graphicData");
            frame_close(w);
        }
        ShapeKind::Chart(c) => {
            let id = cx.id_for(s);
            let rid = x.chart_rel(o, c);
            frame_open(w, x, o, id, s);
            w.open("a:graphicData", A::new().a("uri", "http://schemas.openxmlformats.org/drawingml/2006/chart"));
            w.empty("c:chart", A::new().a("xmlns:c", crate::opc::NS_C).a("r:id", rid));
            w.close("a:graphicData");
            frame_close(w);
        }
        ShapeKind::Media(m) => {
            let id = cx.id_for(s);
            media(w, x, o, id, s, m);
        }
        ShapeKind::Ink { strokes } => {
            // Ink becomes a group of freeform lines.
            let id = cx.id_for(s);
            let xf = s.xfrm.unwrap_or_default();
            w.open0("p:grpSp");
            w.open0("p:nvGrpSpPr");
            cnvpr(w, x, o, id, s);
            w.empty0("p:cNvGrpSpPr");
            w.empty0("p:nvPr");
            w.close("p:nvGrpSpPr");
            w.open0("p:grpSpPr");
            dml::xfrm(w, "a:xfrm", &xf, Some(&xf));
            w.close("p:grpSpPr");
            for (i, st) in strokes.iter().enumerate().take(10_000) {
                let Some(stroke) = ink_shape(st, i) else { continue };
                let sid = cx.ids.fresh();
                sp(w, x, o, sid, &stroke, false);
            }
            w.close("p:grpSp");
        }
        ShapeKind::Opaque { xml, preview, label, rels, .. } => opaque(w, x, o, cx, s, xml, *preview, label, rels),
    }
}

fn ink_shape(st: &kition_slide_model::InkStroke, i: usize) -> Option<Shape> {
    let pts: Vec<(f64, f64)> = st.points.iter().filter(|p| p[0].is_finite() && p[1].is_finite()).map(|p| (p[0], p[1])).collect();
    let (x0, y0) = pts.iter().fold((f64::MAX, f64::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
    let (x1, y1) = pts.iter().fold((f64::MIN, f64::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
    if pts.len() < 2 {
        return None;
    }
    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let mut d = String::new();
    for (k, (px, py)) in pts.iter().enumerate() {
        d.push_str(if k == 0 { "M " } else { "L " });
        d.push_str(&format!("{:.2} {:.2} ", px - x0, py - y0));
    }
    let mut c = kition_slide_model::style::Color::from(kition_slide_model::ink_rgba(st).with_alpha(255));
    if st.tool == kition_slide_model::InkTool::Highlighter {
        c = c.with_alpha(0.5);
    }
    Some(Shape {
        id: ShapeId(0),
        name: format!("Ink {}", i + 1),
        xfrm: Some(Xfrm::new(x0, y0, w, h)),
        geom: Geom::Custom {
            paths: vec![kition_slide_model::CustomPath::with_fill_mode(w, h, &d, kition_slide_geom::preset::FillMode::None, true)],
            source: None,
        },
        fill: Some(Fill::None),
        line: Some(kition_slide_model::Line {
            cap: Some(kition_slide_model::style::LineCap::Round),
            join: Some(kition_slide_model::style::LineJoin::Round),
            ..kition_slide_model::Line::solid(c, st.width.max(0.25))
        }),
        ..Default::default()
    })
}

fn sp(w: &mut W, x: &mut Exp, o: &mut Out, id: u32, s: &Shape, math: bool) {
    w.open("p:sp", A::new().t("useBgFill", matches!(s.fill, Some(Fill::Background))));
    w.open0("p:nvSpPr");
    cnvpr(w, x, o, id, s);
    let mut cnv = A::new();
    if s.text_box {
        cnv = cnv.a("txBox", "1");
    }
    let lock = s.ph.is_some() || s.locked;
    if lock {
        w.open("p:cNvSpPr", cnv);
        locks(w, "a:spLocks", s, A::new());
        w.close("p:cNvSpPr");
    } else {
        w.empty("p:cNvSpPr", cnv);
    }
    nv_pr(w, x, o, s);
    w.close("p:nvSpPr");
    let tmp;
    let sref = if matches!(s.fill, Some(Fill::Background)) {
        let mut c = s.clone();
        c.fill = None;
        tmp = c;
        &tmp
    } else {
        s
    };
    sp_pr(w, x, o, sref, true);
    if let Some(st) = &s.style {
        style(w, st);
    }
    if let Some(tb) = &s.text {
        // A shape's own text with no anchor shows middle-anchored in Kition (`resolve::body`); a
        // file without the attribute means top (the schema default), so write it out.
        if s.ph.is_none() && !s.text_box && tb.vertical_align.is_none() {
            let mut centred = tb.clone();
            centred.vertical_align = Some(kition_slide_model::text::VerticalAlign::Center);
            dml::text_body(w, x, o, "p:txBody", &centred, math, s.autofit_saved);
        } else {
            dml::text_body(w, x, o, "p:txBody", tb, math, s.autofit_saved);
        }
    }
    w.close("p:sp");
}

fn frame_open(w: &mut W, x: &mut Exp, o: &mut Out, id: u32, s: &Shape) {
    w.open0("p:graphicFrame");
    w.open0("p:nvGraphicFramePr");
    cnvpr(w, x, o, id, s);
    w.open0("p:cNvGraphicFramePr");
    w.empty("a:graphicFrameLocks", A::new().a("noGrp", "1").t("noMove", s.locked).t("noResize", s.locked));
    w.close("p:cNvGraphicFramePr");
    nv_pr(w, x, o, s);
    w.close("p:nvGraphicFramePr");
    let xf = s.xfrm.unwrap_or_default();
    let mut xf0 = xf;
    xf0.rotation = 0.0;
    xf0.flip_h = false;
    xf0.flip_v = false;
    dml::xfrm(w, "p:xfrm", &xf0, None);
    w.open0("a:graphic");
}

fn frame_close(w: &mut W) {
    w.close("a:graphic");
    w.close("p:graphicFrame");
}

fn table(w: &mut W, x: &mut Exp, o: &mut Out, t: &Table) {
    let mut t = t.clone();
    t.normalize();
    w.open0("a:tbl");
    let (guid, _) = crate::tables::guid_for_style(&t.style);
    if !x.table_styles.contains(&t.style) {
        x.table_styles.push(t.style.clone());
    }
    w.open(
        "a:tblPr",
        A::new()
            .t("firstRow", t.header_row)
            .t("firstCol", t.first_col)
            .t("lastRow", t.total_row)
            .t("lastCol", t.last_col)
            .t("bandRow", t.band_row)
            .t("bandCol", t.band_col),
    );
    w.elt("a:tableStyleId", &guid);
    crate::member_ids::write(w, &t);
    w.close("a:tblPr");
    w.open0("a:tblGrid");
    for c in &t.cols {
        w.empty("a:gridCol", A::new().a("w", emu_pos(*c)));
    }
    w.close("a:tblGrid");
    for row in &t.rows {
        w.open("a:tr", A::new().a("h", emu_pos(row.height)));
        for c in &row.cells {
            w.open(
                "a:tc",
                A::new()
                    .o("gridSpan", (c.grid_span > 1).then_some(c.grid_span))
                    .o("rowSpan", (c.row_span > 1).then_some(c.row_span))
                    .t("hMerge", c.h_merge)
                    .t("vMerge", c.v_merge),
            );
            dml::text_body(w, x, o, "a:txBody", &c.text, false, None);
            let mut a = A::new();
            if let Some(m) = c.margins {
                a = a.a("marL", emu(m[0])).a("marR", emu(m[1])).a("marT", emu(m[2])).a("marB", emu(m[3]));
            }
            a = a.o("vert", c.vertical.map(dml::direction_xml)).o(
                "anchor",
                c.vertical_align.map(|a| match a {
                    kition_slide_model::text::VerticalAlign::Justified | kition_slide_model::text::VerticalAlign::Distributed => "t",
                    other => dml::anchor_xml(other),
                }),
            );
            w.open("a:tcPr", a);
            for (tag, l) in [
                ("a:lnL", &c.borders[0]),
                ("a:lnR", &c.borders[1]),
                ("a:lnT", &c.borders[2]),
                ("a:lnB", &c.borders[3]),
                ("a:lnTlToBr", &c.diagonal_down),
                ("a:lnBlToTr", &c.diagonal_up),
            ] {
                if let Some(l) = l {
                    dml::line(w, x, o, tag, l);
                }
            }
            if let Some(f) = &c.fill {
                match f {
                    Fill::Background => {}
                    f => dml::fill(w, x, o, f),
                }
            }
            w.close("a:tcPr");
            w.close("a:tc");
        }
        w.close("a:tr");
    }
    w.close("a:tbl");
}

fn media(w: &mut W, x: &mut Exp, o: &mut Out, id: u32, s: &Shape, m: &kition_slide_model::MediaClip) {
    let kind = if m.video { "video" } else { "audio" };
    let link = x.media_rel(o, m.media, kind);
    let embed = x.media_rel_new(o, m.media, crate::opc::RT_MEDIA);
    w.open0("p:pic");
    w.open0("p:nvPicPr");
    let mut s2 = s.clone();
    if s2.click.is_none() {
        s2.click = Some(kition_slide_model::text::Hyperlink {
            action: kition_slide_model::text::Action::PlayMedia,
            tooltip: String::new(),
            highlight_click: false,
        });
    }
    cnvpr(w, x, o, id, &s2);
    w.open0("p:cNvPicPr");
    w.empty("a:picLocks", A::new().a("noChangeAspect", "1"));
    w.close("p:cNvPicPr");
    w.open0("p:nvPr");
    if let Some(ph) = &s.ph {
        let _ = ph;
    }
    let tag = if m.video { "a:videoFile" } else { "a:audioFile" };
    if let Some(l) = &link {
        w.empty(tag, A::new().a("r:link", l));
    }
    super::cust_data(w, x, o, &s.tags);
    if let Some(e) = &embed {
        w.open0("p:extLst");
        w.open("p:ext", A::new().a("uri", "{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}"));
        w.open("p14:media", A::new().a("xmlns:p14", crate::opc::NS_P14).a("r:embed", e));
        if m.trim_start_ms > 0 || m.trim_end_ms > 0 {
            w.empty(
                "p14:trim",
                A::new().o("st", (m.trim_start_ms > 0).then_some(m.trim_start_ms)).o("end", (m.trim_end_ms > 0).then_some(m.trim_end_ms)),
            );
        }
        if m.fade_in_ms > 0 || m.fade_out_ms > 0 {
            w.empty("p14:fade", A::new().o("in", (m.fade_in_ms > 0).then_some(m.fade_in_ms)).o("out", (m.fade_out_ms > 0).then_some(m.fade_out_ms)));
        }
        if !m.bookmarks.is_empty() {
            w.open0("p14:bmkLst");
            for b in m.bookmarks.iter().take(1000) {
                w.empty("p14:bmk", A::new().a("name", &b.name).a("time", b.time_ms));
            }
            w.close("p14:bmkLst");
        }
        w.close("p14:media");
        w.close("p:ext");
        w.close("p:extLst");
    }
    w.close("p:nvPr");
    w.close("p:nvPicPr");
    let poster = kition_slide_model::style::picture_fill(m.poster.unwrap_or_default());
    dml::blip_fill(w, x, o, "p:blipFill", &poster);
    let mut s3 = s.clone();
    s3.fill = None;
    sp_pr(w, x, o, &s3, true);
    w.close("p:pic");
}

#[allow(clippy::too_many_arguments)]
fn opaque(
    w: &mut W,
    x: &mut Exp,
    o: &mut Out,
    cx: &mut Ctx,
    s: &Shape,
    xml: &str,
    preview: Option<kition_slide_model::MediaId>,
    label: &str,
    rels: &[kition_slide_model::KeptRel],
) {
    // Kept XML is written back as it was, with the parts its relationships name written along
    // (an OLE object's embedding and picture) and its references renumbered for this part.
    if let Ok(mut doc) = crate::xml::parse(xml.as_bytes())
        && matches!(doc.root.local(), "graphicFrame" | "sp" | "grpSp" | "cxnSp" | "contentPart" | "AlternateContent")
        && !zoom_of_none(x, &doc.root)
        && relink(x, o, &mut doc.root, rels)
    {
        let mut root = doc.root;
        let id = cx.id_for(s);
        set_cnvpr_id(&mut root, id);
        set_creation_id(&mut root, &s.identity);
        if let Some(xf) = &s.xfrm {
            place(&mut root, xf);
        }
        w.raw(&root.to_xml());
        return;
    }
    log::warn!("pptx: object '{label}' written as its preview picture");
    let id = cx.id_for(s);
    let mut p = s.clone();
    if p.name.is_empty() {
        p.name = label.to_string();
    }
    match preview {
        Some(m) if x.p.media(m).is_some() => {
            let adjust = match &s.kind {
                ShapeKind::Opaque { preview_adjust, .. } => preview_adjust.clone().unwrap_or_default(),
                _ => Default::default(),
            };
            p.kind = ShapeKind::Picture { fill: kition_slide_model::style::PictureFill { adjust, ..kition_slide_model::style::picture_fill(m) } };
            p.ph = None;
            shape_with_id(w, x, o, cx, &p, id);
        }
        _ => {
            p.kind = ShapeKind::Shape;
            p.ph = None;
            p.geom = Geom::preset("rect");
            p.fill = Some(Fill::None);
            p.text = None;
            sp(w, x, o, id, &p, false);
        }
    }
}

/// Whether kept XML is a zoom into a slide the presentation no longer has.
fn zoom_of_none(x: &Exp, root: &crate::xml::El) -> bool {
    root.find("sldZmObj").and_then(|zoom| zoom.u32("sldId")).is_some_and(|id| !x.sld_ids.contains(&id))
}

/// Takes the links to slides the presentation no longer has out of kept XML.
fn drop_gone_links(x: &Exp, el: &mut crate::xml::El, depth: usize) {
    if depth > crate::xml::MAX_DEPTH {
        return;
    }
    el.children.retain(|c| match c {
        crate::xml::Node::El(link) if matches!(link.local(), "hlinkClick" | "hlinkHover" | "hlinkMouseOver") => {
            link.attr("r:id").is_none_or(|id| !id.starts_with("slide:") || x.kept_slide(id).is_some())
        }
        _ => true,
    });
    for c in el.elements_mut() {
        drop_gone_links(x, c, depth + 1);
    }
}

/// Point the relationship references of kept XML at relationships of `o` (adding the parts they
/// target); `false` (nothing added) when one names no kept relationship or cannot be written.
pub(super) fn relink(x: &mut Exp, o: &mut Out, root: &mut crate::xml::El, rels: &[kition_slide_model::KeptRel]) -> bool {
    if !crate::read::has_rel_refs(root) {
        return true;
    }
    drop_gone_links(x, root, 0);
    let mut probe = root.clone();
    if !crate::read::map_rel_refs(&mut probe, &mut |id| {
        if x.kept_slide(id).is_some() {
            return Some(String::new());
        }
        rels.iter().find(|r| r.id == id).and_then(|r| x.p.media(kition_slide_model::style::rel_media(r))).map(|_| String::new())
    }) {
        return false;
    }
    let mut done: HashMap<String, String> = HashMap::new();
    crate::read::map_rel_refs(root, &mut |id| {
        if let Some(n) = done.get(id) {
            return Some(n.clone());
        }
        let n = match x.slide_rel(o, id) {
            Some(n) => n,
            None => x.kept_rel(o, rels.iter().find(|r| r.id == id)?)?,
        };
        done.insert(id.to_string(), n.clone());
        Some(n)
    })
}

fn shape_with_id(w: &mut W, x: &mut Exp, o: &mut Out, cx: &mut Ctx, s: &Shape, id: u32) {
    // Pictures only: reuse the given id.
    if let ShapeKind::Picture { fill } = &s.kind {
        w.open0("p:pic");
        w.open0("p:nvPicPr");
        cnvpr(w, x, o, id, s);
        w.open0("p:cNvPicPr");
        w.empty("a:picLocks", A::new().a("noChangeAspect", "1"));
        w.close("p:cNvPicPr");
        w.empty0("p:nvPr");
        w.close("p:nvPicPr");
        dml::blip_fill(w, x, o, "p:blipFill", fill);
        let mut s2 = s.clone();
        s2.fill = None;
        sp_pr(w, x, o, &s2, true);
        w.close("p:pic");
    } else {
        shape(w, x, o, cx, s, 0);
    }
}

/// The `xfrm` that says where the kept object `el` is.
pub(crate) fn frame_of(el: &crate::xml::El) -> Option<&crate::xml::El> {
    match el.local() {
        "graphicFrame" | "contentPart" => el.child("xfrm"),
        "sp" | "cxnSp" | "pic" => el.path(&["spPr", "xfrm"]),
        "grpSp" => el.path(&["grpSpPr", "xfrm"]),
        _ => None,
    }
}

/// Calls `f` on the object kept XML holds: the element itself, or each form of an
/// `mc:AlternateContent`.
fn each_form(root: &mut crate::xml::El, f: &mut dyn FnMut(&mut crate::xml::El)) {
    if root.is("AlternateContent") {
        root.elements_mut().filter_map(|branch| branch.elements_mut().next()).for_each(f);
    } else {
        f(root);
    }
}

/// Kept XML at the shape's place and size (the editor may have moved or resized it). The forms of
/// one object lie a little differently in some files: they are left so while it is where it was.
pub(crate) fn place(root: &mut crate::xml::El, xf: &Xfrm) {
    let (off, ext) = ([emu(xf.x), emu(xf.y)], [emu_pos(xf.width), emu_pos(xf.height)]);
    let mut moved = None;
    each_form(root, &mut |form| {
        let there = |frame: &crate::xml::El| {
            frame.child("off").is_some_and(|c| c.i64("x") == Some(off[0]) && c.i64("y") == Some(off[1]))
                && frame.child("ext").is_some_and(|c| c.i64("cx") == Some(ext[0]) && c.i64("cy") == Some(ext[1]))
        };
        if !*moved.get_or_insert_with(|| !frame_of(form).is_some_and(there)) {
            return;
        }
        let holder = match form.local() {
            "graphicFrame" | "contentPart" => Some(form),
            "grpSp" => form.elements_mut().find(|c| c.is("grpSpPr")),
            _ => form.elements_mut().find(|c| c.is("spPr")),
        };
        let Some(x) = holder.and_then(|h| h.elements_mut().find(|c| c.is("xfrm"))) else { return };
        for c in x.elements_mut() {
            let (names, values) = match c.local() {
                "off" => (["x", "y"], off),
                "ext" => (["cx", "cy"], ext),
                _ => continue,
            };
            for (name, value) in names.into_iter().zip(values) {
                c.set_attr(name, &value.to_string());
            }
        }
    });
}

/// A kept smart graphic diagram (`Shape::diagram`) written as it was read, its parts renumbered for
/// this part and placed at the group's box. False when a part is missing: the group is written.
fn diagram(w: &mut W, x: &mut Exp, o: &mut Out, cx: &mut Ctx, s: &Shape, d: &kition_slide_model::KeptDiagram) -> bool {
    let Ok(mut doc) = crate::xml::parse(d.frame.as_bytes()) else { return false };
    let has = |x: &Exp, r: &kition_slide_model::KeptRel| x.p.media(kition_slide_model::style::rel_media(r)).is_some_and(|m| !m.data.is_empty());
    if doc.root.local() != "graphicFrame" || !d.parts.iter().all(|r| has(x, r)) || !d.drawing.as_ref().is_none_or(|r| has(x, r)) {
        return false;
    }
    // The drawing first: the data part names it by its id here.
    let drawing = match &d.drawing {
        Some(r) => match x.kept_rel(o, r) {
            Some(id) => {
                let Some(media) = x.p.media(kition_slide_model::style::rel_media(r)) else { return false };
                // The id the data part names it by as read, so the data part is written back byte
                // for byte (S6); another id when this slide's relationships have that one already.
                let read = d.drawing_ref.as_str();
                let free = !read.is_empty() && !o.rels.items.iter().any(|(found, ..)| found == read && *found != id);
                let stable = if free { read.to_string() } else { crate::stored::drawing_ref(&media.name) };
                if let Some((id, ..)) = o.rels.items.iter_mut().find(|(found, ..)| *found == id) {
                    *id = stable.clone();
                }
                Some(stable)
            }
            None => return false,
        },
        None => None,
    };
    drop_gone_links(x, &mut doc.root, 0);
    let mut done: HashMap<String, String> = HashMap::new();
    let ok = crate::read::map_rel_refs(&mut doc.root, &mut |id| {
        if let Some(n) = done.get(id).cloned().or_else(|| x.slide_rel(o, id)) {
            return Some(n);
        }
        let r = d.parts.iter().find(|r| r.id == id)?;
        let n = match &drawing {
            Some(new) if r.rel_type.ends_with("/diagramData") => x.kept_diagram_data(o, r, &d.drawing_ref, new)?,
            _ => x.kept_rel(o, r)?,
        };
        done.insert(id.to_string(), n.clone());
        Some(n)
    });
    if !ok {
        return false;
    }
    let mut root = doc.root;
    set_cnvpr_id(&mut root, cx.id_for(s));
    set_creation_id(&mut root, &s.identity);
    if let Some(xf) = &s.xfrm {
        place(&mut root, xf);
    }
    w.raw(&root.to_xml());
    true
}

/// A text box's kept equation fallback, written when the shape is as read and every part it names
/// is there; answers whether it was written.
fn fallback(w: &mut W, x: &mut Exp, o: &mut Out, id: u32, s: &Shape, kept: &kition_slide_model::KeptFallback) -> bool {
    if kept.fingerprint != kition_slide_model::fallback_fingerprint(s, &x.p.media) {
        return false;
    }
    let Ok(mut doc) = crate::xml::parse(kept.xml.as_bytes()) else { return false };
    if !doc.root.is("sp") || !relink(x, o, &mut doc.root, &kept.parts) {
        return false;
    }
    set_cnvpr_id(&mut doc.root, id);
    w.raw(&doc.root.to_xml());
    true
}

pub(crate) fn set_cnvpr_id(el: &mut crate::xml::El, id: u32) {
    fn rec(e: &mut crate::xml::El, id: u32, depth: usize) -> bool {
        if depth > 8 {
            return false;
        }
        if e.is("cNvPr") {
            e.set_attr("id", &id.to_string());
            return true;
        }
        e.elements_mut().any(|c| rec(c, id, depth + 1))
    }
    each_form(el, &mut |form| {
        rec(form, id, 0);
    });
}

pub(crate) fn set_creation_id(el: &mut crate::xml::El, identity: &str) {
    use crate::xml::{El, Node};
    fn visit(el: &mut El, identity: &str, depth: usize) -> bool {
        if depth > 8 {
            return false;
        }
        if !el.is("cNvPr") {
            return el.elements_mut().any(|child| visit(child, identity, depth + 1));
        }
        let Some(guid) = kition_slide_model::identity::guid(identity) else { return true };
        let uri = "{FF2B5EF4-FFF2-40B4-BE49-F238E27FC236}";
        let mut fragment = W::frag();
        fragment.open("a:ext", A::new().a("uri", uri));
        fragment.empty("a16:creationId", A::new().a("xmlns:a16", "http://schemas.microsoft.com/office/drawing/2014/main").a("id", guid));
        fragment.close("a:ext");
        if let Ok(extension) = crate::xml::parse(fragment.s.as_bytes()) {
            if el.child("extLst").is_none() {
                el.children.push(Node::El(El { name: "a:extLst".into(), ..Default::default() }));
            }
            if let Some(list) = el.elements_mut().find(|e| e.is("extLst")) {
                list.children.retain(|node| !matches!(node, Node::El(e) if e.is("ext") && e.attr("uri") == Some(uri)));
                list.children.push(Node::El(extension.root));
            }
        }
        true
    }
    each_form(el, &mut |form| {
        visit(form, identity, 0);
    });
}

/// The fixed group header every shape tree starts with.
pub fn tree_header(w: &mut W) {
    w.open0("p:nvGrpSpPr");
    w.empty("p:cNvPr", A::new().a("id", 1).a("name", ""));
    w.empty0("p:cNvGrpSpPr");
    w.empty0("p:nvPr");
    w.close("p:nvGrpSpPr");
    w.open0("p:grpSpPr");
    w.open0("a:xfrm");
    w.empty("a:off", A::new().a("x", 0).a("y", 0));
    w.empty("a:ext", A::new().a("cx", 0).a("cy", 0));
    w.empty("a:chOff", A::new().a("x", 0).a("y", 0));
    w.empty("a:chExt", A::new().a("cx", 0).a("cy", 0));
    w.close("a:xfrm");
    w.close("p:grpSpPr");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader asks to repair a `star5` whose guide list lacks `hf`/`vf`.
    #[test]
    fn preset_guides_are_complete() {
        let mut w = W::frag();
        geometry(&mut w, &kition_slide_model::preset_with("star5", &[20000.0]), (1.0, 1.0));
        assert_eq!(
            w.s,
            r#"<a:prstGeom prst="star5"><a:avLst><a:gd name="adj" fmla="val 20000"/><a:gd name="hf" fmla="val 105146"/><a:gd name="vf" fmla="val 110557"/></a:avLst></a:prstGeom>"#
        );
        let mut w = W::frag();
        geometry(&mut w, &kition_slide_model::preset_with("rightArrow", &[10000.0]), (1.0, 1.0));
        assert!(w.s.contains(r#"name="adj1" fmla="val 10000""#) && w.s.contains(r#"name="adj2" fmla="val 50000""#), "{}", w.s);
        let mut w = W::frag();
        geometry(&mut w, &Geom::preset("textBox"), (1.0, 1.0));
        assert_eq!(w.s, r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#);
    }
}
