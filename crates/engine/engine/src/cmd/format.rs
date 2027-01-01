//! Home ▸ Font and Paragraph, Format menu: character, paragraph and text box formatting, and
//! the Format Painter.

use kition_office_core::stored::SPACING_FORMS;
use kition_slide_model::edit as ed;
use kition_slide_model::resolve;
use kition_slide_model::text::{
    ALIGN_LAST_WORDS, ALIGN_WORDS, Align, AlignLast, Autofit, Bullet, Caps, JUSTIFY_BY_WORDS, JustifyBy, ParaProps, ParagraphExt, RunExt, RunProps,
    RunPropsExt, Spacing, Strikethrough, TextDirection, Underline, VerticalAlign,
};
use kition_slide_model::{Effects, Fill, Line, Shape};
use serde_json::{Value, json};

use super::text::{format_body, format_para, format_run};
use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!("format.bold", "Bold", ["Home", "Font"], Some("Cmd+B"), "{on?: bool}", has_text_or_shapes, bold),
        cmd!("format.italic", "Italic", ["Home", "Font"], Some("Cmd+I"), "{on?: bool}", has_text_or_shapes, italic),
        cmd!(
            "format.underline",
            "Underline",
            ["Home", "Font"],
            Some("Cmd+U"),
            "{on?: bool, style?: single|double|thick|dotted|dottedThick|dashed|dashedThick|longDashed|dotDash|dotDotDash|wavy|wavyThick|wavyDouble|words}",
            has_text_or_shapes,
            underline
        ),
        cmd!(
            "format.strikethrough",
            "Strikethrough",
            ["Home", "Font"],
            Some("Cmd+Shift+X"),
            "{on?: bool, double?: bool}",
            has_text_or_shapes,
            strike
        ),
        cmd!("format.superscript", "Superscript", ["Home", "Font"], None, "{on?: bool}", has_text_or_shapes, superscript),
        cmd!("format.subscript", "Subscript", ["Home", "Font"], None, "{on?: bool}", has_text_or_shapes, subscript),
        cmd!("format.fontName", "Font", ["Home", "Font"], None, "{fontFamily}", has_text_or_shapes, font),
        cmd!("format.fontSize", "Font Size", ["Home", "Font"], None, "{fontSize: pt}", has_text_or_shapes, size),
        cmd!("format.increaseFontSize", "Increase Font Size", ["Home", "Font"], Some("Cmd+Shift+."), "{}", has_text_or_shapes, grow),
        cmd!("format.decreaseFontSize", "Decrease Font Size", ["Home", "Font"], Some("Cmd+Shift+,"), "{}", has_text_or_shapes, shrink),
        cmd!(
            "format.color",
            "Font Color",
            ["Home", "Font"],
            None,
            "{color: {rgb: #RRGGBB} | {theme: accent1..6|text1|background1…}, with alpha?, mods?: [{kind, amount}] (a colour object)}",
            has_text_or_shapes,
            color
        ),
        cmd!("format.highlight", "Text Highlight Color", ["Home", "Font"], None, "{color? (absent = none)}", has_text_or_shapes, highlight),
        cmd!("format.case", "Change Case", ["Home", "Font"], Some("Shift+F3"), "{mode: sentence|lower|upper|title|toggle}", has_text_or_shapes, case),
        cmd!("format.caps", "Caps", [], None, "{caps: none|small|all}", has_text_or_shapes, caps),
        cmd!(
            "format.spacing",
            "Character Spacing",
            ["Home", "Font"],
            None,
            "{spacing: pt} (veryTight -3, tight -1.5, normal 0, loose 3, veryLoose 6)",
            has_text_or_shapes,
            spacing
        ),
        cmd!("format.clear", "Clear All Formatting", ["Home", "Font"], None, "{}", has_text_or_shapes, clear),
        cmd!("format.textShadow", "Text Shadow", ["Home", "Font"], None, "{on?: bool}", has_text_or_shapes, text_shadow),
        cmd!(
            "format.textOutline",
            "Text Outline",
            ["Shape Format", "Art Text Styles"],
            None,
            "{color?, width?: pt} (no color = none)",
            has_text_or_shapes,
            text_outline
        ),
        cmd!(
            "format.transform",
            "Transform",
            ["Shape Format", "Art Text Styles"],
            None,
            "{preset: textArchUp|textArchDown|textCircle|textWave1|textInflate|textDeflate|textSlantUp|… (none = no transform)}",
            has_text_or_shapes,
            transform
        ),
        cmd!(
            "format.align",
            "Align",
            ["Home", "Paragraph"],
            None,
            "{align: auto|left|center|right|justify, alignLast?: left|center|right|justify (a justified paragraph's last line), justifyBy?: space|character|kashida, ids?: [shape id]}",
            has_text_or_shapes,
            align
        ),
        cmd!(
            "format.rtl",
            "Right-to-Left Text Direction",
            ["Home", "Paragraph"],
            None,
            "{on?: bool} (off = left-to-right; switching mirrors left/right alignment)",
            has_text_or_shapes,
            rtl
        ),
        cmd!("format.alignLeft", "Align Left", ["Home", "Paragraph"], Some("Cmd+L"), "{}", has_text_or_shapes, |s, _| align_to(s, Align::Left)),
        cmd!("format.alignCenter", "Center", ["Home", "Paragraph"], Some("Cmd+E"), "{}", has_text_or_shapes, |s, _| align_to(s, Align::Center)),
        cmd!("format.alignRight", "Align Right", ["Home", "Paragraph"], Some("Cmd+R"), "{}", has_text_or_shapes, |s, _| align_to(s, Align::Right)),
        cmd!("format.justify", "Justify", ["Home", "Paragraph"], Some("Cmd+J"), "{}", has_text_or_shapes, |s, _| align_to(s, Align::Justify)),
        cmd!(
            "format.bullets",
            "Bullets",
            ["Home", "Paragraph"],
            None,
            "{on?: bool, char?: •|○|■|□|◆|➢|✓|–, bulletColor?, bulletSize?: 0.25..4 (a fraction of the text's font size)}",
            has_text_or_shapes,
            bullets
        ),
        cmd!(
            "format.numbering",
            "Numbering",
            ["Home", "Paragraph"],
            None,
            "{on?: bool, scheme?: arabicPeriod|arabicParenRight|upperRomanPeriod|lowerRomanPeriod|upperLetterPeriod|lowerLetterParenRight|lowerLetterPeriod|… (a numbering style word), start?: n}",
            has_text_or_shapes,
            numbering
        ),
        cmd!("format.indent", "Increase List Level", ["Home", "Paragraph"], Some("Tab"), "{}", has_text_or_shapes, |s, _| level(s, 1)),
        cmd!("format.outdent", "Decrease List Level", ["Home", "Paragraph"], Some("Shift+Tab"), "{}", has_text_or_shapes, |s, _| level(s, -1)),
        cmd!(
            "format.lineSpacing",
            "Line Spacing",
            ["Home", "Paragraph"],
            None,
            "{lineSpacing: number (lines: 1 single, 1.5, 2…) | {points: pt} (exactly) | {atLeast: pt} (at least; as format.state reads it)}",
            has_text_or_shapes,
            line_spacing
        ),
        cmd!(
            "format.paragraph",
            "Paragraph…",
            ["Format"],
            None,
            "{ids?: [shape id], align?: auto|left|center|right|justify, alignLast?: left|center|right|justify, justifyBy?: space|character|kashida, indentLeft?: pt, indentFirst?: pt (negative = hanging), spaceBefore?: pt, spaceAfter?: pt, lineSpacing?: number (lines) | {points: pt} | {atLeast: pt}, onSlide?: int (the slide the ids are on, from 1)}",
            has_text_or_shapes,
            paragraph
        ),
        cmd!(
            "format.verticalAlign",
            "Align Text",
            ["Home", "Paragraph"],
            None,
            "{verticalAlign: top|center|bottom}",
            has_text_or_shapes,
            vertical_align
        ),
        cmd!(
            "format.direction",
            "Text Direction",
            ["Home", "Paragraph"],
            None,
            "{direction: horizontal|vertical|vertical270|stacked|eastAsianVertical|mongolianVertical}",
            has_text_or_shapes,
            direction
        ),
        cmd!("format.columns", "Columns", ["Home", "Paragraph"], None, "{count, spacing?: pt}", has_text_or_shapes, columns),
        cmd!(
            "format.autofit",
            "Autofit",
            ["Format Shape", "Text Box"],
            None,
            "{kind: none|shrink|resize} (the text body's autofit: none, shrink text on overflow, resize the shape to fit)",
            has_text_or_shapes,
            autofit
        ),
        cmd!("format.wrap", "Wrap Text in Shape", ["Format Shape", "Text Box"], None, "{on: bool}", has_text_or_shapes, wrap),
        cmd!(
            "format.insets",
            "Text Box Margins",
            ["Format Shape", "Text Box"],
            None,
            "{left?, top?, right?, bottom?: pt} (the text's distance from the shape's edges, the text body's insets)",
            has_text_or_shapes,
            insets
        ),
        cmd!(noundo "format.painter", "Format Painter", ["Home", "Clipboard"], Some("Cmd+Shift+C"), "{sticky?: bool, id? (the shape whose look is picked up; else the text being edited or the selected shape)}", has_text_or_shapes, painter_pick),
        cmd!("format.painterApply", "Paste Formatting", [], Some("Cmd+Shift+V"), "{ids?}", has_text_or_shapes, painter_apply),
        cmd!(query "format.state", "Formatting State", [], None, "{} → {fontFamily, fontSize, bold, italic, underline, strikethrough, superscript, subscript, align, lineSpacing, painter, effective} (the values set at the selection, null when inherited, which format.* take back; effective: the values in effect, read only, with bullets and numbering)", has_doc, state),
    ]
}

fn on_param(p: &Value, current: Option<bool>) -> bool {
    bool_param(p, "on").unwrap_or(!current.unwrap_or(false))
}

/// The effective run props at the selection (first selected run).
pub(crate) fn current_run(s: &Session) -> RunProps {
    run_at_selection(s, true)
}

/// The run properties at the selection: as the text has them set (`resolved: false`), or in effect
/// after the paragraph, shape, layout, master and theme (`resolved: true`).
fn run_at_selection(s: &Session, resolved: bool) -> RunProps {
    let Ok(st) = s.doc() else { return RunProps::default() };
    let ctx = super::text::ctx_for(&st.doc, &st.selection);
    let (shape, para, run) = match &st.selection.text {
        Some(t) => {
            let Some(body) = super::text::body_of(st, t) else { return RunProps::default() };
            let a = t.ordered().0;
            let rp = if t.is_range() { ed::props_at(body, (a.0, a.1 + 1)) } else { ed::props_at(body, a) };
            let para = body.paragraphs.get(a.0).cloned().unwrap_or_default();
            (st.shape(t.shape).cloned().unwrap_or_default(), para, rp)
        }
        None => {
            let Some(sh) = st.selected_shapes().first().map(|x| (*x).clone()) else { return RunProps::default() };
            let para = sh.text.as_ref().and_then(|t| t.paragraphs.first().cloned()).unwrap_or_default();
            let rp = para.runs.first().map(|r| r.props.clone()).unwrap_or_default();
            (sh, para, rp)
        }
    };
    match ctx {
        Some(c) if resolved => resolve::run(&c, &shape, &para, &run),
        _ => run,
    }
}

fn current_para(s: &Session) -> ParaProps {
    para_at_selection(s, true)
}

/// The paragraph properties at the selection, as set or in effect (see [`run_at_selection`]).
fn para_at_selection(s: &Session, resolved: bool) -> ParaProps {
    let Ok(st) = s.doc() else { return ParaProps::default() };
    let ctx = super::text::ctx_for(&st.doc, &st.selection);
    let (shape, para) = match &st.selection.text {
        Some(t) => {
            let para = super::text::body_of(st, t).and_then(|b| b.paragraphs.get(t.caret.0).cloned()).unwrap_or_default();
            (st.shape(t.shape).cloned().unwrap_or_default(), para)
        }
        None => {
            let Some(sh) = st.selected_shapes().first().map(|x| (*x).clone()) else { return ParaProps::default() };
            let para = sh.text.as_ref().and_then(|t| t.paragraphs.first().cloned()).unwrap_or_default();
            (sh, para)
        }
    };
    match ctx {
        Some(c) if resolved => resolve::para(&c, &shape, &para),
        _ => para.props,
    }
}

fn bold(s: &mut Session, p: &Value) -> Result<Value> {
    let v = on_param(p, current_run(s).bold);
    format_run(s, &move |r| r.bold = Some(v))
}
fn italic(s: &mut Session, p: &Value) -> Result<Value> {
    let v = on_param(p, current_run(s).italic);
    format_run(s, &move |r| r.italic = Some(v))
}
fn underline(s: &mut Session, p: &Value) -> Result<Value> {
    let cur = current_run(s).underlined();
    let v = on_param(p, Some(cur));
    let style = match str_param(p, "style") {
        None => Underline::Single,
        Some(word) => Underline::parse(word).filter(|u| *u != Underline::None).ok_or_else(|| EngineError::BadParams {
            cmd: "format.underline".into(),
            msg: format!("`style` is one of {}", Underline::WORDS.iter().filter(|w| **w != "none").copied().collect::<Vec<_>>().join(", ")),
        })?,
    };
    format_run(s, &move |r| r.underline = Some(if v { style } else { Underline::None }))
}
fn strike(s: &mut Session, p: &Value) -> Result<Value> {
    let cur = current_run(s).strikethrough.is_some_and(|x| x != Strikethrough::None);
    let v = on_param(p, Some(cur));
    let d = bool_or(p, "double", false);
    format_run(s, &move |r| {
        r.strikethrough = Some(if !v {
            Strikethrough::None
        } else if d {
            Strikethrough::Double
        } else {
            Strikethrough::Single
        })
    })
}
fn superscript(s: &mut Session, p: &Value) -> Result<Value> {
    let v = on_param(p, Some(current_run(s).baseline.unwrap_or(0.0) > 0.0));
    format_run(s, &move |r| r.baseline = Some(if v { 0.3 } else { 0.0 }))
}
fn subscript(s: &mut Session, p: &Value) -> Result<Value> {
    let v = on_param(p, Some(current_run(s).baseline.unwrap_or(0.0) < 0.0));
    format_run(s, &move |r| r.baseline = Some(if v { -0.25 } else { 0.0 }))
}
fn font(s: &mut Session, p: &Value) -> Result<Value> {
    let f = str_param(p, "fontFamily").ok_or_else(|| bad("format.fontName", "missing `fontFamily`"))?.to_string();
    // An East Asian family (PingFang SC, Microsoft YaHei, Source Han Sans…) is also the runs' East
    // Asian font: with only <a:latin>, a .pptx reader draws the Han characters in the theme's
    // East Asian font and the digits in this one. A Latin family leaves the East Asian font alone.
    let east_asian = !kition_slide_fonts::east_asian_substitutes(&f).is_empty();
    let note = font_note(&f);
    let family = f.clone();
    let done = format_run(s, &move |r| {
        r.font_family = Some(family.clone());
        if east_asian {
            r.font_family_east_asian = Some(family.clone());
        }
    })?;
    Ok(note.unwrap_or(done))
}

/// For a family this machine does not have: what Kition draws it with, and that other apps without
/// it substitute their own font (so text reflows there). An agent cannot list the fonts otherwise;
/// in agent generation runs agents chose Aptos, Segoe UI and Microsoft YaHei, which neither
/// the kit nor other apps had, and the kit's preview (Inter) was not what other apps showed.
pub(crate) fn font_note(family: &str) -> Option<Value> {
    let db = kition_slide_fonts::FontDb::global();
    // A family the host lends is asked for once the command ran, and drawn from then on.
    if db.has_family(family) || db.can_lend(family) {
        return None;
    }
    let east_asian = kition_slide_fonts::east_asian_substitutes(family);
    let drawn = kition_slide_fonts::substitutes(family).iter().chain(east_asian).find(|f| db.has_family(f)).map(|f| (*f).to_owned());
    let installed: Vec<&str> =
        ["Inter", "Arimo", "Carlito", "Lora", "Tinos", "Source Han Sans CN", "PingFang SC", "Noto Sans CJK SC", "Helvetica Neue", "Arial"]
            .into_iter()
            .filter(|f| db.has_family(f))
            .collect();
    Some(json!({
        "fontFamily": family,
        "available": false,
        "drawnWith": drawn,
        "note": format!(
            "`{family}` is not installed here: Kition draws it with {}, and apps without it substitute their own font, so text may reflow. For the same look everywhere use an installed family, e.g. {}.",
            drawn.as_deref().unwrap_or("its default font"),
            installed.join(", ")
        ),
    }))
}
fn size(s: &mut Session, p: &Value) -> Result<Value> {
    let v = f64_param(p, "fontSize").ok_or_else(|| bad("format.fontSize", "missing `fontSize`"))?.clamp(1.0, 4000.0);
    format_run(s, &move |r| r.font_size = Some(v))
}

/// The font size list (grow/shrink steps through it).
pub const SIZES: [f64; 20] = [8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 48.0, 54.0, 60.0, 66.0];

fn step(cur: f64, up: bool) -> f64 {
    if up {
        SIZES.iter().copied().find(|v| *v > cur + 0.01).unwrap_or((cur + 8.0).min(4000.0))
    } else {
        SIZES.iter().rev().copied().find(|v| *v < cur - 0.01).unwrap_or((cur - 1.0).max(1.0))
    }
}

fn grow_shrink(s: &mut Session, up: bool) -> Result<Value> {
    // Each run steps from its own size.
    let st = s.doc()?;
    let ctx_sizes = current_run(s).font_size.unwrap_or(18.0);
    let _ = st;
    let base = ctx_sizes;
    format_run(s, &move |r| {
        let cur = r.font_size.unwrap_or(base);
        r.font_size = Some(step(cur, up));
    })
}
fn grow(s: &mut Session, _p: &Value) -> Result<Value> {
    grow_shrink(s, true)
}
fn shrink(s: &mut Session, _p: &Value) -> Result<Value> {
    grow_shrink(s, false)
}
fn color(s: &mut Session, p: &Value) -> Result<Value> {
    let c = colour_arg(p, "color", "format.color")?
        .ok_or_else(|| bad("format.color", "give `color`, a colour object such as {\"rgb\": \"#C00000\"} or {\"theme\": \"accent1\"}"))?;
    format_run(s, &move |r| r.fill = Some(Fill::solid(c.clone())))
}
fn highlight(s: &mut Session, p: &Value) -> Result<Value> {
    let c = colour_arg(p, "color", "format.highlight")?;
    format_run(s, &move |r| r.highlight = c.clone())
}
fn caps(s: &mut Session, p: &Value) -> Result<Value> {
    let c = match word_param(p, "caps", "format.caps", &["none", "small", "all"])?.unwrap_or("none") {
        "small" => Caps::Small,
        "all" => Caps::All,
        _ => Caps::None,
    };
    format_run(s, &move |r| r.caps = Some(c))
}
fn spacing(s: &mut Session, p: &Value) -> Result<Value> {
    let v = f64_param(p, "spacing").ok_or_else(|| bad("format.spacing", "missing `spacing` (points, e.g. 3)"))?.clamp(-100.0, 400.0);
    format_run(s, &move |r| r.spacing = Some(v))
}
fn clear(s: &mut Session, _p: &Value) -> Result<Value> {
    format_run(s, &|r| *r = RunProps { lang: r.lang.clone(), link: r.link.clone(), ..Default::default() })
}
fn text_shadow(s: &mut Session, p: &Value) -> Result<Value> {
    let v = on_param(p, Some(current_run(s).shadow().is_some()));
    let sh = kition_slide_model::style::Shadow {
        color: kition_slide_model::Color::from(kition_slide_color::Rgba::BLACK).with_alpha(0.43),
        blur: 3.0,
        distance: 2.0,
        angle: 45.0,
        sx: 1.0,
        sy: 1.0,
        kx: 0.0,
        ky: 0.0,
        align: None,
        rotate_with_shape: false,
    };
    format_run(s, &move |r| {
        // The run's effect list with its outer shadow set or taken out; a list left empty goes,
        // so the run follows its style's effects again.
        let mut effects = r.effects.clone().unwrap_or_default();
        effects.shadow = v.then(|| sh.clone());
        r.effects = (v || !effects.is_empty()).then_some(effects);
    })
}
fn text_outline(s: &mut Session, p: &Value) -> Result<Value> {
    let c = colour_arg(p, "color", "format.textOutline")?;
    let w = f64_or(p, "width", 0.75);
    format_run(s, &move |r| r.stroke = c.clone().map(|c| Line::solid(c, w)))
}

fn case(s: &mut Session, p: &Value) -> Result<Value> {
    let mode = word_param(p, "mode", "format.case", &["sentence", "lower", "upper", "title", "toggle"])?.unwrap_or("sentence").to_string();
    let st = s.doc()?;
    if let Some(t) = st.selection.text.clone() {
        let (a, b) = t.ordered();
        if a == b {
            return ok();
        }
        let m = mode.clone();
        super::text::edit_text(s, move |body, selection| {
            for pi in a.0..=b.0 {
                let Some(para) = body.paragraphs.get_mut(pi) else { continue };
                let n = para.char_len();
                let from = if pi == a.0 { a.1 } else { 0 };
                let to = if pi == b.0 { b.1 } else { n };
                let mut pos = 0;
                for r in &mut para.runs {
                    let len = r.char_len();
                    if r.kind == kition_slide_model::text::RunKind::Text {
                        let rs = from.max(pos).saturating_sub(pos);
                        let re = to.min(pos + len).saturating_sub(pos);
                        if re > rs {
                            let chars: Vec<char> = r.text.chars().collect();
                            let mid: String = chars.get(rs..re).map(|c| c.iter().collect()).unwrap_or_default();
                            let pre: String = chars.get(..rs).map(|c| c.iter().collect()).unwrap_or_default();
                            let post: String = chars.get(re..).map(|c| c.iter().collect()).unwrap_or_default();
                            r.text = format!("{pre}{}{post}", ed::change_case(&mid, &m));
                        }
                    }
                    pos += len;
                }
                if pi == b.0 {
                    // The suffix beyond the selection did not change. Its start moves with the last selected character.
                    let end = (pi, para.char_len().saturating_sub(n.saturating_sub(to)));
                    if selection.caret == b {
                        selection.caret = end;
                    } else {
                        selection.anchor = end;
                    }
                }
            }
        })?;
        return ok();
    }
    edit_shapes(s, &json!({}), "format.case", |sh| {
        if let Some(t) = sh.text.as_mut() {
            for para in &mut t.paragraphs {
                for r in &mut para.runs {
                    if r.kind == kition_slide_model::text::RunKind::Text {
                        r.text = ed::change_case(&r.text, &mode);
                    }
                }
            }
        }
        Ok(())
    })
}

fn align_to(s: &mut Session, a: Align) -> Result<Value> {
    set_align(s, a, None, None)
}

/// Sets a paragraph's alignment and, for a justified one, its last line and its means: the three
/// are set together, as they are inherited together.
fn set_align(s: &mut Session, a: Align, last: Option<AlignLast>, by: Option<JustifyBy>) -> Result<Value> {
    format_para(s, &move |p| {
        p.props.align = Some(a);
        p.props.align_last = last;
        p.props.justify_by = by;
    })
}

fn align(s: &mut Session, p: &Value) -> Result<Value> {
    let (a, last, by) = align_params(p, "format.align")?;
    set_align(s, a.unwrap_or(Align::Left), last, by)
}

/// A paragraph's `align`, `alignLast` and `justifyBy` parameters, as stored; another word is
/// refused with the words each takes.
fn align_params(p: &Value, cmd: &str) -> Result<(Option<Align>, Option<AlignLast>, Option<JustifyBy>)> {
    fn word<T>(p: &Value, key: &str, cmd: &str, parse: fn(&str) -> Option<T>, words: &str) -> Result<Option<T>> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_str().and_then(parse).map(Some).ok_or_else(|| bad(cmd, format!("`{key}` is {v}: {words}"))),
        }
    }
    Ok((
        word(p, "align", cmd, Align::parse, ALIGN_WORDS)?,
        word(p, "alignLast", cmd, AlignLast::parse, ALIGN_LAST_WORDS)?,
        word(p, "justifyBy", cmd, JustifyBy::parse, JUSTIFY_BY_WORDS)?,
    ))
}

/// Paragraph reading direction. Switching it mirrors left and right alignment, so text that sat
/// at the start edge stays there.
fn rtl(s: &mut Session, p: &Value) -> Result<Value> {
    let on = on_param(p, current_para(s).rtl);
    format_para(s, &move |para| {
        if para.props.rtl.unwrap_or(false) != on {
            para.props.align = match para.props.align {
                None | Some(Align::Left) => Some(Align::Right),
                Some(Align::Right) => Some(Align::Left),
                other => other,
            };
        }
        para.props.rtl = Some(on);
    })
}

fn bullets(s: &mut Session, p: &Value) -> Result<Value> {
    let cur = matches!(current_para(s).bullet, Some(Bullet::Char { .. }));
    let on = on_param(p, Some(cur));
    let ch = str_param(p, "char").unwrap_or("•").to_string();
    let col = match p.get("bulletColor").filter(|v| !v.is_null()) {
        None => None,
        Some(c) => Some(colour("format.bullets", "bulletColor", c)?),
    };
    let size = match p.get("bulletSize").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_f64().filter(|f| (0.25..=4.0).contains(f)).ok_or_else(|| {
            bad("format.bullets", format!("`bulletSize` is {v}: a fraction of the text's font size from 0.25 to 4 (1 is the text's size)"))
        })?),
    };
    let explicit_char = p.get("char").is_some();
    format_para(s, &move |para| {
        if on {
            para.props.bullet = Some(Bullet::Char { char: ch.clone() });
            para.props.bullet_font_family = if explicit_char { Some("Arial".into()) } else { para.props.bullet_font_family.clone() };
            if col.is_some() {
                para.props.bullet_color = col.clone();
            }
            if size.is_some() {
                para.props.bullet_size = size;
            }
            if para.props.indent.is_none_or(|i| i >= 0.0) && para.props.margin_left.is_none_or(|m| m == 0.0) {
                para.props.margin_left = Some(18.0 + 36.0 * para.level as f64);
                para.props.indent = Some(-18.0);
            }
        } else {
            para.props.bullet = Some(Bullet::None);
            para.props.indent = Some(0.0);
            para.props.margin_left = Some(36.0 * para.level as f64);
        }
    })
}

fn numbering(s: &mut Session, p: &Value) -> Result<Value> {
    let cur = matches!(current_para(s).bullet, Some(Bullet::AutoNum { .. }));
    let on = on_param(p, Some(cur));
    const STYLES: [&str; kition_office_core::drawingml::NUMBERING_STYLES.len()] = {
        let mut words = [""; kition_office_core::drawingml::NUMBERING_STYLES.len()];
        let mut i = 0;
        while i < words.len() {
            words[i] = kition_office_core::drawingml::NUMBERING_STYLES[i].0;
            i += 1;
        }
        words
    };
    let scheme = word_param(p, "scheme", "format.numbering", &STYLES)?.unwrap_or("arabicPeriod").to_string();
    let start = index_param(p, "start", "format.numbering")?.map(|v| v.clamp(1, 32767) as u32).unwrap_or(1);
    format_para(s, &move |para| {
        if on {
            para.props.bullet = Some(Bullet::AutoNum { scheme: scheme.clone(), start_at: start });
            para.props.margin_left = Some(27.0 + 36.0 * para.level as f64);
            para.props.indent = Some(-27.0);
        } else {
            para.props.bullet = Some(Bullet::None);
            para.props.indent = Some(0.0);
            para.props.margin_left = Some(36.0 * para.level as f64);
        }
    })
}

fn level(s: &mut Session, d: i32) -> Result<Value> {
    format_para(s, &move |p| {
        let l = (p.level as i32 + d).clamp(0, 8) as u8;
        // Explicit indents shift with the level.
        if l != p.level {
            if let Some(m) = p.props.margin_left.as_mut() {
                *m = (*m + 36.0 * d as f64).max(0.0);
            }
            p.level = l;
        }
    })
}

fn line_spacing(s: &mut Session, p: &Value) -> Result<Value> {
    let sp = line_spacing_param(p, "format.lineSpacing")?.ok_or_else(|| bad("format.lineSpacing", "missing `lineSpacing`"))?;
    format_para(s, &move |para| para.props.line_spacing = Some(sp))
}

/// `lineSpacing`: a number of lines (1 is single), `{points}` (exactly) or `{atLeast}` (at least,
/// higher when the text needs it), as stored and as `format.state` reads it.
fn line_spacing_param(p: &Value, cmd: &str) -> Result<Option<Spacing>> {
    let Some(v) = p.get("lineSpacing").filter(|v| !v.is_null()) else { return Ok(None) };
    let sp = match v.as_f64() {
        Some(lines) => Spacing::Lines { value: lines },
        None => serde_json::from_value::<Spacing>(v.clone()).map_err(|_| bad(cmd, format!("`lineSpacing` is {v}: {SPACING_FORMS}")))?,
    };
    Ok(Some(match sp {
        Spacing::Lines { value } if value.is_finite() => Spacing::Lines { value: value.clamp(0.0, 9.99) },
        Spacing::Points { value } if value.is_finite() => Spacing::Points { value: value.clamp(0.0, 1584.0) },
        Spacing::AtLeast { value } if value.is_finite() => Spacing::AtLeast { value: value.clamp(0.0, 1584.0) },
        _ => return Err(bad(cmd, format!("`lineSpacing` is {v}: {SPACING_FORMS}"))),
    }))
}

fn paragraph(s: &mut Session, p: &Value) -> Result<Value> {
    let (a, last, by) = align_params(p, "format.paragraph")?;
    let ml = f64_param(p, "indentLeft");
    let ind = f64_param(p, "indentFirst");
    let sb = f64_param(p, "spaceBefore");
    let sa = f64_param(p, "spaceAfter");
    let ls = line_spacing_param(p, "format.paragraph")?;
    format_para(s, &move |para| {
        // `align` sets the three together; without it, `alignLast` and `justifyBy` set their own.
        if a.is_some() {
            para.props.align = a;
            para.props.align_last = last;
            para.props.justify_by = by;
        } else {
            if last.is_some() {
                para.props.align_last = last;
            }
            if by.is_some() {
                para.props.justify_by = by;
            }
        }
        if ml.is_some() {
            para.props.margin_left = ml.map(|v| v.max(0.0));
        }
        if ind.is_some() {
            para.props.indent = ind;
        }
        if let Some(v) = sb {
            para.props.space_before = Some(Spacing::Points { value: v.max(0.0) });
        }
        if let Some(v) = sa {
            para.props.space_after = Some(Spacing::Points { value: v.max(0.0) });
        }
        if ls.is_some() {
            para.props.line_spacing = ls;
        }
    })
}

fn vertical_align(s: &mut Session, p: &Value) -> Result<Value> {
    let a = match str_param(p, "verticalAlign") {
        Some("top") => VerticalAlign::Top,
        Some("center") => VerticalAlign::Center,
        Some("bottom") => VerticalAlign::Bottom,
        _ => return Err(bad("format.verticalAlign", "`verticalAlign` is top, center or bottom")),
    };
    format_body(s, &move |b| b.vertical_align = Some(a))
}
/// Art text: the preset text warp (KitDrawing 1.3 DR26), as `drawing.text`'s `warp` sets it.
fn transform(s: &mut Session, p: &Value) -> Result<Value> {
    let warp = match str_param(p, "preset").unwrap_or("none") {
        "none" | "textPlain" | "textNoShape" => None,
        w if kition_office_core::warp::is_warp(w) => Some(w.to_string()),
        w => {
            return Err(EngineError::BadParams {
                cmd: "format.transform".into(),
                msg: format!("`preset` is `{w}`: give a text warp preset (textArchUp, textArchDown, textCircle, textWave1, textInflate, …) or none"),
            });
        }
    };
    // A new preset starts from its own defaults.
    format_body(s, &move |b| {
        if b.warp.as_ref().map(|w| &w.preset) != warp.as_ref() {
            b.warp = warp.as_ref().map(|preset| kition_slide_model::text::Warp { preset: preset.clone(), adjust: Default::default() });
        }
    })
}
fn direction(s: &mut Session, p: &Value) -> Result<Value> {
    let d = match p.get("direction") {
        None => {
            return Err(bad(
                "format.direction",
                "missing `direction`: horizontal, vertical, vertical270, stacked, eastAsianVertical or mongolianVertical",
            ));
        }
        Some(v) => serde_json::from_value::<TextDirection>(v.clone()).map_err(|_| {
            bad("format.direction", format!("`direction` is {v}: horizontal, vertical, vertical270, stacked, eastAsianVertical or mongolianVertical"))
        })?,
    };
    format_body(s, &move |b| b.direction = Some(d))
}
fn columns(s: &mut Session, p: &Value) -> Result<Value> {
    let n = index_param(p, "count", "format.columns")?.unwrap_or(1).clamp(1, 16) as u32;
    let sp = f64_or(p, "spacing", 0.0).max(0.0);
    format_body(s, &move |b| {
        b.columns = Some(n);
        b.column_spacing = Some(sp);
    })
}
fn autofit(s: &mut Session, p: &Value) -> Result<Value> {
    let m = match str_param(p, "kind") {
        Some("none") => Autofit::None,
        Some("shrink") => Autofit::SHRINK,
        Some("resize") => Autofit::Resize,
        _ => return Err(bad("format.autofit", "`kind` is none, shrink or resize")),
    };
    format_body(s, &move |b| b.autofit = Some(m))
}
fn wrap(s: &mut Session, p: &Value) -> Result<Value> {
    let on = bool_or(p, "on", true);
    format_body(s, &move |b| b.wrap = Some(on))
}
fn insets(s: &mut Session, p: &Value) -> Result<Value> {
    let (l, t, r, b) = (f64_param(p, "left"), f64_param(p, "top"), f64_param(p, "right"), f64_param(p, "bottom"));
    format_body(s, &move |bp| {
        if l.is_some() {
            bp.insets[0] = l.map(|v| v.max(0.0));
        }
        if t.is_some() {
            bp.insets[1] = t.map(|v| v.max(0.0));
        }
        if r.is_some() {
            bp.insets[2] = r.map(|v| v.max(0.0));
        }
        if b.is_some() {
            bp.insets[3] = b.map(|v| v.max(0.0));
        }
    })
}

/// Formatting picked up by the Format Painter.
#[derive(Clone, Debug, Default)]
pub struct Painted {
    pub run: Option<RunProps>,
    pub para: Option<ParaProps>,
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    pub effects: Option<Effects>,
    pub style: Option<kition_slide_model::ShapeStyle>,
    /// The fill, line and effects shown, for a chart: it has no style to take them from.
    pub shown: (Option<Fill>, Option<Line>, Option<Effects>),
}

/// The look `sh` shows, whether its own, its style's or its layout's: what a chart painted with it
/// takes. A color a style colors is the color it shows.
fn shown_look(st: &crate::DocState, sh: &Shape) -> (Option<Fill>, Option<Line>, Option<Effects>) {
    let own = || (sh.own_fill().cloned(), sh.own_line().cloned(), sh.own_effects().cloned());
    if matches!(sh.kind, kition_slide_model::ShapeKind::Chart(_)) {
        return own();
    }
    let Some(ctx) = super::text::ctx_for(&st.doc, &st.selection) else { return own() };
    let color = |color: &mut kition_slide_model::Color, ph| *color = kition_slide_model::Color::from(ctx.color(color, Some(ph)));
    let colored = |fill: Option<Fill>, ph: Option<kition_slide_model::Rgba>| {
        let mut fill = fill;
        let Some(ph) = ph else { return fill };
        match &mut fill {
            Some(Fill::Solid(solid)) => color(solid, ph),
            Some(Fill::Gradient(gradient)) => gradient.stops.iter_mut().for_each(|stop| color(&mut stop.color, ph)),
            Some(Fill::Pattern(pattern)) => {
                color(&mut pattern.fg, ph);
                color(&mut pattern.bg, ph);
            }
            _ => {}
        }
        fill
    };
    let (fill, ph) = resolve::fill(&ctx, sh);
    let (mut line, line_ph) = resolve::line(&ctx, sh);
    line.fill = colored(line.fill, line_ph);
    let (mut effects, effects_ph) = resolve::effects(&ctx, sh);
    if let (Some(shadow), Some(ph)) = (effects.as_mut().and_then(|e| e.shadow.as_mut()), effects_ph) {
        color(&mut shadow.color, ph);
    }
    (colored(fill, ph), Some(line), effects)
}

fn painter_pick(s: &mut Session, p: &Value) -> Result<Value> {
    let named = named_shape(s, p, "format.painter")?;
    let st = s.doc()?;
    let mut painted = Painted::default();
    // A shape `id` names gives its look; else the text being edited, else the first selected shape.
    let shape = match named {
        Some(id) => st.shape(id),
        None => st.selected_shapes().first().copied(),
    };
    if let (None, Some(t)) = (named, &st.selection.text) {
        if let Some(b) = super::text::body_of(st, t) {
            let a = t.ordered().0;
            painted.run = Some(ed::props_at(b, (a.0, a.1 + 1)));
            painted.para = b.paragraphs.get(a.0).map(|x| x.props.clone());
        }
    } else if let Some(sh) = shape {
        // The fill of an object kept as its file has it is the picture it is shown as.
        painted.fill = sh.own_fill().cloned().filter(|_| !sh.is_kept());
        painted.line = sh.own_line().cloned();
        painted.effects = sh.own_effects().cloned();
        if !sh.is_kept() {
            painted.shown = shown_look(st, sh);
        }
        painted.style = sh.style.clone();
        painted.run = sh.text.as_ref().and_then(|t| t.paragraphs.first()).and_then(|p| p.runs.first()).map(|r| r.props.clone());
    }
    s.painter = Some((painted, bool_or(p, "sticky", false)));
    Ok(json!({"armed": true}))
}

pub(crate) fn apply_painted(sh: &mut Shape, p: &Painted) {
    if matches!(sh.kind, kition_slide_model::ShapeKind::Chart(_)) {
        if p.shown != Default::default() {
            let (fill, line, effects) = p.shown.clone();
            sh.set_fill(fill);
            sh.set_line(line);
            sh.set_effects(effects);
        }
        return;
    }
    if p.fill.is_some() || p.style.is_some() {
        sh.fill.clone_from(&p.fill);
        sh.line.clone_from(&p.line);
        sh.effects.clone_from(&p.effects);
        sh.style.clone_from(&p.style);
    }
    if let (Some(r), Some(t)) = (&p.run, sh.text.as_mut()) {
        ed::format_all(t, &|rp| *rp = r.clone());
    }
}

fn painter_apply(s: &mut Session, p: &Value) -> Result<Value> {
    let Some((painted, sticky)) = s.painter.clone() else { return Err(bad("format.painterApply", "pick formatting with the Format Painter first")) };
    if !sticky {
        s.painter = None;
    }
    if s.doc()?.selection.text.as_ref().is_some_and(|t| t.is_range()) && p.get("ids").is_none() && p.get("id").is_none_or(Value::is_null) {
        if let Some(r) = painted.run.clone() {
            format_run(s, &move |rp| *rp = r.clone())?;
        }
        if let Some(pp) = painted.para.clone() {
            format_para(s, &move |para| para.props = pp.clone())?;
        }
        return ok();
    }
    edit_shapes(s, p, "format.painterApply", |sh| {
        apply_painted(sh, &painted);
        Ok(())
    })
}

/// The formatting at the selection: at the top level the values the text has set, which the
/// format commands take back as they are (`null`: not set here, inherited); under `effective`
/// the values in effect after inheritance, read only.
fn state(s: &mut Session, _p: &Value) -> Result<Value> {
    let (direct, para) = (run_at_selection(s, false), para_at_selection(s, false));
    let (r, pp) = (current_run(s), current_para(s));
    let st = s.doc()?;
    let family = super::text::ctx_for(&st.doc, &st.selection).map(|c| resolve::font_family(&c, &r)).unwrap_or_default();
    Ok(json!({
        "fontFamily": direct.font_family,
        "fontSize": direct.font_size,
        "bold": direct.bold,
        "italic": direct.italic,
        "underline": direct.underline.map(|u| u != Underline::None),
        "strikethrough": direct.strikethrough.map(|x| x != Strikethrough::None),
        "superscript": direct.baseline.map(|b| b > 0.0),
        "subscript": direct.baseline.map(|b| b < 0.0),
        "align": para.align,
        "alignLast": para.align_last,
        "justifyBy": para.justify_by,
        "lineSpacing": para.line_spacing,
        "painter": s.painter.is_some(),
        "effective": {
            "fontFamily": family,
            "fontSize": r.font_size,
            "bold": r.bold.unwrap_or(false),
            "italic": r.italic.unwrap_or(false),
            "underline": r.underlined(),
            "strikethrough": r.strikethrough.is_some_and(|x| x != Strikethrough::None),
            "superscript": r.baseline.unwrap_or(0.0) > 0.0,
            "subscript": r.baseline.unwrap_or(0.0) < 0.0,
            "align": pp.align,
            "alignLast": pp.align_last,
            "justifyBy": pp.justify_by,
            "bullets": matches!(pp.bullet, Some(Bullet::Char { .. })),
            "numbering": matches!(pp.bullet, Some(Bullet::AutoNum { .. })),
            "lineSpacing": pp.line_spacing,
        },
    }))
}

#[cfg(test)]
mod transform_tests {
    use crate::Session;
    use serde_json::json;

    #[test]
    fn transform_bends_the_selected_shapes_text_like_drawing_text() {
        let mut s = Session::with_new();
        let id =
            s.execute("drawing.insert", &json!({ "kind": "textBox", "text": {"paragraphs": [{"runs": [{"text": "Art text"}]}]} })).unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string();
        let warp = |s: &mut Session| s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["text"]["warp"]["preset"].clone();
        s.execute("format.transform", &json!({ "preset": "textInflate" })).unwrap();
        assert_eq!(warp(&mut s), "textInflate");
        s.execute("format.transform", &json!({ "preset": "none" })).unwrap();
        assert!(warp(&mut s).is_null());
        assert!(s.execute("format.transform", &json!({ "preset": "textSpiral" })).is_err());
    }
}
