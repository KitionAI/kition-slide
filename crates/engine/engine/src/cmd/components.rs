//! Measured page compositions. Only ordinary DrawingML objects leave this module.
use kition_slide_color::SchemeSlot::{self, Accent1, Accent2, Accent3, Background1, Background2, Text1};
use kition_slide_geom::Xfrm;
use kition_slide_model::resolve::Ctx;
use kition_slide_model::text::{Align, Autofit, ParaProps, Paragraph, Run, RunKind, RunProps, Spacing, TextBody, VerticalAlign};
use kition_slide_model::{Color, Fill, Geom, LayoutId, LayoutType, Line, Shape, ShapeId, ShapeKind, SlideFile, Table};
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
    text: String,
    #[serde(default)]
    label: String,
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
}

fn invalid(message: impl Into<String>) -> EngineError {
    bad("page", message.into())
}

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
            return Some((difference / lines.len() as f64).clamp(0., (4 - letters) as f64 * run.props.font_size.unwrap_or_default()));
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
    fn panel_geometry(&self, width: f64, height: f64) -> Geom {
        kition_slide_model::preset_with("roundRect", &[100000. * self.radius * self.unit / height.min(width)])
    }

    fn paragraph(&self, text: &str, size: f64, slot: SchemeSlot, bold: bool, gap: f64) -> Paragraph {
        let fonts = &self.ctx.master.theme.fonts;
        let props = RunProps {
            font_size: Some(size * self.unit),
            bold: Some(bold),
            font_family: Some(if size >= 32. { fonts.major.latin.clone() } else { fonts.minor.latin.clone() }),
            fill: Some(Fill::solid(Color::theme(slot))),
            ..Default::default()
        };
        Paragraph {
            props: ParaProps {
                align: Some(Align::Left),
                hanging_punct: Some(false),
                space_after: Some(Spacing::Points { value: gap * self.unit }),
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
            insets: [Some(pad); 4],
            vertical_align: Some(VerticalAlign::Top),
            wrap: Some(true),
            autofit: Some(Autofit::None),
            paragraphs: paras,
            ..Default::default()
        };
        let mut sh = Shape {
            name: name.into(),
            text: Some(body),
            text_box: !panel,
            fill: Some(if panel { Fill::solid(Color::theme(Background2)) } else { Fill::None }),
            line: Some(if panel { Line::solid(Color::theme(Accent2), self.unit) } else { Line::none() }),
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
                            && let Some(size) = &mut para.runs[0].props.font_size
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
        let rect = kition_slide_render::shape_geometry(shape, frame.width, frame.height).text_rect;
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
                fill: Some(Fill::solid(Color::theme(slot))),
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
        let (x, y, w, h, start, end) = if vertical {
            (f.x + f.width / 2., f.y + f.height, 0., g.y - f.y - f.height, 2, 0)
        } else {
            (f.x + f.width, f.y + f.height / 2., g.x - f.x - f.width, 0., 3, 1)
        };
        let mut line = Line::solid(Color::theme(Accent1), 1.8 * self.unit);
        line.tail = Some(kition_slide_model::style::LineEnd { kind: kition_slide_model::style::LineEndKind::Triangle, ..Default::default() });
        self.place(
            Shape {
                name: "Sequence".into(),
                kind: ShapeKind::Connector {
                    start: Some(kition_slide_model::Connection::new(self.shapes[a].id, start)),
                    end: Some(kition_slide_model::Connection::new(self.shapes[b].id, end)),
                },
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
        sh.xfrm.unwrap_or_default().height / self.unit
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
    fn item(&self, item: &Item, n: usize, width: f64, style: CardStyle) -> Shape {
        let number = format!("{:02}", n + 1);
        let label = if item.label.trim().is_empty() { &number } else { &item.label };
        let mut paras = vec![
            self.paragraph(label, style.label, Accent1, true, style.gap),
            self.paragraph(&item.title, style.title, Text1, true, if item.text.is_empty() { 0. } else { style.gap }),
        ];
        if !item.text.is_empty() {
            paras.push(self.paragraph(&item.text, style.body, Accent3, false, 0.));
        }
        // Larger candidates must fit as a row at the proposed type size.
        // Only the compact fallback can adjust individual paragraphs.
        self.measured_block("Item", width, paras, self.padding + style.extra_padding, style.title == COMPACT.title)
    }
    fn header(&self, p: &Page, width: f64, size: f64, subtitle: &str) -> Shape {
        let mut paras = vec![];
        if !p.eyebrow.is_empty() {
            paras.push(self.paragraph(&p.eyebrow, 15., Accent1, true, 10.));
        }
        paras.push(self.paragraph(&p.title, size, Text1, true, if subtitle.trim().is_empty() { 0. } else { 8. }));
        if !subtitle.trim().is_empty() {
            paras.push(self.paragraph(subtitle, 20., Accent3, false, 0.));
        }
        self.block("Headline", width, paras, 0.)
    }
    fn hero(&mut self, p: &Page, width: f64) -> Result<()> {
        let w = width * 0.42;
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
    fn card_wrap(&self, card: &Shape) -> CardWrap {
        let frame = card.xfrm.unwrap_or_default();
        let rect = kition_slide_render::shape_geometry(card, frame.width, frame.height).text_rect;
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
                let h = heights[index / cols].min(1.35 * self.height_of(card));
                if let Some(frame) = card.xfrm.as_mut() {
                    frame.height = h * self.unit;
                    card.geom = self.panel_geometry(frame.width, frame.height);
                }
            }
            (cards, heights, total)
        };
        let available = self.remaining(top, 0.)?;
        let base_wraps: Vec<_> = measure(COMPACT).0.iter().map(|card| self.card_wrap(card)).collect();
        // Try the larger type with comfortable insets first, then give back the
        // extra padding before stepping down the type. Each trial rewraps at its final width.
        let (cards, heights, total) = [DISPLAY, LARGE, COMPACT]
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
                .then_some((cards, heights, height))
            })
            .ok_or_else(|| invalid("page text exceeds the available height; shorten copy or split the page"))?;
        let mut y = self.center_y(top, total)?;
        if compare {
            self.rule(self.width / 2., y, 1.5, total, Accent2);
        }
        let mut previous = None;
        for (i, card) in cards.into_iter().enumerate() {
            let col = i % cols;
            let row_height = heights[i / cols];
            let h = self.height_of(&card);
            let id = self.place(card, self.margin + col as f64 * (w + gap), y + (row_height - h) * 0.5);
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
        let mut table = Table::new(p.rows.len(), cols, width * self.unit, 1.);
        for (r, values) in p.rows.iter().enumerate() {
            for (c, value) in values.iter().enumerate() {
                let (ink, surface) = if r == 0 { (Background1, Accent1) } else { (Text1, Background2) };
                let value = super::table::lines("page", value)?;
                let mut cell_text = self.block("Cell", width / cols as f64 - 24., vec![self.paragraph(&value, 18., ink, r == 0, 0.)], 0.);
                self.preserve_line_endings(&mut cell_text);
                let row = &mut table.rows[r];
                row.height = row.height.max((self.height_of(&cell_text) + 20.) * self.unit);
                let cell = &mut row.cells[c];
                cell.text = cell_text.text.unwrap_or_default();
                cell.margins = Some([12. * self.unit, 12. * self.unit, 10. * self.unit, 10. * self.unit]);
                cell.fill = Some(Fill::solid(Color::theme(surface)));
                cell.borders = std::array::from_fn(|_| Some(Line::solid(Color::theme(Accent2), 0.7 * self.unit)));
            }
        }
        let h = table.height();
        self.remaining(top, h / self.unit)?;
        self.place(
            Shape { name: "Table".into(), kind: ShapeKind::Table(table), xfrm: Some(Xfrm::new(0., 0., width * self.unit, h)), ..Default::default() },
            self.margin,
            top,
        );
        Ok(())
    }

    fn build(&mut self, p: &Page, number: usize) -> Result<()> {
        let width = self.width - 2. * self.margin;
        let count = match p.component {
            Component::Hero | Component::Comparison => 2..=2,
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
                paras.push(self.paragraph(&p.title, if matches!(p.component, Component::Kpi) { 36. } else { 48. }, Text1, true, 10.));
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
        page.runs[0].kind = RunKind::Field { field: "slideNumber".into(), format: None };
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

pub(super) fn compose(doc: &mut SlideFile, layout: LayoutId, value: &Value, index: usize) -> Result<Vec<Shape>> {
    let page: Page = serde_json::from_value(value.clone()).map_err(|e| invalid(e.to_string()))?;
    let (master, layout) = doc.layout(layout).ok_or_else(|| invalid("missing layout"))?;
    if layout.kind != LayoutType::Blank {
        return Err(invalid("use layout blank with a page"));
    }
    let unit = (doc.slide_size.width / 960.).min(doc.slide_size.height / 540.);
    let linen = master.theme.name == "Linen";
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
    };
    canvas.build(&page, index + doc.first_slide_number as usize)?;
    // Mark the headline in the selection pane. Its shape name persists in PPTX.
    let kind = value["component"].as_str().unwrap_or_default();
    if let Some(head) = canvas.shapes.iter_mut().find(|s| matches!(s.name.as_str(), "Headline" | "Statement")) {
        head.name = format!("Page · {kind}");
    }
    let mut shapes = canvas.shapes;
    super::edit::reid(doc, &mut shapes);
    Ok(shapes)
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
        let shapes = compose(&mut doc, layout, &pages[0], 4).unwrap();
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
            let shapes = compose(&mut doc, layout, &page, 3).unwrap();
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
        let shapes = compose(&mut doc, layout_id, &pages[0], 0).unwrap();
        let (master, layout) = doc.layout(layout_id).unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            let frame = card.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(card, frame.width, frame.height).text_rect;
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
            {"title":"描述目标","text":"给出主题、受众\n与交付格式"},
            {"title":"创建与修改","text":"组织内容\n编辑文字和图形"},
            {"title":"预览与检查","text":"查看版面\n发现溢出和缺失"},
            {"title":"确认与交付","text":"继续迭代\n保存或导出文件"}
        ]});
        let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
        let (master, layout) = doc.layout(layout_id).unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            let frame = card.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(card, frame.width, frame.height).text_rect;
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
            {"title":"Brief"},{"title":"Methods","text":"Observe the inlet\nMeasure the tide\nRecord the depth\nCompare the readings"}
        ]});
        let shapes = compose(&mut doc, layout, &page, 0).unwrap();
        let cards: Vec<_> = shapes.iter().filter(|s| s.name == "Item").collect();
        let first = cards[0].xfrm.unwrap();
        let second = cards[1].xfrm.unwrap();
        let heading = shapes[0].xfrm.unwrap();
        let footer = shapes.iter().rfind(|s| s.name == "Rule").unwrap().xfrm.unwrap();
        assert!(first.height < second.height);
        assert!(((second.y - heading.y - heading.height) - (footer.y - second.y - second.height)).abs() < 4.);
        for card in cards {
            let frame = card.xfrm.unwrap();
            let body = card.text.as_ref().unwrap();
            assert!(body.paragraphs.iter().all(|p| p.props.space_before.is_none()));
            let rect = kition_slide_render::shape_geometry(card, frame.width, frame.height).text_rect;
            let (master, layout) = doc.layout(layout).unwrap();
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, body, &opts);
            let natural = measured.content_height + body.insets[1].unwrap() + body.insets[3].unwrap() + frame.height - (rect.y1 - rect.y0) + 3.;
            assert!(frame.height <= 1.35 * natural);
        }
    }

    #[test]
    fn card_balance_grid_subtitle_shares_the_eyebrow_band_when_it_fits() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let mut page = json!({"component":"cards","title":"Tide study","eyebrow":"FIELD NOTES","items":vec![json!({"title":"Pier"});4]});
        let bare = compose(&mut doc, layout, &page, 0).unwrap();
        page["body"] = json!("Across four stations");
        let captioned = compose(&mut doc, layout, &page, 0).unwrap();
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
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
            let head = shapes.iter().find(|s| s.name.starts_with("Page · ")).unwrap();
            let body = head.text.as_ref().unwrap();
            let frame = head.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(head, frame.width, frame.height).text_rect;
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
            let items = vec![json!({"title":"Observe","text":"Read the tide."}); count];
            let page = json!({"component":component,"title":"Field study","items":items});
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
            let cards: Vec<_> = shapes.iter().filter(|s| s.name == "Item").collect();
            assert_eq!(cards.len(), count);
            let first = cards[0].xfrm.unwrap();
            let last = cards[count - 1].xfrm.unwrap();
            let footer = shapes.iter().rfind(|s| s.name == "Rule").unwrap().xfrm.unwrap();
            let head = shapes[0].xfrm.unwrap();
            let gap = footer.y - (last.y + last.height);
            assert!(gap > 0. && (gap - (first.y - head.y - head.height)).abs() <= 3.1, "{component}({count}) footer gap {gap}");
            for card in cards {
                let text = card.text.as_ref().unwrap();
                let frame = card.xfrm.unwrap();
                let rect = kition_slide_render::shape_geometry(card, frame.width, frame.height).text_rect;
                let (master, layout) = doc.layout(layout_id).unwrap();
                let opts =
                    kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
                let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, text, &opts);
                let label_top = measured.lines.first().unwrap().top;
                let body_bottom = measured.lines.last().unwrap().bottom;
                assert!(label_top >= 12. && label_top < frame.height * 0.2);
                assert!(body_bottom > frame.height * 0.75 && body_bottom <= frame.height - 12.);
                assert!(text.paragraphs[1].runs[0].props.font_size.unwrap() > 25.);
                assert!(text.paragraphs[2].runs[0].props.font_size.unwrap() > 18.);
            }
        }
    }

    #[test]
    fn component_body_fill_keeps_dense_copy_at_the_fitted_size() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let mut items = vec![json!({"title":"Observe","text":"Read the tide."}); 4];
        items[0]["text"] = json!("Pier ".repeat(50));
        let mut page = json!({"component":"flow","title":"Field study","items":items});
        let shapes = compose(&mut doc, layout, &page, 0).unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            let body = &card.text.as_ref().unwrap().paragraphs[2];
            assert_eq!(body.runs[0].props.font_size, Some(18.));
        }
        page["items"][0]["text"] = json!("Pier ".repeat(200));
        assert!(compose(&mut doc, layout, &page, 0).is_err());
    }

    #[test]
    fn component_spacing_keeps_a_wrapped_cjk_card_readable() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let page = json!({"component":"cards","title":"交付","items":[
            {"title":"预览成果","text":"查看结构与画面，确认内容和版式。"},{"title":"检查"},{"title":"发布"}
        ]});
        let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
        let card = shapes.iter().find(|s| s.name == "Item").unwrap();
        let text = card.text.as_ref().unwrap();
        let frame = card.xfrm.unwrap();
        let rect = kition_slide_render::shape_geometry(card, frame.width, frame.height).text_rect;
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
            {"label":"开始前","title":"说清交付要求","text":"明确用途、受众、篇幅与风格"},{"title":"检查"},{"title":"发布"}
        ]});
        let gothic = "BIZ UDPGothic";
        let droid = kition_slide_fonts::CJK_FALLBACK_FAMILY;
        for (family, fallback) in [(gothic, droid), (droid, gothic)] {
            std::sync::Arc::make_mut(&mut doc.masters[0]).theme.fonts.minor.east_asian = family.into();
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
            let card = shapes.iter().find(|s| s.name == "Item").unwrap();
            let frame = card.xfrm.unwrap();
            let rect = kition_slide_render::shape_geometry(card, frame.width, frame.height).text_rect;
            let text = card.text.as_ref().unwrap();
            // Reflow the saved paragraph margins and spacing using the exporter's face.
            std::sync::Arc::make_mut(&mut doc.masters[0]).theme.fonts.minor.east_asian = fallback.into();
            let (master, layout) = doc.layout(layout_id).unwrap();
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let measured = kition_slide_text::layout(&Ctx::for_layout(&doc, master, layout), card, text, &opts);
            let clearance = frame.height - measured.lines.last().unwrap().bottom;
            assert!(clearance >= text.insets[3].unwrap(), "{family} to {fallback} leaves {clearance} pt");
        }
    }

    #[test]
    fn component_spacing() {
        let mut doc = defaults::new_slide_file(None);
        let layout = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        let page = json!({"component":"comparison","title":"Review","body":"Findings","items":[{"title":"Before"},{"title":"After"}]});
        let shapes = compose(&mut doc, layout, &page, 0).unwrap();
        let head = shapes[0].xfrm.unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            assert!(matches!(card.fill, Some(Fill::Solid(_))));
            let frame = card.xfrm.unwrap();
            let footer = shapes.iter().rfind(|s| s.name == "Rule").unwrap().xfrm.unwrap();
            assert!(((frame.y - head.y - head.height) - (footer.y - frame.y - frame.height)).abs() <= 3.1);
        }
        let page = json!({"component":"closing","title":"Next","action":"Visit the pier","items":[{"title":"Field visit","text":"Meet at noon"}]});
        let shapes = compose(&mut doc, layout, &page, 1).unwrap();
        let title = shapes.iter().find(|s| s.name == "Page · closing").unwrap().xfrm.unwrap();
        let card = shapes.iter().find(|s| s.name == "Item").unwrap().xfrm.unwrap();
        assert_eq!(title.x, head.x);
        assert!(card.x >= title.x + title.width);
    }
}
