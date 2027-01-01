//! The command bridge to each slide's KDM state, the same
//! design as Kition Film's and Photo's.
//!
//! A document's KDM state ([`kdm_model::SlideSession`]) is its shared source of truth;
//! [`DocState::doc`] is the engine's own view of it. Commands, pointer gestures and keys run
//! exactly as before on the in-memory [`SlideFile`]; at the end of every top-level call
//! ([`Session::execute`], [`Session::pointer`], [`Session::key`], [`Session::type_text`]) the
//! bridge writes what changed since the KDM state last saw it ([`Link::synced`]) as one transaction
//! per new history step, found by [`crate::History::pushed`] (a counter, not the stack's length:
//! at the limit a push drops the oldest step). So nested commands, `fit_text_box`'s in-place
//! refit, `connect::reroute`, the panic guard's rollback and a revert are all replicated, each in
//! the transaction of the step they belong to. A live pointer interaction is written when it
//! commits, as the one step it is (an import in the middle of it writes it so far first; the
//! parts are one KDM state step, [`SlideSession::record_grouped`], or a few when an agent's
//! command or the others' agreement ended one, [`GESTURE_STEPS`]).
//!
//! Undo is per person: each history step names its edit ([`crate::HistoryEntry::id`]), the KDM
//! state's steps name the edits they hold changes of ([`SlideSession::edits_in`]), and the history
//! counts its own from them ([`crate::HistoryEntry::steps`]) after everything that writes, undoes
//! or takes in: it holds the steps the KDM state can still take and no others, whatever became of
//! them (the KDM state keeps the newest hundred of each scope, none after an import that ends its
//! histories, and live editing cuts, joins and drops them). Undo and redo step the KDM state that
//! many times and take its result (with every collaborator's edit since) as the document, not the
//! engine's own snapshot; they take off the history the very steps the KDM state took off, those
//! with nothing left to change included. A gesture Escape gives up is taken back alone and is not
//! left to redo ([`SlideSession::take_back`]). An edit that changed nothing the KDM state keeps is a step
//! of the history alone ([`crate::HistoryEntry::idle`]) and leaves what can be redone.
//! [`crate::Selection`], the clipboard, painters, tools, zoom and `media_status`
//! are this person's own: never written; after an import, undo or redo the selection follows its
//! slide by id and drops what vanished ([`follow_selection`]).
//!
//! A KDM state that refuses a write is left ([`Session::kdm_resets`]): the next edit makes
//! a fresh one, which has no step to undo yet, and neither has the history. A command no KDM state can
//! hold the result of is taken back, and the document keeps the KDM state it had. An undo or a redo a
//! KDM state refuses fails and changes nothing.

use std::sync::Arc;

use kdm_model::kition_kit::kdm::{Origin, OriginKind, UndoOutcome, UndoScope, Version};
use kdm_model::kition_kit::session::Damage;
use kdm_model::{MemoryBlobs, SlideSession, TakenBack};
use kition_slide_model::{ShapeKind, SlideFile};

use crate::reach::Written;
use crate::{DocState, EngineError, Result, Selection, Session, Target};

/// The origin of the local person's commands (used when nothing else was set with
/// [`Session::execute_as`]/[`Session::set_origin`]).
pub fn local_person() -> Origin {
    Origin::person("person:local")
}

fn kdm_error(error: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("slide KDM state: {error}"))
}

fn no_kdm_state(cause: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("the slide has no KDM state and none could be made: {cause}"))
}

/// The active document before a top-level call ([`Session::edit_mark`]).
pub(crate) struct EditMark {
    uid: u64,
    doc: Arc<SlideFile>,
    selection: Selection,
    pushed: u64,
    redo: Vec<crate::HistoryEntry>,
}

/// Takes one step of a KDM state: the session, the scope, and whether it is an undo.
type StepIn<'a> = &'a mut dyn FnMut(&mut SlideSession, UndoScope, bool) -> kdm_model::kition_kit::session::Result<(UndoOutcome, Damage)>;

/// One document's bridge state.
#[derive(Debug)]
pub struct Link {
    /// The KDM state, made lazily (the first edit or passthrough); `None` again after a reset.
    pub(crate) kdm: Option<SlideSession>,
    /// The document as last written to (or read from) the KDM state.
    pub(crate) synced: Arc<SlideFile>,
    pub(crate) resets: u64,
    /// [`crate::History::pushed`] when the bridge last looked.
    pub(crate) mark: u64,
    /// KDM state steps written for a live interaction before it committed (an import in the middle
    /// of it), counted as the history's are: they are of the step the interaction pushes.
    pub(crate) pending: u32,
    /// The person may only comment ([`Session::set_comment_only`]): writes go through
    /// [`SlideSession::set_comment_only`].
    pub(crate) comment_only: bool,
    /// The edit running now is the next keystroke of a run of typing or nudges (`crate::keys`): it
    /// pushes no history step, and the next sync writes it into the top step's KDM state step
    /// ([`DocState::join_kdm`]). Cleared by that sync.
    pub(crate) join: bool,
    /// The KDM state just left because it refused an edit, for taking the edit back
    /// ([`Session::refuse_unheld_edit`]). Dropped by the next sync.
    left: Option<Left>,
}

/// A KDM state that refused an edit, as it was before it.
#[derive(Debug)]
struct Left {
    kdm: SlideSession,
    /// The document it holds.
    synced: Arc<SlideFile>,
}

/// The most KDM state steps a gesture under way is held in before they are made one again
/// ([`DocState::gather_gesture`]).
const GESTURE_STEPS: u32 = 8;

/// The undo scopes, each with whether it is the agents'.
const SCOPES: [(bool, UndoScope); 2] = [(false, UndoScope::Person), (true, UndoScope::Agent)];

impl Link {
    pub(crate) fn new(doc: &Arc<SlideFile>) -> Self {
        Self { kdm: None, synced: doc.clone(), resets: 0, mark: 0, pending: 0, comment_only: false, join: false, left: None }
    }
}

impl DocState {
    /// The document's KDM state, if it has made one.
    pub fn kdm(&self) -> Option<&SlideSession> {
        self.link.kdm.as_ref()
    }

    /// Whether the person, or the agents (`agent`), have a step to undo, or a gesture under way that
    /// changed something: an Undo ends it and takes it back.
    pub fn can_undo(&self, agent: bool) -> bool {
        self.history.undo.iter().any(|step| step.agent == agent)
            || self.interaction.as_ref().is_some_and(|i| (i.origin.kind == OriginKind::Agent) == agent && !Arc::ptr_eq(&i.doc, &self.doc))
    }

    /// How many times the document left its KDM state (a write or undo the KDM state refused).
    pub fn kdm_resets(&self) -> u64 {
        self.link.resets
    }

    /// Writes what the document changed since the KDM state last saw it: one transaction per
    /// history step pushed since the last look; a change that pushed none belongs to the top step
    /// (a `system` one right after an undo, so the redo steps survive). A live interaction is left
    /// for its commit unless `force` (an import must not lose it).
    pub(crate) fn sync_kdm(&mut self, origin: &Origin, force: bool) {
        // Comments copied with a slide (or made without one) get their own ids before they are
        // written, so each is its own object (the write falls back to ids derived from content).
        if !self.doc.comment_ids_complete() {
            Arc::make_mut(&mut self.doc).fill_comment_ids(&mut crate::cmd::review::new_comment_id);
        }
        // What the KDM state takes is what the file stores: commands settle what they
        // change; this catches a change made outside `Session::edit` (a tool's gesture).
        if !Arc::ptr_eq(&self.link.synced, &self.doc) && self.interaction.is_none() {
            let mut doc = (*self.doc).clone();
            if crate::stored::settle(&mut doc, Some(&self.link.synced)) {
                self.doc = Arc::new(doc);
            }
        }
        let join = std::mem::take(&mut self.link.join);
        self.link.left = None;
        let had_kdm = self.link.kdm.is_some();
        let pushed = self.history.pushed_since(self.link.mark);
        let new = pushed.len();
        self.link.mark = self.history.pushed;
        if pushed.is_empty() && self.link.pending == 0 && Arc::ptr_eq(&self.link.synced, &self.doc) {
            return;
        }
        if pushed.is_empty() {
            if let Some(interaction) = &self.interaction {
                if force && !Arc::ptr_eq(&self.link.synced, &self.doc) {
                    let (origin, after, id) = (interaction.origin.clone(), self.doc.clone(), interaction.id);
                    self.record_kdm(&origin, &after, true, id);
                    self.settle_history(had_kdm, new);
                    self.gather_gesture();
                }
                return;
            }
            if !Arc::ptr_eq(&self.link.synced, &self.doc) {
                let agent = origin.kind == OriginKind::Agent;
                let own = self.history.undo.iter().rev().find(|e| e.agent == agent).map_or(0, |e| e.id);
                let after = self.doc.clone();
                if join {
                    self.join_kdm(origin, &after, own);
                } else {
                    let origin = if self.history.redo.is_empty() { origin.clone() } else { Origin::system("view") };
                    self.record_kdm(&origin, &after, false, own);
                }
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
                // The rest of a gesture written in part goes into the same KDM state step; not while
                // it is still under way (an edit of another scope came in meanwhile,
                // `Session::run_spec`).
                let rest = i == last && self.interaction.is_none() && self.link.pending > 0;
                let id = self.history.undo.get(i).map_or(0, |e| e.id);
                if !Arc::ptr_eq(&self.link.synced, &after) && !self.record_kdm(origin, &after, rest, id) {
                    break;
                }
                self.note_idle(i, origin);
            }
        }
        if self.interaction.is_none()
            && let Some(kdm) = self.link.kdm.as_mut()
        {
            kdm.end_group();
        }
        self.settle_history(had_kdm, new);
    }

    /// Marks the history step at `at`, just written, that changed nothing the KDM state keeps
    /// ([`crate::HistoryEntry::idle`]). An edit that is nobody's to undo (the host's own) is no step.
    fn note_idle(&mut self, at: usize, origin: &Origin) {
        let (Some(scope), Some(kdm), Some(entry)) = (UndoScope::of(origin.kind), self.link.kdm.as_ref(), self.history.undo.get_mut(at)) else {
            return;
        };
        entry.idle = !kdm.edits_in(scope).0.iter().any(|edits| edits.contains(&entry.id));
    }

    /// Makes the KDM state steps a gesture under way is held in one again when they have become
    /// many ([`GESTURE_STEPS`]): each agent's command in the middle of it, and each time the others
    /// agree to what is written so far, ends one, and the KDM state keeps the newest hundred only.
    /// They are taken back and the gesture so far is written as one: the document, and what others
    /// changed, are as before.
    fn gather_gesture(&mut self) {
        if self.link.pending < GESTURE_STEPS || self.link.kdm.is_none() {
            return;
        }
        let Some(interaction) = self.interaction.take() else { return };
        let (after, selection) = (self.doc.clone(), self.selection.clone());
        let taken = self.take_back_edit(&interaction.origin, interaction.id);
        self.interaction = Some(interaction);
        if taken == TakenBack::Whole {
            self.write_gesture(&after);
            self.selection = selection;
        }
    }

    /// Writes the gesture under way, none of which is written, so far as `after`, the document with
    /// it.
    fn write_gesture(&mut self, after: &Arc<SlideFile>) {
        let Some((origin, id)) = self.interaction.as_ref().map(|i| (i.origin.clone(), i.id)) else { return };
        self.doc = after.clone();
        if self.link.kdm.is_some() {
            self.record_kdm(&origin, after, true, id);
            self.trim_kdm();
        }
    }

    /// Takes what the KDM state holds of the edit `id` of `origin`, the last of its scope, out of it
    /// for good ([`SlideSession::take_back`]): the document is the KDM state's view then, with what
    /// others changed since, and nothing of the edit is left to redo. That is [`TakenBack::Whole`]. It
    /// is all or nothing: [`TakenBack::Refused`] leaves the document, and the edit in the KDM state,
    /// as they are, and so does [`TakenBack::Unwritten`] the document.
    fn take_back_edit(&mut self, origin: &Origin, id: u64) -> TakenBack {
        // The view never lowers the document's id counter.
        let floor = self.doc.next_id;
        let scope = if origin.kind == OriginKind::Agent { UndoScope::Agent } else { UndoScope::Person };
        let Some(kdm) = self.link.kdm.as_mut() else { return TakenBack::Unwritten };
        match kdm.take_back(scope, id) {
            Ok(TakenBack::Whole) => {}
            Ok(TakenBack::InPart) => {
                // What was taken back is written again.
                self.link.synced = view_of(kdm, floor);
                let after = self.doc.clone();
                self.record_kdm(origin, &after, true, id);
                return TakenBack::Refused;
            }
            Ok(kept) => return kept,
            Err(error) => {
                log::warn!("the slide KDM state refused to take an edit back: {error}");
                self.detach_kdm();
                return TakenBack::Refused;
            }
        }
        self.doc = view_of(kdm, floor);
        self.link.synced = self.doc.clone();
        self.repair_autofit(None);
        self.link.mark = self.history.pushed;
        self.trim_kdm();
        TakenBack::Whole
    }

    /// The number of the person's last undo step ([`crate::HistoryEntry::number`]); 0 when they have
    /// none.
    pub fn undo_step(&self) -> u64 {
        self.history.undo.iter().rev().find(|step| !step.agent).map_or(0, |step| step.number)
    }

    /// Takes back the person's last step when its number is `step` ([`DocState::undo_step`]) and
    /// forgets it: that step alone, not left to redo, with the selection it began with. What others
    /// changed since stays. Answers whether it did: not when the last step is another one, nor in
    /// the middle of a gesture, whose step it is not.
    pub(crate) fn take_back_step(&mut self, step: u64, origin: &Origin) -> bool {
        if step == 0 || self.interaction.is_some() || self.undo_step() != step {
            return false;
        }
        self.sync_kdm(origin, false);
        let Some(at) = self.history.undo.iter().rposition(|entry| !entry.agent && entry.number == step) else { return false };
        let mut entry = self.history.undo.remove(at);
        let (on_top, before) = (at == self.history.undo.len(), self.doc.clone());
        // The steps that became one with it are steps of their own again.
        let within = entry.within.len();
        drop(self.history.undo.splice(at..at, entry.within.iter().cloned()));
        let taken = if entry.steps > 0 {
            self.take_back_edit(&local_person(), entry.id) == TakenBack::Whole
        } else if on_top && !entry.idle && self.link.kdm.is_none() {
            // Nothing but the step's own copy tells what was there before it.
            self.doc = entry.doc.clone();
            self.link.synced = self.doc.clone();
            true
        } else {
            entry.idle
        };
        if !taken {
            if self.link.kdm.is_none() {
                entry.steps = 0;
            }
            drop(self.history.undo.splice(at..at + within, [entry]));
            self.trim_kdm();
            return false;
        }
        if !on_top {
            self.part_steps();
        }
        let reference = if on_top { entry.doc } else { before };
        self.still_saved(&reference);
        if on_top {
            self.selection = entry.selection;
        }
        follow_selection(&reference, &mut self.selection, &self.doc);
        crate::clamp_selection(self);
        clamp_text_and_cells(self);
        self.link.mark = self.history.pushed;
        self.trim_kdm();
        self.revision += 1;
        true
    }

    /// After a sync: the history holds what the KDM state can take. A KDM state made by it (not
    /// `had_kdm`) knows only the `new` steps written into it, not those of one left before.
    fn settle_history(&mut self, had_kdm: bool, new: usize) {
        if !had_kdm && self.link.kdm.is_some() {
            let older = self.history.undo.len().saturating_sub(new);
            self.history.undo.drain(..older);
            self.history.redo.clear();
            self.history.cleared.clear();
        }
        self.trim_kdm();
    }

    /// Writes `after` on top of the KDM state (made now, baselined on [`Link::synced`], if there is
    /// none) as part of `edit` ([`crate::HistoryEntry::id`]); `false` when the KDM state refused and
    /// was left. `grouped`: a part of a gesture written in several, one KDM state step together.
    fn record_kdm(&mut self, origin: &Origin, after: &Arc<SlideFile>, grouped: bool, edit: u64) -> bool {
        if self.link.kdm.is_none() {
            match SlideSession::create(&self.link.synced) {
                Ok(kdm) => self.link.kdm = Some(kdm),
                Err(error) => {
                    log::warn!("the slide can't be held in a KDM state: {error}");
                    self.link.synced = after.clone();
                    return true;
                }
            }
        }
        let Some(kdm) = self.link.kdm.as_mut() else { return false };
        kdm.set_comment_only(self.link.comment_only);
        kdm.writes_for(edit);
        let written = if grouped { kdm.record_grouped(origin, after) } else { kdm.record(origin, after) };
        match written {
            Ok(_) => {
                self.link.synced = after.clone();
                true
            }
            Err(error) => {
                log::warn!("the slide KDM state refused an edit: {error}");
                self.detach_kdm();
                false
            }
        }
    }

    /// Writes the next keystroke of a run (typing, deleting, nudging: `crate::keys`) into the
    /// KDM state step of the run's history step, the top one (`SlideSession::record_in_step`), so a
    /// run of any length is one KDM state step, as it is one history step. When the KDM state's newest
    /// change is not that step's (no KDM state yet, or it was left), the keystroke is a KDM state step
    /// of its own of the same `edit`.
    fn join_kdm(&mut self, origin: &Origin, after: &Arc<SlideFile>, edit: u64) {
        let scope = if origin.kind == OriginKind::Agent { UndoScope::Agent } else { UndoScope::Person };
        if let Some(kdm) = self.link.kdm.as_mut() {
            kdm.set_comment_only(self.link.comment_only);
            kdm.writes_for(edit);
            // Refused (the step is not the newest change) writes nothing: the keystroke is then
            // recorded as its own KDM state step below.
            if kdm.record_in_step(scope, origin, after).is_ok() {
                self.link.synced = after.clone();
                return;
            }
        }
        self.record_kdm(origin, after, false, edit);
    }

    /// [`DocState::record_kdm`] joining the top undo step of `scope` (`SlideSession::record_in_step`),
    /// right after the merge or restore that recorded it: answers the scope the step is in
    /// (`None` when it now changes nothing and was dropped), or `None` when the KDM state refused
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
                log::warn!("the slide KDM state refused the repair after a merge: {error}");
                self.detach_kdm();
                None
            }
        }
    }

    /// The KDM state, made now from the current document if there is none yet (anything not
    /// written yet is written first; a live interaction stays for its commit). Answers why the
    /// document can't be held in one when it can't.
    pub(crate) fn ensure_kdm(&mut self, origin: &Origin, force: bool) -> std::result::Result<&mut SlideSession, String> {
        self.sync_kdm(origin, force);
        if self.link.kdm.is_none() {
            let kdm = SlideSession::create(&self.doc).map_err(|error| error.to_string())?;
            self.link.kdm = Some(kdm);
            self.link.synced = self.doc.clone();
            self.settle_history(false, 0);
        }
        self.link.kdm.as_mut().ok_or_else(|| "no KDM state".to_owned())
    }

    /// Leaves the KDM state: every step's KDM state steps were the dropped KDM state's, and a fresh
    /// one never holds them.
    fn detach_kdm(&mut self) {
        self.link.left = self.link.kdm.take().map(|kdm| Left { kdm, synced: self.link.synced.clone() });
        self.link.resets = self.link.resets.saturating_add(1);
        self.link.synced = self.doc.clone();
        self.link.pending = 0;
        self.history.cleared.clear();
        for e in self.history.undo.iter_mut().chain(self.history.redo.iter_mut()) {
            e.steps = 0;
        }
    }

    /// Keeps the history and the KDM state at the same steps ([`crate::History::follow_kdm`]): the
    /// history lets go of those the KDM state holds nothing of any more (an edit that changed nothing
    /// ends no redo step), and the KDM state forgets those the history can no longer take, and their
    /// blobs.
    fn trim_kdm(&mut self) {
        let mut cleared = std::mem::take(&mut self.history.cleared);
        let Some(kdm) = self.link.kdm.as_mut() else { return };
        self.history.redo.append(&mut cleared);
        let sum = |v: &[crate::HistoryEntry], agent: bool| v.iter().filter(|e| e.agent == agent).map(|e| e.steps as usize).sum::<usize>();
        // Changes written for a gesture under way are its own, of the scope of who began it.
        let gesture = self.interaction.as_ref().map(|i| (i.origin.kind == OriginKind::Agent, i.id));
        self.link.pending = 0;
        for (agent, scope) in SCOPES {
            let (undo, redo) = kdm.edits_in(scope);
            let under_way = gesture.filter(|(of, _)| *of == agent).map(|(_, id)| id);
            let pending = self.history.follow_kdm(agent, (&undo, &redo), under_way);
            self.link.pending = self.link.pending.saturating_add(pending);
            kdm.retain_steps_in(scope, sum(&self.history.undo, agent).saturating_add(pending as usize), sum(&self.history.redo, agent));
        }
    }

    /// Whether the document is held in a KDM state now (undo of a step not on top needs one).
    pub(crate) fn link_holds_kdm_state(&self) -> bool {
        self.link.kdm.is_some()
    }

    /// Another's edit is in the document the gesture under way changes ([`crate::Interaction::followed`]).
    pub(crate) fn follow_gesture(&mut self) {
        if let Some(interaction) = &mut self.interaction {
            interaction.followed = true;
        }
    }

    /// Whether a gesture that has just ended changed nothing itself: all that is new since it began
    /// is another's.
    pub(crate) fn only_followed(&self, interaction: &crate::Interaction) -> bool {
        self.steps_written(interaction) == 0 && Arc::ptr_eq(&self.link.synced, &self.doc)
    }

    /// How many KDM state steps hold something of a gesture, those it shares with earlier edits too.
    fn steps_written(&self, interaction: &crate::Interaction) -> usize {
        let scope = if interaction.origin.kind == OriginKind::Agent { UndoScope::Agent } else { UndoScope::Person };
        self.link.kdm.as_ref().map_or(0, |kdm| kdm.edits_in(scope).0.iter().filter(|edits| edits.contains(&interaction.id)).count())
    }

    /// Takes back what a gesture changed, leaving no step of it, to undo or to redo. What someone
    /// else changed since it began stays, and so does an earlier edit of this person's, also when
    /// the others agreed to it and to a part of the gesture at once ([`DocState::take_back_edit`]).
    /// Where the KDM state cannot take all of it back, the gesture is over where it is, as a step to
    /// undo.
    pub(crate) fn cancel_interaction(&mut self, interaction: crate::Interaction) {
        self.revision += 1;
        match self.take_back_edit(&interaction.origin, interaction.id) {
            TakenBack::Whole => {}
            // None of it is written: what the KDM state has is all but the gesture.
            TakenBack::Unwritten => self.doc = if interaction.followed { self.link.synced.clone() } else { interaction.doc.clone() },
            TakenBack::InPart | TakenBack::Refused => {
                let origin = interaction.origin.clone();
                crate::push_undo(self, interaction.into_step());
                self.sync_kdm(&origin, false);
                return;
            }
        }
        self.still_saved(&interaction.doc);
        self.selection = interaction.selection;
        follow_selection(&interaction.doc, &mut self.selection, &self.doc);
        crate::clamp_selection(self);
    }

    /// An edit of the scope of the gesture under way, run on the document with the gesture in it
    /// (`with`), is a step of its own under the gesture (`step`, by `origin`): the gesture goes on over
    /// it, and Escape takes the gesture back alone. One that changed what the gesture changes
    /// ([`crate::beside::carried`]) is a part of the gesture instead.
    pub(crate) fn step_under_gesture(&mut self, with: &Arc<SlideFile>, step: crate::HistoryEntry, origin: &Origin) {
        let Some(interaction) = self.interaction.take() else { return };
        let (after, selection) = (self.doc.clone(), self.selection.clone());
        // The document without the gesture. `with`, not `after`, is what the gesture has written of it.
        self.doc = with.clone();
        let taken = self.take_back_edit(&interaction.origin, interaction.id);
        let without = match taken {
            TakenBack::Whole => Some(self.doc.clone()),
            TakenBack::Unwritten if interaction.followed => Some(self.link.synced.clone()),
            TakenBack::Unwritten => Some(interaction.doc.clone()),
            TakenBack::InPart | TakenBack::Refused => None,
        };
        let own = without.and_then(|without| Some((crate::beside::carried(with, &after, &without)?, without)));
        self.interaction = Some(interaction);
        if let Some((own, without)) = own {
            let gesture = self.interaction.take();
            let begun = !Arc::ptr_eq(with, &without);
            self.doc = Arc::new(own);
            crate::push_undo(self, crate::HistoryEntry { doc: without, ..step });
            self.sync_kdm(origin, false);
            self.interaction = gesture;
            if let Some(gesture) = &mut self.interaction {
                follow_selection(&gesture.doc, &mut gesture.selection, &self.doc);
                gesture.doc = self.doc.clone();
                gesture.followed = false;
            }
            if begun {
                self.doc = after;
            }
        } else if taken == TakenBack::Whole {
            self.write_gesture(&after);
        } else {
            self.doc = after;
        }
        self.selection = selection;
    }

    /// Undoes (`undo`) or redoes the step at `at` of the history, the last of its scope: the KDM state
    /// steps too and the document becomes its view, with every collaborator's edit since; without one
    /// the document becomes the step's own snapshot.
    ///
    /// The history lets go of the steps the KDM state took off its stack and no others, and the step
    /// now on the other side holds those it took back. The KDM state passes over a step with nothing
    /// left to change (an agent deleted the slide it renamed) and goes on to the one under it in the
    /// same call: that is then the step undone, by its label too, unless a part of this one was
    /// already. Answers the label of the step undone; `None` when nothing was left to change: the
    /// step is gone and the document is as it was. An error, when the KDM state refuses: the document,
    /// what others share of it and every step are as they were.
    pub(crate) fn step_history(&mut self, at: usize, undo: bool) -> std::result::Result<Option<String>, String> {
        self.step_history_by(at, undo, &mut |kdm, scope, undo| if undo { kdm.undo_in(scope) } else { kdm.redo_in(scope) })
    }

    /// [`DocState::step_history`] with the KDM state stepped by `step_in` (a session, a scope, and
    /// whether it is an undo).
    fn step_history_by(&mut self, at: usize, undo: bool, step_in: StepIn<'_>) -> std::result::Result<Option<String>, String> {
        // The view never lowers the document's id counter.
        let floor = self.doc.next_id;
        let history = self.history.clone();
        let (from, to) = if undo { (&mut self.history.undo, &mut self.history.redo) } else { (&mut self.history.redo, &mut self.history.undo) };
        if at >= from.len() {
            return Ok(None);
        }
        let mut entry = from.remove(at);
        let mut on_top = at == from.len();
        let agent = entry.agent;
        let scope = if agent { UndoScope::Agent } else { UndoScope::Person };
        let (mut taken, mut moved, mut refused) = (0u32, false, false);
        // The steps this call took in its direction, less those it put back; why one was refused.
        let (mut ahead, mut refusal) = (0i32, String::new());
        if let Some(kdm) = self.link.kdm.as_mut() {
            // How many steps the KDM state passed over, and whether it took the one under them.
            let mut step = |direction: bool| {
                let outcome = match step_in(kdm, scope, direction) {
                    Ok((outcome, _)) => outcome,
                    Err(error) => {
                        refusal = error.to_string();
                        return None;
                    }
                };
                if outcome.is_done() {
                    ahead += if direction == undo { 1 } else { -1 };
                }
                Some((u32::try_from(outcome.passed.len()).unwrap_or(u32::MAX), outcome.is_done()))
            };
            let mut left = entry.steps;
            while left > 0 {
                let Some((passed, done)) = step(undo) else {
                    refused = true;
                    break;
                };
                if passed == 0 && !done {
                    break;
                }
                moved |= done;
                let own = passed.min(left);
                left -= own;
                let_go(from, agent, passed - own);
                if !done {
                    continue;
                }
                if left > 0 {
                    left -= 1;
                    taken += 1;
                    continue;
                }
                let under = from.iter().rposition(|e| e.agent == agent && e.steps > 0).filter(|_| taken == 0);
                if let Some(under) = under {
                    entry = from.remove(under);
                    let mut i = 0;
                    from.retain(|e| {
                        i += 1;
                        e.agent != agent || i <= under
                    });
                    on_top = under == from.len();
                    left = entry.steps.saturating_sub(1);
                    taken = 1;
                    continue;
                }
                // The step under is not this one's: back where it was.
                let Some((passed, done)) = step(!undo) else {
                    refused = true;
                    break;
                };
                if passed > 0 {
                    // It had nothing to put back, so it is gone, and with it any this call passed
                    // over next. The one it took instead stays taken.
                    let_go(from, agent, 1);
                    let mine = (passed - 1).min(taken);
                    taken -= mine;
                    let_go(to, agent, passed - 1 - mine);
                    refused = done && step(undo).is_none();
                }
                break;
            }
        }
        if refused {
            // The others share what the KDM state holds: it is not left for a copy of what was.
            if let Some(kdm) = self.link.kdm.as_mut() {
                let stepped = ahead != 0;
                while ahead > 0 && step_in(kdm, scope, !undo).is_ok_and(|(outcome, _)| outcome.is_done()) {
                    ahead -= 1;
                }
                if stepped {
                    let before = std::mem::replace(&mut self.doc, view_of(kdm, floor));
                    self.link.synced = self.doc.clone();
                    self.history = history;
                    self.still_saved(&before);
                } else {
                    self.history = history;
                }
            }
            self.link.mark = self.history.pushed;
            self.trim_kdm();
            return Err(refusal);
        }
        if entry.steps > 0 && taken == 0 {
            if moved && let Some(kdm) = self.link.kdm.as_ref() {
                self.doc = view_of(kdm, floor);
                self.link.synced = self.doc.clone();
            }
            self.link.mark = self.history.pushed;
            self.trim_kdm();
            return Ok(None);
        }
        let label = entry.label.clone();
        let reference = if on_top { entry.doc.clone() } else { self.doc.clone() };
        to.push(crate::HistoryEntry {
            label: entry.label,
            doc: self.doc.clone(),
            selection: self.selection.clone(),
            id: entry.id,
            // A redo makes a step anew, with a number of its own.
            number: if undo { 0 } else { crate::next_edit() },
            steps: taken,
            idle: entry.idle,
            agent,
            within: Vec::new(),
        });
        if on_top {
            self.doc = entry.doc;
            self.selection = entry.selection;
        }
        if let Some(kdm) = self.link.kdm.as_ref() {
            self.doc = view_of(kdm, floor);
        }
        self.link.synced = self.doc.clone();
        self.repair_autofit(None);
        if !on_top {
            self.part_steps();
        }
        self.still_saved(&reference);
        follow_selection(&reference, &mut self.selection, &self.doc);
        self.follow_gesture();
        self.link.mark = self.history.pushed;
        self.trim_kdm();
        Ok(Some(label))
    }

    /// Persist merged text reflow as a non-undoable KDM state transaction. Read-only KDM states
    /// retain their state; the layout layer validates receipts for their derived rendering.
    fn repair_autofit(&mut self, before: Option<&SlideFile>) {
        self.repair_autofit_as(before, &Origin::system("autofit"), None);
    }

    /// [`DocState::repair_autofit`] written as `origin`'s, joining the undo step of `step` when
    /// there is one (the repair after a merged draft or a restored version: the KDM state's newest
    /// change is that step, and its undo takes the repair back with it, to the exact state
    /// before). Answers the scope the step is in afterwards: `step`, or `None` when the repair
    /// took back all the merge did and the KDM state dropped the step.
    fn repair_autofit_as(&mut self, before: Option<&SlideFile>, origin: &Origin, step: Option<UndoScope>) -> Option<UndoScope> {
        if self.link.comment_only {
            return step;
        }
        let mut repaired = (*self.doc).clone();
        // Values others wrote (an agent's object-model batch) as the file stores them,
        // for what changed since `before` (a slide id two slides took is the KDM state's repair, a
        // draft that added a slide while the document did: each took the same next number).
        let settled = before.is_some_and(|before| crate::stored::settle_merged(&mut repaired, before));
        if !(crate::autofit::repair(&mut repaired) | settled) {
            return step;
        }
        let repaired = Arc::new(repaired);
        let kept = match step {
            Some(scope) => self.record_kdm_in(scope, origin, &repaired),
            None => self.record_kdm(origin, &repaired, false, 0).then_some(None),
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

    /// The document is saved over `file`, which reads as `read` and calls its parts `names`.
    fn read_over(&mut self, file: &[u8], names: Option<kition_slide_pptx::Names>, read: SlideFile) {
        let Some(names) = names else { return };
        let numbered = retained_part_numbers(&self.doc, &read);
        let opened = crate::opened::Opened::read(file, names, Arc::new(read));
        self.opened = match numbered {
            Some(numbered) => opened.numbered_as(&Arc::new(numbered)),
            None => opened,
        };
    }

    /// After an import: the document follows the KDM state, and the selection follows it.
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
        self.follow_gesture();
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
/// each item whose part name, type, link and bytes (or the asset it waits for, when they are not
/// here) are unchanged (paired one to one, in order);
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
                && !kdm_model::asset::other_bytes(&old.data, &item.data)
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

/// Takes `steps` KDM state steps that are gone off the end of the steps of one scope in `stack`,
/// and the history steps that held them.
fn let_go(stack: &mut Vec<crate::HistoryEntry>, agent: bool, mut steps: u32) {
    while steps > 0
        && let Some(at) = stack.iter().rposition(|e| e.agent == agent && e.steps > 0)
        && let Some(entry) = stack.get_mut(at)
    {
        let gone = steps.min(entry.steps);
        steps -= gone;
        entry.steps -= gone;
        if entry.steps == 0 {
            stack.remove(at);
        }
    }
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

/// `st` as a file in `format`, any but Kition Slide's own: a PowerPoint file over the one it was
/// read from.
fn saved_as(st: &DocState, format: &str) -> Result<Vec<u8>> {
    match format {
        "pptx" | "potx" | "ppsx" => st.opened.write(&st.doc, format),
        _ => crate::cmd::file::save_bytes(&st.doc, format),
    }
}

/// The KDM state's view as the document, with an id counter never below `floor`.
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

    /// The number of the person's last undo step in the active deck, for
    /// [`Session::take_back_step`]; 0 when they have none.
    pub fn undo_step(&self) -> u64 {
        self.active().map_or(0, DocState::undo_step)
    }

    /// Takes the person's last step back when its number is `step`, and forgets it
    /// ([`DocState::take_back_step`]): for a value another takes the place of. Answers whether it did.
    pub fn take_back_step(&mut self, step: u64) -> Result<bool> {
        self.end_run();
        let origin = self.origin();
        Ok(self.doc_mut()?.take_back_step(step, &origin))
    }

    /// Gives the active deck's comments back what their file holds no place for (a `mirror`
    /// comments part's authors' and mentioned people's user ids, on opening): `edit` changes the
    /// deck's comments and answers whether it changed any. Written as one `system` change labelled
    /// `comments` that no undo takes back: every undo and redo snapshot gets the same edit. A deck
    /// clean before stays clean. Answers whether anything changed.
    pub fn restore_comments(&mut self, edit: impl Fn(&mut SlideFile) -> bool) -> Result<bool> {
        let st = self.doc_mut()?;
        let mut doc = (*st.doc).clone();
        if !edit(&mut doc) {
            return Ok(false);
        }
        for entry in st.history.undo.iter_mut().chain(st.history.redo.iter_mut()) {
            entry.each_doc(&mut |doc| {
                edit(Arc::make_mut(doc));
            });
        }
        let clean = !st.is_dirty();
        st.doc = Arc::new(doc);
        if clean {
            st.now_filed(st.doc.clone());
        }
        if st.link.kdm.is_some() {
            let after = st.doc.clone();
            st.record_kdm(&Origin::system("comments"), &after, false, 0);
        } else {
            // The KDM state made later is made from what it last saw: with the ids.
            st.link.synced = st.doc.clone();
        }
        Ok(true)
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

    /// [`Session::execute`] as `origin` (a person, an agent): the KDM state records the edit as
    /// theirs, and it undoes as this KDM state's own step.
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
    /// no KDM state can hold (its KDM state refused the edit and a fresh one can't be made of it) is
    /// taken back, and the call fails saying why. Every later call reads and writes the document
    /// through its KDM state, so keeping such an edit would make each of them fail.
    pub(crate) fn refuse_unheld_edit(&mut self, id: &str, before: EditMark) -> Option<EngineError> {
        if self.planning {
            return None;
        }
        let origin = self.origin();
        let st = self.active_mut()?;
        if st.uid != before.uid || Arc::ptr_eq(&st.doc, &before.doc) || st.link.kdm.is_some() || st.interaction.is_some() {
            return None;
        }
        let left = st.link.left.take();
        let cause = match st.ensure_kdm(&origin, false) {
            Ok(_) => return None,
            Err(cause) => cause,
        };
        log::warn!("`{id}` was taken back: the slide it made can't be held in a KDM state: {cause}");
        let pushed = usize::try_from(st.history.pushed.saturating_sub(before.pushed)).unwrap_or(usize::MAX);
        let keep = st.history.undo.len().saturating_sub(pushed);
        st.history.undo.truncate(keep);
        st.history.redo = before.redo;
        st.history.cleared.clear();
        st.doc = before.doc;
        st.selection = before.selection;
        st.run = None;
        st.link.synced = st.doc.clone();
        st.link.pending = 0;
        st.link.join = false;
        st.link.mark = st.history.pushed;
        st.revision = st.revision.saturating_add(1);
        crate::clamp_selection(st);
        // The KDM state that refused the edit holds the document as it was, and its steps to undo.
        if let Some(left) = left.filter(|left| Arc::ptr_eq(&left.synced, &st.doc)) {
            st.link.kdm = Some(left.kdm);
            st.link.resets = st.link.resets.saturating_sub(1);
            st.trim_kdm();
        } else if let Err(error) = st.ensure_kdm(&origin, false) {
            log::warn!("the slide as it was can't be held in a KDM state either: {error}");
        }
        Some(EngineError::Internal(id.to_owned(), format!("the slide it would make can't be held in a KDM state: {cause}")))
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
        self.comment_only.as_deref()
    }

    /// Who the person is: `Some((principal, display name))` from the host's `document.comments`
    /// (`me`, `name`), or `None` when the host says nothing. The comments the person writes are
    /// theirs whatever a command names; see [`Session::identity`].
    pub fn set_identity(&mut self, identity: Option<(String, String)>) {
        self.identity = identity.filter(|(me, _)| !me.is_empty());
    }

    /// The person may not write comments at all (the comment role `view`, `true`), or may again.
    pub fn set_comment_view(&mut self, on: bool) {
        self.comment_view = on;
    }

    /// The person's display name (`setCommentName`; empty clears it): a comment whose author is
    /// only this name is theirs.
    pub fn set_comment_name(&mut self, name: &str) {
        self.comment_name = (!name.trim().is_empty()).then(|| name.to_owned());
    }

    /// The person's principal id and display name, when the host gave them.
    pub fn identity(&self) -> Option<(&str, &str)> {
        self.identity.as_ref().map(|(me, name)| (me.as_str(), name.as_str()))
    }

    /// Lets the person only comment (`Some(principal)`: the Kit UI protocol's `document.comments`
    /// for a commenter), or edit again (`None`): see [`Session::comment_only`].
    pub fn set_comment_only(&mut self, me: Option<String>) {
        let on = me.is_some();
        self.comment_only = me;
        for st in &mut self.docs {
            st.link.comment_only = on;
            if let Some(kdm) = st.link.kdm.as_mut() {
                kdm.set_comment_only(on);
            }
        }
    }

    /// The active document's KDM state, if it has made one (never makes one).
    pub fn kdm(&self) -> Option<&SlideSession> {
        self.active()?.kdm()
    }

    /// How many times the active document left its KDM state. Hosts watch this: the next edit's
    /// fresh KDM state is a new KDM document collaborators must join from its snapshot.
    pub fn kdm_resets(&self) -> u64 {
        self.active().map_or(0, DocState::kdm_resets)
    }

    /// The active document's KDM identity, `None` before it has made a KDM state.
    pub fn doc_id(&self) -> Option<String> {
        Some(self.kdm()?.doc_id().to_string())
    }

    /// The active document as a copy in `format` (`cmd::file::format_for_path`'s ids). A `.kslide`
    /// is the document's KDM state's content (made now if there is none yet), with the entries the
    /// file it was opened from had and this build does not know; a `.pptx` carries no Kition
    /// identity (document-data A1), and is refused while it would lack media ([`Session::media_here`]).
    pub fn document_bytes(&mut self, format: &str) -> Result<Vec<u8>> {
        if format == "kslide" {
            let extra = self.doc()?.kslide_extra.clone();
            let kdm = self.active_kdm(true)?;
            return kdm_model::kslide::write(kdm.kdm_state(), &extra).map_err(kdm_error);
        }
        self.document_bytes_now(format)
    }

    /// Refuses to write what `written` says while it would lack pictures, sound or video the
    /// document names and whose bytes are not here ([`Session::wanted_assets`]): it would be
    /// without them for good. What it does not hold or show is no matter. A `.kslide` of the KDM
    /// state names them as it does.
    pub fn media_here(&self, written: Written) -> Result<()> {
        let lacking = self.lacking_assets(written).len();
        if lacking == 0 {
            return Ok(());
        }
        let what = if lacking == 1 { "1 picture or media file".to_owned() } else { format!("{lacking} pictures or media files") };
        Err(EngineError::Other(format!("missing-media: {what} of the presentation cannot be read yet, so nothing was written without them")))
    }

    /// Those of [`Session::wanted_assets`] that what is written would lack, by hash.
    pub fn lacking_assets(&self, written: Written) -> Vec<String> {
        let Some(st) = self.active() else { return Vec::new() };
        let awaited = st.kdm().map(|kdm| kdm.awaited(&st.doc)).unwrap_or_default();
        if awaited.is_empty() {
            return Vec::new();
        }
        let reached = crate::reach::media(&st.doc, written);
        let mut lacking: Vec<String> = awaited.into_iter().filter(|(id, _)| reached.contains(id)).map(|(_, hash)| hash).collect();
        lacking.sort();
        lacking.dedup();
        lacking
    }

    /// The assets the document's own file in `format` names and does not hold, as written now, by
    /// hash with their content types: those whose bytes are not here, and of a `.kslide` every one
    /// it does not pack.
    pub fn unheld_assets(&self, format: &str) -> Vec<(String, String)> {
        let Some(st) = self.active() else { return Vec::new() };
        let names = format == "kslide";
        let reached = crate::reach::media(&st.doc, Written::File);
        let awaited: std::collections::HashMap<_, _> = st.kdm().map(|kdm| kdm.awaited(&st.doc)).unwrap_or_default().into_iter().collect();
        let packed: std::collections::HashSet<&str> = kdm_model::kslide::packed_names(&st.kslide_extra).collect();
        let mut unheld = std::collections::BTreeMap::new();
        for media in st.doc.media.iter().filter(|media| reached.contains(&media.id)) {
            let missing = awaited.get(&media.id).cloned().or_else(|| kdm_model::asset::awaited_hash(&media.data));
            let hash = match missing {
                Some(hash) => hash,
                None if names && !media.data.is_empty() => kdm_model::asset::hash_of(&media.data),
                None => continue,
            };
            if !(names && packed.contains(hash.as_str())) {
                unheld.entry(hash).or_insert_with(|| media.content_type.clone());
            }
        }
        unheld.into_iter().collect()
    }

    /// The media of the active document that what is written holds or shows, their bytes here or not.
    pub fn media_of(&self, written: Written) -> std::collections::HashSet<kition_slide_model::MediaId> {
        self.active().map(|st| crate::reach::media(&st.doc, written)).unwrap_or_default()
    }

    /// [`Session::document_bytes`] without making a KDM state: a `.kslide` is the KDM state's content
    /// when the document has one, else that of one made for it now (its object ids are new each
    /// time, so only a document with a KDM state saves the same bytes twice).
    pub fn document_bytes_now(&self, format: &str) -> Result<Vec<u8>> {
        match format {
            "kslide" | "outline" | "txt" => {}
            "pdf" => self.media_here(Written::Pages(&crate::cmd::file::slides_shown(&self.doc()?.doc, false)))?,
            _ => self.media_here(Written::File)?,
        }
        self.own_file_bytes(format)
    }

    /// The active document as a copy in `format` for a file beside its own: [`Session::document_bytes_now`],
    /// but no save goes over it ([`crate::opened::Opened::copy`]).
    pub fn copy_bytes(&self, format: &str) -> Result<Vec<u8>> {
        if !matches!(format, "pptx" | "potx" | "ppsx") {
            return self.document_bytes_now(format);
        }
        self.media_here(Written::File)?;
        let st = self.doc()?;
        st.opened.copy(&st.doc, format)
    }

    /// The document's own file, in the `format` it has. Media nobody can give any more never hold
    /// it back: a `.kslide` names them as before, and a file that holds its media has a blank in
    /// their place (what it lacks: [`Session::lacking_assets`]).
    pub fn own_file_bytes(&self, format: &str) -> Result<Vec<u8>> {
        let st = self.doc()?;
        if format != "kslide" {
            return saved_as(st, format);
        }
        // The document alone, as its file stores it: no KDM state holds it, or takes it.
        let alone = |doc_id: Option<String>| {
            let mut stored = (*st.doc).clone();
            stored.doc_id = doc_id.or(stored.doc_id);
            crate::cmd::file::as_stored(&mut stored);
            kdm_model::kslide::encode_with(&stored, &st.kslide_extra).map_err(kdm_error)
        };
        let Some(kdm) = st.kdm() else { return alone(None) };
        // The KDM state holds the document as it is (every call writes what it changed).
        if Arc::ptr_eq(&st.link.synced, &st.doc) {
            return kdm_model::kslide::write(kdm.kdm_state(), &st.kslide_extra).map_err(kdm_error);
        }
        // A change the KDM state has not taken yet (a gesture under way, a change made outside a
        // call): the document as it is, on a copy of that state, which knows its objects by their ids
        // and names the media whose bytes are not here.
        match kdm.state_with(&st.doc) {
            Ok(state) => kdm_model::kslide::write(&state, &st.kslide_extra).map_err(kdm_error),
            Err(_) => alone(Some(kdm.doc_id().to_string())),
        }
    }

    /// Opens a `.kslide` file as the document its content holds (same document id, same object
    /// ids), clean, and makes it active. Its media shows once the editor hands the bytes over (or
    /// some session of this process holds them).
    pub fn open_kslide(&mut self, name: &str, bytes: &[u8], path: Option<String>) -> Result<usize> {
        let file = kdm_model::kslide::read(bytes).map_err(kdm_error)?;
        let index = self.open_snapshot(&file.content, kdm_model::kslide::packed_media(&file.extra))?;
        let st = self.doc_mut()?;
        st.kslide_extra = Arc::new(file.extra);
        st.title = crate::cmd::file::document_stem(name).to_owned();
        st.path = path;
        Ok(index)
    }

    pub(crate) fn active_kdm(&mut self, force: bool) -> Result<&mut SlideSession> {
        let origin = self.origin();
        self.doc_mut()?.ensure_kdm(&origin, force).map_err(no_kdm_state)
    }

    /// The ids of the animations on slide `index`, in its order: each animation keeps its own
    /// through a change, a move, and an undo or redo of them.
    pub fn animation_ids(&mut self, index: usize) -> Result<Vec<String>> {
        let Some(slide) = self.doc()?.doc.slides.get(index).filter(|slide| !slide.animations.is_empty()).map(|slide| slide.id) else {
            return Ok(Vec::new());
        };
        let ids = self.active_kdm(false)?.model().ids();
        Ok(ids.slides.object(slide).map_or(&[][..], |slide| ids.animations(slide)).iter().map(ToString::to_string).collect())
    }

    /// The active document's KDM state version.
    pub fn version(&mut self) -> Result<Version> {
        Ok(self.active_kdm(false)?.version())
    }

    /// The active document's KDM state as a snapshot, for a peer ([`Session::open_snapshot`]).
    pub fn snapshot(&mut self) -> Result<Vec<u8>> {
        self.active_kdm(false)?.snapshot().map_err(kdm_error)
    }

    /// SHA-256 of the active document's replicated state: equal on KDM states that converged.
    pub fn state_hash(&mut self) -> Result<String> {
        self.active_kdm(false)?.state_hash().map_err(kdm_error)
    }

    /// The active document's changes since `since` (`Version::empty()` for all of them).
    pub fn export_changes(&mut self, since: &Version) -> Result<Vec<u8>> {
        self.active_kdm(false)?.export_changes(since).map_err(kdm_error)
    }

    /// The media bytes the active document's session holds by hash (the host's assets, handed
    /// over by the editor or read from a file), for the assets its KDM state references or an undo,
    /// redo or pending import can still need.
    pub fn blobs(&mut self) -> Result<MemoryBlobs> {
        Ok(self.active_kdm(false)?.blobs().clone())
    }

    /// Adds asset bytes by hash, read from the host's asset store: media a collaborator inserted
    /// (its change carried only the reference) is shown once its bytes arrive.
    pub fn add_blobs(&mut self, blobs: &MemoryBlobs) -> Result<()> {
        // What was copied before they came keeps them: the presentation it was copied in may be
        // closed before it is pasted.
        for item in &mut self.clipboard.media {
            if let Some(bytes) = kdm_model::asset::awaited_hash(&item.data).and_then(|hash| blobs.0.get(&hash)) {
                item.data = bytes.shared().clone();
            }
        }
        // A gesture under way is written so far first: the view the document takes has it then.
        if self.active_kdm(true)?.add_blobs(blobs).map_err(kdm_error)? {
            // Media that arrived after its changes: the document takes the reloaded view.
            self.doc_mut()?.follow_kdm();
        }
        Ok(())
    }

    /// The hashes of the assets the active document's KDM state references whose bytes the engine
    /// was not given (the editor reads them from the host); empty without a KDM state (a file's
    /// bytes are the document's own).
    pub fn wanted_assets(&self) -> Vec<String> {
        self.kdm().map(SlideSession::missing_assets).unwrap_or_default()
    }

    /// The hashes of the assets the active document's KDM state references; empty without a
    /// KDM state.
    pub fn kdm_state_assets(&self) -> Vec<String> {
        self.kdm().map(SlideSession::assets).unwrap_or_default()
    }

    /// Imports changes made on this document's line (an agent's object-model batch, stored
    /// changes; their blobs added first, [`Session::add_blobs`]). Local edits not written yet, a
    /// live drag included, are written first. Changes made before a live drag was written that way
    /// (an agent's batch read the document while the person dragged) no longer follow the
    /// KDM state's version: they are taken in as a draft's are (data model 6.6, rules D1 to D9),
    /// outside both undo histories, and the drag goes on. The document and its selection follow
    /// the KDM state; one whose view could not be loaded from it leaves it (a reset) rather than
    /// diff against it later.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        if let Some(request) = kdm_model::kition_kit::kdm::live_port::LiveRequest::from_import(bytes) {
            return self.import_live(request);
        }
        self.active_kdm(true)?;
        // Written now, or before: with the bytes that come ahead of the changes, or an earlier import.
        let gesture = self.active().is_some_and(|st| st.link.pending > 0);
        let kdm = self.active_kdm(true)?;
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
    /// save point: the personal history starts there, as the KDM state's does. Receiving another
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
        // The KDM state may have cut the steps, joined or dropped some.
        st.trim_kdm();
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

    /// Takes a draft's changes (made on a KDM state forked from this one, `mergeChanges`) into the
    /// active document as one undo step of the **person** who accepts it, as a command's edit is,
    /// even when `origin` is the agent that made the draft (data model rule M12a: the host passes
    /// the draft's author as the origin, and the KDM state records the merge in the person's undo):
    /// local edits not written yet are written first, the document and its selection follow the
    /// KDM state, and the step undoes the whole draft. Add the draft's blobs first
    /// ([`Session::add_blobs`]). A refused merge changes nothing.
    /// Answers the undo scope the step went to (the KDM state's, `DraftMerge::scope`) and the damage.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        self.take_in("Merge Draft", |kdm| kdm.merge_changes(bytes, origin))
    }

    /// Writes the state a snapshot holds (a checkpoint of this document, `kdmState/restore`) over
    /// the active document by object id, as one undo step of `origin`'s scope, taken in as a merged
    /// draft is ([`Session::merge_changes`]). Nothing changes when the states are equal.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage> {
        self.take_in("Restore Version", |kdm| kdm.restore_state(snapshot, origin)).map(|(_, damage)| damage)
    }

    /// One transaction `write` makes on the active document's KDM state (the kit's repair in it),
    /// taken into the document as a command's step: the view follows the KDM state, and the history
    /// gets the step in the undo scope the KDM state recorded it in, when it recorded one.
    fn take_in(
        &mut self,
        label: &str,
        write: impl FnOnce(&mut SlideSession) -> kdm_model::kition_kit::session::Result<(Option<UndoScope>, Damage)>,
    ) -> Result<(Option<UndoScope>, Damage)> {
        if self.comment_only.is_some() {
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
        let id = crate::next_edit();
        kdm.writes_for(id);
        let result = write(&mut *kdm);
        let changed = kdm.version() != before_version;
        let follow = changed && (result.is_ok() || kdm.view_loaded());
        let st = self.doc_mut()?;
        let (before, selection) = (st.doc.clone(), st.selection.clone());
        let mut scope = result.as_ref().ok().and_then(|(scope, _)| *scope);
        let agent = scope == Some(UndoScope::Agent);
        if follow {
            // The engine's own repair after it (text reflowed:
            // what only the engine's view can see; the KDM state's repair and its read
            // repair are in the step already) joins the step (`KdmState::transact_in_step`): one
            // KDM state step, whose undo takes both back, to the exact state before.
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
        // The history gets a step (and its label) only when the KDM state kept one: a merge that,
        // with the repairs, changes nothing records none, and Undo stays the person's own.
        if follow && scope.is_some() {
            let previous = std::mem::replace(&mut st.history.agent, agent);
            let within = Vec::new();
            st.history.push(crate::HistoryEntry {
                label: label.to_owned(),
                doc: before,
                selection,
                id,
                number: 0,
                steps: 1,
                idle: false,
                agent,
                within,
            });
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
    /// `fresh` holds is recorded onto the KDM state as one `import` transaction, outside both undo
    /// histories, and the document and its selection follow it, so undo still takes back this
    /// session's own steps and keeps the file's edit. That needs the file's numbers to name the
    /// shapes they named before (the KDM state pairs a shape by its number on its slide); after
    /// another program renumbered them (a shape's number now on another shape's identity), or in
    /// a comment-only session, `false`: nothing changed, and the host refuses the reread rather
    /// than drop the history. The document is clean afterwards, unless a save may yet be written over
    /// what was read ([`DocState::is_dirty`]).
    pub fn reread_file(&mut self, read: &DocState, selection: &Selection) -> Result<bool> {
        let fresh: &SlideFile = &read.doc;
        if self.comment_only.is_some() {
            return Ok(false);
        }
        let st = self.doc_mut()?;
        if st.interaction.is_some() {
            return Ok(false);
        }
        crate::embedded_fonts::register(fresh);
        if st.history.undo.is_empty() && st.history.redo.is_empty() {
            let comment_only = st.link.comment_only;
            // A `.kslide` is its KDM state's content: the document goes on with that state, which
            // knows its objects by their ids and names the media whose bytes are not here.
            let kdm = match read.kdm() {
                Some(theirs) => {
                    let mut kdm = SlideSession::open_snapshot(&theirs.snapshot().map_err(kdm_error)?, theirs.blobs().clone()).map_err(kdm_error)?;
                    st.doc = if kdm.take_ids_of(&read.doc).map_err(kdm_error)? { read.doc.clone() } else { view_of(&kdm, read.doc.next_id) };
                    Some(kdm)
                }
                None => {
                    st.doc = read.doc.clone();
                    None
                }
            };
            st.opens_with(read.password.clone());
            st.took_in(read.kslide_extra.clone());
            st.opened = read.opened.numbered_as(&st.doc);
            st.link = Link::new(&st.doc);
            st.link.kdm = kdm;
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
        st.opens_with(read.password.clone());
        st.took_in(read.kslide_extra.clone());
        st.opened = read.opened.numbered_as(&Arc::new(fresh));
        st.trim_kdm();
        Ok(true)
    }

    /// Opens another KDM state's snapshot (with the blobs it references) as a new document, a
    /// KDM state of the same KDM document under a fresh actor, and makes it active: clean, with an
    /// empty history.
    pub fn open_snapshot(&mut self, bytes: &[u8], blobs: MemoryBlobs) -> Result<usize> {
        let kdm = SlideSession::open_snapshot(bytes, blobs).map_err(kdm_error)?;
        let title = self.next_untitled();
        let mut st = DocState::new(kdm.slide_file().clone(), None, title);
        st.link.kdm = Some(kdm);
        st.link.comment_only = self.comment_only.is_some();
        st.repair_autofit(None);
        st.saved_doc = st.doc.clone();
        Ok(self.add_document(st))
    }

    /// [`Session::open_snapshot`] for a host that keeps a document's KDM state beside its saved
    /// file. The file is what the person saved: when `file` is not empty and the KDM state does not
    /// hold its content (id-blind), the file wins, recorded onto the KDM state as one `import`
    /// transaction (not an undo step) under the KDM state's own identity, so collaborators get it as
    /// ordinary changes. When it holds the file's content, the document is the file with its own
    /// ids (the KDM state stores no number for masters, layouts, their shapes or media, and a fresh
    /// read would number them anew): an unchanged save writes the very file. The document opens
    /// clean either way. The file wins in the comments too:
    /// [`Session::open_with_kdm_state_keeping`] keeps the KDM state's when the file is unchanged since.
    pub fn open_with_kdm_state(&mut self, file: &[u8], snapshot: &[u8], blobs: MemoryBlobs) -> Result<usize> {
        self.open_with_kdm_state_keeping(file, snapshot, blobs, false)
    }

    /// [`Session::open_with_kdm_state`], with `file_unchanged` (the frame's `fileUnchanged`): the
    /// file is as it was when the KDM state was stored. A KDM state that holds the file's content
    /// opens as there (the file's ids, an unchanged save writes the very file). One that holds
    /// more is the file's content plus what only the KDM state keeps, a commenter's comments (a
    /// read-only document's file is never written, Kit UI protocol UI-R7): it opens as it is,
    /// nothing recorded, since recording the file would delete them. A file changed since wins
    /// whole, its comments with it.
    pub fn open_with_kdm_state_keeping(&mut self, file: &[u8], snapshot: &[u8], blobs: MemoryBlobs, file_unchanged: bool) -> Result<usize> {
        // A `.kslide` is KDM state content: the file holding the KDM state's very state is that KDM state,
        // nothing to record (its media bytes are the ones it packs, if any).
        let mut kslide_extra = None;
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
                self.doc_mut()?.kslide_extra = Arc::new(kept.extra);
                return Ok(index);
            }
            kslide_extra = Some(kept.extra);
        }
        let (loaded, names) = if file.is_empty() {
            (None, None)
        } else {
            let (slide_file, names) = kdm_model::decode_named("", file).map_err(kdm_error)?;
            (Some(slide_file), names)
        };
        // The file brings the bytes of the assets its KDM state names (its media).
        let mut blobs = blobs;
        if let Some(slide_file) = &loaded {
            for (hash, bytes) in kdm_model::document_blobs(slide_file).0 {
                blobs.0.entry(hash).or_insert(bytes);
            }
        }
        if let Some(extra) = &kslide_extra {
            for (hash, bytes) in kdm_model::kslide::packed_media(extra).0 {
                blobs.0.entry(hash).or_insert(bytes);
            }
        }
        let index = self.open_snapshot(snapshot, blobs)?;
        let st = self.doc_mut()?;
        // Whichever of the two the document is, a `.kslide` has its own entries, and is saved with them.
        st.kslide_extra = Arc::new(kslide_extra.unwrap_or_default());
        if let Some(mut slide_file) = loaded {
            let kdm = st.link.kdm.as_mut().ok_or_else(|| no_kdm_state("the KDM state opened is gone"))?;
            // A file opened alone has its values as it stores them (`file.openBytes`), and so has a KDM
            // state made of it.
            let mut stored = slide_file.clone();
            crate::cmd::file::as_stored(&mut stored);
            let holds = kdm.holds(&stored).map_err(kdm_error)? || kdm.holds(&slide_file).map_err(kdm_error)?;
            if holds || file_unchanged {
                // One that holds more is the file plus what only a KDM state keeps (a commenter's
                // comments): the document is the KDM state's.
                let doc = if holds && kdm.take_ids_of(&stored).map_err(kdm_error)? {
                    Some(Arc::new(stored.clone()))
                } else if names.is_some() && kdm.number_as(&stored).map_err(kdm_error)? {
                    Some(view_of(kdm, st.doc.next_id))
                } else {
                    None
                };
                if let Some(doc) = doc {
                    st.doc = doc;
                    st.saved_doc = st.doc.clone();
                    st.link.synced = st.doc.clone();
                    st.selection = Selection::default();
                }
                st.read_over(file, names, stored);
            } else {
                kdm.record(&Origin::system("import"), &slide_file).map_err(kdm_error)?;
                slide_file.next_id = slide_file.next_id.max(st.doc.next_id);
                st.doc = Arc::new(slide_file.clone());
                st.saved_doc = st.doc.clone();
                st.link.synced = st.doc.clone();
                st.selection = Selection::default();
                st.read_over(file, names, slide_file);
            }
        }
        Ok(index)
    }
}

#[cfg(test)]
mod tests {
    use kdm_model::kition_kit::session::KitError;
    use serde_json::json;

    use super::*;
    use crate::{Mods, PointerEvent, PointerKind};

    /// A slide with a rectangle at x 100, and a drag of it by 20 with an agent's command in the middle,
    /// so that it is written in part; `rest`: 20 further, not written yet.
    fn dragged(rest: bool) -> Session {
        let mut s = Session::with_new();
        s.prefs.snap_to_grid = false;
        s.prefs.smart_guides = false;
        s.execute("slide.layout", &json!({"layout": "blank"})).unwrap();
        s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 100, "y": 100, "width": 100, "height": 80}})).unwrap();
        pointer(&mut s, PointerKind::Down, 150.0);
        pointer(&mut s, PointerKind::Drag, 170.0);
        s.execute_as("slide.rename", &json!({"name": "Agent"}), &Origin::agent("agent:test")).unwrap();
        if rest {
            pointer(&mut s, PointerKind::Drag, 190.0);
        }
        s
    }

    fn pointer(s: &mut Session, kind: PointerKind, x: f64) {
        s.pointer(PointerEvent { kind, x, y: 120.0, mods: Mods::default(), tol: 3.0 }).unwrap();
    }

    fn x(st: &DocState) -> f64 {
        st.shapes()[0].xfrm.unwrap().x
    }

    fn labels(st: &DocState) -> Vec<(String, u32)> {
        st.history.undo.iter().map(|step| (step.label.clone(), step.steps)).collect()
    }

    /// Whether the KDM state holds the document as it is.
    fn holds(st: &DocState) -> bool {
        let kdm = st.kdm().unwrap();
        kdm_model::normalize(&kdm_model::read_document(kdm.kdm_state(), kdm.blobs()).unwrap().0) == kdm_model::normalize(&st.doc)
    }

    /// Regression (issue-refused-undo-changes-nothing): an undo the KDM state refuses, also half way, leaves the
    /// document, its KDM state and its steps. The document went back to an old copy and left what it shares.
    #[test]
    fn an_undo_that_is_refused_changes_nothing() {
        for refused_at in [0, 1] {
            let mut s = dragged(true);
            pointer(&mut s, PointerKind::Up, 190.0);
            let st = s.doc_mut().unwrap();
            let at = st.history.undo.iter().rposition(|step| !step.agent).unwrap();
            assert_eq!((x(st), st.history.undo[at].steps), (140.0, 2), "a drag written in two steps");
            let (before, resets) = (labels(st), st.kdm_resets());
            let mut calls = 0;
            let answer = st.step_history_by(at, true, &mut |kdm, scope, undo| {
                calls += 1;
                if undo && calls > refused_at {
                    Err(KitError::new("no"))
                } else if undo {
                    kdm.undo_in(scope)
                } else {
                    kdm.redo_in(scope)
                }
            });
            assert_eq!(answer, Err("no".to_owned()));
            assert_eq!((x(st), st.doc.slides[0].name.as_str(), st.kdm_resets()), (140.0, "Agent", resets), "refused at {refused_at}");
            assert_eq!(labels(st), before);
            assert!(holds(st));
            s.execute("edit.undo", &json!({})).unwrap();
            assert_eq!(x(s.doc().unwrap()), 100.0, "and the step can be undone");
        }
    }

    /// Regression (issue-drag-not-taken-back-whole): a drag the KDM state cannot take all of back stays where it is
    /// and is a step to undo, whatever part of it could be. It was gone in part, or shown as gone.
    #[test]
    fn a_drag_that_cannot_be_taken_back_whole_stays_and_is_a_step() {
        for rest in [false, true] {
            let mut s = dragged(rest);
            let st = s.doc_mut().unwrap();
            let steps = st.history.undo.len();
            // Another edit is over the part that is written, and with `rest` a part of the drag over that.
            let mut named = (*st.link.synced).clone();
            Arc::make_mut(&mut named.slides[0]).notes = kition_slide_model::TextBody::plain("Over it");
            let mut shown = (*st.doc).clone();
            Arc::make_mut(&mut shown.slides[0]).notes = kition_slide_model::TextBody::plain("Over it");
            st.record_kdm(&local_person(), &Arc::new(named), false, u64::MAX);
            st.doc = Arc::new(shown);
            if rest {
                let (after, id) = (st.doc.clone(), st.interaction.as_ref().unwrap().id);
                st.record_kdm(&local_person(), &after, true, id);
            }
            let at = x(st);
            assert!(s.cancel_gesture());
            let st = s.doc().unwrap();
            assert!(st.interaction.is_none());
            assert_eq!((x(st), st.doc.slides[0].name.as_str()), (at, "Agent"), "rest: {rest}");
            assert_eq!(st.history.undo.len(), steps + 1, "the drag is a step");
            assert_eq!(st.history.undo.last().map(|step| step.label.as_str()), Some("Move"));
            assert!(holds(st));
        }
    }
}
