//! What moves on a slide, as the editor and the slide show read it: its transition, when each of its
//! animations plays, and the clips it plays.

use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::{MediaId, Shape, ShapeId, ShapeKind, Slide, SlideFile, find_shape, walk};
use kition_slide_render::{Moment, Playback, ShapeState};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The most characters of a shape's text the animation pane shows.
const TEXT_SHOWN: usize = 40;

/// Slide `index`'s motion for the Transitions and Animations tabs and the animation pane:
/// `{transition, animations, shapes}`. An animation is as the model stores it, with its `index` in
/// the slide's list, the `step` it plays in (0: before any click; `null`: its shape is gone), the
/// `begin` and `length` it has there (ms), whether it `loops`, and its shape's `name`, `text` and
/// `frame` ([x, y, width, height] on the slide); a sound is `{id, name}`. `shapes` are the slide's own,
/// `{id, name, text}`: what a click on starts an animation.
pub fn of(doc: &SlideFile, index: usize) -> Option<Value> {
    let slide = doc.slides.get(index)?;
    let times = Playback::new(doc, index).times();
    let sound = |id: Option<MediaId>| id.and_then(|id| doc.media(id)).map(|item| json!({ "id": item.id.0, "name": item.name }));
    let named = |id: ShapeId| find_shape(&slide.shapes, id).map(|shape| (shape.name.clone(), text(shape)));
    let animations = slide.animations.iter().enumerate().map(|(at, animation)| {
        let mut out = serde_json::to_value(animation).unwrap_or_default();
        let time = times.iter().find(|time| time.animation == at);
        let (name, text) = named(animation.shape).unwrap_or_default();
        out["index"] = json!(at);
        out["name"] = json!(name);
        out["text"] = json!(text);
        out["frame"] = json!(frame(doc, slide, animation.shape));
        out["step"] = json!(time.map(|time| time.step));
        out["begin"] = json!(time.map(|time| time.begin_ms));
        out["length"] = json!(time.map(|time| time.length_ms));
        out["loops"] = json!(time.is_some_and(|time| time.loops));
        out["sound"] = json!(sound(animation.sound));
        out
    });
    let transition = slide.transition.as_ref().map(|own| {
        let mut out = serde_json::to_value(own).unwrap_or_default();
        out["sound"] = json!(sound(own.sound));
        out
    });
    let shapes = slide.shapes.iter().filter(|shape| !shape.hidden).map(|shape| json!({ "id": shape.id.0, "name": shape.name, "text": text(shape) }));
    Some(json!({ "transition": transition, "animations": animations.collect::<Vec<_>>(), "shapes": shapes.collect::<Vec<_>>() }))
}

/// Whether anything moves on `slide`: it comes in with a transition, or is animated.
pub fn moves(slide: &Slide) -> bool {
    !slide.animations.is_empty() || slide.transition.as_ref().is_some_and(|own| own.kind != "none")
}

/// The clips on `slide` a show shows only while they play.
pub fn resting(slide: &Slide) -> Vec<ShapeId> {
    let mut out = Vec::new();
    walk(&slide.shapes, &mut |shape, _| {
        if matches!(&shape.kind, ShapeKind::Media(clip) if clip.hide_while_not_playing) {
            out.push(shape.id);
        }
    });
    out
}

/// The states the steps of `playback` have `slide`'s shapes in at `moment`, as a show draws them:
/// the clips that show only while they play are hidden, for the show itself puts those on the slide.
pub fn shown(slide: &Slide, playback: &Playback, moment: &Moment) -> HashMap<ShapeId, ShapeState> {
    let mut states = playback.states(moment);
    hide(&mut states, resting(slide));
    states
}

/// Hides `shapes` of a slide. Their states do: [`RenderOpts::skip`](kition_slide_render::RenderOpts)
/// would leave out the layout's and the master's shapes with the same ids too.
pub fn hide(states: &mut HashMap<ShapeId, ShapeState>, shapes: impl IntoIterator<Item = ShapeId>) {
    for id in shapes {
        states.entry(id).or_default().visible = false;
    }
}

/// The audio and video on slide `index` a show plays, with how (`media.options`' words, times in ms):
/// `{id, media, contentType, video, frame, autoplay, …}`.
pub fn clips(doc: &SlideFile, index: usize) -> Vec<Value> {
    let Some(slide) = doc.slides.get(index) else { return Vec::new() };
    let mut out = Vec::new();
    let mut hidden = None;
    walk(&slide.shapes, &mut |shape, depth| {
        if hidden.is_some_and(|above| depth > above) {
            return;
        }
        hidden = shape.hidden.then_some(depth);
        if let (false, ShapeKind::Media(clip)) = (shape.hidden, &shape.kind)
            && let Some(item) = doc.media(clip.media).filter(|item| !item.data.is_empty())
        {
            out.push(json!({
                "id": shape.id.0,
                "media": clip.media.0,
                "contentType": item.content_type,
                "video": clip.video,
                "frame": frame(doc, slide, shape.id),
                "autoplay": clip.autoplay,
                "loop": clip.loop_play,
                "rewind": clip.rewind,
                "acrossSlides": clip.play_across_slides,
                "hide": clip.hide_while_not_playing,
                "fullScreen": clip.full_screen,
                "volume": clip.volume,
                "trimStart": clip.trim_start_ms,
                "trimEnd": clip.trim_end_ms,
                "fadeIn": clip.fade_in_ms,
                "fadeOut": clip.fade_out_ms,
            }));
        }
    });
    out
}

/// The start of a shape's text, on one line.
fn text(shape: &Shape) -> String {
    let lines: Vec<String> = shape.text.iter().flat_map(|text| &text.paragraphs).map(|paragraph| paragraph.text().to_string()).collect();
    lines.join(" ").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TEXT_SHOWN).collect()
}

/// Shape `id`'s box on `slide`, a group's member's through its groups.
fn frame(doc: &SlideFile, slide: &Slide, id: ShapeId) -> Option<[f64; 4]> {
    fn find<'a>(list: &'a [Shape], id: ShapeId, groups: &mut Vec<&'a Shape>) -> Option<&'a Shape> {
        for shape in list {
            if shape.id == id {
                return Some(shape);
            }
            groups.push(shape);
            if let Some(found) = find(shape.children(), id, groups) {
                return Some(found);
            }
            groups.pop();
        }
        None
    }
    let mut groups = Vec::new();
    let mut on = resolve::xfrm(&Ctx::for_slide(doc, slide)?, find(&slide.shapes, id, &mut groups)?);
    for group in groups.iter().rev() {
        if let (ShapeKind::Group { child, .. }, Some(placed)) = (&group.kind, group.xfrm) {
            on = crate::cmd::arrange::child_to_parent(&placed, child, &on);
        }
    }
    Some([on.x, on.y, on.width, on.height])
}
