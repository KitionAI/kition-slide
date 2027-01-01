//! `SlideFile` -> KDM state: a full write (a new KDM state, an import) and an incremental diff (the
//! engine command bridge) that writes only what changed.
//!
//! Both run the same passes, a full write being a diff from nothing:
//! 1. every new master, layout, slide, media item and shape gets its object, so every reference
//!    written after can name it;
//! 2. what `after` no longer holds is deleted, with everything under it (a slide's shapes and
//!    animations, a group's children, a table's rows and columns) except what `after` still holds
//!    elsewhere (an ungrouped shape, a layout moved to another master);
//! 3. every field that differs is set, and every list made to hold `after`'s order (lists are
//!    aligned by object identity, so a move is a move, not a rewrite).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kition_kit::kdm::asset::AssetRef;
use kition_kit::kdm::list::{align, sync_list};
use kition_kit::kdm::{ObjectId, TextRun, Tx};
use kition_kit::session::{BlobSink, write_rich_text};
use kition_slide_model::table::Cell;
use kition_slide_model::text::{Paragraph, TextBody};
use kition_slide_model::{Animation, Layout, Master, MediaItem, Shape, ShapeId, ShapeKind, Slide, SlideFile, Table};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::ids::{BodyIds, BodyOwner, Ids, TableIds, check_unique};
use crate::pieces::{Composition, Mark, Piece, anchor, assign, char_len, compose, layout, slice, text_of};
use crate::refs::{shape_out, to_objects};
use crate::text::{Memo, align_paragraphs, body_props, canon, paragraph_props, to_runs};
use crate::{KdmResult, kdm_err, root_id};

const MAX_DEPTH: usize = 64;

fn value(v: &impl Serialize) -> KdmResult<Value> {
    serde_json::to_value(v).map_err(kdm_err)
}

fn fields(pairs: Vec<(&str, Value)>) -> Map<String, Value> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// Writes a whole slide into a fresh KDM state's creating transaction. Answers the
/// `SlideFile` object's id.
pub fn write_document(tx: &mut Tx<'_>, p: &SlideFile, ids: &mut Ids, blobs: &mut dyn BlobSink) -> KdmResult<ObjectId> {
    let root = root_id();
    tx.create_with_id("SlideFile", &root, Map::new())?;
    *ids = Ids::default();
    Writer { tx, ids, blobs, fresh: HashSet::new() }.write(None, p)?;
    Ok(root)
}

/// Writes only what differs between `before` (the slide `ids` describe) and `after`. Answers
/// whether it wrote anything. Errs, writing nothing usable, if `after` holds an id twice where it
/// must be unique (see [`crate::decode`]).
pub fn write_changes(tx: &mut Tx<'_>, before: &SlideFile, after: &SlideFile, ids: &mut Ids, blobs: &mut dyn BlobSink) -> KdmResult<bool> {
    Writer { tx, ids, blobs, fresh: HashSet::new() }.write(Some(before), after)
}

/// Writes only what differs in the comment threads between `before` (the slide `ids`
/// describe) and `after` (rule M23, `crate::comments`): every object it writes is a
/// `CommentThread` or a `Comment`, so the change is one a commenter may push. Answers whether it
/// wrote anything.
pub fn write_comment_changes(tx: &mut Tx<'_>, before: &SlideFile, after: &SlideFile, ids: &mut Ids) -> KdmResult<bool> {
    let threads = crate::comments::before(Some(before), ids);
    crate::comments::write(tx, &threads, after, ids)
}

struct Writer<'w, 'tx> {
    tx: &'w mut Tx<'tx>,
    ids: &'w mut Ids,
    blobs: &'w mut dyn BlobSink,
    /// Objects this write created: written in full, whatever `before` held.
    fresh: HashSet<ObjectId>,
}

/// The register fields of one object, as written (ids already object ids).
type Fields = Vec<(&'static str, Value)>;

// --- what each object's registers hold -------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RootProps<'a> {
    slide_size: kition_slide_model::Size,
    notes_size: kition_slide_model::Size,
    first_slide_number: u32,
    #[serde(with = "kition_slide_model::forms::tag_lists", skip_serializing_if = "<[kition_slide_model::TagList]>::is_empty")]
    tags: &'a [kition_slide_model::TagList],
    #[serde(skip_serializing_if = "<[kition_slide_model::FontFace]>::is_empty")]
    font_faces: &'a [kition_slide_model::FontFace],
    /// The file's presentation properties (`SlideFile::pres_props`). The view properties
    /// (`SlideFile::view_props`: the last view, zoom, guides) are private to whoever opened the
    /// file and never replicated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pres_props: &'a Option<String>,
    /// The custom document properties part as the file had it (`SlideFile::custom_props`).
    #[serde(skip_serializing_if = "Option::is_none")]
    custom_props: &'a Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MasterProps<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: &'a Option<kition_slide_model::Background>,
    preserve: bool,
    #[serde(with = "kition_slide_model::forms::tag_lists", skip_serializing_if = "<[kition_slide_model::TagList]>::is_empty")]
    tags: &'a [kition_slide_model::TagList],
    /// Additive (`Master::hf`): a 0.4.x reader ignores it.
    #[serde(skip_serializing_if = "Option::is_none")]
    hf: &'a Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListStyles<'a> {
    title: &'a kition_slide_model::text::ListStyle,
    body: &'a kition_slide_model::text::ListStyle,
    other: &'a kition_slide_model::text::ListStyle,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LayoutProps<'a> {
    name: &'a str,
    kind: kition_slide_model::LayoutType,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: &'a Option<kition_slide_model::Background>,
    show_master_shapes: bool,
    preserve: bool,
    /// Additive (`Layout::user_drawn`): a 0.4.x reader ignores it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    user_drawn: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    raw_ext: &'a Option<String>,
    #[serde(with = "kition_slide_model::forms::tag_lists", skip_serializing_if = "<[kition_slide_model::TagList]>::is_empty")]
    tags: &'a [kition_slide_model::TagList],
    /// Additive (`Layout::hf`): a 0.4.x reader ignores it.
    #[serde(skip_serializing_if = "Option::is_none")]
    hf: &'a Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SlideProps<'a> {
    name: &'a str,
    hidden: bool,
    show_master_shapes: bool,
    #[serde(with = "kition_slide_model::forms::tag_lists", skip_serializing_if = "<[kition_slide_model::TagList]>::is_empty")]
    tags: &'a [kition_slide_model::TagList],
    /// The kept timing tree (`Slide::timing`), its shapes as object ids. Additive: 0.4.x builds
    /// ignore it and write the timing from the animations.
    #[serde(skip_serializing_if = "Option::is_none")]
    timing: Option<Value>,
    /// The notes page as its file had it, without the notes (`Slide::notes_page`). Additive: 0.4.x
    /// builds ignore it and write a notes page only for notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    notes_page: &'a Option<String>,
    /// The file's id of the slide when it is not the slide's own (`Slide::file_id`). Additive.
    #[serde(skip_serializing_if = "Option::is_none")]
    file_id: Option<u32>,
}

/// A media item's own members beside its asset reference: the external link a linked clip
/// plays from, and, for an item whose bytes the engine does not hold (a link, a picture not handed
/// over yet), the name and type its reference would carry.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaProps<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    link: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mime: Option<&'a str>,
}

fn refs_out(mut v: Value, ids: &Ids, scope: Option<&ObjectId>) -> Value {
    to_objects(&mut v, ids, scope);
    v
}

fn root_fields(p: &SlideFile, ids: &Ids) -> KdmResult<Fields> {
    let fonts: Vec<Value> = p
        .embedded_fonts
        .iter()
        .map(|(name, media)| json!({"name": name, "media": ids.media.object(*media).map_or(json!(media.0), |o| json!(o.as_str()))}))
        .collect();
    Ok(vec![
        (
            "props",
            value(&RootProps {
                slide_size: p.slide_size,
                notes_size: p.notes_size,
                first_slide_number: p.first_slide_number,
                tags: &p.tags,
                font_faces: &p.font_faces,
                pres_props: &p.pres_props,
                custom_props: &p.custom_props,
            })?,
        ),
        // The document properties (`KitCommon` CM-P1).
        ("properties", value(&p.props)?),
        ("show", value(&p.show)?),
        ("headerFooter", value(&p.header_footer)?),
        ("defaultTextStyle", refs_out(value(&p.default_text_style)?, ids, None)),
        ("embeddedFonts", if fonts.is_empty() { Value::Null } else { Value::Array(fonts) }),
        ("embeddedFontList", value(&p.embedded_font_list)?),
        ("embeddedFontRels", refs_out(value(&p.embedded_font_rels)?, ids, None)),
        ("kept", if p.kept_parts.is_empty() { Value::Null } else { refs_out(json!({ "parts": value(&p.kept_parts)? }), ids, None) }),
        ("notesMaster", whole_master(refs_out(value(&p.notes_master)?, ids, None))),
        ("handoutMaster", whole_master(refs_out(value(&p.handout_master)?, ids, None))),
        ("rawExt", value(&p.raw_ext)?),
    ])
}

/// A notes or handout master written whole, its shapes' members stored as a shape's member fields store
/// them (a smart graphic's fingerprint as 16 hexadecimal digits), and its text styles as a slide
/// master's `listStyles {title, body, other}`.
fn whole_master(mut master: Value) -> Value {
    crate::look::each_whole_shape(&mut master, &mut crate::look::fingerprint_out);
    crate::look::list_styles_out(&mut master);
    master
}

/// Whether every field [`root_fields`] writes is the same (so none needs serializing).
fn root_unchanged(b: &SlideFile, a: &SlideFile) -> bool {
    b.props == a.props
        && b.custom_props == a.custom_props
        && b.slide_size == a.slide_size
        && b.notes_size == a.notes_size
        && b.first_slide_number == a.first_slide_number
        && b.tags == a.tags
        && b.font_faces == a.font_faces
        && b.pres_props == a.pres_props
        && b.show == a.show
        && b.header_footer == a.header_footer
        && b.default_text_style == a.default_text_style
        && b.embedded_fonts == a.embedded_fonts
        && b.embedded_font_list == a.embedded_font_list
        && b.embedded_font_rels == a.embedded_font_rels
        && b.kept_parts == a.kept_parts
        && b.notes_master == a.notes_master
        && b.handout_master == a.handout_master
        && b.raw_ext == a.raw_ext
}

fn master_fields(m: &Master, ids: &Ids) -> KdmResult<Fields> {
    Ok(vec![
        (
            "props",
            refs_out(value(&MasterProps { name: &m.name, background: &m.background, preserve: m.preserve, tags: &m.tags, hf: &m.hf })?, ids, None),
        ),
        ("theme", refs_out(value(&m.theme)?, ids, None)),
        ("listStyles", refs_out(value(&ListStyles { title: &m.title_style, body: &m.body_style, other: &m.other_style })?, ids, None)),
        ("colorMap", if m.color_map.is_default() { Value::Null } else { value(&m.color_map)? }),
        ("rawExt", value(&m.raw_ext)?),
    ])
}

fn layout_fields(l: &Layout, ids: &Ids) -> KdmResult<Fields> {
    let props = LayoutProps {
        name: &l.name,
        kind: l.kind,
        background: &l.background,
        show_master_shapes: l.show_master_shapes,
        preserve: l.preserve,
        user_drawn: l.user_drawn,
        raw_ext: &l.raw_ext,
        tags: &l.tags,
        hf: &l.hf,
    };
    Ok(vec![("id", json!(l.identity)), ("props", refs_out(value(&props)?, ids, None))])
}

fn slide_fields(s: &Slide, scope: &ObjectId, ids: &Ids) -> KdmResult<Fields> {
    let timing = match &s.timing {
        Some(t) => {
            let mut v = value(t)?;
            if let Some(targets) = v.get_mut("targets").and_then(Value::as_array_mut) {
                for target in targets {
                    if let Some(shape) = target.get_mut("shape") {
                        shape_out(shape, ids, scope);
                    }
                }
            }
            Some(v)
        }
        None => None,
    };
    Ok(vec![
        ("layout", ids.layouts.object(s.layout).map_or(Value::Null, |o| json!(o.as_str()))),
        (
            "props",
            value(&SlideProps {
                name: &s.name,
                hidden: s.hidden,
                show_master_shapes: s.show_master_shapes,
                tags: &s.tags,
                timing,
                notes_page: &s.notes_page,
                file_id: s.file_id,
            })?,
        ),
        ("background", refs_out(value(&s.background)?, ids, None)),
        ("transition", refs_out(value(&s.transition)?, ids, None)),
        ("rawExt", value(&s.raw_ext)?),
        // The slide's id, as slide_inspect lists it: its tool id `slide:<id>` (OM9).
        ("id", json!(s.id.0.to_string())),
    ])
}

fn animation_props(a: &Animation, scope: &ObjectId, ids: &Ids) -> KdmResult<Value> {
    let mut v = refs_out(value(a)?, ids, None);
    for key in ["shape", "trigger"] {
        if let Some(shape) = v.get_mut(key) {
            shape_out(shape, ids, scope);
        }
    }
    Ok(v)
}

/// A media item's fields: its asset reference (`kition_kdm::asset::AssetRef`, `KitModel` M30), its
/// bytes kept in the session's store (the bytes the engine has, by hash) and never in the
/// KDM state; and its own members (an external link; the name and type of an item without bytes).
fn media_fields(m: &MediaItem, blobs: &mut dyn BlobSink) -> KdmResult<Fields> {
    let named = |mut asset: AssetRef| -> KdmResult<Fields> {
        asset.name = Some(m.name.clone()).filter(|n| !n.is_empty());
        Ok(vec![("blob", value(&asset)?), ("props", value(&MediaProps { link: &m.link, name: None, mime: None })?)])
    };
    // Bytes that have not come yet: the asset they are, whose bytes the editor asks the host for.
    if let Some(asset) = crate::asset::awaited(&m.data) {
        return named(AssetRef { mime: m.content_type.clone(), ..asset });
    }
    if m.data.is_empty() {
        let props = MediaProps { link: &m.link, name: Some(m.name.as_str()).filter(|n| !n.is_empty()), mime: Some(m.content_type.as_str()) };
        return Ok(vec![("blob", Value::Null), ("props", value(&props)?)]);
    }
    // Hashed by its holder first: the session's store then takes the very bytes (`MemoryBlobs`).
    crate::asset::hash_of(&m.data);
    named(blobs.put(&m.data, &m.content_type))
}

/// What a shape is, as its `kind` register names it (`Shape::kind_word`).
pub(crate) fn kind_name(s: &Shape) -> &'static str {
    s.kind_word()
}

/// A shape's registers but `children`, `table` and `chart`: `props` (its member fields) is the
/// whole shape without its id, identity, name, kind, frame and text, and without a group's
/// children, a table's grid or a chart's members, which are objects of their own.
fn shape_fields(s: &Shape, scope: &ObjectId, ids: &Ids) -> KdmResult<Fields> {
    let mut props = value(s)?;
    if let Some(map) = props.as_object_mut() {
        // A shape's own members of its text (`autofitSaved`, `autofitInput`) are its body's.
        for key in ["id", "identity", "name", "frame", "text", "autofitSaved", "autofitInput", "children", "table", "chart"] {
            map.remove(key);
        }
    }
    crate::look::fingerprint_out(&mut props);
    // Connector ends are found beside the shape's `kind` (`crate::refs`), which is its register.
    to_objects(&mut props, ids, Some(scope));
    if let Some(map) = props.as_object_mut() {
        map.remove("kind");
    }
    let media = match &s.kind {
        ShapeKind::Picture { fill } => Some(kition_slide_model::style::picture_media(fill)),
        ShapeKind::Media(clip) => Some(clip.media),
        _ => None,
    };
    Ok(vec![
        ("kind", json!(kind_name(s))),
        ("name", json!(s.name)),
        ("frame", value(&s.xfrm)?),
        ("props", props),
        ("media", media.and_then(|m| ids.media.object(m)).map_or(Value::Null, |o| json!(o.as_str()))),
        // A slide's shape: its persistent id, its tool id `shape:<id>`. A layout's or master's
        // shape has no tool id (the premise guard names it by its place in its layout or master,
        // and the schema's tool id cannot be kept to the shapes slides hold): its persistent id is
        // its `identity`.
        (
            "id",
            match ids.slides.local(scope) {
                Some(_) => kition_slide_model::identity::canonical(&s.identity).map_or(Value::Null, Value::String),
                None => Value::Null,
            },
        ),
        (
            "identity",
            match ids.slides.local(scope) {
                Some(_) => Value::Null,
                None => kition_slide_model::identity::canonical(&s.identity).map_or(Value::Null, Value::String),
            },
        ),
        ("address", ids.slides.local(scope).map_or(Value::Null, |slide| json!({"slide": slide.0, "number": s.id.0}))),
    ])
}

/// A chart shape's chart members (its ids as object ids), as its `Chart` object holds them.
fn chart_parts(s: &Shape, scope: &ObjectId, ids: &Ids) -> KdmResult<Map<String, Value>> {
    let ShapeKind::Chart(chart) = &s.kind else { return Ok(Map::new()) };
    let mut v = value(chart)?;
    to_objects(&mut v, ids, Some(scope));
    Ok(crate::charts::split(&mut v))
}

/// A table's `props`: everything but its grid.
fn table_props(t: &Table) -> KdmResult<Value> {
    let mut v = value(t)?;
    if let Some(map) = v.as_object_mut() {
        map.remove("rows");
        map.remove("columns");
        map.remove("columnIds");
    }
    Ok(v)
}

fn cell_key(row: &ObjectId, col: &ObjectId) -> String {
    format!("{}:{}", row.as_str(), col.as_str())
}

/// Every shape of a shape tree, by id (first holder wins).
fn index_shapes(shapes: &[Shape]) -> HashMap<ShapeId, &Shape> {
    let mut out = HashMap::new();
    kition_slide_model::walk(shapes, &mut |s, _| {
        out.entry(s.id).or_insert(s);
    });
    out
}

/// One shape tree's holder: its object and its shapes, before and after.
struct Scope<'p> {
    object: ObjectId,
    before: Option<&'p [Shape]>,
    after: &'p [Shape],
}

impl Writer<'_, '_> {
    fn write(&mut self, before: Option<&SlideFile>, after: &SlideFile) -> KdmResult<bool> {
        check_unique(after)?;
        let root = root_id();
        let mut wrote = false;
        let before_threads = crate::comments::before(before, self.ids);

        let before_masters: HashMap<_, &Arc<Master>> = before.map(|b| b.masters.iter().map(|m| (m.id, m)).collect()).unwrap_or_default();
        let before_layouts: HashMap<_, &Layout> =
            before.map(|b| b.masters.iter().flat_map(|m| m.layouts.iter().map(|l| (l.id, l))).collect()).unwrap_or_default();
        let before_slides: HashMap<_, &Arc<Slide>> = before.map(|b| b.slides.iter().map(|s| (s.id, s)).collect()).unwrap_or_default();
        let before_media: HashMap<_, &MediaItem> = before.map(|b| b.media.iter().map(|m| (m.id, m)).collect()).unwrap_or_default();

        // 1. Objects for everything new.
        for item in &after.media {
            if !before_media.contains_key(&item.id) || self.ids.media.object(item.id).is_none() {
                let object = self.tx.create("Media", fields(media_fields(item, self.blobs)?))?;
                self.ids.media.insert(object, item.id);
                wrote = true;
            }
        }
        for master in &after.masters {
            if !before_masters.contains_key(&master.id) || self.ids.masters.object(master.id).is_none() {
                let object = self.tx.create("Master", Map::new())?;
                self.fresh.insert(object.clone());
                self.ids.masters.insert(object, master.id);
            }
            for layout in &master.layouts {
                if !before_layouts.contains_key(&layout.id) || self.ids.layouts.object(layout.id).is_none() {
                    let object = self.tx.create("Layout", Map::new())?;
                    self.fresh.insert(object.clone());
                    self.ids.layouts.insert(object, layout.id);
                }
            }
        }
        for slide in &after.slides {
            if !before_slides.contains_key(&slide.id) || self.ids.slides.object(slide.id).is_none() {
                let object = self.tx.create("Slide", Map::new())?;
                self.fresh.insert(object.clone());
                self.ids.slides.insert(object, slide.id);
            }
        }
        let scopes = self.scopes(after, &before_masters, &before_layouts, &before_slides)?;
        let mut identities = HashMap::new();
        for scope in &scopes {
            if let Some(shapes) = scope.before {
                kition_slide_model::walk(shapes, &mut |shape, _| {
                    if !shape.identity.is_empty()
                        && let Some(object) = self.ids.shape(&scope.object, shape.id)
                    {
                        identities.insert(shape.identity.clone(), object.clone());
                    }
                });
            }
        }
        let mut keep: HashSet<ObjectId> = HashSet::new();
        for scope in &scopes {
            keep.insert(scope.object.clone());
            let before_ids: HashSet<ShapeId> = scope.before.map(|b| index_shapes(b).into_keys().collect()).unwrap_or_default();
            let mut new = Vec::new();
            kition_slide_model::walk(scope.after, &mut |s, _| {
                new.push((s.id, before_ids.contains(&s.id), kind_name(s), s.name.clone(), s.identity.clone()))
            });
            for (id, existed, kind, name, identity) in new {
                let object = match self.ids.shape(&scope.object, id) {
                    Some(object) if existed => object.clone(),
                    _ => {
                        if let Some(object) = identities.get(&identity) {
                            self.ids.insert_shape(&scope.object, id, object.clone());
                            keep.insert(object.clone());
                            continue;
                        }
                        let values = fields(vec![("kind", json!(kind)), ("name", json!(name))]);
                        // The identity's id when it is free; a shape replacing one deleted with
                        // its identity (a file newer than its KDM state) takes a fresh one.
                        let derived = kition_slide_model::identity::guid(&identity)
                            .map(|guid| ObjectId::from_string(guid.trim_matches(['{', '}']).to_ascii_lowercase()))
                            .and_then(|id| self.tx.create_with_id("Shape", &id, values.clone()).ok());
                        let object = match derived {
                            Some(object) => object,
                            None => self.tx.create("Shape", values)?,
                        };
                        self.fresh.insert(object.clone());
                        self.ids.insert_shape(&scope.object, id, object.clone());
                        object
                    }
                };
                keep.insert(object);
            }
        }
        for slide in &after.slides {
            if let Some(object) = self.ids.slides.object(slide.id) {
                keep.insert(object.clone());
            }
        }
        for master in &after.masters {
            for layout in &master.layouts {
                if let Some(object) = self.ids.layouts.object(layout.id) {
                    keep.insert(object.clone());
                }
            }
        }

        // 2. Deletes.
        let mut deleted = false;
        if let Some(before) = before {
            let after_slides: HashSet<_> = after.slides.iter().map(|s| s.id).collect();
            let after_masters: HashSet<_> = after.masters.iter().map(|m| m.id).collect();
            let after_layouts: HashSet<_> = after.masters.iter().flat_map(|m| m.layouts.iter().map(|l| l.id)).collect();
            let after_media: HashSet<_> = after.media.iter().map(|m| m.id).collect();
            for slide in &before.slides {
                if !after_slides.contains(&slide.id)
                    && let Some(object) = self.ids.slides.remove_local(slide.id)
                {
                    self.delete_tree(&object, &keep, 0)?;
                    deleted = true;
                }
            }
            for master in &before.masters {
                for layout in &master.layouts {
                    if !after_layouts.contains(&layout.id)
                        && let Some(object) = self.ids.layouts.remove_local(layout.id)
                    {
                        self.delete_tree(&object, &keep, 0)?;
                        deleted = true;
                    }
                }
                if !after_masters.contains(&master.id)
                    && let Some(object) = self.ids.masters.remove_local(master.id)
                {
                    self.delete_tree(&object, &keep, 0)?;
                    deleted = true;
                }
            }
            for scope in &scopes {
                let Some(before_shapes) = scope.before else { continue };
                let after_ids: HashSet<ShapeId> = index_shapes(scope.after).into_keys().collect();
                let mut gone = Vec::new();
                kition_slide_model::walk(before_shapes, &mut |s, _| {
                    if !after_ids.contains(&s.id) {
                        gone.push(s.id);
                    }
                });
                for id in gone {
                    if let Some(object) = self.ids.shape(&scope.object, id).cloned() {
                        self.delete_tree(&object, &keep, 0)?;
                        if keep.contains(&object) {
                            self.ids.forget_shape_address(&scope.object, id);
                            continue;
                        }
                    }
                    self.ids.remove_shape(&scope.object, id);
                    deleted = true;
                }
            }
            for item in &before.media {
                if !after_media.contains(&item.id)
                    && let Some(object) = self.ids.media.remove_local(item.id)
                {
                    if self.tx.exists(&object) {
                        self.tx.delete(&object)?;
                    }
                    deleted = true;
                }
            }
        }
        if deleted {
            let tx = &*self.tx;
            self.ids.retain(|object| tx.exists(object));
            wrote = true;
        }

        // 3. Fields and lists.
        if !before.is_some_and(|b| root_unchanged(b, after)) {
            wrote |= self.set_fields(&root, before.map(|b| root_fields(b, self.ids)).transpose()?, root_fields(after, self.ids)?)?;
        }
        for item in &after.media {
            let Some(old) = before_media.get(&item.id) else { continue };
            let Some(object) = self.ids.media.object(item.id).cloned() else { continue };
            // New bytes, or a new name, type or link: the name and type are in the asset reference.
            let bytes = crate::asset::other_bytes(&old.data, &item.data);
            if bytes || old.name != item.name || old.content_type != item.content_type || old.link != item.link {
                let fields = media_fields(item, self.blobs)?;
                wrote |= self.set_fields(&object, None, fields)?;
            }
        }
        for master in &after.masters {
            let object = self.object_of(self.ids.masters.object(master.id))?;
            let old = before_masters.get(&master.id).copied().filter(|_| !self.fresh.contains(&object));
            if old.is_some_and(|o| Arc::ptr_eq(o, master)) {
                continue;
            }
            wrote |= self.set_fields(&object, old.map(|o| master_fields(o, self.ids)).transpose()?, master_fields(master, self.ids)?)?;
            for layout in &master.layouts {
                let layout_object = self.object_of(self.ids.layouts.object(layout.id))?;
                let old = before_layouts.get(&layout.id).copied().filter(|_| !self.fresh.contains(&layout_object));
                if old == Some(layout) {
                    continue;
                }
                wrote |= self.set_fields(&layout_object, old.map(|o| layout_fields(o, self.ids)).transpose()?, layout_fields(layout, self.ids)?)?;
            }
            let order: Vec<ObjectId> = master.layouts.iter().filter_map(|l| self.ids.layouts.object(l.id).cloned()).collect();
            wrote |= sync_list(self.tx, &object, "layouts", &order)? > 0;
        }
        let mut previous = HashMap::new();
        for scope in &scopes {
            if let Some(shapes) = scope.before {
                kition_slide_model::walk(shapes, &mut |shape, _| {
                    if !shape.identity.is_empty() {
                        previous.insert(shape.identity.clone(), shape);
                    }
                });
            }
        }
        for scope in &scopes {
            wrote |= self.write_scope(scope, &previous)?;
        }
        for slide in &after.slides {
            let object = self.object_of(self.ids.slides.object(slide.id))?;
            let old = before_slides.get(&slide.id).copied().filter(|_| !self.fresh.contains(&object));
            if old.is_some_and(|o| Arc::ptr_eq(o, slide) || **o == **slide) {
                continue;
            }
            wrote |=
                self.set_fields(&object, old.map(|o| slide_fields(o, &object, self.ids)).transpose()?, slide_fields(slide, &object, self.ids)?)?;
            wrote |= self.write_notes(&object, old.map(|o| &o.notes), &slide.notes)?;
            wrote |= self.write_animations(&object, old.map(|o| o.animations.as_slice()), &slide.animations)?;
        }
        // 4. Sections and custom shows: their members name slides, every one of which has its
        // object now.
        let fresh_slide = after.slides.iter().any(|s| self.ids.slides.object(s.id).is_some_and(|o| self.fresh.contains(o)));
        if fresh_slide || before.is_none_or(|b| b.sections != after.sections) {
            let old =
                before.map(|b| b.sections.iter().map(|s| Group { identity: Some(s.identity.as_str()), name: &s.name, slides: &s.slides }).collect());
            let new = after.sections.iter().map(|s| Group { identity: Some(s.identity.as_str()), name: &s.name, slides: &s.slides }).collect();
            wrote |= self.write_groups(crate::members::SECTION, "sections", old, new)?;
        }
        if fresh_slide || before.is_none_or(|b| b.custom_shows != after.custom_shows) {
            let old = before.map(|b| b.custom_shows.iter().map(|s| Group { identity: None, name: &s.name, slides: &s.slides }).collect());
            let new = after.custom_shows.iter().map(|s| Group { identity: None, name: &s.name, slides: &s.slides }).collect();
            wrote |= self.write_groups(crate::members::SHOW, "customShows", old, new)?;
        }
        // 5. Comment threads (beside the slides, M23); a deleted slide's stay, naming no slide.
        wrote |= crate::comments::write(self.tx, &before_threads, after, self.ids)?;
        let masters: Vec<ObjectId> = after.masters.iter().filter_map(|m| self.ids.masters.object(m.id).cloned()).collect();
        let slides: Vec<ObjectId> = after.slides.iter().filter_map(|s| self.ids.slides.object(s.id).cloned()).collect();
        // Media is a shared pool, not a stacking order. Import discovers it in use order.
        let mut pool: Vec<_> = after.media.iter().collect();
        pool.sort_by(|a, b| (&a.name, &a.content_type, &a.link).cmp(&(&b.name, &b.content_type, &b.link)));
        let media: Vec<ObjectId> = pool.iter().filter_map(|m| self.ids.media.object(m.id).cloned()).collect();
        wrote |= sync_list(self.tx, &root, "masters", &masters)? > 0;
        wrote |= sync_list(self.tx, &root, "slides", &slides)? > 0;
        wrote |= sync_list(self.tx, &root, "media", &media)? > 0;
        Ok(wrote)
    }

    /// Writes the sections or custom shows (`ty`, listed in the root's `field`): `before` the view's
    /// (whose objects `ids` holds in order), `after` the new ones. Each is paired with the one it
    /// was by its content, else its identity (a section's) or its name, so a rename, a move or a
    /// change of members writes only that; members are written by entry (`crate::members`).
    fn write_groups(&mut self, ty: &str, field: &str, before: Option<Vec<Group<'_>>>, after: Vec<Group<'_>>) -> KdmResult<bool> {
        let known = if ty == crate::members::SECTION { self.ids.sections.clone() } else { self.ids.shows.clone() };
        // A view whose objects do not match it has nothing to pair with: its objects go.
        let before = before.filter(|b| b.len() == known.len()).unwrap_or_default();
        let key = |g: &Group<'_>| g.identity.filter(|i| !i.is_empty()).unwrap_or(g.name).to_owned();
        let old: Vec<_> = before.iter().map(|g| (g.clone(), key(g))).collect();
        let new: Vec<_> = after.iter().map(|g| (g.clone(), key(g))).collect();
        let partner = align(&old, &new);
        let mut wrote = false;
        let mut objects = Vec::with_capacity(after.len());
        for (j, group) in after.iter().enumerate() {
            let paired =
                partner.get(j).copied().flatten().and_then(|i| known.get(i).cloned().map(|object| (i, object))).filter(|(_, o)| self.tx.exists(o));
            let object = match paired {
                Some((i, object)) => {
                    let was = before.get(i);
                    if was.map(|g| g.name) != Some(group.name) {
                        self.tx.set(&object, "name", json!(group.name))?;
                        wrote = true;
                    }
                    if let Some(identity) = group.identity
                        && was.and_then(|g| g.identity) != Some(identity)
                    {
                        self.tx.set(&object, "id", if identity.is_empty() { Value::Null } else { json!(identity) })?;
                        wrote = true;
                    }
                    object
                }
                None => {
                    let mut values = fields(vec![("name", json!(group.name))]);
                    if let Some(identity) = group.identity.filter(|i| !i.is_empty()) {
                        values.insert("id".into(), json!(identity));
                    }
                    wrote = true;
                    self.tx.create(ty, values)?
                }
            };
            wrote |= crate::members::write(self.tx, &object, &crate::members::entries(group.slides, self.ids))?;
            objects.push(object);
        }
        let used: HashSet<&ObjectId> = objects.iter().collect();
        for object in &known {
            if !used.contains(object) && self.tx.exists(object) {
                self.tx.delete(object)?;
                wrote = true;
            }
        }
        wrote |= sync_list(self.tx, &root_id(), field, &objects)? > 0;
        if ty == crate::members::SECTION {
            self.ids.sections = objects;
        } else {
            self.ids.shows = objects;
        }
        Ok(wrote)
    }

    fn object_of(&self, object: Option<&ObjectId>) -> KdmResult<ObjectId> {
        object.cloned().ok_or_else(|| kdm_err("an object the write just made is missing from the id maps"))
    }

    /// Every shape tree of `after` with its holder's object and, if the holder existed, its shapes
    /// before. An unchanged slide (the same `Arc`) is left out: nothing in it needs writing.
    fn scopes<'p>(
        &self,
        after: &'p SlideFile,
        before_masters: &HashMap<kition_slide_model::MasterId, &'p Arc<Master>>,
        before_layouts: &HashMap<kition_slide_model::LayoutId, &'p Layout>,
        before_slides: &HashMap<kition_slide_model::SlideId, &'p Arc<Slide>>,
    ) -> KdmResult<Vec<Scope<'p>>> {
        let mut out = Vec::new();
        for master in &after.masters {
            let object = self.object_of(self.ids.masters.object(master.id))?;
            let old = before_masters.get(&master.id).copied().filter(|_| !self.fresh.contains(&object));
            if old.is_some_and(|o| Arc::ptr_eq(o, master)) {
                continue;
            }
            out.push(Scope { before: old.map(|o| o.shapes.as_slice()), object, after: &master.shapes });
            for layout in &master.layouts {
                let object = self.object_of(self.ids.layouts.object(layout.id))?;
                let old = before_layouts.get(&layout.id).copied().filter(|_| !self.fresh.contains(&object));
                out.push(Scope { before: old.map(|o| o.shapes.as_slice()), object, after: &layout.shapes });
            }
        }
        for slide in &after.slides {
            let object = self.object_of(self.ids.slides.object(slide.id))?;
            let old = before_slides.get(&slide.id).copied().filter(|_| !self.fresh.contains(&object));
            if old.is_some_and(|o| Arc::ptr_eq(o, slide)) {
                continue;
            }
            out.push(Scope { before: old.map(|o| o.shapes.as_slice()), object, after: &slide.shapes });
        }
        Ok(out)
    }

    /// Sets each field of `object` whose value differs from `before` (all of them, `null`s aside,
    /// when there is no `before`). Answers whether it set any.
    fn set_fields(&mut self, object: &ObjectId, before: Option<Fields>, after: Fields) -> KdmResult<bool> {
        let mut wrote = false;
        for (index, (field, v)) in after.into_iter().enumerate() {
            let old = before.as_ref().and_then(|b| b.get(index)).map(|(_, v)| v);
            let differs = match old {
                Some(old) => *old != v,
                None => !v.is_null(),
            };
            if differs {
                self.tx.set(object, field, v)?;
                wrote = true;
            }
        }
        Ok(wrote)
    }

    /// Deletes `object` and everything under it, except objects in `keep` (and what is under them).
    fn delete_tree(&mut self, object: &ObjectId, keep: &HashSet<ObjectId>, depth: usize) -> KdmResult<()> {
        if depth > MAX_DEPTH || keep.contains(object) || !self.tx.exists(object) {
            return Ok(());
        }
        let ty = self.tx.object_type(object)?;
        let lists: &[&str] = match ty.as_str() {
            "Master" => &["shapes", "layouts"],
            "Layout" => &["shapes"],
            "Slide" => &["shapes", "animations"],
            "Shape" => &["children"],
            "Table" => &["rows", "columns"],
            "TextBody" => &["paragraphs"],
            _ => &[],
        };
        for field in lists {
            for item in self.tx.list_items(object, field)? {
                self.delete_tree(&item, keep, depth + 1)?;
            }
        }
        let refs: &[&str] = match ty.as_str() {
            "Shape" => &["table", "text", "chart"],
            "Slide" => &["notesBody"],
            _ => &[],
        };
        for field in refs {
            if let Value::String(target) = self.tx.get(object, field)? {
                self.delete_tree(&ObjectId::from_string(target), keep, depth + 1)?;
            }
        }
        if ty == "Table" {
            for (_, cell) in self.tx.map_entries(object, "cells")? {
                if let Some(Value::String(body)) = cell.get("text") {
                    self.delete_tree(&ObjectId::from_string(body.as_str()), keep, depth + 1)?;
                }
            }
        }
        self.tx.delete(object)
    }

    fn write_scope(&mut self, scope: &Scope<'_>, previous: &HashMap<String, &Shape>) -> KdmResult<bool> {
        // A shape is the one of the same identity before, wherever it was (a move to another part);
        // one without an identity (a view not settled) is the one of its number in this part.
        let here = scope.before.map(index_shapes).unwrap_or_default();
        let mut index = HashMap::new();
        kition_slide_model::walk(scope.after, &mut |shape, _| {
            let before = if shape.identity.is_empty() { here.get(&shape.id).copied() } else { previous.get(&shape.identity).copied() };
            if let Some(before) = before {
                index.insert(shape.id, before);
            }
        });
        let field = "shapes";
        self.write_shapes(&scope.object, field, &scope.object, scope.before, scope.after, &index, 0)
    }

    /// Writes `after` (one shape list: a holder's, or a group's children) and makes `owner.field`
    /// list it.
    fn write_shapes(
        &mut self,
        owner: &ObjectId,
        field: &str,
        scope: &ObjectId,
        before: Option<&[Shape]>,
        after: &[Shape],
        index: &HashMap<ShapeId, &Shape>,
        depth: usize,
    ) -> KdmResult<bool> {
        if depth > MAX_DEPTH {
            return Err(kdm_err("groups nest too deep to write"));
        }
        let mut wrote = false;
        for shape in after {
            wrote |= self.write_shape(scope, index.get(&shape.id).copied(), shape, index, depth)?;
        }
        let same_order =
            !self.fresh.contains(owner) && before.is_some_and(|b| b.len() == after.len() && b.iter().zip(after).all(|(x, y)| x.id == y.id));
        if !same_order {
            let order: Vec<ObjectId> = after.iter().filter_map(|s| self.ids.shape(scope, s.id).cloned()).collect();
            wrote |= sync_list(self.tx, owner, field, &order)? > 0;
        }
        Ok(wrote)
    }

    fn write_shape(
        &mut self,
        scope: &ObjectId,
        before: Option<&Shape>,
        after: &Shape,
        index: &HashMap<ShapeId, &Shape>,
        depth: usize,
    ) -> KdmResult<bool> {
        let object = self.object_of(self.ids.shape(scope, after.id))?;
        let before = before.filter(|_| !self.fresh.contains(&object));
        // `before` is the shape as it was, wherever it was: one moved to another part (or
        // renumbered there) compares equal yet has a new address.
        let mut readdressed = false;
        if before.is_some() {
            let address = self.ids.slides.local(scope).map_or(Value::Null, |slide| json!({"slide": slide.0, "number": after.id.0}));
            if self.tx.get(&object, "address")? != address {
                self.tx.set(&object, "address", address)?;
                readdressed = true;
            }
        }
        if before == Some(after) {
            // What a group holds moved with it.
            for child in after.children() {
                readdressed |= self.write_shape(scope, Some(child), child, index, depth + 1)?;
            }
            return Ok(readdressed);
        }
        // The shape's members are fields of their own (`crate::look`); its other fields are
        // registers.
        let split = |f: Fields| -> (Fields, Value) {
            let mut look = Value::Null;
            let rest = f
                .into_iter()
                .filter_map(|(k, v)| {
                    if k == "props" {
                        look = v;
                        None
                    } else {
                        Some((k, v))
                    }
                })
                .collect();
            (rest, look)
        };
        let (rest, look) = split(shape_fields(after, scope, self.ids)?);
        let (before_rest, before_look) = match before.map(|b| shape_fields(b, scope, self.ids)).transpose()? {
            Some(f) => {
                let (r, l) = split(f);
                (Some(r), Some(l))
            }
            None => (None, None),
        };
        let mut wrote = self.set_fields(&object, before_rest, rest)?;
        wrote |= crate::look::write(self.tx, &object, before_look.as_ref(), &look)?;
        wrote |= self.write_shape_text(&object, before, after)?;
        match &after.kind {
            ShapeKind::Group { children, .. } => {
                let old = before.map(|b| b.children());
                wrote |= self.write_shapes(&object, "children", scope, old, children, index, depth + 1)?;
            }
            _ if before.is_some_and(Shape::is_group) => {
                wrote |= sync_list(self.tx, &object, "children", &[])? > 0;
            }
            _ => {}
        }
        match &after.kind {
            ShapeKind::Chart(_) => {
                wrote |= crate::charts::write(self.tx, &object, &chart_parts(after, scope, self.ids)?)?;
            }
            _ => {
                if let Value::String(chart) = self.tx.get(&object, "chart")? {
                    self.delete_tree(&ObjectId::from_string(chart), &HashSet::new(), 0)?;
                    self.tx.set(&object, "chart", Value::Null)?;
                    wrote = true;
                }
            }
        }
        let old_table = match before.map(|b| &b.kind) {
            Some(ShapeKind::Table(t)) => self.ids.tables.get(&object).cloned().map(|ids| (t, ids)),
            _ => None,
        };
        match &after.kind {
            ShapeKind::Table(t) => wrote |= self.write_table(&object, scope, old_table, t)?,
            _ => {
                if let Some(table) = self.ids.tables.remove(&object) {
                    self.forget_cells(&table.table);
                    self.delete_tree(&table.table, &HashSet::new(), 0)?;
                    self.tx.set(&object, "table", Value::Null)?;
                    wrote = true;
                }
            }
        }
        Ok(wrote)
    }

    fn write_table(&mut self, shape: &ObjectId, scope: &ObjectId, before: Option<(&Table, TableIds)>, after: &Table) -> KdmResult<bool> {
        // The view's grid must match the objects it was read or written with; anything else (a
        // table read without its object) is rewritten as a new table.
        let before = before.filter(|(t, ids)| t.rows.len() == ids.rows.len() && t.cols.len() == ids.cols.len());
        let Some((old, old_ids)) = before else {
            if let Some(stale) = self.ids.tables.remove(shape) {
                self.forget_cells(&stale.table);
                self.delete_tree(&stale.table, &HashSet::new(), 0)?;
            }
            let table = self.tx.create("Table", fields(vec![("props", table_props(after)?)]))?;
            self.tx.set(shape, "table", json!(table.as_str()))?;
            let mut ids = TableIds { table: table.clone(), rows: Vec::new(), cols: Vec::new() };
            for (c, width) in after.cols.iter().enumerate() {
                let col = self.tx.create("Column", fields(vec![("id", json!(after.col_ids.get(c))), ("width", json!(width))]))?;
                self.tx.list_insert(&table, "columns", c, &col)?;
                ids.cols.push(col);
            }
            for (r, row) in after.rows.iter().enumerate() {
                let row_object = self.tx.create("Row", fields(vec![("id", json!(row.identity)), ("height", json!(row.height))]))?;
                self.tx.list_insert(&table, "rows", r, &row_object)?;
                for (c, col) in ids.cols.iter().enumerate() {
                    let (_, v) = self.cell_entry(&table, &row_object, col, scope, None, row.cells.get(c))?;
                    self.tx.map_set(&table, "cells", &cell_key(&row_object, col), v)?;
                }
                ids.rows.push(row_object);
            }
            self.ids.tables.insert(shape.clone(), ids);
            return Ok(true);
        };
        let table = old_ids.table.clone();
        let mut wrote = false;
        let props = table_props(after)?;
        if table_props(old)? != props {
            self.tx.set(&table, "props", props)?;
            wrote = true;
        }

        // Pair only immutable member identities. Equal content never proves continuity.
        let before_cols: HashMap<_, _> = old.col_ids.iter().enumerate().map(|(at, id)| (id, at)).collect();
        let col_partner: Vec<_> = after.col_ids.iter().map(|id| before_cols.get(id).copied()).collect();
        let before_rows: HashMap<_, _> = old.rows.iter().enumerate().map(|(at, row)| (&row.identity, at)).collect();
        let row_partner: Vec<_> = after.rows.iter().map(|row| before_rows.get(&row.identity).copied()).collect();

        let kept_cols: HashSet<usize> = col_partner.iter().flatten().copied().collect();
        let kept_rows: HashSet<usize> = row_partner.iter().flatten().copied().collect();
        // Removed columns and rows: their objects, cells and the cells' text bodies.
        for (i, col) in old_ids.cols.iter().enumerate() {
            if !kept_cols.contains(&i) {
                for row in &old_ids.rows {
                    self.tx.map_delete(&table, "cells", &cell_key(row, col))?;
                    self.drop_cell_body(&table, row, col)?;
                }
                if self.tx.exists(col) {
                    self.tx.delete(col)?;
                }
                wrote = true;
            }
        }
        for (i, row) in old_ids.rows.iter().enumerate() {
            if !kept_rows.contains(&i) {
                for (c, col) in old_ids.cols.iter().enumerate() {
                    if kept_cols.contains(&c) {
                        self.tx.map_delete(&table, "cells", &cell_key(row, col))?;
                        self.drop_cell_body(&table, row, col)?;
                    }
                }
                if self.tx.exists(row) {
                    self.tx.delete(row)?;
                }
                wrote = true;
            }
        }
        let mut cols = Vec::with_capacity(after.cols.len());
        for (j, width) in after.cols.iter().enumerate() {
            match col_partner.get(j).copied().flatten() {
                Some(i) => {
                    let col = old_ids.cols.get(i).cloned().ok_or_else(|| kdm_err("a table column has no object"))?;
                    if old.cols.get(i) != Some(width) {
                        self.tx.set(&col, "width", json!(width))?;
                        wrote = true;
                    }
                    cols.push((col, Some(i)));
                }
                None => {
                    cols.push((self.tx.create("Column", fields(vec![("id", json!(after.col_ids.get(j))), ("width", json!(width))]))?, None));
                    wrote = true;
                }
            }
        }
        let mut rows = Vec::with_capacity(after.rows.len());
        for (j, row) in after.rows.iter().enumerate() {
            match row_partner.get(j).copied().flatten() {
                Some(i) => {
                    let object = old_ids.rows.get(i).cloned().ok_or_else(|| kdm_err("a table row has no object"))?;
                    if old.rows.get(i).map(|r| r.height) != Some(row.height) {
                        self.tx.set(&object, "height", json!(row.height))?;
                        wrote = true;
                    }
                    rows.push((object, Some(i)));
                }
                None => {
                    rows.push((self.tx.create("Row", fields(vec![("id", json!(row.identity)), ("height", json!(row.height))]))?, None));
                    wrote = true;
                }
            }
        }
        for (r, (row_object, old_r)) in rows.iter().enumerate() {
            let Some(row) = after.rows.get(r) else { continue };
            for (c, (col_object, old_c)) in cols.iter().enumerate() {
                let new_cell = row.cells.get(c);
                // `None`: the cell's row or column is new; `Some(None)`: the old row had no cell there.
                let old_cell = match (old_r, old_c) {
                    (Some(i), Some(k)) => old.rows.get(*i).map(|old_row| old_row.cells.get(*k)),
                    _ => None,
                };
                if old_cell.is_some_and(|o| o == new_cell) {
                    continue;
                }
                let owner = BodyOwner::Cell { table: table.clone(), row: row_object.clone(), col: col_object.clone() };
                let old_body = self.ids.bodies.get(&owner).map(|b| b.body.clone());
                let old_v = match old_cell {
                    Some(Some(cell)) => Some(self.cell_value(cell, old_body.as_ref(), scope)?),
                    Some(None) => Some(Value::Null),
                    None => None,
                };
                let (w, v) = self.cell_entry(&table, row_object, col_object, scope, old_cell.flatten(), new_cell)?;
                wrote |= w;
                if old_v.as_ref() != Some(&v) {
                    self.tx.map_set(&table, "cells", &cell_key(row_object, col_object), v)?;
                    wrote = true;
                }
            }
        }
        let col_objects: Vec<ObjectId> = cols.into_iter().map(|(o, _)| o).collect();
        let row_objects: Vec<ObjectId> = rows.into_iter().map(|(o, _)| o).collect();
        wrote |= sync_list(self.tx, &table, "columns", &col_objects)? > 0;
        wrote |= sync_list(self.tx, &table, "rows", &row_objects)? > 0;
        self.ids.tables.insert(shape.clone(), TableIds { table, rows: row_objects, cols: col_objects });
        Ok(wrote)
    }

    /// A cell's map value: the cell without its text, and the `TextBody` holding the text.
    fn cell_value(&self, cell: &Cell, body: Option<&ObjectId>, scope: &ObjectId) -> KdmResult<Value> {
        let mut v = value(cell)?;
        if let Some(map) = v.as_object_mut() {
            map.remove("text");
            if let Some(body) = body {
                map.insert("text".into(), json!(body.as_str()));
            }
        }
        Ok(refs_out(v, self.ids, Some(scope)))
    }

    /// Writes one cell's text body (`after`; `None`: no cell there) and answers whether it wrote
    /// and the cell's map value.
    fn cell_entry(
        &mut self,
        table: &ObjectId,
        row: &ObjectId,
        col: &ObjectId,
        scope: &ObjectId,
        before: Option<&Cell>,
        after: Option<&Cell>,
    ) -> KdmResult<(bool, Value)> {
        let owner = BodyOwner::Cell { table: table.clone(), row: row.clone(), col: col.clone() };
        let Some(cell) = after else {
            let wrote = self.drop_cell_body(table, row, col)?;
            return Ok((wrote, Value::Null));
        };
        let known = self.ids.bodies.get(&owner).map(|b| b.body.clone());
        let (wrote, body) = match known {
            Some(body) if before.map(|b| &b.text) == Some(&cell.text) => (false, body),
            _ => self.write_body(owner, before.map(|b| (&b.text, Memo::default())), &cell.text, &Memo::default())?,
        };
        Ok((wrote, self.cell_value(cell, Some(&body), scope)?))
    }

    /// Deletes the text body of a cell that is gone. Answers whether there was one.
    fn drop_cell_body(&mut self, table: &ObjectId, row: &ObjectId, col: &ObjectId) -> KdmResult<bool> {
        let owner = BodyOwner::Cell { table: table.clone(), row: row.clone(), col: col.clone() };
        match self.ids.bodies.remove(&owner) {
            Some(ids) => {
                self.delete_tree(&ids.body, &HashSet::new(), 0)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Forgets the cell bodies of `table` (deleted with it).
    fn forget_cells(&mut self, table: &ObjectId) {
        self.ids.bodies.retain(|owner, _| !matches!(owner, BodyOwner::Cell { table: t, .. } if t == table));
    }

    /// A shape's text: its `TextBody` written, or deleted when the shape has no text.
    fn write_shape_text(&mut self, object: &ObjectId, before: Option<&Shape>, after: &Shape) -> KdmResult<bool> {
        let owner = BodyOwner::Shape(object.clone());
        let old_body = self.ids.bodies.get(&owner).map(|b| b.body.clone());
        let old_text = before.and_then(|b| b.text.as_ref().map(|t| (t, Memo::of(b))));
        let memo = Memo::of(after);
        let mut wrote = false;
        match &after.text {
            Some(text) => {
                if old_body.is_none() || old_text.as_ref() != Some(&(text, memo.clone())) {
                    let (w, body) = self.write_body(owner, old_text, text, &memo)?;
                    wrote |= w;
                    if old_body.as_ref() != Some(&body) {
                        self.tx.set(object, "text", json!(body.as_str()))?;
                        wrote = true;
                    }
                }
            }
            None => {
                if let Some(ids) = self.ids.bodies.remove(&owner) {
                    self.delete_tree(&ids.body, &HashSet::new(), 0)?;
                    self.tx.set(object, "text", Value::Null)?;
                    wrote = true;
                }
            }
        }
        Ok(wrote)
    }

    /// A slide's notes, as [`Writer::write_shape_text`] does a shape's text. Every slide gets a
    /// body, even with empty notes: typing a slide's first notes then edits that body, as every
    /// later edit does, rather than creating one (the `notesBody` register names one body).
    fn write_notes(&mut self, slide: &ObjectId, before: Option<&TextBody>, after: &TextBody) -> KdmResult<bool> {
        let owner = BodyOwner::Notes(slide.clone());
        let old_body = self.ids.bodies.get(&owner).map(|b| b.body.clone());
        if before == Some(after) {
            return Ok(false);
        }
        let (mut wrote, body) = self.write_body(owner, before.map(|b| (b, Memo::default())), after, &Memo::default())?;
        if old_body.as_ref() != Some(&body) {
            self.tx.set(slide, "notesBody", json!(body.as_str()))?;
            wrote = true;
        }
        Ok(wrote)
    }

    /// A new `Paragraph` holding `p`.
    fn new_paragraph(&mut self, p: &Paragraph) -> KdmResult<ObjectId> {
        let ids = &*self.ids;
        let fix = |v: &mut Value| to_objects(v, ids, None);
        let props = paragraph_props(p, &fix)?;
        let runs = to_runs(p, &fix)?;
        let object = self.tx.create("Paragraph", fields(vec![("props", props)]))?;
        write_rich_text(self.tx, &object, "text", &[], &runs).map_err(kdm_err)?;
        self.ids.texts.insert(object.clone(), Arc::new(canon(runs)));
        Ok(object)
    }

    /// Writes `after` as `owner`'s text body: the body the view holds for it diffed against
    /// `before` (paragraphs aligned by [`align_paragraphs`], text and run properties written by
    /// character), or, when it holds none matching `before`, a new `TextBody`. Answers whether it
    /// wrote, and the body's object (the caller points the owner at it when it changed).
    /// `memo`: Slide's own members beside the frame (a shape's; empty for notes and cells).
    fn write_body(&mut self, owner: BodyOwner, before: Option<(&TextBody, Memo)>, after: &TextBody, memo: &Memo) -> KdmResult<(bool, ObjectId)> {
        let known = self
            .ids
            .bodies
            .get(&owner)
            .cloned()
            .filter(|ids| before.as_ref().is_some_and(|(b, _)| b.paragraphs.len() == ids.paragraphs.len()) && self.tx.exists(&ids.body));
        let (Some(known), Some((old, old_memo))) = (known, before) else {
            if let Some(stale) = self.ids.bodies.remove(&owner) {
                self.delete_tree(&stale.body, &HashSet::new(), 0)?;
            }
            let props = {
                let ids = &*self.ids;
                body_props(after, memo, &|v: &mut Value| to_objects(v, ids, None))?
            };
            let body = self.tx.create("TextBody", fields(vec![("props", props)]))?;
            let mut paragraphs = Vec::with_capacity(after.paragraphs.len());
            for (j, p) in after.paragraphs.iter().enumerate() {
                let object = self.new_paragraph(p)?;
                self.tx.list_insert(&body, "paragraphs", j, &object)?;
                paragraphs.push(object);
            }
            self.ids.bodies.insert(owner, BodyIds::plain(body.clone(), paragraphs));
            return Ok((true, body));
        };
        let body = known.body.clone();
        let mut wrote = false;
        let (old_props, new_props) = {
            let ids = &*self.ids;
            let fix = |v: &mut Value| to_objects(v, ids, None);
            (body_props(old, &old_memo, &fix)?, body_props(after, memo, &fix)?)
        };
        if old_props != new_props {
            self.tx.set(&body, "props", new_props)?;
            wrote = true;
        }
        // Every listed paragraph's field as last read or written (what its write diffs from), split
        // at its anchors (`crate::pieces`).
        let mut was: HashMap<ObjectId, Composition> = HashMap::new();
        for (i, object) in known.paragraphs.iter().enumerate() {
            let plain = known.pieces.get(i).is_none_or(|p| p.len() == 1 && p.first().is_some_and(|p| p.object == *object && p.tail.is_none()));
            let truth = match (self.ids.texts.get(object), old.paragraphs.get(i)) {
                (Some(truth), _) => canon(truth.as_ref().clone()),
                (None, Some(q)) if plain => {
                    let ids = &*self.ids;
                    canon(to_runs(q, &|v: &mut Value| to_objects(v, ids, None))?)
                }
                _ => Vec::new(),
            };
            was.insert(object.clone(), compose(&truth));
        }
        for object in known.merged.iter().flatten() {
            let truth = self.ids.texts.get(object).map(|t| canon(t.as_ref().clone())).unwrap_or_default();
            was.insert(object.clone(), compose(&truth));
        }
        let pieces_of =
            |i: usize| known.pieces.get(i).cloned().unwrap_or_else(|| known.paragraphs.get(i).map(|o| vec![Piece::own(o)]).unwrap_or_default());
        let view_of = |parts: &[Piece], was: &HashMap<ObjectId, Composition>| -> Vec<Vec<TextRun>> {
            parts.iter().map(|p| was.get(&p.object).map(|c| c.piece(p.tail).to_vec()).unwrap_or_default()).collect()
        };
        let runs_of = |p: &Paragraph, ids: &Ids| -> KdmResult<Vec<TextRun>> { Ok(canon(to_runs(p, &|v: &mut Value| to_objects(v, ids, None))?)) };
        let old_texts: Vec<String> = (0..old.paragraphs.len()).map(|i| text_of(&view_of(&pieces_of(i), &was).concat())).collect();
        let new_runs: Vec<Vec<TextRun>> = after.paragraphs.iter().map(|p| runs_of(p, self.ids)).collect::<KdmResult<_>>()?;
        let new_texts: Vec<String> = new_runs.iter().map(|r| text_of(r)).collect();

        // Paragraphs paired by content (`align_paragraphs`). A split keeps the object for the first
        // half and makes the second a new paragraph; a merge keeps both objects, the second merged
        // into the first behind a merge anchor (`crate::pieces`); a paragraph whose view went is
        // deleted.
        let mut partner = align_paragraphs(&old.paragraphs, &after.paragraphs);
        for j in 0..after.paragraphs.len().saturating_sub(1) {
            let (Some(None), Some(Some(i))) = (partner.get(j).copied(), partner.get(j + 1).copied()) else { continue };
            if !new_texts[j].is_empty() && !new_texts[j + 1].is_empty() && old_texts.get(i) == Some(&format!("{}{}", new_texts[j], new_texts[j + 1]))
            {
                partner[j] = Some(i);
                partner[j + 1] = None;
            }
        }
        let mut merges: HashMap<usize, usize> = HashMap::new();
        for i in 1..old.paragraphs.len() {
            let paired = |k: usize| partner.iter().position(|p| *p == Some(k));
            let (first, second) = (paired(i - 1), paired(i));
            let j = match (first, second) {
                (Some(j), None) | (None, Some(j)) => j,
                _ => continue,
            };
            if !old_texts[i].is_empty() && new_texts[j] == format!("{}{}", old_texts[i - 1], old_texts[i]) {
                partner[j] = Some(i - 1);
                merges.insert(i - 1, i);
            }
        }
        let merging: HashSet<usize> = merges.values().copied().collect();
        let kept: HashSet<usize> = partner.iter().flatten().copied().chain(merging.iter().copied()).collect();
        // A deleted paragraph's fields go, with the paragraphs merged into it; the tails it showed
        // of other fields go with its view.
        let mut gone: HashSet<ObjectId> = HashSet::new();
        for (i, object) in known.paragraphs.iter().enumerate() {
            if !kept.contains(&i) {
                gone.insert(object.clone());
                gone.extend(known.merged.get(i).into_iter().flatten().cloned());
            }
        }
        let mut now = was.clone();
        for i in 0..known.paragraphs.len() {
            if kept.contains(&i) {
                continue;
            }
            for piece in pieces_of(i) {
                if let (false, Some(t)) = (gone.contains(&piece.object), piece.tail)
                    && let Some(slot) = now.get_mut(&piece.object).and_then(|c| c.tails.get_mut(t))
                {
                    slot.1.clear();
                }
            }
        }

        // New paragraphs first, so a split anchor can name the one split off.
        let mut objects: Vec<Option<ObjectId>> = vec![None; after.paragraphs.len()];
        for (j, p) in after.paragraphs.iter().enumerate() {
            if partner.get(j).copied().flatten().is_none() {
                objects[j] = Some(self.new_paragraph(p)?);
                wrote = true;
            }
        }
        let mut merged_into: Vec<Vec<ObjectId>> = vec![Vec::new(); after.paragraphs.len()];
        let mut splits: HashMap<ObjectId, (usize, ObjectId)> = HashMap::new();
        let mut merge_marks: HashMap<ObjectId, ObjectId> = HashMap::new();
        for (j, p) in after.paragraphs.iter().enumerate() {
            let Some(i) = partner.get(j).copied().flatten() else { continue };
            let (Some(object), Some(q)) = (known.paragraphs.get(i).cloned(), old.paragraphs.get(i)) else {
                return Err(kdm_err("a paragraph has no object"));
            };
            objects[j] = Some(object.clone());
            merged_into[j] = known.merged.get(i).cloned().unwrap_or_default();
            let mut parts = pieces_of(i);
            if let Some(&second) = merges.get(&i) {
                parts.extend(pieces_of(second));
                if let Some(second_object) = known.paragraphs.get(second) {
                    merged_into[j].push(second_object.clone());
                    merge_marks.insert(second_object.clone(), object.clone());
                }
                merged_into[j].extend(known.merged.get(second).into_iter().flatten().cloned());
            }
            let losing: Vec<bool> = parts.iter().map(|piece| gone.contains(&piece.object)).collect();
            let lost = losing.contains(&true);
            if q == p && !lost && !merges.contains_key(&i) {
                continue;
            }
            let (old_props, new_props) = {
                let ids = &*self.ids;
                let fix = |v: &mut Value| to_objects(v, ids, None);
                (paragraph_props(q, &fix)?, paragraph_props(p, &fix)?)
            };
            if old_props != new_props {
                self.tx.set(&object, "props", new_props)?;
                wrote = true;
            }
            let olds = view_of(&parts, &was);
            let old_view = canon(olds.concat());
            let new_view = new_runs.get(j).cloned().unwrap_or_default();
            if new_view == old_view && !lost {
                continue;
            }
            let old_text = text_of(&old_view);
            let lens: Vec<usize> = olds.iter().map(|runs| char_len(runs)).collect();
            for (piece, runs) in parts.iter().zip(assign(&old_text, &lens, &losing, &new_view)) {
                if gone.contains(&piece.object) {
                    continue;
                }
                let Some(c) = now.get_mut(&piece.object) else { continue };
                match piece.tail {
                    None => c.visible = runs,
                    Some(t) => {
                        if let Some(slot) = c.tails.get_mut(t) {
                            slot.1 = runs;
                        }
                    }
                }
            }
            // Enter inside this paragraph's own text: a split anchor at the split point, so text
            // typed concurrently after it follows the second half.
            if let (Some(None), Some(next)) = (partner.get(j + 1).copied(), new_texts.get(j + 1)) {
                let at = char_len(&new_view);
                let own = was.get(&object).map_or(0, |c| char_len(&c.visible));
                if at > 0
                    && !next.is_empty()
                    && at < own
                    && old_text == format!("{}{next}", new_texts[j])
                    && let Some(Some(target)) = objects.get(j + 1)
                {
                    splits.insert(object.clone(), (at, target.clone()));
                }
            }
        }

        // Each changed field, written where it differs from what it held.
        let mut listed: Vec<ObjectId> = Vec::new();
        for (j, object) in objects.iter().enumerate() {
            let Some(object) = object else { continue };
            listed.push(object.clone());
            listed.extend(merged_into[j].iter().cloned());
        }
        for object in &listed {
            let (Some(c), Some(before)) = (now.get_mut(object), was.get(object)) else { continue };
            let mark = match (splits.get(object), merge_marks.get(object)) {
                (Some((at, target)), _) => Some((*at, Mark::split(target))),
                (None, Some(target)) => Some((0, Mark::merge(target))),
                (None, None) => None,
            };
            if mark.is_none() && c == before {
                continue;
            }
            let tx = &*self.tx;
            c.tails.retain(|(mark, tail)| !tail.is_empty() || !gone.contains(&mark.target) && tx.exists(&mark.target));
            let truth = before.runs();
            let new_truth = match mark {
                Some((at, mark)) => {
                    // The anchor first, between two characters still there (a merge anchor at the
                    // start), then the rest.
                    let mut with = slice(&truth, 0, at);
                    with.push(anchor(&mark));
                    with.extend(slice(&truth, at, char_len(&truth)));
                    let with = canon(with);
                    write_rich_text(self.tx, object, "text", &truth, &with).map_err(kdm_err)?;
                    // A split's tail starts empty (the moved text goes); a merge's is everything
                    // the merged paragraph showed of its own.
                    let tail = if mark.merge { std::mem::take(&mut c.visible) } else { Vec::new() };
                    c.tails.insert(0, (mark, tail));
                    let new_truth = c.runs();
                    write_rich_text(self.tx, object, "text", &with, &new_truth).map_err(kdm_err)?;
                    new_truth
                }
                None => {
                    let new_truth = c.runs();
                    if new_truth != truth {
                        write_rich_text(self.tx, object, "text", &truth, &new_truth).map_err(kdm_err)?;
                    }
                    new_truth
                }
            };
            wrote = true;
            self.ids.texts.insert(object.clone(), Arc::new(new_truth));
        }
        for object in known.objects() {
            if listed.contains(object) {
                continue;
            }
            if self.tx.exists(object) {
                self.tx.delete(object)?;
                wrote = true;
            }
            self.ids.texts.remove(object);
        }
        wrote |= sync_list(self.tx, &body, "paragraphs", &listed)? > 0;
        // What each shown paragraph shows now.
        let fields: HashMap<ObjectId, Composition> =
            listed.iter().filter_map(|o| self.ids.texts.get(o).map(|t| (o.clone(), compose(t)))).filter(|(_, c)| !c.tails.is_empty()).collect();
        let list: Vec<(ObjectId, bool)> = listed.iter().map(|o| (o.clone(), true)).collect();
        let shown = layout(&list, &fields);
        let paragraphs: Vec<ObjectId> = objects.into_iter().flatten().collect();
        let pieces = paragraphs.iter().map(|o| shown.pieces.get(o).cloned().unwrap_or_else(|| vec![Piece::own(o)])).collect();
        self.ids.bodies.insert(owner, BodyIds { body: body.clone(), paragraphs, pieces, merged: merged_into });
        Ok((wrote, body))
    }

    /// A slide's animations: aligned by content (then by the shape they animate), so an edit,
    /// insert, delete or reorder keeps every animation's object.
    fn write_animations(&mut self, slide: &ObjectId, before: Option<&[Animation]>, after: &[Animation]) -> KdmResult<bool> {
        let mut existing = self.ids.animations.get(slide).cloned().unwrap_or_default();
        let before = before.unwrap_or(&[]);
        if existing.len() != before.len() {
            // The view does not match the objects it was read with: rewrite.
            for object in &existing {
                if self.tx.exists(object) {
                    self.tx.delete(object)?;
                }
            }
            existing.clear();
            let mut objects = Vec::new();
            for a in after {
                objects.push(self.tx.create("Animation", fields(vec![("props", animation_props(a, slide, self.ids)?)]))?);
            }
            sync_list(self.tx, slide, "animations", &objects)?;
            let wrote = !objects.is_empty() || !before.is_empty();
            self.ids.animations.insert(slide.clone(), objects);
            return Ok(wrote);
        }
        let before_values: Vec<(Value, u32)> =
            before.iter().map(|a| Ok((animation_props(a, slide, self.ids)?, a.shape.0))).collect::<KdmResult<_>>()?;
        let after_values: Vec<(Value, u32)> =
            after.iter().map(|a| Ok((animation_props(a, slide, self.ids)?, a.shape.0))).collect::<KdmResult<_>>()?;
        if before_values == after_values {
            return Ok(false);
        }
        let partner = align_animations(&before_values, &after_values);
        let kept: HashSet<usize> = partner.iter().flatten().copied().collect();
        let mut wrote = false;
        for (i, object) in existing.iter().enumerate() {
            if !kept.contains(&i) && self.tx.exists(object) {
                self.tx.delete(object)?;
                wrote = true;
            }
        }
        let mut objects = Vec::with_capacity(after.len());
        for (j, (v, _)) in after_values.into_iter().enumerate() {
            match partner.get(j).copied().flatten() {
                Some(i) => {
                    let object = existing.get(i).cloned().ok_or_else(|| kdm_err("an animation has no object"))?;
                    if before_values.get(i).map(|(old, _)| old) != Some(&v) {
                        self.tx.set(&object, "props", v)?;
                        wrote = true;
                    }
                    objects.push(object);
                }
                None => {
                    objects.push(self.tx.create("Animation", fields(vec![("props", v)]))?);
                    wrote = true;
                }
            }
        }
        wrote |= sync_list(self.tx, slide, "animations", &objects)? > 0;
        self.ids.animations.insert(slide.clone(), objects);
        Ok(wrote)
    }
}

/// [`align`] for a slide's animations, several of which can be alike: what the lists have in common
/// at both ends stays as it is, so an animation made like its neighbour is not taken for it, and one
/// that is now somewhere else in the list is the one it was.
fn align_animations<K: PartialEq>(before: &[(Value, K)], after: &[(Value, K)]) -> Vec<Option<usize>> {
    let same = |(was, is): &(&(Value, K), &(Value, K))| was == is;
    let head = before.iter().zip(after).take_while(same).count();
    let (before_rest, after_rest) = (before.get(head..).unwrap_or_default(), after.get(head..).unwrap_or_default());
    let tail = before_rest.iter().rev().zip(after_rest.iter().rev()).take_while(same).count();
    let (changed, now) = (before_rest.len() - tail, after_rest.len() - tail);
    let between = align(before_rest.get(..changed).unwrap_or_default(), after_rest.get(..now).unwrap_or_default());
    let mut partner: Vec<Option<usize>> = (0..head).map(Some).collect();
    partner.extend(between.into_iter().map(|was| was.map(|was| head + was)));
    partner.extend((head + changed..before.len()).map(Some));
    let kept: HashSet<usize> = partner.iter().flatten().copied().collect();
    let mut moved: Vec<usize> = (0..before.len()).filter(|was| !kept.contains(was)).collect();
    for (slot, is) in partner.iter_mut().zip(after).filter(|(slot, _)| slot.is_none()) {
        *slot = moved.iter().position(|&was| before.get(was) == Some(is)).map(|found| moved.remove(found));
    }
    partner
}

/// A section or custom show as [`Writer::write_groups`] pairs and writes it (a custom show has no
/// identity).
#[derive(Clone, PartialEq)]
struct Group<'a> {
    identity: Option<&'a str>,
    name: &'a str,
    slides: &'a [kition_slide_model::SlideId],
}
