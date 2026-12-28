//! Chart parts (`c:chartSpace`) → the stored [`Chart`]: DrawingML's units become the stored ones
//! here (hundredths of a point, percents and 60,000ths of a degree into points, fractions and
//! degrees). The original XML is kept in `Chart.kept`.

use kition_slide_model::chart::{
    Axis, AxisKind, AxisPos, BarType, Chart, ChartText, ChartTextExt, CrossBetween, Crosses, DataLabels, DataPoint, DataTable, ElementFormat,
    ErrorBars, Grouping, LabelFormat, LabelPos, LegendPos, ManualLayout, NumberData, PlotKind, PointLabels, Series, SeriesExt, SeriesName,
    TickLabelPos, TickMark, Trendline, UpDownBars, View3d, numbers as stored_numbers, text_effects,
};
use kition_slide_model::style::{Dash, DashPreset, Effects, Fill, LineCap, LineJoin, PatternFill};
use kition_slide_model::text::TextDirection;

use crate::xml::El;

/// Read fills that need no relationships; image fills are resolved in `picture_fills`.
fn simple_fill(sp: Option<&El>) -> Option<Fill> {
    let sp = sp?;
    for e in sp.elements() {
        match e.local() {
            "noFill" => return Some(Fill::None),
            "solidFill" => return super::dml::color(e).map(Fill::Solid),
            "gradFill" => return Some(Fill::Gradient(super::dml::gradient(e))),
            "pattFill" => {
                let c = |n: &str| e.child(n).and_then(super::dml::color);
                return Some(Fill::Pattern(PatternFill {
                    preset: kition_office_core::drawingml::pattern_preset_from_ooxml(e.attr("prst").unwrap_or("pct5"))
                        .unwrap_or("percent5")
                        .to_string(),
                    fg: c("fgClr").unwrap_or_else(|| kition_slide_model::Color::from(kition_slide_color::Rgba::BLACK)),
                    bg: c("bgClr").unwrap_or_else(|| kition_slide_model::Color::from(kition_slide_color::Rgba::WHITE)),
                }));
            }
            _ => {}
        }
    }
    None
}

fn simple_line(sp: Option<&El>) -> Option<kition_slide_model::Line> {
    let ln = sp?.child("ln")?;
    let mut l = kition_slide_model::Line { width: super::dml::pt(ln, "w"), ..Default::default() };
    l.fill = simple_fill(Some(ln));
    l.compound = ln.attr("cmpd").map(kition_slide_model::style::compound_from_xml);
    l.cap = ln.attr("cap").map(|c| match c {
        "rnd" => LineCap::Round,
        "sq" => LineCap::Square,
        _ => LineCap::Flat,
    });
    for e in ln.elements() {
        match e.local() {
            "prstDash" => l.dash = Some(Dash::Preset(DashPreset::from_ooxml(e.attr("val").unwrap_or("solid")).unwrap_or(DashPreset::Solid))),
            "round" => l.join = Some(LineJoin::Round),
            "bevel" => l.join = Some(LineJoin::Bevel),
            "miter" => l.join = Some(LineJoin::Miter),
            "headEnd" | "tailEnd" => {
                use kition_slide_model::style::{LineEndKind, line_end_kind, line_end_size};
                let end = kition_slide_model::style::LineEnd {
                    kind: line_end_kind(e.attr("type").unwrap_or("none")).unwrap_or(LineEndKind::None),
                    width: line_end_size(e.attr("w").unwrap_or("med")),
                    length: line_end_size(e.attr("len").unwrap_or("med")),
                };
                if e.is("headEnd") { l.head = Some(end) } else { l.tail = Some(end) }
            }
            _ => {}
        }
    }
    Some(l)
}

/// An element's pen, empty when it has none.
fn pen(sp: Option<&El>) -> kition_slide_model::Line {
    simple_line(sp).unwrap_or_default()
}

/// `line` without its colour when that colour is `colour` (`None` when nothing else is left).
fn without_colour(line: &mut Option<kition_slide_model::Line>, colour: &Fill) {
    if let Some(l) = line
        && l.fill.as_ref() == Some(colour)
    {
        l.fill = None;
        if l.is_empty() {
            *line = None;
        }
    }
}

/// A series drawn as a line has its colour on its line (`a:ln/a:solidFill`) and its markers, as
/// the writer puts the stored series colour (`fill`) there: a line colour without a shape fill is
/// read back as the series' fill, and markers drawn in that same colour as the series' markers.
fn fold_line_colour(ser: &mut Series, kind: PlotKind) {
    if ser.fill.is_some() || !matches!(ser.stroke.fill, Some(Fill::Solid(_))) {
        return;
    }
    let Some(colour) = ser.stroke.fill.take() else { return };
    if kition_slide_model::chart::saved_marker(ser.marker.as_deref(), kind) != Some("none") {
        if ser.marker_fill.as_ref() == Some(&colour) {
            ser.marker_fill = None;
        }
        without_colour(&mut ser.marker_stroke, &colour);
    }
    ser.fill = Some(colour);
}

/// A point of a series drawn as a line has its colour on its marker: a solid marker fill
/// without a fill of the point's own is read back as the point's colour (`fill`), and its
/// outline in the same colour as the marker's.
fn fold_point_colour(p: &mut DataPoint) {
    if p.fill.is_some() || !matches!(p.marker_fill, Some(Fill::Solid(_))) {
        return;
    }
    let Some(colour) = p.marker_fill.take() else { return };
    without_colour(&mut p.marker_stroke, &colour);
    p.fill = Some(colour);
}

/// Error bars, and whether they run along X (`c:errDir` `x`). Their kind is stored as its word
/// (`stdErr` is `standardError`); a code that is none is a fixed value, the file format's default.
/// A percentage is stored as a ratio of each value (the file's 5 is 0.05).
fn err_bars(e: &El) -> (bool, ErrorBars) {
    let kind = e.child_val("errValType").and_then(kition_slide_model::chart::error_bars_word).unwrap_or("fixedValue");
    let bars = ErrorBars {
        kind: kind.to_string(),
        value: e.child("val").and_then(|v| v.f64("val")).filter(|v| v.is_finite()).map(|v| if kind == "percentage" { v / 100.0 } else { v }),
        bar_type: match e.child_val("errBarType") {
            Some("plus") => BarType::Plus,
            Some("minus") => BarType::Minus,
            _ => BarType::Both,
        },
        no_end_cap: flag(e, "noEndCap").unwrap_or(false),
        stroke: pen(e.child("spPr")),
        plus: e.child("plus").map(numbers).and_then(stored_numbers),
        minus: e.child("minus").map(numbers).and_then(stored_numbers),
    };
    (e.child_val("errDir") == Some("x"), bars)
}

/// A trendline, its kind stored as its word (`poly` is `polynomial`); a code that is none is
/// linear, the file format's default.
fn trendline(t: &El) -> Trendline {
    let num = |n: &str| t.child(n).and_then(|v| v.f64("val")).filter(|v| v.is_finite());
    Trendline {
        kind: t.child_val("trendlineType").and_then(kition_slide_model::chart::trendline_word).unwrap_or("linear").to_string(),
        order: t.child("order").and_then(|v| v.u32("val")),
        period: t.child("period").and_then(|v| v.u32("val")),
        forward: num("forward"),
        backward: num("backward"),
        intercept: num("intercept"),
        stroke: pen(t.child("spPr")),
        name: t.child("name").map(|n| n.text()).filter(|n| !n.is_empty()),
    }
}

/// The outer shadow of an element's shape properties (`a:effectLst/a:outerShdw`); shadows
/// scaled to nothing are dropped.
fn shadow_of(sp: Option<&El>) -> Option<kition_slide_model::style::Shadow> {
    let fx = sp?.child("effectLst")?;
    super::dml::effects(fx).shadow.filter(|s| s.sx.abs() > 1e-6 && s.sy.abs() > 1e-6)
}

/// An element's effects as Slide draws them: its outer shadow.
fn shadow_effects(sp: Option<&El>) -> Effects {
    Effects { shadow: shadow_of(sp), ..Default::default() }
}

/// Text properties: the body's rotation and the first paragraph's default run properties
/// (`c:txPr`), or a rich text's first run.
fn text_props(t: Option<&El>) -> ChartText {
    let mut out = ChartText::default();
    let Some(t) = t else { return out };
    if let Some(b) = t.child("bodyPr") {
        out.rotation = b.i64("rot").filter(|r| *r != -60_000_000).map(|r| r as f64 / 60_000.0);
        out.text_direction = b.attr("vert").and_then(crate::read::dml::direction).filter(|d| *d != TextDirection::Horizontal);
    }
    let p = t.child("p");
    let rpr = p.and_then(|p| p.path(&["pPr", "defRPr"]));
    let run = p.and_then(|p| p.children_named("r").next()).and_then(|r| r.child("rPr"));
    let props = &mut out.props;
    for r in [rpr, run].into_iter().flatten() {
        for (tag, font) in
            [("latin", &mut props.font_family), ("ea", &mut props.font_family_east_asian), ("cs", &mut props.font_family_complex_script)]
        {
            if let Some(face) = r.child(tag).and_then(|f| f.attr("typeface")).filter(|f| !f.is_empty()) {
                *font = Some(face.to_owned());
            }
        }
        if let Some(sz) = r.f64("sz").filter(|v| v.is_finite() && *v > 0.0) {
            props.font_size = Some((sz / 100.0).clamp(1.0, 400.0));
        }
        if let Some(spacing) = r.f64("spc").filter(|s| s.is_finite()) {
            props.spacing = Some((spacing / 100.0).clamp(-4000.0, 4000.0));
        }
        if let Some(b) = r.bool("b") {
            props.bold = Some(b);
        }
        if let Some(i) = r.bool("i") {
            props.italic = Some(i);
        }
        if let Some(c) = r.child("solidFill").and_then(super::dml::color) {
            props.fill = Some(Fill::Solid(c));
        }
        if let Some(list) = r.child("effectLst") {
            let effects = super::dml::effects(list);
            props.effects = text_effects(effects.shadow, effects.glow, true);
        }
    }
    out
}

fn manual_layout(l: Option<&El>) -> Option<ManualLayout> {
    let m = l?.child("manualLayout")?;
    let f = |n: &str| m.child_val(n).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(-10.0, 10.0));
    let out = ManualLayout {
        inner: m.child_val("layoutTarget") == Some("inner"),
        x: f("x"),
        y: f("y"),
        width: f("w"),
        height: f("h"),
        x_edge: m.child_val("xMode") == Some("edge"),
        y_edge: m.child_val("yMode") == Some("edge"),
    };
    (out.x.is_some() || out.y.is_some() || out.width.is_some() || out.height.is_some()).then_some(out)
}

fn flag(e: &El, n: &str) -> Option<bool> {
    e.child(n).map(|v| v.attr("val").is_none_or(|v| v == "1" || v == "true"))
}

/// Standard label layout positions the box; the `c15` label extension additionally sizes it.
/// A point-level extension ignores x/y (MS-ODRAWXML 2.6.1.17).
fn label_layout(d: &El, group: bool) -> Option<ManualLayout> {
    let mut layout = manual_layout(d.child("layout")).and_then(|mut l| {
        // Standard data-label w/h are ignored; c15:layout provides their supported sizes.
        l.width = None;
        l.height = None;
        (l.x.is_some() || l.y.is_some()).then_some(l)
    });
    for ext in d
        .child("extLst")
        .into_iter()
        .flat_map(|e| e.children_named("ext"))
        .filter(|e| e.attr("uri").is_some_and(|uri| uri.eq_ignore_ascii_case("{CE6537A1-D6FC-4f65-9D91-7224C49458BB}")))
    {
        let Some(extra) = manual_layout(ext.child("layout")) else { continue };
        if extra.width.is_none() && extra.height.is_none() && (!group || (extra.x.is_none() && extra.y.is_none())) {
            continue;
        }
        let out = layout.get_or_insert_with(ManualLayout::default);
        out.width = extra.width.or(out.width);
        out.height = extra.height.or(out.height);
        if group {
            if extra.x.is_some() {
                out.x = extra.x;
                out.x_edge = false;
            }
            if extra.y.is_some() {
                out.y = extra.y;
                out.y_edge = false;
            }
        }
    }
    layout
}

fn data_labels(d: &El) -> DataLabels {
    data_labels_with(d, true)
}

fn data_labels_own(d: &El) -> DataLabels {
    data_labels_with(d, false)
}

fn data_labels_with(d: &El, points: bool) -> DataLabels {
    let f = |n: &str| flag(d, n).unwrap_or(false);
    let mut out = DataLabels {
        value: f("showVal"),
        position: d.child_val("dLblPos").and_then(LabelPos::from_ooxml),
        format: LabelFormat {
            category: f("showCatName"),
            series: f("showSerName"),
            percent: f("showPercent"),
            bubble_size: f("showBubbleSize"),
            legend_key: f("showLegendKey"),
            layout: label_layout(d, points),
            number_format: d.child("numFmt").filter(|n| n.bool("sourceLinked") != Some(true)).and_then(|n| n.attr("formatCode")).map(String::from),
            separator: d.child("separator").map(|s| s.text()),
            text: text_props(d.child("txPr")),
            fill: simple_fill(d.child("spPr")),
            stroke: pen(d.child("spPr")),
            deleted: vec![],
            points: vec![],
        },
    };
    if !points {
        return out;
    }
    if flag(d, "delete") == Some(true) {
        out.value = false;
        let f = &mut out.format;
        f.category = false;
        f.series = false;
        f.percent = false;
        f.bubble_size = false;
    }
    for l in d.children_named("dLbl").take(10_000) {
        let Some(i) = l.child("idx").and_then(|i| i.u32("val")) else { continue };
        if flag(l, "delete") == Some(true) {
            out.format.deleted.push(i as usize);
        } else if l.child("showVal").is_some()
            || l.child("separator").is_some()
            || l.child("spPr").is_some()
            || l.child("txPr").is_some()
            || label_layout(l, false).is_some()
        {
            let mut p = data_labels_own(l);
            let parent = &out.format;
            // What the point's label leaves out comes from the series' labels.
            // Keep the existing non-effect style fallback independent of new effects.
            let effects = p.format.text.props.effects.take();
            let spacing = p.format.text.props.spacing.take();
            if p.format.text == ChartText::default() {
                p.format.text = parent.text.clone();
                p.format.text.props.effects = None;
            }
            if effects.is_some() {
                p.format.text.props.effects = effects;
            }
            p.format.text.props.spacing = spacing.or(parent.text.props.spacing);
            p.format.text.inherit_effects(&parent.text);
            if p.position.is_none() {
                p.position = out.position;
            }
            if p.format.separator.is_none() {
                p.format.separator = parent.separator.clone();
            }
            if p.format.fill.is_none() {
                p.format.fill = parent.fill.clone();
            }
            if p.format.stroke.is_empty() {
                p.format.stroke = parent.stroke.clone();
            }
            // An explicit source-linked format clears the custom parent format.
            if l.child("numFmt").is_none() {
                p.format.number_format = parent.number_format.clone();
            }
            let inherited = [out.value, parent.category, parent.series, parent.percent, parent.bubble_size, parent.legend_key];
            let pf = &mut p.format;
            for ((name, field), inherited) in [
                ("showVal", &mut p.value),
                ("showCatName", &mut pf.category),
                ("showSerName", &mut pf.series),
                ("showPercent", &mut pf.percent),
                ("showBubbleSize", &mut pf.bubble_size),
                ("showLegendKey", &mut pf.legend_key),
            ]
            .into_iter()
            .zip(inherited)
            {
                if l.child(name).is_none() {
                    *field = inherited;
                }
            }
            out.format.points.push(PointLabels { index: i as usize, labels: p });
        }
    }
    out
}

fn tick(v: &str) -> TickMark {
    match v {
        "none" => TickMark::None,
        "in" => TickMark::In,
        "out" => TickMark::Out,
        _ => TickMark::Cross,
    }
}

fn axis(a: &El) -> Axis {
    let num = |e: Option<&El>, n: &str| e.and_then(|e| e.child_val(n)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let sc = a.child("scaling");
    Axis {
        id: a.child("axId").and_then(|i| i.u32("val")).unwrap_or(0),
        kind: match a.local() {
            "valAx" => AxisKind::Value,
            "dateAx" => AxisKind::Date,
            "serAx" => AxisKind::Series,
            _ => AxisKind::Category,
        },
        position: match a.child_val("axPos").unwrap_or("b") {
            "l" => AxisPos::Left,
            "r" => AxisPos::Right,
            "t" => AxisPos::Top,
            _ => AxisPos::Bottom,
        },
        hidden: flag(a, "delete").unwrap_or(false),
        reversed: sc.and_then(|s| s.child_val("orientation")) == Some("maxMin"),
        min: num(sc, "min"),
        max: num(sc, "max"),
        major: num(Some(a), "majorUnit").filter(|v| *v > 0.0),
        minor: num(Some(a), "minorUnit").filter(|v| *v > 0.0),
        log_base: num(sc, "logBase").filter(|v| *v >= 2.0),
        number_format: a.child("numFmt").and_then(|n| n.attr("formatCode")).map(String::from),
        major_tick: Some(tick(a.child_val("majorTickMark").unwrap_or("cross"))),
        minor_tick: Some(tick(a.child_val("minorTickMark").unwrap_or("cross"))),
        label_position: Some(match a.child_val("tickLblPos").unwrap_or("nextTo") {
            "low" => TickLabelPos::Low,
            "high" => TickLabelPos::High,
            "none" => TickLabelPos::None,
            _ => TickLabelPos::NextTo,
        }),
        stroke: simple_line(a.child("spPr")),
        major_gridlines: a.child("majorGridlines").map(|g| pen(g.child("spPr"))),
        minor_gridlines: a.child("minorGridlines").map(|g| pen(g.child("spPr"))),
        text: text_props(a.child("txPr")),
        title: a.child("title").map(|t| rich_text(t).unwrap_or_else(|| "Axis Title".into())),
        title_format: ElementFormat {
            text: a.child("title").map(|t| text_props(t.path(&["tx", "rich"]).or_else(|| t.child("txPr")))).unwrap_or_default(),
            ..Default::default()
        },
        cross_axis: a.child("crossAx").and_then(|i| i.u32("val")).unwrap_or(0),
        crosses: a.child_val("crosses").map(|v| match v {
            "min" => Crosses::Min,
            "max" => Crosses::Max,
            _ => Crosses::AutoZero,
        }),
        crosses_at: num(Some(a), "crossesAt"),
        cross_between: a.child_val("crossBetween").map(|v| if v == "between" { CrossBetween::Between } else { CrossBetween::MidCat }),
        label_skip: a.child("tickLblSkip").and_then(|v| v.u32("val")).filter(|v| *v > 0),
        label_offset: num(Some(a), "lblOffset"),
    }
}

/// The box of a title or a legend: its text, place, overlay, fill and border.
fn element_format(e: &El, text: Option<&El>) -> ElementFormat {
    ElementFormat {
        text: text_props(text),
        fill: simple_fill(e.child("spPr")),
        stroke: pen(e.child("spPr")),
        layout: manual_layout(e.child("layout")),
        overlay: flag(e, "overlay").unwrap_or(false),
        ..Default::default()
    }
}

/// Formatting of the chart (layout, axes, text, borders).
fn chart_format(c: &mut Chart, root: &El, ch: &El, pa: &El) {
    c.rounded_corners = flag(root, "roundedCorners").unwrap_or(false);
    c.chart_area.stroke = pen(root.child("spPr"));
    c.plot_area.stroke = pen(pa.child("spPr"));
    c.chart_area.effects = shadow_effects(root.child("spPr"));
    c.plot_area.effects = shadow_effects(pa.child("spPr"));
    c.text = text_props(root.child("txPr"));
    c.plot_area.layout = manual_layout(pa.child("layout"));
    c.blanks_as = ch.child_val("dispBlanksAs").map(String::from);
    if let Some(t) = ch.child("title") {
        c.title_format = element_format(t, t.path(&["tx", "rich"]).or_else(|| t.child("txPr")));
    }
    if let Some(l) = ch.child("legend") {
        c.legend_format = element_format(l, l.child("txPr"));
        for e in l.children_named("legendEntry") {
            if flag(e, "delete") == Some(true)
                && let Some(i) = e.child("idx").and_then(|i| i.u32("val"))
            {
                c.legend_deleted.push(i as usize);
            }
        }
    }
    for a in pa.elements().filter(|a| matches!(a.local(), "valAx" | "catAx" | "dateAx" | "serAx")).take(16) {
        c.axes.push(axis(a));
    }
    if let Some(v) = ch.child("view3D") {
        let num = |n: &str, d: f64| v.child(n).and_then(|x| x.f64("val")).filter(|x| x.is_finite()).unwrap_or(d);
        c.view3d = Some(View3d {
            rotation_x: num("rotX", 15.0).clamp(-90.0, 90.0),
            rotation_y: num("rotY", 20.0).rem_euclid(360.0),
            depth: Some(num("depthPercent", 100.0).clamp(20.0, 2000.0) / 100.0),
        });
    }
    let mut group_labels = None;
    for g in pa.elements().filter(|g| g.local().ends_with("Chart")) {
        if g.local().contains("3D") {
            c.three_d = true;
        }
        if group_labels.is_none()
            && let Some(d) = g.child("dLbls")
        {
            group_labels = Some(data_labels(d));
        }
        if let Some(l) = g.child("dropLines") {
            c.drop_lines = Some(pen(l.child("spPr")));
        }
        if let Some(l) = g.child("hiLowLines") {
            c.hi_low_lines = Some(pen(l.child("spPr")));
        }
        if let Some(l) = g.child("serLines") {
            c.series_lines = Some(pen(l.child("spPr")));
        }
        if let Some(u) = g.child("upDownBars") {
            let gap = u.child("gapWidth").and_then(|v| v.f64("val")).unwrap_or(150.0) / 100.0;
            let bars = |n: &str| u.child(n);
            c.up_down_bars = Some(UpDownBars {
                gap_width: Some(gap.clamp(0.0, 5.0)),
                up: bars("upBars").and_then(|b| simple_fill(b.child("spPr"))),
                down: bars("downBars").and_then(|b| simple_fill(b.child("spPr"))),
                up_stroke: bars("upBars").map(|b| pen(b.child("spPr"))).unwrap_or_default(),
                down_stroke: bars("downBars").map(|b| pen(b.child("spPr"))).unwrap_or_default(),
            });
        }
        if let Some(a) = g.child("firstSliceAng").and_then(|v| v.f64("val")) {
            c.first_slice_angle = a.clamp(0.0, 360.0);
        }
        if let Some(s) = g.child_val("scatterStyle") {
            c.scatter_style = Some(s.to_string());
        }
        if let Some(s) = g.child_val("radarStyle") {
            c.radar_style = Some(s.to_string());
        }
        if g.is("ofPieChart") {
            c.of_pie = Some(g.child_val("ofPieType").unwrap_or("pie").to_string());
            c.second_pie_size = g.child("secondPieSize").and_then(|v| v.f64("val")).map(|v| v.clamp(5.0, 200.0) / 100.0);
            c.split_pos = g.child("splitPos").and_then(|v| v.f64("val"));
            c.split_type = g.child_val("splitType").map(String::from);
        }
        if let Some(b) = g.child("bubbleScale").and_then(|v| v.f64("val")) {
            c.bubble_scale = Some(b.clamp(0.0, 300.0) / 100.0);
        }
    }
    // The group's labels: whether they show the values is read with the series.
    if let Some(l) = group_labels {
        c.labels.position = l.position;
        c.labels.format = l.format;
    }
    if let Some(t) = pa.child("dTable") {
        c.data_table = Some(DataTable {
            horizontal: flag(t, "showHorzBorder").unwrap_or(false),
            vertical: flag(t, "showVertBorder").unwrap_or(false),
            outline: flag(t, "showOutline").unwrap_or(false),
            keys: flag(t, "showKeys").unwrap_or(false),
            stroke: pen(t.child("spPr")),
            text: text_props(t.child("txPr")),
        });
    }
}

fn rich_text(t: &El) -> Option<String> {
    let tx = t.child("tx")?;
    if let Some(r) = tx.child("rich") {
        let s = r.children_named("p").map(|p| p.text()).collect::<Vec<_>>().join("\n");
        return Some(s);
    }
    tx.find("v").map(|v| v.text())
}

/// String values from `c:cat`/`c:tx` (str or num refs, caches or literals).
fn strings(e: &El) -> Vec<String> {
    let cache = e.find("strCache").or_else(|| e.find("numCache")).or_else(|| e.find("strLit")).or_else(|| e.find("numLit"));
    if let Some(c) = cache {
        let n = c.child("ptCount").and_then(|p| p.u32("val")).unwrap_or(0).min(100_000) as usize;
        let mut out = vec![String::new(); n];
        for pt in c.children_named("pt").take(100_000) {
            let i = pt.u32("idx").unwrap_or(0) as usize;
            let v = pt.child("v").map(|v| v.text()).unwrap_or_default();
            if i >= out.len() {
                if i >= 100_000 {
                    continue;
                }
                out.resize(i + 1, String::new());
            }
            if let Some(s) = out.get_mut(i) {
                *s = v;
            }
        }
        return out;
    }
    if let Some(ml) = e.find("multiLvlStrCache") {
        // Use the innermost level.
        if let Some(l) = ml.child("lvl") {
            return l.children_named("pt").map(|p| p.child("v").map(|v| v.text()).unwrap_or_default()).collect();
        }
    }
    if let Some(v) = e.child("v") {
        return vec![v.text()];
    }
    vec![]
}

fn numbers(e: &El) -> Vec<Option<f64>> {
    strings(e).into_iter().map(|s| s.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect()
}

/// Restore marker pictures when comparing a kept chart against its current model.
pub(crate) fn kept_marker_pictures(root: &El, chart: &mut Chart, rels: &[kition_slide_model::KeptRel]) {
    let picture = |marker: Option<&El>| {
        let bf = marker?.path(&["spPr", "blipFill"])?;
        let blip = bf.child("blip")?;
        let id = blip.attr("r:embed").or_else(|| blip.attr("r:link"))?;
        let media = rels.iter().find(|r| r.id == id && r.rel_type.ends_with("/image")).map(kition_slide_model::style::rel_media)?;
        Some(Fill::Picture(Box::new(super::dml::blip_fill_with_media(bf, media))))
    };
    let Some(pa) = root.path(&["chart", "plotArea"]) else { return };
    let series = pa.elements().filter(|g| g.local().ends_with("Chart")).flat_map(|g| g.children_named("ser").take(1000));
    for (element, series) in series.zip(chart.series.iter_mut()) {
        if let Some(fill) = picture(element.child("marker")) {
            series.marker_fill = Some(fill);
        }
        for point in element.children_named("dPt") {
            let Some(index) = point.child("idx").and_then(|index| index.u32("val")) else {
                continue;
            };
            if let Some(fill) = picture(point.child("marker")) {
                series.point_mut(index as usize).marker_fill = Some(fill);
            }
        }
    }
}

/// The picture the chart area of the kept part `root` is filled with, by the relationships kept with
/// the part.
pub(crate) fn kept_area_picture(root: &El, rels: &[kition_slide_model::KeptRel]) -> Option<Fill> {
    let bf = root.path(&["spPr", "blipFill"])?;
    let blip = bf.child("blip")?;
    let id = blip.attr("r:embed").or_else(|| blip.attr("r:link"))?;
    let media = rels.iter().find(|r| r.id == id && r.rel_type.ends_with("/image")).map(kition_slide_model::style::rel_media)?;
    Some(Fill::Picture(Box::new(super::dml::blip_fill_with_media(bf, media))))
}

/// Resolve chart, series, point, and marker picture fills using the chart relationships.
pub(crate) fn picture_fills(imp: &mut super::Imp, name: &str, bytes: &[u8], chart: &mut Chart) {
    let Ok(doc) = crate::xml::parse(bytes) else { return };
    let part = super::Part::new(imp.pkg, name, &doc);
    let mut root = doc.root.clone();
    super::resolve_mc(&mut root, 0);
    let blip = |imp: &mut super::Imp, sp: Option<&El>| -> Option<Fill> {
        let bf = sp?.child("blipFill")?;
        super::dml::blip_fill(imp, &part, bf).map(|p| Fill::Picture(Box::new(p)))
    };
    if let Some(f) = blip(imp, root.child("spPr")) {
        chart.chart_area.fill = Some(f);
    }
    if let Some(f) = blip(imp, root.path(&["chart", "plotArea", "spPr"])) {
        chart.plot_area.fill = Some(f);
    }
    // Series and points, in the order `chart_from` reads them.
    let Some(pa) = root.path(&["chart", "plotArea"]) else { return };
    let sers = pa.elements().filter(|g| g.local().ends_with("Chart")).flat_map(|g| g.children_named("ser").take(1000));
    for (ser, s) in sers.zip(chart.series.iter_mut()) {
        if let Some(f) = blip(imp, ser.child("spPr")) {
            s.fill = Some(f);
        }
        if let Some(f) = blip(imp, ser.path(&["marker", "spPr"])) {
            s.marker_fill = Some(f);
        }
        for dp in ser.children_named("dPt") {
            let Some(i) = dp.child("idx").and_then(|i| i.u32("val")) else { continue };
            if let Some(f) = blip(imp, dp.child("spPr")) {
                s.point_mut(i as usize).fill = Some(f);
            }
            if let Some(fill) = blip(imp, dp.path(&["marker", "spPr"])) {
                s.point_mut(i as usize).marker_fill = Some(fill);
            }
        }
    }
}

/// The colour scheme of a chart's theme override part (`a:themeOverride/a:clrScheme`).
pub fn theme_override_scheme(bytes: &[u8]) -> Option<kition_slide_color::ColorScheme> {
    use kition_slide_color::{Rgb, SchemeSlot};
    use kition_slide_model::ColorBase;
    let doc = crate::xml::parse(bytes).ok()?;
    let cs = doc.root.child("clrScheme")?;
    let mut scheme = kition_slide_color::scheme(cs.attr("name").unwrap_or(""), [Rgb(0, 0, 0); 12]);
    let mut any = false;
    for slot in SchemeSlot::SCHEME {
        let c = cs.child(kition_office_core::drawingml::scheme_slot_ooxml(slot)).and_then(super::dml::color)?;
        // Kept as written (an RGB, system or preset colour); one that names a scheme slot makes
        // the override unreadable.
        if matches!(c.base, ColorBase::Theme(_)) {
            return None;
        }
        scheme.set(slot, c);
        any = true;
    }
    any.then_some(scheme)
}

/// Read a chart and renumber its relationships. A missing workbook can be rebuilt from
/// the data in the chart. A drawing needs all its parts.
pub fn read_chart_part(bytes: &[u8], external: &mut dyn FnMut(&str) -> Option<String>, missing_drawing: impl FnOnce()) -> Option<Chart> {
    let doc = crate::xml::parse(bytes).ok()?;
    let mut keep = doc.root.clone();
    let mut root = doc.root;
    super::resolve_mc(&mut root, 0);
    if !root.is("chartSpace") {
        return None;
    }
    let mut c = chart_from(&root)?;
    crate::chart_ext::read(&root, &mut c);
    // Kept as the export writes it back (without the parts it cannot carry), so a saved file
    // reads back with the same text.
    let mut mapped = keep.clone();
    if super::map_rel_refs(&mut mapped, external) {
        keep = mapped;
    } else {
        keep.remove_all(&["externalData"]);
        // An absent workbook must not stop us reaching the drawing that follows it.
        if keep.find("userShapes").is_some() && !super::map_rel_refs(&mut keep, external) {
            missing_drawing();
            return None;
        }
    }
    let mut w = crate::xml::W::new();
    w.raw(&keep.to_xml());
    c.kept.xml = Some(String::from_utf8_lossy(&w.finish()).into_owned());
    Some(c)
}

pub(crate) fn chart_from(root: &El) -> Option<Chart> {
    let ch = root.child("chart")?;
    let pa = ch.child("plotArea")?;
    let mut c = Chart { style: root.child_val("style").and_then(|v| v.parse().ok()), ..Default::default() };
    if let Some(t) = ch.child("title") {
        c.title = Some(rich_text(t).unwrap_or_else(|| "Chart Title".into()));
    }
    if ch.child("autoTitleDeleted").and_then(|a| a.bool("val")) == Some(true) {
        c.title = None;
    }
    c.legend = ch.child("legend").map(|l| LegendPos::from_ooxml(l.child_val("legendPos").unwrap_or("r")));
    c.chart_area.fill = simple_fill(root.child("spPr"));
    c.plot_area.fill = simple_fill(pa.child("spPr"));

    let mut kinds: Vec<(PlotKind, Grouping)> = vec![];
    let mut cat_format = None;
    for g in pa.elements() {
        let name = g.local();
        if !name.ends_with("Chart") {
            continue;
        }
        let grouping = g.child_val("grouping").unwrap_or("clustered");
        let kind = match name {
            "barChart" | "bar3DChart" => {
                let bar = g.child_val("barDir") == Some("bar");
                match (bar, grouping) {
                    (false, "stacked") => PlotKind::StackedColumn,
                    (false, "percentStacked") => PlotKind::PercentColumn,
                    (false, _) => PlotKind::Column,
                    (true, "stacked") => PlotKind::StackedBar,
                    (true, "percentStacked") => PlotKind::PercentBar,
                    (true, _) => PlotKind::Bar,
                }
            }
            "lineChart" | "line3DChart" => {
                let markers = g.child_val("marker").is_some_and(|v| v == "1" || v == "true")
                    && g.children_named("ser").all(|s| s.path(&["marker", "symbol"]).and_then(|m| m.attr("val")) != Some("none"));
                match grouping {
                    "stacked" | "percentStacked" => PlotKind::StackedLine,
                    _ if markers => PlotKind::LineMarkers,
                    _ => PlotKind::Line,
                }
            }
            "areaChart" | "area3DChart" => {
                if matches!(grouping, "stacked" | "percentStacked") {
                    PlotKind::StackedArea
                } else {
                    PlotKind::Area
                }
            }
            "pieChart" | "pie3DChart" | "ofPieChart" => PlotKind::Pie,
            "doughnutChart" => PlotKind::Doughnut,
            "scatterChart" => PlotKind::Scatter,
            "bubbleChart" => PlotKind::Bubble,
            "radarChart" => {
                if g.child_val("radarStyle") == Some("filled") {
                    PlotKind::FilledRadar
                } else {
                    PlotKind::Radar
                }
            }
            "stockChart" => PlotKind::Stock,
            "surfaceChart" | "surface3DChart" => PlotKind::Surface,
            _ => continue,
        };
        if let Some(v) = g.child_val("varyColors") {
            c.vary_colors = v == "1" || v == "true";
        }
        if let Some(v) = g.child_val("gapWidth").and_then(|v| v.parse::<f64>().ok()) {
            c.gap_width = Some((v / 100.0).clamp(0.0, 5.0));
        }
        if let Some(v) = g.child_val("overlap").and_then(|v| v.parse::<f64>().ok()) {
            c.overlap = Some((v / 100.0).clamp(-1.0, 1.0));
        }
        if let Some(v) = g.child_val("holeSize").and_then(|v| v.parse::<f64>().ok()) {
            c.hole_size = Some((v / 100.0).clamp(0.0, 0.9));
        }
        if g.path(&["dLbls", "showVal"]).and_then(|v| v.bool("val")) == Some(true) {
            c.labels.value = true;
        }
        // A plot's grouping: stacked, stacked to 100%, or not.
        let grouping = if kind.kind().stacks() { Grouping::from_ooxml(grouping) } else { Grouping::Clustered };
        kinds.push((kind, grouping));
        for s in g.children_named("ser").take(1000) {
            let mut ser = Series {
                name: SeriesName::Text(s.child("tx").map(strings).and_then(|v| v.into_iter().next()).unwrap_or_default()),
                fill: simple_fill(s.child("spPr")),
                stroke: pen(s.child("spPr")),
                // The series flag takes precedence over the scatter group's default.
                smooth: s
                    .child("smooth")
                    .and_then(|v| v.bool("val"))
                    .unwrap_or_else(|| kind == PlotKind::Scatter && g.child_val("scatterStyle").is_some_and(|v| v.starts_with("smooth"))),
                marker: s.path(&["marker", "symbol"]).and_then(|m| m.attr("val")).map(String::from),
                kind: Some(kind.kind()),
                grouping: Some(grouping).filter(|g| !g.is_clustered()),
                ..Default::default()
            };
            ser.index = s.child("idx").and_then(|i| i.u32("val"));
            ser.axes = g.children_named("axId").filter_map(|a| a.u32("val")).collect();
            ser.labels = s.child("dLbls").map(data_labels);
            ser.effects = shadow_effects(s.child("spPr"));
            // The first set in each direction is `errorBars` / `xErrorBars`, the rest follow in
            // the part's order.
            for (along_x, bars) in s.children_named("errBars").take(64).map(err_bars) {
                let (slot, more) =
                    if along_x { (&mut ser.x_error_bars, &mut ser.more_x_error_bars) } else { (&mut ser.error_bars, &mut ser.more_error_bars) };
                match slot {
                    None => *slot = Some(bars),
                    Some(_) => more.push(bars),
                }
            }
            let mut trendlines = s.children_named("trendline").take(8).map(trendline);
            ser.trendline = trendlines.next();
            ser.more_trendlines = trendlines.collect();
            ser.invert_if_negative = flag(s, "invertIfNegative").unwrap_or(false);
            ser.explosion = s.child("explosion").and_then(|v| v.f64("val")).map(|v| (v / 100.0).clamp(0.0, 4.0)).unwrap_or(0.0);
            if let Some(m) = s.child("marker") {
                ser.marker_size = m.child("size").and_then(|v| v.f64("val")).filter(|v| v.is_finite()).map(|v| v.clamp(2.0, 72.0));
                ser.marker_fill = simple_fill(m.child("spPr"));
                ser.marker_stroke = simple_line(m.child("spPr"));
                ser.marker_effects = m.path(&["spPr", "effectLst"]).map(super::dml::effects);
            }
            for dp in s.children_named("dPt").take(10_000) {
                let Some(i) = dp.child("idx").and_then(|i| i.u32("val")) else { continue };
                let mut p = DataPoint { index: i as usize, fill: simple_fill(dp.child("spPr")), ..Default::default() };
                if let Some(marker) = dp.child("marker") {
                    p.marker = marker.child_val("symbol").map(String::from);
                    p.marker_size = marker.child("size").and_then(|v| v.f64("val")).filter(|v| v.is_finite()).map(|v| v.clamp(2.0, 72.0));
                    p.marker_fill = simple_fill(marker.child("spPr"));
                    p.marker_stroke = simple_line(marker.child("spPr"));
                    p.marker_effects = marker.path(&["spPr", "effectLst"]).map(super::dml::effects);
                }
                p.stroke = pen(dp.child("spPr"));
                p.effects = shadow_effects(dp.child("spPr"));
                p.explosion = dp.child("explosion").and_then(|v| v.f64("val")).map(|e| (e / 100.0).clamp(0.0, 4.0));
                if kind.draws_line() {
                    fold_point_colour(&mut p);
                }
                // A point's first `c:dPt` counts.
                if ser.point(p.index).is_none() && p != (DataPoint { index: p.index, ..Default::default() }) {
                    ser.points.push(p);
                }
            }
            if kind.draws_line() {
                fold_line_colour(&mut ser, kind);
            }
            if let Some(cat) = s.child("cat").or_else(|| s.child("xVal")) {
                let cats = strings(cat);
                if matches!(kind, PlotKind::Scatter | PlotKind::Bubble) {
                    ser.x_values = Some(NumberData::Values(cats.iter().map(|v| v.trim().parse::<f64>().ok()).collect()));
                }
                if c.categories.is_empty() {
                    c.categories = cats;
                    cat_format =
                        cat.find("numCache").and_then(|n| n.child("formatCode")).map(|f| f.text()).filter(|f| !f.is_empty() && f != "General");
                }
            }
            if let Some(v) = s.child("val").or_else(|| s.child("yVal")) {
                ser.values = NumberData::Values(numbers(v));
                ser.number_format = v.find("formatCode").map(|f| f.text()).filter(|f| !f.is_empty() && f != "General");
            }
            if let Some(b) = s.child("bubbleSize") {
                ser.sizes = Some(NumberData::Values(numbers(b)));
            }
            c.series.push(ser);
        }
    }
    let (first, grouping) = *kinds.first()?;
    (c.kind, c.grouping) = (first.kind(), grouping);
    // A chart of one type: its series have no type of their own.
    if kinds.iter().all(|(k, g)| k.kind() == c.kind && *g == c.grouping) {
        for s in &mut c.series {
            (s.kind, s.grouping) = (None, None);
        }
    }
    // A title without text of its own names the only series.
    if let Some(t) = ch.child("title")
        && rich_text(t).is_none()
        && c.title.is_some()
        && let [only] = c.series.as_slice()
        && !only.title().is_empty()
    {
        c.title = Some(only.title().to_string());
    }
    chart_format(&mut c, root, ch, pa);
    c.category_format = cat_format;
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_slide_model::chart::{ChartExt, LabelsExt};

    const NS: &str =
        r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

    fn read(body: &str) -> Chart {
        let xml = format!(r#"<c:chartSpace {NS}><c:chart>{body}</c:chart></c:chartSpace>"#);
        read_chart_part(xml.as_bytes(), &mut |_| None, || panic!("unexpected drawing")).expect("chart")
    }

    #[test]
    fn chart_tracking_reads_signed_values_zero_overrides_and_label_inheritance() {
        for (value, expected) in [("120", Some(1.2)), ("-75", Some(-0.75)), ("0", Some(0.0)), ("NaN", None), ("inf", None)] {
            let xml = format!(r#"<c:txPr {NS}><a:p><a:pPr><a:defRPr spc="{value}"/></a:pPr></a:p></c:txPr>"#);
            let doc = crate::xml::parse(xml.as_bytes()).unwrap();
            assert_eq!(text_props(Some(&doc.root)).props.spacing, expected);
        }
        let chart = read(
            r#"<c:title><c:tx><c:rich><a:p><a:pPr><a:defRPr spc="150"/></a:pPr>
            <a:r><a:rPr spc="0"/><a:t>Title</a:t></a:r></a:p></c:rich></c:tx></c:title>
            <c:plotArea><c:barChart><c:ser><c:idx val="0"/><c:dLbls>
            <c:dLbl><c:idx val="0"/><c:txPr><a:p><a:pPr><a:defRPr sz="1800"/></a:pPr></a:p></c:txPr></c:dLbl>
            <c:dLbl><c:idx val="1"/><c:txPr><a:p><a:pPr><a:defRPr spc="0"/></a:pPr></a:p></c:txPr></c:dLbl>
            <c:txPr><a:p><a:pPr><a:defRPr sz="1200" b="1" spc="125"/></a:pPr></a:p></c:txPr>
            <c:showVal val="1"/></c:dLbls></c:ser></c:barChart></c:plotArea>"#,
        );
        assert_eq!(chart.title_format.text.props.spacing, Some(0.0));
        let labels = chart.series[0].labels.as_ref().unwrap();
        assert_eq!(labels.point(0).unwrap().format.text.props.spacing, Some(1.25));
        assert_eq!(labels.point(0).unwrap().format.text.props.font_size, Some(18.0));
        let zero = &labels.point(1).unwrap().format.text.props;
        assert_eq!(zero.spacing, Some(0.0));
        assert_eq!(zero.font_size, Some(12.0));
        assert_eq!(zero.bold, Some(true));
    }

    #[test]
    fn separator_only_point_labels_override_empty_or_custom_and_inherit_other_fields() {
        let c = read(
            r#"<c:plotArea><c:barChart><c:ser><c:idx val="0"/><c:dLbls>
            <c:dLbl><c:idx val="0"/><c:separator>; </c:separator></c:dLbl>
            <c:dLbl><c:idx val="1"/><c:separator/></c:dLbl>
            <c:dLbl><c:idx val="2"/><c:showVal val="0"/></c:dLbl>
            <c:dLbl><c:idx val="3"/></c:dLbl>
            <c:dLbl><c:idx val="4"/><c:delete val="1"/><c:separator>ignored</c:separator></c:dLbl>
            <c:numFmt formatCode="0.00" sourceLinked="0"/>
            <c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1200" b="1"/></a:pPr></a:p></c:txPr>
            <c:dLblPos val="inEnd"/><c:showVal val="1"/><c:showCatName val="1"/>
            <c:separator> / </c:separator></c:dLbls></c:ser></c:barChart></c:plotArea>"#,
        );
        let labels = c.series[0].labels.as_ref().unwrap();
        assert_eq!(labels.format.points.len(), 3);
        for (index, separator) in [(0, "; "), (1, "")] {
            let point = labels.point(index).unwrap();
            assert_eq!(point.format.separator.as_deref(), Some(separator));
            assert!(point.value && point.format.category);
            assert_eq!(point.format.number_format.as_deref(), Some("0.00"));
            assert_eq!(point.position, Some(LabelPos::InsideEnd));
            assert_eq!(point.format.text.props.font_size, Some(12.0));
            assert_eq!(point.format.text.props.bold, Some(true));
        }
        let inherited = labels.point(2).unwrap();
        assert!(!inherited.value && inherited.format.category);
        assert_eq!(inherited.format.separator.as_deref(), Some(" / "));
        assert_eq!(labels.point(3).unwrap().format.separator.as_deref(), Some(" / "));
        assert!(labels.point(4).is_none(), "a deleted label stays deleted even with a separator");
    }

    #[test]
    fn chart_run_effect_lists_replace_defaults_and_point_labels_inherit_only_when_undefined() {
        let c = read(
            r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:pPr><a:defRPr>
            <a:effectLst><a:glow rad="25400"><a:srgbClr val="FF0000"/></a:glow></a:effectLst>
            </a:defRPr></a:pPr><a:r><a:rPr><a:effectLst/></a:rPr><a:t>Title</a:t></a:r></a:p></c:rich></c:tx></c:title>
            <c:plotArea><c:barChart><c:dLbls>
            <c:dLbl><c:idx val="0"/><c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1400"/></a:pPr></a:p></c:txPr></c:dLbl>
            <c:dLbl><c:idx val="1"/><c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr><a:effectLst/></a:defRPr></a:pPr></a:p></c:txPr></c:dLbl>
            <c:dLbl><c:idx val="2"/><c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr><a:effectLst>
            <a:glow rad="12700"><a:srgbClr val="00FF00"/></a:glow></a:effectLst></a:defRPr></a:pPr></a:p></c:txPr></c:dLbl>
            <c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1000"><a:effectLst>
            <a:outerShdw blurRad="50800" dist="38100" dir="2700000" algn="tl" rotWithShape="0">
            <a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw>
            </a:effectLst></a:defRPr></a:pPr></a:p></c:txPr><c:showVal val="1"/>
            </c:dLbls></c:barChart></c:plotArea>"#,
        );
        assert!(c.title_format.text.effects_explicit() && c.title_format.text.glow().is_none());
        let labels = c.group_labels().unwrap();
        let shadow = labels.format.text.shadow().unwrap();
        assert_eq!((shadow.blur, shadow.distance, shadow.angle), (4.0, 3.0, 45.0));
        let partial = &labels.point(0).unwrap().format.text;
        assert_eq!(partial.props.font_size, Some(14.0));
        assert_eq!(partial.shadow(), labels.format.text.shadow());
        let empty = &labels.point(1).unwrap().format.text;
        assert!(empty.effects_explicit() && empty.shadow().is_none() && empty.glow().is_none());
        assert_eq!(empty.props.font_size, Some(10.0));
        let glow = &labels.point(2).unwrap().format.text;
        assert!(glow.effects_explicit() && glow.shadow().is_none());
        assert_eq!(glow.props.font_size, Some(10.0));
        assert_eq!(glow.glow().unwrap().size, 1.0);
    }

    #[test]
    fn data_label_layout_separates_standard_position_and_extension_size() {
        let c = read(
            r#"<c:plotArea><c:barChart><c:ser><c:idx val="0"/>
            <c:dLbls><c:dLbl><c:idx val="0"/><c:layout><c:manualLayout>
            <c:xMode val="edge"/><c:x val="0.2"/><c:y val="-0.1"/><c:w val="0.9"/>
            </c:manualLayout></c:layout><c:extLst>
            <c:ext uri="unrelated"><f:layout><c:manualLayout><c:w val="0.8"/></c:manualLayout></f:layout></c:ext>
            <c:ext uri="{CE6537A1-D6FC-4f65-9D91-7224C49458BB}"><c15:layout><c:manualLayout>
            <c:x val="0.7"/><c:y val="0.6"/><c:w val="0.12"/><c:h val="0.08"/>
            </c:manualLayout></c15:layout></c:ext></c:extLst></c:dLbl><c:showVal val="1"/></c:dLbls>
            </c:ser></c:barChart></c:plotArea>"#,
        );
        let point = c.series[0].labels.as_ref().unwrap().point(0).unwrap();
        assert!(point.value, "layout-only override inherits the series' value flag");
        let layout = point.format.layout.as_ref().unwrap();
        assert_eq!((layout.x, layout.y, layout.width, layout.height), (Some(0.2), Some(-0.1), Some(0.12), Some(0.08)));
        assert!(layout.x_edge);
        assert!(!layout.y_edge);
    }

    #[test]
    fn layout_only_labels_inherit_formats_and_flags_individually() {
        let c = read(
            r#"<c:plotArea><c:barChart><c:ser><c:idx val="0"/><c:dLbls>
            <c:dLbl><c:idx val="0"/><c:layout><c:manualLayout><c:x val="0.1"/></c:manualLayout></c:layout>
            <c:showCatName val="1"/><c:showPercent val="0"/></c:dLbl>
            <c:dLbl><c:idx val="1"/><c:layout><c:manualLayout><c:y val="0.1"/></c:manualLayout></c:layout>
            <c:numFmt formatCode="General" sourceLinked="1"/><c:showVal val="0"/><c:showLegendKey val="0"/></c:dLbl>
            <c:dLbl><c:idx val="2"/><c:layout><c:manualLayout><c:x val="0.2"/></c:manualLayout></c:layout>
            <c:numFmt formatCode="0.000" sourceLinked="0"/></c:dLbl>
            <c:numFmt formatCode="0.00" sourceLinked="0"/><c:showVal val="1"/><c:showCatName val="0"/>
            <c:showSerName val="1"/><c:showPercent val="1"/><c:showBubbleSize val="1"/><c:showLegendKey val="1"/>
            </c:dLbls></c:ser></c:barChart></c:plotArea>"#,
        );
        let labels = c.series[0].labels.as_ref().unwrap();
        let point = labels.point(0).unwrap();
        let pf = &point.format;
        assert_eq!(pf.number_format.as_deref(), Some("0.00"));
        assert!(point.value && pf.category && pf.series && pf.bubble_size && pf.legend_key);
        assert!(!pf.percent, "explicit false overrides the parent's true flag");
        let linked = labels.point(1).unwrap();
        let lf = &linked.format;
        assert!(lf.number_format.is_none(), "sourceLinked clears the parent's custom format");
        assert!(!linked.value && !lf.category && !lf.legend_key);
        assert!(lf.series && lf.percent && lf.bubble_size);
        assert_eq!(labels.point(2).unwrap().format.number_format.as_deref(), Some("0.000"));
    }

    #[test]
    fn unrelated_label_extensions_and_standard_sizes_do_not_create_overrides() {
        let c = read(
            r#"<c:plotArea><c:barChart><c:ser><c:idx val="0"/>
            <c:dLbls><c:dLbl><c:idx val="0"/><c:layout><c:manualLayout><c:w val="0.4"/></c:manualLayout></c:layout>
            <c:extLst><c:ext uri="unrelated"><f:layout><c:manualLayout><c:h val="0.3"/></c:manualLayout></f:layout></c:ext></c:extLst>
            </c:dLbl><c:showVal val="1"/></c:dLbls></c:ser></c:barChart></c:plotArea>"#,
        );
        let labels = c.series[0].labels.as_ref().unwrap();
        assert!(labels.format.points.is_empty());
        assert!(labels.point(0).unwrap().format.layout.is_none());
    }

    #[test]
    fn chart_title_keeps_script_typefaces_and_run_overrides() {
        let c = read(
            r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1600">
            <a:latin typeface="Example Latin"/><a:ea typeface="Example East Asian"/><a:cs typeface="Example Complex"/>
            </a:defRPr></a:pPr><a:r><a:rPr><a:latin typeface="Example Override"/></a:rPr><a:t>Title</a:t></a:r>
            </a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/></c:barChart></c:plotArea>"#,
        );
        let text = &c.title_format.text.props;
        assert_eq!(text.font_family.as_deref(), Some("Example Override"));
        assert_eq!(text.font_family_east_asian.as_deref(), Some("Example East Asian"));
        assert_eq!(text.font_family_complex_script.as_deref(), Some("Example Complex"));
        assert_eq!(text.font_size, Some(16.0));
    }

    #[test]
    fn reads_layouts_axes_labels_and_series_formatting() {
        let c = read(
            r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1600" b="1"/></a:pPr><a:r><a:t>T</a:t></a:r></a:p></c:rich></c:tx>
            <c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.1"/><c:y val="0.05"/></c:manualLayout></c:layout><c:overlay val="0"/></c:title>
            <c:plotArea><c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.1"/><c:y val="0.2"/><c:w val="0.8"/><c:h val="0.6"/></c:manualLayout></c:layout>
            <c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="3"/><c:order val="0"/><c:tx><c:v>S</c:v></c:tx>
            <c:marker><c:symbol val="star"/><c:size val="9"/></c:marker>
            <c:dLbls><c:dLbl><c:idx val="1"/><c:delete val="1"/></c:dLbl><c:numFmt formatCode="0.0" sourceLinked="0"/><c:dLblPos val="t"/><c:showVal val="1"/><c:showCatName val="1"/><c:separator>; </c:separator></c:dLbls>
            <c:trendline><c:trendlineType val="poly"/><c:order val="3"/></c:trendline>
            <c:errBars><c:errDir val="y"/><c:errBarType val="plus"/><c:errValType val="percentage"/><c:noEndCap val="1"/><c:val val="10"/></c:errBars>
            <c:val><c:numLit><c:formatCode>0%</c:formatCode><c:ptCount val="2"/><c:pt idx="0"><c:v>0.5</c:v></c:pt><c:pt idx="1"><c:v>0.25</c:v></c:pt></c:numLit></c:val>
            <c:smooth val="1"/></c:ser><c:upDownBars><c:gapWidth val="50"/><c:upBars/><c:downBars/></c:upDownBars><c:axId val="1"/><c:axId val="2"/></c:lineChart>
            <c:catAx><c:axId val="1"/><c:scaling><c:orientation val="maxMin"/></c:scaling><c:delete val="1"/><c:axPos val="b"/><c:majorTickMark val="out"/><c:tickLblPos val="low"/><c:crossAx val="2"/></c:catAx>
            <c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="2"/><c:min val="-1"/></c:scaling><c:delete val="0"/><c:axPos val="l"/>
            <c:majorGridlines/><c:numFmt formatCode="0.00" sourceLinked="0"/><c:majorTickMark val="none"/><c:txPr><a:bodyPr rot="-2700000"/><a:p><a:pPr><a:defRPr sz="800"/></a:pPr></a:p></c:txPr>
            <c:crossAx val="1"/><c:crosses val="max"/><c:crossBetween val="midCat"/><c:majorUnit val="0.5"/></c:valAx>
            <c:dTable><c:showHorzBorder val="1"/><c:showKeys val="1"/></c:dTable></c:plotArea>
            <c:legend><c:legendPos val="t"/><c:legendEntry><c:idx val="0"/><c:delete val="1"/></c:legendEntry><c:overlay val="1"/></c:legend><c:dispBlanksAs val="zero"/>"#,
        );
        let f = &c;
        assert_eq!(f.title_format.text.props.font_size, Some(16.0));
        assert_eq!(f.title_format.text.props.bold, Some(true));
        let tl = f.title_format.layout.as_ref().expect("title layout");
        assert_eq!((tl.x, tl.y, tl.x_edge), (Some(0.1), Some(0.05), true));
        let pl = f.plot_area.layout.as_ref().expect("plot layout");
        assert!(pl.inner && pl.width == Some(0.8) && pl.height == Some(0.6));
        assert!(f.legend_format.overlay && f.legend_deleted == vec![0] && f.blanks_as.as_deref() == Some("zero"));
        assert_eq!(f.up_down_bars.as_ref().and_then(|u| u.gap_width), Some(0.5));
        let dt = f.data_table.as_ref().expect("data table");
        assert!(dt.horizontal && dt.keys && !dt.vertical);
        let cat = f.axis(1).expect("cat axis");
        assert!(
            cat.hidden
                && cat.reversed
                && cat.major_tick == Some(TickMark::Out)
                && cat.label_position == Some(TickLabelPos::Low)
                && cat.kind == AxisKind::Category
        );
        let val = f.axis(2).expect("value axis");
        assert_eq!((val.min, val.max, val.major), (Some(-1.0), Some(2.0), Some(0.5)));
        assert_eq!(val.number_format.as_deref(), Some("0.00"));
        assert_eq!((val.text.props.font_size, val.text.rotation), (Some(8.0), Some(-45.0)));
        assert_eq!((val.crosses, val.cross_between), (Some(Crosses::Max), Some(CrossBetween::MidCat)));
        assert!(val.major_gridlines.is_some());
        let s = &c.series[0];
        assert_eq!((s.index, s.marker.as_deref(), s.marker_size, s.smooth), (Some(3), Some("star"), Some(9.0), true));
        assert_eq!(s.number_format.as_deref(), Some("0%"));
        assert_eq!(s.axes, vec![1, 2]);
        let l = s.labels.as_ref().expect("labels");
        assert!(l.value && l.format.category && l.format.deleted == vec![1] && l.point(1).is_none() && l.point(0).is_some());
        assert_eq!((l.position, l.format.number_format.as_deref(), l.format.separator.as_deref()), (Some(LabelPos::Top), Some("0.0"), Some("; ")));
        let trend = s.trendline.as_ref().expect("trendline");
        assert_eq!((trend.kind.as_str(), trend.order), ("polynomial", Some(3)));
        let eb = s.error_bars.as_ref().expect("error bars");
        assert_eq!((eb.bar_type, eb.kind.as_str(), eb.value, eb.no_end_cap), (BarType::Plus, "percentage", Some(0.1), true));
    }

    #[test]
    fn a_series_smooth_flag_wins_over_the_scatter_style() {
        let ser = |smooth: &str| {
            format!(
                r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:xVal><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numLit></c:xVal>
                <c:yVal><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>2</c:v></c:pt></c:numLit></c:yVal>{smooth}</c:ser>"#
            )
        };
        let chart = |smooth: &str| {
            read(&format!(r#"<c:plotArea><c:scatterChart><c:scatterStyle val="smoothMarker"/>{}</c:scatterChart></c:plotArea>"#, ser(smooth)))
        };
        assert!(!chart(r#"<c:smooth val="0"/>"#).series[0].smooth);
        assert!(chart("").series[0].smooth);
    }

    #[test]
    fn reads_a_theme_override_scheme() {
        let xml = r#"<a:themeOverride xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:clrScheme name="x">
            <a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="111111"/></a:dk2><a:lt2><a:srgbClr val="EEEEEE"/></a:lt2>
            <a:accent1><a:srgbClr val="FFB143"/></a:accent1><a:accent2><a:srgbClr val="FE7B48"/></a:accent2><a:accent3><a:srgbClr val="5FB6FF"/></a:accent3>
            <a:accent4><a:srgbClr val="3787FF"/></a:accent4><a:accent5><a:srgbClr val="06BB9A"/></a:accent5><a:accent6><a:srgbClr val="8E7EF1"/></a:accent6>
            <a:hlink><a:srgbClr val="304FFE"/></a:hlink><a:folHlink><a:srgbClr val="00A3F4"/></a:folHlink></a:clrScheme></a:themeOverride>"#;
        let s = theme_override_scheme(xml.as_bytes()).expect("scheme");
        assert_eq!(s.rgb(kition_slide_color::SchemeSlot::Accent1), Some(kition_slide_color::Rgb(0xFF, 0xB1, 0x43)));
        assert_eq!(s.rgb(kition_slide_color::SchemeSlot::Light1), Some(kition_slide_color::Rgb(0xFF, 0xFF, 0xFF)));
        assert_eq!(
            s.get(kition_slide_color::SchemeSlot::Light1),
            Some(&kition_slide_color::Color::system("window", kition_slide_color::Rgb(0xFF, 0xFF, 0xFF)))
        );
        // An incomplete scheme is not used.
        assert!(theme_override_scheme(b"<a:themeOverride xmlns:a=\"x\"><a:clrScheme/></a:themeOverride>").is_none());
        assert!(theme_override_scheme(b"not xml").is_none());
    }
}
