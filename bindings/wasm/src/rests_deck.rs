//! What the deck-level writes rest on: file and history, slides, sections,
//! design, masters, transitions, animations, comments and the show, as the independent reading of
//! their handlers found it (`tests/declarations_independent/rests_{a,e}.rs`).
//!
//! [`settle`] runs last in `under` and states each object's premise whole: the fields the handler
//! reads or replaces, and its position only when the call names it by place (`index`, `at`,
//! `onSlide`, `slide`) or the handler reads where it is. An object it names only to act on (an
//! animation's or a comment's shape) is held to exist; an object the guard would otherwise hold
//! whole only because the call mentions it is narrowed to what is read.

use std::collections::{BTreeSet, HashMap};

use super::*;
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::text::Autofit;
use kition_slide_model::{Layout, LayoutType, Master, Shape, ShapeId, ShapeKind, Slide, SlideId};

/// One object's premise as it is being gathered: fields and positions, `None` for every one.
struct Hold {
    id: String,
    fields: Option<BTreeSet<String>>,
    positions: Option<BTreeSet<String>>,
    identities: BTreeMap<String, String>,
}

#[derive(Default)]
struct Holds {
    items: Vec<Hold>,
    /// Where each object's hold is in `items`: a deck-wide command holds every shape of the deck.
    at: HashMap<String, usize>,
    orders: Vec<kition_kit::RelativeOrder>,
}

impl Holds {
    fn entry(&mut self, id: &str, change: impl FnOnce(&mut Hold)) {
        let at = match self.at.get(id) {
            Some(at) => *at,
            None => {
                let at = self.items.len();
                self.items.push(Hold {
                    id: id.to_owned(),
                    fields: Some(BTreeSet::new()),
                    positions: Some(BTreeSet::new()),
                    identities: BTreeMap::new(),
                });
                self.at.insert(id.to_owned(), at);
                at
            }
        };
        if let Some(hold) = self.items.get_mut(at) {
            change(hold);
        }
    }

    /// The object exists and the call reads `paths` of it (none: only that it is there).
    fn read(&mut self, id: &str, paths: &[&str]) {
        self.read_owned(id, paths.iter().map(|path| (*path).to_owned()));
    }

    fn read_owned(&mut self, id: &str, paths: impl IntoIterator<Item = String>) {
        self.entry(id, |hold| {
            if let Some(fields) = hold.fields.as_mut() {
                fields.extend(paths);
            }
        });
    }

    /// Every field of the object.
    fn whole(&mut self, id: &str) {
        self.entry(id, |hold| hold.fields = None);
    }

    /// Where the object is matters (it is named by place, or its place is read).
    fn placed(&mut self, id: &str) {
        self.entry(id, |hold| hold.positions = None);
    }

    fn position(&mut self, id: &str, name: &str) {
        self.entry(id, |hold| {
            if let Some(positions) = hold.positions.as_mut() {
                positions.insert(name.to_owned());
            }
        });
    }

    /// List membership and order, without holding each member's descendant content.
    fn order(&mut self, parent: &str, field: &str, objects: Vec<Value>) {
        if !objects.is_empty() {
            self.orders.push(kition_kit::RelativeOrder { parent: json!(parent), field: field.into(), objects });
        }
    }

    /// The premises, in place of every one gathered before for the command.
    fn apply(self, found: &mut kition_kit::Under) {
        found.premises.clear();
        found.orders.extend(self.orders);
        for hold in self.items {
            let mut premise = kition_kit::Premise::on(hold.id.as_str());
            if let Some(fields) = hold.fields {
                premise = premise.fields(fields);
            }
            if let Some(positions) = hold.positions {
                premise = premise.positions(positions);
            }
            premise.identities = hold.identities;
            found.premises.push(premise);
        }
    }
}

const ROOT: &str = "slide-file";

fn slide_id(slide: &Slide) -> String {
    format!("slide:{}", slide.id.0)
}

fn index(params: &Value, key: &str) -> Option<usize> {
    params.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok())
}

fn given(params: &Value, key: &str) -> bool {
    params.get(key).is_some_and(|value| !value.is_null())
}

/// The slide `onSlide` names (from 1), if the call names one.
fn on_slide(params: &Value) -> Option<usize> {
    index(params, ON_SLIDE).and_then(|n| n.checked_sub(1))
}

/// The slides a slide command acts on: those `ids` or `id` name (by id, wherever they are); else
/// (when `selected`) the selected slides; else the current slide, which `onSlide` sets. Whether
/// they are named by place.
fn slides_of(state: &DocState, params: &Value, selected: bool) -> (Vec<usize>, bool) {
    let named: Vec<&Value> = match (params.get("ids"), params.get("id")) {
        (Some(Value::Array(ids)), _) if !ids.is_empty() => ids.iter().collect(),
        (_, Some(id)) if !id.is_null() => vec![id],
        _ => Vec::new(),
    };
    if !named.is_empty() {
        let mut at: Vec<usize> = named.into_iter().filter_map(cmd::slide_id_of).filter_map(|id| state.doc.slide_index(id)).collect();
        at.sort_unstable();
        return (at, false);
    }
    if let Some(at) = on_slide(params) {
        return (vec![at], true);
    }
    let mut chosen: Vec<usize> =
        if selected { state.selection.slides.iter().filter_map(|id| state.doc.slide_index(*id)).collect() } else { Vec::new() };
    chosen.sort_unstable();
    if chosen.is_empty() {
        chosen.push(state.selection.slide);
    }
    (chosen, false)
}

/// The place of the section `id` names (`section:<identity>`).
fn section_named(deck: &SlideFile, params: &Value) -> Option<usize> {
    let identity = params.get("id")?.as_str()?.strip_prefix("section:")?;
    deck.sections.iter().position(|section| !section.identity.is_empty() && section.identity == identity)
}

/// The section at `at` by its tool id (`section:<identity>`); `None` without an identity.
fn section_id(deck: &SlideFile, at: usize) -> Option<String> {
    deck.sections.get(at).filter(|section| !section.identity.is_empty()).map(|section| format!("section:{}", section.identity))
}

/// `fields` of the section at `at` (its `name`, its member `slides`); the slide file's section
/// list when it has no identity.
fn section(deck: &SlideFile, at: usize, fields: &[&str], holds: &mut Holds) {
    match section_id(deck, at) {
        Some(id) => holds.read(&id, fields),
        None => holds.read(ROOT, &["sections"]),
    }
}

/// Where the section at `at` starts: its first member (its entry `slides.<slide tool id>`) and
/// with `placed`, where the section is (an index locates it); all its members when it has none.
fn section_start(deck: &SlideFile, at: usize, placed: bool, holds: &mut Holds) {
    let Some(id) = section_id(deck, at) else { return holds.read(ROOT, &["sections"]) };
    match deck.sections.get(at).and_then(|section| section.slides.first()) {
        Some(first) => holds.read_owned(&id, [format!("slides.slide:{}", first.0)]),
        None => holds.read(&id, &["slides"]),
    }
    if placed {
        holds.placed(&id);
    }
}

/// Every section's members, or the section list when there are none: where slides are placed
/// and taken (the names are not read).
fn memberships(deck: &SlideFile, holds: &mut Holds) {
    if deck.sections.is_empty() {
        holds.read(ROOT, &["sections"]);
    } else {
        for at in 0..deck.sections.len() {
            section(deck, at, &["slides"], holds);
        }
    }
}

/// A slide that goes or is copied whole: every field of it, its shapes and its comment threads.
fn whole_slide(slide: &Slide, placed: bool, holds: &mut Holds) {
    let id = slide_id(slide);
    holds.whole(&id);
    if placed {
        holds.placed(&id);
    }
    kition_slide_model::walk(&slide.shapes, &mut |shape, _| holds.whole(&cmd::inspect::shape_tool_id(shape)));
    for thread in &slide.comments {
        holds.whole(&thread.id);
    }
}

/// The media a slide's shapes draw from (a picture's image, a clip and its poster).
fn media_of(state: &DocState, slide: &Slide, holds: &mut Holds) {
    let Some(session) = state.kdm() else { return };
    let ids = session.model().ids();
    let mut media = Vec::new();
    kition_slide_model::walk(&slide.shapes, &mut |shape, _| match &shape.kind {
        ShapeKind::Picture { fill } => media.push(kition_slide_model::style::picture_media(fill)),
        ShapeKind::Media(clip) => {
            media.push(clip.media);
            media.extend(clip.poster);
        }
        _ => {}
    });
    for item in media {
        if let Some(object) = ids.media.object(item) {
            holds.read(object.as_str(), &[]);
        }
    }
}

type Object = kition_kit::kdm::ObjectId;

fn master_object(state: &DocState, master: &Master) -> Option<Object> {
    state.kdm().and_then(|session| session.model().ids().masters.object(master.id).cloned())
}

fn layout_object(state: &DocState, layout: &Layout) -> Option<Object> {
    state.kdm().and_then(|session| session.model().ids().layouts.object(layout.id).cloned())
}

/// A layout's or master's shape, by the object that holds it.
fn part_shape(state: &DocState, owner: Option<&Object>, shape: &Shape) -> Option<String> {
    state.kdm()?.model().ids().shape(owner?, shape.id).map(|id| id.as_str().to_owned())
}

/// The master placeholder a layout placeholder takes its text from, and the master's text styles:
/// what a placeholder copied from `layout` is fitted with.
fn master_parents(state: &DocState, master: &Master, layout: &Layout, holds: &mut Holds) {
    let master_id = master_object(state, master);
    let ctx = Ctx::for_layout(&state.doc, master, layout);
    let mut text = false;
    for shape in layout.shapes.iter().filter(|shape| shape.ph.as_ref().is_some_and(|ph| !ph.kind.is_footer_kind())) {
        text = true;
        if let (_, Some(parent)) = resolve::parents(&ctx, shape)
            && let Some(id) = part_shape(state, master_id.as_ref(), parent)
        {
            holds.read(&id, &["text.props"]);
        }
    }
    if text {
        if let Some(id) = &master_id {
            holds.read(id.as_str(), &["listStyles", "theme.fonts"]);
        }
        holds.read(ROOT, &["defaultTextStyle"]);
    }
}

/// A layout a slide is made from or put on: its shape list, its placeholders (copied: name, kind,
/// and what they are fitted with), their master placeholders and the master's text styles.
fn page_style(state: &DocState, params: &Value, master: &Master, holds: &mut Holds) {
    if given(params, "page") {
        holds.read(ROOT, &["props.slideSize", "props.firstSlideNumber"]);
        if let Some(object) = master_object(state, master) {
            holds.read(object.as_str(), &["theme", "colorMap"]);
        }
    }
}

fn made_from(state: &DocState, master: &Master, layout: &Layout, holds: &mut Holds) {
    let Some(object) = layout_object(state, layout) else { return };
    holds.read(object.as_str(), &["~shapeCount"]);
    holds.order(
        object.as_str(),
        "shapes",
        layout.shapes.iter().filter_map(|shape| part_shape(state, Some(&object), shape).map(Value::String)).collect(),
    );
    for shape in &layout.shapes {
        let Some(id) = part_shape(state, Some(&object), shape) else { continue };
        // The predicate is read even when the shape is no longer a placeholder.
        holds.read(&id, &["placeholder"]);
        let Some(ph) = shape.ph.as_ref() else { continue };
        if ph.kind.is_footer_kind() {
            holds.read(&id, &["placeholder"]);
        } else {
            holds.read(&id, &["text.props", "placeholder", "style", "name", "frame"]);
        }
    }
    master_parents(state, master, layout, holds);
}

/// What a new slide of `layout` reads to show the footers the deck shows: which those are, and the
/// layout's placeholders they are placed from.
fn footers_shown(state: &DocState, layout: &Layout, holds: &mut Holds) {
    use kition_slide_model::PhType;
    holds.read(ROOT, &["headerFooter"]);
    let hf = &state.doc.header_footer;
    let object = layout_object(state, layout);
    if let Some(object) = object.as_ref().filter(|_| hf.hide_on_title) {
        holds.read(object.as_str(), &["props.kind"]);
        if layout.kind == kition_slide_model::LayoutType::Title {
            return;
        }
    }
    for (kind, shown) in [(PhType::Date, hf.date), (PhType::Footer, hf.footer), (PhType::SlideNum, hf.slide_number)] {
        if let Some(shape) = layout.shapes.iter().find(|shape| shown && shape.ph_type() == Some(kind))
            && let Some(id) = part_shape(state, object.as_ref(), shape)
        {
            holds.read(&id, &["placeholder", "name"]);
        }
    }
}

/// What [`cmd::slide::find_layout`] reads of the master's layouts: nothing for `layout:<identity>`; for
/// a layout type, the kinds up to the first layout of it (every kind when none is).
fn looked_up(state: &DocState, key: &Value, master: usize, found: Option<kition_slide_model::LayoutId>, holds: &mut Holds) {
    let Some(text) = key.as_str() else { return };
    if text.starts_with("layout:") {
        return;
    }
    if !cmd::slide::LAYOUT_WORDS.contains(&text) {
        return;
    }
    let Some(m) = state.doc.masters.get(master).or(state.doc.masters.first()) else { return };
    let matched = m.layouts.iter().position(|layout| Some(layout.id) == found);
    for (at, layout) in m.layouts.iter().enumerate() {
        if matched.is_some_and(|matched| at > matched) {
            break;
        }
        if let Some(object) = layout_object(state, layout) {
            holds.read(object.as_str(), &["props.kind"]);
        }
    }
}

/// The (master, layout) places a master command's `layout` names (its id or type), holding what
/// the lookup reads; `None` when it is not given or names no layout.
fn layout_named(state: &DocState, params: &Value, holds: &mut Holds) -> Option<(usize, usize)> {
    let key = params.get("layout").filter(|v| !v.is_null())?;
    let deck = &state.doc;
    // A layout type is looked up in the master the command edits (as `master_index` finds it).
    let typed = key.as_str().is_some_and(|text| cmd::slide::LAYOUT_WORDS.contains(&text));
    let master = match state.selection.target {
        Target::Master { master } | Target::Layout { master, .. } => master,
        Target::Slides => {
            let slide = deck.slides.get(state.selection.slide);
            if typed && let Some(slide) = slide {
                holds.read(&slide_id(slide), &["layout"]);
            }
            master_of(deck, slide)
        }
    };
    let found = cmd::slide::find_layout(deck, key, master);
    looked_up(state, key, master, found, holds);
    let id = found?;
    deck.masters.iter().enumerate().find_map(|(mi, m)| m.layouts.iter().position(|l| l.id == id).map(|li| (mi, li)))
}

/// What [`kition_slide_model::defaults::layout_of_kind`] reads: the first master's layout kinds up
/// to the first of `kind`.
fn by_kind(state: &DocState, kind: LayoutType, holds: &mut Holds) {
    let Some(m) = state.doc.masters.first() else { return };
    for layout in &m.layouts {
        if let Some(object) = layout_object(state, layout) {
            holds.read(object.as_str(), &["props.kind"]);
        }
        if layout.kind == kind {
            break;
        }
    }
}

fn master_of(deck: &SlideFile, slide: Option<&std::sync::Arc<Slide>>) -> usize {
    slide.and_then(|slide| deck.masters.iter().position(|master| master.layout(slide.layout).is_some())).unwrap_or(0)
}

/// The master a design command edits: the one Slide Master view shows, else the current slide's
/// (whose layout says which).
fn design_master(state: &DocState, holds: &mut Holds) -> Option<usize> {
    match state.selection.target {
        Target::Master { master } | Target::Layout { master, .. } => Some(master),
        Target::Slides => {
            let slide = state.doc.slides.get(state.selection.slide);
            if let Some(slide) = slide {
                holds.read(&slide_id(slide), &["layout"]);
            }
            Some(master_of(&state.doc, slide))
        }
    }
}

/// Whether autofit refits the placeholder from its text and frame (shrink on overflow).
fn shrinks(ctx: &Ctx<'_>, shape: &Shape) -> bool {
    shape.ph.is_some() && matches!(resolve::body(ctx, shape).autofit, Some(Autofit::Shrink { .. }))
}

/// The placeholders a refit after `master` changed recomputes: their text, and their own frame.
fn refits(state: &DocState, master: usize, holds: &mut Holds) {
    let deck = &state.doc;
    let Some(m) = deck.masters.get(master) else { return };
    for slide in deck.slides.iter().filter(|slide| m.layout(slide.layout).is_some()) {
        let Some(ctx) = Ctx::for_slide(deck, slide) else { continue };
        for shape in slide.shapes.iter().filter(|shape| shrinks(&ctx, shape)) {
            let id = cmd::inspect::shape_tool_id(shape);
            holds.read(&id, &["text"]);
            if shape.xfrm.is_some() {
                holds.read(&id, &["frame"]);
            }
        }
    }
    let master_id = master_object(state, m);
    let ctx = Ctx::for_master(deck, m);
    for shape in m.shapes.iter().filter(|shape| shrinks(&ctx, shape)) {
        if let Some(id) = part_shape(state, master_id.as_ref(), shape) {
            holds.read(&id, if shape.xfrm.is_some() { &["text", "frame"] } else { &["text"] });
        }
    }
    for layout in &m.layouts {
        let object = layout_object(state, layout);
        let ctx = Ctx::for_layout(deck, m, layout);
        for shape in layout.shapes.iter().filter(|shape| shrinks(&ctx, shape)) {
            if let Some(id) = part_shape(state, object.as_ref(), shape) {
                holds.read(&id, if shape.xfrm.is_some() { &["text", "frame"] } else { &["text"] });
            }
        }
    }
}

/// The shapes a command acts on, as animation and comment commands name them: `ids`/`id` (tool
/// ids make their slide current; numbers are on the current slide or `onSlide`), else the
/// selection. The slide, whether it is named by place, and whether the shapes were named.
fn named_shapes(doc: &SlideDocument, state: &DocState, params: &Value, key: &[&str]) -> Result<(usize, bool, Vec<ShapeId>, bool), String> {
    let mut local = params.clone();
    let implied = doc.session.take_tool_ids(&mut local).map_err(command_failure)?;
    let explicit = on_slide(params);
    let slide = implied.or(explicit).unwrap_or(state.selection.slide);
    let number = |value: &Value| value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse().ok())).and_then(|n| u32::try_from(n).ok());
    for key in key {
        if let Some(value) = local.get(*key).filter(|value| !value.is_null()) {
            let values = value.as_array().cloned().unwrap_or_else(|| vec![value.clone()]);
            return Ok((slide, explicit.is_some(), values.iter().filter_map(number).map(ShapeId).collect(), true));
        }
    }
    Ok((slide, explicit.is_some(), state.selection.shapes.clone(), false))
}

/// A shape named only to act on: it is there (and, named by its number on a slide, still that
/// number there).
fn acted_on(shape: &Shape, addressed: bool, holds: &mut Holds) {
    let id = cmd::inspect::shape_tool_id(shape);
    holds.read(&id, &[]);
    if addressed {
        holds.position(&id, "address");
    }
}

/// A thread put on words of `shape` (`anchor.range`, counted in the shape's text) is on those words
/// only while the text is the one they were counted in.
fn on_words(shape: &Shape, params: &Value, holds: &mut Holds) {
    if params.get("anchor").is_some_and(|anchor| given(anchor, "range")) {
        holds.read(&cmd::inspect::shape_tool_id(shape), &["text.paragraphs"]);
    }
}

pub(super) fn settle(doc: &SlideDocument, command: &str, params: &Value, found: &mut kition_kit::Under) -> Result<(), String> {
    let Some(_) = doc.pres() else { return Ok(()) };
    let state = doc.state()?;
    let deck = &state.doc;
    let mut holds = Holds::default();
    match command {
        "file.new" | "file.open" | "file.openBytes" | "file.recovery.open" | "file.revert" => {
            holds.whole(ROOT);
            holds.placed(ROOT);
        }
        // Closing discards the session; it reads or replaces no saved content.
        "file.close" => {}
        // A step back or forward puts the deck as the step had it: everything since it is read.
        "edit.undo" | "edit.redo" => {
            let steps = if command == "edit.undo" { &state.history.undo } else { &state.history.redo };
            if steps.is_empty() {
                return Ok(());
            }
            holds.whole(ROOT);
            holds.placed(ROOT);
        }
        "file.properties" => {
            // Without `set` it only reads; with it, the metadata fields it names are replaced.
            for (key, value) in params.get("set").and_then(Value::as_object).into_iter().flatten() {
                if value.is_string() && cmd::file::METADATA.contains(&key.as_str()) {
                    holds.read_owned(ROOT, [format!("properties.{key}")]);
                }
            }
            if holds.items.is_empty() {
                return Ok(());
            }
        }
        "slide.new" => {
            let current = deck.slides.get(state.selection.slide);
            if let Some(slide) = current {
                holds.read(&slide_id(slide), &["layout"]);
            }
            let master = master_of(deck, current);
            let layout = match params.get("layout") {
                Some(key) => {
                    let chosen = cmd::slide::find_layout(deck, key, master);
                    looked_up(state, key, master, chosen, &mut holds);
                    chosen
                }
                None => {
                    let layout = current.and_then(|slide| deck.layout(slide.layout));
                    if let Some(object) = layout.and_then(|(_, layout)| layout_object(state, layout)) {
                        holds.read(object.as_str(), &["props.kind"]);
                    }
                    match layout {
                        Some((_, layout)) if layout.kind != LayoutType::Title => Some(layout.id),
                        _ => {
                            by_kind(state, LayoutType::TitleAndContent, &mut holds);
                            kition_slide_model::defaults::layout_of_kind(deck, LayoutType::TitleAndContent).or(current.map(|slide| slide.layout))
                        }
                    }
                }
            };
            if let Some((m, layout)) = layout.and_then(|layout| deck.layout(layout)) {
                if let Some(object) = master_object(state, m) {
                    holds.read(object.as_str(), &["~layoutCount"]);
                    holds.order(
                        object.as_str(),
                        "layouts",
                        m.layouts.iter().filter_map(|layout| layout_object(state, layout).map(|id| json!(id.as_str()))).collect(),
                    );
                }
                page_style(state, params, m, &mut holds);
                made_from(state, m, layout, &mut holds);
                footers_shown(state, layout, &mut holds);
            }
            // The slide before an insertion place: its section is the new slide's.
            if let Some(at) = index(params, "at").and_then(|at| at.checked_sub(1)).map(|at| at.min(deck.slides.len()))
                && let Some(before) = at.checked_sub(1).and_then(|at| deck.slides.get(at))
            {
                holds.placed(&slide_id(before));
            }
            memberships(deck, &mut holds);
        }
        "slide.fromOutline" => {
            by_kind(state, LayoutType::TitleAndContent, &mut holds);
            if let Some((m, layout)) =
                kition_slide_model::defaults::layout_of_kind(deck, LayoutType::TitleAndContent).and_then(|layout| deck.layout(layout))
            {
                if let Some(object) = master_object(state, m) {
                    holds.read(object.as_str(), &["layouts"]);
                }
                made_from(state, m, layout, &mut holds);
                footers_shown(state, layout, &mut holds);
            }
        }
        "slide.duplicate" => {
            let (at, placed) = slides_of(state, params, true);
            let mut copied = false;
            for slide in at.iter().filter_map(|at| deck.slides.get(*at)) {
                whole_slide(slide, placed, &mut holds);
                media_of(state, slide, &mut holds);
                // The copies' placeholders are fitted against what they inherit.
                let Some(ctx) = Ctx::for_slide(deck, slide) else { continue };
                let layout = ctx.layout.and_then(|layout| layout_object(state, layout));
                let master = master_object(state, ctx.master);
                for shape in slide.shapes.iter().filter(|shape| shape.ph.is_some()) {
                    copied = true;
                    let (lp, mp) = resolve::parents(&ctx, shape);
                    if let Some(id) = lp.and_then(|parent| part_shape(state, layout.as_ref(), parent)) {
                        holds.read(&id, &["text.props", "style", "frame"]);
                    }
                    if let Some(id) = mp.and_then(|parent| part_shape(state, master.as_ref(), parent)) {
                        holds.read(&id, &["text.props"]);
                    }
                }
                if copied {
                    if let Some(master) = &master {
                        holds.read(master.as_str(), &["listStyles", "theme.fonts"]);
                    }
                    holds.read(ROOT, &["defaultTextStyle"]);
                }
            }
            memberships(deck, &mut holds);
        }
        "slide.delete" => {
            let (at, placed) = slides_of(state, params, true);
            for slide in at.iter().filter_map(|at| deck.slides.get(*at)) {
                whole_slide(slide, placed, &mut holds);
            }
            memberships(deck, &mut holds);
        }
        // The slides moved, each read wherever it is, and the slide that stays at `to` (from 1;
        // the moved ones go before it, into its neighbour's section).
        "slide.move" => {
            let (at, _) = slides_of(state, params, true);
            let moving: Vec<SlideId> = at.iter().filter_map(|at| deck.slides.get(*at)).map(|slide| slide.id).collect();
            for slide in deck.slides.iter().filter(|slide| moving.contains(&slide.id)) {
                holds.read(&slide_id(slide), &[]);
            }
            // The slide that stays at `to`, or after the last of them the last that stays.
            let staying: Vec<&Slide> = deck.slides.iter().filter(|slide| !moving.contains(&slide.id)).map(|slide| slide.as_ref()).collect();
            if let Some(to) = index(params, "to").and_then(|to| to.checked_sub(1))
                && let Some(slide) = staying.get(to).or(staying.last())
            {
                holds.read(&slide_id(slide), &[]);
                holds.placed(&slide_id(slide));
            }
            memberships(deck, &mut holds);
        }
        "slide.hide" | "slide.notes" | "slide.rename" | "transition.set" | "transition.options" | "transition.sound" | "transition.timing"
        | "animation.clear" => {
            let path = match command {
                "slide.hide" => "props.hidden",
                "slide.notes" => "notesBody",
                "slide.rename" => "props.name",
                "animation.clear" => "animations",
                _ => "transition",
            };
            let (at, placed) = slides_of(state, params, command == "slide.hide" || command.starts_with("transition."));
            for slide in at.iter().filter_map(|at| deck.slides.get(*at)) {
                holds.read(&slide_id(slide), &[path]);
                if placed {
                    holds.placed(&slide_id(slide));
                }
            }
        }
        "transition.applyAll" => {
            for slide in deck.slides.iter() {
                holds.read(&slide_id(slide), &["transition"]);
            }
            holds.read(ROOT, &["~slideOrder"]);
        }
        "slide.layout" | "slide.reset" => {
            let current = deck.slides.get(state.selection.slide);
            let (at, placed) = slides_of(state, params, command == "slide.layout");
            // A layout type is looked up in the master of the first slide given, not of the current one.
            let master = cmd::slide::layout_master(deck, &at, state.selection.slide);
            let mut after = None;
            let mut layout = None;
            if command == "slide.layout" {
                if let Some(slide) = current {
                    holds.read(&slide_id(slide), &["layout"]);
                }
                if let Some(key) = params.get("layout") {
                    layout = cmd::slide::find_layout(deck, key, master);
                    looked_up(state, key, master, layout, &mut holds);
                }
            }
            for (at, slide) in at.iter().filter_map(|at| Some((*at, deck.slides.get(*at)?))) {
                let id = slide_id(slide);
                shape_list(slide, &mut holds);
                if command == "slide.reset" {
                    holds.read(&id, &["background"]);
                    layout = Some(slide.layout);
                }
                if placed {
                    holds.placed(&id);
                }
                let paths: &[&str] = if command == "slide.reset" {
                    &["text", "effects", "fill", "geometry", "stroke", "placeholder", "frame"]
                } else {
                    &["text", "placeholder", "frame"]
                };
                for shape in slide.shapes.iter().filter(|shape| shape.ph.is_some()) {
                    let shape_id = cmd::inspect::shape_tool_id(shape);
                    holds.read(&shape_id, paths);
                    // Whether it is an empty one, which goes, or shows a picture.
                    if !cmd::slide::has_content(shape) {
                        holds.read(&shape_id, &["kind", "fill"]);
                    }
                }
                if let Some(layout) = layout {
                    laid_out_anew(state, slide, at, layout, &mut after, &mut holds);
                }
                if let Some((m, chosen)) = layout.and_then(|layout| deck.layout(layout)) {
                    if command == "slide.layout"
                        && let Some(object) = master_object(state, m)
                    {
                        holds.read(object.as_str(), &["layouts"]);
                    }
                    page_style(state, params, m, &mut holds);
                    made_from(state, m, chosen, &mut holds);
                }
            }
        }
        "section.add" => {
            let named = params.get("slide").and_then(cmd::slide_id_of).and_then(|id| deck.slide_index(id));
            let at = named.unwrap_or(state.selection.slide).min(deck.slides.len().saturating_sub(1));
            if deck.sections.is_empty() {
                holds.read(ROOT, &["sections"]);
            } else if let Some(slide) = deck.slides.get(at) {
                section_start(deck, deck.section_of(slide.id).unwrap_or(0), false, &mut holds);
            }
            // The boundary and its anchor locate the split; later slides keep their edits.
            if let Some(slide) = deck.slides.get(at) {
                holds.read(&slide_id(slide), &[]);
            }
        }
        "section.rename" => {
            if let Some(at) = section_named(deck, params) {
                section(deck, at, &["name"], &mut holds);
            }
        }
        "section.remove" => {
            let Some(at) = section_named(deck, params) else { return Ok(()) };
            match section_id(deck, at) {
                Some(id) => holds.whole(&id),
                None => holds.read(ROOT, &["sections"]),
            }
            if params.get("slides") == Some(&json!(true)) {
                if let Some(section) = deck.sections.get(at) {
                    for slide in deck.slides.iter().filter(|slide| section.slides.contains(&slide.id)) {
                        whole_slide(slide, false, &mut holds);
                    }
                }
            } else if let Some(before) = at.checked_sub(1) {
                section(deck, before, &["slides"], &mut holds);
            } else if deck.sections.len() > 1 {
                section(deck, at.saturating_add(1), &["slides"], &mut holds);
            }
        }
        "section.removeAll" => {
            holds.read(ROOT, &["sections"]);
            for at in 0..deck.sections.len() {
                if let Some(id) = section_id(deck, at) {
                    holds.whole(&id);
                }
            }
        }
        "section.move" => {
            let Some(from) = section_named(deck, params) else { return Ok(()) };
            let to = index(params, "to").and_then(|to| to.checked_sub(1)).unwrap_or(0).min(deck.sections.len().saturating_sub(1));
            let gap = if to >= from { to.saturating_add(1) } else { to };
            if gap >= deck.sections.len() {
                holds.read(ROOT, &["sections"]);
            } else {
                match section_id(deck, from) {
                    Some(id) => holds.whole(&id),
                    None => holds.read(ROOT, &["sections"]),
                }
                for at in gap.checked_sub(1).into_iter().chain(Some(gap)) {
                    section_start(deck, at, true, &mut holds);
                }
            }
        }
        "theme.set" | "theme.fonts" | "theme.colors" => {
            if command == "theme.colors" && !given(params, "name") && !given(params, "colors") {
                return Ok(());
            }
            let Some(master) = design_master(state, &mut holds) else { return Ok(()) };
            if let Some(object) = deck.masters.get(master).and_then(|m| master_object(state, m)) {
                match command {
                    "theme.set" => holds.read(object.as_str(), &["colorMap", "listStyles", "props.name", "theme"]),
                    "theme.fonts" => holds.read(object.as_str(), &["listStyles", "theme.fonts"]),
                    _ => holds.read(object.as_str(), &["theme.colors"]),
                }
            }
            if command != "theme.colors" {
                refits(state, master, &mut holds);
            }
        }
        // The deck's embedded fonts are read (a face embedded already is left) and replaced whole.
        "font.embed" => holds.read(ROOT, &["embeddedFonts"]),
        "slide.background" => background(state, params, &mut holds),
        "slide.hideBackgroundGraphics" => {
            let (at, placed) = slides_of(state, params, false);
            for slide in at.iter().filter_map(|at| deck.slides.get(*at)) {
                holds.read(&slide_id(slide), &["props.showMasterShapes"]);
                if placed {
                    holds.placed(&slide_id(slide));
                }
            }
        }
        "slide.size" => slide_size(state, params, &mut holds),
        "slide.headerFooter" => header_footer(state, params, &mut holds),
        "master.insertLayout" => {
            let Some(master) = design_master(state, &mut holds) else { return Ok(()) };
            let Some(m) = deck.masters.get(master) else { return Ok(()) };
            if let Target::Layout { layout, .. } = state.selection.target
                && let Some(object) = m.layouts.get(layout).and_then(|layout| layout_object(state, layout))
            {
                holds.read(object.as_str(), &[]);
                holds.placed(object.as_str());
            }
            let object = master_object(state, m);
            if let Some(title) = m.shapes.iter().find(|shape| shape.ph_type() == Some(kition_slide_model::PhType::Title))
                && let Some(id) = part_shape(state, object.as_ref(), title)
            {
                // The copy takes every member of the title but its text.
                let fields: Vec<&str> = kdm_model::SHAPE_MEMBERS.iter().copied().chain(["name", "frame"]).collect();
                holds.read(&id, &fields);
            }
        }
        "master.renameLayout" | "master.deleteLayout" => {
            // `layout` names it; else the layout Slide Master view edits, else the current
            // slide's master's first.
            let named = layout_named(state, params, &mut holds);
            if named.is_none() && params.get("layout").is_some_and(|v| !v.is_null()) {
                return Ok(());
            }
            let (master, layout) = match (named, state.selection.target) {
                (Some(place), _) => place,
                (None, Target::Layout { master, layout }) => (master, layout),
                (None, _) => {
                    let slide = deck.slides.get(state.selection.slide);
                    if let Some(slide) = slide {
                        holds.read(&slide_id(slide), &["layout"]);
                    }
                    (master_of(deck, slide), 0)
                }
            };
            if let Some(object) = deck.masters.get(master).and_then(|m| m.layouts.get(layout)).and_then(|layout| layout_object(state, layout)) {
                if command == "master.renameLayout" {
                    holds.read(object.as_str(), &["props.name"]);
                } else {
                    holds.whole(object.as_str());
                }
                holds.placed(object.as_str());
            }
        }
        "master.insertPlaceholder" => {
            // `layout` names the layout (its id or type); without it, the layout Slide Master
            // view edits.
            let named = layout_named(state, params, &mut holds);
            let (master, layout) = match (named, state.selection.target) {
                (Some(place), _) => place,
                (None, Target::Layout { master, layout }) if params.get("layout").is_none_or(Value::is_null) => (master, layout),
                (None, _) => return Ok(()),
            };
            let Some(layout) = deck.masters.get(master).and_then(|m| m.layouts.get(layout)) else { return Ok(()) };
            let Some(object) = layout_object(state, layout) else { return Ok(()) };
            // Its number comes from the largest placeholder index, its name from the count.
            holds.read(object.as_str(), &["~shapeCount"]);
            for shape in &layout.shapes {
                if let Some(id) = part_shape(state, Some(&object), shape) {
                    holds.read(&id, &["placeholder"]);
                }
            }
            if !given(params, "frame") {
                holds.read(ROOT, &["props.slideSize"]);
            }
        }
        "animation.set"
        | "animation.add"
        | "animation.remove"
        | "animation.timing"
        | "animation.options"
        | "animation.sound"
        | "animation.painterApply"
        | "animation.move" => animations(doc, state, command, params, &mut holds)?,
        "comment.add" => {
            // The anchor: the slide `anchor.page` (else the one its shapes' tool ids name, else
            // the current one) and its shape `anchor.ids`; without an anchor, the first selected shape.
            let given = params.get("anchor").is_some_and(Value::is_object);
            let (page, ids) = crate::comment_anchor(deck, params);
            let (on, _, shapes, named) = named_shapes(doc, state, &json!({ "ids": ids }), &["ids"])?;
            // A shape named by its number on the slide `page` names is addressed there.
            let addressed =
                page.is_some() && ids.as_array().into_iter().flatten().any(|id| id.is_u64() || id.as_str().is_some_and(|t| t.parse::<u64>().is_ok()));
            let at = page.unwrap_or(on);
            if let Some(slide) = deck.slides.get(at) {
                holds.read(&slide_id(slide), &[]);
                let anchor = if named || !given { shapes.first().copied() } else { None };
                // cmd/review.rs (`add`) stores only the anchor identity. Its content and stack
                // position do not determine the comment; an addressed slide/shape still holds place.
                if let Some(shape) = anchor.and_then(|id| kition_slide_model::find_shape(&slide.shapes, id)) {
                    acted_on(shape, addressed, &mut holds);
                    on_words(shape, params, &mut holds);
                }
            }
        }
        "comment.move" => {
            comments(state, command, params, &mut holds);
            // The new place, as comment.add reads it; without `page` the thread's own slide.
            let (page, ids) = crate::comment_anchor(deck, params);
            let (on, _, shapes, _) = named_shapes(doc, state, &json!({ "ids": ids }), &["ids"])?;
            let own = params
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| id.strip_prefix(kition_kit::comments::THREAD))
                .and_then(|id| deck.slides.iter().position(|slide| slide.comments.iter().any(|comment| comment.id == id)));
            let named = !ids.is_null();
            let at = page.or(named.then_some(on)).or(own);
            if let Some(slide) = at.and_then(|at| deck.slides.get(at)) {
                holds.read(&slide_id(slide), &[]);
                if let Some(shape) = shapes.first().filter(|_| named).and_then(|id| kition_slide_model::find_shape(&slide.shapes, *id)) {
                    acted_on(shape, false, &mut holds);
                    on_words(shape, params, &mut holds);
                }
            }
        }
        "comment.reply" | "comment.edit" | "comment.delete" | "comment.resolve" => comments(state, command, params, &mut holds),
        "show.setup" => {
            // cmd/review.rs:425-450 replaces these members separately. The returned show
            // object is receipt data; unrelated settings do not determine the stored result.
            if let Some(kind) = params.get("kind").and_then(Value::as_str) {
                holds.read(ROOT, &["show.kind"]);
                if kind == "kiosk" {
                    holds.read(ROOT, &["show.loop"]);
                }
            }
            for (param, field) in [
                ("loop", "show.loop"),
                ("withoutNarration", "show.withoutNarration"),
                ("withoutAnimation", "show.withoutAnimation"),
                ("useTimings", "show.useTimings"),
                ("showMediaControls", "show.showMediaControls"),
            ] {
                if params.get(param).and_then(Value::as_bool).is_some() {
                    holds.read(ROOT, &[field]);
                }
            }
            if params.get("range").is_some() {
                holds.read(ROOT, &["show.range"]);
            }
            if let Some(show) = params.get("customShow") {
                // Chosen by its name, which one of the custom shows must have.
                holds.read(ROOT, if show.is_null() { &["show.customShow"] } else { &["show.customShow", "customShows"] });
            }
        }
        "show.customShow" => {
            holds.read(ROOT, &["customShows"]);
            if params.get("delete") != Some(&json!(true)) {
                // The slides by id, wherever they are.
                for id in params.get("slides").and_then(Value::as_array).into_iter().flatten().filter_map(cmd::slide_id_of) {
                    if let Some(slide) = deck.slides.iter().find(|slide| slide.id == id) {
                        holds.read(&slide_id(slide), &[]);
                    }
                }
            }
        }
        _ => return Ok(()),
    }
    holds.apply(found);
    Ok(())
}

fn background(state: &DocState, params: &Value, holds: &mut Holds) {
    let deck = &state.doc;
    // A picture is stored once: an existing media with its bytes is reused.
    if let Some(data) = params.get("picture").and_then(Value::as_str)
        && let Some(bytes) = cmd::base64_decode(data)
        && let Some(session) = state.kdm()
    {
        let ids = session.model().ids();
        for media in deck.media.iter().filter(|media| media.data.as_slice() == bytes.as_slice()) {
            if let Some(object) = ids.media.object(media.id) {
                holds.read(object.as_str(), &["blob"]);
            }
        }
    }
    match state.selection.target {
        Target::Master { master } => {
            if let Some(object) = deck.masters.get(master).and_then(|m| master_object(state, m)) {
                holds.read(object.as_str(), &["props.background"]);
            }
        }
        Target::Layout { master, layout } => {
            if let Some(object) = deck.masters.get(master).and_then(|m| m.layouts.get(layout)).and_then(|layout| layout_object(state, layout)) {
                holds.read(object.as_str(), &["props.background"]);
                holds.placed(object.as_str());
            }
        }
        Target::Slides if params.get("all") == Some(&json!(true)) => {
            if params.get("reset") != Some(&json!(true)) {
                for m in deck.masters.iter() {
                    if let Some(object) = master_object(state, m) {
                        holds.read(object.as_str(), &["props.background"]);
                    }
                    for layout in &m.layouts {
                        if let Some(object) = layout_object(state, layout) {
                            holds.read(object.as_str(), &["props.background"]);
                        }
                    }
                }
            }
            for slide in deck.slides.iter() {
                holds.read(&slide_id(slide), &["background"]);
            }
            holds.read(ROOT, &["~slideOrder"]);
        }
        Target::Slides => {
            let (at, placed) = slides_of(state, params, false);
            for slide in at.iter().filter_map(|at| deck.slides.get(*at)) {
                holds.read(&slide_id(slide), &["background"]);
                if placed {
                    holds.placed(&slide_id(slide));
                }
            }
        }
    }
}

fn slide_size(state: &DocState, params: &Value, holds: &mut Holds) {
    let deck = &state.doc;
    let scaled = params.get("scale").and_then(Value::as_str) != Some("none");
    holds.read(ROOT, &["props.slideSize"]);
    if scaled {
        holds.read(ROOT, &["~slideOrder"]);
    }
    for m in deck.masters.iter() {
        let master = master_object(state, m);
        if let Some(object) = &master {
            holds.read(object.as_str(), &["listStyles"]);
        }
        // Masters and layouts stretch to the new size; their shrinking placeholders refit.
        let ctx = Ctx::for_master(deck, m);
        for shape in &m.shapes {
            if let Some(id) = part_shape(state, master.as_ref(), shape) {
                stretched(&ctx, shape, &id, holds);
            }
        }
        for layout in &m.layouts {
            let object = layout_object(state, layout);
            let ctx = Ctx::for_layout(deck, m, layout);
            for shape in &layout.shapes {
                if let Some(id) = part_shape(state, object.as_ref(), shape) {
                    stretched(&ctx, shape, &id, holds);
                }
            }
        }
    }
    // Slides scale their own frames and run sizes by the mode; their placeholders refit.
    for slide in deck.slides.iter() {
        let Some(ctx) = Ctx::for_slide(deck, slide) else { continue };
        for shape in &slide.shapes {
            let id = cmd::inspect::shape_tool_id(shape);
            if shrinks(&ctx, shape) {
                holds.read(&id, &["text"]);
            }
            if scaled {
                if shape.xfrm.is_some() {
                    holds.read(&id, &["frame"]);
                }
                if shape.text.is_some() {
                    holds.read(&id, &["text"]);
                }
            }
        }
    }
}

fn stretched(ctx: &Ctx<'_>, shape: &Shape, id: &str, holds: &mut Holds) {
    if shape.xfrm.is_some() {
        holds.read(id, &["frame"]);
    }
    if shrinks(ctx, shape) {
        holds.read(id, &["text"]);
    }
}

/// The slide's layout, which shapes it has, their order and which of them are placeholders. A command
/// that changes placeholders alone leaves the other shapes as they are, so what else they hold is not
/// held; whether each one is a placeholder is, also of one that is none (it may have been one).
fn shape_list(slide: &Slide, holds: &mut Holds) {
    let id = slide_id(slide);
    holds.read(&id, &["layout", "~shapeCount"]);
    let shapes: Vec<String> = slide.shapes.iter().map(cmd::inspect::shape_tool_id).collect();
    for shape in &shapes {
        holds.read(shape, &["placeholder"]);
    }
    holds.order(&id, "shapes", shapes.into_iter().map(Value::String).collect());
}

/// What becomes of the placeholders of `slide`, the one `at`, that `layout` has no place for: empty ones
/// go, and those with content stay where the layout before has them. `after` is the deck the layouts
/// are tried on, one for all the slides of a command.
fn laid_out_anew(state: &DocState, slide: &Slide, at: usize, layout: kition_slide_model::LayoutId, after: &mut Option<SlideFile>, holds: &mut Holds) {
    if !slide.shapes.iter().any(|shape| shape.ph.is_some()) {
        return;
    }
    let after = after.get_or_insert_with(|| SlideFile::clone(&state.doc));
    if cmd::slide::apply_layout(after, at, layout).is_err() {
        return;
    }
    let Some(changed) = after.slides.get(at) else { return };
    let changed: HashMap<ShapeId, &Shape> = changed.shapes.iter().map(|shape| (shape.id, shape)).collect();
    let Some(ctx) = Ctx::for_slide(&state.doc, slide) else { return };
    for shape in slide.shapes.iter().filter(|shape| shape.ph.is_some()) {
        match changed.get(&shape.id) {
            None => holds.whole(&cmd::inspect::shape_tool_id(shape)),
            Some(left) if shape.xfrm.is_none() && left.xfrm.is_some() => inherited_frame(state, &ctx, shape, holds),
            Some(_) => {}
        }
    }
    // Whether a text at a position of its own goes to a place alike depends on whether the layout
    // before had one for it.
    let places = state.doc.layout(layout).map(|(_, layout)| layout.shapes.as_slice()).unwrap_or_default();
    let apart = |ph: &kition_slide_model::Placeholder| !ph.kind.is_footer_kind() && !cmd::slide::has_place(places, ph);
    if slide.shapes.iter().any(|shape| shape.xfrm.is_some() && shape.ph.as_ref().is_some_and(apart))
        && let Some(before) = ctx.layout
    {
        let object = layout_object(state, before);
        for id in before.shapes.iter().filter_map(|shape| part_shape(state, object.as_ref(), shape)) {
            holds.read(&id, &["placeholder"]);
        }
    }
}

/// Where a slide's `shape` without a frame of its own is: its layout's placeholder has it, or the
/// master's.
fn inherited_frame(state: &DocState, ctx: &Ctx, shape: &Shape, holds: &mut Holds) {
    let (layout, master) = resolve::parents(ctx, shape);
    let layout_id = ctx.layout.and_then(|layout| layout_object(state, layout));
    for (parent, owner) in [(layout, layout_id), (master, master_object(state, ctx.master))] {
        let Some(parent) = parent else { continue };
        if let Some(id) = part_shape(state, owner.as_ref(), parent) {
            holds.read(&id, &["placeholder", "frame"]);
        }
        if parent.xfrm.is_some() {
            return;
        }
    }
    holds.read(ROOT, &["props.slideSize"]);
}

fn header_footer(state: &DocState, params: &Value, holds: &mut Holds) {
    use kition_slide_model::PhType;
    let deck = &state.doc;
    let all = params.get("all").and_then(Value::as_bool).unwrap_or(true);
    holds.read(ROOT, &["headerFooter"]);
    if all {
        holds.read(ROOT, &["~slideOrder"]);
    }
    let given = |key: &str| params.get(key).and_then(Value::as_bool);
    let flag = |key: &str, now: bool| given(key).unwrap_or(now);
    let text = |key: &str| params.get(key).and_then(Value::as_str);
    let hf = &deck.header_footer;
    // Each part of the row: whether the call asks for it, and whether slides show it.
    let row = [
        (PhType::Date, given("date").is_some() || text("dateText").is_some(), flag("date", hf.date)),
        (
            PhType::Footer,
            given("footer").is_some() || text("footerText").is_some(),
            flag("footer", hf.footer) || text("footerText").is_some_and(|text| !text.is_empty()),
        ),
        (PhType::SlideNum, given("slideNumber").is_some(), flag("slideNumber", hf.slide_number)),
    ];
    let hide_on_title = flag("hideOnTitle", hf.hide_on_title);
    // Title slides told to show the row: all of it is asked for on them.
    let shown_on_title = given("hideOnTitle") == Some(false);
    let list: Vec<usize> = if all { (0..deck.slides.len()).collect() } else { vec![state.selection.slide] };
    for slide in list.iter().filter_map(|at| deck.slides.get(*at)) {
        shape_list(slide, holds);
        let layout = deck.layout(slide.layout).map(|(_, layout)| layout);
        let title = layout.is_some_and(|layout| layout.kind == LayoutType::Title);
        // The parts asked for are written over or taken away; the others stay as the slide has them.
        for shape in &slide.shapes {
            let kind = shape.ph_type();
            if row.iter().any(|(part, asked, _)| kind == Some(*part) && (*asked || title && given("hideOnTitle").is_some())) {
                holds.whole(&cmd::inspect::shape_tool_id(shape));
            }
        }
        let Some(layout) = layout else { continue };
        let object = layout_object(state, layout);
        if hide_on_title || shown_on_title {
            if let Some(object) = &object {
                holds.read(object.as_str(), &["props.kind"]);
            }
            if hide_on_title && title {
                continue;
            }
        }
        // A placeholder asked for that the slide lacks is copied from its layout's.
        let placed = |kind: PhType, asked: bool, shown: bool| {
            shown && (asked || shown_on_title && title) && !slide.shapes.iter().any(|shape| shape.ph_type() == Some(kind))
        };
        for (kind, ..) in row.iter().filter(|(kind, asked, shown)| placed(*kind, *asked, *shown)) {
            if let Some(shape) = layout.shapes.iter().find(|shape| shape.ph_type() == Some(*kind))
                && let Some(id) = part_shape(state, object.as_ref(), shape)
            {
                holds.read(&id, &["placeholder", "name"]);
            }
        }
    }
}

fn animations(doc: &SlideDocument, state: &DocState, command: &str, params: &Value, holds: &mut Holds) -> Result<(), String> {
    let deck = &state.doc;
    let (at, addressed, shapes, _) = named_shapes(doc, state, params, &["ids", "id"])?;
    let Some(slide) = deck.slides.get(at) else { return Ok(()) };
    let id = slide_id(slide);
    let by_index = matches!(command, "animation.remove" | "animation.timing" | "animation.options" | "animation.sound" | "animation.move");
    if let (true, Some(first)) = (by_index, index(params, "index")) {
        if command == "animation.move" {
            // cmd/animation.rs move_anim reads no animation's content: it takes the item at
            // `index` out of the slide's list and puts it back at `to` (clamped to the length
            // left). `under` holds both places as windows of the slide's `animations` (lib.rs):
            // the item at `index` and the gap it goes into. The moved item is carried whole, so
            // an edit of any animation's content, the moved one's too, does not change the result.
            holds.read(&id, &[]);
        } else {
            holds.read_owned(&id, [format!("animations.{first}")]);
        }
    } else {
        let targets: Vec<&Shape> = shapes.iter().filter_map(|shape| kition_slide_model::find_shape(&slide.shapes, *shape)).collect();
        for shape in &targets {
            acted_on(shape, addressed, holds);
        }
        // retain() tests every target, including nonmatches. A colleague
        // can retarget the last matching animation away before the guard asks under() again;
        // holding only current matches then forgets the changed premise entirely.
        if command == "animation.remove" {
            holds.read_owned(
                &id,
                slide
                    .animations
                    .iter()
                    .enumerate()
                    .filter(|(_, animation)| !targets.iter().any(|shape| shape.id == animation.shape))
                    .map(|(at, _)| format!("animations.{at}.props.shape")),
            );
        }
        // The targets' own animations are replaced or edited; an added one goes at the end.
        if command != "animation.add" {
            let own: Vec<String> = slide
                .animations
                .iter()
                .enumerate()
                .filter(|(_, animation)| targets.iter().any(|shape| shape.id == animation.shape))
                .map(|(at, _)| format!("animations.{at}"))
                .collect();
            if !own.is_empty() {
                holds.read_owned(&id, own);
            }
        }
    }
    // `onSlide` names the slide by place; else it is held only for its animations.
    if addressed {
        holds.read(&id, &[]);
        holds.placed(&id);
    }
    // A trigger shape is named only to start the animation.
    if command == "animation.timing"
        && let Some(trigger) = params.get("trigger").filter(|value| !value.is_null())
    {
        let mut local = json!({ "id": trigger });
        if let Some(text) = trigger.as_str() {
            local = json!({ "ids": [text] });
        }
        let (_, _, named, _) = named_shapes(doc, state, &local, &["ids", "id"])?;
        if let Some(shape) = named.first().and_then(|shape| kition_slide_model::find_shape(&slide.shapes, *shape)) {
            acted_on(shape, trigger.is_number(), holds);
        }
    }
    let custom = params.get("customPath").is_some() || params.get("effect").and_then(Value::as_str) == Some("customPath");
    if custom && matches!(command, "animation.set" | "animation.add") {
        holds.read(ROOT, &["props.slideSize"]);
    }
    Ok(())
}

/// What a comment command that names a thread or a comment read of it: the shared premise of every
/// kit (`kition_kit::comments::premise`), a thread's delete resting on all that goes with it. A
/// comment is rewritten, and deleted, with the people it mentions, so it is held with them. The
/// editor's Delete All Comments rests on every thread.
fn comments(state: &DocState, command: &str, params: &Value, holds: &mut Holds) {
    let deck = &state.doc;
    let threads = || deck.slides.iter().flat_map(|slide| &slide.comments).chain(&deck.orphans);
    if command == "comment.delete" && params.get("id").is_none_or(Value::is_null) && params.get("all") == Some(&json!(true)) {
        holds.read(ROOT, &["~commentOrder", "~slideOrder"]);
        for thread in threads() {
            holds.read(&thread.id, &["resolved", "anchor", "comments"]);
        }
        return;
    }
    let Some(premise) = kition_kit::comments::premise(command, params) else { return };
    // Its id is `thread:<its KDM object id>` or `comment:<its KDM object id>` (cmd/review.rs); what
    // is held is the object.
    let Some(id) = premise.id.as_str().and_then(|id| id.split_once(':')).map(|(_, id)| id) else { return };
    let mut fields: Vec<&str> = premise.fields.iter().flatten().map(String::as_str).collect();
    if premise.id.as_str().is_some_and(|id| id.starts_with(kition_kit::comments::COMMENT)) {
        fields.push("mentions");
    }
    if threads().any(|thread| thread.id == id || thread.head == id || thread.replies.iter().any(|reply| reply.id == id)) {
        holds.read(id, &fields);
    }
}
