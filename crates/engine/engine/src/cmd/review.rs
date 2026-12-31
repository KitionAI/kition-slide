//! Review tab: comments, spelling, accessibility; Slide Show requests.

use std::sync::Arc;

use kdm_model::kition_kit::comments::{COMMENT, Caller, MAX_BODY, Role, THREAD, is_own};
use kdm_model::kition_kit::kdm::OriginKind;
use kition_slide_model::{CharRange, Comment, CommentKept, CommentMention, CommentOrphan, ShapeId, Slide, SlideFile, comment_quote, comment_text};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session, UiRequest};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "comment.add",
            "New Comment",
            ["Review", "Comments"],
            Some("Cmd+Alt+M"),
            "{anchor: {ids?: [shape id], page?: slide id, point?: {x, y}, range?: {start, end} (characters of the shape's text)}, body, name?, author?: principal, created?, mentions?: [{person, name, start, length}]} → {id} (without `anchor` a person's goes on the selected text or shape, else on the current slide)",
            has_slide,
            add
        ),
        cmd!("comment.reply", "Reply", ["Comments"], None, "{id: thread, body, name?, author?, created?, mentions?} → {id}", has_doc, reply),
        cmd!(
            "comment.edit",
            "Edit Comment",
            [],
            None,
            "{id: comment, body, author?, mentions?} (`mentions` replaces the comment's: give them again to keep them; without it the comment mentions no one)",
            has_doc,
            edit_comment
        ),
        cmd!("comment.delete", "Delete Comment", ["Review", "Comments"], None, "{id: comment or thread, author?} | {all: true}", has_doc, delete),
        cmd!("comment.resolve", "Resolve Thread", ["Comments"], None, "{id: thread, resolved?: bool}", has_doc, resolve),
        cmd!("comment.move", "Move Comment", [], None, "{id: thread, anchor: {ids?, page?, point?, range?}, author?}", has_doc, move_thread),
        cmd!(
            query "comment.list",
            "Comments",
            [],
            None,
            "{resolved?: bool, author?: principal} → {threads: [{id, anchor: {ids?, page, point, label, frame?, range?, quote?}, resolved, orphaned?, comments: [{id, author, name, body, created, mentions?}]}]}",
            has_doc,
            list
        ),
        cmd!(noundo "comment.goto", "Go to Comment", [], None, "{id: thread} → {id, page?: slide id}", has_doc, goto),
        cmd!(noundo "comment.next", "Next Comment", ["Review", "Comments"], None, "{id?: thread} → {id, page} | null", has_slide, |s, p| step(s, p, true)),
        cmd!(noundo "comment.previous", "Previous Comment", ["Review", "Comments"], None, "{id?: thread} → {id, page} | null", has_slide, |s, p| step(
            s, p, false
        )),
        cmd!(noundo "view.comments", "Comments", [], None, "{value?: bool} → {shown}", has_doc, view_comments),
        cmd!(query "accessibility.check", "Check Accessibility", ["Review", "Accessibility"], None, "{} → [{slide, shape, issue}]", has_doc, accessibility),
        cmd!(query "spelling.check", "Spelling", ["Review", "Proofing"], Some("F7"), "{} → [{slide, shape, word}] (words not in the built-in list)", has_doc, spelling),
        cmd!(noundo "show.fromStart", "Play from Start", ["Slide Show", "Start Slide Show"], Some("Cmd+Shift+Enter"), "{}", has_slide, |s, _| start(s, 0)),
        cmd!(noundo "show.fromCurrent", "Play from Current Slide", ["Slide Show", "Start Slide Show"], Some("Cmd+Enter"), "{}", has_slide, |s, _| {
            let i = s.doc()?.selection.slide;
            start(s, i)
        }),
        cmd!(
            "show.setup",
            "Set Up Slide Show…",
            ["Slide Show", "Set Up"],
            None,
            "{kind?: speaker|browsed|kiosk, loop?: bool, withoutNarration?: bool, withoutAnimation?: bool, useTimings?: bool, showMediaControls?: bool, range?: {first, last} (slide numbers from 1) | null (every slide), customShow?: a custom show's name | null} → the show settings as stored",
            has_doc,
            setup
        ),
        cmd!(
            "show.customShow",
            "Custom Slide Show",
            ["Slide Show", "Start Slide Show"],
            None,
            "{name, slides: [slide id]} | {name, delete: true}",
            has_doc,
            custom_show
        ),
    ]
}

/// A fresh comment id: a KDM object id (UUID v7), unique without coordination.
pub fn new_comment_id() -> String {
    kdm_model::kition_kit::kdm::ObjectId::new().as_str().to_owned()
}

/// Now, as ISO 8601 UTC, by the SDK's clock (platform E24).
pub fn now() -> String {
    let millis = kdm_model::kition_kit::clock::now();
    let secs = millis.div_euclid(1000);
    let (y, m, d) = super::design::civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", t / 3600, t / 60 % 60, t % 60, millis.rem_euclid(1000))
}

/// Whether a person who may only comment can run `spec` with `params`: the comment commands, undo
/// and redo (their own steps), and whatever leaves the slide as it is (queries, views, the
/// selection, file outputs, and `file.properties` without `set`, which only reads).
pub(crate) fn comment_only_allows(spec: &CommandSpec, params: &Value) -> bool {
    const OUTPUTS: &[&str] = &["file.saveBytes", "file.render", "file.export", "file.saveCopy", "file.print", "file.recovery.list", "file.inspect"];
    if spec.id.starts_with("comment.") || matches!(spec.id, "edit.undo" | "edit.redo") {
        return true;
    }
    if spec.id == "file.properties" {
        return params.get("set").is_none_or(Value::is_null);
    }
    if spec.id.starts_with("file.") {
        return OUTPUTS.contains(&spec.id);
    }
    !spec.undoable
}

/// Who runs a comment command (KitCommon CM-C5, CM-C12): the author of what it writes, and whose
/// comments are its own to change.
///
/// An agent and a host's step are who their origin says (`kition_kit::comments::Caller::serving`): an
/// agent is an author of its own, not the person it works for. A person writes as themselves
/// (decision D5): the session's identity ([`Session::set_identity`]), and a person who may only
/// comment as their principal, whatever `author` and `name` the call gives. In a session that was
/// told no one, the call of the page's own person may name them (another person writes as their origin
/// says); without a word of anyone the caller has no principal and no name.
fn caller(s: &Session, p: &Value) -> Caller {
    let role = match (s.comment_view, &s.comment_only) {
        (true, _) => Role::View,
        (false, Some(_)) => Role::Comment,
        (false, None) => Role::Edit,
    };
    let said = |name: &str| Some(name.to_owned()).filter(|name| !name.trim().is_empty());
    let served = s.comment_name.clone().or_else(|| s.identity.as_ref().and_then(|(_, name)| said(name)));
    if let Some(origin) = s.origin.as_ref() {
        // The name the session knows is that of the person it serves.
        let named = served.as_deref().filter(|_| origin.kind != OriginKind::Person);
        let caller = Caller::serving(origin, role, named);
        // An agent, a host's step, or a person who is not the page's own.
        if !caller.person && (origin.kind != OriginKind::Person || (s.identity.is_none() && s.comment_only.is_none())) {
            return caller;
        }
    }
    let given = |key: &str| str_param(p, key).and_then(said);
    let (principal, name) = match (&s.comment_only, &s.identity) {
        (Some(me), identity) if !me.is_empty() => (me.clone(), identity.as_ref().filter(|(id, _)| id == me).and_then(|(_, name)| said(name))),
        (_, Some((me, name))) => (me.clone(), said(name)),
        _ => {
            let origin = s.origin.as_ref().map(|origin| origin.principal.clone());
            (given("author").or(origin).unwrap_or_default(), given("name"))
        }
    };
    Caller { principal, person: true, now: now(), name: name.or_else(|| s.comment_name.clone()), role }
}

/// The principal of `caller`: the local person's when nobody named one, so every comment has an
/// author and one who may only comment finds their own.
fn principal_of(caller: &Caller) -> String {
    if caller.principal.is_empty() { crate::kdm_bridge::local_person().principal } else { caller.principal.clone() }
}

/// What `caller` writes a comment as: `(display name, principal)`, the principal empty when it is
/// the display name. The local person nobody named has no display name.
fn written_as(caller: &Caller) -> (String, String) {
    let name = caller.name.clone().unwrap_or_else(|| caller.principal.clone());
    let principal = Some(principal_of(caller)).filter(|principal| *principal != name).unwrap_or_default();
    (name, principal)
}

/// Whether `c` (a thread's first comment or a reply) is `caller`'s own
/// (`kition_kit::comments::is_own`, the one rule of every kit): by its principal, or, for a comment
/// that has none (read from a file), a person's by its name. To an editor nobody named, every
/// comment is.
fn owns(caller: &Caller, c: &Comment) -> bool {
    let author = if c.author_id.is_empty() { &c.author } else { &c.author_id };
    let nobody = caller.role == Role::Edit && caller.principal.is_empty() && caller.name.is_none();
    nobody || is_own(author, Some(&c.author), &principal_of(caller), caller.name.as_deref())
}

/// Refuses comment `c` to a caller who is not its author: `does` is what they tried.
fn own(caller: &Caller, c: &Comment, id: &str, does: &str, cmd: &str) -> Result<()> {
    if owns(caller, c) {
        return Ok(());
    }
    Err(bad(cmd, format!("{} is {:?}'s: only its author {does} it; comment.reply answers it", comment_id(id), c.author)))
}

/// Refuses `thread` to a person who may only comment (and to their agent), unless every comment in
/// it is theirs.
fn own_thread(caller: &Caller, thread: &Comment, does: &str, cmd: &str) -> Result<()> {
    if caller.role == Role::Edit {
        return Ok(());
    }
    own(caller, thread, &thread.head, does, cmd)?;
    thread.replies.iter().try_for_each(|reply| own(caller, reply, &reply.id, does, cmd))
}

/// The parameters only a person gives, each with what is so without it.
const PERSONS: [(&str, &str); 4] = [
    ("name", "a comment carries its writer's own name"),
    ("author", "the caller is who writes, changes, moves or deletes"),
    ("created", "a comment is dated when it is written"),
    ("all", "one call deletes the comment or thread its `id` names"),
];

/// Refuses a parameter `cmd` does not take, naming the ones it does. A caller who is not a person
/// gives none of [`PERSONS`], whatever the value.
fn only(cmd: &str, p: &Value, takes: &[&str], caller: &Caller) -> Result<()> {
    let persons = |key: &str| PERSONS.iter().find(|(name, _)| *name == key).map(|(_, so)| *so);
    let Some(fields) = p.as_object() else { return Ok(()) };
    if let Some(key) = fields.keys().find(|key| !takes.contains(&key.as_str())) {
        let said = |take: &&str| match (*take, cmd) {
            ("id", "comment.edit") => "`id` (the comment's, `comment:…`)".to_owned(),
            ("id", "comment.delete") => "`id` (a comment's, `comment:…`, or a whole thread's, `thread:…`)".to_owned(),
            ("id", _) => "`id` (the thread's, `thread:…`)".to_owned(),
            (take, _) => format!("`{take}`"),
        };
        let named: Vec<String> = takes.iter().filter(|take| caller.person || persons(take).is_none()).map(said).collect();
        return Err(bad(cmd, format!("it takes no `{key}`; it takes {}", named.join(", "))));
    }
    if !caller.person
        && let Some((key, so)) = fields.keys().find_map(|key| persons(key).map(|so| (key, so)))
    {
        return Err(bad(cmd, format!("`{key}` is not yours to give, whatever its value: leave it out, {so}")));
    }
    Ok(())
}

/// When a comment was written: `created` (ISO 8601 UTC, what a person's import gives), else now.
fn created(p: &Value, cmd: &str) -> Result<String> {
    match str_param(p, "created").filter(|created| !created.is_empty()) {
        Some(created) if !kdm_model::kition_kit::comments::is_time(created) => {
            Err(bad(cmd, format!("`created` is {created:?}: ISO 8601 UTC, `2026-12-10T09:30:00Z`")))
        }
        Some(created) => Ok(created.to_owned()),
        None => Ok(now()),
    }
}

/// A comment's text: not blank, at most `kition_kit::comments::MAX_BODY` characters.
fn body(p: &Value, cmd: &str) -> Result<String> {
    let body = text_param(p, "body", cmd)?;
    if body.trim().is_empty() {
        return Err(bad(cmd, "`body` is empty: write the comment's text"));
    }
    if body.chars().count() > MAX_BODY {
        return Err(bad(cmd, format!("`body` is longer than {MAX_BODY} characters")));
    }
    Ok(body.to_owned())
}

fn initials_of(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).collect()
}

/// The people `body` mentions as a command gives them (`mentions: [{person, name, start,
/// length}]`, `start` and `length` in UTF-16 units of `body`), refused unless each is the text
/// "@" + its name there; `None` when the command gives none.
fn mentions_param(p: &Value, body: &str, cmd: &str) -> Result<Option<Vec<CommentMention>>> {
    let list = match p.get("mentions") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(list)) => list,
        Some(other) => return Err(bad(cmd, format!("`mentions` is {other}: a list of {{person, name, start, length}}"))),
    };
    let mut mentions = Vec::with_capacity(list.len());
    for (i, m) in list.iter().enumerate() {
        let text = |key: &str| m.get(key).and_then(Value::as_str).map(str::to_owned);
        let number = |key: &str| m.get(key).and_then(Value::as_u64);
        match (text("person"), text("name"), number("start"), number("length")) {
            (Some(person), Some(name), Some(start), Some(length)) => mentions.push(CommentMention { person, name, start, length }),
            _ => return Err(bad(cmd, format!("`mentions[{i}]` is {m}: {{person, name, start, length}} (strings, then whole numbers)"))),
        }
    }
    if let Some(why) = kition_slide_model::mention_error(body, &mentions) {
        return Err(bad(cmd, format!("`mentions`: {why}")));
    }
    Ok(Some(mentions))
}

/// A required string parameter of `cmd`.
fn text_param<'a>(p: &'a Value, key: &str, cmd: &str) -> Result<&'a str> {
    match p.get(key) {
        Some(Value::String(text)) => Ok(text),
        None | Some(Value::Null) => Err(bad(cmd, format!("missing `{key}`"))),
        Some(other) => Err(bad(cmd, format!("`{key}` is {other}: a string"))),
    }
}

/// Where a thread is kept: in its slide's list, or (`slide` none) with those whose slide is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
struct At {
    slide: Option<usize>,
    index: usize,
}

/// Every thread of `doc` with where it is kept, in deck order; those whose slide is gone last.
fn threads(doc: &SlideFile) -> impl Iterator<Item = (At, &Comment)> {
    let on = doc.slides.iter().enumerate().flat_map(|(slide, sl)| sl.comments.iter().enumerate().map(move |(index, c)| (Some(slide), index, c)));
    let off = doc.orphans.iter().enumerate().map(|(index, c)| (None, index, c));
    on.chain(off).map(|(slide, index, c)| (At { slide, index }, c))
}

fn thread_mut<'d>(doc: &'d mut SlideFile, at: At, cmd: &str) -> Result<&'d mut Comment> {
    let list = match at.slide {
        Some(slide) => &mut Arc::make_mut(doc.slides.get_mut(slide).ok_or_else(|| bad(cmd, "no slide"))?).comments,
        None => &mut doc.orphans,
    };
    list.get_mut(at.index).ok_or_else(|| bad(cmd, "no such comment"))
}

/// Takes the thread at `at` out of `doc`.
fn take_thread(doc: &mut SlideFile, at: At, cmd: &str) -> Result<Comment> {
    let list = match at.slide {
        Some(slide) => &mut Arc::make_mut(doc.slides.get_mut(slide).ok_or_else(|| bad(cmd, "no slide"))?).comments,
        None => &mut doc.orphans,
    };
    if at.index >= list.len() {
        return Err(bad(cmd, "no such comment"));
    }
    Ok(list.remove(at.index))
}

/// The id a command names, `id`, without its `prefix` ([`THREAD`] or [`COMMENT`]).
fn named_id<'a>(p: &'a Value, prefix: &str, cmd: &str) -> Result<&'a str> {
    let what = if prefix == THREAD { "thread" } else { "comment" };
    let id = match p.get("id") {
        Some(Value::String(id)) => id,
        None | Some(Value::Null) => return Err(bad(cmd, format!("`id` is the {what}'s id, `{prefix}…` as comment.list gives it"))),
        Some(other) => return Err(bad(cmd, format!("`id` is {other}: a {what}'s id, `{prefix}…` as comment.list gives it"))),
    };
    id.strip_prefix(prefix)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| bad(cmd, format!("`id` is {id:?}: a {what}'s id starts with `{prefix}`, as comment.list gives it")))
}

/// Where the thread `id` names is: `thread:<its KDM object id>`, as comment.list lists it.
fn find_thread(s: &Session, p: &Value, cmd: &str) -> Result<At> {
    let id = named_id(p, THREAD, cmd)?;
    let found = threads(&s.doc()?.doc).find(|(_, c)| c.id == id).map(|(at, _)| at);
    found.ok_or_else(|| bad(cmd, format!("no comment thread has the `id` {THREAD}{id}: comment.list gives the ids")))
}

/// Where the comment `id` names is (`comment:<its KDM object id>`): its thread, and which of its
/// replies it is (none: its first comment).
fn find_comment(s: &Session, p: &Value, cmd: &str) -> Result<(At, Option<usize>)> {
    let id = named_id(p, COMMENT, cmd)?;
    let of = |c: &Comment| if c.head == id { Some(None) } else { c.replies.iter().position(|reply| reply.id == id).map(Some) };
    let found = threads(&s.doc()?.doc).find_map(|(at, c)| Some((at, of(c)?)));
    found.ok_or_else(|| bad(cmd, format!("no comment has the `id` {COMMENT}{id}: comment.list gives the ids")))
}

/// The threads (by id, without the prefix) a comment command with the parameters `p` names: the one
/// its `id` is of (a thread, or a comment in it), or every one with `all`. Whether the command would
/// run, and for whom, is not asked.
pub fn threads_named(doc: &SlideFile, p: &Value) -> Vec<String> {
    let every = || threads(doc).map(|(_, c)| c);
    match p.get("id").and_then(Value::as_str) {
        Some(id) => every()
            .filter(|c| thread_id(c) == id || comment_id(&c.head) == id || c.replies.iter().any(|r| comment_id(&r.id) == id))
            .map(|c| c.id.clone())
            .collect(),
        None if bool_or(p, "all", false) => every().map(|c| c.id.clone()).collect(),
        None => Vec::new(),
    }
}

/// A thread's id as the commands take and answer it: `thread:<its KDM object id>`. Every comment
/// has its id once a command is done (`SlideFile::fill_comment_ids`, on open and before each
/// write to the KDM state).
pub fn thread_id(c: &Comment) -> String {
    format!("{THREAD}{}", c.id)
}

/// A comment's id as the commands take and answer it: `comment:<its KDM object id>` (a thread's
/// first comment is its `head`).
fn comment_id(id: &str) -> String {
    format!("{COMMENT}{id}")
}

/// A person who may only comment cannot change a thread the shared KDM state does not hold yet (one
/// an older build kept on its slide, until an editor's edit brings it over).
fn check_shared(s: &Session, at: At, cmd: &str) -> Result<()> {
    if s.comment_only.is_none() {
        return Ok(());
    }
    let st = s.doc()?;
    let Some(kdm) = st.kdm() else { return Ok(()) };
    let id = threads(&st.doc).find(|(found, _)| *found == at).map(|(_, c)| c.id.clone()).unwrap_or_default();
    if kdm.kdm_state().exists(&kdm_model::kition_kit::kdm::ObjectId::from_string(id)) {
        Ok(())
    } else {
        Err(bad(cmd, "this comment thread is read-only until an editor opens the slide"))
    }
}

/// What an `anchor` names (KitCommon CM-C3): the slide (`page`, its id `slide:<n>`, or the slide the
/// shapes' tool ids name), the shapes on it (`ids`: numbers, number strings, or tool ids
/// `shape:<identity>`), the point on the slide (`point`, in points), and the characters of
/// the first shape's text (`range`, `{start, end}`, one character between paragraphs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnchorPlace {
    pub slide: Option<usize>,
    pub shapes: Vec<ShapeId>,
    pub point: Option<(f64, f64)>,
    pub range: Option<CharRange>,
}

/// Reads `anchor` for `cmd`; a malformed one, or a slide the deck lacks, is refused. Its other
/// fields (`label`, `quote`, `field`) are not kept.
pub fn read_anchor(s: &Session, cmd: &str, anchor: &Value) -> Result<AnchorPlace> {
    let Some(map) = anchor.as_object() else {
        return Err(bad(cmd, format!("`anchor` is {anchor}: an object `{{ids?, page?, point?}}`")));
    };
    let page = match map.get("page").filter(|v| !v.is_null()) {
        None => None,
        Some(page) => {
            let index = page.as_str().and_then(|_| slide_id_of(page)).map(|id| s.doc().map(|st| st.doc.slide_index(id))).transpose()?.flatten();
            Some(index.ok_or_else(|| {
                bad(cmd, format!("`anchor.page` is {page}: it names no slide of this deck; a slide is named by its id, \"slide:<n>\", as slide_inspect lists it"))
            })?)
        }
    };
    let slide_name =
        |index: usize| s.doc().ok().and_then(|st| st.doc.slides.get(index).map(|slide| super::inspect::slide_tool_id(slide.id))).unwrap_or_default();
    let items = match map.get("ids").filter(|v| !v.is_null()) {
        None => Vec::new(),
        Some(Value::Array(items)) => items.clone(),
        Some(other) => return Err(bad(cmd, format!("`anchor.ids` is {other}: a list of shape ids"))),
    };
    // What `comment.anchor` answers names the slide and the point among the ids: a slide's id or
    // object, and `pt:<x>,<y>`; a shape may be named by its object.
    let named = named_in_ids(s, &items);
    if let (Some(a), Some(b)) = (named.slides.first(), named.slides.iter().find(|b| **b != named.slides[0])) {
        return Err(bad(cmd, format!("`anchor.ids` names slides {} and {}: an anchor is on one slide", slide_name(*a), slide_name(*b))));
    }
    let mut ids = json!({ "ids": named.rest });
    // Tool ids (`shape:<slideId>/<n>`) become numbers and name their slide.
    let implied = s.take_tool_ids(&mut ids).map_err(|error| bad(cmd, format!("`anchor.ids`: {error}")))?;
    let implied = match (implied, named.slides.first().copied()) {
        (Some(a), Some(b)) if a != b => {
            return Err(bad(cmd, format!("`anchor.ids` names slides {} and {}: an anchor is on one slide", slide_name(a), slide_name(b))));
        }
        (a, b) => a.or(b),
    };
    let mut shapes = Vec::new();
    for item in ids["ids"].as_array().into_iter().flatten() {
        let id = item
            .as_u64()
            .or_else(|| item.as_str().and_then(|text| text.trim().parse::<u64>().ok()))
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| {
                bad(cmd, format!("`anchor.ids` holds {item}: a shape's id, `shape:<identity>` as slide_inspect lists it, or its number on the slide"))
            })?;
        shapes.push(ShapeId(id));
    }
    let slide = match (page, implied) {
        (Some(page), Some(implied)) if page != implied => {
            return Err(bad(cmd, format!("`anchor.ids` names shapes of {}, and `anchor.page` is {}", slide_name(implied), slide_name(page))));
        }
        (page, implied) => page.or(implied),
    };
    let point = match map.get("point").filter(|v| !v.is_null()) {
        None => named.point,
        Some(point) => {
            let coordinate = |key: &str| point.get(key).and_then(Value::as_f64).filter(|v| v.is_finite());
            match (coordinate("x"), coordinate("y")) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => return Err(bad(cmd, format!("`anchor.point` is {point}: `{{x, y}}` in points on the slide"))),
            }
        }
    };
    let range = match map.get("range").filter(|v| !v.is_null()) {
        None => None,
        Some(range) => {
            let at = |key: &str| range.get(key).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
            match (at("start"), at("end")) {
                (Some(start), Some(end)) if start < end => Some(CharRange { start, end }),
                _ => return Err(bad(cmd, format!("`anchor.range` is {range}: `{{start, end}}`, characters of the shape's text, start before end"))),
            }
        }
    };
    Ok(AnchorPlace { slide, shapes, point, range })
}

/// What an anchor's `ids` name beside shapes: its slide (by its id `slide:<n>` or its object) and
/// a point (`pt:<x>,<y>`), as `comment.anchor` answers them; `rest` holds the other ids, a shape
/// named by its object as its number.
struct NamedInIds {
    slides: Vec<usize>,
    point: Option<(f64, f64)>,
    rest: Vec<Value>,
}

fn named_in_ids(s: &Session, items: &[Value]) -> NamedInIds {
    let mut named = NamedInIds { slides: Vec::new(), point: None, rest: Vec::new() };
    let Ok(st) = s.doc() else {
        named.rest = items.to_vec();
        return named;
    };
    let ids = st.kdm().map(|kdm| kdm.model().ids());
    for item in items {
        let Some(text) = item.as_str() else {
            named.rest.push(item.clone());
            continue;
        };
        if let Some(point) = super::anchor::parse_point(text) {
            named.point = Some(point);
            continue;
        }
        if text.starts_with("slide:")
            && let Some(index) = slide_id_of(item).and_then(|id| st.doc.slide_index(id))
        {
            named.slides.push(index);
            continue;
        }
        let object = kdm_model::kition_kit::kdm::ObjectId::from_string(text.to_owned());
        let found = ids.and_then(|ids| {
            st.doc.slides.iter().enumerate().find_map(|(index, slide)| {
                let owner = ids.slides.object(slide.id)?;
                if *owner == object {
                    return Some((index, None));
                }
                ids.shape_named(owner, &object).map(|shape| (index, Some(shape)))
            })
        });
        match found {
            Some((index, None)) => named.slides.push(index),
            Some((index, Some(shape))) => {
                named.slides.push(index);
                named.rest.push(json!(shape.0));
            }
            None => named.rest.push(item.clone()),
        }
    }
    named
}

/// Refuses a text range not in `shape`'s text (counted as [`comment_text`] counts it).
fn range_on(slide: &kition_slide_model::Slide, shape: Option<ShapeId>, range: Option<CharRange>, cmd: &str) -> Result<Option<CharRange>> {
    let Some(range) = range else { return Ok(None) };
    let Some(sh) = shape.and_then(|id| kition_slide_model::find_shape(&slide.shapes, id)) else {
        return Err(bad(cmd, "`anchor.range` is in a shape's text: name the shape in `anchor.ids`"));
    };
    let len = sh.text.as_ref().map(|t| comment_text(t).chars().count()).unwrap_or(0);
    if range.end > len {
        return Err(bad(cmd, format!("`anchor.range` ends at {}: the shape's text has {len} characters", range.end)));
    }
    Ok(Some(range))
}

/// The person's selected text on `shape` of slide `index`, as a range of its text.
fn selected_text(doc: &kition_slide_model::SlideFile, sel: &crate::Selection, index: usize, shape: Option<ShapeId>) -> Option<CharRange> {
    let t = sel.text.as_ref().filter(|t| t.is_range() && !t.notes && t.cell.is_none() && sel.slide == index && Some(t.shape) == shape)?;
    let body = doc.slides.get(index).and_then(|sl| kition_slide_model::find_shape(&sl.shapes, t.shape)).and_then(|sh| sh.text.as_ref())?;
    let ((a, b), (c, d)) = t.ordered();
    let (start, end) = (super::anchor::offset(body, (a, b)), super::anchor::offset(body, (c, d)));
    (start < end).then_some(CharRange { start, end })
}

/// The members of an anchor, as a refusal names them.
const ANCHOR: &str = "`{ids?: [shape id], page?: slide id, point?: {x, y}, range?: {start, end}}`";

/// The anchor a call gives; `None` without one, or with one that has no member.
fn anchor_param(s: &Session, p: &Value, cmd: &str) -> Result<Option<AnchorPlace>> {
    let empty = |anchor: &Value| anchor.is_null() || anchor.as_object().is_some_and(|members| members.values().all(Value::is_null));
    let place = p.get("anchor").filter(|anchor| !empty(anchor)).map(|anchor| read_anchor(s, cmd, anchor)).transpose()?;
    if place == Some(AnchorPlace::default()) {
        return Err(bad(cmd, format!("`anchor` names no place: {ANCHOR}")));
    }
    Ok(place)
}

/// Refuses an anchor whose shapes are not all on `slide`: dropping the anchor silently would put the
/// comment somewhere the caller did not say.
fn on_slide(slide: &Slide, shapes: &[ShapeId], cmd: &str) -> Result<()> {
    match shapes.iter().find(|id| kition_slide_model::find_shape(&slide.shapes, **id).is_none()) {
        Some(id) => Err(bad(cmd, format!("`anchor.ids`: {} has no shape {}", super::inspect::slide_tool_id(slide.id), id.0))),
        None => Ok(()),
    }
}

/// Where a shape's comment marker goes: its box's top-right corner on the slide (an inherited
/// placeholder box resolved from its layout).
fn marker_corner(doc: &kition_slide_model::SlideFile, slide: &kition_slide_model::Slide, id: ShapeId) -> Option<(f64, f64)> {
    let sh = kition_slide_model::find_shape(&slide.shapes, id)?;
    let x = sh.xfrm.unwrap_or_else(|| {
        kition_slide_model::resolve::Ctx::for_slide(doc, slide).map(|c| kition_slide_model::resolve::xfrm(&c, sh)).unwrap_or_default()
    });
    Some((x.x + x.width, x.y))
}

/// The (paragraph, character) of character `at` of a body's text (one between paragraphs).
pub fn position(body: &kition_slide_model::TextBody, at: usize) -> (usize, usize) {
    let mut left = at;
    for (i, p) in body.paragraphs.iter().enumerate() {
        let len = kition_slide_model::ParagraphExt::char_len(p);
        if left <= len || i + 1 == body.paragraphs.len() {
            return (i, left.min(len));
        }
        left -= len + 1;
    }
    (0, 0)
}

/// Where `range` of `before` is in `after`, the text an edit made of it: an edit before the range
/// moves it, typing inside it widens it, deleting in it narrows it (text typed at either end is
/// outside it). `None` once none of its text is left.
pub fn follow_text(before: &str, after: &str, range: CharRange) -> Option<CharRange> {
    let (a, b): (Vec<char>, Vec<char>) = (before.chars().collect(), after.chars().collect());
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(x, y)| x == y).count();
    // The edit replaced a[prefix..a.len() - suffix] with b[prefix..b.len() - suffix].
    let (old_end, new_end) = (a.len() - suffix, b.len() - suffix);
    let start = if range.start < prefix {
        range.start
    } else if range.start >= old_end {
        range.start + new_end - old_end
    } else {
        new_end
    };
    let end = if range.end <= prefix {
        range.end
    } else if range.end >= old_end {
        range.end + new_end - old_end
    } else {
        prefix
    };
    let end = end.min(b.len());
    (start < end).then_some(CharRange { start, end })
}

/// The name of the slide at `index`, as an anchor's `label` gives it.
fn slide_label(index: usize) -> String {
    format!("Slide {}", index + 1)
}

/// What an edit does to the comment threads of the slides it changed (run by every edit, after
/// it): a thread on a shape the edit deleted stays on its slide, at the point its marker was (the
/// shape's corner), and one on a slide it deleted stays with the deck, both saying what they were on
/// ([`Comment::orphan`], KitCommon CM-C4); a thread on text follows the text as it is edited, and is
/// on its shape once all its text is gone.
pub(crate) fn follow_edit(before: &SlideFile, after: &mut SlideFile) {
    keep_threads(before, after);
    for i in 0..after.slides.len() {
        let slide = &after.slides[i];
        if slide.comments.iter().all(|c| c.shape.is_none()) {
            continue;
        }
        let old = before.slides.iter().find(|s| s.id == slide.id);
        if old.is_some_and(|old| Arc::ptr_eq(old, slide)) {
            continue;
        }
        let mut gone: Vec<(usize, Option<(f64, f64)>, CommentOrphan)> = Vec::new();
        let mut moved: Vec<(usize, Option<CharRange>)> = Vec::new();
        for (ti, c) in slide.comments.iter().enumerate() {
            let Some(id) = c.shape else { continue };
            let was = old.and_then(|old| kition_slide_model::find_shape(&old.shapes, id));
            match kition_slide_model::find_shape(&slide.shapes, id) {
                None => {
                    let on = was.map_or_else(|| format!("shape:{}/{}", slide.id.0, id.0), super::inspect::shape_tool_id);
                    let quote = was.zip(c.range).map(|(shape, range)| comment_quote(shape, range)).unwrap_or_default();
                    gone.push((ti, old.and_then(|old| marker_corner(before, old, id)), CommentOrphan { on, label: String::new(), quote }));
                }
                Some(sh) => {
                    // A shape that is new here (its slide was pasted) has its text as the thread names it.
                    let (Some(range), Some(was)) = (c.range, was) else { continue };
                    let was = was.text.as_ref();
                    let now = sh.text.as_ref();
                    if was == now {
                        continue;
                    }
                    let (was, now) = (was.map(comment_text).unwrap_or_default(), now.map(comment_text).unwrap_or_default());
                    let followed = follow_text(&was, &now, range);
                    if followed != Some(range) {
                        moved.push((ti, followed));
                    }
                }
            }
        }
        if gone.is_empty() && moved.is_empty() {
            continue;
        }
        let slide = Arc::make_mut(&mut after.slides[i]);
        for (ti, corner, orphan) in gone {
            if let Some(c) = slide.comments.get_mut(ti) {
                c.shape = None;
                c.range = None;
                c.orphan = Some(Box::new(orphan));
                if let Some((x, y)) = corner {
                    (c.x, c.y) = (x, y);
                }
            }
        }
        for (ti, range) in moved {
            if let Some(c) = slide.comments.get_mut(ti) {
                c.range = range;
            }
        }
    }
}

/// Keeps the threads of the slides that `after` no longer has ([`SlideFile::orphans`]); one that is
/// on a slide again (its slide came back) is no longer among them.
fn keep_threads(before: &SlideFile, after: &mut SlideFile) {
    let gone: Vec<(usize, &Arc<Slide>)> =
        before.slides.iter().enumerate().filter(|(_, slide)| !slide.comments.is_empty() && after.slide_index(slide.id).is_none()).collect();
    if gone.is_empty() && after.orphans.is_empty() {
        return;
    }
    let placed: std::collections::HashSet<String> =
        after.slides.iter().flat_map(|slide| &slide.comments).map(|c| c.id.clone()).filter(|id| !id.is_empty()).collect();
    after.orphans.retain(|c| !placed.contains(&c.id));
    for (index, slide) in gone {
        for c in slide.comments.iter().filter(|c| !placed.contains(&c.id)) {
            let quote = match (&c.orphan, c.shape.and_then(|id| kition_slide_model::find_shape(&slide.shapes, id)), c.range) {
                (Some(orphan), ..) => orphan.quote.clone(),
                (None, Some(shape), Some(range)) => comment_quote(shape, range),
                _ => String::new(),
            };
            let orphan = CommentOrphan { on: super::inspect::slide_tool_id(slide.id), label: slide_label(index), quote };
            after.orphans.push(Comment { shape: None, range: None, orphan: Some(Box::new(orphan)), ..c.clone() });
        }
    }
    after.orphans.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.id.cmp(&b.id)));
}

/// `comment.add`: a thread at `anchor` (its slide, shape and point), and for a person without one on
/// the first selected shape of the current slide, else on the current slide; answers its id.
fn add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.add";
    let caller = caller(s, p);
    only(C, p, &["anchor", "body", "name", "author", "created", "mentions"], &caller)?;
    let place = anchor_param(s, p, C)?;
    if place.as_ref().is_none_or(|place| place.slide.is_none()) && !caller.person {
        let wants = if place.is_none() { "the place of the thread" } else { "whose `page` or `ids` say the slide" };
        return Err(bad(C, format!("it needs `anchor`, {wants}: {ANCHOR}. The selection is not used")));
    }
    let text = body(p, C)?;
    let mentions = mentions_param(p, &text, C)?.unwrap_or_default();
    let (author, author_id) = written_as(&caller);
    let date = created(p, C)?;
    let point = place.as_ref().and_then(|place| place.point);
    let (thread, head) = (new_comment_id(), new_comment_id());
    let id = thread.clone();
    s.edit(|doc, sel| {
        let index = place.as_ref().and_then(|place| place.slide).unwrap_or(sel.slide);
        let shape = {
            let sl = doc.slides.get(index).ok_or_else(|| bad(C, "no slide"))?;
            match &place {
                Some(place) => {
                    on_slide(sl, &place.shapes, C)?;
                    place.shapes.first().copied()
                }
                None => sel.shapes.first().copied().filter(|id| sel.slide == index && sl.shape(*id).is_some()),
            }
        };
        // On text: the range the anchor names, else the text the person has selected on the shape.
        let range = match place.as_ref().and_then(|place| place.range) {
            Some(range) => range_on(doc.slides.get(index).ok_or_else(|| bad(C, "no slide"))?, shape, Some(range), C)?,
            None if caller.person && point.is_none() => selected_text(doc, sel, index, shape),
            None => None,
        };
        // Without a point, a thread on a shape is where its marker is (the shape's corner).
        let corner = shape.and_then(|id| doc.slides.get(index).and_then(|sl| marker_corner(doc, sl, id)));
        let (x, y) = point.or(corner).unwrap_or((10.0, 10.0));
        // A deck without legacy comments is saved with modern ones; one read with legacy comments
        // stays legacy (D1).
        let modern = doc.slides.iter().all(|sl| sl.comments.iter().all(Comment::is_modern));
        let sl = Arc::make_mut(doc.slides.get_mut(index).ok_or_else(|| bad(C, "no slide"))?);
        let initials = initials_of(&author);
        let kept = new_kept(modern);
        sl.comments.push(Comment { author, author_id, initials, text, date, x, y, shape, range, id, head, kept, mentions, ..Default::default() });
        Ok(())
    })?;
    Ok(json!({"id": format!("{THREAD}{thread}")}))
}

fn reply(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.reply";
    let caller = caller(s, p);
    only(C, p, &["id", "body", "name", "author", "created", "mentions"], &caller)?;
    let at = find_thread(s, p, C)?;
    check_shared(s, at, C)?;
    let text = body(p, C)?;
    let mentions = mentions_param(p, &text, C)?.unwrap_or_default();
    let (author, author_id) = written_as(&caller);
    let date = created(p, C)?;
    let id = new_comment_id();
    let answer = id.clone();
    s.edit(|doc, _| {
        let c = thread_mut(doc, at, C)?;
        let initials = initials_of(&author);
        let kept = new_kept(c.is_modern());
        c.replies.push(Comment { author, author_id, initials, text, date, id, kept, mentions, ..Default::default() });
        Ok(())
    })?;
    Ok(json!({"id": comment_id(&answer)}))
}

/// A new comment's file data: in a deck that holds no comment read from a legacy part (`modern`),
/// it is written as a modern comment (decision D1).
fn new_kept(modern: bool) -> Option<Box<CommentKept>> {
    modern.then(|| Box::new(CommentKept { modern: true, ..Default::default() }))
}

/// `comment.edit`: comment `id` (a thread's first comment or a reply) gets the text `body`. Only its
/// author changes it, whatever the caller's role.
fn edit_comment(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.edit";
    let caller = caller(s, p);
    only(C, p, &["id", "body", "author", "mentions"], &caller)?;
    let (at, which) = find_comment(s, p, C)?;
    check_shared(s, at, C)?;
    let body = body(p, C)?;
    let given = mentions_param(p, &body, C)?;
    s.edit(|doc, _| {
        let thread = thread_mut(doc, at, C)?;
        let (target, id) = match which {
            None => {
                let id = thread.head.clone();
                (thread, id)
            }
            Some(r) => {
                let reply = thread.replies.get_mut(r).ok_or_else(|| bad(C, "no such comment"))?;
                let id = reply.id.clone();
                (reply, id)
            }
        };
        own(&caller, target, &id, "changes", C)?;
        // `mentions` replaces the comment's; without it the comment mentions no one (KitCommon CM-C13).
        target.mentions = given.unwrap_or_default();
        target.text = body;
        Ok(())
    })?;
    done()
}

/// What a comment command that has nothing to tell answers.
fn done() -> Result<Value> {
    Ok(json!({}))
}

/// `comment.delete`: comment `id` alone, or the whole thread `id`; the editor's Delete All Comments
/// (`all: true`) every thread, in one step.
fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.delete";
    let caller = caller(s, p);
    only(C, p, &["id", "author", "all"], &caller)?;
    if p.get("id").is_none_or(Value::is_null) && bool_or(p, "all", false) {
        if caller.role != Role::Edit {
            return Err(bad(C, "name the comment to delete (`id`): only an editor deletes every thread"));
        }
        s.edit(|doc, _| {
            for sl in doc.slides.iter_mut().filter(|sl| !sl.comments.is_empty()) {
                Arc::make_mut(sl).comments.clear();
            }
            doc.orphans.clear();
            Ok(())
        })?;
        return done();
    }
    let one = p.get("id").and_then(Value::as_str).is_some_and(|id| id.starts_with(COMMENT));
    if !one && !p.get("id").and_then(Value::as_str).is_some_and(|id| id.starts_with(THREAD)) {
        let got = p.get("id").filter(|id| !id.is_null()).map_or_else(|| "missing".to_owned(), Value::to_string);
        return Err(bad(C, format!("`id` is {got}: a comment (`comment:…`) or a whole thread (`thread:…`), as comment.list gives them")));
    }
    let (at, which) = if one { find_comment(s, p, C)? } else { (find_thread(s, p, C)?, None) };
    check_shared(s, at, C)?;
    s.edit(|doc, _| {
        let thread = thread_mut(doc, at, C)?;
        if !one {
            own_thread(&caller, thread, "deletes", C)?;
        } else if caller.role != Role::Edit {
            match which {
                None => own(&caller, thread, &thread.head, "deletes", C)?,
                Some(r) => {
                    let reply = thread.replies.get(r).ok_or_else(|| bad(C, "no such comment"))?;
                    own(&caller, reply, &reply.id, "deletes", C)?;
                }
            }
        }
        match which {
            Some(r) if r < thread.replies.len() => {
                thread.replies.remove(r);
            }
            // The thread's first comment: its first reply opens the thread from now on, or the
            // thread goes with its last comment.
            None if one && !thread.replies.is_empty() => {
                let next = thread.replies.remove(0);
                thread.head = next.id;
                thread.author = next.author;
                thread.author_id = next.author_id;
                thread.initials = next.initials;
                thread.text = next.text;
                thread.date = next.date;
                thread.kept = next.kept;
                thread.mentions = next.mentions;
            }
            _ => {
                take_thread(doc, at, C)?;
            }
        }
        Ok(())
    })?;
    done()
}

fn resolve(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.resolve";
    only(C, p, &["id", "resolved"], &caller(s, p))?;
    let at = find_thread(s, p, C)?;
    check_shared(s, at, C)?;
    let v = bool_or(p, "resolved", true);
    s.edit(|doc, _| {
        let thread = thread_mut(doc, at, C)?;
        thread.resolved = v;
        // The thread's state is now Kition's: a status the file gave it (`closed`) is not written
        // back over it.
        if let Some(kept) = thread.kept.as_deref_mut() {
            kept.status.clear();
        }
        Ok(())
    })?;
    done()
}

/// `comment.move`: thread `id` goes to `anchor`: its slide (else the thread's own), its first shape
/// (else none: the thread is on the slide) and its point (else the thread's).
fn move_thread(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.move";
    let caller = caller(s, p);
    only(C, p, &["id", "anchor", "author"], &caller)?;
    let at = find_thread(s, p, C)?;
    check_shared(s, at, C)?;
    let Some(place) = anchor_param(s, p, C)? else {
        return Err(bad(C, format!("it needs `anchor`, the new place of the thread: {ANCHOR}. The selection is not used")));
    };
    s.edit(|doc, _| {
        own_thread(&caller, thread_mut(doc, at, C)?, "moves", C)?;
        let to = place.slide.or(at.slide).ok_or_else(|| bad(C, "`anchor` names no slide, and the thread's own is gone: give its `page`"))?;
        let target = doc.slides.get(to).ok_or_else(|| bad(C, "no slide"))?;
        on_slide(target, &place.shapes, C)?;
        let shape = place.shapes.first().copied();
        let range = range_on(target, shape, place.range, C)?;
        let mut thread = take_thread(doc, at, C)?;
        if let Some((x, y)) = place.point {
            (thread.x, thread.y) = (x, y);
        }
        thread.shape = shape;
        thread.range = range;
        thread.orphan = None;
        let into = Arc::make_mut(doc.slides.get_mut(to).ok_or_else(|| bad(C, "no slide"))?);
        // On its own slide it keeps its place in the slide's list.
        if at.slide == Some(to) {
            into.comments.insert(at.index.min(into.comments.len()), thread)
        } else {
            into.comments.push(thread)
        }
        Ok(())
    })?;
    done()
}

/// One comment as the M23 convention reads it: `author` the principal (the file's author name for
/// a comment from a file), `name` the display name, `created` left out when the file gives no time.
fn comment_json(c: &Comment, id: &str) -> Value {
    let author = if c.author_id.is_empty() { c.author.clone() } else { c.author_id.clone() };
    let mut out = json!({"id": id, "author": author, "name": c.author, "body": c.text});
    if !c.date.is_empty() {
        out["created"] = json!(c.date);
    }
    if !c.mentions.is_empty() {
        out["mentions"] = json!(c.mentions);
    }
    out
}

/// Every comment of the active deck as a `mirror` comments part is matched with (Kit UI protocol
/// UI-R8, `kition_kit::comments::reconcile_own`): `{threads: [{comments: [{id, author, name, body,
/// mentions?}]}]}`, ids as `comment.list` gives them (`comment:<KDM object id>`, a modern
/// comment's own id, which the `.pptx` keeps), no anchors.
pub fn comments_listed(s: &Session) -> Result<Value> {
    let st = s.doc()?;
    let mut comments = Vec::new();
    for (_, c) in threads(&st.doc) {
        comments.push(comment_json(c, &comment_id(&c.head)));
        for r in &c.replies {
            comments.push(comment_json(r, &comment_id(&r.id)));
        }
    }
    Ok(json!({"threads": [{"comments": comments}]}))
}

/// Gives the comments of `doc` what a `mirror` comments part gives back (`restorations`, by the
/// ids [`comments_listed`] gives): an author's principal, and the people a comment mentions by
/// their user ids. Answers whether anything changed.
pub fn give_back_comments(doc: &mut SlideFile, restorations: &[kdm_model::kition_kit::comments::Restoration]) -> bool {
    let by_id: std::collections::HashMap<&str, &kdm_model::kition_kit::comments::Restoration> =
        restorations.iter().map(|restored| (restored.id.as_str(), restored)).collect();
    let give = |c: &mut Comment, key: &str| -> bool {
        let Some(restored) = by_id.get(key) else { return false };
        let mut changed = false;
        if let Some(author) = restored.author.as_ref().filter(|author| **author != c.author_id) {
            c.author_id = author.clone();
            changed = true;
        }
        if let Some(mentions) = restored.mentions.as_ref().filter(|mentions| **mentions != c.mentions) {
            c.mentions = mentions.clone();
            changed = true;
        }
        changed
    };
    let give_thread = |c: &mut Comment| -> bool {
        let head = comment_id(&c.head);
        let mut changed = give(c, &head);
        for r in &mut c.replies {
            let key = comment_id(&r.id);
            changed |= give(r, &key);
        }
        changed
    };
    let mut changed = false;
    for c in &mut doc.orphans {
        changed |= give_thread(c);
    }
    for si in 0..doc.slides.len() {
        let named = doc.slides[si]
            .comments
            .iter()
            .any(|c| by_id.contains_key(comment_id(&c.head).as_str()) || c.replies.iter().any(|r| by_id.contains_key(comment_id(&r.id).as_str())));
        if !named {
            continue;
        }
        let slide = Arc::make_mut(&mut doc.slides[si]);
        for c in &mut slide.comments {
            changed |= give_thread(c);
        }
    }
    changed
}

/// Whether `c` was written by principal `author` (or, for a comment from a file, by that name).
fn by(c: &Comment, author: &str) -> bool {
    if c.author_id.is_empty() { c.author == author } else { c.author_id == author }
}

/// Every comment thread in deck order, oldest first per slide, with their anchors (KitCommon CM-C3:
/// the shape's tool id when on a shape, the slide's id as `page`, the point on the slide in points,
/// the label "Slide n", and the shape's frame on the slide), whether they are resolved, and their
/// comments; then the threads whose slide is gone. A thread whose place is gone says so (`orphaned`,
/// CM-C4) and names what it was on. `resolved` keeps the threads in that state; `author` the threads
/// that principal wrote in.
fn list(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.list";
    only(C, p, &["resolved", "author"], &Caller { person: true, ..caller(s, p) })?;
    let resolved = match p.get("resolved").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(C, format!("`resolved` is {v}: true or false")))?),
    };
    let author = match p.get("author").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_str().ok_or_else(|| bad(C, format!("`author` is {v}: a principal, as a string")))?.to_owned()),
    };
    let doc = &s.doc()?.doc;
    let mut out = Vec::new();
    for (at, c) in threads(doc) {
        if resolved.is_some_and(|resolved| resolved != c.resolved) {
            continue;
        }
        if let Some(author) = &author
            && !by(c, author)
            && !c.replies.iter().any(|r| by(r, author))
        {
            continue;
        }
        let mut comments = vec![comment_json(c, &comment_id(&c.head))];
        for r in &c.replies {
            comments.push(comment_json(r, &comment_id(&r.id)));
        }
        let mut thread = json!({"id": thread_id(c), "anchor": anchor_json(doc, at, c), "resolved": c.resolved, "comments": comments});
        if c.orphan.is_some() {
            thread["orphaned"] = json!(true);
        }
        out.push(thread);
    }
    Ok(json!({"threads": out}))
}

/// The anchor of the thread `c`, kept at `at`, as [`list`] gives it.
fn anchor_json(doc: &SlideFile, at: At, c: &Comment) -> Value {
    let mut anchor = json!({"point": {"x": c.x, "y": c.y}});
    let slide = at.slide.and_then(|index| Some((index, doc.slides.get(index)?)));
    if let Some((index, slide)) = slide {
        anchor["page"] = json!(super::inspect::slide_tool_id(slide.id));
        anchor["label"] = json!(slide_label(index));
    }
    if let Some(orphan) = &c.orphan {
        if slide.is_none() {
            anchor["label"] = json!(if orphan.label.is_empty() { "Deleted slide" } else { orphan.label.as_str() });
        }
        if orphan.on.starts_with("slide:") {
            anchor["page"] = json!(orphan.on);
        } else if !orphan.on.is_empty() {
            anchor["ids"] = json!([orphan.on]);
        }
        if !orphan.quote.is_empty() {
            anchor["quote"] = json!(orphan.quote);
        }
        return anchor;
    }
    if let Some((slide, sh)) = slide.and_then(|(_, slide)| Some((slide, kition_slide_model::find_shape(&slide.shapes, c.shape?)?))) {
        anchor["ids"] = json!([super::inspect::shape_tool_id(sh)]);
        // Its box where it is drawn (a placeholder's inherited one too).
        let x = sh.xfrm.unwrap_or_else(|| {
            kition_slide_model::resolve::Ctx::for_slide(doc, slide).map(|c| kition_slide_model::resolve::xfrm(&c, sh)).unwrap_or_default()
        });
        anchor["frame"] = super::inspect::frame_json(&x);
        // On text: the range of the shape's text and what it holds now.
        if let Some(range) = c.range {
            anchor["range"] = json!({"start": range.start, "end": range.end});
            anchor["quote"] = json!(comment_quote(sh, range));
        }
    }
    anchor
}

/// Shows the thread at `at`: goes to its slide and selects its shape when it is on one (not undoable,
/// as `slide.go`); answers the thread's id and its slide's. A thread whose slide is gone has nothing
/// to show.
fn show_thread(s: &mut Session, at: At) -> Result<Value> {
    let (id, index, page, shape, text) = {
        let doc = &s.doc()?.doc;
        let c = threads(doc).find(|(found, _)| *found == at).map(|(_, c)| c).ok_or_else(|| bad("comment.goto", "no such comment"))?;
        let Some((index, slide)) = at.slide.and_then(|index| Some((index, doc.slides.get(index)?))) else { return Ok(json!({"id": thread_id(c)})) };
        let shape = c.shape.and_then(|id| kition_slide_model::find_shape(&slide.shapes, id));
        // A thread on text selects its text (for a person who may only comment too: they select
        // text, and the slide refuses their edits).
        let text = shape.zip(c.range).and_then(|(sh, range)| {
            let body = sh.text.as_ref()?;
            Some(crate::TextSel { shape: sh.id, anchor: position(body, range.start), caret: position(body, range.end), cell: None, notes: false })
        });
        (thread_id(c), index, super::inspect::slide_tool_id(slide.id), shape.map(|sh| sh.id), text)
    };
    s.select(|doc, sel| {
        sel.target = crate::Target::Slides;
        sel.slide = index;
        sel.slides = doc.slides.get(index).map(|x| vec![x.id]).unwrap_or_default();
        sel.shapes = shape.into_iter().collect();
        sel.text = text;
        sel.cells = None;
    })?;
    Ok(json!({"id": id, "page": page}))
}

fn goto(s: &mut Session, p: &Value) -> Result<Value> {
    let at = find_thread(s, p, "comment.goto")?;
    show_thread(s, at)
}

/// `comment.next` / `comment.previous`: from thread `id` (or, without it, from the current slide)
/// to the next or previous thread in deck order, wrapping; null when no slide has one.
fn step(s: &mut Session, p: &Value, forward: bool) -> Result<Value> {
    let cmd = if forward { "comment.next" } else { "comment.previous" };
    let st = s.doc()?;
    let all: Vec<At> = threads(&st.doc).map(|(at, _)| at).filter(|at| at.slide.is_some()).collect();
    if all.is_empty() {
        return Ok(Value::Null);
    }
    let n = all.len();
    let here = if p.get("id").is_some_and(|v| !v.is_null()) { Some(find_thread(s, p, cmd)?) } else { None };
    let at = if let Some(k) = here.and_then(|here| all.iter().position(|at| *at == here)) {
        if forward { (k + 1) % n } else { (k + n - 1) % n }
    } else {
        let current = Some(st.selection.slide);
        if forward {
            all.iter().position(|at| at.slide >= current).unwrap_or(0)
        } else {
            all.iter().rposition(|at| at.slide <= current).unwrap_or(n - 1)
        }
    };
    show_thread(s, all[at])
}

/// `view.comments`: shows or hides the comments (`value`; without it, the other way), a view of
/// this session that changes no slide.
fn view_comments(s: &mut Session, p: &Value) -> Result<Value> {
    let shown = match p.get("value").filter(|v| !v.is_null()) {
        None => !s.comments_shown,
        Some(v) => v.as_bool().ok_or_else(|| bad("view.comments", format!("`value` is {v}: true or false")))?,
    };
    s.comments_shown = shown;
    Ok(json!({"shown": shown}))
}

fn accessibility(s: &mut Session, _p: &Value) -> Result<Value> {
    let st = s.doc()?;
    let mut out = vec![];
    for (i, sl) in st.doc.slides.iter().enumerate() {
        if sl.title().trim().is_empty() {
            out.push(json!({"slide": i, "issue": "Missing slide title"}));
        }
        kition_slide_model::walk(&sl.shapes, &mut |sh, _| {
            let needs_alt = matches!(
                sh.kind,
                kition_slide_model::ShapeKind::Picture { .. }
                    | kition_slide_model::ShapeKind::Chart(_)
                    | kition_slide_model::ShapeKind::Media(_)
                    | kition_slide_model::ShapeKind::Group { .. }
            );
            if needs_alt && sh.alt_text.trim().is_empty() && !sh.decorative {
                out.push(json!({"slide": i, "shape": sh.id, "name": sh.name, "issue": "Missing alternative text"}));
            }
        });
        // Low-contrast text against the slide background.
        if let Some(ctx) = kition_slide_model::resolve::Ctx::for_slide(&st.doc, sl) {
            let bg = match kition_slide_model::resolve::background(&ctx, Some(sl)) {
                (kition_slide_model::Fill::Solid(color), ph) => Some(ctx.color(&color, ph)),
                _ => None,
            };
            if let Some(bg) = bg {
                for sh in &sl.shapes {
                    let Some(t) = &sh.text else { continue };
                    let Some(para) = t.paragraphs.iter().find(|p| !p.is_empty()) else { continue };
                    let rp = kition_slide_model::resolve::run(&ctx, sh, para, &para.runs.first().map(|r| r.props.clone()).unwrap_or_default());
                    let (fill, _) = kition_slide_model::resolve::fill(&ctx, sh);
                    if fill.as_ref().is_some_and(|f| !f.is_none()) {
                        continue;
                    }
                    let fg = kition_slide_model::resolve::text_color(&ctx, &rp);
                    if fg.contrast(bg) < 3.0 {
                        out.push(json!({"slide": i, "shape": sh.id, "name": sh.name, "issue": format!("Hard-to-read text contrast ({:.1}:1)", fg.contrast(bg))}));
                    }
                }
            }
        }
    }
    Ok(Value::Array(out))
}

fn spelling(s: &mut Session, _p: &Value) -> Result<Value> {
    // A small built-in list of frequent misspellings (full dictionaries come later).
    const COMMON: &[&str] = &[
        "teh",
        "recieve",
        "seperate",
        "occured",
        "untill",
        "wich",
        "becuase",
        "definately",
        "thier",
        "alot",
        "accomodate",
        "acheive",
        "adress",
        "begining",
        "beleive",
        "calender",
        "commited",
        "enviroment",
        "goverment",
        "independant",
        "neccessary",
        "occassion",
        "publically",
        "reccomend",
        "tommorow",
        "wierd",
    ];
    let st = s.doc()?;
    let mut out = vec![];
    for (i, sl) in st.doc.slides.iter().enumerate() {
        kition_slide_model::walk(&sl.shapes, &mut |sh, _| {
            if let Some(t) = &sh.text {
                for w in t.text().split(|c: char| !c.is_alphanumeric() && c != '\'') {
                    if COMMON.contains(&w.to_lowercase().as_str()) {
                        out.push(json!({"slide": i, "shape": sh.id, "word": w}));
                    }
                }
            }
        });
    }
    Ok(Value::Array(out))
}

fn start(s: &mut Session, from: usize) -> Result<Value> {
    s.ui_requests.push(UiRequest::StartShow { from });
    Ok(json!({"from": from}))
}

fn setup(s: &mut Session, p: &Value) -> Result<Value> {
    s.edit(|doc, _| {
        let sh = &mut doc.show;
        if let Some(t) = str_param(p, "kind") {
            if !matches!(t, "speaker" | "browsed" | "kiosk") {
                return Err(bad("show.setup", format!("`kind` is `{t}`: speaker, browsed or kiosk")));
            }
            sh.show_type = t.to_string();
            if t == "kiosk" {
                sh.loop_until_esc = true;
            }
        }
        if let Some(v) = bool_param(p, "loop") {
            sh.loop_until_esc = v;
        }
        if let Some(v) = bool_param(p, "withoutNarration") {
            sh.without_narration = v;
        }
        if let Some(v) = bool_param(p, "withoutAnimation") {
            sh.without_animation = v;
        }
        if let Some(v) = bool_param(p, "useTimings") {
            sh.use_timings = v;
        }
        if let Some(v) = bool_param(p, "showMediaControls") {
            sh.show_media_controls = v;
        }
        match p.get("customShow") {
            Some(Value::Null) => sh.custom_show = None,
            Some(name) => {
                let known = name.as_str().filter(|name| doc.custom_shows.iter().any(|c| c.name == *name));
                let name = known
                    .ok_or_else(|| bad("show.setup", format!("`customShow` is {name}: the name of a custom show show.customShow made, or null")))?;
                sh.custom_show = Some(name.to_string());
            }
            None => {}
        }
        match p.get("range") {
            Some(Value::Null) => sh.range = None,
            Some(r) => {
                let pair = r.as_object().filter(|o| o.len() == 2).and_then(|o| Some((o.get("first")?.as_u64()?, o.get("last")?.as_u64()?)));
                let (a, b) = pair.ok_or_else(|| bad("show.setup", format!("`range` is {r}: {{first, last}}, slide numbers from 1, or null")))?;
                sh.range = Some((a.min(u32::MAX as u64) as u32, b.min(u32::MAX as u64) as u32));
            }
            None => {}
        }
        Ok(serde_json::to_value(&*sh).unwrap_or_default())
    })
}

fn custom_show(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("show.customShow", "missing `name`"))?.to_string();
    let delete = bool_or(p, "delete", false);
    let slides: Vec<kition_slide_model::SlideId> = match p.get("slides").filter(|v| !v.is_null()) {
        None => Vec::new(),
        Some(Value::Array(list)) => {
            let doc = &s.doc()?.doc;
            list.iter()
                .map(|v| {
                    slide_id_of(v)
                        .filter(|id| doc.slide_index(*id).is_some())
                        .ok_or_else(|| bad("show.customShow", format!("`slides` holds {v}: a slide's id, \"slide:<n>\", as slide_inspect lists it")))
                })
                .collect::<Result<_>>()?
        }
        Some(v) => return Err(bad("show.customShow", format!("`slides` is {v}: a list of slide ids (\"slide:<n>\")"))),
    };
    s.edit(|doc, _| {
        doc.custom_shows.retain(|c| c.name != name);
        if !delete {
            doc.custom_shows.push(kition_slide_model::CustomShow { name: name.clone(), slides });
        }
        Ok(())
    })?;
    ok()
}
