//! The media what is written of the presentation holds or shows: a file or a page is refused for want
//! of a picture only when it would itself lack it ([`crate::Session::media_here`]).

use std::collections::HashSet;

use kdm_model::{media_drawn, media_named};
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::text::Bullet;
use kition_slide_model::{Fill, MediaId, Shape, ShapeKind, SlideFile, style, walk};
use kition_slide_pptx::notes_page;

/// What is written of the presentation.
#[derive(Clone, Copy, Debug)]
pub enum Written<'a> {
    /// All of it, as a file that holds its media.
    File,
    /// Pictures of the slides at these places, alone or on notes pages and handouts.
    Pages(&'a [usize]),
    /// A film of the slides at these places, with its sound or without.
    Film(&'a [usize], bool),
}

/// The media `written` of `doc` holds or shows.
pub(crate) fn media(doc: &SlideFile, written: Written) -> HashSet<MediaId> {
    let mut out = HashSet::new();
    match written {
        Written::File => file(doc, &mut out),
        Written::Pages(slides) => slides.iter().for_each(|&index| page(doc, index, true, &mut out)),
        Written::Film(slides, sound) => {
            for &index in slides {
                page(doc, index, false, &mut out);
                clips(doc, index, sound, &mut out);
            }
        }
    }
    out
}

/// Everything a file written now names: not the media nothing names anymore, which stay with the
/// document for Undo, nor the parts of notes pages no slide has.
fn file(doc: &SlideFile, out: &mut HashSet<MediaId>) {
    for slide in &doc.slides {
        out.extend(media_named(&**slide));
        if let Some(page) = &slide.notes_page {
            out.extend(notes_page::parts(&doc.kept_parts, page).into_iter().map(|part| part.media));
        }
    }
    for master in doc.masters.iter().chain(&doc.notes_master).chain(&doc.handout_master) {
        out.extend(media_named(&**master));
    }
    out.extend(media_named(&doc.default_text_style));
    out.extend(media_named(&doc.embedded_font_rels));
    out.extend(doc.embedded_fonts.iter().map(|(_, media)| *media));
    out.extend(doc.kept_parts.iter().filter(|part| !notes_page::is_part(part)).map(|part| part.media));
}

/// What the picture of the slide at `index` shows, of its layout and master too.
fn page(doc: &SlideFile, index: usize, posters: bool, out: &mut HashSet<MediaId>) {
    let Some(slide) = doc.slides.get(index) else { return };
    let Some(ctx) = Ctx::for_slide(doc, slide) else { return };
    fill(&resolve::background(&ctx, Some(slide)).0, out);
    let (show_layout, show_master) = resolve::show_master_shapes(slide, ctx.layout);
    if show_master {
        let master = ctx.of_master();
        shapes(&master, ctx.master.shapes.iter().filter(|shape| shape.ph.is_none()), true, out);
    }
    if show_layout && let Some(layout) = ctx.layout {
        shapes(&ctx.of_layout(), layout.shapes.iter().filter(|shape| shape.ph.is_none()), true, out);
    }
    shapes(&ctx, slide.shapes.iter(), posters, out);
}

fn shapes<'a>(ctx: &Ctx, all: impl Iterator<Item = &'a Shape>, posters: bool, out: &mut HashSet<MediaId>) {
    for shape in all.filter(|shape| !shape.hidden) {
        out.extend(media_drawn(shape, posters));
        inherited(ctx, shape, 0, out);
    }
}

/// What `shape` shows of its placeholder, its style and its text's styles.
fn inherited(ctx: &Ctx, shape: &Shape, depth: usize, out: &mut HashSet<MediaId>) {
    if shape.hidden || depth > 32 {
        return;
    }
    // A picture, a clip and a kept object show their own picture, not a fill.
    let pictured = matches!(shape.kind, ShapeKind::Picture { .. } | ShapeKind::Media(_) | ShapeKind::Opaque { .. });
    let filled = resolve::fill(ctx, shape).0.filter(|_| !pictured);
    for shown in [filled, resolve::line(ctx, shape).0.fill].into_iter().flatten() {
        fill(&shown, out);
    }
    for paragraph in shape.text.iter().flat_map(|text| &text.paragraphs) {
        if let Some(Bullet::Picture { media }) = resolve::para(ctx, shape, paragraph).bullet {
            out.insert(MediaId::parse(&media));
        }
    }
    for child in shape.children() {
        inherited(ctx, child, depth + 1, out);
    }
}

fn fill(fill: &Fill, out: &mut HashSet<MediaId>) {
    if let Fill::Picture(picture) = fill {
        out.insert(style::picture_media(picture));
    }
}

/// The clips and the sound the film plays of the slide at `index`.
fn clips(doc: &SlideFile, index: usize, sound: bool, out: &mut HashSet<MediaId>) {
    let Some(slide) = doc.slides.get(index) else { return };
    let mut hidden = None;
    walk(&slide.shapes, &mut |shape, depth| {
        if hidden.is_some_and(|above| depth > above) {
            return;
        }
        hidden = shape.hidden.then_some(depth);
        if let (false, ShapeKind::Media(clip)) = (shape.hidden, &shape.kind)
            && (clip.video || sound && clip.volume > 0.0)
        {
            out.insert(clip.media);
        }
    });
    if sound && let Some(media) = slide.transition.as_ref().and_then(|transition| transition.sound) {
        out.insert(media);
    }
    if sound && !doc.show.without_animation {
        out.extend(slide.animations.iter().filter_map(|animation| animation.sound));
    }
}
