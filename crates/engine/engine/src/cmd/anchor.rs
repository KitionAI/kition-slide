//! Comment anchors (Kit UI protocol 2.6 section 7k, capability `comment-anchors`): a host that
//! keeps comment threads itself stores where each one points as `{ ids, range?, quote?, page? }`,
//! and this kit makes and places them.
//!
//! By default the ids are KDM object ids, the same on every replica of the slide file (`KitPointer 1.0` PT7):
//! the selected shapes, then their slide. Engine ids are local to a view, and a slide's index
//! changes when slides move, so neither goes in an anchor. A point on a slide is the slide's id
//! followed by `pt:<x>,<y>` (slide points), an id no object has. A text range is in the first
//! shape's text, in characters, one between paragraphs (as `text.get` counts them).
//!
//! Placing an anchor finds the slide it is on now (after moves and reorders) and, on that slide,
//! the first of its shapes that still exists; a deleted shape leaves the thread on its slide.
//!
//! With `space: "document"`, neither query touches a replica. A single tool id names the shape
//! or slide. A point adds fractions of the slide's width and height. The page is a display hint
//! only: a deleted target must never open the slide that took its place.

use std::collections::HashMap;

use crate::tools::Hit;
use kition_slide_geom::Point;
use kition_slide_model::{ParagraphExt, Shape};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session, Target};

/// The prefix of the id that holds a point on a slide.
pub const POINT_PREFIX: &str = "pt:";
/// The protocol's limits (UI-V3): ids per anchor, characters of a quote.
const IDS_LIMIT: usize = 256;
const QUOTE_LIMIT: usize = 500;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            query "comment.anchor",
            "Comment Anchor",
            [],
            None,
            "{x?, y?: slide points, space?: string} → {ids, range?, quote?, field?, point?, page: slide index from 0 as a string} | null (by default the selection, else the point or slide; makes the replica if absent. With space 'document', pick a shape or normalized point at x,y, else the selected shape or slide; ids holds the shape or slide tool id; never makes a replica)",
            has_slide,
            anchor
        ),
        cmd!(
            query "comment.place",
            "Place Comment Anchors",
            [],
            None,
            "{anchors: [{ids, range?, field?, page?, point?}], space?: string} → [{found, slide: index | null, slideId?: number, frame: {x, y, width, height} | null, point: {x, y} | null}] (slide and frame where its marker goes now, in slide points; in space 'document', resolve by tool id and return slideId for slide.go, points are normalized, and text ranges are unsupported; placing never makes a replica)",
            has_doc,
            place
        ),
    ]
}

/// The point a `pt:<x>,<y>` id names.
pub fn parse_point(id: &str) -> Option<(f64, f64)> {
    let (x, y) = id.strip_prefix(POINT_PREFIX)?.split_once(',')?;
    let (x, y) = (x.parse::<f64>().ok()?, y.parse::<f64>().ok()?);
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// Characters before `(paragraph, char)` in a body, one between paragraphs.
fn offset(body: &kition_slide_model::TextBody, (para, ch): (usize, usize)) -> usize {
    let before: usize = body.paragraphs.iter().take(para).map(|p| p.char_len() + 1).sum();
    before + ch
}

/// Without a space the command uses the replica's objects, as before.
fn document_space(command: &str, p: &Value) -> Result<bool> {
    match p.get("space") {
        None => Ok(false),
        Some(space) if space == "document" => Ok(true),
        Some(_) => Err(bad(command, "space must be 'document' or omitted")),
    }
}

/// A new comment is the person's gesture, as the first edit is: the replica is made now if the
/// document has none yet (a read-only session's editor refuses that, and there is no anchor).
fn anchor(s: &mut Session, p: &Value) -> Result<Value> {
    if document_space("comment.anchor", p)? {
        return Ok(document_anchor(s, p).unwrap_or(Value::Null));
    }
    if s.doc()?.selection.target != Target::Slides || s.active_kdm(false).is_err() {
        return Ok(Value::Null);
    }
    let st = s.doc()?;
    let Some(kdm) = st.kdm() else { return Ok(Value::Null) };
    let ids = kdm.model().ids();
    let index = st.selection.slide;
    let Some(slide) = st.doc.slides.get(index) else { return Ok(Value::Null) };
    let Some(slide_object) = ids.slides.object(slide.id).cloned() else { return Ok(Value::Null) };
    let shape_object = |id| ids.shape(&slide_object, id).map(|o| o.as_str().to_owned());

    // Selected text in a shape: the shape, its slide, and the range.
    if let Some(text) = st.selection.text.as_ref().filter(|t| t.is_range() && !t.notes)
        && let Some(object) = shape_object(text.shape)
        && let Some(body) = crate::cmd::text::body_of(st, text)
    {
        let (a, b) = (offset(body, text.anchor), offset(body, text.caret));
        let (start, end) = (a.min(b), a.max(b));
        let quote: String = kition_slide_model::edit::text_range(body, text.anchor, text.caret).chars().take(QUOTE_LIMIT).collect();
        let mut out = json!({ "ids": [object, slide_object.as_str()], "page": index.to_string() });
        // A table cell's text is not the shape's: the anchor is the table.
        if text.cell.is_none() {
            out["range"] = json!({ "start": start, "end": end });
            out["quote"] = json!(quote);
        }
        return Ok(out);
    }
    let mut objects: Vec<String> = st.selection.shapes.iter().filter_map(|id| shape_object(*id)).take(IDS_LIMIT - 1).collect();
    if !objects.is_empty() {
        objects.push(slide_object.as_str().to_owned());
        return Ok(json!({ "ids": objects, "page": index.to_string() }));
    }
    let point = (f64_param(p, "x"), f64_param(p, "y"));
    if let (Some(x), Some(y)) = point {
        return Ok(json!({ "ids": [slide_object.as_str(), format!("{POINT_PREFIX}{},{}", x.round(), y.round())], "page": index.to_string() }));
    }
    Ok(json!({ "ids": [slide_object.as_str()], "page": index.to_string() }))
}

/// An explicit pick takes priority over any selection left in the editor. Hit testing, like
/// reading the selection, works for a viewer and leaves the document and its selection alone.
fn document_anchor(s: &Session, p: &Value) -> Option<Value> {
    let st = s.active()?;
    let index = st.selection.slide;
    if st.selection.target != Target::Slides {
        return None;
    }
    let slide = st.doc.slides.get(index)?;
    let page = index.to_string();
    let picked = if p.get("x").is_some() || p.get("y").is_some() {
        let (x, y) = (f64_param(p, "x")?, f64_param(p, "y")?);
        let size = &st.doc.slide_size;
        let (u, v) = (x / size.width, y / size.height);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        match s.hit_test(Point::new(x, y), 1.0) {
            Some(
                Hit::Shape { id, .. }
                | Hit::Resize { id, .. }
                | Hit::Rotate { id }
                | Hit::Adjust { id, .. }
                | Hit::LineEnd { id, .. }
                | Hit::TableDivider { id, .. },
            ) => Some(id),
            None => return Some(json!({ "page": page, "ids": [inspect::slide_tool_id(slide.id)], "field": "point", "point": {"x": u, "y": v} })),
        }
    } else {
        st.selection.shapes.first().copied()
    };
    match picked {
        Some(id) => {
            let shape = st.shape(id).filter(|shape| !shape.identity.is_empty())?;
            Some(json!({ "page": page, "field": "shape", "ids": [inspect::shape_tool_id(shape)] }))
        }
        None => Some(json!({ "page": page, "ids": [inspect::slide_tool_id(slide.id)] })),
    }
}

/// Resolve the named target at its current position and return slide units.
fn document_place(st: &crate::DocState, anchor: &Value, slides: &HashMap<String, usize>, shapes: &HashMap<String, (usize, &Shape)>) -> Option<Value> {
    // A range is a distinct target. Falling back to its page or shape would mark the wrong place.
    if anchor.get("range").is_some() {
        return None;
    }
    let [id] = anchor.get("ids")?.as_array()?.as_slice() else { return None };
    let id = id.as_str()?;
    if anchor.get("field").and_then(Value::as_str) == Some("shape") {
        if anchor.get("point").is_some() {
            return None;
        }
        let &(index, shape) = shapes.get(id)?;
        let mut sel = st.selection.clone();
        sel.slide = index;
        sel.target = Target::Slides;
        let x = slide_xfrm_of(&st.doc, &sel, shape);
        let slide_id = st.doc.slides.get(index)?.id.0;
        return Some(json!({ "found": true, "slide": index, "slideId": slide_id, "frame": inspect::frame_json(&x), "point": null }));
    }
    let &index = slides.get(id)?;
    let slide_id = st.doc.slides.get(index)?.id.0;
    let point = match (anchor.get("field"), anchor.get("point")) {
        (None, None) => Value::Null,
        (Some(field), Some(point)) if field == "point" => {
            let fraction = |key| f64_param(point, key).filter(|x| (0.0..=1.0).contains(x));
            json!({ "x": fraction("x")? * st.doc.slide_size.width, "y": fraction("y")? * st.doc.slide_size.height })
        }
        _ => return None,
    };
    Some(json!({ "found": true, "slide": index, "slideId": slide_id, "frame": null, "point": point }))
}

fn place(s: &mut Session, p: &Value) -> Result<Value> {
    let anchors = p.get("anchors").and_then(Value::as_array).cloned().unwrap_or_default();
    // A host's threads name the replica's objects: without one there is nothing to find. Placing
    // never makes the replica (a viewer's session must not change; the host decides when it is made).
    let st = s.doc()?;
    if document_space("comment.place", p)? {
        let mut slides = HashMap::new();
        let mut shapes = HashMap::new();
        let need_shapes = anchors.iter().any(|anchor| anchor["field"] == "shape");
        for (index, slide) in st.doc.slides.iter().enumerate() {
            slides.insert(inspect::slide_tool_id(slide.id), index);
            if need_shapes {
                kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
                    if !shape.identity.is_empty() {
                        shapes.insert(inspect::shape_tool_id(shape), (index, shape));
                    }
                });
            }
        }
        return Ok(Value::Array(
            anchors
                .iter()
                .map(|anchor| {
                    document_place(st, anchor, &slides, &shapes)
                        .unwrap_or_else(|| json!({ "found": false, "slide": null, "frame": null, "point": null }))
                })
                .collect(),
        ));
    }
    let Some(kdm) = st.kdm() else {
        return Ok(Value::Array(anchors.iter().map(|_| json!({ "found": false, "slide": null, "frame": null, "point": null })).collect()));
    };
    let ids = kdm.model().ids();

    // Every slide's object, and every shape's (group members included), with its slide.
    let mut slides: HashMap<&str, usize> = HashMap::new();
    let mut shapes: HashMap<String, (usize, &Shape)> = HashMap::new();
    for (index, slide) in st.doc.slides.iter().enumerate() {
        let Some(object) = ids.slides.object(slide.id) else { continue };
        slides.insert(object.as_str(), index);
        kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
            if let Some(shape_object) = ids.shape(object, shape.id) {
                shapes.insert(shape_object.as_str().to_owned(), (index, shape));
            }
        });
    }
    let rect_of = |index: usize, shape: &Shape| {
        let mut sel = st.selection.clone();
        sel.slide = index;
        sel.target = Target::Slides;
        let x = xfrm_of(&st.doc, &sel, shape);
        json!({ "x": x.x, "y": x.y, "width": x.width, "height": x.height })
    };

    let placed = anchors
        .iter()
        .map(|anchor| {
            let list: Vec<&str> =
                anchor.get("ids").and_then(Value::as_array).map(|ids| ids.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            let found = list.first().is_some_and(|first| shapes.contains_key(*first) || slides.contains_key(first));
            // The first shape that still exists, else the slide.
            if let Some((index, shape)) = list.iter().find_map(|id| shapes.get(*id)) {
                return json!({ "found": found, "slide": index, "frame": rect_of(*index, shape), "point": null });
            }
            match list.iter().find_map(|id| slides.get(id)) {
                Some(index) => {
                    let point = list.iter().find_map(|id| parse_point(id)).map(|(x, y)| json!({ "x": x, "y": y }));
                    json!({ "found": found, "slide": index, "frame": null, "point": point })
                }
                None => json!({ "found": false, "slide": null, "frame": null, "point": null }),
            }
        })
        .collect();
    Ok(Value::Array(placed))
}
