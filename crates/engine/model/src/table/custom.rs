//! The table styles a file defines itself (`ppt/tableStyles.xml`): the deck keeps the part as it
//! came ([`crate::KeptPart`]), and a table that names one of its styles is drawn as it says.

use std::sync::{Arc, Mutex};

use kition_office_core::xml::{Element, Xml as _};
use kition_slide_geom::emu_to_pt;

use super::Table;
use crate::SlideFile;
use crate::drawingml::{color_el, color_in, local};
use crate::style::{Color, Fill};

/// The parts of a table a style speaks of, a later one over an earlier (the order of the schema).
const PARTS: [&str; 14] = [
    "tblBg", "wholeTbl", "band1H", "band2H", "band1V", "band2V", "lastCol", "firstCol", "lastRow", "seCell", "swCell", "firstRow", "neCell", "nwCell",
];
/// A part's own lines: at its edges, then between its rows and between its columns.
const LINES: [&str; 6] = ["left", "right", "top", "bottom", "insideH", "insideV"];

/// A line's width: points, or the theme's line of this number (from 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeWidth {
    Points(f64),
    Theme(usize),
}

/// A line of a style.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub color: Color,
    pub width: EdgeWidth,
}

#[derive(Clone, Debug, Default)]
struct Part {
    fill: Option<Fill>,
    text: Option<Color>,
    bold: Option<bool>,
    italic: Option<bool>,
    /// What the part says of each of [`LINES`]: nothing, no line, or a line.
    lines: [Option<Option<Edge>>; 6],
}

/// One style, by [`PARTS`].
#[derive(Clone, Debug, Default)]
pub struct CustomStyle {
    parts: [Option<Part>; 14],
}

/// How a style draws one cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyledCell {
    pub fill: Option<Fill>,
    pub text: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    /// Left, right, top, bottom.
    pub borders: [Option<Edge>; 4],
}

/// The style `id` (a GUID) as the deck's own file defines it; `None` when it does not.
pub fn custom_style(pres: &SlideFile, id: &str) -> Option<Arc<CustomStyle>> {
    if !id.starts_with('{') {
        return None;
    }
    let part = pres.kept_parts.iter().find(|part| part.from == "presentation" && part.rel_type.ends_with("/tableStyles"))?;
    let styles = styles_of(&pres.media(part.media)?.data);
    styles.iter().find(|(guid, _)| guid.eq_ignore_ascii_case(id)).map(|(_, style)| style.clone())
}

type Styles = Arc<Vec<(String, Arc<CustomStyle>)>>;

/// The styles of a part, read once: the last few parts read are kept.
fn styles_of(bytes: &Arc<Vec<u8>>) -> Styles {
    static READ: Mutex<Vec<(Arc<Vec<u8>>, Styles)>> = Mutex::new(Vec::new());
    let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, styles)) = read.iter().find(|(part, _)| Arc::ptr_eq(part, bytes)) {
        return styles.clone();
    }
    let styles = Arc::new(parse(bytes));
    if read.len() >= 4 {
        read.remove(0);
    }
    read.push((bytes.clone(), styles.clone()));
    styles
}

fn parse(bytes: &[u8]) -> Vec<(String, Arc<CustomStyle>)> {
    let Ok(text) = std::str::from_utf8(bytes) else { return Vec::new() };
    let Ok(doc) = kition_office_core::xml::parse(text.trim_start_matches('\u{feff}')) else { return Vec::new() };
    let mut out = Vec::new();
    for style in doc.root.elements().filter(|e| e.local() == "tblStyle") {
        let Some(id) = style.qattr("styleId") else { continue };
        let mut parts = <[Option<Part>; 14]>::default();
        for (slot, name) in parts.iter_mut().zip(PARTS) {
            *slot = style.elements().find(|e| e.local() == name).map(part);
        }
        out.push((id.to_string(), Arc::new(CustomStyle { parts })));
    }
    out
}

fn child<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    e.elements().find(|c| c.local() == name)
}

fn part(e: &Element) -> Part {
    let mut out = Part::default();
    if let Some(text) = child(e, "tcTxStyle") {
        // A colour of its own, else the one its font reference carries.
        out.text = text.elements().find_map(color_el).or_else(|| child(text, "fontRef").and_then(color_in));
        out.bold = on_off(text, "b");
        out.italic = on_off(text, "i");
    }
    // `tblBg` holds its fill itself.
    let style = child(e, "tcStyle").unwrap_or(e);
    out.fill = fill(style);
    if let Some(borders) = child(style, "tcBdr") {
        for (slot, name) in out.lines.iter_mut().zip(LINES) {
            *slot = child(borders, name).and_then(line);
        }
    }
    out
}

/// `on` and `off`; `def` leaves the text as the table has it.
fn on_off(e: &Element, name: &str) -> Option<bool> {
    match e.qattr(name)? {
        "on" | "1" | "true" => Some(true),
        "off" | "0" | "false" => Some(false),
        _ => None,
    }
}

/// The number of a `fillRef` or `lnRef` (0: none).
fn index(e: &Element) -> usize {
    e.qattr("idx").and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// `a:fill` or `a:fillRef`: a solid colour, a gradient's first stop, a pattern's foreground. A
/// picture says nothing here.
fn fill(e: &Element) -> Option<Fill> {
    if let Some(reference) = child(e, "fillRef") {
        return if index(reference) == 0 { Some(Fill::None) } else { color_in(reference).map(Fill::Solid) };
    }
    paint(child(e, "fill")?)
}

/// The fill among the children of `e`.
fn paint(e: &Element) -> Option<Fill> {
    e.elements().find_map(|f| match local(f) {
        "noFill" => Some(Fill::None),
        "solidFill" => color_in(f).map(Fill::Solid),
        "gradFill" => child(f, "gsLst").and_then(|stops| child(stops, "gs")).and_then(color_in).map(Fill::Solid),
        "pattFill" => child(f, "fgClr").and_then(color_in).map(Fill::Solid),
        _ => None,
    })
}

/// A side's `a:ln` or `a:lnRef`: `Some(None)` is "no line".
fn line(side: &Element) -> Option<Option<Edge>> {
    if let Some(reference) = child(side, "lnRef") {
        let Some(at) = index(reference).checked_sub(1) else { return Some(None) };
        return Some(color_in(reference).map(|color| Edge { color, width: EdgeWidth::Theme(at) }));
    }
    let ln = child(side, "ln")?;
    match paint(ln)? {
        Fill::Solid(color) => {
            let width = ln.qattr("w").and_then(|w| w.trim().parse::<i64>().ok()).map_or(1.0, emu_to_pt);
            Some(Some(Edge { color, width: EdgeWidth::Points(width.clamp(0.0, 1584.0)) }))
        }
        _ => Some(None),
    }
}

/// Rows and columns, from the first to before the last: a cell with its merge, or a part of a table.
#[derive(Clone, Copy)]
struct Area {
    rows: (usize, usize),
    cols: (usize, usize),
}

impl CustomStyle {
    /// How the style draws the cell at (`r`, `c`) of `t`, over the cells its merge covers.
    pub fn cell(&self, t: &Table, r: usize, c: usize) -> StyledCell {
        let area = area_of(t, r, c);
        let mut out = StyledCell::default();
        for (_, part, _) in self.over(t, r, c) {
            if part.fill.is_some() {
                out.fill.clone_from(&part.fill);
            }
            if part.text.is_some() {
                out.text.clone_from(&part.text);
            }
            out.bold = part.bold.unwrap_or(out.bold);
            out.italic = part.italic.unwrap_or(out.italic);
        }
        // Two cells share an edge: what the higher of their parts says of it is drawn, for both.
        let beside = [
            c.checked_sub(1).map(|c| (r, c, 1)),
            (area.cols.1 < t.cols.len()).then_some((r, area.cols.1, 0)),
            r.checked_sub(1).map(|r| (r, c, 3)),
            (area.rows.1 < t.rows.len()).then_some((area.rows.1, c, 2)),
        ];
        for (side, (slot, beside)) in out.borders.iter_mut().zip(beside).enumerate() {
            let own = self.edge(t, r, c, side);
            let other = beside.and_then(|(r, c, side)| {
                let (r, c) = t.cell_owner(r, c).unwrap_or((r, c));
                self.edge(t, r, c, side)
            });
            *slot = match (own, other) {
                (Some(own), Some(other)) => {
                    if other.0 > own.0 {
                        other.1
                    } else {
                        own.1
                    }
                }
                (one, two) => one.or(two).and_then(|(_, edge)| edge),
            };
        }
        out
    }

    /// The parts of the table the cell at (`r`, `c`) is in, the lowest first: how high each is,
    /// what the style says of it, and its area.
    fn over(&self, t: &Table, r: usize, c: usize) -> impl Iterator<Item = (usize, &Part, Area)> {
        let (rows, cols) = (t.rows.len(), t.cols.len());
        let whole = Area { rows: (0, rows), cols: (0, cols) };
        let header = t.header_row && r == 0;
        let total = t.total_row && r + 1 == rows && !header;
        let first = t.first_col && c == 0;
        let last = t.last_col && c + 1 == cols && !first;
        // Bands count from the first row and column they colour.
        let body = !header && !total;
        let band_r = (t.band_row && body).then(|| (r - usize::from(t.header_row)) % 2);
        let band_c = (t.band_col && body && !first && !last).then(|| (c - usize::from(t.first_col)) % 2);
        let row = Area { rows: (r, r + 1), cols: (0, cols) };
        let col = Area { rows: (0, rows), cols: (c, c + 1) };
        let cell = Area { rows: row.rows, cols: col.cols };
        let band = Area { rows: (usize::from(t.header_row), rows - usize::from(t.total_row).min(rows)), cols: col.cols };
        // By `PARTS`.
        let areas = [
            Some(whole),
            Some(whole),
            (band_r == Some(0)).then_some(row),
            (band_r == Some(1)).then_some(row),
            (band_c == Some(0)).then_some(band),
            (band_c == Some(1)).then_some(band),
            last.then_some(col),
            first.then_some(col),
            total.then_some(row),
            (total && last).then_some(cell),
            (total && first).then_some(cell),
            header.then_some(row),
            (header && last).then_some(cell),
            (header && first).then_some(cell),
        ];
        self.parts.iter().zip(areas).enumerate().filter_map(|(rank, (part, area))| Some((rank, part.as_ref()?, area?)))
    }

    /// What the highest part that speaks of this side (0 left, 1 right, 2 top, 3 bottom) of the
    /// cell at (`r`, `c`) says, and how high it is.
    fn edge(&self, t: &Table, r: usize, c: usize, side: usize) -> Option<(usize, Option<Edge>)> {
        let cell = area_of(t, r, c);
        let mut said = None;
        for (rank, part, area) in self.over(t, r, c) {
            let at_edge = match side {
                0 => cell.cols.0 <= area.cols.0,
                1 => cell.cols.1 >= area.cols.1,
                2 => cell.rows.0 <= area.rows.0,
                _ => cell.rows.1 >= area.rows.1,
            };
            let name = if at_edge {
                side
            } else if side < 2 {
                5
            } else {
                4
            };
            if let Some(line) = part.lines.get(name).and_then(Option::as_ref) {
                said = Some((rank, line.clone()));
            }
        }
        said
    }
}

fn area_of(t: &Table, r: usize, c: usize) -> Area {
    let (rows, cols) = t.cell(r, c).map_or((1, 1), |cell| (cell.row_span.max(1) as usize, cell.grid_span.max(1) as usize));
    Area { rows: (r, r.saturating_add(rows).min(t.rows.len())), cols: (c, c.saturating_add(cols).min(t.cols.len())) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColorBase, KeptPart, MediaId, MediaItem, SchemeSlot};

    const STYLE: &str = r#"<a:tblStyleLst xmlns:a="x"><a:tblStyle styleId="{0A1B}" styleName="Lines">
      <a:wholeTbl><a:tcTxStyle><a:fontRef idx="none"><a:srgbClr val="000000"/></a:fontRef></a:tcTxStyle><a:tcStyle><a:tcBdr>
        <a:left><a:ln w="12700"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:left>
        <a:right><a:ln w="12700"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln></a:right>
        <a:insideH><a:ln><a:noFill/></a:ln></a:insideH>
        <a:insideV><a:ln w="6350"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></a:ln></a:insideV>
      </a:tcBdr><a:fill><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>
      <a:band2H><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"><a:lumMod val="20000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band2H>
      <a:firstCol><a:tcTxStyle b="on"/><a:tcStyle><a:tcBdr/></a:tcStyle></a:firstCol>
      <a:firstRow><a:tcTxStyle b="on" i="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:tcBdr>
        <a:bottom><a:lnRef idx="2"><a:schemeClr val="accent3"/></a:lnRef></a:bottom><a:insideV><a:ln><a:noFill/></a:ln></a:insideV>
      </a:tcBdr><a:fillRef idx="1"><a:schemeClr val="accent4"/></a:fillRef></a:tcStyle></a:firstRow>
      <a:nwCell><a:tcStyle><a:tcBdr/><a:fill><a:noFill/></a:fill></a:tcStyle></a:nwCell>
    </a:tblStyle></a:tblStyleLst>"#;

    fn deck() -> SlideFile {
        SlideFile {
            media: vec![MediaItem { id: MediaId(7), data: Arc::new(STYLE.as_bytes().to_vec()), ..Default::default() }],
            kept_parts: vec![KeptPart {
                media: MediaId(7),
                from: "presentation".into(),
                rel_type: "http://x/tableStyles".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn solid(slot: SchemeSlot) -> Option<Fill> {
        Some(Fill::solid(Color::theme(slot)))
    }

    fn line(slot: SchemeSlot, width: EdgeWidth) -> Option<Edge> {
        Some(Edge { color: Color::theme(slot), width })
    }

    #[test]
    fn a_files_own_style_draws_its_parts_and_lines() {
        let style = custom_style(&deck(), "{0a1b}").expect("the style, its id in any case");
        let mut t = Table::new(4, 3, 300.0, 30.0);
        (t.header_row, t.first_col, t.band_row) = (true, true, true);
        let head = style.cell(&t, 0, 1);
        assert_eq!(head.fill, solid(SchemeSlot::Accent4));
        assert_eq!((head.text, head.bold, head.italic), (Some(Color::theme(SchemeSlot::Light1)), true, true));
        // No line between the header's cells, and its line below it, which the cell under it shares.
        let below = line(SchemeSlot::Accent3, EdgeWidth::Theme(1));
        assert_eq!(head.borders, [None, None, None, below.clone()]);
        let first = style.cell(&t, 1, 0);
        assert_eq!(
            first.borders,
            [line(SchemeSlot::Accent1, EdgeWidth::Points(1.0)), line(SchemeSlot::Accent2, EdgeWidth::Points(0.5)), below, None]
        );
        assert_eq!((first.bold, first.italic), (true, false));
        assert!(first.text.is_some_and(|c| matches!(c.base, ColorBase::Rgb(_))), "the colour of the font reference");
        // The corner's "no fill" is over the header's; the second band is tinted, the first is the table's.
        assert_eq!(style.cell(&t, 0, 0).fill, Some(Fill::None));
        assert_eq!(style.cell(&t, 1, 1).fill, style.cell(&t, 3, 1).fill);
        assert!(matches!(style.cell(&t, 2, 1).fill, Some(Fill::Solid(c)) if c.base == ColorBase::Theme(SchemeSlot::Accent1) && c.mods.len() == 1));
    }

    #[test]
    fn a_merged_cell_ends_where_its_merge_ends() {
        let style = custom_style(&deck(), "{0A1B}").expect("the style");
        let mut t = Table::new(3, 3, 300.0, 30.0);
        (t.header_row, t.band_row) = (false, false);
        assert!(t.merge(0, 1, 1, 2));
        let outer = line(SchemeSlot::Accent1, EdgeWidth::Points(1.0));
        assert_eq!(style.cell(&t, 0, 1).borders, [line(SchemeSlot::Accent2, EdgeWidth::Points(0.5)), outer, None, None]);
        assert_eq!(style.cell(&t, 1, 0).borders[1], line(SchemeSlot::Accent2, EdgeWidth::Points(0.5)));
    }

    #[test]
    fn a_style_the_file_does_not_define_is_not_there() {
        assert!(custom_style(&deck(), "{FFFF}").is_none());
        assert!(custom_style(&deck(), "medium2Accent1").is_none());
        assert!(custom_style(&SlideFile::default(), "{0A1B}").is_none());
    }
}
