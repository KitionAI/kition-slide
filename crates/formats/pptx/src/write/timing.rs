//! Transitions and the animation timing tree.

use std::collections::HashMap;

use kition_slide_model::anim::{AnimClass, AnimStart, Animation, TextBuild, Transition};
use kition_slide_model::{MediaId, Shape, ShapeKind, find_shape};

use super::shapes::IdMap;
use super::{Exp, Out};
use crate::opc::{NS_MC, NS_P14, NS_P15, NS_P159};
use crate::playback::Playback;
use crate::xml::{A, W};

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
    let snd = |w: &mut W| {
        if let Some(r) = &sound {
            w.open0("p:sndAc");
            w.open0("p:stSnd");
            w.empty("p:snd", A::new().a("r:embed", r).a("name", "sound.wav"));
            w.close("p:stSnd");
            w.close("p:sndAc");
        }
    };
    let mut effect = W::frag();
    let ns = if t.kind == "none" { Some("p") } else { super::super::maps::transition_to_xml(&mut effect, &t.kind, &t.option) };
    let ns = match ns {
        Some(ns) => ns,
        None => {
            // Unknown kind: write the kept element if there is one, else a fade.
            if let Some(raw) = &t.raw
                && let Ok(d) = crate::xml::parse(raw.as_bytes())
                && let Some(e) = d.root.elements().find(|e| !matches!(e.local(), "sndAc" | "extLst"))
                && !crate::read::has_rel_refs(e)
            {
                let prefix = e.prefix().to_string();
                let mut ns_decl = d.ns_decls();
                ns_decl.retain(|(k, _)| k == &format!("xmlns:{prefix}"));
                let mut e2 = e.clone();
                for (k, v) in ns_decl {
                    e2.attrs.push((k, v));
                }
                effect.raw(&e2.to_xml());
                match prefix.as_str() {
                    "p14" => "p14",
                    "p15" => "p15",
                    "p159" => "p159",
                    "p" => "p",
                    _ => {
                        effect = W::frag();
                        effect.empty0("p:fade");
                        "p"
                    }
                }
            } else {
                effect.empty0("p:fade");
                "p"
            }
        }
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
    w.close("p:transition");
    w.close("mc:Fallback");
    w.close("mc:AlternateContent");
}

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
                    anim_prop(w, ids, e, dur, "ppt_y", "#ppt_y", if a.option == "down" { "#ppt_y-.1" } else { "#ppt_y+.1" });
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
                w.open("p:animClr", A::new().a("clrSpc", "rgb").a("dir", "cw"));
                cbhvr(w, ids, e, dur, None, &[attr], None);
                w.open0("p:to");
                super::dml::color(w, &c);
                w.close("p:to");
                w.close("p:animClr");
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

/// What goes with effect `own` besides what it does itself: its sound, and what becomes of the shape
/// after it.
fn beside(w: &mut W, e: &Eff, own: u32) {
    let after = e.a.after.as_deref().filter(|word| kition_slide_model::anim::AFTER.contains(word));
    if after.is_none() && e.sound.is_none() {
        return;
    }
    let when = |w: &mut W, event: &str| {
        w.open0("p:stCondLst");
        w.open("p:cond", A::new().a("evt", event).a("delay", 0));
        w.val("p:tn", own);
        w.close("p:cond");
        w.close("p:stCondLst");
    };
    w.open0("p:subTnLst");
    if let Some(word) = after {
        let element = if word == "dim" { "p:animClr" } else { "p:set" };
        w.open(element, if word == "dim" { A::new().a("clrSpc", "rgb").a("dir", "cw") } else { A::new() });
        w.open("p:cBhvr", A::new().a("override", "childStyle"));
        let once = A::new().a("dur", 1).a("fill", "hold").a("display", 0);
        if word == "hide" {
            w.open("p:cTn", once.a("masterRel", "sameClick").a("afterEffect", 1));
            when(w, "end");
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
        w.open0("p:audio");
        w.open0("p:cMediaNode");
        w.open("p:cTn", A::new().a("display", 0).a("masterRel", "sameClick"));
        when(w, "begin");
        w.open0("p:endCondLst");
        w.open("p:cond", A::new().a("evt", "onStopAudio").a("delay", 0));
        w.open0("p:tgtEl");
        w.empty0("p:sldTgt");
        w.close("p:tgtEl");
        w.close("p:cond");
        w.close("p:endCondLst");
        w.close("p:cTn");
        w.open0("p:tgtEl");
        w.empty("p:sndTgt", A::new().a("r:embed", sound).a("name", "sound.wav"));
        w.close("p:tgtEl");
        w.close("p:cMediaNode");
        w.close("p:audio");
    }
    w.close("p:subTnLst");
}

fn effect_par(w: &mut W, ids: &mut Ids, e: &Eff, first_in_click: bool) {
    let a = e.a;
    let node = match e.start {
        AnimStart::OnClick => "clickEffect",
        AnimStart::WithPrevious => "withEffect",
        AnimStart::AfterPrevious => "afterEffect",
    };
    let _ = first_in_click;
    let preset = crate::maps::preset_for(a);
    let sub = if kition_slide_model::anim::has_spokes(&a.effect) {
        a.spokes.unwrap_or(1)
    } else {
        crate::maps::subtype_from_option(&a.effect, &a.option).or(a.preset_subtype.filter(|_| a.preset_id == Some(preset))).unwrap_or(0)
    };
    let repeat = match a.repeat {
        u32::MAX => Some("indefinite".to_string()),
        0 | 1 => None,
        n => Some((n.min(10_000) * 1000).to_string()),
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

fn end_time(e: &Eff) -> u32 {
    let rep = match e.a.repeat {
        0 | 1 => 1,
        u32::MAX => 1,
        n => n.min(100),
    };
    e.a.delay_ms.saturating_add(e.a.duration_ms.saturating_mul(rep)).min(3_600_000)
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

fn click_pars(w: &mut W, ids: &mut Ids, clicks: &Groups, interactive: bool) {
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
            for (i, e) in g.iter().enumerate() {
                effect_par(w, ids, e, i == 0);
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

fn para_count(s: &Shape) -> u32 {
    s.text.as_ref().map(|t| t.paragraphs.iter().filter(|p| !p.is_empty()).count()).unwrap_or(0).min(10_000) as u32
}

/// Write `p:timing` for a slide's animations and how its audio and video play (nothing when it has
/// no animations and every clip plays as one the tree does not name). `sounds` are the relationships
/// of the animations' sounds.
pub fn timing(w: &mut W, anims: &[Animation], shapes: &[Shape], idmap: &IdMap, sounds: &HashMap<MediaId, String>) {
    if !anims.iter().any(|a| a.bounce_end > 0.0) {
        return timing_tree(w, anims, shapes, idmap, sounds, false);
    }
    // A bounce is said in a namespace of 2010; a program that does not know it reads the tree without.
    w.open("mc:AlternateContent", A::new().a("xmlns:mc", NS_MC));
    w.open("mc:Choice", A::new().a("xmlns:p14", NS_P14).a("Requires", "p14"));
    timing_tree(w, anims, shapes, idmap, sounds, true);
    w.close("mc:Choice");
    w.open0("mc:Fallback");
    timing_tree(w, anims, shapes, idmap, sounds, false);
    w.close("mc:Fallback");
    w.close("mc:AlternateContent");
}

/// The `p:timing` element of [`timing`]; `bounces`: with how the effects bounce.
pub(crate) fn timing_tree(w: &mut W, anims: &[Animation], shapes: &[Shape], idmap: &IdMap, sounds: &HashMap<MediaId, String>, bounces: bool) {
    let mut grp_count: std::collections::HashMap<u32, u32> = Default::default();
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
        })
        .collect();
    let mut triggered: Vec<(u32, Vec<Eff>)> = vec![];
    let mut bld: Vec<(u32, u32, bool)> = vec![];
    for a in anims.iter().take(10_000) {
        let Some(spid) = idmap.get(a.shape) else {
            log::warn!("pptx: animation on missing shape {} skipped", a.shape);
            continue;
        };
        let Some(shape) = find_shape(shapes, a.shape) else { continue };
        let grp = {
            let c = grp_count.entry(spid).or_insert(0);
            let g = *c;
            *c += 1;
            g
        };
        let is_text_sp = matches!(shape.kind, ShapeKind::Shape) && shape.text.as_ref().is_some_and(|t| !t.is_empty());
        let by_para = a.text_build == TextBuild::ByParagraph && is_text_sp && para_count(shape) > 0;
        let mut effs = vec![];
        let sound = a.sound.and_then(|id| sounds.get(&id)).map(String::as_str);
        if by_para {
            // Paragraph indices in the file count empty paragraphs too.
            let idxs: Vec<u32> = shape
                .text
                .as_ref()
                .map(|t| t.paragraphs.iter().enumerate().filter(|(_, p)| !p.is_empty()).map(|(i, _)| i as u32).collect())
                .unwrap_or_default();
            for (k, pi) in idxs.into_iter().enumerate() {
                let start = if k == 0 {
                    a.start
                } else if a.start == AnimStart::OnClick {
                    AnimStart::OnClick
                } else {
                    AnimStart::AfterPrevious
                };
                effs.push(Eff { a, sound, spid, start, paragraph: Some(pi), grp: Some(grp) });
            }
        } else {
            effs.push(Eff { a, sound, spid, start: a.start, paragraph: a.paragraph, grp: Some(grp) });
        }
        if matches!(shape.kind, ShapeKind::Shape) && shape.text.is_some() {
            bld.push((spid, grp, by_para));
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
        click_pars(w, &mut ids, &clicks, false);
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
        click_pars(w, &mut ids, &clicks, true);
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
    if !bld.is_empty() {
        w.open0("p:bldLst");
        for (spid, grp, by_para) in bld {
            w.empty("p:bldP", A::new().a("spid", spid).a("grpId", grp).o("build", by_para.then_some("p")).t("animBg", !by_para));
        }
        w.close("p:bldLst");
    }
    w.close("p:timing");
}

/// A slide's kept timing tree (see [`kition_slide_model::anim::KeptTiming`]) with its shape ids as
/// written, while `anims` are still the animations it was read with, the clips of `shapes` play as
/// it says and every shape it names is still on the slide. `None`: build the timing from the
/// animations and the clips.
pub fn kept_xml(k: &kition_slide_model::anim::KeptTiming, anims: &[Animation], shapes: &[Shape], idmap: &IdMap) -> Option<String> {
    if kition_slide_model::anim::timing_digest(anims, &k.targets)? != k.digest {
        return None;
    }
    let mut root = crate::xml::parse(k.xml.as_bytes()).ok()?.root;
    if !root.is("timing") {
        return None;
    }
    if !crate::playback::agrees(&root, shapes, &|spid| k.targets.iter().find(|t| t.spid == spid).map(|t| t.shape)) {
        return None;
    }
    let written = |spid: u32| k.targets.iter().find(|t| t.spid == spid).and_then(|t| idmap.get(t.shape));
    fn rewrite(e: &mut crate::xml::El, f: &dyn Fn(u32) -> Option<u32>, depth: usize) -> bool {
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
    rewrite(&mut root, &written, 0).then(|| root.to_xml())
}
