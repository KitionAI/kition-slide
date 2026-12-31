//! Tables (graphic frames with `a:tbl`).

use serde::{Deserialize, Serialize};

use crate::SchemeSlot;
use crate::style::{Fill, Line};
use crate::text::{TextBody, VerticalAlign};

mod border;
mod custom;
mod edit;

pub use border::BorderEdges;
pub use custom::{CustomStyle, Edge, EdgeWidth, StyledCell, custom_style};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Cell {
    pub text: TextBody,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    /// Left, right, top, bottom borders; `None` = from the table style. Written as an object of
    /// the sides that are set (`{"left": {…}, "bottom": {…}}`).
    #[serde(with = "sides::borders", skip_serializing_if = "sides::no_borders")]
    pub borders: [Option<Line>; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagonal_down: Option<Line>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagonal_up: Option<Line>,
    /// The text's distance from the cell's edges (l, r, t, b) in points; `None` = defaults (7.2,
    /// 7.2, 3.6, 3.6). Written as `insets`: `{"left", "right", "top", "bottom"}`.
    #[serde(rename = "insets", with = "sides::margins", skip_serializing_if = "Option::is_none")]
    pub margins: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    /// The columns a merged cell spans, written `columnSpan` on the merge's first cell only
    /// (left out: 1).
    #[serde(rename = "columnSpan", default = "one", skip_serializing_if = "is_one")]
    pub grid_span: u32,
    /// The rows a merged cell spans, written on the merge's first cell only (left out: 1).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub row_span: u32,
    /// Covered by a merge to the left / above: never written, read from the spans of the
    /// merges' first cells ([`Table::derive_merges`]).
    #[serde(skip)]
    pub h_merge: bool,
    #[serde(skip)]
    pub v_merge: bool,
    /// The direction of the cell's text, written `textDirection`.
    #[serde(rename = "textDirection", skip_serializing_if = "Option::is_none")]
    pub vertical: Option<crate::text::TextDirection>,
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n <= 1
}

/// A cell's four sides (left, right, top, bottom) as an object with those keys.
mod sides {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::style::Line;

    #[derive(Default, Serialize, Deserialize)]
    #[serde(default)]
    struct Sides<T> {
        #[serde(skip_serializing_if = "Option::is_none")]
        left: Option<T>,
        #[serde(skip_serializing_if = "Option::is_none")]
        right: Option<T>,
        #[serde(skip_serializing_if = "Option::is_none")]
        top: Option<T>,
        #[serde(skip_serializing_if = "Option::is_none")]
        bottom: Option<T>,
    }

    pub fn no_borders(b: &[Option<Line>; 4]) -> bool {
        b.iter().all(Option::is_none)
    }

    pub mod borders {
        use super::*;

        pub fn serialize<S: Serializer>(b: &[Option<Line>; 4], s: S) -> Result<S::Ok, S::Error> {
            let [left, right, top, bottom] = b;
            Sides { left: left.as_ref(), right: right.as_ref(), top: top.as_ref(), bottom: bottom.as_ref() }.serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Option<Line>; 4], D::Error> {
            let s = Sides::<Line>::deserialize(d)?;
            Ok([s.left, s.right, s.top, s.bottom])
        }
    }

    pub mod margins {
        use super::*;

        pub fn serialize<S: Serializer>(m: &Option<[f64; 4]>, s: S) -> Result<S::Ok, S::Error> {
            let [left, right, top, bottom] = m.unwrap_or_default();
            Sides { left: Some(left), right: Some(right), top: Some(top), bottom: Some(bottom) }.serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[f64; 4]>, D::Error> {
            let s = Option::<Sides<f64>>::deserialize(d)?;
            Ok(s.map(|s| [s.left.unwrap_or(7.2), s.right.unwrap_or(7.2), s.top.unwrap_or(3.6), s.bottom.unwrap_or(3.6)]))
        }
    }
}

impl Cell {
    pub fn new(text: &str) -> Self {
        Cell { text: TextBody::plain(text), grid_span: 1, row_span: 1, ..Default::default() }
    }
    pub fn is_covered(&self) -> bool {
        self.h_merge || self.v_merge
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Row {
    /// Persistent identity within the owning table, independent of cells, height and position:
    /// written `id`.
    #[serde(rename = "id", skip_serializing_if = "String::is_empty")]
    pub identity: String,
    pub height: f64,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    /// Column widths in points. Written as `columns`.
    #[serde(rename = "columns")]
    pub cols: Vec<f64>,
    /// Persistent column identities, in exactly the same order as `cols`. Written as `columnIds`.
    #[serde(rename = "columnIds", skip_serializing_if = "Vec::is_empty")]
    pub col_ids: Vec<String>,
    pub rows: Vec<Row>,
    /// Table style id (our built-in style names or a PPTX style GUID).
    pub style: String,
    pub header_row: bool,
    #[serde(rename = "firstColumn")]
    pub first_col: bool,
    pub total_row: bool,
    #[serde(rename = "lastColumn")]
    pub last_col: bool,
    #[serde(rename = "bandedRows")]
    pub band_row: bool,
    #[serde(rename = "bandedColumns")]
    pub band_col: bool,
}

impl Default for Table {
    fn default() -> Self {
        Table {
            cols: vec![],
            col_ids: vec![],
            rows: vec![],
            style: "medium2Accent1".into(),
            header_row: true,
            first_col: false,
            total_row: false,
            last_col: false,
            band_row: true,
            band_col: false,
        }
    }
}

/// [`Table`] as read: the covered cells are then marked from the merges' spans.
#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct TableIn {
    columns: Vec<f64>,
    column_ids: Vec<String>,
    rows: Vec<Row>,
    style: String,
    header_row: bool,
    first_column: bool,
    total_row: bool,
    last_column: bool,
    banded_rows: bool,
    banded_columns: bool,
}

impl Default for TableIn {
    fn default() -> Self {
        let t = Table::default();
        TableIn {
            columns: t.cols,
            column_ids: t.col_ids,
            rows: t.rows,
            style: t.style,
            header_row: t.header_row,
            first_column: t.first_col,
            total_row: t.total_row,
            last_column: t.last_col,
            banded_rows: t.band_row,
            banded_columns: t.band_col,
        }
    }
}

impl<'de> Deserialize<'de> for Table {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let t = TableIn::deserialize(d)?;
        let mut table = Table {
            cols: t.columns,
            col_ids: t.column_ids,
            rows: t.rows,
            style: t.style,
            header_row: t.header_row,
            first_col: t.first_column,
            total_row: t.total_row,
            last_col: t.last_column,
            band_row: t.banded_rows,
            band_col: t.banded_columns,
        };
        table.derive_merges();
        Ok(table)
    }
}

impl Table {
    /// Marks the cells the merges cover (`Cell::h_merge`, `Cell::v_merge`) from the spans of the
    /// merges' first cells, which are all a stored table holds of a merge; a span reaching past the
    /// table, or over a cell another merge covers, stops there.
    pub fn derive_merges(&mut self) {
        let (rows, cols) = (self.rows.len(), self.cols.len());
        for row in &mut self.rows {
            for cell in &mut row.cells {
                cell.h_merge = false;
                cell.v_merge = false;
            }
        }
        for r in 0..rows {
            for c in 0..cols {
                let Some(cell) = self.cell(r, c) else { continue };
                if cell.is_covered() || (cell.grid_span <= 1 && cell.row_span <= 1) {
                    continue;
                }
                let (span_c, span_r) = (cell.grid_span.max(1) as usize, cell.row_span.max(1) as usize);
                for rr in r..(r + span_r).min(rows) {
                    for cc in c..(c + span_c).min(cols) {
                        if (rr, cc) == (r, c) {
                            continue;
                        }
                        if let Some(covered) = self.cell_mut(rr, cc) {
                            covered.h_merge = cc > c;
                            covered.v_merge = rr > r;
                        }
                    }
                }
            }
        }
    }

    pub fn new(rows: usize, cols: usize, width: f64, row_height: f64) -> Self {
        let rows = rows.clamp(1, 1000);
        let cols = cols.clamp(1, 1000);
        let cw = if cols > 0 { width / cols as f64 } else { width };
        Table {
            cols: vec![cw; cols],
            col_ids: (0..cols).map(|_| crate::identity::fresh()).collect(),
            rows: (0..rows)
                .map(|_| Row { identity: crate::identity::fresh(), height: row_height, cells: (0..cols).map(|_| Cell::new("")).collect() })
                .collect(),
            ..Default::default()
        }
    }
    /// Repairs absent or duplicated import metadata. A file with stripped ids has deterministic
    /// new identities; continuity through an editor that strips them cannot be established.
    pub fn settle_ids(&mut self) -> bool {
        let mut changed = self.col_ids.len() != self.cols.len();
        let seed = if changed
            || !crate::identity::distinct(self.col_ids.iter().map(String::as_str))
            || !crate::identity::distinct(self.rows.iter().map(|row| row.identity.as_str()))
        {
            crate::identity::import_seed(self)
        } else {
            String::new()
        };
        if changed {
            self.col_ids.clear();
        }
        self.col_ids.resize(self.cols.len(), String::new());
        changed |= crate::identity::members(self.col_ids.iter_mut(), &format!("{seed}/columns"));
        changed |= crate::identity::members(self.rows.iter_mut().map(|row| &mut row.identity), &format!("{seed}/rows"));
        changed
    }
    pub fn n_rows(&self) -> usize {
        self.rows.len()
    }
    pub fn n_cols(&self) -> usize {
        self.cols.len()
    }
    pub fn cell(&self, r: usize, c: usize) -> Option<&Cell> {
        self.rows.get(r).and_then(|row| row.cells.get(c))
    }
    pub fn cell_mut(&mut self, r: usize, c: usize) -> Option<&mut Cell> {
        self.rows.get_mut(r).and_then(|row| row.cells.get_mut(c))
    }
    pub fn width(&self) -> f64 {
        self.cols.iter().sum()
    }
    pub fn height(&self) -> f64 {
        self.rows.iter().map(|r| r.height).sum()
    }
    /// A new row at `at` that looks as the one before it.
    pub fn insert_row(&mut self, at: usize) {
        self.insert_row_like(at, at.saturating_sub(1));
    }
    /// A new row at `at` that looks as row `like`: its height, its cells' fill, borders and margins,
    /// and its words' look, without the words.
    pub fn insert_row_like(&mut self, at: usize, like: usize) {
        self.edit_grid(at, true, true, like);
    }
    /// A new column at `at` that looks as the one before it.
    pub fn insert_col(&mut self, at: usize) {
        self.insert_col_like(at, at.saturating_sub(1));
    }
    /// A new column at `at` that looks as column `like`.
    pub fn insert_col_like(&mut self, at: usize, like: usize) {
        self.edit_grid(at, false, true, like);
    }
    pub fn delete_row(&mut self, at: usize) -> bool {
        self.edit_grid(at, true, false, at)
    }
    pub fn delete_col(&mut self, at: usize) -> bool {
        self.edit_grid(at, false, false, at)
    }
    /// Merge the rectangle (r0,c0)–(r1,c1) inclusive into its top-left cell.
    pub fn merge(&mut self, r0: usize, c0: usize, r1: usize, c1: usize) -> bool {
        let (r0, r1) = (r0.min(r1), r0.max(r1));
        let (c0, c1) = (c0.min(c1), c0.max(c1));
        if r1 >= self.rows.len() || c1 >= self.cols.len() || (r0 == r1 && c0 == c1) {
            return false;
        }
        // A partial overlap would leave covered cells outside the new merge orphaned.
        for (r, c, re, ce) in self.merged_regions() {
            if r <= r1 && re > r0 && c <= c1 && ce > c0 && (r < r0 || c < c0 || re > r1 + 1 || ce > c1 + 1) {
                return false;
            }
        }
        let mut text = vec![];
        for r in r0..=r1 {
            for c in c0..=c1 {
                if let Some(cell) = self.cell_mut(r, c) {
                    if !cell.text.is_empty() {
                        text.append(&mut cell.text.paragraphs);
                    }
                    cell.h_merge = c > c0;
                    cell.v_merge = r > r0;
                    cell.grid_span = 1;
                    cell.row_span = 1;
                }
            }
        }
        if let Some(cell) = self.cell_mut(r0, c0) {
            cell.grid_span = (c1 - c0 + 1) as u32;
            cell.row_span = (r1 - r0 + 1) as u32;
            cell.h_merge = false;
            cell.v_merge = false;
            if !text.is_empty() {
                cell.text.paragraphs = text;
            }
        }
        true
    }
    /// Undo a merge at (r, c).
    pub fn split(&mut self, r: usize, c: usize) -> bool {
        let Some((r, c)) = self.cell_owner(r, c) else { return false };
        let Some(cell) = self.cell(r, c) else { return false };
        let (gs, rs) = (cell.grid_span.max(1) as usize, cell.row_span.max(1) as usize);
        if gs == 1 && rs == 1 {
            return false;
        }
        for rr in r..r.saturating_add(rs).min(self.n_rows()) {
            for cc in c..c.saturating_add(gs).min(self.n_cols()) {
                if let Some(x) = self.cell_mut(rr, cc) {
                    x.h_merge = false;
                    x.v_merge = false;
                    x.grid_span = 1;
                    x.row_span = 1;
                }
            }
        }
        true
    }
    /// Make every row have exactly `cols.len()` cells (repair after loading).
    pub fn normalize(&mut self) {
        let n = self.cols.len();
        for r in &mut self.rows {
            r.cells.resize_with(n, || Cell::new(""));
            for c in &mut r.cells {
                c.grid_span = c.grid_span.max(1);
                c.row_span = c.row_span.max(1);
            }
        }
    }
}

/// The families of the built-in table styles and their labels.
const STYLE_FAMILIES: [(&str, &str); 5] = [
    ("light1", "Light Style 1"),
    ("light2", "Light Style 2"),
    ("medium2", "Medium Style 2"),
    ("medium4", "Medium Style 4"),
    ("dark1", "Dark Style 1"),
];

/// The theme colours a built-in table style is drawn in, as the last word of its id.
const STYLE_COLORS: [(&str, SchemeSlot); 7] = [
    ("Text1", SchemeSlot::Text1),
    ("Accent1", SchemeSlot::Accent1),
    ("Accent2", SchemeSlot::Accent2),
    ("Accent3", SchemeSlot::Accent3),
    ("Accent4", SchemeSlot::Accent4),
    ("Accent5", SchemeSlot::Accent5),
    ("Accent6", SchemeSlot::Accent6),
];

/// Built-in table styles: (id, label). An id is one camelCase word, the family and the theme
/// colour (`medium2Accent1`, `dark1Text1`), or `none` and `grid`. Styles are generated from the
/// theme colours.
pub fn table_styles() -> Vec<(String, String)> {
    let mut v = vec![("none".to_string(), "No Style, No Grid".to_string()), ("grid".to_string(), "No Style, Table Grid".to_string())];
    for (family, label) in STYLE_FAMILIES {
        v.push((format!("{family}Text1"), label.to_string()));
        for a in 1..=6 {
            v.push((format!("{family}Accent{a}"), format!("{label} - Accent {a}")));
        }
    }
    v
}

/// A built-in table style id's family and theme colour: `medium2Accent1` is the family `medium2`
/// drawn in `accent1`; `none` and `grid` have no colour. `None` for an id that is not a built-in
/// style (a style GUID kept from a file).
pub fn style_parts(id: &str) -> Option<(&'static str, Option<SchemeSlot>)> {
    match id {
        "none" => return Some(("none", None)),
        "grid" => return Some(("grid", None)),
        _ => {}
    }
    STYLE_FAMILIES.iter().find_map(|(family, _)| {
        let colour = id.strip_prefix(family)?;
        STYLE_COLORS.iter().find(|(word, _)| *word == colour).map(|(_, slot)| (*family, Some(*slot)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_delete_merge_split() {
        let mut t = Table::new(3, 3, 300.0, 30.0);
        assert_eq!((t.n_rows(), t.n_cols()), (3, 3));
        t.insert_row(1);
        t.insert_col(3);
        assert_eq!((t.n_rows(), t.n_cols()), (4, 4));
        assert!(t.delete_row(0) && t.delete_col(0));
        assert_eq!((t.n_rows(), t.n_cols()), (3, 3));
        assert!(t.merge(0, 0, 1, 1));
        assert_eq!(t.cell(0, 0).map(|c| (c.grid_span, c.row_span)), Some((2, 2)));
        assert!(t.cell(1, 1).is_some_and(|c| c.is_covered()));
        assert!(t.split(0, 0));
        assert!(!t.cell(1, 1).is_some_and(|c| c.is_covered()));
        assert!(!t.merge(5, 5, 6, 6));
        assert!(!t.delete_row(99));
        let mut one = Table::new(1, 1, 10.0, 10.0);
        assert!(!one.delete_row(0) && !one.delete_col(0));
        assert!(table_styles().len() > 30);
        for (id, _) in table_styles() {
            assert!(style_parts(&id).is_some(), "{id}");
        }
        assert_eq!(style_parts("medium2Accent1"), Some(("medium2", Some(SchemeSlot::Accent1))));
        assert_eq!(style_parts("dark1Text1"), Some(("dark1", Some(SchemeSlot::Text1))));
        assert_eq!(style_parts("medium2-accent1"), None);
    }
}
