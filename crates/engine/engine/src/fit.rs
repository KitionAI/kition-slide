//! Where one object on a slide is drawn against the slide's edges and against its own box: what
//! `slide_check` reports about it (`slide.off-slide`, `slide.text-off-slide`,
//! `slide.partly-off-slide`, `slide.text-overflow`), and what `drawing.insert`, `drawing.transform`
//! and `drawing.text` answer about the object they made or changed, so an agent learns it in the
//! same call. Only objects on the slide itself are measured (a group's members are placed in their
//! group's coordinates), and hidden ones are not.

use kition_slide_geom::{Rect, Xfrm};
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::text::Autofit;
use kition_slide_model::{Fill, Shape, ShapeKind, Slide, SlideFile};
use serde_json::{Value, json};

/// How far (points) a box may pass an edge before it counts: anti-aliasing and rounding.
const EDGE: f64 = 0.5;

/// One finding about one object.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub code: &'static str,
    /// A warning; otherwise a note (`info`).
    pub warning: bool,
    pub message: String,
    /// The command and parameters that fix it.
    pub fix: Option<(&'static str, Value)>,
}

impl Finding {
    /// The finding as a command's answer carries it: `{code, severity, message, fix?}`, as
    /// `slide_check` reports it.
    pub fn to_json(&self) -> Value {
        let mut out = json!({ "code": self.code, "severity": if self.warning { "warning" } else { "info" }, "message": self.message });
        if let Some((command, params)) = &self.fix {
            out["fix"] = json!({ "command": command, "params": params });
        }
        out
    }
}

/// [`fix_params`] for a command that takes one object (`drawing.text`): `id` instead of `ids`.
pub fn text_fix_params(shape: &Shape, number: u32, rest: Value) -> Value {
    let mut out = fix_params(shape, number, rest);
    if let Some(object) = out.as_object_mut()
        && let Some(Value::Array(mut ids)) = object.remove("ids")
        && !ids.is_empty()
    {
        object.insert("id".into(), ids.swap_remove(0));
    }
    out
}

/// The parameters of a fix that name `shape`: its tool id (`shape:<identity>`), which names its
/// slide too, as `slide_inspect` lists it; a shape without one by its number and `onSlide`.
pub fn fix_params(shape: &Shape, number: u32, rest: Value) -> Value {
    let mut out = if shape.identity.is_empty() {
        json!({ "ids": [shape.id.0], "onSlide": number })
    } else {
        json!({ "ids": [crate::cmd::inspect::shape_tool_id(shape)] })
    };
    if let (Some(out), Value::Object(rest)) = (out.as_object_mut(), rest) {
        out.extend(rest);
    }
    out
}

/// The box a frame covers on the slide, turned by its rotation.
pub fn bounds(x: &Xfrm) -> Rect {
    let turn = x.rotation.rem_euclid(360.0);
    if turn.abs() < 0.01 || (turn - 180.0).abs() < 0.01 {
        return Rect::new(x.x, x.y, x.x + x.width, x.y + x.height);
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (half_w, half_h) = ((x.width * cos).abs() / 2.0 + (x.height * sin).abs() / 2.0, (x.width * sin).abs() / 2.0 + (x.height * cos).abs() / 2.0);
    let (cx, cy) = (x.x + x.width / 2.0, x.y + x.height / 2.0);
    Rect::new(cx - half_w, cy - half_h, cx + half_w, cy + half_h)
}

/// How far `r` reaches past each edge of a `w` × `h` slide: left, top, right, bottom (0 inside).
fn past(r: Rect, w: f64, h: f64) -> [f64; 4] {
    [(-r.x0).max(0.0), (-r.y0).max(0.0), (r.x1 - w).max(0.0), (r.y1 - h).max(0.0)]
}

/// "190 pt past the right edge and 160 pt past the bottom edge".
fn edges(p: [f64; 4]) -> String {
    let parts: Vec<String> = ["left", "top", "right", "bottom"]
        .iter()
        .zip(p)
        .filter(|(_, by)| *by > EDGE)
        .map(|(edge, by)| format!("{} pt past the {edge} edge", by.ceil()))
        .collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The boxes of the laid-out lines of a top-level text shape, on the slide (points): none for a
/// shape that is hidden, rotated, holds no text, or whose text runs vertically.
pub fn text_lines(ctx: &Ctx, shape: &Shape) -> Vec<Rect> {
    let Some(body) = &shape.text else { return vec![] };
    if shape.hidden || body.text().trim().is_empty() || !matches!(shape.kind, ShapeKind::Shape) {
        return vec![];
    }
    let x = shape.xfrm.unwrap_or_else(|| resolve::xfrm(ctx, shape));
    if x.rotation.rem_euclid(360.0).abs() > 0.01 || x.width <= 0.0 || x.height <= 0.0 {
        return vec![];
    }
    let geo = kition_slide_render::shape_geometry(shape, x.width, x.height);
    let opts = kition_slide_text::Opts {
        rect: geo.text_rect,
        fields: &kition_slide_text::NoFields,
        prompt_color: None,
        no_shrink: false,
        empty_bullets: false,
    };
    let layout = kition_slide_text::layout(ctx, shape, body, &opts);
    if layout.rotation.rem_euclid(360.0).abs() > 0.01 {
        return vec![];
    }
    layout
        .lines
        .iter()
        .filter(|line| line.extent.1 - line.extent.0 > 0.5 && line.bottom > line.top)
        .map(|line| Rect::new(x.x + line.extent.0, x.y + line.top, x.x + line.extent.1, x.y + line.bottom))
        .collect()
}

/// Whether the shape draws a fill or an outline, so its box is seen.
fn bounded(ctx: &Ctx, shape: &Shape) -> bool {
    let filled = matches!(resolve::fill(ctx, shape).0, Some(fill) if !matches!(fill, Fill::None | Fill::Background | Fill::Group));
    let outlined = !matches!(resolve::line(ctx, shape).0.fill, None | Some(Fill::None));
    filled || outlined
}

/// The height the shape's frame needs for its text (horizontal text), when its text is taller.
fn needed_height(ctx: &Ctx, shape: &Shape, x: &Xfrm) -> Option<f64> {
    let body = shape.text.as_ref()?;
    let geo = kition_slide_render::shape_geometry(shape, x.width, x.height);
    let need = kition_slide_text::fit_height(ctx, shape, body, geo.text_rect, &kition_slide_text::NoFields);
    let extra = (x.height - geo.text_rect.height()).max(0.0);
    let height = (need + extra).ceil();
    (height > x.height + EDGE).then_some(height)
}

/// What is wrong with the text's fit in its box, as `slide.text-overflow` reports it. Text that
/// resizes its box (a text box's "resize shape to fit text") is laid out in the box as stored: a
/// box made elsewhere, or sized by a frame given later, can be shorter than its text, which then
/// runs on below it. That is reported when the box is seen (a fill or an outline) or the text
/// below it runs over another object on the slide; otherwise the text reads as if the box had
/// grown, and what it runs into is reported as `slide.text-overlap` and `slide.text-off-slide`.
fn overflow(ctx: &Ctx, slide: &Slide, number: u32, shape: &Shape, x: &Xfrm) -> Option<Finding> {
    let body = shape.text.as_ref()?;
    if body.text().trim().is_empty() || !matches!(shape.kind, ShapeKind::Shape) {
        return None;
    }
    let geo = kition_slide_render::shape_geometry(shape, x.width, x.height);
    let opts = kition_slide_text::Opts {
        rect: geo.text_rect,
        fields: &kition_slide_text::NoFields,
        prompt_color: None,
        no_shrink: false,
        empty_bullets: false,
    };
    if !kition_slide_text::layout(ctx, shape, body, &opts).overflow {
        return None;
    }
    let name = &shape.name;
    if resolve::body(ctx, shape).autofit != Some(Autofit::Resize) {
        return Some(Finding {
            code: "slide.text-overflow",
            warning: true,
            message: format!("The text of \"{name}\" does not fit its box."),
            fix: Some(("drawing.text", text_fix_params(shape, number, json!({ "text": { "autofit": { "kind": "shrink" } } })))),
        });
    }
    let frame = bounds(x);
    let below: Vec<Rect> = text_lines(ctx, shape).into_iter().filter(|line| line.y1 > frame.y1 + EDGE || line.x1 > frame.x1 + EDGE).collect();
    let runs_over = slide.shapes.iter().filter(|other| other.id != shape.id && !other.hidden).any(|other| {
        let o = bounds(&other.xfrm.unwrap_or_else(|| resolve::xfrm(ctx, other)));
        below.iter().any(|line| line.x1.min(o.x1) - line.x0.max(o.x0) > 2.0 && line.y1.min(o.y1) - line.y0.max(o.y0) > 2.0)
    });
    if !bounded(ctx, shape) && !runs_over {
        return None;
    }
    let height = needed_height(ctx, shape, x)?;
    let mut frame = json!({ "x": x.x, "y": x.y, "width": x.width, "height": height });
    if x.rotation != 0.0 {
        frame["rotation"] = json!(x.rotation);
    }
    Some(Finding {
        code: "slide.text-overflow",
        warning: true,
        message: format!(
            "The text of \"{name}\" needs a box {height} pt high, but its box is {} pt high, so the text runs on below it{}.",
            x.height.round(),
            if runs_over { " over another object" } else { "" }
        ),
        fix: Some(("drawing.transform", fix_params(shape, number, json!({ "frame": frame })))),
    })
}

/// A frame of the same size moved inside the slide (shrunk to the slide where it is larger).
fn inside(x: &Xfrm, w: f64, h: f64) -> Value {
    let (width, height) = (x.width.min(w), x.height.min(h));
    let mut frame =
        json!({ "x": x.x.clamp(0.0, (w - width).max(0.0)), "y": x.y.clamp(0.0, (h - height).max(0.0)), "width": width, "height": height });
    if x.rotation != 0.0 {
        frame["rotation"] = json!(x.rotation);
    }
    frame
}

/// What `slide_check` reports about the object `shape` on slide `slide` (counted from 1 as
/// `number`) of `pres`: entirely outside the slide (`slide.off-slide`), its text drawn past an
/// edge (`slide.text-off-slide`), the object partly outside (`slide.partly-off-slide`, a note:
/// a decorative bleed is common), and its text not fitting its box (`slide.text-overflow`).
/// Nothing for an object in a group or a hidden one.
pub fn findings(pres: &SlideFile, slide: &Slide, number: u32, shape: &Shape) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(ctx) = Ctx::for_slide(pres, slide) else { return out };
    if shape.hidden || !slide.shapes.iter().any(|top| top.id == shape.id) {
        return out;
    }
    let (w, h) = (pres.slide_size.width, pres.slide_size.height);
    let x = shape.xfrm.unwrap_or_else(|| resolve::xfrm(&ctx, shape));
    let name = &shape.name;
    let frame = bounds(&x);
    if x.width > 0.0 && x.height > 0.0 && (frame.x1 <= 0.0 || frame.y1 <= 0.0 || frame.x0 >= w || frame.y0 >= h) {
        out.push(Finding {
            code: "slide.off-slide",
            warning: true,
            message: format!("\"{name}\" lies entirely outside the slide, so the show never displays it."),
            fix: Some((
                "drawing.transform",
                fix_params(
                    shape,
                    number,
                    json!({ "dx": x.x.clamp(0.0, (w - x.width).max(0.0)) - x.x, "dy": x.y.clamp(0.0, (h - x.height).max(0.0)) - x.y }),
                ),
            )),
        });
    } else {
        let lines = text_lines(&ctx, shape);
        let text = lines.iter().copied().reduce(|a, b| a.union(b)).map(|r| past(r, w, h)).filter(|p| p.iter().any(|by| *by > EDGE));
        let fix = Some(("drawing.transform", fix_params(shape, number, json!({ "frame": inside(&x, w, h) }))));
        if let Some(text) = text {
            out.push(Finding {
                code: "slide.text-off-slide",
                warning: true,
                message: format!(
                    "The text of \"{name}\" is drawn {} of the slide, so the show cuts it off there: move its box inside the slide, or narrow it so the text wraps.",
                    edges(text)
                ),
                fix,
            });
        } else if x.width > 0.0 && x.height > 0.0 && past(frame, w, h).iter().any(|by| *by > EDGE) {
            out.push(Finding {
                code: "slide.partly-off-slide",
                warning: false,
                message: format!(
                    "\"{name}\" reaches {} of the slide; the show cuts it at the edge. Keep it so for a deliberate bleed; otherwise move it inside.",
                    edges(past(frame, w, h))
                ),
                fix,
            });
        }
    }
    out.extend(overflow(&ctx, slide, number, shape, &x));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_named_with_how_far() {
        assert_eq!(edges([0.0, 0.0, 190.0, 160.0]), "190 pt past the right edge and 160 pt past the bottom edge");
        assert_eq!(edges([2.2, 0.3, 0.0, 0.0]), "3 pt past the left edge");
        assert_eq!(edges([1.0, 1.0, 1.0, 0.0]), "1 pt past the left edge, 1 pt past the top edge and 1 pt past the right edge");
    }

    #[test]
    fn a_turned_frame_covers_its_turned_box() {
        let square = bounds(&Xfrm { x: 0.0, y: 0.0, width: 100.0, height: 100.0, rotation: 45.0, ..Xfrm::default() });
        assert!((square.x0 + 20.71).abs() < 0.01 && (square.x1 - 120.71).abs() < 0.01, "{square:?}");
    }
}
