//! Authored data-label formatting and manual layout in regenerated chart parts.

use kition_slide_model::chart::{ChartText, ChartTextExt, DataLabels, ManualLayout};

use super::super::{Exp, Out, dml};
use crate::xml::{A, W};

fn position(w: &mut W, l: &ManualLayout) {
    if l.x.is_none() && l.y.is_none() {
        return;
    }
    w.open0("c:layout");
    w.open0("c:manualLayout");
    for (tag, edge, value) in [("c:xMode", l.x_edge, l.x), ("c:yMode", l.y_edge, l.y)] {
        if value.is_some_and(f64::is_finite) {
            w.val(tag, if edge { "edge" } else { "factor" });
        }
    }
    for (tag, value) in [("c:x", l.x), ("c:y", l.y)] {
        if let Some(value) = value.filter(|v| v.is_finite()) {
            w.val(tag, value);
        }
    }
    w.close("c:manualLayout");
    w.close("c:layout");
}

fn extended_layout(w: &mut W, l: &ManualLayout, group: bool) {
    if l.width.is_none() && l.height.is_none() && (!group || (l.x.is_none() && l.y.is_none())) {
        return;
    }
    w.open0("c:extLst");
    w.open("c:ext", A::new().a("uri", "{CE6537A1-D6FC-4f65-9D91-7224C49458BB}"));
    w.open("c15:layout", A::new().a("xmlns:c15", "http://schemas.microsoft.com/office/drawing/2012/chart"));
    w.open0("c:manualLayout");
    if group {
        for (tag, value) in [("c:x", l.x), ("c:y", l.y)] {
            if let Some(value) = value.filter(|v| v.is_finite()) {
                w.val(tag, value);
            }
        }
    }
    for (tag, value) in [("c:w", l.width), ("c:h", l.height)] {
        if let Some(value) = value.filter(|v| v.is_finite() && (0.0..=1.0).contains(v)) {
            w.val(tag, value);
        }
    }
    w.close("c:manualLayout");
    w.close("c15:layout");
    w.close("c:ext");
    w.close("c:extLst");
}

pub(super) fn text(w: &mut W, t: &ChartText) {
    if *t == ChartText::default() {
        return;
    }
    w.open0("c:txPr");
    w.empty(
        "a:bodyPr",
        A::new()
            .o("rot", t.rotation.filter(|r| r.is_finite()).map(|r| (r.clamp(-360.0, 360.0) * 60_000.0).round() as i64))
            .o("vert", t.text_direction.map(crate::write::dml::direction_xml)),
    );
    w.empty0("a:lstStyle");
    w.open0("a:p");
    paragraph(w, t);
    w.close("a:p");
    w.close("c:txPr");
}

fn properties(w: &mut W, x: &mut Exp, o: &mut Out, l: &DataLabels, group: bool, source_linked: bool) {
    let f = &l.format;
    if let Some(layout) = &f.layout
        && !group
    {
        position(w, layout);
    }
    if let Some(code) = &f.number_format {
        w.empty("c:numFmt", A::new().a("formatCode", code).a("sourceLinked", 0));
    } else if source_linked {
        // Point formats are resolved during import; None over a custom parent is a reset.
        w.empty("c:numFmt", A::new().a("formatCode", "General").a("sourceLinked", 1));
    }
    if f.fill.is_some() || !f.stroke.is_empty() {
        w.open0("c:spPr");
        if let Some(fill) = &f.fill {
            dml::fill(w, x, o, fill);
        }
        if !f.stroke.is_empty() {
            dml::line(w, x, o, "a:ln", &f.stroke);
        }
        w.close("c:spPr");
    }
    text(w, &f.text);
    if let Some(pos) = l.position {
        w.val("c:dLblPos", pos.ooxml());
    }
    for (tag, value) in [
        ("c:showLegendKey", f.legend_key),
        ("c:showVal", l.value),
        ("c:showCatName", f.category),
        ("c:showSerName", f.series),
        ("c:showPercent", f.percent),
        ("c:showBubbleSize", f.bubble_size),
    ] {
        w.val(tag, u8::from(value));
    }
    if let Some(separator) = &f.separator {
        w.elt("c:separator", separator);
    }
    if let Some(layout) = &f.layout {
        extended_layout(w, layout, group);
    }
}

pub(super) fn write(w: &mut W, x: &mut Exp, o: &mut Out, labels: &DataLabels) {
    w.open0("c:dLbls");
    let deleted: std::collections::HashSet<usize> = labels.format.deleted.iter().take(10_000).copied().collect();
    for index in labels.format.deleted.iter().take(10_000) {
        w.open0("c:dLbl");
        w.val("c:idx", index);
        w.val("c:delete", 1);
        w.close("c:dLbl");
    }
    for point in labels.format.points.iter().take(10_000).filter(|p| !deleted.contains(&p.index)) {
        let label = &point.labels;
        w.open0("c:dLbl");
        w.val("c:idx", point.index);
        properties(w, x, o, label, false, label.format.number_format.is_none() && labels.format.number_format.is_some());
        w.close("c:dLbl");
    }
    properties(w, x, o, labels, true, false);
    w.close("c:dLbls");
}

/// Shared paragraph defaults for rich titles and chart text containers.
pub(super) fn paragraph(w: &mut W, chart_text: &ChartText) {
    let t = &chart_text.props;
    w.open0("a:pPr");
    w.open(
        "a:defRPr",
        A::new()
            .o("sz", t.font_size.filter(|s| s.is_finite()).map(|s| (s.clamp(1.0, 400.0) * 100.0).round() as u32))
            .o("spc", t.spacing.filter(|s| s.is_finite()).map(|s| (s.clamp(-4000.0, 4000.0) * 100.0).round() as i32))
            .o("b", t.bold.map(u8::from))
            .o("i", t.italic.map(u8::from)),
    );
    if let Some(c) = chart_text.color() {
        dml::solid(w, c);
    }
    if chart_text.effects_explicit() {
        let (shadow, glow) = (chart_text.shadow().cloned(), chart_text.glow().cloned());
        dml::effects(w, &kition_slide_model::style::Effects { shadow, glow, ..Default::default() });
    }
    for (tag, face) in [("a:latin", &t.font_family), ("a:ea", &t.font_family_east_asian), ("a:cs", &t.font_family_complex_script)] {
        if let Some(face) = face {
            w.empty(tag, A::new().a("typeface", face));
        }
    }
    w.close("a:defRPr");
    w.close("a:pPr");
}
