//! `drawing.*`: the Kit Harness Protocol's `KitDrawing 1.0` commands over Slide's shapes, through
//! the shared drawing model (`kition-office-core`). A shape is converted to a `DrawingObject`, the
//! operation applied to that, and only the members that changed are written back, so everything
//! the shared model does not describe (effects, style references, bullets, kept XML) stays.

use kition_office_core::model::{self as dm, DrawingObject};
use kition_office_core::ops::{DrawingError, DrawingOp, FrameChange};
use kition_slide_color::SchemeSlot;
use kition_slide_model::text::{Align, Paragraph, Run, RunProps, TextBody, VerticalAlign};
use kition_slide_model::{Fill, Geom, Line, Shape, ShapeId, ShapeKind};
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "drawing.describe", "Describe Drawing Objects", [], None, "{ids? (shapes of any number of slides in one call)} (default: the selection, else every shape on the slide) → {objects}: shapes, text boxes, charts, groups and connectors by their members; a table as {id, kind: table, frame, table: {cells, widths, heights, style, headerRow, totalRow, bandedRows, bandedColumns, firstColumn, lastColumn, fills?}}", has_slide, describe),
        cmd!(
            "drawing.insert",
            "Insert Drawing Object",
            [],
            None,
            "{kind?: shape|textBox|chart|table|picture, geometry?: {preset, adjust?}, frame?: {x: pt, y: pt, width: pt, height: pt, rotation?: deg, flipH?: bool, flipV?: bool}, placement?: {kind: slide}, fill?: {color?, gradient?: {stops, angle?: deg, path?: circle|rectangle|shape}, pattern?: {preset, fg, bg}, background?: true, none?: true}, stroke?: {color?, width?: pt, dash?: solid|dot|dash|longDash|dashDot|longDashDot|longDashDotDot|shortDash|shortDot|shortDashDot|shortDashDotDot, cap?: flat|round|square, join?: round|bevel|miter, head?, tail?, none?: true}, text?: {paragraphs, verticalAlign?, insets?, wrap?, autofit?, warp?, textDirection?, columns?, columnSpacing?} (the text object drawing.describe reads; a string is refused), warp?, effects?: {shadow?, glow?, softEdge?, reflection?} (as drawing.describe reads them), chart?: {kind?: column|bar|line|lineMarkers|area|pie|doughnut|scatter|radar, grouping?: clustered|stacked|percentStacked, title? (left out: none), categories? (a scatter chart's X values, numbers as texts: [\"0.5\", \"2\"]), series?: [{name, values, color?, points?: [{index, fill: {color}}], lineWidth?, marker?, smooth?, trendline?: {kind, …}, errorBars?: {kind, value?}, secondary? (true: drawn against axis 4, the secondary value axis on the right), kind?, grouping?}], legend?: top|bottom|left|right|topRight (left out: none), labels?: {value?, position?: bestFit|top|bottom|left|right|center|insideEnd|outsideEnd|insideBase, numberFormat?}, text?: office.Chart.TextMarks {fontSize?: pt, color?, fontFamily?, bold?} (all of its text; left out: 14 pt on a 540 pt slide, in the theme's dark text colour, data labels bold), axes?: [{id (1 the category axis, 2 the value axis, 4 the secondary value axis: there once a series is secondary, in this call too), min?, max?, major?, numberFormat?, hidden?, title?, majorGridlines?: office.Stroke ({} the chart's own line) | null (none)}]} (the members drawing.chart takes and drawing.describe reads; any other member is refused), table?: {cells: [[text]], widths?, heights?, style?, headerRow?, totalRow?, bandedRows?, bandedColumns?, firstColumn?, lastColumn?, fills?: [{cell: {row, column} (each counted from 0), fill}], textSize?: pt (the cells' text; left out: up to 18 pt, as large as fits the frame, not under 14 pt)} (kind table, as drawing.describe reads it), picture?: {path (an image file in the workspace) | media (as drawing.describe reads it), description? (its alternative text)} (kind picture)}",
            has_slide,
            |s, p| {
                let answer = with_font_notes(insert(s, p), p);
                let answer = with_fit(s, answer, None);
                with_design(s, answer, None)
            }
        ),
        cmd!("drawing.delete", "Delete Drawing Objects", [], None, "{ids (shapes of one slide per call)}", has_slide, |s, p| apply(
            s,
            "drawing.delete",
            p
        )),
        cmd!(
            "drawing.transform",
            "Transform Drawing Objects",
            [],
            None,
            "{ids (shapes of one slide per call), frame?, dx?, dy?, rotateBy?, flipH?, flipV?} ({ids: [one id], frame} sets one object's frame, one drawing.transform per object; dx, dy, rotateBy, flipH and flipV change each object's)",
            has_slide,
            |s, p| {
                let answer = apply(s, "drawing.transform", p);
                with_fit(s, answer, Some(p))
            }
        ),
        cmd!(
            "drawing.format",
            "Format Drawing Objects",
            [],
            None,
            "{ids (shapes of one slide per call), fill?: {color?, gradient?: {stops, angle?: deg, path?: circle|rectangle|shape}, pattern?: {preset, fg, bg}, background?: true, none?: true}, stroke?: {color?, width?: pt, dash?: solid|dot|dash|longDash|dashDot|longDashDot|longDashDotDot|shortDash|shortDot|shortDashDot|shortDashDotDot, cap?: flat|round|square, join?: round|bevel|miter, head?, tail?, none?: true}, geometry?, effects?: {shadow?, glow?, softEdge?, reflection?}, picture?: {description} (a picture's alternative text), placement?: {kind: slide}}",
            has_slide,
            |s, p| apply(s, "drawing.format", p)
        ),
        cmd!(
            "drawing.text",
            "Set Drawing Object Text",
            [],
            None,
            "{ids (shapes of one slide per call), text?: {paragraphs?, verticalAlign?, insets?, wrap?, autofit?, warp?, textDirection?, columns?, columnSpacing?} (as drawing.describe reads it; without paragraphs it lays the text out and keeps the paragraphs; a string is refused), warp?: preset | null, cell?: {row, column} (a cell of the one table `ids` names, each counted from 0 as in table.cells[row][column] of drawing.describe), cells?: [[string]] (the words of the whole table `ids` names, as table.cells reads; each cell keeps its look)}",
            has_slide,
            set_text
        ),
        cmd!(
            "drawing.arrange",
            "Arrange Drawing Objects",
            [],
            None,
            "{ids (shapes of one slide per call), order: front|back|forward|backward}",
            has_slide,
            arrange
        ),
        cmd!(
            "drawing.reconnect",
            "Reconnect Connector",
            [],
            None,
            "{ids: [one connector's id], end: start|end, to?: id, site?: n, point?: [x, y]}",
            has_slide,
            |s, p| { apply(s, "drawing.reconnect", p) }
        ),
        cmd!(
            "drawing.connect",
            "Connect Drawing Objects",
            [],
            None,
            "{from, to, fromSite?, toSite?, geometry?: {preset: straightConnector1|bentConnector3|curvedConnector3}, stroke?: {color?, width?: pt, dash?: solid|dot|dash|longDash|dashDot|longDashDot|longDashDotDot|shortDash|shortDot|shortDashDot|shortDashDotDot, cap?: flat|round|square, join?: round|bevel|miter, head?, tail?, none?: true}, effects?: {shadow?, glow?}} (effects as drawing.format takes them)",
            has_slide,
            connect
        ),
        cmd!(
            "drawing.group",
            "Group Drawing Objects",
            [],
            None,
            "{ids (shapes of one slide per call)} (two or more objects on the slide, not in a group)",
            has_slide,
            group
        ),
        cmd!("drawing.ungroup", "Ungroup Drawing Objects", [], None, "{ids (shapes of one slide per call)} (groups)", has_slide, ungroup),
        cmd!(
            "drawing.chart",
            "Change Chart",
            [],
            None,
            "{ids (shapes of one slide per call), kind?, grouping?: clustered|stacked|percentStacked, title?: text|null, legend?: top|bottom|left|right|topRight|null, labels?: {value?, position?, numberFormat?}, text?: office.Chart.TextMarks {fontSize?: pt, color?, fontFamily?, bold?} | null (all of its text: tick labels, legend, data labels, the title larger; the members given change, the others stay; a member's null, or text null: the kit's own, 14 pt in the theme's dark text colour), axes?: [{id (as drawing.describe gives it: 1 the category axis, 2 the value axis, 4 the secondary value axis: there once a series is secondary, in this call too), min?, max?, major?, numberFormat?, hidden?, title?, majorGridlines?: office.Stroke ({} the chart's own line) | null (none)}], categories? (a scatter chart's X values, numbers as texts), series?: [{name, values, color?, points?, lineWidth?, marker?, smooth?, trendline?, errorBars?, secondary? (true: drawn against axis 4), kind?, grouping?}] (only the parts given change, as drawing.describe reads them)}",
            has_slide,
            |s, p| apply(s, "drawing.chart", p)
        ),
    ]
}

/// No drawing object `id` where this edits, naming that slide (or layout or master).
fn missing(st: &crate::DocState, id: &str) -> DrawingError {
    let mut e = DrawingError::not_found(id);
    e.message = format!("{} (looked on {})", e.message, super::editing_place(st));
    e
}

fn fail(cmd: &str, e: DrawingError) -> crate::EngineError {
    let property = e.property.as_deref().map(|p| format!(" ({p})")).unwrap_or_default();
    bad(cmd, format!("{}{property}: {}", e.code, e.message))
}

/// The KDM object of what the shapes being edited are on (the slide, layout or master).
fn owner_object(st: &crate::DocState) -> Option<kdm_model::kition_kit::kdm::ObjectId> {
    let ids = st.kdm()?.model().ids();
    match st.selection.target {
        crate::Target::Slides => ids.slides.object(st.doc.slides.get(st.selection.slide)?.id).cloned(),
        crate::Target::Master { master } => ids.masters.object(st.doc.masters.get(master)?.id).cloned(),
        crate::Target::Layout { master, layout } => ids.layouts.object(st.doc.masters.get(master)?.layouts.get(layout)?.id).cloned(),
    }
}

/// A shape's `KitDrawing 1.0` id (DR2): its object in the KDM state, the same on every KDM state of
/// the slide file; this KDM state's shape number while the slide file has no KDM state yet.
pub fn object_id(st: &crate::DocState, id: ShapeId) -> String {
    if let Some(shape) = st.shape(id).filter(|shape| !shape.identity.is_empty()) {
        return super::inspect::shape_tool_id(shape);
    }
    owner_object(st).and_then(|owner| st.kdm()?.model().ids().shape(&owner, id).map(|o| o.as_str().to_owned())).unwrap_or_else(|| id.0.to_string())
}

/// The shape a `KitDrawing 1.0` id names on the slide being edited: its KDM state object's id, or
/// (as Slide's other commands take it) its number here.
pub(crate) fn local_id(st: &crate::DocState, text: &str) -> Option<ShapeId> {
    if let Some(identity) = text.strip_prefix("shape:").and_then(kition_slide_model::identity::canonical) {
        return all_shapes(st).into_iter().find(|shape| shape.identity == identity).map(|shape| shape.id);
    }
    if let Some(owner) = owner_object(st)
        && let Some(kdm) = st.kdm()
    {
        let ids = kdm.model().ids();
        if let Some(sh) = all_shapes(st).into_iter().find(|sh| ids.shape(&owner, sh.id).is_some_and(|o| o.as_str() == text)) {
            return Some(sh.id);
        }
    }
    text.parse::<u32>().ok().map(ShapeId).filter(|id| st.shape(*id).is_some())
}

/// `ids` (or `id`) as KitDrawing ids: strings, or numbers as Slide's other commands take them.
fn object_ids(st: &crate::DocState, p: &Value) -> std::result::Result<Option<Vec<ShapeId>>, DrawingError> {
    let list: Vec<&Value> = match (p.get("ids"), p.get("id")) {
        (Some(Value::Array(a)), _) => a.iter().collect(),
        (None, Some(v)) => vec![v],
        (None, None) => return Ok(None),
        _ => return Err(DrawingError::invalid("`ids` is a list of ids")),
    };
    list.into_iter()
        .map(|v| {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => return Err(DrawingError::invalid("an id is a string")),
            };
            local_id(st, &text).ok_or_else(|| missing(st, &text))
        })
        .collect::<std::result::Result<Vec<_>, _>>()
        .map(Some)
}

/// A shape `KitDrawing` describes: an ordinary shape or text box, or a chart (1.1).
fn is_drawing(sh: &Shape) -> bool {
    matches!(sh.kind, ShapeKind::Shape | ShapeKind::Chart(_) | ShapeKind::Ink { .. } | ShapeKind::Group { .. } | ShapeKind::Connector { .. })
}

/// The groups that hold shape `id`, outermost first (empty for a shape on the slide itself).
fn groups_of(st: &crate::DocState, id: ShapeId) -> Vec<&Shape> {
    fn find<'a>(list: &'a [Shape], id: ShapeId, path: &mut Vec<&'a Shape>) -> bool {
        for sh in list {
            if sh.id == id {
                return true;
            }
            if let ShapeKind::Group { children, .. } = &sh.kind {
                path.push(sh);
                if find(children, id, path) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }
    let mut path = Vec::new();
    find(st.shapes(), id, &mut path);
    path
}

/// Where shape `sh` is on the slide: a group's member through its groups.
fn slide_frame(st: &crate::DocState, sh: &Shape) -> Xfrm {
    let groups = groups_of(st, sh.id);
    if groups.is_empty() {
        return xfrm_of(&st.doc, &st.selection, sh);
    }
    let mut f = sh.xfrm.unwrap_or_default();
    for g in groups.iter().rev() {
        if let (ShapeKind::Group { child, .. }, Some(gx)) = (&g.kind, g.xfrm) {
            f = super::arrange::child_to_parent(&gx, child, &f);
        }
    }
    f
}

/// Every shape on the slide being edited, groups' members too.
fn all_shapes(st: &crate::DocState) -> Vec<&Shape> {
    fn walk<'a>(list: &'a [Shape], out: &mut Vec<&'a Shape>) {
        for sh in list {
            out.push(sh);
            if let ShapeKind::Group { children, .. } = &sh.kind {
                walk(children, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(st.shapes(), &mut out);
    out
}

fn describe(s: &mut Session, p: &Value) -> Result<Value> {
    one_form("drawing.describe", p)?;
    let st = s.doc()?;
    let named = object_ids(st, p).map_err(|e| fail("drawing.describe", e))?;
    let ids: Vec<ShapeId> = match named {
        Some(ids) => ids,
        None if !st.selection.shapes.is_empty() => st.selection.shapes.clone(),
        None => st
            .shapes()
            .iter()
            .filter(|sh| is_drawing(sh) || matches!(sh.kind, ShapeKind::Table(_) | ShapeKind::Picture { .. }))
            .map(|sh| sh.id)
            .collect(),
    };
    let mut objects = Vec::new();
    let mut described = Vec::new();
    for id in ids {
        let sh = st.shape(id).ok_or_else(|| fail("drawing.describe", missing(st, &object_id(st, id))))?;
        if is_drawing(sh) {
            let object = to_drawing(st, sh);
            described.push(json!(object));
            objects.push(object);
        } else if let ShapeKind::Table(table) = &sh.kind {
            described.push(json!({ "id": object_id(st, id), "kind": "table", "frame": slide_frame(st, sh), "table": table_of(table) }));
        } else if let ShapeKind::Picture { fill } = &sh.kind {
            let picture =
                dm::PictureSpec { path: None, media: Some(fill.media.clone()), description: Some(sh.alt_text.clone()).filter(|t| !t.is_empty()) };
            described.push(json!({ "id": object_id(st, id), "kind": "picture", "frame": slide_frame(st, sh), "picture": picture }));
        }
    }
    let mut out = json!({ "objects": described });
    if objects.len() > 1 {
        out["selection"] = dm::describe_many(&objects);
    }
    Ok(out)
}

/// The answer of a `drawing.describe` whose shapes are on several slides, from the answers of
/// one call per slide (`parts`, each `{objects, selection?}`): their objects in the order `order`
/// gives (for each answer's objects in turn, the place among all the ids named), and the
/// `selection` of the drawing objects among them when there are more than one, as one call
/// answers it. Reading is harmless, so describing shapes of several slides is one call.
pub fn merge_described(parts: Vec<Value>, order: &[Vec<usize>]) -> Value {
    let mut placed: Vec<(usize, Value)> = Vec::new();
    for (k, part) in parts.into_iter().enumerate() {
        let objects = match part {
            Value::Object(mut map) => map.remove("objects").and_then(|v| if let Value::Array(a) = v { Some(a) } else { None }).unwrap_or_default(),
            _ => Vec::new(),
        };
        for (j, object) in objects.into_iter().enumerate() {
            let at = order.get(k).and_then(|places| places.get(j)).copied().unwrap_or(usize::MAX);
            placed.push((at, object));
        }
    }
    placed.sort_by_key(|(at, _)| *at);
    let described: Vec<Value> = placed.into_iter().map(|(_, object)| object).collect();
    let drawings: Vec<DrawingObject> = described
        .iter()
        .filter(|o| !matches!(o.get("kind").and_then(Value::as_str), Some("table" | "picture")))
        .filter_map(|o| serde_json::from_value(o.clone()).ok())
        .collect();
    let mut out = json!({ "objects": described });
    if drawings.len() > 1 {
        out["selection"] = dm::describe_many(&drawings);
    }
    out
}

/// A table, described as the shared table object (`office.Table`, what `drawing.insert {kind:
/// "table"}` takes): each row's cell texts (`cells`), the column `widths` and row `heights` in
/// points, the `style`, the six style options, and the cells whose own fill is set (`fills`, each
/// `{cell: {row, column}, fill}`).
fn table_of(t: &kition_slide_model::Table) -> Value {
    let fills = t
        .rows
        .iter()
        .enumerate()
        .flat_map(|(r, row)| row.cells.iter().enumerate().map(move |(c, cell)| (r, c, cell)))
        .filter_map(|(row, column, cell)| {
            let fill = cell.fill.as_ref().and_then(|fill| dm::Fill::try_from(fill).ok())?;
            Some(kition_office_core::table::CellFill { cell: kition_office_core::table::CellAt { row, column }, fill })
        })
        .collect();
    json!(kition_office_core::table::TableSpec {
        cells: t.rows.iter().map(|row| row.cells.iter().map(|cell| cell.text.text()).collect()).collect(),
        widths: t.cols.clone(),
        heights: t.rows.iter().map(|row| row.height).collect(),
        style: Some(t.style.clone()),
        header_row: t.header_row,
        total_row: t.total_row,
        banded_rows: t.band_row,
        banded_columns: t.band_col,
        first_column: t.first_col,
        last_column: t.last_col,
        fills,
        text_size: table_text_of(t),
    })
}

/// The size every cell's text is set in, when they share one (`textSize`).
fn table_text_of(t: &kition_slide_model::Table) -> Option<f64> {
    let mut sizes =
        t.rows.iter().flat_map(|row| &row.cells).flat_map(|cell| &cell.text.paragraphs).flat_map(|p| &p.runs).map(|run| run.props.font_size);
    let first = sizes.next()??;
    sizes.all(|size| size == Some(first)).then_some(first)
}

/// `drawing.insert {kind: "table", frame?, table}`: the table `drawing.describe` reads, made in one
/// step. Without `widths` or `heights` the frame (else the default box of a new table) is shared
/// out evenly; with them and no frame, the table is as large as they add up to.
fn insert_table(s: &mut Session, o: &DrawingObject, frame: Option<kition_slide_model::Xfrm>) -> Result<Value> {
    const CMD: &str = "drawing.insert";
    let spec = o.table.as_ref().ok_or_else(|| bad(CMD, "a table is inserted with `table: {cells, …}`"))?;
    let (rows, columns) = spec.size();
    let size = s.doc()?.doc.slide_size;
    let width = if spec.widths.is_empty() { size.width * 0.8 } else { spec.widths.iter().sum() };
    let height = if spec.heights.is_empty() { 40.0 * rows as f64 } else { spec.heights.iter().sum() };
    let rect =
        frame.unwrap_or_else(|| kition_slide_model::Xfrm::new((size.width - width) / 2.0, (size.height - height).max(0.0) / 2.0, width, height));
    let mut t = kition_slide_model::Table::new(rows, columns, rect.width, rect.height / rows as f64);
    let widths = if spec.widths.is_empty() { vec![rect.width / columns as f64; columns] } else { spec.widths.clone() };
    let heights = if spec.heights.is_empty() { vec![rect.height / rows as f64; rows] } else { spec.heights.clone() };
    let cells = spec.cells.iter().map(|row| row.iter().map(|text| super::table::lines(CMD, text)).collect()).collect::<Result<Vec<Vec<_>>>>()?;
    // `textSize` given, else the size that reads at slide scale and fits the frame.
    let size = match spec.text_size {
        Some(size) => size,
        None => table_text_size(&cells, &widths, &heights, s.doc()?.doc.slide_size.height),
    };
    for (r, row) in cells.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            if let Some(cell) = t.cell_mut(r, c) {
                let mut body = TextBody::plain(text);
                // In the theme's body font, as the slide's other text is.
                for paragraph in &mut body.paragraphs {
                    for props in paragraph.runs.iter_mut().map(|run| &mut run.props).chain([&mut paragraph.end_props]) {
                        props.font_size = Some(size);
                        props.font_family = Some("+mn-lt".into());
                        props.font_family_east_asian = Some("+mn-ea".into());
                    }
                }
                cell.text = body;
            }
        }
    }
    if !spec.widths.is_empty() {
        t.cols.clone_from(&spec.widths);
    }
    for (row, height) in t.rows.iter_mut().zip(&spec.heights) {
        row.height = *height;
    }
    if let Some(style) = &spec.style {
        t.style.clone_from(style);
    }
    (t.header_row, t.total_row, t.band_row, t.band_col, t.first_col, t.last_col) =
        (spec.header_row, spec.total_row, spec.banded_rows, spec.banded_columns, spec.first_column, spec.last_column);
    for fill in &spec.fills {
        let stored = Fill::try_from(&fill.fill).map_err(|e| fail(CMD, invalid(e)))?;
        if let Some(cell) = t.cell_mut(fill.cell.row, fill.cell.column) {
            cell.fill = Some(stored);
        }
    }
    let shape = Shape { xfrm: Some(rect), kind: ShapeKind::Table(t), ..Default::default() };
    let id = insert::add_shape(s, shape, true)?;
    Ok(json!({ "id": id.0.to_string() }))
}

/// The text size of a new table's cells, in points: the largest from 18 pt (the body size slides
/// are read at) down to the size the design check calls small (2.6% of the slide's height) at which
/// each column's longest word and each row's lines, wrapped, fit their cell with the cell's insets,
/// or a point or two under it when that alone keeps every word whole.
/// A word's width is estimated: 0.6 em a Latin character, 1 em a CJK one (which breaks anywhere).
fn table_text_size(cells: &[Vec<std::borrow::Cow<'_, str>>], widths: &[f64], heights: &[f64], slide_height: f64) -> f64 {
    const INSETS_WIDE: f64 = 14.4;
    const INSETS_HIGH: f64 = 7.2;
    let wide = |c: char| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF);
    let em = |c: char| if wide(c) { 1.0 } else { 0.6 };
    // The widest unbreakable piece of a line and its whole width, in ems.
    let measure = |text: &str| {
        let (mut longest, mut word, mut total) = (0.0_f64, 0.0_f64, 0.0_f64);
        for c in text.chars() {
            total += em(c);
            if c.is_whitespace() || wide(c) {
                longest = longest.max(word).max(if wide(c) { 1.0 } else { 0.0 });
                word = 0.0;
            } else {
                word += em(c);
            }
        }
        (longest.max(word), total)
    };
    let measured: Vec<Vec<Vec<(f64, f64)>>> =
        cells.iter().map(|row| row.iter().map(|text| text.split(['\n', '\u{b}']).map(measure).collect()).collect()).collect();
    let floor = (slide_height * crate::design::MIN_SHARE).round().max(8.0);
    let fits = |size: f64| {
        measured.iter().zip(heights).all(|(row, height)| {
            let lines = row
                .iter()
                .zip(widths)
                .map(|(text, width)| {
                    let room = (width - INSETS_WIDE).max(1.0);
                    let wrapped = |(longest, total): &(f64, f64)| {
                        if longest * size > room { f64::INFINITY } else { (total * size / room).ceil().max(1.0) }
                    };
                    text.iter().map(wrapped).sum::<f64>()
                })
                .fold(1.0_f64, f64::max);
            lines * size * 1.2 + INSETS_HIGH <= *height
        })
    };
    let mut size = 18.0_f64.max(floor);
    while size > floor && !fits(size) {
        size -= 1.0;
    }
    // A word that breaks at that size is worse than text a point or two smaller.
    for smaller in [floor - 1.0, floor - 2.0] {
        if fits(size) {
            break;
        }
        if fits(smaller) {
            size = smaller;
        }
    }
    size
}

/// `drawing.insert {kind: "picture", frame?, picture: {path, description?}}`: the picture of an
/// image file in the workspace, its alternative text `description` (left out: none, which
/// `slide_check` reports).
/// The document keeps one copy of the same bytes, so a picture described (`picture.media`) and
/// inserted again from its file is the same media.
fn insert_picture(s: &mut Session, o: &DrawingObject, frame: Option<kition_slide_model::Xfrm>) -> Result<Value> {
    const CMD: &str = "drawing.insert";
    let picture = o.picture.as_ref().ok_or_else(|| bad(CMD, "a picture is inserted with `picture: {path}`"))?;
    // Its image from a file in the workspace (`path`), or one the document holds (`media`, as
    // drawing.describe reads it); the shared parser takes exactly one.
    let id = match (picture.path.as_deref(), picture.media.as_deref()) {
        (Some(path), _) => insert::picture_shape(s, path, frame, picture.description.as_deref())?,
        (None, Some(media)) => insert::picture_of_media(s, media, frame, picture.description.as_deref())?,
        (None, None) => {
            return Err(bad(
                CMD,
                "a picture is inserted with `picture: {path}` (a file in the workspace) or `{media}` (as drawing.describe reads it)",
            ));
        }
    };
    Ok(json!({ "id": id.0.to_string() }))
}

/// The members each object a drawing command takes may hold, by where it is given (KHP K12): a
/// member not named here is refused naming it and the ones there are, never dropped.
const CHART_MEMBERS: &[&str] = &["kind", "grouping", "title", "categories", "series", "legend", "labels", "text", "axes"];
const AXIS_MEMBERS: &[&str] = &["id", "kind", "position", "hidden", "min", "max", "major", "numberFormat", "majorGridlines", "title"];
const SERIES_LOOK: &[&str] = &["color", "lineWidth", "marker", "smooth", "trendline", "errorBars", "secondary", "kind", "grouping", "points"];
/// A text object, a paragraph and a run as the drawing commands take them (and drawing.describe
/// reads them): the shared description's members, not the stored text's, which hold more.
pub const TEXT_MEMBERS: &[&str] = &kition_office_core::model::TEXT_BODY_MEMBERS;
pub const PARAGRAPH_MEMBERS: &[&str] = &kition_office_core::model::PARAGRAPH_MEMBERS;
pub const RUN_MEMBERS: &[&str] = &kition_office_core::model::RUN_MEMBERS;
/// Where a scatter chart's X values are, for the refusal of a series' `xValues`.
const SCATTER_X: &str = "a scatter chart's X values are the chart's `categories`, one number per value (`categories: [\"0.5\", \"2\", \"7.25\"]`), shared by its series and drawn on its horizontal value axis, as drawing.describe reads them";

/// A fill and a stroke as the drawing commands take them (and drawing.describe reads them): the
/// members their parameters list, member for member (`fill?: {color?, gradient?, …}`), never the
/// stored `office.Fill` and `office.Stroke`, which hold more than a command writes.
pub const FILL_MEMBERS: &[&str] = &["color", "gradient", "pattern", "background", "none"];
pub const GRADIENT_MEMBERS: &[&str] = &["stops", "angle", "path"];
pub const STROKE_MEMBERS: &[&str] = &["color", "width", "dash", "cap", "join", "head", "tail", "none"];

/// `value` (given as `at`), when it is an object, holds only `allowed` members.
fn members_of(cmd: &str, at: &str, value: Option<&Value>, allowed: &[&str]) -> Result<()> {
    let Some(Value::Object(map)) = value else { return Ok(()) };
    if let Some(unknown) = map.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(bad(cmd, format!("`{at}` has no member `{unknown}`: its members are {}", allowed.join(", "))));
    }
    Ok(())
}

/// Each value is written one way, the way `drawing.describe` reads it (owner, 2026-12-09): `text`
/// is the text object (never a string), `insets` the named sides, a series' look is in its
/// `series[]` entry (never `seriesFormat`), and objects are named by `ids` (a list) or, where a
/// command takes one object, by `id`.
fn one_form(cmd: &str, p: &Value) -> Result<()> {
    if let Some(Value::String(text)) = p.get("text") {
        let example = json!({ "paragraphs": [{ "runs": [{ "text": text }] }] });
        return Err(bad(cmd, format!("`text` is the text object drawing.describe reads, not a string: {example}")));
    }
    if p.get("seriesFormat").is_some() || p.get("chart").and_then(|chart| chart.get("seriesFormat")).is_some() {
        return Err(bad(
            cmd,
            "`seriesFormat` is not a member: a series' look (`color`, `lineWidth`, `marker`, `smooth`, `trendline`, `errorBars`, `secondary`, `kind`) is written in its `series[]` entry, as drawing.describe reads it",
        ));
    }
    if p.get("id").is_some() {
        return Err(bad(cmd, "names its objects by `ids`, a list (`ids: [\"shape:…\"]`), not `id`"));
    }
    Ok(())
}

/// `drawing.chart`'s series as the shared chart change takes them: the look members of each
/// `series[]` entry go to `seriesFormat` (by the series' position), as `drawing.insert` and
/// `drawing.describe` write them in the entry.
fn series_looks(p: &mut Value) {
    let mut looks = Vec::new();
    for (index, series) in p.get_mut("series").and_then(Value::as_array_mut).into_iter().flatten().enumerate() {
        let Some(series) = series.as_object_mut() else { continue };
        let mut look = serde_json::Map::new();
        for member in SERIES_LOOK.iter().filter(|member| **member != "color") {
            if let Some(value) = series.remove(*member) {
                look.insert((*member).to_owned(), value);
            }
        }
        if !look.is_empty() {
            look.insert("index".into(), json!(index));
            looks.push(Value::Object(look));
        }
    }
    if !looks.is_empty() {
        p["seriesFormat"] = Value::Array(looks);
    }
}

/// Every member of `p`'s `chart`, `geometry`, `fill`, `stroke`, `text` and `effects` (and of
/// `drawing.chart`'s own parameters) is one the command takes.
fn known_members(cmd: &str, p: &Value) -> Result<()> {
    let chart = if cmd == "drawing.chart" { Some(p) } else { p.get("chart") };
    let at = |name: &str| if cmd == "drawing.chart" { name.to_owned() } else { format!("chart.{name}") };
    // `drawing.chart`'s own members the shared chart change refuses itself, saying where a member
    // that moved now is.
    if cmd != "drawing.chart" {
        members_of(cmd, "chart", chart, CHART_MEMBERS)?;
        for (i, axis) in chart.and_then(|c| c.get("axes")).and_then(Value::as_array).into_iter().flatten().enumerate() {
            members_of(cmd, &format!("chart.axes[{i}]"), Some(axis), AXIS_MEMBERS)?;
        }
    }
    if let Some(chart) = chart {
        if let Some(Value::Bool(_)) = chart.get("legend") {
            return Err(bad(cmd, format!("`{}` is top, bottom, left, right or topRight, or null for no legend", at("legend"))));
        }
        let series_members: Vec<&str> = ["name", "values"].iter().chain(SERIES_LOOK).copied().collect();
        for (i, series) in chart.get("series").and_then(Value::as_array).into_iter().flatten().enumerate() {
            if series.get("xValues").is_some() {
                return Err(bad(cmd, format!("`{}[{i}]` has no member `xValues`: {SCATTER_X}", at("series"))));
            }
            members_of(cmd, &format!("{}[{i}]", at("series")), Some(series), &series_members)?;
        }
        let format_members: Vec<&str> = ["index"].iter().chain(SERIES_LOOK).copied().collect();
        for (i, look) in chart.get("seriesFormat").and_then(Value::as_array).into_iter().flatten().enumerate() {
            members_of(cmd, &format!("{}[{i}]", at("seriesFormat")), Some(look), &format_members)?;
        }
    }
    members_of(cmd, "geometry", p.get("geometry"), &["preset", "adjust", "paths"])?;
    members_of(cmd, "fill", p.get("fill"), FILL_MEMBERS)?;
    members_of(cmd, "fill.gradient", p.get("fill").and_then(|fill| fill.get("gradient")), GRADIENT_MEMBERS)?;
    members_of(cmd, "stroke", p.get("stroke"), STROKE_MEMBERS)?;
    members_of(cmd, "effects", p.get("effects"), &["shadow", "glow", "softEdge", "reflection"])?;
    let effects = p.get("effects");
    members_of(cmd, "effects.shadow", effects.and_then(|e| e.get("shadow")), &["color", "blur", "distance", "angle"])?;
    members_of(cmd, "effects.glow", effects.and_then(|e| e.get("glow")), &["color", "size"])?;
    // A chart's `text` is the marks all of its text takes (office.Chart.TextMarks); an object's is
    // its text body.
    members_of(cmd, &at("text"), chart.and_then(|chart| chart.get("text")), &kition_office_core::chart::CHART_TEXT_MEMBERS)?;
    if cmd == "drawing.chart" {
        return Ok(());
    }
    members_of(cmd, "text", p.get("text"), TEXT_MEMBERS)?;
    for (i, paragraph) in p.get("text").and_then(|t| t.get("paragraphs")).and_then(Value::as_array).into_iter().flatten().enumerate() {
        members_of(cmd, &format!("text.paragraphs[{i}]"), Some(paragraph), PARAGRAPH_MEMBERS)?;
    }
    Ok(())
}

fn insert(s: &mut Session, p: &Value) -> Result<Value> {
    one_form("drawing.insert", p)?;
    known_members("drawing.insert", p)?;
    let DrawingOp::Insert(o) = DrawingOp::parse("drawing.insert", p).map_err(|e| fail("drawing.insert", e))? else {
        return Err(bad("drawing.insert", "not an insert"));
    };
    let mut o = *o;
    let frame = p.get("frame").is_some().then_some(o.frame);
    if o.placement.kind != dm::PlacementKind::Slide {
        return Err(fail("drawing.insert", DrawingError::unsupported("placement.kind", "objects on a slide are placed on the slide")));
    }
    match o.kind {
        dm::ObjectKind::Table => return insert_table(s, &o, frame),
        dm::ObjectKind::Picture => return insert_picture(s, &o, frame),
        _ => {}
    }
    // A chart described without `title` or `legend` has none (drawing.describe leaves them out
    // then), so one inserted from those members has none either, not a sample title and legend.
    if let (Some(spec), Some(given)) = (o.chart.as_mut(), p.get("chart")) {
        if given.get("title").is_none() {
            spec.title = None;
        }
        if given.get("legend").is_none() {
            spec.legend = None;
        }
    }
    if p.get("frame").is_none() {
        let size = s.doc()?.doc.slide_size;
        o.frame = match o.kind {
            // As `chart.insert` places one.
            dm::ObjectKind::Chart => Xfrm::new(size.width * 0.15, size.height * 0.15, size.width * 0.7, size.height * 0.7),
            dm::ObjectKind::TextBox => Xfrm::new((size.width - 216.0) / 2.0, (size.height - 36.0) / 2.0, 216.0, 36.0),
            dm::ObjectKind::Shape | dm::ObjectKind::Ink | dm::ObjectKind::Group | dm::ObjectKind::Table | dm::ObjectKind::Picture => {
                Xfrm::new((size.width - 144.0) / 2.0, (size.height - 144.0) / 2.0, 144.0, 144.0)
            }
        };
    }
    if o.kind == dm::ObjectKind::Ink {
        return Err(fail("drawing.insert", DrawingError::unsupported("kind", "ink is drawn with drawing.ink")));
    }
    if let Some(spec) = o.chart.as_ref().filter(|_| o.kind == dm::ObjectKind::Chart) {
        kition_office_core::ops::check_frame(&o.frame).map_err(|e| fail("drawing.insert", e))?;
        // Its text reads at slide scale: the size under which the design check calls slide text
        // small (2.6% of the slide's height, 14 pt on a 540 pt slide).
        let text_size = (s.doc()?.doc.slide_size.height * crate::design::MIN_SHARE).round().max(10.0);
        let chart = kition_slide_model::chart::new_chart(spec, text_size).map_err(|e| fail("drawing.insert", e))?;
        let id = insert::add_shape(s, Shape { xfrm: Some(o.frame), kind: ShapeKind::Chart(Box::new(chart)), ..Default::default() }, true)?;
        return Ok(json!({ "id": id.0.to_string() }));
    }
    let mut shape = Shape { xfrm: Some(o.frame), text_box: o.kind == dm::ObjectKind::TextBox, ..Default::default() };
    // A text box has no fill of its own unless `fill` gives one (none included), so it reads back
    // as it was described: without `fill`.
    if !shape.text_box {
        // A shape looks as `shape.insert` makes it: the theme's accent style, text centred.
        let line_like = matches!(&o.geometry, dm::Geometry::Preset { preset, .. } if kition_slide_geom::preset::is_line_like(preset));
        shape.style = Some(if line_like {
            kition_slide_model::style::line_style(SchemeSlot::Accent1)
        } else {
            kition_slide_model::style::accent_style(SchemeSlot::Accent1)
        });
        if !line_like {
            let mut body = TextBody { paragraphs: vec![], ..Default::default() };
            body.vertical_align = Some(VerticalAlign::Center);
            shape.text = Some(body);
        }
    }
    write_back(&mut shape, &DrawingObject { text: None, ..Default::default() }, &o).map_err(|e| fail("drawing.insert", e))?;
    // The text's fit is stored as given (none when left out), as drawing.describe reads it: left
    // unset, a text box would resize to its text without the box ever being fitted.
    if let (Some(body), Some(given)) = (shape.text.as_mut(), o.text.as_ref()) {
        body.autofit = Some(given.autofit);
    }
    if !shape.text_box
        && let Some(t) = shape.text.as_mut()
    {
        for para in t.paragraphs.iter_mut().filter(|p| p.props.align.is_none()) {
            para.props.align = Some(Align::Center);
        }
    }
    let id = insert::add_shape(s, shape, true)?;
    // A box whose text resizes it (`autofit: {kind: "resize"}`) is fitted to its text.
    text::fit_text_box(s, id)?;
    Ok(json!({ "id": id.0.to_string() }))
}

fn apply(s: &mut Session, cmd: &str, p: &Value) -> Result<Value> {
    one_form(cmd, p)?;
    known_members(cmd, p)?;
    let looks;
    let p = if cmd == "drawing.chart" {
        let mut moved = p.clone();
        series_looks(&mut moved);
        looks = moved;
        &looks
    } else {
        p
    };
    let mut op = DrawingOp::parse(cmd, p).map_err(|e| fail(cmd, e))?;
    let st = s.doc()?;
    // Absolute frames match the drawing object's id, independent of the input address spelling.
    if let DrawingOp::Transform(FrameChange::Set(frames)) = &mut op {
        for (address, _) in frames {
            let local = local_id(st, address).ok_or_else(|| fail(cmd, missing(st, address)))?;
            *address = object_id(st, local);
        }
    }
    // So does a frame given in part (`{width, height}`): its members are set, the others kept.
    if let DrawingOp::Transform(FrameChange::Members(address, _)) = &mut op {
        let local = local_id(st, address).ok_or_else(|| fail(cmd, missing(st, address)))?;
        *address = object_id(st, local);
    }
    let ids: Vec<ShapeId> = op.ids().iter().map(|id| local_id(st, id).ok_or_else(|| fail(cmd, missing(st, id)))).collect::<Result<_>>()?;
    // Deleting takes any object on the slide: tables, pictures, media and groups as well.
    if let DrawingOp::Delete(_) = op {
        for id in &ids {
            st.shape(*id).ok_or_else(|| fail(cmd, missing(st, &object_id(st, *id))))?;
        }
        return s.execute("edit.delete", &json!({ "ids": ids }));
    }
    // A frame change moves any object on the slide (a picture, a table, a media clip as well),
    // a group's member too: its new frame is written in its group's space, and the groups holding
    // it are fitted to their members, as `shape.setFrame` does.
    let transform = matches!(op, DrawingOp::Transform(_));
    let mut changes = Vec::new();
    for id in &ids {
        let sh = st.shape(*id).ok_or_else(|| fail(cmd, missing(st, &object_id(st, *id))))?;
        if transform && matches!(sh.kind, ShapeKind::Ink { .. }) {
            return Err(fail(cmd, DrawingError::unsupported("kind", "ink is drawn with drawing.ink and erased with drawing.erase")));
        }
        // A picture's alternative text is `drawing.format`'s (`picture: {description}`).
        let picture = match &sh.kind {
            ShapeKind::Picture { fill } if cmd == "drawing.format" => Some(dm::PictureSpec {
                path: None,
                media: Some(fill.media.clone()),
                description: Some(sh.alt_text.clone()).filter(|t| !t.is_empty()),
            }),
            _ => None,
        };
        if cmd == "drawing.text" && matches!(sh.kind, ShapeKind::Table(_)) {
            return Err(bad(
                cmd,
                "a table's text is its cells': drawing.text {ids: [the table], cells: [[string]]} for the words of all of them, or {ids: [the table], cell: {row, column} (each counted from 0), text} for one",
            ));
        }
        if !is_drawing(sh) && !transform && picture.is_none() {
            return Err(fail(cmd, DrawingError::unsupported("kind", format!("shape {} is not a shape, text box, or chart", object_id(st, *id)))));
        }
        let before = if is_drawing(sh) {
            to_drawing(st, sh)
        } else {
            DrawingObject { id: object_id(st, *id), frame: slide_frame(st, sh), picture: picture.clone(), ..Default::default() }
        };
        let mut after = before.clone();
        op.apply(&mut after).map_err(|e| fail(cmd, e))?;
        if picture.is_some() && (DrawingObject { picture: after.picture.clone(), ..before.clone() }) != after {
            return Err(fail(
                cmd,
                DrawingError::unsupported(
                    "kind",
                    "a picture's `drawing.format` changes its `picture.description`; its image is a new picture's drawing.insert",
                ),
            ));
        }
        changes.push((*id, before, after));
    }
    // A connector's glued ends (`drawing.reconnect`), by this KDM state's shape ids.
    let mut ends = Vec::new();
    for (id, before, after) in &changes {
        if after.connection == before.connection {
            continue;
        }
        let end = |e: &Option<kition_office_core::connect::End>| -> Result<Option<kition_slide_model::Connection>> {
            let Some(e) = e else { return Ok(None) };
            let local = local_id(st, &e.id).filter(|l| l != id).ok_or_else(|| fail(cmd, missing(st, &e.id)))?;
            Ok(Some(kition_slide_model::Connection::new(local, u32::try_from(e.site).unwrap_or(0))))
        };
        let c = after.connection.clone().unwrap_or_default();
        ends.push((*id, end(&c.start)?, end(&c.end)?));
    }
    // One transaction for every object (DR13): all or nothing.
    let frames: Vec<Value> = changes.iter().map(|(_, _, a)| json!(a.frame)).collect();
    s.edit(|doc, sel| {
        // A frame on the slide, as the shape stores it: in its group's space for a group member.
        let stored: Vec<Option<kition_slide_model::Xfrm>> = changes
            .iter()
            .map(|(id, before, after)| (after.frame != before.frame).then(|| super::stored_xfrm_of(doc, sel, *id, after.frame)))
            .collect();
        let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad(cmd, "no slide"))?;
        for ((id, before, after), stored) in changes.iter().zip(stored) {
            let sh = kition_slide_model::find_shape_mut(list, *id).ok_or_else(|| bad(cmd, "the shape disappeared"))?;
            if let Some(frame) = stored {
                kition_office_core::ops::check_frame(&after.frame).map_err(|e| fail(cmd, e))?;
                sh.xfrm = Some(frame);
            }
            if !is_drawing(sh) {
                if matches!(sh.kind, ShapeKind::Picture { .. })
                    && after.picture != before.picture
                    && let Some(picture) = &after.picture
                {
                    sh.alt_text = picture.description.clone().unwrap_or_default();
                }
                continue;
            }
            // The frame is written; the rest of the object as it was described.
            write_back(sh, &DrawingObject { frame: after.frame, ..before.clone() }, after).map_err(|e| fail(cmd, e))?;
            // A line glued at an end becomes a connector; its ends follow after every edit.
            if let Some((_, start, end)) = ends.iter().find(|(e, _, _)| e == id) {
                // One with text stays a line, its end moved to a point; to a shape it is refused.
                if !crate::connect::join(sh, *start, *end) && (start.is_some() || end.is_some()) {
                    return Err(bad(cmd, crate::connect::LINE_HAS_TEXT));
                }
            }
        }
        Ok(())
    })?;
    if matches!(op, DrawingOp::Text { .. }) {
        for (id, _, _) in &changes {
            let _ = text::fit_text_box(s, *id);
        }
    }
    Ok(json!({ "frames": frames }))
}

/// `drawing.text`: an object's text, or a table's: with `cells` the words of all of it, with `cell`
/// one cell's text.
fn set_text(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("cells").is_some() {
        one_form("drawing.text", p)?;
        let op = DrawingOp::parse("drawing.text", p).map_err(|e| fail("drawing.text", e))?;
        let DrawingOp::Cells { id, cells } = op else {
            return Err(bad("drawing.text", "`cells` is a table's texts, a row of strings for each of its rows"));
        };
        let st = s.doc()?;
        let table = local_id(st, &id).ok_or_else(|| fail("drawing.text", missing(st, &id)))?;
        return super::table::table_text(s, table, &id, &cells);
    }
    if p.get("cell").is_some() {
        // A table's cell: the shared operation's (its paragraphs, and its margins, vertical
        // alignment and text direction when `text` lays the text out).
        one_form("drawing.text", p)?;
        known_members("drawing.text", p)?;
        let op = DrawingOp::parse("drawing.text", p).map_err(|e| fail("drawing.text", e))?;
        let DrawingOp::Text { cell: Some(at), body, layout, paragraphs, .. } = op else {
            return Err(bad("drawing.text", "`cell` is {\"row\": r, \"column\": c}, each counted from 0"));
        };
        let ids = object_ids(s.doc()?, p).map_err(|e| fail("drawing.text", e))?.unwrap_or_default();
        let [id] = ids[..] else { return Err(bad("drawing.text", "`cell` is a cell of one table: `ids` names that table alone")) };
        return super::table::cell_text(s, id, at, &body, layout, paragraphs);
    }
    let answer = with_font_notes(apply(s, "drawing.text", p), p);
    let answer = with_fit(s, answer, Some(p));
    with_design(s, answer, p.get("ids").and_then(|ids| ids.get(0)))
}

/// `drawing.arrange` (`KitDrawing 1.4`, DR21): the objects move in the slide's stack, one
/// transaction. Members of a group move with their group.
fn arrange(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "drawing.arrange";
    let (named, order) = kition_office_core::arrange::Order::parse(p).map_err(|e| fail(CMD, e))?;
    let st = s.doc()?;
    let ids: Vec<ShapeId> = named.iter().map(|id| local_id(st, id).ok_or_else(|| fail(CMD, missing(st, id)))).collect::<Result<_>>()?;
    let stack: Vec<String> = st.shapes().iter().map(|sh| sh.id.0.to_string()).collect();
    let moved: Vec<String> = ids.iter().map(|id| id.0.to_string()).collect();
    if let Some((id, _)) = ids.iter().zip(&moved).find(|(_, m)| !stack.contains(m)) {
        return Err(fail(CMD, DrawingError::unsupported("ids", format!("object {} is in a group: arrange the group", object_id(st, *id)))));
    }
    let next = kition_office_core::arrange::arrange(&stack, &moved, order).map_err(|e| fail(CMD, e))?;
    if next == stack {
        return Ok(json!({}));
    }
    s.edit(|doc, sel| {
        let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad(CMD, "no slide"))?;
        let mut old: Vec<Shape> = std::mem::take(list);
        for id in &next {
            let i = old.iter().position(|sh| sh.id.0.to_string() == *id).ok_or_else(|| bad(CMD, "the shape disappeared"))?;
            list.push(old.remove(i));
        }
        Ok(())
    })?;
    Ok(json!({}))
}

/// `drawing.connect` (`KitDrawing 1.4`, DR25): a connector glued to two objects, Slide's
/// `shape.connect` (connectors follow their ends after every edit).
fn connect(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "drawing.connect";
    known_members(CMD, p)?;
    let c = kition_office_core::connect::Connect::parse(p).map_err(|e| fail(CMD, e))?;
    // The connector's line and effects, as drawing.format takes them: checked before it is made.
    let mut format = serde_json::Map::new();
    for key in ["stroke", "effects"] {
        if let Some(value) = p.get(key).filter(|v| !v.is_null()) {
            format.insert(key.into(), value.clone());
        }
    }
    if !format.is_empty() {
        let mut probe = Value::Object(format.clone());
        probe["ids"] = json!(["connector"]);
        DrawingOp::parse("drawing.format", &probe).map_err(|e| fail(CMD, e))?;
    }
    let st = s.doc()?;
    let from = local_id(st, &c.from).ok_or_else(|| fail(CMD, missing(st, &c.from)))?;
    let to = local_id(st, &c.to).ok_or_else(|| fail(CMD, missing(st, &c.to)))?;
    let mut params = json!({ "from": from.0, "to": to.0, "preset": c.preset });
    if let Some(i) = c.from_site {
        params["fromSite"] = json!(i);
    }
    if let Some(i) = c.to_site {
        params["toSite"] = json!(i);
    }
    let r = s.execute("shape.connect", &params)?;
    let id =
        r.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).map(ShapeId).ok_or_else(|| bad(CMD, "the connector was not made"))?;
    let object = object_id(s.doc()?, id);
    if !format.is_empty() {
        let mut params = Value::Object(format);
        params["ids"] = json!([object.clone()]);
        apply(s, "drawing.format", &params).map_err(|e| match e {
            crate::EngineError::BadParams { msg, .. } => bad(CMD, msg),
            other => other,
        })?;
    }
    Ok(json!({ "id": object }))
}

/// `drawing.group` (`KitDrawing 1.4`, DR22): one group of objects on the slide, where the topmost
/// was; Slide's Group.
fn group(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "drawing.group";
    let named = kition_office_core::arrange::group_ids(p, 2).map_err(|e| fail(CMD, e))?;
    let st = s.doc()?;
    let mut ids = Vec::new();
    for text in &named {
        let id = local_id(st, text).ok_or_else(|| fail(CMD, missing(st, text)))?;
        let top = st.shapes().iter().find(|sh| sh.id == id);
        match top {
            None => return Err(fail(CMD, DrawingError::unsupported("ids", format!("object {text} is in a group: ungroup it first")))),
            Some(sh) if !is_drawing(sh) => {
                return Err(fail(CMD, DrawingError::unsupported("kind", format!("object {text} is not a drawing object"))));
            }
            Some(_) => ids.push(id.0),
        }
    }
    let r = s.execute("arrange.group", &json!({ "ids": ids }))?;
    let gid =
        r.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).map(ShapeId).ok_or_else(|| bad(CMD, "the group was not made"))?;
    Ok(json!({ "id": object_id(s.doc()?, gid) }))
}

/// `drawing.ungroup` (DR22): the groups' members back in their place; Slide's Ungroup.
fn ungroup(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "drawing.ungroup";
    let named = kition_office_core::arrange::group_ids(p, 1).map_err(|e| fail(CMD, e))?;
    let st = s.doc()?;
    let mut ids = Vec::new();
    for text in &named {
        let id = local_id(st, text).ok_or_else(|| fail(CMD, missing(st, text)))?;
        if !st.shapes().iter().any(|sh| sh.id == id && matches!(sh.kind, ShapeKind::Group { .. })) {
            return Err(fail(CMD, DrawingError::unsupported("kind", format!("object {text} is not a group on the slide"))));
        }
        ids.push(id.0);
    }
    let r = s.execute("arrange.ungroup", &json!({ "ids": ids }))?;
    let members: Vec<ShapeId> = r
        .get("ids")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .filter_map(|n| u32::try_from(n).ok())
        .map(ShapeId)
        .collect();
    let st = s.doc()?;
    Ok(json!({ "ids": members.into_iter().map(|id| object_id(st, id)).collect::<Vec<_>>() }))
}

/// After a top-level `drawing.insert` was written to the KDM state: its result names the new shape
/// by its `KitDrawing 1.0` id (its KDM state object, which the write just made).
/// The answer, with what format.fontName says (fix 25) for every run font this machine lacks, so a font
/// set through KitDrawing text is said as one set through format.fontName is.
/// `answer` with `design`: what a designer would change about the object the command made (the
/// answer's `id`) or changed (`id`), on the slide being edited (see [`crate::design`]).
fn with_design(s: &Session, answer: Result<Value>, id: Option<&Value>) -> Result<Value> {
    let answer = answer?;
    let Ok(st) = s.doc() else { return Ok(answer) };
    let named = answer.get("id").or(id).and_then(|v| match v {
        Value::String(text) => local_id(st, text),
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()).and_then(|n| local_id(st, &n.to_string())),
        _ => None,
    });
    let Some(shape) = named else { return Ok(answer) };
    let advice = crate::design::shape_advice(&st.doc, st.selection.slide, shape);
    if advice.is_empty() {
        return Ok(answer);
    }
    let mut answer = match answer {
        Value::Object(map) => Value::Object(map),
        Value::Null => serde_json::json!({}),
        other => serde_json::json!({ "result": other }),
    };
    answer["design"] = Value::Array(advice);
    Ok(answer)
}

/// `answer` with `check`: what `slide_check` reports about the object the command made (the
/// answer's `id`) or the objects it changed (`p`'s `ids` or `id`) on the slide being edited, as
/// it reports them: its text past the slide's edge or not fitting its box, the object off or
/// partly off the slide ([`crate::fit`]).
fn with_fit(s: &Session, answer: Result<Value>, p: Option<&Value>) -> Result<Value> {
    let answer = answer?;
    let Ok(st) = s.doc() else { return Ok(answer) };
    if !matches!(st.selection.target, crate::Target::Slides) {
        return Ok(answer);
    }
    let named: Vec<&Value> = match (answer.get("id"), p) {
        (Some(id), _) => vec![id],
        (None, Some(p)) => match (p.get("ids"), p.get("id")) {
            (Some(Value::Array(ids)), _) => ids.iter().collect(),
            (None, Some(id)) => vec![id],
            _ => vec![],
        },
        (None, None) => vec![],
    };
    let Some(slide) = st.doc.slides.get(st.selection.slide) else { return Ok(answer) };
    let number = u32::try_from(st.selection.slide + 1).unwrap_or(u32::MAX);
    let mut found = Vec::new();
    for value in named {
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        let Some(shape) = local_id(st, &text).and_then(|id| slide.shapes.iter().find(|shape| shape.id == id)) else { continue };
        found.extend(crate::fit::findings(&st.doc, slide, number, shape).iter().map(crate::fit::Finding::to_json));
    }
    if found.is_empty() {
        return Ok(answer);
    }
    let mut answer = match answer {
        Value::Object(map) => Value::Object(map),
        Value::Null => serde_json::json!({}),
        other => serde_json::json!({ "result": other }),
    };
    answer["check"] = Value::Array(found);
    Ok(answer)
}

fn with_font_notes(answer: Result<Value>, p: &Value) -> Result<Value> {
    let answer = answer?;
    let mut families: Vec<&str> = Vec::new();
    // The paragraphs are given inside the text object (`text.paragraphs`).
    let paragraphs = p.get("text").and_then(|text| text.get("paragraphs"));
    for paragraph in paragraphs.and_then(Value::as_array).into_iter().flatten() {
        for run in paragraph.get("runs").and_then(Value::as_array).into_iter().flatten() {
            for key in ["fontFamily", "fontFamilyEastAsian", "fontFamilyComplexScript", "fontFamilySymbol"] {
                if let Some(font) = run.get(key).and_then(Value::as_str)
                    && !families.contains(&font)
                {
                    families.push(font);
                }
            }
        }
    }
    let notes: Vec<Value> = families.into_iter().filter_map(super::format::font_note).collect();
    if notes.is_empty() {
        return Ok(answer);
    }
    let mut answer = match answer {
        Value::Object(map) => Value::Object(map),
        Value::Null => serde_json::json!({}),
        other => serde_json::json!({ "result": other }),
    };
    answer["fonts"] = Value::Array(notes);
    Ok(answer)
}

pub(crate) fn insert_result(st: &crate::DocState, mut result: Value) -> Value {
    if let Some(id) = result.get("id").and_then(Value::as_str).and_then(|t| t.parse::<u32>().ok()) {
        result["id"] = Value::String(object_id(st, ShapeId(id)));
    }
    result
}

/// A Slide shape, described.
pub fn to_drawing(st: &crate::DocState, sh: &Shape) -> DrawingObject {
    if let ShapeKind::Group { children, .. } = &sh.kind {
        return DrawingObject {
            id: object_id(st, sh.id),
            kind: dm::ObjectKind::Group,
            frame: slide_frame(st, sh),
            members: Some(children.iter().filter(|c| is_drawing(c)).map(|c| object_id(st, c.id)).collect()),
            ..Default::default()
        };
    }
    if let ShapeKind::Ink { strokes } = &sh.kind {
        return DrawingObject {
            id: object_id(st, sh.id),
            kind: dm::ObjectKind::Ink,
            frame: slide_frame(st, sh),
            ink: Some(strokes.iter().map(super::ink::stroke_of).collect()),
            ..Default::default()
        };
    }
    let chart = match &sh.kind {
        ShapeKind::Chart(c) => Some(kition_slide_model::chart::spec_of(c)),
        _ => None,
    };
    DrawingObject {
        id: object_id(st, sh.id),
        kind: if chart.is_some() {
            dm::ObjectKind::Chart
        } else if sh.text_box {
            dm::ObjectKind::TextBox
        } else {
            dm::ObjectKind::Shape
        },
        chart,
        table: None,
        picture: None,
        frame: slide_frame(st, sh),
        placement: dm::Placement::default(),
        geometry: dm::Geometry::from(&sh.geom),
        fill: sh.own_fill().and_then(|f| dm::Fill::try_from(f).ok()),
        stroke: sh.own_line().and_then(stroke_of),
        text: sh.text.as_ref().map(text_of),
        ink: None,
        members: None,
        effects: effects_of(sh),
        connection: match &sh.kind {
            ShapeKind::Connector { start, end } => Some(kition_office_core::connect::Connection {
                start: start.map(|c| kition_office_core::connect::End { id: object_id(st, c.shape), site: c.site as usize }),
                end: end.map(|c| kition_office_core::connect::End { id: object_id(st, c.shape), site: c.site as usize }),
            }),
            _ => None,
        },
    }
}

/// A shape's own shadow and glow (DR24); those its style gives it are not its own.
fn effects_of(sh: &Shape) -> Option<dm::Effects> {
    let out = dm::Effects::try_from(sh.own_effects()?).ok()?;
    (!out.is_empty()).then_some(out)
}

/// A described value the stored form has no word for (an unknown theme slot, a dash that is not
/// a preset) is refused as invalid.
fn invalid(e: kition_office_core::stored::ConvertError) -> DrawingError {
    DrawingError::invalid(e.to_string())
}

/// Writes the members that differ between `before` and `after` into `sh`.
fn write_back(sh: &mut Shape, before: &DrawingObject, after: &DrawingObject) -> std::result::Result<(), DrawingError> {
    // The ink layer's strokes are in slide points: it is drawn on and erased, not moved or styled.
    if matches!(sh.kind, ShapeKind::Ink { .. }) && after != before {
        return Err(DrawingError::unsupported("kind", "ink is drawn with drawing.ink and erased with drawing.erase"));
    }
    // A group moves, resizes and turns with its members; its members keep their own looks.
    if matches!(sh.kind, ShapeKind::Group { .. }) && (DrawingObject { frame: before.frame, ..after.clone() }) != *before {
        return Err(DrawingError::unsupported("kind", "a group's members are formatted one by one"));
    }
    let look = |o: &DrawingObject| (o.geometry.clone(), o.fill.clone(), o.stroke.clone(), o.text.clone(), o.effects.clone());
    if sh.is_kept() && look(after) != look(before) {
        return Err(DrawingError::unsupported("kind", super::KEPT_LOOK));
    }
    if after.frame != before.frame || sh.xfrm.is_none() {
        kition_office_core::ops::check_frame(&after.frame)?;
        sh.xfrm = Some(after.frame);
    }
    if after.chart != before.chart
        && let (ShapeKind::Chart(c), Some(b), Some(a)) = (&mut sh.kind, &before.chart, &after.chart)
    {
        kition_slide_model::chart::apply_spec(c, b, a)?;
    }
    if matches!(sh.kind, ShapeKind::Chart(_)) {
        if after.geometry != before.geometry {
            return Err(DrawingError::unsupported("geometry", "a chart's frame is a rectangle"));
        }
        if after.text != before.text {
            return Err(DrawingError::unsupported("text", "a chart's text is its title and labels (drawing.chart)"));
        }
    }
    if after.geometry != before.geometry {
        sh.geom = Geom::from(&after.geometry);
    }
    if after.effects != before.effects {
        let (shadow, glow) = after.effects.as_ref().map_or((None, None), |e| (e.shadow.clone(), e.glow.clone()));
        let (soft_edge, reflection) = after.effects.as_ref().map_or((None, None), |e| (e.soft_edge, e.reflection.clone()));
        // Kept even when emptied: it overrides a shadow the shape's style would give it.
        let mut e = sh.own_effects().cloned().unwrap_or_default();
        if matches!(sh.kind, ShapeKind::Chart(_)) && (soft_edge.is_some() || reflection.is_some() || glow.is_some()) {
            return Err(DrawingError::unsupported("effects", "a chart takes an outer shadow only"));
        }
        e.soft_edge = soft_edge;
        e.reflection = reflection;
        e.shadow = shadow
            .map(|s| {
                let stored = kition_slide_model::style::Shadow::try_from(&s).map_err(invalid)?;
                Ok::<_, DrawingError>(kition_slide_model::style::Shadow {
                    align: Some(kition_slide_model::style::RectAlign::Center),
                    rotate_with_shape: false,
                    ..stored
                })
            })
            .transpose()?;
        e.glow = glow.map(|g| kition_slide_model::style::Glow::try_from(&g).map_err(invalid)).transpose()?;
        sh.set_effects(Some(e));
    }
    // A picture's alternative text (`drawing.format {picture: {description}}`).
    if after.picture != before.picture
        && let Some(picture) = &after.picture
    {
        sh.alt_text = picture.description.clone().unwrap_or_default();
    }
    if after.placement != before.placement && after.placement.kind != dm::PlacementKind::Slide {
        return Err(DrawingError::unsupported("placement.kind", "objects on a slide are placed on the slide"));
    }
    if after.fill != before.fill {
        let fill = match &after.fill {
            None => None,
            Some(dm::Fill::Other(kind)) => return Err(DrawingError::unsupported("fill", format!("a {kind} fill is set in the Format pane"))),
            Some(f) => Some(Fill::try_from(f).map_err(invalid)?),
        };
        sh.set_fill(fill);
    }
    if after.stroke != before.stroke
        && let Some(stroke) = &after.stroke
    {
        let mut line = sh.own_line().cloned().unwrap_or_default();
        if stroke.none {
            line.fill = Some(Fill::None);
        } else {
            if let Some(c) = &stroke.color {
                line.fill = Some(Fill::solid(kition_office_core::stored::stored_colour(c).map_err(invalid)?));
            } else if matches!(line.fill, Some(Fill::None)) {
                line.fill = None;
            }
            if stroke.width.is_some() {
                line.width = stroke.width;
            }
            if let Some(d) = &stroke.dash {
                let preset =
                    kition_slide_model::style::DashPreset::parse(d).ok_or_else(|| DrawingError::invalid(format!("`{d}` is not a preset dash")))?;
                line.dash = Some(kition_slide_model::style::Dash::Preset(preset));
            }
            // A cap, join and arrowheads given are written; left out, they stay.
            line.cap = stroke.cap.or(line.cap);
            line.join = stroke.join.or(line.join);
            if stroke.head.is_some() {
                line.head.clone_from(&stroke.head);
            }
            if stroke.tail.is_some() {
                line.tail.clone_from(&stroke.tail);
            }
        }
        sh.set_line(Some(line));
    }
    if after.text != before.text
        && let Some(t) = &after.text
    {
        if !matches!(sh.kind, ShapeKind::Shape) {
            let hint = if matches!(sh.kind, ShapeKind::Connector { .. }) {
                "a connector holds no text: put a text box beside it"
            } else {
                "only shapes and table cells hold text"
            };
            return Err(DrawingError::unsupported("text", hint));
        }
        sh.text = Some(text_back(sh.text.take().unwrap_or_default(), t)?);
    }
    Ok(())
}

/// A line as `drawing.describe` gives it: the shared description, with no width or dash for a
/// line that is not drawn.
fn stroke_of(l: &Line) -> Option<dm::Stroke> {
    let mut s = dm::Stroke::try_from(l).ok()?;
    if s.none {
        s.width = None;
        s.dash = None;
    }
    Some(s)
}

/// A text as `drawing.describe` reads it and `drawing.text` takes it.
pub(crate) fn text_of(t: &TextBody) -> dm::TextBody {
    let b = t;
    dm::TextBody {
        paragraphs: t
            .paragraphs
            .iter()
            .map(|p| dm::Paragraph {
                align: p.props.align,
                align_last: p.props.align_last,
                justify_by: p.props.justify_by,
                indent_left: p.props.margin_left,
                indent_right: p.props.margin_right,
                indent_first_line: p.props.indent,
                line_spacing: p.props.line_spacing,
                space_before: p.props.space_before,
                space_after: p.props.space_after,
                bullet: p.props.bullet.clone(),
                bullet_color: p.props.bullet_color.as_ref().and_then(|c| kition_office_core::stored::described_colour(c).ok()),
                bullet_size: p.props.bullet_size,
                right_to_left: p.props.rtl,
                level: (p.level > 0).then_some(p.level),
                runs: p
                    .runs
                    .iter()
                    .map(|r| {
                        // A theme font is `themeFont…` (its code is no family), for each script.
                        use kition_office_core::stored::split_theme_font;
                        let (font_family, theme_font) = split_theme_font(r.props.font_family.clone(), "lt");
                        let (font_family_east_asian, theme_font_east_asian) = split_theme_font(r.props.font_family_east_asian.clone(), "ea");
                        let (font_family_complex_script, theme_font_complex_script) =
                            split_theme_font(r.props.font_family_complex_script.clone(), "cs");
                        dm::Run {
                            text: r.text.clone(),
                            font_family,
                            font_family_east_asian,
                            font_family_complex_script,
                            theme_font,
                            theme_font_east_asian,
                            theme_font_complex_script,
                            font_size: r.props.font_size,
                            bold: r.props.bold,
                            italic: r.props.italic,
                            underline: r.props.underline,
                            color: match &r.props.fill {
                                Some(Fill::Solid(color)) => kition_office_core::stored::described_colour(color).ok(),
                                _ => None,
                            },
                            strikethrough: r.props.strikethrough,
                            baseline: r.props.baseline,
                            highlight: r.props.highlight.as_ref().and_then(|c| kition_office_core::stored::described_colour(c).ok()),
                            caps: r.props.caps,
                            spacing: r.props.spacing,
                            stroke: r.props.stroke.clone(),
                            effects: r.props.effects.clone(),
                            link: r.props.link.clone(),
                        }
                    })
                    .collect(),
            })
            .collect(),
        vertical_align: match b.vertical_align {
            Some(VerticalAlign::Center) => dm::VerticalAlign::Center,
            Some(VerticalAlign::Bottom) => dm::VerticalAlign::Bottom,
            _ => dm::VerticalAlign::Top,
        },
        insets: b.resolved_insets(),
        wrap: b.wrap.unwrap_or(true),
        autofit: b.autofit.unwrap_or_default(),
        warp: b.warp.clone().filter(|w| w.preset != "textPlain"),
        text_direction: b.direction.filter(|d| *d != kition_office_core::stored::TextDirection::Horizontal),
        columns: b.columns.filter(|c| *c > 1),
        column_spacing: b.column_spacing,
    }
}

/// `old` (a table cell's text) with `paragraphs`, written as `drawing.text` writes a shape's: a
/// run whose words stay keeps its look, and the body's own layout is left as it is (a cell's
/// layout is the cell's: its margins, vertical alignment and text direction).
pub(crate) fn cell_paragraphs(cmd: &str, old: TextBody, paragraphs: &[dm::Paragraph]) -> Result<TextBody> {
    let body = dm::TextBody { paragraphs: paragraphs.to_vec(), ..text_of(&old) };
    text_back(old, &body).map_err(|e| fail(cmd, e))
}

/// New text over an old body: each paragraph keeps the old paragraph's properties at its index
/// (bullets, spacing). A run whose text the old paragraph has in a run not yet matched keeps that
/// run's properties whole, those the shared text has no member for too (a highlight, a
/// strikethrough, caps, a baseline), so rewriting a shape's text to change one run loses nothing
/// of the others; a new run takes the properties of the old run in its place (else the old
/// paragraph's first run's) for whatever it leaves unset, so replacing the words keeps the look.
fn text_back(old: TextBody, t: &dm::TextBody) -> std::result::Result<TextBody, DrawingError> {
    let before = text_of(&old);
    let mut body = old.clone();
    if t.vertical_align != before.vertical_align {
        body.vertical_align = Some(match t.vertical_align {
            dm::VerticalAlign::Top => VerticalAlign::Top,
            dm::VerticalAlign::Center => VerticalAlign::Center,
            dm::VerticalAlign::Bottom => VerticalAlign::Bottom,
        });
    }
    if t.insets != before.insets {
        body.insets = t.insets.map(Some);
    }
    if t.wrap != before.wrap {
        body.wrap = Some(t.wrap);
    }
    if t.autofit != before.autofit {
        body.autofit = Some(t.autofit);
    }
    if t.warp != before.warp {
        body.warp.clone_from(&t.warp);
    }
    if t.text_direction != before.text_direction {
        body.direction = t.text_direction;
    }
    if t.columns != before.columns {
        body.columns = t.columns;
    }
    if t.column_spacing != before.column_spacing {
        body.column_spacing = t.column_spacing;
    }
    if t.paragraphs != before.paragraphs {
        let template = |i: usize| old.paragraphs.get(i).or(old.paragraphs.last()).cloned().unwrap_or_default();
        let mut paras = Vec::with_capacity(t.paragraphs.len());
        for (i, p) in t.paragraphs.iter().enumerate() {
            let base = template(i);
            let first = base.runs.first().map(|r| r.props.clone()).unwrap_or_else(|| base.end_props.clone());
            let mut para = Paragraph { level: base.level, props: base.props.clone(), runs: Vec::new(), end_props: base.end_props.clone() };
            // The three are written together, as they are inherited together.
            if p.align.is_some() {
                para.props.align = p.align;
                para.props.align_last = p.align_last;
                para.props.justify_by = p.justify_by;
            }
            // A member given is written; one left out keeps the old paragraph's (inherited).
            if p.indent_left.is_some() {
                para.props.margin_left = p.indent_left;
            }
            if p.indent_right.is_some() {
                para.props.margin_right = p.indent_right;
            }
            if p.indent_first_line.is_some() {
                para.props.indent = p.indent_first_line;
            }
            if p.line_spacing.is_some() {
                para.props.line_spacing.clone_from(&p.line_spacing);
            }
            if p.space_before.is_some() {
                para.props.space_before.clone_from(&p.space_before);
            }
            if p.space_after.is_some() {
                para.props.space_after.clone_from(&p.space_after);
            }
            if p.bullet.is_some() {
                para.props.bullet.clone_from(&p.bullet);
            }
            if let Some(c) = &p.bullet_color {
                para.props.bullet_color = Some(kition_office_core::stored::stored_colour(c).map_err(invalid)?);
            }
            if p.bullet_size.is_some() {
                para.props.bullet_size = p.bullet_size;
            }
            if p.right_to_left.is_some() {
                para.props.rtl = p.right_to_left;
            }
            if let Some(level) = p.level {
                para.level = level;
            }
            let mut matched = vec![false; base.runs.len()];
            for (j, r) in p.runs.iter().enumerate() {
                let kept = base.runs.iter().enumerate().position(|(k, old)| !matched[k] && old.text == r.text);
                let mut props: RunProps = match kept {
                    Some(k) => {
                        matched[k] = true;
                        base.runs[k].props.clone()
                    }
                    // Changed words take the look of the old run in their place (a phrase replaced
                    // inside a paragraph of several runs), else the paragraph's first run's.
                    None => {
                        base.runs.get(j).filter(|_| !matched.get(j).copied().unwrap_or(true)).map_or_else(|| first.clone(), |old| old.props.clone())
                    }
                };
                // A font family, or a theme font as stored (`themeFont`), held as its code; never both.
                let latin = kition_office_core::stored::join_theme_font(r.font_family.clone(), r.theme_font, "lt", "fontFamily")
                    .map_err(|e| invalid(kition_office_core::stored::ConvertError(e)))?;
                if let Some(font) = &r.font_family {
                    // An East Asian family is the run's East Asian font too (see format.fontName).
                    if !kition_slide_fonts::east_asian_substitutes(font).is_empty() {
                        props.font_family_east_asian = Some(font.clone());
                    }
                }
                if latin.is_some() {
                    props.font_family = latin;
                }
                // The East Asian and complex script fonts, each a family or a theme font as
                // stored; given, they are the run's (an East Asian family given as `fontFamily`
                // gives way to one given as `fontFamilyEastAsian`).
                use kition_office_core::stored::join_theme_font;
                let east_asian = join_theme_font(r.font_family_east_asian.clone(), r.theme_font_east_asian, "ea", "fontFamilyEastAsian")
                    .map_err(|e| invalid(kition_office_core::stored::ConvertError(e)))?;
                if east_asian.is_some() {
                    props.font_family_east_asian = east_asian;
                }
                let complex = join_theme_font(r.font_family_complex_script.clone(), r.theme_font_complex_script, "cs", "fontFamilyComplexScript")
                    .map_err(|e| invalid(kition_office_core::stored::ConvertError(e)))?;
                if complex.is_some() {
                    props.font_family_complex_script = complex;
                }
                if r.font_size.is_some() {
                    props.font_size = r.font_size;
                }
                if r.bold.is_some() {
                    props.bold = r.bold;
                }
                if r.italic.is_some() {
                    props.italic = r.italic;
                }
                if r.underline.is_some() {
                    props.underline = r.underline;
                }
                if let Some(c) = &r.color {
                    props.fill = Some(Fill::solid(kition_office_core::stored::stored_colour(c).map_err(invalid)?));
                }
                if r.strikethrough.is_some() {
                    props.strikethrough = r.strikethrough;
                }
                if r.baseline.is_some() {
                    props.baseline = r.baseline;
                }
                if let Some(c) = &r.highlight {
                    props.highlight = Some(kition_office_core::stored::stored_colour(c).map_err(invalid)?);
                }
                if r.caps.is_some() {
                    props.caps = r.caps;
                }
                if r.spacing.is_some() {
                    props.spacing = r.spacing;
                }
                if r.stroke.is_some() {
                    props.stroke.clone_from(&r.stroke);
                }
                if r.link.is_some() {
                    props.link.clone_from(&r.link);
                }
                if r.effects.is_some() {
                    props.effects.clone_from(&r.effects);
                }
                para.runs.push(Run::with(&r.text, props));
            }
            paras.push(para);
        }
        body.paragraphs = paras;
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_slide_model::chart::ChartExt;

    fn session() -> Session {
        Session::with_new()
    }

    #[test]
    fn shared_text_edits_preserve_private_text_3d_metadata() {
        let mut old = TextBody::plain("Before");
        old.raw_scene3d = Some(r#"<a:scene3d><a:camera prst="obliqueBottomRight"/><a:lightRig rig="flat" dir="t"/></a:scene3d>"#.into());
        old.raw_text3d = Some(r#"<a:sp3d extrusionH="254000"/>"#.into());
        let mut changed = text_of(&old);
        changed.paragraphs[0].runs[0].text = "After".into();
        changed.vertical_align = dm::VerticalAlign::Bottom;
        let updated = text_back(old.clone(), &changed).unwrap();
        assert_eq!(updated.paragraphs[0].runs[0].text, "After");
        assert_eq!(updated.vertical_align, Some(VerticalAlign::Bottom));
        assert_eq!(updated.raw_scene3d, old.raw_scene3d);
        assert_eq!(updated.raw_text3d, old.raw_text3d);
    }

    /// This KDM state's shape for a KitDrawing id.
    fn sid(s: &Session, id: &str) -> ShapeId {
        local_id(s.doc().unwrap(), id).unwrap()
    }

    /// `drawing.text` with a text object that only lays the text out keeps the paragraphs, and
    /// `text` given as the text object `drawing.describe` returns is taken.
    #[test]
    fn text_takes_a_layout_only_text_object_and_the_described_text_object() {
        let mut s = session();
        let given = json!({ "kind": "textBox", "frame": { "x": 80, "y": 190, "width": 800, "height": 90 }, "text": {
            "paragraphs": [{ "runs": [{ "text": "Q3 review", "fontSize": 48, "bold": true }] }],
        } });
        let id = s.execute("drawing.insert", &given).unwrap()["id"].as_str().unwrap().to_string();
        let described = |s: &mut Session| -> DrawingObject {
            serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap()
        };
        let text = described(&mut s).text.unwrap();
        assert_eq!((text.text().as_str(), text.paragraphs[0].runs[0].font_size), ("Q3 review", Some(48.0)));
        s.execute("drawing.text", &json!({ "ids": [id], "text": { "verticalAlign": "center", "wrap": false } })).unwrap();
        let text = described(&mut s).text.unwrap();
        assert_eq!((text.text().as_str(), text.vertical_align, text.wrap), ("Q3 review", dm::VerticalAlign::Center, false));
    }

    #[test]
    fn absolute_frame_matches_the_resolved_numeric_or_persistent_shape() {
        for numeric in [true, false] {
            let mut s = session();
            let tool = s.execute("drawing.insert", &json!({ "frame": { "x": 10, "y": 20, "width": 30, "height": 40 } })).unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string();
            let local = sid(&s, &tool);
            let address = if numeric { json!(local.0) } else { json!(tool) };
            s.execute("drawing.transform", &json!({ "ids": [address], "frame": { "x": 100, "y": 120, "width": 130, "height": 140 } })).unwrap();
            let frame = s.doc().unwrap().shape(local).unwrap().xfrm.unwrap();
            assert_eq!((frame.x, frame.y, frame.width, frame.height), (100.0, 120.0, 130.0, 140.0), "address={address}");
            s.execute("edit.undo", &json!({})).unwrap();
            let original = s.doc().unwrap().shape(local).unwrap().xfrm.unwrap();
            assert_eq!((original.x, original.y, original.width, original.height), (10.0, 20.0, 30.0, 40.0));
        }
    }

    #[test]
    fn insert_describe_edit_undo_and_reopen() {
        let mut s = session();
        let r = s
            .execute(
                "drawing.insert",
                &json!({ "geometry": { "preset": "ellipse" }, "frame": { "x": 100, "y": 80, "width": 200, "height": 100 }, "fill": { "color": {"rgb": "#5645D4"} }, "stroke": { "color": {"theme": "accent2"}, "width": 3 }, "text": {"paragraphs": [{"runs": [{"text": "Q3"}]}]} }),
            )
            .unwrap();
        let id = r["id"].as_str().unwrap().to_string();
        let d = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap();
        let o: DrawingObject = serde_json::from_value(d["objects"][0].clone()).unwrap();
        assert_eq!(o.geometry, dm::Geometry::preset("ellipse"));
        assert_eq!(o.fill, Some(dm::Fill::Solid(dm::Color::rgb(kition_slide_color::Rgb(0x56, 0x45, 0xD4)))));
        assert_eq!(o.stroke.as_ref().unwrap().width, Some(3.0));
        assert_eq!(o.text.as_ref().unwrap().text(), "Q3");

        s.execute("drawing.transform", &json!({ "ids": [id], "dx": 10, "rotateBy": 30 })).unwrap();
        s.execute(
            "drawing.format",
            &json!({ "ids": [id], "fill": { "color": {"theme": "accent1"} }, "geometry": { "preset": "roundRect", "adjust": { "adj": 30000 } } }),
        )
        .unwrap();
        s.execute("drawing.text", &json!({ "ids": [id], "text": {"paragraphs": [{"runs": [{"text": "Q4"}]}, {"runs": [{"text": "Up"}]}]} })).unwrap();
        let after = |s: &Session| -> DrawingObject {
            let st = s.doc().unwrap();
            to_drawing(st, st.shape(local_id(st, &id).unwrap()).unwrap())
        };
        let o = after(&s);
        assert_eq!((o.frame.x, o.frame.rotation), (110.0, 30.0));
        assert_eq!(o.geometry, dm::Geometry::Preset { preset: "roundRect".into(), adjust: [("adj".to_string(), 30000.0)].into() });
        assert_eq!(o.text.as_ref().unwrap().paragraphs.len(), 2);

        // Each command is one undo step.
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(after(&s).text.unwrap().text(), "Q3");
        s.execute("edit.redo", &json!({})).unwrap();

        // Save as PPTX, reopen, and edit again.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "d.pptx", None, file::open_slide_file("d.pptx", &bytes).unwrap());
        // A file opened without its KDM state starts a new one: its shapes have new ids (DR2).
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let o: DrawingObject =
            serde_json::from_value(d["objects"].as_array().unwrap().iter().find(|o| o["geometry"]["preset"] == "roundRect").unwrap().clone())
                .unwrap();
        let id = o.id.clone();
        assert_eq!((o.frame.x, o.frame.rotation), (110.0, 30.0));
        assert_eq!(o.fill, Some(dm::Fill::Solid(dm::Color::theme(kition_slide_color::SchemeSlot::Accent1))));
        assert_eq!(o.text.as_ref().unwrap().text(), "Q4\nUp");
        back.execute("drawing.format", &json!({ "ids": [id], "stroke": { "none": true } })).unwrap();
        let d = back.execute("drawing.describe", &json!({ "ids": [id] })).unwrap();
        assert_eq!(d["objects"][0]["stroke"], json!({ "none": true }));
    }

    #[test]
    fn objects_move_in_the_slides_stack_in_one_step_and_reopen() {
        let mut s = session();
        let ins = |s: &mut Session, preset: &str| -> String {
            s.execute("drawing.insert", &json!({ "geometry": { "preset": preset }, "frame": { "x": 100, "y": 80, "width": 80, "height": 60 } }))
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b, c) = (ins(&mut s, "rect"), ins(&mut s, "ellipse"), ins(&mut s, "triangle"));
        let order = |s: &mut Session| -> Vec<String> {
            let st = s.doc().unwrap();
            st.shapes().iter().filter(|sh| is_drawing(sh)).map(|sh| object_id(st, sh.id)).collect()
        };
        assert_eq!(order(&mut s)[order(&mut s).len() - 3..], [a.clone(), b.clone(), c.clone()]);
        s.execute("drawing.arrange", &json!({ "ids": [a], "order": "front" })).unwrap();
        let o = order(&mut s);
        assert_eq!(o[o.len() - 3..], [b.clone(), c.clone(), a.clone()]);
        s.execute("drawing.arrange", &json!({ "ids": [a], "order": "backward" })).unwrap();
        let o = order(&mut s);
        assert_eq!(o[o.len() - 3..], [b.clone(), a.clone(), c.clone()]);
        // One undo step each; an unknown id changes nothing.
        s.execute("edit.undo", &json!({})).unwrap();
        let o = order(&mut s);
        assert_eq!(o[o.len() - 3..], [b.clone(), c.clone(), a.clone()]);
        assert!(s.execute("drawing.arrange", &json!({ "ids": ["nope"], "order": "back" })).is_err());
        assert!(s.execute("drawing.arrange", &json!({ "ids": [a], "order": "up" })).is_err());
        // The stack is saved: the triangle is under the rectangle after reopening.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "d.pptx", None, file::open_slide_file("d.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let presets: Vec<String> =
            d["objects"].as_array().unwrap().iter().filter_map(|o| o["geometry"]["preset"].as_str().map(str::to_string)).collect();
        // The slide's placeholders come first; ours are the last three.
        let at = |p: &str| presets.iter().rposition(|x| x == p).unwrap();
        assert!(at("ellipse") < at("triangle") && at("triangle") < at("rect"), "{presets:?}");
    }

    #[test]
    fn objects_group_move_together_ungroup_and_reopen() {
        let mut s = session();
        let ins = |s: &mut Session, preset: &str, x: f64| -> String {
            s.execute("drawing.insert", &json!({ "geometry": { "preset": preset }, "frame": { "x": x, "y": 80, "width": 80, "height": 60 } }))
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b, c) = (ins(&mut s, "rect", 100.0), ins(&mut s, "ellipse", 300.0), ins(&mut s, "triangle", 500.0));
        let obj = |s: &mut Session, id: &str| -> DrawingObject {
            serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap()
        };
        let g = s.execute("drawing.group", &json!({ "ids": [a, b] })).unwrap()["id"].as_str().unwrap().to_string();
        let group = obj(&mut s, &g);
        assert_eq!(group.kind, dm::ObjectKind::Group);
        assert_eq!(group.members.as_deref(), Some(&[a.clone(), b.clone()][..]), "members keep their ids");
        assert_eq!((group.frame.x, group.frame.width), (100.0, 280.0));
        // A member is still described where it is.
        assert_eq!(obj(&mut s, &a).frame.x, 100.0);
        // Moving the group carries its members; its look is its members'.
        s.execute("drawing.transform", &json!({ "ids": [g], "dx": 40 })).unwrap();
        assert!((obj(&mut s, &b).frame.x - 340.0).abs() < 1e-6);
        let e = s.execute("drawing.format", &json!({ "ids": [g], "fill": { "color": {"rgb": "#FF0000"} } })).unwrap_err();
        assert!(e.to_string().contains("unsupported"), "{e}");
        // A member, or one object, is not grouped again.
        assert!(s.execute("drawing.group", &json!({ "ids": [a, c] })).unwrap_err().to_string().contains("unsupported"));
        assert!(s.execute("drawing.group", &json!({ "ids": [c] })).is_err());
        assert!(s.execute("drawing.ungroup", &json!({ "ids": [c] })).unwrap_err().to_string().contains("unsupported"));
        // Saved and reopened, the group is there with its members.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "g.pptx", None, file::open_slide_file("g.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let groups: Vec<&Value> = d["objects"].as_array().unwrap().iter().filter(|o| o["kind"] == "group").collect();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["members"].as_array().unwrap().len(), 2);
        // Ungrouping puts the members back where they appear, in one step.
        let r = s.execute("drawing.ungroup", &json!({ "ids": [g] })).unwrap();
        assert_eq!(r["ids"], json!([a, b]));
        assert!((obj(&mut s, &b).frame.x - 340.0).abs() < 1e-6);
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(obj(&mut s, &g).kind, dm::ObjectKind::Group);
    }

    #[test]
    fn gradient_fills_format_describe_and_reopen() {
        let mut s = session();
        let id = s
            .execute("drawing.insert", &json!({ "geometry": { "preset": "rect" }, "frame": { "x": 100, "y": 80, "width": 200, "height": 100 } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let gradient = json!({ "gradient": { "stops": [{ "position": 0, "color": {"rgb": "#5645D4"} }, { "position": 1, "color": { "theme": "accent2" } }], "angle": 90 } });
        s.execute("drawing.format", &json!({ "ids": [id], "fill": gradient })).unwrap();
        let o: DrawingObject = serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap();
        let expected: dm::Fill = serde_json::from_value(gradient.clone()).unwrap();
        assert_eq!(o.fill.as_ref(), Some(&expected));
        let radial = json!({ "gradient": { "stops": [{ "position": 0, "color": {"rgb": "#FFFFFF"} }, { "position": 1, "color": {"rgb": "#000000"} }], "path": "circle" } });
        s.execute("drawing.format", &json!({ "ids": [id], "fill": radial })).unwrap();
        s.execute("edit.undo", &json!({})).unwrap();
        // Saved and reopened, the gradient is there.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "g.pptx", None, file::open_slide_file("g.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let fills: Vec<dm::Fill> = d["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["geometry"]["preset"] == "rect")
            .filter_map(|o| serde_json::from_value(o["fill"].clone()).ok())
            .collect();
        assert!(fills.contains(&expected), "{fills:?}");
        assert!(
            s.execute(
                "drawing.format",
                &json!({ "ids": [id], "fill": { "gradient": { "stops": [{ "position": 0, "color": {"rgb": "#000000"} }] } } })
            )
            .is_err()
        );
    }

    #[test]
    fn shadows_and_glows_format_describe_and_reopen() {
        let mut s = session();
        let id = s
            .execute("drawing.insert", &json!({ "geometry": { "preset": "rect" }, "frame": { "x": 100, "y": 80, "width": 200, "height": 100 } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let obj = |s: &mut Session| -> DrawingObject {
            serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap()
        };
        s.execute(
            "drawing.format",
            &json!({ "ids": [id], "effects": { "shadow": { "color": { "rgb": "#000000", "alpha": 0.4 }, "blur": 4, "distance": 3, "angle": 45 }, "glow": { "color": {"rgb": "#5645D4"}, "size": 6 } } }),
        )
        .unwrap();
        let e = obj(&mut s).effects.unwrap();
        let shadow = e.shadow.clone().unwrap();
        assert_eq!((shadow.blur, shadow.distance, shadow.angle, shadow.color.alpha), (4.0, 3.0, 45.0, Some(0.4)));
        assert_eq!(e.glow.as_ref().map(|g| g.size), Some(6.0));
        // Removing the shadow keeps the glow; undo brings the shadow back.
        s.execute("drawing.format", &json!({ "ids": [id], "effects": { "shadow": null } })).unwrap();
        assert!(obj(&mut s).effects.is_some_and(|e| e.shadow.is_none() && e.glow.is_some()));
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(obj(&mut s).effects, Some(e.clone()));
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "e.pptx", None, file::open_slide_file("e.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let reopened: Vec<DrawingObject> = d["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|o| serde_json::from_value::<DrawingObject>(o.clone()).ok())
            .filter(|o| o.effects.is_some())
            .collect();
        assert_eq!(reopened.len(), 1);
        assert_eq!(reopened[0].effects, Some(e));
    }

    /// describe → text → describe keeps the runs the shared text has no member for: a rewrite of
    /// one run's words leaves a highlighted and a struck-through run as they were.
    #[test]
    fn rewriting_one_run_keeps_the_other_runs_highlight_and_strikethrough() {
        use kition_slide_model::text::Strikethrough;
        let mut s = session();
        let id = s
            .execute(
                "drawing.insert",
                &json!({ "kind": "textBox", "frame": { "x": 100, "y": 80, "width": 400, "height": 120 }, "text": {"paragraphs": [{"runs": [{"text": "Plain "}, {"text": "marked ", "italic": true}, {"text": "struck", "bold": true}]}]} }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let shape = sid(&s, &id);
        let yellow = kition_slide_model::Color::rgb(kition_slide_color::Rgb(0xFF, 0xFF, 0));
        s.edit(|doc, sel| {
            let sh = crate::shapes_mut(doc, sel).and_then(|list| kition_slide_model::find_shape_mut(list, shape)).unwrap();
            let runs = &mut sh.text.as_mut().unwrap().paragraphs[0].runs;
            runs[1].props.highlight = Some(yellow.clone());
            runs[2].props.strikethrough = Some(Strikethrough::Single);
            Ok(())
        })
        .unwrap();
        let read = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["text"].clone();
        let mut text = read.clone();
        text["paragraphs"][0]["runs"][0]["text"] = json!("Rewritten ");
        s.execute("drawing.text", &json!({ "ids": [id], "text": text })).unwrap();
        let again = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["text"].clone();
        assert_eq!(again, text, "describe reads back what was written");
        let st = s.doc().unwrap();
        let runs = &st.shape(shape).unwrap().text.as_ref().unwrap().paragraphs[0].runs;
        assert_eq!(runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["Rewritten ", "marked ", "struck"]);
        assert_eq!(runs[1].props.highlight, Some(yellow), "the highlighted run keeps its highlight");
        assert_eq!(runs[2].props.strikethrough, Some(Strikethrough::Single), "the struck-through run keeps its strikethrough");
        assert_eq!((runs[0].props.highlight.clone(), runs[0].props.strikethrough), (None, None), "the rewritten run takes neither");
    }

    #[test]
    fn shape_text_takes_runs_and_alignment_and_reopens() {
        let mut s = session();
        let id = s
            .execute(
                "drawing.insert",
                &json!({ "geometry": { "preset": "rect" }, "frame": { "x": 100, "y": 80, "width": 240, "height": 120 }, "text": {"paragraphs": [{"runs": [{"text": "x"}]}]} }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let paragraphs = json!([
            { "align": "center", "runs": [{ "text": "Q3 " }, { "text": "results", "bold": true, "fontSize": 18, "color": {"rgb": "#C00000"} }] },
            { "runs": [{ "text": "up 12%", "italic": true, "underline": "single", "fontFamily": "Arial" }] }
        ]);
        s.execute("drawing.text", &json!({ "ids": [id], "text": { "paragraphs": paragraphs } })).unwrap();
        let check = |t: &dm::TextBody| {
            assert_eq!(t.text(), "Q3 results\nup 12%");
            assert_eq!(t.paragraphs[0].align, Some(dm::Align::Center));
            let r = &t.paragraphs[0].runs[1];
            assert_eq!((r.bold, r.font_size, r.color.clone()), (Some(true), Some(18.0), Some(dm::Color::rgb(kition_slide_color::Rgb(0xC0, 0, 0)))));
            let r = &t.paragraphs[1].runs[0];
            assert_eq!(
                (r.italic, r.underline, r.font_family.as_deref()),
                (Some(true), Some(kition_slide_model::text::Underline::Single), Some("Arial"))
            );
        };
        let o: DrawingObject = serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap();
        check(o.text.as_ref().unwrap());
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "t.pptx", None, file::open_slide_file("t.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let reopened: DrawingObject = serde_json::from_value(
            d["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["geometry"]["preset"] == "rect" && o["text"]["paragraphs"].as_array().is_some_and(|p| p.len() == 2))
                .unwrap()
                .clone(),
        )
        .unwrap();
        check(reopened.text.as_ref().unwrap());
    }

    #[test]
    fn a_connector_joins_two_shapes_follows_them_and_reopens() {
        let mut s = session();
        let ins = |s: &mut Session, x: f64, y: f64| -> String {
            s.execute("drawing.insert", &json!({ "geometry": { "preset": "rect" }, "frame": { "x": x, "y": y, "width": 100, "height": 50 } }))
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b) = (ins(&mut s, 50.0, 50.0), ins(&mut s, 400.0, 250.0));
        let obj = |s: &mut Session, id: &str| -> DrawingObject {
            serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap()
        };
        let c = s.execute("drawing.connect", &json!({ "from": a, "to": b, "geometry": { "preset": "bentConnector3" } })).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let o = obj(&mut s, &c);
        let conn = o.connection.clone().unwrap();
        assert_eq!((conn.start.as_ref().unwrap().id.as_str(), conn.end.as_ref().unwrap().id.as_str()), (a.as_str(), b.as_str()));
        assert_eq!(o.geometry, dm::Geometry::preset("bentConnector3"));
        let (_, end) = kition_office_core::connect::line_ends(&o.frame);
        let site = |s: &mut Session, id: &str, k: usize| kition_office_core::connect::sites(&obj(s, id))[k];
        let at = site(&mut s, &b, conn.end.as_ref().unwrap().site);
        assert!((end - at).hypot() < 0.5, "{end:?} {at:?}");
        // b moves: the connector's end follows, in the same step.
        s.execute("drawing.transform", &json!({ "ids": [b], "dy": 100 })).unwrap();
        let (_, end) = kition_office_core::connect::line_ends(&obj(&mut s, &c).frame);
        let at = site(&mut s, &b, conn.end.as_ref().unwrap().site);
        assert!((end - at).hypot() < 0.5, "{end:?} {at:?}");
        s.execute("edit.undo", &json!({})).unwrap();
        let (_, end) = kition_office_core::connect::line_ends(&obj(&mut s, &c).frame);
        assert!((end.y - site(&mut s, &b, conn.end.as_ref().unwrap().site).y).abs() < 0.5);
        // Saved and reopened, it is still glued.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "c.pptx", None, file::open_slide_file("c.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let glued =
            d["objects"].as_array().unwrap().iter().filter(|o| o["connection"]["start"].is_object() && o["connection"]["end"].is_object()).count();
        assert_eq!(glued, 1);
        assert!(s.execute("drawing.connect", &json!({ "from": a, "to": a })).is_err());
    }

    #[test]
    fn charts_insert_change_undo_and_reopen_keeping_what_slide_does_not_model() {
        let mut s = session();
        let r = s
            .execute(
                "drawing.insert",
                &json!({ "kind": "chart", "frame": { "x": 60, "y": 40, "width": 480, "height": 300 }, "chart": { "kind": "line", "title": "Trend" } }),
            )
            .unwrap();
        let id = r["id"].as_str().unwrap().to_string();
        let describe = |s: &mut Session, id: &str| -> DrawingObject {
            serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap()
        };
        let o = describe(&mut s, &id);
        assert_eq!((o.kind, o.frame.width), (dm::ObjectKind::Chart, 480.0));
        let c = o.chart.unwrap();
        assert_eq!((c.kind, c.title.as_deref()), (kition_office_core::chart::ChartKind::Line, Some("Trend")));

        s.execute(
            "drawing.chart",
            &json!({ "ids": [id], "kind": "column", "categories": ["A", "B"], "series": [{ "name": "Sales", "values": [3, 4], "color": {"rgb": "#FF0000"} }], "legend": null }),
        )
        .unwrap();
        let c = describe(&mut s, &id).chart.unwrap();
        assert_eq!((c.categories.len(), c.series.len(), c.legend), (2, 1, None));
        assert_eq!(c.series[0].color, Some(dm::Color::rgb(kition_slide_color::Rgb(255, 0, 0))));
        // One step: undo takes the whole change back.
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(describe(&mut s, &id).chart.unwrap().kind, kition_office_core::chart::ChartKind::Line);
        s.execute("edit.redo", &json!({})).unwrap();
        // A chart's frame moves like any object; its geometry and text are not a shape's.
        s.execute("drawing.transform", &json!({ "ids": [id], "dx": 20 })).unwrap();
        assert_eq!(describe(&mut s, &id).frame.x, 80.0);
        let e = s.execute("drawing.format", &json!({ "ids": [id], "geometry": { "preset": "ellipse" } })).unwrap_err();
        assert!(e.to_string().contains("unsupported"), "{e}");

        // Save, reopen; mark the kept chart part with something Slide does not model.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "c.pptx", None, file::open_slide_file("c.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let o: DrawingObject =
            serde_json::from_value(d["objects"].as_array().unwrap().iter().find(|o| o["kind"] == "chart").unwrap().clone()).unwrap();
        assert_eq!(o.chart.as_ref().unwrap().series[0].values, vec![Some(3.0), Some(4.0)]);
        let chart_id = sid(&back, &o.id);
        back.edit(|doc, sel| {
            let list = crate::shapes_mut(doc, sel).unwrap();
            if let ShapeKind::Chart(c) = &mut kition_slide_model::find_shape_mut(list, chart_id).unwrap().kind {
                let raw = c.kept.xml.take().expect("the read part is kept");
                c.kept.xml = Some(raw.replacen(
                    "</c:plotArea>",
                    "<c:extLst><c:ext uri=\"{00000000-0000-0000-0000-00000000C0DE}\"><kept/></c:ext></c:extLst></c:plotArea>",
                    1,
                ));
            }
            Ok(())
        })
        .unwrap();
        // Edit it: the title changes, the kept part goes on.
        back.execute("drawing.chart", &json!({ "ids": [o.id], "title": "Revenue" })).unwrap();
        let bytes = file::save_bytes(&back.doc().unwrap().doc, "pptx").unwrap();
        let again = file::open_slide_file("c.pptx", &bytes).unwrap();
        let raw = again.slides[0]
            .shapes
            .iter()
            .find_map(|sh| match &sh.kind {
                ShapeKind::Chart(c) => c.kept.xml.clone(),
                _ => None,
            })
            .unwrap();
        assert!(raw.contains("Revenue") && raw.contains("C0DE"), "the edited part keeps what Slide does not model");
    }

    #[test]
    fn chart_axes_labels_and_series_looks_change_draw_and_reopen() {
        let mut s = session();
        let id =
            s.execute("drawing.insert", &json!({ "kind": "chart", "chart": { "kind": "lineMarkers" } })).unwrap()["id"].as_str().unwrap().to_string();
        let chart = |s: &mut Session| -> kition_office_core::chart::ChartSpec {
            serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["chart"].clone()).unwrap()
        };
        let undo = s.active().unwrap().history.undo.len();
        // A series' look is written in its entry, as drawing.describe reads it.
        let mut series = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["chart"]["series"].clone();
        series[0]["lineWidth"] = json!(3);
        series[0]["marker"] = json!("diamond");
        series[1]["smooth"] = json!(true);
        s.execute(
            "drawing.chart",
            &json!({
                "ids": [id],
                "axes": [{ "id": 2, "min": 0, "max": 10, "major": 2, "numberFormat": "0.0" }, { "id": 1, "hidden": true }],
                "labels": { "value": true, "position": "top" },
                "series": series
            }),
        )
        .unwrap();
        assert_eq!(s.active().unwrap().history.undo.len(), undo + 1, "one step");
        let c = chart(&mut s);
        assert_eq!((c.y_axis.min, c.y_axis.max, c.y_axis.major, c.y_axis.number_format.as_deref()), (Some(0.0), Some(10.0), Some(2.0), Some("0.0")));
        assert!(c.x_axis.hidden);
        assert_eq!(c.labels.position.as_deref(), Some("top"));
        assert_eq!((c.series[0].line_width, c.series[0].marker.as_deref(), c.series[1].smooth), (Some(3.0), Some("diamond"), true));
        // Drawn with its axes: the value axis the renderer finds has the scale.
        let st = s.doc().unwrap();
        let ShapeKind::Chart(model) = &st.shape(sid(&s, &id)).unwrap().kind else { panic!("a chart") };
        let (_, y) = model.drawn_axes().expect("axes");
        assert_eq!(model.axis(y).map(|a| (a.min, a.max, a.major)), Some((Some(0.0), Some(10.0), Some(2.0))));

        // Saved and reopened, the chart reads the same.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "f.pptx", None, file::open_slide_file("f.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let reopened: kition_office_core::chart::ChartSpec =
            serde_json::from_value(d["objects"].as_array().unwrap().iter().find(|o| o["kind"] == "chart").unwrap()["chart"].clone()).unwrap();
        assert_eq!(
            (reopened.y_axis.min, reopened.y_axis.max, reopened.y_axis.major, reopened.y_axis.number_format.clone()),
            (c.y_axis.min, c.y_axis.max, c.y_axis.major, c.y_axis.number_format.clone())
        );
        assert_eq!(
            (reopened.y_axis.gridlines, reopened.y_axis.title.clone(), reopened.x_axis.hidden, reopened.labels.position.clone()),
            (c.y_axis.gridlines, c.y_axis.title.clone(), true, c.labels.position.clone())
        );
        assert_eq!(
            (reopened.series[0].line_width, reopened.series[0].marker.clone(), reopened.series[1].smooth),
            (Some(3.0), Some("diamond".to_string()), true)
        );

        // A chart read from a file: its gridlines and axis title change where it is drawn from.
        let rid = d["objects"].as_array().unwrap().iter().find(|o| o["kind"] == "chart").unwrap()["id"].as_str().unwrap().to_string();
        let value_axis = reopened.y_axis.id.max(2);
        back.execute("drawing.chart", &json!({ "ids": [rid], "axes": [{ "id": value_axis, "majorGridlines": null, "title": "Units", "max": 20 }] }))
            .unwrap();
        let st = back.doc().unwrap();
        let ShapeKind::Chart(model) = &st.shape(sid(&back, &rid)).unwrap().kind else { panic!("a chart") };
        let y = model.axis(model.drawn_axes().unwrap().1).unwrap();
        assert!(y.major_gridlines.is_none(), "the gridlines go from the axis it is drawn with");
        assert_eq!((y.title.as_deref(), y.max), (Some("Units"), Some(20.0)));
        let bytes = file::save_bytes(&back.doc().unwrap().doc, "pptx").unwrap();
        let mut third = Session::new();
        file::add_opened(&mut third, "g.pptx", None, file::open_slide_file("g.pptx", &bytes).unwrap());
        let d = third.execute("drawing.describe", &json!({})).unwrap();
        let again: kition_office_core::chart::ChartSpec =
            serde_json::from_value(d["objects"].as_array().unwrap().iter().find(|o| o["kind"] == "chart").unwrap()["chart"].clone()).unwrap();
        assert_eq!(
            (again.y_axis.gridlines, again.y_axis.title.as_deref(), again.y_axis.max, again.y_axis.major),
            (false, Some("Units"), Some(20.0), Some(2.0))
        );
    }

    /// A chart drawing.insert makes reads as the slide's text does and draws its data plainly: its
    /// text in the theme's dark text colour, its data labels bold, its bars wide (gap 90%), its
    /// lines 2.25 pt unless the description gives a width, its series in the theme's accents;
    /// saved and reopened, it keeps them.
    #[test]
    fn a_new_chart_has_dark_text_bold_labels_wide_bars_and_full_lines() {
        use kition_slide_model::chart::ChartTextExt;
        use kition_slide_model::style::Color;
        let mut s = session();
        let column = s
            .execute(
                "drawing.insert",
                &json!({ "kind": "chart", "chart": { "kind": "column", "categories": ["A", "B"], "series": [{ "name": "S", "values": [1, 2] }] } }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let line = s
            .execute(
                "drawing.insert",
                &json!({ "kind": "chart", "chart": { "kind": "line", "categories": ["A", "B"], "series": [{ "name": "S", "values": [1, 2] }, { "name": "T", "values": [2, 1], "lineWidth": 1.5 }] } }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let check = |s: &Session, column: &str, line: &str| {
            let st = s.doc().unwrap();
            let ShapeKind::Chart(c) = &st.shape(sid(s, column)).unwrap().kind else { panic!("a chart") };
            assert_eq!(c.text.color(), Some(&Color::theme(kition_slide_model::SchemeSlot::Text1)));
            assert_eq!(c.labels.format.text.props.bold, Some(true));
            assert_eq!(c.gap(), 0.9);
            assert!(c.series.iter().all(|x| x.fill.is_none()), "the series take the palette's accents");
            let ShapeKind::Chart(c) = &st.shape(sid(s, line)).unwrap().kind else { panic!("a chart") };
            assert_eq!(c.series.iter().map(|x| x.stroke.width).collect::<Vec<_>>(), vec![Some(2.25), Some(1.5)]);
        };
        check(&s, &column, &line);
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "f.pptx", None, file::open_slide_file("f.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let charts: Vec<String> =
            d["objects"].as_array().unwrap().iter().filter(|o| o["kind"] == "chart").map(|o| o["id"].as_str().unwrap().to_string()).collect();
        check(&back, &charts[0], &charts[1]);
    }

    /// A chart's `text` takes the marks all of its text takes (office.Chart.TextMarks): its size,
    /// colour, font and weight, on insert and member by member with drawing.chart; described back
    /// and kept through a save.
    #[test]
    fn a_charts_text_takes_its_colour_font_and_weight() {
        use kition_slide_model::chart::ChartTextExt;
        use kition_slide_model::style::Color;
        let mut s = session();
        let text = json!({ "fontSize": 16, "color": { "rgb": "#1E3A8A" }, "fontFamily": "Inter", "bold": false });
        let id = s
            .execute("drawing.insert", &json!({ "kind": "chart", "chart": { "kind": "column", "categories": ["A"], "series": [{ "name": "S", "values": [1] }], "text": text } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let described = |s: &mut Session| s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["chart"]["text"].clone();
        assert_eq!(described(&mut s), json!({ "fontSize": 16.0, "color": { "rgb": "#1E3A8A" }, "fontFamily": "Inter", "bold": false }));
        {
            let st = s.doc().unwrap();
            let ShapeKind::Chart(c) = &st.shape(sid(&s, &id)).unwrap().kind else { panic!("a chart") };
            assert_ne!(c.labels.format.text.props.bold, Some(true), "the labels follow the weight given");
        }
        s.execute("drawing.chart", &json!({ "ids": [id], "text": { "bold": true, "fontFamily": null } })).unwrap();
        assert_eq!(described(&mut s), json!({ "fontSize": 16.0, "color": { "rgb": "#1E3A8A" }, "bold": true }), "the members given change");
        s.execute("drawing.chart", &json!({ "ids": [id], "text": { "color": null } })).unwrap();
        {
            let st = s.doc().unwrap();
            let ShapeKind::Chart(c) = &st.shape(sid(&s, &id)).unwrap().kind else { panic!("a chart") };
            assert_eq!(c.text.color(), Some(&Color::theme(kition_slide_model::SchemeSlot::Text1)), "null: the kit's own colour");
        }
        let refused = s.execute("drawing.chart", &json!({ "ids": [id], "text": { "italic": true } })).unwrap_err().to_string();
        assert!(refused.contains("fontSize, color, fontFamily, bold"), "{refused}");
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "f.pptx", None, file::open_slide_file("f.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let chart = d["objects"].as_array().unwrap().iter().find(|o| o["kind"] == "chart").unwrap();
        assert_eq!((chart["chart"]["text"]["fontSize"].clone(), chart["chart"]["text"]["bold"].clone()), (json!(16.0), json!(true)), "{chart}");
    }

    /// `drawing.text {ids, cell, text}` is the shared operation: a cell takes its paragraphs, and
    /// its margins (`insets`), vertical alignment and text direction; what a cell cannot hold is
    /// refused by name, and nothing changes.
    #[test]
    fn a_cells_text_takes_its_paragraphs_margins_and_alignment() {
        let mut s = session();
        let id = s
            .execute("drawing.insert", &json!({ "kind": "table", "frame": { "x": 40, "y": 40, "width": 400, "height": 120 }, "table": { "cells": [["Region", "Sales"], ["", "10"]] } }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let text = json!({ "paragraphs": [{ "runs": [{ "text": "East", "bold": true }] }], "insets": { "left": 6, "top": 3, "right": 6, "bottom": 3 }, "verticalAlign": "center" });
        s.execute("drawing.text", &json!({ "ids": [id], "cell": { "row": 1, "column": 0 }, "text": text })).unwrap();
        let cell = |s: &Session| {
            let st = s.doc().unwrap();
            let ShapeKind::Table(t) = &st.shape(sid(s, &id)).unwrap().kind else { panic!("a table") };
            t.cell(1, 0).cloned().unwrap()
        };
        let c = cell(&s);
        assert_eq!(c.text.text(), "East");
        assert_eq!(c.text.paragraphs[0].runs[0].props.bold, Some(true));
        assert_eq!((c.margins, c.vertical_align), (Some([6.0, 6.0, 3.0, 3.0]), Some(VerticalAlign::Center)));
        // The paragraphs alone keep the cell's layout.
        s.execute(
            "drawing.text",
            &json!({ "ids": [id], "cell": { "row": 1, "column": 0 }, "text": { "paragraphs": [{ "runs": [{ "text": "West" }] }] } }),
        )
        .unwrap();
        let c = cell(&s);
        assert_eq!((c.text.text().as_str(), c.margins, c.vertical_align), ("West", Some([6.0, 6.0, 3.0, 3.0]), Some(VerticalAlign::Center)));
        let refused = s
            .execute(
                "drawing.text",
                &json!({ "ids": [id], "cell": { "row": 1, "column": 0 }, "text": { "autofit": { "kind": "shrink" }, "paragraphs": [] } }),
            )
            .unwrap_err()
            .to_string();
        assert!(refused.contains("no `autofit`") && refused.contains("paragraphs, insets, verticalAlign, textDirection"), "{refused}");
        assert_eq!(cell(&s).text.text(), "West");
    }

    #[test]
    fn a_plain_insert_looks_like_shape_insert() {
        let mut s = session();
        let a = s.execute("drawing.insert", &json!({ "text": {"paragraphs": [{"runs": [{"text": "Hi"}]}]} })).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let b = s.execute("shape.insert", &json!({ "preset": "rect", "text": "Hi" })).unwrap();
        let st = s.doc().unwrap();
        let (sa, sb) = (st.shape(sid(&s, &a)).unwrap(), st.shape(ShapeId(b["id"].as_u64().unwrap() as u32)).unwrap());
        assert_eq!(sa.style, sb.style);
        assert_eq!(sa.text.as_ref().unwrap().paragraphs[0].props.align, Some(Align::Center));
    }

    #[test]
    fn replacing_text_keeps_the_runs_look() {
        let mut s = session();
        let id = s
            .execute(
                "drawing.insert",
                &json!({ "kind": "textBox", "text": {"paragraphs": [{ "runs": [{ "text": "Big", "fontSize": 40, "bold": true }] }] }}),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        s.execute("drawing.text", &json!({ "ids": [id], "text": {"paragraphs": [{"runs": [{"text": "Still big"}]}]} })).unwrap();
        let st = s.doc().unwrap();
        let sh = st.shape(sid(&s, &id)).unwrap();
        let run = &sh.text.as_ref().unwrap().paragraphs[0].runs[0];
        assert_eq!((run.text.as_str(), run.props.font_size, run.props.bold), ("Still big", Some(40.0), Some(true)));
        assert!(sh.text_box);
    }

    #[test]
    fn reconnect_moves_an_end_to_another_shape_and_glues_a_plain_line() {
        let mut s = session();
        let ins = |s: &mut Session, preset: &str, x: f64, y: f64| -> String {
            s.execute("drawing.insert", &json!({ "geometry": { "preset": preset }, "frame": { "x": x, "y": y, "width": 100, "height": 50 } }))
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (a, b, c) = (ins(&mut s, "rect", 50.0, 50.0), ins(&mut s, "rect", 500.0, 300.0), ins(&mut s, "rect", 50.0, 400.0));
        let k = s.execute("drawing.connect", &json!({ "from": a, "to": b })).unwrap()["id"].as_str().unwrap().to_string();
        let describe = |s: &mut Session, id: &str| -> DrawingObject {
            serde_json::from_value(s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()).unwrap()
        };
        s.execute("drawing.reconnect", &json!({ "ids": [k], "end": "end", "to": c, "site": 0 })).unwrap();
        let o = describe(&mut s, &k);
        assert_eq!(o.connection.as_ref().unwrap().end.as_ref().unwrap().id, c);
        let site = kition_office_core::connect::sites(&describe(&mut s, &c))[0];
        assert!((kition_office_core::connect::line_ends(&o.frame).1 - site).hypot() < 1.0, "{:?} {site:?}", o.frame);
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(describe(&mut s, &k).connection.unwrap().end.unwrap().id, b);
        // A plain line glued at both ends is a connector, and stays one through saving.
        let line = ins(&mut s, "line", 300.0, 200.0);
        s.execute("drawing.reconnect", &json!({ "ids": [line], "end": "start", "to": a, "site": 3 })).unwrap();
        s.execute("drawing.reconnect", &json!({ "ids": [line], "end": "end", "to": c, "site": 1 })).unwrap();
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "r.pptx", None, file::open_slide_file("r.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        let glued =
            d["objects"].as_array().unwrap().iter().filter(|o| o["connection"]["start"].is_object() && o["connection"]["end"].is_object()).count();
        assert_eq!(glued, 2, "{d}");
    }

    #[test]
    fn art_text_warps_are_set_saved_and_removed() {
        let mut s = session();
        let id = s
            .execute(
                "drawing.insert",
                &json!({ "kind": "textBox", "text": {"paragraphs": [{"runs": [{"text": "Art text"}]}]}, "warp": "textArchUp" }),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let warp = |s: &Session, id: &str| s.doc().unwrap().shape(sid(s, id)).unwrap().text.as_ref().unwrap().warp.clone();
        assert_eq!(warp(&s, &id).map(|w| w.preset).as_deref(), Some("textArchUp"));
        s.execute("drawing.text", &json!({ "ids": [id], "warp": "textWave1" })).unwrap();
        let d = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap();
        assert_eq!(
            (d["objects"][0]["text"]["warp"]["preset"].as_str(), d["objects"][0]["text"]["paragraphs"][0]["runs"][0]["text"].as_str()),
            (Some("textWave1"), Some("Art text"))
        );
        // Adjust values are kept and saved.
        s.execute("drawing.text", &json!({ "ids": [id], "warp": { "preset": "textWave1", "adjust": { "adj1": 20000 } } })).unwrap();
        assert_eq!(
            s.doc().unwrap().shape(sid(&s, &id)).unwrap().text.as_ref().unwrap().warp.clone().unwrap_or_default().adjust,
            std::collections::BTreeMap::from([("adj1".to_string(), 20000.0)])
        );
        // It survives saving and reopening.
        let bytes = file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
        let mut back = Session::new();
        file::add_opened(&mut back, "w.pptx", None, file::open_slide_file("w.pptx", &bytes).unwrap());
        let d = back.execute("drawing.describe", &json!({})).unwrap();
        assert!(
            d["objects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["text"]["warp"]["preset"] == "textWave1" && o["text"]["warp"]["adjust"]["adj1"] == 20000.0),
            "{d}"
        );
        s.execute("drawing.text", &json!({ "ids": [id], "warp": null })).unwrap();
        assert_eq!(warp(&s, &id), None);
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(warp(&s, &id).map(|w| w.preset).as_deref(), Some("textWave1"));
    }

    #[test]
    fn many_objects_move_in_one_step_and_failures_change_nothing() {
        let mut s = session();
        let a = s.execute("drawing.insert", &json!({ "frame": { "x": 0, "y": 0, "width": 10, "height": 10 } })).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let b = s.execute("drawing.insert", &json!({ "frame": { "x": 50, "y": 0, "width": 10, "height": 10 } })).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let undo = s.doc().unwrap().history.undo.len();
        s.execute("drawing.transform", &json!({ "ids": [a, b], "dy": 5 })).unwrap();
        assert_eq!(s.doc().unwrap().history.undo.len(), undo + 1);
        let d = s.execute("drawing.describe", &json!({ "ids": [a, b] })).unwrap();
        assert_eq!(d["selection"]["frame"], json!({ "mixed": true }));
        // An unknown id fails the whole command.
        let before = s.doc().unwrap().doc.clone();
        let e = s.execute("drawing.transform", &json!({ "ids": [a, "999999"], "dx": 1 })).unwrap_err();
        assert!(e.to_string().contains("not-found"), "{e}");
        assert_eq!(s.doc().unwrap().doc, before);
        let e = s.execute("drawing.format", &json!({ "ids": [a], "geometry": { "preset": "noSuch" } })).unwrap_err();
        assert!(e.to_string().contains("unsupported (geometry.preset)"), "{e}");
        s.execute("drawing.delete", &json!({ "ids": [b] })).unwrap();
        assert!(local_id(s.doc().unwrap(), &b).is_none());
    }

    #[test]
    fn a_commenter_cannot_edit() {
        let mut s = session();
        let a = s.execute("drawing.insert", &json!({})).unwrap()["id"].as_str().unwrap().to_string();
        s.set_comment_only(Some("me".into()));
        let e = s.execute("drawing.transform", &json!({ "ids": [a], "dx": 1 })).unwrap_err();
        assert!(e.to_string().contains("read-only"), "{e}");
        assert!(s.execute("drawing.describe", &json!({ "ids": [a] })).is_ok());
    }

    #[test]
    fn an_inherited_placeholder_is_edited_on_its_slide_and_follows_the_theme() {
        let mut s = session();
        // The title slide's title: its box and look come from its layout and the theme.
        let st = s.doc().unwrap();
        let title = st.shapes().iter().find(|sh| sh.ph.is_some() && sh.xfrm.is_none()).expect("an inherited placeholder").id;
        let layouts_before = st.doc.masters.clone();
        let id = object_id(st, title);
        let inherited = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["frame"].clone();
        assert!(inherited["width"].as_f64().unwrap() > 0.0, "the layout's box: {inherited}");
        // Moving it and giving it a theme fill change only this slide's shape.
        s.execute("drawing.transform", &json!({ "ids": [id], "dy": 20 })).unwrap();
        s.execute("drawing.format", &json!({ "ids": [id], "fill": { "color": {"theme": "accent2"} } })).unwrap();
        let st = s.doc().unwrap();
        assert_eq!(st.doc.masters, layouts_before, "the layout and master are untouched");
        let sh = st.shape(title).unwrap();
        assert_eq!(sh.xfrm.map(|x| x.y), Some(inherited["y"].as_f64().unwrap() + 20.0), "the box is now the slide's own");
        assert!(sh.ph.is_some(), "still a placeholder");
        // The fill stays a theme reference, so another theme recolours it.
        let o = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap();
        assert_eq!(o["objects"][0]["fill"]["color"]["theme"], "accent2");
    }
}
