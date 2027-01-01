//! The Kition Slide document model.
//!
//! A [`SlideFile`] has slide masters (each with a theme and layouts) and slides. Each slide
//! uses a layout; placeholders on a slide inherit position, formatting and text styles from the
//! matching placeholder on its layout and master ([`resolve`]). Slides and masters sit behind
//! `Arc`s so an undo snapshot of the whole slide file costs one clone of the slide list.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod anim;
pub mod chart;
pub mod defaults;
pub mod drawingml;
pub mod edit;
pub mod forms;
pub mod identity;
pub mod resolve;
pub mod style;
pub mod table;
pub mod text;
pub mod theme;

use std::sync::Arc;

pub use kition_office_core::stored::{DocProps, PropValue};
pub use kition_slide_color::{ColorMap, ColorMod, ColorScheme, Rgb, Rgba, SchemeSlot};
pub use kition_slide_geom::{Rect, Size, Xfrm};
use serde::{Deserialize, Serialize};

pub use anim::{AnimClass, AnimStart, Animation, Transition};
pub use chart::Chart;
pub use style::{Color, ColorBase, CustomPath, Effects, Fill, Geom, KeptRel, Line, ShapeStyle};
pub use table::{Cell, Table};
pub use text::{Paragraph, ParagraphExt, Run, RunExt, RunProps, RunPropsExt, TextBody, TextBodyExt};
pub use theme::Theme;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u32);
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}
id_type!(SlideId);
id_type!(ShapeId);
id_type!(LayoutId);
id_type!(MasterId);

/// A media item's id in the slide file. Written as a number; a picture fill and a kept
/// relationship name their media by kition-office-core's string form of it (`"7"`), so it is read
/// from either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct MediaId(pub u32);

impl std::fmt::Display for MediaId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl MediaId {
    /// The id a stored media key names (`"7"`); 0, which names no media, for anything else.
    pub fn parse(key: &str) -> MediaId {
        MediaId(key.trim().parse().unwrap_or(0))
    }
    /// The id as a stored media key (`"7"`).
    pub fn key(self) -> String {
        self.0.to_string()
    }
}

impl<'de> Deserialize<'de> for MediaId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Form {
            Number(u32),
            Key(String),
        }
        Ok(match Form::deserialize(d)? {
            Form::Number(n) => MediaId(n),
            Form::Key(key) => MediaId::parse(&key),
        })
    }
}

/// The lowest id a slide is written with (`p:sldId/@id` takes 256 to 2147483647).
pub const MIN_SLIDE_ID: u32 = 256;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("no slide {0}")]
    NoSlide(String),
    #[error("no shape {0}")]
    NoShape(ShapeId),
    #[error("no layout {0}")]
    NoLayout(LayoutId),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, ModelError>;

/// Placeholder types, stored as plain words (`centerTitle`, `object`, `slideNumber`); the
/// DrawingML names are [`PhType::xml`]'s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PhType {
    Title,
    #[serde(rename = "centerTitle")]
    CtrTitle,
    #[serde(rename = "subtitle")]
    SubTitle,
    #[default]
    Body,
    #[serde(rename = "object")]
    Obj,
    Chart,
    Table,
    ClipArt,
    Diagram,
    Media,
    Picture,
    Date,
    Footer,
    #[serde(rename = "slideNumber")]
    SlideNum,
    Header,
    SlideImage,
}

impl PhType {
    pub fn xml(self) -> &'static str {
        match self {
            PhType::Title => "title",
            PhType::CtrTitle => "ctrTitle",
            PhType::SubTitle => "subTitle",
            PhType::Body => "body",
            PhType::Obj => "obj",
            PhType::Chart => "chart",
            PhType::Table => "tbl",
            PhType::ClipArt => "clipArt",
            PhType::Diagram => "dgm",
            PhType::Media => "media",
            PhType::Picture => "pic",
            PhType::Date => "dt",
            PhType::Footer => "ftr",
            PhType::SlideNum => "sldNum",
            PhType::Header => "hdr",
            PhType::SlideImage => "sldImg",
        }
    }
    pub fn from_xml(s: &str) -> Self {
        match s {
            "title" => PhType::Title,
            "ctrTitle" => PhType::CtrTitle,
            "subTitle" => PhType::SubTitle,
            "obj" => PhType::Obj,
            "chart" => PhType::Chart,
            "tbl" => PhType::Table,
            "clipArt" => PhType::ClipArt,
            "dgm" => PhType::Diagram,
            "media" => PhType::Media,
            "pic" => PhType::Picture,
            "dt" => PhType::Date,
            "ftr" => PhType::Footer,
            "sldNum" => PhType::SlideNum,
            "hdr" => PhType::Header,
            "sldImg" => PhType::SlideImage,
            _ => PhType::Body,
        }
    }
    pub fn is_title(self) -> bool {
        matches!(self, PhType::Title | PhType::CtrTitle)
    }
    /// The prompt shown in an empty placeholder in Normal view.
    pub fn prompt(self) -> &'static str {
        match self {
            PhType::Title | PhType::CtrTitle => "Click to add title",
            PhType::SubTitle => "Click to add subtitle",
            PhType::Body | PhType::Obj => "Click to add text",
            PhType::Chart => "Click icon to add chart",
            PhType::Table => "Click icon to add table",
            PhType::Diagram => "Click icon to add smart graphic",
            PhType::Media => "Click icon to add media",
            PhType::Picture | PhType::ClipArt => "Click icon to add picture",
            PhType::Date => "Date",
            PhType::Footer => "Footer",
            PhType::SlideNum => "‹#›",
            PhType::Header => "Header",
            PhType::SlideImage => "",
        }
    }
    /// Footer-row placeholders are not shown on slides unless the slide file turns them on.
    pub fn is_footer_kind(self) -> bool {
        matches!(self, PhType::Date | PhType::Footer | PhType::SlideNum | PhType::Header)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Placeholder {
    pub kind: PhType,
    /// Its index, matched against the layout's and master's placeholders (`index`).
    #[serde(rename = "index")]
    pub idx: u32,
    /// `vert` orientation flag.
    pub vertical: bool,
    /// `quarter`, `half`, `full` size hint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    pub has_custom_prompt: bool,
}

/// The default geometry of a shape: a rectangle.
pub fn plain_rect(g: &Geom) -> bool {
    matches!(g, Geom::Preset { preset, adjust } if preset == "rect" && adjust.is_empty())
}

/// The adjust guide name of position `index` of preset `preset`: `adj` for a preset with one
/// adjust value, `adj1`, `adj2`… otherwise.
pub fn guide_name(preset: &str, index: usize) -> String {
    let count = kition_slide_geom::preset::info(preset).map_or(0, |i| i.defaults.len());
    if count == 1 && index == 0 { "adj".into() } else { format!("adj{}", index + 1) }
}

/// Sets the adjust value of position `index` of a preset geometry (`a:gd`, in the guide's own
/// units); a custom geometry has none.
pub fn set_adjust(g: &mut Geom, index: usize, value: f64) {
    if let Geom::Preset { preset, adjust } = g {
        let name = guide_name(preset, index);
        // One position has one name: `adj` and `adj1` both name the first.
        adjust.retain(|k, _| kition_office_core::model::guide_index(k) != Some(index));
        adjust.insert(name, value);
    }
}

/// A preset geometry with its adjust values given by position (`adj`, or `adj1`, `adj2`…).
pub fn preset_with(name: &str, values: &[f64]) -> Geom {
    let mut g = Geom::preset(name);
    for (i, v) in values.iter().enumerate() {
        set_adjust(&mut g, i, *v);
    }
    g
}

/// A package part Kition does not model (custom XML data and its properties, a revision log, a
/// macro project, an add-in's part, ...), kept as read and written back under its own name with its
/// own relationships, byte for byte.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KeptPart {
    /// The part's name in the package (`customXml/item1.xml`).
    pub name: String,
    pub content_type: String,
    /// Its bytes.
    pub media: MediaId,
    /// What names it: `package` (the package's own relationships), `presentation`, or empty when
    /// only a slide's kept notes page or another kept part's relationships name it.
    pub from: String,
    /// The type of the relationship `from`, or a slide's kept notes page, names it by.
    #[serde(rename = "relationshipType", skip_serializing_if = "String::is_empty")]
    pub rel_type: String,
    /// The part's own relationships part (`_rels/<name>.rels`), as read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rels: Option<String>,
}

/// A smart graphic's diagram as its file had it, kept on the group it is drawn as: written back in
/// place of the group while the group's shapes are as read (see [`shapes_fingerprint`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KeptDiagram {
    /// The `p:graphicFrame`, its `dgm:relIds` naming `parts` by their ids.
    pub frame: String,
    /// The data, layout, quick style and colours parts, by the ids `frame` uses.
    pub parts: Vec<KeptRel>,
    /// The drawing part (the diagram's shapes as last laid out), named from the data part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing: Option<KeptRel>,
    /// The relationship id the data part names the drawing by (`dsp:dataModelExt/@relId`).
    pub drawing_ref: String,
    /// [`shapes_fingerprint`] of the group's shapes as read.
    pub fingerprint: u64,
}

/// What another program wrote for a text box with an equation for readers without equations (the
/// `mc:Fallback` beside it, a picture of the equation), kept on the shape: written back as its
/// fallback while the shape is as read (see [`fallback_fingerprint`]); else the writer writes the
/// shape's text as its fallback.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KeptFallback {
    /// The fallback's content (a `p:sp`), naming `parts` by their ids; its own id left 0.
    pub xml: String,
    /// The parts it names (its picture).
    pub parts: Vec<KeptRel>,
    /// [`fallback_fingerprint`] of the shape as read.
    pub fingerprint: u64,
}

/// A fingerprint of `shape` without its kept fallback (see [`shapes_fingerprint`]): equal while
/// nothing in the shape has been edited.
pub fn fallback_fingerprint(shape: &Shape, media: &[MediaItem]) -> u64 {
    let mut probe = shape.clone();
    probe.fallback = None;
    shapes_fingerprint(std::slice::from_ref(&probe), media)
}

/// A fingerprint of shapes' content, ids left out (ids are renumbered when a file is read
/// again). Media references use the image content, so local media numbering does not affect it.
/// Equal while nothing in the shapes or their images has been edited.
pub fn shapes_fingerprint(shapes: &[Shape], media: &[MediaItem]) -> u64 {
    fn hash(bytes: impl IntoIterator<Item = u8>) -> u64 {
        bytes.into_iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    }
    fn strip(v: &mut serde_json::Value, media: &[MediaItem], cache: &mut std::collections::HashMap<u64, String>, depth: usize) {
        if depth > 64 {
            return;
        }
        match v {
            serde_json::Value::Object(map) => {
                map.remove("id");
                map.remove("identity");
                for (key, c) in map.iter_mut() {
                    if matches!(key.as_str(), "media" | "poster" | "preview" | "sound")
                        && let Some(id) = c.as_u64().or_else(|| c.as_str().and_then(|k| k.parse().ok()))
                        && let Some(item) = media.iter().find(|item| u64::from(item.id.0) == id)
                    {
                        let content = cache.entry(id).or_insert_with(|| {
                            let bytes =
                                item.content_type.bytes().chain(item.link.as_deref().unwrap_or_default().bytes()).chain(item.data.iter().copied());
                            format!("media:{:016x}", hash(bytes))
                        });
                        *c = serde_json::Value::String(content.clone());
                    } else {
                        strip(c, media, cache, depth + 1);
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for c in items {
                    strip(c, media, cache, depth + 1);
                }
            }
            _ => {}
        }
    }
    let mut v = serde_json::to_value(shapes).unwrap_or_default();
    strip(&mut v, media, &mut Default::default(), 0);
    // FNV-1a: stable across builds, as the fingerprint is stored in files.
    hash(v.to_string().bytes())
}

/// How a file describes a font where it names it in one slot (`latin`, `eastAsian`,
/// `complexScript`, `symbol` or `bullet`): its PANOSE number, character set and pitch and family, so
/// a saved file names the same face. Attributes are kept verbatim.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FontFace {
    pub slot: String,
    #[serde(rename = "fontFamily")]
    pub typeface: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panose: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_family: Option<String>,
}

impl FontFace {
    /// The slot named by the DrawingML element that names a font (`latin`, `ea`, `cs`, `sym`,
    /// `buFont`), as stored (`latin`, `eastAsian`, `complexScript`, `symbol`, `bullet`).
    pub fn slot_of_element(element: &str) -> Option<&'static str> {
        Some(match element {
            "latin" => "latin",
            "ea" => "eastAsian",
            "cs" => "complexScript",
            "sym" => "symbol",
            "buFont" => "bullet",
            _ => return None,
        })
    }
}

/// A named point in a clip (`p14:bmk`), `time_ms` from its start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bookmark {
    pub name: String,
    #[serde(rename = "time")]
    pub time_ms: u32,
}

/// One customer data tag list (`p:tags`, a `ppt/tags/tag#.xml` part): name/value pairs in order.
pub type TagList = Vec<(String, String)>;

/// Embedded audio or video on a slide.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaClip {
    pub media: MediaId,
    pub video: bool,
    /// Poster frame image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster: Option<MediaId>,
    #[serde(rename = "trimStart")]
    pub trim_start_ms: u32,
    #[serde(rename = "trimEnd")]
    pub trim_end_ms: u32,
    #[serde(rename = "fadeIn")]
    pub fade_in_ms: u32,
    #[serde(rename = "fadeOut")]
    pub fade_out_ms: u32,
    /// 0–1.
    pub volume: f64,
    pub autoplay: bool,
    /// Plays again until stopped: written `loop`.
    #[serde(rename = "loop")]
    pub loop_play: bool,
    pub rewind: bool,
    pub play_across_slides: bool,
    pub hide_while_not_playing: bool,
    pub full_screen: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<Bookmark>,
    /// Probed length in ms (0 = unknown).
    #[serde(rename = "duration")]
    pub duration_ms: u32,
    /// Probed picture size of a video in pixels (0 = unknown).
    #[serde(rename = "pixelWidth")]
    pub width: u32,
    #[serde(rename = "pixelHeight")]
    pub height: u32,
}

/// One ink stroke (Draw tab) is the shared stroke: its tool, colour, width and points
/// `[x, y, pressure]` in slide coordinates.
pub use kition_office_core::ink::{InkStroke, InkTool};

/// The colour a stroke is drawn in: its RGB colour, black when it has none (a theme colour is
/// refused when a stroke is made).
pub fn ink_rgba(st: &InkStroke) -> Rgba {
    match st.color.as_ref().map(|c| &c.base) {
        Some(kition_office_core::model::ColorBase::Rgb(rgb)) => Rgba::rgb(rgb.0, rgb.1, rgb.2),
        _ => Rgba::BLACK,
    }
}

/// A stroke of `tool` in `color`, `width` points wide, through `points` (`[x, y, pressure]`).
pub fn ink_stroke(tool: InkTool, color: Rgba, width: f64, points: Vec<[f64; 3]>) -> InkStroke {
    InkStroke { tool, color: Some(kition_office_core::model::Color::rgb(kition_slide_color::Rgb(color.r, color.g, color.b))), width, points }
}

/// Where a connector's end is glued: a shape and one of its connection sites.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Connection {
    pub shape: ShapeId,
    /// The connection site's index (`a:cxnLst` order).
    pub site: u32,
}

impl Connection {
    pub fn new(shape: ShapeId, site: u32) -> Self {
        Connection { shape, site }
    }
}

/// What a shape is, with the data that comes with it. Written as the shape's `kind` word and,
/// beside it, a member for each of the variant's values (see [`Shape`]).
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeKind {
    /// An autoshape or text box.
    Shape,
    Picture {
        fill: style::PictureFill,
    },
    Group {
        children: Vec<Shape>,
        /// Child coordinate space.
        child: Xfrm,
    },
    Connector {
        start: Option<Connection>,
        end: Option<Connection>,
    },
    Table(Table),
    Chart(Box<Chart>),
    Media(MediaClip),
    Ink {
        strokes: Vec<InkStroke>,
    },
    /// Something we read but don't model (a diagram without its drawing, OLE…): its XML is kept and its
    /// fallback picture, if any, is shown ([`Shape::kept_picture`]).
    Opaque {
        xml: String,
        preview: Option<MediaId>,
        /// Pixel corrections for the preserved object's preview image.
        preview_adjust: Option<style::PictureAdjust>,
        label: String,
        /// The relationships `xml` names (`r:id`, `r:embed`…), with the parts they target carried
        /// as media items (an OLE object's embedding, its preview picture, tag lists).
        rels: Vec<KeptRel>,
    },
}

/// A shape. Written as one object (`KitDrawing`'s words, rule M28): `kind` says what it is
/// (`shape`, `textBox`, `picture`, `chart`, `group`, `connector`, `table`, `media`, `ink`,
/// `opaque`; [`Shape::kind_word`]) and the variant's values are members of their own beside the
/// shape's other members: a picture's `picture` (its fill), a group's `children` and `child` (its
/// child space), a connector's `start` and `end` (`{shape, site}`), a table's `table`, a chart's
/// `chart`, a clip's `clip`, an ink layer's `strokes`, an opaque object's `xml`, `preview`,
/// `previewAdjust`, `label` and `rels`. Its outline is its `geom`.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub id: ShapeId,
    /// Persistent DrawingML creation GUID, independent of the part-local numeric id.
    pub identity: String,
    pub name: String,
    /// `None`: placeholder inheriting its box from the layout/master.
    pub xfrm: Option<Xfrm>,
    pub kind: ShapeKind,
    pub geom: Geom,
    pub ph: Option<Placeholder>,
    /// `None`: inherited (placeholder chain or style); `Some(Fill::None)`: no fill.
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    pub effects: Option<Effects>,
    pub style: Option<ShapeStyle>,
    pub text: Option<TextBody>,
    /// Slide's own, beside the shared text body: whether the body's shrink result
    /// (`Autofit::Shrink`'s scale) is a saved layout result, valid until its layout inputs are
    /// edited. Inherited with the autofit it goes with (`resolve::autofit_saved`).
    pub autofit_saved: Option<bool>,
    /// Slide's own: the versioned digest of the layout inputs a locally computed shrink result
    /// was laid out from (`kition_slide_text::autofit_input`); left out for a result read from a
    /// file. Stored with the scale.
    pub autofit_input: Option<String>,
    pub hidden: bool,
    pub locked: bool,
    /// Text box (`txBox="1"`): no fill, autosize, wrap off by default. Written as the kind
    /// `textBox`.
    pub text_box: bool,
    /// Alt text.
    pub alt_text: String,
    /// The alternative text's title a file gave (`p:cNvPr title`): the .pptx codec's, carried from
    /// a file read to a file written in memory, never stored.
    pub title: String,
    pub decorative: bool,
    pub click: Option<text::Hyperlink>,
    pub hover: Option<text::Hyperlink>,
    /// Customer data tag lists (`p:custDataLst/p:tags`), kept for add-ins that wrote them.
    pub tags: Vec<TagList>,
    /// Unmodelled XML kept for round-trip (extension lists etc.).
    pub raw_ext: Option<String>,
    /// The diagram (a smart graphic) a group was read from (see [`KeptDiagram`]).
    pub diagram: Option<Box<KeptDiagram>>,
    /// What a text box with an equation was read with for readers without equations (see
    /// [`KeptFallback`]).
    pub fallback: Option<Box<KeptFallback>>,
    /// A smart graphic node's placeholder prompts, by paragraph (the data model's `phldrT`, "[Text]"):
    /// shown while editing in the paragraphs that are still empty. Written as an object by
    /// paragraph index.
    pub prompts: Vec<Option<String>>,
}

/// [`Shape`] as written.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShapeOut<'a> {
    id: ShapeId,
    #[serde(skip_serializing_if = "str::is_empty")]
    identity: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "frame")]
    xfrm: Option<Xfrm>,
    kind: &'static str,
    #[serde(rename = "geometry")]
    geom: &'a Geom,
    #[serde(skip_serializing_if = "Option::is_none", rename = "placeholder")]
    ph: Option<&'a Placeholder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill: Option<&'a Fill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "stroke")]
    line: Option<&'a Line>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effects: Option<&'a Effects>,
    #[serde(skip_serializing_if = "Option::is_none")]
    style: Option<&'a ShapeStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a TextBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    autofit_saved: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    autofit_input: Option<&'a String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    locked: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    alt_text: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    decorative: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    click: Option<&'a text::Hyperlink>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hover: Option<&'a text::Hyperlink>,
    #[serde(with = "forms::tag_lists", skip_serializing_if = "<[TagList]>::is_empty")]
    tags: &'a [TagList],
    #[serde(skip_serializing_if = "Option::is_none")]
    raw_ext: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    diagram: Option<&'a KeptDiagram>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<&'a KeptFallback>,
    #[serde(with = "forms::by_index", skip_serializing_if = "forms::by_index::is_empty")]
    prompts: &'a [Option<String>],
    #[serde(skip_serializing_if = "Option::is_none")]
    picture: Option<&'a style::PictureFill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    children: Option<&'a [Shape]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    child: Option<Xfrm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start: Option<Connection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<Connection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    table: Option<&'a Table>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chart: Option<&'a Chart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clip: Option<&'a MediaClip>,
    #[serde(skip_serializing_if = "Option::is_none")]
    strokes: Option<&'a [InkStroke]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    xml: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview: Option<MediaId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_adjust: Option<&'a style::PictureAdjust>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<&'a str>,
    #[serde(skip_serializing_if = "<[KeptRel]>::is_empty")]
    rels: &'a [KeptRel],
}

/// [`Shape`] as read: every member optional.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ShapeIn {
    id: ShapeId,
    identity: String,
    name: String,
    #[serde(rename = "frame")]
    xfrm: Option<Xfrm>,
    kind: String,
    #[serde(rename = "geometry")]
    geom: Option<Geom>,
    #[serde(rename = "placeholder")]
    ph: Option<Placeholder>,
    fill: Option<Fill>,
    #[serde(rename = "stroke")]
    line: Option<Line>,
    effects: Option<Effects>,
    style: Option<ShapeStyle>,
    text: Option<TextBody>,
    autofit_saved: Option<bool>,
    autofit_input: Option<String>,
    hidden: bool,
    locked: bool,
    alt_text: String,
    decorative: bool,
    click: Option<text::Hyperlink>,
    hover: Option<text::Hyperlink>,
    #[serde(with = "forms::tag_lists")]
    tags: Vec<TagList>,
    raw_ext: Option<String>,
    diagram: Option<Box<KeptDiagram>>,
    fallback: Option<Box<KeptFallback>>,
    #[serde(with = "forms::by_index")]
    prompts: Vec<Option<String>>,
    picture: Option<style::PictureFill>,
    children: Vec<Shape>,
    child: Option<Xfrm>,
    start: Option<Connection>,
    end: Option<Connection>,
    table: Option<Table>,
    chart: Option<Box<Chart>>,
    clip: Option<MediaClip>,
    strokes: Vec<InkStroke>,
    xml: Option<String>,
    preview: Option<MediaId>,
    preview_adjust: Option<style::PictureAdjust>,
    label: Option<String>,
    rels: Vec<KeptRel>,
}

impl Serialize for Shape {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut out = ShapeOut {
            id: self.id,
            identity: &self.identity,
            name: &self.name,
            xfrm: self.xfrm,
            kind: self.kind_word(),
            geom: &self.geom,
            ph: self.ph.as_ref(),
            fill: self.fill.as_ref(),
            line: self.line.as_ref(),
            effects: self.effects.as_ref(),
            style: self.style.as_ref(),
            text: self.text.as_ref(),
            autofit_saved: self.autofit_saved,
            autofit_input: self.autofit_input.as_ref(),
            hidden: self.hidden,
            locked: self.locked,
            alt_text: &self.alt_text,
            decorative: self.decorative,
            click: self.click.as_ref(),
            hover: self.hover.as_ref(),
            tags: &self.tags,
            raw_ext: self.raw_ext.as_ref(),
            diagram: self.diagram.as_deref(),
            fallback: self.fallback.as_deref(),
            prompts: &self.prompts,
            picture: None,
            children: None,
            child: None,
            start: None,
            end: None,
            table: None,
            chart: None,
            clip: None,
            strokes: None,
            xml: None,
            preview: None,
            preview_adjust: None,
            label: None,
            rels: &[],
        };
        match &self.kind {
            ShapeKind::Shape => {}
            ShapeKind::Picture { fill } => out.picture = Some(fill),
            ShapeKind::Group { children, child } => {
                out.children = Some(children);
                out.child = Some(*child);
            }
            ShapeKind::Connector { start, end } => {
                out.start = *start;
                out.end = *end;
            }
            ShapeKind::Table(t) => out.table = Some(t),
            ShapeKind::Chart(c) => out.chart = Some(c),
            ShapeKind::Media(m) => out.clip = Some(m),
            ShapeKind::Ink { strokes } => out.strokes = Some(strokes),
            ShapeKind::Opaque { xml, preview, preview_adjust, label, rels } => {
                out.xml = Some(xml);
                out.preview = *preview;
                out.preview_adjust = preview_adjust.as_ref();
                out.label = Some(label);
                out.rels = rels;
            }
        }
        out.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Shape {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let v = ShapeIn::deserialize(d)?;
        let kind = match v.kind.as_str() {
            "picture" => ShapeKind::Picture { fill: v.picture.unwrap_or_else(|| style::picture_fill(MediaId(0))) },
            "group" => ShapeKind::Group { children: v.children, child: v.child.unwrap_or_default() },
            "connector" => ShapeKind::Connector { start: v.start, end: v.end },
            "table" => ShapeKind::Table(v.table.unwrap_or_default()),
            "chart" => ShapeKind::Chart(v.chart.unwrap_or_default()),
            "media" => ShapeKind::Media(v.clip.unwrap_or_default()),
            "ink" => ShapeKind::Ink { strokes: v.strokes },
            "opaque" => ShapeKind::Opaque {
                xml: v.xml.unwrap_or_default(),
                preview: v.preview,
                preview_adjust: v.preview_adjust,
                label: v.label.unwrap_or_default(),
                rels: v.rels,
            },
            _ => ShapeKind::Shape,
        };
        Ok(Shape {
            id: v.id,
            identity: v.identity,
            name: v.name,
            xfrm: v.xfrm,
            text_box: v.kind == "textBox",
            kind,
            geom: v.geom.unwrap_or_default(),
            ph: v.ph,
            fill: v.fill,
            line: v.line,
            effects: v.effects,
            style: v.style,
            text: v.text,
            autofit_saved: v.autofit_saved,
            autofit_input: v.autofit_input,
            hidden: v.hidden,
            locked: v.locked,
            alt_text: v.alt_text,
            title: String::new(),
            decorative: v.decorative,
            click: v.click,
            hover: v.hover,
            tags: v.tags,
            raw_ext: v.raw_ext,
            diagram: v.diagram,
            fallback: v.fallback,
            prompts: v.prompts,
        })
    }
}

impl Default for Shape {
    fn default() -> Self {
        Shape {
            id: ShapeId(0),
            identity: String::new(),
            name: String::new(),
            xfrm: None,
            kind: ShapeKind::Shape,
            geom: Geom::default(),
            ph: None,
            fill: None,
            line: None,
            effects: None,
            style: None,
            text: None,
            autofit_saved: None,
            autofit_input: None,
            hidden: false,
            locked: false,
            text_box: false,
            alt_text: String::new(),
            title: String::new(),
            decorative: false,
            click: None,
            hover: None,
            tags: vec![],
            raw_ext: None,
            diagram: None,
            fallback: None,
            prompts: vec![],
        }
    }
}

impl Shape {
    pub fn is_placeholder(&self) -> bool {
        self.ph.is_some()
    }
    pub fn ph_type(&self) -> Option<PhType> {
        self.ph.as_ref().map(|p| p.kind)
    }
    /// An object kept as its file has it ([`ShapeKind::Opaque`]): its place, name, alternative
    /// text, link, lock and visibility are the shape's; its look is its XML's.
    pub fn is_kept(&self) -> bool {
        matches!(self.kind, ShapeKind::Opaque { .. })
    }
    pub fn is_group(&self) -> bool {
        matches!(self.kind, ShapeKind::Group { .. })
    }
    pub fn children(&self) -> &[Shape] {
        match &self.kind {
            ShapeKind::Group { children, .. } => children,
            _ => &[],
        }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vec<Shape>> {
        match &mut self.kind {
            ShapeKind::Group { children, .. } => Some(children),
            _ => None,
        }
    }
    /// The fill the object has of its own. A chart's is its chart area's
    /// ([`chart::Chart::chart_area`]), which is where a chart keeps its look and nowhere else.
    pub fn own_fill(&self) -> Option<&Fill> {
        match &self.kind {
            ShapeKind::Chart(c) => c.chart_area.fill.as_ref(),
            _ => self.fill.as_ref(),
        }
    }
    /// The outline the object has of its own: a chart's is its chart area's border.
    pub fn own_line(&self) -> Option<&Line> {
        match &self.kind {
            ShapeKind::Chart(c) => Some(&c.chart_area.stroke).filter(|l| !l.is_empty()),
            _ => self.line.as_ref(),
        }
    }
    /// The effects the object has of its own: a chart's are its chart area's.
    pub fn own_effects(&self) -> Option<&Effects> {
        match &self.kind {
            ShapeKind::Chart(c) => Some(&c.chart_area.effects).filter(|e| **e != Effects::default()),
            _ => self.effects.as_ref(),
        }
    }
    /// Gives the object `fill` ([`Shape::own_fill`]).
    pub fn set_fill(&mut self, fill: Option<Fill>) {
        match &mut self.kind {
            ShapeKind::Chart(c) => {
                c.chart_area.fill = fill.filter(chart::area_takes);
                self.fill = None;
            }
            _ => self.fill = fill,
        }
    }
    /// Gives the object the outline `line` ([`Shape::own_line`]).
    pub fn set_line(&mut self, line: Option<Line>) {
        match &mut self.kind {
            ShapeKind::Chart(c) => {
                c.chart_area.stroke = line.map(chart::area_line).unwrap_or_default();
                self.line = None;
            }
            _ => self.line = line,
        }
    }
    /// Gives the object `effects` ([`Shape::own_effects`]).
    pub fn set_effects(&mut self, effects: Option<Effects>) {
        match &mut self.kind {
            ShapeKind::Chart(c) => {
                c.chart_area.effects = effects.map(chart::area_effects).unwrap_or_default();
                self.effects = None;
            }
            _ => self.effects = effects,
        }
    }
    /// The picture an object kept as XML is shown as: its fill when the file crops, places or
    /// fades that picture, else the whole of it over the object's box.
    pub fn kept_picture(&self) -> Option<style::PictureFill> {
        let ShapeKind::Opaque { preview: Some(preview), preview_adjust, .. } = &self.kind else { return None };
        Some(match self.fill.as_ref().and_then(style::as_picture) {
            Some(fill) => fill.clone(),
            None => style::PictureFill { adjust: preview_adjust.clone().unwrap_or_default(), ..style::picture_fill(*preview) },
        })
    }
    /// Whether the object has text or can take some: a shape or a text box, and what a file has text on.
    pub fn takes_text(&self) -> bool {
        matches!(self.kind, ShapeKind::Shape) || self.text.is_some()
    }
    /// Is this a line-like shape (no area)?
    pub fn is_line(&self) -> bool {
        matches!(self.kind, ShapeKind::Connector { .. }) || self.geom.preset_name().is_some_and(kition_slide_geom::preset::is_line_like)
    }
    /// What the shape is, in `KitDrawing`'s words (the `kind` it is written with).
    pub fn kind_word(&self) -> &'static str {
        match &self.kind {
            ShapeKind::Shape if self.text_box => "textBox",
            ShapeKind::Shape => "shape",
            ShapeKind::Picture { .. } => "picture",
            ShapeKind::Group { .. } => "group",
            ShapeKind::Connector { .. } => "connector",
            ShapeKind::Table(_) => "table",
            ShapeKind::Chart(_) => "chart",
            ShapeKind::Media(_) => "media",
            ShapeKind::Ink { .. } => "ink",
            ShapeKind::Opaque { .. } => "opaque",
        }
    }
    pub fn kind_name(&self) -> &'static str {
        match &self.kind {
            ShapeKind::Shape if self.ph.is_some() => "placeholder",
            ShapeKind::Shape if self.text_box => "textBox",
            ShapeKind::Shape => "shape",
            ShapeKind::Picture { .. } => "picture",
            ShapeKind::Group { .. } => "group",
            ShapeKind::Connector { .. } => "connector",
            ShapeKind::Table(_) => "table",
            ShapeKind::Chart(_) => "chart",
            ShapeKind::Media(m) if m.video => "video",
            ShapeKind::Media(_) => "audio",
            ShapeKind::Ink { .. } => "ink",
            ShapeKind::Opaque { .. } => "object",
        }
    }
}

/// Walk shapes depth-first (groups included).
pub fn walk<'a>(shapes: &'a [Shape], f: &mut dyn FnMut(&'a Shape, usize)) {
    fn rec<'a>(shapes: &'a [Shape], depth: usize, f: &mut dyn FnMut(&'a Shape, usize)) {
        if depth > 64 {
            return;
        }
        for s in shapes {
            f(s, depth);
            rec(s.children(), depth + 1, f);
        }
    }
    rec(shapes, 0, f);
}

pub fn find_shape(shapes: &[Shape], id: ShapeId) -> Option<&Shape> {
    fn rec(shapes: &[Shape], id: ShapeId, depth: usize) -> Option<&Shape> {
        if depth > 64 {
            return None;
        }
        for s in shapes {
            if s.id == id {
                return Some(s);
            }
            if let Some(f) = rec(s.children(), id, depth + 1) {
                return Some(f);
            }
        }
        None
    }
    rec(shapes, id, 0)
}

pub fn find_shape_mut(shapes: &mut [Shape], id: ShapeId) -> Option<&mut Shape> {
    fn rec(shapes: &mut [Shape], id: ShapeId, depth: usize) -> Option<&mut Shape> {
        if depth > 64 {
            return None;
        }
        for s in shapes.iter_mut() {
            if s.id == id {
                return Some(s);
            }
            if let ShapeKind::Group { children, .. } = &mut s.kind
                && let Some(f) = rec(children, id, depth + 1)
            {
                return Some(f);
            }
        }
        None
    }
    rec(shapes, id, 0)
}

/// Background of a slide, layout or master.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Background {
    Fill {
        fill: Fill,
    },
    /// One of the theme's three background styles (`index` 1 to 3, the theme's background fill
    /// list), drawn with a colour. The .pptx codec writes it as `p:bgRef idx` 1001 to 1003.
    ThemeStyle {
        index: u32,
        color: Color,
    },
}

/// A comment on a slide: a slide's top-level comment opens a thread (its `replies` follow it).
///
/// In a KDM state a thread is a `CommentThread` object beside the slide and each comment a
/// `Comment` object (Kition Kit Standard 2.0 rule M23): `id` is the thread's object id for a
/// top-level comment (`head` its own comment's) and the comment's object id for a reply. Empty or
/// repeated ids (a file read outside an editor, a copied slide) are replaced by
/// [`SlideFile::fill_comment_ids`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Comment {
    /// The author's display name (a file's author name for comments read from a file).
    pub author: String,
    pub initials: String,
    pub text: String,
    /// ISO 8601.
    pub date: String,
    pub x: f64,
    pub y: f64,
    pub resolved: bool,
    pub replies: Vec<Comment>,
    /// The shape the comment is attached to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<ShapeId>,
    /// A thread on text: the characters of its shape's text it is on ([`comment_text`] counts
    /// them). Edits of the text move it as they move the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<CharRange>,
    /// What a thread was on, once that is gone from the deck (KitCommon CM-C4): `shape` and `range`
    /// are then none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orphan: Option<Box<CommentOrphan>>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// A top-level comment's own comment id (its thread's is `id`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub head: String,
    /// The author's principal id when it differs from `author` (a person commenting in Kition).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author_id: String,
    /// What a file format kept of the comment beyond the fields above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<Box<CommentKept>>,
    /// The people the comment mentions, each where its text names them ("@Name").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<CommentMention>,
}

/// What a comment thread was on when that went: a shape (the thread stays on its slide) or a whole
/// slide (the thread is in [`SlideFile::orphans`]). What the anchor said of the place is kept for
/// the reader.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CommentOrphan {
    /// The shape's identity, or the slide's id (`slide:<n>`).
    pub on: String,
    /// The name of the place ("Slide 3"), for a slide that went (another thread's is its slide's).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The words the thread was on.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub quote: String,
}

/// A person a comment mentions, the shared `kdm.CommentMentions` item: `person` their principal id,
/// `name` their display name, and the text "@" + `name` at UTF-16 units `[start, start + length)` of
/// the comment's text (as a JavaScript string counts them).
pub use kition_kdm::comment::CommentMention;

/// The most mentions one comment holds.
pub const MAX_MENTIONS: usize = 256;

/// Why `mentions` do not fit `text`, or `None` when they do: each names a person and a name,
/// holds "@" + its name at its range of `text` (UTF-16 units; letter case aside), and no two
/// overlap.
pub fn mention_error(text: &str, mentions: &[CommentMention]) -> Option<String> {
    if mentions.len() > MAX_MENTIONS {
        return Some(format!("{} mentions: at most {MAX_MENTIONS}", mentions.len()));
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut taken: Vec<(usize, usize)> = Vec::with_capacity(mentions.len());
    for (i, m) in mentions.iter().enumerate() {
        if m.person.is_empty() || m.name.is_empty() {
            return Some(format!("mention {i} has no `person` or no `name`"));
        }
        let range = usize::try_from(m.start).ok().zip(usize::try_from(m.length).ok());
        let range = range.and_then(|(start, length)| Some((start, start.checked_add(length).filter(|end| *end <= units.len())?)));
        let Some((start, end)) = range else {
            return Some(format!("mention {i} (start {}, length {}) is past the text's {} UTF-16 units", m.start, m.length, units.len()));
        };
        let said = units.get(start..end).and_then(|slice| String::from_utf16(slice).ok());
        let wanted = format!("@{}", m.name);
        // `@` and the name, letter case aside (KitCommon CM-C13).
        let lower = |text: &str| text.chars().flat_map(char::to_lowercase).collect::<String>();
        if said.as_deref().map(lower) != Some(lower(&wanted)) {
            return Some(format!("mention {i} names {wanted:?}, but the text there is {:?}", said.unwrap_or_default()));
        }
        if taken.iter().any(|(a, b)| start < *b && *a < end) {
            return Some(format!("mention {i} overlaps another"));
        }
        taken.push((start, end));
    }
    None
}

/// The mentions of `mentions` that still fit `text` (each where its text names it, none
/// overlapping an earlier one), in their order: what a file or a KDM state gives is kept only where
/// it is true of the text.
pub fn fitting_mentions(text: &str, mentions: &[CommentMention]) -> Vec<CommentMention> {
    let mut out: Vec<CommentMention> = Vec::new();
    for m in mentions.iter().take(MAX_MENTIONS) {
        let mut with = out.clone();
        with.push(m.clone());
        if mention_error(text, &with).is_none() {
            out = with;
        }
    }
    out
}

/// A .pptx comment's own data, kept so a saved file says what the read one said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CommentKept {
    /// Written as a modern (threaded, `p188`) comment: read from a modern comment part, or made in
    /// a deck that held no legacy comment (decision D1).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub modern: bool,
    /// The modern comment's id (`{GUID}`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub guid: String,
    /// The modern author's id (`{GUID}`), user id and identity provider.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author_guid: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub provider_id: String,
    /// A modern comment's status when it is neither active nor resolved (`closed`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// A modern comment's anchor (`pc:sldMkLst`, `ac:deMkLst`, `ac:txMkLst`…) as read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_xml: Option<String>,
    /// A modern comment's `p188:txBody` as read: written back while `text` still matches
    /// `body_text`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_xml: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_text: Option<String>,
    /// The comment's own `extLst` as read (a legacy comment's without its threading).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ext_xml: Option<String>,
    /// A legacy reply's time zone bias (`p15:threadingInfo/@timeZoneBias`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tz: Option<i32>,
    /// The digest of the text a text anchor (`ac:txMkLst`) was read on: the anchor is written as
    /// read (its `ac:context` computed from the text) only while its shape's text is that text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_digest: Option<String>,
}

/// Characters `[start, end)` of a text, counted as [`comment_text`] gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CharRange {
    pub start: usize,
    pub end: usize,
}

/// The text a comment's range counts in: the paragraphs' characters, one (`\n`) between
/// paragraphs.
pub fn comment_text(body: &TextBody) -> String {
    let mut out = String::new();
    for (i, p) in body.paragraphs.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&p.text());
    }
    out
}

/// The most characters of a comment anchor's quote (KitCommon CM-C3).
pub const MAX_QUOTE: usize = 500;

/// The words `range` holds in `shape`'s text now (at most [`MAX_QUOTE`] characters).
pub fn comment_quote(shape: &Shape, range: CharRange) -> String {
    let text = shape.text.as_ref().map(comment_text).unwrap_or_default();
    text.chars().skip(range.start).take(range.end.saturating_sub(range.start).min(MAX_QUOTE)).collect()
}

impl Comment {
    /// Whether this comment came from a modern comment part.
    pub fn is_modern(&self) -> bool {
        self.kept.as_ref().is_some_and(|k| k.modern)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Slide {
    pub id: SlideId,
    pub layout: LayoutId,
    pub name: String,
    pub shapes: Vec<Shape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    pub hidden: bool,
    pub show_master_shapes: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    pub animations: Vec<Animation>,
    /// The timing tree the slide was read with, written back while `animations` are unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timing: Option<crate::anim::KeptTiming>,
    /// Speaker notes.
    pub notes: TextBody,
    /// The slide's notes page as its file had it (its slide image, date, number... placeholders as
    /// the file placed them, and whatever else is on it), without its text when the slide has
    /// `notes`: they are written in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes_page: Option<String>,
    pub comments: Vec<Comment>,
    /// Customer data tag lists (`p:custDataLst/p:tags`), kept for add-ins that wrote them.
    #[serde(with = "forms::tag_lists", skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<TagList>,
    /// Unmodelled XML kept for round-trip: the slide's own colour mapping first, when it has one
    /// (see [`theme::color_map_override`]), then its extensions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_ext: Option<String>,
    /// The id the file gave the slide (`p:sldId/@id`) when the slide could not keep it as its own
    /// `id` (a shape of the file has that number, and ids name one thing each). The slide is
    /// written with it again while it is valid and no other slide is written with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<u32>,
}

impl Default for Slide {
    fn default() -> Self {
        Slide {
            id: SlideId(0),
            layout: LayoutId(0),
            name: String::new(),
            shapes: vec![],
            background: None,
            hidden: false,
            show_master_shapes: true,
            transition: None,
            animations: vec![],
            timing: None,
            notes: TextBody::default(),
            notes_page: None,
            comments: vec![],
            tags: vec![],
            raw_ext: None,
            file_id: None,
        }
    }
}

impl Slide {
    pub fn shape(&self, id: ShapeId) -> Option<&Shape> {
        find_shape(&self.shapes, id)
    }
    pub fn shape_mut(&mut self, id: ShapeId) -> Option<&mut Shape> {
        find_shape_mut(&mut self.shapes, id)
    }
    /// The slide's title text (first title placeholder), for thumbnails, outline and navigation.
    pub fn title(&self) -> String {
        self.title_shape().and_then(|s| s.text.as_ref()).map(|t| t.text().replace('\u{b}', " ")).unwrap_or_default()
    }
    /// The first title placeholder.
    pub fn title_shape(&self) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.ph_type().is_some_and(PhType::is_title))
    }
    pub fn notes_text(&self) -> String {
        self.notes.text()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayoutType {
    Title,
    #[default]
    TitleAndContent,
    SectionHeader,
    TwoContent,
    Comparison,
    TitleOnly,
    Blank,
    ContentWithCaption,
    PictureWithCaption,
    TitleAndVerticalText,
    VerticalTitleAndText,
    Custom,
}

impl LayoutType {
    pub fn xml(self) -> &'static str {
        match self {
            LayoutType::Title => "title",
            LayoutType::TitleAndContent => "obj",
            LayoutType::SectionHeader => "secHead",
            LayoutType::TwoContent => "twoObj",
            LayoutType::Comparison => "twoTxTwoObj",
            LayoutType::TitleOnly => "titleOnly",
            LayoutType::Blank => "blank",
            LayoutType::ContentWithCaption => "objTx",
            LayoutType::PictureWithCaption => "picTx",
            LayoutType::TitleAndVerticalText => "vertTx",
            LayoutType::VerticalTitleAndText => "vertTitleAndTx",
            LayoutType::Custom => "cust",
        }
    }
    pub fn from_xml(s: &str) -> Self {
        match s {
            "title" => LayoutType::Title,
            "obj" | "tx" => LayoutType::TitleAndContent,
            "secHead" => LayoutType::SectionHeader,
            "twoObj" | "twoColTx" => LayoutType::TwoContent,
            "twoTxTwoObj" => LayoutType::Comparison,
            "titleOnly" => LayoutType::TitleOnly,
            "blank" => LayoutType::Blank,
            "objTx" => LayoutType::ContentWithCaption,
            "picTx" => LayoutType::PictureWithCaption,
            "vertTx" => LayoutType::TitleAndVerticalText,
            "vertTitleAndTx" => LayoutType::VerticalTitleAndText,
            _ => LayoutType::Custom,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layout {
    pub id: LayoutId,
    /// Persistent layout identity, independent of its package part and local numeric id.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub identity: String,
    pub name: String,
    pub kind: LayoutType,
    pub shapes: Vec<Shape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    pub show_master_shapes: bool,
    pub preserve: bool,
    /// The layout was made or changed by a person (`userDrawn`): a reader keeps it when the
    /// design is replaced. Kept for round trip.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub user_drawn: bool,
    /// Customer data tag lists (`p:custDataLst/p:tags`), kept for add-ins that wrote them.
    #[serde(with = "forms::tag_lists", skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<TagList>,
    /// Unmodelled XML kept for round-trip, as a slide's is (see [`Slide::raw_ext`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_ext: Option<String>,
    /// The layout's header and footer switches (`p:hf`), kept as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hf: Option<String>,
}

/// Which placeholders slides show in the footer row (Header & Footer dialog).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HeaderFooter {
    pub date: bool,
    pub slide_number: bool,
    pub footer: bool,
    pub header: bool,
    pub footer_text: String,
    /// Fixed date text; empty = automatic date.
    pub date_text: String,
    /// The Unicode date pattern of automatic dates (`MMMM d, yyyy`); empty: the short date.
    pub date_format: String,
    pub hide_on_title: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Master {
    pub id: MasterId,
    pub name: String,
    pub theme: Theme,
    pub shapes: Vec<Shape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    pub title_style: text::ListStyle,
    pub body_style: text::ListStyle,
    pub other_style: text::ListStyle,
    pub layouts: Vec<Layout>,
    /// Which scheme colour `bg1`, `tx1`… stand for (`p:clrMap`).
    #[serde(skip_serializing_if = "ColorMap::is_default")]
    pub color_map: ColorMap,
    pub preserve: bool,
    /// Customer data tag lists (`p:custDataLst/p:tags`), kept for add-ins that wrote them.
    #[serde(with = "forms::tag_lists", skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<TagList>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_ext: Option<String>,
    /// The master's header and footer switches (`p:hf`), kept as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hf: Option<String>,
}

impl Default for Master {
    fn default() -> Self {
        let id = MasterId::default();
        Master {
            id,
            name: String::new(),
            theme: theme::default_theme(),
            shapes: vec![],
            background: None,
            title_style: text::ListStyle::default(),
            body_style: text::ListStyle::default(),
            other_style: text::ListStyle::default(),
            layouts: vec![],
            color_map: ColorMap::default(),
            preserve: false,
            tags: vec![],
            raw_ext: None,
            hf: None,
        }
    }
}

impl Master {
    pub fn layout(&self, id: LayoutId) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.id == id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Section {
    /// Persistent section GUID (the standard PresentationML section id).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub identity: String,
    pub name: String,
    pub slides: Vec<SlideId>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomShow {
    pub name: String,
    pub slides: Vec<SlideId>,
}

/// Slide Show ▸ Set Up Slide Show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ShowSettings {
    /// `speaker`, `browsed`, `kiosk`: written `kind`.
    #[serde(rename = "kind")]
    pub show_type: String,
    /// The show starts again after its last slide until Esc is pressed: written `loop`.
    #[serde(rename = "loop")]
    pub loop_until_esc: bool,
    pub without_narration: bool,
    pub without_animation: bool,
    pub use_timings: bool,
    /// 1-based inclusive range, written `{first, last}`; `None` = all.
    #[serde(with = "forms::slide_range", skip_serializing_if = "Option::is_none")]
    pub range: Option<(u32, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_show: Option<String>,
    pub pen_color: Color,
    pub laser_color: Color,
    pub show_media_controls: bool,
}

impl Default for ShowSettings {
    fn default() -> Self {
        ShowSettings {
            show_type: "speaker".into(),
            loop_until_esc: false,
            without_narration: false,
            without_animation: false,
            use_timings: true,
            range: None,
            custom_show: None,
            pen_color: Color::rgb(Rgb(0xFF, 0x00, 0x00)),
            laser_color: Color::rgb(Rgb(0xFF, 0x00, 0x00)),
            show_media_controls: true,
        }
    }
}

/// An embedded file (image, audio, video, font, workbook).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaItem {
    pub id: MediaId,
    /// Original file name, e.g. `image1.png`.
    pub name: String,
    pub content_type: String,
    /// Bytes; kept out of the JSON manifest and stored as a separate file in native files.
    #[serde(skip)]
    pub data: Arc<Vec<u8>>,
    /// External link instead of embedded bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SlideFile {
    /// Slide size in points (default 16:9, 960 × 540).
    pub slide_size: Size,
    pub notes_size: Size,
    pub slides: Vec<Arc<Slide>>,
    /// The comment threads whose slide was deleted ([`Comment::orphan`]): they are kept with the deck
    /// (KitCommon CM-C4). A `.pptx` has no place for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orphans: Vec<Comment>,
    pub masters: Vec<Arc<Master>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes_master: Option<Arc<Master>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handout_master: Option<Arc<Master>>,
    pub sections: Vec<Section>,
    pub custom_shows: Vec<CustomShow>,
    pub show: ShowSettings,
    pub header_footer: HeaderFooter,
    /// Document properties (File ▸ Properties), kition-office-core's `DocProps`.
    pub props: DocProps,
    /// The custom document properties part (`docProps/custom.xml`) as the file had it, written
    /// back verbatim (Kition Slide does not edit custom properties).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_props: Option<String>,
    /// SlideFile-wide default text style (shapes that aren't placeholders).
    pub default_text_style: text::ListStyle,
    pub media: Vec<MediaItem>,
    pub first_slide_number: u32,
    /// Next free shape/slide/layout/media id.
    pub next_id: u32,
    /// Embedded fonts (family names; bytes in `media`).
    #[serde(with = "forms::embedded_fonts", skip_serializing_if = "Vec::is_empty")]
    pub embedded_fonts: Vec<(String, MediaId)>,
    /// The file's embedded font list as read (`p:embeddedFontLst`: every face of every font),
    /// written back as it was with the font parts in `embedded_font_rels`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedded_font_list: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embedded_font_rels: Vec<KeptRel>,
    /// The face attributes the file gave each typeface it names (see [`FontFace`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub font_faces: Vec<FontFace>,
    /// Customer data tag lists (`p:custDataLst/p:tags`), kept for add-ins that wrote them.
    #[serde(with = "forms::tag_lists", skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<TagList>,
    /// Unmodelled slide-level XML kept for round-trip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_ext: Option<String>,
    /// The slide properties Kition does not model (`p:presentationPr` without its show
    /// settings: print settings, recent colours, picture compression and other extensions), kept
    /// as written; the show settings are written from [`SlideFile::show`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pres_props: Option<String>,
    /// The view properties (`p:viewPr`: the last view, zoom, drawing guides), kept as written
    /// without the parts that name slides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_props: Option<String>,
    /// The package parts Kition does not model, written back as read (see [`KeptPart`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept_parts: Vec<KeptPart>,
    /// The document's KDM state id (a `.kslide`'s, or a new presentation's), not content (never in
    /// the KDM state). A `.pptx` carries none (document-data A1).
    #[serde(skip)]
    pub doc_id: Option<String>,
}

impl Default for SlideFile {
    fn default() -> Self {
        defaults::new_slide_file(None)
    }
}

impl SlideFile {
    /// A fresh id, unique across slides, shapes, layouts, masters and media in this slide file.
    pub fn alloc_id(&mut self) -> u32 {
        self.next_id = self.next_id.max(1).saturating_add(1);
        self.next_id
    }
    /// A fresh id for a slide: [`SlideFile::alloc_id`], never below [`MIN_SLIDE_ID`]. A slide is
    /// written with its own id (`p:sldId/@id`, its KDM state's `slideId`), which must be at least
    /// 256; a file with no slides (or none whose id was kept) and few shapes reads with a lower
    /// `next_id`, and its first new slide could not be written or held in a KDM state.
    pub fn alloc_slide_id(&mut self) -> SlideId {
        self.next_id = self.next_id.max(MIN_SLIDE_ID - 1);
        SlideId(self.alloc_id())
    }
    /// Make sure `next_id` is above every id in use (after loading a file).
    pub fn fix_next_id(&mut self) {
        let mut m = self.next_id;
        for s in &self.slides {
            m = m.max(s.id.0);
            walk(&s.shapes, &mut |sh, _| m = m.max(sh.id.0));
        }
        for ma in &self.masters {
            m = m.max(ma.id.0);
            walk(&ma.shapes, &mut |sh, _| m = m.max(sh.id.0));
            for l in &ma.layouts {
                m = m.max(l.id.0);
                walk(&l.shapes, &mut |sh, _| m = m.max(sh.id.0));
            }
        }
        for md in &self.media {
            m = m.max(md.id.0);
        }
        self.next_id = m;
    }
    /// The slides a show goes through, by index, in its order: the custom show or the range set up
    /// for it (all the slides without one), less the hidden slides. A set-up that leaves none (a custom show
    /// that is gone, a range past the end) is every slide that is not hidden, and a presentation
    /// of hidden slides only shows them.
    pub fn show_order(&self) -> Vec<usize> {
        let shown = |i: &usize| self.slides.get(*i).is_some_and(|s| !s.hidden);
        let custom = self.show.custom_show.as_ref().and_then(|name| self.custom_shows.iter().find(|c| c.name == *name));
        let picked: Vec<usize> = match (custom, self.show.range) {
            (Some(custom), _) => custom.slides.iter().filter_map(|id| self.slide_index(*id)).filter(shown).collect(),
            (None, Some((first, last))) => (first.max(1) as usize - 1..(last as usize).min(self.slides.len())).filter(shown).collect(),
            (None, None) => Vec::new(),
        };
        if !picked.is_empty() {
            return picked;
        }
        let all: Vec<usize> = (0..self.slides.len()).filter(shown).collect();
        if all.is_empty() { (0..self.slides.len()).collect() } else { all }
    }
    pub fn slide_index(&self, id: SlideId) -> Option<usize> {
        self.slides.iter().position(|s| s.id == id)
    }
    pub fn slide(&self, id: SlideId) -> Option<&Slide> {
        self.slides.iter().find(|s| s.id == id).map(|s| s.as_ref())
    }
    pub fn slide_mut(&mut self, id: SlideId) -> Option<&mut Slide> {
        self.slides.iter_mut().find(|s| s.id == id).map(Arc::make_mut)
    }
    pub fn slide_at(&self, i: usize) -> Option<&Slide> {
        self.slides.get(i).map(|s| s.as_ref())
    }
    /// Master and layout for a layout id.
    pub fn layout(&self, id: LayoutId) -> Option<(&Master, &Layout)> {
        self.masters.iter().find_map(|m| m.layout(id).map(|l| (m.as_ref(), l)))
    }
    /// The master (and layout) a slide uses, falling back to the first.
    pub fn master_for(&self, slide: &Slide) -> Option<(&Master, Option<&Layout>)> {
        if let Some((m, l)) = self.layout(slide.layout) {
            return Some((m, Some(l)));
        }
        self.masters.first().map(|m| (m.as_ref(), m.layouts.first()))
    }
    pub fn first_master(&self) -> Option<&Master> {
        self.masters.first().map(|m| m.as_ref())
    }
    pub fn media(&self, id: MediaId) -> Option<&MediaItem> {
        self.media.iter().find(|m| m.id == id)
    }
    /// Add media bytes, reusing an identical existing item.
    pub fn add_media(&mut self, name: &str, content_type: &str, data: Vec<u8>) -> MediaId {
        if let Some(m) = self.media.iter().find(|m| m.data.len() == data.len() && *m.data == data) {
            return m.id;
        }
        let id = MediaId(self.alloc_id());
        self.media.push(MediaItem { id, name: name.into(), content_type: content_type.into(), data: Arc::new(data), link: None });
        id
    }
    /// Whether every comment has an id no other comment holds (see
    /// [`SlideFile::fill_comment_ids`]).
    pub fn comment_ids_complete(&self) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.slides.iter().flat_map(|slide| &slide.comments).chain(&self.orphans).all(|c| comment_ids_fine(c, &mut seen))
    }
    /// Gives every comment an id (and every top-level comment a `head`) unless it has one no
    /// other comment of the slide holds, minting them with `mint`. Answers whether it
    /// changed anything (only the slides it changed are copied).
    pub fn fill_comment_ids(&mut self, mint: &mut dyn FnMut() -> String) -> bool {
        let mut seen = std::collections::HashSet::new();
        let mut changed = false;
        for slide in &mut self.slides {
            let mut here = seen.clone();
            if slide.comments.iter().all(|c| comment_ids_fine(c, &mut here)) {
                seen = here;
                continue;
            }
            changed = true;
            for c in &mut Arc::make_mut(slide).comments {
                fill_one(c, true, &mut seen, mint);
            }
        }
        let mut here = seen.clone();
        if !self.orphans.iter().all(|c| comment_ids_fine(c, &mut here)) {
            changed = true;
            for c in &mut self.orphans {
                fill_one(c, true, &mut seen, mint);
            }
        }
        changed
    }
    /// Section index containing a slide (by position), when sections exist.
    pub fn section_of(&self, slide: SlideId) -> Option<usize> {
        self.sections.iter().position(|s| s.slides.contains(&slide))
    }
    /// 1-based slide number as displayed (respects `first_slide_number`).
    pub fn slide_number(&self, index: usize) -> u32 {
        self.first_slide_number.saturating_add(u32::try_from(index).unwrap_or(u32::MAX))
    }
    /// Basic consistency check: unique slide/shape ids, layouts exist. Returns problems found.
    pub fn validate(&self) -> Vec<String> {
        let mut out = vec![];
        let mut seen = std::collections::HashSet::new();
        for s in &self.slides {
            if !seen.insert(s.id) {
                out.push(format!("duplicate slide id {}", s.id));
            }
            if self.layout(s.layout).is_none() {
                out.push(format!("slide {} uses missing layout {}", s.id, s.layout));
            }
            let mut ids = std::collections::HashSet::new();
            walk(&s.shapes, &mut |sh, _| {
                if !ids.insert(sh.id) {
                    out.push(format!("slide {}: duplicate shape id {}", s.id, sh.id));
                }
            });
        }
        out
    }
}

#[cfg(test)]
mod tests;

fn each_comment_id(c: &Comment, top: bool, f: &mut dyn FnMut(&str)) {
    f(&c.id);
    if top {
        f(&c.head);
    }
    for r in &c.replies {
        f(&r.id);
    }
}

fn comment_ids_fine(c: &Comment, seen: &mut std::collections::HashSet<String>) -> bool {
    let mut ok = true;
    each_comment_id(c, true, &mut |id| ok &= !id.is_empty() && seen.insert(id.to_owned()));
    ok
}

fn fill_one(c: &mut Comment, top: bool, seen: &mut std::collections::HashSet<String>, mint: &mut dyn FnMut() -> String) {
    let mut fix = |id: &mut String| {
        if id.is_empty() || !seen.insert(id.clone()) {
            *id = mint();
            seen.insert(id.clone());
        }
    };
    fix(&mut c.id);
    if top {
        fix(&mut c.head);
    }
    for r in &mut c.replies {
        fix(&mut r.id);
    }
}
