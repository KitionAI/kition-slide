//! [`SlideSession`]: one slide's KDM state, its [`SlideModel`] view and its blobs, for the
//! engine's command bridge.
//!
//! It is `kition_kit::session::KitSession<SlideModel>`'s flow (transactions, per-actor undo, the
//! change exchange, the post-merge repair through [`KitModel::validate`], the view patched through
//! [`KitModel::apply`]) on concrete parts, as Kition Photo's `PhotoSession` does: the engine
//! must enumerate and garbage-collect the media bytes it holds by hash, which `KitSession`'s boxed
//! blob store does not allow. A change carries references to the host's assets, never bytes. Edits are diff-bridged: the engine changes its own [`SlideFile`], and
//! [`SlideSession::record`] writes what changed as one transaction ([`write_changes`]), then
//! adopts it as the view. Everything here is `Send`.

use std::collections::BTreeSet;
use std::sync::Arc;

use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, ObjectId, Origin, Tx, UndoOutcome, UndoScope, Version};
use kition_kit::session::{Damage, KitModel};
use kition_slide_model::{MediaId, SlideFile};

use crate::blob_gc::{BlobIndex, Moved, Part, Step};
use crate::live_steps::{self, change_number};
use crate::read::read_shared;
use crate::validate::LocalRepair;
use crate::{
    Ids, Known, MemoryBlobs, Result, SlideModel, kdm_err, kit_err, normalize, siblings, write_changes, write_comment_changes, write_document,
};

/// One open slide as a KDM state and the engine's view of it. See the module docs.
pub struct SlideSession {
    kdm_state: KdmState,
    model: SlideModel,
    blobs: MemoryBlobs,
    /// Which blobs are still needed ([`crate::blob_gc`]); the rest are dropped after each change.
    index: BlobIndex,
    /// The person may only comment: a record writes only comment threads (M23) (see
    /// [`SlideSession::set_comment_only`]).
    comment_only: bool,
    /// What local writes left for the next repair after a deletion ([`LocalRepair`]).
    local: LocalRepair,
    /// The scope whose step the open undo group is ([`SlideSession::record_grouped`]), once it has one.
    grouped: Option<UndoScope>,
    /// The edit the changes written now are of ([`SlideSession::writes_for`]).
    edit: u64,
}

/// What became of an edit that was to be taken back ([`SlideSession::take_back`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakenBack {
    /// Nothing of it was written, so there was nothing to take back.
    Unwritten,
    /// All that was written of it is taken back.
    Whole,
    /// Its later part is taken back and its earlier one is not: the KDM state no longer holds what
    /// that one wrote over, or another edit is over it.
    InPart,
    /// It is all there still, for the same reasons.
    Refused,
}

/// Whether the media of `held` are the assets `file` names, one by one. An item of the file without
/// bytes that names no asset (a file written without them) says nothing against it.
fn same_media(file: &SlideFile, held: &SlideFile) -> bool {
    file.media.iter().zip(&held.media).all(|(file, held)| {
        let named = crate::asset::asset_of(&file.data);
        named.is_none() || Arc::ptr_eq(&file.data, &held.data) || named == crate::asset::asset_of(&held.data)
    })
}

impl std::fmt::Debug for SlideSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlideSession").field("doc", &self.kdm_state.doc_id()).field("actor", &self.kdm_state.actor()).finish_non_exhaustive()
    }
}

impl SlideSession {
    /// A new KDM state holding `slide_file`, written in its creating transaction (not an undo
    /// step). The view is `slide_file` itself, with its own local ids.
    pub fn create(slide_file: &SlideFile) -> Result<Self> {
        crate::asset::remember_media(slide_file);
        let mut blobs = MemoryBlobs::default();
        let mut ids = Ids::default();
        let (mut kdm_state, ()) =
            KdmState::create_with(SlideModel::schema(), crate::doc_id_of(slide_file), ActorId::random(), &Origin::system("create"), |tx| {
                write_document(tx, slide_file, &mut ids, &mut blobs).map(|_| ())
            })
            .map_err(kit_err)?;
        kdm_state.take_changed();
        let index = BlobIndex::build(&kdm_state);
        crate::asset::remember(&blobs);
        let model = SlideModel::from_parts(slide_file.clone(), ids);
        Ok(Self { kdm_state, model, blobs, index, comment_only: false, local: LocalRepair::unknown(), grouped: None, edit: 0 })
    }

    /// Opens a snapshot (or a full change export) of another KDM state as a new KDM state of a fresh
    /// actor. `blobs` must hold the blobs it references.
    pub fn open_snapshot(bytes: &[u8], blobs: impl Into<MemoryBlobs>) -> Result<Self> {
        let mut kdm_state = KdmState::load(SlideModel::schema(), bytes, ActorId::random()).map_err(kit_err)?;
        kdm_state.take_changed();
        let index = BlobIndex::build(&kdm_state);
        // Bytes another session of this process holds are as good as the host's (`crate::asset`).
        let mut blobs = blobs.into();
        for hash in index.referenced() {
            if !blobs.0.contains_key(&hash)
                && let Some(bytes) = crate::asset::recall(&hash)
            {
                blobs.0.insert(hash, bytes);
            }
        }
        crate::asset::remember(&blobs);
        let model = SlideModel::open(&kdm_state, &blobs)?;
        let mut session = Self { kdm_state, model, blobs, index, comment_only: false, local: LocalRepair::unknown(), grouped: None, edit: 0 };
        // Best effort: a KDM state merged elsewhere may need the read repair; a failure leaves it.
        let _ = session.repair_read(&mut None);
        session.index.collect_garbage(&mut session.blobs);
        Ok(session)
    }

    /// The view: the slide as of the last record, undo, redo or import.
    pub fn slide_file(&self) -> &SlideFile {
        &self.model.slide_file
    }

    pub fn model(&self) -> &SlideModel {
        &self.model
    }

    /// What is written from now on is part of `edit`, the caller's number for it: an undo step
    /// tells the edits it holds changes of ([`SlideSession::edits_in`]).
    pub fn writes_for(&mut self, edit: u64) {
        self.edit = edit;
    }

    /// Writes what differs between the view and `after` as one transaction of `origin`, then
    /// makes `after` the view. Answers how many undo steps that made: 1, or 0 when nothing
    /// replicated changed or `origin` is a `system`/`import` one (never an undo step). On failure
    /// nothing is written and the view is unchanged.
    pub fn record(&mut self, origin: &Origin, after: &SlideFile) -> Result<u32> {
        // A step of its own, also in the middle of a gesture; what is no step ends none.
        if UndoScope::of(origin.kind).is_some() {
            self.end_group();
        }
        self.write(origin, after)
    }

    /// [`SlideSession::record`] of a part of one edit written in several (a gesture that others'
    /// changes come in the middle of): the parts are one undo step of their scope, however many
    /// they are, until [`SlideSession::end_group`] or a write that is a step of its own. Answers 1
    /// for the part that made the step and 0 for one that joined it.
    pub fn record_grouped(&mut self, origin: &Origin, after: &SlideFile) -> Result<u32> {
        if !self.kdm_state.in_undo_group() {
            self.grouped = None;
            self.kdm_state.begin_undo_group().map_err(kit_err)?;
        }
        self.write(origin, after)
    }

    /// Ends the undo step [`SlideSession::record_grouped`] writes into: what is written next is a
    /// step of its own.
    pub fn end_group(&mut self) {
        self.kdm_state.end_undo_group();
        self.grouped = None;
    }

    fn write(&mut self, origin: &Origin, after: &SlideFile) -> Result<u32> {
        let comment_only = self.comment_only;
        let mut ids = self.model.ids().clone();
        let before = self.kdm_state.version();
        let (model, blobs) = (&self.model, &mut self.blobs);
        let result = self.kdm_state.transact(origin, |tx| {
            if comment_only {
                write_comment_changes(tx, &model.slide_file, after, &mut ids).map(|_| ())
            } else {
                write_changes(tx, &model.slide_file, after, &mut ids, blobs).map(|_| ())
            }
        });
        let changed = self.kdm_state.take_changed();
        if let Err(error) = result {
            self.index.collect_garbage(&mut self.blobs);
            return Err(kit_err(error));
        }
        let moved = self.index.update(&self.kdm_state, &changed);
        let kdm_state = &self.kdm_state;
        self.local.wrote(&changed, |object| kdm_state.exists(object), self.model.ids());
        self.model.adopt(after.clone(), ids);
        let wrote = self.kdm_state.version() != before;
        let mut steps = 0;
        if let Some(scope) = UndoScope::of(origin.kind).filter(|_| wrote) {
            let grouping = self.kdm_state.in_undo_group();
            let part = Part { seq: change_number(&self.kdm_state.version()), edit: self.edit, step: self.kdm_state.undo_step(scope) };
            if grouping && self.grouped == Some(scope) {
                self.index.join_step(scope, Some(part), moved);
            } else {
                self.index.push_step(scope, vec![part], moved);
                self.grouped = grouping.then_some(scope);
                steps = 1;
            }
        }
        self.drop_unneeded();
        crate::asset::remember(&self.blobs);
        Ok(steps)
    }

    /// [`SlideSession::record`] as a transaction that joins the top undo step of `scope` instead
    /// of being a step of its own (`KdmState::transact_in_step`): for what the engine writes from
    /// its view right after a merged draft or a restore that recorded that step (text reflowed,
    /// a repeated slide file id renumbered), so one undo takes the merge and these writes back
    /// together, to the exact state before it, and one redo brings both back. The step must hold
    /// the KDM state's newest change (call it right after [`SlideSession::merge_changes`] or
    /// [`SlideSession::restore_state`]), else it is refused and nothing is written. Answers the
    /// scope the step is in: `None` when the step, with these writes, changes nothing anymore and
    /// was dropped (no undo step is left of the merge). On failure the view is unchanged.
    pub fn record_in_step(&mut self, scope: UndoScope, origin: &Origin, after: &SlideFile) -> Result<Option<UndoScope>> {
        self.end_group();
        let comment_only = self.comment_only;
        let mut ids = self.model.ids().clone();
        let before = self.kdm_state.version();
        let (model, blobs) = (&self.model, &mut self.blobs);
        let result = self.kdm_state.transact_in_step(scope, origin, |tx| {
            if comment_only {
                write_comment_changes(tx, &model.slide_file, after, &mut ids).map(|_| ())
            } else {
                write_changes(tx, &model.slide_file, after, &mut ids, blobs).map(|_| ())
            }
        });
        let changed = self.kdm_state.take_changed();
        let kept = match result {
            Ok(((), kept)) => kept,
            Err(error) => {
                self.index.collect_garbage(&mut self.blobs);
                return Err(kit_err(error));
            }
        };
        let moved = self.index.update(&self.kdm_state, &changed);
        let kdm_state = &self.kdm_state;
        self.local.wrote(&changed, |object| kdm_state.exists(object), self.model.ids());
        self.model.adopt(after.clone(), ids);
        let now = self.kdm_state.version();
        let part = (now != before).then(|| Part { seq: change_number(&now), edit: self.edit, step: self.kdm_state.undo_step(scope) });
        match kept {
            Some(scope) => self.index.join_step(scope, part, moved),
            None => self.index.drop_step(scope),
        }
        self.drop_unneeded();
        Ok(kept)
    }

    /// Makes every later [`SlideSession::record`] write only what changed in the comment threads
    /// (the `CommentThread` and `Comment` objects, rule M23): all a
    /// principal with the sync protocol's `commenter` role may push. The engine refuses the
    /// person's other edits before they reach the view.
    pub fn set_comment_only(&mut self, on: bool) {
        self.comment_only = on;
    }

    pub fn comment_only(&self) -> bool {
        self.comment_only
    }

    /// Whether the KDM state holds `slide_file`'s content, compared id-blind ([`normalize`]) as
    /// [`crate::read_document`] reads both back, with the very pictures and the very comment threads:
    /// media is the asset it names, and a thread its id, where the file gives one (a `.pptx` gives
    /// none). Errs if `slide_file` cannot be written to a KDM state.
    pub fn holds(&self, slide_file: &SlideFile) -> Result<bool> {
        let mut blobs = MemoryBlobs::default();
        let mut ids = Ids::default();
        let (scratch, ()) = KdmState::create_with(SlideModel::schema(), DocId::new(), ActorId::random(), &Origin::system("create"), |tx| {
            write_document(tx, slide_file, &mut ids, &mut blobs).map(|_| ())
        })
        .map_err(kit_err)?;
        let (theirs, _) = read_shared(&scratch, &blobs, &Known::default()).map_err(kit_err)?;
        let (mine, _) = read_shared(&self.kdm_state, &self.blobs, &Known::default()).map_err(kit_err)?;
        let (theirs, held) = (normalize(&theirs), normalize(&mine));
        let value = |p: &SlideFile| serde_json::to_value(p).map_err(kit_err);
        Ok(value(&theirs)? == value(&held)? && same_media(&theirs, &held) && crate::comments::same_identities(slide_file, &mine))
    }

    /// Gives the view `file`'s own ids, when the KDM state holds `file`'s content in the same order
    /// ([`SlideSession::holds`]; a file opened with the KDM state stored with it): its masters,
    /// layouts, slides, shapes and media keep the numbers the file gave them, which comments,
    /// links, animations and other programs name, and the view is `file` itself. A fresh read
    /// numbers what the KDM state stores no number for (masters, layouts, their shapes, media) anew.
    /// Answers whether it did; otherwise the view is left as it was.
    pub fn take_ids_of(&mut self, file: &SlideFile) -> Result<bool> {
        let Some((read, ids)) = self.numbered_in(file)? else { return Ok(false) };
        // Exactly the file but for what a KDM state does not hold: the id counter and the view properties.
        let comparable = |p: &SlideFile| {
            let mut p = p.clone();
            p.next_id = 0;
            p.view_props = None;
            serde_json::to_value(p).map_err(kit_err)
        };
        if comparable(&read)? != comparable(file)? || !same_media(file, &read) {
            return Ok(false);
        }
        self.model.adopt(file.clone(), ids);
        Ok(true)
    }

    /// Gives what the KDM state and `file` both have the numbers `file` gives it, where the two line
    /// up object by object: a KDM state that holds more than its file (a commenter's comments). What
    /// a KDM state has no place for, the view properties, is `file`'s. Answers whether it did.
    pub fn number_as(&mut self, file: &SlideFile) -> Result<bool> {
        let Some((mut read, ids)) = self.numbered_in(file)? else { return Ok(false) };
        read.view_props.clone_from(&file.view_props);
        read.next_id = read.next_id.max(file.next_id);
        self.model.adopt(read, ids);
        Ok(true)
    }

    /// The KDM state's content with the numbers `file` gives the same objects; `None` where they do
    /// not line up.
    fn numbered_in(&self, file: &SlideFile) -> Result<Option<(SlideFile, Ids)>> {
        let Some(known) = crate::Known::as_in(&self.model.slide_file, self.model.ids(), file) else { return Ok(None) };
        read_shared(&self.kdm_state, &self.blobs, &known).map(Some).map_err(kit_err)
    }

    /// Undoes the person's last undo step on this KDM state (never imports or repairs; an agent's
    /// steps are the agent's, KitModel M12a), repairs the result and patches the view. Answers
    /// whether there was one, and the damage.
    pub fn undo(&mut self) -> Result<(bool, Damage)> {
        self.undo_in(UndoScope::Person).map(|(outcome, damage)| (outcome.is_done(), damage))
    }

    pub fn redo(&mut self) -> Result<(bool, Damage)> {
        self.redo_in(UndoScope::Person).map(|(outcome, damage)| (outcome.is_done(), damage))
    }

    /// Undoes the last undo step of `scope` (the person's or the agent's, M12a): the other scope's
    /// later edits are kept, as other KDM states' are. Answers which steps the KDM state took off its
    /// stack ([`UndoOutcome`]: those it passed over, their objects gone since, and the one it took
    /// back; all of them become one redo step) and the damage.
    pub fn undo_in(&mut self, scope: UndoScope) -> Result<(UndoOutcome, Damage)> {
        self.step_in(scope, true)
    }

    /// Redoes the last undone step of `scope`, answering like [`SlideSession::undo_in`].
    pub fn redo_in(&mut self, scope: UndoScope) -> Result<(UndoOutcome, Damage)> {
        self.step_in(scope, false)
    }

    /// Steps back or forward. When the view cannot follow the step, that goes the other way again: an
    /// error changes nothing.
    fn step_in(&mut self, scope: UndoScope, undo: bool) -> Result<(UndoOutcome, Damage)> {
        let (outcome, damage) = self.step_once(scope, undo)?;
        if damage.is_err() && outcome.is_done() {
            let _back = self.step_once(scope, !undo)?;
        }
        damage.map(|damage| (outcome, damage))
    }

    fn step_once(&mut self, scope: UndoScope, undo: bool) -> Result<(UndoOutcome, Result<Damage>)> {
        let can = if undo { self.can_undo_in(scope) } else { self.can_redo_in(scope) };
        if !can {
            return Ok((UndoOutcome::default(), Ok(Damage::None)));
        }
        let before = self.kdm_state.version();
        let outcome = if undo { self.kdm_state.undo_in(scope) } else { self.kdm_state.redo_in(scope) }.map_err(kit_err)?;
        let now = self.kdm_state.version();
        // A redo makes a step of its own; what an undo leaves to redo is never taken back alone.
        let step = if undo { 0 } else { self.kdm_state.undo_step(scope) };
        let change = (now != before).then(|| (change_number(&now), step));
        let (damage, moved) = self.settle();
        // The steps the call took off the KDM state's stack leave the index's too; with one taken
        // back they become the one step on the other stack.
        self.index.stepped(scope, undo, outcome.steps(), outcome.is_done(), change, moved);
        self.drop_unneeded();
        Ok((outcome, damage))
    }

    /// Takes back all that was written for `edit` ([`SlideSession::writes_for`]), the last edit of
    /// `scope`, and forgets it: nothing of it is left to redo. What others
    /// changed since stays, and so does an earlier edit the others agreed to together with a part of
    /// this one, which made them one step (`KdmState::undo_step`, `KdmState::take_back_step`). An
    /// edit written in several steps goes with all of them. Answers what became of it; the view
    /// follows.
    pub fn take_back(&mut self, scope: UndoScope, edit: u64) -> Result<TakenBack> {
        if !self.index.wrote(scope, edit) {
            return Ok(TakenBack::Unwritten);
        }
        let mut taken = false;
        while let Some(part) = self.index.newest(scope).filter(|part| part.edit == edit) {
            if !self.kdm_state.take_back_step(scope, part.step).map_err(kit_err)? {
                break;
            }
            self.index.taken_back(scope, part.step);
            taken = true;
        }
        let left = self.index.wrote(scope, edit);
        if taken {
            self.end_group();
            let (damage, _) = self.settle();
            self.drop_unneeded();
            damage?;
        }
        Ok(match (left, taken) {
            (false, _) => TakenBack::Whole,
            (true, true) => TakenBack::InPart,
            (true, false) => TakenBack::Refused,
        })
    }

    /// Whether the person has an undo step to take: one of this KDM state's, not trimmed by
    /// [`SlideSession::retain_steps`].
    pub fn can_undo(&self) -> bool {
        self.can_undo_in(UndoScope::Person)
    }

    pub fn can_redo(&self) -> bool {
        self.can_redo_in(UndoScope::Person)
    }

    pub fn can_undo_in(&self, scope: UndoScope) -> bool {
        self.kdm_state.can_undo_in(scope) && !self.index.steps(scope).undo.is_empty()
    }

    pub fn can_redo_in(&self, scope: UndoScope) -> bool {
        self.kdm_state.can_redo_in(scope) && !self.index.steps(scope).redo.is_empty()
    }

    /// Keeps only the newest `undo` undo steps and the next `redo` redo steps reachable (the
    /// engine history's own) and drops the blobs only older steps needed: this is what keeps a long
    /// session's media bounded.
    pub fn retain_steps(&mut self, undo: usize, redo: usize) {
        for scope in [UndoScope::Person, UndoScope::Agent] {
            self.index.retain_in(scope, undo, redo);
        }
        self.index.collect_garbage(&mut self.blobs);
    }

    /// [`SlideSession::retain_steps`] for one undo scope's steps (the engine keeps one history
    /// with each step's scope).
    pub fn retain_steps_in(&mut self, scope: UndoScope, undo: usize, redo: usize) {
        self.index.retain_in(scope, undo, redo);
        self.index.collect_garbage(&mut self.blobs);
    }

    /// Undo and redo steps reachable, both scopes' together ([`SlideSession::steps_in`]).
    pub fn steps(&self) -> (usize, usize) {
        let ((undo, redo), (agent_undo, agent_redo)) = (self.steps_in(UndoScope::Person), self.steps_in(UndoScope::Agent));
        (undo + agent_undo, redo + agent_redo)
    }

    /// Undo and redo steps of one scope, the person's or the agent's, that can be taken: those
    /// [`SlideSession::retain_steps_in`] left that the KDM state still holds. It keeps the newest
    /// hundred of each scope, and none after an import that ends its histories.
    pub fn steps_in(&self, scope: UndoScope) -> (usize, usize) {
        let steps = self.index.steps(scope);
        (steps.undo.len(), steps.redo.len())
    }

    /// The edits ([`SlideSession::writes_for`]) each of those steps holds changes of, the newest
    /// first: of the undo steps and of the redo steps, the next to take first. The steps are the
    /// KDM state's own, whatever live editing made of them: those the others agreed to at once are
    /// one step of several edits, one agreed to in part is two of the same edit, and one whose
    /// objects another deleted is gone.
    pub fn edits_in(&self, scope: UndoScope) -> (Vec<Vec<u64>>, Vec<Vec<u64>>) {
        let steps = self.index.steps(scope);
        let edits = |stack: &[Step]| stack.iter().rev().map(Step::edits).collect();
        (edits(&steps.undo), edits(&steps.redo))
    }

    /// Lets go of the steps the KDM state holds no more (the oldest beyond a hundred of a scope,
    /// those its log cannot take back any longer, all after an import that ends its histories),
    /// then of the blobs nothing needs.
    fn drop_unneeded(&mut self) {
        for scope in [UndoScope::Person, UndoScope::Agent] {
            self.index.retain_in(scope, self.kdm_state.undo_depth(scope), self.kdm_state.redo_depth(scope));
        }
        self.index.collect_garbage(&mut self.blobs);
    }

    /// Imports remote or stored changes (their blobs added first, [`SlideSession::add_blobs`]),
    /// repairs the merged state and patches the view. An import whose repair or view load fails
    /// has still imported its changes: [`SlideSession::view_loaded`] tells whether the view
    /// followed.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        self.kdm_state.import_changes(bytes).map_err(kit_err)?;
        let (damage, _) = self.settle();
        self.index.imported();
        self.drop_unneeded();
        damage
    }

    /// An ordered live operation the SDK routed through the import port (Kit UI protocol
    /// `live-editing`, data model L1 to L9): start, acknowledge, or receive the next agreed batch
    /// underneath this writer's pending transactions. On receive the repair of each rebased
    /// transaction (this writer's numbers that an agreed creation took, the deck's repair, the
    /// kit's batch check) is written in that transaction, so it travels with it when submitted, and
    /// a follower that only applies agreed batches writes nothing of its own. The view follows.
    pub fn import_live(&mut self, request: kition_kit::kdm::live_port::LiveRequest) -> Result<Damage> {
        use kition_kit::kdm::live_port::LiveRequest;
        let mut renumbered = crate::stored::Renumbered::default();
        let mut settled = false;
        match request {
            LiveRequest::Receive(seq, bytes, check) => {
                let span = live_steps::span(&bytes);
                let last = change_number(&self.kdm_state.version());
                // What the pending changes do, to know those that are left of them.
                let pending = if span.is_some_and(|(agreed, _)| agreed < last) { live_steps::pending(&self.kdm_state) } else { Vec::new() };
                let (ids, local) = (self.model.ids(), &self.local);
                self.kdm_state
                    .receive_live_repaired(seq, &bytes, |tx, changed| {
                        crate::stored::live_numbers(tx, changed, &mut renumbered)?;
                        settled |=
                            crate::validate::validate_with_view(tx, changed, ids, local).map_err(|error| KdmError::Engine(error.to_string()))?.1;
                        if let Some(check) = &check {
                            check(tx)?;
                        }
                        Ok(())
                    })
                    .map_err(kit_err)?;
                if let Some((agreed, count)) = span
                    && !pending.is_empty()
                {
                    let now = live_steps::pending(&self.kdm_state);
                    // The step of a gesture under way goes on, unless nothing of it is left.
                    if now.len() < pending.len() {
                        self.end_group();
                    }
                    self.index.rebased(agreed, &live_steps::renumbered(&pending, &now, agreed, agreed.saturating_add(count)));
                }
            }
            LiveRequest::Accept(seq, bytes) => {
                let span = live_steps::span(&bytes);
                self.kdm_state.accept_live(seq, &bytes).map_err(kit_err)?;
                if let Some((after, count)) = span {
                    self.index.agreed(after, after.saturating_add(count));
                }
                // What the others agreed to is a step: a gesture under way goes on in another.
                self.end_group();
            }
            other => {
                other.apply(&mut self.kdm_state, |_, _| Ok(())).map_err(kit_err)?;
                self.end_group();
            }
        }
        if settled {
            self.local = LocalRepair::settled();
        }
        self.model.share(&self.blobs);
        self.model.renumber(&renumbered, &self.kdm_state, &self.blobs)?;
        let (damage, _) = self.settle_with(false, &mut None);
        self.index.imported();
        self.drop_unneeded();
        damage
    }

    /// Takes a draft's changes (made on a fork of this KDM state) in as one transaction of `origin`
    /// (`KdmState::merge_changes_repaired`), the repair of the merged state ([`crate::validate`])
    /// in the same change and undo step, so one undo gives back the exact state before. The step
    /// is the **person's** who accepts it (data model rule M12a), even when `origin` is an agent's
    /// (the host records the draft's author as the origin); none for a `system` or `import`
    /// origin. Patches the view as an import does; add the draft's blobs first
    /// ([`SlideSession::add_blobs`]). Answers the undo scope of the step it made (`None`: none)
    /// and the damage. A refused merge, or one whose repair fails, changes nothing.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        if UndoScope::of(origin.kind).is_some() {
            self.end_group();
        }
        let before = self.kdm_state.version();
        let (ids, local) = (self.model.ids(), &self.local);
        let mut settled = false;
        let merged = self
            .kdm_state
            .merge_changes_repaired(bytes, origin, |tx, changed| {
                settled = crate::validate::validate_with_view(tx, changed, ids, local)?.1;
                Ok(())
            })
            .map_err(kit_err)?;
        if settled {
            self.local = LocalRepair::settled();
        }
        self.took_in(before, merged.scope)
    }

    /// The replicated state merging a draft's changes would give, the repair of the merged state
    /// ([`crate::validate`]) included as [`SlideSession::merge_changes`] runs it
    /// (`KdmState::merged_state_repaired`, on a copy): a draft's preview (`compareChanges`) is what
    /// accepting it gives, a drafted animation of a shape deleted meanwhile gone. Nothing changes.
    /// Refuses what the merge refuses.
    pub fn merged_state(&self, bytes: &[u8]) -> Result<serde_json::Value> {
        let (ids, local) = (self.model.ids(), &self.local);
        self.kdm_state
            .merged_state_repaired(bytes, |tx, changed| {
                crate::validate::validate_with_view(tx, changed, ids, local)?;
                Ok(())
            })
            .map_err(kit_err)
    }

    /// Writes the state `snapshot` holds (a snapshot or content of this document, as a host's
    /// checkpoint keeps it) over the KDM state as one transaction of `origin`, keyed by object id
    /// (`kition_kit::session::write_state`), so every object the two share keeps its id, with the
    /// repair of the restored state ([`crate::validate`]) in the same change: one undo step of
    /// its scope (the exact state before on undo) unless `origin` is a `system` or `import` one.
    /// Nothing changes (no change, no step, the version stays) when the states are equal, nor
    /// when the repair takes back all the restore wrote (`KdmState::transact_unless_unchanged`).
    /// Refuses another document's snapshot. Add the blobs it references first. Answers the undo
    /// scope of the step it made and the damage.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        self.end_group();
        let schema = SlideModel::schema();
        let loaded = KdmState::load(Arc::clone(&schema), snapshot, ActorId::random()).map_err(kit_err)?;
        if loaded.doc_id() != self.kdm_state.doc_id() {
            return Err(kit_err(KdmError::WrongDocument { expected: self.kdm_state.doc_id().to_string(), found: loaded.doc_id().to_string() }));
        }
        let (now, then) = (kition_kit::session::state(&self.kdm_state)?, kition_kit::session::state(&loaded)?);
        if now == then {
            return Ok((None, Damage::None));
        }
        let before = self.kdm_state.version();
        let changed: BTreeSet<ObjectId> =
            now.keys().chain(then.keys()).filter(|id| now.get(*id) != then.get(*id)).map(ObjectId::from_string).collect();
        let (ids, local) = (self.model.ids(), &self.local);
        let mut settled = false;
        let result = self.kdm_state.transact_unless_unchanged(origin, |tx| {
            kition_kit::session::write_state(tx, &schema, &now, &then).map_err(kdm_err)?;
            settled = crate::validate::validate_with_view(tx, &changed, ids, local)?.1;
            Ok(())
        });
        if let Err(error) = result {
            self.kdm_state.take_changed();
            return Err(kit_err(error));
        }
        if settled {
            self.local = LocalRepair::settled();
        }
        self.took_in(before, UndoScope::of(origin.kind))
    }

    /// After a merge or a restore wrote one transaction since `before`, repaired in it: patches
    /// the view as an import does, the read repair after it joining the transaction's undo step,
    /// and counts the transaction as an undo step of `scope` (`None`: a `system` or `import` one,
    /// or one that changed nothing: no undo step). Answers the scope the step is in (`None` also
    /// when the read repair took back all the merge did). A failed view load is the error, as an
    /// import's is: the transaction stays ([`SlideSession::view_loaded`] tells whether the view
    /// followed).
    fn took_in(&mut self, before: Version, scope: Option<UndoScope>) -> Result<(Option<UndoScope>, Damage)> {
        let wrote = self.kdm_state.version() != before;
        let mut step = scope.filter(|_| wrote);
        let (damage, moved) = self.settle_with(false, &mut step);
        if let Some(scope) = step {
            let changes = change_number(&before).saturating_add(1)..=change_number(&self.kdm_state.version());
            let step = self.kdm_state.undo_step(scope);
            self.index.push_step(scope, changes.map(|seq| Part { seq, edit: self.edit, step }).collect(), moved);
        }
        self.index.imported();
        self.drop_unneeded();
        damage.map(|damage| (step, damage))
    }

    /// Whether the view matches the KDM state as it is now (its own read succeeds).
    pub fn view_loaded(&self) -> bool {
        read_shared(&self.kdm_state, &self.blobs, &Known::default()).is_ok()
    }

    pub fn export_changes(&self, since: &Version) -> Result<Vec<u8>> {
        self.kdm_state.export_changes(since).map_err(kit_err)
    }

    pub fn version(&self) -> Version {
        self.kdm_state.version()
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.kdm_state.snapshot().map_err(kit_err)
    }

    pub fn state_hash(&self) -> Result<String> {
        self.kdm_state.state_hash().map_err(kit_err)
    }

    pub fn doc_id(&self) -> DocId {
        self.kdm_state.doc_id()
    }

    /// Forgets what local writes left, so the next repair after a deletion checks everything.
    #[cfg(test)]
    pub(crate) fn forget_local_repair(&mut self) {
        self.local = LocalRepair::unknown();
    }

    /// Repairs everything now, as after a merge that deleted what no slide holds (a test's
    /// starting point: a KDM state whose local writes are all repaired).
    #[cfg(test)]
    pub(crate) fn repair_all(&mut self) {
        let result = self.kdm_state.transact(&Origin::system("repair"), |tx| crate::validate::validate_all(tx).map(|_| ()));
        let changed = self.kdm_state.take_changed();
        result.unwrap_or_else(|error| panic!("repair: {error}"));
        self.local = LocalRepair::settled();
        self.refresh(&changed).unwrap_or_else(|error| panic!("refresh: {error}"));
    }

    pub fn kdm_state(&self) -> &KdmState {
        &self.kdm_state
    }

    /// The blobs the KDM state references or an undo, redo or pending import can still need.
    pub fn blobs(&self) -> &MemoryBlobs {
        &self.blobs
    }

    /// The hashes of the assets the KDM state's current state references (a `Media` object's
    /// `kition-asset:` reference), sorted.
    pub fn assets(&self) -> Vec<String> {
        let mut out = self.index.referenced();
        out.sort();
        out
    }

    /// The hashes of the assets the view reads as empty bytes because the engine was not given
    /// them yet (the editor reads them from the host, [`SlideSession::add_blobs`]), sorted.
    pub fn missing_assets(&self) -> Vec<String> {
        let mut out: Vec<String> = self.awaited(self.slide_file()).into_iter().map(|(_, hash)| hash).collect();
        out.sort();
        out.dedup();
        out
    }

    /// The media of `file` (the view, or the view with changes not recorded yet) whose bytes the
    /// engine was not given, each with the hash of the asset it names.
    pub fn awaited(&self, file: &SlideFile) -> Vec<(MediaId, String)> {
        self.model.awaited(&self.kdm_state, file)
    }

    /// The KDM state as recording `after` would leave it, on a copy: nothing is recorded, and what
    /// `after` does not change (an asset whose bytes are not here) is named as it is.
    pub fn state_with(&self, after: &SlideFile) -> Result<KdmState> {
        let mut copy = KdmState::load(SlideModel::schema(), &self.kdm_state.snapshot()?, ActorId::random()).map_err(kit_err)?;
        let (mut ids, mut blobs) = (self.model.ids().clone(), self.blobs.clone());
        copy.transact(&Origin::system("save"), |tx| {
            if self.comment_only {
                write_comment_changes(tx, &self.model.slide_file, after, &mut ids).map(|_| ())
            } else {
                write_changes(tx, &self.model.slide_file, after, &mut ids, &mut blobs).map(|_| ())
            }
        })
        .map_err(kit_err)?;
        Ok(copy)
    }

    /// Adds asset bytes by hash (the editor read them from the host's asset store, or a file
    /// brought them): kept while referenced, or until the next import. Bytes that arrive after the
    /// changes naming them (the view showed that media empty) reload the view; answers whether it
    /// did, so the engine takes the new view. A change never carries bytes, only the references
    /// ([`crate::asset`]).
    pub fn add_blobs(&mut self, blobs: &MemoryBlobs) -> Result<bool> {
        for (hash, bytes) in &blobs.0 {
            self.blobs.0.entry(hash.clone()).or_insert_with(|| bytes.clone());
        }
        crate::asset::remember(&self.blobs);
        self.index.protect(blobs.0.keys().cloned());
        if !self.model.awaits_any_of(blobs) {
            return Ok(false);
        }
        self.model.share(&self.blobs);
        self.model.apply(&self.kdm_state, &BTreeSet::new(), &self.blobs)?;
        Ok(true)
    }

    /// As `KitSession`'s: repairs what changed in a `system` transaction (not an undo step), then
    /// patches the view with both; the view follows the KDM state even if the repair fails. Also
    /// answers which blobs moved (the index is updated either way).
    fn settle(&mut self) -> (Result<Damage>, Moved) {
        self.settle_with(true, &mut None)
    }

    /// [`SlideSession::settle`]; without `repair` when the change was repaired in itself (a merged
    /// draft, a restore). The read repair joins `step`'s undo step when there is one
    /// ([`SlideSession::repair_read`]).
    fn settle_with(&mut self, repair: bool, step: &mut Option<UndoScope>) -> (Result<Damage>, Moved) {
        let mut changed = self.kdm_state.take_changed();
        // The full check's result on a copy, for the property test of the targeted repair (after a
        // change repaired in itself, the full check must find nothing more to write).
        #[cfg(test)]
        let full = crate::validate::tests::full_repair(&self.kdm_state, &changed);
        let repaired = if changed.is_empty() || !repair {
            Ok(())
        } else {
            let mut kit_error = None;
            // The view still shows the state before the change: it tells where deleted objects
            // lived, so a slide's deletion repairs only what can name its objects.
            let (ids, local) = (self.model.ids(), &self.local);
            let mut settled = false;
            let result = self.kdm_state.transact(&Origin::system("repair"), |tx: &mut Tx<'_>| {
                crate::validate::validate_with_view(tx, &changed, ids, local).map(|(_, done)| settled = done).map_err(kit_err).map_err(|error| {
                    let message = error.to_string();
                    kit_error = Some(error);
                    KdmError::Engine(message)
                })
            });
            if settled && result.is_ok() {
                self.local = LocalRepair::settled();
            }
            match (result, kit_error) {
                (_, Some(error)) => Err(error),
                (result, None) => result.map_err(kit_err),
            }
        };
        #[cfg(test)]
        crate::validate::tests::compare(full.filter(|_| repaired.is_ok()), &self.kdm_state);
        changed.extend(self.kdm_state.take_changed());
        let moved = self.index.update(&self.kdm_state, &changed);
        let damage = self.refresh(&changed).and_then(|damage| repaired.map(|()| damage));
        let damage = match damage {
            Ok(damage) => self.repair_read(step).map(|repaired| if repaired { Damage::Full } else { damage }),
            failed => failed,
        };
        (damage, moved)
    }

    /// The read repair (`crate::siblings`): what the view shows that the KDM state does not hold yet
    /// (a paragraph or a comment listed twice), written as a `system` transaction (not an undo
    /// step), then the view refreshed. After a merged draft or a restore (`step`: the undo step it
    /// recorded, the KDM state's newest change) the write joins that step instead
    /// (`KdmState::transact_in_step`), so its undo takes both back; `step` becomes `None` when the
    /// step, with the repair, changes nothing anymore and was dropped. Answers whether it wrote.
    fn repair_read(&mut self, step: &mut Option<UndoScope>) -> Result<bool> {
        let fixes = siblings::plan(&self.kdm_state, self.model.ids());
        // A commenter leaves them to an editor: the view shows them listed once either way.
        let threads = if self.comment_only { Vec::new() } else { self.model.ids().relist.clone() };
        if fixes.is_empty() && threads.is_empty() {
            return Ok(false);
        }
        let origin = Origin::system("repair");
        let result = match *step {
            Some(scope) => self
                .kdm_state
                .transact_in_step(scope, &origin, |tx| Ok(siblings::apply(tx, &fixes)? | crate::comments::repair(tx, &threads)?))
                .map(|(wrote, kept)| {
                    *step = kept;
                    wrote
                }),
            None => self.kdm_state.transact(&origin, |tx| Ok(siblings::apply(tx, &fixes)? | crate::comments::repair(tx, &threads)?)),
        };
        let changed = self.kdm_state.take_changed();
        let wrote = result.map_err(kit_err)?;
        self.index.update(&self.kdm_state, &changed);
        self.refresh(&changed)?;
        Ok(wrote)
    }

    fn refresh(&mut self, changed: &BTreeSet<ObjectId>) -> Result<Damage> {
        if changed.is_empty() {
            return Ok(Damage::None);
        }
        self.model.share(&self.blobs);
        self.model.apply(&self.kdm_state, changed, &self.blobs)
    }
}
