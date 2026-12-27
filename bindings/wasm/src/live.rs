//! Live editing in the editor (Kit UI protocol `live-editing`, `lease`, `presence`): the leases an
//! edit needs, what the person shares as presence, and where other people's selections, carets and
//! held objects are on the slide shown.
//!
//! Leases are a page-class host's scopes, JSON strings of durable KDM ids: `{"type":"page","page":P}`
//! holds a slide, layout or master and everything on it; `{"type":"object","page":P,"id":I}` holds
//! one thing on it. A page collides with the objects on it, objects collide by id. What an edit
//! needs is planned by running it on a copy of the document and comparing:
//!
//! - a shape it moves, resizes, restyles or deletes: the shape, by id on its slide; a shape inside
//!   a group also holds its place in each group around it (`tree:<group>` pages), and an edit of a
//!   group holds the group's own page, so a group and its members exclude each other while two
//!   members do not;
//! - stacking order changed, a shape deleted or moved to another group: that container's order
//!   (`order:<container>`);
//! - adding, duplicating, moving and deleting slides: the deck's slide order; deleting a slide (or
//!   a layout) also holds it as a page;
//! - a slide's own properties: one object per property (`<slide>#background`, `#transition`,
//!   `#layout`, `#timing`, `#props`), never the objects on it; a master's or layout's own
//!   properties likewise (`#props`), so the theme conflicts with nothing on the slides;
//! - an existing comment thread: the thread, which a comment command's `id` names whoever runs it;
//!   the deck's settings and sections: one object each;
//! - nothing for text: typing, the whole text of a shape, a table cell's text, the speaker notes
//!   and text formatting merge character by character, and adding a shape or a slide's content
//!   creates fresh objects nobody else can hold.
//!
//! Slides without a KDM state have no durable ids to name: an edit of them holds the whole document
//! (`*`).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use kdm_model::{BodyOwner, Ids};
use kition_kit::KitDocument;
use kition_kit::kdm::ObjectId;
use kition_kit::tools::{KitTools, PointerAction, ToolMods, ToolPointer};
use kition_slide_engine::cmd::xfrm_of;
use kition_slide_engine::{DocState, Target, TextSel};
use kition_slide_geom::Point;
use kition_slide_model::{Shape, ShapeId, ShapeKind, Slide, SlideFile};
use serde_json::{Value, json};

use crate::SlideDocument;

/// The page of what belongs to the deck as a whole (slide order, settings, sections).
const DECK: &str = "deck";

/// The scope that collides with every other: the whole document.
const WHOLE: &str = "*";

/// Commands that need no lease: they only enter, edit or leave text (whose characters merge), take
/// back the person's own steps, or save, open or close a file rather than edit the slides.
const NO_LEASE: &[&str] = &[
    "text.edit",
    "text.exit",
    "text.insert",
    "text.delete",
    "text.set",
    "edit.pasteText",
    "slide.notes",
    "edit.undo",
    "edit.redo",
    "file.save",
    "file.saveAs",
    "file.close",
    "file.new",
    "file.open",
    "file.openBytes",
    "file.recovery",
    "file.recovery.open",
    "file.recovery.save",
    "file.recovery.discard",
];

fn object(page: &str, id: &str) -> String {
    json!({ "type": "object", "page": page, "id": id }).to_string()
}

fn page(page: &str) -> String {
    json!({ "type": "page", "page": page }).to_string()
}

/// What a lease compares of a shape: everything but its text (which merges) and its members (each
/// compared on its own).
fn frame_of(shape: &Shape) -> Shape {
    let mut frame = shape.clone();
    frame.text = None;
    match &mut frame.kind {
        ShapeKind::Group { children, .. } => children.clear(),
        ShapeKind::Table(table) => {
            for row in &mut table.rows {
                for cell in &mut row.cells {
                    cell.text = Default::default();
                }
            }
        }
        _ => {}
    }
    frame
}

/// A shape where it is: itself, the group holding it (`None`: the slide), and every group around it.
type Placed<'a> = (&'a Shape, Option<ShapeId>, Vec<ShapeId>);

fn index<'a>(shapes: &'a [Shape], parent: Option<ShapeId>, around: &mut Vec<ShapeId>, out: &mut HashMap<ShapeId, Placed<'a>>, depth: usize) {
    if depth > 64 {
        return;
    }
    for shape in shapes {
        out.insert(shape.id, (shape, parent, around.clone()));
        if let ShapeKind::Group { children, .. } = &shape.kind {
            around.push(shape.id);
            index(children, Some(shape.id), around, out, depth + 1);
            around.pop();
        }
    }
}

/// The members of each container (`None`: the slide's top level), in order.
fn orders(shapes: &[Shape], container: Option<ShapeId>, out: &mut HashMap<Option<ShapeId>, Vec<ShapeId>>, depth: usize) {
    if depth > 64 {
        return;
    }
    out.insert(container, shapes.iter().map(|shape| shape.id).collect());
    for shape in shapes {
        if let ShapeKind::Group { children, .. } = &shape.kind {
            orders(children, Some(shape.id), out, depth + 1);
        }
    }
}

struct Plan<'a> {
    /// The objects of the slides' KDM state; `None` without one: what an edit changes has no name,
    /// so it holds the whole document.
    ids: Option<&'a Ids>,
    scopes: BTreeSet<String>,
}

impl Plan<'_> {
    fn shape_object(&self, owner: &ObjectId, id: ShapeId) -> Option<String> {
        self.ids?.shape(owner, id).map(|object| object.as_str().to_owned())
    }

    /// A shape being edited: itself on its slide, its place in each group around it, and, for a
    /// group, everything inside it.
    fn hold(&mut self, owner: &ObjectId, shape: &Shape, around: &[ShapeId]) {
        let Some(id) = self.shape_object(owner, shape.id) else { return };
        self.scopes.insert(object(owner.as_str(), &id));
        for group in around {
            if let Some(group) = self.shape_object(owner, *group) {
                self.scopes.insert(object(&format!("tree:{group}"), &id));
            }
        }
        if matches!(shape.kind, ShapeKind::Group { .. }) {
            self.scopes.insert(page(&format!("tree:{id}")));
        }
    }

    /// The order of a container's members: the slide's top level (`None`) or a group's.
    fn order(&mut self, owner: &ObjectId, container: Option<ShapeId>, around: &[ShapeId]) {
        let Some(holder) = container.map_or_else(|| Some(owner.as_str().to_owned()), |group| self.shape_object(owner, group)) else { return };
        let id = format!("order:{holder}");
        self.scopes.insert(object(owner.as_str(), &id));
        if container.is_some() {
            self.scopes.insert(object(&format!("tree:{holder}"), &id));
            for group in around {
                if let Some(group) = self.shape_object(owner, *group) {
                    self.scopes.insert(object(&format!("tree:{group}"), &id));
                }
            }
        }
    }

    fn shapes(&mut self, owner: &ObjectId, before: &[Shape], after: &[Shape]) {
        let (mut was, mut now) = (HashMap::new(), HashMap::new());
        index(before, None, &mut Vec::new(), &mut was, 0);
        index(after, None, &mut Vec::new(), &mut now, 0);
        let around_of = |placed: &HashMap<ShapeId, Placed<'_>>, group: Option<ShapeId>| -> Vec<ShapeId> {
            group.and_then(|g| placed.get(&g)).map(|(_, _, around)| around.clone()).unwrap_or_default()
        };
        for (id, (shape, parent, around)) in &was {
            match now.get(id) {
                None => {
                    self.hold(owner, shape, around);
                    self.order(owner, *parent, &around_of(&was, *parent));
                }
                Some((new, new_parent, _)) if new_parent != parent => {
                    self.hold(owner, shape, around);
                    self.order(owner, *parent, &around_of(&was, *parent));
                    self.order(owner, *new_parent, &around_of(&now, *new_parent));
                    if frame_of(shape) != frame_of(new) {
                        self.hold(owner, shape, around);
                    }
                }
                Some((new, _, _)) => {
                    if frame_of(shape) != frame_of(new) {
                        self.hold(owner, shape, around);
                    }
                }
            }
        }
        let (mut old_orders, mut new_orders) = (HashMap::new(), HashMap::new());
        orders(before, None, &mut old_orders, 0);
        orders(after, None, &mut new_orders, 0);
        for (container, members) in &old_orders {
            let Some(next) = new_orders.get(container) else { continue };
            let kept: Vec<_> = members.iter().filter(|id| next.contains(id)).collect();
            let still: Vec<_> = next.iter().filter(|id| members.contains(id)).collect();
            if kept != still {
                self.order(owner, *container, &around_of(&was, *container));
            }
        }
    }

    fn slide(&mut self, owner: &ObjectId, a: &Slide, b: &Slide) {
        let prop = |name: &str| object(owner.as_str(), &format!("{owner}#{name}"));
        if a.background != b.background {
            self.scopes.insert(prop("background"));
        }
        if a.transition != b.transition {
            self.scopes.insert(prop("transition"));
        }
        if a.layout != b.layout || a.show_master_shapes != b.show_master_shapes {
            self.scopes.insert(prop("layout"));
        }
        if a.animations != b.animations || a.timing != b.timing {
            self.scopes.insert(prop("timing"));
        }
        if a.name != b.name
            || a.hidden != b.hidden
            || a.tags != b.tags
            || a.raw_ext != b.raw_ext
            || a.notes_page != b.notes_page
            || a.file_id != b.file_id
        {
            self.scopes.insert(prop("props"));
        }
        for comment in &a.comments {
            if b.comments.iter().find(|c| c.id == comment.id) != Some(comment) {
                self.thread(owner.as_str(), &comment.id);
            }
        }
        self.shapes(owner, &a.shapes, &b.shapes);
    }

    /// The thread `id` of the slide `page` (of the deck: its slide is gone).
    fn thread(&mut self, page: &str, id: &str) {
        if let Some(thread) = self.ids.and_then(|ids| ids.comments_object(id)) {
            self.scopes.insert(object(page, thread.as_str()));
        }
    }

    /// The threads `ids` of `deck`, each where it is.
    fn threads(&mut self, deck: &SlideFile, ids: &[String]) {
        let Some(objects) = self.ids else {
            if !ids.is_empty() {
                self.scopes.insert(WHOLE.to_owned());
            }
            return;
        };
        for id in ids {
            let on = deck.slides.iter().find(|slide| slide.comments.iter().any(|c| c.id == *id));
            match on.map(|slide| objects.slides.object(slide.id)) {
                Some(Some(slide)) => self.thread(slide.as_str(), id),
                Some(None) => {}
                None => self.thread(DECK, id),
            }
        }
    }

    fn between(&mut self, before: &SlideFile, after: &SlideFile) {
        let Some(ids) = self.ids else {
            if before != after {
                self.scopes.insert(WHOLE.to_owned());
            }
            return;
        };
        for thread in &before.orphans {
            if after.orphans.iter().find(|c| c.id == thread.id) != Some(thread) {
                self.thread(DECK, &thread.id);
            }
        }
        let order = object(DECK, "order:slides");
        let kept: Vec<_> = before.slides.iter().map(|s| s.id).filter(|id| after.slides.iter().any(|s| s.id == *id)).collect();
        let still: Vec<_> = after.slides.iter().map(|s| s.id).filter(|id| before.slides.iter().any(|s| s.id == *id)).collect();
        if kept != still || kept.len() != before.slides.len() || still.len() != after.slides.len() {
            self.scopes.insert(order);
        }
        for slide in &before.slides {
            let Some(owner) = ids.slides.object(slide.id).cloned() else { continue };
            match after.slides.iter().find(|s| s.id == slide.id) {
                None => {
                    self.scopes.insert(page(owner.as_str()));
                }
                Some(next) if !Arc::ptr_eq(slide, next) => self.slide(&owner, slide, next),
                Some(_) => {}
            }
        }
        let masters = object(DECK, "order:masters");
        for master in &before.masters {
            let Some(owner) = ids.masters.object(master.id).cloned() else { continue };
            let Some(next) = after.masters.iter().find(|m| m.id == master.id) else {
                self.scopes.insert(page(owner.as_str()));
                self.scopes.insert(masters.clone());
                continue;
            };
            if Arc::ptr_eq(master, next) {
                continue;
            }
            let (mut a, mut b) = ((**master).clone(), (**next).clone());
            (a.shapes, a.layouts, b.shapes, b.layouts) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            if a != b {
                self.scopes.insert(object(owner.as_str(), &format!("{owner}#props")));
            }
            self.shapes(&owner, &master.shapes, &next.shapes);
            let layouts = object(owner.as_str(), &format!("order:{owner}"));
            let kept: Vec<_> = master.layouts.iter().map(|l| l.id).filter(|id| next.layouts.iter().any(|l| l.id == *id)).collect();
            let still: Vec<_> = next.layouts.iter().map(|l| l.id).filter(|id| master.layouts.iter().any(|l| l.id == *id)).collect();
            if kept != still || kept.len() != master.layouts.len() || still.len() != next.layouts.len() {
                self.scopes.insert(layouts);
            }
            for layout in &master.layouts {
                let Some(holder) = ids.layouts.object(layout.id).cloned() else { continue };
                let Some(changed) = next.layouts.iter().find(|l| l.id == layout.id) else {
                    self.scopes.insert(page(holder.as_str()));
                    continue;
                };
                let (mut a, mut b) = (layout.clone(), changed.clone());
                (a.shapes, b.shapes) = (Vec::new(), Vec::new());
                if a != b {
                    self.scopes.insert(object(holder.as_str(), &format!("{holder}#props")));
                }
                self.shapes(&holder, &layout.shapes, &changed.shapes);
            }
        }
        if before.masters.len() != after.masters.len() {
            self.scopes.insert(masters);
        }
        let settings = |deck: &SlideFile| {
            let mut deck = deck.clone();
            (deck.slides, deck.masters, deck.media, deck.sections) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            (deck.next_id, deck.view_props) = (0, None);
            deck
        };
        if settings(before) != settings(after) {
            self.scopes.insert(object(DECK, "deck#settings"));
        }
        if before.sections != after.sections {
            self.scopes.insert(object(DECK, "deck#sections"));
        }
    }
}

/// The slide, layout or master whose shapes the person edits, by its object.
fn owner(st: &DocState) -> Option<ObjectId> {
    let ids = st.kdm()?.model().ids();
    match st.selection.target {
        Target::Slides => ids.slides.object(st.doc.slides.get(st.selection.slide)?.id).cloned(),
        Target::Master { master } => ids.masters.object(st.doc.masters.get(master)?.id).cloned(),
        Target::Layout { master, layout } => ids.layouts.object(st.doc.masters.get(master)?.layouts.get(layout)?.id).cloned(),
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Value {
    json!({ "x": x, "y": y, "width": width, "height": height })
}

impl SlideDocument {
    /// A copy that runs an edit only to see what it would change ([`Session::planning_copy`]),
    /// with this view's canvas state, so pointer events land as they would here.
    pub(crate) fn planning(&self) -> Result<SlideDocument, String> {
        let mut copy = SlideDocument::from_session(self.session.planning_copy().map_err(|error| error.to_string())?);
        copy.single = self.single;
        copy.zoom = self.zoom;
        copy.gesture_slide = self.gesture_slide;
        copy.pointer_at = self.pointer_at;
        Ok(copy)
    }

    /// The leases (scope strings) an edit needs before it starts: `{command, params}` for a
    /// command, `{pointer}` for a pointer event of the engine tools, `{key, mods}` for a key, or
    /// `{}` for the selected shapes. Nothing is changed; an edit that would fail needs none. A
    /// comment command holds the threads it names whether or not the person may change them: who
    /// runs it (they, or an agent with comments of its own) is known only when it runs.
    pub fn collaboration_scopes(&self, request: &Value) -> Result<Vec<String>, String> {
        let st = self.state()?;
        let mut plan = Plan { ids: st.kdm().map(|kdm| kdm.model().ids()), scopes: BTreeSet::new() };
        let editing_text = st.selection.text.is_some();
        if let Some(command) = request.get("command").and_then(Value::as_str) {
            let mutates = kition_slide_engine::cmd::command_specs().iter().find(|spec| spec.id == command).is_none_or(crate::changes_document);
            if NO_LEASE.contains(&command) || !mutates {
                return Ok(Vec::new());
            }
            let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
            if command.starts_with("comment.") {
                plan.threads(&st.doc, &kition_slide_engine::cmd::review::threads_named(&st.doc, &params));
                return Ok(plan.scopes.into_iter().collect());
            }
            let mut copy = self.planning()?;
            if KitDocument::execute(&mut copy, command, params).is_err() {
                return Ok(Vec::new());
            }
            plan.between(&st.doc, &copy.state()?.doc);
        } else if let Some(key) = request.get("key").and_then(Value::as_str) {
            if editing_text {
                return Ok(Vec::new());
            }
            let mods: ToolMods = match request.get("mods") {
                Some(Value::String(text)) => serde_json::from_str(text).unwrap_or_default(),
                Some(value) => serde_json::from_value(value.clone()).unwrap_or_default(),
                None => ToolMods::default(),
            };
            let mut copy = self.planning()?;
            if copy.key(key, mods, self.zoom).is_err() {
                return Ok(Vec::new());
            }
            plan.between(&st.doc, &copy.state()?.doc);
        } else if let Some(pointer) = request.get("pointer") {
            let event: ToolPointer = serde_json::from_value(pointer.clone()).map_err(|error| format!("pointer: {error}"))?;
            let mut copy = self.planning()?;
            if copy.pointer(&event).is_err() {
                return Ok(Vec::new());
            }
            let next = copy.state()?;
            if matches!(event.action, PointerAction::Down) && next.selection.text.is_none() && copy.session.tool.dragging() {
                self.hold_selected(&mut plan, next);
            }
            // A gesture's release is compared with the document before the gesture began.
            let base = st.interaction.as_ref().map_or(&st.doc, |gesture| &gesture.doc);
            plan.between(base, &next.doc);
        } else {
            self.hold_selected(&mut plan, st);
        }
        Ok(plan.scopes.into_iter().collect())
    }

    /// The selected shapes of `st` (this document or a planning copy of it), held as an edit holds them.
    fn hold_selected(&self, plan: &mut Plan<'_>, st: &DocState) {
        if plan.ids.is_none() && !st.selection.shapes.is_empty() {
            plan.scopes.insert(WHOLE.to_owned());
        }
        let Some(holder) = self.state().ok().and_then(owner) else { return };
        let mut placed = HashMap::new();
        index(kition_slide_engine::shapes_of(&st.doc, &st.selection), None, &mut Vec::new(), &mut placed, 0);
        for id in &st.selection.shapes {
            if let Some((shape, _, around)) = placed.get(id) {
                plan.hold(&holder, shape, around);
            }
        }
    }

    /// What the person shares with the others (Kit UI protocol 7e): the selected shapes by object,
    /// the caret and the selected text by paragraph and character, and the slide shown.
    pub fn collaboration_presence(&self) -> Value {
        let (Ok(st), Some(kdm)) = (self.state(), self.session.kdm()) else { return json!({ "selection": [] }) };
        let ids = kdm.model().ids();
        let Some(holder) = owner(st) else { return json!({ "selection": [] }) };
        let selection: Vec<&str> = st.selection.shapes.iter().filter_map(|id| ids.shape(&holder, *id)).map(ObjectId::as_str).collect();
        let mut presence = json!({ "selection": selection });
        if st.selection.target == Target::Slides {
            presence["viewport"] = json!({ "slide": holder.as_str() });
        }
        if let Some(text) = &st.selection.text
            && let Some(paragraphs) = self.paragraphs_of(st, &holder, text)
        {
            let at = |(p, c): (usize, usize)| paragraphs.get(p).map(|object| json!({ "object": object.as_str(), "field": "text", "offset": c }));
            if let Some(caret) = at(text.caret) {
                presence["caret"] = caret.clone();
                if text.anchor != text.caret
                    && let Some(anchor) = at(text.anchor)
                {
                    presence["textRange"] = json!({ "anchor": anchor, "focus": caret });
                }
            }
        }
        presence
    }

    /// The paragraph objects of the text a selection edits.
    fn paragraphs_of(&self, st: &DocState, holder: &ObjectId, text: &TextSel) -> Option<Vec<ObjectId>> {
        let ids = st.kdm()?.model().ids();
        let body = if text.notes {
            BodyOwner::Notes(holder.clone())
        } else {
            let shape = ids.shape(holder, text.shape)?.clone();
            match text.cell {
                Some((row, col)) => {
                    let table = ids.table(&shape)?;
                    BodyOwner::Cell { table: table.table.clone(), row: table.rows.get(row)?.clone(), col: table.cols.get(col)?.clone() }
                }
                None => BodyOwner::Shape(shape),
            }
        };
        Some(ids.body(&body)?.paragraphs.clone())
    }

    /// The engine's own state in live editing, for the editor: what the person shares, whether a
    /// composition is under way, how often another writer removed the text being edited, and the
    /// person's undo steps.
    pub fn collaboration_state(&self) -> Value {
        let st = self.state().ok();
        json!({
            "presence": self.collaboration_presence(),
            "composing": st.is_some_and(DocState::composing),
            "removed": self.session.removed_edits,
            "undo": st.map_or(0, |st| st.history.undo.len()),
        })
    }

    /// Where `target` is on the slide shown, in slide points from its corner: an object id or a
    /// lease scope (a shape's box; the whole slide for its page), a caret (a line at it) or a text
    /// range (a box per line it covers). Nothing for what is not on the slide shown.
    pub fn collaboration_places(&self, target: &Value) -> Vec<Value> {
        let (Ok(st), Some(kdm)) = (self.state(), self.session.kdm()) else { return Vec::new() };
        let ids = kdm.model().ids();
        let Some(holder) = owner(st) else { return Vec::new() };
        if let Some(raw) = target.as_str() {
            let shape = |object: &str| -> Vec<Value> {
                let mut out = Vec::new();
                kition_slide_model::walk(kition_slide_engine::shapes_of(&st.doc, &st.selection), &mut |shape, _| {
                    if ids.shape(&holder, shape.id).is_some_and(|id| id.as_str() == object) {
                        let x = xfrm_of(&st.doc, &st.selection, shape);
                        out.push(rect(x.x, x.y, x.width, x.height));
                    }
                });
                out
            };
            let Ok(scope) = serde_json::from_str::<Value>(raw).map_err(drop).and_then(|v| if v.is_object() { Ok(v) } else { Err(()) }) else {
                return shape(raw);
            };
            let page_of = scope["page"].as_str().unwrap_or_default();
            return match scope["type"].as_str() {
                Some("page") if page_of == holder.as_str() => {
                    let (w, h) = self.slide_size();
                    vec![rect(0.0, 0.0, w, h)]
                }
                Some("page") => page_of.strip_prefix("tree:").map(shape).unwrap_or_default(),
                Some("object") => match scope["id"].as_str() {
                    Some(id) if !id.starts_with("order:") && !id.contains('#') => shape(id),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
        }
        let focus = target.get("focus").unwrap_or(target);
        let anchor = target.get("anchor").unwrap_or(focus);
        let (Some(object), Some(offset)) = (focus["object"].as_str(), focus["offset"].as_u64()) else { return Vec::new() };
        let Some(start) = anchor["object"].as_str().map(ObjectId::from_string) else { return Vec::new() };
        let Some((body, para)) = ids.paragraph(&ObjectId::from_string(object)) else { return Vec::new() };
        let Some((start_body, start_para)) = ids.paragraph(&start) else { return Vec::new() };
        if start_body != body {
            return Vec::new();
        }
        let (shape, cell) = match body {
            BodyOwner::Shape(shape) => (shape.clone(), None),
            BodyOwner::Cell { table, row, col } => {
                let Some((owner_shape, cells)) = ids.tables().find(|(_, t)| &t.table == table) else { return Vec::new() };
                let (Some(r), Some(c)) = (cells.rows.iter().position(|o| o == row), cells.cols.iter().position(|o| o == col)) else {
                    return Vec::new();
                };
                (owner_shape.clone(), Some((r, c)))
            }
            BodyOwner::Notes(_) => return Vec::new(),
        };
        let Some(local) = ids.shape_named(&holder, &shape) else { return Vec::new() };
        let to = |n: Option<u64>| n.and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        let text = TextSel { shape: local, anchor: (start_para, to(anchor["offset"].as_u64())), caret: (para, to(Some(offset))), cell, notes: false };
        let Some((layout, m)) = self.text_space(st, &text) else { return Vec::new() };
        let bounds = |points: [Point; 2]| {
            let (a, b) = (m * points[0], m * points[1]);
            let (x0, y0, x1, y1) = (a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
            rect(x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0))
        };
        let pos = |(para, ch): (usize, usize)| kition_slide_text::Pos { para, ch };
        if text.anchor == text.caret {
            let Some((x, top, bottom)) = layout.caret(pos(text.caret)) else { return Vec::new() };
            return vec![bounds([Point::new(x, top), Point::new(x, bottom)])];
        }
        layout
            .selection_rects(pos(text.anchor), pos(text.caret))
            .into_iter()
            .map(|r| bounds([Point::new(r.x0, r.y0), Point::new(r.x1, r.y1)]))
            .collect()
    }
    /// Where the text a comment anchor is on (`{ids, page?, range}`, as `comment.list` lists it or
    /// `comment.anchor` answers it) is on the slide shown, in slide points from its corner: a box per
    /// line it covers, from the slide's own layout of that text. Nothing for an anchor on no text,
    /// or on another slide.
    pub fn comment_text_places(&self, anchor: &Value) -> Vec<Value> {
        let Ok(st) = self.state() else { return Vec::new() };
        if st.selection.target != Target::Slides {
            return Vec::new();
        }
        let Ok(place) = kition_slide_engine::cmd::review::read_anchor(&self.session, "comment.place", anchor) else { return Vec::new() };
        let (Some(range), Some(shape)) = (place.range, place.shapes.first().copied()) else { return Vec::new() };
        if place.slide.is_some_and(|slide| slide != st.selection.slide) {
            return Vec::new();
        }
        let Some(body) = st.shape(shape).and_then(|sh| sh.text.as_ref()) else { return Vec::new() };
        let at = |n: usize| kition_slide_engine::cmd::review::position(body, n);
        let text = TextSel { shape, anchor: at(range.start), caret: at(range.end), cell: None, notes: false };
        if text.anchor == text.caret {
            return Vec::new();
        }
        let Some((layout, m)) = self.text_space(st, &text) else { return Vec::new() };
        let pos = |(para, ch): (usize, usize)| kition_slide_text::Pos { para, ch };
        layout
            .selection_rects(pos(text.anchor), pos(text.caret))
            .into_iter()
            .map(|r| {
                let (a, b) = (m * Point::new(r.x0, r.y0), m * Point::new(r.x1, r.y1));
                let (x0, y0, x1, y1) = (a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
                rect(x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0))
            })
            .collect()
    }
}
