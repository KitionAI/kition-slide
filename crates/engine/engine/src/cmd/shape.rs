//! Shape Format: position and size, rotation, flips, geometry, fill, outline, effects, styles,
//! names and alt text.

use kition_slide_color::{Rgba, SchemeSlot};
use kition_slide_model::style::{GRADIENT_PATH_WORDS, Glow, Gradient, GradientPath, GradientStop, LineEnd, Reflection, Shadow};
use kition_slide_model::{Color, Fill, Geom, Line, ShapeStyle};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "shape.connect",
            "Connect Shapes",
            [],
            None,
            "{from: shape id, to: shape id, fromSite?, toSite?: site index (default: the closest pair), id?: existing line to glue (else a new connector), preset?: straightConnector1|bentConnector3|curvedConnector3} → {id}",
            has_slide,
            connect
        ),
        cmd!(
            "shape.freeform",
            "Freeform",
            ["Insert", "Shapes"],
            None,
            "{points: [[x, y], …] slide pt (≥ 2), closed?: bool (filled shape), smooth?: bool (curve through the points)} → {id}",
            has_slide,
            freeform
        ),
        cmd!(query "shape.sites", "Connection Sites", [], None, "{id} → [[x, y]] connection sites in slide points", has_slide, sites),
        cmd!(
            "shape.move",
            "Move",
            [],
            None,
            "{dx?, dy?: pt (relative) | x?, y?: pt (absolute), ids?, toSlide?: slide tool id}",
            has_selection,
            move_by
        ),
        cmd!("shape.resize", "Size", ["Shape Format", "Size"], None, "{width?: pt, height?: pt, lockAspect?: bool, ids?}", has_selection, resize),
        // The name agents reach for next to shape.insert and shape.resize (agents asked for it in
        // generation runs); edit.delete with the shapes named, never the selection.
        cmd!(
            "shape.delete",
            "Delete Shapes",
            [],
            None,
            "{ids?: [shape id], id? (one shape instead of ids), onSlide?: int (the slide the ids are on, from 1)}",
            has_slide,
            delete_shapes
        ),
        cmd!(
            "shape.setFrame",
            "Position and Size",
            [],
            None,
            "{frame: {x?: pt, y?: pt, width?: pt, height?: pt, rotation?: deg, flipH?: bool, flipV?: bool} (the members given), ids?}",
            has_selection,
            set_frame
        ),
        cmd!(
            "shape.rotate",
            "Rotation",
            ["Shape Format", "Arrange", "Rotate"],
            None,
            "{rotation?: deg (absolute, clockwise), by?: deg (relative), ids?}",
            has_selection,
            rotate
        ),
        cmd!("shape.flip", "Flip", ["Shape Format", "Arrange", "Rotate"], None, "{axis: horizontal|vertical, ids?}", has_selection, flip),
        cmd!("shape.adjust", "Adjust Shape", [], None, "{index, value (file units), ids?}", has_selection, adjust),
        cmd!("shape.change", "Change Shape", ["Shape Format", "Insert Shapes", "Edit Shape"], None, "{preset, ids?}", has_selection, change),
        cmd!(
            "shape.fill",
            "Shape Fill",
            ["Shape Format", "Shape Styles"],
            None,
            "{color? | none?: true | gradient?: {stops: [{position: 0..1, color}], angle?: deg, path?: circle|rectangle|shape, focus?, rotateWithShape?} | picture?: base64 | pattern?: {preset, fg, bg} | group?: true (the group's fill) | background?: true (the slide's background) | opacity?: 0..1 (1 = opaque) | reset?: true, ids?} (the fill slide.inspect reads is written back as it reads)",
            has_selection,
            fill
        ),
        cmd!(
            "shape.line",
            "Shape Outline",
            ["Shape Format", "Shape Styles"],
            None,
            "{color?, none?, width?: pt, dash?: solid|dot|dash|longDash|dashDot|longDashDot|longDashDotDot|shortDash|shortDot|shortDashDot|shortDashDotDot, head?: none|triangle|stealth|diamond|oval|arrow, tail?: none|triangle|stealth|diamond|oval|arrow, cap?: flat|round|square, join?: round|bevel|miter, reset?, ids?}",
            has_selection,
            line
        ),
        cmd!(
            "shape.effects",
            "Shape Effects",
            ["Shape Format", "Shape Styles"],
            None,
            "{shadow?: none|outer|bottom|center|inner|perspective|{color, blur, distance, angle, inner?}, glow?: none|{color, size}|size, softEdges?: pt, reflection?: none|tight|half|full, bevel?: none|circle|…, reset?, ids?}",
            has_selection,
            effects
        ),
        cmd!(
            "shape.quickStyle",
            "Quick Styles",
            ["Home", "Drawing"],
            None,
            "{index: 0..41 (theme style row×accent), ids?}",
            has_selection,
            quick_style
        ),
        cmd!("shape.rename", "Rename", ["Selection Pane"], None, "{name, id?}", has_selection, rename),
        cmd!(
            "shape.altText",
            "Alt Text",
            ["Shape Format", "Accessibility"],
            None,
            "{altText?: string, decorative?: bool, ids?}",
            has_selection,
            alt_text
        ),
        cmd!("shape.hide", "Show/Hide", ["Selection Pane"], None, "{hidden?: bool (left out: toggles), ids?}", has_selection, visible),
        cmd!("shape.lock", "Lock", [], None, "{locked?: bool, ids?}", has_selection, lock),
        cmd!(
            "shape.setDefault",
            "Set as Default Shape",
            [],
            None,
            "{id? (the shape whose look new shapes take; else the selected shape)}",
            has_selection,
            set_default
        ),
        cmd!("image.crop", "Crop", ["Picture Format", "Size"], None, "{left?, top?, right?, bottom?: fraction 0..1, ids?}", has_selection, crop),
        cmd!(
            "image.adjust",
            "Corrections",
            ["Picture Format", "Adjust"],
            None,
            "{brightness?: -1..1, contrast?: -1..1, saturation?: 0.0..4.0, grayscale?: bool, opacity?: 0..1 (1 = opaque), reset?: bool, ids?}",
            has_selection,
            picture_adjust
        ),
        cmd!("image.reset", "Reset Picture", ["Picture Format", "Adjust"], None, "{ids?}", has_selection, picture_reset),
        cmd!(
            "image.change",
            "Change Picture",
            ["Picture Format", "Adjust"],
            None,
            "{path? | data: base64, name?, ids?}",
            has_selection,
            picture_change
        ),
        cmd!(
            "media.options",
            "Playback",
            ["Playback"],
            None,
            "{autoplay?, loop?, rewind?, acrossSlides?, hide?, fullScreen?, volume?: 0..1, trimStart?: ms, trimEnd?: ms, fadeIn?: ms, fadeOut?: ms, ids?}",
            has_selection,
            media_options
        ),
    ]
}

fn move_by(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(to) = p.get("toSlide").filter(|v| !v.is_null()) {
        return move_to_slide(s, p, to);
    }
    let (dx, dy) = (f64_param(p, "dx"), f64_param(p, "dy"));
    let (ax, ay) = (f64_param(p, "x"), f64_param(p, "y"));
    edit_shapes(s, p, "shape.move", |sh| {
        if let Some(x) = sh.xfrm.as_mut() {
            x.x = ax.unwrap_or(x.x) + dx.unwrap_or(0.0);
            x.y = ay.unwrap_or(x.y) + dy.unwrap_or(0.0);
        }
        Ok(())
    })
}

fn move_to_slide(s: &mut Session, p: &Value, to: &Value) -> Result<Value> {
    use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideId};
    use std::collections::{HashMap, HashSet};
    use std::sync::Arc;
    let destination = to
        .as_str()
        .and_then(|id| id.strip_prefix("slide:"))
        .and_then(|id| id.parse::<u32>().ok())
        .or_else(|| to.as_u64().and_then(|id| u32::try_from(id).ok()))
        .map(SlideId)
        .and_then(|id| s.doc().ok()?.doc.slide_index(id))
        .ok_or_else(|| bad("shape.move", "toSlide must name an existing slide"))?;
    let ids = targets(s, p)?;
    s.edit(|doc, selection| {
        let source = selection.slide;
        if source == destination {
            return Ok(json!({"ids": ids}));
        }
        let mut moved = Vec::new();
        fn take(shapes: &mut Vec<Shape>, ids: &[ShapeId], out: &mut Vec<Shape>, depth: usize) {
            if depth > 64 {
                return;
            }
            let mut retained = Vec::new();
            for mut shape in shapes.drain(..) {
                if ids.contains(&shape.id) {
                    out.push(shape);
                } else {
                    if let Some(children) = shape.children_mut() {
                        take(children, ids, out, depth + 1);
                    }
                    retained.push(shape);
                }
            }
            *shapes = retained;
        }
        let from = Arc::make_mut(doc.slides.get_mut(source).ok_or_else(|| bad("shape.move", "no source slide"))?);
        take(&mut from.shapes, &ids, &mut moved, 0);
        let mut moved_ids = HashSet::new();
        kition_slide_model::walk(&moved, &mut |shape, _| {
            moved_ids.insert(shape.id);
        });
        let mut animations = Vec::new();
        from.animations.retain(|animation| {
            if moved_ids.contains(&animation.shape) {
                animations.push(animation.clone());
                false
            } else {
                true
            }
        });
        let mut comments = Vec::new();
        from.comments.retain(|comment| {
            if comment.shape.is_some_and(|id| moved_ids.contains(&id)) {
                comments.push(comment.clone());
                false
            } else {
                true
            }
        });
        let mut used = HashSet::new();
        if let Some(slide) = doc.slides.get(destination) {
            kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
                used.insert(shape.id);
            });
        }
        let mut remap = HashMap::new();
        for id in moved_ids {
            let number = if used.contains(&id) { ShapeId(doc.alloc_id()) } else { id };
            used.insert(number);
            remap.insert(id, number);
        }
        fn readdress(shapes: &mut [Shape], map: &HashMap<ShapeId, ShapeId>) {
            for shape in shapes {
                shape.id = map.get(&shape.id).copied().unwrap_or(shape.id);
                if let ShapeKind::Connector { start, end } = &mut shape.kind {
                    for c in [start, end].into_iter().flatten() {
                        c.shape = map.get(&c.shape).copied().unwrap_or(c.shape);
                    }
                }
                if let Some(children) = shape.children_mut() {
                    readdress(children, map);
                }
            }
        }
        readdress(&mut moved, &remap);
        for animation in &mut animations {
            animation.shape = remap.get(&animation.shape).copied().unwrap_or(animation.shape);
            animation.trigger = animation.trigger.map(|id| remap.get(&id).copied().unwrap_or(id));
        }
        for comment in &mut comments {
            comment.shape = comment.shape.map(|id| remap.get(&id).copied().unwrap_or(id));
        }
        let to = Arc::make_mut(doc.slides.get_mut(destination).ok_or_else(|| bad("shape.move", "no destination slide"))?);
        let moved: Vec<_> = moved
            .into_iter()
            .map(|mut shape| {
                if let Some(frame) = shape.xfrm.as_mut() {
                    frame.x = f64_param(p, "x").unwrap_or(frame.x) + f64_param(p, "dx").unwrap_or(0.0);
                    frame.y = f64_param(p, "y").unwrap_or(frame.y) + f64_param(p, "dy").unwrap_or(0.0);
                }
                shape
            })
            .collect();
        let result = moved.iter().map(|shape| shape.id).collect::<Vec<_>>();
        to.shapes.extend(moved);
        to.animations.extend(animations);
        to.comments.extend(comments);
        selection.slide = destination;
        selection.shapes = result.clone();
        Ok(json!({"ids": result}))
    })
}

fn resize(s: &mut Session, p: &Value) -> Result<Value> {
    let (w, h) = (f64_param(p, "width").map(|v| v.max(0.0)), f64_param(p, "height").map(|v| v.max(0.0)));
    let lock = bool_or(p, "lockAspect", false);
    edit_shapes(s, p, "shape.resize", |sh| {
        if let Some(x) = sh.xfrm.as_mut() {
            let ar = if x.height > 0.0 { x.width / x.height } else { 1.0 };
            let (cx, cy) = (x.x + x.width / 2.0, x.y + x.height / 2.0);
            match (w, h, lock) {
                (Some(w), _, true) => {
                    x.width = w;
                    x.height = if ar > 0.0 { w / ar } else { x.height };
                }
                (None, Some(h), true) => {
                    x.height = h;
                    x.width = h * ar;
                }
                _ => {
                    x.width = w.unwrap_or(x.width);
                    x.height = h.unwrap_or(x.height);
                }
            }
            // Rotated shapes resize about their centre; others keep the top-left.
            if x.rotation != 0.0 {
                x.x = cx - x.width / 2.0;
                x.y = cy - x.height / 2.0;
            }
        }
        Ok(())
    })
}

fn set_frame(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "shape.setFrame";
    let frame = p
        .get("frame")
        .and_then(Value::as_object)
        .ok_or_else(|| bad(CMD, "give `frame`: {x?, y?, width?, height?, rotation?, flipH?, flipV?} in points"))?;
    if let Some(k) = frame.keys().find(|k| !matches!(k.as_str(), "x" | "y" | "width" | "height" | "rotation" | "flipH" | "flipV")) {
        return Err(bad(CMD, format!("`frame.{k}` is not a member of a frame (x, y, width, height, rotation, flipH, flipV)")));
    }
    for (k, v) in frame {
        let flag = matches!(k.as_str(), "flipH" | "flipV");
        let fits = if flag { v.is_boolean() } else { v.as_f64().is_some_and(f64::is_finite) };
        if !fits {
            let want = if flag { "true or false" } else { "a number of points" };
            return Err(bad(
                CMD,
                format!("`frame.{k}` is {v}: give {want}, for example {{\"frame\": {{\"x\": 72, \"y\": 72, \"width\": 240, \"height\": 120}}}}"),
            ));
        }
    }
    let num = |k: &str| frame.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let flag = |k: &str| frame.get(k).and_then(Value::as_bool);
    edit_shapes(s, p, CMD, |sh| {
        if let Some(x) = sh.xfrm.as_mut() {
            x.x = num("x").unwrap_or(x.x);
            x.y = num("y").unwrap_or(x.y);
            x.width = num("width").unwrap_or(x.width).max(0.0);
            x.height = num("height").unwrap_or(x.height).max(0.0);
            x.rotation = num("rotation").map_or(x.rotation, |r| r.rem_euclid(360.0));
            x.flip_h = flag("flipH").unwrap_or(x.flip_h);
            x.flip_v = flag("flipV").unwrap_or(x.flip_v);
        }
        Ok(())
    })
}

fn rotate(s: &mut Session, p: &Value) -> Result<Value> {
    let (abs, by) = (f64_param(p, "rotation"), f64_param(p, "by"));
    edit_shapes(s, p, "shape.rotate", |sh| {
        if let Some(x) = sh.xfrm.as_mut() {
            let r = abs.unwrap_or(x.rotation) + by.unwrap_or(0.0);
            x.rotation = ((r % 360.0) + 360.0) % 360.0;
        }
        Ok(())
    })
}

fn flip(s: &mut Session, p: &Value) -> Result<Value> {
    let v = word_param(p, "axis", "shape.flip", &["horizontal", "vertical"])?.unwrap_or("horizontal") == "vertical";
    edit_shapes(s, p, "shape.flip", |sh| {
        if let Some(x) = sh.xfrm.as_mut() {
            if v {
                x.flip_v = !x.flip_v;
            } else {
                x.flip_h = !x.flip_h;
            }
        }
        Ok(())
    })
}

fn adjust(s: &mut Session, p: &Value) -> Result<Value> {
    let i = index_param(p, "index", "shape.adjust")?.unwrap_or(0).min(16);
    let v = f64_param(p, "value").ok_or_else(|| bad("shape.adjust", "missing `value`"))?;
    edit_shapes(s, p, "shape.adjust", |sh| {
        kition_slide_model::set_adjust(&mut sh.geom, i, v);
        Ok(())
    })
}

fn change(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "preset").ok_or_else(|| bad("shape.change", "missing `preset`"))?;
    let info = kition_slide_geom::preset::info(name).ok_or_else(|| {
        bad(
            "shape.change",
            format!("unknown preset `{name}`: give a name shape.presets lists, such as rect, roundRect, ellipse, triangle, rightArrow, star5"),
        )
    })?;
    edit_shapes(s, p, "shape.change", |sh| {
        sh.geom = Geom::preset(info.name);
        Ok(())
    })
}

/// The members a gradient is written with, as it is stored and as `drawing.format`'s `fill` takes it.
const GRADIENT_KEYS: [&str; 7] = ["stops", "angle", "path", "focus", "scaled", "tileRect", "rotateWithShape"];

/// A gradient as it is stored and read (`slide.inspect`'s `fill.gradient`, `drawing.describe`):
/// `{stops: [{position: 0–1, color}, …], angle?: deg (linear; default 0, left to right), path?:
/// circle|rectangle|shape (a path gradient instead of a linear one), focus?: {left, top, right, bottom}
/// fractions (where a path gradient's first stop sits; default the centre), scaled?, tileRect?,
/// rotateWithShape? (default true)}`.
pub(crate) fn gradient_param(v: &Value, cmd: &str) -> Result<Gradient> {
    let shape = "`gradient` is {stops: [{position: 0..1, color}, …], angle?: degrees, path?: circle|rectangle|shape, focus?: {left, top, right, bottom}, scaled?, tileRect?, rotateWithShape?}";
    let o = v.as_object().ok_or_else(|| bad(cmd, format!("{shape}; got {v}")))?;
    if let Some(key) = o.keys().find(|k| !GRADIENT_KEYS.contains(&k.as_str())) {
        let hint = if key == "kind" {
            " (a path gradient names its outline with `path`: circle, rectangle or shape; a linear one leaves it out)"
        } else {
            ""
        };
        return Err(bad(cmd, format!("a gradient has no `{key}`{hint}: its members are {}", GRADIENT_KEYS.join(", "))));
    }
    let list = o.get("stops").and_then(Value::as_array).ok_or_else(|| bad(cmd, format!("`gradient.stops` is missing: {shape}")))?;
    let mut stops = Vec::with_capacity(list.len());
    for (i, stop) in list.iter().enumerate() {
        let pos = stop.get("position").and_then(Value::as_f64).filter(|p| (0.0..=1.0).contains(p));
        let color = match stop.get("color") {
            None => None,
            Some(c) => Some(colour(cmd, &format!("gradient.stops[{i}].color"), c)?),
        };
        match (pos, color) {
            (Some(pos), Some(color)) => stops.push(GradientStop { pos, color }),
            _ => {
                return Err(bad(
                    cmd,
                    format!("`gradient.stops.{i}` is {stop}: a stop is {{position: 0..1, color: a colour object such as {{\"rgb\": \"#RRGGBB\"}}}}"),
                ));
            }
        }
    }
    if stops.len() < 2 {
        return Err(bad(
            cmd,
            "a gradient needs at least two `stops`: [{\"position\": 0, \"color\": {\"rgb\": \"#FFFFFF\"}}, {\"position\": 1, \"color\": {\"rgb\": \"#000000\"}}]",
        ));
    }
    stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let number = |key: &str| -> Result<Option<f64>> {
        match o.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(n) => n.as_f64().filter(|n| n.is_finite()).map(Some).ok_or_else(|| bad(cmd, format!("`gradient.{key}` is {n}: a number"))),
        }
    };
    let flag = |key: &str, default: bool| -> Result<bool> {
        match o.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(b) => b.as_bool().ok_or_else(|| bad(cmd, format!("`gradient.{key}` is {b}: true or false"))),
        }
    };
    let insets = |key: &str| -> Result<Option<[f64; 4]>> {
        match o.get(key) {
            None | Some(Value::Null) => Ok(None),
            // The four sides by name, each a fraction (left out: 0), as they are stored.
            Some(a) => a
                .as_object()
                .filter(|o| o.keys().all(|k| ["left", "top", "right", "bottom"].contains(&k.as_str())))
                .and_then(|o| {
                    let f = |side: &str| match o.get(side) {
                        None => Some(0.0),
                        Some(v) => v.as_f64().filter(|x| x.is_finite()),
                    };
                    Some([f("left")?, f("top")?, f("right")?, f("bottom")?])
                })
                .map(Some)
                .ok_or_else(|| bad(cmd, format!("`gradient.{key}` is {a}: fractions by side, {{left, top, right, bottom}}"))),
        }
    };
    let path = match o.get("path") {
        None | Some(Value::Null) => None,
        Some(p) => Some(
            p.as_str()
                .and_then(GradientPath::parse)
                .ok_or_else(|| bad(cmd, format!("`gradient.path` is {p}: {GRADIENT_PATH_WORDS} (leave it out for a linear gradient)")))?,
        ),
    };
    let focus = insets("focus")?.unwrap_or(kition_slide_model::style::CENTRE);
    if focus.iter().any(|f| !(0.0..=1.0).contains(f)) {
        return Err(bad(cmd, format!("`gradient.focus` is {focus:?}: four fractions from 0 to 1")));
    }
    Ok(Gradient {
        stops,
        angle: number("angle")?.unwrap_or(0.0).rem_euclid(360.0),
        path,
        focus,
        scaled: flag("scaled", false)?,
        tile_rect: insets("tileRect")?,
        rotate_with_shape: flag("rotateWithShape", true)?,
    })
}

/// A fill as `shape.fill` and `slide.background` take it back: the stored fill (`{color}`,
/// `{none: true}`, `{gradient}`, `{pattern}`, `{group: true}`, `{background: true}`). A picture
/// fill is not written this way (`picture` takes the image's bytes), so it reads as nothing.
pub(crate) fn fill_read(fill: &Fill) -> Option<Value> {
    match fill {
        Fill::Picture(_) => None,
        other => serde_json::to_value(other).ok(),
    }
}

fn fill(s: &mut Session, p: &Value) -> Result<Value> {
    let new_fill: Option<Option<Fill>> = if bool_or(p, "reset", false) {
        Some(None)
    } else if bool_or(p, "none", false) {
        Some(Some(Fill::None))
    } else if bool_or(p, "group", false) {
        Some(Some(Fill::Group))
    } else if bool_or(p, "background", false) {
        Some(Some(Fill::Background))
    } else if let Some(c) = p.get("color") {
        Some(Some(Fill::solid(colour("shape.fill", "color", c)?)))
    } else if let Some(g) = p.get("gradient") {
        Some(Some(Fill::Gradient(gradient_param(g, "shape.fill")?)))
    } else if let Some(pt) = p.get("pattern") {
        Some(Some(Fill::Pattern(pattern_param(pt, "shape.fill")?)))
    } else if p.get("picture").is_some() {
        let picture = with_param(p, "data", p.get("picture").cloned().unwrap_or_default());
        // The targets are checked before the picture is stored: a missing target adds no media.
        if super::targets_for(s, p, "shape.fill")?.is_empty() {
            return Err(bad("shape.fill", "no shapes selected"));
        }
        let (name, bytes) = super::insert::media_bytes(s, &picture, "shape.fill")?;
        let ct = super::insert::content_type(&name, &bytes);
        let media = s.edit(|doc, _| Ok(doc.add_media(&name, ct, bytes)))?;
        Some(Some(Fill::Picture(Box::new(kition_slide_model::style::picture_fill(media)))))
    } else {
        None
    };
    let opacity = f64_param(p, "opacity");
    if new_fill.is_none() && opacity.is_none() {
        return Err(bad("shape.fill", "give `color`, `none`, `gradient`, `pattern`, `picture`, `group`, `background`, `opacity` or `reset`"));
    }
    // Transparency on an inherited (style) fill needs the effective colour.
    let st = s.doc()?;
    let ctx_fill: Vec<(kition_slide_model::ShapeId, Option<Fill>)> = {
        let ctx = super::text::ctx_for(&st.doc, &st.selection);
        let mut shapes: Vec<&kition_slide_model::Shape> = targets(s, p)?.into_iter().filter_map(|id| st.shape(id)).collect();
        // A group's shapes are filled, so their own effective fills are wanted.
        let mut i = 0;
        while let Some(sh) = shapes.get(i).copied() {
            if let kition_slide_model::ShapeKind::Group { children, .. } = &sh.kind
                && shapes.len() < 10_000
            {
                shapes.extend(children.iter());
            }
            i += 1;
        }
        shapes
            .into_iter()
            .map(|sh| {
                (
                    sh.id,
                    // A chart's fill is its own only.
                    ctx.as_ref().filter(|_| !matches!(sh.kind, kition_slide_model::ShapeKind::Chart(_))).and_then(|c| {
                        let (f, ph) = kition_slide_model::resolve::fill(c, sh);
                        f.map(|f| match f {
                            Fill::Solid(color) => Fill::solid(Color::from(c.color(&color, ph))),
                            other => other,
                        })
                    }),
                )
            })
            .collect()
    };
    edit_shapes(s, p, "shape.fill", |sh| {
        members(sh, &|sh| {
            if let Some(f) = &new_fill {
                chart_fill(sh, f.as_ref(), "shape.fill")?;
                sh.set_fill(f.clone());
            }
            if let Some(o) = opacity {
                let base = sh.own_fill().cloned().or_else(|| ctx_fill.iter().find(|(i, _)| *i == sh.id).and_then(|(_, f)| f.clone()));
                if let Some(Fill::Solid(mut color)) = base {
                    color.alpha = None;
                    if o < 1.0 {
                        color = color.with_alpha(o.clamp(0.0, 1.0));
                    }
                    sh.set_fill(Some(Fill::Solid(color)));
                }
            }
            Ok(())
        })
    })
}

/// Why a chart does not take `fill`; its area is filled with a colour, a gradient, a pattern or a
/// picture of its own.
fn chart_fill(sh: &kition_slide_model::Shape, fill: Option<&Fill>, cmd: &str) -> Result<()> {
    if matches!(sh.kind, kition_slide_model::ShapeKind::Chart(_)) && fill.is_some_and(|fill| !kition_slide_model::chart::area_takes(fill)) {
        return Err(bad(cmd, "a chart is filled with a color, a gradient, a pattern, a picture or none, not with a group's fill or the background"));
    }
    Ok(())
}

fn line_end(v: &str) -> Option<LineEnd> {
    kition_slide_model::style::line_end_kind(v)
        .filter(|k| *k != kition_slide_model::style::LineEndKind::None)
        .map(|kind| LineEnd { kind, ..Default::default() })
}

fn line(s: &mut Session, p: &Value) -> Result<Value> {
    let reset = bool_or(p, "reset", false);
    let none = bool_or(p, "none", false);
    let color = colour_arg(p, "color", "shape.line")?;
    let width = f64_param(p, "width").map(|w| w.clamp(0.0, 1584.0));
    use kition_slide_model::style::{LineCap, LineJoin};
    const C: &str = "shape.line";
    let dash = str_param(p, "dash")
        .map(|d| {
            kition_slide_model::style::dash(d).ok_or_else(|| {
                let names: Vec<&str> = kition_slide_model::style::DashPreset::ALL.iter().map(|d| d.name()).collect();
                bad(C, format!("`dash` is `{d}`: give one of {}", names.join(", ")))
            })
        })
        .transpose()?;
    const ENDS: &str = "none, triangle, stealth, diamond, oval, arrow";
    let end = |key: &str| -> Result<Option<Option<LineEnd>>> {
        str_param(p, key)
            .map(|v| match kition_slide_model::style::line_end_kind(v) {
                Some(_) => Ok(line_end(v)),
                None => Err(bad(C, format!("`{key}` is `{v}`: give one of {ENDS}"))),
            })
            .transpose()
    };
    let (head, tail) = (end("head")?, end("tail")?);
    let cap = str_param(p, "cap")
        .map(|c| match c {
            "flat" => Ok(LineCap::Flat),
            "round" => Ok(LineCap::Round),
            "square" => Ok(LineCap::Square),
            other => Err(bad(C, format!("`cap` is `{other}`: give one of flat, round, square"))),
        })
        .transpose()?;
    let join = str_param(p, "join")
        .map(|c| match c {
            "round" => Ok(LineJoin::Round),
            "bevel" => Ok(LineJoin::Bevel),
            "miter" => Ok(LineJoin::Miter),
            other => Err(bad(C, format!("`join` is `{other}`: give one of round, bevel, miter"))),
        })
        .transpose()?;
    edit_shapes(s, p, "shape.line", |sh| {
        members(sh, &|sh| {
            if reset {
                sh.set_line(None);
                return Ok(());
            }
            let mut l = sh.own_line().cloned().unwrap_or_default();
            if none {
                l.fill = Some(Fill::None);
            }
            if let Some(c) = &color {
                l.fill = Some(Fill::solid(c.clone()));
            }
            if width.is_some() {
                l.width = width;
                if l.fill.is_none() || matches!(l.fill, Some(Fill::None)) && !none {
                    l.fill = Some(Fill::solid(Color::theme(SchemeSlot::Text1)));
                }
            }
            if dash.is_some() {
                l.dash.clone_from(&dash);
            }
            if let Some(h) = head {
                l.head = h;
            }
            if let Some(t) = tail {
                l.tail = t;
            }
            if cap.is_some() {
                l.cap = cap;
            }
            if join.is_some() {
                l.join = join;
            }
            sh.set_line(Some(l));
            Ok(())
        })
    })
}

/// The number member `key` of the effect parameter `effect` (a shadow's `blur`, a glow's `size`):
/// `None` when it is left out; anything but a number is refused, naming it.
fn effect_number(effect: &str, o: &serde_json::Map<String, Value>, key: &str) -> Result<Option<f64>> {
    match o.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => v.as_f64().map(Some).ok_or_else(|| bad("shape.effects", format!("`{effect}.{key}` is {v}: give a number"))),
    }
}

/// A shadow parameter: a preset name, or `{color, blur, distance, angle, inner?}` as a stored
/// shadow writes them; with whether it is an inner shadow. `None` is no shadow (`"none"`); a word
/// or a form it does not know is refused, never read as another shadow or as none.
fn shadow_of(v: &Value) -> Result<Option<(Shadow, bool)>> {
    let black = |a: f64| Color::from(Rgba::BLACK).with_alpha(a);
    let base = Shadow {
        blur: 4.0,
        distance: 3.0,
        angle: 45.0,
        align: Some(kition_slide_model::style::RectAlign::TopLeft),
        rotate_with_shape: false,
        ..Shadow::new(black(0.4))
    };
    let unknown = || {
        bad(
            "shape.effects",
            format!(
                "`shadow` is {v}: give one of none, outer, bottom, center, inner, perspective, or {{\"color\", \"blur\", \"distance\", \"angle\", \"inner\"}}"
            ),
        )
    };
    match v {
        Value::String(s) => Ok(match s.as_str() {
            "none" => None,
            "outer" => Some((base, false)),
            "inner" => Some((base, true)),
            "perspective" => Some((
                Shadow {
                    sy: 0.23,
                    kx: -20.0,
                    angle: 90.0,
                    distance: 0.0,
                    blur: 6.0,
                    align: Some(kition_slide_model::style::RectAlign::BottomLeft),
                    ..base
                },
                false,
            )),
            "bottom" => Some((Shadow { angle: 90.0, ..base }, false)),
            "center" => Some((Shadow { distance: 0.0, blur: 8.0, ..base }, false)),
            _ => return Err(unknown()),
        }),
        Value::Object(o) => {
            let inner = match o.get("inner").filter(|v| !v.is_null()) {
                None => false,
                Some(v) => v.as_bool().ok_or_else(|| bad("shape.effects", format!("`shadow.inner` is {v}: true or false")))?,
            };
            let shadow = Shadow {
                color: o.get("color").map(|c| colour("shape.effects", "shadow.color", c)).transpose()?.unwrap_or(black(0.4)),
                blur: effect_number("shadow", o, "blur")?.unwrap_or(4.0).clamp(0.0, 200.0),
                distance: effect_number("shadow", o, "distance")?.unwrap_or(3.0).clamp(0.0, 200.0),
                angle: effect_number("shadow", o, "angle")?.unwrap_or(45.0),
                ..base
            };
            Ok(Some((shadow, inner)))
        }
        _ => Err(unknown()),
    }
}

/// A glow parameter: its size in points or `{color, size}`; `None` is no glow (`"none"` or null).
/// Any other form is refused, never read as none.
fn glow_of(v: &Value) -> Result<Option<Glow>> {
    let glow = |color: Option<Color>, size: Option<f64>| Glow {
        color: color.unwrap_or(Color::theme(SchemeSlot::Accent1).with_alpha(0.4)),
        size: size.unwrap_or(8.0).clamp(0.0, 150.0),
    };
    match v {
        Value::Null => Ok(None),
        Value::String(s) if s == "none" => Ok(None),
        Value::Number(n) => Ok(Some(glow(None, n.as_f64()))),
        Value::Object(o) => {
            let color = o.get("color").map(|c| colour("shape.effects", "glow.color", c)).transpose()?;
            Ok(Some(glow(color, effect_number("glow", o, "size")?)))
        }
        _ => Err(bad("shape.effects", format!("`glow` is {v}: give its size in points, {{\"color\", \"size\"}}, or \"none\""))),
    }
}

fn effects(s: &mut Session, p: &Value) -> Result<Value> {
    let reset = bool_or(p, "reset", false);
    let shadow = p.get("shadow").filter(|v| !v.is_null()).map(shadow_of).transpose()?;
    let glow = p.get("glow").map(glow_of).transpose()?;
    // Zero removes the soft edges.
    let soft = match p.get("softEdges").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => {
            let size = v.as_f64().ok_or_else(|| bad("shape.effects", format!("`softEdges` is {v}: give a radius in points, 0 for none")))?;
            Some(Some(size).filter(|x| *x > 0.0).map(|x| x.min(100.0)))
        }
    };
    let refl = word_param(p, "reflection", "shape.effects", &["none", "tight", "half", "full"])?.map(|r| match r {
        "none" => None,
        "half" => Some(Reflection { blur: 0.5, start_alpha: 0.5, end_alpha: 0.0, end_pos: 0.55, distance: 4.0, sy: -1.0, ..Default::default() }),
        "full" => Some(Reflection { blur: 0.5, start_alpha: 0.5, end_alpha: 0.0, end_pos: 0.9, distance: 4.0, sy: -1.0, ..Default::default() }),
        _ => Some(Reflection { blur: 0.5, start_alpha: 0.5, end_alpha: 0.0, end_pos: 0.35, distance: 0.0, sy: -1.0, ..Default::default() }),
    });
    let bevel = text_param(p, "bevel", "shape.effects", "a string, a bevel's name or \"none\"")?
        .map(|b| if b == "none" { None } else { Some(b.to_string()) });
    edit_shapes(s, p, "shape.effects", |sh| {
        members(sh, &|sh| {
            if reset {
                sh.set_effects(None);
                return Ok(());
            }
            if matches!(sh.kind, kition_slide_model::ShapeKind::Chart(_)) {
                let inner = matches!(shadow, Some(Some((_, true))));
                let others =
                    [matches!(glow, Some(Some(_))), matches!(soft, Some(Some(_))), matches!(refl, Some(Some(_))), matches!(bevel, Some(Some(_)))];
                if inner || others.contains(&true) {
                    return Err(bad("shape.effects", "a chart takes an outer shadow only: give `shadow`"));
                }
            }
            let mut e = sh.own_effects().cloned().unwrap_or_default();
            if let Some(sw) = &shadow {
                match sw {
                    Some((x, true)) => {
                        e.inner_shadow = Some(x.clone());
                        e.shadow = None;
                    }
                    Some((x, false)) => {
                        e.shadow = Some(x.clone());
                        e.inner_shadow = None;
                    }
                    None => {
                        e.shadow = None;
                        e.inner_shadow = None;
                    }
                }
            }
            if let Some(g) = &glow {
                e.glow.clone_from(g);
            }
            if let Some(sf) = soft {
                e.soft_edge = sf;
            }
            if let Some(r) = &refl {
                e.reflection.clone_from(r);
            }
            if let Some(b) = &bevel {
                e.bevel.clone_from(b);
            }
            sh.set_effects(Some(e));
            Ok(())
        })
    })
}

/// Theme quick styles: 7 rows (outline only, solid fill variants, intense…) × 6 accents.
pub fn quick_style_for(index: usize) -> (ShapeStyle, Option<Fill>, Option<Line>) {
    let slots = [
        SchemeSlot::Dark1,
        SchemeSlot::Accent1,
        SchemeSlot::Accent2,
        SchemeSlot::Accent3,
        SchemeSlot::Accent4,
        SchemeSlot::Accent5,
        SchemeSlot::Accent6,
    ];
    let slot = slots.get(index % 7).copied().unwrap_or(SchemeSlot::Accent1);
    let row = index / 7;
    let mut st = kition_slide_model::style::accent_style(slot);
    let c = Color::theme(slot);
    match row {
        0 => {
            // Colored outline, light fill.
            st.fill_ref = kition_slide_model::style::StyleRef { idx: 1, color: Color::theme(SchemeSlot::Light1) };
            st.line_ref = kition_slide_model::style::StyleRef { idx: 2, color: c };
            st.font_ref.color = Some(Color::theme(SchemeSlot::Dark1));
            (st, None, None)
        }
        1 => (st, None, None),
        2 => {
            st.fill_ref = kition_slide_model::style::StyleRef {
                idx: 1,
                color: c.clone().with(kition_slide_color::transform("lumMod", 0.2)).with(kition_slide_color::transform("lumOff", 0.8)),
            };
            st.line_ref = kition_slide_model::style::StyleRef { idx: 0, color: c.clone() };
            st.font_ref.color = Some(c.with(kition_slide_color::transform("lumMod", 0.5)));
            (st, None, Some(Line::none()))
        }
        3 => {
            st.fill_ref = kition_slide_model::style::StyleRef { idx: 2, color: c };
            (st, None, Some(Line::none()))
        }
        4 => {
            st.fill_ref = kition_slide_model::style::StyleRef { idx: 3, color: c.clone() };
            st.effect_ref = kition_slide_model::style::StyleRef { idx: 3, color: c };
            (st, None, Some(Line::none()))
        }
        _ => {
            st.fill_ref = kition_slide_model::style::StyleRef { idx: 1, color: c.clone().with(kition_slide_color::transform("lumMod", 0.75)) };
            st.line_ref = kition_slide_model::style::StyleRef { idx: 1, color: Color::theme(SchemeSlot::Light1) };
            (st, None, None)
        }
    }
}

fn quick_style(s: &mut Session, p: &Value) -> Result<Value> {
    let i = index_param(p, "index", "shape.quickStyle")?.unwrap_or(1).min(41);
    let (st, f, l) = quick_style_for(i);
    // A quick style is a shape's; a chart among the targets keeps its look.
    let is_chart = |sh: &kition_slide_model::Shape| matches!(sh.kind, kition_slide_model::ShapeKind::Chart(_));
    let targets = super::targets_for(s, p, "shape.quickStyle")?;
    let state = s.doc()?;
    if !targets.is_empty() && targets.iter().all(|id| state.shape(*id).is_some_and(is_chart)) {
        return Err(bad("shape.quickStyle", "a chart takes no quick style: give its `fill`, line or shadow, or its series' colors"));
    }
    edit_shapes(s, p, "shape.quickStyle", |sh| {
        members(sh, &|sh| {
            if is_chart(sh) {
                return Ok(());
            }
            sh.style = Some(st.clone());
            sh.fill.clone_from(&f);
            sh.line.clone_from(&l);
            sh.effects = None;
            if let Some(t) = sh.text.as_mut() {
                kition_slide_model::edit::format_all(t, &|r| r.fill = None);
            }
            Ok(())
        })
    })
}

fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").ok_or_else(|| bad("shape.rename", "missing `name`"))?.to_string();
    edit_shapes(s, p, "shape.rename", |sh| {
        sh.name = name.clone();
        Ok(())
    })
}

/// The alternative text and the decorative mark, each only when it is given: `altText` "" clears
/// the text, and `decorative` alone leaves it.
fn alt_text(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "shape.altText";
    let text = text_param(p, "altText", CMD, "a string, \"\" for none")?.map(str::to_string);
    let deco = match p.get("decorative").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(CMD, format!("`decorative` is {v}: true or false")))?),
    };
    if text.is_none() && deco.is_none() {
        return Err(bad(CMD, "missing `altText` or `decorative`"));
    }
    edit_shapes(s, p, CMD, |sh| {
        if let Some(text) = &text {
            sh.alt_text.clone_from(text);
        }
        if let Some(d) = deco {
            sh.decorative = d;
        }
        Ok(())
    })
}

fn visible(s: &mut Session, p: &Value) -> Result<Value> {
    let v = bool_param(p, "hidden");
    edit_shapes(s, p, "shape.hide", |sh| {
        sh.hidden = v.unwrap_or(!sh.hidden);
        Ok(())
    })
}

fn lock(s: &mut Session, p: &Value) -> Result<Value> {
    let v = bool_param(p, "locked");
    edit_shapes(s, p, "shape.lock", |sh| {
        sh.locked = v.unwrap_or(!sh.locked);
        Ok(())
    })
}

fn set_default(s: &mut Session, p: &Value) -> Result<Value> {
    let named = named_shape(s, p, "shape.setDefault")?;
    let st = s.doc()?;
    // The shape `id` names, else the first selected shape.
    let shape = match named {
        Some(id) => st.shape(id),
        None => st.selected_shapes().first().copied(),
    };
    let Some(sh) = shape.cloned() else { return ok() };
    // New shapes drawn in this session take this look (Set as Default Shape).
    s.default_look = Some(super::format::Painted {
        run: sh.text.as_ref().and_then(|t| t.paragraphs.first()).and_then(|p| p.runs.first()).map(|r| r.props.clone()),
        fill: sh.own_fill().cloned().filter(|_| !sh.is_kept()),
        line: sh.own_line().cloned(),
        effects: sh.own_effects().cloned(),
        style: sh.style.clone(),
        ..Default::default()
    });
    ok()
}

fn crop(s: &mut Session, p: &Value) -> Result<Value> {
    let c = [f64_param(p, "left"), f64_param(p, "top"), f64_param(p, "right"), f64_param(p, "bottom")];
    edit_shapes(s, p, "image.crop", |sh| {
        if let kition_slide_model::ShapeKind::Picture { fill } = &mut sh.kind {
            for (i, v) in c.iter().enumerate() {
                if let (Some(v), Some(slot)) = (v, fill.crop.get_mut(i)) {
                    *slot = v.clamp(-10.0, 0.95);
                }
            }
        }
        Ok(())
    })
}

fn picture_adjust(s: &mut Session, p: &Value) -> Result<Value> {
    edit_shapes(s, p, "image.adjust", |sh| {
        if let kition_slide_model::ShapeKind::Picture { fill } = &mut sh.kind {
            let a = &mut fill.adjust;
            if bool_or(p, "reset", false) {
                *a = Default::default();
            }
            if let Some(v) = f64_param(p, "brightness") {
                a.brightness = v.clamp(-1.0, 1.0);
            }
            if let Some(v) = f64_param(p, "contrast") {
                a.contrast = v.clamp(-1.0, 1.0);
            }
            if let Some(v) = f64_param(p, "saturation") {
                a.saturation = Some(v.clamp(0.0, 4.0));
            }
            if let Some(v) = bool_param(p, "grayscale") {
                a.grayscale = v;
            }
            if let Some(v) = f64_param(p, "opacity") {
                fill.adjust.opacity = v.clamp(0.0, 1.0);
            }
        }
        Ok(())
    })
}

fn picture_reset(s: &mut Session, p: &Value) -> Result<Value> {
    edit_shapes(s, p, "image.reset", |sh| {
        // A picture's own adjustments, crop, outline and effects; a selected shape that is not a
        // picture keeps its outline and effects.
        if let kition_slide_model::ShapeKind::Picture { fill } = &mut sh.kind {
            fill.adjust = Default::default();
            fill.crop = [0.0; 4];
            sh.effects = None;
            sh.line = None;
        }
        Ok(())
    })
}

fn picture_change(s: &mut Session, p: &Value) -> Result<Value> {
    // What it changes is checked before the picture is stored: a missing target adds no media.
    let targets = super::targets_for(s, p, "image.change")?;
    if targets.is_empty() {
        return Err(bad("image.change", "no shapes selected"));
    }
    if targets.iter().all(|id| s.doc().is_ok_and(|st| st.shape(*id).is_some_and(kition_slide_model::Shape::is_kept))) {
        return Err(bad("image.change", super::KEPT_LOOK));
    }
    let (name, bytes) = super::insert::media_bytes(s, p, "image.change")?;
    let ct = super::insert::content_type(&name, &bytes);
    let media = s.edit(|doc, _| Ok(doc.add_media(&name, ct, bytes)))?;
    edit_shapes(s, p, "image.change", |sh| {
        if let kition_slide_model::ShapeKind::Picture { fill } = &mut sh.kind {
            fill.media = media.key();
            fill.crop = [0.0; 4];
        }
        Ok(())
    })
}

fn media_options(s: &mut Session, p: &Value) -> Result<Value> {
    edit_shapes(s, p, "media.options", |sh| {
        if let kition_slide_model::ShapeKind::Media(m) = &mut sh.kind {
            if let Some(v) = bool_param(p, "autoplay") {
                m.autoplay = v;
            }
            if let Some(v) = bool_param(p, "loop") {
                m.loop_play = v;
            }
            if let Some(v) = bool_param(p, "rewind") {
                m.rewind = v;
            }
            if let Some(v) = bool_param(p, "acrossSlides") {
                m.play_across_slides = v;
            }
            if let Some(v) = bool_param(p, "hide") {
                m.hide_while_not_playing = v;
            }
            if let Some(v) = bool_param(p, "fullScreen") {
                m.full_screen = v;
            }
            if let Some(v) = f64_param(p, "volume") {
                m.volume = v.clamp(0.0, 1.0);
            }
            let ms = |k: &str| p.get(k).and_then(Value::as_u64).map(|v| v.min(u32::MAX as u64) as u32);
            if let Some(v) = ms("trimStart") {
                m.trim_start_ms = v;
            }
            if let Some(v) = ms("trimEnd") {
                m.trim_end_ms = v;
            }
            if let Some(v) = ms("fadeIn") {
                m.fade_in_ms = v;
            }
            if let Some(v) = ms("fadeOut") {
                m.fade_out_ms = v;
            }
        }
        Ok(())
    })?;
    Ok(json!({}))
}

fn shape_id(p: &Value, key: &str, cmd: &str) -> Result<Option<kition_slide_model::ShapeId>> {
    super::id_param(p, key, cmd)
}

fn sites(s: &mut Session, p: &Value) -> Result<Value> {
    let id = shape_id(p, "id", "shape.sites")?.ok_or_else(|| bad("shape.sites", "missing `id`"))?;
    let st = s.doc()?;
    let sh = st.shape(id).ok_or_else(|| bad("shape.sites", "no such shape"))?;
    Ok(json!(crate::connect::sites(&st.doc, &st.selection, sh).iter().map(|q| [q.x, q.y]).collect::<Vec<_>>()))
}

fn connect(s: &mut Session, p: &Value) -> Result<Value> {
    let (Some(from), Some(to)) = (shape_id(p, "from", "shape.connect")?, shape_id(p, "to", "shape.connect")?) else {
        return Err(bad("shape.connect", "missing `from` / `to`"));
    };
    let st = s.doc()?;
    let site_list = |id| st.shape(id).map(|sh| crate::connect::sites(&st.doc, &st.selection, sh)).unwrap_or_default();
    let (a, b) = (site_list(from), site_list(to));
    if a.is_empty() || b.is_empty() {
        return Err(bad("shape.connect", "both shapes need connection sites (lines and groups have none)"));
    }
    let (from_site, to_site) = (index_param(p, "fromSite", "shape.connect")?, index_param(p, "toSite", "shape.connect")?);
    let pick = |v: &[kition_slide_geom::Point], site: Option<usize>| site.filter(|i| *i < v.len());
    let (ia, ib) = match (pick(&a, from_site), pick(&b, to_site)) {
        (Some(i), Some(j)) => (i, j),
        (fi, fj) => {
            let mut best = (f64::MAX, 0, 0);
            for (i, pa) in a.iter().enumerate().filter(|(i, _)| fi.is_none_or(|f| f == *i)) {
                for (j, pb) in b.iter().enumerate().filter(|(j, _)| fj.is_none_or(|f| f == *j)) {
                    let d = (*pa - *pb).hypot();
                    if d < best.0 {
                        best = (d, i, j);
                    }
                }
            }
            (best.1, best.2)
        }
    };
    let (p0, p1) = (a[ia], b[ib]);
    let id = match shape_id(p, "id", "shape.connect")? {
        Some(id) => id,
        None => {
            let preset = str_param(p, "preset").unwrap_or("straightConnector1");
            let r = s.execute("shape.insert", &json!({"preset": preset, "frame": {"x": p0.x, "y": p0.y, "width": 1.0, "height": 1.0}}))?;
            kition_slide_model::ShapeId(r.get("id").and_then(Value::as_u64).ok_or_else(|| bad("shape.connect", "insert failed"))? as u32)
        }
    };
    s.edit(|doc, sel| {
        let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad("shape.connect", "no slide"))?;
        let sh = kition_slide_model::find_shape_mut(list, id).ok_or_else(|| bad("shape.connect", "no such line"))?;
        if !sh.is_line() {
            return Err(bad("shape.connect", "`id` is not a line or connector"));
        }
        // The glue is set here; `Session::edit` reroutes the connector from its sites, so an
        // elbow from a top or bottom site leaves vertically.
        sh.xfrm = Some(crate::tools::line_xfrm(p0, p1, 0.0));
        let (start, end) = (kition_slide_model::Connection::new(from, ia as u32), kition_slide_model::Connection::new(to, ib as u32));
        if !crate::connect::join(sh, Some(start), Some(end)) {
            return Err(bad("shape.connect", crate::connect::LINE_HAS_TEXT));
        }
        Ok(())
    })?;
    Ok(json!({"id": id.0, "fromSite": ia, "toSite": ib}))
}

/// Path data through `pts` (shape-local): straight segments, or a Catmull-Rom curve as cubics,
/// with numbers to `decimals` places.
pub fn freeform_path(pts: &[kition_slide_geom::Point], closed: bool, smooth: bool, decimals: usize) -> String {
    let f = |v: f64| {
        let s = format!("{v:.decimals$}");
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
        if s == "-0" { "0".to_string() } else { s.to_string() }
    };
    let mut d = format!("M {} {}", f(pts[0].x), f(pts[0].y));
    let n = pts.len();
    if smooth && n > 2 {
        let at = |i: isize| -> kition_slide_geom::Point {
            if closed { pts[i.rem_euclid(n as isize) as usize] } else { pts[i.clamp(0, n as isize - 1) as usize] }
        };
        let segs = if closed { n } else { n - 1 };
        for i in 0..segs as isize {
            let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            let c1 = p1 + (p2 - p0) / 6.0;
            let c2 = p2 - (p3 - p1) / 6.0;
            d += &format!(" C {} {} {} {} {} {}", f(c1.x), f(c1.y), f(c2.x), f(c2.y), f(p2.x), f(p2.y));
        }
    } else {
        for q in &pts[1..] {
            d += &format!(" L {} {}", f(q.x), f(q.y));
        }
    }
    if closed {
        d += " Z";
    }
    d
}

fn freeform(s: &mut Session, p: &Value) -> Result<Value> {
    let pts: Vec<kition_slide_geom::Point> = p
        .get("points")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| Some(kition_slide_geom::Point::new(v.get(0)?.as_f64()?, v.get(1)?.as_f64()?)))
                .filter(|q| q.x.is_finite() && q.y.is_finite())
                .take(20_000)
                .collect()
        })
        .unwrap_or_default();
    if pts.len() < 2 {
        return Err(bad("shape.freeform", "need at least two points"));
    }
    let closed = bool_or(p, "closed", false) && pts.len() > 2;
    let smooth = bool_or(p, "smooth", false);
    let mut bb = kition_slide_geom::Rect::from_points(pts[0], pts[0]);
    for q in &pts {
        bb = bb.union_pt(*q);
    }
    let (w, h) = (bb.width().max(1.0), bb.height().max(1.0));
    let local: Vec<kition_slide_geom::Point> = pts.iter().map(|q| kition_slide_geom::Point::new(q.x - bb.x0, q.y - bb.y0)).collect();
    let d = freeform_path(&local, closed, smooth, 2);
    // Closed shapes take the default shape style, open paths the line style.
    let r = s.execute(
        "shape.insert",
        &json!({"preset": if closed { "rect" } else { "line" }, "frame": {"x": bb.x0, "y": bb.y0, "width": w, "height": h}}),
    )?;
    let id = kition_slide_model::ShapeId(r.get("id").and_then(Value::as_u64).ok_or_else(|| bad("shape.freeform", "insert failed"))? as u32);
    s.edit(|doc, sel| {
        let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad("shape.freeform", "no slide"))?;
        let n = list.len();
        let sh = kition_slide_model::find_shape_mut(list, id).ok_or_else(|| bad("shape.freeform", "insert failed"))?;
        sh.geom = Geom::Custom {
            paths: vec![kition_slide_model::CustomPath::with_fill_mode(
                w,
                h,
                &d,
                if closed { kition_slide_geom::preset::FillMode::Norm } else { kition_slide_geom::preset::FillMode::None },
                true,
            )],
            source: None,
        };
        sh.xfrm = Some(kition_slide_geom::Xfrm::new(bb.x0, bb.y0, w, h));
        sh.kind = kition_slide_model::ShapeKind::Shape;
        // Named like every other new shape: its kind and its place among the slide's shapes
        // ("Freeform 3"), not its id.
        sh.name = format!("Freeform {n}");
        Ok(())
    })?;
    Ok(json!({"id": id.0}))
}

fn delete_shapes(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("ids").and_then(Value::as_array).is_none_or(|a| a.is_empty()) && p.get("id").is_none() {
        return Err(bad("shape.delete", "name the shapes to delete: `ids` (from inspect or the insert answer)"));
    }
    let ids: Vec<u32> = super::targets_for(s, p, "shape.delete")?.into_iter().map(|id| id.0).collect();
    s.execute("edit.delete", &serde_json::json!({ "ids": ids }))
}
