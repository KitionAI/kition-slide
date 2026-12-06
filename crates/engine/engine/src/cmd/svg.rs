//! `slide.fromSvg`: a page written as SVG, compiled to editable DrawingML objects.
//!
//! An agent can lay a whole page out in a language it already writes well: rectangles,
//! circles, ellipses, lines, polylines, polygons, paths, text (with `tspan` lines and runs),
//! groups with transforms, linear and radial gradients and opacity become ordinary shapes,
//! connectors and text boxes the person edits like any other. A rectangle that covers the whole
//! page as the first thing drawn becomes the slide's background. What the compiler does not draw
//! (pictures, filters, masks, clip paths, `use`) is listed in the answer, never dropped silently.
//!
//! The SVG's user units map onto the slide through its `viewBox` (or `width`/`height`); a page
//! written at 960 × 540 on a 16:9 slide maps one unit to one point. A text's `y` is its baseline,
//! as in SVG: the compiler lays the text out with the slide's own text engine and places the box
//! so the first baseline lands there.
use std::collections::HashMap;

use kition_slide_color::ColorTransform::Alpha;
use kition_slide_color::Rgba;
use kition_slide_geom::Xfrm;
use kition_slide_geom::preset::FillMode;
use kition_slide_model::resolve::Ctx;
use kition_slide_model::style::{Gradient, GradientShape, GradientStop, LineEnd};
use kition_slide_model::text::{Align, Anchor, AutoFit, BodyProps, ParaProps, Paragraph, Run, RunProps, TextBody};
use kition_slide_model::{Background, ColorRef, CustomPath, Fill, Geom, Line, Shape, ShapeKind, SlideFile};
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::{Value, json};

use super::bad;
use crate::{EngineError, Result};

fn invalid(message: impl Into<String>) -> EngineError {
    bad("svg", message.into())
}

// ---------------------------------------------------------------- the document tree

enum Item {
    Element(Node),
    Text(String),
}

struct Node {
    name: String,
    attrs: HashMap<String, String>,
    items: Vec<Item>,
}

impl Node {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }
    fn num(&self, key: &str) -> Option<f64> {
        self.attr(key).and_then(length)
    }
    fn children(&self) -> impl Iterator<Item = &Node> {
        self.items.iter().filter_map(|item| match item {
            Item::Element(node) => Some(node),
            Item::Text(_) => None,
        })
    }
}

fn local(name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name);
    name.rsplit(':').next().unwrap_or_default().to_string()
}

/// Text joins the text right before it, so an entity reference does not split a run.
fn push_text(stack: &mut [Node], text: String) {
    if let Some(top) = stack.last_mut() {
        if let Some(Item::Text(last)) = top.items.last_mut() {
            last.push_str(&text);
        } else {
            top.items.push(Item::Text(text));
        }
    }
}

fn parse(svg: &str) -> Result<Node> {
    let mut reader = Reader::from_str(svg);
    let mut stack: Vec<Node> = vec![Node { name: String::new(), attrs: HashMap::new(), items: vec![] }];
    let open = |e: &quick_xml::events::BytesStart| -> Result<Node> {
        let mut attrs = HashMap::new();
        for a in e.attributes().flatten() {
            let value = a.unescape_value().map_err(|err| invalid(format!("attribute: {err}")))?.to_string();
            attrs.insert(local(a.key.as_ref()), value);
        }
        // `style="fill: #fff; font-size: 14px"` wins over the presentation attributes.
        if let Some(style) = attrs.get("style").cloned() {
            for decl in style.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    attrs.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        Ok(Node { name: local(e.name().as_ref()), attrs, items: vec![] })
    };
    loop {
        match reader.read_event().map_err(|err| invalid(format!("not well-formed SVG: {err}")))? {
            Event::Start(e) => {
                let node = open(&e)?;
                stack.push(node);
            }
            Event::Empty(e) => {
                let node = open(&e)?;
                if let Some(top) = stack.last_mut() {
                    top.items.push(Item::Element(node));
                }
            }
            Event::End(_) => {
                let node = stack.pop().ok_or_else(|| invalid("unbalanced SVG"))?;
                stack.last_mut().ok_or_else(|| invalid("unbalanced SVG"))?.items.push(Item::Element(node));
            }
            Event::Text(t) => {
                let raw = t.decode().map_err(|err| invalid(format!("text: {err}")))?;
                let text = quick_xml::escape::unescape(&raw).map_err(|err| invalid(format!("text: {err}")))?.to_string();
                push_text(&mut stack, text);
            }
            Event::GeneralRef(r) => {
                let name = r.decode().map_err(|err| invalid(format!("entity: {err}")))?.to_string();
                let text = match name.as_str() {
                    "amp" => "&".to_string(),
                    "lt" => "<".to_string(),
                    "gt" => ">".to_string(),
                    "quot" => "\"".to_string(),
                    "apos" => "'".to_string(),
                    "nbsp" => "\u{a0}".to_string(),
                    other => other
                        .strip_prefix("#x")
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| other.strip_prefix('#').and_then(|d| d.parse().ok()))
                        .and_then(char::from_u32)
                        .map(String::from)
                        .unwrap_or_default(),
                };
                push_text(&mut stack, text);
            }
            Event::CData(t) => {
                push_text(&mut stack, String::from_utf8_lossy(&t).to_string());
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let root = stack.pop().ok_or_else(|| invalid("empty SVG"))?;
    let mut svg = None;
    for item in root.items {
        if let Item::Element(node) = item
            && node.name == "svg"
        {
            svg = Some(node);
        }
    }
    svg.ok_or_else(|| invalid("no <svg> element"))
}

// ---------------------------------------------------------------- values

fn length(s: &str) -> Option<f64> {
    let s = s.trim();
    let end = s.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))).unwrap_or(s.len());
    let (n, unit) = s.split_at(end);
    let v: f64 = n.parse().ok()?;
    Some(match unit.trim() {
        "pt" => v * 4. / 3.,
        "in" => v * 96.,
        "cm" => v * 96. / 2.54,
        "mm" => v * 96. / 25.4,
        _ => v,
    })
}

fn numbers(s: &str) -> Vec<f64> {
    s.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect()
}

const NAMED: &[(&str, &str)] = &[
    ("black", "000000"),
    ("white", "FFFFFF"),
    ("red", "FF0000"),
    ("green", "008000"),
    ("blue", "0000FF"),
    ("gray", "808080"),
    ("grey", "808080"),
    ("silver", "C0C0C0"),
    ("orange", "FFA500"),
    ("yellow", "FFFF00"),
    ("navy", "000080"),
    ("teal", "008080"),
    ("purple", "800080"),
    ("maroon", "800000"),
    ("olive", "808000"),
    ("lime", "00FF00"),
    ("aqua", "00FFFF"),
    ("fuchsia", "FF00FF"),
];

/// A colour and its alpha (0–1).
fn color(s: &str) -> Option<(Rgba, f64)> {
    let s = s.trim();
    if let Some(inner) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")).and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        let channel = |p: &str| -> Option<u8> {
            if let Some(pct) = p.strip_suffix('%') { pct.parse::<f64>().ok().map(|v| (v * 2.55).round().clamp(0., 255.) as u8) } else { p.parse::<f64>().ok().map(|v| v.round().clamp(0., 255.) as u8) }
        };
        let a = parts.get(3).and_then(|p| p.parse::<f64>().ok()).unwrap_or(1.);
        return Some((Rgba::rgb(channel(parts.first()?)?, channel(parts.get(1)?)?, channel(parts.get(2)?)?), a));
    }
    if s.starts_with('#') {
        let c = Rgba::from_hex(s)?;
        let a = if s.len() == 9 { f64::from(c.a) / 255. } else { 1. };
        return Some((Rgba::rgb(c.r, c.g, c.b), a));
    }
    NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(s)).and_then(|(_, hex)| Rgba::from_hex(hex)).map(|c| (c, 1.))
}

#[derive(Clone)]
enum Paint {
    None,
    Color(Rgba, f64),
    Url(String),
}

fn paint(s: &str) -> Option<Paint> {
    let s = s.trim();
    if s == "none" || s == "transparent" {
        return Some(Paint::None);
    }
    if let Some(id) = s.strip_prefix("url(").and_then(|r| r.split(')').next()) {
        return Some(Paint::Url(id.trim().trim_start_matches('#').trim_matches(['"', '\'']).to_string()));
    }
    color(s).map(|(c, a)| Paint::Color(c, a))
}

// ---------------------------------------------------------------- transforms

#[derive(Clone, Copy)]
struct Affine([f64; 6]);

impl Affine {
    const ID: Affine = Affine([1., 0., 0., 1., 0., 0.]);
    fn then(self, o: Affine) -> Affine {
        // self applied first, then o: o * self
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = o.0;
        Affine([a2 * a + c2 * b, b2 * a + d2 * b, a2 * c + c2 * d, b2 * c + d2 * d, a2 * e + c2 * f + e2, b2 * e + d2 * f + f2])
    }
    fn apply(self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }
    fn scale(self) -> (f64, f64) {
        let [a, b, c, d, ..] = self.0;
        ((a * a + b * b).sqrt(), (c * c + d * d).sqrt())
    }
    fn rotation(self) -> f64 {
        self.0[1].atan2(self.0[0]).to_degrees()
    }
}

fn transform(s: &str) -> Affine {
    let mut out = Affine::ID;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let v = numbers(args);
        let get = |i: usize, d: f64| v.get(i).copied().unwrap_or(d);
        let t = match name.trim().trim_start_matches(',').trim() {
            "translate" => Affine([1., 0., 0., 1., get(0, 0.), get(1, 0.)]),
            "scale" => Affine([get(0, 1.), 0., 0., get(1, get(0, 1.)), 0., 0.]),
            "matrix" if v.len() == 6 => Affine([v[0], v[1], v[2], v[3], v[4], v[5]]),
            "rotate" => {
                let (s, c) = get(0, 0.).to_radians().sin_cos();
                let (cx, cy) = (get(1, 0.), get(2, 0.));
                Affine([1., 0., 0., 1., -cx, -cy]).then(Affine([c, s, -s, c, 0., 0.])).then(Affine([1., 0., 0., 1., cx, cy]))
            }
            "skewX" => Affine([1., 0., get(0, 0.).to_radians().tan(), 1., 0., 0.]),
            "skewY" => Affine([1., get(0, 0.).to_radians().tan(), 0., 1., 0., 0.]),
            _ => Affine::ID,
        };
        // SVG lists transforms outermost first: the last one applies to the element first.
        out = t.then(out);
    }
    out
}

// ---------------------------------------------------------------- inherited style

#[derive(Clone)]
struct Style {
    fill: Paint,
    stroke: Paint,
    stroke_width: f64,
    opacity: f64,
    fill_opacity: f64,
    stroke_opacity: f64,
    family: String,
    size: f64,
    bold: bool,
    italic: bool,
    anchor: String,
    spacing: f64,
    dashed: bool,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            fill: Paint::Color(Rgba::rgb(0, 0, 0), 1.),
            stroke: Paint::None,
            stroke_width: 1.,
            opacity: 1.,
            fill_opacity: 1.,
            stroke_opacity: 1.,
            family: String::new(),
            size: 16.,
            bold: false,
            italic: false,
            anchor: "start".into(),
            spacing: 0.,
            dashed: false,
        }
    }
}

impl Style {
    fn under(&self, node: &Node) -> Style {
        let mut s = self.clone();
        s.opacity = 1.; // group opacity multiplies in, element opacity is its own
        if let Some(p) = node.attr("fill").and_then(paint) {
            s.fill = p;
        }
        if let Some(p) = node.attr("stroke").and_then(paint) {
            s.stroke = p;
        }
        if let Some(v) = node.num("stroke-width") {
            s.stroke_width = v;
        }
        if let Some(v) = node.attr("fill-opacity").and_then(|v| v.trim().parse().ok()) {
            s.fill_opacity = v;
        }
        if let Some(v) = node.attr("stroke-opacity").and_then(|v| v.trim().parse().ok()) {
            s.stroke_opacity = v;
        }
        if let Some(v) = node.attr("opacity").and_then(|v| v.trim().parse::<f64>().ok()) {
            s.opacity = v;
        }
        if let Some(v) = node.attr("font-family") {
            s.family = v.to_string();
        }
        if let Some(v) = node.num("font-size") {
            s.size = v;
        }
        if let Some(v) = node.attr("font-weight") {
            s.bold = matches!(v.trim(), "bold" | "bolder") || v.trim().parse::<u32>().is_ok_and(|w| w >= 600);
        }
        if let Some(v) = node.attr("font-style") {
            s.italic = matches!(v.trim(), "italic" | "oblique");
        }
        if let Some(v) = node.attr("text-anchor") {
            s.anchor = v.trim().to_string();
        }
        if let Some(v) = node.num("letter-spacing") {
            s.spacing = v;
        }
        if let Some(v) = node.attr("stroke-dasharray") {
            s.dashed = v.trim() != "none" && !numbers(v).is_empty();
        }
        s
    }
}

// ---------------------------------------------------------------- the compiler

struct Compiler<'a> {
    ctx: Option<Ctx<'a>>,
    slide_w: f64,
    slide_h: f64,
    gradients: HashMap<String, Gradient>,
    shapes: Vec<Shape>,
    background: Option<Background>,
    skipped: Vec<String>,
    drawn: usize,
}

impl Compiler<'_> {
    fn fill(&self, style: &Style, group_opacity: f64) -> Fill {
        let alpha = style.fill_opacity * style.opacity * group_opacity;
        match &style.fill {
            Paint::None => Fill::None,
            Paint::Color(c, a) => Fill::solid(with_alpha(ColorRef::rgb(*c), a * alpha)),
            Paint::Url(id) => match self.gradients.get(id) {
                Some(g) => {
                    let mut g = g.clone();
                    for stop in &mut g.stops {
                        if alpha < 0.999 {
                            stop.color = stop.color.clone().with(Alpha((alpha * 100_000.).round() as i32));
                        }
                    }
                    Fill::Gradient(g)
                }
                None => Fill::None,
            },
        }
    }

    fn line(&self, style: &Style, scale: f64, group_opacity: f64) -> Line {
        let alpha = style.stroke_opacity * style.opacity * group_opacity;
        match &style.stroke {
            Paint::Color(c, a) if style.stroke_width > 0. => {
                let mut line = Line::solid(with_alpha(ColorRef::rgb(*c), a * alpha), style.stroke_width * scale);
                if style.dashed {
                    line.dash = serde_json::from_value(json!("dash")).ok();
                }
                line
            }
            Paint::Url(id) if style.stroke_width > 0. => match self.gradients.get(id).and_then(|g| g.stops.first()) {
                Some(stop) => Line::solid(stop.color.clone(), style.stroke_width * scale),
                None => Line::none(),
            },
            _ => Line::none(),
        }
    }

    fn push(&mut self, mut shape: Shape, kind: &str, node: &Node) {
        self.drawn += 1;
        shape.name = node.attr("id").map_or_else(|| format!("{kind} {}", self.shapes.len() + 1), str::to_string);
        self.shapes.push(shape);
    }

    fn walk(&mut self, node: &Node, style: &Style, m: Affine, group_opacity: f64) {
        let style = style.under(node);
        let m = node.attr("transform").map_or(m, |t| transform(t).then(m));
        match node.name.as_str() {
            "svg" | "g" | "a" | "switch" => {
                let opacity = if node.name == "svg" { group_opacity } else { group_opacity * style.opacity };
                let inner = Style { opacity: 1., ..style.clone() };
                for child in node.children() {
                    self.walk(child, &inner, m, opacity);
                }
            }
            "defs" => {
                for child in node.children() {
                    self.define(child);
                }
            }
            "linearGradient" | "radialGradient" => self.define(node),
            "title" | "desc" | "metadata" | "style" => {}
            "rect" => self.rect(node, &style, m, group_opacity),
            "circle" | "ellipse" => {
                let (cx, cy) = (node.num("cx").unwrap_or(0.), node.num("cy").unwrap_or(0.));
                let (rx, ry) = match node.name.as_str() {
                    "circle" => (node.num("r").unwrap_or(0.), node.num("r").unwrap_or(0.)),
                    _ => (node.num("rx").unwrap_or(0.), node.num("ry").unwrap_or(0.)),
                };
                if rx > 0. && ry > 0. {
                    self.boxed(node, "Oval", Geom::preset("ellipse"), (cx - rx, cy - ry, 2. * rx, 2. * ry), &style, m, group_opacity);
                }
            }
            "line" => {
                let (x1, y1) = m.apply(node.num("x1").unwrap_or(0.), node.num("y1").unwrap_or(0.));
                let (x2, y2) = m.apply(node.num("x2").unwrap_or(0.), node.num("y2").unwrap_or(0.));
                let mut line = self.line(&style, m.scale().0, group_opacity);
                let arrow = || Some(LineEnd { kind: "triangle".into(), w: "med".into(), len: "med".into() });
                if node.attr("marker-end").is_some_and(|v| v != "none") {
                    line.tail = arrow();
                }
                if node.attr("marker-start").is_some_and(|v| v != "none") {
                    line.head = arrow();
                }
                let shape = Shape {
                    geom: Geom::preset("line"),
                    kind: ShapeKind::Connector { start: None, end: None },
                    xfrm: Some(Xfrm { x: x1.min(x2), y: y1.min(y2), w: (x2 - x1).abs(), h: (y2 - y1).abs(), rot: 0., flip_h: x2 < x1, flip_v: y2 < y1 }),
                    fill: Some(Fill::None),
                    line: Some(line),
                    ..Default::default()
                };
                self.push(shape, "Line", node);
            }
            "polyline" | "polygon" => {
                let v = numbers(node.attr("points").unwrap_or_default());
                let mut d = String::new();
                for (i, pair) in v.chunks(2).filter(|p| p.len() == 2).enumerate() {
                    d.push_str(&format!("{} {} {} ", if i == 0 { "M" } else { "L" }, pair[0], pair[1]));
                }
                if node.name == "polygon" {
                    d.push('Z');
                }
                self.path(node, &d, &style, m, group_opacity);
            }
            "path" => {
                let d = node.attr("d").unwrap_or_default().to_string();
                self.path(node, &d, &style, m, group_opacity);
            }
            "text" => self.text(node, &style, m, group_opacity),
            other => self.skipped.push(format!("<{other}>")),
        }
    }

    fn define(&mut self, node: &Node) {
        let Some(id) = node.attr("id") else { return };
        let stops: Vec<GradientStop> = node
            .children()
            .filter(|c| c.name == "stop")
            .filter_map(|stop| {
                let offset = stop.attr("offset").map(str::trim).and_then(|o| {
                    if let Some(p) = o.strip_suffix('%') { p.parse::<f64>().ok().map(|v| v / 100.) } else { o.parse().ok() }
                });
                let (c, a) = color(stop.attr("stop-color").unwrap_or("black"))?;
                let a = a * stop.attr("stop-opacity").and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(1.);
                Some(GradientStop { pos: offset.unwrap_or(0.).clamp(0., 1.), color: with_alpha(ColorRef::rgb(c), a) })
            })
            .collect();
        if stops.is_empty() {
            return;
        }
        let fraction = |key: &str, default: f64| {
            node.attr(key).map(str::trim).and_then(|v| if let Some(p) = v.strip_suffix('%') { p.parse::<f64>().ok().map(|x| x / 100.) } else { v.parse().ok() }).unwrap_or(default)
        };
        let shape = if node.name == "radialGradient" {
            GradientShape::Path { path: "circle".into(), focus: [0.5, 0.5, 0.5, 0.5] }
        } else {
            let (x1, y1, x2, y2) = (fraction("x1", 0.), fraction("y1", 0.), fraction("x2", 1.), fraction("y2", 0.));
            GradientShape::Linear { angle: (y2 - y1).atan2(x2 - x1).to_degrees().rem_euclid(360.), scaled: false }
        };
        self.gradients.insert(id.to_string(), Gradient { stops, shape, tile_rect: None, rotate_with_shape: true });
    }

    fn rect(&mut self, node: &Node, style: &Style, m: Affine, group_opacity: f64) {
        let (x, y) = (node.num("x").unwrap_or(0.), node.num("y").unwrap_or(0.));
        let (w, h) = (node.num("width").unwrap_or(0.), node.num("height").unwrap_or(0.));
        if w <= 0. || h <= 0. {
            return;
        }
        // The first thing drawn, covering the page: the slide's background.
        let (x0, y0) = m.apply(x, y);
        let (x1, y1) = m.apply(x + w, y + h);
        if self.drawn == 0
            && self.background.is_none()
            && x0 <= 1.
            && y0 <= 1.
            && x1 >= self.slide_w - 1.
            && y1 >= self.slide_h - 1.
            && matches!(style.stroke, Paint::None)
        {
            let fill = self.fill(style, group_opacity);
            if !fill.is_none() {
                self.background = Some(Background::Fill { fill });
                return;
            }
        }
        let r = node.num("rx").or_else(|| node.num("ry")).unwrap_or(0.).min(w / 2.).min(h / 2.);
        let geom = if r > 0. { Geom::Preset { name: "roundRect".into(), adj: vec![(r / w.min(h) * 100_000.).round()] } } else { Geom::preset("rect") };
        self.boxed(node, if r > 0. { "Rounded Rectangle" } else { "Rectangle" }, geom, (x, y, w, h), style, m, group_opacity);
    }

    /// A preset shape in the box (x, y, w, h) of its own coordinates, under `m`.
    #[allow(clippy::too_many_arguments)]
    fn boxed(&mut self, node: &Node, kind: &str, geom: Geom, (x, y, w, h): (f64, f64, f64, f64), style: &Style, m: Affine, group_opacity: f64) {
        let (sx, sy) = m.scale();
        let (cx, cy) = m.apply(x + w / 2., y + h / 2.);
        let (w, h) = (w * sx, h * sy);
        let shape = Shape {
            geom,
            xfrm: Some(Xfrm { x: cx - w / 2., y: cy - h / 2., w, h, rot: m.rotation(), flip_h: false, flip_v: false }),
            fill: Some(self.fill(style, group_opacity)),
            line: Some(self.line(style, sx, group_opacity)),
            ..Default::default()
        };
        self.push(shape, kind, node);
    }

    fn path(&mut self, node: &Node, d: &str, style: &Style, m: Affine, group_opacity: f64) {
        let Some(segments) = path_segments(d) else {
            self.skipped.push("<path> with data it could not read".into());
            return;
        };
        let mut pts: Vec<(f64, f64)> = vec![];
        let segments: Vec<Seg> = segments.into_iter().map(|seg| seg.map(|x, y| m.apply(x, y))).collect();
        for seg in &segments {
            seg.points(&mut pts);
        }
        if pts.is_empty() {
            return;
        }
        let (min_x, min_y) = pts.iter().fold((f64::INFINITY, f64::INFINITY), |(a, b), &(x, y)| (a.min(x), b.min(y)));
        let (max_x, max_y) = pts.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(a, b), &(x, y)| (a.max(x), b.max(y)));
        let (w, h) = ((max_x - min_x).max(0.01), (max_y - min_y).max(0.01));
        let mut out = String::new();
        for seg in &segments {
            seg.write(&mut out, min_x, min_y);
        }
        let fill = self.fill(style, group_opacity);
        let filled = !fill.is_none();
        let line = self.line(style, m.scale().0, group_opacity);
        let shape = Shape {
            geom: Geom::Custom {
                paths: vec![CustomPath { w, h, d: out.trim().to_string(), fill: if filled { FillMode::Norm } else { FillMode::None }, stroke: true }],
                source: None,
            },
            xfrm: Some(Xfrm { x: min_x, y: min_y, w, h, rot: 0., flip_h: false, flip_v: false }),
            fill: Some(fill),
            line: Some(line),
            ..Default::default()
        };
        self.push(shape, "Freeform", node);
    }

    fn run(&self, text: &str, style: &Style, scale: f64, group_opacity: f64) -> Run {
        let (latin, east_asian) = families(&style.family, text);
        let fill = self.fill(style, group_opacity);
        Run::with(
            text,
            RunProps {
                size: Some((style.size * scale * 100.).round() / 100.),
                bold: Some(style.bold),
                italic: Some(style.italic),
                font: latin,
                font_ea: east_asian,
                spacing: (style.spacing != 0.).then_some(style.spacing * scale),
                fill: Some(if fill.is_none() { Fill::solid(ColorRef::rgb(Rgba::rgb(0, 0, 0))) } else { fill }),
                ..Default::default()
            },
        )
    }

    fn text(&mut self, node: &Node, style: &Style, m: Affine, group_opacity: f64) {
        let scale = m.scale().1;
        let preserve = node.attr("space") == Some("preserve");
        let (mut x, mut y) = (node.num("x").unwrap_or(0.), node.num("y").unwrap_or(0.));
        if let Some(dy) = node.num("dy") {
            y += dy;
        }
        if let Some(dx) = node.num("dx") {
            x += dx;
        }
        // Lines: each `tspan` that sets its own `y` or `dy` (or `x` with a new line) starts one.
        let mut lines: Vec<(f64, Vec<Run>)> = vec![(y, vec![])];
        let mut skipped = vec![];
        let add = |lines: &mut Vec<(f64, Vec<Run>)>, text: &str, style: &Style| {
            let text = if preserve { text.replace(['\n', '\t'], " ") } else { collapse(text) };
            if text.is_empty() {
                return;
            }
            let run = self.run(&text, style, scale, group_opacity);
            if let Some(line) = lines.last_mut() {
                line.1.push(run);
            }
        };
        let base = style.under(node);
        for item in &node.items {
            match item {
                Item::Text(t) => add(&mut lines, t, &base),
                Item::Element(span) if span.name == "tspan" => {
                    let current = lines.last().map_or(y, |l| l.0);
                    let new_y = span.num("y").or_else(|| span.num("dy").map(|dy| current + dy));
                    if let Some(ny) = new_y.filter(|ny| (ny - current).abs() > 0.5) {
                        lines.push((ny, vec![]));
                    }
                    let inner = base.under(span);
                    for t in span.items.iter().filter_map(|i| if let Item::Text(t) = i { Some(t) } else { None }) {
                        add(&mut lines, t, &inner);
                    }
                }
                Item::Element(other) => skipped.push(format!("<{}> inside <text>", other.name)),
            }
        }
        self.skipped.extend(skipped);
        // Trim the spaces collapsing left at the ends of each line.
        for (_, runs) in &mut lines {
            if let Some(first) = runs.first_mut() {
                first.text = first.text.trim_start().to_string();
            }
            if let Some(last) = runs.last_mut() {
                last.text = last.text.trim_end().to_string();
            }
            runs.retain(|r| !r.text.is_empty());
        }
        lines.retain(|(_, runs)| !runs.is_empty());
        if lines.is_empty() {
            return;
        }
        let align = match base.anchor.as_str() {
            "middle" => Align::Center,
            "end" => Align::Right,
            _ => Align::Left,
        };
        let gap = if lines.len() > 1 { Some((lines[1].0 - lines[0].0) * scale) } else { None };
        let paragraphs: Vec<Paragraph> = lines
            .iter()
            .map(|(_, runs)| Paragraph {
                props: ParaProps {
                    align: Some(align),
                    line_spacing: gap.filter(|g| *g > 0.).map(kition_slide_model::text::Spacing::Pts),
                    ..Default::default()
                },
                runs: runs.clone(),
                ..Default::default()
            })
            .collect();
        let mut shape = Shape {
            text_box: true,
            text: Some(TextBody {
                body: BodyProps {
                    inset_l: Some(0.),
                    inset_t: Some(0.),
                    inset_r: Some(0.),
                    inset_b: Some(0.),
                    anchor: Some(Anchor::Top),
                    wrap: Some(false),
                    autofit: Some(AutoFit::None),
                    ..Default::default()
                },
                paragraphs,
                ..Default::default()
            }),
            fill: Some(Fill::None),
            line: Some(Line::none()),
            xfrm: Some(Xfrm::new(0., 0., 2000., 2000.)),
            ..Default::default()
        };
        // Measure with the slide's own text engine: the widest line, and the first baseline.
        let (mut width, mut height, mut baseline) = (0., 0., 0.8 * base.size * scale);
        if let (Some(ctx), Some(body)) = (&self.ctx, &shape.text) {
            let rect = kition_slide_render::shape_geometry(&shape, 2000., 2000.).text_rect;
            let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let layout = kition_slide_text::layout(ctx, &shape, body, &opts);
            width = layout.lines.iter().map(|l| l.extent.1 - l.extent.0).fold(0., f64::max);
            height = layout.content_height;
            if let Some(first) = layout.lines.first() {
                baseline = first.baseline - first.top + (first.top - layout.lines[0].top);
            }
        }
        if width <= 0. {
            width = lines.iter().map(|(_, r)| r.iter().map(|r| r.text.chars().count()).sum::<usize>()).max().unwrap_or(1) as f64 * base.size * scale * 0.6;
            height = lines.len() as f64 * base.size * scale * 1.2;
        }
        let w = width + 2.;
        let (ax, ay) = m.apply(x, y);
        let left = match align {
            Align::Center => ax - w / 2.,
            Align::Right => ax - w,
            _ => ax,
        };
        shape.xfrm = Some(Xfrm { x: left, y: ay - baseline, w, h: height.max(1.) + 2., rot: m.rotation(), flip_h: false, flip_v: false });
        self.push(shape, "Text", node);
    }
}

fn with_alpha(c: ColorRef, a: f64) -> ColorRef {
    if a < 0.999 { c.with(Alpha((a.clamp(0., 1.) * 100_000.).round() as i32)) } else { c }
}

fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

/// The run's Latin and East Asian families from a CSS `font-family` list: the first listed family
/// Kition draws, generic names (`sans-serif`, …) left to the theme.
fn families(list: &str, text: &str) -> (Option<String>, Option<String>) {
    let db = kition_slide_fonts::FontDb::global();
    let names: Vec<String> = list.split(',').map(|n| n.trim().trim_matches(['"', '\'']).to_string()).filter(|n| !n.is_empty()).collect();
    let generic = |n: &str| matches!(n.to_ascii_lowercase().as_str(), "sans-serif" | "serif" | "monospace" | "system-ui" | "cursive" | "fantasy" | "ui-sans-serif" | "-apple-system");
    let cjk_name = |n: &str| ["PingFang", "YaHei", "Hei", "Song", "Kai", "Noto Sans SC", "Noto Sans CJK", "Source Han", "Hiragino", "Yu Gothic", "Meiryo", "Malgun"].iter().any(|k| n.contains(k));
    let latin = names.iter().find(|n| !generic(n) && !cjk_name(n) && db.has_family(n)).or_else(|| names.iter().find(|n| !generic(n) && !cjk_name(n))).cloned();
    let has_cjk = text.chars().any(|c| kition_slide_fonts::script::slot_of(c) == Some(kition_slide_fonts::FontSlot::EastAsian));
    let east_asian = has_cjk.then(|| names.iter().find(|n| cjk_name(n) && db.has_family(n)).or_else(|| names.iter().find(|n| cjk_name(n))).cloned()).flatten();
    (latin, east_asian)
}

// ---------------------------------------------------------------- path data

#[derive(Clone, Copy)]
enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Cubic(f64, f64, f64, f64, f64, f64),
    Quad(f64, f64, f64, f64),
    Close,
}

impl Seg {
    fn map(self, f: impl Fn(f64, f64) -> (f64, f64)) -> Seg {
        match self {
            Seg::Move(x, y) => {
                let (x, y) = f(x, y);
                Seg::Move(x, y)
            }
            Seg::Line(x, y) => {
                let (x, y) = f(x, y);
                Seg::Line(x, y)
            }
            Seg::Cubic(a, b, c, d, x, y) => {
                let ((a, b), (c, d), (x, y)) = (f(a, b), f(c, d), f(x, y));
                Seg::Cubic(a, b, c, d, x, y)
            }
            Seg::Quad(a, b, x, y) => {
                let ((a, b), (x, y)) = (f(a, b), f(x, y));
                Seg::Quad(a, b, x, y)
            }
            Seg::Close => Seg::Close,
        }
    }
    fn points(&self, out: &mut Vec<(f64, f64)>) {
        match *self {
            Seg::Move(x, y) | Seg::Line(x, y) => out.push((x, y)),
            Seg::Cubic(a, b, c, d, x, y) => out.extend([(a, b), (c, d), (x, y)]),
            Seg::Quad(a, b, x, y) => out.extend([(a, b), (x, y)]),
            Seg::Close => {}
        }
    }
    fn write(&self, out: &mut String, ox: f64, oy: f64) {
        let p = |v: f64, o: f64| format!("{:.2}", v - o);
        match *self {
            Seg::Move(x, y) => out.push_str(&format!("M {} {} ", p(x, ox), p(y, oy))),
            Seg::Line(x, y) => out.push_str(&format!("L {} {} ", p(x, ox), p(y, oy))),
            Seg::Cubic(a, b, c, d, x, y) => out.push_str(&format!("C {} {} {} {} {} {} ", p(a, ox), p(b, oy), p(c, ox), p(d, oy), p(x, ox), p(y, oy))),
            Seg::Quad(a, b, x, y) => out.push_str(&format!("Q {} {} {} {} ", p(a, ox), p(b, oy), p(x, ox), p(y, oy))),
            Seg::Close => out.push_str("Z "),
        }
    }
}

enum Tok {
    Cmd(char),
    Num(f64),
}

/// SVG path data as absolute moves, lines, cubic and quadratic curves; arcs become cubics.
fn path_segments(d: &str) -> Option<Vec<Seg>> {
    let mut tokens: Vec<Tok> = vec![];
    let bytes: Vec<char> = d.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E') {
            tokens.push(Tok::Cmd(c));
            i += 1;
        } else if c.is_ascii_digit() || matches!(c, '-' | '+' | '.') {
            let start = i;
            let mut seen_dot = c == '.';
            i += 1;
            while i < bytes.len() {
                let ch = bytes[i];
                if ch.is_ascii_digit() {
                    i += 1;
                } else if ch == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else if matches!(ch, 'e' | 'E') && i + 1 < bytes.len() && (bytes[i + 1].is_ascii_digit() || matches!(bytes[i + 1], '-' | '+')) {
                    i += 2;
                } else {
                    break;
                }
            }
            tokens.push(Tok::Num(bytes[start..i].iter().collect::<String>().parse::<f64>().ok()?));
        } else {
            i += 1;
        }
    }
    let mut out = vec![];
    let (mut cx, mut cy, mut sx, mut sy) = (0., 0., 0., 0.);
    let (mut last_c, mut last_q): (Option<(f64, f64)>, Option<(f64, f64)>) = (None, None);
    let mut k = 0;
    let mut cmd = 'M';
    let num = |k: &mut usize| -> Option<f64> {
        match tokens.get(*k) {
            Some(Tok::Num(v)) => {
                *k += 1;
                Some(*v)
            }
            _ => None,
        }
    };
    while k < tokens.len() {
        if let Some(Tok::Cmd(c)) = tokens.get(k) {
            cmd = *c;
            k += 1;
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (cx, cy) } else { (0., 0.) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let (x, y) = (num(&mut k)? + ox, num(&mut k)? + oy);
                out.push(Seg::Move(x, y));
                (cx, cy, sx, sy) = (x, y, x, y);
                cmd = if rel { 'l' } else { 'L' };
                last_c = None;
                last_q = None;
            }
            'L' => {
                let (x, y) = (num(&mut k)? + ox, num(&mut k)? + oy);
                out.push(Seg::Line(x, y));
                (cx, cy) = (x, y);
                last_c = None;
                last_q = None;
            }
            'H' => {
                let x = num(&mut k)? + ox;
                out.push(Seg::Line(x, cy));
                cx = x;
                last_c = None;
                last_q = None;
            }
            'V' => {
                let y = num(&mut k)? + if rel { cy } else { 0. };
                out.push(Seg::Line(cx, y));
                cy = y;
                last_c = None;
                last_q = None;
            }
            'C' => {
                let (a, b, c, d, x, y) = (num(&mut k)? + ox, num(&mut k)? + oy, num(&mut k)? + ox, num(&mut k)? + oy, num(&mut k)? + ox, num(&mut k)? + oy);
                out.push(Seg::Cubic(a, b, c, d, x, y));
                last_c = Some((c, d));
                last_q = None;
                (cx, cy) = (x, y);
            }
            'S' => {
                let (a, b) = last_c.map_or((cx, cy), |(px, py)| (2. * cx - px, 2. * cy - py));
                let (c, d, x, y) = (num(&mut k)? + ox, num(&mut k)? + oy, num(&mut k)? + ox, num(&mut k)? + oy);
                out.push(Seg::Cubic(a, b, c, d, x, y));
                last_c = Some((c, d));
                last_q = None;
                (cx, cy) = (x, y);
            }
            'Q' => {
                let (a, b, x, y) = (num(&mut k)? + ox, num(&mut k)? + oy, num(&mut k)? + ox, num(&mut k)? + oy);
                out.push(Seg::Quad(a, b, x, y));
                last_q = Some((a, b));
                last_c = None;
                (cx, cy) = (x, y);
            }
            'T' => {
                let (a, b) = last_q.map_or((cx, cy), |(px, py)| (2. * cx - px, 2. * cy - py));
                let (x, y) = (num(&mut k)? + ox, num(&mut k)? + oy);
                out.push(Seg::Quad(a, b, x, y));
                last_q = Some((a, b));
                last_c = None;
                (cx, cy) = (x, y);
            }
            'A' => {
                let (rx, ry, rot, large, sweep) = (num(&mut k)?, num(&mut k)?, num(&mut k)?, num(&mut k)?, num(&mut k)?);
                let (x, y) = (num(&mut k)? + ox, num(&mut k)? + oy);
                arc(&mut out, (cx, cy), (rx, ry), rot, large != 0., sweep != 0., (x, y));
                (cx, cy) = (x, y);
                last_c = None;
                last_q = None;
            }
            'Z' => {
                out.push(Seg::Close);
                (cx, cy) = (sx, sy);
                last_c = None;
                last_q = None;
                // A number right after Z starts an implicit lineto from the start point.
                if matches!(tokens.get(k), Some(Tok::Num(_))) {
                    cmd = if rel { 'l' } else { 'L' };
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

/// An elliptical arc as cubic Béziers (SVG 1.1 appendix F.6).
fn arc(out: &mut Vec<Seg>, (x1, y1): (f64, f64), (rx, ry): (f64, f64), rot: f64, large: bool, sweep: bool, (x2, y2): (f64, f64)) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-9 || ry < 1e-9 || ((x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9) {
        out.push(Seg::Line(x2, y2));
        return;
    }
    let (s, c) = rot.to_radians().sin_cos();
    let (dx, dy) = ((x1 - x2) / 2., (y1 - y2) / 2.);
    let (x1p, y1p) = (c * dx + s * dy, -s * dx + c * dy);
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1. {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut coef = (num / den).max(0.).sqrt();
    if large == sweep {
        coef = -coef;
    }
    let (cxp, cyp) = (coef * rx * y1p / ry, -coef * ry * x1p / rx);
    let (cx, cy) = (c * cxp - s * cyp + (x1 + x2) / 2., s * cxp + c * cyp + (y1 + y2) / 2.);
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let dot = ux * vx + uy * vy;
        let len = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let a = (dot / len).clamp(-1., 1.).acos();
        if ux * vy - uy * vx < 0. { -a } else { a }
    };
    let theta1 = angle(1., 0., (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut delta = angle((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
    if !sweep && delta > 0. {
        delta -= std::f64::consts::TAU;
    } else if sweep && delta < 0. {
        delta += std::f64::consts::TAU;
    }
    let n = (delta.abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.) as usize;
    let step = delta / n as f64;
    let t = 4. / 3. * (step / 4.).tan();
    let point = |a: f64| {
        let (sa, ca) = a.sin_cos();
        (cx + rx * ca * c - ry * sa * s, cy + rx * ca * s + ry * sa * c)
    };
    let deriv = |a: f64| {
        let (sa, ca) = a.sin_cos();
        (-rx * sa * c - ry * ca * s, -rx * sa * s + ry * ca * c)
    };
    for i in 0..n {
        let (a0, a1) = (theta1 + step * i as f64, theta1 + step * (i + 1) as f64);
        let (p0, p1) = (point(a0), point(a1));
        let (d0, d1) = (deriv(a0), deriv(a1));
        out.push(Seg::Cubic(p0.0 + t * d0.0, p0.1 + t * d0.1, p1.0 - t * d1.0, p1.1 - t * d1.1, p1.0, p1.1));
    }
}

// ---------------------------------------------------------------- the command

/// Compiles `svg` onto slide `index`: its shapes after the slide's own (or instead of them with
/// `replace`), and its background when the SVG starts with a page-sized rectangle.
pub(super) fn compile(doc: &SlideFile, index: usize, svg: &str) -> Result<(Vec<Shape>, Option<Background>, Vec<String>)> {
    let root = parse(svg)?;
    let (slide_w, slide_h) = (doc.slide_size.width, doc.slide_size.height);
    let vb = root.attr("viewBox").map(numbers).filter(|v| v.len() == 4 && v[2] > 0. && v[3] > 0.);
    let (vx, vy, vw, vh) = match vb {
        Some(v) => (v[0], v[1], v[2], v[3]),
        None => (0., 0., root.num("width").unwrap_or(slide_w), root.num("height").unwrap_or(slide_h)),
    };
    let page = Affine([1., 0., 0., 1., -vx, -vy]).then(Affine([slide_w / vw, 0., 0., slide_h / vh, 0., 0.]));
    let slide = doc.slides.get(index).ok_or_else(|| invalid(format!("no slide {index} (from 0)")))?;
    let mut compiler = Compiler { ctx: Ctx::for_slide(doc, slide), slide_w, slide_h, gradients: HashMap::new(), shapes: vec![], background: None, skipped: vec![], drawn: 0 };
    // Gradients may be defined anywhere: collect them first.
    fn defs(node: &Node, c: &mut Compiler) {
        for child in node.children() {
            if matches!(child.name.as_str(), "linearGradient" | "radialGradient") {
                c.define(child);
            }
            defs(child, c);
        }
    }
    defs(&root, &mut compiler);
    compiler.walk(&root, &Style::default(), page, 1.);
    let mut skipped = compiler.skipped;
    skipped.dedup();
    Ok((compiler.shapes, compiler.background, skipped))
}

/// The names of the shapes that run past an edge of the slide (more than half a point).
pub(super) fn off_page(shapes: &[Shape], width: f64, height: f64) -> Vec<String> {
    shapes
        .iter()
        .filter(|shape| {
            shape.xfrm.is_some_and(|f| {
                let (cx, cy) = (f.x + f.w / 2., f.y + f.h / 2.);
                let r = f.rot.to_radians();
                let (hw, hh) = ((f.w * r.cos()).abs() / 2. + (f.h * r.sin()).abs() / 2., (f.w * r.sin()).abs() / 2. + (f.h * r.cos()).abs() / 2.);
                cx - hw < -0.5 || cy - hh < -0.5 || cx + hw > width + 0.5 || cy + hh > height + 0.5
            })
        })
        .map(|shape| shape.name.clone())
        .collect()
}

pub(super) fn answer(count: usize, background: bool, skipped: &[String], outside: &[String]) -> Value {
    let mut answer = json!({ "shapes": count, "background": background, "skipped": skipped });
    if !outside.is_empty() {
        answer["offPage"] = json!(outside);
        answer["warning"] = json!(format!(
            "{} shape(s) run off the slide ({}): apps cut them differently and the check reports them. Keep every shape, decorations too, inside the page: shrink or move them, then send the page again with `replace: true`.",
            outside.len(),
            outside.join(", ")
        ));
    }
    answer
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use kition_slide_model::defaults;

    fn page(svg: &str) -> (Vec<Shape>, Option<Background>, Vec<String>) {
        let mut doc = defaults::new_slide_file(None);
        if doc.slides.is_empty() {
            let layout = defaults::layout_of_kind(&doc, kition_slide_model::LayoutType::Blank).unwrap();
            let slide = defaults::new_slide(&mut doc, layout);
            doc.slides.push(std::sync::Arc::new(slide));
        }
        compile(&doc, 0, svg).unwrap()
    }

    #[test]
    fn a_page_becomes_editable_shapes_with_its_background() {
        let (shapes, background, skipped) = page(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 540">
              <rect x="0" y="0" width="960" height="540" fill="#101B24"/>
              <rect x="56" y="181" width="414" height="130" rx="12" fill="#192A35"/>
              <text x="78" y="214" fill="#7FE0C3" font-size="15" font-weight="600" font-family="Arial, PingFang SC, sans-serif">01</text>
              <text x="480" y="300" text-anchor="middle" font-size="20"><tspan x="480" y="300">First line</tspan><tspan x="480" dy="28">Second line</tspan></text>
              <circle cx="800" cy="100" r="40" fill="none" stroke="#7FE0C3" stroke-width="3"/>
              <path d="M 100 400 l 50 0 a 25 25 0 0 1 0 50 Z" fill="#F2B544"/>
              <line x1="500" y1="450" x2="600" y2="450" stroke="#FFFFFF" marker-end="url(#a)"/>
              <image href="x.png" x="0" y="0" width="10" height="10"/>
            </svg>"##,
        );
        assert!(matches!(background, Some(Background::Fill { .. })));
        assert_eq!(shapes.len(), 6, "{:?}", shapes.iter().map(|s| &s.name).collect::<Vec<_>>());
        assert_eq!(skipped, vec!["<image>".to_string()]);
        let card = shapes[0].xfrm.unwrap();
        assert!((card.x - 56.).abs() < 0.01 && (card.y - 181.).abs() < 0.01 && (card.w - 414.).abs() < 0.01);
        assert!(matches!(&shapes[0].geom, Geom::Preset { name, .. } if name == "roundRect"));
        let label = &shapes[1];
        let run = &label.text.as_ref().unwrap().paragraphs[0].runs[0];
        assert_eq!((run.text.as_str(), run.props.size, run.props.bold), ("01", Some(15.), Some(true)));
        assert_eq!(run.props.font.as_deref(), Some("Arial"));
        // The baseline sits at y = 214: the box starts above it.
        let frame = label.xfrm.unwrap();
        assert!(frame.y < 214. && frame.y > 214. - 15.);
        let two = shapes[2].text.as_ref().unwrap();
        assert_eq!(two.paragraphs.len(), 2);
        assert_eq!(two.paragraphs[0].props.align, Some(Align::Center));
        let frame = shapes[2].xfrm.unwrap();
        assert!((frame.x + frame.w / 2. - 480.).abs() < 1.5, "centred on x=480: {frame:?}");
        assert!(matches!(&shapes[4].geom, Geom::Custom { .. }));
        assert!(shapes[5].line.as_ref().unwrap().tail.is_some());
    }

    #[test]
    fn shapes_off_the_page_are_named_in_the_answer() {
        let (shapes, _, _) = page(r##"<svg viewBox="0 0 960 540"><circle id="Glow" cx="940" cy="40" r="120" fill="#333"/><rect id="Card" x="48" y="48" width="200" height="100" fill="#999"/></svg>"##);
        assert_eq!(off_page(&shapes, 960., 540.), vec!["Glow".to_string()]);
        let answer = answer(2, false, &[], &off_page(&shapes, 960., 540.));
        assert!(answer["warning"].as_str().unwrap().contains("Glow"));
    }

    #[test]
    fn path_data_reads_relative_smooth_and_arc_commands() {
        let segs = path_segments("m10 10 h 20 v 20 s 10 10 20 0 t 10 10 a 5 5 0 0 1 10 0 z").unwrap();
        assert!(matches!(segs[0], Seg::Move(10., 10.)));
        assert!(matches!(segs[1], Seg::Line(30., 10.)));
        assert!(matches!(segs[2], Seg::Line(30., 30.)));
        assert!(segs.iter().any(|s| matches!(s, Seg::Cubic(..))));
        assert!(matches!(segs.last(), Some(Seg::Close)));
        assert!(path_segments("M 0 0 L").is_none());
    }

    #[test]
    fn transforms_and_group_opacity_carry_to_the_shapes() {
        let (shapes, _, _) = page(r##"<svg viewBox="0 0 960 540"><g transform="translate(100 50)" opacity="0.5"><rect width="10" height="20" fill="#000"/></g></svg>"##);
        let f = shapes[0].xfrm.unwrap();
        assert!((f.x - 100.).abs() < 0.01 && (f.y - 50.).abs() < 0.01);
        let Some(Fill::Solid { color }) = &shapes[0].fill else { panic!("solid fill") };
        assert!(!color.mods.is_empty(), "half transparent");
    }
}
