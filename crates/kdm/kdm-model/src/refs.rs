//! Ids stored as data, inside the JSON of a `json` register: written as the object ids they name,
//! read back as the reader's local ids.
//!
//! [`walk`] finds them by where the model's serde form puts them (`tests/id_fields.rs` lists every
//! model field that holds an id, so a new one fails a test until it is handled here or explicitly):
//! - a media id under the keys `media`, `poster`, `preview` and `sound` (a picture fill, a picture
//!   bullet, a media clip and its poster, an object's preview picture, a transition's or an
//!   animation's sound, a kept relationship); a number, or for a picture fill and a kept
//!   relationship the same id as a string (`"7"`, kition-office-core's media key);
//! - a slide id at `slide` of a `{"kind": "slide"}` object (a hyperlink action), `slide:<n>` (the
//!   shared `Action::Slide`'s form);
//! - a shape id at `shape` of the `start`/`end` (`{shape, site}`) of a `{"kind": "connector"}` shape,
//!   scoped to the slide, layout or master holding the connector.
//!
//! Animations (`shape`, `trigger`), comments (`shape`) and embedded fonts are translated explicitly
//! by their writers and readers, with the helpers below; sections' and custom shows' members are
//! map keys (`crate::members`).
//!
//! A written id names its object as a JSON string; an id that names nothing (a file's dangling
//! reference) stays as it was, on both sides. A media id reads back as its string form, which
//! every media field takes. A string whose object the reader does not hold (deleted by a merge)
//! reads as "none": `null` where the field is optional, `0` (never a minted id) where it is
//! required.

use std::collections::HashMap;

use kition_kit::kdm::ObjectId;
use kition_slide_model::{MediaId, ShapeId, SlideId};
use serde_json::Value;

use crate::ids::Ids;

const MAX_DEPTH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ref {
    Media,
    Slide,
    Shape,
}

pub(crate) enum Fix {
    Keep,
    Set(Value),
    /// The reference names nothing: `null` where optional, `0` where required.
    Clear,
}

fn scalar(value: &Value) -> bool {
    value.is_number() || value.is_string()
}

/// Calls `f` on every id stored as data in `value` (see the module docs) and applies its answer.
/// Connector ends are visited only when `connectors` is set (shape ids in a notes or handout
/// master's JSON are that JSON's own business).
pub(crate) fn walk(value: &mut Value, connectors: bool, f: &mut dyn FnMut(Ref, &Value) -> Fix) {
    walk_at(value, connectors, f, 0);
}

fn walk_at(value: &mut Value, connectors: bool, f: &mut dyn FnMut(Ref, &Value) -> Fix, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match value {
        Value::Array(items) => {
            for item in items {
                walk_at(item, connectors, f, depth + 1);
            }
        }
        Value::Object(map) => {
            let slide_action = map.get("kind").and_then(Value::as_str) == Some("slide");
            let connector = connectors && map.get("kind").and_then(Value::as_str) == Some("connector");
            for (key, child) in map.iter_mut() {
                match key.as_str() {
                    "media" | "poster" | "preview" | "sound" if scalar(child) => {
                        let cleared = if key == "media" { Value::from("0") } else { Value::Null };
                        apply(child, f(Ref::Media, child), cleared);
                    }
                    "slide" if slide_action && scalar(child) => apply(child, f(Ref::Slide, child), Value::from("slide:0")),
                    "start" | "end" if connector => {
                        let fix = match child.get("shape") {
                            Some(id) if scalar(id) => f(Ref::Shape, id),
                            _ => Fix::Keep,
                        };
                        match fix {
                            Fix::Keep => {}
                            Fix::Set(id) => {
                                if let Some(end) = child.as_object_mut() {
                                    end.insert("shape".into(), id);
                                }
                            }
                            Fix::Clear => *child = Value::Null,
                        }
                    }
                    _ => walk_at(child, connectors, f, depth + 1),
                }
            }
        }
        _ => {}
    }
}

fn apply(slot: &mut Value, fix: Fix, cleared: Value) {
    match fix {
        Fix::Keep => {}
        Fix::Set(value) => *slot = value,
        Fix::Clear => *slot = cleared,
    }
}

fn local_number(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

/// A local media or slide id: a number, or its string form (`"7"`).
fn local_media(value: &Value) -> Option<u32> {
    local_number(value).or_else(|| value.as_str().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse().ok()))
}

/// A local slide id in a go-to-slide link: `slide:<n>`, as the shared action names it.
fn local_slide(value: &Value) -> Option<u32> {
    value.as_str()?.strip_prefix("slide:")?.parse().ok()
}

fn object_value(object: &ObjectId) -> Value {
    Value::String(object.as_str().to_owned())
}

/// Local ids to object ids, for a write. `scope`: the slide, layout or master holding `value`'s
/// connectors (`None`: leave connector ends alone).
pub(crate) fn to_objects(value: &mut Value, ids: &Ids, scope: Option<&ObjectId>) {
    walk(value, scope.is_some(), &mut |kind, v| {
        let n = match kind {
            Ref::Shape => local_number(v),
            Ref::Slide => local_slide(v),
            Ref::Media => local_media(v),
        };
        let Some(n) = n else { return Fix::Keep };
        let object = match kind {
            Ref::Media => ids.media.object(MediaId(n)),
            Ref::Slide => ids.slides.object(SlideId(n)),
            Ref::Shape => scope.and_then(|owner| ids.shape(owner, ShapeId(n))),
        };
        object.map_or(Fix::Keep, |o| Fix::Set(object_value(o)))
    });
}

/// The object id of shape `id` in `scope`, or the number itself when it names nothing there.
pub(crate) fn shape_out(value: &mut Value, ids: &Ids, scope: &ObjectId) {
    if let Some(n) = local_number(value)
        && let Some(object) = ids.shape(scope, ShapeId(n))
    {
        *value = object_value(object);
    }
}

/// Object ids to the reader's local ids.
#[derive(Default)]
pub(crate) struct Locals {
    pub media: HashMap<ObjectId, MediaId>,
    pub slides: HashMap<ObjectId, SlideId>,
    pub shapes: HashMap<ObjectId, ShapeId>,
}

pub(crate) fn to_locals(value: &mut Value, locals: &Locals, connectors: bool) {
    walk(value, connectors, &mut |kind, v| {
        let Value::String(s) = v else { return Fix::Keep };
        let object = ObjectId::from_string(s.as_str());
        match kind {
            // Every media field reads a media id from its string form.
            // A media key that names no object (a file's dangling reference, kept) stays itself.
            Ref::Media if local_media(v).is_some() && !locals.media.contains_key(&object) => Fix::Keep,
            Ref::Media => locals.media.get(&object).map_or(Fix::Clear, |m| Fix::Set(Value::from(m.key()))),
            // A slide number that names no object (a file's dangling link, kept) stays itself.
            Ref::Slide if local_slide(v).is_some() && !locals.slides.contains_key(&object) => Fix::Keep,
            Ref::Slide => locals.slides.get(&object).map_or(Fix::Clear, |s| Fix::Set(Value::from(format!("slide:{}", s.0)))),
            Ref::Shape => locals.shapes.get(&object).map_or(Fix::Clear, |s| Fix::Set(Value::from(s.0))),
        }
    });
}

/// A shape reference read back: `Some(number)` (a local id, or a kept dangling number), or `None`
/// when it names an object the reader does not hold.
pub(crate) fn shape_in(value: &Value, locals: &Locals) -> Option<Value> {
    match value {
        Value::String(s) => locals.shapes.get(&ObjectId::from_string(s.as_str())).map(|id| Value::from(id.0)),
        other => Some(other.clone()),
    }
}

/// `[{name, slides: [...]}, ...]` (a view's sections and custom shows, as `crate::normalize` reads
/// them): every `slides` list through `f`.
pub(crate) fn each_slide_list(value: &mut Value, f: &mut dyn FnMut(&mut Value)) {
    if let Some(items) = value.as_array_mut() {
        for item in items {
            if let Some(slides) = item.get_mut("slides") {
                f(slides);
            }
        }
    }
}

/// A view's comments (and their replies), as `crate::normalize` reads them: `shape` through `f`.
pub(crate) fn each_comment_shape(value: &mut Value, f: &mut dyn FnMut(&mut Value), depth: usize) {
    if depth > 32 {
        return;
    }
    if let Some(items) = value.as_array_mut() {
        for item in items {
            if let Some(shape) = item.get_mut("shape")
                && !shape.is_null()
            {
                f(shape);
            }
            if let Some(replies) = item.get_mut("replies") {
                each_comment_shape(replies, f, depth + 1);
            }
        }
    }
}

/// The media `value` names as data (the keys [`walk`] finds), each once, as they come.
pub fn media_named(value: &impl serde::Serialize) -> Vec<MediaId> {
    let mut found = Vec::new();
    if let Ok(mut value) = serde_json::to_value(value) {
        walk(&mut value, false, &mut |kind, v| {
            if let (Ref::Media, Some(n)) = (kind, local_media(v))
                && !found.contains(&MediaId(n))
            {
                found.push(MediaId(n));
            }
            Fix::Keep
        });
    }
    found
}

/// The media the pictures of `value` (shapes of a slide, its layout or master) show: of its picture
/// fills, its picture bullets, its objects' previews and, with `posters`, its clips' posters. Not
/// what its hidden shapes name, and not a clip, a sound or what is only kept for the file.
pub fn media_drawn(value: &impl serde::Serialize, posters: bool) -> Vec<MediaId> {
    fn strip(value: &mut Value, posters: bool, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match value {
            Value::Array(items) => {
                items.retain(|item| item.get("hidden") != Some(&Value::Bool(true)));
                items.iter_mut().for_each(|item| strip(item, posters, depth + 1));
            }
            Value::Object(map) => {
                for key in ["sound", "rels", "diagram", "fallback"] {
                    map.remove(key);
                }
                if let Some(clip) = map.get_mut("clip").and_then(Value::as_object_mut) {
                    clip.remove("media");
                    if !posters {
                        clip.remove("poster");
                    }
                }
                map.values_mut().for_each(|child| strip(child, posters, depth + 1));
            }
            _ => {}
        }
    }
    let Ok(mut value) = serde_json::to_value(value) else { return vec![] };
    strip(&mut value, posters, 0);
    media_named(&value)
}

/// `slide` with every media id it names as data that `map` has replaced by the one there; `None`
/// when the model's serde form does not carry the slide.
pub fn slide_with_media(slide: &kition_slide_model::Slide, map: &HashMap<MediaId, MediaId>) -> Option<kition_slide_model::Slide> {
    if map.is_empty() {
        return Some(slide.clone());
    }
    let mut value = serde_json::to_value(slide).ok()?;
    renumber(&mut value, map);
    let mut out: kition_slide_model::Slide = serde_json::from_value(value).ok()?;
    // What a file gave and the serde form leaves out (`Shape::title`, an animation's preset).
    titles(&slide.shapes, &mut out.shapes, 0);
    for (from, to) in slide.animations.iter().zip(&mut out.animations) {
        (to.preset_id, to.preset_subtype) = (from.preset_id, from.preset_subtype);
    }
    Some(out)
}

fn titles(from: &[kition_slide_model::Shape], to: &mut [kition_slide_model::Shape], depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for (from, to) in from.iter().zip(to) {
        to.title.clone_from(&from.title);
        if let Some(children) = to.children_mut() {
            titles(from.children(), children, depth + 1);
        }
    }
}

/// Every media id `value` stores as data, by `map`.
fn renumber(value: &mut Value, map: &HashMap<MediaId, MediaId>) {
    walk(value, true, &mut |kind, v| match (kind, local_media(v)) {
        // A string stays a string: a picture fill's and a kept relationship's media key.
        (Ref::Media, Some(n)) => {
            map.get(&MediaId(n)).map_or(Fix::Keep, |to| Fix::Set(if v.is_string() { Value::from(to.key()) } else { Value::from(to.0) }))
        }
        _ => Fix::Keep,
    });
}

/// `doc` with its media items renumbered by `map` (a local media id to the one it takes), and every
/// media id it stores as data with them: the keys [`walk`] finds and the embedded fonts. `None`
/// when the model's serde form does not carry `doc` exactly, so that no reference can be lost.
pub fn renumber_media(doc: &kition_slide_model::SlideFile, map: &HashMap<MediaId, MediaId>) -> Option<kition_slide_model::SlideFile> {
    let rewrite = |map: &HashMap<MediaId, MediaId>| -> Option<kition_slide_model::SlideFile> {
        let mut value = serde_json::to_value(doc).ok()?;
        renumber(&mut value, map);
        let mut out: kition_slide_model::SlideFile = serde_json::from_value(value).ok()?;
        // Not serialized: the document's KDM state id (not content).
        out.doc_id.clone_from(&doc.doc_id);
        let number = |id: MediaId| map.get(&id).copied().unwrap_or(id);
        // The media list and the fonts hold ids outside `walk`'s keys; their bytes are not serialized.
        out.media = doc.media.iter().map(|item| kition_slide_model::MediaItem { id: number(item.id), ..item.clone() }).collect();
        out.embedded_fonts = doc.embedded_fonts.iter().map(|(name, id)| (name.clone(), number(*id))).collect();
        Some(out)
    };
    if rewrite(&HashMap::new()).as_ref() != Some(doc) {
        return None;
    }
    rewrite(map)
}
