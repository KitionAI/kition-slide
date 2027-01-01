//! Slide transitions (`p:transition`) and animations (`p:timing`).

use kition_slide_model::anim::{AnimClass, AnimStart, Animation, KeptTiming, TextBuild, TimingTarget, Transition};
use kition_slide_model::{MediaId, Shape, ShapeKind, find_shape};

use super::shapes::IdCtx;
use super::{Imp, Part, dml};
use crate::maps;
use crate::xml::El;

fn ms_attr(e: &El, name: &str) -> Option<u32> {
    let v = e.attr(name)?.trim();
    if v == "indefinite" {
        return None;
    }
    v.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 86_400_000.0) as u32)
}

pub fn transition(imp: &mut Imp, part: &Part, t: &El) -> Option<Transition> {
    let effect = t.elements().find(|e| !matches!(e.local(), "sndAc" | "extLst"));
    let mut tr = Transition { advance_on_click: t.bool("advClick").unwrap_or(true), advance_after_ms: ms_attr(t, "advTm"), ..Default::default() };
    match effect.and_then(maps::transition_from_xml) {
        Some((k, o)) => {
            tr.kind = k;
            tr.option = o;
        }
        None => match effect {
            // One Kition does not model: its XML is kept and written back.
            Some(_) => tr.kind = kition_slide_model::anim::OTHER_TRANSITION.into(),
            None => tr.kind = "none".into(),
        },
    }
    let default_dur = kition_slide_model::anim::TRANSITIONS.iter().find(|x| x.0 == tr.kind).map(|x| x.3).unwrap_or(1000);
    tr.duration_ms = ms_attr(t, "dur").unwrap_or(match t.attr("spd") {
        Some("fast") => 500,
        Some("med") => 750,
        Some("slow") => default_dur.max(1000),
        _ => default_dur,
    });
    if let Some(snd) = t.path(&["sndAc", "stSnd", "snd"]) {
        tr.sound = dml::media_ref(imp, part, snd);
    }
    tr.raw = crate::write::timing::transition_rest(t, &part.ns, &tr);
    if tr.kind == "none" && tr.advance_on_click && tr.advance_after_ms.is_none() && tr.sound.is_none() && tr.raw.is_none() {
        return None;
    }
    Some(tr)
}

struct Found<'a> {
    ctn: &'a El,
    trigger: Option<u32>,
}

fn collect<'a>(e: &'a El, trigger: Option<u32>, out: &mut Vec<Found<'a>>, depth: usize) {
    if depth > 64 || out.len() > 10_000 {
        return;
    }
    for c in e.elements() {
        if c.is("cTn") && c.has_attr("presetClass") {
            out.push(Found { ctn: c, trigger });
            continue;
        }
        let mut trig = trigger;
        if c.is("seq")
            && let Some(ctn) = c.child("cTn")
            && ctn.attr("nodeType") == Some("interactiveSeq")
        {
            trig = ctn.path(&["stCondLst", "cond", "tgtEl", "spTgt"]).and_then(|s| s.u32("spid"));
        }
        collect(c, trig, out, depth + 1);
    }
}

/// The shapes the main sequence starts with playing, each a clip's autoplay (see
/// [`crate::playback`]) and no effect of the animation list; `clip` says whether a file id names a
/// clip.
pub(crate) fn leading_plays(timing: &El, clip: &dyn Fn(u32) -> bool) -> Vec<u32> {
    let mut found = vec![];
    if let Some(tn) = timing.child("tnLst") {
        collect(tn, None, &mut found, 0);
    }
    plays(&found, clip)
}

fn plays(found: &[Found], clip: &dyn Fn(u32) -> bool) -> Vec<u32> {
    let main = found.iter().filter(|f| f.trigger.is_none());
    main.map_while(|f| crate::playback::autoplayed(f.ctn).filter(|spid| clip(*spid))).collect()
}

fn max_dur(e: &El, depth: usize) -> Option<u32> {
    if depth > 64 {
        return None;
    }
    let mut best: Option<u32> = None;
    for c in e.elements() {
        if c.is("cTn")
            && let Some(d) = ms_attr(c, "dur")
            && d > 1
        {
            // There and back.
            let d = if c.bool("autoRev") == Some(true) { d.saturating_mul(2) } else { d };
            best = Some(best.map_or(d, |b: u32| b.max(d)));
        }
        if let Some(d) = max_dur(c, depth + 1) {
            best = Some(best.map_or(d, |b| b.max(d)));
        }
    }
    best
}

/// The time node of an effect in a timing tree.
#[derive(Clone, Copy)]
pub(crate) struct Node<'a> {
    /// Its place among the tree's effects ([`each_effect`]).
    pub(crate) at: usize,
    pub(crate) ctn: &'a El,
}

/// An animation of the list, and where the timing tree it was read from says it.
pub(crate) struct Said<'a> {
    pub(crate) animation: Animation,
    /// The shape's id in the tree, and the effect's build group.
    pub(crate) spid: u32,
    pub(crate) group: u32,
    /// Its effect, or one for each paragraph of a by-paragraph build.
    pub(crate) nodes: Vec<Node<'a>>,
}

/// Flatten the timing tree into the Animation Pane list; `sound` finds the media a sound names.
pub(crate) fn said<'a>(ctx: &IdCtx, timing: &'a El, shapes: &[Shape], sound: &mut dyn FnMut(&El) -> Option<MediaId>) -> Vec<Said<'a>> {
    let Some(tn) = timing.child("tnLst") else { return vec![] };
    let mut found = vec![];
    collect(tn, None, &mut found, 0);
    // Paragraph builds (`bldP build="p"`) by (spid, grpId).
    let by_para: Vec<(u32, u32)> = timing
        .child("bldLst")
        .map(|b| {
            b.children_named("bldP")
                .filter(|p| p.attr("build") == Some("p"))
                .filter_map(|p| Some((p.u32("spid")?, p.u32("grpId").unwrap_or(0))))
                .collect()
        })
        .unwrap_or_default();
    let clip = |spid: u32| ctx.lookup(spid).and_then(|id| find_shape(shapes, id)).is_some_and(|shape| matches!(shape.kind, ShapeKind::Media(_)));
    let mut autoplays = plays(&found, &clip).len();
    let mut out: Vec<Said> = vec![];
    for (at, f) in found.into_iter().enumerate() {
        // A clip that plays by itself says so itself (`MediaClip::autoplay`).
        if autoplays > 0 && f.trigger.is_none() {
            autoplays -= 1;
            continue;
        }
        let c = f.ctn;
        let class = AnimClass::from_xml(c.attr("presetClass").unwrap_or("entr"));
        let preset = c.u32("presetID").unwrap_or(0);
        let sub = c.u32("presetSubtype").unwrap_or(0);
        let Some(tgt) = c.find("spTgt") else { continue };
        let Some(file_id) = tgt.u32("spid") else { continue };
        let Some(shape) = ctx.lookup(file_id) else { continue };
        let paragraph = tgt.path(&["txEl", "pRg"]).and_then(|p| p.u32("st"));
        let effect = maps::effect_for_preset(class, preset).unwrap_or_else(|| maps::fallback_effect(class));
        let start = start_of(c);
        let mut a = Animation {
            shape,
            class,
            effect: effect.to_string(),
            option: maps::option_for_preset(class, effect, preset, sub),
            start,
            duration_ms: max_dur(c, 0).unwrap_or(0),
            delay_ms: delay_of(c),
            paragraph,
            trigger: f.trigger.and_then(|t| ctx.lookup(t)),
            preset_id: Some(preset),
            preset_subtype: Some(sub),
            auto_reverse: c.bool("autoRev").unwrap_or(false),
            rewind: crate::playback::rewinds(c),
            smooth_start: c.f64("accel").map(|v| v / 100_000.0).unwrap_or(0.0),
            smooth_end: c.f64("decel").map(|v| v / 100_000.0).unwrap_or(0.0),
            bounce_end: c.f64("p14:presetBounceEnd").map(|v| (v / 100_000.0).clamp(0.0, 1.0)).unwrap_or(0.0),
            ..Default::default()
        };
        // A Wheel's spokes are its subtype.
        if kition_slide_model::anim::has_spokes(effect) {
            a.spokes = kition_slide_model::anim::WHEEL_SPOKES.contains(&sub).then_some(sub);
        }
        a.repeat = match c.attr("repeatCount") {
            Some("indefinite") => u32::MAX,
            Some(v) => v.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v / 1000.0).round().clamp(1.0, 10_000.0) as u32).unwrap_or(1),
            None => 1,
        };
        // What goes with the effect, apart from what it does itself.
        for beside in c.child("subTnLst").into_iter().flat_map(El::elements) {
            let next_click = beside.find("cTn").and_then(|t| t.attr("masterRel")) == Some("nextClick");
            match beside.local() {
                "audio" => a.sound = beside.find("sndTgt").and_then(&mut *sound),
                "set" if beside.path(&["to", "strVal"]).and_then(|v| v.attr("val")) == Some("hidden") => {
                    a.after = Some(if next_click { "hideOnNextClick" } else { "hide" }.into());
                }
                "animClr" => {
                    a.after = Some("dim".into());
                    a.after_color = beside.child("to").and_then(dml::color);
                }
                _ => {}
            }
        }
        let does = c.child("childTnLst").unwrap_or(c);
        if let Some(m) = c.find("animMotion") {
            // The file's path ends with `E`; the model's is SVG path syntax.
            a.path = m.attr("path").map(|path| {
                let path = path.trim_end();
                path.strip_suffix(['E', 'e']).unwrap_or(path).trim_end().to_owned()
            });
        }
        if let Some(r) = c.find("animRot") {
            a.amount = r.f64("by").map(|v| v / 60_000.0);
            if a.effect == "spin" && a.amount.is_some_and(|v| v < 0.0) {
                a.option = "counterClockwise".into();
            }
        } else if let Some(s) = c.find("animScale").and_then(|s| s.child("by")) {
            let (x, y) = (s.f64("x").map(|v| v / 100_000.0), s.f64("y").map(|v| v / 100_000.0));
            // Along one axis only: that is its option, and the amount that axis'.
            (a.amount, a.option) = match (x, y) {
                (Some(1.0), Some(y)) if y != 1.0 => (Some(y), "vertical".into()),
                (Some(x), Some(1.0)) if x != 1.0 => (Some(x), "horizontal".into()),
                _ => (x, a.option),
            };
        } else if a.effect == "transparency"
            && let Some(left) = does.find("set").and_then(|set| set.path(&["to", "strVal"])).and_then(|v| v.f64("val"))
        {
            a.amount = Some(((1.0 - left).clamp(0.0, 1.0) * 1e6).round() / 1e6);
        }
        if let Some(clr) = does.find("animClr").and_then(|x| x.child("to")) {
            a.color = dml::color(clr);
        }
        // An effect repeated over each word or letter of the text.
        a.text_build = match c.child("iterate").and_then(|i| i.attr("type")) {
            Some("wd") => TextBuild::ByWord,
            Some("lt") => TextBuild::ByLetter,
            _ => TextBuild::AsOne,
        };
        let (group, node) = (c.u32("grpId").unwrap_or(0), Node { at, ctn: c });
        // Collapse a paragraph-by-paragraph build into one animation.
        if paragraph.is_some() && by_para.contains(&(file_id, group)) {
            if let Some(last) = out.last_mut()
                && (last.spid, last.group, last.animation.text_build) == (file_id, group, TextBuild::ByParagraph)
            {
                last.nodes.push(node);
                continue;
            }
            a.text_build = TextBuild::ByParagraph;
            a.paragraph = None;
        }
        out.push(Said { animation: a, spid: file_id, group, nodes: vec![node] });
    }
    out
}

/// What starts the effect of time node `effect`.
pub(crate) fn start_of(effect: &El) -> AnimStart {
    match effect.attr("nodeType") {
        Some("clickEffect") => AnimStart::OnClick,
        Some("afterEffect") => AnimStart::AfterPrevious,
        _ => AnimStart::WithPrevious,
    }
}

/// How long the effect of time node `effect` waits once it is started (ms).
pub(crate) fn delay_of(effect: &El) -> u32 {
    effect.path(&["stCondLst", "cond"]).and_then(|cond| ms_attr(cond, "delay")).unwrap_or(0)
}

/// The paragraph the effect of time node `effect` plays on.
pub(crate) fn paragraph_of(effect: &El) -> Option<u32> {
    effect.find("spTgt")?.path(&["txEl", "pRg"])?.u32("st")
}

/// Calls `f` on the time node of every effect of the tree with its place among them, in the order
/// [`said`] reads them.
pub(crate) fn each_effect(timing: &mut El, f: &mut dyn FnMut(usize, &mut El)) {
    fn walk(e: &mut El, at: &mut usize, f: &mut dyn FnMut(usize, &mut El), depth: usize) {
        if depth > 64 || *at > 10_000 {
            return;
        }
        for c in e.elements_mut() {
            if c.is("cTn") && c.has_attr("presetClass") {
                f(*at, c);
                *at += 1;
            } else {
                walk(c, at, f, depth + 1);
            }
        }
    }
    if let Some(tn) = timing.elements_mut().find(|e| e.is("tnLst")) {
        walk(tn, &mut 0, f, 0);
    }
}

/// Most bytes of a timing tree kept whole.
const MAX_KEPT_TIMING: usize = 4 << 20;

/// Prefixes a kept timing tree may use outside extension lists and alternate content (anything
/// else would need declaring ignorable where it is written).
const KNOWN_PREFIXES: &[&str] = &["p", "a", "r", "mc", "xml", "xmlns", ""];

/// The slide's timing tree kept whole (see [`KeptTiming`]), when every shape it names was read and
/// it uses no relationships or unknown markup outside extensions. The sound of an animation is a
/// relationship, and the animation has it: the tree says that it plays one and not which
/// ([`crate::write::timing::kept_xml`] does).
pub(crate) fn kept(part: &Part, ctx: &IdCtx, timing: &El, said: &[Said], shapes: &[Shape]) -> Option<KeptTiming> {
    let sounding: Vec<usize> = said.iter().filter(|s| s.animation.sound.is_some()).flat_map(|s| s.nodes.iter().map(|node| node.at)).collect();
    let silent;
    let timing = if sounding.is_empty() {
        timing
    } else {
        let mut tree = timing.clone();
        each_effect(&mut tree, &mut |at, effect| {
            if sounding.contains(&at) {
                crate::write::timing::name_sound(effect, None);
            }
        });
        silent = tree;
        &silent
    };
    if super::has_rel_refs(timing) || !plain(timing, 0) {
        return None;
    }
    let mut spids = Vec::new();
    collect_spids(timing, &mut spids, 0);
    let mut targets: Vec<TimingTarget> = Vec::new();
    for spid in spids {
        if !targets.iter().any(|t| t.spid == spid) {
            targets.push(TimingTarget { spid, shape: ctx.lookup(spid)? });
        }
    }
    let animations: Vec<Animation> = said.iter().map(|s| s.animation.clone()).collect();
    let digest = crate::write::timing::digest(&animations, &targets, shapes)?;
    let xml = part.keep(timing);
    (xml.len() <= MAX_KEPT_TIMING).then_some(KeptTiming { xml, targets, digest })
}

/// What a time node says of its effect's bounce, of 2010: the writer puts a tree that has them
/// behind a choice.
pub(crate) const BOUNCES: [&str; 2] = ["p14:presetBounceEnd", "p14:bounceEnd"];

/// No prefixes but known ones outside `p:extLst` and `mc:AlternateContent`.
fn plain(e: &El, depth: usize) -> bool {
    if depth > crate::xml::MAX_DEPTH {
        return false;
    }
    if e.is("extLst") || e.is("AlternateContent") {
        return true;
    }
    let known = |name: &str| KNOWN_PREFIXES.contains(&name.split_once(':').map_or("", |(p, _)| p));
    known(&e.name) && e.attrs.iter().all(|(k, _)| known(k) || BOUNCES.contains(&k.as_str())) && e.elements().all(|c| plain(c, depth + 1))
}

/// Every `spid` attribute value in `e`, in document order.
pub(crate) fn collect_spids(e: &El, out: &mut Vec<u32>, depth: usize) {
    if depth > crate::xml::MAX_DEPTH || out.len() > 100_000 {
        return;
    }
    if let Some(v) = e.attrs.iter().find(|(k, _)| k == "spid").and_then(|(_, v)| v.trim().parse::<u32>().ok()) {
        out.push(v);
    }
    for c in e.elements() {
        collect_spids(c, out, depth + 1);
    }
}
