//! Which blobs a [`crate::SlideSession`] still needs, so the rest can be dropped (copied from
//! Kition Photo's `kdm-model`, same owner and licence; only [`object_blobs`] is Slide's own).
//!
//! A blob is kept while the KDM state's current state references it, while an undo or redo step
//! this session can still take might bring it back, or while it waits to be imported (blobs a
//! peer sent before its changes). Everything else (the bytes of a picture deleted and its undo
//! step trimmed from history) is garbage: without this a long session keeps every picture, video
//! and sound it ever held.
//!
//! The current state's references are counted per object, updated from the objects each
//! transaction, undo, redo or import changed, so nothing rescans the whole document. Each undo
//! step keeps the blobs its transaction displaced (to undo it) and added (to redo it after an
//! undo, even if a collaborator overwrote them meanwhile); a redo step keeps the same for the undo
//! that made it.
//!
//! The steps are the KDM state's own, change for change ([`Step`]): each knows its changes by
//! their number and the edit that made each, so the engine finds the steps of an edit also after
//! live editing cut one in two, joined several or dropped one.

use std::collections::{BTreeSet, HashMap, HashSet};

use kition_kit::kdm::{KdmState, ObjectId, UndoScope};
use serde_json::Value;

use crate::MemoryBlobs;

/// The blob hashes one KDM state operation stopped and started referencing.
#[derive(Default)]
pub(crate) struct Moved {
    pub displaced: HashSet<String>,
    pub added: HashSet<String>,
}

impl Moved {
    fn all(self) -> HashSet<String> {
        let mut all = self.displaced;
        all.extend(self.added);
        all
    }
}

/// One change of a step: its number among the KDM state's changes, the edit it was written for
/// ([`crate::SlideSession::writes_for`]), and the number of the step the KDM state made it in
/// (`KdmState::undo_step`), which it keeps when live editing makes several steps one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub seq: u64,
    pub edit: u64,
    pub step: u64,
}

/// One undo or redo step of the KDM state.
#[derive(Clone, Debug, Default)]
pub(crate) struct Step {
    /// Its changes, oldest first; none when the undo or redo that made it changed nothing.
    parts: Vec<Part>,
    /// The edits of the steps an undo or a redo made it of, the one it took back first.
    of: Vec<u64>,
    /// The blobs it can bring back.
    blobs: HashSet<String>,
}

impl Step {
    /// The edits the step holds changes of, the newest first.
    pub fn edits(&self) -> Vec<u64> {
        let mut edits: Vec<u64> = Vec::new();
        for edit in self.parts.iter().rev().map(|part| part.edit).chain(self.of.iter().copied()) {
            if !edits.contains(&edit) {
                edits.push(edit);
            }
        }
        edits
    }
}

/// The steps of one undo scope (KitModel M12a), the next to take last.
#[derive(Debug, Default)]
pub(crate) struct Steps {
    pub undo: Vec<Step>,
    pub redo: Vec<Step>,
}

#[derive(Default)]
pub(crate) struct BlobIndex {
    by_object: HashMap<ObjectId, Vec<String>>,
    refs: HashMap<String, u32>,
    person: Steps,
    agent: Steps,
    /// Blobs added for changes not imported yet.
    pending: HashSet<String>,
}

/// The hash of every asset reference (`kition-asset:<sha256>`) inside `value`.
fn collect(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(reference) => {
            if let Some(hash) = crate::asset::asset_hash_of(reference) {
                out.push(hash.to_owned());
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect(item, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
        _ => {}
    }
}

/// The assets object `id` references (none if it no longer exists): a `Media` object's `blob` (a
/// `kition-asset:` reference), the only asset field of `kit.slide`'s schema.
fn object_blobs(kdm_state: &KdmState, id: &ObjectId) -> Vec<String> {
    let mut out = Vec::new();
    if kdm_state.exists(id)
        && matches!(kdm_state.object_type(id).as_deref(), Ok("Media"))
        && let Ok(value) = kdm_state.get(id, "blob")
    {
        collect(&value, &mut out);
    }
    out
}

impl BlobIndex {
    /// Indexes every object of a freshly loaded or created KDM state.
    pub fn build(kdm_state: &KdmState) -> Self {
        let mut index = Self::default();
        let all: BTreeSet<ObjectId> = kdm_state.objects_of_type("Media").into_iter().collect();
        index.update(kdm_state, &all);
        index
    }

    /// Re-reads the references of the `changed` objects.
    ///
    /// An object's field can list the same hash more than once (two tiles sharing one default
    /// pixel): `before` and `now` are counted as multisets, and only a hash's *net* change in
    /// how many times this one object lists it touches `refs`. Without that, a hash an object
    /// keeps listing (one tile painted while another of the same object is untouched) would
    /// drop to a transient zero and look "gained" again from nothing, even though nothing about
    /// it changed; that falsely marked it `Moved::added` for every later change to the object,
    /// not just the one that actually first added it.
    pub fn update(&mut self, kdm_state: &KdmState, changed: &BTreeSet<ObjectId>) -> Moved {
        let mut dropped = Vec::new();
        let mut gained = Vec::new();
        for id in changed {
            let now = object_blobs(kdm_state, id);
            let before = if now.is_empty() { self.by_object.remove(id) } else { self.by_object.insert(id.clone(), now.clone()) }.unwrap_or_default();
            let mut before_counts: HashMap<&str, i64> = HashMap::new();
            for hash in &before {
                *before_counts.entry(hash.as_str()).or_insert(0) += 1;
            }
            let mut now_counts: HashMap<&str, i64> = HashMap::new();
            for hash in &now {
                *now_counts.entry(hash.as_str()).or_insert(0) += 1;
            }
            let mut hashes: BTreeSet<&str> = before_counts.keys().copied().collect();
            hashes.extend(now_counts.keys().copied());
            for hash in hashes {
                let delta = now_counts.get(hash).copied().unwrap_or(0) - before_counts.get(hash).copied().unwrap_or(0);
                if delta > 0 {
                    let count = self.refs.entry(hash.to_owned()).or_insert(0);
                    if *count == 0 {
                        gained.push(hash.to_owned());
                    }
                    *count += u32::try_from(delta).unwrap_or(u32::MAX);
                } else if delta < 0
                    && let Some(count) = self.refs.get_mut(hash)
                {
                    *count = count.saturating_sub(u32::try_from(-delta).unwrap_or(u32::MAX));
                    if *count == 0 {
                        self.refs.remove(hash);
                        dropped.push(hash.to_owned());
                    }
                }
            }
        }
        let mut moved = Moved::default();
        for hash in dropped {
            if !self.refs.contains_key(&hash) {
                moved.displaced.insert(hash);
            }
        }
        for hash in gained {
            if !moved.displaced.remove(&hash) {
                moved.added.insert(hash);
            }
        }
        moved
    }

    pub fn steps(&self, scope: UndoScope) -> &Steps {
        match scope {
            UndoScope::Person => &self.person,
            UndoScope::Agent => &self.agent,
        }
    }

    fn steps_mut(&mut self, scope: UndoScope) -> &mut Steps {
        match scope {
            UndoScope::Person => &mut self.person,
            UndoScope::Agent => &mut self.agent,
        }
    }

    /// A transaction of `scope` that became a new undo step: it clears that scope's redo steps,
    /// as the KDM state does; the other scope's stay (M12a).
    pub fn push_step(&mut self, scope: UndoScope, parts: Vec<Part>, moved: Moved) {
        let steps = self.steps_mut(scope);
        steps.undo.push(Step { parts, of: Vec::new(), blobs: moved.all() });
        steps.redo.clear();
    }

    /// A transaction that joined the top undo step of `scope` (an open undo group's, or
    /// `KdmState::transact_in_step`), with its change when it wrote one: the step keeps what it
    /// moved too.
    pub fn join_step(&mut self, scope: UndoScope, part: Option<Part>, moved: Moved) {
        if let Some(step) = self.steps_mut(scope).undo.last_mut() {
            step.parts.extend(part);
            step.blobs.extend(moved.all());
        }
    }

    /// The top undo step of `scope` was dropped: with what joined it, it changed nothing.
    pub fn drop_step(&mut self, scope: UndoScope) {
        self.steps_mut(scope).undo.pop();
    }

    /// The newest change of the top undo step of `scope`.
    pub fn newest(&self, scope: UndoScope) -> Option<Part> {
        self.steps(scope).undo.last().and_then(|step| step.parts.last()).copied()
    }

    /// Whether an undo step of `scope` has a change written for `edit`.
    pub fn wrote(&self, scope: UndoScope, edit: u64) -> bool {
        self.steps(scope).undo.iter().any(|step| step.parts.iter().any(|part| part.edit == edit))
    }

    /// The step `step` of `scope` was taken back for good (`KdmState::take_back_step`): its changes
    /// leave the undo steps, and those the others agreed to with it stay the step they are.
    pub fn taken_back(&mut self, scope: UndoScope, step: u64) {
        self.steps_mut(scope).undo.retain_mut(|held| {
            let had = held.parts.len();
            held.parts.retain(|part| part.step != step);
            held.parts.len() == had || !held.parts.is_empty()
        });
    }

    /// An undo (`undo`) or a redo of `scope` took `taken` steps off the KDM state's stack: the steps
    /// it passed over (their objects gone since) and, when `done`, the one it took back. They leave
    /// this stack too; with one taken back, they become that scope's one next step on the other
    /// stack, keeping what any of them can bring back and what the call moved. `change`: the
    /// change it wrote, when it wrote one, and the number of the step it is.
    pub fn stepped(&mut self, scope: UndoScope, undo: bool, taken: usize, done: bool, change: Option<(u64, u64)>, moved: Moved) {
        let steps = self.steps_mut(scope);
        let (from, to) = if undo { (&mut steps.undo, &mut steps.redo) } else { (&mut steps.redo, &mut steps.undo) };
        let held = from.len().min(taken);
        let off = from.split_off(from.len() - held);
        if !done {
            return;
        }
        let mut made = Step { blobs: moved.all(), ..Step::default() };
        // The one taken back is the oldest of them; one this index let go of has no edit here.
        if held == taken {
            for edit in off.iter().flat_map(Step::edits) {
                if !made.of.contains(&edit) {
                    made.of.push(edit);
                }
            }
        }
        for step in off {
            made.blobs.extend(step.blobs);
        }
        let edit = made.of.first().copied().unwrap_or_default();
        made.parts.extend(change.map(|(seq, step)| Part { seq, edit, step }));
        to.push(made);
    }

    /// The others agreed to the changes after `after` up to `end` (`KdmState::accept_live`): the
    /// KDM state ends the step they end in there, even in the middle of an edit, and makes the
    /// steps wholly within them one.
    pub fn agreed(&mut self, after: u64, end: u64) {
        for steps in [&mut self.person, &mut self.agent] {
            let undo = &mut steps.undo;
            let cut = undo.iter().enumerate().find_map(|(at, step)| {
                let within = step.parts.partition_point(|part| part.seq <= end);
                (within > 0 && within < step.parts.len()).then_some((at, within))
            });
            if let Some((at, within)) = cut
                && let Some(step) = undo.get_mut(at)
            {
                let later = Step { parts: step.parts.split_off(within), of: Vec::new(), blobs: step.blobs.clone() };
                undo.insert(at + 1, later);
            }
            let within = |step: &Step| step.parts.iter().all(|part| part.seq > after && part.seq <= end);
            let Some(start) = undo.iter().position(within) else { continue };
            let count = undo.iter().skip(start).take_while(|step| within(step)).count();
            let more: Vec<Step> = undo.drain(start + 1..start + count).collect();
            let Some(first) = undo.get_mut(start) else { continue };
            for step in more {
                first.parts.extend(step.parts);
                let older = std::mem::replace(&mut first.of, step.of);
                first.of.extend(older);
                first.blobs.extend(step.blobs);
            }
        }
    }

    /// Another's changes came in under those after `agreed` (`KdmState::receive_live`): `now` is
    /// the number each of these has now, and those not in it are gone, their objects deleted; so
    /// is a step with none left.
    pub fn rebased(&mut self, agreed: u64, now: &HashMap<u64, u64>) {
        for steps in [&mut self.person, &mut self.agent] {
            for stack in [&mut steps.undo, &mut steps.redo] {
                for step in stack.iter_mut() {
                    step.parts.retain_mut(|part| {
                        let kept = if part.seq <= agreed { Some(part.seq) } else { now.get(&part.seq).copied() };
                        part.seq = kept.unwrap_or(part.seq);
                        kept.is_some()
                    });
                }
                stack.retain(|step| !step.parts.is_empty());
            }
        }
    }

    /// Every hash the current state references (not the extra copies undo, redo or a pending
    /// import keep around): what a peer starting from nothing needs.
    pub fn referenced(&self) -> Vec<String> {
        self.refs.keys().cloned().collect()
    }

    /// Keeps only the newest `undo` undo steps and the next `redo` redo steps of `scope`: the older
    /// ones can no longer be taken, so their blobs can go.
    pub fn retain_in(&mut self, scope: UndoScope, undo: usize, redo: usize) {
        let steps = self.steps_mut(scope);
        for (stack, keep) in [(&mut steps.undo, undo), (&mut steps.redo, redo)] {
            let extra = stack.len().saturating_sub(keep);
            stack.drain(..extra);
        }
    }

    pub fn protect(&mut self, hashes: impl IntoIterator<Item = String>) {
        self.pending.extend(hashes);
    }

    pub fn imported(&mut self) {
        self.pending.clear();
    }

    /// Drops every blob nothing above needs.
    pub fn collect_garbage(&self, blobs: &mut MemoryBlobs) {
        blobs.0.retain(|hash, _| {
            self.refs.contains_key(hash)
                || self.pending.contains(hash)
                || [&self.person, &self.agent].iter().any(|steps| steps.undo.iter().chain(&steps.redo).any(|step| step.blobs.contains(hash)))
        });
    }
}
