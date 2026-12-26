//! Which of this writer's pending changes an ordered batch of live editing left, and under which
//! numbers, for the undo steps ([`crate::blob_gc`]).
//!
//! `KdmState::receive_live` puts another writer's batch under the pending changes: each is carried
//! over it and written again in order, numbered on from the batch, except one with nothing left to
//! act on (its objects deleted by the batch), which is gone. The KDM state says how many are left
//! but not which: they are told by what they do, read from the pending changes before and after
//! ([`KdmState::export_live`]).

use std::collections::HashMap;

use kition_kit::kdm::{KdmState, Version};
use serde_json::Value;

/// The number of the change a version is at: its bytes are the line's sixteen, then the number.
pub(crate) fn change_number(version: &Version) -> u64 {
    version.encode().last_chunk().map_or(0, |seq| u64::from_be_bytes(*seq))
}

/// The changes a batch carries: the number they follow and how many they are. `None` for bytes
/// that are no batch (the KDM state refuses them).
pub(crate) fn span(batch: &[u8]) -> Option<(u64, u64)> {
    let batch: Value = serde_json::from_slice(batch).ok()?;
    let after = batch.pointer("/after/seq")?.as_u64()?;
    Some((after, u64::try_from(batch.get("changes")?.as_array()?.len()).ok()?))
}

/// What a change does: each of its operations with its words, value or object, and without the
/// place and what it replaces, which another's batch under it moves and changes.
pub(crate) type Deeds = Vec<(String, String)>;

/// What each pending change does, in order.
pub(crate) fn pending(kdm_state: &KdmState) -> Vec<Deeds> {
    let changes = kdm_state.export_live().ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let changes = changes.as_ref().and_then(|value| value.get("changes")).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    changes.iter().map(|change| change.get("ops").and_then(Value::as_array).map_or_else(Vec::new, |ops| ops.iter().map(deed).collect())).collect()
}

/// One operation: where it acts (its kind, object and field), and with what.
fn deed(op: &Value) -> (String, String) {
    let part = |key: &str| op.get(key).map(Value::to_string).unwrap_or_default();
    let place = ["op", "id", "field"].map(part).join(" ");
    let mut with = ["key", "item", "node", "text", "value"].map(part).join(" ");
    if op.get("op").and_then(Value::as_str) == Some("textDelete") {
        with = part("was");
    }
    (place, with)
}

/// How much of `now` the change `was` did: its operations found in it, the same ones above those
/// that only act on the same field.
fn likeness(was: &Deeds, now: &Deeds) -> u64 {
    let (mut same, mut near): (HashMap<&(String, String), u64>, HashMap<&str, u64>) = Default::default();
    for deed in now {
        *same.entry(deed).or_default() += 1;
        *near.entry(&deed.0).or_default() += 1;
    }
    let mut found = 0;
    let mut others = Vec::new();
    for deed in was {
        match (same.get_mut(deed), near.get_mut(deed.0.as_str())) {
            (Some(left), Some(place)) if *left > 0 => {
                *left -= 1;
                *place -= 1;
                found += 16;
            }
            _ => others.push(deed),
        }
    }
    for deed in others {
        if let Some(place) = near.get_mut(deed.0.as_str()).filter(|place| **place > 0) {
            *place -= 1;
            found += 1;
        }
    }
    found
}

/// The number each change pending before (`was`, the first numbered `agreed + 1`) has now that
/// those left of them (`now`) follow `end`: in the same order, each the one it is most like. The
/// changes that are gone have none.
pub(crate) fn renumbered(was: &[Deeds], now: &[Deeds], agreed: u64, end: u64) -> HashMap<u64, u64> {
    let number = |from: u64, at: usize| from.saturating_add(u64::try_from(at).unwrap_or(u64::MAX)).saturating_add(1);
    if was.len() == now.len() {
        return (0..was.len()).map(|at| (number(agreed, at), number(end, at))).collect();
    }
    // The best score of the first `n` left among the first `w` pending, and whether the last
    // pending one is the last left there.
    let mut table: Vec<Vec<Option<(u64, bool)>>> = Vec::with_capacity(was.len() + 1);
    let mut row = vec![None; now.len() + 1];
    if let Some(none) = row.first_mut() {
        *none = Some((0, false));
    }
    table.push(row.clone());
    for deeds in was {
        let mut next = row.clone();
        for (n, other) in now.iter().enumerate() {
            let score = |at: usize| row.get(at).copied().flatten().map(|(score, _)| score);
            let taken = score(n).map(|score| score + likeness(deeds, other));
            let best = match (taken, score(n + 1)) {
                (Some(taken), kept) if kept.is_none_or(|kept| taken > kept) => Some((taken, true)),
                (_, kept) => kept.map(|kept| (kept, false)),
            };
            if let Some(slot) = next.get_mut(n + 1) {
                *slot = best;
            }
        }
        row = next;
        table.push(row.clone());
    }
    let mut numbers = HashMap::new();
    let mut n = now.len();
    for w in (0..was.len()).rev() {
        if n > 0 && table.get(w + 1).and_then(|row| row.get(n)).copied().flatten().is_some_and(|(_, taken)| taken) {
            n -= 1;
            numbers.insert(number(agreed, w), number(end, n));
        }
    }
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deeds(words: &[&str]) -> Deeds {
        words.iter().map(|word| word.split_once(' ').map_or(((*word).into(), String::new()), |(a, b)| (a.into(), b.into()))).collect()
    }

    fn left(was: &[&[&str]], now: &[&[&str]]) -> Vec<(u64, u64)> {
        let read = |changes: &[&[&str]]| changes.iter().map(|change| deeds(change)).collect::<Vec<_>>();
        let mut numbers: Vec<_> = renumbered(&read(was), &read(now), 10, 12).into_iter().collect();
        numbers.sort_unstable();
        numbers
    }

    #[test]
    fn the_changes_left_are_told_by_what_they_do() {
        let (x, y, z): (&[&str], &[&str], &[&str]) = (&["set:A.text x"], &["set:B.frame 1"], &["set:A.text z"]);
        assert_eq!(left(&[x, y], &[x, y]), [(11, 13), (12, 14)], "all are left");
        assert_eq!(left(&[x, y], &[x]), [(11, 13)], "the last is gone");
        assert_eq!(left(&[y, x], &[x]), [(12, 13)], "the first is gone");
        assert_eq!(left(&[x, y, z], &[x, z]), [(11, 13), (13, 14)], "the one between is gone");
        assert_eq!(left(&[x, y, z], &[z]), [(13, 13)], "the same field, other words");
        assert!(left(&[x, y], &[]).is_empty(), "none is left");
    }

    #[test]
    fn a_change_that_lost_a_part_or_gained_a_repair_is_the_same_change() {
        let (both, one, other): (&[&str], &[&str], &[&str]) =
            (&["set:A.fill r", "set:B.fill r"], &["set:B.fill r", "set:C.id 9"], &["set:A.frame 1"]);
        assert_eq!(left(&[both, other], &[one]), [(11, 13)]);
        assert_eq!(left(&[other, both], &[one]), [(12, 13)]);
    }
}
