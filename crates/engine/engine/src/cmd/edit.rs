//! Edit menu: undo/redo, clipboard, duplicate, delete, select all.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kdm_model::kition_kit::kdm::{OriginKind, UndoScope};
use kition_slide_geom::Vec2;
use kition_slide_model::text::{Hyperlink, TextBody, action_slide, slide_action};
use kition_slide_model::{Animation, Comment, KeptPart, MediaId, MediaItem, Shape, ShapeId, ShapeKind, Slide, SlideId};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(noundo "edit.undo", "Undo", ["Edit"], Some("Cmd+Z"), "{scope?: person|agent}", can_undo, undo),
        cmd!(noundo "edit.redo", "Redo", ["Edit"], Some("Cmd+Y"), "{scope?: person|agent}", can_redo, redo),
        cmd!("edit.cut", "Cut", ["Home", "Clipboard"], Some("Cmd+X"), "{scope?: slides, ids?, id? (one shape instead of ids)}", has_doc, cut),
        cmd!(noundo "edit.copy", "Copy", ["Home", "Clipboard"], Some("Cmd+C"), "{scope?: slides} → {text}", has_doc, copy),
        cmd!("edit.paste", "Paste", ["Home", "Clipboard"], Some("Cmd+V"), "{text?: plain text to paste, scope?: slides}", has_doc, paste),
        // Cmd+Shift+V is the Format Painter's Paste Formatting (format.rs); plain text pastes
        // with Cmd+Alt+Shift+V (both used to take Cmd+Shift+V, and this one won).
        cmd!("edit.pasteText", "Paste and Match Formatting", ["Edit"], Some("Cmd+Alt+Shift+V"), "{text?}", has_doc, paste_text),
        cmd!("edit.duplicate", "Duplicate", ["Edit"], Some("Cmd+D"), "{ids?}", has_selection, duplicate),
        cmd!(
            "edit.delete",
            "Delete",
            ["Edit"],
            Some("Delete"),
            "{ids?, id? (one shape instead of ids), scope?: slides, onSlide?: int (the slide the ids are on, from 1)}",
            has_doc,
            delete
        ),
        cmd!(noundo "edit.selectAll", "Select All", ["Edit"], Some("Cmd+A"), "{}", has_slide, select_all),
        cmd!(noundo "edit.deselectAll", "Deselect", [], Some("Escape"), "{}", has_doc, deselect),
        cmd!(noundo "edit.select", "Select Objects", [], None, "{ids?, id? (one shape instead of ids), add?: bool, toggle?: bool, onSlide?: int (the slide the ids are on, from 1)}", has_slide, select),
    ]
}

/// Undo or redo one step of a scope (engine contract 2 E14a, KitModel 1.1 M12a): `scope` names it
/// (`person` or `agent`), else the one the command runs for; a host's has none and is refused. The
/// step is that scope's last, which need not be on top: the other scope's later steps stay. On a
/// document with a KDM state, the KDM state steps back (or forward) the transactions the step took
/// in that scope and the document becomes its result, which keeps every collaborator's and the
/// other scope's edit since ([`crate::kdm_bridge`]). Without one, only a step on top can be taken:
/// its snapshot would lose the later steps. Answers the `label` of the step taken, `null` when
/// nothing it changed is left to change (an agent deleted the slide it renamed): the presentation
/// is as it was.
fn restore(s: &mut Session, redo: bool, p: &Value) -> Result<Value> {
    let agent = match str_param(p, "scope") {
        Some("agent") => true,
        Some("person") => false,
        Some(other) => return Err(crate::EngineError::Other(format!("`scope` is person or agent, not {other}"))),
        // A host's change is in nobody's history (KitModel M12a): it has no step to take back, and
        // the person's is not its to take unasked.
        None => match UndoScope::of(s.origin().kind) {
            Some(scope) => scope == UndoScope::Agent,
            None => {
                let (command, what) = if redo { ("edit.redo", "redo") } else { ("edit.undo", "undo") };
                return Err(bad(
                    command,
                    format!(
                        "a host's change (`origin: \"system\"`) is in no undo history, so it has nothing of its own to {what}; name whose step with `scope`, person or agent"
                    ),
                ));
            }
        },
    };
    let origin = s.origin();
    // A gesture of the same scope ends where it is, as the step on top: that is the one an undo
    // takes. One of the other scope goes on: an agent's undo leaves what the person is dragging.
    let gesture = s.doc()?.interaction.as_ref().map(|i| i.origin.clone());
    let beside = gesture.as_ref().is_some_and(|by| (by.kind == OriginKind::Agent) != agent);
    if let Some(by) = gesture.filter(|_| !beside) {
        let runs_as = std::mem::replace(&mut s.doc_mut()?.history.agent, agent);
        s.end_gesture();
        let st = s.doc_mut()?;
        st.history.agent = runs_as;
        st.sync_kdm(&by, false);
    }
    let st = s.doc_mut()?;
    st.sync_kdm(&origin, beside);
    let kdm_state = st.link_holds_kdm_state();
    let stack = if redo { &st.history.redo } else { &st.history.undo };
    let Some(index) = stack.iter().rposition(|e| e.agent == agent) else { return ok() };
    if index + 1 != stack.len() && !kdm_state {
        let whose = if agent { "the agent's" } else { "the person's" };
        return Err(crate::EngineError::Other(format!(
            "{whose} last step has later steps of the other scope on top of it, and this document has no KDM state to keep them: undo those first"
        )));
    }
    let label = st.step_history(index, !redo).map_err(|refusal| {
        let what = if redo { "redone" } else { "undone" };
        crate::EngineError::Other(format!("nothing was {what}: {refusal}"))
    })?;
    crate::clamp_selection(st);
    crate::kdm_bridge::clamp_text_and_cells(st);
    st.revision += 1;
    Ok(json!({"label": label}))
}

fn undo(s: &mut Session, p: &Value) -> Result<Value> {
    restore(s, false, p)
}
fn redo(s: &mut Session, p: &Value) -> Result<Value> {
    restore(s, true, p)
}

fn slides_scope(s: &Session, p: &Value) -> bool {
    str_param(p, "scope") == Some("slides")
        || s.active().is_some_and(|d| d.selection.shapes.is_empty() && d.selection.text.is_none() && !d.selection.slides.is_empty())
}

fn copy_inner(s: &mut Session, p: &Value) -> Result<String> {
    let st = s.doc()?;
    // Text selection.
    if let Some(t) = &st.selection.text {
        if t.is_range() {
            let body = super::text::body_of(st, t).cloned().unwrap_or_default();
            let (a, b) = t.ordered();
            let plain = kition_slide_model::edit::text_range(&body, a, b);
            let sliced = kition_slide_model::edit::slice(&body, a, b);
            s.clipboard = crate::Clipboard { text: Some(sliced), uid: st.uid, plain: plain.clone(), ..Default::default() };
            return Ok(plain);
        }
        return Ok(String::new());
    }
    if slides_scope(s, p) {
        let mut ids: Vec<SlideId> =
            if st.selection.slides.is_empty() { st.current_slide().map(|x| vec![x.id]).unwrap_or_default() } else { st.selection.slides.clone() };
        // In deck order, whatever order they were selected in: they paste as they were.
        ids.sort_by_key(|id| st.doc.slide_index(*id).unwrap_or(usize::MAX));
        let slides: Vec<Slide> = ids.iter().filter_map(|id| st.doc.slide(*id).cloned()).collect();
        let mut parts: Vec<KeptPart> = vec![];
        for part in slides
            .iter()
            .filter_map(|slide| slide.notes_page.as_deref())
            .flat_map(|page| kition_slide_pptx::notes_page::parts(&st.doc.kept_parts, page))
        {
            if !parts.iter().any(|had| had.name == part.name) {
                parts.push(part);
            }
        }
        let mut mids = kdm_model::media_named(&slides);
        mids.extend(parts.iter().map(|part| part.media));
        let media = st.doc.media.iter().filter(|m| mids.contains(&m.id)).cloned().collect();
        let plain = slides.iter().map(|x| x.title()).collect::<Vec<_>>().join("\n");
        s.clipboard = crate::Clipboard { slides, media, parts, uid: st.uid, plain: plain.clone(), ..Default::default() };
        return Ok(plain);
    }
    let shapes: Vec<Shape> = st
        .selection
        .shapes
        .iter()
        .filter_map(|id| {
            st.shape(*id).cloned().map(|mut sh| {
                if sh.xfrm.is_none() {
                    sh.xfrm = Some(xfrm_of(&st.doc, &st.selection, &sh));
                }
                sh
            })
        })
        .collect();
    // Their animations go with them, those of a group's members too.
    let slide = st.current_slide().filter(|_| st.selection.target == crate::Target::Slides);
    let mut copied = HashMap::new();
    kition_slide_model::walk(&shapes, &mut |shape, _| {
        copied.insert(shape.id, shape.id);
    });
    let animations = slide.map(|slide| copied_animations(&slide.animations, &copied, |_| true)).unwrap_or_default();
    let mids = kdm_model::media_named(&(&shapes, &animations));
    let media = st.doc.media.iter().filter(|m| mids.contains(&m.id)).cloned().collect();
    let plain = shapes.iter().filter_map(|x| x.text.as_ref().map(|t| t.text())).collect::<Vec<_>>().join("\n");
    let played_on = slide.map(|slide| slide.id);
    s.clipboard = crate::Clipboard { shapes, animations, played_on, media, uid: st.uid, plain: plain.clone(), ..Default::default() };
    Ok(plain)
}

fn copy(s: &mut Session, p: &Value) -> Result<Value> {
    let t = copy_inner(s, p)?;
    Ok(json!({"text": t}))
}

fn cut(s: &mut Session, p: &Value) -> Result<Value> {
    let t = if names_shapes(p) {
        let ids = targets(s, p)?;
        s.select(|_, sel| {
            sel.shapes = ids;
            sel.text = None;
            sel.cells = None;
        })?;
        copy_inner(s, &Value::Null)?
    } else {
        copy_inner(s, p)?
    };
    // What was copied goes: the slides when the copy took them (Cut's slide scope is still the
    // chosen slides when nothing is selected; Delete's is only `scope: "slides"`).
    let editing = s.doc().is_ok_and(|st| st.selection.text.is_some() || st.selection.cells.is_some());
    // Only a caret in the text: nothing was copied, and nothing goes (Delete would take the next
    // character).
    let caret_only = s.doc().is_ok_and(|st| st.selection.text.as_ref().is_some_and(|t| !t.is_range()));
    if !names_shapes(p) && caret_only {
        return Ok(json!({"text": t}));
    }
    if !names_shapes(p) && !editing && slides_scope(s, p) {
        delete(s, &json!({"scope": "slides"}))?;
    } else {
        delete(s, p)?;
    }
    s.clipboard.cut = true;
    Ok(json!({"text": t}))
}

/// A copy of a slide as a slide of its own, not yet in the deck: fresh ids, and what names its
/// shapes (animations and what starts them, the kept timing, comments) names the copies. Its comment
/// threads are its own too, but for one the deck keeps ([`kition_slide_model::SlideFile::orphans`]) of
/// a slide that was `cut` from it: that is the thread itself, with what was said since.
pub(crate) fn copy_slide(doc: &mut kition_slide_model::SlideFile, slide: &Slide, cut: bool) -> Slide {
    let mut copy = slide.clone();
    copy.id = doc.alloc_slide_id();
    copy.file_id = None;
    let map = reid(doc, &mut copy.shapes);
    let fresh = |id: ShapeId| map.get(&id).copied().unwrap_or(id);
    for animation in &mut copy.animations {
        animation.shape = fresh(animation.shape);
        animation.trigger = animation.trigger.map(fresh);
    }
    for target in copy.timing.iter_mut().flat_map(|timing| &mut timing.targets) {
        target.shape = fresh(target.shape);
    }
    for comment in &mut copy.comments {
        comment.shape = comment.shape.map(fresh);
        match doc.orphans.iter().position(|kept| cut && !kept.id.is_empty() && kept.id == comment.id) {
            Some(at) => {
                let kept = doc.orphans.remove(at);
                let placed = std::mem::take(comment);
                *comment = Comment { x: placed.x, y: placed.y, shape: placed.shape, range: placed.range, orphan: placed.orphan, ..kept };
            }
            None => {
                let ids = [&mut comment.id, &mut comment.head].into_iter().chain(comment.replies.iter_mut().map(|reply| &mut reply.id));
                ids.for_each(|id| *id = super::review::new_comment_id());
            }
        }
    }
    copy
}

/// The animations of the copies `copies` names by what each is a copy of, from `animations`. What a
/// click on a shape starts, a click on its copy starts; where the shape was not copied, a click on
/// itself, if `there` says it is on the copies' slide, and else they play in the slide's order.
pub(crate) fn copied_animations(animations: &[Animation], copies: &HashMap<ShapeId, ShapeId>, there: impl Fn(ShapeId) -> bool) -> Vec<Animation> {
    let copied = |a: &Animation| {
        let shape = *copies.get(&a.shape)?;
        let trigger = a.trigger.and_then(|trigger| copies.get(&trigger).copied().or_else(|| there(trigger).then_some(trigger)));
        Some(Animation { shape, trigger, ..a.clone() })
    };
    animations.iter().filter_map(copied).collect()
}

/// Gives the copies in `copies`, made on the slide being edited of shapes of the same slide, the
/// animations of those.
pub(crate) fn animate_copies(doc: &mut kition_slide_model::SlideFile, sel: &crate::Selection, copies: &HashMap<ShapeId, ShapeId>) {
    if sel.target == crate::Target::Slides
        && let Some(slide) = doc.slides.get_mut(sel.slide)
    {
        let animations = copied_animations(&slide.animations, copies, |_| true);
        if !animations.is_empty() {
            Arc::make_mut(slide).animations.extend(animations);
        }
    }
}

/// Give pasted shapes fresh ids (groups included) and map connector ends: the new id of each old
/// one.
pub(crate) fn reid(doc: &mut kition_slide_model::SlideFile, shapes: &mut [Shape]) -> HashMap<ShapeId, ShapeId> {
    let mut map = HashMap::new();
    fn rec(doc: &mut kition_slide_model::SlideFile, shapes: &mut [Shape], map: &mut HashMap<ShapeId, ShapeId>, depth: usize) {
        if depth > 64 {
            return;
        }
        for s in shapes {
            let fresh = ShapeId(doc.alloc_id());
            map.insert(s.id, fresh);
            s.id = fresh;
            s.identity.clear();
            if let Some(ch) = s.children_mut() {
                rec(doc, ch, map, depth + 1);
            }
        }
    }
    rec(doc, shapes, &mut map, 0);
    fn ends(shapes: &mut [Shape], map: &HashMap<ShapeId, ShapeId>, depth: usize) {
        if depth > 64 {
            return;
        }
        for shape in shapes {
            if let ShapeKind::Connector { start, end } = &mut shape.kind {
                for c in [start, end].into_iter().flatten() {
                    c.shape = map.get(&c.shape).copied().unwrap_or(c.shape);
                }
            }
            if let Some(children) = shape.children_mut() {
                ends(children, map, depth + 1);
            }
        }
    }
    ends(shapes, &map, 0);
    map
}

/// Puts the copied `media` into `doc`; the id each has there, where it is another: media ids are
/// one presentation's own, and another may use the same one for something else.
fn bring_media(doc: &mut kition_slide_model::SlideFile, media: &[MediaItem]) -> HashMap<MediaId, MediaId> {
    use kdm_model::asset::{awaited_hash, come_since, hash_of, same_bytes};
    let same = |a: &MediaItem, b: &MediaItem| a.link == b.link && same_bytes(&a.data, &b.data);
    // Bytes that had not come when it was copied may have come to `doc` since.
    let come_here =
        |here: &MediaItem, copied: &MediaItem| !here.data.is_empty() && awaited_hash(&copied.data).is_some_and(|hash| hash == hash_of(&here.data));
    let mut map = HashMap::new();
    for copied in media {
        // Or to another presentation open here; the item goes on waiting for them if not.
        let come = come_since(&copied.data).map(|data| MediaItem { data, ..copied.clone() });
        let item = come.as_ref().unwrap_or(copied);
        // Those pasted here before they came get them too.
        if !item.data.is_empty() && doc.media.iter().any(|here| here.data.is_empty()) {
            let hash = hash_of(&item.data);
            for here in doc.media.iter_mut().filter(|here| awaited_hash(&here.data).as_ref() == Some(&hash)) {
                here.data = item.data.clone();
            }
        }
        if doc.media(copied.id).is_some_and(|here| same(here, copied) || come_here(here, copied)) {
            continue;
        }
        let known = !item.data.is_empty() || item.link.is_some() || awaited_hash(&item.data).is_some();
        let held = known.then(|| doc.media.iter().find(|here| same(here, item)).map(|here| here.id)).flatten();
        let id = held.unwrap_or_else(|| {
            let id = MediaId(doc.alloc_id());
            doc.media.push(MediaItem { id, ..item.clone() });
            id
        });
        map.insert(copied.id, id);
    }
    map
}

/// What the links to slides of what is pasted go to: a slide's id is one presentation's own, and
/// another may use the same one for another slide.
struct Links {
    /// The slides of the presentation they were copied in, when that is this one.
    here: HashSet<SlideId>,
    /// The slides copied and their copies.
    copies: HashMap<SlideId, SlideId>,
    /// The slides copied by the number their file gives them, which a zoom kept from it names.
    numbers: HashMap<u32, SlideId>,
    /// The links left out, their slide being neither here nor pasted with them.
    lost: usize,
    /// The zooms that became their picture though their slide was pasted with them.
    pictures: usize,
}

impl Links {
    fn new(doc: &kition_slide_model::SlideFile, own: bool) -> Self {
        let here = if own { doc.slides.iter().map(|slide| slide.id).collect() } else { HashSet::new() };
        Self { here, copies: HashMap::new(), numbers: HashMap::new(), lost: 0, pictures: 0 }
    }

    /// A zoom from another presentation: the number it has for its slide is another slide's here. It
    /// goes where its link goes, and gets one when it has none; without its slide, or with a link of
    /// another kind, it goes nowhere and is its picture. In its own presentation it does so only when
    /// the slide it links to is gone: its number may be another slide's by then.
    fn zoom(&mut self, shape: &mut Shape) {
        let ShapeKind::Opaque { xml, .. } = &mut shape.kind else { return };
        let Some(number) = kition_slide_pptx::zoomed_slide(xml) else { return };
        let linked = shape.click.as_ref().map(|link| action_slide(&link.action));
        let own = !self.here.is_empty();
        if own && linked.flatten().is_none_or(|slide| self.here.contains(&slide)) {
            return;
        }
        let slide = match linked {
            None => self.numbers.get(&number).copied(),
            Some(slide) => slide.filter(|slide| self.copies.contains_key(slide)),
        };
        match slide {
            Some(slide) if linked.is_none() => {
                shape.click = Some(Hyperlink { action: slide_action(slide), tooltip: String::new(), highlight_click: false });
            }
            Some(_) => {}
            None => {
                if let Some(none) = kition_slide_pptx::zoom_to_none(xml) {
                    *xml = none;
                }
                // A link to a slide is counted where it is taken out.
                if number != 0 && linked.flatten().is_none() {
                    let there = self.numbers.contains_key(&number);
                    *(if there { &mut self.pictures } else { &mut self.lost }) += 1;
                }
            }
        }
    }

    fn link(&mut self, link: &mut Option<Hyperlink>) {
        let Some(slide) = link.as_ref().and_then(|link| action_slide(&link.action)) else { return };
        // `slide:0` is what a link to a deleted slide reads as: it went nowhere before.
        if slide.0 == 0 || self.here.contains(&slide) {
            return;
        }
        let Some(copy) = self.copies.get(&slide) else {
            *link = None;
            self.lost += 1;
            return;
        };
        if let Some(link) = link {
            link.action = slide_action(*copy);
        }
    }

    fn text(&mut self, body: &mut TextBody) {
        for paragraph in &mut body.paragraphs {
            for run in &mut paragraph.runs {
                self.link(&mut run.props.link);
            }
            self.link(&mut paragraph.end_props.link);
        }
        // What the text's own list levels give every paragraph of theirs.
        let levels = &mut body.list_style;
        for level in levels.default_level.iter_mut().map(|level| &mut **level).chain(levels.levels.iter_mut().flatten()) {
            self.link(&mut level.run.link);
        }
    }

    /// Those of `shapes`, of their text and of what they hold.
    fn shapes(&mut self, shapes: &mut [Shape], depth: usize) {
        if depth > 64 {
            return;
        }
        for shape in shapes {
            self.zoom(shape);
            self.link(&mut shape.click);
            self.link(&mut shape.hover);
            if let Some(text) = &mut shape.text {
                self.text(text);
            }
            if let ShapeKind::Table(table) = &mut shape.kind {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                    self.text(&mut cell.text);
                }
            }
            if let Some(children) = shape.children_mut() {
                self.shapes(children, depth + 1);
            }
        }
    }

    /// The `answer` of a paste, saying which links were left out, to the person too.
    fn said(&self, s: &mut Session, mut answer: Value) -> Value {
        let lost = match self.lost {
            0 => None,
            1 => Some("A link was left out: the slide it goes to is not in this presentation".to_owned()),
            n => Some(format!("{n} links were left out: the slides they go to are not in this presentation")),
        };
        let pictures = match self.pictures {
            0 => None,
            1 => Some("A slide zoom became a picture: it has a link of another kind, which it keeps".to_owned()),
            n => Some(format!("{n} slide zooms became pictures: they have links of another kind, which they keep")),
        };
        let warnings: Vec<String> = lost.into_iter().chain(pictures).collect();
        if !warnings.is_empty() {
            let warning = warnings.join(". ");
            s.ui_requests.push(crate::UiRequest::Message { text: warning.clone() });
            answer["warning"] = Value::String(warning);
        }
        answer
    }
}

/// The copied `slide` with the media it names as they are in `doc` (`media`, see [`bring_media`]),
/// and with the parts its notes page names.
fn brought(doc: &mut kition_slide_model::SlideFile, slide: &Slide, media: &HashMap<MediaId, MediaId>, parts: &[KeptPart]) -> Result<Slide> {
    let mut slide =
        kdm_model::slide_with_media(slide, media).ok_or_else(|| bad("edit.paste", "what was copied cannot be put into this presentation"))?;
    if let Some(page) = &slide.notes_page {
        let numbered: Vec<KeptPart> =
            parts.iter().map(|part| KeptPart { media: media.get(&part.media).copied().unwrap_or(part.media), ..part.clone() }).collect();
        let named = kition_slide_pptx::notes_page::parts(&numbered, page);
        slide.notes_page = Some(kition_slide_pptx::notes_page::bring(doc, page, &named));
    }
    Ok(slide)
}

fn paste(s: &mut Session, p: &Value) -> Result<Value> {
    // External plain text (from the system clipboard) wins when given and differs from ours.
    if let Some(t) = str_param(p, "text")
        && t != s.clipboard.plain
    {
        return paste_plain(s, t);
    }
    let editing = s.doc()?.selection.text.is_some();
    if editing {
        if let Some(mut body) = s.clipboard.text.clone() {
            let st = s.doc()?;
            let mut links = Links::new(&st.doc, st.uid == s.clipboard.uid);
            links.text(&mut body);
            let answer = super::text::paste_body(s, &body)?;
            return Ok(links.said(s, answer));
        }
        let plain = s.clipboard.plain.clone();
        return paste_plain(s, &plain);
    }
    let clip = s.clipboard.clone();
    let own = s.doc()?.uid == clip.uid;
    if !clip.slides.is_empty() {
        let at = s.doc()?.selection.slide + 1;
        let mut links = Links::new(&s.doc()?.doc, own);
        let answer = s.edit(|doc, sel| {
            let media = bring_media(doc, &clip.media);
            let mut pasted = vec![];
            for copied in &clip.slides {
                let sl = brought(doc, copied, &media, &clip.parts)?;
                let mut sl = copy_slide(doc, &sl, own && clip.cut);
                if doc.layout(sl.layout).is_none() {
                    sl.layout = doc.masters.first().and_then(|m| m.layouts.first()).map(|l| l.id).unwrap_or_default();
                }
                links.copies.insert(copied.id, sl.id);
                links.numbers.insert(copied.file_id.unwrap_or(copied.id.0), copied.id);
                pasted.push(sl);
            }
            let new_ids: Vec<SlideId> = pasted.iter().map(|slide| slide.id).collect();
            for (k, mut sl) in pasted.into_iter().enumerate() {
                links.shapes(&mut sl.shapes, 0);
                links.text(&mut sl.notes);
                let i = (at + k).min(doc.slides.len());
                doc.slides.insert(i, Arc::new(sl));
            }
            super::slide::include_in_section(doc, at, &new_ids);
            sel.slide = (at + new_ids.len()).saturating_sub(1).min(doc.slides.len().saturating_sub(1));
            sel.slides = new_ids.clone();
            sel.shapes.clear();
            Ok(json!({"ids": new_ids.iter().map(|id| super::inspect::slide_tool_id(*id)).collect::<Vec<_>>()}))
        })?;
        return Ok(links.said(s, answer));
    }
    if !clip.shapes.is_empty() {
        s.clipboard.pastes += 1;
        let off = s.prefs.duplicate_offset * s.clipboard.pastes as f64;
        // Pasting on another slide keeps the position; on the same slide it offsets.
        let same_slide = s.doc().ok().is_some_and(|d| clip.shapes.iter().any(|c| d.shape(c.id).is_some()));
        let off = if same_slide { off } else { 0.0 };
        let mut links = Links::new(&s.doc()?.doc, own);
        let answer = s.edit(|doc, sel| {
            let media = bring_media(doc, &clip.media);
            let copied = Slide { shapes: clip.shapes.clone(), animations: clip.animations.clone(), ..Default::default() };
            let Slide { mut shapes, animations, .. } = brought(doc, &copied, &media, &[])?;
            let copies = reid(doc, &mut shapes);
            links.shapes(&mut shapes, 0);
            for sh in &mut shapes {
                if let Some(x) = sh.xfrm.as_mut() {
                    x.x += off;
                    x.y += off;
                }
                // A pasted placeholder becomes a regular shape keeping its look.
                if sh.ph.is_some() && sel.target == crate::Target::Slides {
                    sh.ph = None;
                }
            }
            let ids: Vec<ShapeId> = shapes.iter().map(|x| x.id).collect();
            let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad("edit.paste", "no slide"))?;
            list.extend(shapes);
            if sel.target == crate::Target::Slides
                && let Some(slide) = doc.slides.get_mut(sel.slide)
            {
                let same = own && clip.played_on == Some(slide.id);
                let animations = copied_animations(&animations, &copies, |trigger| same && slide.shape(trigger).is_some());
                if !animations.is_empty() {
                    Arc::make_mut(slide).animations.extend(animations);
                }
            }
            sel.shapes = ids.clone();
            sel.text = None;
            Ok(json!({"ids": ids}))
        })?;
        return Ok(links.said(s, answer));
    }
    if !clip.plain.is_empty() {
        let t = clip.plain.clone();
        return paste_plain(s, &t);
    }
    ok()
}

fn paste_plain(s: &mut Session, text: &str) -> Result<Value> {
    if s.doc()?.selection.text.is_some() {
        // A copied object may have no words. Inserting an empty string would delete the selection.
        if text.is_empty() {
            return ok();
        }
        return super::text::insert_text(s, text, None);
    }
    // No text box being edited: a new text box with the text.
    let st = s.doc()?;
    let size = st.doc.slide_size;
    let frame = json!({"x": size.width * 0.25, "y": size.height * 0.4, "width": size.width * 0.5, "height": 40.0});
    s.execute("textBox.insert", &json!({"frame": frame, "text": text}))
}

fn paste_text(s: &mut Session, p: &Value) -> Result<Value> {
    let t = text_param(p, "text", "edit.pasteText", "a string, the plain text to paste (left out: the clipboard's)")?;
    let t = t.map(String::from).unwrap_or_else(|| s.clipboard.plain.clone());
    paste_plain(s, &t)
}

fn duplicate(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = targets(s, p)?;
    let person = !s.acts_as_agent();
    let off = if person { repeated_offset(s, &ids) } else { None };
    let off = off.unwrap_or_else(|| Vec2::new(s.prefs.duplicate_offset, s.prefs.duplicate_offset));
    let uid = s.doc()?.uid;
    let r = s.edit(|doc, sel| {
        let list = super::current_shapes(doc, sel).cloned().unwrap_or_default();
        let mut copies: Vec<Shape> = list.iter().filter(|x| ids.contains(&x.id)).cloned().collect();
        let boxes: Vec<_> = copies.iter().map(|c| xfrm_of(doc, sel, c)).collect();
        let map = reid(doc, &mut copies);
        for (c, b) in copies.iter_mut().zip(boxes) {
            let mut x = b;
            x.x += off.x;
            x.y += off.y;
            c.xfrm = Some(x);
            if sel.target == crate::Target::Slides {
                c.ph = None;
            }
            if !c.name.is_empty() {
                c.name = format!("{} copy", c.name.trim_end_matches(" copy"));
            }
        }
        let new_ids: Vec<ShapeId> = copies.iter().map(|c| c.id).collect();
        let shapes = crate::shapes_mut(doc, sel).ok_or_else(|| bad("edit.duplicate", "no slide"))?;
        shapes.extend(copies);
        animate_copies(doc, sel, &map);
        sel.shapes = new_ids.clone();
        Ok(json!({"ids": new_ids}))
    })?;
    if person {
        let copies: Vec<ShapeId> = r
            .get("ids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .filter_map(|id| u32::try_from(id).ok())
            .map(ShapeId)
            .collect();
        s.duplicated = (!copies.is_empty()).then_some(crate::Duplicated { uid, from: ids, copies });
    }
    Ok(r)
}

/// The offset of the person's last Duplicate when `ids` are its copies: how far the
/// first copy now is from the shape it was copied from.
fn repeated_offset(s: &Session, ids: &[ShapeId]) -> Option<Vec2> {
    let last = s.duplicated.as_ref()?;
    let st = s.doc().ok()?;
    if last.uid != st.uid || last.copies.as_slice() != ids {
        return None;
    }
    let (from, copy) = last.from.iter().zip(&last.copies).find_map(|(a, b)| Some((st.shape(*a)?, st.shape(*b)?)))?;
    let (a, b) = (xfrm_of(&st.doc, &st.selection, from), xfrm_of(&st.doc, &st.selection, copy));
    let off = Vec2::new(b.x - a.x, b.y - a.y);
    (off.x.is_finite() && off.y.is_finite()).then_some(off)
}

fn names_shapes(p: &Value) -> bool {
    p.get("ids").is_some() || p.get("id").is_some_and(|id| !id.is_null())
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    let named = names_shapes(p);
    if s.doc()?.selection.text.is_some() && !named {
        return super::text::delete_dir(s, "forward");
    }
    // Selected table cells lose their text; the table stays (as the Delete key does).
    if s.doc()?.selection.cells.is_some() && !named {
        return s.execute("table.clearCells", &json!({}));
    }
    // Slides only when asked for (the slide list asks): with nothing selected on the slide,
    // Delete deletes nothing, not the slide a slide change made the chosen one.
    if str_param(p, "scope") == Some("slides") && !named {
        return s.execute("slide.delete", &json!({}));
    }
    let ids = targets(s, p)?;
    if ids.is_empty() {
        return ok();
    }
    s.edit(|doc, sel| {
        let n = remove_from_slide(doc, sel, &ids)?;
        sel.text = None;
        Ok(json!({"deleted": n}))
    })
}

/// Takes the shapes `ids` off the slide (or master, or layout) being edited, with their animations,
/// and out of the selection. Answers how many shapes went.
pub(crate) fn remove_from_slide(doc: &mut kition_slide_model::SlideFile, sel: &mut crate::Selection, ids: &[ShapeId]) -> Result<usize> {
    let shapes = crate::shapes_mut(doc, sel).ok_or_else(|| bad("edit.delete", "no slide"))?;
    let n = remove_shapes(shapes, ids);
    // Animations of deleted shapes go too.
    if sel.target == crate::Target::Slides
        && let Some(sl) = doc.slides.get_mut(sel.slide)
    {
        Arc::make_mut(sl).animations.retain(|a| !ids.contains(&a.shape));
    }
    sel.shapes.retain(|i| !ids.contains(i));
    Ok(n)
}

/// Remove shapes by id anywhere in the tree; empty groups go too.
pub(crate) fn remove_shapes(shapes: &mut Vec<Shape>, ids: &[ShapeId]) -> usize {
    let before = count(shapes);
    fn rec(v: &mut Vec<Shape>, ids: &[ShapeId], depth: usize) {
        v.retain(|s| !ids.contains(&s.id));
        if depth > 64 {
            return;
        }
        for s in v.iter_mut() {
            if let Some(ch) = s.children_mut() {
                rec(ch, ids, depth + 1);
            }
        }
        v.retain(|s| !s.is_group() || !s.children().is_empty());
    }
    rec(shapes, ids, 0);
    before.saturating_sub(count(shapes))
}

fn count(v: &[Shape]) -> usize {
    let mut n = 0;
    kition_slide_model::walk(v, &mut |_, _| n += 1);
    n
}

fn select_all(s: &mut Session, _p: &Value) -> Result<Value> {
    if s.doc()?.selection.text.is_some() {
        return s.execute("text.selectAll", &json!({}));
    }
    s.select(|_, sel| {
        sel.text = None;
    })?;
    let ids: Vec<ShapeId> = s.doc()?.shapes().iter().filter(|x| !x.hidden && !x.locked).map(|x| x.id).collect();
    s.select(|_, sel| sel.shapes = ids.clone())?;
    Ok(json!({"ids": ids}))
}

fn deselect(s: &mut Session, _p: &Value) -> Result<Value> {
    s.painter = None;
    s.anim_painter = None;
    s.select(|_, sel| {
        if let Some(t) = sel.text.take() {
            // Esc while editing text selects the shape.
            if !t.notes {
                sel.shapes = vec![t.shape];
            }
        } else {
            sel.shapes.clear();
            sel.cells = None;
        }
    })?;
    ok()
}

fn select(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = match ids_param(p, "ids") {
        Some(ids) => ids,
        None => id_param(p, "id", "edit.select")?.map(|i| vec![i]).unwrap_or_default(),
    };
    let add = bool_or(p, "add", false);
    let toggle = bool_or(p, "toggle", false);
    let valid: Vec<ShapeId> = ids.into_iter().filter(|i| s.active().is_some_and(|d| d.shape(*i).is_some())).collect();
    s.select(|_, sel| {
        sel.text = None;
        sel.cells = None;
        if toggle {
            for i in &valid {
                if let Some(k) = sel.shapes.iter().position(|x| x == i) {
                    sel.shapes.remove(k);
                } else {
                    sel.shapes.push(*i);
                }
            }
        } else if add {
            for i in &valid {
                if !sel.shapes.contains(i) {
                    sel.shapes.push(*i);
                }
            }
        } else {
            sel.shapes = valid.clone();
        }
    })?;
    Ok(json!({"selected": s.doc()?.selection.shapes}))
}
