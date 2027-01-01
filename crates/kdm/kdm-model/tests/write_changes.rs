//! `write_changes` writes only what differs: one shape's text, one table row and its cells, one
//! slide moved; a paragraph split and merge leave only paragraph text in the fields.

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;

use common::{SharedBlobs, new_kdm_state, person, slide_file};
use kdm_model::{BodyOwner, write_changes};
use kition_kit::kdm::ObjectId;
use kition_slide_model::text::TextBody;
use serde_json::Value;

#[test]
fn editing_one_shapes_text_writes_only_that_text() {
    let blobs = SharedBlobs::default();
    let before = slide_file();
    let (mut kdm_state, mut ids) = new_kdm_state(&before, &blobs);
    kdm_state.take_changed();
    let slide = ids.slides.object(before.slides[0].id).cloned().unwrap_or_else(|| panic!("slide"));
    // Shape "A", not `shapes[0]`: the slide's layout placeholders come first, with empty bodies.
    let index = before.slides[0].shapes.iter().position(|s| s.name == "A").unwrap_or_else(|| panic!("shape A"));
    let object = ids.shape(&slide, before.slides[0].shapes[index].id).cloned().unwrap_or_else(|| panic!("shape"));
    let fields = |kdm_state: &kition_kit::kdm::KdmState| -> Vec<Value> {
        let mut out: Vec<Value> = ["name", "frame", "kind"].iter().map(|f| kdm_state.get(&object, f).unwrap_or(Value::Null)).collect();
        out.extend(
            common::SHAPE_MEMBERS
                .iter()
                .map(|key| Value::Array(vec![Value::String((*key).into()), kdm_state.get(&object, key).unwrap_or(Value::Null)])),
        );
        out
    };
    let untouched = fields(&kdm_state);
    let paragraph = ids.body(&BodyOwner::Shape(object.clone())).unwrap_or_else(|| panic!("a text body")).paragraphs[0].clone();

    let mut after = before.clone();
    Arc::make_mut(&mut after.slides[0]).shapes[index].text = Some(TextBody::plain("Edited"));
    let mut sink = blobs.clone();
    let wrote = kdm_state
        .transact(&person("t"), |tx| write_changes(tx, &before, &after, &mut ids, &mut sink))
        .unwrap_or_else(|error| panic!("write: {error}"));
    assert!(wrote);
    assert_eq!(kdm_state.take_changed(), BTreeSet::from([paragraph.clone()]), "only the edited paragraph changed");
    assert_eq!(fields(&kdm_state), untouched, "the shape's other fields are as they were");
    assert_eq!(kdm_state.text(&paragraph, "text").unwrap_or_else(|error| panic!("text: {error}")), "Edited");
    let text = kdm_state.schema().field("Shape", "text").unwrap_or_else(|error| panic!("Shape.text: {error}"));
    assert!(
        matches!(text.kind, kition_kit::kdm::FieldKind::Ref) && text.of.as_deref() == Some("TextBody"),
        "a shape's text lives in its text body only"
    );

    // Nothing more to write.
    let wrote = kdm_state
        .transact(&person("t"), |tx| write_changes(tx, &after, &after, &mut ids, &mut sink))
        .unwrap_or_else(|error| panic!("write: {error}"));
    assert!(!wrote);
}

#[test]
fn inserting_a_table_row_adds_one_row_and_its_cells() {
    let blobs = SharedBlobs::default();
    let before = slide_file();
    let (mut kdm_state, mut ids) = new_kdm_state(&before, &blobs);
    kdm_state.take_changed();
    let tables = kdm_state.objects_of_type("Table");
    assert_eq!(tables.len(), 1);
    let table = tables[0].clone();
    let rows_before = kdm_state.list(&table, "rows").unwrap_or_default();
    let cells_before = kdm_state.map_entries(&table, "cells").unwrap_or_default();
    assert_eq!(cells_before.len(), 9);

    let mut after = before.clone();
    if let Some(t) = common::table_mut(&mut after) {
        t.insert_row(1);
        t.rows[1].cells[0].text = TextBody::plain("new");
    }
    let mut sink = blobs.clone();
    kdm_state.transact(&person("t"), |tx| write_changes(tx, &before, &after, &mut ids, &mut sink)).unwrap_or_else(|error| panic!("write: {error}"));
    let changed = kdm_state.take_changed();
    let rows_after = kdm_state.list(&table, "rows").unwrap_or_default();
    assert_eq!(rows_after.len(), 4);
    let new_row = rows_after[1].clone();
    assert!(!rows_before.contains(&new_row));
    assert_eq!(&rows_after[..1], &rows_before[..1]);
    assert_eq!(&rows_after[2..], &rows_before[1..], "the other rows keep their objects");
    let (text, structure): (BTreeSet<ObjectId>, BTreeSet<ObjectId>) =
        changed.into_iter().partition(|o| matches!(kdm_state.object_type(o).as_deref(), Ok("TextBody" | "Paragraph")));
    assert_eq!(structure, BTreeSet::from([table.clone(), new_row.clone()]), "only the table and the new row changed");
    assert!(text.len() >= 6, "the new cells' text bodies and paragraphs: {}", text.len());
    let cells_after = kdm_state.map_entries(&table, "cells").unwrap_or_default();
    assert_eq!(cells_after.len(), 12);
    for (key, value) in &cells_before {
        assert_eq!(cells_after.iter().find(|(k, _)| k == key).map(|(_, v)| v), Some(value), "cell {key} is untouched");
    }
    let new_cells: Vec<_> = cells_after.iter().filter(|(k, _)| k.starts_with(new_row.as_str())).collect();
    assert_eq!(new_cells.len(), 3);
}

#[test]
fn moving_a_slide_is_one_list_move() {
    let blobs = SharedBlobs::default();
    let before = slide_file();
    let (mut kdm_state, mut ids) = new_kdm_state(&before, &blobs);
    kdm_state.take_changed();
    let root = ObjectId::from_string("slide-file");
    let order = kdm_state.list(&root, "slides").unwrap_or_default();

    let mut after = before.clone();
    let moved = after.slides.remove(0);
    after.slides.push(moved);
    let mut sink = blobs.clone();
    let ops = kdm_state
        .transact(&person("t"), |tx| {
            write_changes(tx, &before, &after, &mut ids, &mut sink)?;
            tx.list_items(&root, "slides")
        })
        .unwrap_or_else(|error| panic!("write: {error}"));
    assert_eq!(kdm_state.take_changed(), BTreeSet::from([root.clone()]), "only the slide list changed");
    let mut expected = order.clone();
    let first = expected.remove(0);
    expected.push(first);
    assert_eq!(ops, expected);
    // That it took exactly one `list_move` is a test of `kition_kit::kdm::list` (`sync_list` counts its operations).
}

/// Which animation is which does not change with the list's order, nor when two come to be alike.
#[test]
fn an_animation_keeps_its_object_where_it_goes() {
    let blobs = SharedBlobs::default();
    let mut before = slide_file();
    let shape = before.slides[0].shapes[0].id;
    let plays = |duration_ms: u32| kition_slide_model::Animation { shape, effect: "fade".into(), duration_ms, ..Default::default() };
    Arc::make_mut(&mut before.slides[0]).animations = [500, 600, 700, 800].map(plays).into();
    let (mut kdm_state, mut ids) = new_kdm_state(&before, &blobs);
    let slide = ids.slides.object(before.slides[0].id).cloned().unwrap_or_else(|| panic!("slide"));
    let first = ids.animations(&slide).to_vec();
    assert_eq!(first.len(), 4);
    let mut write = |now: &[(u32, usize)]| {
        let mut after = before.clone();
        Arc::make_mut(&mut after.slides[0]).animations = now.iter().map(|(ms, _)| plays(*ms)).collect();
        let mut sink = blobs.clone();
        kdm_state
            .transact(&person("t"), |tx| write_changes(tx, &before, &after, &mut ids, &mut sink))
            .unwrap_or_else(|error| panic!("write: {error}"));
        before = after;
        let wanted: Vec<ObjectId> = now.iter().map(|(_, at)| first[*at].clone()).collect();
        assert_eq!(ids.animations(&slide), wanted, "{now:?}");
        assert_eq!(kdm_state.list(&slide, "animations").unwrap_or_default(), wanted, "{now:?}");
    };
    // The first goes to the third place, the last to the first.
    write(&[(600, 1), (700, 2), (500, 0), (800, 3)]);
    write(&[(800, 3), (600, 1), (700, 2), (500, 0)]);
    // The second is made like the third, then the first like both, then it alone is changed again.
    write(&[(800, 3), (700, 1), (700, 2), (500, 0)]);
    write(&[(700, 3), (700, 1), (700, 2), (500, 0)]);
    write(&[(900, 3), (700, 1), (700, 2), (500, 0)]);
    // Changed back, and then taken away from between the others.
    write(&[(900, 3), (600, 1), (700, 2), (500, 0)]);
    write(&[(900, 3), (700, 2), (500, 0)]);
}

/// A split keeps the first half's object, with a split anchor where the second half began, and
/// makes the second half a new paragraph; a merge keeps both objects, the second merged into the
/// first behind a merge anchor (S10, owner 2026-12-03: as Doc does).
#[test]
fn a_split_keeps_the_first_halfs_object_and_a_merge_keeps_both_behind_anchors() {
    let blobs = SharedBlobs::default();
    let mut before = slide_file();
    let index = before.slides[0].shapes.iter().position(|s| s.name == "A").unwrap_or_else(|| panic!("shape A"));
    Arc::make_mut(&mut before.slides[0]).shapes[index].text = Some(TextBody::plain("Hello big world"));
    let (mut kdm_state, mut ids) = new_kdm_state(&before, &blobs);
    let slide = ids.slides.object(before.slides[0].id).cloned().unwrap_or_else(|| panic!("slide"));
    let object = ids.shape(&slide, before.slides[0].shapes[index].id).cloned().unwrap_or_else(|| panic!("shape"));
    let owner = BodyOwner::Shape(object);
    let body = ids.body(&owner).unwrap_or_else(|| panic!("a text body")).body.clone();
    let original = ids.body(&owner).unwrap_or_else(|| panic!("a text body")).paragraphs[0].clone();
    let texts = |kdm_state: &kition_kit::kdm::KdmState| -> Vec<(ObjectId, String)> {
        kdm_state
            .list(&body, "paragraphs")
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let text = kdm_state.text(&p, "text").unwrap_or_else(|error| panic!("text: {error}"));
                (p, text)
            })
            .collect()
    };
    let mut sink = blobs.clone();

    let mut split = before.clone();
    Arc::make_mut(&mut split.slides[0]).shapes[index].text = Some(TextBody::plain("Hello big\n world"));
    kdm_state.transact(&person("t"), |tx| write_changes(tx, &before, &split, &mut ids, &mut sink)).unwrap_or_else(|error| panic!("write: {error}"));
    let after_split = texts(&kdm_state);
    assert_eq!(after_split.len(), 2, "the body lists the two paragraphs only");
    assert_eq!(after_split[0], (original.clone(), "Hello big\u{fffc}".to_owned()), "the first half keeps the object and a split anchor");
    assert_eq!(after_split[1].1, " world");
    let second = after_split[1].0.clone();
    assert_eq!(ids.body(&owner).map(|b| b.paragraphs.clone()), Some(vec![original.clone(), second.clone()]));

    let mut merged = split.clone();
    Arc::make_mut(&mut merged.slides[0]).shapes[index].text = Some(TextBody::plain("Hello big world"));
    kdm_state.transact(&person("t"), |tx| write_changes(tx, &split, &merged, &mut ids, &mut sink)).unwrap_or_else(|error| panic!("write: {error}"));
    assert_eq!(
        texts(&kdm_state),
        [(original.clone(), "Hello big\u{fffc}".to_owned()), (second.clone(), "\u{fffc} world".to_owned())],
        "both paragraphs are kept, the second behind a merge anchor"
    );
    assert_eq!(ids.body(&owner).map(|b| b.paragraphs.clone()), Some(vec![original.clone()]), "the view shows one paragraph");
}
