//! Slide transitions and object animations.
//!
//! Animations are kept as the flat, ordered list the Animation Pane shows; the PPTX writer builds
//! the nested timing tree from it and the reader flattens files back into it.

use serde::{Deserialize, Serialize};

use crate::ShapeId;

/// A slide's timing tree (`p:timing`) as a file had it, kept so saving writes it back whole —
/// keyframes (`p:tavLst`), property animations, media nodes and conditions the flat animation list
/// does not model — while the slide's animations are still the ones read from it. Once they are
/// edited, the writer builds the timing tree from the animation list, and an animation that is still
/// as it was read keeps its part of this one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KeptTiming {
    /// The `p:timing` element, with the shape ids (`spid`) of the file it was read from.
    pub xml: String,
    /// Every shape id the timing names, and the shape it is.
    pub targets: Vec<TimingTarget>,
    /// A digest of the slide's animations as read, with each shape named by its id in `xml`:
    /// the kept tree is written whole only while the animations still digest the same.
    pub digest: String,
}

/// One shape a kept timing tree names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TimingTarget {
    /// The shape's id in [`KeptTiming::xml`].
    pub spid: u32,
    pub shape: ShapeId,
}

/// A digest of `anims` with each shape and trigger named by its id in a kept timing tree (`None`
/// when one isn't among `targets`): equal digests mean the same animations of the same shapes. Of a
/// sound it says only that there is one: which, is the animation's own to say where the tree is
/// written.
pub fn timing_digest(anims: &[Animation], targets: &[TimingTarget]) -> Option<String> {
    let spid = |s: ShapeId| targets.iter().find(|t| t.shape == s).map(|t| ShapeId(t.spid));
    let mut named = Vec::with_capacity(anims.len());
    for a in anims {
        let mut a = a.clone();
        a.shape = spid(a.shape)?;
        a.trigger = match a.trigger {
            Some(t) => Some(spid(t)?),
            None => None,
        };
        a.sound = a.sound.map(|_| crate::MediaId(0));
        named.push(a);
    }
    let json = serde_json::to_string(&named).ok()?;
    // FNV-1a, 64 bits.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in json.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(format!("{h:016x}:{}", json.len()))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Transition {
    /// Effect id: `none`, `fade`, `push`, `wipe`, `split`, `reveal`, `cut`, `randomBar`, `shape`,
    /// `uncover`, `cover`, `flash`, `morph`, `dissolve`, `checker`, `blinds`, `clock`, `zoom`… (see
    /// [`TRANSITIONS`]).
    pub kind: String,
    /// Effect option, a word from the transition's list in [`TRANSITIONS`] (`left`, `up`,
    /// `horizontal`, `verticalOut`, `in`…); the .pptx codes are the codec's.
    pub option: String,
    #[serde(rename = "duration")]
    pub duration_ms: u32,
    pub advance_on_click: bool,
    #[serde(rename = "advanceAfter", skip_serializing_if = "Option::is_none")]
    pub advance_after_ms: Option<u32>,
    /// Embedded sound media.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<crate::MediaId>,
    /// What the file's `p:transition` says that the members above do not, kept for round-trip: an
    /// effect that is not modelled, or more of one that is (a clock of eight spokes), and of the
    /// sound that it loops or only stops the one playing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

impl Default for Transition {
    fn default() -> Self {
        Transition {
            kind: "none".into(),
            option: String::new(),
            duration_ms: 1000,
            advance_on_click: true,
            advance_after_ms: None,
            sound: None,
            raw: None,
        }
    }
}

/// The kind of a transition Kition does not model, read from a file: its XML is [`Transition::raw`].
pub const OTHER_TRANSITION: &str = "other";

/// (id, label, category, default duration ms, effect options)
pub static TRANSITIONS: &[(&str, &str, &str, u32, &[&str])] = &[
    ("none", "None", "Subtle", 0, &[]),
    ("morph", "Morph", "Subtle", 2000, &["objects", "words", "characters"]),
    ("fade", "Fade", "Subtle", 700, &["smoothly", "throughBlack"]),
    ("push", "Push", "Subtle", 1000, &["up", "down", "left", "right"]),
    ("wipe", "Wipe", "Subtle", 1000, &["right", "left", "up", "down", "upRight", "upLeft", "downRight", "downLeft"]),
    ("split", "Split", "Subtle", 1500, &["verticalOut", "verticalIn", "horizontalOut", "horizontalIn"]),
    ("reveal", "Reveal", "Subtle", 2000, &["smoothlyLeft", "smoothlyRight", "blackLeft", "blackRight"]),
    ("cut", "Cut", "Subtle", 0, &["", "throughBlack"]),
    ("randomBar", "Random Bars", "Subtle", 1000, &["vertical", "horizontal"]),
    ("shape", "Shape", "Subtle", 2000, &["circle", "diamond", "plus", "in", "out"]),
    ("uncover", "Uncover", "Subtle", 1000, &["left", "right", "up", "down", "upLeft", "upRight", "downLeft", "downRight"]),
    ("cover", "Cover", "Subtle", 1000, &["left", "right", "up", "down", "upLeft", "upRight", "downLeft", "downRight"]),
    ("flash", "Flash", "Subtle", 1000, &[]),
    ("fallOver", "Fall Over", "Exciting", 2000, &["left", "right"]),
    ("drape", "Drape", "Exciting", 2000, &["left", "right"]),
    ("curtains", "Curtains", "Exciting", 2000, &[]),
    ("wind", "Wind", "Exciting", 2000, &["left", "right"]),
    ("prestige", "Prestige", "Exciting", 2000, &[]),
    ("fracture", "Fracture", "Exciting", 2000, &[]),
    ("crush", "Crush", "Exciting", 2000, &[]),
    ("peelOff", "Peel Off", "Exciting", 1500, &["left", "right"]),
    ("pageCurlDouble", "Page Curl", "Exciting", 1500, &["left", "right"]),
    ("airplane", "Airplane", "Exciting", 2000, &["left", "right"]),
    ("origami", "Origami", "Exciting", 2000, &["left", "right"]),
    ("dissolve", "Dissolve", "Exciting", 1200, &[]),
    ("checker", "Checkerboard", "Exciting", 1500, &["horizontal", "vertical"]),
    ("blinds", "Blinds", "Exciting", 1600, &["vertical", "horizontal"]),
    ("clock", "Clock", "Exciting", 2000, &["clockwise", "counterClockwise", "wedge"]),
    ("ripple", "Ripple", "Exciting", 1400, &["center", "upLeft", "upRight", "downLeft", "downRight"]),
    ("honeycomb", "Honeycomb", "Exciting", 3000, &[]),
    ("glitter", "Glitter", "Exciting", 2500, &["left", "right", "up", "down"]),
    ("vortex", "Vortex", "Exciting", 3000, &["left", "right", "up", "down"]),
    ("shred", "Shred", "Exciting", 2000, &["strips", "particles"]),
    ("switch", "Switch", "Exciting", 1250, &["left", "right"]),
    ("flip", "Flip", "Exciting", 1250, &["left", "right"]),
    ("gallery", "Gallery", "Exciting", 1500, &["left", "right"]),
    ("cube", "Cube", "Exciting", 1250, &["left", "right", "up", "down"]),
    ("doors", "Doors", "Exciting", 1400, &["vertical", "horizontal"]),
    ("box", "Box", "Exciting", 1250, &["left", "right", "up", "down"]),
    ("comb", "Comb", "Exciting", 1000, &["horizontal", "vertical"]),
    ("zoom", "Zoom", "Exciting", 1000, &["in", "out"]),
    ("random", "Random", "Exciting", 2000, &[]),
    ("pan", "Pan", "Dynamic Content", 1000, &["up", "down", "left", "right"]),
    ("ferris", "Ferris Wheel", "Dynamic Content", 2000, &["left", "right"]),
    ("conveyor", "Conveyor", "Dynamic Content", 2000, &["left", "right"]),
    ("rotate", "Rotate", "Dynamic Content", 2000, &["left", "right", "up", "down"]),
    ("window", "Window", "Dynamic Content", 1250, &["vertical", "horizontal"]),
    ("orbit", "Orbit", "Dynamic Content", 2000, &["left", "right", "up", "down"]),
    ("flythrough", "Fly Through", "Dynamic Content", 1000, &["in", "out", "inBounce", "outBounce"]),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnimClass {
    #[default]
    Entrance,
    Emphasis,
    Exit,
    Path,
    Media,
}

impl AnimClass {
    pub fn xml(self) -> &'static str {
        match self {
            AnimClass::Entrance => "entr",
            AnimClass::Emphasis => "emph",
            AnimClass::Exit => "exit",
            AnimClass::Path => "path",
            AnimClass::Media => "mediacall",
        }
    }
    pub fn from_xml(s: &str) -> Self {
        match s {
            "emph" => AnimClass::Emphasis,
            "exit" => AnimClass::Exit,
            "path" => AnimClass::Path,
            "mediacall" => AnimClass::Media,
            _ => AnimClass::Entrance,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnimStart {
    #[default]
    OnClick,
    WithPrevious,
    AfterPrevious,
}

/// Text build: as one object, all at once by paragraph, or by paragraph level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextBuild {
    #[default]
    AsOne,
    ByParagraph,
    ByWord,
    ByLetter,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Animation {
    pub shape: ShapeId,
    /// Entrance, emphasis, exit, motion path or media: written `category`.
    #[serde(rename = "category")]
    pub class: AnimClass,
    /// Effect id from [`ANIMATIONS`] (e.g. `fade`, `fly`, `zoom`, `spin`, `pulse`, `lines`…).
    pub effect: String,
    /// Effect option (direction etc.).
    pub option: String,
    pub start: AnimStart,
    #[serde(rename = "duration")]
    pub duration_ms: u32,
    #[serde(rename = "delay")]
    pub delay_ms: u32,
    /// Repeat count (0/1 = once); `u32::MAX` = until next click, written `"untilNextClick"`.
    #[serde(with = "crate::forms::repeat")]
    pub repeat: u32,
    pub rewind: bool,
    pub text_build: TextBuild,
    /// Paragraph index when the effect animates one paragraph of a text body.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph: Option<u32>,
    /// Motion path in slide-relative units, in SVG path syntax (`M 0 0 L 0.25 0`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Triggered by a click on another shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<ShapeId>,
    /// Emphasis amount: spin degrees, grow/shrink scale (1.5 = 150%), transparency…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    /// The Wheel effect's number of spokes, one of [`WHEEL_SPOKES`] (`None`: one).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spokes: Option<u32>,
    /// Emphasis colour (fill/line/font colour change).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<crate::style::Color>,
    /// The preset id/subtype (`presetID`/`presetSubtype`) a file gave: the .pptx codec's,
    /// carried from a file read to a file written in memory, never stored.
    #[serde(skip)]
    pub preset_id: Option<u32>,
    #[serde(skip)]
    pub preset_subtype: Option<u32>,
    /// What happens after the animation, one of [`AFTER`]: `hide`, or on the next click
    /// `hideOnNextClick` or `dim` (it takes [`Animation::after_color`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The colour `dim` goes to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_color: Option<crate::style::Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<crate::MediaId>,
    pub smooth_start: f64,
    pub smooth_end: f64,
    pub bounce_end: f64,
    pub auto_reverse: bool,
}

impl Default for Animation {
    fn default() -> Self {
        Animation {
            shape: ShapeId(0),
            class: AnimClass::Entrance,
            effect: "fade".into(),
            option: String::new(),
            start: AnimStart::OnClick,
            duration_ms: 500,
            delay_ms: 0,
            repeat: 1,
            rewind: false,
            text_build: TextBuild::AsOne,
            paragraph: None,
            path: None,
            trigger: None,
            amount: None,
            spokes: None,
            color: None,
            preset_id: None,
            preset_subtype: None,
            after: None,
            after_color: None,
            sound: None,
            smooth_start: 0.0,
            smooth_end: 0.0,
            bounce_end: 0.0,
            auto_reverse: false,
        }
    }
}

/// The longest an animation plays (ms), repeats included.
const MAX_LENGTH_MS: f64 = 600_000.0;

impl Animation {
    /// How long it plays (ms) on a shape, or on each of the words or letters its text is built by:
    /// its duration times its repeats (until the next click: once), twice when it plays back.
    pub fn play_ms(&self) -> f64 {
        let once = f64::from(self.duration_ms) * if self.auto_reverse { 2.0 } else { 1.0 };
        let repeats = if self.repeat == u32::MAX { 1.0 } else { f64::from(self.repeat.max(1)) };
        (once * repeats).min(MAX_LENGTH_MS)
    }

    /// How long after a word or letter of a text built by them the next one starts (ms): a tenth of
    /// the effect's time. One that shows at once still takes them one by one.
    pub fn apart_ms(&self) -> f64 {
        if self.duration_ms <= 1 { 50.0 } else { f64::from(self.duration_ms) / 10.0 }
    }
}

/// The words or letters a text plays by when it is built by them, `build` saying which: for each
/// paragraph the one each of its characters is of, and how many there are. Spaces go with what is
/// before them, and each ideograph is a word.
pub fn text_units(text: &crate::text::TextBody, build: TextBuild) -> (Vec<Vec<u32>>, usize) {
    let ideograph = |c: char| matches!(u32::from(c), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x2_0000..=0x3_FFFF);
    let mut count = 0u32;
    let mut of = Vec::with_capacity(text.paragraphs.len());
    for paragraph in &text.paragraphs {
        // A paragraph starts a unit of its own.
        let mut inside = false;
        let text = paragraph.text();
        let chars = text.chars().map(|c| {
            let starts = if c.is_whitespace() {
                inside = false;
                false
            } else if build == TextBuild::ByLetter || ideograph(c) {
                inside = false;
                true
            } else {
                !std::mem::replace(&mut inside, true)
            };
            count += u32::from(starts);
            count.saturating_sub(1)
        });
        of.push(chars.collect());
    }
    (of, count as usize)
}

/// The words [`Animation::after`] takes.
pub const AFTER: [&str; 3] = ["dim", "hide", "hideOnNextClick"];

/// The numbers of spokes the Wheel effects (`wheel`, `wheelOut`) take.
pub const WHEEL_SPOKES: [u32; 5] = [1, 2, 3, 4, 8];

/// Whether `effect` is a Wheel effect, which takes [`Animation::spokes`].
pub fn has_spokes(effect: &str) -> bool {
    matches!(effect, "wheel" | "wheelOut")
}

/// (id, label, class, file preset id, default duration ms, options)
pub static ANIMATIONS: &[(&str, &str, AnimClass, u32, u32, &[&str])] = &[
    ("appear", "Appear", AnimClass::Entrance, 1, 0, &[]),
    ("fade", "Fade", AnimClass::Entrance, 10, 500, &[]),
    ("fly", "Fly In", AnimClass::Entrance, 2, 500, &["bottom", "bottomLeft", "left", "topLeft", "top", "topRight", "right", "bottomRight"]),
    ("float", "Float In", AnimClass::Entrance, 42, 1000, &["up", "down"]),
    ("split", "Split", AnimClass::Entrance, 16, 500, &["horizontalIn", "horizontalOut", "verticalIn", "verticalOut"]),
    ("wipe", "Wipe", AnimClass::Entrance, 22, 500, &["bottom", "left", "top", "right"]),
    ("shape", "Shape", AnimClass::Entrance, 6, 2000, &["circleIn", "circleOut", "boxIn", "boxOut", "diamondIn", "diamondOut", "plusIn", "plusOut"]),
    ("wheel", "Wheel", AnimClass::Entrance, 21, 2000, &[]),
    ("randomBars", "Random Bars", AnimClass::Entrance, 14, 500, &["horizontal", "vertical"]),
    ("grow", "Grow & Turn", AnimClass::Entrance, 31, 500, &[]),
    ("zoom", "Zoom", AnimClass::Entrance, 53, 500, &["in", "out"]),
    ("swivel", "Swivel", AnimClass::Entrance, 45, 2000, &["horizontal", "vertical"]),
    ("bounce", "Bounce", AnimClass::Entrance, 26, 2000, &[]),
    ("blinds", "Blinds", AnimClass::Entrance, 3, 500, &["horizontal", "vertical"]),
    ("box", "Box", AnimClass::Entrance, 4, 500, &["in", "out"]),
    ("checkerboard", "Checkerboard", AnimClass::Entrance, 5, 500, &["across", "down"]),
    ("circle", "Circle", AnimClass::Entrance, 6, 500, &["in", "out"]),
    ("diamond", "Diamond", AnimClass::Entrance, 8, 500, &["in", "out"]),
    ("dissolve", "Dissolve In", AnimClass::Entrance, 9, 500, &[]),
    ("peek", "Peek In", AnimClass::Entrance, 12, 500, &["bottom", "left", "top", "right"]),
    ("strips", "Strips", AnimClass::Entrance, 18, 500, &["upLeft", "upRight", "downLeft", "downRight"]),
    ("expand", "Expand", AnimClass::Entrance, 55, 500, &[]),
    ("rise", "Rise Up", AnimClass::Entrance, 37, 1000, &[]),
    ("spinner", "Spinner", AnimClass::Entrance, 49, 1000, &[]),
    ("plus", "Plus", AnimClass::Entrance, 13, 500, &["in", "out"]),
    ("wedge", "Wedge", AnimClass::Entrance, 20, 500, &[]),
    ("pulse", "Pulse", AnimClass::Emphasis, 26, 500, &[]),
    ("colorPulse", "Color Pulse", AnimClass::Emphasis, 27, 500, &[]),
    ("teeter", "Teeter", AnimClass::Emphasis, 32, 1000, &[]),
    ("spin", "Spin", AnimClass::Emphasis, 8, 2000, &["clockwise", "counterClockwise"]),
    ("growShrink", "Grow/Shrink", AnimClass::Emphasis, 6, 2000, &["both", "horizontal", "vertical"]),
    ("desaturate", "Desaturate", AnimClass::Emphasis, 35, 500, &[]),
    ("darken", "Darken", AnimClass::Emphasis, 25, 500, &[]),
    ("lighten", "Lighten", AnimClass::Emphasis, 30, 500, &[]),
    ("transparency", "Transparency", AnimClass::Emphasis, 9, 500, &[]),
    ("objectColor", "Object Color", AnimClass::Emphasis, 19, 2000, &[]),
    ("complementaryColor", "Complementary Color", AnimClass::Emphasis, 21, 500, &[]),
    ("lineColor", "Line Color", AnimClass::Emphasis, 7, 2000, &[]),
    ("fillColor", "Fill Color", AnimClass::Emphasis, 1, 2000, &[]),
    ("fontColor", "Font Color", AnimClass::Emphasis, 3, 2000, &[]),
    ("underline", "Underline", AnimClass::Emphasis, 18, 500, &[]),
    ("boldFlash", "Bold Flash", AnimClass::Emphasis, 10, 500, &[]),
    ("wave", "Wave", AnimClass::Emphasis, 34, 500, &[]),
    ("disappear", "Disappear", AnimClass::Exit, 1, 0, &[]),
    ("fadeOut", "Fade", AnimClass::Exit, 10, 500, &[]),
    ("flyOut", "Fly Out", AnimClass::Exit, 2, 500, &["bottom", "bottomLeft", "left", "topLeft", "top", "topRight", "right", "bottomRight"]),
    ("floatOut", "Float Out", AnimClass::Exit, 42, 1000, &["up", "down"]),
    ("splitOut", "Split", AnimClass::Exit, 16, 500, &["horizontalIn", "horizontalOut", "verticalIn", "verticalOut"]),
    ("wipeOut", "Wipe", AnimClass::Exit, 22, 500, &["bottom", "left", "top", "right"]),
    ("shapeOut", "Shape", AnimClass::Exit, 6, 2000, &["circleIn", "circleOut"]),
    ("wheelOut", "Wheel", AnimClass::Exit, 21, 2000, &[]),
    ("randomBarsOut", "Random Bars", AnimClass::Exit, 14, 500, &["horizontal", "vertical"]),
    ("shrinkTurn", "Shrink & Turn", AnimClass::Exit, 31, 500, &[]),
    ("zoomOut", "Zoom", AnimClass::Exit, 53, 500, &["in", "out"]),
    ("swivelOut", "Swivel", AnimClass::Exit, 45, 2000, &["horizontal", "vertical"]),
    ("bounceOut", "Bounce", AnimClass::Exit, 26, 2000, &[]),
    ("dissolveOut", "Dissolve Out", AnimClass::Exit, 9, 500, &[]),
    ("blindsOut", "Blinds", AnimClass::Exit, 3, 500, &["horizontal", "vertical"]),
    ("boxOut", "Box", AnimClass::Exit, 4, 500, &["in", "out"]),
    ("checkerboardOut", "Checkerboard", AnimClass::Exit, 5, 500, &["across", "down"]),
    ("circleOut", "Circle", AnimClass::Exit, 6, 500, &["in", "out"]),
    ("diamondOut", "Diamond", AnimClass::Exit, 8, 500, &["in", "out"]),
    ("plusOut", "Plus", AnimClass::Exit, 13, 500, &["in", "out"]),
    ("peekOut", "Peek Out", AnimClass::Exit, 12, 500, &["bottom", "left", "top", "right"]),
    ("stripsOut", "Strips", AnimClass::Exit, 18, 500, &["upLeft", "upRight", "downLeft", "downRight"]),
    ("wedgeOut", "Wedge", AnimClass::Exit, 20, 500, &[]),
    ("contract", "Contract", AnimClass::Exit, 55, 500, &[]),
    ("sinkDown", "Sink Down", AnimClass::Exit, 37, 1000, &[]),
    ("spinnerOut", "Spinner", AnimClass::Exit, 49, 1000, &[]),
    ("lines", "Lines", AnimClass::Path, 64, 2000, &["down", "up", "right", "left"]),
    ("arcs", "Arcs", AnimClass::Path, 37, 2000, &["down", "up", "right", "left"]),
    ("turns", "Turns", AnimClass::Path, 43, 2000, &["down", "up", "right", "left"]),
    (
        "shapes",
        "Shapes",
        AnimClass::Path,
        1,
        2000,
        &["circle", "diamond", "hexagon", "triangle", "square", "trapezoid", "octagon", "parallelogram", "pentagon"],
    ),
    ("loops", "Loops", AnimClass::Path, 61, 2000, &[]),
    ("customPath", "Custom Path", AnimClass::Path, 0, 2000, &[]),
    ("play", "Play", AnimClass::Media, 1, 0, &[]),
    ("pause", "Pause", AnimClass::Media, 2, 0, &[]),
    ("stop", "Stop", AnimClass::Media, 3, 0, &[]),
];

pub fn animation_info(effect: &str, class: AnimClass) -> Option<&'static (&'static str, &'static str, AnimClass, u32, u32, &'static [&'static str])> {
    ANIMATIONS.iter().find(|a| a.0 == effect && a.2 == class).or_else(|| ANIMATIONS.iter().find(|a| a.0 == effect))
}

/// The entrance an exit effect plays backwards (an entrance is its own).
pub fn entrance_of(effect: &str) -> &str {
    match effect {
        "disappear" => "appear",
        "shrinkTurn" => "grow",
        "contract" => "expand",
        "sinkDown" => "rise",
        other => other.strip_suffix("Out").unwrap_or(other),
    }
}

/// Whether `effect` recolours what it plays on, towards [`Animation::color`].
pub fn has_color(effect: &str) -> bool {
    matches!(effect, "colorPulse" | "objectColor" | "fillColor" | "lineColor" | "fontColor")
}

/// The `shapes` motion path for `option`: a round trip along the figure's outline, from the middle of
/// its top.
fn figure_path(option: &str) -> String {
    // The corners after the top's middle, as parts of the figure's half width and its height.
    let corners: &[(f64, f64)] = match option {
        "diamond" => &[(1.0, 0.5), (0.0, 1.0), (-1.0, 0.5)],
        "hexagon" => &[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (-0.5, 1.0), (-1.0, 0.5), (-0.5, 0.0)],
        "triangle" => &[(1.0, 1.0), (-1.0, 1.0)],
        "square" => &[(1.0, 0.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, 0.0)],
        "trapezoid" => &[(0.5, 0.0), (1.0, 1.0), (-1.0, 1.0), (-0.5, 0.0)],
        "octagon" => &[(0.4, 0.0), (1.0, 0.3), (1.0, 0.7), (0.4, 1.0), (-0.4, 1.0), (-1.0, 0.7), (-1.0, 0.3), (-0.4, 0.0)],
        "parallelogram" => &[(1.0, 0.0), (0.5, 1.0), (-1.0, 1.0), (-0.5, 0.0)],
        "pentagon" => &[(1.0, 0.38), (0.62, 1.0), (-0.62, 1.0), (-1.0, 0.38)],
        _ => return "M 0 0 C 0.1 0 0.1 0.15 0 0.15 C -0.1 0.15 -0.1 0 0 0 Z".into(),
    };
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let lines: String = corners.iter().map(|(x, y)| format!(" L {} {}", round(x * 0.075), round(y * 0.15))).collect();
    format!("M 0 0{lines} Z")
}

/// Default motion paths, in slide-fraction units relative to the shape's position.
pub fn default_path(effect: &str, option: &str) -> String {
    let (dx, dy) = match option {
        "up" => (0.0, -0.25),
        "right" => (0.25, 0.0),
        "left" => (-0.25, 0.0),
        _ => (0.0, 0.25),
    };
    match effect {
        "arcs" => format!("M 0 0 C {} {} {} {} {dx} {dy}", dx * 0.1 + dy * 0.5, dy * 0.1 - dx * 0.5, dx * 0.9 + dy * 0.5, dy * 0.9 - dx * 0.5),
        "turns" => {
            // Across first, then a rounded quarter turn into the option's direction: down and up
            // set off to the right, right and left set off downward.
            let (fx, fy) = if dx == 0.0 { (0.25, 0.0) } else { (0.0, 0.25) };
            let k = 0.5 + 0.5 * 0.5523;
            format!(
                "M 0 0 L {} {} C {} {} {} {} {} {} L {} {}",
                fx * 0.5,
                fy * 0.5,
                fx * k,
                fy * k,
                fx + dx * (1.0 - k),
                fy + dy * (1.0 - k),
                fx + dx * 0.5,
                fy + dy * 0.5,
                fx + dx,
                fy + dy
            )
        }
        "shapes" => figure_path(option),
        "loops" => "M 0 0 C 0.1 -0.1 0.2 0.1 0.1 0.1 C 0 0.1 0.1 -0.1 0.25 0".into(),
        _ => format!("M 0 0 L {dx} {dy}"),
    }
}
