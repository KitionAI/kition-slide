//! Themes: kition-office-core's stored `Theme` (colour scheme, font scheme, format scheme) and
//! Slide's built-in ones.

pub use kition_office_core::stored::{ColorMap, ColorScheme, FontScheme, FontSet, FormatScheme, ScriptFont, Theme};
use kition_slide_color::{Rgb, SchemeSlot};

use crate::style::{Color, Effects, Fill, Gradient, GradientStop, Line, RectAlign, Shadow, tx};

/// The theme a new presentation starts with: the first built-in theme.
pub fn default_theme() -> Theme {
    builtin_themes().into_iter().next().unwrap_or_default()
}

/// Resolve a theme font reference (`+mj-lt`, `+mn-ea`…) to a family name.
pub fn theme_font(theme: &Theme, name: &str) -> String {
    match name {
        "+mj-lt" => theme.fonts.major.latin.clone(),
        "+mn-lt" => theme.fonts.minor.latin.clone(),
        "+mj-ea" => theme.fonts.major.east_asian.clone(),
        "+mn-ea" => theme.fonts.minor.east_asian.clone(),
        "+mj-cs" => theme.fonts.major.complex_script.clone(),
        "+mn-cs" => theme.fonts.minor.complex_script.clone(),
        other => other.to_string(),
    }
}

fn hex(s: &str) -> Rgb {
    Rgb::parse(s).unwrap_or(Rgb(0, 0, 0))
}

fn scheme(name: &str, c: [&str; 12]) -> ColorScheme {
    kition_slide_color::scheme(name, c.map(hex))
}

fn ph() -> Color {
    Color::theme(SchemeSlot::Placeholder)
}

/// Our default format scheme: flat solid fills, a soft gradient, and a gentle shadow for "intense".
pub fn default_format() -> FormatScheme {
    let grad = |a: f64, b: f64| {
        Fill::Gradient(Gradient::linear(
            vec![
                GradientStop { pos: 0.0, color: ph().with(tx("lumMod", a)).with(tx("satMod", 1.03)) },
                GradientStop { pos: 1.0, color: ph().with(tx("lumMod", b)) },
            ],
            90.0,
        ))
    };
    FormatScheme {
        name: "Kition Slide".into(),
        fills: vec![Fill::solid(ph()), grad(1.1, 0.92), grad(1.05, 0.8)],
        lines: vec![Line::solid(ph(), 0.75), Line::solid(ph(), 1.0), Line::solid(ph(), 1.5)],
        effects: vec![
            Effects::default(),
            Effects::default(),
            Effects {
                shadow: Some(Shadow {
                    blur: 6.0,
                    distance: 3.0,
                    angle: 90.0,
                    align: Some(RectAlign::Top),
                    rotate_with_shape: false,
                    ..Shadow::new(Color::rgb(Rgb(0, 0, 0)).with_alpha(0.4))
                }),
                ..Default::default()
            },
        ],
        bg_fills: vec![Fill::solid(ph()), Fill::solid(ph().with(tx("tint", 0.95)).with(tx("satMod", 1.7))), grad(1.02, 0.85)],
    }
}

/// Our original built-in themes (shown in Design ▸ Themes). Colours and names are our own. Their fonts
/// are the kit's own (`resources.lock.json`), so a deck looks the same on every computer.
pub fn builtin_themes() -> Vec<Theme> {
    let t = |name: &str, colors: ColorScheme, major: &str, minor: &str| Theme {
        name: name.into(),
        colors,
        fonts: FontScheme {
            name: name.into(),
            major: FontSet { latin: major.into(), ..Default::default() },
            minor: FontSet { latin: minor.into(), ..Default::default() },
        },
        format: default_format(),
        raw_extra: None,
    };
    vec![
        t(
            "Kition Slide",
            scheme(
                "Kition Slide",
                ["000000", "FFFFFF", "1E2B3C", "EDEBE7", "2E6FD8", "F26B1D", "2EA36F", "8A5CD8", "D83F6B", "E3B21C", "2E6FD8", "7A5BA6"],
            ),
            "Inter",
            "Inter",
        ),
        t(
            "Soundings",
            scheme(
                "Soundings",
                ["14262E", "F6F4EC", "203841", "B6CBD0", "73DEB3", "40606A", "BCD0D0", "F1BA7A", "77AADA", "C397C2", "73DEB3", "C397C2"],
            ),
            "Inter",
            "Inter",
        ),
        t(
            "Linen",
            scheme("Linen", ["262F2C", "FAF7EE", "465951", "F0ECE0", "176B50", "C8C7B8", "495D53", "894B32", "405A79", "843F58", "176B50", "843F58"]),
            "Caladea",
            "Inter",
        ),
        t(
            "Harbor",
            scheme(
                "Harbor",
                ["0B1F2A", "FFFFFF", "12384D", "E4EEF2", "1B7FA6", "36B3A8", "F2C14E", "F78154", "5D576B", "8AA29E", "1B7FA6", "5D576B"],
            ),
            "Lora",
            "Inter",
        ),
        t(
            "Ember",
            scheme("Ember", ["1A1A1A", "FFFCF7", "3D2B1F", "F6EDE3", "D9480F", "F59F00", "A61E4D", "5C940D", "1971C2", "862E9C", "D9480F", "862E9C"]),
            "Bricolage Grotesque",
            "Carlito",
        ),
        t(
            "Meadow",
            scheme(
                "Meadow",
                ["14281D", "FFFFFF", "2D4A37", "EEF5EE", "4C9A2A", "A4C639", "2F6F4E", "E9B44C", "9B2915", "50A2A7", "2F6F4E", "9B2915"],
            ),
            "Caladea",
            "Inter",
        ),
        t(
            "Nocturne",
            scheme(
                "Nocturne",
                ["121826", "FFFFFF", "1E2638", "F2F4F8", "7C5CFF", "00C2A8", "FF6B9A", "FFC53D", "4DA3FF", "B2F35F", "7C5CFF", "FF6B9A"],
            ),
            "Inter",
            "Inter",
        ),
        t(
            "Paper",
            scheme("Paper", ["262626", "FFFFFF", "404040", "F2F2F2", "595959", "8C8C8C", "C0504D", "4F81BD", "9BBB59", "F79646", "4F81BD", "8064A2"]),
            "Lora",
            "Carlito",
        ),
        t(
            "Coral Reef",
            scheme(
                "Coral Reef",
                ["0F2A33", "FFFFFF", "0E4D64", "FDF1EC", "FF6F59", "254441", "43AA8B", "B2B09B", "EF3054", "3F88C5", "3F88C5", "EF3054"],
            ),
            "Bricolage Grotesque",
            "Inter",
        ),
        t(
            "Slate",
            scheme("Slate", ["111827", "FFFFFF", "374151", "F3F4F6", "6366F1", "0EA5E9", "10B981", "F59E0B", "EF4444", "8B5CF6", "6366F1", "8B5CF6"]),
            "Arimo",
            "Arimo",
        ),
    ]
}

/// The colour map (`p:clrMap`) a master takes with built-in theme `name`: a dark theme keeps its
/// dark colour in `dk1` and its light one in `lt1`, as every theme does, and maps the background
/// (`bg1`, `bg2`) to the dark colours and text (`tx1`, `tx2`) to the light ones, so what names
/// `dk1` and `lt1` directly (table styles, charts) stays as it is. Otherwise the default map
/// (`bg1`→`lt1`, `tx1`→`dk1`).
pub fn builtin_color_map(name: &str) -> ColorMap {
    if name.eq_ignore_ascii_case("Nocturne") || name.eq_ignore_ascii_case("Soundings") {
        ColorMap {
            background1: SchemeSlot::Dark1,
            text1: SchemeSlot::Light1,
            background2: SchemeSlot::Dark2,
            text2: SchemeSlot::Light2,
            ..ColorMap::default()
        }
    } else {
        ColorMap::default()
    }
}

/// A colour map from the attributes of the element that writes it (`p:clrMap`,
/// `a:overrideClrMapping`); an attribute this build does not know or a slot it cannot name keeps
/// the default.
pub fn color_map<'a>(attrs: impl IntoIterator<Item = (&'a str, &'a str)>) -> ColorMap {
    let mut map = ColorMap::default();
    for (name, slot) in attrs {
        let Some(to) = kition_office_core::drawingml::scheme_slot_from_ooxml(slot) else { continue };
        let field = match name {
            "bg1" => &mut map.background1,
            "tx1" => &mut map.text1,
            "bg2" => &mut map.background2,
            "tx2" => &mut map.text2,
            "accent1" => &mut map.accent1,
            "accent2" => &mut map.accent2,
            "accent3" => &mut map.accent3,
            "accent4" => &mut map.accent4,
            "accent5" => &mut map.accent5,
            "accent6" => &mut map.accent6,
            "hlink" => &mut map.hyperlink,
            "folHlink" => &mut map.followed_hyperlink,
            _ => continue,
        };
        *field = to;
    }
    map
}

/// The colour map a slide or layout has in place of its master's (`a:overrideClrMapping`): the
/// first element of its kept XML (`raw_ext`).
pub fn color_map_override(raw_ext: Option<&str>) -> Option<ColorMap> {
    let tag = raw_ext?.strip_prefix('<')?;
    let (name, rest) = tag.split_once(|c: char| c.is_whitespace() || c == '/' || c == '>')?;
    if name.rsplit(':').next() != Some("overrideClrMapping") {
        return None;
    }
    let (attrs, _) = rest.split_once('>')?;
    Some(color_map(attrs.split_whitespace().filter_map(|attr| {
        let (name, value) = attr.trim_end_matches('/').split_once('=')?;
        Some((name, value.trim_matches(['"', '\''])))
    })))
}

/// Named colour schemes for Design ▸ Variants ▸ Colors.
pub fn builtin_color_schemes() -> Vec<ColorScheme> {
    let mut v: Vec<ColorScheme> = builtin_themes().into_iter().map(|t| t.colors).collect();
    v.push(scheme(
        "Grayscale",
        ["000000", "FFFFFF", "000000", "F8F8F8", "DDDDDD", "B2B2B2", "969696", "808080", "5F5F5F", "4D4D4D", "5F5F5F", "919191"],
    ));
    v.push(scheme("Ocean", ["000000", "FFFFFF", "13293D", "E8F1F2", "006494", "247BA0", "1B98E0", "6CC1E8", "13293D", "0B3954", "1B98E0", "6CC1E8"]));
    v.push(scheme(
        "Sunset",
        ["2B2118", "FFFFFF", "6F1A07", "FFF3E6", "FF9F1C", "FFBF69", "CB997E", "E76F51", "F4A261", "2A9D8F", "E76F51", "2A9D8F"],
    ));
    v.push(scheme(
        "Forest",
        ["1B1B1B", "FFFFFF", "283618", "FEFAE0", "606C38", "DDA15E", "BC6C25", "283618", "8A9A5B", "4F772D", "606C38", "BC6C25"],
    ));
    v.push(scheme("Berry", ["1F0A1D", "FFFFFF", "4A1942", "F7E8F3", "893168", "C6426E", "EB6A8F", "4A1942", "7D7ABC", "56A3A6", "893168", "56A3A6"]));
    v
}

/// Named font pairs for Design ▸ Variants ▸ Fonts, of the kit's own fonts (`resources.lock.json`).
pub fn builtin_font_schemes() -> Vec<FontScheme> {
    let f = |name: &str, major: &str, minor: &str| FontScheme {
        name: name.into(),
        major: FontSet { latin: major.into(), ..Default::default() },
        minor: FontSet { latin: minor.into(), ..Default::default() },
    };
    vec![
        f("Inter", "Inter", "Inter"),
        f("Classic", "Lora", "Inter"),
        f("Geometric", "Bricolage Grotesque", "Carlito"),
        f("Editorial", "Lora", "Carlito"),
        f("Humanist", "Caladea", "Carlito"),
        f("Friendly", "Bricolage Grotesque", "Inter"),
        f("Neutral", "Arimo", "Arimo"),
        f("Office Compatible", "Carlito", "Carlito"),
        f("Times / Arial", "Tinos", "Arimo"),
    ]
}
