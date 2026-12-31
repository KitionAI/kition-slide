//! Shape trees: `p:sp`, `p:pic`, `p:grpSp`, `p:cxnSp`, `p:graphicFrame` (tables, charts, smart graphics,
//! OLE and other objects).

mod ink;

use std::collections::{HashMap, HashSet};

use kition_slide_color::SchemeSlot;
use kition_slide_geom::Xfrm;
use kition_slide_model::style::{Color, Effects, Fill, PictureAdjust, PictureFill};
use kition_slide_model::table::{Cell, Row, Table};
use kition_slide_model::text::VerticalAlign;
use kition_slide_model::{Geom, MediaClip, PhType, Placeholder, Shape, ShapeId, ShapeKind, ShapeStyle};

use super::{Imp, Part, dml};
use crate::xml::El;

/// File shape ids at or above this are reassigned.
pub const MAX_KEPT_ID: u32 = 1 << 30;
const MAX_TREE_DEPTH: usize = 32;
/// Most columns, rows or cells in a row of a table.
const MAX_TABLE_SIDE: usize = 1000;
/// Most objects read from one slide; a presentation with more on one is refused.
const MAX_SHAPES: usize = 20_000;

/// Shape id bookkeeping for one part.
#[derive(Default)]
pub struct IdCtx {
    pub used: HashSet<u32>,
    /// File id → model id.
    pub map: HashMap<u32, ShapeId>,
    /// Always allocate new ids (shapes pulled in from other parts).
    pub fresh: bool,
    pub count: usize,
}

impl IdCtx {
    fn assign(&mut self, imp: &mut Imp, file_id: Option<u32>) -> ShapeId {
        if !self.fresh
            && let Some(i) = file_id
            && (2..MAX_KEPT_ID).contains(&i)
            && !self.used.contains(&i)
        {
            self.used.insert(i);
            self.map.insert(i, ShapeId(i));
            return ShapeId(i);
        }
        let n = imp.alloc();
        self.used.insert(n);
        if let Some(i) = file_id {
            self.map.entry(i).or_insert(ShapeId(n));
        }
        ShapeId(n)
    }
    pub fn lookup(&self, file_id: u32) -> Option<ShapeId> {
        self.map.get(&file_id).copied()
    }
}

/// Read the children of an `spTree` / `grpSp`.
pub fn sp_tree(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, tree: &El, depth: usize) -> Vec<Shape> {
    let mut out = vec![];
    if depth > MAX_TREE_DEPTH {
        // Groups with nothing in them lose nothing.
        if holds_objects(tree, depth) {
            imp.pkg.too_many(&format!("groups inside one another in {}", part.name), MAX_TREE_DEPTH);
        }
        return out;
    }
    for e in tree.elements() {
        if ctx.count >= MAX_SHAPES {
            imp.pkg.too_many(&format!("objects in {}", part.name), MAX_SHAPES);
            break;
        }
        let s = match e.local() {
            "sp" => Some(sp(imp, part, ctx, e)),
            "pic" => Some(pic(imp, part, ctx, e)),
            "grpSp" => Some(grp(imp, part, ctx, e, depth)),
            "cxnSp" => Some(cxn(imp, part, ctx, e)),
            "graphicFrame" => Some(frame(imp, part, ctx, e, depth)),
            "contentPart" => ink::read(imp, part, ctx, e).or_else(|| kept_object(imp, part, ctx, e)),
            "AlternateContent" => {
                let choice = e.children_named("Choice").find(|ch| super::supported_mc_choice(ch));
                // A choice is atomic: never partly import it and discard its fallback.
                let content = choice.and_then(super::single).filter(|first| first.is("contentPart"));
                let fallback = e.child("Fallback");
                if let Some(s) = content.and_then(|cp| ink::read(imp, part, ctx, cp)) {
                    Some(s)
                } else if let Some(s) = fallback.is_none_or(picture_only).then(|| kept_object(imp, part, ctx, e)).flatten() {
                    Some(s)
                } else {
                    if let Some(fallback) = fallback {
                        let mut fallback = fallback.clone();
                        super::resolve_mc(&mut fallback, 0);
                        out.extend(sp_tree(imp, part, ctx, &fallback, depth + 1));
                    }
                    None
                }
            }
            _ => None,
        };
        if let Some(s) = s {
            ctx.count += 1;
            out.push(s);
        }
    }
    if depth == 0 {
        remap_connectors(&mut out, ctx, 0);
    }
    out
}

/// Whether an object's `mc:Fallback` gives other readers one picture of it, or nothing. An object
/// they are given as shapes or text is read as those: a kept one is only shown as a picture.
fn picture_only(fallback: &El) -> bool {
    let mut forms = fallback.elements();
    forms.next().is_none_or(|first| first.is("pic")) && forms.next().is_none()
}

/// Whether a group holds an object, at any depth.
fn holds_objects(group: &El, depth: usize) -> bool {
    depth <= crate::xml::MAX_DEPTH
        && group.elements().any(|e| match e.local() {
            "grpSp" => holds_objects(e, depth + 1),
            other => !matches!(other, "nvGrpSpPr" | "grpSpPr" | "extLst"),
        })
}

fn remap_connectors(shapes: &mut [Shape], ctx: &IdCtx, depth: usize) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    for s in shapes.iter_mut() {
        match &mut s.kind {
            ShapeKind::Connector { start, end } => {
                for e in [start, end] {
                    *e = e.and_then(|c| ctx.lookup(c.shape.0).map(|m| kition_slide_model::Connection::new(m, c.site)));
                }
            }
            ShapeKind::Group { children, .. } => remap_connectors(children, ctx, depth + 1),
            _ => {}
        }
    }
}

/// Common non-visual properties (`p:nvSpPr`, `p:nvPicPr`…).
fn base(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, nv: Option<&El>) -> Shape {
    let c = nv.and_then(|n| n.child("cNvPr"));
    let mut s = Shape { id: ctx.assign(imp, c.and_then(|c| c.u32("id"))), ..Default::default() };
    if let Some(c) = c {
        s.identity = c.find("creationId").and_then(|e| e.attr("id")).and_then(kition_slide_model::identity::canonical).unwrap_or_default();
        s.name = c.attr("name").unwrap_or("").to_string();
        s.alt_text = c.attr("descr").unwrap_or("").to_string();
        s.title = c.attr("title").unwrap_or("").to_string();
        s.hidden = c.bool("hidden").unwrap_or(false);
        s.click = c.child("hlinkClick").and_then(|h| dml::hyperlink(imp, part, h));
        s.hover = c.child("hlinkHover").and_then(|h| dml::hyperlink(imp, part, h));
        s.decorative = c.find("decorative").and_then(|d| d.bool("val")).unwrap_or(false);
    }
    if let Some(nv) = nv {
        for e in nv.elements() {
            match e.local() {
                "cNvSpPr" => {
                    s.text_box = e.bool("txBox").unwrap_or(false);
                    s.locked = e.child("spLocks").is_some_and(|l| l.bool("noMove") == Some(true) && l.bool("noResize") == Some(true));
                }
                "cNvPicPr" | "cNvGrpSpPr" | "cNvCxnSpPr" | "cNvGraphicFramePr" | "cNvContentPartPr" => {
                    s.locked = e.elements().next().is_some_and(|l| l.bool("noMove") == Some(true) && l.bool("noResize") == Some(true));
                }
                "nvPr" => {
                    s.tags = super::tags(imp, part, e.child("custDataLst"));
                    if let Some(ph) = e.child("ph") {
                        s.ph = Some(Placeholder {
                            kind: ph.attr("type").map(PhType::from_xml).unwrap_or(PhType::Obj),
                            idx: ph.u32("idx").unwrap_or(0),
                            vertical: ph.attr("orient") == Some("vert"),
                            size: ph.attr("sz").filter(|z| matches!(*z, "full" | "half" | "quarter")).map(String::from),
                            has_custom_prompt: ph.bool("hasCustomPrompt").unwrap_or(false),
                        });
                    }
                }
                _ => {}
            }
        }
    }
    s
}

/// `a:prstGeom` → a preset with the adjust values the file gives, by guide name (`adj`,
/// `adj1`…, in the guide's own units).
fn preset_geom(pg: &El) -> Geom {
    let name = pg.attr("prst").unwrap_or("rect").to_string();
    let mut adjust = std::collections::BTreeMap::new();
    if let Some(av) = pg.child("avLst") {
        for gd in av.children_named("gd").take(16) {
            let n = gd.attr("name").unwrap_or("");
            if kition_office_core::model::guide_index(n).is_none_or(|i| i >= 16) {
                continue;
            }
            let Some(v) =
                gd.attr("fmla").and_then(|f| f.trim().strip_prefix("val")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
            else {
                continue;
            };
            adjust.insert(n.to_string(), v);
        }
    }
    Geom::Preset { preset: name, adjust }
}

/// `spPr` → transform, geometry, fill, line, effects.
fn sp_pr(imp: &mut Imp, part: &Part, s: &mut Shape, pr: &El) {
    if let Some(x) = pr.child("xfrm") {
        s.xfrm = Some(dml::xfrm(x).0);
    }
    if let Some(pg) = pr.child("prstGeom") {
        s.geom = preset_geom(pg);
    } else if let Some(cg) = pr.child("custGeom") {
        let (w, h) = s
            .xfrm
            .map(|x| (kition_slide_geom::pt_to_emu(x.width) as f64, kition_slide_geom::pt_to_emu(x.height) as f64))
            .unwrap_or((21600.0, 21600.0));
        let paths = kition_office_core::custgeom::read_cust_geom(cg, w, h);
        if !paths.is_empty() {
            let source = kition_office_core::custgeom::has_more_than_paths(cg).then(|| part.keep(cg));
            s.geom = Geom::Custom { paths, source };
        }
    }
    s.fill = dml::fill_of(imp, part, pr);
    if let Some(ln) = pr.child("ln") {
        s.line = Some(dml::line(imp, part, ln));
    }
    if let Some(fx) = pr.child("effectLst") {
        s.effects = Some(dml::effects(fx));
    }
    let raw: String = pr.elements().filter(|c| c.is("scene3d") || c.is("sp3d")).map(|c| part.keep(c)).collect();
    if !raw.is_empty() {
        let fx = s.effects.get_or_insert_with(Effects::default);
        fx.bevel = pr.path(&["sp3d", "bevelT"]).map(|b| b.attr("prst").unwrap_or("circle").to_string());
        fx.raw3d = Some(raw);
    }
}

fn style(st: &El) -> ShapeStyle {
    use kition_slide_model::style::{FontRef, StyleRef, font_collection};
    let r = |n: &str| {
        st.child(n)
            .map(|e| StyleRef { idx: e.u32("idx").unwrap_or(0).min(1003), color: dml::color(e).unwrap_or(Color::theme(SchemeSlot::Accent1)) })
            .unwrap_or(StyleRef { idx: 0, color: Color::theme(SchemeSlot::Accent1) })
    };
    let font = st.child("fontRef");
    ShapeStyle {
        line_ref: r("lnRef"),
        fill_ref: r("fillRef"),
        effect_ref: r("effectRef"),
        font_ref: FontRef { idx: font_collection(font.and_then(|f| f.attr("idx")).unwrap_or("minor")), color: font.and_then(dml::color) },
    }
}

fn sp(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, e: &El) -> Shape {
    let mut s = base(imp, part, ctx, e.child("nvSpPr"));
    if let Some(pr) = e.child("spPr") {
        sp_pr(imp, part, &mut s, pr);
    }
    if e.bool("useBgFill") == Some(true) {
        s.fill = Some(Fill::Background);
    }
    s.style = e.child("style").map(style);
    if let Some(t) = e.child("txBody") {
        let body = dml::text_body(imp, part, t);
        // A shrink result a file gives is a saved one, unless Kition's own extension said
        // otherwise (`autofit_ext`).
        let flag = t.child("bodyPr").and_then(crate::autofit_ext::saved);
        s.autofit_saved = flag.or(matches!(body.autofit, Some(kition_slide_model::text::Autofit::Shrink { .. })).then_some(true));
        s.text = Some(body);
    }
    // A shape's own text without `bodyPr/@anchor` is top-anchored (the schema
    // default); only placeholders inherit an anchor. Kition's default for shapes it
    // creates (middle) must not apply to them.
    if s.ph.is_none()
        && let Some(t) = s.text.as_mut()
    {
        t.vertical_align.get_or_insert(VerticalAlign::Top);
    }
    // What its file gives readers without equations (`resolve_mc` put it here), with the parts it
    // names; its fingerprint is taken once the slide is read (`settle_fallbacks`).
    if let Some(content) = e.child("Fallback").and_then(|fallback| fallback.child("sp"))
        && s.text.as_ref().is_some_and(crate::write::dml::has_math)
        && let Some((mut kept, parts)) = super::carry_rels(imp, part, content)
    {
        crate::write::shapes::set_cnvpr_id(&mut kept, 0);
        s.fallback = Some(Box::new(kition_slide_model::KeptFallback { xml: part.keep(&kept), parts, fingerprint: 0 }));
    }
    s
}

/// Each kept equation fallback's fingerprint, of its shape as read (see
/// [`kition_slide_model::fallback_fingerprint`]).
pub(crate) fn settle_fallbacks(shapes: &mut [Shape], media: &[kition_slide_model::MediaItem], depth: usize) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    for shape in shapes {
        if shape.fallback.is_some() {
            let fingerprint = kition_slide_model::fallback_fingerprint(shape, media);
            if let Some(fallback) = shape.fallback.as_mut() {
                fallback.fingerprint = fingerprint;
            }
        }
        if let Some(children) = shape.children_mut() {
            settle_fallbacks(children, media, depth + 1);
        }
    }
}

fn ms(v: Option<&str>) -> u32 {
    v.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(0.0, u32::MAX as f64) as u32).unwrap_or(0)
}

/// The part a clip's `blipFill` shows when it is the pixel the writer gives a clip without a picture
/// (`write::Exp::placeholder_rel`): the clip has none, and is drawn with its own sign.
fn no_poster(imp: &Imp, part: &Part, fill: &El) -> Option<String> {
    let shown = part.rels.get(fill.child("blip")?.attr("r:embed")?).filter(|rel| !rel.external)?;
    let pixel = imp.pkg.get(&shown.target)? == crate::png::transparent_1x1();
    pixel.then(|| imp.pkg.original_name(&shown.target).unwrap_or(&shown.target).to_string())
}

fn pic(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, e: &El) -> Shape {
    let mut s = base(imp, part, ctx, e.child("nvPicPr"));
    if let Some(pr) = e.child("spPr") {
        sp_pr(imp, part, &mut s, pr);
    }
    s.style = e.child("style").map(style);
    let nvpr = e.path(&["nvPicPr", "nvPr"]);
    let vf = nvpr.and_then(|n| n.child("videoFile"));
    let af = nvpr.and_then(|n| n.child("audioFile"));
    let extended = nvpr.and_then(|n| n.child("extLst"));
    let p14 = extended.and_then(|x| x.find("media"));
    let is_clip = vf.is_some() || af.is_some() || p14.is_some();
    let shown = e.child("blipFill");
    let pf = match shown.filter(|_| is_clip).and_then(|fill| no_poster(imp, part, fill)) {
        Some(pixel) => {
            imp.names.placeholder = Some(pixel);
            None
        }
        None => shown.and_then(|fill| dml::blip_fill(imp, part, fill)),
    };
    if is_clip {
        let media = p14.and_then(|m| dml::media_ref(imp, part, m)).or_else(|| vf.or(af).and_then(|f| dml::media_ref(imp, part, f)));
        if let Some(media) = media {
            let mut clip = MediaClip {
                media,
                video: vf.is_some() || af.is_none(),
                poster: pf.as_ref().map(kition_slide_model::style::picture_media),
                volume: 1.0,
                ..Default::default()
            };
            if let Some(m) = p14 {
                if let Some(t) = m.child("trim") {
                    clip.trim_start_ms = ms(t.attr("st"));
                    clip.trim_end_ms = ms(t.attr("end"));
                }
                if let Some(f) = m.child("fade") {
                    clip.fade_in_ms = ms(f.attr("in"));
                    clip.fade_out_ms = ms(f.attr("out"));
                }
                if let Some(l) = m.child("bmkLst") {
                    clip.bookmarks = l
                        .children_named("bmk")
                        .take(1000)
                        .map(|b| kition_slide_model::Bookmark { name: b.attr("name").unwrap_or("").to_string(), time_ms: ms(b.attr("time")) })
                        .collect();
                }
            }
            let bytes = imp.media.iter().find(|item| item.id == media).map_or(0, |item| item.data.len());
            if let Some(name) = crate::clip_ext::read(extended, &mut clip, bytes) {
                imp.name_media(media, (name, bytes));
            }
            s.click = s.click.filter(|click| *click != crate::write::shapes::plays_itself());
            s.kind = ShapeKind::Media(clip);
            return s;
        }
    }
    // A clip without its sound or film is the picture it shows.
    match pf.or_else(|| shown.and_then(|fill| dml::blip_fill(imp, part, fill))) {
        Some(fill) => s.kind = ShapeKind::Picture { fill },
        None => log::warn!("pptx: picture {} in {} has no readable image", s.name, part.name),
    }
    s
}

fn grp(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, e: &El, depth: usize) -> Shape {
    let mut s = base(imp, part, ctx, e.child("nvGrpSpPr"));
    let mut child = None;
    if let Some(pr) = e.child("grpSpPr") {
        if let Some(x) = pr.child("xfrm") {
            let (xf, ch) = dml::xfrm(x);
            s.xfrm = Some(xf);
            child = ch;
        }
        s.fill = dml::fill_of(imp, part, pr);
        if let Some(fx) = pr.child("effectLst") {
            s.effects = Some(dml::effects(fx));
        }
    }
    let children = sp_tree(imp, part, ctx, e, depth + 1);
    let child = child.or_else(|| s.xfrm.map(|x| Xfrm::new(x.x, x.y, x.width, x.height))).unwrap_or_default();
    s.kind = ShapeKind::Group { children, child };
    as_ink(s)
}

/// A group read back as the slide's ink layer when it is one the writer made: named `Ink`, its
/// children each an `Ink N` freeform of one open path, without fill, in the group's own space.
/// Each child becomes a stroke through its path's points (in slide points; pressure 0.5, which
/// the file does not keep), with its outline's colour and width; a half-transparent outline is a
/// highlighter's, and a pencil's says so in its name.
fn as_ink(s: Shape) -> Shape {
    let ShapeKind::Group { children, child } = &s.kind else { return s };
    let same_space = s.xfrm.is_some_and(|x| {
        (x.x - child.x).abs() < 0.01 && (x.y - child.y).abs() < 0.01 && (x.width - child.width).abs() < 0.01 && (x.height - child.height).abs() < 0.01
    });
    if s.name != "Ink" || children.is_empty() || !same_space {
        return s;
    }
    let mut strokes = Vec::with_capacity(children.len());
    for c in children {
        let (Some(xf), Geom::Custom { paths, .. }) = (c.xfrm, &c.geom) else { return s };
        let [p] = paths.as_slice() else { return s };
        if !c.name.starts_with("Ink ") || !matches!(c.fill, Some(Fill::None)) || p.d.contains('Z') || p.d.contains('z') {
            return s;
        }
        let (sx, sy) = (if p.width > 0.0 { xf.width / p.width } else { 1.0 }, if p.height > 0.0 { xf.height / p.height } else { 1.0 });
        let nums: Vec<f64> = p.d.split(|ch: char| ch.is_whitespace() || ch == ',').filter_map(|t| t.parse::<f64>().ok()).collect();
        let points: Vec<[f64; 3]> = nums.as_chunks::<2>().0.iter().map(|[px, py]| [xf.x + px * sx, xf.y + py * sy, 0.5]).collect();
        let Some(line) = &c.line else { return s };
        let (color, alpha) = match &line.fill {
            Some(Fill::Solid(color)) => (
                match &color.base {
                    kition_slide_model::style::ColorBase::Rgb(rgb) => kition_slide_color::Rgba::from(*rgb),
                    _ => kition_slide_color::Rgba::BLACK,
                },
                color.opacity(),
            ),
            _ => (kition_slide_color::Rgba::BLACK, 1.0),
        };
        let tool = if alpha <= 0.6 {
            kition_slide_model::InkTool::Highlighter
        } else if c.name.ends_with(crate::write::shapes::PENCIL) {
            kition_slide_model::InkTool::Pencil
        } else {
            kition_slide_model::InkTool::Pen
        };
        strokes.push(kition_slide_model::ink_stroke(tool, color, line.width.unwrap_or(1.0), points));
    }
    Shape { kind: ShapeKind::Ink { strokes }, ..s }
}

fn cxn(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, e: &El) -> Shape {
    let nv = e.child("nvCxnSpPr");
    let mut s = base(imp, part, ctx, nv);
    if let Some(pr) = e.child("spPr") {
        sp_pr(imp, part, &mut s, pr);
    }
    s.style = e.child("style").map(style);
    let c = nv.and_then(|n| n.child("cNvCxnSpPr"));
    let end = |n: &str| {
        c.and_then(|c| c.child(n)).and_then(|x| Some(kition_slide_model::Connection::new(ShapeId(x.u32("id")?), x.u32("idx").unwrap_or(0))))
    };
    s.kind = ShapeKind::Connector { start: end("stCxn"), end: end("endCxn") };
    s
}

/// A chart part, carrying the parts its relationships name: its style and colour style parts, and
/// its embedded workbook while the kept part names it.
fn chart_part(imp: &mut Imp, name: &str) -> Option<kition_slide_model::Chart> {
    let pkg = imp.pkg;
    let bytes = pkg.get(name)?;
    let rels = pkg.rels(name);
    // Workbooks, images and styles stand alone. A drawing can have pictures of its own.
    let alone = |r: &crate::opc::Rel| !r.external && pkg.rels(&r.target).items.is_empty() && pkg.get(&r.target).is_some();
    let mut kept: Vec<kition_slide_model::KeptRel> = vec![];
    let mut ids = HashMap::<String, String>::new();
    let mut carry = |id: &str| {
        if let Some(n) = ids.get(id) {
            return Some(n.clone());
        }
        let r = rels.get(id)?;
        let (media, children) = if r.kind == "chartUserShapes" && !r.external {
            super::kept_part(imp, &r.target)?
        } else if matches!(r.kind.as_str(), "package" | "image") && alone(r) {
            (imp.media_for(&r.target)?, vec![])
        } else {
            return None;
        };
        let n = format!("rId{}", kept.len() + 1);
        ids.insert(id.to_owned(), n.clone());
        kept.push(kition_slide_model::KeptRel { id: n.clone(), rel_type: r.ty.clone(), media: media.key(), rels: children });
        Some(n)
    };
    let mut chart = super::read_chart_part(bytes, &mut carry, || pkg.damaged(&format!("the drawing on chart {name} cannot be read")))?;
    for r in rels.items.iter().filter(|r| r.ty.ends_with("/chartStyle") || r.ty.ends_with("/chartColorStyle")) {
        if kept.iter().any(|k| k.rel_type == r.ty) || !alone(r) {
            continue;
        }
        if let Some(media) = imp.media_for(&r.target) {
            kept.push(kition_slide_model::KeptRel { id: format!("rId{}", kept.len() + 1), rel_type: r.ty.clone(), media: media.key(), rels: vec![] });
        }
    }
    chart.kept.rels = kept;
    // The colours a theme override gives the chart (drawn with them; not written back).
    let theme_override = rels.items.iter().find(|r| !r.external && r.ty.ends_with("/themeOverride"));
    chart.color_scheme = theme_override.and_then(|r| pkg.get(&r.target)).and_then(super::theme_override_scheme);
    super::picture_fills(imp, name, bytes, &mut chart);
    Some(chart)
}

fn frame(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, e: &El, depth: usize) -> Shape {
    let mut s = base(imp, part, ctx, e.child("nvGraphicFramePr"));
    if let Some(x) = e.child("xfrm") {
        s.xfrm = Some(dml::xfrm(x).0);
    }
    let gd = e.path(&["graphic", "graphicData"]);
    let uri = gd.and_then(|g| g.attr("uri")).unwrap_or("");
    if let Some(gd) = gd {
        if let Some(tbl) = gd.child("tbl") {
            s.kind = ShapeKind::Table(table(imp, part, tbl));
            // Its shadow, glow and reflection are among the table's own properties.
            s.effects = tbl.child("tblPr").and_then(|pr| pr.child("effectLst")).map(dml::effects);
            return s;
        }
        if let Some(c) = gd.child("chart")
            && let Some(rel) = part.rels.get(c.attr("r:id").unwrap_or(""))
            && let Some(chart) = chart_part(imp, &rel.target)
        {
            // Of two objects with one number the first keeps it.
            imp.names.charts.entry((crate::opc::norm(&part.name), s.id)).or_insert_with(|| rel.target.clone());
            s.kind = ShapeKind::Chart(Box::new(chart));
            return s;
        }
        if uri.ends_with("/diagram")
            && let Some(g) = smart_graphic(imp, part, e, gd, &s, depth)
        {
            return g;
        }
    }
    // Something we don't model: keep its XML, with the parts its relationships name (an OLE
    // object's embedding and picture), and show a preview picture when it has one.
    let shown = preview(imp, part, e);
    let (mut preview, preview_adjust) = show_as(&mut s, shown);
    // Taken first, as the picture of a newer file's object is.
    let drawn = if preview.is_none() { vml_picture(imp, part, gd) } else { None };
    let (el, mut rels) = super::carry_rels(imp, part, e).unwrap_or_else(|| (e.clone(), vec![]));
    let mut xml = part.keep(&el);
    if let Some(media) = drawn {
        preview = Some(media);
        let id = format!("rId{}", rels.len() + 1);
        if !rels.is_empty()
            && let Some(el) = with_picture(&el, &id)
        {
            xml = part.keep(&el);
            rels.push(kition_slide_model::KeptRel { id, rel_type: IMAGE_REL.into(), media: media.key(), rels: vec![] });
        }
    }
    s.kind = ShapeKind::Opaque { xml, preview, preview_adjust, label: label(gd), rels };
    s
}

/// The first picture `e` shows, with its crop, place and corrections.
fn preview(imp: &mut Imp, part: &Part, e: &El) -> Option<PictureFill> {
    fn holders<'a>(e: &'a El, depth: usize, out: &mut Vec<&'a El>) {
        if depth > crate::xml::MAX_DEPTH {
            return;
        }
        if e.child("blip").is_some() {
            out.push(e);
        }
        for child in e.elements() {
            holders(child, depth + 1, out);
        }
    }
    let mut pictures = vec![];
    holders(e, 0, &mut pictures);
    pictures.into_iter().find_map(|fill| Some(dml::blip_fill_with_media(fill, dml::media_ref(imp, part, fill.child("blip")?)?)))
}

/// Has the kept object `s` shown as `picture`: answers its preview and that picture's corrections,
/// and gives `s` the whole fill when the picture is cropped, placed or faded besides.
fn show_as(s: &mut Shape, picture: Option<PictureFill>) -> (Option<kition_slide_model::MediaId>, Option<PictureAdjust>) {
    s.fill = None;
    let Some(picture) = picture else { return (None, None) };
    let media = kition_slide_model::style::picture_media(&picture);
    let adjust = PictureAdjust { opacity: 1.0, ..picture.adjust.clone() };
    let whole = PictureFill { adjust: adjust.clone(), ..kition_slide_model::style::picture_fill(media) };
    if picture != whole {
        s.fill = Some(Fill::Picture(Box::new(picture)));
    }
    (Some(media), (!adjust.is_identity()).then_some(adjust))
}

/// What to call an object this build does not model, from its `a:graphicData`.
fn label(gd: Option<&El>) -> String {
    let uri = gd.and_then(|g| g.attr("uri")).unwrap_or("");
    if let Some(o) = gd.and_then(|g| g.find("oleObj")) {
        o.attr("progId").or(o.attr("name")).unwrap_or("Object").to_string()
    } else if uri.ends_with("/diagram") {
        "Smart graphic".to_string()
    } else if uri.contains("chart") {
        "Chart".to_string()
    } else {
        uri.rsplit('/').next().unwrap_or("Object").to_string()
    }
}

/// An object in a form this build does not model, whole: an `mc:AlternateContent` of which it
/// understands no choice (a funnel chart, a 3D model, a zoom, ink of an unusual pen), with the
/// parts all its forms name, shown as the picture its file gives other readers. `None` when there
/// is nothing to keep, or it names what the file does not hold; the fallback is then read.
fn kept_object(imp: &mut Imp, part: &Part, ctx: &mut IdCtx, e: &El) -> Option<Shape> {
    // The shapes of another part (a diagram's drawing) are written as a slide's own, so they
    // cannot be kept in that part's form.
    if ctx.fresh {
        return None;
    }
    let (form, fallback) = crate::write::shapes::read_forms(e);
    let form = form?;
    let (el, rels) = match super::carry_rels(imp, part, e) {
        Some(carried) => carried,
        None => {
            super::refuse_lost(imp, part, e);
            return None;
        }
    };
    let nv = |e: &El| e.elements().find(|c| c.local().starts_with("nv")).cloned();
    let mut s = base(imp, part, ctx, nv(form).as_ref());
    s.xfrm = crate::write::shapes::frame_of(form).or_else(|| fallback.and_then(crate::write::shapes::frame_of)).map(|x| dml::xfrm(x).0);
    let mut ids = vec![];
    e.find_all("cNvPr", &mut ids);
    for id in ids.iter().filter_map(|c| c.u32("id")) {
        // What names the object by its fallback's id names it.
        ctx.map.entry(id).or_insert(s.id);
    }
    if let Some(nv) = fallback.and_then(nv) {
        // A zoom opens its slide by its fallback's link.
        let link = |name: &str| nv.child("cNvPr").and_then(|c| c.child(name)).cloned();
        s.click = s.click.or_else(|| link("hlinkClick").and_then(|h| dml::hyperlink(imp, part, &h)));
        s.hover = s.hover.or_else(|| link("hlinkHover").and_then(|h| dml::hyperlink(imp, part, &h)));
    }
    if let Some(picture) = fallback.filter(|f| f.is("pic")) {
        // Shown as that picture is: in its outline, with its line and effects.
        let place = s.xfrm;
        if let Some(pr) = picture.child("spPr") {
            sp_pr(imp, part, &mut s, pr);
        }
        s.xfrm = place;
        s.style = picture.child("style").map(style);
    }
    let shown = fallback.and_then(|f| preview(imp, part, f)).or_else(|| preview(imp, part, form));
    let (preview, preview_adjust) = show_as(&mut s, shown);
    let label = if form.is("contentPart") { "Ink".to_string() } else { label(form.path(&["graphic", "graphicData"])) };
    s.kind = ShapeKind::Opaque { xml: part.keep(&el), preview, preview_adjust, label, rels };
    Some(s)
}

const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// The picture of an embedded object in an older file. It is only in the part's VML drawing, in the
/// shape the object names by `spid`; a newer file has it in the object itself.
fn vml_picture(imp: &mut Imp, part: &Part, gd: Option<&El>) -> Option<kition_slide_model::MediaId> {
    let spid = gd?.find("oleObj")?.attr("spid")?;
    let mut drawings = part.rels.items.iter().filter(|r| !r.external && r.kind == "vmlDrawing");
    let picture = drawings.find_map(|r| {
        let doc = imp.pkg.xml(&r.target)?;
        let mut shapes = vec![];
        doc.root.find_all("shape", &mut shapes);
        let shape = shapes.into_iter().find(|s| s.attr("id") == Some(spid) || s.attr("o:spid") == Some(spid))?;
        let image = shape.find("imagedata")?.attr("o:relid")?.to_string();
        imp.pkg.rels(&r.target).get(&image).filter(|r| !r.external).map(|r| r.target.clone())
    })?;
    imp.media_for(&picture)
}

/// Object frame `e` with its picture, relationship `id`, in the object, where a newer file has it
/// (ISO/IEC 29500-1, `p:oleObj`): the VML drawing its `spid` named is not written back.
fn with_picture(e: &El, id: &str) -> Option<El> {
    let mut el = e.clone();
    let mut place = el.child("xfrm")?.clone();
    place.name = "a:xfrm".into();
    let picture = format!(
        r#"<p:pic xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:nvPicPr><p:cNvPr id="0" name=""/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{id}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
        place.to_xml()
    );
    let picture = crate::xml::parse(picture.as_bytes()).ok()?.root;
    let mut object = &mut el;
    for name in ["graphic", "graphicData", "oleObj"] {
        object = object.elements_mut().find(|e| e.is(name))?;
    }
    object.attrs.retain(|(name, _)| name != "spid");
    object.children.push(crate::xml::Node::El(picture));
    Some(el)
}

/// A smart graphic (`dgm`): read the pre-drawn shapes of its drawing part as a group.
fn smart_graphic(imp: &mut Imp, part: &Part, e: &El, gd: &El, frame: &Shape, depth: usize) -> Option<Shape> {
    let rel_ids = gd.child("relIds")?;
    let dm = part.rels.get(rel_ids.attr("r:dm").unwrap_or(""))?;
    let data = imp.pkg.xml_of_kept(&dm.target)?;
    let drawing_ref = data.root.find("dataModelExt").and_then(|x| x.attr("relId")).map(String::from)?;
    let drawing_rel = part.rels.get(&drawing_ref).map(|r| r.target.clone())?;
    let mut d = imp.pkg.xml_of_kept(&drawing_rel)?;
    super::resolve_mc(&mut d.root, 0);
    let dpart = Part::new(imp.pkg, &drawing_rel, &d);
    let tree = d.root.child("spTree")?;
    let mut sub = IdCtx { fresh: true, ..Default::default() };
    let mut children = sp_tree(imp, &dpart, &mut sub, tree, depth + 1);
    if children.is_empty() {
        return None;
    }
    // Empty placeholder nodes show their prompt from the data model, by the shapes' `modelId`.
    let prompts = kition_office_core::smartart::prompts(&data.root);
    if !prompts.is_empty() {
        node_prompts(tree, &mut children, &prompts, 0);
    }
    let mut g = frame.clone();
    let x = frame.xfrm.unwrap_or_default();
    // The diagram itself travels with the group, written back while its shapes are as read.
    g.diagram = kept_diagram(imp, part, e, &drawing_ref, &children);
    g.kind = ShapeKind::Group { children, child: Xfrm::new(0.0, 0.0, x.width, x.height) };
    Some(g)
}

/// Give the shapes read from drawing tree `tree` (in its element order, groups within) the
/// prompts of the data model's placeholder nodes they show (see [`kition_slide_model::Shape::prompts`]).
fn node_prompts(tree: &El, shapes: &mut [Shape], prompts: &std::collections::HashMap<&str, Vec<Option<&str>>>, depth: usize) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    let read: Vec<&El> = tree.elements().filter(|e| matches!(e.local(), "sp" | "pic" | "grpSp" | "cxnSp" | "graphicFrame")).collect();
    // Shapes and their elements pair up only when every element was read.
    if read.len() != shapes.len() {
        return;
    }
    for (e, shape) in read.into_iter().zip(shapes.iter_mut()) {
        if let ShapeKind::Group { children, .. } = &mut shape.kind {
            node_prompts(e, children.as_mut_slice(), prompts, depth + 1);
        } else if let Some(slots) = e.attr("modelId").and_then(|id| prompts.get(id)) {
            shape.prompts = slots.iter().map(|p| p.map(|p| p.trim().to_string()).filter(|p| !p.is_empty())).collect();
        }
    }
}

/// The smart graphic frame `e` kept with its parts (see [`kition_slide_model::KeptDiagram`]).
fn kept_diagram(imp: &mut Imp, part: &Part, e: &El, drawing_ref: &str, children: &[Shape]) -> Option<Box<kition_slide_model::KeptDiagram>> {
    let (el, parts) = super::carry_rels(imp, part, e)?;
    let r = part.rels.get(drawing_ref)?;
    if r.external {
        return None;
    }
    let target = r.target.clone();
    let (media, rels) = super::kept_part(imp, &target)?;
    Some(Box::new(kition_slide_model::KeptDiagram {
        frame: part.keep(&el),
        parts,
        drawing: Some(kition_slide_model::KeptRel { id: String::new(), rel_type: r.ty.clone(), media: media.key(), rels }),
        drawing_ref: drawing_ref.to_string(),
        fingerprint: kition_slide_model::shapes_fingerprint(children, &imp.media),
    }))
}

fn table(imp: &mut Imp, part: &Part, tbl: &El) -> Table {
    let mut t = Table { style: "none".into(), header_row: false, band_row: false, ..Default::default() };
    if let Some(pr) = tbl.child("tblPr") {
        t.header_row = pr.bool("firstRow").unwrap_or(false);
        t.first_col = pr.bool("firstCol").unwrap_or(false);
        t.total_row = pr.bool("lastRow").unwrap_or(false);
        t.last_col = pr.bool("lastCol").unwrap_or(false);
        t.band_row = pr.bool("bandRow").unwrap_or(false);
        t.band_col = pr.bool("bandCol").unwrap_or(false);
        if let Some(id) = pr.child("tableStyleId").map(|e| e.text()) {
            t.style = crate::tables::style_from_guid(id.trim());
        }
    }
    // Of columns, rows and cells in a row.
    let limited = |what: &str, count: usize| {
        if count > MAX_TABLE_SIDE {
            imp.pkg.too_many(&format!("{what} of a table in {}", part.name), MAX_TABLE_SIDE);
        }
    };
    limited("columns", tbl.child("tblGrid").map_or(0, |g| g.children_named("gridCol").count()));
    limited("rows", tbl.children_named("tr").count());
    limited("cells in a row", tbl.children_named("tr").map(|tr| tr.children_named("tc").count()).max().unwrap_or(0));
    t.cols = tbl
        .child("tblGrid")
        .map(|g| g.children_named("gridCol").take(MAX_TABLE_SIDE).map(|c| dml::pt(c, "w").unwrap_or(72.0).clamp(0.0, 20_000.0)).collect())
        .unwrap_or_default();
    for tr in tbl.children_named("tr").take(MAX_TABLE_SIDE) {
        let mut row = Row { identity: String::new(), height: dml::pt(tr, "h").unwrap_or(0.0).clamp(0.0, 20_000.0), cells: vec![] };
        for tc in tr.children_named("tc").take(MAX_TABLE_SIDE) {
            row.cells.push(cell(imp, part, tc));
        }
        t.rows.push(row);
    }
    if t.cols.is_empty() {
        let n = t.rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
        t.cols = vec![72.0; n];
    }
    t.normalize();
    crate::member_ids::read(tbl, &mut t);
    t
}

fn cell(imp: &mut Imp, part: &Part, tc: &El) -> Cell {
    let mut c = Cell {
        grid_span: tc.u32("gridSpan").unwrap_or(1).clamp(1, 1000),
        row_span: tc.u32("rowSpan").unwrap_or(1).clamp(1, 1000),
        h_merge: tc.bool("hMerge").unwrap_or(false),
        v_merge: tc.bool("vMerge").unwrap_or(false),
        ..Default::default()
    };
    if let Some(tx) = tc.child("txBody") {
        c.text = dml::text_body(imp, part, tx);
    }
    if let Some(pr) = tc.child("tcPr") {
        if ["marL", "marR", "marT", "marB"].iter().any(|n| pr.has_attr(n)) {
            c.margins = Some([
                dml::pt(pr, "marL").unwrap_or(7.2),
                dml::pt(pr, "marR").unwrap_or(7.2),
                dml::pt(pr, "marT").unwrap_or(3.6),
                dml::pt(pr, "marB").unwrap_or(3.6),
            ]);
        }
        c.vertical_align = pr.attr("anchor").and_then(dml::anchor);
        c.vertical = pr.attr("vert").and_then(dml::direction);
        for (i, n) in ["lnL", "lnR", "lnT", "lnB"].iter().enumerate() {
            if let Some(ln) = pr.child(n)
                && let Some(b) = c.borders.get_mut(i)
            {
                *b = Some(dml::line(imp, part, ln));
            }
        }
        c.diagonal_down = pr.child("lnTlToBr").map(|l| dml::line(imp, part, l));
        c.diagonal_up = pr.child("lnBlToTr").map(|l| dml::line(imp, part, l));
        c.fill = dml::fill_of(imp, part, pr);
    }
    c
}
