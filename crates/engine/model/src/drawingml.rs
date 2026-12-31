//! DrawingML colours as stored ones, off any XML tree: the `.pptx` reader's and that of a part a
//! deck keeps as it came (`table::custom`).

use kition_office_core::drawingml::{preset_color_from_ooxml, scheme_slot_from_ooxml};
use kition_office_core::xml::Xml;
use kition_slide_color::{Rgb, Rgba, SchemeSlot};

use crate::style::{Color, ColorBase};

/// An element's name without its prefix.
pub fn local<E: Xml>(e: &E) -> &str {
    e.qname().rsplit(':').next().unwrap_or_default()
}

fn number<E: Xml>(e: &E, name: &str) -> Option<f64> {
    e.qattr(name)?.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn units<E: Xml>(e: &E, name: &str) -> Option<i32> {
    number(e, name).map(|v| v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32)
}

fn rgb<E: Xml>(e: &E, name: &str) -> Option<Rgb> {
    e.qattr(name).and_then(Rgba::from_hex).map(Rgba::to_rgb)
}

fn lin_to_srgb(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// A colour element (`srgbClr`, `schemeClr`, …) with its transforms. DrawingML's values become
/// the stored colour's units: an `a:alpha` (the last, as DrawingML applies them) is the colour's
/// opacity, the other transforms' 1/1000 percent and 1/60,000 degree their fractions and degrees.
pub fn color_el<E: Xml>(c: &E) -> Option<Color> {
    let val = c.qattr("val");
    let base = match local(c) {
        "srgbClr" => ColorBase::Rgb(rgb(c, "val").unwrap_or(Rgb(0, 0, 0))),
        "schemeClr" => ColorBase::Theme(val.and_then(scheme_slot_from_ooxml).unwrap_or(SchemeSlot::Text1)),
        "sysClr" => ColorBase::System {
            name: val.unwrap_or("windowText").to_string(),
            last: rgb(c, "lastClr").unwrap_or(if val == Some("window") { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) }),
        },
        "prstClr" => ColorBase::Preset(preset_color_from_ooxml(val.unwrap_or("black"))),
        "scrgbClr" => {
            let f = |n: &str| lin_to_srgb(number(c, n).unwrap_or(0.0) / 100_000.0);
            ColorBase::Rgb(Rgba::from_f64(f("r"), f("g"), f("b"), 1.0).to_rgb())
        }
        "hslClr" => {
            let h = number(c, "hue").unwrap_or(0.0) / 60_000.0;
            let s = number(c, "sat").unwrap_or(0.0) / 100_000.0;
            let l = number(c, "lum").unwrap_or(0.0) / 100_000.0;
            ColorBase::Rgb(Rgba::from_hsl(h, s, l, 255).to_rgb())
        }
        _ => return None,
    };
    let mut alpha = None;
    let mut mods = Vec::new();
    for m in c.qels().take(32) {
        if local(m) == "alpha" {
            alpha = Some((f64::from(units(m, "val").unwrap_or(100_000)) / 100_000.0).clamp(0.0, 1.0));
        } else if let Some(t) = kition_slide_color::transform_from_units(local(m), units(m, "val")) {
            mods.push(t);
        }
    }
    let color = Color { base, alpha: None, mods };
    Some(match alpha {
        Some(a) => color.with_alpha(a),
        None => color,
    })
}

/// The first colour child of a container (`solidFill`, `fgClr`, `lnRef`…).
pub fn color_in<E: Xml>(container: &E) -> Option<Color> {
    container.qels().find_map(color_el)
}
