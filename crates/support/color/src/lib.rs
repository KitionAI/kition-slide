//! Kition Slide colour maths: sRGB colours with alpha as the renderer draws them, HSL, and the
//! DrawingML colour transforms (tint, shade, luminance modulation/offset…) applied to the
//! colours the slides store. A stored colour is kition-office-core's
//! [`Color`](kition_kdm::color::Color) (re-exported here with the theme slot and the
//! colour scheme it resolves against); this crate only computes with them.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub use kition_kdm::color::{Color, ColorBase, ColorMod, Rgb, SchemeSlot, preset_rgb};
pub use kition_office_core::stored::{ColorMap, ColorScheme};
use serde::{Deserialize, Serialize};

/// An sRGB colour with straight alpha, components 0–255: what the renderer paints with. A stored
/// colour is a [`Color`]; [`resolve`] turns one into this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Default for Rgba {
    fn default() -> Self {
        Rgba::BLACK
    }
}

impl Rgba {
    pub const BLACK: Rgba = Rgba::rgb(0, 0, 0);
    pub const WHITE: Rgba = Rgba::rgb(255, 255, 255);
    pub const TRANSPARENT: Rgba = Rgba { r: 0, g: 0, b: 0, a: 0 };

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Rgba { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Rgba { r, g, b, a }
    }
    /// `RRGGBB` or `#RRGGBB` (also `RRGGBBAA`).
    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if !s.is_ascii() {
            return None;
        }
        let byte = |i: usize| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
        match s.len() {
            6 => Some(Rgba::rgb(byte(0)?, byte(2)?, byte(4)?)),
            8 => Some(Rgba::rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            3 => {
                let n = |i: usize| s.get(i..i + 1).and_then(|h| u8::from_str_radix(h, 16).ok()).map(|v| v * 17);
                Some(Rgba::rgb(n(0)?, n(1)?, n(2)?))
            }
            _ => None,
        }
    }
    /// `RRGGBB` uppercase (no alpha).
    pub fn hex(&self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
    /// The colour without its alpha, as a stored colour's `#RRGGBB`.
    pub const fn to_rgb(self) -> Rgb {
        Rgb(self.r, self.g, self.b)
    }
    pub fn with_alpha(self, a: u8) -> Self {
        Rgba { a, ..self }
    }
    pub fn to_f32(self) -> [f32; 4] {
        [self.r as f32 / 255.0, self.g as f32 / 255.0, self.b as f32 / 255.0, self.a as f32 / 255.0]
    }
    pub fn from_f64(r: f64, g: f64, b: f64, a: f64) -> Self {
        let c = |v: f64| if v.is_finite() { (v.clamp(0.0, 1.0) * 255.0).round() as u8 } else { 0 };
        Rgba { r: c(r), g: c(g), b: c(b), a: c(a) }
    }
    /// Relative luminance (WCAG), 0–1.
    pub fn luminance(self) -> f64 {
        let lin = |c: u8| {
            let v = c as f64 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }
    /// WCAG contrast ratio between two colours (1–21).
    pub fn contrast(self, other: Rgba) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
    pub fn to_hsl(self) -> (f64, f64, f64) {
        let r = self.r as f64 / 255.0;
        let g = self.g as f64 / 255.0;
        let b = self.b as f64 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) / 2.0;
        if (max - min).abs() < 1e-12 {
            return (0.0, 0.0, l);
        }
        let d = max - min;
        let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        let h = if (max - r).abs() < 1e-12 {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if (max - g).abs() < 1e-12 {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h * 60.0, s, l)
    }
    pub fn from_hsl(h: f64, s: f64, l: f64, a: u8) -> Self {
        let h = ((h % 360.0) + 360.0) % 360.0 / 360.0;
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);
        if s == 0.0 {
            return Rgba::from_f64(l, l, l, a as f64 / 255.0);
        }
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let f = |t: f64| {
            let t = if t < 0.0 {
                t + 1.0
            } else if t > 1.0 {
                t - 1.0
            } else {
                t
            };
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        Rgba::from_f64(f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0), a as f64 / 255.0)
    }
    /// Linear interpolation (straight alpha).
    pub fn lerp(self, o: Rgba, t: f64) -> Rgba {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        let m = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round().clamp(0.0, 255.0) as u8;
        Rgba { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
}

impl From<Rgb> for Rgba {
    fn from(c: Rgb) -> Rgba {
        Rgba::rgb(c.0, c.1, c.2)
    }
}

impl From<Rgba> for Rgb {
    fn from(c: Rgba) -> Rgb {
        c.to_rgb()
    }
}

/// A stored colour for a painted one: its `#RRGGBB`, and its alpha as the colour's `alpha` when
/// it is not opaque.
impl From<Rgba> for Color {
    fn from(c: Rgba) -> Color {
        let color = Color::rgb(c.to_rgb());
        if c.a == 255 { color } else { color.with_alpha(f64::from(c.a) / 255.0) }
    }
}

// Every use of kition-office-core's `ColorMod` constructors and amounts is in the functions
// below, so the rest of the kit names transforms by their DrawingML name and amount only.

/// The transform `name` (`lumMod`, `tint`, `hueOff`…) of `amount`, a fraction (0.75 for 75%) or
/// degrees for `hue` and `hueOff` (ignored for `comp`, `inv`, `gray`, `gamma`, `invGamma`), put on
/// the file's grid. Callers pass the names the colour picker and the built-in themes use; an
/// unknown name or an amount out of the transform's range gives the identity `lumMod` of 1.
pub fn transform(name: &str, amount: f64) -> ColorMod {
    ColorMod::from_drawingml(name, Some(amount)).or_else(|_| ColorMod::from_drawingml(name, None)).unwrap_or_else(|_| identity())
}

/// A transform's amount: a fraction, degrees for `hue` and `hueOff`; `None` for the transforms
/// without one.
pub fn transform_amount(t: &ColorMod) -> Option<f64> {
    t.amount()
}

/// The transform DrawingML writes as element `name` with value `units` (1/1000 percent; 1/60,000
/// degree for `hue` and `hueOff`); `None` for a name that is not a transform, and for `alpha`,
/// which is a colour's opacity.
pub fn transform_from_units(name: &str, units: Option<i32>) -> Option<ColorMod> {
    ColorMod::from_units(name, units.unwrap_or(0))
}

/// The value DrawingML writes for a transform (1/1000 percent; 1/60,000 degree for `hue` and
/// `hueOff`); `None` for the transforms without one.
pub fn transform_units(t: &ColorMod) -> Option<i32> {
    t.units()
}

/// A transform that leaves a colour as it is.
fn identity() -> ColorMod {
    ColorMod::from_units("lumMod", 100_000).unwrap_or(ColorMod::Gray)
}

/// The shapes of a scheme slot the renderer needs that the shared scheme does not answer
/// directly: the colour a slot paints with before a colour map (the mapped aliases name the
/// colour they stand for by default, `phClr` accent 1), and the slot's picker label.
pub trait SchemeExt {
    /// The colour of `slot`: `tx1`/`bg1`/`tx2`/`bg2` as `dk1`/`lt1`/`dk2`/`lt2` (a master's colour map
    /// is applied by [`map_scheme`]), `phClr` as accent 1.
    fn rgba(&self, slot: SchemeSlot) -> Rgba;
    /// Sets one of the twelve scheme colours (the alias slots set what they stand for).
    fn set_rgba(&mut self, slot: SchemeSlot, c: Rgba);
    /// The twelve colours in scheme order (`dk1` … `folHlink`).
    fn colors(&self) -> [Rgb; 12];
}

fn unaliased(slot: SchemeSlot) -> SchemeSlot {
    match slot {
        SchemeSlot::Text1 => SchemeSlot::Dark1,
        SchemeSlot::Background1 => SchemeSlot::Light1,
        SchemeSlot::Text2 => SchemeSlot::Dark2,
        SchemeSlot::Background2 => SchemeSlot::Light2,
        SchemeSlot::Placeholder => SchemeSlot::Accent1,
        other => other,
    }
}

impl SchemeExt for ColorScheme {
    fn rgba(&self, slot: SchemeSlot) -> Rgba {
        match self.get(unaliased(slot)) {
            // A scheme colour does not refer to the scheme: one that names a slot shows as the
            // default scheme's colour of that slot, and the application's colour as the default
            // scheme's dark 1.
            Some(Color { base: ColorBase::Theme(_), .. }) | None => {
                ColorScheme::default().get(unaliased(slot)).map_or(Rgba::BLACK, |c| resolve(c, &ColorScheme::default(), None))
            }
            Some(c) => resolve(c, &ColorScheme::default(), None),
        }
    }
    fn set_rgba(&mut self, slot: SchemeSlot, c: Rgba) {
        self.set(unaliased(slot), Color::from(c));
    }
    fn colors(&self) -> [Rgb; 12] {
        SchemeSlot::SCHEME.map(|slot| self.rgba(slot).to_rgb())
    }
}

/// A colour scheme named `name` with the twelve colours `colors` in scheme order.
pub fn scheme(name: &str, colors: [Rgb; 12]) -> ColorScheme {
    let mut s = ColorScheme { name: name.into(), ..ColorScheme::default() };
    for (slot, c) in SchemeSlot::SCHEME.into_iter().zip(colors) {
        s.set(slot, Color::rgb(c));
    }
    s
}

/// `scheme` as a master with colour map `map` shows it: each of `dk1`, `lt1`, `dk2`, `lt2` holds the
/// colour its alias (`tx1`, `bg1`, `tx2`, `bg2`) stands for under the map, so [`SchemeExt::rgba`]
/// answers the mapped colour for the aliases.
pub fn map_scheme(scheme: &ColorScheme, map: &ColorMap) -> ColorScheme {
    let mut s = scheme.clone();
    if map.is_default() {
        return s;
    }
    for (alias, slot) in [
        (SchemeSlot::Background1, SchemeSlot::Light1),
        (SchemeSlot::Text1, SchemeSlot::Dark1),
        (SchemeSlot::Background2, SchemeSlot::Light2),
        (SchemeSlot::Text2, SchemeSlot::Dark2),
    ] {
        if let Some(c) = scheme.get(map.map(alias)) {
            s.set(slot, c.clone());
        }
    }
    s
}

/// The label of a slot in the colour picker.
pub fn slot_label(slot: SchemeSlot) -> &'static str {
    match slot {
        SchemeSlot::Dark1 | SchemeSlot::Text1 => "Text/Background - Dark 1",
        SchemeSlot::Light1 | SchemeSlot::Background1 => "Text/Background - Light 1",
        SchemeSlot::Dark2 | SchemeSlot::Text2 => "Text/Background - Dark 2",
        SchemeSlot::Light2 | SchemeSlot::Background2 => "Text/Background - Light 2",
        SchemeSlot::Accent1 => "Accent 1",
        SchemeSlot::Accent2 => "Accent 2",
        SchemeSlot::Accent3 => "Accent 3",
        SchemeSlot::Accent4 => "Accent 4",
        SchemeSlot::Accent5 => "Accent 5",
        SchemeSlot::Accent6 => "Accent 6",
        SchemeSlot::Hyperlink => "Hyperlink",
        SchemeSlot::FollowedHyperlink => "Followed Hyperlink",
        SchemeSlot::Placeholder => "Placeholder colour",
    }
}

/// A preset colour name's value (`prstClr`), for the names kition-office-core knows.
pub fn preset(name: &str) -> Option<Rgba> {
    preset_rgb(name).map(Rgba::from)
}

/// The colour `c` paints with against `scheme` (see [`SchemeExt::rgba`]); `ph` substitutes `phClr`
/// (a style matrix entry's colour): its base, then its opacity, then its transforms in order.
pub fn resolve(c: &Color, scheme: &ColorScheme, ph: Option<Rgba>) -> Rgba {
    let base = match &c.base {
        ColorBase::Rgb(rgb) => Rgba::from(*rgb),
        ColorBase::RgbFloat(rgb) => Rgba::from(Rgb::from_float(*rgb)),
        ColorBase::Gray(level) => Rgba::from(Rgb::from_float([*level; 3])),
        ColorBase::Theme(SchemeSlot::Placeholder) => ph.unwrap_or_else(|| scheme.rgba(SchemeSlot::Accent1)),
        ColorBase::Theme(slot) => scheme.rgba(*slot),
        ColorBase::Preset(name) => preset(name).unwrap_or(Rgba::BLACK),
        ColorBase::System { last, .. } => Rgba::from(*last),
        // The application's colour: the theme's dark text colour.
        ColorBase::Auto => scheme.rgba(SchemeSlot::Dark1),
        // Bases a slide never stores but the shared colour has: drawn as their plain sRGB value.
        ColorBase::Cmyk([c, m, y, k]) => {
            let ch = |v: f64| unit_byte((1.0 - v.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0)));
            Rgba::rgb(ch(*c), ch(*m), ch(*y))
        }
        ColorBase::Lab(lab) => lab_rgba(*lab),
        ColorBase::Spot { fallback, .. } => resolve(fallback, scheme, ph),
        ColorBase::Index(_) | ColorBase::ByLayer | ColorBase::ByBlock => scheme.rgba(SchemeSlot::Dark1),
    };
    let base = match c.alpha {
        Some(a) => base.with_alpha(alpha_byte(a)),
        None => base,
    };
    apply(base, &c.mods)
}

/// A 0–1 channel as a byte.
fn unit_byte(v: f64) -> u8 {
    if v.is_finite() { (v.clamp(0.0, 1.0) * 255.0).round() as u8 } else { 0 }
}

/// A CIE L*a*b* (D50) colour in sRGB (Bradford-adapted to D65), out-of-gamut values clipped.
fn lab_rgba([l, a, b]: [f64; 3]) -> Rgba {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let f = |t: f64| if t > 6.0 / 29.0 { t * t * t } else { 3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0) };
    let (x, y, z) = (0.964_22 * f(fx), f(fy), 0.825_21 * f(fz));
    let lin = [
        3.134_585_4 * x - 1.617_385_6 * y - 0.490_654_4 * z,
        -0.978_795_6 * x + 1.916_254_1 * y + 0.033_442_9 * z,
        0.071_955_7 * x - 0.228_976_6 * y + 1.405_386_2 * z,
    ];
    let gamma = |c: f64| if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.max(0.0).powf(1.0 / 2.4) - 0.055 };
    Rgba::rgb(unit_byte(gamma(lin[0])), unit_byte(gamma(lin[1])), unit_byte(gamma(lin[2])))
}

/// An opacity (0–1) as an alpha byte.
pub fn alpha_byte(a: f64) -> u8 {
    if a.is_finite() { (a.clamp(0.0, 1.0) * 255.0).round() as u8 } else { 255 }
}

/// Apply transforms to a base colour.
pub fn apply(base: Rgba, transforms: &[ColorMod]) -> Rgba {
    let mut c = base;
    for t in transforms {
        c = apply_one(c, t);
    }
    c
}

/// A transform's amount, finite (a hostile file's value never reaches the maths as NaN).
fn amount(t: &ColorMod) -> f64 {
    let v = transform_amount(t).unwrap_or(0.0);
    if v.is_finite() { v } else { 0.0 }
}

fn apply_one(c: Rgba, t: &ColorMod) -> Rgba {
    let v = amount(t);
    match t.name() {
        // tint: towards white by (1 - value); shade: towards black by (1 - value). DrawingML applies
        // these in linear light, which keeps mid-tones from washing out.
        "tint" => {
            let k = v.clamp(0.0, 1.0);
            map_linear(c, |x| x * k + (1.0 - k))
        }
        "shade" => {
            let k = v.clamp(0.0, 1.0);
            map_linear(c, |x| x * k)
        }
        "lumMod" => {
            let (h, s, l) = c.to_hsl();
            Rgba::from_hsl(h, s, l * v, c.a)
        }
        "lumOff" => {
            let (h, s, l) = c.to_hsl();
            Rgba::from_hsl(h, s, l + v, c.a)
        }
        "satMod" => {
            let (h, s, l) = c.to_hsl();
            Rgba::from_hsl(h, s * v, l, c.a)
        }
        "satOff" => {
            let (h, s, l) = c.to_hsl();
            Rgba::from_hsl(h, s + v, l, c.a)
        }
        "hueMod" => {
            let (h, s, l) = c.to_hsl();
            Rgba::from_hsl(h * v, s, l, c.a)
        }
        "hueOff" => {
            let (h, s, l) = c.to_hsl();
            Rgba::from_hsl(h + v, s, l, c.a)
        }
        "alphaMod" => c.with_alpha((c.a as f64 * v).round().clamp(0.0, 255.0) as u8),
        "alphaOff" => c.with_alpha((c.a as f64 + v * 255.0).round().clamp(0.0, 255.0) as u8),
        "comp" => {
            let (h, s, l) = c.to_hsl();
            Rgba::from_hsl(h + 180.0, s, l, c.a)
        }
        "inv" => Rgba { r: 255 - c.r, g: 255 - c.g, b: 255 - c.b, a: c.a },
        "gray" => {
            let y = (0.299 * c.r as f64 + 0.587 * c.g as f64 + 0.114 * c.b as f64).round().clamp(0.0, 255.0) as u8;
            Rgba { r: y, g: y, b: y, a: c.a }
        }
        "redMod" => Rgba { r: channel(c.r as f64 * v), ..c },
        "greenMod" => Rgba { g: channel(c.g as f64 * v), ..c },
        "blueMod" => Rgba { b: channel(c.b as f64 * v), ..c },
        "redOff" => Rgba { r: channel(c.r as f64 + v * 255.0), ..c },
        "greenOff" => Rgba { g: channel(c.g as f64 + v * 255.0), ..c },
        "blueOff" => Rgba { b: channel(c.b as f64 + v * 255.0), ..c },
        "red" => Rgba { r: channel(v * 255.0), ..c },
        "green" => Rgba { g: channel(v * 255.0), ..c },
        "blue" => Rgba { b: channel(v * 255.0), ..c },
        "hue" => {
            let (_, s, l) = c.to_hsl();
            Rgba::from_hsl(v, s, l, c.a)
        }
        "sat" => {
            let (h, _, l) = c.to_hsl();
            Rgba::from_hsl(h, v, l, c.a)
        }
        "lum" => {
            let (h, s, _) = c.to_hsl();
            Rgba::from_hsl(h, s, v, c.a)
        }
        _ => c,
    }
}

/// A channel value, rounded and clamped to 0–255.
fn channel(v: f64) -> u8 {
    if v.is_finite() { v.round().clamp(0.0, 255.0) as u8 } else { 0 }
}

fn to_lin(v: u8) -> f64 {
    let v = v as f64 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn from_lin(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}
fn map_linear(c: Rgba, f: impl Fn(f64) -> f64) -> Rgba {
    Rgba::from_f64(from_lin(f(to_lin(c.r))), from_lin(f(to_lin(c.g))), from_lin(f(to_lin(c.b))), c.a as f64 / 255.0)
}

/// The colour-picker grid shown under each theme colour: lighter 80/60/40%, darker 25/50%
/// (for dark colours: lighter 90/75/50/25/10%).
pub fn theme_variants(c: Rgba) -> [(Vec<ColorMod>, &'static str); 5] {
    let lum = |m: f64| transform("lumMod", m);
    let off = |o: f64| transform("lumOff", o);
    let (_, _, l) = c.to_hsl();
    if l < 0.2 {
        [
            (vec![lum(0.1), off(0.9)], "Lighter 90%"),
            (vec![lum(0.25), off(0.75)], "Lighter 75%"),
            (vec![lum(0.5), off(0.5)], "Lighter 50%"),
            (vec![lum(0.75), off(0.25)], "Lighter 25%"),
            (vec![lum(0.9), off(0.1)], "Lighter 10%"),
        ]
    } else if l > 0.8 {
        [
            (vec![lum(0.95)], "Darker 5%"),
            (vec![lum(0.85)], "Darker 15%"),
            (vec![lum(0.75)], "Darker 25%"),
            (vec![lum(0.65)], "Darker 35%"),
            (vec![lum(0.5)], "Darker 50%"),
        ]
    } else {
        [
            (vec![lum(0.2), off(0.8)], "Lighter 80%"),
            (vec![lum(0.4), off(0.6)], "Lighter 60%"),
            (vec![lum(0.6), off(0.4)], "Lighter 40%"),
            (vec![lum(0.75)], "Darker 25%"),
            (vec![lum(0.5)], "Darker 50%"),
        ]
    }
}

/// Standard colours row of the colour picker.
pub const STANDARD_COLORS: [(Rgba, &str); 10] = [
    (Rgba::rgb(0xC0, 0x00, 0x00), "Dark Red"),
    (Rgba::rgb(0xFF, 0x00, 0x00), "Red"),
    (Rgba::rgb(0xFF, 0xC0, 0x00), "Orange"),
    (Rgba::rgb(0xFF, 0xFF, 0x00), "Yellow"),
    (Rgba::rgb(0x92, 0xD0, 0x50), "Light Green"),
    (Rgba::rgb(0x00, 0xB0, 0x50), "Green"),
    (Rgba::rgb(0x00, 0xB0, 0xF0), "Light Blue"),
    (Rgba::rgb(0x00, 0x70, 0xC0), "Blue"),
    (Rgba::rgb(0x00, 0x20, 0x60), "Dark Blue"),
    (Rgba::rgb(0x70, 0x30, 0xA0), "Purple"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        assert_eq!(Rgba::from_hex("#156082"), Some(Rgba::rgb(0x15, 0x60, 0x82)));
        assert_eq!(Rgba::rgb(0x15, 0x60, 0x82).hex(), "156082");
        assert_eq!(Rgba::from_hex("fff"), Some(Rgba::WHITE));
        assert_eq!(Rgba::from_hex("zz0000"), None);
        assert_eq!(Rgba::from_hex("ééé"), None);
        assert_eq!(Rgba::from_hex(""), None);
    }

    #[test]
    fn hsl_roundtrip() {
        for c in [Rgba::rgb(10, 200, 30), Rgba::rgb(255, 0, 0), Rgba::rgb(128, 128, 128), Rgba::rgb(21, 96, 130)] {
            let (h, s, l) = c.to_hsl();
            let d = Rgba::from_hsl(h, s, l, 255);
            assert!(
                (d.r as i32 - c.r as i32).abs() <= 1 && (d.g as i32 - c.g as i32).abs() <= 1 && (d.b as i32 - c.b as i32).abs() <= 1,
                "{c:?} {d:?}"
            );
        }
    }

    #[test]
    fn transforms() {
        let c = Rgba::rgb(0x40, 0x80, 0xC0);
        let scheme = ColorScheme::default();
        assert_eq!(resolve(&Color::rgb(c.to_rgb()).with_alpha(0.5), &scheme, None).a, 128);
        let lighter = apply(c, &[transform("lumMod", 0.2), transform("lumOff", 0.8)]);
        assert!(lighter.luminance() > c.luminance());
        let darker = apply(c, &[transform("lumMod", 0.5)]);
        assert!(darker.luminance() < c.luminance());
        assert_eq!(apply(Rgba::WHITE, &[transform("shade", 0.0)]), Rgba::BLACK);
        assert_eq!(apply(Rgba::BLACK, &[transform("tint", 0.0)]), Rgba::WHITE);
        assert_eq!(apply(c, &[transform("inv", 0.0)]), Rgba::rgb(0xBF, 0x7F, 0x3F));
        // hostile values never panic
        let _ = apply(c, &[transform("lumMod", f64::MAX), transform("hueOff", f64::MIN), transform("alphaMod", f64::NAN)]);
        // Transforms DrawingML writes in its own units read as the stored amounts.
        assert_eq!(transform_from_units("lumMod", Some(75_000)), Some(transform("lumMod", 0.75)));
        assert_eq!(transform_units(&transform("hueOff", -30.0)), Some(-1_800_000));
        assert_eq!(transform_from_units("alpha", Some(50_000)), None);
    }

    #[test]
    fn contrast_ratio() {
        assert!((Rgba::BLACK.contrast(Rgba::WHITE) - 21.0).abs() < 0.01);
        assert!((Rgba::WHITE.contrast(Rgba::WHITE) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn scheme_slots() {
        let mut s = scheme("t", [Rgb(0, 0, 0); 12]);
        s.set_rgba(SchemeSlot::Accent3, Rgba::WHITE);
        assert_eq!(s.rgba(SchemeSlot::Accent3), Rgba::WHITE);
        assert_eq!(s.rgba(SchemeSlot::Text1), Rgba::BLACK);
        for slot in SchemeSlot::SCHEME {
            assert_eq!(SchemeSlot::parse(slot.name()), Some(slot));
        }
    }

    #[test]
    fn a_translucent_paint_is_stored_with_its_alpha() {
        assert_eq!(Color::from(Rgba::rgb(1, 2, 3)), Color::rgb(Rgb(1, 2, 3)));
        assert_eq!(Color::from(Rgba::rgba(1, 2, 3, 0)).alpha, Some(0.0));
    }
}
