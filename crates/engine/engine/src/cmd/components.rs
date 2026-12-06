//! Measured page compositions. Only ordinary DrawingML objects leave this module.
use kition_slide_color::SchemeSlot::{self, Accent1, Accent2, Accent3, Bg1, Bg2, Tx1};
use kition_slide_geom::Xfrm;
use kition_slide_model::resolve::Ctx;
use kition_slide_model::text::{Align, Anchor, AutoFit, BodyProps, ParaProps, Paragraph, Run, RunKind, RunProps, Spacing, TextBody};
use kition_slide_color::ColorTransform::{Alpha, LumMod, LumOff};
use kition_slide_model::{Background, ColorRef, Fill, Geom, LayoutId, LayoutType, Line, Shape, ShapeId, ShapeKind, SlideFile, Table};
use serde::Deserialize;
use serde_json::Value;

use super::bad;
use crate::{EngineError, Result};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Component {
    Hero,
    Section,
    Cards,
    Flow,
    Comparison,
    Table,
    Kpi,
    Quote,
    Closing,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    label: String,
    /// The item the page points at (the recommended option, the current step): drawn on the
    /// accent colour so it stands out from the others.
    #[serde(default)]
    highlight: bool,
    /// A figure shown large above the title (a price, a metric), with `unit` after it in small type.
    #[serde(default)]
    value: String,
    #[serde(default)]
    unit: String,
    /// A short tag drawn as a pill on the card's top edge ("RECOMMENDED", "NEW").
    #[serde(default)]
    badge: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    component: Component,
    title: String,
    #[serde(default)]
    eyebrow: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    brand: String,
    #[serde(default)]
    items: Vec<Item>,
    #[serde(default)]
    rows: Vec<Vec<String>>,
    #[serde(default)]
    value: String,
    #[serde(default)]
    attribution: String,
    #[serde(default)]
    action: String,
    /// table: the column (from 0) the page points at, drawn on the accent colour.
    #[serde(default)]
    highlight: Option<usize>,
}

fn invalid(message: impl Into<String>) -> EngineError {
    bad("page", message.into())
}

/// The least space between a page's headline and its body, and between the body and the footer.
const BODY_GAP: f64 = 18.;

struct Canvas<'a> {
    ctx: Ctx<'a>,
    shapes: Vec<Shape>,
    unit: f64,
    width: f64,
    height: f64,
    margin: f64,
    padding: f64,
    radius: f64,
    headline: f64,
    /// The page's colours: the theme's own, or their opposites on a page of the other tone.
    tone: Tone,
}

/// Which colours a page draws with. Cover, section, quote and closing pages are dark and the
/// content pages between them light, in every theme, so a presentation has a rhythm; a page of
/// the theme's own tone uses its colours as they are, a page of the other tone their opposites.
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Theme,
    /// A light page in a dark theme.
    Lighter,
    /// A dark page in a light theme.
    Darker,
}

fn shade(slot: SchemeSlot, m: i32, o: i32) -> ColorRef {
    let c = ColorRef::scheme(slot).with(LumMod(m));
    if o == 0 { c } else { c.with(LumOff(o)) }
}

#[derive(Clone, Copy)]
struct CardStyle {
    label: f64,
    title: f64,
    body: f64,
    extra_padding: f64,
    gap: f64,
}

const COMPACT: CardStyle = CardStyle { label: 15., title: 25., body: 18., extra_padding: 0., gap: 6. };
const LARGE: CardStyle = CardStyle { label: 16., title: 28., body: 20., ..COMPACT };
const DISPLAY: CardStyle = CardStyle { title: 30., body: 22., ..LARGE };
const POSTER: CardStyle = CardStyle { label: 18., title: 34., body: 24., extra_padding: 0., gap: 10. };
/// How far a card may grow past its text to even out a row or fill the page's body: within what
/// the check accepts as a filled card (`slide.card-empty-fill`).
const STRETCH: f64 = 1.5;

// Component paragraphs contain a single editable run. Check each soft-wrapped
// segment independently, including the line immediately before a hard break.
fn orphan_margin(para: &Paragraph, lines: &[kition_slide_text::LineInfo]) -> Option<f64> {
    if lines.len() < 2 {
        return None;
    }
    let run = para.runs.first()?;
    let chars: Vec<_> = run.text.chars().collect();
    let hard_break = |c: &char| matches!(c, '\n' | '\u{b}');
    for (i, pair) in lines.windows(2).enumerate() {
        let (prev, tail) = (&pair[0], &pair[1]);
        if chars[prev.end..tail.start].iter().any(hard_break) {
            continue;
        }
        // A dictionary break can leave a short leading word on its own. In a
        // card, give the type selector a chance to fit another word beside it.
        if short_cjk_line(&chars[prev.start..prev.end]).is_some() {
            return Some(0.);
        }
        if lines.get(i + 2).is_some_and(|next| !chars[tail.end..next.start].iter().any(hard_break)) {
            continue;
        }
        let text = &chars[tail.start..tail.end];
        if let Some(letters) = short_cjk_line(text) {
            let difference = (prev.extent.1 - prev.extent.0) - (tail.extent.1 - tail.extent.0);
            return Some((difference / lines.len() as f64).clamp(0., (4 - letters) as f64 * run.props.size.unwrap_or_default()));
        }
    }
    None
}

fn short_cjk_line(text: &[char]) -> Option<usize> {
    let letters = text.iter().filter(|c| c.is_alphanumeric()).count();
    let cjk = text.iter().any(|&c| c.is_alphanumeric() && kition_slide_fonts::script::slot_of(c) == Some(kition_slide_fonts::FontSlot::EastAsian));
    (cjk && letters <= 2).then_some(letters)
}

#[derive(Default)]
struct CardWrap {
    title_lines: usize,
    wrapped_body_lines: std::collections::BTreeSet<usize>,
    splits_word: bool,
    orphan: bool,
}

impl CardWrap {
    fn record_breaks(&mut self, text: &str, lines: &[kition_slide_text::LineInfo], body: bool) {
        let mut starts = lines.iter().skip(1).map(|line| line.start).peekable();
        if starts.peek().is_none() {
            return;
        }
        let mut words = kition_slide_text::word_boundaries(text).peekable();
        let mut authored = 0;
        let mut first = 0;
        for (i, (byte, ch)) in text.char_indices().enumerate() {
            let word = words.next_if_eq(&byte).is_some();
            if starts.next_if_eq(&i).is_some() && i > first {
                self.splits_word |= !word;
                if body {
                    self.wrapped_body_lines.insert(authored);
                }
            }
            if matches!(ch, '\n' | '\u{b}') {
                authored += 1;
                first = i + 1;
            }
        }
    }
}

impl Canvas<'_> {
    /// A role's colour on this page. The roles are named by the slot the theme's own tone uses:
    /// Tx1 headline ink, Accent3 secondary ink, Accent1 accent, Bg2 card surface, Accent2 edges
    /// and rules, Bg1 ink on the accent.
    fn color(&self, slot: SchemeSlot) -> ColorRef {
        match (self.tone, slot) {
            (Tone::Theme, _) => ColorRef::scheme(slot),
            (Tone::Lighter, Tx1) => ColorRef::scheme(Bg1),
            (Tone::Lighter, Accent3) => ColorRef::scheme(Accent2),
            (Tone::Lighter, Accent1) => shade(Accent1, 42000, 0),
            (Tone::Lighter, Bg2) => ColorRef::rgb(kition_slide_color::Rgba::WHITE),
            (Tone::Lighter, Accent2) => shade(Accent3, 90000, 0),
            (Tone::Lighter, Bg1) => ColorRef::scheme(Tx1),
            (Tone::Darker, Tx1) => ColorRef::scheme(Bg1),
            (Tone::Darker, Accent3) => shade(Bg2, 78000, 0),
            (Tone::Darker, Accent1) => shade(Accent1, 55000, 45000),
            (Tone::Darker, Bg2) => shade(Tx1, 85000, 15000),
            (Tone::Darker, Accent2) => shade(Tx1, 70000, 30000),
            (Tone::Darker, Bg1) => ColorRef::scheme(Tx1),
            (_, other) => ColorRef::scheme(other),
        }
    }
    /// The page's own background when its tone is not the theme's.
    fn ground(&self) -> Option<Background> {
        let fill = match self.tone {
            Tone::Theme => return None,
            Tone::Lighter => shade(Tx1, 100000, 0),
            Tone::Darker => ColorRef::scheme(Tx1),
        };
        Some(Background::Fill { fill: Fill::solid(fill) })
    }
    fn panel_geometry(&self, width: f64, height: f64) -> Geom {
        Geom::Preset { name: "roundRect".into(), adj: vec![100000. * self.radius * self.unit / height.min(width)] }
    }

    fn paragraph(&self, text: &str, size: f64, slot: SchemeSlot, bold: bool, gap: f64) -> Paragraph {
        let fonts = &self.ctx.master.theme.fonts;
        let props = RunProps {
            size: Some(size * self.unit),
            bold: Some(bold),
            font: Some(if size >= 32. { fonts.major.latin.clone() } else { fonts.minor.latin.clone() }),
            fill: Some(Fill::solid(self.color(slot))),
            ..Default::default()
        };
        Paragraph {
            props: ParaProps {
                align: Some(Align::Left),
                hanging_punct: Some(false),
                space_after: Some(Spacing::Pts(gap * self.unit)),
                ..Default::default()
            },
            runs: vec![Run::with(text, props)],
            ..Default::default()
        }
    }

    // Work in proportional page units. Run the renderer's own wrap and line measurement at
    // the final width, including the rounded preset's inset text rectangle.
    fn block(&self, name: &str, width: f64, paras: Vec<Paragraph>, padding: f64) -> Shape {
        self.measured_block(name, width, paras, padding, true)
    }

    fn measured_block(&self, name: &str, width: f64, paras: Vec<Paragraph>, padding: f64, fit_orphans: bool) -> Shape {
        let panel = padding > 0.;
        let pad = padding * self.unit;
        let body = TextBody {
            body: BodyProps {
                inset_l: Some(pad),
                inset_t: Some(pad),
                inset_r: Some(pad),
                inset_b: Some(pad),
                anchor: Some(Anchor::Top),
                wrap: Some(true),
                autofit: Some(AutoFit::None),
                ..Default::default()
            },
            paragraphs: paras,
            ..Default::default()
        };
        let mut sh = Shape {
            name: name.into(),
            text: Some(body),
            text_box: !panel,
            fill: Some(if panel { Fill::solid(self.color(Bg2)) } else { Fill::None }),
            line: Some(if panel { Line::solid(self.color(Accent2), self.unit) } else { Line::none() }),
            ..Default::default()
        };
        let w = width * self.unit;
        let mut h = 50. * self.unit;
        let mut pass = 0;
        loop {
            if panel {
                sh.geom = self.panel_geometry(w, h);
            }
            let rect = kition_slide_render::shape_geometry(&sh, w, h).text_rect;
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let Some(text) = &sh.text else { break };
            let layout = kition_slide_text::layout(&self.ctx, &sh, text, &opts);
            let mut changed = false;
            if fit_orphans && let Some(body) = sh.text.as_mut() {
                for (index, para) in body.paragraphs.iter_mut().enumerate() {
                    let (first, count) = layout.para_lines[index];
                    if let Some(margin) = orphan_margin(para, &layout.lines[first..first + count]) {
                        if pass == 0 {
                            para.props.margin_right = Some(margin);
                            changed = true;
                        } else if panel
                            && let Some(size) = &mut para.runs[0].props.size
                            && *size > 12. * self.unit
                        {
                            // A single margin may not balance multiple explicit lines.
                            para.props.margin_right = None;
                            *size = (*size - self.unit).max(12. * self.unit);
                            changed = true;
                        }
                    }
                }
            }
            h = (layout.content_height + 2. * pad + (h - (rect.y1 - rect.y0)) + 2. * self.unit).ceil();
            pass += 1;
            if pass >= 4 && !changed {
                break;
            }
        }
        sh.xfrm = Some(Xfrm::new(0., 0., w, h));
        sh
    }

    // A reader that takes the last legal break can strand a word even when our
    // own renderer balances it. Store the measured breaks in that paragraph
    // after the card style and frame have been selected.
    fn preserve_line_endings(&self, shape: &mut Shape) {
        let Some(body) = &shape.text else { return };
        let frame = shape.xfrm.unwrap_or_default();
        let rect = kition_slide_render::shape_geometry(shape, frame.w, frame.h).text_rect;
        let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
        let greedy = kition_slide_text::greedy_component_layout(&self.ctx, shape, body, &opts);
        let affected: Vec<_> = body
            .paragraphs
            .iter()
            .zip(&greedy.para_lines)
            .enumerate()
            .filter_map(|(i, (p, &(first, count)))| orphan_margin(p, &greedy.lines[first..first + count]).map(|_| i))
            .collect();
        if affected.is_empty() {
            return;
        }
        let measured = kition_slide_text::layout(&self.ctx, shape, body, &opts);
        let Some(body) = &mut shape.text else { return };
        for i in affected {
            let text = &mut body.paragraphs[i].runs[0].text;
            let (first, count) = measured.para_lines[i];
            let mut starts = measured.lines[first..first + count].iter().skip(1).map(|line| line.start).peekable();
            let mut result = String::with_capacity(text.len());
            for (n, c) in text.chars().enumerate() {
                if starts.next_if_eq(&n).is_some() && !result.ends_with(['\n', '\u{b}']) {
                    result.push('\n');
                }
                result.push(c);
            }
            *text = result;
        }
    }

    fn place(&mut self, mut shape: Shape, x: f64, y: f64) -> usize {
        self.preserve_line_endings(&mut shape);
        let i = self.shapes.len();
        shape.id = ShapeId(i as u32 + 1);
        if let Some(frame) = shape.xfrm.as_mut() {
            frame.x = x * self.unit;
            frame.y = y * self.unit;
        }
        self.shapes.push(shape);
        i
    }
    fn rule(&mut self, x: f64, y: f64, w: f64, h: f64, slot: SchemeSlot) {
        self.place(
            Shape {
                name: "Rule".into(),
                decorative: true,
                fill: Some(Fill::solid(self.color(slot))),
                line: Some(Line::none()),
                xfrm: Some(Xfrm::new(0., 0., w * self.unit, h * self.unit)),
                ..Default::default()
            },
            x,
            y,
        );
    }
    fn connect(&mut self, a: usize, b: usize, vertical: bool) {
        let f = self.shapes[a].xfrm.unwrap_or_default();
        let g = self.shapes[b].xfrm.unwrap_or_default();
        let (x, y, w, h, start, end) =
            if vertical { (f.x + f.w / 2., f.y + f.h, 0., g.y - f.y - f.h, 2, 0) } else { (f.x + f.w, f.y + f.h / 2., g.x - f.x - f.w, 0., 3, 1) };
        let mut line = Line::solid(self.color(Accent1), 3. * self.unit);
        line.tail = Some(kition_slide_model::style::LineEnd { kind: "triangle".into(), w: "lg".into(), len: "med".into() });
        self.place(
            Shape {
                name: "Sequence".into(),
                kind: ShapeKind::Connector { start: Some((self.shapes[a].id, start)), end: Some((self.shapes[b].id, end)) },
                geom: Geom::preset("straightConnector1"),
                line: Some(line),
                xfrm: Some(Xfrm::new(0., 0., w, h)),
                ..Default::default()
            },
            x / self.unit,
            y / self.unit,
        );
    }
    fn height_of(&self, sh: &Shape) -> f64 {
        sh.xfrm.unwrap_or_default().h / self.unit
    }
    fn remaining(&self, top: f64, h: f64) -> Result<f64> {
        let remaining = self.height - 66. - top - h;
        if remaining < 0. {
            return Err(invalid("page text exceeds the available height; shorten copy or split the page"));
        }
        Ok(remaining)
    }
    fn center_y(&self, top: f64, height: f64) -> Result<f64> {
        Ok(top + self.remaining(top, height)? * 0.5)
    }
    /// A block below a headline: a third of the free space above it, two thirds below.
    fn upper_y(&self, top: f64, height: f64) -> Result<f64> {
        let free = self.remaining(top, height)?;
        Ok(top + (free / 3.).clamp(free.min(BODY_GAP), free))
    }
    /// The width of a one-line text shape's first line, in page units.
    fn line_width(&self, shape: &Shape) -> f64 {
        let frame = shape.xfrm.unwrap_or_default();
        let rect = kition_slide_render::shape_geometry(shape, frame.w, frame.h).text_rect;
        let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
        let Some(body) = &shape.text else { return 0. };
        let layout = kition_slide_text::layout(&self.ctx, shape, body, &opts);
        layout.lines.first().map_or(0., |line| (line.extent.1 - line.extent.0) / self.unit)
    }
    /// How tall a card may grow: STRETCH times its text's height, and never so tall that its lines
    /// fill less than 42% of it (the check reports a card under 40% as mostly empty).
    fn stretch_limit(&self, card: &Shape) -> f64 {
        let frame = card.xfrm.unwrap_or_default();
        let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
        let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
        let natural = self.natural_height(card);
        let Some(body) = &card.text else { return natural };
        let layout = kition_slide_text::layout(&self.ctx, card, body, &opts);
        let lines: f64 = layout.lines.iter().filter(|line| line.end > line.start).map(|line| line.bottom - line.top).sum::<f64>() / self.unit;
        // ... and never with more than 40% of it empty below the last line (the check reports 43%).
        // where the last line ends, measured as the check measures it
        let bottom = layout.lines.last().map_or(natural, |line| line.bottom / self.unit);
        (STRETCH * natural).min(lines / 0.42).min(bottom / 0.62).max(natural)
    }
    /// The height a card's text needs (its frame before any stretching).
    fn natural_height(&self, card: &Shape) -> f64 {
        let frame = card.xfrm.unwrap_or_default();
        let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
        let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
        let Some(body) = &card.text else { return self.height_of(card) };
        let layout = kition_slide_text::layout(&self.ctx, card, body, &opts);
        let pad = body.body.inset_t.unwrap_or_default() + body.body.inset_b.unwrap_or_default();
        (layout.content_height + pad + (frame.h - (rect.y1 - rect.y0)) + 2. * self.unit) / self.unit
    }
    fn item(&self, item: &Item, n: usize, width: f64, style: CardStyle) -> Shape {
        let number = format!("{:02}", n + 1);
        let label = if item.label.trim().is_empty() { &number } else { &item.label };
        // A highlighted card is the accent colour with the page's background colour as its ink.
        let (label_ink, title_ink, body_ink) = if item.highlight { (Bg1, Bg1, Bg1) } else { (Accent1, Tx1, Accent3) };
        let mut paras = vec![self.paragraph(label, style.label, label_ink, true, style.gap)];
        if !item.value.trim().is_empty() {
            // The figure leads; its unit trails in the label's size, on the same line.
            let mut figure = self.paragraph(&item.value, (style.title * 1.45).round(), title_ink, true, style.gap);
            if !item.unit.trim().is_empty() {
                let mut unit = figure.runs[0].clone();
                unit.text = format!(" {}", item.unit.trim());
                unit.props.size = Some(style.label * self.unit);
                unit.props.bold = Some(false);
                unit.props.fill = Some(Fill::solid(self.color(body_ink)));
                figure.runs.push(unit);
            }
            paras.push(figure);
        }
        // Under a figure the title is a caption: the body's size, still bold.
        let title_size = if item.value.trim().is_empty() { style.title } else { style.body };
        paras.push(self.paragraph(&item.title, title_size, title_ink, true, if item.body.is_empty() { 0. } else { style.gap }));
        if !item.body.is_empty() {
            paras.push(self.paragraph(&item.body, style.body, body_ink, false, 0.));
        }
        // Larger candidates must fit as a row at the proposed type size.
        // Only the compact fallback can adjust individual paragraphs.
        let mut card = self.measured_block("Item", width, paras, self.padding + style.extra_padding, style.title == COMPACT.title);
        if item.highlight {
            card.fill = Some(Fill::solid(self.color(Accent1)));
            card.line = Some(Line::solid(self.color(Accent1), self.unit));
        }
        card
    }
    fn header(&self, p: &Page, width: f64, size: f64, subtitle: &str) -> Shape {
        let mut paras = vec![];
        if !p.eyebrow.is_empty() {
            paras.push(self.paragraph(&p.eyebrow, 15., Accent1, true, 10.));
        }
        paras.push(self.paragraph(&p.title, size, Tx1, true, if subtitle.trim().is_empty() { 0. } else { 8. }));
        if !subtitle.trim().is_empty() {
            paras.push(self.paragraph(subtitle, 20., Accent3, false, 0.));
        }
        self.block("Headline", width, paras, 0.)
    }
    fn hero(&mut self, p: &Page, width: f64) -> Result<()> {
        if p.items.len() == 1 {
            return Err(invalid("hero takes no items or two (an input and its result)"));
        }
        let w = width * 0.42;
        if p.items.is_empty() {
            // A title page: an accent bar beside a large title, and two rings on the right.
            let title = self.header(p, width * 0.62, 56., &p.body);
            let h = self.height_of(&title);
            let y = self.center_y(38., h)?;
            self.rule(self.margin, y, 6., h, Accent1);
            self.place(title, self.margin + 26., y);
            self.rings(width);
            return Ok(());
        }
        let title = self.header(p, width - w - 42., 52., &p.body);
        let left = self.center_y(38., self.height_of(&title))?;
        self.place(title, self.margin, left);
        let first = self.item(&p.items[0], 0, w, COMPACT);
        let second = self.item(&p.items[1], 1, w, COMPACT);
        let first_h = self.height_of(&first);
        let y = self.center_y(38., first_h + 32. + self.height_of(&second))?;
        let x = self.margin + width - w;
        let a = self.place(first, x, y);
        let b = self.place(second, x, y + first_h + 32.);
        self.connect(a, b, true);
        Ok(())
    }
    /// The item's badge as a pill on the top edge of its card (shape `card`), inset from its left.
    fn badge(&mut self, item: &Item, card: usize) {
        if item.badge.trim().is_empty() {
            return;
        }
        let frame = self.shapes[card].xfrm.unwrap_or_default();
        let mut tag = self.paragraph(&item.badge.trim().to_uppercase(), 15., if item.highlight { Accent1 } else { Bg1 }, true, 0.);
        tag.props.align = Some(Align::Center);
        let mut pill = self.measured_block("Badge", 200., vec![tag], 0., false);
        // Fit the pill to its text: measure the run at its size and pad it.
        let text_w = self.line_width(&pill);
        let (w, h) = (text_w * 1.1 + 52., 32.);
        if let Some(body) = pill.text.as_mut() {
            body.body.inset_t = Some(3. * self.unit);
            body.body.inset_b = Some(3. * self.unit);
            body.body.inset_l = Some(8. * self.unit);
            body.body.inset_r = Some(8. * self.unit);
            body.body.anchor = Some(Anchor::Middle);
            body.body.wrap = Some(false);
        }
        pill.text_box = false;
        pill.fill = Some(Fill::solid(if item.highlight { self.color(Bg1) } else { self.color(Accent1) }));
        pill.line = Some(Line::none());
        // A rounded end narrower than a semicircle: a full one would leave the text too little room.
        pill.geom = Geom::Preset { name: "roundRect".into(), adj: vec![32000.] };
        pill.xfrm = Some(Xfrm::new(0., 0., w * self.unit, h * self.unit));
        pill.name = "Badge".into();
        self.place(pill, frame.x / self.unit + self.padding, frame.y / self.unit - h / 2.);
    }
    /// Two rings on the right of a cover or closing page, inside the slide.
    fn rings(&mut self, width: f64) {
        let d = (self.height * 0.62).min(width * 0.36);
        let (cx, cy) = (self.width - self.margin - d / 2., self.height * 0.45);
        for (k, slot, weight) in [(1.0, Accent1, 3.), (0.62, Accent2, 2.)] {
            let dd = d * k;
            self.place(
                Shape {
                    name: "Decor".into(),
                    decorative: true,
                    geom: Geom::preset("ellipse"),
                    fill: Some(Fill::None),
                    line: Some(Line::solid(self.color(slot), weight * self.unit)),
                    xfrm: Some(Xfrm::new(0., 0., dd * self.unit, dd * self.unit)),
                    ..Default::default()
                },
                cx - dd / 2.,
                cy - dd / 2.,
            );
        }
    }
    fn card_wrap(&self, card: &Shape) -> CardWrap {
        let frame = card.xfrm.unwrap_or_default();
        let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
        let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
        let Some(body) = &card.text else { return CardWrap::default() };
        let layout = kition_slide_text::layout(&self.ctx, card, body, &opts);
        let mut wrap = CardWrap { title_lines: layout.para_lines[1].1, ..Default::default() };
        for (i, (para, &(first, count))) in body.paragraphs.iter().zip(&layout.para_lines).enumerate() {
            let lines = &layout.lines[first..first + count];
            wrap.orphan |= orphan_margin(para, lines).is_some();
            wrap.record_breaks(&para.runs[0].text, lines, i == 2);
        }
        wrap
    }

    fn columns(&mut self, p: &Page, width: f64, top: f64) -> Result<()> {
        let compare = matches!(p.component, Component::Comparison);
        let flow = matches!(p.component, Component::Flow);
        let cols = if !flow && p.items.len() == 4 { 2 } else { p.items.len() };
        let gap = if flow || compare { 42. } else { 18. };
        let w = (width - gap * (cols - 1) as f64) / cols as f64;
        let measure = |style| {
            let mut cards: Vec<_> = p.items.iter().enumerate().map(|(i, item)| self.item(item, i, w, style)).collect();
            let heights: Vec<_> = cards.chunks(cols).map(|row| row.iter().map(|s| self.height_of(s)).fold(0., f64::max)).collect();
            let total = heights.iter().sum::<f64>() + 16. * (heights.len() - 1) as f64;
            for (index, card) in cards.iter_mut().enumerate() {
                // A row's cards take its height as far as each may grow: alike cards line up top
                // and bottom, and a much shorter one keeps its top in line without going empty.
                let h = heights[index / cols].min(self.stretch_limit(card));
                if let Some(frame) = card.xfrm.as_mut() {
                    frame.h = h * self.unit;
                    card.geom = self.panel_geometry(frame.w, frame.h);
                }
            }
            (cards, heights, total)
        };
        let available = self.remaining(top, 0.)?;
        let base_wraps: Vec<_> = measure(COMPACT).0.iter().map(|card| self.card_wrap(card)).collect();
        // Try the larger type with comfortable insets first, then give back the
        // extra padding before stepping down the type. Each trial rewraps at its final width.
        let (mut cards, mut heights, mut total, chosen) = [POSTER, DISPLAY, LARGE, COMPACT]
            .into_iter()
            .flat_map(|style| [CardStyle { extra_padding: 4., gap: 8., ..style }, style])
            .find_map(|style| {
                let (cards, heights, height) = measure(style);
                let compact = style.title == COMPACT.title && style.extra_padding == COMPACT.extra_padding;
                (height <= available
                    && cards.iter().zip(&base_wraps).all(|(card, base)| {
                        let wrap = self.card_wrap(card);
                        wrap.title_lines <= base.title_lines
                            && !wrap.orphan
                            && (compact || (!wrap.splits_word && wrap.wrapped_body_lines.is_subset(&base.wrapped_body_lines)))
                    }))
                .then_some((cards, heights, height, style))
            })
            .ok_or_else(|| invalid("page text exceeds the available height; shorten copy or split the page"))?;
        // Grow the rows towards the page's body (each card within STRETCH of its own text), then
        // hang the grid in the upper third of what is left: close to its headline, the rest of
        // the space above the footer.
        // Each card's limit, measured at its natural height (a stretched frame changes the inset).
        let limits: Vec<f64> = p.items.iter().enumerate().map(|(i, item)| self.stretch_limit(&self.item(item, i, w, chosen))).collect();
        let fill = (available - 2. * BODY_GAP - total).max(0.);
        if fill > 0. {
            let rows = heights.len() as f64;
            for (r, row) in cards.chunks_mut(cols).enumerate() {
                // A row grows only as far as its sparsest card may, so every card stays filled.
                let row_limits = &limits[r * cols..(r * cols + row.len())];
                let limit = row_limits.iter().copied().fold(f64::INFINITY, f64::min);
                let grown = (heights[r] + fill / rows).min(limit.max(heights[r]));
                for (card, own) in row.iter_mut().zip(row_limits) {
                    let cap = grown.min(*own);
                    if let Some(frame) = card.xfrm.as_mut() {
                        frame.h = cap.max(frame.h / self.unit).min(own.max(frame.h / self.unit)) * self.unit;
                        card.geom = self.panel_geometry(frame.w, frame.h);
                    }
                }
                let grown_row = row.iter().map(|s| self.height_of(s)).fold(0., f64::max);
                total += grown_row - heights[r];
                heights[r] = grown_row;
            }
        }
        let mut y = self.upper_y(top, total)?;
        if compare {
            self.rule(self.width / 2., y, 1.5, total, Accent2);
        }
        let mut previous = None;
        for (i, card) in cards.into_iter().enumerate() {
            let col = i % cols;
            let row_height = heights[i / cols];
            let id = self.place(card, self.margin + col as f64 * (w + gap), y);
            self.badge(&p.items[i], id);
            if flow && let Some(last) = previous {
                self.connect(last, id, false);
            }
            previous = Some(id);
            if col + 1 == cols {
                y += row_height + 16.;
            }
        }
        Ok(())
    }
    fn table(&mut self, p: &Page, width: f64, top: f64) -> Result<()> {
        let cols = p.rows.first().map_or(0, Vec::len);
        if !(2..=5).contains(&cols) || !(2..=7).contains(&p.rows.len()) || p.rows.iter().any(|row| row.len() != cols) {
            return Err(invalid("rows needs a header and 1–6 data rows, each with the same 2–5 cells"));
        }
        if p.highlight.is_some_and(|c| c >= cols) {
            return Err(invalid("highlight names a column from 0 that the rows have"));
        }
        let available = self.remaining(top, 0.)? - BODY_GAP;
        // The largest type (20 or 18 pt) whose rows fit, rows then grown towards the body (at most 64 pt).
        let size = if p.rows.len() as f64 * 56. <= available { 20. } else { 18. };
        let mut table = Table::new(p.rows.len(), cols, width * self.unit, 1.);
        for (r, values) in p.rows.iter().enumerate() {
            for (c, value) in values.iter().enumerate() {
                let marked = p.highlight == Some(c);
                // With a highlighted column the other headers step back, so the one column leads.
                // Headers are bold ink over a rule, not a coloured band; the highlighted column is
                // a tint of the accent with an accent header.
                let (ink, bold) = match (r == 0, marked) {
                    (true, true) => (Bg1, true),
                    (true, false) => (Tx1, true),
                    (false, true) => (Tx1, true),
                    (false, false) => (Tx1, false),
                };
                let mut cell_text = self.block("Cell", width / cols as f64 - 24., vec![self.paragraph(value, size, ink, bold, 0.)], 0.);
                self.preserve_line_endings(&mut cell_text);
                let row = &mut table.rows[r];
                row.height = row.height.max((self.height_of(&cell_text) + 20.) * self.unit);
                let cell = &mut row.cells[c];
                cell.text = cell_text.text.unwrap_or_default();
                cell.margins = Some([12. * self.unit, 12. * self.unit, 10. * self.unit, 10. * self.unit]);
                cell.fill = Some(match (r == 0, marked) {
                    (true, true) => Fill::solid(self.color(Accent1)),
                    (false, true) => Fill::solid(self.color(Accent1).with(Alpha(16000))),
                    (_, false) if r % 2 == 0 && r > 0 => Fill::solid(self.color(Bg2)),
                    _ => Fill::None,
                });
                // Rows grow to fill the body: the text sits in the middle of its row.
                cell.anchor = Some(Anchor::Middle);
                // Only horizontal rules: a heavier one under the header row.
                let rule = |w: f64| Some(Line::solid(self.color(Accent2), w * self.unit));
                cell.borders = [None, None, None, None];
                cell.borders[1] = if r == 0 { None } else { rule(0.75) };
                cell.borders[3] = if r == 0 { Some(Line::solid(self.color(Tx1), 1.5 * self.unit)) } else { rule(0.75) };
            }
        }
        let natural = table.height() / self.unit;
        if natural < available {
            let grow = ((available - natural) / p.rows.len() as f64).min(64.);
            for row in &mut table.rows {
                row.height = (row.height / self.unit + grow).min(64f64.max(row.height / self.unit)) * self.unit;
            }
        }
        let h = table.height();
        let y = self.upper_y(top, h / self.unit)?;
        self.place(
            Shape { name: "Table".into(), kind: ShapeKind::Table(table), xfrm: Some(Xfrm::new(0., 0., width * self.unit, h)), ..Default::default() },
            self.margin,
            y,
        );
        Ok(())
    }

    fn build(&mut self, p: &Page, number: usize) -> Result<()> {
        let width = self.width - 2. * self.margin;
        let count = match p.component {
            Component::Comparison => 2..=2,
            Component::Hero => 0..=2,
            Component::Cards | Component::Flow => 2..=4,
            Component::Closing => 0..=1,
            _ => 0..=0,
        };
        if p.title.trim().is_empty() || !count.contains(&p.items.len()) || p.items.iter().any(|item| item.title.trim().is_empty()) {
            return Err(invalid(format!("supply a title and {count:?} titled items for this component")));
        }
        match p.component {
            Component::Hero => self.hero(p, width)?,
            Component::Cards | Component::Comparison | Component::Flow | Component::Table => {
                // A short grid subtitle can share the eyebrow band. Clearing its text
                // later in an editable deck then leaves the grid directly below the title.
                let mut subtitle = p.body.as_str();
                if matches!(p.component, Component::Cards) && p.items.len() == 4 && !p.eyebrow.trim().is_empty() && !subtitle.trim().is_empty() {
                    let eyebrow_width = width / 3.;
                    let subtitle_width = width - eyebrow_width - 18.;
                    let eyebrow = self.block("Eyebrow", eyebrow_width, vec![self.paragraph(&p.eyebrow, 15., Accent1, true, 0.)], 0.);
                    let mut context = self.paragraph(subtitle, 15., Accent3, false, 0.);
                    context.props.align = Some(Align::Right);
                    let context = self.block("Subtitle", subtitle_width, vec![context], 0.);
                    if self.height_of(&eyebrow) <= 24. && self.height_of(&context) <= 24. {
                        self.place(context, self.margin + width - subtitle_width, 32.);
                        subtitle = "";
                    }
                }
                let head = self.header(p, width, self.headline, subtitle);
                let top = 32. + self.height_of(&head) + 14.;
                self.place(head, self.margin, 32.);
                if matches!(p.component, Component::Table) {
                    self.table(p, width, top)?;
                } else {
                    self.columns(p, width, top)?;
                }
            }
            Component::Kpi | Component::Quote | Component::Closing | Component::Section => {
                let mut paras = vec![];
                if !p.eyebrow.is_empty() {
                    paras.push(self.paragraph(&p.eyebrow, 16., Accent1, true, 16.));
                }
                if matches!(p.component, Component::Kpi) {
                    if p.value.trim().is_empty() {
                        return Err(invalid("kpi needs a value"));
                    }
                    paras.push(self.paragraph(&p.value, 82., Accent1, true, 10.));
                }
                paras.push(self.paragraph(&p.title, if matches!(p.component, Component::Kpi) { 36. } else { 48. }, Tx1, true, 10.));
                if !p.body.trim().is_empty() {
                    paras.push(self.paragraph(&p.body, 22., Accent3, false, 12.));
                }
                let credit = match p.component {
                    Component::Closing => Some(&p.action),
                    Component::Quote => Some(&p.attribution),
                    _ => None,
                };
                if let Some(copy) = credit {
                    if copy.trim().is_empty() {
                        return Err(invalid("closing needs an action and quote needs attribution"));
                    }
                    paras.push(self.paragraph(copy, 22., Accent1, true, 0.));
                }
                let mut text_width = width;
                if let Some(item) = p.items.first() {
                    let card_width = width * 0.42;
                    let card = self.item(item, 0, card_width, COMPACT);
                    let y = self.center_y(34., self.height_of(&card))?;
                    self.place(card, self.margin + width - card_width, y);
                    text_width -= card_width + 42.;
                }
                if matches!(p.component, Component::Closing) && p.items.is_empty() {
                    self.rings(width);
                    text_width = width * 0.6;
                }
                let block = self.block("Statement", text_width, paras, 0.);
                let h = self.height_of(&block);
                let y = self.center_y(34., h)?;
                if matches!(p.component, Component::Quote) {
                    self.rule(self.margin - 16., y, 4., h, Accent1);
                } else {
                    self.rule(self.margin, y - 14., 56., 3., Accent1);
                }
                self.place(block, self.margin, y);
            }
        }
        // A native field follows slide moves and insertions when the deck is presented.
        self.rule(self.margin, self.height - 49., width, 1., Accent2);
        let mut page = self.paragraph(&number.to_string(), 15., Accent1, true, 0.);
        page.props.align = Some(Align::Right);
        page.runs[0].kind = RunKind::Field { field: "slidenum".into() };
        let footer = self.block("Page number", 72., vec![page], 0.);
        self.place(footer, self.width - self.margin - 72., self.height - 38.);
        if !p.brand.is_empty() {
            let brand = self.block("Brand", width - 90., vec![self.paragraph(&p.brand, 15., Accent3, false, 0.)], 0.);
            if self.height_of(&brand) > 34. {
                return Err(invalid("shorten the footer brand to one line"));
            }
            self.place(brand, self.margin, self.height - 38.);
        }
        Ok(())
    }
}

/// The page's shapes, and its own background when its tone is not the theme's.
pub(super) fn compose(doc: &mut SlideFile, layout: LayoutId, value: &Value, index: usize) -> Result<(Vec<Shape>, Option<Background>)> {
    let page: Page = serde_json::from_value(value.clone()).map_err(|e| invalid(e.to_string()))?;
    let (master, layout) = doc.layout(layout).ok_or_else(|| invalid("missing layout"))?;
    if layout.kind != LayoutType::Blank {
        return Err(invalid("use layout blank with a page"));
    }
    let unit = (doc.slide_size.width / 960.).min(doc.slide_size.height / 540.);
    let linen = master.theme.name == "Linen";
    let dark_theme = master.color_map.iter().any(|(k, v)| k == "bg1" && v == "dk1");
    let dark_page = matches!(page.component, Component::Hero | Component::Section | Component::Quote | Component::Closing);
    let tone = match (dark_theme, dark_page) {
        (true, false) => Tone::Lighter,
        (false, true) => Tone::Darker,
        _ => Tone::Theme,
    };
    let mut canvas = Canvas {
        ctx: Ctx::for_layout(doc, master, layout),
        shapes: vec![],
        unit,
        width: doc.slide_size.width / unit,
        height: doc.slide_size.height / unit,
        margin: if linen { 56. } else { 48. },
        padding: if linen { 16. } else { 14. },
        radius: if linen { 6. } else { 10. },
        headline: if linen { 36. } else { 38. },
        tone,
    };
    canvas.build(&page, index + doc.first_slide_number as usize)?;
    // Mark the headline in the selection pane. Its shape name persists in PPTX.
    let kind = value["component"].as_str().unwrap_or_default();
    if let Some(head) = canvas.shapes.iter_mut().find(|s| matches!(s.name.as_str(), "Headline" | "Statement")) {
        head.name = format!("Page · {kind}");
    }
    let ground = canvas.ground();
    let mut shapes = canvas.shapes;
    super::edit::reid(doc, &mut shapes);
    Ok((shapes, ground))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use kition_slide_model::defaults;
    use serde_json::json;

    #[test]
    fn closing_action_orphan() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let pages: Vec<Value> =
            serde_json::from_str(include_str!("../../../../../cases/regressions/issue-closing-action-orphan/input/pages.json")).unwrap();
        let shapes = compose(&mut doc, layout, &pages[0], 4).unwrap().0;
        let head = shapes.iter().find(|s| s.name == "Page · closing").unwrap();
        let action = head.text.as_ref().unwrap().paragraphs.last().unwrap();
        let copy = &action.runs[0].text;
        assert_eq!(copy.replace('\n', ""), pages[0]["action"].as_str().unwrap());
        assert!(copy.lines().count() > 1);
        let mut byte = 0;
        for line in copy.lines() {
            assert!(line.chars().filter(|c| c.is_alphanumeric()).count() >= 3);
            assert!(kition_slide_text::word_boundaries(pages[0]["action"].as_str().unwrap()).any(|b| b == byte));
            byte += line.len();
        }
    }

    #[test]
    fn statement_margin() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let pages: Vec<Value> = serde_json::from_str(include_str!("../../../../../cases/regressions/issue-kpi-margin/input/pages.json")).unwrap();
        for kind in ["kpi", "section", "quote"] {
            let mut page = pages[0].clone();
            page["component"] = json!(kind);
            page["attribution"] = json!("Field team");
            let shapes = compose(&mut doc, layout, &page, 3).unwrap().0;
            let head = shapes.iter().find(|s| s.name.starts_with("Page · ")).unwrap().xfrm.unwrap();
            let footer = shapes.iter().find(|s| s.name == "Brand").unwrap().xfrm.unwrap();
            assert_eq!(head.x, footer.x, "{kind}");
        }
    }

    #[test]
    fn body_stepup_preserves_the_authored_flow_lines() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let pages: Vec<Value> = serde_json::from_str(include_str!("../../../../../cases/regressions/issue-body-stepup/input/pages.json")).unwrap();
        let shapes = compose(&mut doc, layout_id, &pages[0], 0).unwrap().0;
        let (master, layout) = doc.layout(layout_id).unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            let frame = card.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let body = card.text.as_ref().unwrap();
            let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, body, &opts);
            assert_eq!(measured.para_lines[2].1, 2, "{}", body.paragraphs[2].runs[0].text);
        }
    }

    #[test]
    fn narrow_flow_keeps_titles_and_cjk_body_endings_readable() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let page = json!({"component":"flow","title":"工作流程","items":[
            {"title":"描述目标","body":"给出主题、受众\n与交付格式"},
            {"title":"创建与修改","body":"组织内容\n编辑文字和图形"},
            {"title":"预览与检查","body":"查看版面\n发现溢出和缺失"},
            {"title":"确认与交付","body":"继续迭代\n保存或导出文件"}
        ]});
        let shapes = compose(&mut doc, layout_id, &page, 0).unwrap().0;
        let (master, layout) = doc.layout(layout_id).unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            let frame = card.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let body = card.text.as_ref().unwrap();
            let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, body, &opts);
            assert_eq!(measured.para_lines[1].1, 1, "{}", body.paragraphs[1].runs[0].text);
            for line in &measured.lines[measured.para_lines[2].0..] {
                assert!(line.end - line.start >= 3, "short body line {}..{}", line.start, line.end);
            }
        }
    }

    #[test]
    fn card_balance_centers_mixed_height_items_and_caps_each_frame() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let page = json!({"component":"comparison","title":"Study","items":[
            {"title":"Brief"},{"title":"Methods","body":"Observe the inlet\nMeasure the tide\nRecord the depth\nCompare the readings"}
        ]});
        let shapes = compose(&mut doc, layout, &page, 0).unwrap().0;
        let cards: Vec<_> = shapes.iter().filter(|s| s.name == "Item").collect();
        let first = cards[0].xfrm.unwrap();
        let second = cards[1].xfrm.unwrap();
        let heading = shapes[0].xfrm.unwrap();
        let footer = shapes.iter().rfind(|s| s.name == "Rule").unwrap().xfrm.unwrap();
        // A row's cards share its top and hang below the headline (owner approved 2026-12-06).
        assert!(first.h < second.h && (first.y - second.y).abs() < 0.5);
        let (above, below) = (second.y - heading.y - heading.h, footer.y - second.y - second.h);
        assert!(above >= 14. && above <= below + 3.1, "above {above}, below {below}");
        for card in cards {
            let frame = card.xfrm.unwrap();
            let body = card.text.as_ref().unwrap();
            assert!(body.paragraphs.iter().all(|p| p.props.space_before.is_none()));
            let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
            let (master, layout) = doc.layout(layout).unwrap();
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, body, &opts);
            let natural = measured.content_height + body.body.inset_t.unwrap() + body.body.inset_b.unwrap() + frame.h - (rect.y1 - rect.y0) + 3.;
            assert!(frame.h <= 1.5 * natural);
        }
    }

    #[test]
    fn card_balance_grid_subtitle_shares_the_eyebrow_band_when_it_fits() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let mut page = json!({"component":"cards","title":"Tide study","eyebrow":"FIELD NOTES","items":vec![json!({"title":"Pier"});4]});
        let bare = compose(&mut doc, layout, &page, 0).unwrap().0;
        page["body"] = json!("Across four stations");
        let captioned = compose(&mut doc, layout, &page, 0).unwrap().0;
        assert!(captioned.iter().any(|s| s.name == "Subtitle"));
        for card in bare.iter().filter(|s| s.name == "Item") {
            assert!(captioned.iter().any(|s| s.name == "Item" && s.xfrm == card.xfrm));
        }
    }

    #[test]
    fn card_balance_display_titles_keep_the_last_line_readable() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        for (kind, repeat) in [("hero", 10), ("section", 19), ("closing", 11)] {
            let mut page = json!({"component":kind,"eyebrow":"FIELD STUDY","title":format!("Kition\n{}", "山".repeat(repeat))});
            let item = json!({"title":"Pier"});
            match kind {
                "hero" => page["items"] = json!([item, item]),
                "closing" => {
                    page["action"] = json!("Visit");
                    page["items"] = json!([item]);
                }
                _ => (),
            }
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap().0;
            let head = shapes.iter().find(|s| s.name.starts_with("Page · ")).unwrap();
            let body = head.text.as_ref().unwrap();
            let frame = head.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(head, frame.w, frame.h).text_rect;
            let (master, layout) = doc.layout(layout_id).unwrap();
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), head, body, &opts);
            let (first, count) = measured.para_lines[1];
            let last = &measured.lines[first + count - 1];
            assert!(count >= 3 && last.end - last.start >= 3, "{kind}: {count} lines, tail {}", last.end - last.start);
        }
    }

    #[test]
    fn component_body_fill() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        for (component, count) in [("flow", 4), ("flow", 3), ("cards", 3), ("cards", 4), ("comparison", 2)] {
            let items = vec![json!({"title":"Observe","body":"Read the tide."}); count];
            let page = json!({"component":component,"title":"Field study","items":items});
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap().0;
            let cards: Vec<_> = shapes.iter().filter(|s| s.name == "Item").collect();
            assert_eq!(cards.len(), count);
            let first = cards[0].xfrm.unwrap();
            let last = cards[count - 1].xfrm.unwrap();
            let footer = shapes.iter().rfind(|s| s.name == "Rule").unwrap().xfrm.unwrap();
            let head = shapes[0].xfrm.unwrap();
            let gap = footer.y - (last.y + last.h);
            // The grid hangs below its headline (owner approved 2026-12-06): it is never closer to the
            // headline than 14 pt and never farther from it than from the footer.
            let above = first.y - head.y - head.h;
            assert!(gap > 0. && above >= 14. && above <= gap + 3.1, "{component}({count}) above {above}, footer gap {gap}");
            for card in cards {
                let text = card.text.as_ref().unwrap();
                let frame = card.xfrm.unwrap();
                let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
                let (master, layout) = doc.layout(layout_id).unwrap();
                let opts =
                    kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
                let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, text, &opts);
                let label_top = measured.lines.first().unwrap().top;
                let body_bottom = measured.lines.last().unwrap().bottom;
                assert!(label_top >= 12. && label_top < frame.h * 0.2);
                // At most 40% of a card is empty below its text (owner approved 2026-12-06; the check reports 43%).
                assert!(body_bottom >= frame.h * 0.6 - 0.5 && body_bottom <= frame.h - 12., "{component}({count}): text bottom {body_bottom} of {}", frame.h);
                assert!(text.paragraphs[1].runs[0].props.size.unwrap() > 25.);
                assert!(text.paragraphs[2].runs[0].props.size.unwrap() > 18.);
            }
        }
    }

    #[test]
    fn component_body_fill_keeps_dense_copy_at_the_fitted_size() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let mut items = vec![json!({"title":"Observe","body":"Read the tide."}); 4];
        items[0]["body"] = json!("Pier ".repeat(50));
        let mut page = json!({"component":"flow","title":"Field study","items":items});
        let shapes = compose(&mut doc, layout, &page, 0).unwrap().0;
        for card in shapes.iter().filter(|s| s.name == "Item") {
            let body = &card.text.as_ref().unwrap().paragraphs[2];
            assert_eq!(body.runs[0].props.size, Some(18.));
        }
        page["items"][0]["body"] = json!("Pier ".repeat(200));
        assert!(compose(&mut doc, layout, &page, 0).is_err());
    }

    #[test]
    fn component_spacing_keeps_a_wrapped_cjk_card_readable() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let page = json!({"component":"cards","title":"交付","items":[
            {"title":"预览成果","body":"查看结构与画面，确认内容和版式。"},{"title":"检查"},{"title":"发布"}
        ]});
        let shapes = compose(&mut doc, layout_id, &page, 0).unwrap().0;
        let card = shapes.iter().find(|s| s.name == "Item").unwrap();
        let text = card.text.as_ref().unwrap();
        let frame = card.xfrm.unwrap();
        let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
        let (master, layout) = doc.layout(layout_id).unwrap();
        let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
        let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, text, &opts);
        let (first, count) = measured.para_lines[2];
        assert_eq!(count, 2);
        let last = &measured.lines[first + count - 1];
        let letters = text.paragraphs[2].runs[0].text.chars().skip(last.start).take(last.end - last.start).filter(|c| c.is_alphanumeric()).count();
        assert!(letters >= 3, "{letters} CJK characters on the final line");
    }

    #[test]
    fn card_fallback_fit() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let page = json!({"component":"cards","title":"交付","items":[
            {"label":"开始前","title":"说清交付要求","body":"明确用途、受众、篇幅与风格"},{"title":"检查"},{"title":"发布"}
        ]});
        let gothic = "BIZ UDPGothic";
        let droid = kition_slide_fonts::CJK_FALLBACK_FAMILY;
        for (family, fallback) in [(gothic, droid), (droid, gothic)] {
            std::sync::Arc::make_mut(&mut doc.masters[0]).theme.fonts.minor.ea = family.into();
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap().0;
            let card = shapes.iter().find(|s| s.name == "Item").unwrap();
            let frame = card.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(card, frame.w, frame.h).text_rect;
            let text = card.text.as_ref().unwrap();
            // Reflow the saved paragraph margins and spacing using the exporter's face.
            std::sync::Arc::make_mut(&mut doc.masters[0]).theme.fonts.minor.ea = fallback.into();
            let (master, layout) = doc.layout(layout_id).unwrap();
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, text, &opts);
            let clearance = frame.h - measured.lines.last().unwrap().bottom;
            assert!(clearance >= text.body.inset_b.unwrap(), "{family} to {fallback} leaves {clearance} pt");
        }
    }

    #[test]
    fn component_spacing() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let page = json!({"component":"comparison","title":"Review","body":"Findings","items":[{"title":"Before"},{"title":"After"}]});
        let shapes = compose(&mut doc, layout, &page, 0).unwrap().0;
        let head = shapes[0].xfrm.unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            assert!(matches!(card.fill, Some(Fill::Solid { .. })));
            let frame = card.xfrm.unwrap();
            let footer = shapes.iter().rfind(|s| s.name == "Rule").unwrap().xfrm.unwrap();
            let (above, below) = (frame.y - head.y - head.h, footer.y - frame.y - frame.h);
            assert!(above >= 14. && above <= below + 3.1, "above {above}, below {below}");
        }
        let page = json!({"component":"closing","title":"Next","action":"Visit the pier","items":[{"title":"Field visit","body":"Meet at noon"}]});
        let shapes = compose(&mut doc, layout, &page, 1).unwrap().0;
        let title = shapes.iter().find(|s| s.name == "Page · closing").unwrap().xfrm.unwrap();
        let card = shapes.iter().find(|s| s.name == "Item").unwrap().xfrm.unwrap();
        assert_eq!(title.x, head.x);
        assert!(card.x >= title.x + title.w);
    }
}
