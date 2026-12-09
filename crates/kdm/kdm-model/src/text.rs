//! Text bodies in the paragraph form: a `TextBody` object
//! (`props`: the body properties and list style) lists `Paragraph` objects, each a `props`
//! register (level, paragraph properties, end-of-paragraph run properties) and a `text` field
//! whose marks are the run properties, so an edit writes only the characters it changed.
//!
//! Runs as characters and marks:
//! - a text run is its characters; each run property is its own mark, kition-office-core's
//!   shared run marks (`stored::RUN_MARKS`, `RunProps::to_marks`, `RunProps::from_marks`: under the
//!   property's name with its stored value; a solid text colour is the mark `color`, any other
//!   paint the mark `fill`, an underline `underline` and `underlineStyle`, the glyphs' effects one
//!   `effects` mark); the kit adds only the structural marks below;
//! - a line break with no text of its own is one `U+000B`;
//! - every other run (a field, an equation, an empty text run, a text run holding `U+000B`, a
//!   break with text) is one `U+FFFC` with an `inline` mark holding the run without its
//!   properties (expand `none`, so typing next to it never makes another);
//! - two adjacent text runs with the same properties are kept apart by a `seg` mark on every
//!   second one, so a round trip keeps a file's runs as they were.
//!
//! [`align_paragraphs`] pairs the paragraphs of two versions of a body (unchanged ones first, then
//! by shared content), so typing keeps a paragraph's object; the writer then keeps a split's object
//! for its first half and both objects of a merge, with split and merge anchors in their `text`
//! fields (`crate::pieces`).

use std::collections::BTreeMap;
use std::sync::Arc;

use kition_kit::session::TextRun;
use kition_slide_model::text::{Paragraph, Run, RunKind, RunProps, TextBody, run_mark};
use serde_json::Value;

use crate::{KdmResult, kdm_err};

/// A line break run.
pub(crate) const BREAK: char = '\u{b}';
/// The anchor of an inline run (see the module docs).
pub(crate) const INLINE: char = '\u{fffc}';

pub(crate) const INLINE_MARK: &str = "inline";
pub(crate) const SEG: &str = "seg";
/// The mark of a paragraph split or merge anchor (`crate::pieces`).
pub(crate) const ANCHOR_MARK: &str = "anchor";

type Marks = BTreeMap<String, Value>;

fn value(v: &impl serde::Serialize) -> KdmResult<Value> {
    serde_json::to_value(v).map_err(kdm_err)
}

/// A run's properties as marks (`fix`: local ids to object ids).
fn props_marks(props: &RunProps, fix: &dyn Fn(&mut Value)) -> KdmResult<Marks> {
    let mut v = Value::Object(props.to_marks().into_iter().collect());
    fix(&mut v);
    match v {
        Value::Object(map) => Ok(map.into_iter().collect()),
        _ => Err(kdm_err("a run's marks are an object")),
    }
}

/// Whether `run` is written as its own characters (else as one inline anchor).
fn plain(run: &Run) -> bool {
    match run.kind {
        RunKind::Text => !run.text.is_empty() && !run.text.contains(BREAK),
        RunKind::Break => run.text.is_empty(),
        _ => false,
    }
}

/// A paragraph's runs as the runs of its `text` field.
pub(crate) fn to_runs(p: &Paragraph, fix: &dyn Fn(&mut Value)) -> KdmResult<Vec<TextRun>> {
    let mut out: Vec<TextRun> = Vec::with_capacity(p.runs.len());
    // The previous text run's marks (without `seg`) and whether it had `seg`.
    let mut last_text: Option<(Marks, bool)> = None;
    for run in &p.runs {
        let mut marks = props_marks(&run.props, fix)?;
        if plain(run) && run.kind == RunKind::Text {
            let seg = matches!(&last_text, Some((prev, prev_seg)) if *prev == marks && !*prev_seg);
            last_text = Some((marks.clone(), seg));
            if seg {
                marks.insert(SEG.into(), Value::from(1));
            }
            out.push(TextRun { insert: run.text.clone(), attributes: marks });
        } else if plain(run) {
            last_text = None;
            out.push(TextRun { insert: BREAK.to_string(), attributes: marks });
        } else {
            last_text = None;
            // The run without its properties (they are its marks).
            let inline = value(&Run { text: run.text.clone(), kind: run.kind.clone(), props: RunProps::default() })?;
            marks.insert(INLINE_MARK.into(), inline);
            out.push(TextRun { insert: INLINE.to_string(), attributes: marks });
        }
    }
    Ok(out)
}

/// Run properties from a run's marks (`fix`: object ids to local ids); the kit's structural marks
/// are not run properties. A run mark whose value does not read is refused, naming it: it would be
/// lost on save.
fn marks_props(attributes: &Marks, fix: &dyn Fn(&mut Value)) -> KdmResult<RunProps> {
    let mut v = Value::Object(attributes.iter().filter(|(key, _)| run_mark(key).is_some()).map(|(k, v)| (k.clone(), v.clone())).collect());
    fix(&mut v);
    let Value::Object(map) = v else { return Ok(RunProps::default()) };
    RunProps::from_marks(map.iter().map(|(k, v)| (k.as_str(), v)))
        .map_err(|error| kdm_err(format!("{error}; the mark cannot be stored, read a run that has it to see its form")))
}

/// A `text` field's runs back as a paragraph's runs (see the module docs).
pub(crate) fn from_runs(delta: &[TextRun], fix: &dyn Fn(&mut Value)) -> KdmResult<Vec<Run>> {
    let mut out = Vec::with_capacity(delta.len());
    for run in delta {
        let props = marks_props(&run.attributes, fix)?;
        let push_text = |out: &mut Vec<Run>, text: &mut String| {
            if !text.is_empty() {
                out.push(Run::with(&std::mem::take(text), props.clone()));
            }
        };
        let mut text = String::new();
        let inline = run.attributes.get(INLINE_MARK);
        for ch in run.insert.chars() {
            match (ch, inline) {
                (INLINE, Some(inline)) => {
                    push_text(&mut out, &mut text);
                    let mut r: Run = serde_json::from_value(inline.clone()).unwrap_or_default();
                    r.props = props.clone();
                    // A run another writer anchored though it reads as plain characters: keep the
                    // anchor as a character, so the view's text stays the field's.
                    if plain(&r) {
                        r = Run::with(&INLINE.to_string(), props.clone());
                    }
                    out.push(r);
                }
                (BREAK, _) => {
                    push_text(&mut out, &mut text);
                    out.push(Run { text: String::new(), kind: RunKind::Break, props: props.clone() });
                }
                _ => text.push(ch),
            }
        }
        push_text(&mut out, &mut text);
    }
    Ok(out)
}

/// A paragraph object's field as last read or written: what the next write diffs from.
pub(crate) type Truth = Arc<Vec<TextRun>>;

/// Runs without empty ones, mark values in the form the replica stores them (whole floats as
/// integers), adjacent runs with the same marks joined: the form a field's delta takes, so two run
/// lists of one text compare equal, and a write sets only marks whose value really changed.
pub(crate) fn canon(runs: Vec<TextRun>) -> Vec<TextRun> {
    let mut out: Vec<TextRun> = Vec::with_capacity(runs.len());
    for mut run in runs {
        if run.insert.is_empty() {
            continue;
        }
        for value in run.attributes.values_mut() {
            *value = canonical(std::mem::take(value));
        }
        match out.last_mut() {
            Some(last) if last.attributes == run.attributes => last.insert.push_str(&run.insert),
            _ => out.push(run),
        }
    }
    out
}

/// `value` as the replica stores it: whole floats as integers (object keys are sorted already).
fn canonical(value: Value) -> Value {
    const SAFE: f64 = 9_007_199_254_740_992.0;
    match value {
        Value::Number(number) if !number.is_i64() && !number.is_u64() => match number.as_f64() {
            #[allow(clippy::cast_possible_truncation)]
            Some(float) if float.fract() == 0.0 && float.abs() <= SAFE => Value::from(float as i64),
            _ => Value::Number(number),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(canonical).collect()),
        Value::Object(fields) => Value::Object(fields.into_iter().map(|(key, value)| (key, canonical(value))).collect()),
        other => other,
    }
}

/// Slide's own members of a shape's text (`Shape::autofit_saved`, `Shape::autofit_input`), kept
/// in its body's `props` register beside the shared frame as `autofitSaved` and `autofitInput`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Memo {
    pub saved: Option<bool>,
    pub input: Option<String>,
}

impl Memo {
    pub(crate) fn of(shape: &kition_slide_model::Shape) -> Memo {
        Memo { saved: shape.autofit_saved, input: shape.autofit_input.clone() }
    }
}

const SAVED: &str = "autofitSaved";
const INPUT: &str = "autofitInput";

/// A body's `props` register: its frame (`TextBody::frame`, the body without its paragraphs), and
/// Slide's own `memo` beside it.
pub(crate) fn body_props(b: &TextBody, memo: &Memo, fix: &dyn Fn(&mut Value)) -> KdmResult<Value> {
    let mut v = value(&b.frame())?;
    fix(&mut v);
    if let Some(map) = v.as_object_mut() {
        map.remove("paragraphs");
        if let Some(saved) = memo.saved {
            map.insert(SAVED.into(), Value::Bool(saved));
        }
        if let Some(input) = &memo.input {
            map.insert(INPUT.into(), Value::String(input.clone()));
        }
    }
    Ok(v)
}

/// Slide's own members taken out of a body's `props` register (the rest is the shared frame).
pub(crate) fn take_memo(props: &mut Value) -> Memo {
    let Some(map) = props.as_object_mut() else { return Memo::default() };
    Memo { saved: map.remove(SAVED).and_then(|v| v.as_bool()), input: map.remove(INPUT).and_then(|v| v.as_str().map(str::to_owned)) }
}

/// A paragraph's `props` register: the paragraph without its runs (`Paragraph::without_runs`).
pub(crate) fn paragraph_props(p: &Paragraph, fix: &dyn Fn(&mut Value)) -> KdmResult<Value> {
    let mut v = value(&p.without_runs())?;
    if let Some(map) = v.as_object_mut() {
        map.remove("runs");
    }
    fix(&mut v);
    Ok(v)
}

/// How much of two paragraphs' text is shared at their ends (common prefix plus suffix).
fn shared(a: &[char], b: &[char]) -> usize {
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let rest = a.len().min(b.len()) - prefix;
    let suffix = a.iter().rev().zip(b.iter().rev()).take(rest).take_while(|(x, y)| x == y).count();
    prefix + suffix
}

/// Pairs the paragraphs of `before` and `after`: first the longest common subsequence of
/// unchanged paragraphs, then, between consecutive unchanged ones, the changed paragraphs by
/// shared content (the pairing that keeps the most characters, then the most pairs), so typing
/// keeps a paragraph's object, and a split keeps it for the half with more of its text. Answers,
/// for each `after` paragraph, its `before` partner.
pub(crate) fn align_paragraphs(before: &[Paragraph], after: &[Paragraph]) -> Vec<Option<usize>> {
    let (n, m) = (before.len(), after.len());
    let mut partner: Vec<Option<usize>> = vec![None; m];
    // Common prefix and suffix first (the usual edit touches one paragraph), then the LCS of
    // the middle, capped as the bodies are file data.
    let prefix = before.iter().zip(after).take_while(|(x, y)| x == y).count();
    let rest = n.min(m) - prefix;
    let suffix = before.iter().rev().zip(after.iter().rev()).take(rest).take_while(|(x, y)| x == y).count();
    let mut anchors: Vec<(usize, usize)> = (0..prefix).map(|i| (i, i)).collect();
    let (bn, am) = (n - prefix - suffix, m - prefix - suffix);
    if bn > 0 && am > 0 && bn.saturating_mul(am) <= 1_000_000 {
        let b = &before[prefix..prefix + bn];
        let a = &after[prefix..prefix + am];
        let mut dp = vec![vec![0u32; am + 1]; bn + 1];
        for i in (0..bn).rev() {
            for j in (0..am).rev() {
                dp[i][j] = if b[i] == a[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < bn && j < am {
            if b[i] == a[j] {
                anchors.push((prefix + i, prefix + j));
                i += 1;
                j += 1;
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    anchors.extend((0..suffix).map(|k| (n - suffix + k, m - suffix + k)));
    let texts_b: Vec<Vec<char>> = before.iter().map(|p| p.text().chars().collect()).collect();
    let texts_a: Vec<Vec<char>> = after.iter().map(|p| p.text().chars().collect()).collect();
    let mut start = (0, 0);
    for &(i, j) in anchors.iter().chain(std::iter::once(&(n, m))) {
        pair_gap(&texts_b, &texts_a, start.0..i, start.1..j, &mut partner);
        if i < n && j < m {
            partner[j] = Some(i);
        }
        start = (i + 1, j + 1);
    }
    partner
}

/// Pairs the changed paragraphs of one gap between unchanged ones (see [`align_paragraphs`]).
fn pair_gap(b: &[Vec<char>], a: &[Vec<char>], bs: std::ops::Range<usize>, as_: std::ops::Range<usize>, partner: &mut [Option<usize>]) {
    let (n, m) = (bs.len(), as_.len());
    if n == 0 || m == 0 {
        return;
    }
    if n.saturating_mul(m) > 40_000 {
        // Too large to search: in order.
        for k in 0..n.min(m) {
            partner[as_.start + k] = Some(bs.start + k);
        }
        return;
    }
    // dp[i][j]: the best (characters kept, pairs) pairing of b[i..] with a[j..].
    let mut dp = vec![vec![(0usize, 0usize); m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let s = shared(&b[bs.start + i], &a[as_.start + j]);
            let take = (dp[i + 1][j + 1].0 + s, dp[i + 1][j + 1].1 + 1);
            dp[i][j] = take.max(dp[i + 1][j]).max(dp[i][j + 1]);
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        let s = shared(&b[bs.start + i], &a[as_.start + j]);
        let take = (dp[i + 1][j + 1].0 + s, dp[i + 1][j + 1].1 + 1);
        if dp[i][j] == take {
            partner[as_.start + j] = Some(bs.start + i);
            i += 1;
            j += 1;
        } else if dp[i][j] == dp[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &mut Value) {}

    fn round(p: &Paragraph) -> Vec<Run> {
        let runs = to_runs(p, &none).unwrap_or_else(|error| panic!("{error}"));
        // As the engine would merge them: adjacent runs with the same marks are one.
        let mut merged: Vec<TextRun> = Vec::new();
        for run in runs {
            match merged.last_mut() {
                Some(last) if last.attributes == run.attributes => last.insert.push_str(&run.insert),
                _ => merged.push(run),
            }
        }
        from_runs(&merged, &none).unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn runs_round_trip_through_marks() {
        let bold = RunProps { bold: Some(true), ..Default::default() };
        let p = Paragraph {
            runs: vec![
                Run::new("ab"),
                Run::new("cd"),
                Run::new("ef"),
                Run::with("B", bold.clone()),
                Run { text: String::new(), kind: RunKind::Break, props: bold.clone() },
                Run::with("", bold.clone()),
                Run { text: "3".into(), kind: RunKind::Field { field: "slideNumber".into(), format: None }, props: RunProps::default() },
                Run { text: "4".into(), kind: RunKind::Field { field: "slideNumber".into(), format: None }, props: RunProps::default() },
                Run::new("x\u{b}y"),
            ],
            ..Default::default()
        };
        assert_eq!(round(&p), p.runs);
    }

    #[test]
    fn typing_keeps_the_paragraph_and_a_split_keeps_the_larger_half() {
        let p = Paragraph::plain;
        assert_eq!(align_paragraphs(&[p("a"), p("hello"), p("c")], &[p("a"), p("hello!"), p("c")]), vec![Some(0), Some(1), Some(2)]);
        assert_eq!(align_paragraphs(&[p("hello world")], &[p("hello wo"), p("rld")]), vec![Some(0), None]);
        assert_eq!(align_paragraphs(&[p("ab"), p("cdefgh")], &[p("abcdefgh")]), vec![Some(1)]);
        assert_eq!(align_paragraphs(&[p("x"), p("y")], &[p("y"), p("x")]), vec![Some(1), None]);
    }
}
