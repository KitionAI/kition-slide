//! Transitions tab.

use std::sync::Arc;

use kition_slide_model::Transition;
use kition_slide_model::anim::TRANSITIONS;
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "transition.set",
            "Transition",
            ["Transitions", "Transition to This Slide"],
            None,
            "{kind: none|morph|fade|push|wipe|split|reveal|cut|randomBar|shape|uncover|cover|flash|… (transition.list), option?, duration?: ms, ids?: [slide id]}",
            has_slide,
            set
        ),
        cmd!(
            "transition.options",
            "Effect Options",
            ["Transitions", "Transition to This Slide"],
            None,
            "{option (a word from the options of the slide's transition in transition.list), ids?: [slide id]}",
            has_slide,
            options
        ),
        cmd!(
            "transition.timing",
            "Timing",
            ["Transitions", "Timing"],
            None,
            "{duration?: ms, advanceOnClick?: bool, advanceAfter?: ms | null, ids?: [slide id]}",
            has_slide,
            timing
        ),
        cmd!(
            "transition.sound",
            "Sound",
            ["Transitions", "Timing"],
            None,
            "{sound?: chime|applause|click|drumRoll|whoosh|… (one of the kit's own) | null, path?, data?: base64 (a sound file), name?, ids?: [slide id]}",
            has_slide,
            sound
        ),
        cmd!(
            "transition.applyAll",
            "Apply To All",
            ["Transitions", "Timing"],
            None,
            "{id?: the slide whose transition is copied (its id; else the current one)}",
            has_slide,
            apply_all
        ),
        cmd!(query "transition.list", "Transition Gallery", [], None, "{} → [{id, label, category, duration, options}]", always, list),
    ]
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = str_param(p, "kind").ok_or_else(|| bad("transition.set", "missing `kind`"))?;
    let info = TRANSITIONS.iter().find(|t| t.0 == kind).ok_or_else(|| {
        bad(
            "transition.set",
            format!("`kind` is `{kind}`: give one of {} (transition.list)", TRANSITIONS.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")),
        )
    })?;
    let option = match p.get("option").filter(|v| !v.is_null()) {
        None => info.4.first().map(|o| o.to_string()).unwrap_or_default(),
        Some(o) => {
            let o = option_word("transition.set", o)?;
            checked_option("transition.set", info.0, &o)?;
            o
        }
    };
    let duration = millis_param(p, "duration", "transition.set", 59_000)?;
    let list = slides_param(s, p, "transition.set")?;
    s.edit(|doc, _| {
        for i in list {
            if let Some(sl) = doc.slides.get_mut(i) {
                let sl = Arc::make_mut(sl);
                let mut t = sl.transition.clone().unwrap_or_default();
                t.kind = info.0.to_string();
                t.option = option.clone();
                t.duration_ms = duration.unwrap_or(info.3);
                kition_slide_pptx::stored::effect_chosen(&mut t);
                sl.transition = kept(t);
            }
        }
        Ok(())
    })?;
    Ok(json!({"kind": info.0}))
}

/// `t`, unless it says nothing: no effect, no sound, nothing else its file says of it, and the slide goes
/// on by a click.
fn kept(t: Transition) -> Option<Transition> {
    (t.kind != "none" || t.advance_after_ms.is_some() || !t.advance_on_click || t.sound.is_some() || t.raw.is_some()).then_some(t)
}

/// `option` as a string, or an error naming what it got.
fn option_word(cmd: &str, o: &Value) -> Result<String> {
    o.as_str().map(String::from).ok_or_else(|| bad(cmd, format!("`option` is {o}: a word from the transition's options (transition.list)")))
}

/// `option` checked against the options transition `kind` lists (`transition.list`); a kind
/// without options takes none (an empty option reads as none).
fn checked_option(cmd: &str, kind: &str, option: &str) -> Result<()> {
    let options: &[&str] = TRANSITIONS.iter().find(|t| t.0 == kind).map_or(&[], |t| t.4);
    if option.is_empty() || options.contains(&option) {
        return Ok(());
    }
    Err(bad(
        cmd,
        if options.is_empty() {
            format!("`option` is \"{option}\": the {kind} transition takes no option")
        } else {
            format!("`option` is \"{option}\": the {kind} transition takes one of {}", options.join(", "))
        },
    ))
}

fn options(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "transition.options";
    let option = option_word(CMD, p.get("option").ok_or_else(|| bad(CMD, "missing `option`"))?)?;
    let list = slides_param(s, p, CMD)?;
    s.edit(|doc, _| {
        for i in list {
            if let Some(sl) = doc.slides.get_mut(i)
                && let id = sl.id
                && let Some(t) = Arc::make_mut(sl).transition.as_mut()
            {
                checked_option(CMD, &t.kind, &option).map_err(|e| match e {
                    crate::EngineError::BadParams { cmd, msg } => crate::EngineError::BadParams { cmd, msg: format!("slide:{}: {msg}", id.0) },
                    other => other,
                })?;
                t.option = option.clone();
            }
        }
        Ok(())
    })?;
    ok()
}

fn timing(s: &mut Session, p: &Value) -> Result<Value> {
    let list = slides_param(s, p, "transition.timing")?;
    let duration = millis_param(p, "duration", "transition.timing", 59_000)?;
    let advance_on_click = bool_param(p, "advanceOnClick");
    // `null` turns advancing after a time off; left out, it stays as it is.
    let advance_after = match p.get("advanceAfter") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(_) => Some(Some(millis_param(p, "advanceAfter", "transition.timing", 86_400_000)?.unwrap_or_default())),
    };
    s.edit(|doc, _| {
        for i in list {
            if let Some(sl) = doc.slides.get_mut(i) {
                let t = Arc::make_mut(sl).transition.get_or_insert_with(Transition::default);
                if let Some(d) = duration {
                    t.duration_ms = d;
                }
                if let Some(c) = advance_on_click {
                    t.advance_on_click = c;
                }
                if let Some(after) = advance_after {
                    t.advance_after_ms = after;
                }
            }
        }
        Ok(())
    })?;
    ok()
}

fn sound(s: &mut Session, p: &Value) -> Result<Value> {
    let list = slides_param(s, p, "transition.sound")?;
    let sound = super::insert::sound_param(s, p, "transition.sound")?;
    s.edit(|doc, _| {
        let sound = sound.map(|(name, kind, bytes)| doc.add_media(&name, kind, bytes));
        for i in list {
            if let Some(sl) = doc.slides.get_mut(i)
                && (sound.is_some() || sl.transition.is_some())
            {
                let sl = Arc::make_mut(sl);
                let mut t = Transition { sound, ..sl.transition.take().unwrap_or_default() };
                kition_slide_pptx::stored::sound_chosen(&mut t);
                sl.transition = kept(t);
            }
        }
        Ok(())
    })?;
    ok()
}

fn apply_all(s: &mut Session, p: &Value) -> Result<Value> {
    let at = slide_param(s, p, "transition.applyAll")?;
    s.edit(|doc, _| {
        let from = doc.slides.get(at).ok_or_else(|| bad("transition.applyAll", "no slide"))?;
        let t = from.transition.clone();
        for sl in &mut doc.slides {
            Arc::make_mut(sl).transition.clone_from(&t);
        }
        Ok(())
    })?;
    ok()
}

fn list(_s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(Value::Array(TRANSITIONS.iter().map(|t| json!({"id": t.0, "label": t.1, "category": t.2, "duration": t.3, "options": t.4})).collect()))
}
