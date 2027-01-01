//! Values kept as XML must describe the same ids and timing as their saved parts.

use std::sync::Arc;

use kition_slide_model::{MediaItem, Shape, ShapeKind, Slide, SlideFile, Transition};

use crate::opc::{NS_A, NS_P, NS_P14, NS_R};
use crate::read::{Part, shapes::IdCtx, timing as read};
use crate::write::{shapes::IdMap, timing as write};
use crate::xml::{A, W};

pub(crate) fn drawing_ref(name: &str) -> String {
    use std::fmt::Write;
    let mut id = String::from("diagramDrawing_");
    for byte in name.as_bytes() {
        let _ = write!(id, "{byte:02x}");
    }
    id
}

pub(crate) fn drawing_reference(element: &mut crate::xml::El, id: &str, depth: usize) {
    if depth > crate::xml::MAX_DEPTH {
        return;
    }
    if element.is("dataModelExt") {
        element.set_attr("relId", id);
    }
    for child in element.elements_mut() {
        drawing_reference(child, id, depth + 1);
    }
}

/// The kept XML of an object as its file has it once `shape` is written.
fn as_shape(xml: &str, shape: &Shape) -> Option<String> {
    let mut tree = crate::xml::parse(xml.as_bytes()).ok()?;
    crate::write::shapes::set_cnvpr_id(&mut tree.root, shape.id.0);
    crate::write::shapes::describe(&mut tree.root, shape);
    Some(tree.root.to_xml())
}

pub fn settle_diagrams(doc: &mut SlideFile) -> bool {
    fn has_kept(shapes: &[Shape]) -> bool {
        shapes.iter().any(|s| s.diagram.is_some() || !s.prompts.is_empty() || has_kept(s.children()))
    }
    fn visit(shapes: &mut [Shape], media: &mut [MediaItem], kept: bool) -> bool {
        let mut changed = false;
        for shape in shapes {
            if !kept && shape.diagram.is_none() && !shape.prompts.is_empty() {
                shape.prompts.clear();
                changed = true;
            }
            let frame = shape.diagram.as_ref().and_then(|diagram| as_shape(&diagram.frame, shape));
            if let Some(diagram) = shape.diagram.as_mut() {
                if let Some(stored) = frame
                    && diagram.frame != stored
                {
                    diagram.frame = stored;
                    changed = true;
                }
                let drawing_ref = diagram
                    .drawing
                    .as_ref()
                    .and_then(|drawing| media.iter().find(|item| item.id == kition_slide_model::style::rel_media(drawing)))
                    .map(|item| drawing_ref(&item.name))
                    .unwrap_or_else(|| diagram.drawing_ref.clone());
                if diagram.drawing_ref != drawing_ref {
                    for part in &diagram.parts {
                        if !part.rel_type.ends_with("/diagramData") {
                            continue;
                        }
                        if let Some(item) = media.iter_mut().find(|item| item.id == kition_slide_model::style::rel_media(part))
                            && let Ok(mut xml) = crate::xml::parse(&item.data)
                        {
                            drawing_reference(&mut xml.root, &drawing_ref, 0);
                            item.data = Arc::new(xml.root.to_xml().into_bytes());
                        }
                    }
                    diagram.drawing_ref = drawing_ref;
                    changed = true;
                }
            }
            let kept = kept || shape.diagram.is_some();
            if let Some(children) = shape.children_mut() {
                changed |= visit(children, media, kept);
            }
        }
        changed
    }
    let mut changed = false;
    for slide in &mut doc.slides {
        if has_kept(&slide.shapes) {
            changed |= visit(&mut Arc::make_mut(slide).shapes, &mut doc.media, false);
        }
    }
    changed
}

/// Has the kept timing tree of `slide` repeat the animations at `places` as often as they say: a file
/// can say it in parts of a time, which an animation rounds, and is left to until it is set here.
pub fn repeat_as_said(slide: &mut Slide, places: &[usize]) {
    let Some(kept) = &mut slide.timing else { return };
    let Ok(tree) = crate::xml::parse(kept.xml.as_bytes()) else { return };
    let ctx = IdCtx { map: kept.targets.iter().map(|t| (t.spid, t.shape)).collect(), ..Default::default() };
    let said = read::said(&ctx, &tree.root, &slide.shapes, &mut |_| None);
    let repeat_at = |at: usize| {
        let (place, _) = said.iter().enumerate().find(|(_, said)| said.nodes.iter().any(|node| node.at == at))?;
        places.contains(&place).then_some(slide.animations.get(place)?.repeat)
    };
    let mut root = tree.root.clone();
    read::each_effect(&mut root, &mut |at, effect| {
        if let Some(repeat) = repeat_at(at) {
            match write::repeat_count(repeat) {
                Some(count) => effect.set_attr("repeatCount", &count),
                None => effect.attrs.retain(|(k, _)| k != "repeatCount"),
            }
        }
    });
    kept.xml = root.to_xml();
}

/// An effect was chosen for a transition read from a file: what the file says of its effect besides the
/// kind and the option (a clock of eight spokes) goes; what it says of its sound stays.
pub fn effect_chosen(transition: &mut Transition) {
    transition.raw = transition.raw.as_ref().and_then(|raw| write::transition_without(raw, false));
}

/// A sound, or none, was chosen for a transition read from a file: what the file says of its sound
/// (that it loops, or only stops the one playing) goes.
pub fn sound_chosen(transition: &mut Transition) {
    transition.raw = transition.raw.as_ref().and_then(|raw| write::transition_without(raw, true));
}

/// What the relationship of an animation's sound starts with where only the slide's own parts are
/// written ([`settle_slide`]); the sound's number follows.
const SOUND: &str = "sound";

pub fn settle_slide(slide: &mut Slide) -> bool {
    let mut changed = shapes(&mut slide.shapes);
    if let Some(transition) = slide.transition.as_mut().filter(|t| t.raw.is_some()) {
        let mut xml = W::frag();
        xml.open("p:sld", A::new().a("xmlns:a", NS_A).a("xmlns:r", NS_R).a("xmlns:p", NS_P));
        // The sound is a separate media reference; its package relationship id is not content.
        write::transition_fragment(&mut xml, transition, transition.sound.map(|_| "sound"));
        xml.close("p:sld");
        if let Ok(mut tree) = crate::xml::parse(xml.s.as_bytes()) {
            let ns = tree.ns_decls();
            crate::read::resolve_mc(&mut tree.root, 0);
            if let Some(element) = tree.root.child("transition") {
                let stored = write::transition_rest(element, &ns, transition);
                if transition.raw != stored {
                    transition.raw = stored;
                    changed = true;
                }
            }
        }
    }
    changed |= crate::playback::settle(&mut slide.shapes);
    if slide.animations.is_empty() && slide.timing.is_none() && !crate::playback::any(&slide.shapes) {
        return changed;
    }
    let ids = IdMap::build(&slide.shapes);
    let mut xml = W::frag();
    // A sound is a media reference of its own; here its relationship says which.
    let sounds = slide.animations.iter().filter_map(|a| a.sound).map(|id| (id, format!("{SOUND}{}", id.0))).collect();
    write::timing_tree(&mut xml, &slide.animations, &slide.shapes, &ids, &sounds, slide.timing.as_ref(), true);
    let (animations, timing) = match crate::xml::parse(xml.s.as_bytes()) {
        Ok(tree) => {
            let ctx = IdCtx { map: ids.map.iter().map(|(shape, spid)| (*spid, *shape)).collect(), ..Default::default() };
            let part = Part {
                name: String::new(),
                rels: Default::default(),
                ns: [("a", NS_A), ("r", NS_R), ("p", NS_P), ("p14", NS_P14)].map(|(prefix, ns)| (format!("xmlns:{prefix}"), ns.into())).into(),
            };
            let said = read::said(&ctx, &tree.root, &slide.shapes, &mut |sound| {
                sound.attr("r:embed")?.strip_prefix(SOUND)?.parse().ok().map(kition_slide_model::MediaId)
            });
            let timing = read::kept(&part, &ctx, &tree.root, &said, &slide.shapes);
            (said.into_iter().map(|said| said.animation).collect(), timing)
        }
        Err(_) => (Vec::new(), None),
    };
    if slide.animations != animations || slide.timing != timing {
        slide.animations = animations;
        slide.timing = timing;
        changed = true;
    }
    changed
}

fn shapes(list: &mut [Shape]) -> bool {
    let mut changed = false;
    for shape in list {
        let kept = match &shape.kind {
            ShapeKind::Opaque { xml, .. } => as_shape(xml, shape),
            _ => None,
        };
        if let ShapeKind::Opaque { xml, .. } = &mut shape.kind
            && let Some(stored) = kept
            && *xml != stored
        {
            *xml = stored;
            changed = true;
        }
        if let Some(children) = shape.children_mut() {
            changed |= shapes(children);
        }
    }
    changed
}
