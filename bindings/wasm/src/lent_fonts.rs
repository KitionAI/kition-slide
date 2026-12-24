//! The font families a presentation's text is drawn with (engine contract E9b): what its host is
//! asked to lend once it opened and after each command that changed it. Families, not faces: a
//! family's bold and italic come with it.

use std::collections::{BTreeSet, HashSet};

use kition_kit::fonts::FontUse;
use kition_slide_model::chart::{Chart, LabelFormat};
use kition_slide_model::text::{ListStyle, ParaProps, RunProps, TextBody};
use kition_slide_model::{Shape, ShapeKind, SlideFile};

/// The families found so far, each once in any case, in the order found, and the scripts of the
/// text that may be drawn in a theme's font for its script.
#[derive(Default)]
struct Found {
    seen: HashSet<String>,
    families: Vec<FontUse>,
    scripts: BTreeSet<[u8; 4]>,
}

impl Found {
    /// A family by name. A reference to the theme (`+mn-lt`) names none: the themes' own
    /// families are taken with the masters.
    fn family(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !name.starts_with('+') && self.seen.insert(name.to_lowercase()) {
            self.families.push(FontUse::family(name));
        }
    }

    fn run(&mut self, props: &RunProps) {
        for name in [&props.font_family, &props.font_family_east_asian, &props.font_family_complex_script].into_iter().flatten() {
            self.family(name);
        }
    }

    /// A bullet's family, but for a symbol font: its characters are drawn as the Unicode ones they
    /// stand for (`kition-slide-text`), never with its glyphs.
    fn paragraph(&mut self, props: &ParaProps) {
        if let Some(name) = &props.bullet_font_family {
            let lower = name.to_lowercase();
            if !lower.contains("wingdings") && !lower.contains("symbol") {
                self.family(name);
            }
        }
    }

    fn text(&mut self, text: &str) {
        if !text.is_ascii() {
            self.scripts.extend(text.chars().filter_map(kition_slide_fonts::script::script_of));
        }
    }

    fn body(&mut self, body: &TextBody) {
        self.list(&body.list_style);
        for paragraph in &body.paragraphs {
            self.paragraph(&paragraph.props);
            self.run(&paragraph.end_props);
            for run in &paragraph.runs {
                self.run(&run.props);
                self.text(&run.text);
            }
        }
    }

    fn list(&mut self, list: &ListStyle) {
        for level in list.levels.iter().flatten().chain(list.default_level.as_deref()) {
            self.paragraph(&level.para);
            self.run(&level.run);
        }
    }

    fn chart(&mut self, chart: &Chart) {
        let mut texts = vec![&chart.text, &chart.title_format.text, &chart.legend_format.text];
        for axis in &chart.axes {
            texts.extend([&axis.text, &axis.title_format.text]);
        }
        if let Some(table) = &chart.data_table {
            texts.push(&table.text);
        }
        let mut labels: Vec<&LabelFormat> = std::iter::once(&chart.labels.format)
            .chain(chart.series.iter().filter_map(|series| series.labels.as_ref().map(|labels| &labels.format)))
            .collect();
        while let Some(label) = labels.pop() {
            texts.push(&label.text);
            labels.extend(label.points.iter().map(|point| &point.labels.format));
        }
        for text in texts {
            self.run(&text.props);
        }
    }

    fn shapes(&mut self, shapes: &[Shape]) {
        kition_slide_model::walk(shapes, &mut |shape, _| {
            if let Some(body) = &shape.text {
                self.body(body);
            }
            match &shape.kind {
                ShapeKind::Table(table) => table.rows.iter().flat_map(|row| &row.cells).for_each(|cell| self.body(&cell.text)),
                ShapeKind::Chart(chart) => self.chart(chart),
                _ => {}
            }
        });
    }
}

/// The families `pres` uses, as it stores their names: its text's own, its masters' and its
/// themes', and the family a theme gives a script the text is in.
pub(crate) fn families(pres: &SlideFile) -> Vec<FontUse> {
    let mut found = Found::default();
    for master in &pres.masters {
        for fonts in [&master.theme.fonts.major, &master.theme.fonts.minor] {
            [&fonts.latin, &fonts.east_asian, &fonts.complex_script].into_iter().for_each(|name| found.family(name));
        }
        [&master.title_style, &master.body_style, &master.other_style].into_iter().for_each(|list| found.list(list));
        found.shapes(&master.shapes);
        master.layouts.iter().for_each(|layout| found.shapes(&layout.shapes));
    }
    found.list(&pres.default_text_style);
    pres.slides.iter().for_each(|slide| found.shapes(&slide.shapes));
    let scripts = std::mem::take(&mut found.scripts);
    for script in scripts.iter().filter_map(|tag| std::str::from_utf8(tag).ok()) {
        for master in &pres.masters {
            for name in [&master.theme.fonts.major, &master.theme.fonts.minor].into_iter().filter_map(|fonts| fonts.script(script)) {
                found.family(name);
            }
        }
    }
    found.families
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use kition_kit::KitDocument;
    use serde_json::json;

    use crate::SlideDocument;

    fn families(doc: &SlideDocument) -> Vec<String> {
        doc.font_families().into_iter().map(|used| used.font_family).collect()
    }

    /// Every place a family is named is asked for, once, and a bullet's symbol font is not.
    #[test]
    fn a_deck_asks_for_the_families_its_theme_text_and_tables_name() {
        let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
        doc.execute("theme.fonts", json!({ "major": "Kition Major", "minor": "Kition Minor" })).unwrap();
        let of_theme = families(&doc);
        assert!(["Kition Major", "Kition Minor"].iter().all(|name| of_theme.iter().any(|f| f == name)), "{of_theme:?}");
        assert!(!of_theme.iter().any(|f| f.starts_with('+') || f == "Wingdings"), "{of_theme:?}");

        let frame = json!({ "x": 100, "y": 100, "width": 300, "height": 80 });
        let run = |family: &str, east_asian: &str| json!({ "text": "标题", "fontFamily": family, "fontFamilyEastAsian": east_asian });
        let text = json!({ "paragraphs": [{ "runs": [run("Kition Latin", "测试黑体"), run("kition latin", "测试黑体")] }] });
        doc.execute("drawing.insert", json!({ "kind": "textBox", "frame": frame, "text": text })).unwrap();
        let of_text = families(&doc);
        for name in ["Kition Latin", "测试黑体"] {
            assert_eq!(of_text.iter().filter(|f| f.eq_ignore_ascii_case(name)).count(), 1, "{name}: {of_text:?}");
        }
    }
}
