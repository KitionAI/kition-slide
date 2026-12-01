//! Measured page compositions. Only ordinary DrawingML objects leave this module.
use kition_slide_color::SchemeSlot::{self, Accent1, Accent2, Accent3, Bg1, Bg2, Tx1};
use kition_slide_geom::Xfrm;
use kition_slide_model::resolve::Ctx;
use kition_slide_model::text::{Align, Anchor, AutoFit, BodyProps, ParaProps, Paragraph, Run, RunKind, RunProps, Spacing, TextBody};
use kition_slide_model::{ColorRef, Fill, Geom, LayoutId, LayoutType, Line, Shape, ShapeId, ShapeKind, SlideFile, Table};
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

impl Canvas<'_> {
    fn panel_geometry(&self, width: f64, height: f64) -> Geom {
        Geom::Preset { name: "roundRect".into(), adj: vec![100000. * self.radius * self.unit / height.min(width)] }
    }

    fn paragraph(&self, text: &str, size: f64, slot: SchemeSlot, bold: bool, gap: f64) -> Paragraph {
        let fonts = &self.ctx.master.theme.fonts;
        let props = RunProps {
            size: Some(size * self.unit),
            bold: Some(bold),
            font: Some(if size >= 32. { fonts.major.latin.clone() } else { fonts.minor.latin.clone() }),
            fill: Some(Fill::solid(ColorRef::scheme(slot))),
            ..Default::default()
        };
        Paragraph {
            props: ParaProps { align: Some(Align::Left), space_after: Some(Spacing::Pts(gap * self.unit)), ..Default::default() },
            runs: vec![Run::with(text, props)],
            ..Default::default()
        }
    }

    // Work in proportional page units. Run the renderer's own wrap and line measurement at
    // the final width, including the rounded preset's inset text rectangle.
    fn block(&self, name: &str, width: f64, paras: Vec<Paragraph>, panel: bool) -> Shape {
        let pad = if panel { self.padding * self.unit } else { 0. };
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
            fill: Some(if panel { Fill::solid(ColorRef::scheme(Bg2)) } else { Fill::None }),
            line: Some(if panel { Line::solid(ColorRef::scheme(Accent2), self.unit) } else { Line::none() }),
            ..Default::default()
        };
        let w = width * self.unit;
        let mut h = 50. * self.unit;
        for pass in 0..4 {
            if panel {
                sh.geom = self.panel_geometry(w, h);
            }
            let rect = kition_slide_render::shape_geometry(&sh, w, h).text_rect;
            let opts =
                kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
            let Some(text) = &sh.text else { break };
            let layout = kition_slide_text::layout(&self.ctx, &sh, text, &opts);
            // On the first measurement, pull a few glyphs onto a very short CJK
            // final line. The editable paragraph margin survives a PPTX round trip.
            if pass == 0
                && panel
                && let Some(body) = sh.text.as_mut()
            {
                for (para, &(first, count)) in body.paragraphs.iter_mut().zip(&layout.para_lines) {
                    if count < 2 {
                        continue;
                    }
                    let last = &layout.lines[first + count - 1];
                    let Some(run) = para.runs.first() else { continue };
                    let tail: Vec<_> = run.text.chars().skip(last.start).take(last.end - last.start).collect();
                    let letters = tail.iter().filter(|&&c| c.is_alphanumeric()).count();
                    if (1..=2).contains(&letters)
                        && tail.iter().any(|&c| matches!(c, '\u{3400}'..='\u{9fff}' | '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}'))
                    {
                        let previous = &layout.lines[first + count - 2];
                        let difference = (previous.extent.1 - previous.extent.0) - (last.extent.1 - last.extent.0);
                        // Allow one em per missing letter of a four-letter tail. A larger saved
                        // margin can force an extra line when export uses a wider fallback face.
                        let em = run.props.size.unwrap_or_default();
                        let max_margin = (4 - letters) as f64 * em;
                        para.props.margin_right = Some((difference / count as f64).clamp(0., max_margin));
                    }
                }
            }
            h = (layout.content_height + 2. * pad + (h - (rect.y1 - rect.y0)) + 2. * self.unit).ceil();
        }
        sh.xfrm = Some(Xfrm::new(0., 0., w, h));
        sh
    }

    fn place(&mut self, mut shape: Shape, x: f64, y: f64) -> usize {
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
                fill: Some(Fill::solid(ColorRef::scheme(slot))),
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
        let mut line = Line::solid(ColorRef::scheme(Accent1), 1.8 * self.unit);
        line.tail = Some(kition_slide_model::style::LineEnd { kind: "triangle".into(), w: "med".into(), len: "med".into() });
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
    fn item(&self, item: &Item, n: usize, width: f64, large: bool) -> Shape {
        let number = format!("{:02}", n + 1);
        let label = if item.label.trim().is_empty() { &number } else { &item.label };
        let (label_size, title_size, body_size) = if large { (16., 28., 20.) } else { (15., 25., 18.) };
        let mut paras = vec![
            self.paragraph(label, label_size, Accent1, true, 6.),
            self.paragraph(&item.title, title_size, Tx1, true, if item.body.is_empty() { 0. } else { 6. }),
        ];
        if !item.body.is_empty() {
            paras.push(self.paragraph(&item.body, body_size, Accent3, false, 0.));
        }
        self.block("Item", width, paras, true)
    }
    fn header(&self, p: &Page, width: f64, size: f64) -> Shape {
        let mut paras = vec![];
        if !p.eyebrow.is_empty() {
            paras.push(self.paragraph(&p.eyebrow, 15., Accent1, true, 10.));
        }
        paras.push(self.paragraph(&p.title, size, Tx1, true, if p.body.is_empty() { 0. } else { 8. }));
        if !p.body.is_empty() {
            paras.push(self.paragraph(&p.body, 20., Accent3, false, 0.));
        }
        self.block("Headline", width, paras, false)
    }
    fn hero(&mut self, p: &Page, width: f64) -> Result<()> {
        let w = width * 0.42;
        let title = self.header(p, width - w - 42., 52.);
        let left = self.center_y(38., self.height_of(&title))?;
        self.place(title, self.margin, left);
        let first = self.item(&p.items[0], 0, w, false);
        let second = self.item(&p.items[1], 1, w, false);
        let first_h = self.height_of(&first);
        let y = self.center_y(38., first_h + 32. + self.height_of(&second))?;
        let x = self.margin + width - w;
        let a = self.place(first, x, y);
        let b = self.place(second, x, y + first_h + 32.);
        self.connect(a, b, true);
        Ok(())
    }
    fn columns(&mut self, p: &Page, width: f64, top: f64) -> Result<()> {
        let compare = matches!(p.component, Component::Comparison);
        let flow = matches!(p.component, Component::Flow);
        let cols = if !flow && p.items.len() == 4 { 2 } else { p.items.len() };
        let gap = if flow || compare { 42. } else { 18. };
        let w = (width - gap * (cols - 1) as f64) / cols as f64;
        let measure = |large| {
            let cards: Vec<_> = p.items.iter().enumerate().map(|(i, item)| self.item(item, i, w, large)).collect();
            let heights: Vec<_> = cards.chunks(cols).map(|row| row.iter().map(|s| self.height_of(s)).fold(0., f64::max)).collect();
            let total = heights.iter().sum::<f64>() + 16. * (heights.len() - 1) as f64;
            (cards, heights, total)
        };
        let available = self.remaining(top, 0.)?;
        let (mut cards, mut heights, mut total) = measure(true);
        if total > available {
            (cards, heights, total) = measure(false);
        }
        let extra_per_row = self.remaining(top, total)? / heights.len() as f64;
        let mut y = top;
        if compare {
            self.rule(self.width / 2., y, 1.5, available, Accent2);
        }
        let mut previous = None;
        for (i, mut card) in cards.into_iter().enumerate() {
            let col = i % cols;
            let h = heights[i / cols] + extra_per_row;
            // Keep the label at its measured top inset. Use editable paragraph spacing
            // to bring the last paragraph down to the matching bottom inset.
            let extra = (h - self.height_of(&card)) * self.unit;
            if let Some(last) = card.text.as_mut().and_then(|text| text.paragraphs.last_mut()) {
                last.props.space_before = Some(Spacing::Pts(extra));
            }
            if let Some(f) = card.xfrm.as_mut() {
                f.h = h * self.unit;
                card.geom = self.panel_geometry(f.w, f.h);
            }
            let id = self.place(card, self.margin + col as f64 * (w + gap), y);
            if flow && let Some(last) = previous {
                self.connect(last, id, false);
            }
            previous = Some(id);
            if col + 1 == cols {
                y += h + 16.;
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
                let (ink, surface) = if r == 0 { (Bg1, Accent1) } else { (Tx1, Bg2) };
                let cell_text = self.block("Cell", width / cols as f64 - 24., vec![self.paragraph(value, 18., ink, r == 0, 0.)], false);
                let row = &mut table.rows[r];
                row.height = row.height.max((self.height_of(&cell_text) + 20.) * self.unit);
                let cell = &mut row.cells[c];
                cell.text = cell_text.text.unwrap_or_default();
                cell.margins = Some([12. * self.unit, 12. * self.unit, 10. * self.unit, 10. * self.unit]);
                cell.fill = Some(Fill::solid(ColorRef::scheme(surface)));
                cell.borders = std::array::from_fn(|_| Some(Line::solid(ColorRef::scheme(Accent2), 0.7 * self.unit)));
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
                let head = self.header(p, width, self.headline);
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
                if !p.body.is_empty() {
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
                let closing = matches!(p.component, Component::Closing);
                let x = self.margin + if closing { 0. } else { 22. };
                let mut text_width = if closing { width } else { width - 44. };
                if let Some(item) = p.items.first() {
                    let card_width = width * 0.42;
                    let card = self.item(item, 0, card_width, false);
                    let y = self.center_y(34., self.height_of(&card))?;
                    self.place(card, self.margin + width - card_width, y);
                    text_width -= card_width + 42.;
                }
                let block = self.block("Statement", text_width, paras, false);
                let h = self.height_of(&block);
                let y = self.center_y(34., h)?;
                if matches!(p.component, Component::Quote) {
                    self.rule(self.margin, y, 4., h, Accent1);
                } else {
                    self.rule(x, y - 14., 56., 3., Accent1);
                }
                self.place(block, x, y);
            }
        }
        // A native field follows slide moves and insertions when the deck is presented.
        self.rule(self.margin, self.height - 49., width, 1., Accent2);
        let mut page = self.paragraph(&number.to_string(), 15., Accent1, true, 0.);
        page.props.align = Some(Align::Right);
        page.runs[0].kind = RunKind::Field { field: "slidenum".into() };
        let footer = self.block("Page number", 72., vec![page], false);
        self.place(footer, self.width - self.margin - 72., self.height - 38.);
        if !p.brand.is_empty() {
            let brand = self.block("Brand", width - 90., vec![self.paragraph(&p.brand, 15., Accent3, false, 0.)], false);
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
    fn component_body_fill() {
        let mut doc = defaults::new_slide_file(None);
        let layout_id = defaults::layout_of_kind(&doc, LayoutType::Blank).unwrap();
        for (component, count) in [("flow", 4), ("flow", 3), ("cards", 3), ("cards", 4), ("comparison", 2)] {
            let items = vec![json!({"title":"Observe","body":"Read the tide."}); count];
            let page = json!({"component":component,"title":"Field study","items":items});
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
            let cards: Vec<_> = shapes.iter().filter(|s| s.name == "Item").collect();
            assert_eq!(cards.len(), count);
            let first = cards[0].xfrm.unwrap();
            let last = cards[count - 1].xfrm.unwrap();
            let footer = shapes.iter().rfind(|s| s.name == "Rule").unwrap().xfrm.unwrap();
            let gap = footer.y - (last.y + last.h);
            assert!(gap > 0. && gap <= 0.10 * (footer.y - first.y), "{component}({count}) footer gap {gap}");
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
                assert!(body_bottom > frame.h * 0.75 && body_bottom <= frame.h - 12.);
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
        let shapes = compose(&mut doc, layout, &page, 0).unwrap();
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
        let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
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
            let shapes = compose(&mut doc, layout_id, &page, 0).unwrap();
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
        let shapes = compose(&mut doc, layout, &page, 0).unwrap();
        let head = shapes[0].xfrm.unwrap();
        for card in shapes.iter().filter(|s| s.name == "Item") {
            assert!(matches!(card.fill, Some(Fill::Solid { .. })));
            assert!((card.xfrm.unwrap().y - head.y - head.h - 14.).abs() < 0.01);
        }
        let page = json!({"component":"closing","title":"Next","action":"Visit the pier","items":[{"title":"Field visit","body":"Meet at noon"}]});
        let shapes = compose(&mut doc, layout, &page, 1).unwrap();
        let title = shapes.iter().find(|s| s.name == "Page · closing").unwrap().xfrm.unwrap();
        let card = shapes.iter().find(|s| s.name == "Item").unwrap().xfrm.unwrap();
        assert_eq!(title.x, head.x);
        assert!(card.x >= title.x + title.w);
    }
}
