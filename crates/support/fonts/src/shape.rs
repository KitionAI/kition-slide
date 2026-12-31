//! OpenType shaping with HarfRust.
//!
//! [`shape_range`] shapes one item of a paragraph (one face, one direction, one script) with the
//! rest of the paragraph as pre/post context, so Arabic letters at an item boundary (a colour
//! change inside a word, a bold letter) still take their joining forms. Glyphs come back in
//! visual order, exactly as the shaper produced them: right-to-left items are not reversed.

use std::ops::Range;

use harfrust::{Direction, Feature, Language, Script, ShapeOptions, Tag, UnicodeBuffer};
use skrifa::MetadataProvider;
use skrifa::instance::Size;

use crate::FontFace;
use crate::script::ScriptTag;

/// One shaped glyph, in font units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    pub gid: u32,
    /// Byte offset (in the shaped string) of the cluster this glyph belongs to.
    pub cluster: usize,
    pub x_advance: i32,
    /// Vertical advance in font coordinates (negative for top-to-bottom text).
    pub y_advance: i32,
    pub x_offset: i32,
    pub y_offset: i32,
}

/// How to shape an item.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShapeParams<'a> {
    pub features: &'a [Feature],
    /// Right-to-left (odd bidi level). Mirrored characters (brackets) take their mirrored glyphs.
    pub rtl: bool,
    /// Shape upright glyphs top to bottom, using vertical origins and substitutions.
    pub vertical: bool,
    /// ISO 15924 script (`*b"Arab"`); `None` lets the shaper guess from the text.
    pub script: Option<ScriptTag>,
    /// BCP 47 language (`"ar"`, `"ar-MA"`); `None` = the script's default.
    pub language: Option<&'a str>,
}

/// Shape `para[range]` with `face`, the rest of `para` as context. Glyphs are in visual order
/// (left to right) and clusters are byte offsets into `para`. `map` substitutes characters (All
/// Caps) without moving clusters. An empty or out-of-bounds range shapes nothing.
pub fn shape_range(face: &FontFace, para: &str, range: Range<usize>, params: &ShapeParams, map: impl Fn(char) -> char) -> Vec<ShapedGlyph> {
    let (Some(pre), Some(text), Some(post)) = (para.get(..range.start), para.get(range.clone()), para.get(range.end..)) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(text.len());
    let map = |c: char| face.drawn_as(map(c));
    if let Some(at) = face.place_to_come() {
        // The font's file is still to come: ask for it, and hold a guessed room for what the page did not draw.
        if !text.is_empty() {
            crate::package::want_text(at, face.weight, text.chars().map(&map));
        }
        one_glyph_each(&mut out, face, text, range.start, params, |c| {
            let c = map(c);
            (if face.covers(c) { u32::from(c) } else { 0 }, face.advance(u32::from(c)) as f32)
        });
        return out;
    }
    let shaped = face.hb().zip(face.shaper.as_ref()).map(|(hb, data)| {
        let shaper = data.shaper(&hb).instance(face.instance.as_ref()).build();
        let mut buf = UnicodeBuffer::new();
        buf.set_pre_context(pre);
        buf.set_post_context(post);
        for (i, c) in text.char_indices() {
            buf.add(map(c), (range.start + i) as u32);
        }
        buf.guess_segment_properties();
        if let Some(s) = params.script.and_then(|t| Script::from_iso15924_tag(Tag::new(&t))) {
            buf.set_script(s);
        }
        if let Some(l) = params.language.or_else(|| params.script.and_then(crate::script::default_language)).and_then(|l| l.parse::<Language>().ok())
        {
            buf.set_language(l);
        }
        buf.set_direction(if params.vertical {
            Direction::TopToBottom
        } else if params.rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        let gb = shaper.shape(buf, ShapeOptions::new().features(params.features));
        for (info, pos) in gb.glyph_infos().iter().zip(gb.glyph_positions()) {
            out.push(ShapedGlyph {
                gid: info.glyph_id,
                cluster: info.cluster as usize,
                x_advance: pos.x_advance,
                y_advance: pos.y_advance,
                x_offset: pos.x_offset,
                y_offset: pos.y_offset,
            });
        }
    });
    if shaped.is_none()
        && let Some(f) = face.skrifa()
    {
        // No shaper for this face: one glyph per character from the cmap, in visual order.
        let cmap = f.charmap();
        let gm = f.glyph_metrics(Size::unscaled(), face.location());
        one_glyph_each(&mut out, face, text, range.start, params, |c| {
            let g = cmap.map(map(c)).unwrap_or_default();
            (g.to_u32(), gm.advance_width(g).unwrap_or(face.upem as f32 * 0.5))
        });
    }
    out
}

/// One glyph for each character of `text` (at byte `start` of its paragraph), without a shaper:
/// `glyph` answers its id and advance.
fn one_glyph_each(out: &mut Vec<ShapedGlyph>, face: &FontFace, text: &str, start: usize, params: &ShapeParams, glyph: impl Fn(char) -> (u32, f32)) {
    for (i, c) in text.char_indices() {
        let (gid, adv) = glyph(c);
        out.push(ShapedGlyph {
            gid,
            cluster: start + i,
            x_advance: if params.vertical { 0 } else { adv.round() as i32 },
            y_advance: if params.vertical { -(face.upem.round() as i32) } else { 0 },
            x_offset: if params.vertical { -(adv / 2.0).round() as i32 } else { 0 },
            y_offset: if params.vertical { -(face.ascent.round() as i32) } else { 0 },
        });
    }
    if params.rtl && !params.vertical {
        out.reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DEFAULT_FAMILY, FontDb};

    #[test]
    fn rtl_items_come_in_visual_order_and_mirror() {
        let face = FontDb::global().face(DEFAULT_FAMILY, "Regular");
        let text = "(ab)";
        let p = ShapeParams { rtl: true, ..Default::default() };
        let g = shape_range(&face, text, 0..text.len(), &p, |c| c);
        // Visual order: last cluster first.
        assert_eq!(g.iter().map(|g| g.cluster).collect::<Vec<_>>(), vec![3, 2, 1, 0]);
        // L4: in a right-to-left run "(" is drawn with the ")" glyph and vice versa.
        if face.covers('(') && face.covers(')') {
            assert_eq!(g[3].gid, face.glyph_for(')'));
            assert_eq!(g[0].gid, face.glyph_for('('));
        }
    }

    #[test]
    fn clusters_point_into_the_whole_paragraph() {
        let face = FontDb::global().face(DEFAULT_FAMILY, "Regular");
        let para = "Hello world";
        let g = shape_range(&face, para, 6..11, &ShapeParams::default(), |c| c);
        assert_eq!(g.first().map(|g| g.cluster), Some(6));
        assert!(shape_range(&face, para, 6..99, &ShapeParams::default(), |c| c).is_empty());
        // Not a char boundary.
        assert!(shape_range(&face, "سنة", 1..2, &ShapeParams::default(), |c| c).is_empty());
    }
    #[test]
    fn vertical_shaping_uses_real_horizontal_origins_and_vertical_advances() {
        let face = FontDb::global().face(DEFAULT_FAMILY, "Regular");
        let text = "W.";
        let vertical = shape_range(&face, text, 0..text.len(), &ShapeParams { vertical: true, ..Default::default() }, |c| c);
        let horizontal = shape_range(&face, text, 0..text.len(), &ShapeParams::default(), |c| c);
        assert_eq!(vertical.len(), 2);
        assert!(horizontal.iter().all(|g| g.y_advance == 0 && g.x_advance > 0));
        for glyph in &vertical {
            assert_eq!(glyph.x_advance, 0);
            assert!(glyph.y_advance < 0 && glyph.y_offset < 0);
            assert!((2.0 * glyph.x_offset as f64 + face.advance(glyph.gid)).abs() <= 2.0);
        }
        assert_ne!(vertical[0].x_offset, vertical[1].x_offset, "proportional glyphs have different vertical origins");
    }
}
