//! Animations tab and Animation Pane.

use std::sync::Arc;

use kition_slide_model::anim::{AFTER, ANIMATIONS, AnimClass, AnimStart, Animation, TextBuild, WHEEL_SPOKES, animation_info, has_color, has_spokes};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "animation.set",
            "Animation Styles",
            ["Animations", "Animation"],
            None,
            "{effect: fade|fly|zoom|wipe|appear|spin|pulse|fadeOut|lines|… (animation.list), category?: entrance|emphasis|exit|path|media, option? (a word from the effect's options in animation.list), spokes?: 1|2|3|4|8 (wheel, wheelOut), start?: onClick|withPrevious|afterPrevious, duration?: ms, delay?: ms, points?: [[dx, dy]] (customPath: where the path goes, in points from the shape's place), smooth?: bool (customPath: a curve through the points), closed?: bool (customPath: back to the start), ids?, index?: int (this one animation), indices?: [int] (these animations), onSlide?: int (the slide the ids are on, from 1)} — replaces the shapes' animations, or only the ones `index` or `indices` name (places in animation.get, from 0), each keeping its place and trigger, and its start and delay unless given",
            has_selection,
            set
        ),
        cmd!(
            "animation.add",
            "Add Animation",
            ["Animations", "Advanced Animation"],
            None,
            "{effect, category?, option?, spokes?: 1|2|3|4|8 (wheel, wheelOut), start?: onClick|withPrevious|afterPrevious, duration?: ms, delay?: ms, points?: [[dx, dy]] (customPath: where the path goes, in points from the shape's place), smooth?: bool, closed?: bool, ids?}",
            has_selection,
            add
        ),
        cmd!(
            "animation.remove",
            "Remove Animation",
            ["Animation Pane"],
            None,
            "{index} | {indices: [int]} | {ids?} (all of the shapes' animations)",
            has_slide,
            remove
        ),
        cmd!("animation.move", "Reorder Animation", ["Animations", "Timing"], None, "{index, to}", has_slide, move_anim),
        cmd!(
            "animation.timing",
            "Timing",
            ["Animations", "Timing"],
            None,
            "{index? (else selected shapes), indices?: [int], start?: onClick|withPrevious|afterPrevious, duration?: ms, delay?: ms, repeat?: n | untilNextClick, rewind?: bool, trigger?: shape id | null}",
            has_slide,
            timing
        ),
        cmd!(
            "animation.options",
            "Effect Options",
            ["Animations", "Animation"],
            None,
            "{option? (a word from the effect's options in animation.list), textBuild?: asOne|byParagraph|byWord|byLetter, spokes?: 1|2|3|4|8 (wheel, wheelOut), color? (the effects that change a colour), amount?: number (spin: degrees, growShrink: a scale, transparency: 0..1), after?: dim|hide|hideOnNextClick | null (nothing), afterColor? (dim), smoothStart?: 0..1, smoothEnd?: 0..1, bounceEnd?: 0..1, autoReverse?: bool, index?, indices?: [int]}",
            has_slide,
            options
        ),
        cmd!("animation.clear", "Remove All Animations", [], None, "{id?: slide id}", has_slide, clear),
        cmd!(
            noundo "animation.painter",
            "Animation Painter",
            ["Animations", "Advanced Animation"],
            Some("Alt+Shift+C"),
            "{sticky?: bool, id?}",
            has_selection,
            painter_pick
        ),
        cmd!(
            "animation.sound",
            "Sound",
            ["Animation Pane"],
            None,
            "{sound?: chime|applause|click|drumRoll|whoosh|… (one of the kit's own) | null, path?, data?: base64 (a sound file), name?, index?, indices?: [int], ids?}",
            has_slide,
            sound
        ),
        cmd!("animation.painterApply", "Apply Animation", [], Some("Alt+Shift+V"), "{ids?}", has_selection, painter_apply),
        cmd!(query "animation.list", "Animation Gallery", [], None, "{} → [{id, label, category, options, spokes? (wheel, wheelOut)}]", always, list),
        cmd!(query "animation.get", "Animations on Slide", [], None, "{id?: slide id} → [animation]", has_slide, get),
    ]
}

/// The word `value` names among `words` (a stored enum's serde words), or an error that names
/// the parameter, what it got and the words it takes.
fn word<T: serde::de::DeserializeOwned>(cmd: &str, key: &str, value: &Value, words: &[&str]) -> Result<T> {
    value
        .as_str()
        .filter(|w| words.contains(w))
        .and_then(|w| serde_json::from_value(json!(w)).ok())
        .ok_or_else(|| bad(cmd, format!("`{key}` is {value}: one of {}", words.join(", "))))
}

/// The animations of the slide a command is for.
enum Which {
    /// These, by their place in the slide's list.
    Places(Vec<usize>),
    /// All of these shapes' (`ids`, else the selection).
    Shapes(Vec<ShapeId>),
}

impl Which {
    fn has(&self, place: usize, a: &Animation) -> bool {
        match self {
            Which::Places(places) => places.contains(&place),
            Which::Shapes(shapes) => shapes.contains(&a.shape),
        }
    }
}

/// What `index` (one place), `indices` (several) or `ids` name, for command `cmd`: each place
/// one the slide's list has.
fn named_animations(s: &Session, p: &Value, cmd: &str) -> Result<Which> {
    let index = index_param(p, "index", cmd)?;
    let Some(given) = p.get("indices").filter(|v| !v.is_null()) else {
        return Ok(match index {
            Some(index) => Which::Places(vec![index]),
            None => Which::Shapes(targets(s, p)?),
        });
    };
    if index.is_some() {
        return Err(bad(cmd, "`index` and `indices` are both given: give `index` for one animation or `indices` for several"));
    }
    const WHAT: &str = "the places of the animations in the slide's list, from 0, such as [0, 2] (animation.get lists them)";
    let count = s.doc()?.current_slide().map_or(0, |slide| slide.animations.len());
    let mut places = vec![];
    for v in given.as_array().ok_or_else(|| bad(cmd, format!("`indices` is {given}: {WHAT}")))? {
        let place = v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, format!("`indices` has {v}: {WHAT}")))?;
        if place >= count {
            return Err(bad(cmd, format!("`indices` has {place}, and the slide has {count} animations: give {WHAT}")));
        }
        if places.contains(&place) {
            return Err(bad(cmd, format!("`indices` has {place} twice: give each animation once")));
        }
        places.push(place);
    }
    if places.is_empty() {
        return Err(bad(cmd, format!("`indices` is empty: give {WHAT}, or leave it out for all of the selected shapes' animations")));
    }
    Ok(Which::Places(places))
}

/// Whether the call names the animations it is for by their places, and so needs no selected shape.
pub(crate) fn names_animations(id: &str, p: &Value) -> bool {
    id == "animation.set" && ["index", "indices"].iter().any(|key| p.get(*key).is_some_and(|v| !v.is_null()))
}

const CLASSES: [&str; 5] = ["entrance", "emphasis", "exit", "path", "media"];
const STARTS: [&str; 3] = ["onClick", "withPrevious", "afterPrevious"];
const TEXT_BUILDS: [&str; 4] = ["asOne", "byParagraph", "byWord", "byLetter"];

fn class_of(cmd: &str, p: &Value) -> Result<Option<AnimClass>> {
    p.get("category").filter(|v| !v.is_null()).map(|v| word(cmd, "category", v, &CLASSES)).transpose()
}

fn start_of(cmd: &str, p: &Value) -> Result<Option<AnimStart>> {
    p.get("start").filter(|v| !v.is_null()).map(|v| word(cmd, "start", v, &STARTS)).transpose()
}

/// `option` checked against the options effect `effect` lists (`animation.list`); an effect
/// without options takes none (an empty option reads as none).
fn checked_option(cmd: &str, effect: &str, class: AnimClass, option: &str) -> Result<()> {
    let options: &[&str] = animation_info(effect, class).map_or(&[], |info| info.5);
    if option.is_empty() || options.contains(&option) {
        return Ok(());
    }
    Err(bad(
        cmd,
        if options.is_empty() {
            format!("`option` is \"{option}\": the {effect} effect takes no option")
        } else {
            format!("`option` is \"{option}\": the {effect} effect takes one of {}", options.join(", "))
        },
    ))
}

/// `spokes` (a Wheel effect's number of spokes) checked for `effect`.
fn spokes_of(cmd: &str, effect: &str, p: &Value) -> Result<Option<u32>> {
    let Some(v) = p.get("spokes").filter(|v| !v.is_null()) else { return Ok(None) };
    let list = || WHEEL_SPOKES.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    if !has_spokes(effect) {
        return Err(bad(cmd, format!("`spokes` is for the wheel and wheelOut effects, not {effect}")));
    }
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| WHEEL_SPOKES.contains(n))
        .map(Some)
        .ok_or_else(|| bad(cmd, format!("`spokes` is {v}: one of {}", list())))
}

/// `amount` checked for `effect`: the degrees of a spin, the scale of Grow/Shrink, how much
/// Transparency takes away.
fn amount_of(cmd: &str, effect: &str, v: &Value) -> Result<f64> {
    let (range, what) = match effect {
        "spin" => (-36_000.0..=36_000.0, "degrees"),
        "growShrink" => (0.01..=100.0, "a scale, 1.5 for half as large again"),
        "transparency" => (0.0..=1.0, "how much is taken away, 1 for all"),
        _ => return Err(bad(cmd, format!("`amount` is for spin, growShrink and transparency, not {effect}"))),
    };
    v.as_f64().filter(|n| range.contains(n)).ok_or_else(|| bad(cmd, format!("`amount` is {v}: {what}, from {} to {}", range.start(), range.end())))
}

fn build(p: &Value, slide: (f64, f64)) -> Result<Animation> {
    let effect = str_param(p, "effect").ok_or_else(|| bad("animation", "missing `effect`"))?;
    let class = class_of("animation", p)?;
    let info = match class {
        Some(c) => animation_info(effect, c),
        None => ANIMATIONS.iter().find(|a| a.0 == effect),
    }
    .ok_or_else(|| {
        bad(
            "animation",
            format!(
                "unknown effect `{effect}`: give one of {} (animation.list)",
                ANIMATIONS.iter().map(|a| a.0).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ")
            ),
        )
    })?;
    let mut a = Animation {
        class: info.2,
        effect: info.0.to_string(),
        option: str_param(p, "option").map(String::from).or_else(|| info.5.first().map(|o| o.to_string())).unwrap_or_default(),
        duration_ms: millis_param(p, "duration", "animation", 600_000)?.unwrap_or(info.4),
        delay_ms: millis_param(p, "delay", "animation", 600_000)?.unwrap_or(0),
        preset_id: Some(info.3),
        ..Default::default()
    };
    checked_option("animation", info.0, info.2, &a.option)?;
    a.spokes = spokes_of("animation", info.0, p)?;
    if let Some(st) = start_of("animation", p)? {
        a.start = st;
    }
    let points = p.get("points").filter(|v| !v.is_null());
    if a.effect == "customPath" {
        let points = points.ok_or_else(|| bad("animation", "customPath needs `points`: [[dx, dy], …] in points from the shape's place"))?;
        a.path = Some(custom_path(points, slide, bool_param(p, "smooth").unwrap_or(false), bool_param(p, "closed").unwrap_or(false))?);
    } else if points.is_some() {
        return Err(bad("animation", "`points` is for the customPath effect"));
    } else if a.class == AnimClass::Path {
        a.path = Some(kition_slide_model::anim::default_path(&a.effect, &a.option));
    }
    if a.effect == "spin" {
        a.amount = Some(360.0);
    }
    if a.effect == "growShrink" {
        a.amount = Some(1.5);
    }
    Ok(a)
}

/// A custom motion path through `points` ([[dx, dy]] in points from the shape's place; the path
/// starts there), in slide-fraction units: straight segments, or a smooth curve through them.
fn custom_path(points: &Value, (w, h): (f64, f64), smooth: bool, closed: bool) -> Result<String> {
    const WHAT: &str = "`points` is [[dx, dy], …]: numbers in points";
    let list = points.as_array().ok_or_else(|| bad("animation", WHAT))?;
    if list.is_empty() || list.len() > 1000 {
        return Err(bad("animation", "`points` takes 1 to 1000 points"));
    }
    let (w, h) = (w.max(1.0), h.max(1.0));
    let mut pts = vec![kition_slide_geom::Point::new(0.0, 0.0)];
    for q in list {
        let xy = q.as_array().filter(|xy| xy.len() == 2).ok_or_else(|| bad("animation", WHAT))?;
        let (Some(x), Some(y)) = (xy[0].as_f64(), xy[1].as_f64()) else { return Err(bad("animation", WHAT)) };
        if !x.is_finite() || !y.is_finite() || x.abs() > 1e5 || y.abs() > 1e5 {
            return Err(bad("animation", WHAT));
        }
        pts.push(kition_slide_geom::Point::new(x / w, y / h));
    }
    if pts.get(1).is_some_and(|q| q.x == 0.0 && q.y == 0.0) {
        pts.remove(0);
    }
    if pts.len() < 2 {
        return Err(bad("animation", "`points` needs a point away from the shape's place"));
    }
    let d = crate::cmd::shape::freeform_path(&pts, closed, smooth, 4);
    Ok(d)
}

fn slide_points(s: &Session) -> Result<(f64, f64)> {
    let size = s.doc()?.doc.slide_size;
    Ok((size.width, size.height))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "animation.set";
    let which = named_animations(s, p, CMD)?;
    let a = build(p, slide_points(s)?)?;
    let given = |key: &str| p.get(key).is_some_and(|v| !v.is_null());
    let (start, delay) = (given("start"), given("delay"));
    s.edit(|doc, sel| {
        let sl = doc.slides.get_mut(sel.slide).ok_or_else(|| bad(CMD, "no slide"))?;
        let sl = Arc::make_mut(sl);
        // The new effect plays where the old one did, started as it was unless the call says how.
        let place = |x: &Animation| Animation {
            shape: x.shape,
            start: if start { a.start } else { x.start },
            delay_ms: if delay { a.delay_ms } else { x.delay_ms },
            trigger: x.trigger,
            ..a.clone()
        };
        let mut out = vec![];
        let mut placed = vec![];
        for (k, x) in sl.animations.drain(..).enumerate() {
            match &which {
                _ if !which.has(k, &x) => out.push(x),
                Which::Places(_) => {
                    placed.push(x.shape);
                    out.push(place(&x));
                }
                // One in place of all of a shape's, where its first was.
                Which::Shapes(_) if placed.contains(&x.shape) => {}
                Which::Shapes(_) => {
                    placed.push(x.shape);
                    out.push(place(&x));
                }
            }
        }
        match &which {
            Which::Places(_) if placed.is_empty() => return Err(bad(CMD, "no such animation (animation.get lists them, from 0)")),
            Which::Places(_) => {}
            Which::Shapes(ids) => {
                out.extend(ids.iter().filter(|id| !placed.contains(id)).map(|id| Animation { shape: *id, ..a.clone() }));
            }
        }
        sl.animations = out;
        Ok(json!({"count": sl.animations.len()}))
    })
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = targets(s, p)?;
    let a = build(p, slide_points(s)?)?;
    s.edit(|doc, sel| {
        let sl = Arc::make_mut(doc.slides.get_mut(sel.slide).ok_or_else(|| bad("animation.add", "no slide"))?);
        for (k, id) in ids.iter().enumerate() {
            let mut x = Animation { shape: *id, ..a.clone() };
            if k > 0 {
                x.start = AnimStart::WithPrevious;
            }
            sl.animations.push(x);
        }
        Ok(json!({"count": sl.animations.len()}))
    })
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "animation.remove";
    let which = named_animations(s, p, CMD)?;
    s.edit(|doc, sel| {
        let sl = Arc::make_mut(doc.slides.get_mut(sel.slide).ok_or_else(|| bad(CMD, "no slide"))?);
        let before = sl.animations.len();
        let mut place = 0..;
        sl.animations.retain(|a| !place.next().is_some_and(|k| which.has(k, a)));
        if matches!(which, Which::Places(_)) && sl.animations.len() == before {
            return Err(bad(CMD, "no such animation"));
        }
        Ok(())
    })?;
    ok()
}

fn move_anim(s: &mut Session, p: &Value) -> Result<Value> {
    let i = index_param(p, "index", "animation.move")?.ok_or_else(|| bad("animation.move", "missing `index`"))?;
    let to = index_param(p, "to", "animation.move")?.ok_or_else(|| bad("animation.move", "missing `to`"))?;
    s.edit(|doc, sel| {
        let sl = Arc::make_mut(doc.slides.get_mut(sel.slide).ok_or_else(|| bad("animation.move", "no slide"))?);
        if i >= sl.animations.len() {
            return Err(bad("animation.move", "no such animation"));
        }
        let a = sl.animations.remove(i);
        let to = to.min(sl.animations.len());
        sl.animations.insert(to, a);
        Ok(())
    })?;
    ok()
}

/// Changes each of the animations the call names by `f`; `after` is given the slide and their places.
fn each_target(
    s: &mut Session,
    p: &Value,
    cmd: &str,
    f: impl Fn(&mut Animation) -> Result<()>,
    after: impl Fn(&mut kition_slide_model::Slide, &[usize]),
) -> Result<Value> {
    let which = named_animations(s, p, cmd)?;
    s.edit(|doc, sel| {
        let sl = Arc::make_mut(doc.slides.get_mut(sel.slide).ok_or_else(|| bad("animation", "no slide"))?);
        let mut changed = vec![];
        for (k, a) in sl.animations.iter_mut().enumerate() {
            if which.has(k, a) {
                f(a)?;
                changed.push(k);
            }
        }
        if changed.is_empty() {
            return Err(bad("animation", "no animation to change (select an animated object or give `index`)"));
        }
        after(sl, &changed);
        Ok(json!({"changed": changed.len()}))
    })
}

fn timing(s: &mut Session, p: &Value) -> Result<Value> {
    let start = start_of("animation.timing", p)?;
    let dur = millis_param(p, "duration", "animation.timing", 600_000)?;
    let delay = millis_param(p, "delay", "animation.timing", 600_000)?;
    let repeat = match p.get("repeat") {
        None | Some(Value::Null) => None,
        Some(Value::String(word)) if word == kition_slide_model::forms::repeat::UNTIL_NEXT_CLICK => Some(u32::MAX),
        Some(v) => Some(
            v.as_u64()
                .filter(|n| *n < u64::from(u32::MAX))
                .map(|n| n as u32)
                .ok_or_else(|| bad("animation.timing", format!("`repeat` is {v}: how many times it plays, or \"untilNextClick\"")))?,
        ),
    };
    let rewind = bool_param(p, "rewind");
    let trigger = if p.get("trigger").is_some() { Some(id_param(p, "trigger", "animation.timing")?) } else { None };
    let change = |a: &mut Animation| {
        if let Some(x) = start {
            a.start = x;
        }
        if let Some(x) = dur {
            a.duration_ms = x;
        }
        if let Some(x) = delay {
            a.delay_ms = x;
        }
        if let Some(x) = repeat {
            a.repeat = x;
        }
        if let Some(x) = rewind {
            a.rewind = x;
        }
        if let Some(t) = trigger {
            a.trigger = t;
        }
        Ok(())
    };
    each_target(s, p, "animation.timing", change, |slide, places| {
        // Set here, it is what it says: no longer the file's, which can say it in parts.
        if repeat.is_some() {
            kition_slide_pptx::stored::repeat_as_said(slide, places);
        }
    })
}

fn options(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "animation.options";
    let option = match p.get("option").filter(|v| !v.is_null()) {
        None => None,
        Some(o) => {
            Some(o.as_str().ok_or_else(|| bad(CMD, format!("`option` is {o}: a word from the effect's options (animation.list)")))?.to_string())
        }
    };
    let build_mode: Option<TextBuild> = p.get("textBuild").filter(|v| !v.is_null()).map(|v| word(CMD, "textBuild", v, &TEXT_BUILDS)).transpose()?;
    let spokes = p.get("spokes").filter(|v| !v.is_null()).cloned();
    let color = colour_arg(p, "color", CMD)?;
    let after_color = colour_arg(p, "afterColor", CMD)?;
    let amount = p.get("amount").filter(|v| !v.is_null()).cloned();
    // `null` takes it off; left out, it stays as it is.
    let after: Option<Option<String>> = match p.get("after") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(v) => Some(Some(word(CMD, "after", v, &AFTER)?)),
    };
    let ratio = |key: &str| match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => v.as_f64().filter(|r| (0.0..=1.0).contains(r)).map(Some).ok_or_else(|| bad(CMD, format!("`{key}` is {v}: from 0 to 1"))),
    };
    let (smooth_start, smooth_end, bounce_end) = (ratio("smoothStart")?, ratio("smoothEnd")?, ratio("bounceEnd")?);
    let auto_reverse = bool_param(p, "autoReverse");
    const KEYS: [&str; 11] =
        ["option", "textBuild", "spokes", "color", "amount", "after", "afterColor", "smoothStart", "smoothEnd", "bounceEnd", "autoReverse"];
    if !KEYS.iter().any(|key| p.get(*key).is_some_and(|v| !v.is_null() || *key == "after")) {
        return Err(bad(CMD, format!("give one of `{}`", KEYS.join("`, `"))));
    }
    let change = |a: &mut Animation| {
        if let Some(o) = &option {
            checked_option(CMD, &a.effect, a.class, o)?;
            a.option = o.clone();
            // Which way it spins is the sign of how far, too.
            if a.effect == "spin" {
                let by = a.amount.unwrap_or(360.0).abs();
                a.amount = Some(if o == "counterClockwise" { -by } else { by });
            }
            if a.class == AnimClass::Path && a.effect != "customPath" {
                a.path = Some(kition_slide_model::anim::default_path(&a.effect, o));
            }
        }
        if let Some(v) = &spokes {
            a.spokes = spokes_of(CMD, &a.effect, &json!({ "spokes": v }))?;
        }
        if let Some(b) = build_mode {
            a.text_build = b;
        }
        if let Some(c) = &color {
            if !has_color(&a.effect) {
                return Err(bad(CMD, format!("`color` is for the effects that change a colour, not {}", a.effect)));
            }
            a.color = Some(c.clone());
        }
        if let Some(v) = &amount {
            a.amount = Some(amount_of(CMD, &a.effect, v)?);
        }
        if let Some(after) = &after {
            a.after.clone_from(after);
            if after.as_deref() != Some("dim") {
                a.after_color = None;
            }
        }
        if let Some(c) = &after_color {
            if a.after.as_deref() != Some("dim") {
                return Err(bad(CMD, "`afterColor` is what `after: \"dim\"` goes to: give both"));
            }
            a.after_color = Some(c.clone());
        }
        a.smooth_start = smooth_start.unwrap_or(a.smooth_start);
        a.smooth_end = smooth_end.unwrap_or(a.smooth_end);
        a.bounce_end = bounce_end.unwrap_or(a.bounce_end);
        a.auto_reverse = auto_reverse.unwrap_or(a.auto_reverse);
        Ok(())
    };
    each_target(s, p, CMD, change, |_, _| ())
}

fn sound(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "animation.sound";
    let sound = super::insert::sound_param(s, p, CMD)?;
    let which = named_animations(s, p, CMD)?;
    s.edit(|doc, sel| {
        // The animations are looked for before the sound is stored: with none, nothing is added.
        let changed = doc.slides.get(sel.slide).map_or(0, |sl| sl.animations.iter().enumerate().filter(|(k, a)| which.has(*k, a)).count());
        if changed == 0 {
            return Err(bad(CMD, "no animation to change (select an animated object or give `index`)"));
        }
        let sound = sound.map(|(name, kind, bytes)| doc.add_media(&name, kind, bytes));
        if let Some(sl) = doc.slides.get_mut(sel.slide) {
            for (_, a) in Arc::make_mut(sl).animations.iter_mut().enumerate().filter(|(k, a)| which.has(*k, a)) {
                a.sound = sound;
            }
        }
        Ok(json!({ "changed": changed }))
    })
}

fn clear(s: &mut Session, p: &Value) -> Result<Value> {
    let i = slide_param(s, p, "animation.clear")?;
    s.edit(|doc, _| {
        if let Some(sl) = doc.slides.get_mut(i) {
            Arc::make_mut(sl).animations.clear();
        }
        Ok(())
    })?;
    ok()
}

fn list(_s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(Value::Array(
        ANIMATIONS
            .iter()
            .map(|a| {
                let mut v = json!({"id": a.0, "label": a.1, "category": serde_json::to_value(a.2).unwrap_or_default(), "options": a.5});
                if has_spokes(a.0) {
                    v["spokes"] = json!(WHEEL_SPOKES);
                }
                v
            })
            .collect(),
    ))
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    let i = slide_param(s, p, "animation.get")?;
    let st = s.doc()?;
    let sl = st.doc.slides.get(i).ok_or_else(|| bad("animation.get", "no such slide"))?;
    Ok(serde_json::to_value(&sl.animations).unwrap_or_default())
}

fn painter_pick(s: &mut Session, p: &Value) -> Result<Value> {
    let st = s.doc()?;
    let id = id_param(p, "id", "animation.painter")?
        .or_else(|| st.selection.shapes.first().copied())
        .ok_or_else(|| bad("animation.painter", "select an animated shape first"))?;
    let sl = st.current_slide().ok_or_else(|| bad("animation.painter", "no slide"))?;
    let anims: Vec<Animation> = sl.animations.iter().filter(|a| a.shape == id).cloned().collect();
    if anims.is_empty() {
        return Err(bad("animation.painter", format!("shape {id} has no animations to copy")));
    }
    let sticky = bool_or(p, "sticky", false);
    let count = anims.len();
    s.anim_painter = Some((anims, sticky));
    Ok(json!({"armed": true, "count": count}))
}

fn painter_apply(s: &mut Session, p: &Value) -> Result<Value> {
    let Some((painted, sticky)) = s.anim_painter.clone() else {
        return Err(bad("animation.painterApply", "pick animations with the Animation Painter first"));
    };
    let ids = targets(s, p)?;
    if ids.is_empty() {
        return Err(bad("animation.painterApply", "no target shapes selected"));
    }
    let result = s.edit(|doc, sel| {
        let sl = Arc::make_mut(doc.slides.get_mut(sel.slide).ok_or_else(|| bad("animation.painterApply", "no slide"))?);
        // Painting replaces the target's own animations (painting a shape onto
        // itself doesn't double them). A paragraph effect keeps its paragraph only if the target
        // has that paragraph; otherwise it animates the whole shape.
        sl.animations.retain(|a| !ids.contains(&a.shape));
        let mut added = 0;
        for id in &ids {
            let paras = kition_slide_model::find_shape(&sl.shapes, *id).and_then(|sh| sh.text.as_ref()).map_or(0, |t| t.paragraphs.len());
            for a in &painted {
                let mut cloned = a.clone();
                cloned.shape = *id;
                if cloned.paragraph.is_some_and(|i| i as usize >= paras) {
                    cloned.paragraph = None;
                }
                sl.animations.push(cloned);
                added += 1;
            }
        }
        Ok(json!({"applied": added}))
    })?;
    if !sticky {
        s.anim_painter = None;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers of a motion path as (x, y) pairs.
    fn path_points(d: &str) -> Vec<(f64, f64)> {
        let n: Vec<f64> = d.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        n.chunks(2).map(|c| (c[0], c[1])).collect()
    }

    fn path_of(s: &Session, id: u64) -> String {
        let st = s.doc().unwrap();
        st.doc.slides[0].animations.iter().find(|a| a.shape.0 as u64 == id).unwrap().path.clone().unwrap()
    }

    #[test]
    fn turns_turns_and_custom_paths_take_points() {
        // The Turns motion path was a straight line, and customPath had
        // no way to say where it goes.
        let mut s = Session::with_new();
        let id = s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 100, "y": 100, "width": 100, "height": 100}})).unwrap()["id"]
            .as_u64()
            .unwrap();
        for (option, end) in [("down", (0.25, 0.25)), ("up", (0.25, -0.25)), ("right", (0.25, 0.25)), ("left", (-0.25, 0.25))] {
            s.execute("animation.set", &json!({"effect": "turns", "option": option, "ids": [id]})).unwrap();
            let pts = path_points(&path_of(&s, id));
            let last = *pts.last().unwrap();
            assert!((last.0 - end.0).abs() < 1e-9 && (last.1 - end.1).abs() < 1e-9, "{option}: {pts:?}");
            // Not a straight line: some point is well off the line from the start to the end.
            let off = pts.iter().map(|p| (p.0 * end.1 - p.1 * end.0).abs() / (end.0.hypot(end.1))).fold(0.0, f64::max);
            assert!(off > 0.05, "{option} is a straight line: {pts:?}");
        }
        // customPath goes through the given points (points from the shape's place; 960 × 540 slide).
        s.execute("animation.set", &json!({"effect": "customPath", "points": [[96, 0], [96, 54], [192, 108]], "ids": [id]})).unwrap();
        assert_eq!(path_of(&s, id), "M 0 0 L 0.1 0 L 0.1 0.1 L 0.2 0.2");
        s.execute("animation.add", &json!({"effect": "customPath", "points": [[96, 0], [0, 54]], "closed": true, "smooth": true, "ids": [id]}))
            .unwrap();
        let d = s.doc().unwrap().doc.slides[0].animations.last().unwrap().path.clone().unwrap();
        assert!(d.starts_with("M 0 0 C ") && d.ends_with(" Z"), "{d}");
        // Without points, or points for another effect, the call is refused.
        assert!(s.execute("animation.set", &json!({"effect": "customPath", "ids": [id]})).is_err());
        assert!(s.execute("animation.set", &json!({"effect": "fade", "points": [[1, 2]], "ids": [id]})).is_err());
        assert!(s.execute("animation.set", &json!({"effect": "customPath", "points": [[1]], "ids": [id]})).is_err());
    }

    #[test]
    fn animation_painter_copies_effects_between_shapes() {
        let mut s = Session::with_new();
        // Insert two shapes
        let s1 = s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 10.0, "y": 10.0, "width": 100.0, "height": 100.0}})).unwrap();
        let id1 = s1.get("id").unwrap().as_u64().unwrap();
        let s2 = s.execute("shape.insert", &json!({"preset": "ellipse", "frame": {"x": 150.0, "y": 10.0, "width": 100.0, "height": 100.0}})).unwrap();
        let id2 = s2.get("id").unwrap().as_u64().unwrap();

        // Add 2 animations to shape 1: fade (entrance) and spin (emphasis)
        s.execute("animation.add", &json!({"effect": "fade", "category": "entrance", "ids": [id1]})).unwrap();
        s.execute("animation.add", &json!({"effect": "spin", "category": "emphasis", "ids": [id1]})).unwrap();

        // Shape 2 initially has no animations
        let anims_before = s.execute("animation.get", &json!({})).unwrap();
        let arr_before = anims_before.as_array().unwrap();
        assert_eq!(arr_before.len(), 2);
        assert!(arr_before.iter().all(|a| a.get("shape").unwrap().as_u64().unwrap() == id1));

        // Pick animations from shape 1
        s.select(|_, sel| {
            sel.shapes = vec![kition_slide_model::ShapeId(id1 as u32)];
        })
        .unwrap();
        let res = s.execute("animation.painter", &json!({})).unwrap();
        assert_eq!(res.get("armed").unwrap().as_bool(), Some(true));
        assert_eq!(res.get("count").unwrap().as_u64(), Some(2));
        assert!(s.anim_painter.is_some());

        // Apply animations to shape 2
        s.select(|_, sel| {
            sel.shapes = vec![kition_slide_model::ShapeId(id2 as u32)];
        })
        .unwrap();
        let applied = s.execute("animation.painterApply", &json!({})).unwrap();
        assert_eq!(applied.get("applied").unwrap().as_u64(), Some(2));

        // Single-click should disarm the painter
        assert!(s.anim_painter.is_none());

        // Painting again replaces shape 2's animations instead of adding to them; undo restores.
        s.execute("animation.painter", &json!({"id": id1})).unwrap();
        s.execute("animation.painterApply", &json!({"ids": [id2]})).unwrap();
        let count_on = |s: &mut Session, id: u64| {
            let all = s.execute("animation.get", &json!({})).unwrap();
            all.as_array().unwrap().iter().filter(|a| a.get("shape").unwrap().as_u64().unwrap() == id).count()
        };
        assert_eq!(count_on(&mut s, id2), 2);
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(count_on(&mut s, id2), 2, "undo restores the first painting");
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(count_on(&mut s, id2), 0, "undo removes the painted animations");
        s.execute("edit.redo", &json!({})).unwrap();

        // Verify shape 2 now has the 2 animations cloned
        let anims_after = s.execute("animation.get", &json!({})).unwrap();
        let arr_after = anims_after.as_array().unwrap();
        assert_eq!(arr_after.len(), 4);
        let s2_anims: Vec<_> = arr_after.iter().filter(|a| a.get("shape").unwrap().as_u64().unwrap() == id2).collect();
        assert_eq!(s2_anims.len(), 2);
        assert_eq!(s2_anims[0].get("effect").unwrap().as_str(), Some("fade"));
        assert_eq!(s2_anims[1].get("effect").unwrap().as_str(), Some("spin"));

        // Picking from shape with no animations returns an error
        s.execute("animation.clear", &json!({})).unwrap();
        let err = s.execute("animation.painter", &json!({"id": id1}));
        assert!(err.is_err());
    }

    #[test]
    fn animation_painter_sticky_mode() {
        let mut s = Session::with_new();
        let s1 = s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 10.0, "y": 10.0, "width": 100.0, "height": 100.0}})).unwrap();
        let id1 = s1.get("id").unwrap().as_u64().unwrap();
        let s2 = s.execute("shape.insert", &json!({"preset": "ellipse", "frame": {"x": 150.0, "y": 10.0, "width": 100.0, "height": 100.0}})).unwrap();
        let id2 = s2.get("id").unwrap().as_u64().unwrap();
        let s3 =
            s.execute("shape.insert", &json!({"preset": "roundRect", "frame": {"x": 300.0, "y": 10.0, "width": 100.0, "height": 100.0}})).unwrap();
        let id3 = s3.get("id").unwrap().as_u64().unwrap();

        s.execute("animation.add", &json!({"effect": "zoom", "category": "entrance", "ids": [id1]})).unwrap();

        // Pick with sticky = true
        s.execute("animation.painter", &json!({"id": id1, "sticky": true})).unwrap();
        assert!(s.anim_painter.is_some());

        // Apply to shape 2 - painter remains armed
        s.execute("animation.painterApply", &json!({"ids": [id2]})).unwrap();
        assert!(s.anim_painter.is_some());

        // Apply to shape 3 - painter still armed
        s.execute("animation.painterApply", &json!({"ids": [id3]})).unwrap();
        assert!(s.anim_painter.is_some());
    }
}
