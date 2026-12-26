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

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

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

#[derive(Default)]
pub(crate) struct BlobIndex {
    by_object: HashMap<ObjectId, Vec<String>>,
    refs: HashMap<String, u32>,
    /// What each undo step can bring back, with its undo scope (KitModel M12a), oldest first.
    undo: VecDeque<(UndoScope, HashSet<String>)>,
    /// What each redo step can bring back, with its scope, the next redo last.
    redo: Vec<(UndoScope, HashSet<String>)>,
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

/// `steps`, the next to take last, as `count` steps: the next ones joined, or the next one's repeated.
fn as_many(mut steps: Vec<HashSet<String>>, count: usize) -> Vec<HashSet<String>> {
    while steps.len() > count
        && let Some(next) = steps.pop()
    {
        if let Some(under) = steps.last_mut() {
            under.extend(next);
        }
    }
    let next = steps.last().cloned().unwrap_or_default();
    steps.resize(count, next);
    steps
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

    /// A transaction of `scope` that became a new undo step: it clears that scope's redo steps,
    /// as the KDM state does; the other scope's stay (M12a).
    pub fn push_step(&mut self, scope: UndoScope, moved: Moved) {
        self.undo.push_back((scope, moved.all()));
        self.redo.retain(|(of, _)| *of != scope);
    }

    /// A transaction that joined the top undo step of `scope` (`KdmState::transact_in_step`): the
    /// step keeps what it moved too.
    pub fn join_step(&mut self, scope: UndoScope, moved: Moved) {
        if let Some((_, blobs)) = self.undo.iter_mut().rev().find(|(of, _)| *of == scope) {
            blobs.extend(moved.all());
        }
    }

    /// The top undo step of `scope` was dropped: with what joined it, it changed nothing.
    pub fn drop_step(&mut self, scope: UndoScope) {
        if let Some(i) = self.undo.iter().rposition(|(of, _)| *of == scope) {
            self.undo.remove(i);
        }
    }

    /// An undo (`undo`) or a redo of `scope` took `taken` steps off the KDM state's stack: the steps
    /// it passed over (their objects gone since) and, when `done`, the one it took back. They leave
    /// this stack too; with one taken back, they become that scope's one next step on the other
    /// stack, keeping what any of them can bring back and what the call moved.
    pub fn stepped(&mut self, scope: UndoScope, undo: bool, taken: usize, done: bool, moved: Moved) {
        let mut kept = moved.all();
        for _ in 0..taken {
            let from_undo = if undo { self.undo.iter().rposition(|(of, _)| *of == scope) } else { None };
            let from_redo = if undo { None } else { self.redo.iter().rposition(|(of, _)| *of == scope) };
            let step = match (from_undo, from_redo) {
                (Some(i), _) => self.undo.remove(i).map(|(_, blobs)| blobs),
                (_, Some(i)) => Some(self.redo.remove(i).1),
                (None, None) => None,
            };
            match step {
                Some(blobs) => kept.extend(blobs),
                None => break,
            }
        }
        if !done {
            return;
        }
        if undo {
            self.redo.push((scope, kept));
        } else {
            self.undo.push_back((scope, kept));
        }
    }

    /// Makes `scope`'s steps `undo` to undo and `redo` to redo, as the KDM state counts them after
    /// it made one step of several or several of one, and keeps what any of them can bring back.
    pub fn recount(&mut self, scope: UndoScope, undo: usize, redo: usize) {
        let mut mine: Vec<HashSet<String>> = Vec::new();
        self.undo.retain(|(of, blobs)| {
            if *of == scope {
                mine.push(blobs.clone());
            }
            *of != scope
        });
        self.undo.extend(as_many(mine, undo).into_iter().map(|blobs| (scope, blobs)));
        let mut mine: Vec<HashSet<String>> = Vec::new();
        self.redo.retain(|(of, blobs)| {
            if *of == scope {
                mine.push(blobs.clone());
            }
            *of != scope
        });
        self.redo.extend(as_many(mine, redo).into_iter().map(|blobs| (scope, blobs)));
    }

    pub fn undo_steps_in(&self, scope: UndoScope) -> usize {
        self.undo.iter().filter(|(of, _)| *of == scope).count()
    }

    pub fn redo_steps_in(&self, scope: UndoScope) -> usize {
        self.redo.iter().filter(|(of, _)| *of == scope).count()
    }

    /// Every hash the current state references (not the extra copies undo, redo or a pending
    /// import keep around): what a peer starting from nothing needs.
    pub fn referenced(&self) -> Vec<String> {
        self.refs.keys().cloned().collect()
    }

    /// Keeps only the newest `undo` undo steps and the next `redo` redo steps: the older ones
    /// can no longer be taken, so their blobs can go.
    pub fn retain(&mut self, undo: usize, redo: usize) {
        for scope in [UndoScope::Person, UndoScope::Agent] {
            self.retain_in(scope, undo, redo);
        }
    }

    /// [`BlobIndex::retain`] for one scope's steps, the other scope's untouched.
    pub fn retain_in(&mut self, scope: UndoScope, undo: usize, redo: usize) {
        let mut extra = self.undo_steps_in(scope).saturating_sub(undo);
        self.undo.retain(|(of, _)| {
            let drop = *of == scope && extra > 0;
            extra -= usize::from(drop);
            !drop
        });
        let mut extra = self.redo_steps_in(scope).saturating_sub(redo);
        self.redo.retain(|(of, _)| {
            let drop = *of == scope && extra > 0;
            extra -= usize::from(drop);
            !drop
        });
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
                || self.undo.iter().any(|(_, s)| s.contains(hash))
                || self.redo.iter().any(|(_, s)| s.contains(hash))
        });
    }
}
