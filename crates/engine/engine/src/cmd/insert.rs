//! Insert tab: shapes, text boxes, pictures, tables, charts, audio, video, art text, fields.

use kition_slide_color::SchemeSlot;
use kition_slide_geom::Xfrm;
use kition_slide_model::chart::{ChartExt, LegendPos, NumberData, PlotKind, SeriesExt, SeriesName};
use kition_slide_model::style::PictureFill;
use kition_slide_model::text::{Autofit, RunKind, TextBody, TextBodyExt as _};
use kition_slide_model::{Chart, Color, Fill, Geom, MediaClip, Shape, ShapeId, ShapeKind, Table};
use serde_json::{Value, json};

use super::*;
use crate::{EngineError, Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "shape.insert",
            "Shapes",
            ["Insert", "Illustrations"],
            None,
            "{preset: str (a preset name: rect, roundRect, ellipse, triangle, rightArrow, star5, …; see shape.presets), frame?: {x: pt, y: pt, width: pt, height: pt, rotation?: deg, flipH?: bool, flipV?: bool} (rotation clockwise), text?: str, adjust? (the preset's adjust values by guide name, as geometry.adjust reads them)} → {id}",
            has_slide,
            insert_shape
        ),
        cmd!(query "shape.presets", "Shape Gallery", [], None, "{} → [{name, label, category}]", always, presets),
        cmd!(
            "textBox.insert",
            "Text Box",
            ["Insert", "Text"],
            None,
            "{frame?: {x: pt, y: pt, width: pt, height: pt}, text?: string} → {id}",
            has_slide,
            text_box
        ),
        cmd!(
            "image.insert",
            "Picture from File…",
            ["Insert", "Images", "Pictures"],
            None,
            "{path? | data: base64, name?, frame?: {x: pt, y: pt, width: pt, height: pt}} → {id}",
            has_slide,
            picture
        ),
        cmd!(
            "table.insert",
            "Table…",
            ["Insert", "Tables"],
            None,
            "{rows?, columns? (1 to 75 each; left out: the size of `data`, else 2), frame?: {x: pt, y: pt, width: pt, height: pt}, data?: [[text]] (cell text, row by row; a size given must hold it)} → {id}",
            has_slide,
            table
        ),
        cmd!(
            "chart.insert",
            "Chart…",
            ["Insert", "Illustrations"],
            None,
            "{kind?: column|stackedColumn|percentColumn|bar|stackedBar|percentBar|line|lineMarkers|stackedLine|area|stackedArea|pie|doughnut|scatter|bubble|radar|filledRadar|waterfall|funnel|histogram|pareto|treemap|sunburst|boxWhisker|stock|surface|combo, frame?: {x: pt, y: pt, width: pt, height: pt}, categories?: [..], series?: [{name, values, color?, kind? (combo: column|line|area…), totals? (waterfall: indexes of total points)}], title?: text|null (default with series: one series' name, else none)} → {id}",
            has_slide,
            chart
        ),
        cmd!(
            "audio.insert",
            "Audio from File…",
            ["Insert", "Media", "Audio"],
            None,
            "{path? | data: base64, name?, frame?: {x: pt, y: pt, width: pt, height: pt}} → {id, contentType, duration: ms, pixelWidth, pixelHeight, playable, warning}",
            has_slide,
            audio
        ),
        cmd!(
            "video.insert",
            "Video from File…",
            ["Insert", "Media", "Video"],
            None,
            "{path? | data: base64, name?, frame?: {x: pt, y: pt, width: pt, height: pt}} → {id, contentType, duration: ms, pixelWidth, pixelHeight, playable, warning}",
            has_slide,
            video
        ),
        cmd!("artText.insert", "Art text", ["Insert", "Text"], None, "{text?, style?: 0..} → {id}", has_slide, art_text),
        cmd!("field.insertSlideNumber", "Slide Number", ["Insert", "Text"], None, "{}", has_slide, slide_number),
        cmd!(
            "field.insertDateTime",
            "Date & Time",
            ["Insert", "Text"],
            None,
            "{format?: a Unicode date pattern (\"MMMM d, yyyy\", \"M/d/yyyy h:mm a\"; left out, the language's short date)}",
            has_slide,
            date_time
        ),
        cmd!("symbol.insert", "Symbol", ["Insert", "Symbols"], None, "{text: character(s)}", has_slide, symbol),
        cmd!(
            "link.insert",
            "Link",
            ["Insert", "Links"],
            Some("Cmd+K"),
            "{url?: url | slide?: slide id, tooltip?, text?: shown when nothing is selected, ids?}",
            has_slide,
            hyperlink
        ),
        cmd!(
            "chart.type",
            "Change Chart Type",
            ["Chart Design", "Type"],
            None,
            "{kind: column|stackedColumn|bar|line|area|pie|doughnut|scatter|radar|waterfall|funnel|treemap|combo|… (as chart.insert), id?}",
            has_selection,
            chart_type_cmd
        ),
        cmd!(
            "chart.data",
            "Edit Data",
            ["Chart Design", "Data"],
            None,
            "{categories?: [..], series?: [{name, values, color?, kind?, totals?}], id?}",
            has_selection,
            chart_data
        ),
        cmd!(
            "chart.options",
            "Chart Elements",
            ["Chart Design", "Chart Layouts"],
            None,
            "{title?: string|null, legend?: top|bottom|left|right|topRight|null, dataLabels?: bool, gridlines?: bool, palette?: colorful1..colorful4|monochrome1..monochrome13, colors?: [color] (one per series, or per point when coloured by point), gapWidth?: 0..500 (%), overlap?: -100..100 (%), id?}",
            has_selection,
            chart_options
        ),
        cmd!(
            "smartGraphic.insert",
            "Smart graphics",
            ["Insert", "Illustrations"],
            None,
            "{kind: list|process|cycle|hierarchy|pyramid|matrix, items: [text], frame?: {x: pt, y: pt, width: pt, height: pt}} → {id} (a group: format it, or its shapes, as a whole)",
            has_slide,
            smart_graphic
        ),
        cmd!(
            "actionButton.insert",
            "Action Buttons",
            ["Insert", "Illustrations"],
            None,
            "{kind: back|forward|beginning|end|home|information|return|movie|document|sound|help|custom, frame?: {x: pt, y: pt, width: pt, height: pt}} → {id}",
            has_slide,
            action_button
        ),
    ]
}

/// Default size for a click-inserted shape (1 inch square).
fn default_rect(s: &Session, w: f64, h: f64) -> Xfrm {
    let size = s.active().map(|d| d.doc.slide_size).unwrap_or(kition_slide_model::defaults::WIDE);
    Xfrm::new((size.width - w) / 2.0, (size.height - h) / 2.0, w, h)
}

pub(crate) fn add_shape(s: &mut Session, shape: Shape, select: bool) -> Result<ShapeId> {
    add_shape_on(s, shape, select, None)
}

/// [`add_shape`] on the part `on` names (a layout, a master or the slides; else the part being
/// edited). It is selected when `select` is set and `on` is the part being edited.
pub(crate) fn add_shape_on(s: &mut Session, mut shape: Shape, select: bool, on: Option<crate::Target>) -> Result<ShapeId> {
    s.edit(|doc, edited| {
        let mut part = edited.clone();
        if let Some(target) = on {
            part.target = target;
        }
        let select = select && part.target == edited.target;
        let sel = &part;
        shape.id = ShapeId(doc.alloc_id());
        if shape.name.is_empty() {
            let base = match &shape.kind {
                ShapeKind::Picture { .. } => "Picture".to_string(),
                ShapeKind::Table(_) => "Table".to_string(),
                ShapeKind::Chart(_) => "Chart".to_string(),
                ShapeKind::Media(m) if m.video => "Video".to_string(),
                ShapeKind::Media(_) => "Audio".to_string(),
                _ if shape.text_box => "TextBox".to_string(),
                _ => shape
                    .geom
                    .preset_name()
                    .and_then(kition_slide_geom::preset::info)
                    .map(|i| i.label.split(':').next().unwrap_or(i.label).trim().to_string())
                    .unwrap_or_else(|| "Shape".into()),
            };
            let n = super::current_shapes(doc, sel).map(|v| v.len()).unwrap_or(0) + 1;
            shape.name = format!("{base} {n}");
        }
        let id = shape.id;
        let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad("insert", "no slide"))?;
        list.push(shape);
        if select {
            edited.shapes = vec![id];
            edited.text = None;
        }
        Ok(id)
    })
}

fn insert_shape(s: &mut Session, p: &Value) -> Result<Value> {
    let preset = str_param(p, "preset").unwrap_or("rect");
    let info = kition_slide_geom::preset::info(preset).ok_or_else(|| {
        bad(
            "shape.insert",
            format!("unknown preset `{preset}`: give a name shape.presets lists, such as rect, roundRect, ellipse, triangle, rightArrow, star5"),
        )
    })?;
    let line_like = kition_slide_geom::preset::is_line_like(preset);
    if line_like && str_param(p, "text").is_some_and(|text| !text.is_empty()) {
        return Err(bad("shape.insert", format!("`{preset}` is a line and is inserted without `text`: put a text box beside it")));
    }
    let rect = frame_param(p, "shape.insert")?.unwrap_or_else(|| default_rect(s, 72.0, if line_like { 0.0 } else { 72.0 }));
    let mut geom = kition_slide_model::preset_with(info.name, &[]);
    if let Some(given) = p.get("adjust").filter(|v| !v.is_null()) {
        set_adjust_values(&mut geom, info.name, info.defaults.len(), given)?;
    }
    let mut shape = Shape {
        xfrm: Some(rect),
        geom,
        style: Some(if line_like {
            kition_slide_model::style::line_style(SchemeSlot::Accent1)
        } else {
            kition_slide_model::style::accent_style(SchemeSlot::Accent1)
        }),
        ..Default::default()
    };
    if !line_like {
        shape.text = Some(TextBody { paragraphs: vec![], ..Default::default() });
        if let Some(t) = str_param(p, "text") {
            shape.text = Some(TextBody::plain(&super::table::lines("shape.insert", t)?));
        }
        if let Some(tb) = shape.text.as_mut() {
            for para in &mut tb.paragraphs {
                para.props.align = Some(kition_slide_model::text::Align::Center);
            }
        }
    } else {
        shape.kind = if preset.contains("Connector") { ShapeKind::Connector { start: None, end: None } } else { ShapeKind::Shape };
        if preset == "straightConnector1" {
            shape.line = Some(kition_slide_model::Line {
                tail: Some(kition_slide_model::style::LineEnd { kind: kition_slide_model::style::LineEndKind::Triangle, ..Default::default() }),
                ..Default::default()
            });
        }
    }
    if let (Some(look), false) = (&s.default_look, line_like) {
        super::format::apply_painted(&mut shape, look);
    }
    let id = add_shape(s, shape, true)?;
    Ok(json!({"id": id}))
}

/// `shape.insert`'s `adjust`: the preset's adjust values by guide name, in the form a shape's
/// `geometry.adjust` reads (`{"adj": 16667}`, `{"adj1": 25000, "adj2": 50000}`), in the guide's own units.
fn set_adjust_values(geom: &mut kition_slide_model::Geom, preset: &str, count: usize, given: &Value) -> Result<()> {
    const C: &str = "shape.insert";
    let names: Vec<String> = (0..count).map(|i| kition_slide_model::guide_name(preset, i)).collect();
    let example = names.first().map_or_else(|| "{}".to_owned(), |n| format!("{{\"{n}\": 25000}}"));
    let Some(values) = given.as_object() else {
        return Err(bad(
            C,
            format!("`adjust` is {given}: give the adjust values by guide name, as `geometry.adjust` reads them, for example {example}"),
        ));
    };
    for (name, value) in values {
        let Some(index) = names.iter().position(|n| n == name) else {
            let known = if names.is_empty() { format!("`{preset}` has no adjust values") } else { format!("`{preset}` takes {}", names.join(", ")) };
            return Err(bad(C, format!("`adjust.{name}` is not an adjust value of the preset: {known}")));
        };
        let Some(v) = value.as_f64().filter(|v| v.is_finite()) else {
            return Err(bad(C, format!("`adjust.{name}` is {value}: give a number in the guide's units, for example {example}")));
        };
        kition_slide_model::set_adjust(geom, index, v);
    }
    Ok(())
}

fn presets(_s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(Value::Array(
        kition_slide_geom::preset::CATALOG.iter().map(|i| json!({"name": i.name, "label": i.label, "category": i.category.label()})).collect(),
    ))
}

pub(crate) fn new_text_box(rect: Xfrm, text: &str) -> Shape {
    let mut body = TextBody::plain(text);
    body.wrap = Some(true);
    body.autofit = Some(Autofit::Resize);
    Shape { xfrm: Some(rect), text_box: true, fill: None, text: Some(body), geom: Geom::preset("rect"), ..Default::default() }
}

fn text_box(s: &mut Session, p: &Value) -> Result<Value> {
    let text = text_param(p, "text", "textBox.insert", "a string, the box's text")?.unwrap_or("");
    let rect = frame_param(p, "textBox.insert")?.unwrap_or_else(|| default_rect(s, 216.0, 36.0));
    let mut shape = new_text_box(rect, &super::table::lines("textBox.insert", text)?);
    // Click-to-create (no width) text boxes grow sideways without wrapping.
    if rect.width < 1.0 {
        shape.xfrm = Some(Xfrm { width: 100.0, ..rect });
        if let Some(t) = shape.text.as_mut() {
            t.wrap = Some(false);
        }
    }
    let id = add_shape(s, shape, true)?;
    super::text::fit_text_box(s, id)?;
    if text.is_empty() {
        // Start typing immediately.
        s.select(|_, sel| {
            sel.shapes = vec![id];
            sel.text = Some(crate::TextSel { shape: id, ..Default::default() });
        })?;
    }
    Ok(json!({"id": id}))
}

/// Read media bytes from `data` (base64) or `path` (through the host when it owns every file,
/// `crate::disk`).
pub(crate) fn media_bytes(s: &Session, p: &Value, cmd: &str) -> Result<(String, Vec<u8>)> {
    if let Some(d) = str_param(p, "data") {
        let bytes = base64_decode(d).ok_or_else(|| bad(cmd, "invalid base64 `data`"))?;
        return Ok((str_param(p, "name").unwrap_or("media").to_string(), bytes));
    }
    if let Some(path) = str_param(p, "path") {
        let bytes = crate::disk::read(s, cmd, path)?;
        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "media".into());
        return Ok((name, bytes));
    }
    Err(bad(cmd, "missing `path` or `data`"))
}

/// The sound `cmd` puts on a transition or an animation: `sound` names one of the kit's own
/// ([`crate::sounds`]; null: none), `path` or `data` is a sound file.
pub(crate) fn sound_param(s: &Session, p: &Value, cmd: &str) -> Result<Option<(String, &'static str, Vec<u8>)>> {
    let file = str_param(p, "path").is_some() || str_param(p, "data").is_some();
    match p.get("sound") {
        Some(_) if file => Err(bad(cmd, "give `sound`, or a sound file as `path` or `data`")),
        Some(Value::Null) => Ok(None),
        Some(v) => {
            let made = v.as_str().and_then(|name| Some((format!("{name}.wav"), "audio/wav", crate::sounds::wav(name)?)));
            made.map(Some).ok_or_else(|| bad(cmd, format!("`sound` is {v}: one of {}, or null for none", crate::sounds::SOUNDS.join(", "))))
        }
        None if file => {
            let (name, bytes) = media_bytes(s, p, cmd)?;
            let kind = content_type(&name, &bytes);
            // What a file begins with does not make it a sound: it has one that can be read.
            let bytes = std::sync::Arc::new(bytes);
            let sounds = kind.starts_with("audio/") && kition_slide_media::probe(&bytes).is_ok_and(|info| info.audio.is_some());
            if !sounds {
                return Err(bad(cmd, format!("{name} is not a sound: give a sound file (WAV, MP3, AAC, M4A, FLAC, Ogg, Opus, AIFF, CAF)")));
            }
            Ok(Some((name, kind, std::sync::Arc::unwrap_or_clone(bytes))))
        }
        None => Err(bad(
            cmd,
            format!("give `sound` (one of {}, or null for none), or a sound file as `path` or `data`", crate::sounds::SOUNDS.join(", ")),
        )),
    }
}

pub fn content_type(name: &str, bytes: &[u8]) -> &'static str {
    let l = name.to_ascii_lowercase();
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") {
        "audio/wav"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        "image/tiff"
    } else if bytes.starts_with(b"fLaC") {
        "audio/flac"
    } else if bytes.starts_with(b"OggS") {
        if l.ends_with(".ogv") { "video/ogg" } else { "audio/ogg" }
    } else if bytes.len() > 1 && bytes[0] == 0xFF && bytes[1] & 0xF6 == 0xF0 {
        // ADTS (layer bits 00): AAC.
        "audio/aac"
    } else if bytes.starts_with(b"ID3") || (bytes.len() > 1 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0 && !l.ends_with(".aac")) {
        "audio/mpeg"
    } else if bytes.starts_with(b"FORM") {
        "audio/aiff"
    } else if bytes.get(4..8) == Some(b"ftyp") {
        if l.ends_with(".m4a") || l.ends_with(".m4b") || bytes.get(8..11) == Some(b"M4A") {
            "audio/mp4"
        } else if l.ends_with(".mov") || bytes.get(8..12) == Some(b"qt  ") {
            "video/quicktime"
        } else {
            "video/mp4"
        }
    } else if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        if l.ends_with(".mka") || l.ends_with(".weba") {
            "audio/webm"
        } else if l.ends_with(".mkv") {
            "video/x-matroska"
        } else {
            "video/webm"
        }
    } else if bytes.starts_with(&[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) {
        if l.ends_with(".wmv") || l.ends_with(".asf") { "video/x-ms-wmv" } else { "audio/x-ms-wma" }
    } else if bytes.starts_with(b"caff") {
        "audio/x-caf"
    } else if l.ends_with(".svg") || bytes.windows(4).take(512).any(|w| w == b"<svg") {
        "image/svg+xml"
    } else if l.ends_with(".aac") {
        "audio/aac"
    } else {
        "application/octet-stream"
    }
}

/// Natural size of an image in points (96 dpi), fitted inside the slide.
fn fitted(s: &Session, bytes: &[u8]) -> (f64, f64) {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .map(|(w, h)| (w as f64 * 0.75, h as f64 * 0.75))
        .unwrap_or((288.0, 216.0));
    let size = s.active().map(|d| d.doc.slide_size).unwrap_or(kition_slide_model::defaults::WIDE);
    let k = (size.width * 0.9 / w.max(1.0)).min(size.height * 0.9 / h.max(1.0)).min(1.0);
    (w * k, h * k)
}

/// A `w` × `h` picture scaled to fit inside `b`, keeping its proportions, in the middle of `b`.
fn fit_within(b: Xfrm, w: f64, h: f64) -> Xfrm {
    let k = (b.width / w.max(1e-9)).min(b.height / h.max(1e-9));
    let k = if k.is_finite() && k > 0.0 { k } else { 1.0 };
    let (fw, fh) = (w * k, h * k);
    Xfrm { x: b.x + (b.width - fw) / 2.0, y: b.y + (b.height - fh) / 2.0, width: fw, height: fh, ..b }
}

/// A picture of the image file at `path` on the slide, in `frame` (left out: its own size, fitted
/// to the slide), with alternative text `alt` (left out: none, so the checks ask for it), as one step.
pub(crate) fn picture_shape(s: &mut Session, path: &str, frame: Option<Xfrm>, alt: Option<&str>) -> Result<ShapeId> {
    const CMD: &str = "drawing.insert";
    let (name, bytes) = media_bytes(s, &json!({ "path": path }), CMD)?;
    let ct = content_type(&name, &bytes);
    if !ct.starts_with("image/") {
        return Err(bad(CMD, format!("{name} is not a picture")));
    }
    if ct != "image/svg+xml" && kition_slide_render::decode_image(&bytes).is_none() {
        return Err(EngineError::Other(format!("{name}: the picture can't be read")));
    }
    let (w, h) = fitted(s, &bytes);
    let rect = frame.unwrap_or_else(|| default_rect(s, w, h));
    let media = s.edit(|doc, _| Ok(doc.add_media(&name, ct, bytes)))?;
    let shape = Shape {
        xfrm: Some(rect),
        kind: ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(media) },
        alt_text: alt.unwrap_or_default().to_owned(),
        ..Default::default()
    };
    add_shape(s, shape, true)
}

/// A picture of an image the document already holds (`picture.media` as `drawing.describe` reads
/// it), `frame` its box (left out: the image's size, centred), `alt` its alternative text.
pub(crate) fn picture_of_media(s: &mut Session, media: &str, frame: Option<Xfrm>, alt: Option<&str>) -> Result<ShapeId> {
    const CMD: &str = "drawing.insert";
    let id = media.trim().parse::<u32>().ok().map(kition_slide_model::MediaId);
    let found = id.and_then(|id| s.doc().ok()?.doc.media.iter().find(|item| item.id == id).map(|item| (item.id, item.data.clone())));
    let Some((media, bytes)) = found.filter(|(_, bytes)| !bytes.is_empty()) else {
        return Err(bad(CMD, format!("`picture.media` is \"{media}\": a picture's media as drawing.describe reads it")));
    };
    let (w, h) = fitted(s, &bytes);
    let rect = frame.unwrap_or_else(|| default_rect(s, w, h));
    let shape = Shape {
        xfrm: Some(rect),
        kind: ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(media) },
        alt_text: alt.unwrap_or_default().to_owned(),
        ..Default::default()
    };
    add_shape(s, shape, true)
}

fn picture(s: &mut Session, p: &Value) -> Result<Value> {
    let (name, bytes) = media_bytes(s, p, "image.insert")?;
    let ct = content_type(&name, &bytes);
    if !ct.starts_with("image/") {
        return Err(bad("image.insert", format!("{name} is not a picture")));
    }
    if ct != "image/svg+xml" && kition_slide_render::decode_image(&bytes).is_none() {
        return Err(EngineError::Other(format!("{name}: the picture can't be read")));
    }
    let (w, h) = fitted(s, &bytes);
    // Into a selected empty picture/content placeholder, if there is one.
    let target_ph = s.active().and_then(|d| {
        d.selected_shapes()
            .into_iter()
            .find(|x| {
                // One that holds a picture, a table or a chart is not empty, though it has no text.
                matches!(x.kind, ShapeKind::Shape)
                    && x.ph_type().is_some_and(|k| {
                        matches!(k, kition_slide_model::PhType::Picture | kition_slide_model::PhType::Obj | kition_slide_model::PhType::Body)
                    })
                    && !x.text.as_ref().is_some_and(|t| t.shows_text())
            })
            .map(|x| (x.id, xfrm_of(&d.doc, &d.selection, x), x.ph_type() == Some(kition_slide_model::PhType::Picture)))
    });
    let rect = frame_param(p, "image.insert")?.unwrap_or_else(|| match target_ph {
        // A picture placeholder is filled, the picture cropped to its aspect.
        Some((_, b, true)) => b,
        // A content (or text) placeholder holds the picture whole, as large as fits, in its middle.
        Some((_, b, false)) => fit_within(b, w, h),
        None => default_rect(s, w, h),
    });
    let crop = match (target_ph, frame_param(p, "image.insert")?) {
        (Some((_, _, true)), None) => {
            let (ia, ba) = (w / h.max(1e-9), rect.width / rect.height.max(1e-9));
            if ia > ba {
                let c = (1.0 - ba / ia) / 2.0;
                [c, 0.0, c, 0.0]
            } else {
                let c = (1.0 - ia / ba) / 2.0;
                [0.0, c, 0.0, c]
            }
        }
        _ => [0.0; 4],
    };
    let media = s.edit(|doc, _| Ok(doc.add_media(&name, ct, bytes)))?;
    let shape = Shape {
        xfrm: Some(rect),
        kind: ShapeKind::Picture { fill: PictureFill { crop, ..kition_slide_model::style::picture_fill(media) } },
        ..Default::default()
    };
    if let Some((ph_id, ..)) = target_ph {
        // Replace the placeholder with the picture (it keeps the placeholder link).
        let phv = s.doc()?.shape(ph_id).and_then(|x| x.ph.clone());
        s.edit(|doc, sel| {
            let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad("image.insert", "no slide"))?;
            if let Some(sh) = kition_slide_model::find_shape_mut(list, ph_id) {
                sh.kind = shape.kind.clone();
                sh.xfrm = Some(rect);
                sh.ph = phv.map(|mut p| {
                    p.kind = kition_slide_model::PhType::Picture;
                    p
                });
                sh.text = None;
                // The placeholder's own text described the empty place, not the picture.
                sh.alt_text.clear();
            }
            sel.shapes = vec![ph_id];
            Ok(())
        })?;
        return Ok(json!({"id": ph_id}));
    }
    let id = add_shape(s, shape, true)?;
    Ok(json!({"id": id}))
}

fn table(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "table.insert";
    // `data` sizes the table where `rows` or `columns` is left out; a size given that holds less
    // than `data` is refused rather than cutting it.
    let data = match p.get("data") {
        None | Some(Value::Null) => None,
        Some(Value::Array(rows)) => Some(rows),
        Some(_) => return Err(bad(CMD, "`data` is a list of rows, each a list of cell texts")),
    };
    let data_rows = data.map_or(0, Vec::len);
    let data_cols = data.map_or(0, |rows| rows.iter().filter_map(Value::as_array).map(Vec::len).max().unwrap_or(0));
    let rows = index_param(p, "rows", CMD)?.unwrap_or(if data_rows > 0 { data_rows } else { 2 });
    let cols = index_param(p, "columns", CMD)?.unwrap_or(if data_cols > 0 { data_cols } else { 2 });
    if data_rows > rows || data_cols > cols {
        return Err(bad(
            CMD,
            format!(
                "`data` is {data_rows} rows × {data_cols} columns but the table is {rows} rows × {cols} columns: leave out `rows` and `columns` to size the table from `data`, or give a size that holds it"
            ),
        ));
    }
    if !(1..=75).contains(&rows) || !(1..=75).contains(&cols) {
        return Err(bad(CMD, format!("a table is 1 to 75 rows and 1 to 75 columns, not {rows} × {cols}")));
    }
    let size = s.doc()?.doc.slide_size;
    let w = size.width * 0.8;
    let rh = 40.0;
    let rect =
        frame_param(p, "table.insert")?.unwrap_or(Xfrm::new(size.width * 0.1, (size.height - rh * rows as f64).max(0.0) / 2.0, w, rh * rows as f64));
    let mut t = Table::new(rows, cols, rect.width, rect.height / rows as f64);
    for (r, row) in data.into_iter().flatten().enumerate() {
        let row = row.as_array().ok_or_else(|| bad(CMD, format!("row {r} of `data` is {row}: a list of cell texts")))?;
        for (c, v) in row.iter().enumerate() {
            let text = v.as_str().ok_or_else(|| {
                bad(CMD, format!("row {r}, column {c} of `data` is {v}: a cell's text is a string, such as \"12\" (\"\" for an empty cell)"))
            })?;
            if let Some(cell) = t.cell_mut(r, c) {
                cell.text = TextBody::plain(&super::table::lines(CMD, text)?);
            }
        }
    }
    let id = add_shape(s, Shape { xfrm: Some(rect), kind: ShapeKind::Table(t), ..Default::default() }, true)?;
    Ok(json!({"id": id}))
}

/// The chart types `chart.insert` and `chart.type` take, each as one word.
pub fn chart_types() -> String {
    PlotKind::ALL.map(PlotKind::word).join(", ")
}

/// The chart type named `name`, written as [`PlotKind::word`] writes it; any other name is
/// refused with the names there are.
pub fn chart_type(name: &str, cmd: &str) -> Result<PlotKind> {
    PlotKind::from_word(name).ok_or_else(|| bad(cmd, format!("no chart type `{name}`: one of {}", chart_types())))
}

/// The colour palettes `chart.options` takes (Chart Design ▸ Change Colors).
const PALETTES: &str = "colorful1..colorful4, monochrome1..monochrome13";

fn palette(name: &str) -> Option<String> {
    let ok = |prefix: &str, max: usize| name.strip_prefix(prefix).and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| (1..=max).contains(&n));
    (ok("colorful", 4) || ok("monochrome", 13)).then(|| name.to_string())
}

/// The names along the category axis, from `categories: [text or number]`.
fn categories_param(p: &Value, cmd: &str) -> Result<Option<Vec<String>>> {
    let Some(list) = p.get("categories").filter(|v| !v.is_null()) else { return Ok(None) };
    let list = list.as_array().ok_or_else(|| bad(cmd, format!("`categories` is {list}: a list of names, such as [\"Q1\", \"Q2\"]")))?;
    list.iter()
        .map(|v| match v {
            Value::String(name) => Ok(name.clone()),
            Value::Number(number) => Ok(number.to_string()),
            _ => Err(bad(cmd, format!("`categories` holds {v}: a category is a string or a number, such as \"Q1\" or 2025"))),
        })
        .collect::<Result<_>>()
        .map(Some)
}

/// Series from `series: [{name, values, color?, kind?, totals?}]`.
fn series_param(p: &Value, cmd: &str) -> Result<Option<Vec<kition_slide_model::chart::Series>>> {
    let Some(list) = p.get("series").filter(|v| !v.is_null()) else { return Ok(None) };
    let list = list.as_array().ok_or_else(|| bad(cmd, "`series` is [{name, values, color?, type?, totals?}]"))?;
    let mut out = vec![];
    for sv in list.iter().take(255) {
        let part = |key: &str, form: &str| bad(cmd, format!("`series.{key}` is {}: {form}", sv.get(key).unwrap_or(&Value::Null)));
        let given = |key: &str| sv.get(key).filter(|v| !v.is_null());
        let name = given("name").map(|v| v.as_str().ok_or_else(|| part("name", "a string"))).transpose()?;
        let numbers = "a list of numbers (null for a gap), such as [12, 15.5, null]";
        let values = match given("values") {
            None => vec![],
            Some(Value::Array(values)) if values.iter().all(|v| v.is_null() || v.is_number()) => values.iter().map(Value::as_f64).collect(),
            Some(_) => return Err(part("values", numbers)),
        };
        let mut x = kition_slide_model::chart::Series {
            name: SeriesName::Text(name.unwrap_or("Series").to_string()),
            values: NumberData::Values(values),
            ..Default::default()
        };
        if let Some(c) = sv.get("color").filter(|v| !v.is_null()) {
            x.fill = Some(Fill::solid(colour(cmd, "series.color", c)?));
        }
        if let Some(t) = given("kind") {
            let plot = chart_type(t.as_str().ok_or_else(|| part("kind", "a chart type's name"))?, cmd)?;
            x.kind = Some(plot.kind());
            x.grouping = Some(plot.grouping()).filter(|g| !g.is_clustered());
        }
        if let Some(t) = given("totals") {
            let at = |v: &Value| v.as_u64().and_then(|i| usize::try_from(i).ok());
            let list = t.as_array().and_then(|list| list.iter().map(at).collect::<Option<Vec<usize>>>());
            x.totals = list.ok_or_else(|| part("totals", "a list of the total points' positions, counted from 0"))?;
        }
        out.push(x);
    }
    Ok(Some(out))
}

fn chart(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = chart_type(str_param(p, "kind").unwrap_or("column"), "chart.insert")?;
    let mut c = kition_slide_model::chart::sample(kind);
    if let Some(categories) = categories_param(p, "chart.insert")? {
        c.categories = categories;
    }
    if let Some(series) = series_param(p, "chart.insert")? {
        // A chart given its data has no placeholder title: one series is titled with its name
        // (the automatic title), several have none unless `title` names one.
        c.title = match series.as_slice() {
            [one] if !matches!(kind, PlotKind::Waterfall | PlotKind::Funnel | PlotKind::Treemap) => Some(one.title().to_string()),
            _ => None,
        };
        c.vary_colors = matches!(kind, PlotKind::Pie | PlotKind::Doughnut | PlotKind::Treemap) && series.len() == 1;
        c.series = series;
        if kind == PlotKind::Combo {
            c.set_combo_defaults();
        }
    }
    if p.get("title").is_some() {
        c.title = text_param(p, "title", "chart.insert", "a string, or null for no title")?.map(String::from);
    }
    let size = s.doc()?.doc.slide_size;
    let rect = frame_param(p, "chart.insert")?.unwrap_or(Xfrm::new(size.width * 0.15, size.height * 0.15, size.width * 0.7, size.height * 0.7));
    let id = add_shape(s, Shape { xfrm: Some(rect), kind: ShapeKind::Chart(Box::new(c)), ..Default::default() }, true)?;
    Ok(json!({"id": id}))
}

fn media(s: &mut Session, p: &Value, video: bool) -> Result<Value> {
    let cmd = if video { "video.insert" } else { "audio.insert" };
    let (name, bytes) = media_bytes(s, p, cmd)?;
    let ct = content_type(&name, &bytes);
    let bytes = std::sync::Arc::new(bytes);
    let info = kition_slide_media::probe(&bytes);
    let has_video = info.as_ref().is_ok_and(|i| i.video.is_some());
    let has_audio = info.as_ref().is_ok_and(|i| i.audio.is_some());
    match &info {
        Ok(_) if video && !has_video => return Err(bad(cmd, format!("{name} has no video"))),
        Ok(_) if !video && !has_audio && !has_video => return Err(bad(cmd, format!("{name} has no audio"))),
        // Not something we can read: embed it anyway when the type says it's media (it still
        // round-trips through PPTX), otherwise refuse.
        Err(_) if video && !ct.starts_with("video/") => return Err(bad(cmd, format!("{name} is not a supported video ({ct})"))),
        Err(_) if !video && !ct.starts_with("audio/") => return Err(bad(cmd, format!("{name} is not a supported audio file ({ct})"))),
        _ => {}
    }
    let (duration_ms, width, height, playable) = match &info {
        Ok(i) => {
            let (w, h) = i.video.as_ref().map(|v| (v.width, v.height)).unwrap_or((0, 0));
            (i.duration_ms.min(u32::MAX as u64) as u32, w, h, i.playable())
        }
        Err(_) => (0, 0, 0, false),
    };
    let warning = (!playable).then(|| match &info {
        Ok(i) => {
            let codecs: Vec<&str> = i.audio.iter().map(|a| a.codec.as_str()).chain(i.video.iter().map(|v| v.codec.as_str())).collect();
            format!("{name} was inserted, but it can't be played ({} isn't supported yet)", codecs.join(" / "))
        }
        Err(e) => format!("{name} was inserted, but it can't be played ({e})"),
    });
    let decodable_video = info.as_ref().is_ok_and(|i| i.video.as_ref().is_some_and(|v| v.decodable));
    let poster_png = if video && decodable_video { super::media::poster_png(&bytes, 0) } else { None };
    let size = s.doc()?.doc.slide_size;
    let rect = frame_param(p, if video { "video.insert" } else { "audio.insert" })?.unwrap_or_else(|| {
        if video {
            // Natural size (96 dpi), fitted inside 90 % of the slide and centred.
            let (w, h) =
                if width > 0 && height > 0 { (width as f64 * 0.75, height as f64 * 0.75) } else { (size.width * 0.6, size.width * 0.6 * 9.0 / 16.0) };
            let k = (size.width * 0.9 / w).min(size.height * 0.9 / h).min(1.0);
            let (w, h) = (w * k, h * k);
            Xfrm::new((size.width - w) / 2.0, (size.height - h) / 2.0, w, h)
        } else {
            Xfrm::new((size.width - 48.0) / 2.0, (size.height - 48.0) / 2.0, 48.0, 48.0)
        }
    });
    let data = std::sync::Arc::try_unwrap(bytes).unwrap_or_else(|a| (*a).clone());
    let (media, poster) = s.edit(|doc, _| {
        let media = doc.add_media(&name, ct, data);
        let poster = poster_png.map(|png| doc.add_media(&format!("{name}-poster.png"), "image/png", png));
        Ok((media, poster))
    })?;
    let clip = MediaClip { media, video, poster, volume: 1.0, duration_ms, width, height, ..Default::default() };
    let id = add_shape(s, Shape { xfrm: Some(rect), kind: ShapeKind::Media(clip), ..Default::default() }, true)?;
    if let Some(w) = &warning {
        s.ui_requests.push(crate::UiRequest::Message { text: w.clone() });
    }
    let mut r = json!({"id": id, "contentType": ct, "duration": duration_ms, "pixelWidth": width, "pixelHeight": height, "playable": playable, "warning": warning});
    if let Ok(i) = &info {
        r["probe"] = super::media::probe_json(i);
    }
    Ok(r)
}

fn audio(s: &mut Session, p: &Value) -> Result<Value> {
    media(s, p, false)
}
fn video(s: &mut Session, p: &Value) -> Result<Value> {
    media(s, p, true)
}

fn art_text(s: &mut Session, p: &Value) -> Result<Value> {
    let text = text_param(p, "text", "artText.insert", "a string, the art text")?.unwrap_or("Your text here");
    let size = s.doc()?.doc.slide_size;
    let style = index_param(p, "style", "artText.insert")?.unwrap_or(0);
    let text = super::table::lines("artText.insert", text)?;
    let mut shape = new_text_box(Xfrm::new(size.width * 0.2, size.height * 0.4, size.width * 0.6, 80.0), &text);
    if let Some(t) = shape.text.as_mut() {
        for para in &mut t.paragraphs {
            para.props.align = Some(kition_slide_model::text::Align::Center);
            for r in &mut para.runs {
                r.props.font_size = Some(54.0);
                r.props.bold = Some(style % 2 == 1);
                r.props.fill = Some(Fill::solid(Color::theme(match style % 4 {
                    0 => SchemeSlot::Text1,
                    1 => SchemeSlot::Accent1,
                    2 => SchemeSlot::Accent2,
                    _ => SchemeSlot::Accent4,
                })));
                if style % 3 == 2 {
                    r.props.stroke = Some(kition_slide_model::Line::solid(Color::theme(SchemeSlot::Background1), 1.0));
                }
            }
        }
    }
    let id = add_shape(s, shape, true)?;
    super::text::fit_text_box(s, id)?;
    Ok(json!({"id": id}))
}

fn field_run(s: &mut Session, field: &str, format: Option<&str>, text: &str) -> Result<Value> {
    if s.doc()?.selection.text.is_some() {
        return super::text::insert_field(s, field, format, text);
    }
    // Not editing: turn on the footer field for the slide (Header & Footer).
    let key = if field == "slideNumber" { "slideNumber" } else { "date" };
    s.execute("slide.headerFooter", &json!({key: true}))
}

fn slide_number(s: &mut Session, _p: &Value) -> Result<Value> {
    field_run(s, "slideNumber", None, "‹#›")
}
fn date_time(s: &mut Session, p: &Value) -> Result<Value> {
    // A Unicode date pattern; left out, the language's short date.
    let format = str_param(p, "format").map(str::to_string);
    if let Some(pattern) = &format {
        let sample = kition_slide_text::datetime::DateTime::new(2026, 1, 2, 3, 4, 5);
        if kition_slide_text::datetime::field_text("dateTime", Some(pattern), Some("en-US"), sample).is_none() {
            return Err(bad(
                "field.insertDateTime",
                format!(
                    "`format` is `{pattern}`: a Unicode date pattern of y (year), M (month), d (day), E (weekday), H or h (hour), m (minute), s (second) and a (AM/PM), text in single quotes, for example \"MMMM d, yyyy\" or \"M/d/yyyy h:mm a\""
                ),
            ));
        }
    }
    // Saved with the date it shows now, as the text's language writes it (the text kept where the
    // date can't be computed, and the one shown while the text is edited).
    let text = super::design::date_field_text(format.as_deref(), super::format::current_run(s).lang.as_deref());
    field_run(s, "dateTime", format.as_deref(), &text)
}

fn symbol(s: &mut Session, p: &Value) -> Result<Value> {
    let t = str_param(p, "text").ok_or_else(|| bad("symbol.insert", "missing `text`"))?.to_string();
    if s.doc()?.selection.text.is_none() {
        return Err(bad("symbol.insert", "place the insertion point in text first"));
    }
    super::text::insert_text(s, &t, None)
}

fn hyperlink(s: &mut Session, p: &Value) -> Result<Value> {
    use kition_slide_model::text::{Action, Hyperlink};
    // `display`: what a caret with nothing to link inserts, the address or the slide's title.
    let (action, display) = if let Some(u) = str_param(p, "url") {
        (Action::Url { url: u.to_string() }, u.strip_prefix("mailto:").unwrap_or(u).to_string())
    } else if let Some(given) = p.get("slide") {
        // The slide by its id (not its place), as every readout gives it.
        let slides = &s.doc()?.doc.slides;
        let found = link_slide_id(given).and_then(|id| slides.iter().position(|slide| slide.id.0 == id));
        let i = found.ok_or_else(|| {
            let ids: Vec<String> = slides.iter().map(|slide| format!("\"slide:{}\"", slide.id.0)).collect();
            bad("link.insert", format!("`slide` is {given}: a slide's id, one of {}", ids.join(", ")))
        })?;
        let slide = &slides[i];
        let title = slide.title();
        (kition_slide_model::text::slide_action(slide.id), if title.is_empty() { format!("Slide {}", i + 1) } else { title })
    } else {
        return Err(bad("link.insert", "missing `url` or `slide`"));
    };
    let display = str_param(p, "text").map_or(display, str::to_string);
    let link = Hyperlink { action, tooltip: str_param(p, "tooltip").unwrap_or("").to_string(), highlight_click: false };
    if p.get("id").is_none() && p.get("ids").is_none() && s.doc()?.selection.text.is_some() {
        return super::text::link_text(s, link, &display);
    }
    edit_shapes(s, p, "link.insert", |sh| {
        sh.click = Some(link.clone());
        Ok(())
    })
}

/// The slide id link.insert's `slide` gives: `"slide:<n>"`, as every read lists it (or the number
/// the tool interface makes of it). `None` for anything else (it names no slide).
pub fn link_slide_id(value: &Value) -> Option<u32> {
    super::slide_id_of(value).map(|id| id.0)
}

fn action_button(s: &mut Session, p: &Value) -> Result<Value> {
    use kition_slide_model::text::{Action, Hyperlink};
    const KINDS: &[&str] = &["back", "forward", "beginning", "end", "home", "information", "return", "movie", "document", "sound", "help", "custom"];
    let kind = word_param(p, "kind", "actionButton.insert", KINDS)?.unwrap_or("custom");
    let (preset, action) = match kind {
        "back" => ("actionButtonBackPrevious", Some(Action::PreviousSlide)),
        "forward" => ("actionButtonForwardNext", Some(Action::NextSlide)),
        "beginning" => ("actionButtonBeginning", Some(Action::FirstSlide)),
        "end" => ("actionButtonEnd", Some(Action::LastSlide)),
        "home" => ("actionButtonHome", Some(Action::FirstSlide)),
        "information" => ("actionButtonInformation", None),
        "return" => ("actionButtonReturn", Some(Action::LastViewed)),
        "movie" => ("actionButtonMovie", None),
        "document" => ("actionButtonDocument", None),
        "sound" => ("actionButtonSound", None),
        "help" => ("actionButtonHelp", None),
        _ => ("actionButtonBlank", None),
    };
    let rect = frame_param(p, "actionButton.insert")?.unwrap_or_else(|| default_rect(s, 48.0, 48.0));
    let shape = Shape {
        xfrm: Some(rect),
        geom: Geom::preset(preset),
        style: Some(kition_slide_model::style::accent_style(SchemeSlot::Accent1)),
        click: action.map(|a| Hyperlink { action: a, tooltip: String::new(), highlight_click: true }),
        ..Default::default()
    };
    let id = add_shape(s, shape, true)?;
    Ok(json!({"id": id}))
}

#[allow(dead_code)]
fn _kinds() -> RunKind {
    RunKind::Text
}

/// Edits the chart; its kept part stays as read, and saving patches it (see `kition_slide_model::chart::patched_part`).
fn with_chart(s: &mut Session, p: &Value, cmd: &str, f: impl Fn(&mut Chart) -> Result<()>) -> Result<Value> {
    edit_shapes(s, p, cmd, |sh| match &mut sh.kind {
        ShapeKind::Chart(c) => f(c),
        _ => Err(bad(cmd, format!("shape {} is not a chart: give a chart's `id` (or `ids`)", sh.id.0))),
    })
}

fn chart_type_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let k = chart_type(str_param(p, "kind").ok_or_else(|| bad("chart.type", format!("missing `kind`: one of {}", chart_types())))?, "chart.type")?;
    with_chart(s, p, "chart.type", |c| {
        // Every series takes the new type; a combination gives them the default combination.
        if k != c.plot() {
            for x in &mut c.series {
                x.kind = None;
            }
        }
        c.set_plot(k);
        c.vary_colors = matches!(k, PlotKind::Pie | PlotKind::Doughnut) || c.series.len() == 1 && c.vary_colors;
        Ok(())
    })
}

fn chart_data(s: &mut Session, p: &Value) -> Result<Value> {
    let cats = categories_param(p, "chart.data")?;
    let series = series_param(p, "chart.data")?;
    let given: Vec<(bool, bool, bool)> = p
        .get("series")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|sv| (sv.get("color").is_some(), sv.get("kind").is_some(), sv.get("totals").is_some())).collect())
        .unwrap_or_default();
    with_chart(s, p, "chart.data", |c| {
        if let Some(cs) = &cats {
            c.categories = cs.clone();
        }
        if let Some(se) = &series {
            // Keep series formatting by position.
            let old = std::mem::take(&mut c.series);
            c.series = se
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    let mut x = old.get(i).cloned().unwrap_or_default();
                    x.name = n.name.clone();
                    x.values = n.values.clone();
                    let (color, kind, totals) = given.get(i).copied().unwrap_or_default();
                    if color {
                        x.fill.clone_from(&n.fill);
                    }
                    if kind {
                        x.kind.clone_from(&n.kind);
                        x.grouping = n.grouping;
                    }
                    if totals {
                        x.totals.clone_from(&n.totals);
                    }
                    x
                })
                .collect();
        }
        Ok(())
    })
}

fn chart_options(s: &mut Session, p: &Value) -> Result<Value> {
    let palette = match str_param(p, "palette") {
        Some(name) => Some(palette(name).ok_or_else(|| bad("chart.options", format!("no colour palette `{name}`: {PALETTES}")))?),
        None => None,
    };
    let legend: Option<Option<LegendPos>> = match p.get("legend") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(l) => Some(Some(
            l.as_str()
                .and_then(legend_pos)
                .ok_or_else(|| bad("chart.options", format!("`legend` is {l}: top, bottom, left, right, topRight or null")))?,
        )),
    };
    let colors: Option<Vec<Color>> = match p.get("colors").filter(|v| !v.is_null()) {
        Some(v) => Some(
            v.as_array()
                .ok_or_else(|| bad("chart.options", "`colors` is a list of colours, one per series (per point for a pie)"))?
                .iter()
                .map(|c| colour("chart.options", "colors", c))
                .collect::<Result<_>>()?,
        ),
        None => None,
    };
    let gap = match f64_param(p, "gapWidth") {
        Some(g) if (0.0..=500.0).contains(&g) => Some(g / 100.0),
        Some(g) => return Err(bad("chart.options", format!("`gapWidth` is 0–500 (% of a bar's width), not {g}"))),
        None => None,
    };
    let overlap = match f64_param(p, "overlap") {
        Some(o) if (-100.0..=100.0).contains(&o) => Some(o / 100.0),
        Some(o) => return Err(bad("chart.options", format!("`overlap` is -100–100 (%), not {o}"))),
        None => None,
    };
    with_chart(s, p, "chart.options", |c| {
        if let Some(g) = gap {
            c.gap_width = Some(g);
        }
        if let Some(o) = overlap {
            c.overlap = Some(o);
        }
        if let Some(list) = &colors {
            // Coloured by point (a pie, a single varied series): one colour per point.
            let by_point = c.vary_colors && c.series.len() == 1;
            if by_point {
                if let Some(x) = c.series.first_mut() {
                    for (i, col) in list.iter().enumerate() {
                        x.point_mut(i).fill = Some(Fill::solid(col.clone()));
                    }
                }
            } else {
                let kinds: Vec<PlotKind> = c.series.iter().map(|x| c.series_plot(x)).collect();
                for ((x, col), kind) in c.series.iter_mut().zip(list).zip(kinds) {
                    x.fill = Some(Fill::solid(col.clone()));
                    if !x.stroke.is_empty()
                        || matches!(kind, PlotKind::Line | PlotKind::LineMarkers | PlotKind::StackedLine | PlotKind::Scatter | PlotKind::Radar)
                    {
                        x.stroke.fill = Some(Fill::solid(col.clone()));
                    }
                }
            }
        }
        if let Some(t) = p.get("title") {
            c.title = t.as_str().map(String::from);
        }
        if let Some(l) = &legend {
            c.legend = *l;
        }
        if let Some(v) = bool_param(p, "dataLabels") {
            c.labels.value = v;
        }
        if let Some(v) = bool_param(p, "gridlines") {
            c.set_value_gridlines(v);
        }
        if let Some(v) = &palette {
            c.palette = Some(v.clone());
        }
        Ok(())
    })
}

/// A legend position by its word (`bottom`, `topRight`).
fn legend_pos(name: &str) -> Option<LegendPos> {
    Some(match name {
        "top" => LegendPos::Top,
        "bottom" => LegendPos::Bottom,
        "left" => LegendPos::Left,
        "right" => LegendPos::Right,
        "topRight" => LegendPos::TopRight,
        _ => return None,
    })
}

/// Smart graphics built from shapes (grouped), with our own layouts.
fn smart_graphic(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = word_param(p, "kind", "smartGraphic.insert", &["list", "process", "cycle", "hierarchy", "pyramid", "matrix"])?
        .unwrap_or("process")
        .to_string();
    let items: Vec<String> = match p.get("items").filter(|v| !v.is_null()) {
        None => vec![],
        Some(list) => {
            let list = list.as_array().ok_or_else(|| bad("smartGraphic.insert", format!("`items` is {list}: a list of texts")))?;
            let text =
                |v: &Value| v.as_str().map(String::from).ok_or_else(|| bad("smartGraphic.insert", format!("`items` holds {v}: an item is a string")));
            list.iter().map(text).collect::<Result<_>>()?
        }
    };
    let items = if items.is_empty() { vec!["Text".to_string(); 3] } else { items };
    let n = items.len().clamp(1, 12);
    let items = items.iter().take(n).map(|item| super::table::lines("smartGraphic.insert", item)).collect::<Result<Vec<_>>>()?;
    let size = s.doc()?.doc.slide_size;
    let area = frame_param(p, "smartGraphic.insert")?
        .filter(|r| r.width >= 1.0 && r.height >= 1.0)
        .unwrap_or_else(|| Xfrm::new(size.width * 0.1, size.height * 0.28, size.width * 0.8, size.height * 0.6));
    let slots = [SchemeSlot::Accent1, SchemeSlot::Accent2, SchemeSlot::Accent3, SchemeSlot::Accent4, SchemeSlot::Accent5, SchemeSlot::Accent6];
    let mut shapes: Vec<(String, Xfrm, usize)> = vec![];
    // Connecting lines and arrows drawn with the nodes (no text): (preset, box, accent).
    let mut links: Vec<(String, Xfrm, usize)> = vec![];
    match kind.as_str() {
        "cycle" => {
            // Basic Cycle: nodes round a circle sized to the area, with an arrow between each
            // node and the next, clockwise.
            let side = area.height.min(area.width);
            let chord = if n > 1 { 2.0 * (side * 0.38) * (std::f64::consts::PI / n as f64).sin() } else { side };
            let d = (chord * 0.62).min(side * 0.34);
            let r = (side - d) / 2.0;
            let (cx, cy) = (area.x + area.width / 2.0, area.y + area.height / 2.0);
            for i in 0..n {
                let a = (i as f64 / n as f64 * 360.0 - 90.0).to_radians();
                shapes.push(("ellipse".into(), Xfrm::new(cx + r * a.cos() - d / 2.0, cy + r * a.sin() - d / 2.0, d, d), i));
                if n > 1 {
                    let m = ((i as f64 + 0.5) / n as f64 * 360.0 - 90.0).to_radians();
                    let gap = (chord - d).max(d * 0.3);
                    let (aw, ah) = (gap * 0.55, (gap * 0.55 * 0.6).min(d * 0.3));
                    let mut x = Xfrm::new(cx + r * m.cos() - aw / 2.0, cy + r * m.sin() - ah / 2.0, aw, ah);
                    x.rotation = (m.to_degrees() + 90.0).rem_euclid(360.0);
                    links.push(("rightArrow".into(), x, i));
                }
            }
        }
        "hierarchy" => {
            // A root over a row of children, joined by elbow lines (down, across, down).
            let kids = n.saturating_sub(1).max(1);
            let slot = area.width / kids as f64;
            let w = (slot * 0.8).min(area.width * 0.4);
            let h = area.height * 0.3;
            let root = Xfrm::new(area.x + area.width / 2.0 - w / 2.0, area.y, w, h);
            shapes.push(("roundRect".into(), root, 0));
            for i in 1..n {
                let x = area.x + (i - 1) as f64 * slot + (slot - w) / 2.0;
                let child = Xfrm::new(x, area.y + area.height - h, w, h);
                shapes.push(("roundRect".into(), child, i));
                let from = kition_slide_geom::Point::new(root.x + root.width / 2.0, root.y + root.height);
                let to = kition_slide_geom::Point::new(child.x + child.width / 2.0, child.y);
                links.push(("bentConnector3".into(), crate::connect::connector_xfrm(from, to, true), 0));
            }
        }
        "pyramid" => {
            let h = area.height / n as f64;
            for i in 0..n {
                let w = area.width * 0.25 + area.width * 0.75 * (i as f64 + 1.0) / n as f64;
                shapes.push(("trapezoid".into(), Xfrm::new(area.x + (area.width - w) / 2.0, area.y + i as f64 * h, w, h * 0.95), i));
            }
        }
        "matrix" => {
            let (w, h) = (area.width / 2.0, area.height / 2.0);
            for i in 0..n.min(4) {
                shapes.push((
                    "roundRect".into(),
                    Xfrm::new(area.x + (i % 2) as f64 * w + 4.0, area.y + (i / 2) as f64 * h + 4.0, w - 8.0, h - 8.0),
                    i,
                ));
            }
        }
        "list" => {
            let h = area.height / n as f64;
            for i in 0..n {
                shapes.push(("roundRect".into(), Xfrm::new(area.x, area.y + i as f64 * h, area.width, h * 0.85), i));
            }
        }
        _ => {
            let gap = 24.0;
            let w = (area.width - gap * (n as f64 - 1.0)) / n as f64;
            for i in 0..n {
                shapes.push((
                    if i + 1 < n { "homePlate".into() } else { "roundRect".into() },
                    Xfrm::new(area.x + i as f64 * (w + gap), area.y + area.height * 0.25, w, area.height * 0.5),
                    i,
                ));
            }
        }
    }
    // A diagram is a group: one shape alone cannot be grouped, so refuse before adding any.
    if shapes.len() + links.len() < 2 {
        return Err(bad("smartGraphic.insert", format!("a `{kind}` diagram needs at least two items")));
    }
    let mut ids = vec![];
    for (preset, x, i) in links {
        let slot = slots.get(i % 6).copied().unwrap_or(SchemeSlot::Accent1);
        let sh = if preset == "bentConnector3" {
            Shape {
                xfrm: Some(x),
                geom: Geom::preset(&preset),
                kind: ShapeKind::Connector { start: None, end: None },
                style: Some(kition_slide_model::style::line_style(slot)),
                line: Some(kition_slide_model::Line { width: Some(1.5), ..Default::default() }),
                ..Default::default()
            }
        } else {
            Shape {
                xfrm: Some(x),
                geom: Geom::preset(&preset),
                style: Some(kition_slide_model::style::accent_style(slot)),
                fill: Some(Fill::solid(Color::theme(slot).with(kition_slide_color::transform("tint", 0.6)))),
                line: Some(kition_slide_model::Line { fill: Some(Fill::None), ..Default::default() }),
                ..Default::default()
            }
        };
        ids.push(add_shape(s, sh, false)?.0);
    }
    // Text no larger than lets the longest word fit across a node, so words are not broken.
    let narrowest = shapes.iter().map(|(preset, x, _)| if preset == "ellipse" { x.width * 0.7 } else { x.width } - 14.4).fold(f64::MAX, f64::min);
    let longest = items.iter().take(n).flat_map(|t| t.split_whitespace()).map(|w| w.chars().count()).max().unwrap_or(1).max(1);
    let text_size = (narrowest / (longest as f64 * 0.62)).clamp(8.0, 20.0).floor();
    for (preset, x, i) in shapes {
        let mut sh = Shape {
            xfrm: Some(x),
            geom: Geom::preset(&preset),
            style: Some(kition_slide_model::style::accent_style(slots.get(i % 6).copied().unwrap_or(SchemeSlot::Accent1))),
            ..Default::default()
        };
        let mut body = TextBody::plain(items.get(i).map(|text| text.as_ref()).unwrap_or(""));
        body.autofit = Some(Autofit::Shrink { font_scale: 1.0, line_spacing_reduction: 0.0 });
        for para in &mut body.paragraphs {
            para.props.align = Some(kition_slide_model::text::Align::Center);
            for r in &mut para.runs {
                r.props.font_size = Some(text_size);
            }
        }
        sh.text = Some(body);
        ids.push(add_shape(s, sh, false)?.0);
    }
    let g = s.execute("arrange.group", &json!({"ids": ids}))?;
    if let Some(gid) = g.get("id").and_then(Value::as_u64) {
        // The diagram's frame is its area, as a smart graphic's frame is, not just its shapes' bounds.
        s.edit(|doc, sel| {
            let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad("smartGraphic.insert", "no slide"))?;
            if let Some(sh) = kition_slide_model::find_shape_mut(list, ShapeId(gid as u32))
                && let ShapeKind::Group { child, .. } = &mut sh.kind
            {
                *child = area;
                sh.xfrm = Some(area);
            }
            Ok(())
        })?;
        let _ = s.execute("shape.rename", &json!({"id": gid, "name": format!("Smart graphic ({kind})")}));
    }
    Ok(g)
}
