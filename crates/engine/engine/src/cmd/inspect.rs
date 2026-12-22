//! Inspection for agents: the slide file, slides and shapes as JSON (verify work without screenshots).

use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::{Shape, ShapeKind, SlideFile};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "file.inspect", "Inspect slide", [], None, "{} → slides with ids, titles, layouts, shape counts; sections; selection; size; properties; theme", has_doc, document),
        cmd!(query "slide.inspect", "Inspect Slide", [], None, "{index?, select?: bool (false: a person's read leaves the current slide; an agent's read always does)} → the slide's shapes with ids, kinds, boxes, text, fills, animations, transition, notes", has_doc, slide),
        cmd!(query "shape.inspect", "Inspect Shape", [], None, "{id} → {shape}: the shape as stored, with `frame` where it is drawn (`frameInherited`: a placeholder taking it from its layout)", has_doc, shape),
        cmd!(query "command.list", "List Commands", [], None, "{filter?: substring} → [{id, label, params, enabled}]", always, commands),
    ]
}

fn document(s: &mut Session, _p: &Value) -> Result<Value> {
    let st = s.doc()?;
    let d = &st.doc;
    let slides: Vec<Value> = d
        .slides
        .iter()
        .map(|sl| {
            let layout = super::slide::layout_ref(d, sl.layout);
            json!({"id": slide_tool_id(sl.id), "title": sl.title(), "layout": layout, "shapes": sl.shapes.len(), "hidden": sl.hidden, "transition": sl.transition.as_ref().map(|t| t.kind.clone()), "animations": sl.animations.len(), "notes": sl.notes_text()})
        })
        .collect();
    let m = d.masters.first();
    Ok(json!({
        "title": st.title(),
        "path": st.path,
        "dirty": st.is_dirty(),
        "slideSize": {"width": d.slide_size.width, "height": d.slide_size.height},
        // The document properties as the file stores them (`KitCommon` CM-P2).
        "properties": serde_json::to_value(&d.props).unwrap_or_default(),
        "slides": slides,
        "sections": d.sections.iter().map(|x| json!({"id": super::slide::section_ref(x), "name": x.name, "slides": x.slides.iter().map(|id| slide_tool_id(*id)).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "theme": m.map(|m| m.theme.name.clone()),
        "fonts": m.map(|m| json!({"major": m.theme.fonts.major.latin, "minor": m.theme.fonts.minor.latin})),
        "layouts": m.map(|m| m.layouts.iter().map(|l| json!({"id": super::slide::layout_ref(d, l.id), "name": l.name, "kind": l.kind})).collect::<Vec<_>>()),
        "selection": serde_json::to_value(&st.selection).unwrap_or_default(),
        "media": d.media.iter().map(|x| json!({"id": x.id, "name": x.name, "contentType": x.content_type, "bytes": x.data.len()})).collect::<Vec<_>>(),
        "undo": st.history.undo.last().map(|e| e.label.clone()),
        "redo": st.history.redo.last().map(|e| e.label.clone()),
    }))
}

pub fn shape_summary(ctx: Option<&Ctx>, sh: &Shape, depth: usize) -> Value {
    let x = ctx.map(|c| resolve::xfrm(c, sh)).or(sh.xfrm).unwrap_or_default();
    summary_at(sh, x, depth)
}

/// [`shape_summary`] with the shape's box `x` on the slide: a group's children are listed with
/// their boxes on the slide (mapped through the group's child space), so they follow the group
/// when it is moved or resized.
fn summary_at(sh: &Shape, x: kition_slide_geom::Xfrm, depth: usize) -> Value {
    // The fill as stored, in the form `shape.fill` takes back (a theme colour stays a theme colour);
    // a shape that takes its fill from its style or its layout has none of its own.
    let fill = sh.fill.as_ref().and_then(super::shape::fill_read);
    let mut v = json!({
        "id": sh.id,
        // A placeholder is a shape (or text box) with a `placeholder` role, as drawing.describe reads it.
        "kind": match sh.kind_name() { "placeholder" if sh.text_box => "textBox", "placeholder" => "shape", kind => kind },
        "frame": frame_json(&x),
    });
    if let Some(o) = v.as_object_mut() {
        // The name a person gave the shape; a shape without one has none (no display label).
        if !sh.name.is_empty() {
            o.insert("name".into(), json!(sh.name));
        }
        if let Some(p) = &sh.ph {
            // The placeholder's role as stored (`centerTitle`, `slideNumber`).
            o.insert("placeholder".into(), serde_json::to_value(p.kind).unwrap_or_default());
        }
        if let Some(n) = sh.geom.preset_name()
            && matches!(sh.kind, ShapeKind::Shape | ShapeKind::Connector { .. })
        {
            o.insert("geometry".into(), json!({"preset": n}));
        }
        if let Some(t) = &sh.text
            && !t.is_empty()
        {
            o.insert("text".into(), json!(t.text()));
        }
        if let Some(f) = fill {
            o.insert("fill".into(), f);
        }
        if sh.hidden {
            o.insert("hidden".into(), json!(true));
        }
        if !sh.alt_text.is_empty() {
            o.insert("altText".into(), json!(sh.alt_text));
        }
        match &sh.kind {
            ShapeKind::Table(t) => {
                o.insert("table".into(), json!({"rows": t.n_rows(), "columns": t.n_cols(), "style": t.style, "widths": t.cols.iter().map(|w| shortest(*w, kition_slide_geom::stored::extent)).collect::<Vec<_>>(), "heights": t.rows.iter().map(|r| shortest(r.height, kition_slide_geom::stored::extent)).collect::<Vec<_>>(), "cells": t.rows.iter().map(|r| r.cells.iter().map(|c| c.text.text()).collect::<Vec<_>>()).collect::<Vec<_>>()}));
            }
            ShapeKind::Chart(c) => {
                use kition_slide_model::chart::{ChartExt, SeriesExt};
                let series: Vec<Value> = c.series.iter().map(|s| json!({"name": s.title(), "values": s.vals()})).collect();
                o.insert("chart".into(), json!({"kind": c.plot().word(), "title": c.title, "categories": c.categories, "series": series}));
            }
            ShapeKind::Group { children, child } if depth < 8 => {
                let list = children
                    .iter()
                    .map(|c| summary_at(c, super::arrange::child_to_parent(&x, child, &c.xfrm.unwrap_or_default()), depth + 1))
                    .collect();
                o.insert("children".into(), Value::Array(list));
            }
            ShapeKind::Media(m) => {
                o.insert("media".into(), json!({"id": m.media, "video": m.video, "autoplay": m.autoplay, "loop": m.loop_play}));
            }
            _ => {}
        }
    }
    v
}

/// The most characters (of JSON) [`deck_outline`] lists objects in: about 6,000 tokens.
pub const OUTLINE_LIMIT: usize = 24_000;

/// What is on each slide, for a reader of the whole deck (KHP A52): `{shapes}`, its objects in
/// drawing order, each with its `id`, `kind`, `name`, `placeholder` role and text (a table's `cells`,
/// a chart's `title`), a group's under `children`. Once the lists reach [`OUTLINE_LIMIT`], the slides
/// that follow, and a slide too long to fit, answer `{shapeCount}` alone.
pub fn deck_outline(doc: &SlideFile) -> Vec<Value> {
    let mut left = OUTLINE_LIMIT;
    let mut full = false;
    doc.slides
        .iter()
        .map(|slide| {
            if !full {
                let shapes = json!({ "shapes": slide.shapes.iter().map(|shape| outlined(shape, 0)).collect::<Vec<_>>() });
                let length = shapes.to_string().len();
                if length <= left {
                    left -= length;
                    return shapes;
                }
                // The deck is read from its start: no slide after the first left out is listed.
                full = true;
            }
            let mut count = 0usize;
            kition_slide_model::walk(&slide.shapes, &mut |_, _| count += 1);
            json!({ "shapeCount": count })
        })
        .collect()
}

fn outlined(shape: &Shape, depth: usize) -> Value {
    let kind = match shape.kind_name() {
        "placeholder" if shape.text_box => "textBox",
        "placeholder" => "shape",
        kind => kind,
    };
    let mut v = json!({ "id": shape_tool_id(shape), "kind": kind });
    if !shape.name.is_empty() {
        v["name"] = json!(shape.name);
    }
    if let Some(placeholder) = &shape.ph {
        v["placeholder"] = serde_json::to_value(placeholder.kind).unwrap_or_default();
    }
    if let Some(text) = shape.text.as_ref().filter(|text| !text.is_empty()) {
        v["text"] = json!(text.text());
    }
    if shape.hidden {
        v["hidden"] = json!(true);
    }
    match &shape.kind {
        ShapeKind::Table(table) => {
            v["cells"] = table.rows.iter().map(|row| row.cells.iter().map(|cell| cell.text.text()).collect::<Vec<_>>()).collect();
        }
        ShapeKind::Chart(chart) => v["title"] = json!(chart.title),
        ShapeKind::Group { children, .. } if depth < 8 => v["children"] = children.iter().map(|child| outlined(child, depth + 1)).collect(),
        _ => {}
    }
    v
}

fn add_refs(st: &crate::DocState, v: &mut Value) {
    if let Some(id) = v.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()) {
        let r = super::drawing::object_id(st, kition_slide_model::ShapeId(id));
        if r != id.to_string() {
            v["ref"] = json!(r);
        }
    }
    if let Some(children) = v.get_mut("children").and_then(Value::as_array_mut) {
        for c in children {
            add_refs(st, c);
        }
    }
}

/// A stored value as read: the shortest decimal (up to six places) that the file's grid
/// (`stored`: lengths in EMU, angles in 60,000ths of a degree) stores as this same value, so a value
/// written reads back as written (40.125 is stored as 509,588 EMU and reads 40.125, not 40.125039)
/// and the value read, written back, stores the same value.
fn shortest(v: f64, stored: fn(f64) -> f64) -> f64 {
    let held = stored(v);
    (0..=6)
        .map(|places| {
            let scale = 10f64.powi(places);
            (v * scale).round() / scale
        })
        .find(|d| stored(*d) == held)
        .unwrap_or(v)
}

/// A frame as the agent reads and writes it (`drawing.insert`'s and `shape.insert`'s `frame`):
/// `{x, y, width, height}` in points, with `rotation` (degrees clockwise), `flipH` and `flipV`
/// when they are set; each the shortest decimal the file stores as the shape's value.
pub(crate) fn frame_json(x: &kition_slide_geom::Xfrm) -> Value {
    use kition_slide_geom::stored::{angle, extent, length};
    let mut v =
        json!({"x": shortest(x.x, length), "y": shortest(x.y, length), "width": shortest(x.width, extent), "height": shortest(x.height, extent)});
    if let Some(o) = v.as_object_mut() {
        if x.rotation != 0.0 {
            o.insert("rotation".into(), json!(shortest(x.rotation, angle)));
        }
        if x.flip_h {
            o.insert("flipH".into(), json!(true));
        }
        if x.flip_v {
            o.insert("flipV".into(), json!(true));
        }
    }
    v
}

fn slide(s: &mut Session, p: &Value) -> Result<Value> {
    // A person looking at a slide makes it the slide being edited (`select: false` reads only, as
    // the editor reads for its own display). An agent's read never moves the editor: it names
    // the slide its later calls act on itself (`onSlide`, a run's `target` or `at.part`).
    let select = p.get("select").and_then(Value::as_bool).unwrap_or(true) && !s.acts_as_agent();
    let index = index_param(p, "index", "slide.inspect")?;
    if select
        && let Some(i) = index
        && let Some(d) = s.active_mut()
        && i < d.doc.slides.len()
        && (d.selection.slide != i || !matches!(d.selection.target, crate::Target::Slides))
    {
        d.selection.slide = i;
        d.selection.target = crate::Target::Slides;
        d.selection.shapes.clear();
        d.selection.text = None;
        d.selection.cells = None;
    }
    let st = s.doc()?;
    let i = index.unwrap_or(st.selection.slide);
    let sl = st.doc.slides.get(i).ok_or_else(|| bad("slide.inspect", format!("no slide {i}")))?;
    let ctx = Ctx::for_slide(&st.doc, sl);
    let mut shapes: Vec<Value> = sl.shapes.iter().map(|sh| shape_summary(ctx.as_ref(), sh, 0)).collect();
    for v in &mut shapes {
        add_tool_ids(v, sl);
    }
    // The object-model id of each shape (`ref`), for the query and batch tools; known for the
    // slide being edited.
    if i == st.selection.slide && matches!(st.selection.target, crate::Target::Slides) {
        for v in &mut shapes {
            add_refs(st, v);
        }
    }
    let bg = sl.background.as_ref().and_then(background_read);
    Ok(json!({
        "index": i,
        "id": slide_tool_id(sl.id),
        "layout": super::slide::layout_ref(&st.doc, sl.layout),
        "title": sl.title(),
        "background": bg,
        "shapes": shapes,
        "transition": serde_json::to_value(&sl.transition).unwrap_or_default(),
        "animations": serde_json::to_value(&sl.animations).unwrap_or_default(),
        "notes": sl.notes_text(),
        "comments": sl.comments.len(),
        "hidden": sl.hidden,
        "design": crate::design::slide_advice(&st.doc, i),
    }))
}

/// A slide's own background in the form `slide.background` takes back: its fill as a shape's
/// `fill` reads, or `{style: 1..12}` for a theme background style. A slide that takes its
/// background from its layout or master has none of its own.
pub(crate) fn background_read(bg: &kition_slide_model::Background) -> Option<Value> {
    match bg {
        kition_slide_model::Background::Fill { fill } => super::shape::fill_read(fill),
        kition_slide_model::Background::ThemeStyle { index, color } => {
            let row = index.checked_sub(1).filter(|r| *r < 3)?;
            let column = super::design::BACKGROUND_STYLE_SLOTS.iter().position(|slot| *color == kition_slide_model::Color::theme(*slot))?;
            Some(json!({"style": row as usize * 4 + column + 1}))
        }
    }
}

/// A slide's tool id (KitObjectModel OM9): `slide:<id>`, the id the object model, receipts and the
/// premise guard name it by.
pub fn slide_tool_id(slide: kition_slide_model::SlideId) -> String {
    format!("slide:{}", slide.0)
}

/// The persistent tool id, independent of the shape's slide and numeric address.
pub fn shape_tool_id(shape: &kition_slide_model::Shape) -> String {
    format!("shape:{}", shape.identity)
}

/// Lists each shape's tool id (`toolId`) beside its number (`id`), its group's members too.
fn add_tool_ids(v: &mut Value, slide: &kition_slide_model::Slide) {
    if let Some(id) = v.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
        && let Some(shape) = slide.shape(ShapeId(id))
    {
        v["toolId"] = json!(shape_tool_id(shape));
    }
    if let Some(children) = v.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            add_tool_ids(child, slide);
        }
    }
}

fn shape(s: &mut Session, p: &Value) -> Result<Value> {
    let id = id_or_selected(s, p, "shape.inspect", "missing `id`")?;
    let st = s.doc()?;
    let sh = st.shape(id).ok_or_else(|| bad("shape.inspect", format!("no shape {id}")))?;
    let x = xfrm_of(&st.doc, &st.selection, sh);
    let mut value = serde_json::to_value(sh).unwrap_or_default();
    // Its frame where it is drawn, under the name it is written with: a placeholder that takes its
    // frame from its layout reads that frame, and says so.
    if sh.xfrm.is_none() {
        value["frameInherited"] = json!(true);
    }
    value["frame"] = serde_json::to_value(x).unwrap_or_default();
    value["toolId"] = json!(shape_tool_id(sh));
    Ok(json!({"shape": value}))
}

fn commands(s: &mut Session, p: &Value) -> Result<Value> {
    let f = str_param(p, "filter").unwrap_or("").to_ascii_lowercase();
    Ok(Value::Array(
        s.commands()
            .into_iter()
            .filter(|c| f.is_empty() || c.id.to_ascii_lowercase().contains(&f) || c.label.to_ascii_lowercase().contains(&f))
            .map(|c| serde_json::to_value(c).unwrap_or_default())
            .collect(),
    ))
}
