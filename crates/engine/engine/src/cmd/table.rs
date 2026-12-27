//! Table Design and Table Layout tabs.

use kition_slide_model::{ShapeKind, Table};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

mod selection;
use selection::{border, clear_cells, has_table, state};
pub use selection::{cell_layout, cell_rect, selected_range};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "table.state", "Inspect Table Selection", [], None, "{id?}", has_doc, state),
        cmd!(
            "table.cellFormat",
            "Cell Formatting",
            ["Table Layout", "Alignment"],
            None,
            "{verticalAlign?: top|center|bottom, insets?: {left?: pt, right?: pt, top?: pt, bottom?: pt} (the text's distance from the cell's edges; left out: 7.2 left and right, 3.6 top and bottom), border?: none | edges of table.border, color?, width?: pt, id?}",
            has_table,
            selection::cell_format
        ),
        cmd!(
            "table.border",
            "Borders",
            ["Table Design", "Draw Borders"],
            None,
            "{edges: all|outside|inside|top|bottom|left|right|insideHorizontal|insideVertical|diagonalDown|diagonalUp, color?, width?: pt (0.25–24), none?: bool, from?: [r,c], to?: [r,c], id?} (default range: selected cells, else the whole table)",
            has_table,
            border
        ),
        cmd!("table.clearCells", "Clear Cells", [], None, "{cells?: [[r,c],…], id?} (default: selected cells)", has_table, clear_cells),
        cmd!(
            "table.insertRowAbove",
            "Insert Above",
            ["Table Layout", "Rows & Columns"],
            None,
            "{row?, id?, cells?: [[string]]}",
            has_table,
            |s, p| rows_cols(s, p, "rowAbove")
        ),
        cmd!(
            "table.insertRowBelow",
            "Insert Below",
            ["Table Layout", "Rows & Columns"],
            None,
            "{row?, id?, cells?: [[string]]}",
            has_table,
            |s, p| rows_cols(s, p, "rowBelow")
        ),
        cmd!("table.insertColumnLeft", "Insert Left", ["Table Layout", "Rows & Columns"], None, "{column?, id?}", has_table, |s, p| rows_cols(
            s, p, "colLeft"
        )),
        cmd!("table.insertColumnRight", "Insert Right", ["Table Layout", "Rows & Columns"], None, "{column?, id?}", has_table, |s, p| rows_cols(
            s, p, "colRight"
        )),
        cmd!("table.deleteRow", "Delete Rows", ["Table Layout", "Rows & Columns"], None, "{row?, id?}", has_table, |s, p| rows_cols(s, p, "delRow")),
        cmd!("table.deleteColumn", "Delete Columns", ["Table Layout", "Rows & Columns"], None, "{column?, id?}", has_table, |s, p| rows_cols(
            s, p, "delCol"
        )),
        cmd!("table.merge", "Merge Cells", ["Table Layout", "Merge"], None, "{from: [r, c], to: [r, c], id?}", has_table, merge),
        cmd!("table.split", "Split Cells", ["Table Layout", "Merge"], None, "{cell: [r, c], id?}", has_table, split),
        cmd!(
            "table.style",
            "Table Styles",
            ["Table Design", "Table Styles"],
            None,
            "{style: medium2Accent1|light1Accent2|dark1Text1|grid|none…, id?}",
            has_table,
            style
        ),
        cmd!(
            "table.options",
            "Table Style Options",
            ["Table Design", "Table Style Options"],
            None,
            "{headerRow?, totalRow?, bandedRows?, firstColumn?, lastColumn?, bandedColumns?: bool, id?}",
            has_table,
            options
        ),
        cmd!(
            "table.cellFill",
            "Shading",
            ["Table Design", "Table Styles"],
            None,
            "{fill: {color} | {none: true} (as drawing.format takes a fill), cells?: [[r,c],…] (default: selected cells or all), id?}",
            has_table,
            cell_fill
        ),
        cmd!("table.distributeRows", "Distribute Rows", ["Table Layout", "Cell Size"], None, "{id?}", has_table, |s, p| distribute(s, p, true)),
        cmd!("table.distributeColumns", "Distribute Columns", ["Table Layout", "Cell Size"], None, "{id?}", has_table, |s, p| distribute(
            s, p, false
        )),
        cmd!("table.columnWidth", "Width", ["Table Layout", "Cell Size"], None, "{column, width: pt, id?}", has_table, column_width),
        cmd!("table.rowHeight", "Height", ["Table Layout", "Cell Size"], None, "{row, height: pt, id?}", has_table, row_height),
        cmd!(noundo "table.selectCells", "Select Cells", [], None, "{from: [r,c], to: [r,c], id?}", has_table, select_cells),
    ]
}

/// `drawing.text {ids, cell, text}` on a table: one cell's text, as `drawing.text` writes a shape's.
pub(super) fn cell_text(
    s: &mut Session,
    id: kition_slide_model::ShapeId,
    at: kition_office_core::table::CellAt,
    body: &kition_office_core::model::TextBody,
    layout: bool,
    paragraphs: bool,
) -> Result<Value> {
    use kition_office_core::model::VerticalAlign as Given;
    use kition_slide_model::text::VerticalAlign;
    const CMD: &str = "drawing.text";
    let sh = shape_of(s, id)?;
    let ShapeKind::Table(table) = &sh.kind else { return Err(bad(CMD, "`id` names a shape that is not a table: give a table's id")) };
    let (r, c) = table.cell_owner(at.row, at.column).ok_or_else(|| selection::outside_named(CMD, table, at.row, at.column))?;
    let old = table.cell(r, c).map(|cell| cell.text.clone()).unwrap_or_default();
    let text = if paragraphs { super::drawing::cell_paragraphs(CMD, old, &body.paragraphs)? } else { old };
    // The text object's sides are left, top, right, bottom; a cell's margins left, right, top, bottom.
    let [left, top, right, bottom] = body.insets;
    let align = match body.vertical_align {
        Given::Top => VerticalAlign::Top,
        Given::Center => VerticalAlign::Center,
        Given::Bottom => VerticalAlign::Bottom,
    };
    let direction = body.text_direction;
    // The table named, on its slide (the run's part): never the selected one.
    s.edit(|doc, sel| {
        let shapes = crate::shapes_mut(doc, sel).ok_or_else(|| bad(CMD, "no slide"))?;
        let sh = kition_slide_model::find_shape_mut(shapes, id).ok_or_else(|| bad(CMD, "the table disappeared"))?;
        let ShapeKind::Table(t) = &mut sh.kind else { return Err(bad(CMD, "`id` names a shape that is not a table: give a table's id")) };
        if let Some(cell) = t.cell_mut(r, c) {
            cell.text = text;
            if layout {
                cell.margins = Some([left, right, top, bottom]);
                cell.vertical_align = Some(align);
                cell.vertical = direction;
            }
        }
        t.normalize();
        let (w, h) = (t.width(), t.height());
        if let Some(x) = sh.xfrm.as_mut() {
            x.width = w;
            x.height = h;
        }
        Ok(())
    })?;
    Ok(json!({}))
}

/// Plain text with its lines ended as typing in the editor ends them, by `\n` whether they came with
/// `\r\n`, `\r` or `\n`; each line is a paragraph. More of them than a `.pptx` is read with are refused.
pub(super) fn lines<'a>(cmd: &str, text: &'a str) -> Result<std::borrow::Cow<'a, str>> {
    let text = if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n").into() } else { std::borrow::Cow::from(text) };
    let (count, most) = (text.matches('\n').count() + 1, kition_slide_pptx::MAX_PARAGRAPHS);
    if count > most {
        return Err(bad(cmd, format!("the text has {count} lines, and one text holds at most {most}")));
    }
    Ok(text)
}

/// `drawing.text {ids, cells}` on table `id` (`named` in the call): the words of every cell in one
/// step. A cell whose words stay is left as it is, another's new words take the look of those they
/// replace, a line break in them a new paragraph.
pub(super) fn table_text(s: &mut Session, id: kition_slide_model::ShapeId, named: &str, cells: &[Vec<String>]) -> Result<Value> {
    const CMD: &str = "drawing.text";
    let ShapeKind::Table(table) = &shape_of(s, id)?.kind else {
        return Err(bad(CMD, format!("{named} is not a table: `cells` are a table's texts, and a shape's words are its `text`")));
    };
    kition_office_core::ops::fits(named, (table.n_rows(), table.n_cols()), cells).map_err(|e| bad(CMD, e.message))?;
    let mut written = Vec::new();
    for (r, row) in cells.iter().enumerate() {
        for (c, words) in row.iter().enumerate() {
            let new = lines(CMD, words)?;
            // Words given back as they were read stay as they are, whatever their runs hold.
            let changed = |has: String| has != *words && has != new;
            let Some(cell) = table.cell(r, c).filter(|cell| changed(cell.text.text())) else { continue };
            if cell.is_covered() {
                let (row, column) = table.cell_owner(r, c).unwrap_or_default();
                return Err(bad(
                    CMD,
                    format!("`cells[{r}][{c}]` is part of the merged cell {{row: {row}, column: {column}}}: write its words there and \"\" here"),
                ));
            }
            let paragraphs = kition_office_core::model::TextBody::plain(&new).paragraphs;
            written.push((r, c, super::drawing::cell_paragraphs(CMD, cell.text.clone(), &paragraphs)?));
        }
    }
    s.edit(|doc, sel| {
        let shapes = crate::shapes_mut(doc, sel).ok_or_else(|| bad(CMD, "no slide"))?;
        let sh = kition_slide_model::find_shape_mut(shapes, id).ok_or_else(|| bad(CMD, "the table disappeared"))?;
        let ShapeKind::Table(t) = &mut sh.kind else { return Err(bad(CMD, "the table disappeared")) };
        for (r, c, text) in written {
            if let Some(cell) = t.cell_mut(r, c) {
                cell.text = text;
            }
        }
        t.normalize();
        let (w, h) = (t.width(), t.height());
        if let Some(x) = sh.xfrm.as_mut() {
            x.width = w;
            x.height = h;
        }
        Ok(())
    })?;
    Ok(json!({}))
}

/// A cell parameter: `{row, column}` (the form an agent names a cell in) or the editor's
/// `[row, column]`, each counted from 0: `None` when it is left out; any other value (`{r, c}`,
/// `[1]`, `{row, column, side}`) is refused, naming the parameter, never taken for the selection or
/// the whole table.
pub(super) fn cell_param(p: &Value, key: &str, cmd: &str) -> Result<Option<(usize, usize)>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => cell_of(v)
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` is {v}: a cell is {{\"row\": r, \"column\": c}} (or the pair [r, c]), each counted from 0"))),
    }
}

/// A cell given as `{row, column}` or `[row, column]`, each a whole number counted from 0, and
/// nothing else.
pub(super) fn cell_of(value: &Value) -> Option<(usize, usize)> {
    let number = |v: Option<&Value>| v.and_then(whole_of).and_then(|n| usize::try_from(n).ok());
    match value {
        Value::Object(cell) if cell.len() == 2 => Some((number(cell.get("row"))?, number(cell.get("column"))?)),
        Value::Array(pair) if pair.len() == 2 => Some((number(pair.first())?, number(pair.get(1))?)),
        _ => None,
    }
}

/// The table's row/column to act on: params, the edited cell, or the selected cells. A `row` or
/// `column` that is given but is no whole number from 0 is refused, never read as row 0.
fn at(s: &Session, p: &Value, cmd: &str) -> Result<(usize, usize)> {
    let st = s.active();
    let id = id_param(p, "id", cmd)?;
    let cell = st
        .and_then(|d| d.selection.text.as_ref().filter(|t| id.is_none_or(|id| t.shape == id)).and_then(|t| t.cell))
        .or_else(|| st.and_then(|d| d.selection.cells.filter(|c| id.is_none_or(|id| c.0 == id)).map(|c| c.1)));
    let row = index_param(p, "row", cmd)?;
    let column = index_param(p, "column", cmd)?;
    Ok((row.or(cell.map(|c| c.0)).unwrap_or(0), column.or(cell.map(|c| c.1)).unwrap_or(0)))
}

fn with_table(s: &mut Session, p: &Value, cmd: &str, f: impl Fn(&mut Table) -> Result<()>) -> Result<Value> {
    let id = match id_param(p, "id", cmd)? {
        Some(i) => i,
        None => {
            let st = s.doc()?;
            st.selection
                .text
                .as_ref()
                .filter(|t| t.cell.is_some())
                .map(|t| t.shape)
                .or(st.selection.cells.map(|c| c.0))
                .or_else(|| st.selection.shapes.first().copied())
                .ok_or_else(|| bad(cmd, "select a table"))?
        }
    };
    let r = edit_shapes(s, &json!({"id": id}), cmd, |sh| match &mut sh.kind {
        ShapeKind::Table(t) => {
            f(t)?;
            t.normalize();
            let (w, h) = (t.width(), t.height());
            if let Some(x) = sh.xfrm.as_mut() {
                x.width = w;
                x.height = h;
            }
            Ok(())
        }
        _ => Err(bad(cmd, format!("shape {} is not a table: give a table's `id`", sh.id.0))),
    })?;
    s.select(|doc, sel| {
        let table = super::current_shapes(doc, sel)
            .and_then(|v| kition_slide_model::find_shape(v, id))
            .and_then(|x| if let ShapeKind::Table(t) = &x.kind { Some(t) } else { None });
        let Some(table) = table else { return };
        let clamp = |(r, c): (usize, usize)| (r.min(table.n_rows().saturating_sub(1)), c.min(table.n_cols().saturating_sub(1)));
        if let Some(text) = sel.text.as_mut().filter(|text| text.shape == id)
            && let Some(cell) = text.cell
        {
            let cell = clamp(cell);
            let owner = table.cell_owner(cell.0, cell.1).unwrap_or(cell);
            if text.cell != Some(owner) {
                text.anchor = (0, 0);
                text.caret = (0, 0);
            }
            text.cell = Some(owner);
        }
        if let Some((table_id, a, b)) = sel.cells
            && table_id == id
        {
            sel.cells = Some((id, clamp(a), clamp(b)));
        }
    })?;
    Ok(r)
}

const NEW_ROWS: &str =
    "`cells` is the new rows' texts, a row of strings for each, a string for each column: [[\"Desk\", \"120.00\"], [\"Lamp\", \"35.50\"]]";

/// Writes `words` in the cell at `(row, column)` of `t`, given at `cells[i][j]`, in the look it has.
fn write_words(cmd: &str, t: &mut Table, (row, column): (usize, usize), (i, j): (usize, usize), words: &str) -> Result<()> {
    if let Some((r, c)) = t.cell_owner(row, column).filter(|owner| *owner != (row, column)) {
        return Err(bad(cmd, format!("`cells[{i}][{j}]` is part of the merged cell {{row: {r}, column: {c}}}: write its words there and \"\" here")));
    }
    if let Some(cell) = t.cell_mut(row, column) {
        let paragraphs = kition_office_core::model::TextBody::plain(&lines(cmd, words)?).paragraphs;
        cell.text = super::drawing::cell_paragraphs(cmd, cell.text.clone(), &paragraphs)?;
    }
    Ok(())
}

fn rows_cols(s: &mut Session, p: &Value, op: &str) -> Result<Value> {
    let op = op.to_string();
    let cmd = match op.as_str() {
        "rowAbove" => "table.insertRowAbove",
        "rowBelow" => "table.insertRowBelow",
        "colLeft" => "table.insertColumnLeft",
        "colRight" => "table.insertColumnRight",
        "delRow" => "table.deleteRow",
        _ => "table.deleteColumn",
    };
    let (r, c) = at(s, p, cmd)?;
    // The words of new rows, a list of texts for each; without them one empty row.
    let rows = match p.get("cells").filter(|cells| !cells.is_null() && op.starts_with("row")) {
        Some(cells) => kition_office_core::ops::rows_of_texts(cells, NEW_ROWS).map_err(|e| bad(cmd, e.message))?,
        None => Vec::new(),
    };
    with_table(s, p, cmd, move |t| {
        if r >= t.n_rows() {
            return Err(bad(cmd, format!("row {r} is outside the table, which has {} rows (counted from 0)", t.n_rows())));
        }
        if c >= t.n_cols() {
            return Err(bad(cmd, format!("column {c} is outside the table, which has {} columns (counted from 0)", t.n_cols())));
        }
        let new = rows.len().max(1);
        if (op.starts_with("row") && t.n_rows() + new > 1000) || (op.starts_with("col") && t.n_cols() >= 1000) {
            return Err(bad(cmd, "table dimension limit reached (1000 rows or columns)"));
        }
        match op.as_str() {
            "rowAbove" | "rowBelow" => {
                if let Some((i, row)) = rows.iter().enumerate().find(|(_, row)| row.len() != t.n_cols()) {
                    let (has, columns) = (row.len(), t.n_cols());
                    return Err(bad(
                        cmd,
                        format!("`cells[{i}]` has {has} texts, and the table has {columns} columns: give a text for each, \"\" for an empty one"),
                    ));
                }
                let at = r + usize::from(op == "rowBelow");
                for _ in 0..new {
                    t.insert_row_like(at, r);
                }
                for (i, row) in rows.iter().enumerate() {
                    for (c, words) in row.iter().enumerate().filter(|(_, words)| !words.is_empty()) {
                        write_words(cmd, t, (at + i, c), (i, c), words)?;
                    }
                }
            }
            "colLeft" => t.insert_col_like(c, c),
            "colRight" => t.insert_col(c + 1),
            "delRow" => {
                if !t.delete_row(r) {
                    return Err(bad("table.deleteRow", "can't delete the last row"));
                }
            }
            _ => {
                if !t.delete_col(c) {
                    return Err(bad("table.deleteColumn", "can't delete the last column"));
                }
            }
        }
        Ok(())
    })
}

fn merge(s: &mut Session, p: &Value) -> Result<Value> {
    let id = id_param(p, "id", "table.merge")?;
    let sel = s.doc()?.selection.cells.filter(|(table, _, _)| id.is_none_or(|id| *table == id));
    let from = cell_param(p, "from", "table.merge")?.or(sel.map(|c| c.1)).ok_or_else(|| bad("table.merge", "missing `from`"))?;
    let to = cell_param(p, "to", "table.merge")?.or(sel.map(|c| c.2)).ok_or_else(|| bad("table.merge", "missing `to`"))?;
    with_table(
        s,
        p,
        "table.merge",
        move |t| if t.merge(from.0, from.1, to.0, to.1) { Ok(()) } else { Err(bad("table.merge", "can't merge those cells")) },
    )
}

fn split(s: &mut Session, p: &Value) -> Result<Value> {
    let cell = match cell_param(p, "cell", "table.split")? {
        Some(cell) => cell,
        None => at(s, p, "table.split")?,
    };
    with_table(s, p, "table.split", move |t| if t.split(cell.0, cell.1) { Ok(()) } else { Err(bad("table.split", "that cell isn't merged")) })
}

fn style(s: &mut Session, p: &Value) -> Result<Value> {
    let st = str_param(p, "style").ok_or_else(|| bad("table.style", "missing `style`"))?.to_string();
    // A built-in style's id, or a style GUID a .pptx brought (`{5C22544A-…}`).
    if kition_slide_model::table::style_parts(&st).is_none() && !st.starts_with('{') {
        let ids: Vec<String> = kition_slide_model::table::table_styles().into_iter().map(|(id, _)| id).collect();
        return Err(bad("table.style", format!("unknown table style `{st}`: one of {}", ids.join(", "))));
    }
    with_table(s, p, "table.style", move |t| {
        t.style = st.clone();
        Ok(())
    })
}

fn options(s: &mut Session, p: &Value) -> Result<Value> {
    with_table(s, p, "table.options", |t| {
        if let Some(v) = bool_param(p, "headerRow") {
            t.header_row = v;
        }
        if let Some(v) = bool_param(p, "totalRow") {
            t.total_row = v;
        }
        if let Some(v) = bool_param(p, "bandedRows") {
            t.band_row = v;
        }
        if let Some(v) = bool_param(p, "firstColumn") {
            t.first_col = v;
        }
        if let Some(v) = bool_param(p, "lastColumn") {
            t.last_col = v;
        }
        if let Some(v) = bool_param(p, "bandedColumns") {
            t.band_col = v;
        }
        Ok(())
    })
}

fn cell_fill(s: &mut Session, p: &Value) -> Result<Value> {
    let given = p.get("fill");
    let fill = match given {
        Some(fill) if fill.get("none") == Some(&Value::Bool(true)) => Some(kition_slide_model::Fill::None),
        Some(fill) if fill.get("color").is_some() => colour_arg(fill, "color", "table.cellFill")?.map(kition_slide_model::Fill::solid),
        _ => None,
    };
    if fill.is_none() {
        return Err(bad(
            "table.cellFill",
            "`color` is null: give a colour object ({\"rgb\": \"#1F6F54\"}, {\"theme\": \"accent1\"}) or `none: true`",
        ));
    }
    let id = selection::table_id(s, p)?;
    let sh = shape_of(s, id)?;
    let ShapeKind::Table(table) = &sh.kind else { return Err(bad("table.cellFill", format!("shape {} is not a table: give a table's `id`", id.0))) };
    let cells = selection::target_cells(s, p, id, table, "table.cellFill")?;
    with_table(s, p, "table.cellFill", move |t| {
        for &(r, c) in &cells {
            if let Some(cell) = t.cell_mut(r, c) {
                cell.fill.clone_from(&fill);
            }
        }
        Ok(())
    })
}

fn distribute(s: &mut Session, p: &Value, rows: bool) -> Result<Value> {
    with_table(s, p, "table.distribute", move |t| {
        if rows {
            let h = t.height() / t.n_rows().max(1) as f64;
            t.rows.iter_mut().for_each(|r| r.height = h);
        } else {
            let w = t.width() / t.n_cols().max(1) as f64;
            t.cols.iter_mut().for_each(|c| *c = w);
        }
        Ok(())
    })
}

fn column_width(s: &mut Session, p: &Value) -> Result<Value> {
    let (_, c) = at(s, p, "table.columnWidth")?;
    let w = f64_param(p, "width").ok_or_else(|| bad("table.columnWidth", "missing `width`"))?.clamp(4.0, 4000.0);
    with_table(s, p, "table.columnWidth", move |t| {
        let x = t.cols.get_mut(c).ok_or_else(|| bad("table.columnWidth", "no such column"))?;
        *x = w;
        Ok(())
    })
}

fn row_height(s: &mut Session, p: &Value) -> Result<Value> {
    let (r, _) = at(s, p, "table.rowHeight")?;
    let h = f64_param(p, "height").ok_or_else(|| bad("table.rowHeight", "missing `height`"))?.clamp(4.0, 4000.0);
    with_table(s, p, "table.rowHeight", move |t| {
        let x = t.rows.get_mut(r).ok_or_else(|| bad("table.rowHeight", "no such row"))?;
        x.height = h;
        Ok(())
    })
}

fn select_cells(s: &mut Session, p: &Value) -> Result<Value> {
    let id = selection::table_id(s, p)?;
    let sh = shape_of(s, id)?;
    let ShapeKind::Table(table) = &sh.kind else {
        return Err(bad("table.selectCells", format!("shape {} is not a table: give a table's `id`", id.0)));
    };
    let from = cell_param(p, "from", "table.selectCells")?.unwrap_or((0, 0));
    let to = cell_param(p, "to", "table.selectCells")?.unwrap_or(from);
    if table.cell(from.0, from.1).is_none() || table.cell(to.0, to.1).is_none() {
        let bad_cell = if table.cell(from.0, from.1).is_none() { from } else { to };
        return Err(selection::outside("table.selectCells", table, bad_cell.0, bad_cell.1));
    }
    s.select(|_, sel| {
        sel.cells = Some((id, from, to));
        sel.shapes = vec![id];
        sel.text = None;
    })?;
    ok()
}
