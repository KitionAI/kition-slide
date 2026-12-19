//! Review tab: comments, spelling, accessibility; Slide Show requests.

use std::sync::Arc;

use kdm_model::kition_kit::comments::{Caller, Role};
use kdm_model::kition_kit::kdm::OriginKind;
use kition_slide_model::{CharRange, Comment, CommentKept, CommentMention, ShapeId, comment_text};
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
            "{body, anchor?: {ids?: [shape id], page?: slide index from 0 as a string, point?: {x, y}, range?: {start, end} (characters of the shape's text)}, mentions?: [{person, name, start, length}], author?: principal, name?, created?} → {id, comment}",
            has_slide,
            add
        ),
        cmd!("comment.reply", "Reply", ["Comments"], None, "{id: thread, body, mentions?, author?, name?, created?} → {comment}", has_slide, reply),
        cmd!(
            "comment.edit",
            "Edit Comment",
            [],
            None,
            "{id: thread, comment, body, mentions?, author?, name?} (`mentions` replaces the comment's: give them again to keep them; without it the comment mentions no one)",
            has_slide,
            edit_comment
        ),
        cmd!("comment.delete", "Delete Comment", ["Review", "Comments"], None, "{id: thread, comment?} | {all: true}", has_slide, delete),
        cmd!("comment.resolve", "Resolve Thread", ["Comments"], None, "{id: thread, resolved?: bool}", has_slide, resolve),
        cmd!("comment.move", "Move Comment", [], None, "{id: thread, anchor: {ids?, page?, point?, range?}}", has_slide, move_thread),
        cmd!(
            query "comment.list",
            "Comments",
            [],
            None,
            "{resolved?: bool, author?: principal} → [{id, anchor: {ids?, page, point, label, frame?, range?, quote?}, resolved, comments: [{id, author, name, body, created, mentions?}]}]",
            has_doc,
            list
        ),
        cmd!(noundo "comment.goto", "Go to Comment", [], None, "{id: thread} → {id, page}", has_slide, goto),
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
            "{kind?: speaker|browsed|kiosk, loop?: bool, withoutNarration?: bool, withoutAnimation?: bool, useTimings?: bool, range?: {first, last} (slide numbers from 1) | null (every slide)} → the show settings as stored",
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

/// Now, as ISO 8601 UTC. In WebAssembly (no system clock) the time a fresh UUID v7 carries.
pub fn now() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    #[cfg(target_arch = "wasm32")]
    let millis = new_comment_id().chars().filter(char::is_ascii_hexdigit).take(12).collect::<String>();
    #[cfg(target_arch = "wasm32")]
    let millis = i64::from_str_radix(&millis, 16).unwrap_or(0);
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

/// Who writes: `(display name, principal)`, the principal empty when it is the display name.
///
/// The person writes as themselves (decision D5): the session's identity
/// ([`Session::set_identity`]), and a person who may only comment as their principal, whatever
/// `author` and `name` the call gives. Agents and the host (a command run as an agent's or the
/// system's), and a session that knows no one, name the writer with `author` (the principal) and
/// `name` (KitCommon CM-C5); without `name` the display name is the principal. An agent's call that
/// names neither writes as the agent (`kition_kit::comments::Caller::serving`): its principal, and
/// its own name, or the person's on a step the editor runs for them (an `ai/run` origin, which
/// names no agent).
fn writer(s: &Session, p: &Value) -> (String, String) {
    let on_behalf = s.origin.as_ref().is_some_and(|o| matches!(o.kind, OriginKind::Agent | OriginKind::System));
    let given = |key: &str| str_param(p, key).filter(|v| !v.is_empty()).map(str::to_owned);
    let (principal, name) = match (&s.comment_only, &s.identity) {
        (Some(me), identity) if !me.is_empty() => {
            let name = identity.as_ref().filter(|(id, _)| id == me).map(|(_, name)| name.clone()).filter(|n| !n.is_empty());
            (me.clone(), name.or_else(|| if on_behalf { given("name") } else { None }))
        }
        (_, Some((me, name))) if !on_behalf => (me.clone(), Some(name.clone()).filter(|n| !n.is_empty())),
        _ => match (given("author"), given("name"), s.origin.as_ref().filter(|o| o.kind == OriginKind::Agent)) {
            (None, None, Some(origin)) => {
                let person = s.comment_name.as_deref().or(s.identity.as_ref().map(|(_, name)| name.as_str()).filter(|n| !n.is_empty()));
                let caller = Caller::serving(origin, Role::Edit, person);
                (caller.principal, caller.name)
            }
            (author, name, _) => (author.unwrap_or_default(), name),
        },
    };
    let name = name.unwrap_or_else(|| principal.clone());
    let principal = if principal == name { String::new() } else { principal };
    (name, principal)
}

/// The person whose own comments alone they may edit, as `(principal, display name)` (decision
/// D4, revised 2026-12-14: a comment's text is edited only by its author, whatever the role). An
/// agent or the host keeps its rights (a commenter's agent still only their own); `None` when the
/// session knows no one.
fn editor_of_own(s: &Session) -> Option<(String, String)> {
    let on_behalf = s.origin.as_ref().is_some_and(|o| matches!(o.kind, OriginKind::Agent | OriginKind::System));
    if on_behalf {
        return commenter(s);
    }
    commenter(s).or_else(|| s.identity.clone().filter(|(me, _)| !me.is_empty()).map(|(me, name)| named(s, me, name)))
}

/// `(principal, name)` with the editor's display name (`setCommentName`) when `name` is empty: by
/// it a comment read from a file, its author only a name, is the person's (KitCommon CM-C12). An
/// agent's or the host's call keeps the name it has.
fn named(s: &Session, me: String, name: String) -> (String, String) {
    let on_behalf = s.origin.as_ref().is_some_and(|o| matches!(o.kind, OriginKind::Agent | OriginKind::System));
    match &s.comment_name {
        Some(given) if name.is_empty() && !on_behalf => (me, given.clone()),
        _ => (me, name),
    }
}

/// The person who may only comment, as `(principal, display name)`: they delete and move only
/// their own comments (decision D4). `None` for an editor, who deletes and moves any.
fn commenter(s: &Session) -> Option<(String, String)> {
    let me = s.comment_only.clone()?;
    let name = s.identity.as_ref().filter(|(id, _)| *id == me).map(|(_, name)| name.clone()).unwrap_or_default();
    Some(named(s, me, name))
}

fn created(p: &Value) -> String {
    str_param(p, "created").filter(|c| !c.is_empty()).map(str::to_owned).unwrap_or_else(now)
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

/// The slide and index of thread `id` (a thread's id, or `@<slide>:<index>` for one that has none).
fn find_thread(s: &Session, p: &Value, cmd: &str) -> Result<(usize, usize)> {
    let id = text_param(p, "id", cmd)?;
    thread_at(s, id).ok_or_else(|| bad(cmd, format!("no comment thread has id `{id}`: comment.list lists the threads' ids")))
}

fn thread_at(s: &Session, id: &str) -> Option<(usize, usize)> {
    let st = s.doc().ok()?;
    for (si, slide) in st.doc.slides.iter().enumerate() {
        if let Some(ti) = slide.comments.iter().position(|c| !c.id.is_empty() && c.id == id) {
            return Some((si, ti));
        }
    }
    let (si, ti) = id.strip_prefix('@')?.split_once(':')?;
    let (si, ti) = (si.parse::<usize>().ok()?, ti.parse::<usize>().ok()?);
    st.doc.slides.get(si).is_some_and(|slide| ti < slide.comments.len()).then_some((si, ti))
}

/// A thread's id as the commands answer it: its own, or `@<slide>:<index>` for one that has none.
fn thread_id(c: &Comment, si: usize, ti: usize) -> String {
    if c.id.is_empty() { format!("@{si}:{ti}") } else { c.id.clone() }
}

/// Which comment of `thread` (whose id is `id`) `comment` names: `Some(None)` its first comment
/// (its `head`, or the thread's id), `Some(Some(r))` reply `r`; `None` for no comment of it.
fn comment_in(thread: &Comment, id: &str, comment: &str) -> Option<Option<usize>> {
    if (!thread.head.is_empty() && comment == thread.head) || comment == id || (thread.head.is_empty() && comment == format!("{id}:0")) {
        return Some(None);
    }
    thread
        .replies
        .iter()
        .enumerate()
        .position(|(ri, r)| if r.id.is_empty() { comment == format!("{id}:{}", ri + 1) } else { r.id == comment })
        .map(Some)
}

/// A person who may only comment cannot change a thread the shared KDM state does not hold yet (one
/// an older build kept on its slide, until an editor's edit brings it over).
fn check_shared(s: &Session, si: usize, ti: usize, cmd: &str) -> Result<()> {
    if s.comment_only.is_none() {
        return Ok(());
    }
    let st = s.doc()?;
    let Some(kdm) = st.kdm() else { return Ok(()) };
    let id = st.doc.slides.get(si).and_then(|slide| slide.comments.get(ti)).map(|c| c.id.clone()).unwrap_or_default();
    if kdm.kdm_state().exists(&kdm_model::kition_kit::kdm::ObjectId::from_string(id)) {
        Ok(())
    } else {
        Err(bad(cmd, "this comment thread is read-only until an editor opens the slide"))
    }
}

/// What an `anchor` names (KitCommon CM-C3): the slide (`page`, its index from 0 as a string, or
/// the slide the shapes' tool ids name), the shapes on it (`ids`: numbers, number strings, or tool
/// ids `shape:<slideId>/<n>`), the point on the slide (`point`, in points), and the characters of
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
    let count = s.doc()?.doc.slides.len();
    let page = match map.get("page").filter(|v| !v.is_null()) {
        None => None,
        Some(Value::String(text)) => Some(text.trim().parse::<usize>().ok().filter(|i| *i < count).ok_or_else(|| {
            bad(cmd, format!("`anchor.page` is \"{text}\": a slide's index from 0 as a string, \"0\" to \"{}\"", count.saturating_sub(1)))
        })?),
        Some(other) => return Err(bad(cmd, format!("`anchor.page` is {other}: a slide's index from 0 as a string (\"0\")"))),
    };
    let items = match map.get("ids").filter(|v| !v.is_null()) {
        None => Vec::new(),
        Some(Value::Array(items)) => items.clone(),
        Some(other) => return Err(bad(cmd, format!("`anchor.ids` is {other}: a list of shape ids"))),
    };
    // What `comment.anchor` answers names the slide and the point among the ids: a slide's id or
    // object, and `pt:<x>,<y>`; a shape may be named by its object.
    let named = named_in_ids(s, &items);
    if let (Some(a), Some(b)) = (named.slides.first(), named.slides.iter().find(|b| **b != named.slides[0])) {
        return Err(bad(cmd, format!("`anchor.ids` names slides {a} and {b} (from 0): an anchor is on one slide")));
    }
    let mut ids = json!({ "ids": named.rest });
    // Tool ids (`shape:<slideId>/<n>`) become numbers and name their slide.
    let implied = s.take_tool_ids(&mut ids)?;
    let implied = match (implied, named.slides.first().copied()) {
        (Some(a), Some(b)) if a != b => {
            return Err(bad(cmd, format!("`anchor.ids` names slides {a} and {b} (from 0): an anchor is on one slide")));
        }
        (a, b) => a.or(b),
    };
    let mut shapes = Vec::new();
    for item in ids["ids"].as_array().into_iter().flatten() {
        let id =
            item.as_u64().or_else(|| item.as_str().and_then(|text| text.trim().parse::<u64>().ok())).and_then(|n| u32::try_from(n).ok()).ok_or_else(
                || bad(cmd, format!("`anchor.ids` holds {item}: a shape id, as a number, a number string or a tool id `shape:<slideId>/<n>`")),
            )?;
        shapes.push(ShapeId(id));
    }
    let slide = match (page, implied) {
        (Some(page), Some(implied)) if page != implied => {
            return Err(bad(cmd, format!("`anchor.ids` names shapes of slide {implied} (from 0), and `anchor.page` slide {page}")));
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

/// The anchor a call gives (`None` without one).
fn anchor_param(s: &Session, p: &Value, cmd: &str) -> Result<Option<AnchorPlace>> {
    p.get("anchor").filter(|v| !v.is_null()).map(|anchor| read_anchor(s, cmd, anchor)).transpose()
}

/// Refuses an anchor whose shapes are not all on slide `index` of `slide`: dropping the anchor
/// silently would put the comment somewhere the caller did not say.
fn on_slide(slide: &kition_slide_model::Slide, index: usize, shapes: &[ShapeId], cmd: &str) -> Result<()> {
    match shapes.iter().find(|id| kition_slide_model::find_shape(&slide.shapes, **id).is_none()) {
        Some(id) => Err(bad(cmd, format!("slide {index} (counted from 0) has no shape {}", id.0))),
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

/// What an edit does to the comment threads of the slides it changed (run by every edit, after
/// it): a thread on a shape the edit deleted stays on its slide, at the point its marker was (the
/// shape's corner), naming the shape no more; a thread on text follows the text as it is edited,
/// and is on its shape once all its text is gone.
pub(crate) fn follow_edit(before: &kition_slide_model::SlideFile, after: &mut kition_slide_model::SlideFile) {
    for i in 0..after.slides.len() {
        let slide = &after.slides[i];
        if slide.comments.iter().all(|c| c.shape.is_none()) {
            continue;
        }
        let old = before.slides.iter().find(|s| s.id == slide.id);
        if old.is_some_and(|old| Arc::ptr_eq(old, slide)) {
            continue;
        }
        let mut gone: Vec<(usize, Option<(f64, f64)>)> = Vec::new();
        let mut moved: Vec<(usize, Option<CharRange>)> = Vec::new();
        for (ti, c) in slide.comments.iter().enumerate() {
            let Some(id) = c.shape else { continue };
            match kition_slide_model::find_shape(&slide.shapes, id) {
                None => gone.push((ti, old.and_then(|old| marker_corner(before, old, id)))),
                Some(sh) => {
                    let Some(range) = c.range else { continue };
                    let was = old.and_then(|old| kition_slide_model::find_shape(&old.shapes, id)).and_then(|o| o.text.as_ref());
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
        for (ti, corner) in gone {
            if let Some(c) = slide.comments.get_mut(ti) {
                c.shape = None;
                c.range = None;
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

/// `comment.add`: a thread at `anchor` (its slide, shape and point), else on the first selected
/// shape of the current slide, else on the current slide; answers its id and its first comment's.
fn add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.add";
    let text = text_param(p, "body", C)?.to_string();
    let mentions = mentions_param(p, &text, C)?.unwrap_or_default();
    let place = anchor_param(s, p, C)?;
    let (author, author_id) = writer(s, p);
    let date = created(p);
    let point = place.as_ref().and_then(|place| place.point);
    let on_behalf = s.origin.as_ref().is_some_and(|o| matches!(o.kind, OriginKind::Agent | OriginKind::System));
    let (thread, head) = (new_comment_id(), new_comment_id());
    let (id, first) = (thread.clone(), head.clone());
    s.edit(|doc, sel| {
        let index = place.as_ref().and_then(|place| place.slide).unwrap_or(sel.slide);
        let shape = {
            let sl = doc.slides.get(index).ok_or_else(|| bad(C, "no slide"))?;
            match &place {
                Some(place) => {
                    on_slide(sl, index, &place.shapes, C)?;
                    place.shapes.first().copied()
                }
                None => sel.shapes.first().copied().filter(|id| sel.slide == index && sl.shape(*id).is_some()),
            }
        };
        // On text: the range the anchor names, else the text the person has selected on the shape.
        let range = match place.as_ref().and_then(|place| place.range) {
            Some(range) => range_on(doc.slides.get(index).ok_or_else(|| bad(C, "no slide"))?, shape, Some(range), C)?,
            None if !on_behalf && point.is_none() => selected_text(doc, sel, index, shape),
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
    Ok(json!({"id": thread, "comment": first}))
}

fn reply(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.reply";
    let (si, ti) = find_thread(s, p, C)?;
    check_shared(s, si, ti, C)?;
    let text = text_param(p, "body", C)?.to_string();
    let mentions = mentions_param(p, &text, C)?.unwrap_or_default();
    let (author, author_id) = writer(s, p);
    let date = created(p);
    let id = new_comment_id();
    let answer = id.clone();
    s.edit(|doc, _| {
        let sl = Arc::make_mut(doc.slides.get_mut(si).ok_or_else(|| bad(C, "no slide"))?);
        let c = sl.comments.get_mut(ti).ok_or_else(|| bad(C, "no such comment"))?;
        let initials = initials_of(&author);
        let kept = new_kept(c.is_modern());
        c.replies.push(Comment { author, author_id, initials, text, date, id, kept, mentions, ..Default::default() });
        Ok(())
    })?;
    Ok(json!({"comment": answer}))
}

/// Whether `c` (a thread's first comment or a reply) was written by `me` (principal, display
/// name): by its principal id, or, for a comment that has none (read from a file), by its name.
fn written_by(c: &Comment, (principal, name): &(String, String)) -> bool {
    if c.author_id.is_empty() { c.author == *principal || (!name.is_empty() && c.author == *name) } else { c.author_id == *principal }
}

/// A new comment's file data: in a deck that holds no comment read from a legacy part (`modern`),
/// it is written as a modern comment (decision D1).
fn new_kept(modern: bool) -> Option<Box<CommentKept>> {
    modern.then(|| Box::new(CommentKept { modern: true, ..Default::default() }))
}

/// `comment.edit`: comment `comment` of thread `id` (its first comment or a reply) gets the text
/// `body`. A person edits only their own comments, whatever their role.
fn edit_comment(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.edit";
    let (si, ti) = find_thread(s, p, C)?;
    check_shared(s, si, ti, C)?;
    let comment = text_param(p, "comment", C)?.to_string();
    let body = text_param(p, "body", C)?.to_string();
    let given = mentions_param(p, &body, C)?;
    let me = editor_of_own(s);
    s.edit(|doc, _| {
        let sl = Arc::make_mut(doc.slides.get_mut(si).ok_or_else(|| bad(C, "no slide"))?);
        let thread = sl.comments.get_mut(ti).ok_or_else(|| bad(C, "no such comment"))?;
        let id = thread_id(thread, si, ti);
        let which = comment_in(thread, &id, &comment).ok_or_else(|| bad(C, format!("thread `{id}` has no comment `{comment}`")))?;
        let target = match which {
            None => thread,
            Some(r) => thread.replies.get_mut(r).ok_or_else(|| bad(C, "no such comment"))?,
        };
        if me.as_ref().is_some_and(|me| !written_by(target, me)) {
            return Err(bad(C, "only its author may edit a comment"));
        }
        // `mentions` replaces the comment's; without it the comment mentions no one (KitCommon CM-C13).
        target.mentions = given.unwrap_or_default();
        target.text = body;
        Ok(())
    })?;
    ok()
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.delete";
    if p.get("id").is_some_and(|v| !v.is_null()) {
        let (si, ti) = find_thread(s, p, C)?;
        check_shared(s, si, ti, C)?;
        let comment = str_param(p, "comment").map(str::to_owned);
        let me = commenter(s);
        return s
            .edit(|doc, _| {
                let sl = Arc::make_mut(doc.slides.get_mut(si).ok_or_else(|| bad(C, "no slide"))?);
                let thread = sl.comments.get_mut(ti).ok_or_else(|| bad(C, "no such comment"))?;
                let id = thread_id(thread, si, ti);
                let which = match comment.as_deref() {
                    None => None,
                    Some(comment) => Some(comment_in(thread, &id, comment).ok_or_else(|| bad(C, "no such comment"))?),
                };
                let mine = |c: &Comment| me.as_ref().is_none_or(|me| written_by(c, me));
                match which {
                    Some(Some(r)) => {
                        if !thread.replies.get(r).is_some_and(mine) {
                            return Err(bad(C, "only its author may delete a comment"));
                        }
                        thread.replies.remove(r);
                    }
                    // The thread's first comment: its first reply opens the thread from now on, or the
                    // thread goes with its last comment.
                    Some(None) if !thread.replies.is_empty() => {
                        if !mine(thread) {
                            return Err(bad(C, "only its author may delete a comment"));
                        }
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
                        if !mine(thread) || !thread.replies.iter().all(mine) {
                            return Err(bad(C, "only its author may delete a comment"));
                        }
                        sl.comments.remove(ti);
                    }
                }
                Ok(())
            })
            .and_then(|()| ok());
    }
    if !bool_or(p, "all", false) {
        return Err(bad(C, "name the thread to delete (`id`, and `comment` for one of its comments), or give `all: true` for every thread"));
    }
    if s.comment_only.is_some() {
        return Err(bad(C, "name the comment to delete: only an editor deletes every thread"));
    }
    s.edit(|doc, _| {
        for sl in &mut doc.slides {
            Arc::make_mut(sl).comments.clear();
        }
        Ok(())
    })?;
    ok()
}

fn resolve(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.resolve";
    let (si, ti) = find_thread(s, p, C)?;
    check_shared(s, si, ti, C)?;
    let v = bool_or(p, "resolved", true);
    s.edit(|doc, _| {
        let sl = Arc::make_mut(doc.slides.get_mut(si).ok_or_else(|| bad(C, "no slide"))?);
        let thread = sl.comments.get_mut(ti).ok_or_else(|| bad(C, "no such comment"))?;
        thread.resolved = v;
        // The thread's state is now Kition's: a status the file gave it (`closed`) is not written
        // back over it.
        if let Some(kept) = thread.kept.as_deref_mut() {
            kept.status.clear();
        }
        Ok(())
    })?;
    ok()
}

/// `comment.move`: thread `id` goes to `anchor`: its slide (else the thread's own), its first shape
/// (else none: the thread is on the slide) and its point (else the thread's).
fn move_thread(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.move";
    let (si, ti) = find_thread(s, p, C)?;
    check_shared(s, si, ti, C)?;
    let Some(place) = anchor_param(s, p, C)? else { return Err(bad(C, "missing `anchor`: `{ids?, page?, point?}`")) };
    let me = commenter(s);
    s.edit(|doc, _| {
        if let Some(me) = &me
            && !doc.slides.get(si).and_then(|sl| sl.comments.get(ti)).is_some_and(|c| written_by(c, me))
        {
            return Err(bad(C, "only its author may move a comment thread"));
        }
        let to = place.slide.unwrap_or(si);
        let target = doc.slides.get(to).ok_or_else(|| bad(C, "no slide"))?;
        on_slide(target, to, &place.shapes, C)?;
        if doc.slides.get(si).is_none_or(|sl| ti >= sl.comments.len()) {
            return Err(bad(C, "no such comment"));
        }
        let range = range_on(target, place.shapes.first().copied(), place.range, C)?;
        let from = Arc::make_mut(doc.slides.get_mut(si).ok_or_else(|| bad(C, "no slide"))?);
        let mut thread = from.comments.remove(ti);
        thread.shape = place.shapes.first().copied();
        thread.range = range;
        if let Some((x, y)) = place.point {
            (thread.x, thread.y) = (x, y);
        }
        let into = Arc::make_mut(doc.slides.get_mut(to).ok_or_else(|| bad(C, "no slide"))?);
        // On its own slide it keeps its place in the slide's list.
        if to == si {
            into.comments.insert(ti.min(into.comments.len()), thread)
        } else {
            into.comments.push(thread)
        }
        Ok(())
    })?;
    ok()
}

/// One comment as the M23 convention reads it: `author` the principal (the file's author name for
/// a comment from a file), `name` the display name.
fn comment_json(c: &Comment, id: &str) -> Value {
    let author = if c.author_id.is_empty() { c.author.clone() } else { c.author_id.clone() };
    let mut out = json!({"id": id, "author": author, "name": c.author, "body": c.text, "created": c.date});
    if !c.mentions.is_empty()
        && let Some(map) = out.as_object_mut()
    {
        map.insert("mentions".into(), json!(c.mentions));
    }
    out
}

/// Every comment of the active deck as a `mirror` comments part is matched with (Kit UI protocol
/// UI-R8, `kition_kit::comments::reconcile_own`): `{threads: [{comments: [{id, author, name, body,
/// mentions?}]}]}`, ids as `comment.list` gives them (a modern comment's own id, which the `.pptx`
/// keeps), no anchors.
pub fn comments_listed(s: &Session) -> Result<Value> {
    let st = s.doc()?;
    let mut comments = Vec::new();
    for (si, slide) in st.doc.slides.iter().enumerate() {
        for (ti, c) in slide.comments.iter().enumerate() {
            let id = thread_id(c, si, ti);
            comments.push(comment_json(c, &head_id(c, &id)));
            for (ri, r) in c.replies.iter().enumerate() {
                comments.push(comment_json(r, &reply_id(r, &id, ri)));
            }
        }
    }
    Ok(json!({"threads": [{"comments": comments}]}))
}

/// The id `comment.list` gives a thread's first comment.
fn head_id(c: &Comment, thread: &str) -> String {
    if c.head.is_empty() { format!("{thread}:0") } else { c.head.clone() }
}

/// The id `comment.list` gives reply `ri` of thread `thread`.
fn reply_id(r: &Comment, thread: &str, ri: usize) -> String {
    if r.id.is_empty() { format!("{thread}:{}", ri + 1) } else { r.id.clone() }
}

/// Gives the comments of `doc` what a `mirror` comments part gives back (`restorations`, by the
/// ids [`comments_listed`] gives): an author's principal, and the people a comment mentions by
/// their user ids. Answers whether anything changed.
pub fn give_back_comments(doc: &mut kition_slide_model::SlideFile, restorations: &[kdm_model::kition_kit::comments::Restoration]) -> bool {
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
    let mut changed = false;
    for si in 0..doc.slides.len() {
        let named = doc.slides[si].comments.iter().enumerate().any(|(ti, c)| {
            let id = thread_id(c, si, ti);
            by_id.contains_key(head_id(c, &id).as_str())
                || c.replies.iter().enumerate().any(|(ri, r)| by_id.contains_key(reply_id(r, &id, ri).as_str()))
        });
        if !named {
            continue;
        }
        let slide = Arc::make_mut(&mut doc.slides[si]);
        for (ti, c) in slide.comments.iter_mut().enumerate() {
            let id = thread_id(c, si, ti);
            let head = head_id(c, &id);
            changed |= give(c, &head);
            for (ri, r) in c.replies.iter_mut().enumerate() {
                let key = reply_id(r, &id, ri);
                changed |= give(r, &key);
            }
        }
    }
    changed
}

/// Whether `c` was written by principal `author` (or, for a comment from a file, by that name).
fn by(c: &Comment, author: &str) -> bool {
    if c.author_id.is_empty() { c.author == author } else { c.author_id == author }
}

/// Every slide's comment threads in deck order, oldest first per slide, with their anchors
/// (KitCommon CM-C3: the shape's tool id when on a shape, the slide's index from 0 as `page`, the
/// point on the slide in points, the label "Slide n", and the shape's frame on the slide), whether
/// they are resolved, and their comments. `resolved` keeps the threads in that state; `author` the
/// threads that principal wrote in.
fn list(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "comment.list";
    let resolved = match p.get("resolved").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(C, format!("`resolved` is {v}: true or false")))?),
    };
    let author = match p.get("author").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_str().ok_or_else(|| bad(C, format!("`author` is {v}: a principal, as a string")))?.to_owned()),
    };
    let st = s.doc()?;
    let mut out = Vec::new();
    for (si, slide) in st.doc.slides.iter().enumerate() {
        for (ti, c) in slide.comments.iter().enumerate() {
            if resolved.is_some_and(|resolved| resolved != c.resolved) {
                continue;
            }
            if let Some(author) = &author
                && !by(c, author)
                && !c.replies.iter().any(|r| by(r, author))
            {
                continue;
            }
            let id = thread_id(c, si, ti);
            let shape = c.shape.and_then(|id| kition_slide_model::find_shape(&slide.shapes, id));
            let mut anchor = json!({"page": si.to_string(), "point": {"x": c.x, "y": c.y}, "label": format!("Slide {}", si + 1)});
            if let (Some(sh), Some(map)) = (shape, anchor.as_object_mut()) {
                map.insert("ids".into(), json!([super::inspect::shape_tool_id(sh)]));
                // Its box where it is drawn (a placeholder's inherited one too).
                let x = sh.xfrm.unwrap_or_else(|| {
                    kition_slide_model::resolve::Ctx::for_slide(&st.doc, slide).map(|c| kition_slide_model::resolve::xfrm(&c, sh)).unwrap_or_default()
                });
                map.insert("frame".into(), super::inspect::frame_json(&x));
                // On text: the range of the shape's text and what it holds now.
                if let Some(range) = c.range {
                    let quote: String = sh
                        .text
                        .as_ref()
                        .map(comment_text)
                        .unwrap_or_default()
                        .chars()
                        .skip(range.start)
                        .take((range.end - range.start).min(500))
                        .collect();
                    map.insert("range".into(), json!({"start": range.start, "end": range.end}));
                    map.insert("quote".into(), json!(quote));
                }
            }
            let mut comments = vec![comment_json(c, &head_id(c, &id))];
            for (ri, r) in c.replies.iter().enumerate() {
                comments.push(comment_json(r, &reply_id(r, &id, ri)));
            }
            out.push(json!({"id": id, "anchor": anchor, "resolved": c.resolved, "comments": comments}));
        }
    }
    Ok(Value::Array(out))
}

/// Shows thread `ti` of slide `si`: goes to its slide and selects its shape when it is on one that
/// is there (not undoable, as `slide.go`); answers the thread's id and its slide's index from 0.
fn show_thread(s: &mut Session, si: usize, ti: usize) -> Result<Value> {
    let (id, shape, text) = {
        let st = s.doc()?;
        let slide = st.doc.slides.get(si).ok_or(crate::EngineError::NoDocument)?;
        let c = slide.comments.get(ti).ok_or_else(|| bad("comment.goto", "no such comment"))?;
        let shape = c.shape.and_then(|id| kition_slide_model::find_shape(&slide.shapes, id));
        // A thread on text selects its text (for a person who may only comment too: they select
        // text, and the slide refuses their edits).
        let text = shape.zip(c.range).and_then(|(sh, range)| {
            let body = sh.text.as_ref()?;
            Some(crate::TextSel { shape: sh.id, anchor: position(body, range.start), caret: position(body, range.end), cell: None, notes: false })
        });
        (thread_id(c, si, ti), shape.map(|sh| sh.id), text)
    };
    s.select(|doc, sel| {
        sel.target = crate::Target::Slides;
        sel.slide = si;
        sel.slides = doc.slides.get(si).map(|x| vec![x.id]).unwrap_or_default();
        sel.shapes = shape.into_iter().collect();
        sel.text = text;
        sel.cells = None;
    })?;
    Ok(json!({"id": id, "page": si.to_string()}))
}

fn goto(s: &mut Session, p: &Value) -> Result<Value> {
    let (si, ti) = find_thread(s, p, "comment.goto")?;
    show_thread(s, si, ti)
}

/// `comment.next` / `comment.previous`: from thread `id` (or, without it, from the current slide)
/// to the next or previous thread in deck order, wrapping; null when the deck has none.
fn step(s: &mut Session, p: &Value, forward: bool) -> Result<Value> {
    let cmd = if forward { "comment.next" } else { "comment.previous" };
    let st = s.doc()?;
    let all: Vec<(usize, usize)> =
        st.doc.slides.iter().enumerate().flat_map(|(si, slide)| (0..slide.comments.len()).map(move |ti| (si, ti))).collect();
    if all.is_empty() {
        return Ok(Value::Null);
    }
    let n = all.len();
    let at = if p.get("id").is_some_and(|v| !v.is_null()) {
        let here = find_thread(s, p, cmd)?;
        let k = all.iter().position(|t| *t == here).unwrap_or(0);
        if forward { (k + 1) % n } else { (k + n - 1) % n }
    } else {
        let current = st.selection.slide;
        if forward {
            all.iter().position(|(si, _)| *si >= current).unwrap_or(0)
        } else {
            all.iter().rposition(|(si, _)| *si <= current).unwrap_or(n - 1)
        }
    };
    let (si, ti) = all[at];
    show_thread(s, si, ti)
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
