//! Chart parts: a `c:chartSpace` with cached categories and values (no embedded workbook).

use kition_slide_model::chart::{Area, AxisKind, AxisPos, Chart, ChartExt, ChartKept, ChartText, PlotKind, Series, SeriesExt};
use kition_slide_model::style::Fill;

use super::{Exp, Out};
use crate::opc::{NS_A, NS_C, NS_R};
use crate::xml::{A, El, Node, W};

#[path = "chart_labels.rs"]
mod labels;

/// Column letter for a 0-based index (A, B, … Z, AA…).
fn col(i: usize) -> String {
    let mut n = i + 1;
    let mut s = String::new();
    while n > 0 && s.len() < 4 {
        let r = (n - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

fn fmt_num(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{v}") }
}

fn simple_fill(w: &mut W, f: &Fill) {
    match f {
        Fill::None => w.empty0("a:noFill"),
        Fill::Solid(color) => super::dml::solid(w, color),
        Fill::Gradient(_) | Fill::Picture(_) | Fill::Pattern(_) | Fill::Group | Fill::Background => {
            if let Fill::Gradient(g) = f
                && let Some(s) = g.stops.first()
            {
                super::dml::solid(w, &s.color);
            }
        }
    }
}

fn sp_pr(w: &mut W, fill: Option<&Fill>, line: Option<&kition_slide_model::Line>) {
    if fill.is_none() && line.is_none() {
        return;
    }
    w.open0("c:spPr");
    if let Some(f) = fill {
        simple_fill(w, f);
    }
    if let Some(l) = line {
        w.open("a:ln", A::new().o("w", l.width.map(super::dml::emu_pos)));
        if let Some(f) = &l.fill {
            simple_fill(w, f);
        }
        w.close("a:ln");
    }
    w.close("c:spPr");
}

/// The chart area's look (the chart space's `c:spPr`): its fill, its border and its shadow, in the
/// forms a shape's are written in.
fn area_pr(w: &mut W, x: &mut Exp, o: &mut Out, area: &Area) {
    if area.fill.is_none() && area.stroke.is_empty() && area.effects.is_empty() {
        return;
    }
    w.open0("c:spPr");
    if let Some(f) = &area.fill {
        super::dml::fill(w, x, o, f);
    }
    if !area.stroke.is_empty() {
        super::dml::line(w, x, o, "a:ln", &area.stroke);
    }
    if !area.effects.is_empty() {
        super::dml::effects(w, &area.effects);
    }
    w.close("c:spPr");
}

/// The elements that fill a shape or a line; it has one of them.
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

/// What of a chart area's look is not what the kept part says.
struct AreaEdit {
    was: Area,
    fill: bool,
    line: bool,
    shadow: bool,
}

impl AreaEdit {
    /// The changes from `was`, the look the kept part has, to `now`; `None` when there are none.
    fn between(was: &Area, now: &Area) -> Option<AreaEdit> {
        // A picture's kept extensions are read with the part's relationships only.
        let plain = |fill: &Option<Fill>| match fill {
            Some(Fill::Picture(picture)) => {
                let mut picture = picture.clone();
                picture.ext = None;
                picture.ext_rels = Vec::new();
                Some(Fill::Picture(picture))
            }
            other => other.clone(),
        };
        let edit = AreaEdit {
            was: was.clone(),
            fill: plain(&was.fill) != plain(&now.fill),
            line: was.stroke != now.stroke,
            shadow: was.effects.shadow != now.effects.shadow,
        };
        (edit.fill || edit.line || edit.shadow).then_some(edit)
    }

    /// Takes the fill the kept part `root` no longer has out of it, before its relationships are
    /// carried over: a picture that is gone is not saved.
    fn drop_fill(&self, root: &mut El) {
        if self.fill
            && let Some(sp) = root.elements_mut().find(|e| e.is("spPr"))
        {
            sp.children.retain(|node| !matches!(node, Node::El(e) if FILLS.contains(&e.local())));
        }
    }

    /// Writes the changes into the chart space's `c:spPr` of the kept part `root`: the elements of
    /// what changed are the new ones, all else stays as the part has it.
    fn apply(&self, root: &mut El, now: &Area, x: &mut Exp, o: &mut Out) {
        let mut w = W::frag();
        let area = Area {
            fill: now.fill.clone().filter(|_| self.fill),
            stroke: if self.line { now.stroke.clone() } else { Default::default() },
            effects: if self.shadow { now.effects.clone() } else { Default::default() },
            layout: None,
        };
        area_pr(&mut w, x, o, &area);
        let mut new = crate::xml::parse(w.s.as_bytes()).map(|doc| doc.root.children).unwrap_or_default();
        for node in &mut new {
            // The namespaces the new elements name, where the part does not declare them so.
            if let Node::El(e) = node {
                for (prefix, uri) in [("xmlns:a", NS_A), ("xmlns:r", NS_R)] {
                    if root.attrs.iter().all(|(name, value)| name != prefix || value != uri) {
                        e.set_attr(prefix, uri);
                    }
                }
            }
        }
        let own = root.children.iter().position(|node| matches!(node, Node::El(e) if e.is("spPr")));
        let mut sp = match own.map(|at| root.children.remove(at)) {
            Some(Node::El(sp)) => sp,
            _ => {
                El { name: if root.prefix().is_empty() { "spPr".into() } else { format!("{}:spPr", root.prefix()) }, attrs: vec![], children: vec![] }
            }
        };
        let was_line = sp.child("ln").cloned();
        let was_effects = sp.child("effectLst").cloned();
        sp.children.retain(|node| match node {
            Node::El(e) => !(self.line && e.is("ln") || self.shadow && e.is("effectLst")),
            Node::Text(text) => !text.trim().is_empty(),
        });
        for node in new {
            let Node::El(e) = node else { continue };
            let e = match (e.local(), &was_line, &was_effects) {
                ("ln", Some(was), _) => self.line_over(was, &e, &now.stroke),
                ("effectLst", _, Some(was)) => shadow_over(was, Some(&e)),
                _ => e,
            };
            sp.children.push(Node::El(e));
        }
        // A shadow taken away leaves the other effects the part has.
        if self.shadow
            && now.effects.shadow.is_none()
            && let Some(was) = &was_effects
        {
            let left = shadow_over(was, None);
            if !left.children.is_empty() {
                sp.children.push(Node::El(left));
            }
        }
        sp.children.sort_by_key(|node| match node {
            Node::El(e) => match e.local() {
                "xfrm" => 0,
                "custGeom" | "prstGeom" => 1,
                fill if FILLS.contains(&fill) => 2,
                "ln" => 3,
                "effectLst" | "effectDag" => 4,
                "scene3d" => 5,
                "sp3d" => 6,
                _ => 7,
            },
            Node::Text(_) => 7,
        });
        if own.is_none() && sp.children.is_empty() {
            return;
        }
        // After the chart, before the chart space's text properties.
        let after_chart = root.children.iter().position(|node| matches!(node, Node::El(e) if e.is("chart"))).map(|at| at + 1);
        let at = own.or(after_chart).unwrap_or(root.children.len());
        root.children.insert(at, Node::El(sp));
    }

    /// The kept border `was` with what `new` (border `now`, as written) changes of it.
    fn line_over(&self, was: &El, new: &El, now: &kition_slide_model::Line) -> El {
        let before = &self.was.stroke;
        let mut line = El { name: was.name.clone(), attrs: was.attrs.clone(), children: Vec::new() };
        for (name, same) in [("w", before.width == now.width), ("cap", before.cap == now.cap), ("cmpd", before.compound == now.compound)] {
            if !same {
                line.attrs.retain(|(k, _)| k != name);
                line.attrs.extend(new.attrs.iter().filter(|(k, _)| k == name).cloned());
            }
        }
        for (prefix, uri) in new.attrs.iter().filter(|(k, _)| k.starts_with("xmlns")) {
            line.set_attr(prefix, uri);
        }
        let parts: [(&[&str], bool); 5] = [
            (&FILLS, before.fill == now.fill),
            (&["prstDash", "custDash"], before.dash == now.dash),
            (&["round", "bevel", "miter"], before.join == now.join),
            (&["headEnd"], before.head == now.head),
            (&["tailEnd"], before.tail == now.tail),
        ];
        for (names, same) in parts {
            let from = if same { was } else { new };
            line.children.extend(from.elements().filter(|e| names.contains(&e.local())).cloned().map(Node::El));
        }
        line.children.extend(was.elements().filter(|e| e.is("extLst")).cloned().map(Node::El));
        line
    }
}

/// The kept effects `was` with the outer shadow of `new` in place of theirs.
fn shadow_over(was: &El, new: Option<&El>) -> El {
    let shadow = |e: &El| matches!(e.local(), "outerShdw" | "prstShdw");
    let mut out = El { name: was.name.clone(), attrs: was.attrs.clone(), children: Vec::new() };
    let (after, before): (Vec<&El>, Vec<&El>) = was.elements().filter(|e| !shadow(e)).partition(|e| matches!(e.local(), "reflection" | "softEdge"));
    if let Some(new) = new {
        for (name, value) in new.attrs.iter().filter(|(k, _)| k.starts_with("xmlns")) {
            out.set_attr(name, value);
        }
    }
    let shadows = new.into_iter().flat_map(|new| new.elements()).filter(|e| shadow(e));
    out.children = before.into_iter().chain(shadows).chain(after).cloned().map(Node::El).collect();
    out
}

fn rich(w: &mut W, text: &str, style: &ChartText) {
    w.open0("c:tx");
    w.open0("c:rich");
    w.empty0("a:bodyPr");
    w.empty0("a:lstStyle");
    for line in text.split('\n') {
        w.open0("a:p");
        if *style != ChartText::default() {
            labels::paragraph(w, style);
        }
        w.open0("a:r");
        w.elt("a:t", line);
        w.close("a:r");
        w.close("a:p");
    }
    w.close("c:rich");
    w.close("c:tx");
}

fn title(w: &mut W, text: &str, style: &ChartText) {
    w.open0("c:title");
    rich(w, text, style);
    w.val("c:overlay", 0);
    w.close("c:title");
}

fn str_cache(w: &mut W, f: &str, vals: &[String]) {
    w.open0("c:strRef");
    w.elt("c:f", f);
    w.open0("c:strCache");
    w.val("c:ptCount", vals.len());
    for (i, v) in vals.iter().enumerate() {
        w.open("c:pt", A::new().a("idx", i));
        w.elt("c:v", v);
        w.close("c:pt");
    }
    w.close("c:strCache");
    w.close("c:strRef");
}

fn num_cache(w: &mut W, f: &str, vals: &[Option<f64>]) {
    w.open0("c:numRef");
    w.elt("c:f", f);
    w.open0("c:numCache");
    w.elt("c:formatCode", "General");
    w.val("c:ptCount", vals.len());
    for (i, v) in vals.iter().enumerate() {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            w.open("c:pt", A::new().a("idx", i));
            w.elt("c:v", &fmt_num(v));
            w.close("c:pt");
        }
    }
    w.close("c:numCache");
    w.close("c:numRef");
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
    Radar,
    Bubble,
}

fn group_of(k: PlotKind) -> Group {
    match k {
        PlotKind::Line | PlotKind::LineMarkers | PlotKind::StackedLine | PlotKind::Stock => Group::Line,
        PlotKind::Area | PlotKind::StackedArea | PlotKind::Surface => Group::Area,
        PlotKind::Pie => Group::Pie,
        PlotKind::Doughnut | PlotKind::Sunburst => Group::Doughnut,
        PlotKind::Scatter => Group::Scatter,
        PlotKind::Bubble => Group::Bubble,
        PlotKind::Radar | PlotKind::FilledRadar => Group::Radar,
        _ => Group::Bar,
    }
}

#[allow(clippy::too_many_arguments)]
fn marker(
    w: &mut W,
    x: &mut Exp,
    o: &mut Out,
    symbol: Option<&str>,
    size: Option<f64>,
    fill: Option<&Fill>,
    line: Option<&kition_slide_model::Line>,
    effects: Option<&kition_slide_model::style::Effects>,
) {
    if symbol.is_none() && size.is_none() && fill.is_none() && line.is_none() && effects.is_none() {
        return;
    }
    w.open0("c:marker");
    if let Some(symbol) = symbol.filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric())) {
        w.val("c:symbol", symbol);
    }
    if let Some(size) = size.filter(|s| s.is_finite()) {
        w.val("c:size", size.clamp(2.0, 72.0).round() as u32);
    }
    if fill.is_some() || line.is_some() || effects.is_some() {
        w.open0("c:spPr");
        if let Some(fill) = fill {
            super::dml::fill(w, x, o, fill);
        }
        if let Some(line) = line {
            super::dml::line(w, x, o, "a:ln", line);
        }
        if let Some(effects) = effects {
            super::dml::effects(w, effects);
        }
        w.close("c:spPr");
    }
    w.close("c:marker");
}

/// The solid colour of something drawn as a line that is written on its line and its markers
/// (`a:ln/a:solidFill`), not as a shape fill: `fill` when it is solid and the line has no colour
/// of its own (`own`, which is written as it is).
fn line_colour<'a>(fill: Option<&'a Fill>, own: Option<&Fill>) -> Option<&'a Fill> {
    fill.filter(|f| matches!(f, Fill::Solid(_)) && own.is_none())
}

/// A marker's outline in colour `colour`, its other settings kept: the outline as given when it
/// has a colour of its own or there is no colour to give.
fn coloured_outline(line: Option<&kition_slide_model::Line>, colour: Option<&Fill>) -> Option<kition_slide_model::Line> {
    match (line, colour) {
        (Some(l), Some(c)) if l.fill.is_none() => Some(kition_slide_model::Line { fill: Some(c.clone()), ..l.clone() }),
        (None, Some(c)) => Some(kition_slide_model::Line { fill: Some(c.clone()), ..Default::default() }),
        (l, _) => l.cloned(),
    }
}

fn series(w: &mut W, x: &mut Exp, o: &mut Out, c: &Chart, s: &Series, i: usize, kind: PlotKind) {
    let g = group_of(kind);
    // A series drawn as a line has its colour (the stored series fill) on its line and markers.
    let line = kind.draws_line();
    let colour = if line { line_colour(s.fill.as_ref(), s.stroke.fill.as_ref()) } else { None };
    w.open0("c:ser");
    w.val("c:idx", i);
    w.val("c:order", i);
    w.open0("c:tx");
    str_cache(w, &format!("Sheet1!${}$1", col(i + 1)), &[s.title().to_string()]);
    w.close("c:tx");
    match colour {
        Some(colour) => sp_pr(w, None, Some(&kition_slide_model::Line { fill: Some(colour.clone()), ..s.stroke.clone() })),
        None => sp_pr(w, s.fill.as_ref(), (!s.stroke.is_empty()).then_some(&s.stroke)),
    }
    if g == Group::Bar {
        w.val("c:invertIfNegative", 0);
    }
    if matches!(g, Group::Line | Group::Scatter | Group::Radar) {
        let sym = kition_slide_model::chart::saved_marker(s.marker.as_deref(), kind);
        // A marker that is drawn takes the series' colour, filled and outlined; `none` is left
        // as it is.
        let marker_colour = colour.filter(|_| sym != Some("none"));
        let fill = s.marker_fill.as_ref().or(marker_colour);
        let outline = coloured_outline(s.marker_stroke.as_ref(), marker_colour);
        marker(w, x, o, sym, s.marker_size, fill, outline.as_ref(), s.marker_effects.as_ref());
        // A point's colour on a series drawn as a line is its marker's.
        let point_colour = |p: &kition_slide_model::chart::DataPoint| -> Option<Fill> {
            if line { line_colour(p.fill.as_ref(), p.marker_fill.as_ref()).cloned() } else { None }
        };
        let with_marker = s.points.iter().filter(|p| {
            p.marker.is_some()
                || p.marker_size.is_some()
                || p.marker_fill.is_some()
                || p.marker_stroke.is_some()
                || p.marker_effects.is_some()
                || point_colour(p).is_some()
        });
        for point in with_marker.take(1000) {
            let colour = point_colour(point);
            let fill = point.marker_fill.as_ref().or(colour.as_ref());
            let outline = coloured_outline(point.marker_stroke.as_ref(), colour.as_ref());
            w.open0("c:dPt");
            w.val("c:idx", point.index);
            marker(w, x, o, point.marker.as_deref(), point.marker_size, fill, outline.as_ref(), point.marker_effects.as_ref());
            w.close("c:dPt");
        }
    }
    if g == Group::Pie || g == Group::Doughnut || g == Group::Bar {
        for (idx, f) in s.points.iter().filter_map(|p| Some((p.index, p.fill.as_ref()?))).take(1000) {
            w.open0("c:dPt");
            w.val("c:idx", idx);
            if g == Group::Bar {
                w.val("c:invertIfNegative", 0);
            }
            if g != Group::Bar {
                w.val("c:bubble3D", 0);
            }
            sp_pr(w, Some(f), None);
            w.close("c:dPt");
        }
    }
    if let Some(labels) = &s.labels {
        labels::write(w, x, o, labels);
    }
    let values = s.vals();
    let n = c.categories.len().max(values.len());
    let last = n + 1;
    if matches!(g, Group::Scatter | Group::Bubble) {
        let xs: Vec<Option<f64>> = if s.xs().is_empty() { (1..=values.len()).map(|v| Some(v as f64)).collect() } else { s.xs().to_vec() };
        w.open0("c:xVal");
        num_cache(w, &format!("Sheet1!$A$2:$A${last}"), &xs);
        w.close("c:xVal");
        w.open0("c:yVal");
        num_cache(w, &format!("Sheet1!${0}$2:${0}${last}", col(i + 1)), values);
        w.close("c:yVal");
        if g == Group::Bubble {
            let sizes: Vec<Option<f64>> =
                if s.bubble_sizes().is_empty() { values.iter().map(|_| Some(1.0)).collect() } else { s.bubble_sizes().to_vec() };
            w.open0("c:bubbleSize");
            num_cache(w, &format!("Sheet1!${0}$2:${0}${last}", col(i + 2)), &sizes);
            w.close("c:bubbleSize");
            w.val("c:bubble3D", 0);
        } else {
            w.val("c:smooth", if s.smooth { 1 } else { 0 });
        }
    } else {
        w.open0("c:cat");
        str_cache(w, &format!("Sheet1!$A$2:$A${last}"), &c.categories);
        w.close("c:cat");
        w.open0("c:val");
        num_cache(w, &format!("Sheet1!${0}$2:${0}${last}", col(i + 1)), values);
        w.close("c:val");
        if g == Group::Line {
            w.val("c:smooth", if s.smooth { 1 } else { 0 });
        }
    }
    w.close("c:ser");
}

/// The axis ids a chart written without its read part has: 1 the category (or X) axis, 2 the value
/// axis, as `drawing.describe` and `drawing.chart` name a new chart's axes.
const AX_CAT: u32 = 1;
const AX_VAL: u32 = 2;

fn axes(w: &mut W, c: &Chart, g: Group) {
    let horizontal = c.plot().horizontal() && g == Group::Bar;
    let (cat_pos, val_pos) = if horizontal { ("l", "b") } else { ("b", "l") };
    let main_axes = c.drawn_axes();
    let cat = main_axes
        .and_then(|(id, _)| c.axis(id))
        .or_else(|| c.axes.iter().find(|a| matches!(a.kind, AxisKind::Category | AxisKind::Date)))
        .or_else(|| c.axes.iter().find(|a| a.kind == AxisKind::Value && matches!(a.position, AxisPos::Bottom | AxisPos::Top)));
    let val = main_axes
        .and_then(|(_, id)| c.axis(id))
        .or_else(|| cat.and_then(|cat| c.axes.iter().find(|a| a.id == cat.cross_axis && a.kind == AxisKind::Value)))
        .or_else(|| c.axes.iter().find(|a| a.kind == AxisKind::Value && Some(a.id) != cat.map(|cat| cat.id)));
    // A chart without axes of its own has the type's automatic ones: the value axis with gridlines.
    let x_title = cat.and_then(|a| a.title.as_ref());
    let y_title = val.and_then(|a| a.title.as_ref());
    let (y_min, y_max) = val.map_or((None, None), |a| (a.min, a.max));
    let gridlines = val.is_none_or(|a| a.major_gridlines.is_some());
    if g == Group::Scatter || g == Group::Bubble {
        w.open0("c:valAx");
        w.val("c:axId", AX_CAT);
        w.open0("c:scaling");
        w.val("c:orientation", "minMax");
        w.close("c:scaling");
        w.val("c:delete", 0);
        w.val("c:axPos", "b");
        if let Some(t) = x_title {
            title(w, t, cat.map(|a| &a.title_format.text).unwrap_or(&ChartText::default()));
        }
        w.empty("c:numFmt", A::new().a("formatCode", "General").a("sourceLinked", 1));
        w.val("c:majorTickMark", "out");
        w.val("c:minorTickMark", "none");
        w.val("c:tickLblPos", "nextTo");
        if let Some(axis) = cat {
            labels::text(w, &axis.text);
        }
        w.val("c:crossAx", AX_VAL);
        w.val("c:crosses", "autoZero");
        w.val("c:crossBetween", "midCat");
        w.close("c:valAx");
    } else {
        w.open0("c:catAx");
        w.val("c:axId", AX_CAT);
        w.open0("c:scaling");
        w.val("c:orientation", "minMax");
        w.close("c:scaling");
        w.val("c:delete", 0);
        w.val("c:axPos", cat_pos);
        if let Some(t) = x_title {
            title(w, t, cat.map(|a| &a.title_format.text).unwrap_or(&ChartText::default()));
        }
        w.empty("c:numFmt", A::new().a("formatCode", "General").a("sourceLinked", 1));
        w.val("c:majorTickMark", "none");
        w.val("c:minorTickMark", "none");
        w.val("c:tickLblPos", "nextTo");
        if let Some(axis) = cat {
            labels::text(w, &axis.text);
        }
        w.val("c:crossAx", AX_VAL);
        w.val("c:crosses", "autoZero");
        w.val("c:auto", 1);
        w.val("c:lblAlgn", "ctr");
        let offset = cat
            .and_then(|axis| axis.label_offset)
            .filter(|value| value.is_finite() && (0.0..=1000.0).contains(value) && value.fract() == 0.0)
            .unwrap_or(100.0);
        w.val("c:lblOffset", fmt_num(offset));
        w.val("c:noMultiLvlLbl", 0);
        w.close("c:catAx");
    }
    w.open0("c:valAx");
    w.val("c:axId", AX_VAL);
    w.open0("c:scaling");
    w.val("c:orientation", "minMax");
    if let Some(m) = y_max.filter(|v| v.is_finite()) {
        w.val("c:max", fmt_num(m));
    }
    if let Some(m) = y_min.filter(|v| v.is_finite()) {
        w.val("c:min", fmt_num(m));
    }
    w.close("c:scaling");
    w.val("c:delete", 0);
    w.val("c:axPos", val_pos);
    if gridlines {
        w.empty0("c:majorGridlines");
    }
    if let Some(t) = y_title {
        title(w, t, val.map(|a| &a.title_format.text).unwrap_or(&ChartText::default()));
    }
    w.empty("c:numFmt", A::new().a("formatCode", if c.percent(c.plot()) { "0%" } else { "General" }).a("sourceLinked", 1));
    w.val("c:majorTickMark", "none");
    w.val("c:minorTickMark", "none");
    w.val("c:tickLblPos", "nextTo");
    if let Some(axis) = val {
        labels::text(w, &axis.text);
    }
    w.val("c:crossAx", AX_CAT);
    w.val("c:crosses", "autoZero");
    w.val("c:crossBetween", if g == Group::Area || g == Group::Scatter { "midCat" } else { "between" });
    w.close("c:valAx");
}

fn plot_group(w: &mut W, x: &mut Exp, o: &mut Out, c: &Chart, kind: PlotKind, list: &[(usize, &Series)]) {
    let g = group_of(kind);
    // A stacked line or area plot is stacked to 100% when the chart says so (`percentStacked`).
    let grouping = if c.percent(kind) {
        "percentStacked"
    } else if kind.stacked() {
        "stacked"
    } else if matches!(g, Group::Bar) {
        "clustered"
    } else {
        "standard"
    };
    let vary = if c.vary_colors { 1 } else { 0 };
    let tag = match g {
        Group::Bar => "c:barChart",
        Group::Line => "c:lineChart",
        Group::Area => "c:areaChart",
        Group::Pie => "c:pieChart",
        Group::Doughnut => "c:doughnutChart",
        Group::Scatter => "c:scatterChart",
        Group::Radar => "c:radarChart",
        Group::Bubble => "c:bubbleChart",
    };
    w.open0(tag);
    match g {
        Group::Bar => {
            w.val("c:barDir", if kind.horizontal() { "bar" } else { "col" });
            w.val("c:grouping", grouping);
        }
        Group::Line | Group::Area => w.val("c:grouping", grouping),
        Group::Scatter => w.val("c:scatterStyle", "lineMarker"),
        Group::Radar => w.val("c:radarStyle", if kind == PlotKind::FilledRadar { "filled" } else { "marker" }),
        _ => {}
    }
    w.val("c:varyColors", vary);
    for (i, s) in list {
        series(w, x, o, c, s, *i, kind);
    }
    if let Some(labels) = c.group_labels() {
        labels::write(w, x, o, &labels);
    }
    match g {
        Group::Bar => {
            w.val("c:gapWidth", (c.gap().clamp(0.0, 5.0) * 100.0).round() as i64);
            let ov = if kind.stacked() { 100 } else { (c.overlap_or_default().clamp(-1.0, 1.0) * 100.0).round() as i64 };
            if ov != 0 {
                w.val("c:overlap", ov);
            }
        }
        Group::Line => w.val("c:marker", 1),
        Group::Pie => w.val("c:firstSliceAng", 0),
        Group::Doughnut => {
            w.val("c:firstSliceAng", 0);
            w.val("c:holeSize", (c.hole().clamp(0.1, 0.9) * 100.0).round() as i64);
        }
        _ => {}
    }
    if !matches!(g, Group::Pie | Group::Doughnut) {
        w.val("c:axId", AX_CAT);
        w.val("c:axId", AX_VAL);
    }
    w.close(tag);
}

/// The chart part XML.
///
/// Kept references and newly written picture markers are bound to the chart part.
pub fn chart_xml(c: &Chart, x: &mut Exp, o: &mut Out) -> Vec<u8> {
    // Reuse the kept part when the chart is unchanged since it was read.
    if let Some(raw) = &c.kept.xml
        && let Ok(doc) = crate::xml::parse(raw.as_bytes())
        && doc.root.is("chartSpace")
    {
        let mut root = doc.root.clone();
        crate::read::resolve_mc(&mut root, 0);
        if let Some(mut back) = crate::read::chart_from_el(&root) {
            crate::read::kept_marker_pictures(&root, &mut back, &c.kept.rels);
            // The chart area's look is compared, and written, apart from the rest: a change of it
            // reaches the kept part whatever else the part holds.
            if let Some(picture) = crate::read::kept_area_picture(&root, &c.kept.rels) {
                back.chart_area.fill = Some(picture);
            }
            let look = AreaEdit::between(&back.chart_area, &c.chart_area);
            back.chart_area = c.chart_area.clone();
            // What only the extension says is written there (`chart_ext::put`).
            let mut me = crate::chart_ext::without(c.clone(), back.plot());
            me.kept = ChartKept::default();
            // Read from the chart's theme override part, not from the chart part.
            me.color_scheme = None;
            // Picture fills are read with the part's relationships, not from its XML alone.
            let picture = |f: &Option<kition_slide_model::style::Fill>| matches!(f, Some(kition_slide_model::style::Fill::Picture(_)));
            if picture(&me.plot_area.fill) {
                me.plot_area.fill = None;
            }
            for s in &mut me.series {
                if picture(&s.fill) {
                    s.fill = None;
                }
                for p in &mut s.points {
                    if picture(&p.fill) {
                        p.fill = None;
                    }
                }
                s.points.retain(|p| *p != kition_slide_model::chart::DataPoint { index: p.index, ..Default::default() });
            }
            let mut kept_part = |mut keep: El| {
                if let Some(look) = &look {
                    look.drop_fill(&mut keep);
                }
                if !super::shapes::relink(x, o, &mut keep, &c.kept.rels) {
                    if keep.find("userShapes").is_some() {
                        x.refused = Some(crate::PptxError::Write(format!("a part of the drawing in {} is missing", o.name)));
                    }
                    keep.remove_all(&["externalData"]);
                }
                if let Some(look) = &look {
                    look.apply(&mut keep, &c.chart_area, x, o);
                    // Numbered in the part's order, as the part is when it is read and saved again.
                    let mut used = Vec::new();
                    crate::read::map_rel_refs(&mut keep, &mut |id| {
                        used.push(id.to_owned());
                        Some(id.to_owned())
                    });
                    let ids = o.rels.renumber(&used);
                    crate::read::map_rel_refs(&mut keep, &mut |id| Some(ids.get(id).cloned().unwrap_or_else(|| id.to_owned())));
                }
                let mut w = W::new();
                w.raw(&keep.to_xml());
                w.finish()
            };
            if back == me {
                return kept_part(doc.root);
            }
            // Edited since it was read: the kept part patched to the chart as it is now, so what
            // the model does not hold survives, when the patch reads back as the chart.
            if let Some(patched) = kition_slide_model::chart::patched_part(raw, &back, &me)
                && let Ok(pdoc) = crate::xml::parse(patched.as_bytes())
                && pdoc.root.is("chartSpace")
            {
                let mut proot = pdoc.root.clone();
                crate::read::resolve_mc(&mut proot, 0);
                if let Some(mut again) = crate::read::chart_from_el(&proot) {
                    crate::read::kept_marker_pictures(&proot, &mut again, &c.kept.rels);
                    again.chart_area = c.chart_area.clone();
                    if again == me {
                        return kept_part(pdoc.root);
                    }
                }
            }
        }
    }
    let mut w = W::new();
    w.open("c:chartSpace", A::new().a("xmlns:c", NS_C).a("xmlns:a", NS_A).a("xmlns:r", NS_R));
    w.val("c:date1904", 0);
    w.val("c:roundedCorners", 0);
    w.val("c:style", c.style_number().clamp(1, 48));
    w.open0("c:chart");
    match &c.title {
        Some(t) => {
            title(&mut w, t, &c.title_format.text);
            w.val("c:autoTitleDeleted", 0);
        }
        None => w.val("c:autoTitleDeleted", 1),
    }
    w.open0("c:plotArea");
    w.empty0("c:layout");
    let indexed: Vec<(usize, &Series)> = c.series.iter().enumerate().collect();
    let plot = c.plot();
    let main = c.main_plot();
    if plot == PlotKind::Combo {
        // One plot group per series type, sharing the axes.
        let mut kinds: Vec<PlotKind> = vec![];
        for s in &c.series {
            let k = c.series_plot(s);
            let k = if matches!(group_of(k), Group::Pie | Group::Doughnut | Group::Scatter | Group::Bubble) { PlotKind::Column } else { k };
            if !kinds.contains(&k) {
                kinds.push(k);
            }
        }
        for k in kinds {
            let list: Vec<(usize, &Series)> = indexed
                .iter()
                .filter(|(_, s)| {
                    let sk = c.series_plot(s);
                    let sk =
                        if matches!(group_of(sk), Group::Pie | Group::Doughnut | Group::Scatter | Group::Bubble) { PlotKind::Column } else { sk };
                    sk == k
                })
                .copied()
                .collect();
            plot_group(&mut w, x, o, c, k, &list);
        }
        axes(&mut w, c, Group::Bar);
    } else {
        if !matches!(
            plot,
            PlotKind::Column
                | PlotKind::StackedColumn
                | PlotKind::PercentColumn
                | PlotKind::Bar
                | PlotKind::StackedBar
                | PlotKind::PercentBar
                | PlotKind::Line
                | PlotKind::LineMarkers
                | PlotKind::StackedLine
                | PlotKind::Area
                | PlotKind::StackedArea
                | PlotKind::Pie
                | PlotKind::Doughnut
                | PlotKind::Scatter
                | PlotKind::Bubble
                | PlotKind::Radar
                | PlotKind::FilledRadar
        ) {
            log::warn!("pptx: {} chart written as a column chart", plot.label());
        }
        plot_group(&mut w, x, o, c, main, &indexed);
        let g = group_of(main);
        if !matches!(g, Group::Pie | Group::Doughnut) {
            axes(&mut w, c, g);
        }
    }
    if let Some(f) = &c.plot_area.fill {
        sp_pr(&mut w, Some(f), None);
    }
    w.close("c:plotArea");
    if let Some(pos) = c.legend {
        w.open0("c:legend");
        w.val("c:legendPos", pos.ooxml());
        w.val("c:overlay", 0);
        labels::text(&mut w, &c.legend_format.text);
        w.close("c:legend");
    }
    w.val("c:plotVisOnly", 1);
    w.val("c:dispBlanksAs", "gap");
    w.close("c:chart");
    area_pr(&mut w, x, o, &c.chart_area);
    labels::text(&mut w, &c.text);
    if let Some(drawing) = c.kept.rels.iter().find(|r| r.rel_type.ends_with("/chartUserShapes")) {
        if let Some(id) = x.kept_rel(o, drawing) {
            w.empty("c:userShapes", A::new().a("r:id", id));
        } else {
            x.refused = Some(crate::PptxError::Write(format!("the drawing in {} is missing", o.name)));
        }
    }
    w.close("c:chartSpace");
    w.finish()
}
