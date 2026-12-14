//! The command bridge to each slide's KDM replica, the same
//! design as Kition Film's and Photo's.
//!
//! A document's replica ([`kdm_model::SlideSession`]) is its shared source of truth;
//! [`DocState::doc`] is the engine's own view of it. Commands, pointer gestures and keys run
//! exactly as before on the in-memory [`SlideFile`]; at the end of every top-level call
//! ([`Session::execute`], [`Session::pointer`], [`Session::key`], [`Session::type_text`]) the
//! bridge writes what changed since the replica last saw it ([`Link::synced`]) as one transaction
//! per new history step, found by [`crate::History::pushed`] (a counter, not the stack's length:
//! at the limit a push drops the oldest step). So nested commands, `fit_text_box`'s in-place
//! refit, `connect::reroute`, the panic guard's rollback and a revert are all replicated, each in
//! the transaction of the step they belong to. A live pointer interaction is written when it
//! commits, as the one step it is (an import in the middle of it writes it so far first; the
//! step then undoes every transaction it took).
//!
//! Undo is per person: each history step remembers how many replica undo steps it took
//! ([`crate::HistoryEntry::steps`]); undo and redo step the replica that many times and take the
//! replica's result (with every collaborator's edit since) as the document, not the engine's own
//! snapshot. A step the replica holds nothing of (`steps == 0`) leaves the document at the
//! replica's view. [`crate::Selection`], the clipboard, painters, tools, zoom and `media_status`
//! are this person's own: never written; after an import, undo or redo the selection follows its
//! slide by id and drops what vanished ([`follow_selection`]).
//!
//! A replica that refuses a write or an undo is left ([`Session::kdm_resets`]): the document keeps
//! working from its own history snapshots, and the next edit makes a fresh replica.

use std::sync::Arc;

use kdm_model::SlideSession;
use kdm_model::kition_kit::kdm::comment::is_comment_type;
use kdm_model::kition_kit::kdm::{Origin, OriginKind, UndoScope, Version};
use kdm_model::kition_kit::session::{Damage, MemoryBlobs};
use kition_slide_model::{ShapeKind, SlideFile};

use crate::{DocState, EngineError, Result, Selection, Session, Target};

/// Threads live beside the slides. Removing a slide from the deck can hide its
/// threads without changing a single comment object.
fn commented_slides(kdm: &SlideSession) -> impl Iterator<Item = &str> {
    kdm.slide_file()
        .slides
        .iter()
        .filter(|slide| !slide.comments.is_empty())
        .filter_map(|slide| kdm.model().ids().slides.object(slide.id).map(|id| id.as_str()))
}

/// The origin of the local person's commands (used when nothing else was set with
/// [`Session::execute_as`]/[`Session::set_origin`]).
pub fn local_person() -> Origin {
    Origin::person("person:local")
}

fn kdm_error(error: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("slide replica: {error}"))
}

fn no_replica(cause: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("the slide has no replica and none could be made: {cause}"))
}

/// The active document before a top-level call ([`Session::edit_mark`]).
pub(crate) struct EditMark {
    uid: u64,
    doc: Arc<SlideFile>,
    selection: Selection,
    pushed: u64,
    redo: Vec<crate::HistoryEntry>,
}

/// One document's bridge state.
#[derive(Debug)]
pub struct Link {
    /// The replica, made lazily (the first edit or passthrough); `None` again after a reset.
    pub(crate) kdm: Option<SlideSession>,
    /// The document as last written to (or read from) the replica.
    pub(crate) synced: Arc<SlideFile>,
    pub(crate) resets: u64,
    /// [`crate::History::pushed`] when the bridge last looked.
    pub(crate) mark: u64,
    /// Replica steps written for a live interaction before it committed (an import in the middle
    /// of it): they belong to the step the interaction pushes.
    pub(crate) pending: u32,
    /// The person may only comment ([`Session::set_comment_only`]): writes go through
    /// [`SlideSession::set_comment_only`].
    pub(crate) comment_only: bool,
    /// The edit running now is the next keystroke of a run of typing or nudges (`crate::keys`): it
    /// pushes no history step, and the next sync writes it into the top step's replica step
    /// ([`DocState::join_kdm`]). Cleared by that sync.
    pub(crate) join: bool,
}

impl Link {
    pub(crate) fn new(doc: &Arc<SlideFile>) -> Self {
        Self { kdm: None, synced: doc.clone(), resets: 0, mark: 0, pending: 0, comment_only: false, join: false }
    }
}

impl DocState {
    /// The document's replica, if it has made one.
    pub fn kdm(&self) -> Option<&SlideSession> {
        self.link.kdm.as_ref()
    }

    /// How many times the document left its replica (a write or undo the replica refused).
    pub fn kdm_resets(&self) -> u64 {
        self.link.resets
    }

    /// Writes what the document changed since the replica last saw it: one transaction per
    /// history step pushed since the last look; a change that pushed none belongs to the top step
    /// (a `system` one right after an undo, so the redo steps survive). A live interaction is left
    /// for its commit unless `force` (an import must not lose it).
    pub(crate) fn sync_kdm(&mut self, origin: &Origin, force: bool) {
        // Comments copied with a slide (or made without one) get their own ids before they are
        // written, so each is its own object (the write falls back to ids derived from content).
        if !self.doc.comment_ids_complete() {
            Arc::make_mut(&mut self.doc).fill_comment_ids(&mut crate::cmd::review::new_comment_id);
        }
        // What the replica takes is what the file stores: commands settle what they
        // change; this catches a change made outside `Session::edit` (a tool's gesture).
        if !Arc::ptr_eq(&self.link.synced, &self.doc) && self.interaction.is_none() {
            let mut doc = (*self.doc).clone();
            if crate::stored::settle(&mut doc, Some(&self.link.synced)) {
                self.doc = Arc::new(doc);
            }
        }
        let join = std::mem::take(&mut self.link.join);
        let pushed = self.history.pushed_since(self.link.mark);
        self.link.mark = self.history.pushed;
        if pushed.is_empty() && self.link.pending == 0 && Arc::ptr_eq(&self.link.synced, &self.doc) {
            return;
        }
        if pushed.is_empty() {
            if self.interaction.is_some() {
                if force && !Arc::ptr_eq(&self.link.synced, &self.doc) {
                    let after = self.doc.clone();
                    let steps = self.record_kdm(origin, &after).unwrap_or(0);
                    self.link.pending = self.link.pending.saturating_add(steps);
                }
                return;
            }
            let mut steps = std::mem::take(&mut self.link.pending);
            if !Arc::ptr_eq(&self.link.synced, &self.doc) {
                let after = self.doc.clone();
                if join {
                    steps = steps.saturating_add(self.join_kdm(origin, &after).unwrap_or(0));
                } else {
                    let origin = if self.history.redo.is_empty() { origin.clone() } else { Origin::system("view") };
                    steps = steps.saturating_add(self.record_kdm(&origin, &after).unwrap_or(0));
                }
            }
            if steps > 0
                && let Some(top) = self.history.undo.last_mut()
            {
                top.steps = top.steps.saturating_add(steps);
            }
        } else {
            let last = pushed.end.saturating_sub(1);
            // The steps are the scope of who ran them (a document opened during the call missed
            // [`Session::set_origin`]).
            let agent = origin.kind == OriginKind::Agent;
            for e in &mut self.history.undo[pushed.clone()] {
                e.agent = agent;
            }
            for i in pushed {
                let after = self.history.undo.get(i + 1).map(|e| e.doc.clone()).unwrap_or_else(|| self.doc.clone());
                // A gesture still under way keeps what it wrote so far for its own step (an edit of
                // another scope came in meanwhile, `Session::run_spec`).
                let mut steps = if i == last && self.interaction.is_none() { std::mem::take(&mut self.link.pending) } else { 0 };
                if !Arc::ptr_eq(&self.link.synced, &after) {
                    match self.record_kdm(origin, &after) {
                        Some(n) => steps = steps.saturating_add(n),
                        None => break,
                    }
                }
                if let Some(e) = self.history.undo.get_mut(i) {
                    e.steps = steps;
                }
            }
        }
        self.trim_kdm();
    }

    /// Writes `after` on top of the replica (made now, baselined on [`Link::synced`], if there is
    /// none) and answers the undo steps that took; `None` when the replica refused and was left.
    fn record_kdm(&mut self, origin: &Origin, after: &Arc<SlideFile>) -> Option<u32> {
        if self.link.kdm.is_none() {
            match SlideSession::create(&self.link.synced) {
                Ok(kdm) => self.link.kdm = Some(kdm),
                Err(error) => {
                    log::warn!("the slide can't be held in a replica: {error}");
                    self.link.synced = after.clone();
                    return Some(0);
                }
            }
        }
        let kdm = self.link.kdm.as_mut()?;
        kdm.set_comment_only(self.link.comment_only);
        match kdm.record(origin, after) {
            Ok(steps) => {
                self.link.synced = after.clone();
                Some(steps)
            }
            Err(error) => {
                log::warn!("the slide replica refused an edit: {error}");
                self.detach_kdm();
                None
            }
        }
    }

    /// Writes the next keystroke of a run (typing, deleting, nudging: `crate::keys`) into the
    /// replica step of the run's history step, the top one (`SlideSession::record_in_step`), so a
    /// run of any length is one replica step, as it is one history step. When the replica's newest
    /// change is not that step's (no replica yet, or it was left), the keystroke is a replica step
    /// of its own that the history step counts too: answers the replica steps it added.
    fn join_kdm(&mut self, origin: &Origin, after: &Arc<SlideFile>) -> Option<u32> {
        let scope = if origin.kind == OriginKind::Agent { UndoScope::Agent } else { UndoScope::Person };
        if let Some(kdm) = self.link.kdm.as_mut() {
            kdm.set_comment_only(self.link.comment_only);
            // Refused (the step is not the newest change) writes nothing: the keystroke is then
            // recorded as its own replica step below.
            if let Ok(kept) = kdm.record_in_step(scope, origin, after) {
                self.link.synced = after.clone();
                if kept.is_none()
                    && let Some(top) = self.history.undo.last_mut()
                {
                    // The run now changes nothing: the replica dropped its step.
                    top.steps = top.steps.saturating_sub(1);
                }
                return Some(0);
            }
        }
        self.record_kdm(origin, after)
    }

    /// [`DocState::record_kdm`] joining the top undo step of `scope` (`SlideSession::record_in_step`),
    /// right after the merge or restore that recorded it: answers the scope the step is in
    /// (`None` when it now changes nothing and was dropped), or `None` when the replica refused
    /// and was left.
    fn record_kdm_in(&mut self, scope: UndoScope, origin: &Origin, after: &Arc<SlideFile>) -> Option<Option<UndoScope>> {
        let kdm = self.link.kdm.as_mut()?;
        kdm.set_comment_only(self.link.comment_only);
        match kdm.record_in_step(scope, origin, after) {
            Ok(kept) => {
                self.link.synced = after.clone();
                Some(kept)
            }
            Err(error) => {
                log::warn!("the slide replica refused the repair after a merge: {error}");
                self.detach_kdm();
                None
            }
        }
    }

    /// The replica, made now from the current document if there is none yet (anything not
    /// written yet is written first; a live interaction stays for its commit). Answers why the
    /// document can't be held in one when it can't.
    pub(crate) fn ensure_kdm(&mut self, origin: &Origin, force: bool) -> std::result::Result<&mut SlideSession, String> {
        self.sync_kdm(origin, force);
        if self.link.kdm.is_none() {
            let kdm = SlideSession::create(&self.doc).map_err(|error| error.to_string())?;
            self.link.kdm = Some(kdm);
            self.link.synced = self.doc.clone();
        }
        self.link.kdm.as_mut().ok_or_else(|| "no replica".to_owned())
    }

    /// Leaves the replica: every step's replica steps were the dropped replica's, and a fresh
    /// one never holds them.
    fn detach_kdm(&mut self) {
        self.link.kdm = None;
        self.link.resets = self.link.resets.saturating_add(1);
        self.link.synced = self.doc.clone();
        self.link.pending = 0;
        for e in self.history.undo.iter_mut().chain(self.history.redo.iter_mut()) {
            e.steps = 0;
        }
    }

    /// Lets the replica forget the steps the history can no longer take, and their blobs.
    fn trim_kdm(&mut self) {
        let sum = |v: &[crate::HistoryEntry], agent: bool| v.iter().filter(|e| e.agent == agent).map(|e| e.steps as usize).sum::<usize>();
        // Changes written for a gesture under way are its own (the scope of who began it); else
        // they belong to the step on top, and so to its scope.
        let pending_agent = match &self.interaction {
            Some(interaction) => interaction.origin.kind == OriginKind::Agent,
            None => self.history.undo.last().is_some_and(|e| e.agent),
        };
        for (agent, scope) in [(false, UndoScope::Person), (true, UndoScope::Agent)] {
            let pending = if agent == pending_agent { self.link.pending as usize } else { 0 };
            let undo = sum(&self.history.undo, agent).saturating_add(pending);
            let redo = sum(&self.history.redo, agent);
            if let Some(kdm) = self.link.kdm.as_mut() {
                kdm.retain_steps_in(scope, undo, redo);
            }
        }
    }

    /// Whether the document is held in a replica now (undo of a step not on top needs one).
    pub(crate) fn link_holds_replica(&self) -> bool {
        self.link.kdm.is_some()
    }

    /// After undo or redo set the document to the step's own snapshot: steps the replica too and
    /// takes its view (with every collaborator's edit since) instead. `floor` is the document's
    /// id counter before, which the view never lowers.
    ///
    /// The step took `steps` replica steps. The replica passes over a step whose objects are gone
    /// since (say an agent deleted the slide a person's step renamed) and goes on to the one below
    /// in the same call (`UndoOutcome`): so one call may take fewer of this step's replica steps
    /// back than it took off the stack, or reach below it into the scope's next history step.
    /// What the calls took off is what the history step stands for: the history steps below whose
    /// replica steps went with it are taken into it (they leave their stack), and the step, now on
    /// the other stack, counts the replica steps the calls left there. A replica with nothing left
    /// to take stays as it is and the document takes its view; only a replica that refuses is left.
    pub(crate) fn step_kdm(&mut self, steps: u32, undo: bool, floor: u32, agent: bool) {
        let scope = if agent { UndoScope::Agent } else { UndoScope::Person };
        if steps > 0
            && let Some(kdm) = self.link.kdm.as_mut()
        {
            let want = steps as usize;
            let (mut consumed, mut made) = (0usize, 0u32);
            let mut refused = false;
            while consumed < want {
                match if undo { kdm.undo_in(scope) } else { kdm.redo_in(scope) } {
                    Ok((outcome, _)) if outcome.steps() == 0 => break,
                    Ok((outcome, _)) => {
                        consumed += outcome.steps();
                        made += u32::from(outcome.is_done());
                    }
                    Err(_) => {
                        refused = true;
                        break;
                    }
                }
            }
            if refused {
                self.detach_kdm();
                self.link.mark = self.history.pushed;
                return;
            }
            let (from, to) = if undo { (&mut self.history.undo, &mut self.history.redo) } else { (&mut self.history.redo, &mut self.history.undo) };
            if let Some(e) = to.iter_mut().rev().find(|e| e.agent == agent) {
                e.steps = made;
            }
            // Replica steps taken off beyond this step's own: the steps below in its scope.
            let mut beyond = consumed.saturating_sub(want);
            while beyond > 0 {
                let Some(i) = from.iter().rposition(|e| e.agent == agent && e.steps > 0) else { break };
                let below = from[i].steps as usize;
                if below <= beyond {
                    from.remove(i);
                    beyond -= below;
                } else {
                    from[i].steps -= beyond as u32;
                    beyond = 0;
                }
            }
        }
        if let Some(kdm) = self.link.kdm.as_ref() {
            self.doc = view_of(kdm, floor);
        }
        self.link.synced = self.doc.clone();
        self.repair_autofit(None);
        self.link.mark = self.history.pushed;
    }

    /// Persist merged text reflow as a non-undoable replica transaction. Read-only replicas
    /// retain their state; the layout layer validates receipts for their derived rendering.
    fn repair_autofit(&mut self, before: Option<&SlideFile>) {
        self.repair_autofit_as(before, &Origin::system("autofit"), None);
    }

    /// [`DocState::repair_autofit`] written as `origin`'s, joining the undo step of `step` when
    /// there is one (the repair after a merged draft or a restored version: the replica's newest
    /// change is that step, and its undo takes the repair back with it, to the exact state
    /// before). Answers the scope the step is in afterwards: `step`, or `None` when the repair
    /// took back all the merge did and the replica dropped the step.
    fn repair_autofit_as(&mut self, before: Option<&SlideFile>, origin: &Origin, step: Option<UndoScope>) -> Option<UndoScope> {
        if self.link.comment_only {
            return step;
        }
        let mut repaired = (*self.doc).clone();
        // Values others wrote (an agent's object-model batch) as the file stores them,
        // for what changed since `before` (a slide id two slides took is the replica's repair, a
        // draft that added a slide while the document did: each took the same next number).
        let settled = before.is_some_and(|before| crate::stored::settle_merged(&mut repaired, before));
        if !(crate::autofit::repair(&mut repaired) | settled) {
            return step;
        }
        let repaired = Arc::new(repaired);
        let kept = match step {
            Some(scope) => self.record_kdm_in(scope, origin, &repaired),
            None => self.record_kdm(origin, &repaired).map(|_| None),
        };
        if let Some(kept) = kept
            && let Some(kdm) = self.link.kdm.as_ref()
        {
            self.doc = view_of(kdm, self.doc.next_id);
            self.link.synced = self.doc.clone();
            return kept;
        }
        step
    }

    /// After an import: the document follows the replica, and the selection follows it.
    fn follow_kdm(&mut self) {
        self.follow_kdm_as(&Origin::system("autofit"), None);
    }

    /// [`DocState::follow_kdm`] with the repair written as `origin`'s, in the undo step of `step`
    /// ([`DocState::repair_autofit_as`]); answers the scope the step is in afterwards.
    fn follow_kdm_as(&mut self, origin: &Origin, step: Option<UndoScope>) -> Option<UndoScope> {
        let Some(kdm) = self.link.kdm.as_ref() else { return step };
        let before = self.doc.clone();
        self.doc = view_of(kdm, before.next_id);
        self.link.synced = self.doc.clone();
        let kept = self.repair_autofit_as(Some(&*before), origin, step);
        let mut selection = std::mem::take(&mut self.selection);
        follow_selection(&before, &mut selection, &self.doc);
        self.selection = selection;
        crate::clamp_selection(self);
        self.revision += 1;
        kept
    }
}

/// Whether every shape number `fresh` shares with `live` (on the same slide, master or layout)
/// names the same shape identity, and every identity both hold has the same number.
fn same_numbers(live: &SlideFile, fresh: &SlideFile) -> bool {
    use std::collections::HashMap;
    fn numbers(shapes: &[kition_slide_model::Shape]) -> (HashMap<u32, String>, HashMap<String, u32>) {
        let (mut by_number, mut by_identity) = (HashMap::new(), HashMap::new());
        kition_slide_model::walk(shapes, &mut |shape, _| {
            by_number.insert(shape.id.0, shape.identity.clone());
            if !shape.identity.is_empty() {
                by_identity.insert(shape.identity.clone(), shape.id.0);
            }
        });
        (by_number, by_identity)
    }
    let agree = |a: &[kition_slide_model::Shape], b: &[kition_slide_model::Shape]| {
        let ((a_numbers, a_identities), (b_numbers, b_identities)) = (numbers(a), numbers(b));
        a_numbers.iter().all(|(number, identity)| b_numbers.get(number).is_none_or(|other| other == identity))
            && a_identities.iter().all(|(identity, number)| b_identities.get(identity).is_none_or(|other| other == number))
    };
    let slides = fresh.slides.iter().all(|slide| live.slides.iter().find(|s| s.id == slide.id).is_none_or(|old| agree(&old.shapes, &slide.shapes)));
    let masters = fresh.masters.iter().all(|master| {
        live.masters.iter().find(|m| m.id == master.id).is_none_or(|old| {
            agree(&old.shapes, &master.shapes)
                && master
                    .layouts
                    .iter()
                    .all(|layout| old.layouts.iter().find(|l| l.id == layout.id).is_none_or(|was| agree(&was.shapes, &layout.shapes)))
        })
    });
    let layout_numbers = fresh.masters.iter().flat_map(|master| &master.layouts).all(|layout| {
        live.masters
            .iter()
            .flat_map(|master| &master.layouts)
            .all(|old| (old.id != layout.id || old.identity == layout.identity) && (old.identity != layout.identity || old.id == layout.id))
    });
    slides && masters && layout_numbers
}

/// Keep session-local part numbers when persisted layout identities prove identical ownership
/// and order. A changed layout set/order remains an explicit history-reread limitation.
fn retained_part_numbers(live: &SlideFile, fresh: &SlideFile) -> Option<SlideFile> {
    if live.masters.len() != fresh.masters.len() {
        return None;
    }
    let mut copy = fresh.clone();
    let mut layouts = std::collections::HashMap::new();
    for (old, new) in live.masters.iter().zip(&mut copy.masters) {
        if old.layouts.len() != new.layouts.len()
            || !old.layouts.iter().zip(&new.layouts).all(|(old, new)| !old.identity.is_empty() && old.identity == new.identity)
        {
            return None;
        }
        let new = Arc::make_mut(new);
        new.id = old.id;
        for (old, new) in old.layouts.iter().zip(&mut new.layouts) {
            layouts.insert(new.id, old.id);
            new.id = old.id;
        }
    }
    for slide in &mut copy.slides {
        let id = *layouts.get(&slide.layout)?;
        if slide.layout != id {
            Arc::make_mut(slide).layout = id;
        }
    }
    copy.next_id = copy.next_id.max(live.next_id);
    Some(retained_media_numbers(live, copy))
}

/// Media has no persisted identity, so a reread numbers it afresh. Keep the session's number of
/// each item whose part name, type, link and bytes are unchanged (paired one to one, in order);
/// recording a renumbered item would recreate its object and report an untouched picture as
/// changed. Changed media keeps the fresh number and reads as the change it is.
fn retained_media_numbers(live: &SlideFile, fresh: SlideFile) -> SlideFile {
    let mut used = vec![false; live.media.len()];
    let mut map = std::collections::HashMap::new();
    for item in &fresh.media {
        let same = |(at, old): &(usize, &kition_slide_model::MediaItem)| {
            !used[*at]
                && old.name == item.name
                && old.content_type == item.content_type
                && old.link == item.link
                && (Arc::ptr_eq(&old.data, &item.data) || old.data == item.data)
        };
        if let Some((at, old)) = live.media.iter().enumerate().find(same) {
            used[at] = true;
            if old.id != item.id {
                map.insert(item.id, old.id);
            }
        }
    }
    let mut numbers: Vec<_> = fresh.media.iter().map(|item| map.get(&item.id).copied().unwrap_or(item.id)).collect();
    numbers.sort_unstable();
    if map.is_empty() || numbers.windows(2).any(|pair| pair[0] == pair[1]) {
        return fresh;
    }
    kdm_model::renumber_media(&fresh, &map).unwrap_or(fresh)
}

/// What the person has selected, by object: engine numbers are this view's, and a live repair
/// can give the person's own new slide or shape another number when another writer's took it.
struct SelectedObjects {
    slide: Option<kdm_model::kition_kit::kdm::ObjectId>,
    shapes: Vec<Option<kdm_model::kition_kit::kdm::ObjectId>>,
    text: Option<kdm_model::kition_kit::kdm::ObjectId>,
    cells: Option<kdm_model::kition_kit::kdm::ObjectId>,
}

/// The object of the slide, layout or master whose shapes the person edits.
fn owner_of(st: &DocState) -> Option<kdm_model::kition_kit::kdm::ObjectId> {
    let ids = st.kdm()?.model().ids();
    match st.selection.target {
        Target::Slides => ids.slides.object(st.doc.slides.get(st.selection.slide)?.id).cloned(),
        Target::Master { master } => ids.masters.object(st.doc.masters.get(master)?.id).cloned(),
        Target::Layout { master, layout } => ids.layouts.object(st.doc.masters.get(master)?.layouts.get(layout)?.id).cloned(),
    }
}

fn selected_objects(st: &DocState) -> SelectedObjects {
    let owner = owner_of(st);
    let ids = st.kdm().map(|kdm| kdm.model().ids());
    let object = |id: kition_slide_model::ShapeId| Some(ids?.shape(owner.as_ref()?, id)?.clone());
    let slide = match st.selection.target {
        Target::Slides => owner.clone(),
        _ => None,
    };
    SelectedObjects {
        slide,
        shapes: st.selection.shapes.iter().map(|id| object(*id)).collect(),
        text: st.selection.text.as_ref().filter(|t| !t.notes).and_then(|t| object(t.shape)),
        cells: st.selection.cells.and_then(|(table, _, _)| object(table)),
    }
}

/// Puts the selection back on the objects it named before an ordered batch: the current slide,
/// the selected shapes, the shape whose text is edited and the table whose cells are selected, each
/// by its object under this view's numbers now. What another writer deleted is left out.
fn reselect(st: &mut DocState, before: &SelectedObjects) {
    let Some(ids) = st.kdm().map(|kdm| kdm.model().ids().clone()) else { return };
    if let Some(slide) = &before.slide
        && let Some(local) = ids.slides.local(slide)
        && let Some(index) = st.doc.slides.iter().position(|s| s.id == local)
    {
        st.selection.slide = index;
    }
    let Some(owner) = owner_of(st) else { return };
    let local = |object: &Option<kdm_model::kition_kit::kdm::ObjectId>, was: kition_slide_model::ShapeId| match object {
        Some(object) => ids.shape_named(&owner, object),
        None => Some(was),
    };
    let shapes = st.selection.shapes.clone();
    st.selection.shapes = shapes.iter().zip(&before.shapes).filter_map(|(was, object)| local(object, *was)).collect();
    if let Some(text) = st.selection.text.as_mut()
        && !text.notes
    {
        match local(&before.text, text.shape) {
            Some(id) => text.shape = id,
            None => st.selection.text = None,
        }
    }
    if let Some((table, a, b)) = st.selection.cells {
        st.selection.cells = local(&before.cells, table).map(|id| (id, a, b));
    }
    crate::clamp_selection(st);
}

/// The text a selection's caret is in, as characters with a newline between paragraphs.
fn edited_text(doc: &SlideFile, selection: &Selection, t: &crate::TextSel) -> Option<Vec<Vec<char>>> {
    let body = if t.notes {
        doc.slides.get(selection.slide).map(|slide| slide.notes.clone())?
    } else {
        let shape = kition_slide_model::find_shape(crate::shapes_of(doc, selection), t.shape)?;
        match (&shape.kind, t.cell) {
            (ShapeKind::Table(table), Some((r, c))) => table.cell(r, c)?.text.clone(),
            _ => shape.text.clone()?,
        }
    };
    Some(body.paragraphs.iter().map(|p| p.text().chars().collect()).collect())
}

/// Carries the caret and the selected text across another writer's typing in the same text: each
/// end keeps its place among the characters around it (data model L4: positions count Unicode
/// scalars), so the person types on where they were.
fn follow_text(st: &mut DocState, before: &SlideFile, before_selection: &Selection) {
    let (Some(was), Some(now)) = (before_selection.text.as_ref(), st.selection.text.clone()) else { return };
    let (Some(old), Some(new)) = (edited_text(before, before_selection, was), edited_text(&st.doc, &st.selection, &now)) else { return };
    if old == new {
        return;
    }
    let flat = |paragraphs: &[Vec<char>]| paragraphs.iter().map(|p| p.iter().collect::<String>()).collect::<Vec<_>>().join("\n");
    let offset = |paragraphs: &[Vec<char>], (p, c): (usize, usize)| {
        paragraphs.iter().take(p).map(|para| para.len() + 1).sum::<usize>() + c.min(paragraphs.get(p).map_or(0, Vec::len))
    };
    let place = |paragraphs: &[Vec<char>], mut at: usize| {
        for (index, para) in paragraphs.iter().enumerate() {
            if at <= para.len() {
                return (index, at);
            }
            at -= para.len() + 1;
        }
        let last = paragraphs.len().saturating_sub(1);
        (last, paragraphs.get(last).map_or(0, Vec::len))
    };
    let edits = kdm_model::kition_kit::session::diff_text(&flat(&old), &flat(&new));
    let shift = |end: (usize, usize)| {
        let mut at = offset(&old, end);
        for edit in edits.iter().rev() {
            if at < edit.index {
                continue;
            }
            at = at.saturating_sub(edit.delete).max(edit.index) + edit.insert.chars().count();
        }
        place(&new, at)
    };
    if let Some(text) = st.selection.text.as_mut() {
        text.anchor = shift(was.anchor);
        text.caret = shift(was.caret);
    }
}

/// The replica's view as the document, with an id counter never below `floor`.
fn view_of(kdm: &SlideSession, floor: u32) -> Arc<SlideFile> {
    let mut p = kdm.slide_file().clone();
    p.next_id = p.next_id.max(floor);
    crate::embedded_fonts::register(&p);
    Arc::new(p)
}

/// Moves `sel` (made on `before`) onto `after`: the current slide and the edited master or
/// layout by id (a removed one: the slide now in its place, or back to the slides), the caret and
/// table cells clamped to what the text and table now hold. [`crate::clamp_selection`] then drops
/// the shapes and slides that are gone.
pub(crate) fn follow_selection(before: &SlideFile, sel: &mut Selection, after: &SlideFile) {
    if let Some(id) = before.slides.get(sel.slide).map(|s| s.id) {
        sel.slide = after.slides.iter().position(|s| s.id == id).unwrap_or(sel.slide);
    }
    if after.slides.get(sel.slide).is_none() {
        sel.slide = after.slides.len().saturating_sub(1);
    }
    let master_index = |m: usize| before.masters.get(m).and_then(|old| after.masters.iter().position(|x| x.id == old.id));
    sel.target = match sel.target {
        Target::Slides => Target::Slides,
        Target::Master { master } => master_index(master).map_or(Target::Slides, |master| Target::Master { master }),
        Target::Layout { master, layout } => {
            let id = before.masters.get(master).and_then(|m| m.layouts.get(layout)).map(|l| l.id);
            let found = after.masters.iter().enumerate().find_map(|(mi, m)| m.layouts.iter().position(|l| Some(l.id) == id).map(|li| (mi, li)));
            found.map_or(Target::Slides, |(master, layout)| Target::Layout { master, layout })
        }
    };
    if sel.target != Target::Slides {
        sel.slides.clear();
    }
}

/// Clamps the caret and the selected table cells to what the document now holds (after an
/// import, undo or redo a collaborator's edit may have shortened them).
pub(crate) fn clamp_text_and_cells(st: &mut DocState) {
    if let Some(t) = st.selection.text.clone()
        && let Some((r, c)) = t.cell
        && let Some(ShapeKind::Table(table)) = st.shape(t.shape).map(|sh| &sh.kind)
        && let Some(owner) = table.cell_owner(r, c)
        && let Some(text) = st.selection.text.as_mut()
    {
        text.cell = Some(owner);
    }
    if let Some(t) = st.selection.text.clone() {
        match crate::cmd::text::body_of(st, &t) {
            Some(body) => {
                let clamp = |(p, c): (usize, usize)| {
                    let last = body.paragraphs.len().saturating_sub(1);
                    let p = p.min(last);
                    let len = body.paragraphs.get(p).map_or(0, |x| x.text().chars().count());
                    (p, c.min(len))
                };
                let (anchor, caret) = (clamp(t.anchor), clamp(t.caret));
                if let Some(text) = st.selection.text.as_mut() {
                    text.anchor = anchor;
                    text.caret = caret;
                }
            }
            None if t.cell.is_some() => st.selection.text = None,
            None => {}
        }
    }
    if let Some((id, a, b)) = st.selection.cells {
        let fits = match st.shape(id).map(|s| &s.kind) {
            Some(ShapeKind::Table(t)) => [a, b].iter().all(|(r, c)| t.cell(*r, *c).is_some()),
            _ => false,
        };
        if !fits {
            st.selection.cells = None;
        }
    }
}

impl Session {
    /// Who the running (or next) command acts for: the origin of [`Session::execute_as`], or the
    /// local person.
    pub fn origin(&self) -> Origin {
        self.origin.clone().unwrap_or_else(local_person)
    }

    /// Sets who the following commands act for (`None`: the local person); answers the previous
    /// setting, to put back.
    pub fn set_origin(&mut self, origin: Option<Origin>) -> Option<Origin> {
        let previous = std::mem::replace(&mut self.origin, origin);
        let agent = self.acts_as_agent();
        for st in &mut self.docs {
            st.history.agent = agent;
        }
        previous
    }

    /// Whether the running (or next) command is an agent's: its steps are the agent's undo scope.
    pub fn acts_as_agent(&self) -> bool {
        self.origin.as_ref().is_some_and(|origin| origin.kind == OriginKind::Agent)
    }

    /// [`Session::execute`] as `origin` (a person, an agent): the replica records the edit as
    /// theirs, and it undoes as this replica's own step.
    pub fn execute_as(&mut self, id: &str, params: &serde_json::Value, origin: &Origin) -> Result<serde_json::Value> {
        let previous = self.set_origin(Some(origin.clone()));
        let r = self.execute(id, params);
        self.set_origin(previous);
        r
    }

    /// The active document as a top-level call finds it, for [`Session::refuse_unheld_edit`].
    pub(crate) fn edit_mark(&self) -> Option<EditMark> {
        let st = self.active()?;
        Some(EditMark { uid: st.uid, doc: st.doc.clone(), selection: st.selection.clone(), pushed: st.history.pushed, redo: st.history.redo.clone() })
    }

    /// After a top-level call and its replication: a call that left the active document in a state
    /// no replica can hold (its replica refused the edit and a fresh one can't be made of it) is
    /// taken back, and the call fails saying why. Every later call reads and writes the document
    /// through its replica, so keeping such an edit would make each of them fail.
    pub(crate) fn refuse_unheld_edit(&mut self, id: &str, before: EditMark) -> Option<EngineError> {
        if self.planning {
            return None;
        }
        let origin = self.origin();
        let st = self.active_mut()?;
        if st.uid != before.uid || Arc::ptr_eq(&st.doc, &before.doc) || st.link.kdm.is_some() || st.interaction.is_some() {
            return None;
        }
        let cause = match st.ensure_kdm(&origin, false) {
            Ok(_) => return None,
            Err(cause) => cause,
        };
        log::warn!("`{id}` was taken back: the slide it made can't be held in a replica: {cause}");
        let pushed = usize::try_from(st.history.pushed.saturating_sub(before.pushed)).unwrap_or(usize::MAX);
        let keep = st.history.undo.len().saturating_sub(pushed);
        st.history.undo.truncate(keep);
        st.history.redo = before.redo;
        st.doc = before.doc;
        st.selection = before.selection;
        st.run = None;
        st.link.synced = st.doc.clone();
        st.link.pending = 0;
        st.link.join = false;
        st.link.mark = st.history.pushed;
        st.revision = st.revision.saturating_add(1);
        crate::clamp_selection(st);
        // The document as it was, in a replica of its own (the refused one was left).
        if let Err(error) = st.ensure_kdm(&origin, false) {
            log::warn!("the slide as it was can't be held in a replica either: {error}");
        }
        Some(EngineError::Internal(id.to_owned(), format!("the slide it would make can't be held in a replica: {cause}")))
    }

    /// After a top-level call: replicates every document's changes.
    pub(crate) fn sync_all_kdm(&mut self) {
        if self.depth != 0 || self.planning {
            return;
        }
        let origin = self.origin();
        for st in &mut self.docs {
            st.sync_kdm(&origin, false);
        }
    }

    /// The principal of a person who may only comment, if this one may ([`Session::set_comment_only`]).
    pub fn comment_only(&self) -> Option<&str> {
        self.comment_access.commenter.as_deref()
    }

    /// Lets the person only comment (`Some(principal)`: the Kit UI protocol's `document.comments`
    /// for a commenter), or edit again (`None`): see [`Session::comment_only`].
    pub fn set_comment_only(&mut self, me: Option<String>) {
        let on = me.is_some();
        let entering = on && self.comment_access.commenter != me;
        if entering {
            self.end_gesture();
            self.end_run();
            self.sync_all_kdm();
        }
        self.comment_access.commenter = me;
        for st in &mut self.docs {
            // A commenter can only undo their own review steps, never earlier edits
            // or the previous commenter's replies. Repeating setup keeps their history.
            if entering {
                st.history.undo.clear();
                st.history.redo.clear();
                st.link.mark = st.history.pushed;
                st.trim_kdm();
            }
            st.link.comment_only = on;
            if let Some(kdm) = st.link.kdm.as_mut() {
                kdm.set_comment_only(on);
            }
        }
    }

    pub fn file_comments_read_only(&self) -> bool {
        self.comment_access.file_comments_read_only
    }

    /// Commenters use the comment commands, which check authorship and supply their identity.
    pub fn model_write_refusal(&self, ty: &str) -> Option<&'static str> {
        if self.file_comments_read_only() && is_comment_type(ty) {
            Some("file comments are read-only")
        } else {
            self.comment_only().map(|_| "a commenter may only write through comment commands")
        }
    }

    /// Keep file comments read-only for this session. If protection starts after editing,
    /// retain ordinary edits up to the nearest change to the file's discussions.
    pub fn protect_file_comments(&mut self) {
        if self.file_comments_read_only() {
            return;
        }
        self.comment_access.file_comments_read_only = true;
        for st in &mut self.docs {
            for stack in [&mut st.history.undo, &mut st.history.redo] {
                if let Some(i) = stack.iter().rposition(|step| crate::cmd::review::file_comments_changed(&st.doc, &step.doc)) {
                    stack.drain(..=i);
                }
            }
            st.trim_kdm();
        }
    }

    /// The active document's replica, if it has made one (never makes one).
    pub fn kdm(&self) -> Option<&SlideSession> {
        self.active()?.kdm()
    }

    /// How many times the active document left its replica. Hosts watch this: the next edit's
    /// fresh replica is a new KDM document collaborators must join from its snapshot.
    pub fn kdm_resets(&self) -> u64 {
        self.active().map_or(0, DocState::kdm_resets)
    }

    /// The active document's KDM identity, `None` before it has made a replica.
    pub fn doc_id(&self) -> Option<String> {
        Some(self.kdm()?.doc_id().to_string())
    }

    /// The document id a `.pptx` of the active document carries (S7): the replica's, else the one
    /// the file was opened with (`opened`). A presentation opened from a file without one and not
    /// changed since carries none, so saving it unchanged adds no part to the file.
    fn saved_doc_id(&self, opened: Option<String>) -> Option<String> {
        let changed = self.doc().is_ok_and(|st| st.history.pushed > 0 || st.is_dirty());
        if opened.is_none() && !changed {
            return None;
        }
        self.doc_id().or(opened)
    }

    /// The active document as a file in `format` (`cmd::file::format_for_path`'s ids). A `.kslide`
    /// is the document's replica's content (made now if there is none yet), with the entries the
    /// file it was opened from had and this build does not know; a `.pptx` carries the replica's
    /// document id, else the one the file was opened with (S7).
    pub fn document_bytes(&mut self, format: &str) -> Result<Vec<u8>> {
        match format {
            "kslide" => {
                let extra = self.doc()?.kslide_extra.clone();
                let kdm = self.active_kdm(true)?;
                kdm_model::kslide::write(kdm.replica(), &extra).map_err(kdm_error)
            }
            "pptx" | "potx" | "ppsx" => {
                let mut doc = (*self.doc()?.doc).clone();
                doc.doc_id = self.saved_doc_id(doc.doc_id.take());
                crate::cmd::file::save_bytes(&doc, format)
            }
            _ => crate::cmd::file::save_bytes(&self.doc()?.doc, format),
        }
    }

    /// [`Session::document_bytes`] without making a replica: a `.kslide` is the replica's content
    /// when the document has one, else that of one made for it now (its object ids are new each
    /// time, so only a document with a replica saves the same bytes twice).
    pub fn document_bytes_now(&self, format: &str) -> Result<Vec<u8>> {
        let st = self.doc()?;
        match format {
            "kslide" => match st.kdm() {
                // The replica holds the document as it is (every call writes what it changed).
                Some(kdm) if Arc::ptr_eq(&st.link.synced, &st.doc) => kdm_model::kslide::write(kdm.replica(), &st.kslide_extra).map_err(kdm_error),
                // A change the replica has not taken yet (a gesture under way, a change made
                // outside a call): the document as it is, under the replica's id.
                Some(kdm) => {
                    let mut doc = (*st.doc).clone();
                    doc.doc_id = Some(kdm.doc_id().to_string());
                    crate::cmd::file::save_bytes(&doc, format)
                }
                None => crate::cmd::file::save_bytes(&st.doc, format),
            },
            "pptx" | "potx" | "ppsx" => {
                let mut doc = (*st.doc).clone();
                doc.doc_id = self.saved_doc_id(doc.doc_id.take());
                crate::cmd::file::save_bytes(&doc, format)
            }
            _ => crate::cmd::file::save_bytes(&st.doc, format),
        }
    }

    /// Opens a `.kslide` file as the document its content holds (same document id, same object
    /// ids), clean, and makes it active. Its media shows once the editor hands the bytes over (or
    /// some session of this process holds them).
    pub fn open_kslide(&mut self, name: &str, bytes: &[u8], path: Option<String>) -> Result<usize> {
        let file = kdm_model::kslide::read(bytes).map_err(kdm_error)?;
        let index = self.open_snapshot(&file.content, kdm_model::kslide::packed_media(&file.extra))?;
        let st = self.doc_mut()?;
        st.kslide_extra = file.extra;
        st.title = crate::cmd::file::document_stem(name).to_owned();
        st.path = path;
        Ok(index)
    }

    pub(crate) fn active_kdm(&mut self, force: bool) -> Result<&mut SlideSession> {
        let origin = self.origin();
        self.doc_mut()?.ensure_kdm(&origin, force).map_err(no_replica)
    }

    /// The active document's replica version.
    pub fn version(&mut self) -> Result<Version> {
        Ok(self.active_kdm(false)?.version())
    }

    /// The active document's replica as a snapshot, for a peer ([`Session::open_snapshot`]).
    pub fn snapshot(&mut self) -> Result<Vec<u8>> {
        self.active_kdm(false)?.snapshot().map_err(kdm_error)
    }

    /// SHA-256 of the active document's replicated state: equal on replicas that converged.
    pub fn state_hash(&mut self) -> Result<String> {
        self.active_kdm(false)?.state_hash().map_err(kdm_error)
    }

    /// The active document's changes since `since` (`Version::empty()` for all of them).
    pub fn export_changes(&mut self, since: &Version) -> Result<Vec<u8>> {
        self.active_kdm(false)?.export_changes(since).map_err(kdm_error)
    }

    /// The media bytes the active document's session holds by hash (the host's assets, handed
    /// over by the editor or read from a file), for the assets its replica references or an undo,
    /// redo or pending import can still need.
    pub fn blobs(&mut self) -> Result<MemoryBlobs> {
        Ok(self.active_kdm(false)?.blobs().clone())
    }

    /// Adds asset bytes by hash, read from the host's asset store: media a collaborator inserted
    /// (its change carried only the reference) is shown once its bytes arrive.
    pub fn add_blobs(&mut self, blobs: &MemoryBlobs) -> Result<()> {
        if self.active_kdm(false)?.add_blobs(blobs).map_err(kdm_error)? {
            // Media that arrived after its changes: the document takes the reloaded view.
            self.doc_mut()?.follow_kdm();
        }
        Ok(())
    }

    /// The hashes of the assets the active document's replica references whose bytes the engine
    /// was not given (the editor reads them from the host); empty without a replica (a file's
    /// bytes are the document's own).
    pub fn wanted_assets(&self) -> Vec<String> {
        self.kdm().map(SlideSession::missing_assets).unwrap_or_default()
    }

    /// The hashes of the assets the active document's replica references; empty without a
    /// replica.
    pub fn replica_assets(&self) -> Vec<String> {
        self.kdm().map(SlideSession::assets).unwrap_or_default()
    }

    /// Imports changes made on this document's line (an agent's object-model batch, stored
    /// changes; their blobs added first, [`Session::add_blobs`]). Local edits not written yet, a
    /// live drag included, are written first. Changes made before a live drag was written that way
    /// (an agent's batch read the document while the person dragged) no longer follow the
    /// replica's version: they are taken in as a draft's are (data model 6.6, rules D1 to D9),
    /// outside both undo histories, and the drag goes on. The document and its selection follow
    /// the replica; one whose view could not be loaded from it leaves it (a reset) rather than
    /// diff against it later.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        if let Some(request) = kdm_model::kition_kit::kdm::live_port::LiveRequest::from_import(bytes) {
            return self.import_live(request);
        }
        let base = self.active_kdm(false)?.version();
        let kdm = self.active_kdm(true)?;
        let gesture = kdm.version() != base;
        let before = kdm.version();
        let mut result = kdm.import_changes(bytes);
        if gesture
            && result.is_err()
            && kdm.version() == before
            && let Ok((_, damage)) = kdm.merge_changes(bytes, &Origin::new(OriginKind::Import, "import"))
        {
            result = Ok(damage);
        }
        let changed = kdm.version() != before;
        let follow = result.is_ok() || (changed && kdm.view_loaded());
        let st = self.doc_mut()?;
        if follow {
            st.follow_kdm();
            clamp_text_and_cells(st);
        } else if changed {
            st.detach_kdm();
        }
        st.trim_kdm();
        result.map_err(kdm_error)
    }

    /// An ordered live operation (Kit UI protocol `live-editing`, data model L1 to L9) the SDK
    /// routed through [`Session::import_changes`]. Local edits not written yet are written first, a
    /// pointer gesture under way included (it goes on). Starting makes the current document the
    /// save point: the personal history starts there, as the replica's does. Receiving another
    /// writer's batch keeps what the person is doing: the selection by object, the caret and the
    /// selected text by character across the other writer's typing, a gesture and a composition;
    /// a run of typing ends there. When the batch removed the text being edited, its editing and
    /// composition end and [`Session::removed_edits`] counts it for the editor to say so.
    fn import_live(&mut self, request: kdm_model::kition_kit::kdm::live_port::LiveRequest) -> Result<Damage> {
        use kdm_model::kition_kit::kdm::live_port::LiveRequest;
        let receive = matches!(request, LiveRequest::Receive(..));
        let start = matches!(request, LiveRequest::Start(..));
        if receive {
            self.end_run();
        }
        let kdm = self.active_kdm(true)?;
        let before_version = kdm.version();
        let objects = self.active().map(selected_objects);
        let kdm = self.active_kdm(true)?;
        let result = kdm.import_live(request);
        let changed = kdm.version() != before_version;
        let st = self.doc_mut()?;
        if start && result.is_ok() {
            st.history.undo.clear();
            st.history.redo.clear();
            st.link.mark = st.history.pushed;
        }
        if !changed {
            return result.map_err(kdm_error);
        }
        if result.is_err() && !st.kdm().is_some_and(SlideSession::view_loaded) {
            st.detach_kdm();
            return result.map_err(kdm_error);
        }
        let (before, before_selection) = (st.doc.clone(), st.selection.clone());
        let editing = st.selection.text.clone();
        st.follow_kdm();
        if let Some(objects) = objects {
            reselect(st, &objects);
        }
        follow_text(st, &before, &before_selection);
        clamp_text_and_cells(st);
        if editing.is_some() && st.selection.text.is_none() {
            st.preedit = None;
            self.removed_edits = self.removed_edits.saturating_add(1);
        }
        if let Ok(st) = self.doc_mut() {
            st.trim_kdm();
        }
        result.map_err(kdm_error)
    }

    /// Check the actual objects changed by local model writes and draft acceptance.
    /// Peer imports stay independent of the local user's role.
    pub fn check_model_changes(&mut self, bytes: &[u8]) -> Result<()> {
        if !self.file_comments_read_only() && self.comment_only().is_none() {
            return Ok(());
        }
        let kdm = self.active_kdm(false)?;
        let diff = kdm.compare_changes(bytes).map_err(kdm_error)?;
        let removed = diff
            .deleted
            .iter()
            .map(|object| &object.id)
            .chain(diff.moved.iter().filter(|object| object.to.is_none()).map(|object| &object.id))
            .map(String::as_str)
            .collect::<std::collections::HashSet<_>>();
        if !removed.is_empty() && commented_slides(kdm).any(|id| removed.contains(id) || removed.contains("slide-file")) {
            return Err(EngineError::Other("file comments are read-only".into()));
        }
        let types = diff.created.iter().chain(&diff.changed).chain(&diff.deleted).map(|object| &object.ty);
        if let Some(reason) = types.chain(diff.moved.iter().map(|object| &object.ty)).find_map(|ty| self.model_write_refusal(ty)) {
            return Err(EngineError::Other(reason.into()));
        }
        Ok(())
    }

    /// Takes a draft's changes (made on a replica forked from this one, `mergeChanges`) into the
    /// active document as one undo step of the **person** who accepts it, as a command's edit is,
    /// even when `origin` is the agent that made the draft (data model rule M12a: the host passes
    /// the draft's author as the origin, and the replica records the merge in the person's undo):
    /// local edits not written yet are written first, the document and its selection follow the
    /// replica, and the step undoes the whole draft. Add the draft's blobs first
    /// ([`Session::add_blobs`]). A refused merge changes nothing.
    /// Answers the undo scope the step went to (the replica's, `DraftMerge::scope`) and the damage.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        self.check_model_changes(bytes)?;
        self.take_in("Merge Draft", |kdm| kdm.merge_changes(bytes, origin))
    }

    /// Writes the state a snapshot holds (a checkpoint of this document, `replica/restore`) over
    /// the active document by object id, as one undo step of `origin`'s scope, taken in as a merged
    /// draft is ([`Session::merge_changes`]). Nothing changes when the states are equal.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage> {
        let protected = self.file_comments_read_only();
        self.take_in("Restore Version", |kdm| {
            let anchored = protected.then(|| commented_slides(kdm).map(str::to_owned).collect::<Vec<_>>());
            kdm.restore_state_checked(snapshot, origin, |now, then| {
                let Some(anchored) = anchored else { return Ok(()) };
                let slides = then.get("slide-file").and_then(|file| file["slides"].as_array());
                let detached = anchored.iter().any(|id| !then.contains_key(id) || slides.is_none_or(|list| !list.iter().any(|item| item == id)));
                if detached
                    || now.iter().chain(then).any(|(id, object)| object["$type"].as_str().is_some_and(is_comment_type) && now.get(id) != then.get(id))
                {
                    return Err(kdm_model::kition_kit::session::KitError::new("file comments are read-only"));
                }
                Ok(())
            })
        })
        .map(|(_, damage)| damage)
    }

    /// One transaction `write` makes on the active document's replica (the kit's repair in it),
    /// taken into the document as a command's step: the view follows the replica, and the history
    /// gets the step in the undo scope the replica recorded it in, when it recorded one.
    fn take_in(
        &mut self,
        label: &str,
        write: impl FnOnce(&mut SlideSession) -> kdm_model::kition_kit::session::Result<(Option<UndoScope>, Damage)>,
    ) -> Result<(Option<UndoScope>, Damage)> {
        if self.comment_only().is_some() {
            return Err(EngineError::Other("a commenter can only comment: a draft or an earlier version is not theirs to take in".into()));
        }
        let origin_now = self.origin();
        // A gesture under way ends where it is, as its own undo step below the one taken in; so
        // does a run of typing or nudges (the next keystroke is a step of its own).
        self.end_gesture();
        self.end_run();
        let st = self.doc_mut()?;
        st.sync_kdm(&origin_now, false);
        let kdm = self.active_kdm(true)?;
        let before_version = kdm.version();
        let result = write(&mut *kdm);
        let changed = kdm.version() != before_version;
        let follow = changed && (result.is_ok() || kdm.view_loaded());
        let st = self.doc_mut()?;
        let (before, selection) = (st.doc.clone(), st.selection.clone());
        let mut scope = result.as_ref().ok().and_then(|(scope, _)| *scope);
        let agent = scope == Some(UndoScope::Agent);
        if follow {
            // The engine's own repair after it (text reflowed:
            // what only the engine's view can see; the replica's repair and its read
            // repair are in the step already) joins the step (`Replica::transact_in_step`): one
            // replica step, whose undo takes both back, to the exact state before.
            let repair = if scope.is_some() {
                Origin::new(if agent { OriginKind::Agent } else { OriginKind::Person }, "repair")
            } else {
                Origin::system("autofit")
            };
            scope = st.follow_kdm_as(&repair, scope);
            clamp_text_and_cells(st);
        } else if changed {
            st.detach_kdm();
        }
        // The history gets a step (and its label) only when the replica kept one: a merge that,
        // with the repairs, changes nothing records none, and Undo stays the person's own.
        if follow && scope.is_some() {
            let previous = std::mem::replace(&mut st.history.agent, agent);
            st.history.push(crate::HistoryEntry { label: label.to_owned(), doc: before, selection, steps: 1, agent });
            st.history.agent = previous;
            // The step is written already: the bridge has nothing of it left to record.
            st.link.mark = st.history.pushed;
        }
        st.trim_kdm();
        result.map(|(_, damage)| (scope, damage)).map_err(kdm_error)
    }

    /// Reads the saved file again into the active document (kition-sdk session continuity on
    /// reread). `fresh` is the file as read now, `selection` the editor state the host restored
    /// on it.
    ///
    /// A document with no history takes the file as read, as opening it does: nothing is lost,
    /// and its objects get the identities the file gives them. One with history keeps it: what
    /// `fresh` holds is recorded onto the replica as one `import` transaction, outside both undo
    /// histories, and the document and its selection follow it, so undo still takes back this
    /// session's own steps and keeps the file's edit. That needs the file's numbers to name the
    /// shapes they named before (the replica pairs a shape by its number on its slide); after
    /// another program renumbered them (a shape's number now on another shape's identity), or in
    /// a comment-only session, `false`: nothing changed, and the host refuses the reread rather
    /// than drop the history. The document is clean afterwards.
    pub fn reread_file(&mut self, fresh: &SlideFile, selection: &Selection) -> Result<bool> {
        if self.comment_only().is_some() {
            return Ok(false);
        }
        let st = self.doc_mut()?;
        if st.interaction.is_some() {
            return Ok(false);
        }
        crate::embedded_fonts::register(fresh);
        if st.history.undo.is_empty() && st.history.redo.is_empty() {
            let comment_only = st.link.comment_only;
            st.doc = Arc::new(fresh.clone());
            st.saved_doc = st.doc.clone();
            st.link = Link::new(&st.doc);
            st.link.comment_only = comment_only;
            st.selection = selection.clone();
            crate::clamp_selection(st);
            clamp_text_and_cells(st);
            st.revision += 1;
            return Ok(true);
        }
        let Some(fresh) = retained_part_numbers(&st.doc, fresh) else { return Ok(false) };
        if !same_numbers(&st.doc, &fresh) {
            return Ok(false);
        }
        let kdm = self.active_kdm(true)?;
        let before = kdm.version();
        kdm.record(&Origin::new(OriginKind::Import, "file reread"), &fresh).map_err(kdm_error)?;
        let changed = kdm.version() != before;
        let st = self.doc_mut()?;
        if changed {
            st.follow_kdm();
            clamp_text_and_cells(st);
        }
        st.saved_doc = st.doc.clone();
        st.trim_kdm();
        Ok(true)
    }

    /// Opens another replica's snapshot (with the blobs it references) as a new document, a
    /// replica of the same KDM document under a fresh actor, and makes it active: clean, with an
    /// empty history.
    pub fn open_snapshot(&mut self, bytes: &[u8], blobs: MemoryBlobs) -> Result<usize> {
        let kdm = SlideSession::open_snapshot(bytes, blobs).map_err(kdm_error)?;
        let title = self.next_untitled();
        let mut st = DocState::new(kdm.slide_file().clone(), None, title);
        st.link.kdm = Some(kdm);
        st.link.comment_only = self.comment_only().is_some();
        st.repair_autofit(None);
        st.saved_doc = st.doc.clone();
        Ok(self.add_document(st))
    }

    /// [`Session::open_snapshot`] for a host that keeps a document's replica beside its saved
    /// file. The file is what the person saved: when `file` is not empty and the replica does not
    /// hold its content (id-blind), the file wins, recorded onto the replica as one `import`
    /// transaction (not an undo step) under the replica's own identity, so collaborators get it as
    /// ordinary changes. When it holds the file's content, the document is the file with its own
    /// ids (the replica stores no number for masters, layouts, their shapes or media, and a fresh
    /// read would number them anew): an unchanged save writes the very file. The document opens
    /// clean either way.
    pub fn open_with_replica(&mut self, file: &[u8], snapshot: &[u8], blobs: MemoryBlobs) -> Result<usize> {
        // A `.kslide` is replica content: the file holding the replica's very state is that replica,
        // nothing to record (its media bytes are the ones it packs, if any).
        if kdm_model::kslide::is_kslide(file) {
            let kept = kdm_model::kslide::read(file).map_err(kdm_error)?;
            let same = match (
                kdm_model::kslide::open(file, kdm_model::kition_kit::kdm::ActorId::random()),
                SlideSession::open_snapshot(snapshot, MemoryBlobs::default()),
            ) {
                (Ok(theirs), Ok(mine)) => mine.doc_id() == theirs.doc_id() && theirs.state_hash().ok() == mine.state_hash().ok(),
                _ => false,
            };
            if same {
                let mut blobs = blobs;
                for (hash, bytes) in kdm_model::kslide::packed_media(&kept.extra).0 {
                    blobs.0.entry(hash).or_insert(bytes);
                }
                let index = self.open_snapshot(snapshot, blobs)?;
                self.doc_mut()?.kslide_extra = kept.extra;
                return Ok(index);
            }
        }
        let loaded = if file.is_empty() { None } else { Some(kdm_model::decode("", file).map_err(kdm_error)?) };
        // The file brings the bytes of the assets its replica names (its media).
        let mut blobs = blobs;
        if let Some(slide_file) = &loaded {
            for (hash, bytes) in kdm_model::document_blobs(slide_file).0 {
                blobs.0.entry(hash).or_insert(bytes);
            }
        }
        let index = self.open_snapshot(snapshot, blobs)?;
        let st = self.doc_mut()?;
        if let Some(mut slide_file) = loaded {
            let kdm = st.link.kdm.as_mut().ok_or_else(|| no_replica("the replica opened is gone"))?;
            if kdm.holds(&slide_file).map_err(kdm_error)? {
                // As a file opens alone (`file.openBytes`): its values as the file stores them.
                crate::cmd::file::as_stored(&mut slide_file);
                if kdm.take_ids_of(&slide_file).map_err(kdm_error)? {
                    st.doc = Arc::new(slide_file);
                    st.saved_doc = st.doc.clone();
                    st.link.synced = st.doc.clone();
                    st.selection = Selection::default();
                }
            } else {
                kdm.record(&Origin::system("import"), &slide_file).map_err(kdm_error)?;
                slide_file.next_id = slide_file.next_id.max(st.doc.next_id);
                st.doc = Arc::new(slide_file);
                st.saved_doc = st.doc.clone();
                st.link.synced = st.doc.clone();
                st.selection = Selection::default();
            }
        }
        Ok(index)
    }
}
