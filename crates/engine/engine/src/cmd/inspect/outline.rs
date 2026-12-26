//! What an agent reads of a whole deck to write in it, in one answer (KHP A52): each slide's
//! objects with their ids, frames, words and the words' look, and each layout's placeholders.
//!
//! Each value has the form the command that writes it takes: a table's `cells` and a chart's
//! `categories` and `series` are `drawing.text`'s and `drawing.chart`'s own; a look is a paragraph's
//! and a run's members of `drawing.text`'s `text`, as they are drawn (inherited ones too), listed
//! once in `formats` and named from there.

use kition_slide_color::SchemeSlot;
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::text::{Paragraph, TextBody};
use kition_slide_model::{Color, Master, PhType, Shape, ShapeKind, SlideFile};
use serde_json::{Map, Value, json};

use super::{frame_json, shape_tool_id};

/// The most bytes of JSON one read of a deck takes, its lists, objects and formats together: about
/// 10,000 tokens, less than the 50,000 characters over which a client puts an answer in a file
/// instead of showing it.
pub const OUTLINE_LIMIT: usize = 42_000;
/// The most bytes the layouts' placeholders take, and the fewest left for the slides' objects,
/// however much else a deck lists.
const LAYOUTS_LIMIT: usize = 8_000;
const OBJECTS_LEAST: usize = 10_000;
/// The most points of a chart listed with it.
const POINTS: usize = 200;

/// A deck as an agent reads it.
pub struct Outline {
    /// One for each slide, in order: `{shapes, notes?}`, or `{shapeCount}` for a slide left out.
    pub slides: Vec<Value>,
    /// One for each master, in order: `{colors, layouts}`, a layout by its placeholders.
    pub masters: Vec<Value>,
    /// The looks the shapes name (`f1`): `{paragraph?, text?}`.
    pub formats: Map<String, Value>,
}

/// The formats met so far, each listed once.
#[derive(Default)]
struct Formats(Map<String, Value>);

impl Formats {
    fn name(&mut self, format: Value) -> String {
        if let Some((name, _)) = self.0.iter().find(|(_, listed)| **listed == format) {
            return name.clone();
        }
        let name = format!("f{}", self.0.len() + 1);
        self.0.insert(name.clone(), format);
        name
    }

    /// The names given after the first `met`: the map has them in the order of their letters
    /// (`f10` before `f2`), not in the one they were given in.
    fn since(&self, met: usize) -> Vec<String> {
        (met + 1..=self.0.len()).map(|number| format!("f{number}")).collect()
    }
}

/// What is on each slide and in each layout, for a reader of the whole deck. A slide's `shapes` are
/// its objects in drawing order, each with its `id`, `kind`, `name`, `placeholder` role, `frame` and
/// words, a group's under `children`. Once the read, `taken` bytes of it without these, reaches
/// [`OUTLINE_LIMIT`], the slides that follow, and a slide too long to fit, answer `{shapeCount}`
/// alone.
pub fn deck_outline(doc: &SlideFile, taken: usize) -> Outline {
    let mut left = LAYOUTS_LIMIT;
    let masters: Vec<Value> = doc.masters.iter().map(|master| master_outline(doc, master, &mut left)).collect();
    let others = taken + masters.iter().map(|master| master.to_string().len()).sum::<usize>();
    let mut formats = Formats::default();
    let mut left = OUTLINE_LIMIT.saturating_sub(others).max(OBJECTS_LEAST);
    let mut full = false;
    let slides = doc
        .slides
        .iter()
        .map(|slide| {
            let ctx = Ctx::for_slide(doc, slide);
            if !full {
                let met = formats.0.len();
                let shapes: Vec<Value> = slide.shapes.iter().map(|shape| outlined(ctx.as_ref(), shape, None, &mut formats, 0)).collect();
                let mut listed = json!({ "shapes": shapes });
                let notes = slide.notes_text();
                if !notes.trim().is_empty() {
                    listed["notes"] = json!(notes);
                }
                let length = listed.to_string().len()
                    + formats.since(met).iter().filter_map(|name| Some(formats.0.get(name)?.to_string().len())).sum::<usize>();
                if length <= left {
                    left -= length;
                    return listed;
                }
                // The deck is read from its start: no slide after the first left out is listed, and
                // the formats only it has go with it.
                full = true;
                for name in formats.since(met) {
                    formats.0.remove(&name);
                }
            }
            let mut count = 0usize;
            kition_slide_model::walk(&slide.shapes, &mut |_, _| count += 1);
            json!({ "shapeCount": count })
        })
        .collect();
    Outline { slides, masters, formats: formats.0 }
}

/// Names the looks of the shapes in `read`, what `slide.inspect` answers for slide `index`, in the
/// members [`deck_outline`] names them, and lists the `formats` named.
pub fn name_looks(doc: &SlideFile, index: usize, read: &mut Value) {
    fn add(listed: &mut [Value], outlined: Vec<Value>) {
        for (shape, outlined) in listed.iter_mut().zip(outlined) {
            let Value::Object(mut outlined) = outlined else { continue };
            if let (Some(Value::Array(members)), Some(listed)) = (outlined.remove("children"), shape["children"].as_array_mut()) {
                add(listed, members);
            }
            for name in ["format", "paragraphs", "cellFormats", "merged"] {
                if let Some(look) = outlined.remove(name) {
                    shape[name] = look;
                }
            }
        }
    }
    let Some(slide) = doc.slides.get(index) else { return };
    let Some(ctx) = Ctx::for_slide(doc, slide) else { return };
    let mut formats = Formats::default();
    let outline = slide.shapes.iter().map(|shape| outlined(Some(&ctx), shape, None, &mut formats, 0)).collect();
    if let Some(shapes) = read["shapes"].as_array_mut() {
        add(shapes, outline);
        read["formats"] = Value::Object(formats.0);
    }
}

/// A master's colours by the names a colour object takes (`{"theme": "accent1"}`), and the
/// placeholders of its layouts: what a new slide of each has to write in.
fn master_outline(doc: &SlideFile, master: &Master, left: &mut usize) -> Value {
    const NAMED: [SchemeSlot; 10] = [
        SchemeSlot::Background1,
        SchemeSlot::Text1,
        SchemeSlot::Background2,
        SchemeSlot::Text2,
        SchemeSlot::Accent1,
        SchemeSlot::Accent2,
        SchemeSlot::Accent3,
        SchemeSlot::Accent4,
        SchemeSlot::Accent5,
        SchemeSlot::Accent6,
    ];
    let own = Ctx::for_master(doc, master);
    let colors: Map<String, Value> = NAMED
        .iter()
        .filter_map(|slot| {
            let color = Color::theme(*slot);
            let name = serde_json::to_value(&color).ok()?.get("theme")?.as_str()?.to_owned();
            Some((name, json!(format!("#{}", own.color(&color, None).hex()))))
        })
        .collect();
    let layouts: Vec<Value> = master
        .layouts
        .iter()
        .map(|layout| {
            let ctx = Ctx::for_layout(doc, master, layout);
            let placeholders: Vec<Value> = layout
                .shapes
                .iter()
                .filter_map(|shape| {
                    let kind = shape.ph.as_ref()?.kind;
                    // What the deck's own footer commands fill is no slide's content.
                    if matches!(kind, PhType::Date | PhType::Footer | PhType::SlideNum | PhType::Header) {
                        return None;
                    }
                    Some(json!({ "placeholder": kind, "frame": frame_json(&resolve::xfrm(&ctx, shape)) }))
                })
                .collect();
            let listed = json!({ "placeholders": placeholders });
            let length = listed.to_string().len();
            if length > *left {
                *left = 0;
                return json!({});
            }
            *left -= length;
            listed
        })
        .collect();
    json!({ "colors": colors, "layouts": layouts })
}

/// `shape` as listed; `on_slide` is its box there when it is a group's member.
fn outlined(ctx: Option<&Ctx>, shape: &Shape, on_slide: Option<kition_slide_geom::Xfrm>, formats: &mut Formats, depth: usize) -> Value {
    let kind = match shape.kind_name() {
        "placeholder" if shape.text_box => "textBox",
        "placeholder" => "shape",
        kind => kind,
    };
    let frame = on_slide.or_else(|| ctx.map(|ctx| resolve::xfrm(ctx, shape))).or(shape.xfrm).unwrap_or_default();
    let mut v = json!({ "id": shape_tool_id(shape), "kind": kind });
    if !shape.name.is_empty() {
        v["name"] = json!(shape.name);
    }
    if let Some(placeholder) = &shape.ph {
        v["placeholder"] = json!(placeholder.kind);
    }
    v["frame"] = frame_json(&frame);
    if let Some(text) = shape.text.as_ref().filter(|text| !text.is_empty()) {
        v["text"] = json!(text.text());
        if let Some(ctx) = ctx {
            looks(&mut v, ctx, shape, text, formats);
        }
    }
    if shape.hidden {
        v["hidden"] = json!(true);
    }
    match &shape.kind {
        ShapeKind::Table(table) => {
            v["cells"] = table.rows.iter().map(|row| row.cells.iter().map(|cell| cell.text.text()).collect::<Vec<_>>()).collect();
            if let Some(ctx) = ctx {
                cell_looks(&mut v, ctx, table, formats);
            }
            let merged = table.rows.iter().enumerate().flat_map(|(row, cells)| {
                cells.cells.iter().enumerate().filter(|(_, cell)| !cell.is_covered() && (cell.grid_span > 1 || cell.row_span > 1)).map(
                    move |(column, cell)| {
                        json!({ "row": row, "column": column, "rowSpan": cell.row_span.max(1), "columnSpan": cell.grid_span.max(1) })
                    },
                )
            });
            let merged: Vec<Value> = merged.collect();
            if !merged.is_empty() {
                v["merged"] = json!(merged);
            }
        }
        ShapeKind::Chart(chart) => {
            v["title"] = json!(chart.title);
            let spec = json!(kition_slide_model::chart::spec_of(chart));
            let series: Vec<Value> =
                spec["series"].as_array().into_iter().flatten().map(|series| json!({ "name": series["name"], "values": series["values"] })).collect();
            if series.iter().filter_map(|series| series["values"].as_array()).map(Vec::len).sum::<usize>() <= POINTS {
                v["categories"] = spec["categories"].clone();
                v["series"] = json!(series);
            }
        }
        ShapeKind::Picture { .. } if !shape.alt_text.is_empty() => v["altText"] = json!(shape.alt_text),
        ShapeKind::Group { children, child } if depth < 8 => {
            v["children"] = children
                .iter()
                .map(|member| {
                    let at = super::super::arrange::child_to_parent(&frame, child, &member.xfrm.unwrap_or_default());
                    outlined(ctx, member, Some(at), formats, depth + 1)
                })
                .collect();
        }
        _ => {}
    }
    v
}

/// Names the look of `text`, a shape's: `format` when it has one, else `paragraphs`, each `{text,
/// format}` or, of several looks, `{runs: [{text, format}]}`.
fn looks(v: &mut Value, ctx: &Ctx, shape: &Shape, text: &TextBody, formats: &mut Formats) {
    let paragraphs = named(ctx, shape, text, formats);
    match one_look(&paragraphs) {
        Some(format) => v["format"] = json!(format),
        None => {
            v["paragraphs"] = paragraphs
                .iter()
                .zip(&text.paragraphs)
                .map(|(looks, paragraph)| match &looks[..] {
                    [(_, format)] => json!({ "text": paragraph.text(), "format": format }),
                    runs => json!({ "runs": runs.iter().map(|(text, format)| json!({ "text": text, "format": format })).collect::<Vec<_>>() }),
                })
                .collect();
        }
    }
}

/// Names the look of a table's cells: `format` when they have one, else `cellFormats`, a name for
/// each cell in the places of `cells` (a cell of several looks by its first).
fn cell_looks(v: &mut Value, ctx: &Ctx, table: &kition_slide_model::Table, formats: &mut Formats) {
    let named: Vec<Vec<String>> = table
        .rows
        .iter()
        .enumerate()
        .map(|(r, row)| {
            row.cells
                .iter()
                .enumerate()
                .map(|(c, cell)| {
                    let body = kition_slide_render::table_cell_body(ctx, table, r, c, cell);
                    let shape = kition_slide_render::table_cell_shape(&body);
                    named(ctx, &shape, &body, formats).into_iter().flatten().next().map(|(_, format)| format).unwrap_or_default()
                })
                .collect()
        })
        .collect();
    let mut all = named.iter().flatten();
    match all.next() {
        Some(first) if all.all(|format| format == first) => v["format"] = json!(first),
        _ => v["cellFormats"] = json!(named),
    }
}

/// The one format every run of `paragraphs` has.
fn one_look(paragraphs: &[Vec<(String, String)>]) -> Option<&str> {
    let mut all = paragraphs.iter().flatten().map(|(_, format)| format.as_str());
    let first = all.next()?;
    all.all(|format| format == first).then_some(first)
}

/// Each paragraph's runs with their formats, neighbours of one format joined; an empty paragraph has
/// one, that of the words typed there.
fn named(ctx: &Ctx, shape: &Shape, text: &TextBody, formats: &mut Formats) -> Vec<Vec<(String, String)>> {
    text.paragraphs
        .iter()
        .map(|paragraph| {
            let drawn = drawn(ctx, shape, paragraph);
            let described = super::super::drawing::text_of(&TextBody { paragraphs: vec![drawn], ..Default::default() });
            let Some(mut described) = described.paragraphs.into_iter().next() else { return Vec::new() };
            let runs = std::mem::take(&mut described.runs);
            let whole = set(json!(described));
            let mut out: Vec<(String, String)> = Vec::new();
            for run in runs {
                let mut look = json!(run);
                if let Some(look) = look.as_object_mut() {
                    look.remove("text");
                }
                let mut format = Map::new();
                for (name, members) in [("paragraph", whole.clone()), ("text", set(look))] {
                    if !members.is_empty() {
                        format.insert(name.into(), Value::Object(members));
                    }
                }
                let name = formats.name(Value::Object(format));
                match out.last_mut() {
                    Some((text, last)) if *last == name => text.push_str(&run.text),
                    _ => out.push((run.text, name)),
                }
            }
            out
        })
        .collect()
}

/// `paragraph` with what it and its runs inherit written out.
fn drawn(ctx: &Ctx, shape: &Shape, paragraph: &Paragraph) -> Paragraph {
    let mut out = paragraph.clone();
    out.props = resolve::para(ctx, shape, paragraph);
    if out.runs.is_empty() {
        out.runs.push(kition_slide_model::text::Run { props: paragraph.end_props.clone(), ..Default::default() });
    }
    for run in &mut out.runs {
        run.props = resolve::run(ctx, shape, paragraph, &run.props);
    }
    out
}

/// The members of `look` that say something: those at rest (`false`, 0, `none`, aligned left, no
/// space between lines or paragraphs but the font's) are left out.
fn set(look: Value) -> Map<String, Value> {
    let Value::Object(mut members) = look else { return Map::new() };
    members.retain(|name, member| match member {
        Value::Null | Value::Bool(false) => false,
        Value::Number(n) => n.as_f64() != Some(if name == "lineSpacing" { 1.0 } else { 0.0 }),
        Value::String(word) => word != "none" && !(name == "align" && word == "left"),
        // No bullet, and a space of no points.
        Value::Object(value) if value.get("kind").is_some_and(|kind| kind == "none") => false,
        Value::Object(value) if name.starts_with("space") => value.get("points").and_then(Value::as_f64) != Some(0.0),
        Value::Object(value) => !value.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Bool(true) => true,
    });
    members
}
