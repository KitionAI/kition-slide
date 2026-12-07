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
            "{kind: none|morph|fade|push|wipe|split|reveal|cut|randomBar|shape|uncover|cover|flash|… (transition.list), option?, duration?: ms, index?}",
            has_slide,
            set
        ),
        cmd!(
            "transition.options",
            "Effect Options",
            ["Transitions", "Transition to This Slide"],
            None,
            "{option (a word from the options of the slide's transition in transition.list), index?}",
            has_slide,
            options
        ),
        cmd!(
            "transition.timing",
            "Timing",
            ["Transitions", "Timing"],
            None,
            "{duration?: ms, advanceOnClick?: bool, advanceAfter?: ms | null, index?}",
            has_slide,
            timing
        ),
        cmd!(
            "transition.applyAll",
            "Apply To All",
            ["Transitions", "Timing"],
            None,
            "{index?: the slide whose transition is copied (from 0; else the current one)}",
            has_slide,
            apply_all
        ),
        cmd!(query "transition.list", "Transition Gallery", [], None, "{} → [{id, label, category, duration, options}]", always, list),
    ]
}

fn slide_indices(s: &Session, p: &Value) -> Result<Vec<usize>> {
    let st = s.doc()?;
    if let Some(i) = usize_param(p, "index") {
        return Ok(vec![i]);
    }
    let v: Vec<usize> = st.selection.slides.iter().filter_map(|id| st.doc.slide_index(*id)).collect();
    Ok(if v.is_empty() { vec![st.selection.slide] } else { v })
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = str_param(p, "kind").ok_or_else(|| bad("transition.set", "missing `kind`"))?;
    let info = TRANSITIONS.iter().find(|t| t.0.eq_ignore_ascii_case(kind)).ok_or_else(|| {
        bad(
            "transition.set",
            format!("unknown transition `{kind}`: give one of {} (transition.list)", TRANSITIONS.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")),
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
    let duration = p.get("duration").and_then(Value::as_u64).map(|v| v.min(59_000) as u32);
    let list = slide_indices(s, p)?;
    s.edit(|doc, _| {
        for i in list {
            if let Some(sl) = doc.slides.get_mut(i) {
                let sl = Arc::make_mut(sl);
                let mut t = sl.transition.clone().unwrap_or_default();
                t.kind = info.0.to_string();
                t.option = option.clone();
                t.duration_ms = duration.unwrap_or(info.3);
                t.raw = None;
                sl.transition = if info.0 == "none" && t.advance_after_ms.is_none() && t.advance_on_click { None } else { Some(t) };
            }
        }
        Ok(())
    })?;
    Ok(json!({"kind": info.0}))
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
    let list = slide_indices(s, p)?;
    s.edit(|doc, _| {
        for i in list {
            if let Some(sl) = doc.slides.get_mut(i)
                && let Some(t) = Arc::make_mut(sl).transition.as_mut()
            {
                checked_option(CMD, &t.kind, &option).map_err(|e| match e {
                    crate::EngineError::BadParams { cmd, msg } => crate::EngineError::BadParams { cmd, msg: format!("slide {}: {msg}", i + 1) },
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
    let list = slide_indices(s, p)?;
    s.edit(|doc, _| {
        for i in list {
            if let Some(sl) = doc.slides.get_mut(i) {
                let t = Arc::make_mut(sl).transition.get_or_insert_with(Transition::default);
                if let Some(d) = p.get("duration").and_then(Value::as_u64) {
                    t.duration_ms = d.min(59_000) as u32;
                }
                if let Some(c) = bool_param(p, "advanceOnClick") {
                    t.advance_on_click = c;
                }
                match p.get("advanceAfter") {
                    Some(Value::Null) => t.advance_after_ms = None,
                    Some(v) => t.advance_after_ms = v.as_u64().map(|x| x.min(86_400_000) as u32),
                    None => {}
                }
            }
        }
        Ok(())
    })?;
    ok()
}

fn apply_all(s: &mut Session, p: &Value) -> Result<Value> {
    let index = usize_param(p, "index");
    s.edit(|doc, sel| {
        let count = doc.slides.len();
        let at = index.unwrap_or(sel.slide);
        let from =
            doc.slides.get(at).ok_or_else(|| bad("transition.applyAll", format!("`index` is {at}: the presentation has {count} slides (from 0)")))?;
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
