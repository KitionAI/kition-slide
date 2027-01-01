//! Transitions and the animation timing tree.

use std::collections::{HashMap, HashSet};

use kition_slide_model::anim::{AnimClass, AnimStart, Animation, KeptTiming, TextBuild, TimingTarget, Transition, text_units, timing_digest};
use kition_slide_model::{MediaId, Shape, ShapeKind, find_shape};

use super::shapes::IdMap;
use super::{Exp, Out};
use crate::opc::{NS_MC, NS_P14, NS_P15, NS_P159};
use crate::playback::Playback;
use crate::read::shapes::IdCtx;
use crate::read::timing::{BOUNCES, Node, Said, each_effect, paragraph_of, said, start_of};
use crate::xml::{A, El, W};

pub fn transition(w: &mut W, x: &mut Exp, o: &mut Out, t: &Transition) {
    let sound = t.sound.and_then(|m| x.media_rel(o, m, "audio"));
    transition_fragment(w, t, sound.as_deref());
}

pub(crate) fn transition_fragment(w: &mut W, t: &Transition, sound: Option<&str>) {
    let adv_click = (!t.advance_on_click).then_some("0");
    let adv_tm = t.advance_after_ms.map(|v| v.min(86_400_000));
    let spd = match t.duration_ms {
        0..=600 => "fast",
        601..=900 => "med",
        _ => "slow",
    };
    let raw = t.raw.as_ref().and_then(|raw| crate::xml::parse(raw.as_bytes()).ok());
    // The slide names these itself.
    let ns_of = |doc: &crate::xml::Doc| {
        let mut ns = doc.ns_decls();
        ns.retain(|(k, _)| !matches!(k.as_str(), "xmlns" | "xmlns:p" | "xmlns:a" | "xmlns:r"));
        ns
    };
    let child = |is: &dyn Fn(&El) -> bool| {
        let doc = raw.as_ref()?;
        Some((doc.root.elements().find(|e| is(e))?, ns_of(doc)))
    };
    let snd = |w: &mut W| {
        let said = child(&|e| e.is("sndAc") && e.find("snd").is_some() == sound.is_some());
        match (said, sound) {
            (Some((action, ns)), _) => {
                let mut action = action.clone();
                name_transition_sound(&mut action, sound, 0);
                w.raw(&crate::read::keep_xml(&action, &ns));
            }
            (None, Some(r)) => {
                w.open0("p:sndAc");
                w.open0("p:stSnd");
                w.empty("p:snd", A::new().a("r:embed", r).a("name", SOUND_NAME));
                w.close("p:stSnd");
                w.close("p:sndAc");
            }
            (None, None) => {}
        }
    };
    let extensions = |w: &mut W| {
        if let Some((list, ns)) = child(&|e| e.is("extLst") && !crate::read::has_rel_refs(e)) {
            w.raw(&crate::read::keep_xml(list, &ns));
        }
    };
    let mut effect = W::frag();
    let own = if t.kind == "none" { Some("p") } else { crate::maps::transition_to_xml(&mut effect, &t.kind, &t.option) };
    // The file's own element of this effect, which may say more of it; of one that is not modelled,
    // whatever it is; else a fade.
    let said = child(&|e| {
        is_effect(e)
            && !crate::read::has_rel_refs(e)
            && own.is_none_or(|_| {
                crate::maps::transition_from_xml(e).is_some_and(|(kind, option)| (kind, option) == (t.kind.clone(), t.option.clone()))
            })
    });
    let prefix = said.as_ref().and_then(|(e, _)| ["p", "p14", "p15", "p159"].into_iter().find(|known| *known == e.prefix()));
    let ns = match (said, prefix) {
        (Some((said, ns)), Some(prefix)) => {
            effect = W::frag();
            effect.raw(&crate::read::keep_xml(said, &ns));
            prefix
        }
        _ => own.unwrap_or_else(|| {
            effect.empty0("p:fade");
            "p"
        }),
    };
    let is_none = t.kind == "none";
    let dur = t.duration_ms.min(60_000);
    w.open("mc:AlternateContent", A::new().a("xmlns:mc", NS_MC));
    let mut ch = A::new().a("xmlns:p14", NS_P14);
    let req = match ns {
        "p15" => {
            ch = ch.a("xmlns:p15", NS_P15);
            "p15"
        }
        "p159" => {
            ch = ch.a("xmlns:p159", NS_P159);
            "p159"
        }
        _ => "p14",
    };
    w.open("mc:Choice", ch.a("Requires", req));
    w.open("p:transition", A::new().a("spd", spd).o("p14:dur", (!is_none).then_some(dur)).o("advClick", adv_click).o("advTm", adv_tm));
    if !is_none {
        w.raw(&effect.s);
    }
    snd(w);
    extensions(w);
    w.close("p:transition");
    w.close("mc:Choice");
    w.open0("mc:Fallback");
    w.open("p:transition", A::new().a("spd", spd).o("advClick", adv_click).o("advTm", adv_tm));
    if !is_none {
        if ns == "p" {
            w.raw(&effect.s);
        } else {
            w.empty0("p:fade");
        }
    }
    snd(w);
    extensions(w);
    w.close("p:transition");
    w.close("mc:Fallback");
    w.close("mc:AlternateContent");
}

/// Whether `e`, of a `p:transition`, is its effect.
fn is_effect(e: &El) -> bool {
    !matches!(e.local(), "sndAc" | "extLst")
}

/// Has the sound of a transition's sound action `e` name `sound` (`None`: none, as
/// [`Transition::raw`] has it).
fn name_transition_sound(e: &mut El, sound: Option<&str>, depth: usize) {
    if depth > crate::xml::MAX_DEPTH {
        return;
    }
    if e.is("snd") {
        e.attrs.retain(|(k, v)| !crate::read::is_rel_ref(k, v));
        if let Some(sound) = sound {
            e.attrs.insert(0, ("r:embed".into(), sound.to_string()));
        }
    }
    e.elements_mut().for_each(|c| name_transition_sound(c, sound, depth + 1));
}

/// What `said`, a file's `p:transition`, says besides what `t` has of it: its effect, sound and
/// extensions, where they are not the ones [`transition_fragment`] writes for `t`.
pub(crate) fn transition_rest(said: &El, ns: &[(String, String)], t: &Transition) -> Option<String> {
    let bare = |e: &El| {
        let mut e = El { attrs: vec![], ..e.clone() };
        name_transition_sound(&mut e, None, 0);
        e
    };
    fn same(a: &El, b: &El, depth: usize) -> bool {
        let attrs = |e: &El| {
            let mut attrs: Vec<_> = e.attrs.iter().filter(|(k, _)| !k.starts_with("xmlns")).cloned().collect();
            attrs.sort();
            attrs
        };
        depth <= crate::xml::MAX_DEPTH
            && a.name == b.name
            && attrs(a) == attrs(b)
            && a.elements().count() == b.elements().count()
            && a.elements().zip(b.elements()).all(|(a, b)| same(a, b, depth + 1))
    }
    let mut own = W::frag();
    transition_fragment(&mut own, &Transition { raw: None, ..t.clone() }, t.sound.map(|_| "sound"));
    let own = crate::xml::parse(own.s.as_bytes()).ok()?.root;
    let rest = bare(said);
    if own.find("transition").map(bare).is_some_and(|own| same(&rest, &own, 0)) {
        return None;
    }
    let declared = said.attrs.iter().filter(|(k, _)| k.starts_with("xmlns:"));
    let ns: Vec<(String, String)> = ns.iter().chain(declared.filter(|(k, _)| !ns.iter().any(|(had, _)| had == k))).cloned().collect();
    Some(crate::read::keep_xml(&rest, &ns))
}

/// Takes from what a file's transition says ([`Transition::raw`]) its effect, or its sound: another
/// was chosen here. `None`: nothing is left.
pub(crate) fn transition_without(raw: &str, sound: bool) -> Option<String> {
    let mut root = crate::xml::parse(raw.as_bytes()).ok()?.root;
    root.children.retain(|c| !matches!(c, crate::xml::Node::El(e) if if sound { e.is("sndAc") } else { is_effect(e) }));
    root.elements().next().is_some().then(|| root.to_xml())
}

/// What a sound of an effect is called.
const SOUND_NAME: &str = "sound.wav";

/// One effect to write (an animation, or one paragraph of a by-paragraph build).
struct Eff<'a> {
    a: &'a Animation,
    /// The relationship of its sound.
    sound: Option<&'a str>,
    spid: u32,
    start: AnimStart,
    paragraph: Option<u32>,
    /// The effect's build group; `None` for a clip's own autoplay, which is no effect of the list.
    grp: Option<u32>,
    /// What the tree the slide was read with has of it.
    old: Had<'a>,
    /// How long it plays (ms), its words or letters one after another included.
    length: f64,
}

/// What a slide's old timing tree has of an effect to write.
#[derive(Clone, Copy, Default)]
enum Had<'a> {
    #[default]
    Nothing,
    /// How often it repeats: a file can say that in parts of a time, which the animation rounds.
    Repeat(&'a str),
    /// All of it, and whether it waits as long as it did.
    Effect { node: &'a El, waits: bool },
}

impl<'a> Had<'a> {
    /// All of effect `node`, where the tree has it.
    fn or_node(self, node: Option<&Node<'a>>, waits: bool) -> Had<'a> {
        node.map_or(self, |node| Had::Effect { node: node.ctn, waits })
    }
}

/// The next free node id, and whether the tree may say how an effect bounces (`p14`).
struct Ids(u32, bool);

impl Ids {
    fn next(&mut self) -> u32 {
        self.0 = self.0.saturating_add(1);
        self.0
    }
}

fn tgt(w: &mut W, spid: u32, para: Option<u32>) {
    w.open0("p:tgtEl");
    match para {
        Some(p) => {
            w.open("p:spTgt", A::new().a("spid", spid));
            w.open0("p:txEl");
            w.empty("p:pRg", A::new().a("st", p).a("end", p));
            w.close("p:txEl");
            w.close("p:spTgt");
        }
        None => w.empty("p:spTgt", A::new().a("spid", spid)),
    }
    w.close("p:tgtEl");
}

/// How much of its time the effect bounces at its end, in thousandths of a percent.
fn bounce(ids: &Ids, a: &Animation) -> Option<i64> {
    (ids.1 && a.bounce_end > 0.0).then(|| (a.bounce_end.clamp(0.0, 1.0) * 100_000.0).round() as i64)
}

fn cbhvr(w: &mut W, ids: &mut Ids, e: &Eff, dur: u32, delay: Option<u32>, attrs: &[&str], additive: Option<&str>) {
    w.open("p:cBhvr", A::new().o("additive", additive));
    let a = A::new().a("id", ids.next()).a("dur", dur.max(1)).a("fill", "hold").o("p14:bounceEnd", bounce(ids, e.a).filter(|_| dur > 1));
    match delay {
        Some(d) => {
            w.open("p:cTn", a);
            w.open0("p:stCondLst");
            w.empty("p:cond", A::new().a("delay", d));
            w.close("p:stCondLst");
            w.close("p:cTn");
        }
        None => w.empty("p:cTn", a),
    }
    tgt(w, e.spid, e.paragraph);
    if !attrs.is_empty() {
        w.open0("p:attrNameLst");
        for n in attrs {
            w.elt("p:attrName", n);
        }
        w.close("p:attrNameLst");
    }
    w.close("p:cBhvr");
}

fn set_vis(w: &mut W, ids: &mut Ids, e: &Eff, delay: u32, visible: bool) {
    w.open0("p:set");
    cbhvr(w, ids, e, 1, Some(delay), &["style.visibility"], None);
    w.open0("p:to");
    w.val("p:strVal", if visible { "visible" } else { "hidden" });
    w.close("p:to");
    w.close("p:set");
}

fn anim_effect(w: &mut W, ids: &mut Ids, e: &Eff, dur: u32, filter: &str, out: bool) {
    w.open("p:animEffect", A::new().a("transition", if out { "out" } else { "in" }).a("filter", filter));
    cbhvr(w, ids, e, dur, None, &[], None);
    w.close("p:animEffect");
}

fn anim_prop(w: &mut W, ids: &mut Ids, e: &Eff, dur: u32, attr: &str, from: &str, to: &str) {
    w.open("p:anim", A::new().a("calcmode", "lin").a("valueType", "num"));
    cbhvr(w, ids, e, dur, None, &[attr], Some("base"));
    w.open0("p:tavLst");
    for (tm, v) in [(0, from), (100_000, to)] {
        w.open("p:tav", A::new().a("tm", tm));
        w.open0("p:val");
        w.val("p:strVal", v);
        w.close("p:val");
        w.close("p:tav");
    }
    w.close("p:tavLst");
    w.close("p:anim");
}

/// The `p:animEffect` filter of `a` drawn as `effect`: a Wheel's spokes are its filter's number.
fn filter_of(a: &kition_slide_model::Animation, effect: &str) -> String {
    if kition_slide_model::anim::has_spokes(effect) {
        let spokes = a.spokes.filter(|n| kition_slide_model::anim::WHEEL_SPOKES.contains(n)).unwrap_or(1);
        return format!("wheel({spokes})");
    }
    filter_for(effect, &a.option)
}

/// The filter `effect` (an entrance, or the exit that plays it backwards) uncovers or covers with.
fn filter_for(effect: &str, option: &str) -> String {
    let effect = kition_slide_model::anim::entrance_of(effect);
    let of = |name: &str, words: &[&str]| {
        let option = if words.contains(&option) { option } else { words.first().copied().unwrap_or_default() };
        format!("{name}({option})")
    };
    match effect {
        "wipe" => match option {
            "top" => "wipe(down)",
            "left" => "wipe(right)",
            "right" => "wipe(left)",
            _ => "wipe(up)",
        }
        .into(),
        "split" => match option {
            "horizontalOut" => "barn(outHorizontal)",
            "verticalIn" => "barn(inVertical)",
            "verticalOut" => "barn(outVertical)",
            _ => "barn(inHorizontal)",
        }
        .into(),
        "randomBars" => of("randombar", &["horizontal", "vertical"]),
        "blinds" => of("blinds", &["horizontal", "vertical"]),
        "box" | "circle" | "diamond" | "plus" => of(effect, &["in", "out"]),
        "shape" => match option {
            "circleOut" => "circle(out)",
            "boxIn" => "box(in)",
            "boxOut" => "box(out)",
            "diamondIn" => "diamond(in)",
            "diamondOut" => "diamond(out)",
            "plusIn" => "plus(in)",
            "plusOut" => "plus(out)",
            _ => "circle(in)",
        }
        .into(),
        "checkerboard" => of("checkerboard", &["across", "down"]),
        "dissolve" | "wedge" => effect.into(),
        "strips" => of("strips", &["upLeft", "upRight", "downLeft", "downRight"]),
        "peek" => match option {
            "top" => "slide(fromTop)",
            "left" => "slide(fromLeft)",
            "right" => "slide(fromRight)",
            _ => "slide(fromBottom)",
        }
        .into(),
        _ => "fade".into(),
    }
}

/// Where a fly starts, from its option (`bottom`, `bottomLeft`, `left`, `topLeft`, `top`,
/// `topRight`, `right`, `bottomRight`; none is `bottom`).
fn fly_from(option: &str) -> (&'static str, &'static str) {
    let x = match option {
        "left" | "topLeft" | "bottomLeft" => "0-#ppt_w/2",
        "right" | "topRight" | "bottomRight" => "1+#ppt_w/2",
        _ => "#ppt_x",
    };
    let y = match option {
        "top" | "topLeft" | "topRight" => "0-#ppt_h/2",
        "left" | "right" => "#ppt_y",
        _ => "1+#ppt_h/2",
    };
    (x, y)
}

/// What a behaviour that leaves nothing behind changes: `attr`, for all of the effect's time or, `back`,
/// there in half of it and back in the other.
fn while_plays(w: &mut W, ids: &mut Ids, e: &Eff, dur: u32, back: bool, attr: &str) {
    w.open("p:cBhvr", A::new().o("override", (attr == "style.color").then_some("childStyle")));
    let time = A::new().a("id", ids.next()).a("dur", if back { (dur / 2).max(1) } else { dur });
    w.empty("p:cTn", time.t("autoRev", back).a("fill", "remove"));
    tgt(w, e.spid, e.paragraph);
    w.open0("p:attrNameLst");
    w.elt("p:attrName", attr);
    w.close("p:attrNameLst");
    w.close("p:cBhvr");
}

/// The colour `attr` of the shape goes to.
fn to_color(w: &mut W, ids: &mut Ids, e: &Eff, dur: u32, attr: &str, color: &kition_slide_model::Color) {
    w.open("p:animClr", A::new().a("clrSpc", "rgb").a("dir", "cw"));
    cbhvr(w, ids, e, dur, None, &[attr], None);
    w.open0("p:to");
    super::dml::color(w, color);
    w.close("p:to");
    w.close("p:animClr");
}

fn behaviors(w: &mut W, ids: &mut Ids, e: &Eff) {
    let a = e.a;
    let dur = a.duration_ms.clamp(1, 3_600_000);
    match a.class {
        AnimClass::Entrance => {
            set_vis(w, ids, e, 0, true);
            match a.effect.as_str() {
                "appear" => {}
                "fly" => {
                    let (fx, fy) = fly_from(&a.option);
                    anim_prop(w, ids, e, dur, "ppt_x", fx, "#ppt_x");
                    anim_prop(w, ids, e, dur, "ppt_y", fy, "#ppt_y");
                }
                "zoom" | "grow" | "expand" | "spinner" => {
                    anim_prop(w, ids, e, dur, "ppt_w", "0", "#ppt_w");
                    anim_prop(w, ids, e, dur, "ppt_h", "0", "#ppt_h");
                    anim_effect(w, ids, e, dur, "fade", false);
                }
                "float" | "rise" => {
                    anim_prop(w, ids, e, dur, "ppt_y", if a.option == "down" { "#ppt_y-.1" } else { "#ppt_y+.1" }, "#ppt_y");
                    anim_effect(w, ids, e, dur, "fade", false);
                }
                other => anim_effect(w, ids, e, dur, &filter_of(a, other), false),
            }
        }
        AnimClass::Exit => {
            match a.effect.as_str() {
                "disappear" => {}
                "flyOut" => {
                    let (fx, fy) = fly_from(&a.option);
                    anim_prop(w, ids, e, dur, "ppt_x", "#ppt_x", fx);
                    anim_prop(w, ids, e, dur, "ppt_y", "#ppt_y", fy);
                }
                "zoomOut" | "shrinkTurn" | "contract" | "spinnerOut" => {
                    anim_prop(w, ids, e, dur, "ppt_w", "#ppt_w", "0");
                    anim_prop(w, ids, e, dur, "ppt_h", "#ppt_h", "0");
                    anim_effect(w, ids, e, dur, "fade", true);
                }
                "floatOut" | "sinkDown" => {
                    let down = a.effect == "sinkDown" || a.option == "down";
                    anim_prop(w, ids, e, dur, "ppt_y", "#ppt_y", if down { "#ppt_y+.1" } else { "#ppt_y-.1" });
                    anim_effect(w, ids, e, dur, "fade", true);
                }
                other => anim_effect(w, ids, e, dur, &filter_of(a, other), true),
            }
            set_vis(w, ids, e, if a.effect == "disappear" { 0 } else { dur.saturating_sub(1) }, false);
        }
        AnimClass::Emphasis => match a.effect.as_str() {
            "spin" | "teeter" => {
                let deg = a.amount.unwrap_or(if a.effect == "teeter" { 4.0 } else { 360.0 });
                let deg = if a.option == "counterClockwise" { -deg.abs() } else { deg };
                let by = (deg.clamp(-36_000.0, 36_000.0) * 60_000.0).round() as i64;
                w.open("p:animRot", A::new().a("by", by));
                cbhvr(w, ids, e, dur, None, &["r"], None);
                w.close("p:animRot");
            }
            "transparency" => {
                w.open0("p:set");
                cbhvr(w, ids, e, dur, None, &["style.opacity"], None);
                w.open0("p:to");
                w.val("p:strVal", format!("{:.2}", (1.0 - a.amount.unwrap_or(0.5)).clamp(0.0, 1.0)));
                w.close("p:to");
                w.close("p:set");
            }
            "darken" | "lighten" | "desaturate" | "complementaryColor" => {
                // The shape's own colour, its hue, saturation or lightness changed.
                let (hue, saturation, lightness) = match a.effect.as_str() {
                    "darken" => (0, -12_549, -25_098),
                    "lighten" => (0, 12_549, 25_098),
                    "desaturate" => (0, -70_196, 0),
                    _ => (10_800_000, 0, 0),
                };
                // Or the colour it goes to, where its file names one.
                if let Some(color) = &a.color {
                    return to_color(w, ids, e, dur, "fillcolor", color);
                }
                w.open("p:animClr", A::new().a("clrSpc", "hsl").a("dir", "cw"));
                cbhvr(w, ids, e, dur, None, &["fillcolor"], None);
                w.open0("p:by");
                w.empty("p:hsl", A::new().a("h", hue).a("s", saturation).a("l", lightness));
                w.close("p:by");
                w.close("p:animClr");
            }
            "underline" => {
                w.open0("p:set");
                cbhvr(w, ids, e, dur, None, &["style.textDecorationUnderline"], None);
                w.open0("p:to");
                w.val("p:strVal", "true");
                w.close("p:to");
                w.close("p:set");
            }
            "fillColor" | "objectColor" | "fontColor" | "lineColor" => {
                let attr = match a.effect.as_str() {
                    "fontColor" => "style.color",
                    "lineColor" => "stroke.color",
                    _ => "fillcolor",
                };
                let c = a.color.clone().unwrap_or(kition_slide_model::Color::theme(kition_slide_color::SchemeSlot::Accent2));
                to_color(w, ids, e, dur, attr, &c);
            }
            "colorPulse" => {
                // There in half the time and back in the other, the fill and the text.
                let c = a.color.clone().unwrap_or(kition_slide_model::Color::theme(kition_slide_color::SchemeSlot::Accent2));
                for attr in ["style.color", "fillcolor"] {
                    w.open("p:animClr", A::new().a("clrSpc", "rgb").a("dir", "cw"));
                    while_plays(w, ids, e, dur, true, attr);
                    w.open0("p:to");
                    super::dml::color(w, &c);
                    w.close("p:to");
                    w.close("p:animClr");
                }
                // For as long the fill is one colour.
                w.open0("p:set");
                while_plays(w, ids, e, dur, false, "fill.type");
                w.open0("p:to");
                w.val("p:strVal", "solid");
                w.close("p:to");
                w.close("p:set");
            }
            _ => {
                let s = a.amount.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(if a.effect == "growShrink" { 1.5 } else { 1.1 });
                let (sx, sy) = match a.option.as_str() {
                    "horizontal" => (s, 1.0),
                    "vertical" => (1.0, s),
                    _ => (s, s),
                };
                w.open0("p:animScale");
                cbhvr(w, ids, e, dur, None, &[], None);
                w.empty(
                    "p:by",
                    A::new().a("x", (sx.clamp(0.01, 100.0) * 100_000.0).round() as i64).a("y", (sy.clamp(0.01, 100.0) * 100_000.0).round() as i64),
                );
                w.close("p:animScale");
            }
        },
        AnimClass::Path => {
            let path = a
                .path
                .clone()
                .filter(|p| !p.trim().is_empty() && p.chars().all(|c| c.is_ascii() && c != '"' && c != '<' && c != '&'))
                .unwrap_or_else(|| {
                    match a.option.as_str() {
                        "up" => "M 0 0 L 0 -0.25",
                        "right" => "M 0 0 L 0.25 0",
                        "left" => "M 0 0 L -0.25 0",
                        _ => "M 0 0 L 0 0.25",
                    }
                    .to_string()
                });
            // The model's path is SVG path syntax; the file's ends with `E`.
            let path = format!("{} E", path.trim_end());
            w.open("p:animMotion", A::new().a("origin", "layout").a("path", path).a("pathEditMode", "relative").a("ptsTypes", ""));
            cbhvr(w, ids, e, dur, None, &["ppt_x", "ppt_y"], None);
            w.close("p:animMotion");
        }
        AnimClass::Media => {
            let cmd = match a.effect.as_str() {
                "pause" => "togglePause",
                "stop" => "stop",
                _ => "playFrom(0.0)",
            };
            w.open("p:cmd", A::new().a("type", "call").a("cmd", cmd));
            cbhvr(w, ids, e, 1, None, &[], None);
            w.close("p:cmd");
        }
    }
}

/// The condition of what goes with effect `own`: when it begins or ends.
fn when(w: &mut W, own: u32, event: &str) {
    w.open0("p:stCondLst");
    w.open("p:cond", A::new().a("evt", event).a("delay", 0));
    w.val("p:tn", own);
    w.close("p:cond");
    w.close("p:stCondLst");
}

/// The sound effect `own` starts with.
fn audio(w: &mut W, own: u32, sound: &str) {
    w.open0("p:audio");
    w.open0("p:cMediaNode");
    w.open("p:cTn", A::new().a("display", 0).a("masterRel", "sameClick"));
    when(w, own, "begin");
    w.open0("p:endCondLst");
    w.open("p:cond", A::new().a("evt", "onStopAudio").a("delay", 0));
    w.open0("p:tgtEl");
    w.empty0("p:sldTgt");
    w.close("p:tgtEl");
    w.close("p:cond");
    w.close("p:endCondLst");
    w.close("p:cTn");
    w.open0("p:tgtEl");
    w.empty("p:sndTgt", A::new().a("r:embed", sound).a("name", SOUND_NAME));
    w.close("p:tgtEl");
    w.close("p:cMediaNode");
    w.close("p:audio");
}

/// What goes with effect `own` besides what it does itself: its sound, and what becomes of the shape
/// after it.
fn beside(w: &mut W, e: &Eff, own: u32) {
    let after = e.a.after.as_deref().filter(|word| kition_slide_model::anim::AFTER.contains(word));
    if after.is_none() && e.sound.is_none() {
        return;
    }
    w.open0("p:subTnLst");
    if let Some(word) = after {
        let element = if word == "dim" { "p:animClr" } else { "p:set" };
        w.open(element, if word == "dim" { A::new().a("clrSpc", "rgb").a("dir", "cw") } else { A::new() });
        w.open("p:cBhvr", A::new().a("override", "childStyle"));
        let once = A::new().a("dur", 1).a("fill", "hold").a("display", 0);
        if word == "hide" {
            w.open("p:cTn", once.a("masterRel", "sameClick").a("afterEffect", 1));
            when(w, own, "end");
            w.close("p:cTn");
        } else {
            w.empty("p:cTn", once.a("masterRel", "nextClick").a("afterEffect", 1));
        }
        tgt(w, e.spid, e.paragraph);
        w.open0("p:attrNameLst");
        w.elt("p:attrName", if word == "dim" { "ppt_c" } else { "style.visibility" });
        w.close("p:attrNameLst");
        w.close("p:cBhvr");
        w.open0("p:to");
        if word == "dim" {
            let color = e.a.after_color.clone();
            super::dml::color(w, &color.unwrap_or(kition_slide_model::Color::theme(kition_slide_color::SchemeSlot::Background2)));
        } else {
            w.val("p:strVal", "hidden");
        }
        w.close("p:to");
        w.close(element);
    }
    if let Some(sound) = e.sound {
        audio(w, own, sound);
    }
    w.close("p:subTnLst");
}

fn node_type(start: AnimStart) -> &'static str {
    match start {
        AnimStart::OnClick => "clickEffect",
        AnimStart::WithPrevious => "withEffect",
        AnimStart::AfterPrevious => "afterEffect",
    }
}

/// How often an effect repeats as its time node says it, in thousandths (`None`: it plays once).
pub(crate) fn repeat_count(repeat: u32) -> Option<String> {
    match repeat {
        u32::MAX => Some("indefinite".to_string()),
        0 | 1 => None,
        n => Some((n.min(10_000) * 1000).to_string()),
    }
}

fn effect_par(w: &mut W, ids: &mut Ids, e: &Eff, old: Option<&Old>) {
    let a = e.a;
    if let (Had::Effect { node, waits }, Some(old)) = (e.old, old) {
        w.open0("p:par");
        w.raw(&old.effect(ids, e, node, waits));
        return w.close("p:par");
    }
    let node = node_type(e.start);
    let preset = crate::maps::preset_for(a);
    let sub = if kition_slide_model::anim::has_spokes(&a.effect) {
        a.spokes.unwrap_or(1)
    } else {
        crate::maps::subtype_from_option(&a.effect, &a.option).or(a.preset_subtype.filter(|_| a.preset_id == Some(preset))).unwrap_or(0)
    };
    let repeat = match e.old {
        Had::Repeat(said) => Some(said.to_string()),
        _ => repeat_count(a.repeat),
    };
    let accel = (a.smooth_start > 0.0).then(|| (a.smooth_start.clamp(0.0, 1.0) * 100_000.0).round() as i64);
    let decel = (a.smooth_end > 0.0).then(|| (a.smooth_end.clamp(0.0, 1.0) * 100_000.0).round() as i64);
    let own = ids.next();
    w.open0("p:par");
    w.open(
        "p:cTn",
        A::new()
            .a("id", own)
            .a("presetID", preset)
            .a("presetClass", a.class.xml())
            .a("presetSubtype", sub)
            .o("repeatCount", repeat)
            .o("accel", accel)
            .o("decel", decel)
            .t("autoRev", a.auto_reverse)
            .a("fill", crate::playback::fill(a.rewind))
            .o("grpId", e.grp)
            .a("nodeType", node)
            .o("p14:presetBounceEnd", bounce(ids, a)),
    );
    w.open0("p:stCondLst");
    w.empty("p:cond", A::new().a("delay", a.delay_ms.min(3_600_000)));
    w.close("p:stCondLst");
    // Text animated word by word or letter by letter: the effect repeats over each, each starting
    // a tenth of the effect's time after the one before.
    let iterate = match a.text_build {
        TextBuild::ByWord => Some("wd"),
        TextBuild::ByLetter => Some("lt"),
        TextBuild::AsOne | TextBuild::ByParagraph => None,
    };
    if let Some(kind) = iterate {
        w.open("p:iterate", A::new().a("type", kind));
        w.empty("p:tmPct", A::new().a("val", 10_000));
        w.close("p:iterate");
    }
    w.open0("p:childTnLst");
    behaviors(w, ids, e);
    w.close("p:childTnLst");
    beside(w, e, own);
    w.close("p:cTn");
    w.close("p:par");
}

/// When the effect has ended, from when its group starts (ms).
fn end_time(e: &Eff) -> u32 {
    e.a.delay_ms.saturating_add(e.length.ceil() as u32).min(3_600_000)
}

/// click groups → after-groups → effects
type Groups<'a> = Vec<(bool, Vec<Vec<Eff<'a>>>)>;

fn group<'a>(effects: Vec<Eff<'a>>) -> Groups<'a> {
    let mut clicks: Groups = vec![];
    for e in effects {
        match e.start {
            AnimStart::OnClick => clicks.push((false, vec![vec![e]])),
            AnimStart::WithPrevious => match clicks.last_mut().and_then(|c| c.1.last_mut()) {
                Some(g) => g.push(e),
                None => clicks.push((true, vec![vec![e]])),
            },
            AnimStart::AfterPrevious => match clicks.last_mut() {
                Some(c) => c.1.push(vec![e]),
                None => clicks.push((true, vec![vec![e]])),
            },
        }
    }
    clicks
}

fn click_pars(w: &mut W, ids: &mut Ids, clicks: &Groups, old: Option<&Old>, interactive: bool) {
    for (ci, (auto, afters)) in clicks.iter().enumerate() {
        w.open0("p:par");
        w.open("p:cTn", A::new().a("id", ids.next()).a("fill", "hold"));
        w.open0("p:stCondLst");
        if interactive && ci == 0 {
            w.empty("p:cond", A::new().a("delay", 0));
        } else {
            w.empty("p:cond", A::new().a("delay", "indefinite"));
            if *auto {
                w.open("p:cond", A::new().a("evt", "onBegin").a("delay", 0));
                w.val("p:tn", 2);
                w.close("p:cond");
            }
        }
        w.close("p:stCondLst");
        w.open0("p:childTnLst");
        let mut t = 0u32;
        for g in afters {
            w.open0("p:par");
            w.open("p:cTn", A::new().a("id", ids.next()).a("fill", "hold"));
            w.open0("p:stCondLst");
            w.empty("p:cond", A::new().a("delay", t));
            w.close("p:stCondLst");
            w.open0("p:childTnLst");
            for e in g {
                effect_par(w, ids, e, old);
            }
            w.close("p:childTnLst");
            w.close("p:cTn");
            w.close("p:par");
            t = t.saturating_add(g.iter().map(end_time).max().unwrap_or(0));
        }
        w.close("p:childTnLst");
        w.close("p:cTn");
        w.close("p:par");
    }
}

/// The paragraphs of `shape` a by-paragraph build plays one after another: those with text, by their
/// place among all of them.
fn paragraphs(shape: &Shape) -> Vec<u32> {
    let all = shape.text.iter().flat_map(|text| text.paragraphs.iter().zip(0..));
    all.filter(|(paragraph, _)| !paragraph.is_empty()).map(|(_, at)| at).take(10_000).collect()
}

/// A digest of a slide's animations ([`timing_digest`]) and of the paragraphs the by-paragraph ones
/// play over: a timing tree says what each paragraph does, so one more or less is another tree.
pub(crate) fn digest(anims: &[Animation], targets: &[TimingTarget], shapes: &[Shape]) -> Option<String> {
    use std::fmt::Write;
    let mut digest = timing_digest(anims, targets)?;
    for a in anims.iter().filter(|a| a.text_build == TextBuild::ByParagraph) {
        let played = find_shape(shapes, a.shape).map(paragraphs).unwrap_or_default();
        digest.push(':');
        let mut rest = played.as_slice();
        while let Some(from) = rest.first() {
            let run = rest.iter().zip(*from..).take_while(|(at, next)| **at == *next).count();
            let _ = write!(digest, "{from}+{run},");
            rest = rest.get(run..).unwrap_or_default();
        }
    }
    Some(digest)
}

/// Write `p:timing` for a slide's animations and how its audio and video play (nothing when it has
/// no animations and every clip plays as one the tree does not name). `sounds` are the relationships
/// of the animations' sounds, `kept` the tree the slide was read with.
pub fn timing(w: &mut W, anims: &[Animation], shapes: &[Shape], idmap: &IdMap, sounds: &HashMap<MediaId, String>, kept: Option<&KeptTiming>) {
    if !anims.iter().any(|a| a.bounce_end > 0.0) && !kept.is_some_and(|kept| BOUNCES.iter().any(|name| kept.xml.contains(name))) {
        return timing_tree(w, anims, shapes, idmap, sounds, kept, false);
    }
    // A bounce is said in a namespace of 2010; a program that does not know it reads the tree without.
    w.open("mc:AlternateContent", A::new().a("xmlns:mc", NS_MC));
    w.open("mc:Choice", A::new().a("xmlns:p14", NS_P14).a("Requires", "p14"));
    timing_tree(w, anims, shapes, idmap, sounds, kept, true);
    w.close("mc:Choice");
    w.open0("mc:Fallback");
    timing_tree(w, anims, shapes, idmap, sounds, kept, false);
    w.close("mc:Fallback");
    w.close("mc:AlternateContent");
}

/// What a slide's old timing tree says of its animations, for those that are still as it has them:
/// their effects are written as they were, keyframes, formulas and all.
struct Old<'a> {
    said: Vec<Said<'a>>,
    /// How the texts it animates are built (`p:bldLst`).
    builds: Vec<&'a El>,
    ns: Vec<(String, String)>,
    /// The id each shape it names is written with, by its id there.
    ids: HashMap<u32, u32>,
}

/// What a slide's old timing tree has of an animation.
#[derive(Clone, Copy)]
enum Has<'o, 'a> {
    Nothing,
    /// The animation itself.
    Effect(&'o Said<'a>),
    /// It as it was before it was changed, repeated as often.
    Repeat(&'o Said<'a>),
}

impl<'a> Old<'a> {
    fn read(kept: &KeptTiming, tree: &'a crate::xml::Doc, shapes: &[Shape], idmap: &IdMap) -> Self {
        let ctx = IdCtx { map: kept.targets.iter().map(|t| (t.spid, t.shape)).collect(), ..Default::default() };
        Old {
            said: said(&ctx, &tree.root, shapes, &mut |_| None),
            builds: tree.root.child("bldLst").into_iter().flat_map(El::elements).collect(),
            ns: tree.ns_decls(),
            ids: kept.targets.iter().filter_map(|t| Some((t.spid, idmap.get(t.shape)?))).collect(),
        }
    }

    /// Whether the effect of time node `node` can be written in another tree: it names shapes that
    /// are still there and no time node but its own.
    fn whole(&self, node: &El) -> bool {
        let mut spids = vec![];
        crate::read::timing::collect_spids(node, &mut spids, 0);
        let (mut inner, mut named) = (vec![node], vec![]);
        node.find_all("cTn", &mut inner);
        node.find_all("tn", &mut named);
        spids.iter().all(|spid| self.ids.contains_key(spid))
            && named.iter().all(|tn| inner.iter().any(|ctn| ctn.attr("id").is_some_and(|id| tn.attr("val") == Some(id))))
    }

    /// What the tree has of each of `anims`.
    fn has(&self, anims: &[Animation]) -> Vec<Has<'_, 'a>> {
        // What the effect itself depends on: not what starts it or its sound, nor the file's own
        // numbers for it.
        let effect = |a: &Animation| Animation {
            start: AnimStart::default(),
            delay_ms: 0,
            trigger: None,
            sound: None,
            preset_id: None,
            preset_subtype: None,
            ..a.clone()
        };
        let old: Vec<(Animation, bool, &Said)> =
            self.said.iter().map(|said| (effect(&said.animation), said.nodes.iter().all(|node| self.whole(node.ctn)), said)).collect();
        let mut taken = vec![false; old.len()];
        let mut out: Vec<Has> = anims.iter().map(|_| Has::Nothing).collect();
        // The very same ones first, then those only started another way, then those changed.
        for pass in 0..3 {
            for (a, out) in anims.iter().zip(&mut out).filter(|(_, out)| matches!(out, Has::Nothing)) {
                let bare = effect(a);
                let found = old.iter().zip(&mut taken).find(|((had, whole, said), taken)| {
                    let b = &said.animation;
                    !**taken
                        && match pass {
                            0 => *whole && *had == bare && (b.start, b.delay_ms, b.trigger) == (a.start, a.delay_ms, a.trigger),
                            1 => *whole && *had == bare,
                            _ => (b.shape, b.class, &b.effect, b.repeat) == (a.shape, a.class, &a.effect, a.repeat),
                        }
                });
                if let Some(((.., said), taken)) = found {
                    *taken = true;
                    *out = if pass < 2 { Has::Effect(said) } else { Has::Repeat(said) };
                }
            }
        }
        out
    }

    /// The time node of effect `e`, written as `node` has it: its numbers, its shape's id, what
    /// starts it and its sound are its own.
    fn effect(&self, ids: &mut Ids, e: &Eff, node: &El, waits: bool) -> String {
        fn number(e: &mut El, ids: &mut Ids, new: &mut HashMap<String, String>, depth: usize) {
            if depth > crate::xml::MAX_DEPTH {
                return;
            }
            if e.is("cTn")
                && let Some((_, id)) = e.attrs.iter_mut().find(|(k, _)| k == "id")
            {
                let to = ids.next().to_string();
                new.insert(std::mem::replace(id, to.clone()), to);
            }
            e.elements_mut().for_each(|c| number(c, ids, new, depth + 1));
        }
        fn name(e: &mut El, new: &HashMap<String, String>, shapes: &HashMap<u32, u32>, depth: usize) {
            if depth > crate::xml::MAX_DEPTH {
                return;
            }
            let node = e.is("tn");
            for (key, value) in &mut e.attrs {
                let to = match key.as_str() {
                    "val" if node => new.get(value.as_str()).cloned(),
                    "spid" => value.trim().parse().ok().and_then(|spid: u32| shapes.get(&spid)).map(u32::to_string),
                    _ => None,
                };
                if let Some(to) = to {
                    *value = to;
                }
            }
            e.elements_mut().for_each(|c| name(c, new, shapes, depth + 1));
        }
        let mut node = node.clone();
        let own = ids.0 + 1;
        let mut new = HashMap::new();
        number(&mut node, ids, &mut new, 0);
        name(&mut node, &new, &self.ids, 0);
        node.set_attr("nodeType", node_type(e.start));
        // A clip's play effect of no group could be read as the clip's own autoplay.
        if let Some(grp) = e.grp.filter(|_| node.has_attr("grpId") || e.a.class == AnimClass::Media) {
            node.set_attr("grpId", &grp.to_string());
        }
        if !waits {
            wait(&mut node, e.a.delay_ms.min(3_600_000));
        }
        if !ids.1 {
            steady(&mut node, 0);
        }
        match e.sound {
            None => silence(&mut node),
            Some(sound) if sounds(&node) => name_sound(&mut node, Some(sound)),
            Some(sound) => {
                let mut xml = W::frag();
                audio(&mut xml, own, sound);
                let audio = crate::xml::parse(xml.s.as_bytes()).map(|audio| crate::xml::Node::El(audio.root));
                if !node.elements().any(|e| e.is("subTnLst")) {
                    node.children.push(crate::xml::Node::El(El { name: "p:subTnLst".into(), ..Default::default() }));
                }
                if let (Some(beside), Ok(audio)) = (node.elements_mut().find(|e| e.is("subTnLst")), audio) {
                    beside.children.push(audio);
                }
            }
        }
        crate::read::keep_xml(&node, &self.ns)
    }

    /// The entries of the build list for the effects of group `group` of the shape the tree calls
    /// `spid`.
    fn builds(&self, spid: u32, group: u32) -> impl Iterator<Item = &'a El> {
        self.builds.iter().copied().filter(move |build| build.u32("spid") == Some(spid) && build.u32("grpId").unwrap_or(0) == group)
    }
}

/// Sets how long an effect waits once it is started.
fn wait(effect: &mut El, delay: u32) {
    let delay = delay.to_string();
    let list = effect.elements_mut().find(|e| e.is("stCondLst"));
    if let Some(cond) = list.and_then(|list| list.elements_mut().next()) {
        cond.set_attr("delay", &delay);
    } else {
        let cond = El { name: "p:cond".into(), attrs: vec![("delay".into(), delay)], ..Default::default() };
        let list = El { name: "p:stCondLst".into(), children: vec![crate::xml::Node::El(cond)], ..Default::default() };
        effect.children.insert(0, crate::xml::Node::El(list));
    }
}

/// Takes what a tree says of bounces from it.
fn steady(e: &mut El, depth: usize) {
    if depth > crate::xml::MAX_DEPTH {
        return;
    }
    e.attrs.retain(|(k, _)| !BOUNCES.contains(&k.as_str()));
    e.elements_mut().for_each(|c| steady(c, depth + 1));
}

/// Whether `e` is the sound an effect starts with.
fn is_sound(e: &El) -> bool {
    e.is("audio") && e.find("sndTgt").is_some()
}

fn sounds(effect: &El) -> bool {
    effect.child("subTnLst").is_some_and(|beside| beside.elements().any(is_sound))
}

/// Has the sound of an effect's time node, if it starts with one, name `sound`; `None`: no sound, as
/// a kept tree has it ([`KeptTiming`]).
pub(crate) fn name_sound(effect: &mut El, sound: Option<&str>) {
    fn target(e: &mut El, sound: Option<&str>, depth: usize) {
        if depth > crate::xml::MAX_DEPTH {
            return;
        }
        if e.is("sndTgt") {
            e.attrs = sound.map(|sound| ("r:embed".to_string(), sound.to_string())).into_iter().collect();
            e.attrs.push(("name".into(), SOUND_NAME.into()));
        }
        e.elements_mut().for_each(|c| target(c, sound, depth + 1));
    }
    if let Some(beside) = effect.elements_mut().find(|e| e.is("subTnLst")) {
        beside.elements_mut().filter(|e| is_sound(e)).for_each(|e| target(e, sound, 0));
    }
}

/// Takes the sound from an effect's time node.
fn silence(effect: &mut El) {
    if let Some(beside) = effect.elements_mut().find(|e| e.is("subTnLst")) {
        beside.children.retain(|c| !matches!(c, crate::xml::Node::El(e) if is_sound(e)));
    }
    effect.children.retain(|c| !matches!(c, crate::xml::Node::El(e) if e.is("subTnLst") && e.elements().next().is_none()));
}

/// The `p:timing` element of [`timing`]; `bounces`: with how the effects bounce.
pub(crate) fn timing_tree(
    w: &mut W,
    anims: &[Animation],
    shapes: &[Shape],
    idmap: &IdMap,
    sounds: &HashMap<MediaId, String>,
    kept: Option<&KeptTiming>,
    bounces: bool,
) {
    let tree = kept.and_then(|kept| crate::xml::parse(kept.xml.as_bytes()).ok()).filter(|tree| tree.root.is("timing"));
    let kept = kept.zip(tree.as_ref());
    if let Some(mut tree) = kept.and_then(|(kept, tree)| kept_tree(kept, &tree.root, anims, shapes, idmap, sounds)) {
        if !bounces {
            steady(&mut tree, 0);
        }
        return w.raw(&tree.to_xml());
    }
    let old = kept.map(|(kept, tree)| Old::read(kept, tree, shapes, idmap));
    let has = old.as_ref().map_or_else(|| vec![Has::Nothing; anims.len()], |old| old.has(anims));
    // The build groups of each shape: an effect that stays as it was keeps its own.
    let mut groups: HashSet<(u32, u32)> = HashSet::new();
    for (a, has) in anims.iter().zip(&has) {
        if let (Some(spid), Has::Effect(said)) = (idmap.get(a.shape), has) {
            groups.insert((spid, said.group));
        }
    }
    // The clips the tree says something of. Those that play by themselves start the main sequence
    // together, before its animations, which do not wait for them.
    let clips: Vec<(u32, &kition_slide_model::MediaClip, Playback)> = crate::playback::clips(shapes)
        .into_iter()
        .filter_map(|(id, clip)| Some((idmap.get(id)?, clip, Playback::of(clip))))
        .filter(|(_, _, playback)| *playback != Playback::default())
        .collect();
    let play = Animation { class: AnimClass::Media, effect: "play".into(), duration_ms: 0, ..Default::default() };
    let mut main: Vec<Eff> = clips
        .iter()
        .filter(|(_, _, playback)| playback.autoplay)
        .enumerate()
        .map(|(at, (spid, ..))| Eff {
            a: &play,
            sound: None,
            spid: *spid,
            start: if at == 0 { AnimStart::AfterPrevious } else { AnimStart::WithPrevious },
            paragraph: None,
            grp: None,
            old: Had::Nothing,
            length: 0.0,
        })
        .collect();
    let mut triggered: Vec<(u32, Vec<Eff>)> = vec![];
    let mut builds: Vec<Build> = vec![];
    for (a, has) in anims.iter().zip(&has).take(10_000) {
        let Some(spid) = idmap.get(a.shape) else {
            log::warn!("pptx: animation on missing shape {} skipped", a.shape);
            continue;
        };
        let Some(shape) = find_shape(shapes, a.shape) else { continue };
        let is_text_sp = matches!(shape.kind, ShapeKind::Shape) && shape.text.as_ref().is_some_and(|t| !t.is_empty());
        let played = if a.text_build == TextBuild::ByParagraph && is_text_sp { paragraphs(shape) } else { vec![] };
        let said = match has {
            // A text with nothing left to build is animated as one.
            Has::Effect(said) if a.text_build != TextBuild::ByParagraph || !played.is_empty() => Some(*said),
            _ => None,
        };
        let grp = match said {
            Some(said) => said.group,
            None => (0..).find(|grp| groups.insert((spid, *grp))).unwrap_or(0),
        };
        let repeat = match has {
            Has::Effect(said) | Has::Repeat(said) => {
                said.nodes.first().and_then(|node| node.ctn.attr("repeatCount")).map_or(Had::Nothing, Had::Repeat)
            }
            Has::Nothing => Had::Nothing,
        };
        let sound = a.sound.and_then(|id| sounds.get(&id)).map(String::as_str);
        let units = match (a.text_build, &shape.text) {
            (build @ (TextBuild::ByWord | TextBuild::ByLetter), Some(text)) if a.paragraph.is_none() => text_units(text, build).1,
            _ => 1,
        };
        let length = a.play_ms() + a.apart_ms() * units.saturating_sub(1) as f64;
        let waits = said.is_some_and(|said| said.animation.delay_ms == a.delay_ms);
        let mut effs = vec![];
        for (k, paragraph) in played.iter().enumerate() {
            let node = said.and_then(|said| said.nodes.iter().find(|node| paragraph_of(node.ctn) == Some(*paragraph)));
            let start = match (k, node, said) {
                (0, ..) => a.start,
                // Paragraphs that came in together still do.
                (_, Some(node), Some(said)) if said.animation.start == a.start => start_of(node.ctn),
                _ if a.start == AnimStart::OnClick => AnimStart::OnClick,
                _ => AnimStart::AfterPrevious,
            };
            effs.push(Eff { a, sound, spid, start, paragraph: Some(*paragraph), grp: Some(grp), old: repeat.or_node(node, waits), length });
        }
        if played.is_empty() {
            let old = repeat.or_node(said.and_then(|said| said.nodes.first()), waits);
            effs.push(Eff { a, sound, spid, start: a.start, paragraph: a.paragraph, grp: Some(grp), old, length });
        }
        let said = said.map(|said| (said.spid, said.group));
        if said.is_some() || (matches!(shape.kind, ShapeKind::Shape) && shape.text.is_some()) {
            match builds.iter_mut().find(|build| (build.spid, build.grp) == (spid, grp)) {
                Some(build) => build.by_para |= !played.is_empty(),
                None => builds.push(Build { spid, grp, by_para: !played.is_empty(), said }),
            }
        }
        match a.trigger.and_then(|t| idmap.get(t)) {
            Some(t) => match triggered.iter_mut().find(|(s, _)| *s == t) {
                Some((_, v)) => v.extend(effs),
                None => triggered.push((t, effs)),
            },
            None => main.extend(effs),
        }
    }
    if main.is_empty() && triggered.is_empty() && clips.is_empty() {
        return;
    }
    let mut ids = Ids(0, bounces);
    w.open0("p:timing");
    w.open0("p:tnLst");
    w.open0("p:par");
    w.open("p:cTn", A::new().a("id", ids.next()).a("dur", "indefinite").a("restart", "never").a("nodeType", "tmRoot"));
    w.open0("p:childTnLst");
    if !main.is_empty() {
        let clicks = group(main);
        w.open("p:seq", A::new().a("concurrent", 1).a("nextAc", "seek"));
        w.open("p:cTn", A::new().a("id", ids.next()).a("dur", "indefinite").a("nodeType", "mainSeq"));
        w.open0("p:childTnLst");
        click_pars(w, &mut ids, &clicks, old.as_ref(), false);
        w.close("p:childTnLst");
        w.close("p:cTn");
        w.open0("p:prevCondLst");
        w.open("p:cond", A::new().a("evt", "onPrev").a("delay", 0));
        w.open0("p:tgtEl");
        w.empty0("p:sldTgt");
        w.close("p:tgtEl");
        w.close("p:cond");
        w.close("p:prevCondLst");
        w.open0("p:nextCondLst");
        w.open("p:cond", A::new().a("evt", "onNext").a("delay", 0));
        w.open0("p:tgtEl");
        w.empty0("p:sldTgt");
        w.close("p:tgtEl");
        w.close("p:cond");
        w.close("p:nextCondLst");
        w.close("p:seq");
    }
    for (trig, effs) in triggered {
        // Everything a trigger starts plays from its click.
        let effs: Vec<Eff> = effs
            .into_iter()
            .enumerate()
            .map(|(i, e)| Eff {
                start: if i == 0 {
                    AnimStart::OnClick
                } else if e.start == AnimStart::OnClick {
                    AnimStart::AfterPrevious
                } else {
                    e.start
                },
                ..e
            })
            .collect();
        let clicks = group(effs);
        let trig_cond = |w: &mut W| {
            w.open("p:cond", A::new().a("evt", "onClick").a("delay", 0));
            w.open0("p:tgtEl");
            w.empty("p:spTgt", A::new().a("spid", trig));
            w.close("p:tgtEl");
            w.close("p:cond");
        };
        w.open("p:seq", A::new().a("concurrent", 1).a("nextAc", "seek"));
        w.open(
            "p:cTn",
            A::new()
                .a("id", ids.next())
                .a("restart", "whenNotActive")
                .a("fill", "hold")
                .a("evtFilter", "cancelBubble")
                .a("nodeType", "interactiveSeq"),
        );
        w.open0("p:stCondLst");
        trig_cond(w);
        w.close("p:stCondLst");
        w.open("p:endSync", A::new().a("evt", "end").a("delay", 0));
        w.empty("p:rtn", A::new().a("val", "all"));
        w.close("p:endSync");
        w.open0("p:childTnLst");
        click_pars(w, &mut ids, &clicks, old.as_ref(), true);
        w.close("p:childTnLst");
        w.close("p:cTn");
        w.open0("p:nextCondLst");
        trig_cond(w);
        w.close("p:nextCondLst");
        w.close("p:seq");
    }
    for (spid, clip, playback) in clips {
        playback.write(w, ids.next(), spid, clip.video);
    }
    w.close("p:childTnLst");
    w.close("p:cTn");
    w.close("p:par");
    w.close("p:tnLst");
    let mut list = W::frag();
    for build in &builds {
        build.write(&mut list, old.as_ref());
    }
    if !list.s.is_empty() {
        w.open0("p:bldLst");
        w.raw(&list.s);
        w.close("p:bldLst");
    }
    w.close("p:timing");
}

/// How the text of a shape is built by the effects of one group (`p:bldLst`).
struct Build {
    spid: u32,
    grp: u32,
    by_para: bool,
    /// What the old tree calls the shape and the group, if its effects stayed as they were.
    said: Option<(u32, u32)>,
}

impl Build {
    fn write(&self, w: &mut W, old: Option<&Old>) {
        let Some(((spid, group), old)) = self.said.zip(old) else {
            return w.empty(
                "p:bldP",
                A::new().a("spid", self.spid).a("grpId", self.grp).o("build", self.by_para.then_some("p")).t("animBg", !self.by_para),
            );
        };
        for build in old.builds(spid, group) {
            let mut build = build.clone();
            build.set_attr("spid", &self.spid.to_string());
            // Its paragraphs are built by other effects now.
            if !self.by_para && build.attr("build") == Some("p") {
                build.attrs.retain(|(k, _)| k != "build");
                build.set_attr("animBg", "1");
            }
            w.raw(&crate::read::keep_xml(&build, &old.ns));
        }
    }
}

/// A slide's kept timing tree (see [`KeptTiming`]) with its shape ids and its animations' sounds as
/// written, while `anims` are still the animations it was read with, the clips of `shapes` play as
/// it says and every shape it names is still on the slide. `None`: build the timing from the
/// animations and the clips.
fn kept_tree(k: &KeptTiming, tree: &El, anims: &[Animation], shapes: &[Shape], idmap: &IdMap, sounds: &HashMap<MediaId, String>) -> Option<El> {
    if digest(anims, &k.targets, shapes)? != k.digest {
        return None;
    }
    let shape = |spid: u32| k.targets.iter().find(|t| t.spid == spid).map(|t| t.shape);
    if !crate::playback::agrees(tree, shapes, &shape) {
        return None;
    }
    let mut root = tree.clone();
    let written = |spid: u32| idmap.get(shape(spid)?);
    fn rewrite(e: &mut El, f: &dyn Fn(u32) -> Option<u32>, depth: usize) -> bool {
        if depth > crate::xml::MAX_DEPTH {
            return false;
        }
        if let Some((_, v)) = e.attrs.iter_mut().find(|(k, _)| k == "spid") {
            match v.trim().parse::<u32>().ok().and_then(f) {
                Some(n) => *v = n.to_string(),
                None => return false,
            }
        }
        e.elements_mut().all(|c| rewrite(c, f, depth + 1))
    }
    if !rewrite(&mut root, &written, 0) {
        return None;
    }
    if anims.iter().any(|a| a.sound.is_some()) {
        let ctx = IdCtx { map: k.targets.iter().map(|t| (t.spid, t.shape)).collect(), ..Default::default() };
        let said = said(&ctx, tree, shapes, &mut |_| None);
        let sound_at = |at: usize| {
            let (_, a) = said.iter().zip(anims).find(|(said, _)| said.nodes.iter().any(|node| node.at == at))?;
            sounds.get(&a.sound?)
        };
        each_effect(&mut root, &mut |at, effect| match sound_at(at) {
            Some(sound) => name_sound(effect, Some(sound)),
            None => silence(effect),
        });
    }
    Some(root)
}
