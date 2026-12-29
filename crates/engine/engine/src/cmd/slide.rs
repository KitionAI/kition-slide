//! Slides: new, duplicate, delete, move, layout, reset, hide, notes, sections, navigation.

use std::sync::Arc;

use kition_slide_model::text::{TextBody, TextBodyExt as _};
use kition_slide_model::{LayoutId, LayoutType, PhType, Placeholder, Section, Shape, ShapeKind, SlideFile, SlideId, defaults};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session, Target};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "slide.new",
            "New Slide",
            ["Home", "Slides"],
            Some("Cmd+Shift+N"),
            "{layout?: a layout type (title, titleAndContent, sectionHeader, twoContent, comparison, titleOnly, blank, contentWithCaption, pictureWithCaption, titleAndVerticalText, verticalTitleAndText) or a custom layout's \"layout:<identity>\", as slide_inspect reads a slide's `layout`, at?: position (from 1; left out, after the current slide), title?: text (the title placeholder's text), body?: text (the text of the layout's first other placeholder, the body role), page?: object} → {id}",
            has_doc,
            new
        ),
        cmd!(
            "slide.duplicate",
            "Duplicate Slide",
            ["Insert"],
            None,
            "{ids?: [slide id]} → {ids} (the copies, each after the last slide copied)",
            has_slide,
            duplicate
        ),
        cmd!(
            "slide.delete",
            "Delete Slide",
            ["Edit"],
            None,
            "{ids?: [slide id]} (left out: the selected slides, else the current one)",
            has_slide,
            delete
        ),
        cmd!(
            "slide.move",
            "Move Slide",
            [],
            None,
            "{ids?: [slide id] (several slides at once, kept in deck order; left out: the current slide), to: position (from 1, where the first moved slide goes in the deck it makes)} → {ids}",
            has_slide,
            move_slide
        ),
        cmd!(noundo "slide.go", "Go to Slide", [], None, "{index} | {id}", has_slide, go),
        cmd!(noundo "slide.next", "Next Slide", [], Some("PageDown"), "{}", has_slide, next),
        cmd!(noundo "slide.previous", "Previous Slide", [], Some("PageUp"), "{}", has_slide, prev),
        cmd!(noundo "slide.first", "First Slide", [], Some("Home"), "{}", has_slide, first),
        cmd!(noundo "slide.last", "Last Slide", [], Some("End"), "{}", has_slide, last),
        cmd!(noundo "slide.selectSlides", "Select Slides", [], None, "{ids?: [slide id], indices?: [index], add?: bool}", has_slide, select_slides),
        cmd!("slide.hide", "Hide Slide", ["Slide Show", "Set Up"], None, "{ids?: [slide id], hidden?: bool}", has_slide, hide),
        cmd!(
            "slide.layout",
            "Layout",
            ["Home", "Slides"],
            None,
            "{layout: a layout type (titleAndContent, blank, …) or a custom layout's \"layout:<identity>\", as slide_inspect reads a slide's `layout`, ids?: [slide id], page?: object} → {layout}",
            has_slide,
            set_layout
        ),
        cmd!("slide.reset", "Reset", ["Home", "Slides"], None, "{id?: slide id}", has_slide, reset),
        cmd!("slide.notes", "Notes", ["View"], None, "{text, id?: slide id}", has_slide, notes),
        cmd!("slide.rename", "Rename Slide", [], None, "{name, id?: slide id}", has_slide, rename),
        cmd!(
            "section.add",
            "Add Section",
            ["Home", "Slides", "Section"],
            None,
            "{name?, slide?: slide id (the section starts at it; left out, the current slide)} → {id}",
            has_slide,
            section_add
        ),
        cmd!("section.rename", "Rename Section", ["Home", "Slides", "Section"], None, "{id: section id, name}", has_slide, section_rename),
        cmd!(
            "section.remove",
            "Remove Section",
            ["Home", "Slides", "Section"],
            None,
            "{id: section id, slides?: bool (also delete its slides)}",
            has_slide,
            section_remove
        ),
        cmd!("section.removeAll", "Remove All Sections", ["Home", "Slides", "Section"], None, "{}", has_slide, section_remove_all),
        cmd!("section.move", "Move Section", [], None, "{id: section id, to: position (from 1, among the sections)}", has_slide, section_move),
        cmd!("slide.fromOutline", "Slides from Outline…", ["Insert", "Slides From"], None, "{text}", has_doc, from_outline),
    ]
}

/// The words a layout parameter takes besides an id: the layout types, spelled out.
pub const LAYOUT_WORDS: &[&str] = &[
    "title",
    "titleAndContent",
    "sectionHeader",
    "twoContent",
    "comparison",
    "titleOnly",
    "blank",
    "contentWithCaption",
    "pictureWithCaption",
    "titleAndVerticalText",
    "verticalTitleAndText",
];

/// Resolves a layout parameter: one of [`LAYOUT_WORDS`], the first layout of that type in master
/// `master` (a built-in layout), or `"layout:<identity>"` (any layout, a custom one too): the two
/// forms [`layout_ref`] reads a layout as.
pub fn find_layout(doc: &SlideFile, key: &Value, master: usize) -> Option<LayoutId> {
    let s = key.as_str()?;
    if let Some(identity) = s.strip_prefix("layout:") {
        return doc.masters.iter().flat_map(|master| &master.layouts).find(|layout| layout.identity == identity).map(|layout| layout.id);
    }
    if !LAYOUT_WORDS.contains(&s) {
        return None;
    }
    let kind = serde_json::from_value::<LayoutType>(Value::String(s.to_string())).ok()?;
    let m = doc.masters.get(master).or(doc.masters.first())?;
    m.layouts.iter().find(|l| l.kind == kind).map(|l| l.id)
}

/// A layout as every read names it and every command takes it back: its type word when the
/// layout is the first of a built-in type in its master (what [`find_layout`] finds for the word),
/// else `"layout:<identity>"`.
pub fn layout_ref(doc: &SlideFile, layout: LayoutId) -> Option<String> {
    let (master, l) = doc.masters.iter().find_map(|m| m.layout(layout).map(|l| (m, l)))?;
    let first = master.layouts.iter().find(|other| other.kind == l.kind).map(|other| other.id);
    let word = serde_json::to_value(l.kind).ok().and_then(|v| v.as_str().map(str::to_owned)).filter(|w| LAYOUT_WORDS.contains(&w.as_str()));
    Some(match word {
        Some(word) if first == Some(layout) => word,
        _ => format!("layout:{}", l.identity),
    })
}

/// The refusal of layout parameter `key` that names no layout: what it takes.
pub fn no_layout(_doc: &SlideFile, _master: usize, cmd: &str, key: &Value) -> crate::EngineError {
    bad(
        cmd,
        format!(
            "`layout` is {key}: give a layout as slide_inspect reads it, a type ({}; a master without a layout of that type has none) or a custom layout's \"layout:<identity>\"",
            LAYOUT_WORDS.join(", ")
        ),
    )
}

/// The master of slide `slide` (from 0): the one `slide.new` and `slide.layout` find a layout type in.
pub(crate) fn current_master(doc: &SlideFile, slide: usize) -> usize {
    doc.slides.get(slide).and_then(|s| doc.masters.iter().position(|m| m.layout(s.layout).is_some())).unwrap_or(0)
}

/// The master `slide.layout` looks a layout type up in when it is given slides `targets`: the first one's
/// (the current slide's for none).
pub fn layout_master(doc: &SlideFile, targets: &[usize], current: usize) -> usize {
    current_master(doc, targets.iter().min().copied().unwrap_or(current))
}

/// A new slide shows the footer, slide number and date slide.headerFooter turned on.
fn show_footers(doc: &mut SlideFile, at: usize) {
    let hf = doc.header_footer.clone();
    if hf.footer || hf.slide_number || hf.date {
        super::design::place_footers(doc, at, &hf, super::design::FootersAsked::NEW_SLIDE);
    }
}

/// A copy of `doc` with the slide `slide.new {layout}` adds after slide `current`, and where that
/// slide is: what a menu of layouts draws. `None` for a layout `slide.new` refuses.
pub fn with_new_slide(doc: &SlideFile, layout: &str, current: usize) -> Option<(SlideFile, usize)> {
    let layout = find_layout(doc, &Value::from(layout), current_master(doc, current))?;
    let mut doc = doc.clone();
    let slide = defaults::new_slide(&mut doc, layout);
    let at = (current + 1).min(doc.slides.len());
    doc.slides.insert(at, Arc::new(slide));
    show_footers(&mut doc, at);
    Some((doc, at))
}

fn new(s: &mut Session, p: &Value) -> Result<Value> {
    let position = position_param(p, "at", "slide.new")?;
    let title = str_param(p, "title").map(|t| super::table::lines("slide.new", t)).transpose()?;
    let body = str_param(p, "body").map(|t| super::table::lines("slide.new", t)).transpose()?;
    s.edit(|doc, sel| {
        let master = current_master(doc, sel.slide);
        let layout = match p.get("layout") {
            Some(k) => find_layout(doc, k, master).ok_or_else(|| no_layout(doc, master, "slide.new", k))?,
            None => {
                // Title and Content after a title slide, else the current layout.
                let cur = doc.slides.get(sel.slide).map(|x| x.layout);
                let is_title = cur.and_then(|l| doc.layout(l)).is_some_and(|(_, l)| l.kind == LayoutType::Title);
                match cur {
                    Some(l) if !is_title => l,
                    _ => defaults::layout_of_kind(doc, LayoutType::TitleAndContent).or(cur).unwrap_or_default(),
                }
            }
        };
        let mut slide = defaults::new_slide(doc, layout);
        if let Some(t) = title
            && let Some(sh) = slide.shapes.iter_mut().find(|x| x.ph_type().is_some_and(|k| k.is_title()))
        {
            sh.text = Some(TextBody::plain(&t));
        }
        if let Some(b) = body
            && let Some(sh) = slide.shapes.iter_mut().find(|x| x.ph_type().is_some_and(|k| !k.is_title()))
        {
            sh.text = Some(TextBody::plain(&b));
        }
        let at = position.unwrap_or(if doc.slides.is_empty() { 0 } else { sel.slide + 1 }).min(doc.slides.len());
        if let Some(page) = p.get("page") {
            slide.shapes = super::components::compose(doc, layout, page, at)?;
        }
        let id = slide.id;
        // Inherit the section of the slide before.
        let section = at.checked_sub(1).and_then(|i| doc.slides.get(i)).and_then(|prev| doc.section_of(prev.id));
        doc.slides.insert(at, Arc::new(slide));
        show_footers(doc, at);
        if let Some(si) = section
            && let Some(sec) = doc.sections.get_mut(si)
        {
            let pos = at
                .checked_sub(1)
                .and_then(|i| doc.slides.get(i))
                .and_then(|prev| sec.slides.iter().position(|x| *x == prev.id))
                .map(|k| k + 1)
                .unwrap_or(sec.slides.len());
            sec.slides.insert(pos.min(sec.slides.len()), id);
        } else if let Some(first) = doc.sections.first_mut() {
            first.slides.insert(0, id);
        }
        sel.slide = at;
        sel.slides = vec![id];
        sel.shapes.clear();
        sel.text = None;
        sel.target = Target::Slides;
        Ok(json!({"id": super::inspect::slide_tool_id(id)}))
    })
}

fn duplicate(s: &mut Session, p: &Value) -> Result<Value> {
    let indices = slides_param(s, p, "slide.duplicate")?;
    s.edit(|doc, sel| {
        let last = *indices.last().unwrap_or(&0);
        let mut new_ids = vec![];
        for (k, i) in indices.iter().enumerate() {
            let Some(src) = doc.slides.get(*i).map(|x| x.as_ref().clone()) else { continue };
            let copy = super::edit::copy_slide(doc, &src, false);
            let section = doc.section_of(src_id(doc, *i));
            let at = (last + 1 + k).min(doc.slides.len());
            new_ids.push(copy.id);
            let nid = copy.id;
            doc.slides.insert(at, Arc::new(copy));
            if let Some(si) = section
                && let Some(sec) = doc.sections.get_mut(si)
            {
                sec.slides.push(nid);
            }
        }
        sel.slide = (last + new_ids.len()).min(doc.slides.len().saturating_sub(1));
        sel.slides = new_ids.clone();
        sel.shapes.clear();
        sel.text = None;
        Ok(json!({"ids": new_ids.iter().map(|id| super::inspect::slide_tool_id(*id)).collect::<Vec<_>>()}))
    })
}

fn src_id(doc: &SlideFile, i: usize) -> SlideId {
    doc.slides.get(i).map(|s| s.id).unwrap_or_default()
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    let ids: Vec<SlideId> = {
        let places = slides_param(s, p, "slide.delete")?;
        let st = s.doc()?;
        places.iter().filter_map(|at| st.doc.slides.get(*at)).map(|x| x.id).collect()
    };
    s.edit(|doc, sel| {
        let first = ids.iter().filter_map(|id| doc.slide_index(*id)).min().unwrap_or(0);
        doc.slides.retain(|x| !ids.contains(&x.id));
        for sec in &mut doc.sections {
            sec.slides.retain(|x| !ids.contains(x));
        }
        sel.slide = first.min(doc.slides.len().saturating_sub(1));
        sel.slides = doc.slides.get(sel.slide).map(|x| vec![x.id]).unwrap_or_default();
        sel.shapes.clear();
        sel.text = None;
        Ok(json!({"deleted": ids.len(), "remaining": doc.slides.len()}))
    })
}

/// Several slides moved at once (the slide panel's drag of a multiple selection): they leave the
/// deck, keep their deck order, and go in together at `to` of what is left. One undo step; they
/// stay selected, the current slide following its slide when it is one of them.
fn move_slides(s: &mut Session, ids: Vec<SlideId>, to: usize) -> Result<Value> {
    s.edit(|doc, sel| {
        let mut moving: Vec<usize> = ids.iter().filter_map(|id| doc.slide_index(*id)).collect();
        moving.sort_unstable();
        moving.dedup();
        if moving.is_empty() {
            return Err(bad("slide.move", "`ids` names no slide of this deck"));
        }
        let current = doc.slides.get(sel.slide).map(|x| x.id);
        let mut block = Vec::with_capacity(moving.len());
        for at in moving.iter().rev() {
            if *at < doc.slides.len() {
                block.push(doc.slides.remove(*at));
            }
        }
        block.reverse();
        let at = to.min(doc.slides.len());
        let moved: Vec<SlideId> = block.iter().map(|x| x.id).collect();
        for (k, slide) in block.into_iter().enumerate() {
            doc.slides.insert(at + k, slide);
        }
        // Sections follow the order: each moved slide joins the section of the slide before the block.
        if !doc.sections.is_empty() {
            for sec in &mut doc.sections {
                sec.slides.retain(|x| !moved.contains(x));
            }
            let neighbour = at.checked_sub(1).and_then(|i| doc.slides.get(i)).map(|x| x.id);
            let si = neighbour.and_then(|n| doc.section_of(n)).unwrap_or(0);
            let order: Vec<SlideId> = doc.slides.iter().map(|x| x.id).collect();
            if let Some(sec) = doc.sections.get_mut(si) {
                sec.slides.extend(moved.iter().copied());
                sec.slides.sort_by_key(|x| order.iter().position(|o| o == x).unwrap_or(usize::MAX));
            }
        }
        let keep = current.filter(|id| moved.contains(id)).or_else(|| moved.first().copied());
        sel.slide = keep.and_then(|id| doc.slide_index(id)).unwrap_or(at);
        sel.slides = moved.clone();
        Ok(json!({"ids": moved.iter().map(|id| super::inspect::slide_tool_id(*id)).collect::<Vec<_>>()}))
    })
}

fn move_slide(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("from").is_some_and(|v| !v.is_null()) {
        return Err(bad(
            "slide.move",
            "`from` is not a parameter: name the slides to move by their ids, `ids` (\"slide:<n>\", as slide_inspect lists them)",
        ));
    }
    let to =
        position_param(p, "to", "slide.move")?.ok_or_else(|| bad("slide.move", "missing `to`: the position the slide goes to, counted from 1"))?;
    let ids: Vec<SlideId> = {
        let places = slides_param(s, p, "slide.move")?;
        let st = s.doc()?;
        places.iter().filter_map(|at| st.doc.slides.get(*at)).map(|x| x.id).collect()
    };
    move_slides(s, ids, to)
}

fn go_to(s: &mut Session, i: usize) -> Result<Value> {
    s.select(|doc, sel| {
        let n = doc.slides.len();
        sel.slide = i.min(n.saturating_sub(1));
        sel.slides = doc.slides.get(sel.slide).map(|x| vec![x.id]).unwrap_or_default();
        sel.shapes.clear();
        sel.text = None;
        sel.cells = None;
        sel.target = Target::Slides;
    })?;
    Ok(json!({"index": s.doc()?.selection.slide}))
}

fn go(s: &mut Session, p: &Value) -> Result<Value> {
    let i = match (index_param(p, "index", "slide.go")?, p.get("id").and_then(Value::as_u64)) {
        (Some(i), _) => i,
        (None, Some(id)) => s.doc()?.doc.slide_index(SlideId(u32::try_from(id).unwrap_or(0))).ok_or_else(|| bad("slide.go", "no such slide"))?,
        _ => return Err(bad("slide.go", "missing `index`")),
    };
    // An index past the end is an error, not the last slide (next and previous stop at the ends):
    // an agent going to a slide must not edit another one.
    let count = s.doc()?.doc.slides.len();
    if i >= count {
        return Err(bad(
            "slide.go",
            format!("no slide at index {i}: the deck has {count} slide{} (indexes from 0)", if count == 1 { "" } else { "s" }),
        ));
    }
    go_to(s, i)
}
fn next(s: &mut Session, _p: &Value) -> Result<Value> {
    let i = s.doc()?.selection.slide + 1;
    go_to(s, i)
}
fn prev(s: &mut Session, _p: &Value) -> Result<Value> {
    let i = s.doc()?.selection.slide.saturating_sub(1);
    go_to(s, i)
}
fn first(s: &mut Session, _p: &Value) -> Result<Value> {
    go_to(s, 0)
}
fn last(s: &mut Session, _p: &Value) -> Result<Value> {
    let n = s.doc()?.doc.slides.len();
    go_to(s, n.saturating_sub(1))
}

fn select_slides(s: &mut Session, p: &Value) -> Result<Value> {
    let add = bool_or(p, "add", false);
    let ids: Vec<SlideId> = {
        let st = s.doc()?;
        let mut v: Vec<SlideId> = p
            .get("ids")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_u64).filter_map(|x| u32::try_from(x).ok()).map(SlideId).collect())
            .unwrap_or_default();
        if let Some(a) = p.get("indices").and_then(Value::as_array) {
            v.extend(a.iter().filter_map(Value::as_u64).filter_map(|i| st.doc.slides.get(i as usize)).map(|x| x.id));
        }
        v
    };
    s.select(|doc, sel| {
        if add {
            for i in &ids {
                if !sel.slides.contains(i) {
                    sel.slides.push(*i);
                }
            }
        } else {
            sel.slides = ids.clone();
        }
        if let Some(last) = ids.last().and_then(|i| doc.slide_index(*i)) {
            sel.slide = last;
        }
        sel.shapes.clear();
        sel.text = None;
    })?;
    Ok(json!({"selected": s.doc()?.selection.slides}))
}

fn hide(s: &mut Session, p: &Value) -> Result<Value> {
    let targets = slides_param(s, p, "slide.hide")?;
    s.edit(|doc, _| {
        let all_hidden = targets.iter().all(|i| doc.slides.get(*i).is_some_and(|x| x.hidden));
        let value = bool_param(p, "hidden").unwrap_or(!all_hidden);
        for i in &targets {
            if let Some(sl) = doc.slides.get_mut(*i) {
                Arc::make_mut(sl).hidden = value;
            }
        }
        Ok(json!({"hidden": value}))
    })
}

/// Whether `layout` has the very place of placeholder `ph`: one of its index, a title's for a title.
/// A text the layout has no place for stays on the slide with a position of its own.
pub fn has_place(layout: &[Shape], ph: &Placeholder) -> bool {
    let very = |own: &Placeholder| own.idx == ph.idx && own.kind.is_title() == ph.kind.is_title() && !own.kind.is_footer_kind();
    layout.iter().any(|shape| shape.ph.as_ref().is_some_and(very))
}

/// Whether `shape`, a placeholder, has something in it: text, or what was put there. Its fill is its look,
/// but a picture is content there too, where there is nothing else ([`apply_layout`]).
pub fn has_content(shape: &Shape) -> bool {
    !matches!(shape.kind, ShapeKind::Shape) || shape.text.as_ref().is_some_and(|text| text.shows_text())
}

/// Re-map a slide's placeholders onto a new layout, their content kept. Each place of the layout
/// takes the placeholder of its type and index, but in another layout than the slide's a place for a
/// picture is first given one; a place still without content takes the content alike (a title for a
/// title) of its index, then any alike; and one then still free an empty placeholder alike. What the
/// layout before had no place for, which has a position of its own since, goes only to a place of its
/// index.
pub fn apply_layout(doc: &mut SlideFile, index: usize, layout: LayoutId) -> Result<()> {
    let lay_shapes: Vec<Shape> = doc.layout(layout).map(|(_, l)| l.shapes.clone()).ok_or_else(|| bad("slide.layout", "no such layout"))?;
    let mut places = vec![];
    for ls in &lay_shapes {
        let Some(ph) = ls.ph.as_ref().filter(|ph| !ph.kind.is_footer_kind()) else { continue };
        places.push((kition_slide_model::ShapeId(doc.alloc_id()), ls.name.clone(), ph.clone()));
    }
    let slide = doc.slides.get(index).ok_or_else(|| bad("slide.layout", "no slide"))?;
    let before = doc.layout(slide.layout).map(|(_, l)| l.shapes.as_slice()).unwrap_or_default();
    let content = |shape: &&Shape| shape.ph.as_ref().is_some_and(|ph| !ph.kind.is_footer_kind());
    let apart: std::collections::HashSet<_> = slide
        .shapes
        .iter()
        .filter(content)
        .filter(|shape| shape.xfrm.is_some() && shape.ph.as_ref().is_some_and(|ph| !has_place(before, ph)))
        .map(|shape| shape.id)
        .collect();
    // Where each placeholder is that takes its position from the layout the slide has now.
    let ctx = kition_slide_model::resolve::Ctx::for_slide(doc, slide);
    let inherits = |shape: &&Shape| shape.xfrm.is_none() && content(shape);
    let was: std::collections::HashMap<_, _> = ctx
        .iter()
        .flat_map(|ctx| slide.shapes.iter().filter(inherits).map(|shape| (shape.id, kition_slide_model::resolve::xfrm(ctx, shape))))
        .collect();
    let slide = doc.slides.get_mut(index).ok_or_else(|| bad("slide.layout", "no slide"))?;
    let slide = Arc::make_mut(slide);
    let another = slide.layout != layout;
    let mut old: Vec<Shape> = std::mem::take(&mut slide.shapes);
    let filled = |shape: &Shape| has_content(shape) || matches!(shape.fill, Some(kition_slide_model::Fill::Picture(_)));
    let take = |old: &mut Vec<Shape>, fits: &dyn Fn(&Shape, &Placeholder) -> bool| {
        old.iter().position(|o| o.ph.as_ref().is_some_and(|ph| fits(o, ph))).map(|at| old.remove(at))
    };
    let alike = |own: &Placeholder, ph: &Placeholder| ph.kind.is_title() == own.kind.is_title() && !ph.kind.is_footer_kind();
    let is_picture = |o: &Shape| matches!(o.kind, ShapeKind::Picture { .. }) || !has_content(o) && filled(o);
    let very = |ph: &Placeholder, own: &Placeholder| ph.kind == own.kind && ph.idx == own.idx;
    let mut taken: Vec<Option<Shape>> = vec![None; places.len()];
    // A picture goes to a place for one before the places of the others' types and indexes are given.
    for of_its_index in if another { &[true, false][..] } else { &[] } {
        for ((.., own), taken) in places.iter().zip(&mut taken).filter(|((.., own), taken)| own.kind == PhType::Picture && taken.is_none()) {
            let its = |o: &Shape, ph: &Placeholder| if *of_its_index { very(ph, own) } else { ph.idx == own.idx || !apart.contains(&o.id) };
            *taken = take(&mut old, &|o, ph| is_picture(o) && alike(own, ph) && its(o, ph));
        }
    }
    for ((.., own), taken) in places.iter().zip(&mut taken).filter(|(_, taken)| taken.is_none()) {
        *taken = take(&mut old, &|_, ph| very(ph, own));
    }
    for of_its_index in [true, false] {
        let its = |o: &Shape, ph: &Placeholder, own: &Placeholder| if of_its_index { ph.idx == own.idx } else { !apart.contains(&o.id) };
        for ((.., own), taken) in places.iter().zip(&mut taken).filter(|(_, taken)| !taken.as_ref().is_some_and(filled)) {
            if let Some(content) = take(&mut old, &|o, ph| filled(o) && alike(own, ph) && its(o, ph, own)) {
                old.extend(taken.replace(content));
            }
        }
    }
    let mut out = vec![];
    for ((id, name, own), taken) in places.into_iter().zip(taken) {
        let shape = match taken.or_else(|| take(&mut old, &|o, ph| !filled(o) && alike(&own, ph))) {
            Some(mut o) => {
                if let Some(ph) = o.ph.as_mut() {
                    ph.kind = own.kind;
                    ph.idx = own.idx;
                }
                o.xfrm = None;
                o
            }
            None => Shape { id, name, ph: Some(own), text: Some(TextBody::default()), ..Default::default() },
        };
        out.push(shape);
    }
    // Leftover placeholders with content stay where they were: the new layout's place for the text
    // most like them is taken by another. Empty ones go.
    for mut o in old.into_iter().filter(|o| o.ph.is_none() || filled(o)) {
        o.xfrm = o.xfrm.or_else(|| was.get(&o.id).copied());
        out.push(o);
    }
    slide.shapes = out;
    slide.layout = layout;
    Ok(())
}

fn set_layout(s: &mut Session, p: &Value) -> Result<Value> {
    let key = p.get("layout").cloned().ok_or_else(|| bad("slide.layout", "missing `layout`"))?;
    let targets = slides_param(s, p, "slide.layout")?;
    s.edit(|doc, sel| {
        let master = layout_master(doc, &targets, sel.slide);
        let layout = find_layout(doc, &key, master).ok_or_else(|| no_layout(doc, master, "slide.layout", &key))?;
        for i in &targets {
            apply_layout(doc, *i, layout)?;
            if let Some(page) = p.get("page") {
                if !doc.slides[*i].shapes.is_empty() {
                    return Err(bad("slide.layout", "compose on an empty slide; edit existing content by shape id"));
                }
                let shapes = super::components::compose(doc, layout, page, *i)?;
                Arc::make_mut(&mut doc.slides[*i]).shapes = shapes;
            }
        }
        sel.shapes.clear();
        sel.text = None;
        Ok(json!({"layout": layout_ref(doc, layout)}))
    })
}

fn reset(s: &mut Session, p: &Value) -> Result<Value> {
    let i = slide_param(s, p, "slide.reset")?;
    s.edit(|doc, sel| {
        let layout = doc.slides.get(i).map(|x| x.layout).unwrap_or_default();
        // Each placeholder that has a place in the layout is on it now, the others where they were.
        apply_layout(doc, i, layout)?;
        if let Some(sl) = doc.slides.get_mut(i) {
            let sl = Arc::make_mut(sl);
            sl.background = None;
            for sh in &mut sl.shapes {
                // An object kept as its file has it has no look of the layout's.
                if let Some(ph) = sh.ph.as_ref().filter(|_| !sh.is_kept()) {
                    if ph.kind.is_footer_kind() {
                        sh.xfrm = None;
                    }
                    if has_content(sh) || !matches!(sh.fill, Some(kition_slide_model::Fill::Picture(_))) {
                        sh.fill = None;
                    }
                    sh.line = None;
                    sh.effects = None;
                    sh.geom = Default::default();
                    sh.autofit_saved = None;
                    sh.autofit_input = None;
                    if let Some(t) = sh.text.as_mut() {
                        *t = TextBody { paragraphs: std::mem::take(&mut t.paragraphs), ..Default::default() };
                        for para in &mut t.paragraphs {
                            para.props = Default::default();
                            for r in &mut para.runs {
                                r.props = Default::default();
                            }
                        }
                    }
                }
            }
        }
        sel.shapes.clear();
        Ok(())
    })?;
    ok()
}

fn notes(s: &mut Session, p: &Value) -> Result<Value> {
    let i = slide_param(s, p, "slide.notes")?;
    let text = needed_text(p, "text", "slide.notes", "a string, the notes as plain text (\"\" clears them; a line break starts a paragraph)")?;
    let text = super::table::lines("slide.notes", text)?;
    s.edit(|doc, _| {
        if let Some(sl) = doc.slides.get_mut(i) {
            Arc::make_mut(sl).notes = TextBody::plain(&text);
        }
        Ok(())
    })?;
    ok()
}

fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    let i = slide_param(s, p, "slide.rename")?;
    let name = needed_text(p, "name", "slide.rename", "a string, the slide's name (\"\" clears it)")?.to_string();
    s.edit(|doc, _| {
        if let Some(sl) = doc.slides.get_mut(i) {
            Arc::make_mut(sl).name = name;
        }
        Ok(())
    })?;
    ok()
}

/// A section's id as reads list it: `section:<identity>`.
pub fn section_ref(section: &Section) -> String {
    format!("section:{}", section.identity)
}

/// The place (from 0) of the section `id` names (`"section:<identity>"`, as slide_inspect lists it).
fn section_param(s: &Session, p: &Value, cmd: &str) -> Result<usize> {
    if p.get("index").is_some_and(|v| !v.is_null()) {
        return Err(bad(cmd, "`index` is not a parameter: name the section by its id, `id` (\"section:<identity>\", as slide_inspect lists it)"));
    }
    let v = p
        .get("id")
        .filter(|v| !v.is_null())
        .ok_or_else(|| bad(cmd, "missing `id`: the section's id, \"section:<identity>\", as slide_inspect lists it"))?;
    let st = s.doc()?;
    v.as_str()
        .and_then(|text| text.strip_prefix("section:"))
        .and_then(|identity| st.doc.sections.iter().position(|section| !section.identity.is_empty() && section.identity == identity))
        .ok_or_else(|| {
            bad(cmd, format!("`id` is {v}: it names no section of this deck; a section's id is \"section:<identity>\", as slide_inspect lists it"))
        })
}

fn section_add(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("at").is_some_and(|v| !v.is_null()) {
        return Err(bad("section.add", "`at` is not a parameter: name the slide the section starts at by its id, `slide` (\"slide:<n>\")"));
    }
    let at = match p.get("slide").filter(|v| !v.is_null()) {
        None => s.doc()?.selection.slide,
        Some(v) => {
            let st = s.doc()?;
            slide_id_of(v).and_then(|id| st.doc.slide_index(id)).ok_or_else(|| {
                bad(
                    "section.add",
                    format!("`slide` is {v}: it names no slide of this deck; a slide's id is \"slide:<n>\", as slide_inspect lists it"),
                )
            })?
        }
    };
    let name = text_param(p, "name", "section.add", "a string, the section's name")?.unwrap_or("Untitled Section").to_string();
    s.edit(|doc, _| {
        let at = at.min(doc.slides.len().saturating_sub(1));
        let ids: Vec<SlideId> = doc.slides.iter().map(|x| x.id).collect();
        if doc.sections.is_empty() {
            // The slides before `at` go into a "Default Section".
            if at > 0 {
                doc.sections.push(Section {
                    identity: kition_slide_model::identity::fresh(),
                    name: "Default Section".into(),
                    slides: ids.get(..at).map(|x| x.to_vec()).unwrap_or_default(),
                });
            }
            doc.sections.push(Section {
                identity: kition_slide_model::identity::fresh(),
                name,
                slides: ids.get(at..).map(|x| x.to_vec()).unwrap_or_default(),
            });
        } else {
            let Some(start) = ids.get(at).copied() else { return Err(bad("section.add", "no slide")) };
            let si = doc.section_of(start).unwrap_or(0);
            let sec = doc.sections.get_mut(si).ok_or_else(|| bad("section.add", "no section"))?;
            let k = sec.slides.iter().position(|x| *x == start).unwrap_or(sec.slides.len());
            let tail = sec.slides.split_off(k);
            doc.sections.insert(si + 1, Section { identity: kition_slide_model::identity::fresh(), name, slides: tail });
            doc.sections.retain(|x| !x.slides.is_empty() || x.name != "Default Section");
        }
        // The new section's id (section.rename, section.remove and section.move take it).
        let index = ids.get(at).and_then(|start| doc.section_of(*start)).unwrap_or(doc.sections.len().saturating_sub(1));
        Ok(json!({"id": doc.sections.get(index).map(section_ref)}))
    })
}

fn section_rename(s: &mut Session, p: &Value) -> Result<Value> {
    let i = section_param(s, p, "section.rename")?;
    let name = needed_text(p, "name", "section.rename", "a string, the section's name")?.to_string();
    s.edit(|doc, _| {
        let sec = doc.sections.get_mut(i).ok_or_else(|| bad("section.rename", "no such section"))?;
        sec.name = name;
        Ok(())
    })?;
    ok()
}

fn section_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let i = section_param(s, p, "section.remove")?;
    let with_slides = bool_or(p, "slides", false);
    s.edit(|doc, sel| {
        if i >= doc.sections.len() {
            return Err(bad("section.remove", "no such section"));
        }
        let sec = doc.sections.remove(i);
        if with_slides {
            doc.slides.retain(|x| !sec.slides.contains(&x.id));
            sel.slide = sel.slide.min(doc.slides.len().saturating_sub(1));
        } else if let Some(prev) = i.checked_sub(1).and_then(|k| doc.sections.get_mut(k)) {
            prev.slides.extend(sec.slides);
        } else if let Some(next) = doc.sections.get_mut(0) {
            let mut v = sec.slides;
            v.append(&mut next.slides);
            next.slides = v;
        }
        Ok(())
    })?;
    ok()
}

fn section_remove_all(s: &mut Session, _p: &Value) -> Result<Value> {
    s.edit(|doc, _| {
        doc.sections.clear();
        Ok(())
    })?;
    ok()
}

fn section_move(s: &mut Session, p: &Value) -> Result<Value> {
    let i = section_param(s, p, "section.move")?;
    let to = position_param(p, "to", "section.move")?
        .ok_or_else(|| bad("section.move", "missing `to`: the position among the sections, counted from 1"))?;
    s.edit(|doc, _| {
        if i >= doc.sections.len() {
            return Err(bad("section.move", "no such section"));
        }
        let sec = doc.sections.remove(i);
        let to = to.min(doc.sections.len());
        doc.sections.insert(to, sec);
        // Reorder slides to follow sections.
        let order: Vec<SlideId> = doc.sections.iter().flat_map(|x| x.slides.iter().copied()).collect();
        doc.slides.sort_by_key(|x| order.iter().position(|o| *o == x.id).unwrap_or(usize::MAX));
        Ok(())
    })?;
    ok()
}

fn from_outline(s: &mut Session, p: &Value) -> Result<Value> {
    let text = needed_text(
        p,
        "text",
        "slide.fromOutline",
        "a string, the outline: a line for each slide's title, and under it its bullets, each indented by a tab",
    )?;
    s.edit(|doc, sel| {
        let before = doc.slides.len();
        let n = kition_slide_format::outline_to_slides(doc, text);
        // outline_to_slides appends; move them after the current slide.
        let at = (sel.slide + 1).min(before);
        let new: Vec<_> = doc.slides.drain(before..).collect();
        for (k, sl) in new.into_iter().enumerate() {
            doc.slides.insert(at + k, sl);
            show_footers(doc, at + k);
        }
        Ok(json!({"slides": n}))
    })
}
