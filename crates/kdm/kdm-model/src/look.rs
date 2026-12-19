//! A shape's members other than its frame, name, text and children, each a field of its own on the
//! `Shape` object (`geometry`, `fill`, `stroke`, `effects`…), written only where it changed, so a
//! draft and the document changing two different ones of one shape (its fill and its outline, a
//! connector's end and its line) both keep theirs (`KitDrawing 1.0` DR14; data model 6.6, rule D4).
//! The field is named as the member is (read name = write name: `shape:….fill` is what
//! `drawing.describe` calls `fill`). What a shape is (its `kind`) is a register of its own; the
//! values its kind comes with are fields of their own beside the others (a picture's `picture`, a
//! group's `child`, a connector's `start` and `end`, an object's `xml`…). An ink layer's strokes are
//! entries of its `inkStrokes` map, so strokes a draft and the document draw on one slide both stay.

use kition_kit::kdm::{KdmState, ObjectId, Tx};
use serde_json::{Map, Value};

use crate::KdmResult;

/// The map holding an ink layer's strokes.
const INK: &str = "inkStrokes";

/// A shape's member fields (every member of a shape but its id, identity, name, kind, frame, text,
/// children, table and chart, and an ink layer's strokes), as the schema declares them.
pub const MEMBERS: [&str; 26] = [
    "geometry",
    "placeholder",
    "fill",
    "stroke",
    "effects",
    "style",
    "hidden",
    "locked",
    "altText",
    "decorative",
    "click",
    "hover",
    "tags",
    "rawExt",
    "diagram",
    "prompts",
    "picture",
    "child",
    "start",
    "end",
    "clip",
    "xml",
    "preview",
    "previewAdjust",
    "label",
    "rels",
];

/// Writes `after`'s members into `object`'s member fields: those that differ from `before` (every
/// one for a new shape). An ink layer's strokes are entries of their own (see [`write_strokes`]).
pub(crate) fn write(tx: &mut Tx<'_>, object: &ObjectId, before: Option<&Value>, after: &Value) -> KdmResult<bool> {
    let before = before.map(|b| without_strokes(b).0);
    let (after, strokes) = without_strokes(after);
    let mut wrote = write_strokes(tx, object, strokes.as_deref().unwrap_or_default())?;
    let (was, now) = (before.as_ref().and_then(Value::as_object), after.as_object());
    for (k, v) in now.into_iter().flatten() {
        if was.and_then(|w| w.get(k)) != Some(v) {
            tx.set(object, k, v.clone())?;
            wrote = true;
        }
    }
    for k in was.into_iter().flatten().map(|(k, _)| k).filter(|k| now.is_none_or(|n| !n.contains_key(*k))) {
        tx.set(object, k, Value::Null)?;
        wrote = true;
    }
    Ok(wrote)
}

/// `object`'s members: its member fields that are set, and an ink layer's `strokes`.
pub(crate) fn of(kdm_state: &KdmState, object: &ObjectId) -> KdmResult<Value> {
    let mut v: Map<String, Value> = Map::new();
    for name in MEMBERS {
        let x = kdm_state.get(object, name)?;
        if !x.is_null() {
            v.insert(name.into(), x);
        }
    }
    let mut strokes: Vec<(f64, String, Value)> = Vec::new();
    for (k, x) in kdm_state.map_entries(object, INK).unwrap_or_default() {
        let n = x.get("n").and_then(Value::as_f64).unwrap_or(0.0);
        strokes.push((n, k, x.get("stroke").cloned().unwrap_or(Value::Null)));
    }
    // An ink layer's strokes, in the order they were drawn (ties: by key).
    if !strokes.is_empty() {
        strokes.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        v.insert("strokes".into(), Value::Array(strokes.into_iter().map(|(_, _, s)| s).filter(|s| !s.is_null()).collect()));
    }
    Ok(Value::Object(v))
}

/// Whether `object` has none of a shape's members set (a shape made by an object-model `create`).
pub(crate) fn is_bare(tx: &Tx<'_>, object: &ObjectId) -> KdmResult<bool> {
    for name in MEMBERS {
        if !tx.get(object, name)?.is_null() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `v` (a shape's members) without an ink layer's strokes, and those strokes.
fn without_strokes(v: &Value) -> (Value, Option<Vec<Value>>) {
    let mut v = v.clone();
    let strokes = v.as_object_mut().and_then(|map| map.remove("strokes")).map(|s| s.as_array().cloned().unwrap_or_default());
    (v, strokes)
}

/// Makes `object`'s ink entries hold `strokes` (none for a shape that is not an ink layer): each
/// stroke one entry keyed by its content, so a draft and the document drawing on one slide both
/// keep their strokes, and an erased stroke's entry is deleted. An entry's `n` orders the strokes;
/// it is given once, past every entry there, and never rewritten (renumbering would bring an erased
/// stroke back when one person erased it while another renumbered it).
fn write_strokes(tx: &mut Tx<'_>, object: &ObjectId, strokes: &[Value]) -> KdmResult<bool> {
    let have: Map<String, Value> = tx.map_entries(object, INK).unwrap_or_default().into_iter().collect();
    let mut next = have.values().filter_map(|x| x.get("n").and_then(Value::as_f64)).fold(0.0, f64::max) + 1.0;
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut keep = std::collections::HashSet::new();
    let mut wrote = false;
    for stroke in strokes {
        let hash = kition_kit::session::sha256_hex(stroke.to_string().as_bytes());
        let copy = seen.entry(hash.clone()).or_default();
        let key = format!("{}:{copy}", &hash[..16]);
        *copy += 1;
        if !have.contains_key(&key) {
            tx.map_set(object, INK, &key, serde_json::json!({ "n": next, "stroke": stroke }))?;
            next += 1.0;
            wrote = true;
        }
        keep.insert(key);
    }
    for key in have.keys().filter(|k| !keep.contains(*k)) {
        tx.map_delete(object, INK, key)?;
        wrote = true;
    }
    Ok(wrote)
}

/// A smart graphic's `diagram.fingerprint` in `shape` (its members), a 64-bit digest, as stored:
/// 16 hexadecimal digits, since a JSON number above 2^53 is not read exactly everywhere (M28).
pub(crate) fn fingerprint_out(shape: &mut Value) {
    for at in ["/diagram/fingerprint", "/fallback/fingerprint"] {
        if let Some(fingerprint) = shape.pointer_mut(at)
            && let Some(number) = fingerprint.as_u64()
        {
            *fingerprint = Value::String(format!("{number:016x}"));
        }
    }
}

/// A stored `diagram.fingerprint` in `shape` back to the number the model holds.
pub(crate) fn fingerprint_in(shape: &mut Value) {
    for at in ["/diagram/fingerprint", "/fallback/fingerprint"] {
        if let Some(fingerprint) = shape.pointer_mut(at)
            && let Some(number) = fingerprint.as_str().and_then(|text| u64::from_str_radix(text, 16).ok())
        {
            *fingerprint = Value::from(number);
        }
    }
}

/// The model's names of a master's three text styles, by their member of `listStyles`.
const LIST_STYLES: [(&str, &str); 3] = [("titleStyle", "title"), ("bodyStyle", "body"), ("otherStyle", "other")];

/// A master written whole with its text styles as `listStyles {title, body, other}`, the name a
/// slide master's field has.
pub(crate) fn list_styles_out(master: &mut Value) {
    let Some(map) = master.as_object_mut() else { return };
    let mut styles = Map::new();
    for (model, stored) in LIST_STYLES {
        if let Some(style) = map.remove(model) {
            styles.insert(stored.into(), style);
        }
    }
    if !styles.is_empty() {
        map.insert("listStyles".into(), Value::Object(styles));
    }
}

/// A stored master's `listStyles` back to the model's three text styles.
pub(crate) fn list_styles_in(master: &mut Value) {
    let Some(map) = master.as_object_mut() else { return };
    let Some(Value::Object(mut styles)) = map.remove("listStyles") else { return };
    for (model, stored) in LIST_STYLES {
        if let Some(style) = styles.remove(stored) {
            map.insert(model.into(), style);
        }
    }
}

/// How deep [`each_whole_shape`] follows groups' children.
const MAX_GROUP_DEPTH: usize = 64;

/// Calls `f` on every shape of a master written whole (the notes and handout masters): its
/// `shapes`, each layout's `shapes`, and every group's `children` in them.
pub(crate) fn each_whole_shape(master: &mut Value, f: &mut dyn FnMut(&mut Value)) {
    fn shapes(list: Option<&mut Value>, f: &mut dyn FnMut(&mut Value), depth: usize) {
        if depth > MAX_GROUP_DEPTH {
            return;
        }
        for shape in list.and_then(Value::as_array_mut).into_iter().flatten() {
            f(shape);
            shapes(shape.get_mut("children"), f, depth + 1);
        }
    }
    shapes(master.get_mut("shapes"), f, 0);
    for layout in master.get_mut("layouts").and_then(Value::as_array_mut).into_iter().flatten() {
        shapes(layout.get_mut("shapes"), f, 0);
    }
}
