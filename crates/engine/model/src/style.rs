//! Colours, fills, lines and effects. These are kition-office-core's stored types
//! (`kition_office_core::stored`), the one form doc, sheet and slide store them in; this module
//! re-exports them and adds what only Slide needs: the defaults it draws new shapes with and the
//! DrawingML names its .pptx reader and writer map their words to.

pub use kition_office_core::stored::{
    CENTRE, Compound, Crop, CustomPath, Dash, DashPreset, Effects, Fill, FontCollection, FontRef, GRADIENT_PATH_WORDS, Geom, Glow, Gradient,
    GradientPath, GradientStop, KeptRel, Line, LineCap, LineEnd, LineEndKind, LineEndSize, LineJoin, NO_CROP, PathShade, PatternFill, PenAlign,
    PictureAdjust, PictureFill, PictureMode, RectAlign, Reflection, Shadow, ShapeStyle, StyleRef, TileFlip,
};
pub use kition_slide_color::{Color, ColorBase, ColorMod, Rgb};
use kition_slide_color::{Rgba, SchemeSlot};

use crate::MediaId;

/// The colour `c` paints with against `scheme` (`ph` substitutes `phClr`).
pub fn resolve_color(c: &Color, scheme: &kition_slide_color::ColorScheme, ph: Option<Rgba>) -> Rgba {
    kition_slide_color::resolve(c, scheme, ph)
}

/// The transform `name` of `amount` (a fraction, degrees for `hueOff`).
pub fn tx(name: &str, amount: f64) -> ColorMod {
    kition_slide_color::transform(name, amount)
}

/// The media a picture fill shows, by its id in the slide file.
pub fn picture_media(fill: &PictureFill) -> MediaId {
    MediaId::parse(&fill.media)
}

/// A picture fill of `media`, stretched over its box, uncropped and uncorrected.
pub fn picture_fill(media: MediaId) -> PictureFill {
    PictureFill::new(&media.key())
}

/// The media a kept relationship targets, by its id in the slide file.
pub fn rel_media(rel: &KeptRel) -> MediaId {
    MediaId::parse(&rel.media)
}

/// A picture fill of `fill`, if it is one.
pub fn as_picture(fill: &Fill) -> Option<&PictureFill> {
    match fill {
        Fill::Picture(p) => Some(p),
        _ => None,
    }
}

/// The default style of a newly drawn shape: accent `slot` fill, its darker shade as the
/// outline, light text.
pub fn accent_style(slot: SchemeSlot) -> ShapeStyle {
    ShapeStyle {
        line_ref: StyleRef { idx: 2, color: Color::theme(slot).with(tx("shade", 0.5)) },
        fill_ref: StyleRef { idx: 1, color: Color::theme(slot) },
        effect_ref: StyleRef { idx: 0, color: Color::theme(slot) },
        font_ref: FontRef { idx: FontCollection::Minor, color: Some(Color::theme(SchemeSlot::Light1)) },
    }
}

/// The default style of a newly drawn line or connector.
pub fn line_style(slot: SchemeSlot) -> ShapeStyle {
    ShapeStyle {
        line_ref: StyleRef { idx: 1, color: Color::theme(slot) },
        fill_ref: StyleRef { idx: 0, color: Color::theme(slot) },
        effect_ref: StyleRef { idx: 0, color: Color::theme(slot) },
        font_ref: FontRef { idx: FontCollection::Minor, color: Some(Color::theme(SchemeSlot::Text1)) },
    }
}

/// The preset dashes in the order the outline menu lists them.
pub const DASH_PRESETS: [DashPreset; 11] = [
    DashPreset::Solid,
    DashPreset::ShortDot,
    DashPreset::ShortDash,
    DashPreset::Dash,
    DashPreset::DashDot,
    DashPreset::LongDash,
    DashPreset::LongDashDot,
    DashPreset::LongDashDotDot,
    DashPreset::Dot,
    DashPreset::ShortDashDot,
    DashPreset::ShortDashDotDot,
];

/// A preset dash by its name (`sysDot`).
pub fn dash(name: &str) -> Option<Dash> {
    DashPreset::parse(name).map(Dash::Preset)
}

/// The DrawingML name of a compound line (`a:ln/@cmpd`).
pub fn compound_xml(c: Compound) -> &'static str {
    match c {
        Compound::Single => "sng",
        Compound::Double => "dbl",
        Compound::ThickThin => "thickThin",
        Compound::ThinThick => "thinThick",
        Compound::Triple => "tri",
    }
}

/// A compound line from its DrawingML name.
pub fn compound_from_xml(s: &str) -> Compound {
    match s {
        "dbl" => Compound::Double,
        "thickThin" => Compound::ThickThin,
        "thinThick" => Compound::ThinThick,
        "tri" => Compound::Triple,
        _ => Compound::Single,
    }
}

/// The DrawingML name of a rectangle point (`algn`).
pub fn rect_align_xml(a: RectAlign) -> &'static str {
    match a {
        RectAlign::TopLeft => "tl",
        RectAlign::Top => "t",
        RectAlign::TopRight => "tr",
        RectAlign::Left => "l",
        RectAlign::Center => "ctr",
        RectAlign::Right => "r",
        RectAlign::BottomLeft => "bl",
        RectAlign::Bottom => "b",
        RectAlign::BottomRight => "br",
    }
}

/// A rectangle point from its DrawingML name.
pub fn rect_align(s: &str) -> Option<RectAlign> {
    Some(match s {
        "tl" => RectAlign::TopLeft,
        "t" => RectAlign::Top,
        "tr" => RectAlign::TopRight,
        "l" => RectAlign::Left,
        "ctr" => RectAlign::Center,
        "r" => RectAlign::Right,
        "bl" => RectAlign::BottomLeft,
        "b" => RectAlign::Bottom,
        "br" => RectAlign::BottomRight,
        _ => return None,
    })
}

/// The DrawingML name of an arrowhead (`a:headEnd/@type`).
pub fn line_end_kind_xml(k: LineEndKind) -> &'static str {
    match k {
        LineEndKind::None => "none",
        LineEndKind::Triangle => "triangle",
        LineEndKind::Stealth => "stealth",
        LineEndKind::Diamond => "diamond",
        LineEndKind::Oval => "oval",
        LineEndKind::Arrow => "arrow",
    }
}

/// An arrowhead from its DrawingML name.
pub fn line_end_kind(s: &str) -> Option<LineEndKind> {
    Some(match s {
        "none" => LineEndKind::None,
        "triangle" => LineEndKind::Triangle,
        "stealth" => LineEndKind::Stealth,
        "diamond" => LineEndKind::Diamond,
        "oval" => LineEndKind::Oval,
        "arrow" => LineEndKind::Arrow,
        _ => return None,
    })
}

/// The DrawingML name of an arrowhead's width or length (`sm`, `med`, `lg`).
pub fn line_end_size_xml(s: LineEndSize) -> &'static str {
    match s {
        LineEndSize::Small => "sm",
        LineEndSize::Medium => "med",
        LineEndSize::Large => "lg",
    }
}

/// An arrowhead's width or length from its DrawingML name (`med` for anything else).
pub fn line_end_size(s: &str) -> LineEndSize {
    match s {
        "sm" => LineEndSize::Small,
        "lg" => LineEndSize::Large,
        _ => LineEndSize::Medium,
    }
}

/// The DrawingML name of a pen alignment (`a:ln/@algn`).
pub fn pen_align_xml(a: PenAlign) -> &'static str {
    match a {
        PenAlign::Center => "ctr",
        PenAlign::Inside => "in",
    }
}

/// A pen alignment from its DrawingML name.
pub fn pen_align(s: &str) -> Option<PenAlign> {
    match s {
        "ctr" => Some(PenAlign::Center),
        "in" => Some(PenAlign::Inside),
        _ => None,
    }
}

/// The DrawingML name of a tile mirroring (`a:tile/@flip`).
pub fn tile_flip_xml(f: TileFlip) -> &'static str {
    match f {
        TileFlip::None => "none",
        TileFlip::Horizontal => "x",
        TileFlip::Vertical => "y",
        TileFlip::Both => "xy",
    }
}

/// A tile mirroring from its DrawingML name (`none` for anything else).
pub fn tile_flip(s: &str) -> TileFlip {
    match s {
        "x" => TileFlip::Horizontal,
        "y" => TileFlip::Vertical,
        "xy" => TileFlip::Both,
        _ => TileFlip::None,
    }
}

/// The DrawingML name of a theme font collection (`a:fontRef/@idx`).
pub fn font_collection_xml(f: FontCollection) -> &'static str {
    match f {
        FontCollection::Major => "major",
        FontCollection::Minor => "minor",
        FontCollection::None => "none",
    }
}

/// A theme font collection from its DrawingML name.
pub fn font_collection(s: &str) -> FontCollection {
    match s {
        "major" => FontCollection::Major,
        "none" => FontCollection::None,
        _ => FontCollection::Minor,
    }
}

/// The DrawingML name of a custom path's shading (`a:path/@fill`).
pub fn path_shade_xml(s: PathShade) -> &'static str {
    match s {
        PathShade::Lighten => "lighten",
        PathShade::LightenLess => "lightenLess",
        PathShade::Darken => "darken",
        PathShade::DarkenLess => "darkenLess",
    }
}

/// What kind of fill `fill` is, as a word (`none`, `solid`, `gradient`, `picture`, `pattern`,
/// `group`, `background`): a fill is written as one member named for its kind.
pub fn fill_kind(fill: &Fill) -> &'static str {
    match fill {
        Fill::None => "none",
        Fill::Solid(_) => "solid",
        Fill::Gradient(_) => "gradient",
        Fill::Picture(_) => "picture",
        Fill::Pattern(_) => "pattern",
        Fill::Group => "group",
        Fill::Background => "background",
    }
}

/// The colour of a solid fill, if it is one.
pub fn solid_color(fill: &Fill) -> Option<&Color> {
    match fill {
        Fill::Solid(c) => Some(c),
        _ => None,
    }
}

/// A gradient's direction as DrawingML writes it: `Some(angle, scaled)` for a linear one, `None`
/// for a path gradient.
pub fn linear(g: &Gradient) -> Option<(f64, bool)> {
    g.path.is_none().then_some((g.angle, g.scaled))
}
