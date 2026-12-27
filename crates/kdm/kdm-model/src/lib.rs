//! Bridges Kition Slide's [`SlideFile`] ([`kition_slide_model`]) to a `kit.slide` KDM state.
//!
//! [`SlideModel`] implements [`KitModel`]: the engine's materialised view of a KDM state, the same
//! [`SlideFile`] the rest of the engine already knows. Masters, layouts, slides, shapes (with
//! nested group children), tables (with their rows and columns), animations and media become KDM
//! objects with their own identity, so an edit, an undo and a merged draft (data model 6.6) touch
//! only the objects they change;
//! [`write_document`] and [`write_changes`] are the engine command bridge's entry points: writing
//! a whole slide in one creating transaction, or only what a command changed.
//!
//! What lives where (`model/schema.json`):
//! - a shape's text body is a `TextBody` object (its `body` ref) listing `Paragraph` objects, each
//!   a `props` register and a `text` field whose marks are the run properties (K4, `src/text.rs`);
//!   table cells' and slide notes' text bodies are the same (a cell's map value names its body, a
//!   slide's `notesBody`). A split keeps the first half's object, with a split anchor where the
//!   second half began, and makes the second half a new paragraph; a merge keeps both objects,
//!   the second behind a merge anchor naming the first (`src/pieces.rs`), so text typed into
//!   either by another writer meanwhile stays in place; each paragraph's field is written from
//!   what it held when last read or written, so every KDM state reads the same runs. A shape's
//!   `kind` (what it is, in `KitDrawing`'s words: `shape`, `textBox`, `picture`, `group`,
//!   `connector`, `table`, `chart`, `media`, `ink`, `opaque`), `frame` and `name` are their own
//!   registers; every other member of the shape (`geometry`, `fill`, `stroke`, `effects`…), and each
//!   value its kind comes with (a picture's `picture`, a group's `child`, a connector's `start` and
//!   `end`), is a field of its own named as the member is (`src/look.rs`); its text is the
//!   `TextBody` its `text` names; an ink layer's strokes are entries of its `inkStrokes` map; except group children
//!   (`children` list), a table's grid (a `Table` object: `columns`/`rows` lists, and a `cells` map
//!   keyed `"<rowObjectId>:<colObjectId>"`, so a row or column insert adds one object and never
//!   shifts other cells), a chart (a `Chart` object: one `parts` map entry per member,
//!   `src/charts.rs`) and media (a `Media` object: pictures, sound, video, embedded fonts and
//!   package parts kept verbatim, its `blob` an asset reference to the host's asset,
//!   `{"asset":"kition-asset:<sha256>","mime":…}` ([`asset`]), the bytes kept by hash in the
//!   session only
//!   ([`BlobSink`]/[`BlobSource`]));
//! - sections and custom shows are `Section` and `CustomShow` objects listed by the slide file,
//!   each a `name` and a `slides` map with one entry per member slide (`src/members.rs`), so a
//!   draft's membership change merges per slide;
//! - comment threads are `CommentThread` objects beside the slides (`src/comments.rs`);
//! - everything not modelled as its own field is kept in a `json` register next to it (a slide's
//!   `props`/`background`/`transition`/`rawExt`, a master's `theme`/`listStyles`/`colorMap`, the
//!   slide file's `properties`/`show`/`notesMaster`…), so nothing is lost on a round trip. The
//!   values Doc, Sheet and Slide share (colours, fills, lines, effects, geometry, themes, document
//!   properties) are written as kition-office-core's stored types. The slide file's
//!   view properties (`SlideFile::view_props`: last view, zoom, guides) are private to the view
//!   that opened the file: never replicated, kept by [`SlideModel`] across reads.
//!
//! **Raw batches (`batchOps`).** Every type declares the raw operations an agent's batch may
//! run on it, guarded by the ordinary object, field, reference and insertion-window holds
//! (`direct`). Table rows and columns retain per-table immutable member identities across saves;
//! paragraphs are paired by content on reread. Positional creates and list operations are direct
//! contracts, and nested list gaps use the SDK's private ordinal history. Field writes on a
//! paragraph, row or column named by id are independent of unrelated ancestor positions.
//!
//! **Ids (S3).** Engine ids (`SlideId`, `ShapeId`, `LayoutId`, `MasterId`, `MediaId`) are never
//! replicated: [`read_document`] mints them (keeping, through [`Known`], the ones a session's view
//! already gave an object), and [`Ids`] maps them to object ids. Every id stored as *data* — a
//! slide's layout, connector ends, an animation's shape and trigger, a comment's shape, a section's
//! or custom show's member slides (map keys, `src/members.rs`), embedded fonts, a hyperlink to a slide, every media reference (pictures,
//! media clips, picture bullets and fills, sounds, previews) — is written as the object id it names
//! and translated back on read (`refs`). One that names nothing (a file's dangling reference) is
//! kept as the number it was.
//!
//! **Read repair.** What only a read can see (it is planned from the view's ids, which a
//! transaction does not hold): a paragraph or a comment listed twice, is written back by
//! [`SlideSession`] in a `system` transaction after each import, undo or redo and when it opens a
//! KDM state, and inside the undo step of a merged draft or a restore after them
//! (`src/siblings.rs`).
//!
//! **Repair (S4).** [`KitModel::validate`] clears what a merged draft, an undo or a redo left
//! dangling (a draft is checked against the document's changes since it was made, not against
//! what they deleted): animations of deleted
//! shapes, triggers and connector ends at deleted shapes, section and custom show members that are
//! deleted slides (and a slide two sections hold, from all but the first), embedded fonts of deleted media, dangling list entries, and a slide
//! whose layout is gone gets its master's first layout. An object listed twice in one list (a
//! KDM state stored that way) is read once, at its first place, and the repair removes its later
//! entries.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod asset;
mod blob_gc;
mod charts;
mod comments;
mod compare;
mod ids;
pub mod kslide;
mod live_steps;
mod look;
/// A shape's member fields: every member but its id, identity, name, kind, frame, text, children,
/// table and chart, and an ink layer's strokes.
pub use look::MEMBERS as SHAPE_MEMBERS;
mod members;
mod patch;
mod pieces;
mod read;
mod refs;
mod session;
mod siblings;
mod stored;
mod text;
mod validate;
mod write;

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, ObjectId, Origin, Schema, Tx};
use kition_kit::session::{BlobSink, BlobSource, Damage, KitError, KitModel};
use kition_slide_model::{MediaId, SlideFile};

use asset::MediaBytes;
pub use asset::MemoryBlobs;
pub use compare::normalize;
pub use ids::{BodyIds, BodyOwner, Ids, Known, TableIds};
pub use read::read_document;
pub use refs::{media_drawn, media_named, renumber_media, slide_with_media};
pub use session::{SlideSession, TakenBack};
pub use stored::{settle_batch, settle_premise_batch, stored_objects};
pub use write::{write_changes, write_comment_changes, write_document};

/// Re-exported so downstream crates (the engine command bridge) share this crate's exact pin.
pub use kition_kit;

type Result<T> = kition_kit::session::Result<T>;
pub(crate) type KdmResult<T> = std::result::Result<T, KdmError>;

const SCHEMA: &str = include_str!("../model/schema.json");

/// `model/schema.json`'s schema version. There is no migration from the shapes earlier builds
/// wrote: their KDM states are rebuilt from their files.
pub const SCHEMA_VERSION: u32 = 1;

/// The `SlideFile` object's id: one per KDM state, minted by [`write_document`] with
/// [`Tx::create_with_id`], so every reader finds it without an index.
pub(crate) fn root_id() -> ObjectId {
    ObjectId::from_string("slide-file")
}

fn kit_err(error: impl std::fmt::Display) -> KitError {
    KitError::new(error.to_string())
}

pub(crate) fn kdm_err(error: impl std::fmt::Display) -> KdmError {
    KdmError::Engine(error.to_string())
}

/// Media bytes the view already holds, by blob hash, so a reload does not copy them again.
pub(crate) type MediaCache = HashMap<String, MediaBytes>;

/// The media bytes a slide file holds, by hash: what a file brings of the assets its KDM state
/// names.
pub fn document_blobs(slide_file: &SlideFile) -> MemoryBlobs {
    let held = slide_file.media.iter().filter(|media| !media.data.is_empty());
    MemoryBlobs(held.map(|media| (asset::hash_of(&media.data), media.data.clone().into())).collect())
}

/// A file's slide, as [`KitModel::import`] reads it: `.kslide` or `.pptx`
/// (by content, else by `name`'s extension), with duplicate ids renumbered (a KDM state needs every
/// slide, layout, master and media id unique in the slide file, and every shape id unique on its slide,
/// layout or master).
pub fn decode(name: &str, bytes: &[u8]) -> Result<SlideFile> {
    decode_named(name, bytes).map(|(slide_file, _)| slide_file)
}

/// [`decode`], with what a `.pptx` calls its parts, for a save over it.
pub fn decode_named(name: &str, bytes: &[u8]) -> Result<(SlideFile, Option<kition_slide_pptx::Names>)> {
    let lower = name.to_ascii_lowercase();
    // Kition Slide's own file: the slides its content holds (media read as empty until the editor
    // hands their bytes over, `kslide::decode`).
    let (mut p, names) = if kslide::is_kslide(bytes) || !(kition_slide_pptx::sniff(bytes) || lower.ends_with(".pptx")) {
        (kslide::decode(bytes)?, None)
    } else {
        let (p, names) = kition_slide_pptx::import_named(bytes).map_err(kit_err)?;
        (p, Some(names))
    };
    ids::dedupe(&mut p);
    Ok((p, names))
}

/// The document id `slide_file` names (a `.kslide`'s or a new presentation's), or a new one: a KDM
/// state made for it is that document. A `.pptx` names none (document-data A1).
pub fn doc_id_of(slide_file: &SlideFile) -> DocId {
    slide_file.doc_id.as_deref().and_then(|id| DocId::parse(id).ok()).unwrap_or_default()
}

/// The engine's view of a `kit.slide` KDM state: the same [`SlideFile`] the rest of the engine
/// knows, plus the id maps [`write_changes`] needs to find each object again.
pub struct SlideModel {
    pub slide_file: SlideFile,
    ids: Ids,
    known: Known,
    media: MediaCache,
    /// Media blobs the view read as empty because the store lacked them (see `read::read_with`).
    missing: BTreeSet<String>,
}

/// The assets the media of `slide_file` wait for, by hash ([`asset::awaited_hash`]).
fn lacked(slide_file: &SlideFile) -> BTreeSet<String> {
    slide_file.media.iter().filter_map(|item| asset::awaited_hash(&item.data)).collect()
}

impl SlideModel {
    /// A view built by the caller itself: `slide_file` as written by [`write_document`] or
    /// [`write_changes`], with the ids they filled.
    pub fn from_parts(slide_file: SlideFile, ids: Ids) -> Self {
        let mut known = Known::default();
        known.remember(&slide_file, &ids);
        let missing = lacked(&slide_file);
        Self { slide_file, ids, known, media: MediaCache::new(), missing }
    }

    /// Replaces the view after the caller wrote `slide_file` to the KDM state itself (a diff
    /// bridge's [`write_changes`]), with the ids that write left.
    pub fn adopt(&mut self, slide_file: SlideFile, ids: Ids) {
        self.known.remember(&slide_file, &ids);
        // A copied item may name an asset whose bytes are not here, as one the view reads does.
        self.missing.extend(lacked(&slide_file));
        self.slide_file = slide_file;
        self.ids = ids;
    }

    /// The id maps, current as of the last `load`/`apply`/`adopt`. A diff bridge clones them into
    /// its own working copy for a [`write_changes`] transaction, then hands them back through
    /// [`SlideModel::adopt`].
    pub fn ids(&self) -> &Ids {
        &self.ids
    }

    /// The view of a whole KDM state, its media the bytes `blobs` holds (shared, not copied).
    pub(crate) fn open(kdm_state: &KdmState, blobs: &MemoryBlobs) -> Result<Self> {
        Self::read(kdm_state, blobs, &blobs.0)
    }

    fn read(kdm_state: &KdmState, blobs: &dyn BlobSource, held: &MediaCache) -> Result<Self> {
        let (slide_file, ids, media, missing) = read::read_with(kdm_state, blobs, &Known::default(), held).map_err(kit_err)?;
        let mut model = Self::from_parts(slide_file, ids);
        model.media = media;
        model.missing = missing;
        Ok(model)
    }

    /// Lets the next read take the bytes `blobs` holds as they are, instead of a copy of each.
    pub(crate) fn share(&mut self, blobs: &MemoryBlobs) {
        self.media.clone_from(&blobs.0);
    }

    fn reload(&mut self, kdm_state: &KdmState, blobs: &dyn BlobSource) -> Result<()> {
        let (mut slide_file, ids, media, missing) = read::read_with(kdm_state, blobs, &self.known, &self.media).map_err(kit_err)?;
        // The view properties are this view's own, never replicated.
        slide_file.view_props = self.slide_file.view_props.take();
        self.known.remember(&slide_file, &ids);
        self.slide_file = slide_file;
        self.ids = ids;
        self.media = media;
        self.missing = missing;
        Ok(())
    }

    /// Takes the numbers a live repair gave this writer's own slides and shapes, reading the view
    /// again under them.
    pub(crate) fn renumber(&mut self, renumbered: &stored::Renumbered, kdm_state: &KdmState, blobs: &dyn BlobSource) -> Result<()> {
        if renumbered.slides.is_empty() && renumbered.shapes.is_empty() {
            return Ok(());
        }
        self.known.renumber(renumbered);
        self.reload(kdm_state, blobs)
    }

    /// The media of `file` (the view, or the view with changes not written yet) that are empty
    /// because the store lacked their bytes, each with the hash of the asset it names.
    pub(crate) fn awaited(&self, kdm_state: &KdmState, file: &SlideFile) -> Vec<(MediaId, String)> {
        // `missing` is what the last whole read lacked; the view may hold less of it since.
        if self.missing.is_empty() {
            return Vec::new();
        }
        let names = |id: MediaId| {
            let object = self.ids.media.object(id)?;
            let reference: asset::AssetRef = serde_json::from_value(kdm_state.get(object, "blob").ok()?).ok()?;
            reference.hash().filter(|hash| self.missing.contains(*hash)).map(str::to_owned)
        };
        file.media.iter().filter(|item| item.data.is_empty()).filter_map(|item| Some((item.id, names(item.id)?))).collect()
    }

    /// Whether `blobs` now holds a media blob the view read as empty: the view needs a reload.
    pub fn awaits_any_of(&self, blobs: &MemoryBlobs) -> bool {
        self.missing.iter().any(|hash| blobs.0.contains_key(hash))
    }
}

impl std::fmt::Debug for SlideModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlideModel").field("slides", &self.slide_file.slides.len()).finish_non_exhaustive()
    }
}

impl KitModel for SlideModel {
    fn schema() -> Arc<Schema> {
        #[allow(clippy::expect_used)]
        Arc::new(Schema::parse(SCHEMA).expect("model/schema.json is a fixed, tested file"))
    }

    fn load(kdm_state: &KdmState, blobs: &dyn BlobSource) -> Result<Self> {
        Self::read(kdm_state, blobs, &MediaCache::new())
    }

    /// Patches the view: reads again only the slides `changed` touched when it can
    /// (`src/patch.rs`), else the whole view (keeping every surviving object's local id, and media
    /// bytes it already holds). An empty `changed` reloads the whole view.
    fn apply(&mut self, kdm_state: &KdmState, changed: &BTreeSet<ObjectId>, blobs: &dyn BlobSource) -> Result<Damage> {
        if !patch::patch(self, kdm_state, changed, blobs) {
            self.reload(kdm_state, blobs)?;
        }
        Ok(Damage::Full)
    }

    fn validate(tx: &mut Tx<'_>, changed: &BTreeSet<ObjectId>) -> Result<bool> {
        validate::validate(tx, changed).map_err(kit_err)
    }

    fn import(name: &str, bytes: &[u8], blobs: &mut dyn BlobSink, actor: ActorId) -> Result<KdmState> {
        // A `.kslide` is the slides' content: the same document, same ids.
        if kslide::is_kslide(bytes) {
            return kslide::open(bytes, actor);
        }
        let slide_file = decode(name, bytes)?;
        let mut ids = Ids::default();
        let (kdm_state, ()) = KdmState::create_with(Self::schema(), doc_id_of(&slide_file), actor, &Origin::system("import"), |tx| {
            write_document(tx, &slide_file, &mut ids, blobs)?;
            Ok(())
        })
        .map_err(kit_err)?;
        Ok(kdm_state)
    }

    /// `.pptx` when `name` says so, otherwise `.kslide`.
    fn export(&self, kdm_state: &KdmState, name: &str, _blobs: &dyn BlobSource) -> Result<Vec<u8>> {
        if name.to_ascii_lowercase().ends_with(".pptx") {
            let mut exported = self.slide_file.clone();
            // A PowerPoint package carries the document's id (S7).
            exported.doc_id = Some(kdm_state.doc_id().to_string());
            kition_slide_pptx::export(&exported).map_err(kit_err)
        } else {
            kslide::write(kdm_state, &[])
        }
    }
}
