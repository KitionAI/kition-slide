//! Comment threads (Kition Kit Standard 2.0 rule M23): each slide comment is a `CommentThread`
//! object beside the slides, its comments `Comment` objects listed in the thread, so a change that
//! only comments touches only these two types (all a principal with the sync protocol's
//! `commenter` role may write), and a reply is an object of its own in its thread's list.
//!
//! - A thread's `anchor` is KitCommon's anchor (CM-C3) `{ids, page, point, range?}`: `ids` the
//!   shape's object when the comment is on a shape (else the slide's), `page` the slide's object,
//!   `point` `{x, y}` the point on the slide in points, and for a thread on text `range`
//!   `{start, end}`, the characters of the shape's text. Nothing in a slide points back at its
//!   threads.
//! - A thread whose shape or slide is gone stays (KitCommon CM-C4): its `ids` name what it was on,
//!   an object that is not there, and its `quote` holds the words it was on; one whose slide is gone
//!   has the slide's name as its `label` and is read into [`SlideFile::orphans`].
//! - A `Comment` is `author` (the principal; a file's author name for a comment read from a file),
//!   `name` (the display name), `body`, `created`, and, as this kit's own optional fields, its
//!   `initials`, `props` (what the .pptx kept of it, [`kition_slide_model::CommentKept`]) and, for
//!   a reply placed on the slide, its own `anchor` holding only its `point`.
//! - The view's comment ids are the objects' ids (a top-level comment's `id` its thread's, `head`
//!   its own comment's), minted by the engine ([`kition_slide_model::SlideFile::fill_comment_ids`]).
//!   A view comment without a usable id (empty, or held by another comment) is written under an id
//!   derived from its content, the same in every write of that view.
//! - A comment listed twice in its thread, or listed but gone (a KDM state stored that way), reads
//!   once, or not at all; the session's read repair ([`repair`]) lists the thread's comments so in
//!   the KDM state.
//! - A thread that goes (deleted, or merged into a sibling) keeps its object, listing no comment,
//!   so a reply a draft adds to it (merged after the thread went, data model 6.6) is not lost: the
//!   thread reads again with it.

use std::collections::{BTreeMap, HashMap, HashSet};

use kition_kit::kdm::list::sync_list;
use kition_kit::kdm::{KdmState, ObjectId, Tx};
use kition_slide_model::{Comment, CommentKept, CommentOrphan, ShapeId, SlideFile};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::ids::Ids;
use crate::{KdmResult, kdm_err};

pub(crate) const THREAD: &str = "CommentThread";
pub(crate) const COMMENT: &str = "Comment";

/// Whether `id` can name an object (`[A-Za-z0-9][A-Za-z0-9:_-]{0,127}`).
fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 128
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-'))
}

fn fnv(parts: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.bytes().chain(std::iter::once(0xff)) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

/// A comment's content, for ids derived from it.
fn content_key(c: &Comment) -> u64 {
    fnv(&[&c.author, &c.author_id, &c.date, &c.text, &c.x.to_bits().to_string(), &c.y.to_bits().to_string()])
}

/// The keys a view's comments took, and for each derived key the next number to try after it, so
/// that many comments with the same content take their keys in time linear in their number.
#[derive(Default)]
struct Seen {
    taken: HashSet<String>,
    next: HashMap<String, u32>,
}

impl Seen {
    fn insert(&mut self, key: String) -> bool {
        self.taken.insert(key)
    }
}

fn unique(key: String, seen: &mut Seen) -> String {
    if seen.insert(key.clone()) {
        return key;
    }
    let mut n = seen.next.get(&key).copied().unwrap_or(1);
    loop {
        let next = format!("{key}-{n}");
        n += 1;
        if seen.insert(next.clone()) {
            seen.next.insert(key, n);
            return next;
        }
    }
}

/// The keys (object ids, or ids derived from content) of a view's threads and comments.
#[derive(Clone, Debug, PartialEq)]
struct Keys {
    thread: String,
    /// The thread's first comment, then its replies.
    comments: Vec<String>,
}

fn keys_of(c: &Comment, slide: &ObjectId, seen: &mut Seen) -> Keys {
    let own = |id: &str, seen: &mut Seen| (valid_id(id) && seen.insert(id.to_owned())).then(|| id.to_owned());
    let thread = own(&c.id, seen).unwrap_or_else(|| unique(format!("c{:016x}{:016x}", fnv(&[slide.as_str()]), content_key(c)), seen));
    let head = own(&c.head, seen).unwrap_or_else(|| unique(format!("{thread}:h"), seen));
    let mut comments = vec![head];
    for r in &c.replies {
        comments.push(own(&r.id, seen).unwrap_or_else(|| unique(format!("{thread}:r{:016x}", content_key(r)), seen)));
    }
    Keys { thread, comments }
}

/// Whether the threads of `held` and their comments have the ids `file` gives those of the same
/// words, slide by slide; one that `file` gives no id (a `.pptx` names none) may have any.
pub(crate) fn same_identities(file: &SlideFile, held: &SlideFile) -> bool {
    let same = |file: &Comment, held: &Comment| (!valid_id(&file.id) || file.id == held.id) && file.text == held.text && file.date == held.date;
    let slides = file.slides.iter().zip(&held.slides).map(|(file, held)| (&file.comments, &held.comments));
    slides.chain([(&file.orphans, &held.orphans)]).all(|(file, held)| {
        let held: HashMap<&str, &Comment> = held.iter().map(|c| (c.id.as_str(), c)).collect();
        file.iter().filter(|c| valid_id(&c.id)).all(|c| {
            held.get(c.id.as_str()).is_some_and(|held| {
                let replies = c.replies.len() == held.replies.len() && c.replies.iter().zip(&held.replies).all(|(file, held)| same(file, held));
                same(c, held) && (!valid_id(&c.head) || c.head == held.head) && replies
            })
        })
    })
}

/// Every thread of `p` with its slide's object and keys, in slide order; then those whose slide is
/// gone, with what they were on.
fn view_threads<'p>(p: &'p SlideFile, ids: &Ids) -> Vec<(ObjectId, &'p Comment, Keys)> {
    let mut seen = Seen::default();
    let mut out = Vec::new();
    for slide in &p.slides {
        let Some(object) = ids.slides.object(slide.id).cloned() else { continue };
        for c in &slide.comments {
            let keys = keys_of(c, &object, &mut seen);
            out.push((object.clone(), c, keys));
        }
    }
    for c in &p.orphans {
        let object = ObjectId::from_string(c.orphan.as_ref().map(|orphan| orphan.on.clone()).unwrap_or_default());
        let keys = keys_of(c, &object, &mut seen);
        out.push((object, c, keys));
    }
    out
}

/// A comment's own optional `props`: what the .pptx kept.
#[derive(Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CommentProps {
    #[serde(skip_serializing_if = "Option::is_none")]
    kept: Option<Box<CommentKept>>,
}

/// A comment's register fields as written: `author` the principal (the display name when there is
/// none), `name` the display name.
fn comment_fields(c: &Comment, reply: bool) -> KdmResult<Map<String, Value>> {
    let mut fields = Map::new();
    let author = if c.author_id.is_empty() { c.author.clone() } else { c.author_id.clone() };
    fields.insert("author".into(), Value::String(author));
    fields.insert("name".into(), if c.author.is_empty() { Value::Null } else { Value::String(c.author.clone()) });
    fields.insert("created".into(), if c.date.is_empty() { Value::Null } else { Value::String(c.date.clone()) });
    fields.insert("initials".into(), if c.initials.is_empty() { Value::Null } else { Value::String(c.initials.clone()) });
    let props = CommentProps { kept: c.kept.clone() };
    let props = if props.kept.is_none() { Value::Null } else { serde_json::to_value(props).map_err(kdm_err)? };
    fields.insert("props".into(), props);
    fields.insert("mentions".into(), if c.mentions.is_empty() { Value::Null } else { serde_json::to_value(&c.mentions).map_err(kdm_err)? });
    // A reply's own point on the slide (a thread's is its thread's anchor).
    let anchor = if reply && (c.x != 0.0 || c.y != 0.0) { json!({ "point": { "x": c.x, "y": c.y } }) } else { Value::Null };
    fields.insert("anchor".into(), anchor);
    Ok(fields)
}

/// A thread's anchor (KitCommon CM-C3): its shape's object (else its slide's) in `ids`, its slide's
/// object as `page`, and its point; for a thread whose place is gone, what it was on in `ids`, and
/// what is known of it (`label`, `quote`).
fn anchor_of(c: &Comment, slide: &ObjectId, ids: &Ids) -> Value {
    if let Some(orphan) = &c.orphan {
        let mut anchor = json!({ "ids": [orphan.on], "page": slide.as_str(), "point": { "x": c.x, "y": c.y } });
        for (key, words) in [("label", &orphan.label), ("quote", &orphan.quote)] {
            if !words.is_empty() {
                anchor[key] = json!(words);
            }
        }
        return anchor;
    }
    let shape = c.shape.and_then(|shape| ids.shape(slide, shape));
    let object = shape.unwrap_or(slide);
    let mut anchor = json!({ "ids": [object.as_str()], "page": slide.as_str(), "point": { "x": c.x, "y": c.y } });
    // A thread on text: the range of its shape's text.
    if let (Some(range), Some(_)) = (c.range, shape) {
        anchor["range"] = json!({ "start": range.start, "end": range.end });
    }
    anchor
}

/// The text range an anchor gives (`range: {start, end}`), when it is one.
fn range_of(anchor: &Value) -> Option<kition_slide_model::CharRange> {
    let range = anchor.get("range")?;
    let at = |key: &str| range.get(key).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
    let (start, end) = (at("start")?, at("end")?);
    (start < end).then_some(kition_slide_model::CharRange { start, end })
}

/// The object an anchor is on (the first of its `ids`) and its slide's object (`page`).
pub(crate) fn anchor_objects(anchor: &Value) -> (Option<ObjectId>, Option<ObjectId>) {
    let object = anchor.get("ids").and_then(Value::as_array).and_then(|ids| ids.first()).and_then(Value::as_str).map(ObjectId::from_string);
    let page = anchor.get("page").and_then(Value::as_str).map(ObjectId::from_string);
    (object, page)
}

/// Creates an object of `ty` under `key` when it can name one, else under a fresh id.
fn create(tx: &mut Tx<'_>, ty: &str, key: &str, fields: Map<String, Value>) -> KdmResult<ObjectId> {
    if valid_id(key)
        && let Ok(object) = tx.create_with_id(ty, &ObjectId::from_string(key), fields.clone())
    {
        return Ok(object);
    }
    tx.create(ty, fields)
}

fn non_null(fields: Map<String, Value>) -> Map<String, Value> {
    fields.into_iter().filter(|(_, v)| !v.is_null()).collect()
}

/// The object a key names now, if it still exists.
fn live(tx: &Tx<'_>, ids: &Ids, key: &str) -> Option<ObjectId> {
    ids.comments.get(key).filter(|object| tx.exists(object)).cloned()
}

/// Writes one comment (`before` what the view held of it, if its object exists); answers its
/// object and whether it wrote.
fn write_comment(tx: &mut Tx<'_>, ids: &mut Ids, key: &str, before: Option<&Comment>, after: &Comment, reply: bool) -> KdmResult<(ObjectId, bool)> {
    let fields = comment_fields(after, reply)?;
    let object = match live(tx, ids, key) {
        Some(object) => object,
        None => {
            let object = create(tx, COMMENT, key, non_null(fields))?;
            if !after.text.is_empty() {
                tx.text_insert(&object, "body", 0, &after.text)?;
            }
            ids.comments.insert(key.to_owned(), object.clone());
            return Ok((object, true));
        }
    };
    let mut wrote = false;
    let old = before.map(|b| comment_fields(b, reply)).transpose()?;
    for (field, value) in fields {
        if old.as_ref().and_then(|o| o.get(&field)) != Some(&value) {
            tx.set(&object, &field, value)?;
            wrote = true;
        }
    }
    if before.is_none_or(|b| b.text != after.text) {
        let len = tx.text_len(&object, "body")?;
        if len > 0 {
            tx.text_delete(&object, "body", 0, len)?;
        }
        if !after.text.is_empty() {
            tx.text_insert(&object, "body", 0, &after.text)?;
        }
        wrote = true;
    }
    Ok((object, wrote))
}

/// The threads a view held before a write, by key: taken before the write deletes slides (and
/// forgets their objects).
pub(crate) struct Before<'p>(BTreeMap<String, (ObjectId, &'p Comment, Keys)>);

pub(crate) fn before<'p>(before: Option<&'p SlideFile>, ids: &Ids) -> Before<'p> {
    Before(match before {
        Some(b) => view_threads(b, ids).into_iter().map(|(slide, c, keys)| (keys.thread.clone(), (slide, c, keys))).collect(),
        None => BTreeMap::new(),
    })
}

/// Writes the view's comment threads that differ from `before` (all of them without one) and
/// deletes those it no longer holds: a comment that is in another thread now stays. Every object it
/// writes is a `CommentThread` or `Comment`.
pub(crate) fn write(tx: &mut Tx<'_>, before: &Before<'_>, after: &SlideFile, ids: &mut Ids) -> KdmResult<bool> {
    let old = &before.0;
    let mut wrote = false;
    let threads = view_threads(after, ids);
    let kept: HashSet<String> = threads.iter().map(|(_, _, keys)| keys.thread.clone()).collect();
    let said: HashSet<String> = threads.iter().flat_map(|(_, _, keys)| keys.comments.iter().cloned()).collect();
    for (slide, c, keys) in threads {
        // What the view held of it: unchanged, it is not written.
        let previous = old.get(&keys.thread);
        if previous.is_some_and(|(s, b, k)| *s == slide && *b == c && *k == keys) {
            continue;
        }
        let previous = previous.filter(|_| live(tx, ids, &keys.thread).is_some());
        let anchor = anchor_of(c, &slide, ids);
        let thread = match live(tx, ids, &keys.thread) {
            Some(thread) => {
                if previous.is_none_or(|(s, b, _)| anchor_of(b, s, ids) != anchor) {
                    tx.set(&thread, "anchor", anchor)?;
                    wrote = true;
                }
                if previous.is_none_or(|(_, b, _)| b.resolved != c.resolved) {
                    tx.set(&thread, "resolved", Value::Bool(c.resolved))?;
                    wrote = true;
                }
                thread
            }
            None => {
                let mut fields = Map::new();
                fields.insert("anchor".into(), anchor);
                fields.insert("resolved".into(), Value::Bool(c.resolved));
                let thread = create(tx, THREAD, &keys.thread, fields)?;
                ids.comments.insert(keys.thread.clone(), thread.clone());
                wrote = true;
                thread
            }
        };
        // The thread's comments: its first, then its replies.
        let before_comments: HashMap<&str, (&Comment, bool)> = previous
            .map(|(_, b, k)| {
                k.comments.iter().map(String::as_str).zip(std::iter::once((*b, false)).chain(b.replies.iter().map(|r| (r, true)))).collect()
            })
            .unwrap_or_default();
        let mut order = Vec::with_capacity(keys.comments.len());
        for (key, (comment, reply)) in keys.comments.iter().zip(std::iter::once((c, false)).chain(c.replies.iter().map(|r| (r, true)))) {
            let earlier = before_comments.get(key.as_str()).filter(|(_, was_reply)| *was_reply == reply).map(|(b, _)| *b);
            let earlier = earlier.filter(|_| live(tx, ids, key).is_some());
            let unchanged = earlier.is_some_and(|b| if reply { b == comment } else { same_head(b, comment) });
            let object = match (unchanged, live(tx, ids, key)) {
                (true, Some(object)) => object,
                _ => {
                    let (object, w) = write_comment(tx, ids, key, earlier, comment, reply)?;
                    wrote |= w;
                    object
                }
            };
            order.push(object);
        }
        let listed: HashSet<&ObjectId> = order.iter().collect();
        if let Some((_, _, k)) = previous {
            for key in k.comments.iter().filter(|key| !said.contains(*key)) {
                if let Some(object) = live(tx, ids, key)
                    && !listed.contains(&object)
                {
                    tx.delete(&object)?;
                    ids.comments.remove(key);
                    wrote = true;
                }
            }
        }
        wrote |= sync_list(tx, &thread, "comments", &order)? > 0;
    }
    for (key, (_, _, keys)) in old {
        if kept.contains(key) {
            continue;
        }
        for comment in keys.comments.iter().filter(|comment| !said.contains(*comment)) {
            if let Some(object) = live(tx, ids, comment) {
                tx.delete(&object)?;
                wrote = true;
            }
            ids.comments.remove(comment);
        }
        // The thread object stays, listing nothing (it reads as no thread): a reply someone adds
        // to it meanwhile brings it back instead of being lost with it.
        if let Some(thread) = live(tx, ids, key) {
            wrote |= sync_list(tx, &thread, "comments", &[])? > 0;
        }
        ids.comments.remove(key);
    }
    Ok(wrote)
}

/// Whether two first comments of a thread hold the same comment (their thread's fields and
/// replies aside).
fn same_head(a: &Comment, b: &Comment) -> bool {
    a.author == b.author
        && a.author_id == b.author_id
        && a.initials == b.initials
        && a.text == b.text
        && a.date == b.date
        && a.kept == b.kept
        && a.mentions == b.mentions
}

/// A thread whose comment list holds an entry twice, or a deleted one, as the read listed it:
/// `order` its live comments, each once (the read repair lists them so).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Relist {
    thread: ObjectId,
    order: Vec<ObjectId>,
}

/// One thread as read from its object.
struct ReadThread {
    id: ObjectId,
    anchor: Value,
    resolved: bool,
    /// Its live comments in order, with their objects.
    comments: Vec<(ObjectId, Comment)>,
}

fn read_thread(kdm_state: &KdmState, id: ObjectId, relist: &mut Vec<Relist>) -> KdmResult<ReadThread> {
    let mut comments = Vec::new();
    let mut listed = HashSet::new();
    let items = kdm_state.list(&id, "comments")?;
    for item in &items {
        if kdm_state.exists(item) && kdm_state.object_type(item)? == COMMENT && listed.insert(item.clone()) {
            comments.push((item.clone(), read_comment(kdm_state, item)?));
        }
    }
    if items.len() != comments.len() {
        relist.push(Relist { thread: id.clone(), order: comments.iter().map(|(object, _)| object.clone()).collect() });
    }
    Ok(ReadThread { anchor: kdm_state.get(&id, "anchor")?, resolved: kdm_state.get(&id, "resolved")?.as_bool().unwrap_or(false), id, comments })
}

/// Reads the KDM state's comment threads into the slides holding them (`slides`: each slide's
/// object and its comments, empty), recording every thread and comment in `ids`. Answers the threads
/// whose slide is gone ([`SlideFile::orphans`]).
pub(crate) fn read(kdm_state: &KdmState, slides: &mut [(ObjectId, &mut Vec<Comment>)], ids: &mut Ids) -> KdmResult<Vec<Comment>> {
    let index: HashMap<ObjectId, usize> = slides.iter().enumerate().map(|(i, (object, _))| (object.clone(), i)).collect();
    let mut shapes: HashMap<ObjectId, (ObjectId, ShapeId)> = HashMap::new();
    for ((owner, shape), object) in ids.shape_entries() {
        if index.contains_key(owner) {
            shapes.insert(object.clone(), (owner.clone(), *shape));
        }
    }
    ids.relist.clear();
    let mut threads: Vec<ReadThread> = Vec::new();
    for id in kdm_state.objects_of_type(THREAD) {
        threads.push(read_thread(kdm_state, id, &mut ids.relist)?);
    }
    let mut found: Vec<(Option<usize>, Comment)> = Vec::new();
    for thread in threads {
        let (object, page) = anchor_objects(&thread.anchor);
        let on = |object: &ObjectId| {
            index
                .get(object)
                .copied()
                .map(|i| (i, None))
                .or_else(|| shapes.get(object).and_then(|(slide, shape)| index.get(slide).map(|i| (*i, Some(*shape)))))
        };
        let at = object.as_ref().and_then(on);
        let page_index = page.as_ref().and_then(|page| index.get(page).copied());
        let (slide, shape) = at.map_or((page_index, None), |(slide, shape)| (Some(slide), shape));
        // What the anchor names is not in the deck: its shape (the slide it was on still is), or its
        // whole slide.
        let gone = match (&at, &object) {
            (Some(_), _) => None,
            (None, Some(object)) => Some(object),
            (None, None) if page_index.is_some() => None,
            (None, None) => page.as_ref(),
        };
        let says = |key: &str| thread.anchor.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let orphan = (gone.is_some() || slide.is_none()).then(|| {
            Box::new(CommentOrphan { on: gone.map(|on| on.as_str().to_owned()).unwrap_or_default(), label: says("label"), quote: says("quote") })
        });
        let mut comments = thread.comments.into_iter();
        let Some((head, mut first)) = comments.next() else { continue };
        let replies: Vec<Comment> = comments
            .map(|(object, mut reply)| {
                reply.id = object.as_str().to_owned();
                ids.comments.insert(reply.id.clone(), object);
                reply
            })
            .collect();
        first.id = thread.id.as_str().to_owned();
        first.head = head.as_str().to_owned();
        first.shape = shape;
        first.range = shape.and_then(|_| range_of(&thread.anchor));
        first.orphan = orphan;
        let point = |key: &str| thread.anchor.get("point").and_then(|point| point.get(key)).and_then(Value::as_f64).unwrap_or(0.0);
        first.x = point("x");
        first.y = point("y");
        first.resolved = thread.resolved;
        first.replies = replies;
        ids.comments.insert(first.id.clone(), thread.id);
        ids.comments.insert(first.head.clone(), head);
        found.push((slide, first));
    }
    // Oldest first, as `kition_kdm::comment::threads` orders them.
    found.sort_by(|a, b| a.1.date.cmp(&b.1.date).then_with(|| a.1.id.cmp(&b.1.id)));
    let mut orphans = Vec::new();
    for (slide, c) in found {
        match slide.and_then(|slide| slides.get_mut(slide)) {
            Some((_, comments)) => comments.push(c),
            None => orphans.push(c),
        }
    }
    Ok(orphans)
}

/// The read repair: lists each thread's comments as the read listed them ([`Relist`]). Answers
/// whether it wrote.
pub(crate) fn repair(tx: &mut Tx<'_>, threads: &[Relist]) -> KdmResult<bool> {
    let mut wrote = false;
    for relist in threads {
        if !tx.exists(&relist.thread) {
            continue;
        }
        let order: Vec<ObjectId> = relist.order.iter().filter(|o| tx.exists(o)).cloned().collect();
        wrote |= sync_list(tx, &relist.thread, "comments", &order)? > 0;
    }
    Ok(wrote)
}

fn read_comment(kdm_state: &KdmState, object: &ObjectId) -> KdmResult<Comment> {
    let text = |field: &str| kdm_state.get(object, field).map(|v| v.as_str().map(str::to_owned));
    let author = text("author")?.unwrap_or_default();
    let name = text("name")?;
    let props: CommentProps = match kdm_state.get(object, "props")? {
        Value::Null => CommentProps::default(),
        v => serde_json::from_value(v).unwrap_or_default(),
    };
    let point = |key: &str| kdm_state.get(object, "anchor").ok().and_then(|anchor| anchor.get("point")?.get(key)?.as_f64());
    // As `comment_fields` writes them: the name alone when it is the principal too, no name when
    // nobody gave one.
    let (author, author_id) = match name {
        Some(name) if name == author => (name, String::new()),
        name => (name.unwrap_or_default(), author),
    };
    let body = kdm_state.text(object, "body")?;
    // Mentions only where the body still says them (a concurrent edit of the body may have moved
    // its text).
    let mentions: Vec<kition_slide_model::CommentMention> = match kdm_state.get(object, "mentions")? {
        Value::Null => Vec::new(),
        v => serde_json::from_value(v).unwrap_or_default(),
    };
    let mentions = kition_slide_model::fitting_mentions(&body, &mentions);
    let comment = Comment {
        author,
        author_id,
        initials: text("initials")?.unwrap_or_default(),
        text: body,
        mentions,
        date: text("created")?.unwrap_or_default(),
        x: point("x").unwrap_or(0.0),
        y: point("y").unwrap_or(0.0),
        kept: props.kept,
        ..Comment::default()
    };
    Ok(comment)
}
