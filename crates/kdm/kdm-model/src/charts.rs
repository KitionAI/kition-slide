//! A chart as its own `Chart` object (`KitDrawing` DR14): a shape of kind `chart` names it in its
//! `chart` ref, and each of the chart's members (its type, title, legend, categories and series,
//! style, kept part…) is an entry of its `parts` map, so a draft and the document changing
//! different members of one chart both keep their change (data model 6.6, rule D4). The kept chart
//! part (`raw`) is never changed by an edit, only by a new file, so it never fights an edit. The
//! object is made under an id derived from the shape's, so every write of one view makes the same
//! object.

use kition_kit::kdm::{ObjectId, Tx};
use serde_json::{Map, Value};

use crate::KdmResult;

/// The object type.
pub(crate) const CHART: &str = "Chart";

/// A chart's serialized members, by name (each one entry of its `Chart` object's `parts`).
pub(crate) fn split(chart: &mut Value) -> Map<String, Value> {
    match chart.take() {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// The id the chart of shape `shape` is made under: the same in every KDM state.
fn chart_id(shape: &ObjectId) -> ObjectId {
    let base: String = shape.as_str().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-')).take(120).collect();
    ObjectId::from_string(format!("{base}-chart"))
}

/// Makes shape `shape`'s chart hold `parts`, writing only the members that differ from what its
/// object holds (a new object when it has none). Answers whether it wrote.
pub(crate) fn write(tx: &mut Tx<'_>, shape: &ObjectId, parts: &Map<String, Value>) -> KdmResult<bool> {
    let stored = match tx.get(shape, "chart")? {
        Value::String(s) => Some(ObjectId::from_string(s)).filter(|o| tx.exists(o)),
        _ => None,
    };
    let Some(object) = stored else {
        let object = match tx.create_with_id(CHART, &chart_id(shape), Map::new()) {
            Ok(id) => id,
            Err(_) => tx.create(CHART, Map::new())?,
        };
        for (k, v) in parts {
            tx.map_set(&object, "parts", k, v.clone())?;
        }
        tx.set(shape, "chart", Value::String(object.as_str().to_owned()))?;
        return Ok(true);
    };
    let have: Map<String, Value> = tx.map_entries(&object, "parts")?.into_iter().collect();
    let mut wrote = false;
    for (k, v) in parts {
        if have.get(k) != Some(v) {
            tx.map_set(&object, "parts", k, v.clone())?;
            wrote = true;
        }
    }
    for k in have.keys().filter(|k| !parts.contains_key(*k)) {
        tx.map_delete(&object, "parts", k)?;
        wrote = true;
    }
    Ok(wrote)
}

/// The members of shape `shape`'s chart object, or `None` when it has none.
pub(crate) fn read(kdm_state: &kition_kit::kdm::KdmState, shape: &ObjectId) -> KdmResult<Option<Map<String, Value>>> {
    let Value::String(object) = kdm_state.get(shape, "chart")? else { return Ok(None) };
    let object = ObjectId::from_string(object);
    if !kdm_state.exists(&object) {
        return Ok(None);
    }
    Ok(Some(kdm_state.map_entries(&object, "parts")?.into_iter().collect()))
}
