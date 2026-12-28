//! The document in memory is the document its saved file opens as.
//!
//! The agents' premise guard compares the document a kit holds with the document the kit reads
//! when another program changed its file: any difference between what the kit holds and what its
//! own saved file opens as reads there as a change by someone else, and a write on such an object
//! is refused. So a value enters the model as the file stores it, at the moment it enters:
//!
//! - Numbers the file counts in whole units are quantised to them, one function per kind of
//!   quantity (`kition_slide_geom::stored`): lengths in EMU (a shape's frame, a group's child
//!   frame, a table's column widths and row heights, text insets and column spacing), rotations in
//!   1/60,000 degree within 0..360, shrink-to-fit scales in 1/100,000.
//! - What the file writes explicitly is explicit in the model: the anchor of a shape's own text
//!   (written middle, read top for a text box), the id a slide is written with (its own id: a
//!   copy does not carry its source's), and the notes master a file with notes gets.
//! - A chart's fill, outline and effects are its chart area's, the one place a file has for them.
//! - Whether a body's autofit result is a saved one, where a reader would infer otherwise (a result
//!   Kition cleared), is written into the text body's extension list under Kition's own URI
//!   (`kition_slide_pptx`'s `autofit_ext`). (A shrink result with no flag at all, which a refit
//!   never leaves, reads back as a saved one.)
//! - A derived value the file does not store is recomputed identically on load: the receipt of the
//!   inputs a shrink-to-fit result was computed from (`autofit::receipts`).
//!
//! [`settle`] applies the rule to what a command changed (the slides, masters and layouts not
//! shared with the document before it) and to a whole document when it is opened.

use std::collections::HashSet;
use std::sync::Arc;

use kition_slide_geom::{Xfrm, stored};
use kition_slide_model::text::{Autofit, Paragraph, TextBody, VerticalAlign};
use kition_slide_model::{Shape, ShapeKind, Slide, SlideFile};

/// Settles `doc` to what its file stores: every slide, master and layout `old` does not share
/// (all of them when there is no `old`). Answers whether anything changed.
pub(crate) fn settle(doc: &mut SlideFile, old: Option<&SlideFile>) -> bool {
    let kept: HashSet<*const Slide> = old.map(|old| old.slides.iter().map(Arc::as_ptr).collect()).unwrap_or_default();
    let mut changed = false;
    // On open, identities are derived (the same file, the same ids); an edit's new shapes draw
    // theirs, as the KDM state draws object ids.
    changed |= match old {
        None => kition_slide_model::identity::settle(doc),
        Some(old) => kition_slide_model::identity::settle_with(doc, &mut || Some(kition_slide_model::identity::fresh()), Some(old)),
    };
    for slide in &mut doc.slides {
        if kept.contains(&Arc::as_ptr(slide)) {
            continue;
        }
        changed |= in_place(slide, |slide| settle_slide(slide, &doc.media));
    }
    let masters: HashSet<*const kition_slide_model::Master> = old.map(|old| old.masters.iter().map(Arc::as_ptr).collect()).unwrap_or_default();
    for master in &mut doc.masters {
        if masters.contains(&Arc::as_ptr(master)) {
            continue;
        }
        changed |= in_place(master, |master| {
            let valid = fallbacks_valid(&master.shapes, &doc.media);
            let mut changed = shapes(&mut master.shapes, &doc.media);
            changed |= fallbacks_settled(&mut master.shapes, &doc.media, &valid);
            for layout in &mut master.layouts {
                let valid = fallbacks_valid(&layout.shapes, &doc.media);
                changed |= shapes(&mut layout.shapes, &doc.media);
                changed |= fallbacks_settled(&mut layout.shapes, &doc.media, &valid);
            }
            changed
        });
    }
    changed |= notes_master(doc);
    changed |= kition_slide_pptx::stored::settle_diagrams(doc);
    changed
}

/// Applies `settle` to the value behind `arc`, cloning it only when it changes something.
fn in_place<T: Clone>(arc: &mut Arc<T>, settle: impl Fn(&mut T) -> bool) -> bool {
    if let Some(unique) = Arc::get_mut(arc) {
        return settle(unique);
    }
    let mut copy = (**arc).clone();
    if settle(&mut copy) {
        *arc = Arc::new(copy);
        true
    } else {
        false
    }
}

/// [`settle`] for a document read from its KDM state after changes another KDM state made (an
/// import). A slide id two slides took is repaired in the KDM state (`kdm_model`'s validate).
pub(crate) fn settle_merged(doc: &mut SlideFile, old: &SlideFile) -> bool {
    settle(doc, Some(old))
}

fn settle_slide(slide: &mut Slide, media: &[kition_slide_model::MediaItem]) -> bool {
    let valid = fallbacks_valid(&slide.shapes, media);
    let changed = shapes(&mut slide.shapes, media) | joined(&mut slide.notes) | kition_slide_pptx::stored::settle_slide(slide);
    changed | fallbacks_settled(&mut slide.shapes, media, &valid)
}

fn shapes(shapes: &mut [Shape], media: &[kition_slide_model::MediaItem]) -> bool {
    let mut changed = false;
    for shape in shapes {
        changed |= settle_shape(shape, media);
    }
    changed
}

/// Sets `value` to what `stored` makes of it; answers whether that changed it.
fn set(value: &mut f64, stored: impl Fn(f64) -> f64) -> bool {
    let to = stored(*value);
    // `!=` on purpose: -0.0 and 0.0 read alike, and NaN is never stored (the writer writes 0).
    if *value != to || value.is_nan() {
        *value = to;
        true
    } else {
        false
    }
}

fn set_opt(value: &mut Option<f64>, settle: impl Fn(f64) -> f64) -> bool {
    match value {
        Some(v) => set(v, settle),
        None => false,
    }
}

/// A shape's frame: a position, a size that is never negative, a rotation in 0..360.
fn frame(x: &mut Xfrm) -> bool {
    set(&mut x.x, stored::length)
        | set(&mut x.y, stored::length)
        | set(&mut x.width, stored::extent)
        | set(&mut x.height, stored::extent)
        | set(&mut x.rotation, stored::angle)
}

/// A group's child space: no rotation of its own.
fn child_frame(x: &mut Xfrm) -> bool {
    set(&mut x.x, stored::length) | set(&mut x.y, stored::length) | set(&mut x.width, stored::extent) | set(&mut x.height, stored::extent)
}

fn settle_shape(shape: &mut Shape, media: &[kition_slide_model::MediaItem]) -> bool {
    let diagram_valid = shape.diagram.as_ref().map(|diagram| diagram.fingerprint == kition_slide_model::shapes_fingerprint(shape.children(), media));
    let mut changed = shape.xfrm.as_mut().is_some_and(frame);
    match &mut shape.kind {
        ShapeKind::Group { children, child } => {
            changed |= child_frame(child);
            changed |= shapes(children, media);
        }
        ShapeKind::Table(table) => {
            for width in &mut table.cols {
                changed |= set(width, stored::extent);
            }
            for row in &mut table.rows {
                changed |= set(&mut row.height, stored::extent);
                for cell in &mut row.cells {
                    changed |= joined(&mut cell.text);
                    if let Some(margins) = cell.margins.as_mut() {
                        for margin in margins {
                            changed |= set(margin, stored::length);
                        }
                    }
                }
            }
        }
        ShapeKind::Chart(_) => changed |= chart_look(shape),
        _ => {}
    }
    match diagram_valid {
        Some(true) => {
            let fingerprint = kition_slide_model::shapes_fingerprint(shape.children(), media);
            if let Some(diagram) = shape.diagram.as_mut()
                && diagram.fingerprint != fingerprint
            {
                diagram.fingerprint = fingerprint;
                changed = true;
            }
        }
        Some(false) => {
            shape.diagram = None;
            changed = true;
        }
        None => {}
    }
    // A shape's own text without an anchor: the writer writes middle for an autoshape (Kition's
    // default for it) and nothing for a text box, which the reader reads as top.
    let own = shape.ph.is_none() && matches!(shape.kind, ShapeKind::Shape);
    let text_box = shape.text_box;
    if let Some(body) = shape.text.as_mut() {
        changed |= text(body);
        if own && body.vertical_align.is_none() {
            body.vertical_align = Some(if text_box { VerticalAlign::Top } else { VerticalAlign::Center });
            changed = true;
        }
    }
    changed
}

/// A chart's look is its chart area's (`Shape::own_fill` and its neighbours): a fill, an outline or
/// effects written on the object itself go there.
fn chart_look(shape: &mut Shape) -> bool {
    let (fill, line, effects) = (shape.fill.take(), shape.line.take(), shape.effects.take());
    let changed = fill.is_some() || line.is_some() || effects.is_some();
    if fill.is_some() {
        shape.set_fill(fill);
    }
    if line.as_ref().is_some_and(|line| !line.is_empty()) {
        shape.set_line(line);
    }
    if effects.as_ref().is_some_and(|effects| !effects.is_empty()) {
        shape.set_effects(effects);
    }
    changed
}

/// The shapes whose kept equation fallback is theirs as they are (`fallback_fingerprint`).
fn fallbacks_valid(shapes: &[Shape], media: &[kition_slide_model::MediaItem]) -> HashSet<kition_slide_model::ShapeId> {
    let mut valid = HashSet::new();
    kition_slide_model::walk(shapes, &mut |shape, _| {
        if shape.fallback.as_ref().is_some_and(|fallback| fallback.fingerprint == kition_slide_model::fallback_fingerprint(shape, media)) {
            valid.insert(shape.id);
        }
    });
    valid
}

/// After the shapes are settled: a kept equation fallback that was its shape's follows the shape
/// as stored; one of an edited shape is dropped.
fn fallbacks_settled(shapes: &mut [Shape], media: &[kition_slide_model::MediaItem], valid: &HashSet<kition_slide_model::ShapeId>) -> bool {
    let mut changed = false;
    for shape in shapes {
        if shape.fallback.is_some() {
            if valid.contains(&shape.id) {
                let fingerprint = kition_slide_model::fallback_fingerprint(shape, media);
                if let Some(fallback) = shape.fallback.as_mut()
                    && fallback.fingerprint != fingerprint
                {
                    fallback.fingerprint = fingerprint;
                    changed = true;
                }
            } else {
                shape.fallback = None;
                changed = true;
            }
        }
        if let Some(children) = shape.children_mut() {
            changed |= fallbacks_settled(children, media, valid);
        }
    }
    changed
}

/// A shape's text: its body properties, and at least one paragraph (a file's text body has one).
fn text(body: &mut TextBody) -> bool {
    let empty = body.paragraphs.is_empty();
    if empty {
        body.paragraphs.push(Paragraph::default());
    }
    body_props(body) | empty | joined(body)
}

/// Neighbouring runs with the same properties as one run, as the stored text holds them (where a
/// file had them apart is the `.pptx` codec's, `kition_slide_model::kept_runs`).
fn joined(body: &mut TextBody) -> bool {
    use kition_slide_model::text::ParagraphExt;
    let mut changed = false;
    for paragraph in &mut body.paragraphs {
        changed |= paragraph.join_equal_runs();
    }
    changed
}

/// Insets and column spacing in EMU, a text rotation in 1/60,000 degree, a shrink scale in
/// 1/100,000 (read back clamped as the reader clamps it).
fn body_props(b: &mut TextBody) -> bool {
    let mut changed = set_opt(&mut b.insets[0], stored::length)
        | set_opt(&mut b.insets[1], stored::length)
        | set_opt(&mut b.insets[2], stored::length)
        | set_opt(&mut b.insets[3], stored::length)
        | set_opt(&mut b.column_spacing, stored::extent)
        | set_opt(&mut b.rotation, body_rotation);
    if let Some(Autofit::Shrink { font_scale, line_spacing_reduction }) = &mut b.autofit {
        changed |= set(font_scale, |v| stored::fraction(v).clamp(0.01, 1.0));
        changed |= set(line_spacing_reduction, |v| stored::fraction(v).clamp(0.0, 1.0));
    }
    changed
}

/// A text body's own rotation (`bodyPr/@rot`): whole 1/60,000 degree, within ±360, not wrapped.
fn body_rotation(deg: f64) -> f64 {
    if !deg.is_finite() {
        return 0.0;
    }
    (deg * 60_000.0).round().clamp(-21_600_000.0, 21_600_000.0) / 60_000.0
}

/// A deck with notes is written with a notes master (the file's, else a default one): the model
/// holds the one its file will read back with.
fn notes_master(doc: &mut SlideFile) -> bool {
    if doc.notes_master.is_some()
        || !doc.slides.iter().any(|slide| kition_slide_pptx::notes_page::has_notes(&slide.notes) || slide.notes_page.is_some())
    {
        return false;
    }
    match kition_slide_pptx::default_notes_master(doc) {
        Some(master) => {
            doc.notes_master = Some(Arc::new(master));
            true
        }
        None => false,
    }
}
