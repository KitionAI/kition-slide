//! File menu: new, open, save, export, close, properties.

use kition_office_core::encryption::{self, EncryptionError};
use kition_slide_model::{Rect, Rgba, ShapeId, SlideFile, defaults};
use serde_json::{Value, json};

use super::*;
use crate::opened::Opened;
use crate::reach::Written;
use crate::{DocState, EngineError, Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(noundo "file.new", "New slide", ["File"], Some("Cmd+N"), "{theme?: name, slideSize?: {width: pt, height: pt}, blank?: bool}", always, new),
        cmd!(noundo "file.open", "Open…", ["File"], Some("Cmd+O"), "{path}", always, open),
        cmd!(noundo "file.openBytes", "Open Data", [], None, "{name, data: base64}", always, open_bytes),
        cmd!(noundo "file.save", "Save", ["File"], Some("Cmd+S"), "{path?, format?: kslide|pptx}", has_doc, save),
        cmd!(noundo "file.saveAs", "Save As…", ["File"], Some("Cmd+Shift+S"), "{path, format?: kslide|pptx|potx}", has_doc, save_as),
        cmd!(query "file.saveBytes", "Save to Data", [], None, "{format?: kslide|pptx} → {data: base64}", has_doc, save_bytes_cmd),
        cmd!(
            noundo "file.export",
            "Export…",
            ["File"],
            None,
            "{format: pdf|png|jpg|txt|mp4|pptx, path?, pages?: \"1-3,5\", scale?, fps?, secondsPerSlide?, audio?, quality?, dpi?, layout?: slides|notes|handouts, perPage?: 1|2|3|4|6|9, includeHidden?, textLayer?, frame?} → {data, extension, bytes, note?} | {outputs} | {path, bytes, note?} | {files}",
            has_doc,
            export
        ),
        cmd!(noundo "file.saveCopy", "Save a Copy…", ["File"], None, "{path?} → {path, bytes} | {data, extension, bytes}", has_doc, save_copy),
        cmd!(
            query "file.print",
            "Print…",
            ["File"],
            None,
            "{pages?: \"1-3,5\", copies?: int, layout?: slides|notes|handouts, perPage?: 1|2|3|4|6|9} → {data, extension, bytes}",
            has_doc,
            print
        ),
        cmd!(query "file.render", "Render Slide", [], None, "{target?: {slide?, slideId?, part?, objectId?, path?}, scale?, maxSize?, edit?: bool, click?: n (as the slide show shows it after n clicks)} → {png: base64, pixelWidth, pixelHeight, slide, slideId, scale, clicks}", has_doc, render),
        cmd!(noundo "file.close", "Close", ["File"], Some("Cmd+W"), "{}", has_doc, close),
        cmd!(
            "file.properties",
            "Properties",
            ["File"],
            None,
            "{set?: {title?, subject?, author?, keywords?, description?, category?, company?}} → {facts: [{label, value}], metadata}",
            has_doc,
            properties
        ),
        cmd!(noundo "file.recovery.save", "Save AutoRecover Information", [], None, "{} → {written}", has_doc, recovery_save),
        cmd!(query "file.recovery.list", "Recovered slide files", [], None, "{} → [{uid, path, title, saved}]", always, recovery_list),
        cmd!(noundo "file.recovery.open", "Open Recovered slide files", [], None, "{} → {opened: [document index]}", always, recovery_open),
        cmd!(noundo "file.recovery.discard", "Discard Recovered slide files", [], None, "{uid?: u64 (one entry, as file.recovery.list answers it; without uid, every entry)}", always, recovery_discard),
        cmd!(noundo "file.revert", "Revert", [], None, "{}", has_file, revert),
        cmd!(noundo "window.next", "Next Window", ["Window"], Some("Cmd+`"), "{index?}", has_doc, next_window),
    ]
}

fn theme_named(name: &str) -> Option<kition_slide_model::Theme> {
    kition_slide_model::theme::builtin_themes().into_iter().find(|t| t.name.eq_ignore_ascii_case(name))
}

fn new(s: &mut Session, p: &Value) -> Result<Value> {
    let theme = str_param(p, "theme").and_then(theme_named).unwrap_or_else(kition_slide_model::theme::default_theme);
    let size = p
        .get("slideSize")
        .and_then(|v| Some(kition_slide_geom::Size::new(v.get("width")?.as_f64()?, v.get("height")?.as_f64()?)))
        .filter(|s| s.width >= 1.0 && s.height >= 1.0 && s.width < 5000.0 && s.height < 5000.0)
        .unwrap_or(defaults::WIDE);
    let mut doc = defaults::blank_slide_file(size, theme, !bool_or(p, "blank", false));
    as_stored(&mut doc);
    // A new presentation is a new document from the start: a later KDM state (and a `.kslide`
    // saved before one) takes this id. A `.pptx` carries none (document-data A1).
    doc.doc_id = Some(kdm_model::kition_kit::kdm::DocId::new().to_string());
    let title = s.next_untitled();
    let i = s.add_document(DocState::new(doc, None, title));
    Ok(json!({"document": i}))
}

/// Recognise and read slide bytes (native, PPTX).
pub fn open_slide_file(name: &str, bytes: &[u8]) -> Result<SlideFile> {
    read_slide_file(name, bytes).map(|(p, _)| p)
}

/// [`open_slide_file`], with what a PowerPoint file calls its parts ([`crate::opened`]).
fn read_slide_file(name: &str, bytes: &[u8]) -> Result<(SlideFile, Option<kition_slide_pptx::Names>)> {
    if kdm_model::kslide::is_kslide(bytes) {
        // Kition Slide's own file: the slides its content holds (S2).
        let mut p = kdm_model::kslide::decode(bytes).map_err(|e| EngineError::Other(e.to_string()))?;
        as_stored(&mut p);
        return Ok((p, None));
    }
    if kition_slide_pptx::sniff(bytes) {
        let (mut p, names) = kition_slide_pptx::import_named(bytes).map_err(|e| EngineError::Other(e.to_string()))?;
        kition_slide_format::repair(&mut p);
        super::media::read_clip_sizes(&mut p);
        as_stored(&mut p);
        return Ok((p, Some(names)));
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".txt") || lower.ends_with(".md") {
        let text = String::from_utf8_lossy(bytes);
        let mut p = defaults::blank_slide_file(defaults::WIDE, kition_slide_model::theme::default_theme(), false);
        kition_slide_format::outline_to_slides(&mut p, &text);
        if p.slides.is_empty() {
            p = defaults::new_slide_file(None);
        }
        return Ok((p, None));
    }
    Err(EngineError::Other(format!("{name}: not a slide file Kition Slide can read")))
}

/// An opened deck as its file stores it (`stored`): written and read again, it reads the same.
/// The receipts of its shrink-to-fit results, which no file stores, are recomputed.
pub(crate) fn as_stored(p: &mut SlideFile) {
    // The deck's own fonts draw the text laid out below.
    crate::embedded_fonts::register(p);
    crate::stored::settle(p, None);
    crate::autofit::receipts(p);
}

/// The document stem used by the editor and by numbered picture exports.
/// A source named just `.kslide` gets the same fallback as the export dialog.
pub fn document_stem(name: &str) -> &str {
    let leaf = std::path::Path::new(name).file_name().and_then(|part| part.to_str()).unwrap_or(name);
    let stem = match leaf.rsplit_once('.') {
        Some((stem, extension)) if !extension.is_empty() => stem,
        _ => leaf,
    };
    if stem.trim().is_empty() { "Slides" } else { stem }
}

pub fn add_opened(s: &mut Session, name: &str, path: Option<String>, p: SlideFile) -> usize {
    s.add_document(DocState::new(p, path, document_stem(name).to_owned()))
}

/// Reads the slide file `bytes` called `name` and opens it, to be saved to `path`. What nobody
/// changes in a PowerPoint file is saved as it has it ([`crate::opened`]).
pub fn open_file(s: &mut Session, name: &str, path: Option<String>, bytes: &[u8]) -> Result<usize> {
    let st = read_document(name, path, bytes)?;
    Ok(s.add_document(st))
}

/// The document [`open_file`] opens.
pub fn read_document(name: &str, path: Option<String>, bytes: &[u8]) -> Result<DocState> {
    read_locked_document(name, path, bytes, None)
}

/// [`read_document`] for a file that may open only with a password, which is `password`: the document
/// keeps it for its saves. One that the file does not need is ignored.
pub fn read_locked_document(name: &str, path: Option<String>, bytes: &[u8], password: Option<&str>) -> Result<DocState> {
    let package = unlocked(name, bytes, password)?;
    let bytes = package.as_deref().unwrap_or(bytes);
    let (p, names) = read_slide_file(name, bytes)?;
    let mut st = DocState::new(p, path, document_stem(name).to_owned());
    st.password = password.filter(|_| package.is_some()).map(encryption::Password::new);
    if let Some(names) = names {
        st.opened = Opened::read(bytes, names, st.doc.clone());
    }
    Ok(st)
}

/// The file inside one that opens only with a password, which is `password`; `None` for a file anybody
/// opens.
fn unlocked(name: &str, bytes: &[u8], password: Option<&str>) -> Result<Option<Vec<u8>>> {
    if !encryption::is_encrypted(bytes) {
        return Ok(None);
    }
    encryption::decrypt(bytes, password).map(Some).map_err(|error| match error {
        EncryptionError::PasswordRequired => EngineError::PasswordRequired(name.into()),
        EncryptionError::WrongPassword => EngineError::WrongPassword(name.into()),
        damaged => EngineError::Other(format!("{name} is password-protected and can't be read: {damaged}")),
    })
}

/// Refuses a file in `format` of a presentation that opens only with a password when that format has no
/// place for one: everybody could read it.
pub fn keeps_password(st: &DocState, format: &str) -> Result<()> {
    if st.password.is_none() || matches!(format, "pptx" | "potx" | "ppsx") {
        return Ok(());
    }
    Err(EngineError::Other(format!(
        "This presentation opens only with its password, and a file in the format {format} has no place for one. Save it as a PowerPoint presentation (.pptx)."
    )))
}

/// `bytes`, the presentation `st` as a file in `format`, as that file holds them: encrypted when the
/// presentation opens only with a password. A format that has no place for one is refused.
pub fn locked(st: &DocState, format: &str, bytes: Vec<u8>) -> Result<Vec<u8>> {
    let Some(password) = &st.password else { return Ok(bytes) };
    keeps_password(st, format)?;
    encryption::encrypt(&bytes, password.as_str()).map_err(|error| EngineError::Other(format!("the presentation was not saved: {error}")))
}

#[cfg(not(target_arch = "wasm32"))]
fn open(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "path").ok_or_else(|| bad("file.open", "missing `path`"))?;
    crate::disk::need(s, "file.open")?;
    let bytes = std::fs::read(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    if kdm_model::kslide::is_kslide(&bytes) {
        let i = s.open_kslide(path, &bytes, Some(path.to_string()))?;
        return Ok(json!({"document": i, "slides": s.doc()?.doc.slides.len()}));
    }
    let native = kdm_model::kslide::is_kslide(&bytes) || kition_slide_pptx::sniff(&bytes);
    let i = open_file(s, path, native.then(|| path.to_string()), &bytes)?;
    Ok(json!({"document": i, "slides": s.doc()?.doc.slides.len()}))
}
#[cfg(target_arch = "wasm32")]
fn open(_s: &mut Session, _p: &Value) -> Result<Value> {
    Err(EngineError::Other("use file.openBytes in the browser".into()))
}

fn open_bytes(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "name").unwrap_or("Untitled slide");
    let data = str_param(p, "data").and_then(base64_decode).ok_or_else(|| bad("file.openBytes", "missing or invalid base64 `data`"))?;
    if kdm_model::kslide::is_kslide(&data) {
        return Ok(json!({"document": s.open_kslide(name, &data, None)?}));
    }
    let i = open_file(s, name, None, &data)?;
    Ok(json!({"document": i}))
}

/// `doc` as a PowerPoint file has it. A commenter may hold text whose fit is stale (a KDM state
/// stored before an editor's reflow) and may not write its fit: the derived scales are materialized
/// in this export projection only, never in the KDM state (tests/autofit_merge.rs).
pub(crate) fn fitted(doc: &SlideFile) -> SlideFile {
    let mut exported = doc.clone();
    crate::autofit::repair(&mut exported);
    exported
}

/// A [`fitted`] presentation as a PowerPoint file of its own.
pub(crate) fn powerpoint(fitted: &SlideFile, format: &str) -> Result<Vec<u8>> {
    let written = if format == "potx" { kition_slide_pptx::export_template(fitted) } else { kition_slide_pptx::export(fitted) };
    written.map_err(|e| EngineError::Other(e.to_string()))
}

/// Encode the slide in `format` (`kslide`, `pptx`, `potx`, `outline`), as a file of its own; an open
/// presentation is saved over the file it was read from ([`Session::document_bytes`]).
pub fn save_bytes(doc: &SlideFile, format: &str) -> Result<Vec<u8>> {
    match format {
        "pptx" | "potx" | "ppsx" => powerpoint(&fitted(doc), format),
        // As each slide shows them now: its own number, today's date.
        "outline" | "txt" => {
            let opts = kition_slide_render::RenderOpts { now: Some(kition_slide_text::datetime::DateTime::now_local()), ..Default::default() };
            let shown = |index, shape: &_, paragraph: &_| kition_slide_render::shown_paragraph(doc, index, shape, paragraph, &opts);
            Ok(kition_slide_format::slides_to_outline(doc, shown).into_bytes())
        }
        "pdf" => kition_slide_pdf::export(doc, &Default::default()).map_err(|e| EngineError::Other(e.to_string())),
        // Slides with no KDM state of their own: one made for them now (`Session::document_bytes`
        // writes an open document's own KDM state).
        _ => {
            // As the file stores the slides (identities, fit receipts settled), as a file read
            // gives them: what it holds reads back the same.
            let mut stored = doc.clone();
            as_stored(&mut stored);
            kdm_model::kslide::encode(&stored).map_err(|e| EngineError::Other(e.to_string()))
        }
    }
}

/// PDF options from command params: `{layout: slides|notes|handouts, perPage, dpi, includeHidden,
/// textLayer, frame}`, for the slides `slides` (indexes from 0; `None`: every slide but the hidden
/// ones, or every slide with `includeHidden`).
pub fn pdf_options(p: &Value, slides: Option<Vec<usize>>) -> kition_slide_pdf::PdfOptions {
    let mut o = kition_slide_pdf::PdfOptions { layout: kition_slide_pdf::PageLayout::Slides, ..Default::default() };
    o.layout = match str_param(p, "layout").unwrap_or("slides") {
        "notes" => kition_slide_pdf::PageLayout::Notes,
        "handouts" => kition_slide_pdf::PageLayout::Handouts { per_page: p.get("perPage").and_then(whole_of).unwrap_or(6).min(9) as u8 },
        _ => kition_slide_pdf::PageLayout::Slides,
    };
    o.dpi = f64_or(p, "dpi", o.dpi).clamp(36.0, 600.0);
    o.slides = slides;
    o.include_hidden = bool_or(p, "includeHidden", false);
    o.text_layer = bool_or(p, "textLayer", true);
    o.frame_slides = bool_or(p, "frame", true);
    o
}

/// PDF bytes for `doc` with [`pdf_options`] from `p`.
pub fn pdf_bytes(doc: &SlideFile, p: &Value, slides: Option<Vec<usize>>) -> Result<Vec<u8>> {
    kition_slide_pdf::export(doc, &pdf_options(p, slides)).map_err(|e| EngineError::Other(e.to_string()))
}

/// The formats `file.export` writes, as `kit.json`'s `exports` lists them. A `.pptx` is a copy of the
/// whole presentation, for a `.kslide` that has to open elsewhere; a `.kslide` copy is
/// `file.saveCopy`'s.
pub const EXPORT_FORMATS: &[&str] = &["pdf", "png", "jpg", "txt", "mp4", "pptx"];

/// `file.export`'s parameters that apply to some formats only, with those formats (KitCommon
/// CM-F3): given with another format, the call is refused.
pub const EXPORT_FORMAT_PARAMS: &[(&str, &[&str])] = &[
    ("pages", &["pdf", "png", "jpg", "mp4"]),
    ("scale", &["png", "jpg", "mp4"]),
    ("fps", &["mp4"]),
    ("secondsPerSlide", &["mp4"]),
    ("audio", &["mp4"]),
    ("quality", &["jpg"]),
    ("dpi", &["pdf"]),
    ("layout", &["pdf"]),
    ("perPage", &["pdf"]),
    ("includeHidden", &["pdf", "mp4"]),
    ("textLayer", &["pdf"]),
    ("frame", &["pdf"]),
];

/// The handout layouts' slides per page.
pub const PER_PAGE: &[u64] = &[1, 2, 3, 4, 6, 9];
/// The JPEG quality `file.export` writes without `quality`.
pub const JPEG_QUALITY: u8 = 92;
/// The most copies `file.print` makes.
pub const MAX_COPIES: u64 = 999;

/// The value of `key` in `p`, absent when it is not there or `null`.
fn given<'a>(p: &'a Value, key: &str) -> Option<&'a Value> {
    p.get(key).filter(|v| !v.is_null())
}

/// Refuses a call of `command` that gives a parameter outside `known`: no other spelling of a
/// parameter is read.
fn only_known(command: &str, p: &Value, known: &[&str]) -> Result<()> {
    match p {
        Value::Null => Ok(()),
        Value::Object(map) => match map.keys().find(|key| !known.contains(&key.as_str())) {
            Some(other) => Err(bad(command, format!("`{other}` is not a parameter of {command}: it takes {}", known.join(", ")))),
            None => Ok(()),
        },
        other => Err(bad(command, format!("the parameters are {other}: an object"))),
    }
}

/// The slides a range such as `1-3,5` names (counted from 1, whitespace allowed): their indexes
/// from 0, in the order given, each once. A malformed range, or one past the deck's `count`
/// slides, is refused.
pub fn parse_pages(command: &str, text: &str, count: usize) -> Result<Vec<usize>> {
    let plural = if count == 1 { "" } else { "s" };
    let malformed = || bad(command, format!("`pages` is \"{text}\": slides counted from 1, as numbers and ranges separated by commas (\"1-3,5\")"));
    let slide = |part: &str| -> Result<usize> {
        let n = part.trim().parse::<usize>().map_err(|_| malformed())?;
        if n == 0 || n > count {
            return Err(bad(command, format!("`pages` names slide {n}: the deck has {count} slide{plural}, counted from 1")));
        }
        Ok(n - 1)
    };
    let mut out: Vec<usize> = Vec::new();
    for part in text.split(',') {
        if part.trim().is_empty() {
            return Err(malformed());
        }
        let (from, to) = match part.split_once('-') {
            Some((a, b)) => (slide(a)?, slide(b)?),
            None => {
                let n = slide(part)?;
                (n, n)
            }
        };
        if from > to {
            return Err(bad(command, format!("`pages` has the range \"{}\", which runs backwards: write the lower slide first", part.trim())));
        }
        for i in from..=to {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    Ok(out)
}

/// The slides `pages` names in `p`, or `None` without it.
fn pages_param(command: &str, p: &Value, count: usize) -> Result<Option<Vec<usize>>> {
    match given(p, "pages") {
        None => Ok(None),
        Some(Value::String(text)) => parse_pages(command, text, count).map(Some),
        Some(other) => Err(bad(command, format!("`pages` is {other}: a range of slides counted from 1, as a string (\"1-3,5\")"))),
    }
}

/// The slides written when none are named: all but the hidden ones, or those too with `hidden`.
pub(crate) fn slides_shown(doc: &SlideFile, hidden: bool) -> Vec<usize> {
    doc.slides.iter().enumerate().filter(|(_, slide)| hidden || !slide.hidden).map(|(index, _)| index).collect()
}

/// Checks the PDF layout parameters (`layout`, `perPage`) of `command`.
fn check_layout(command: &str, p: &Value) -> Result<()> {
    if let Some(v) = given(p, "layout")
        && !matches!(v.as_str(), Some("slides" | "notes" | "handouts"))
    {
        return Err(bad(command, format!("`layout` is {v}: slides, notes or handouts")));
    }
    if let Some(v) = given(p, "perPage")
        && !v.as_u64().is_some_and(|n| PER_PAGE.contains(&n))
    {
        return Err(bad(command, format!("`perPage` is {v}: the slides on a handout page, 1, 2, 3, 4, 6 or 9")));
    }
    Ok(())
}

/// Checks a number parameter of `command` against its limits.
fn check_number(command: &str, p: &Value, key: &str, min: f64, max: f64, what: &str) -> Result<()> {
    if let Some(v) = given(p, key)
        && !v.as_f64().is_some_and(|x| x.is_finite() && (min..=max).contains(&x))
    {
        return Err(bad(command, format!("`{key}` is {v}: {what}, {min} to {max}")));
    }
    Ok(())
}

/// Checks a boolean parameter of `command`.
fn check_bool(command: &str, p: &Value, key: &str) -> Result<()> {
    match given(p, key) {
        Some(v) if !v.is_boolean() => Err(bad(command, format!("`{key}` is {v}: true or false"))),
        _ => Ok(()),
    }
}

pub fn format_for_path(path: &str) -> &'static str {
    let l = path.to_ascii_lowercase();
    if l.ends_with(".potx") {
        "potx"
    } else if l.ends_with(".pptx") || l.ends_with(".ppsx") {
        "pptx"
    } else if l.ends_with(".png") {
        "png"
    } else if l.ends_with(".jpg") || l.ends_with(".jpeg") {
        "jpeg"
    } else if l.ends_with(".pdf") {
        "pdf"
    } else if l.ends_with(".txt") || l.ends_with(".md") {
        "outline"
    } else {
        "kslide"
    }
}

fn mark_saved(s: &mut Session, path: Option<String>) -> Result<()> {
    let st = s.doc_mut()?;
    st.gave();
    st.mark_saved();
    if path.is_some() {
        st.path = path;
    }
    st.revision += 1;
    let uid = st.uid;
    if let Some(dir) = &s.recovery_dir {
        crate::recovery::discard(dir, uid);
    }
    Ok(())
}

/// Writes `bytes` to `path` for `command`; never when a host owns every file (`crate::disk`).
#[cfg(not(target_arch = "wasm32"))]
fn write_file(s: &Session, command: &str, path: &str, bytes: &[u8]) -> Result<()> {
    crate::disk::need(s, command)?;
    // Write to a temporary sibling then rename, so a failed save never truncates the old file.
    let tmp = format!("{path}.saving");
    std::fs::write(&tmp, bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    std::fs::rename(&tmp, path).map_err(|e| EngineError::Other(format!("{path}: {e}")))
}
#[cfg(target_arch = "wasm32")]
fn write_file(_s: &Session, _command: &str, _path: &str, _bytes: &[u8]) -> Result<()> {
    Err(EngineError::Other("saving to a path is not available in the browser".into()))
}

fn save(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "path").map(String::from).or_else(|| s.active().and_then(|d| d.path.clone()));
    let Some(path) = path else {
        s.ui_requests.push(crate::UiRequest::PickFile { purpose: "saveAs".into() });
        return Ok(json!({"needsPath": true}));
    };
    let format = str_param(p, "format").unwrap_or(format_for_path(&path));
    // The document's own file is written whatever has become of its media; a copy is not.
    let own = format == format_for_path(&path) && s.doc()?.path.as_deref() == Some(&path);
    keeps_password(s.doc()?, format)?;
    let bytes = if own && format != "kslide" { s.own_file_bytes(format)? } else { s.document_bytes(format)? };
    let bytes = locked(s.doc()?, format, bytes)?;
    write_file(s, "file.save", &path, &bytes)?;
    mark_saved(s, Some(path.clone()))?;
    Ok(json!({"path": path, "bytes": bytes.len()}))
}

fn save_as(s: &mut Session, p: &Value) -> Result<Value> {
    if str_param(p, "path").is_none() {
        s.ui_requests.push(crate::UiRequest::PickFile { purpose: "saveAs".into() });
        return Ok(json!({"needsPath": true}));
    }
    save(s, p)
}

fn save_bytes_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let format = str_param(p, "format").unwrap_or("kslide");
    keeps_password(s.doc()?, format)?;
    let bytes = s.document_bytes(format)?;
    let bytes = locked(s.doc()?, format, bytes)?;
    Ok(json!({"data": base64_encode(&bytes), "bytes": bytes.len()}))
}

/// The date `file.render` shows in date fields: fixed, so a render answers the same bytes whenever
/// it runs (2000-01-01).
pub const RENDER_DATE: (i32, u32, u32) = (2000, 1, 1);
/// The largest `scale` `file.render` takes, in pixels per point.
pub const RENDER_MAX_SCALE: f64 = 16.0;
/// The sides `maxSize` may cap a render at, in pixels.
pub const RENDER_MAX_SIZE: std::ops::RangeInclusive<u64> = 16..=8192;

/// The members of a check's target (`slide_check`'s diagnostics): the slide by its id (`part`),
/// and the object on it (`objectId`) or its field (`path`, `<object id>.<field>`).
const CHECK_TARGET: [&str; 3] = ["part", "objectId", "path"];

/// What `file.render` shows around an object it draws, in points.
const OBJECT_MARGIN: f64 = 8.0;
/// What `file.render` shows beside the slide, where an object reaches past its edge.
const BESIDE_SLIDE: Rgba = Rgba { r: 0xE6, g: 0xE6, b: 0xE6, a: 0xFF };

/// What `file.render` draws: a slide, by index from 0, and the object on it to draw instead of the
/// whole slide. `target.slide` (from 1) or `target.slideId` names a slide, a check's target as the
/// check gives it (`{part, objectId, path}`) its object, or the slide its `part` names when it is
/// about the slide itself; else the first slide; never the current one, so the picture depends on
/// the call alone.
fn render_target(doc: &SlideFile, p: &Value) -> Result<(usize, Option<ShapeId>)> {
    const C: &str = "file.render";
    let count = doc.slides.len();
    if count == 0 {
        return Err(bad(C, "the deck has no slides to draw"));
    }
    let target = p.get("target").filter(|t| !t.is_null());
    let mut checked = None;
    let target = match target {
        None => None,
        Some(Value::Object(view)) => {
            if let Some(other) = view.keys().find(|key| !matches!(key.as_str(), "slide" | "slideId" | "id") && !CHECK_TARGET.contains(&key.as_str()))
            {
                return Err(bad(
                    C,
                    format!(
                        "`target.{other}` is not a view it draws: `target` takes `id` (\"slide:<n>\"), `slide` (from 1) or `slideId`, or a slide_check target as it is (`part`, `objectId`, `path`)"
                    ),
                ));
            }
            if view.keys().any(|key| CHECK_TARGET.contains(&key.as_str())) {
                if let Some(own) = view.keys().find(|key| !CHECK_TARGET.contains(&key.as_str())) {
                    return Err(bad(
                        C,
                        format!("`target` names the slide twice: give `{own}`, or a check's target (`part`, `objectId`, `path`), not both"),
                    ));
                }
                checked = Some(view);
                None
            } else {
                if view.len() > 1 {
                    return Err(bad(C, "`target` names the slide twice: give `slide` (from 1) or `slideId`"));
                }
                view.iter().next().map(|(key, value)| (key.clone(), value.clone()))
            }
        }
        Some(other) => return Err(bad(C, format!("`target` is {other}: an object, `{{slide: n}}` (from 1) or `{{slideId: id}}`"))),
    };
    if p.get("slide").is_some_and(|v| !v.is_null()) {
        return Err(bad(C, "`slide` is not a parameter: name the slide in `target`, `{slide: n}` (from 1) or `{slideId}`"));
    }
    if let Some(view) = checked {
        return check_target(doc, view);
    }
    let numbered = |n: Option<u64>, shown: &Value| {
        n.and_then(|n| usize::try_from(n).ok()).filter(|n| (1..=count).contains(n)).map(|n| n - 1).ok_or_else(|| {
            bad(C, format!("`target.slide` is {shown}: the deck has {count} slide{}, counted from 1", if count == 1 { "" } else { "s" }))
        })
    };
    let index = match target {
        Some((key, value)) if key == "slide" => numbered(value.as_u64(), &value),
        // The slide by its id, as slide_inspect lists it (`slide:<n>`).
        Some((key, value)) if key == "id" => super::slide_id_of(&value)
            .filter(|_| value.is_string())
            .and_then(|id| doc.slide_index(id))
            .ok_or_else(|| bad(C, format!("`target.id` is {value}: no slide has it; slide ids are the `id`s slide_inspect lists, \"slide:<n>\""))),
        Some((_, value)) => value
            .as_u64()
            .and_then(|id| u32::try_from(id).ok())
            .and_then(|id| doc.slide_index(kition_slide_model::SlideId(id)))
            .ok_or_else(|| bad(C, format!("no slide has id {value}: slide ids are the `id`s slide_inspect lists for the slides"))),
        None => Ok(0),
    }?;
    Ok((index, None))
}

/// What a check's target names (`{part, objectId, path}`, as `slide_check` gives it): the slide
/// `part` names (`slide:<n>`), by index from 0, and the shape `objectId` or `path` names
/// (`shape:<identity>`), which must be on it, or none when they name the slide itself; without
/// `part`, the slide the object is on. A member that names nothing drawable is refused, naming the
/// member.
fn check_target(doc: &SlideFile, view: &serde_json::Map<String, Value>) -> Result<(usize, Option<ShapeId>)> {
    const C: &str = "file.render";
    let text = |key: &str, form: &str| -> Result<Option<&str>> {
        match view.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.as_str())),
            Some(other) => Err(bad(C, format!("`target.{key}` is {other}: {form}"))),
        }
    };
    const OBJECT: &str = "an object's id as slide_check gives it, \"shape:<identity>\" or \"slide:<n>\"";
    let part = match text("part", "a slide's id, \"slide:<n>\", as slide_check gives it")? {
        None => None,
        Some(id) => Some(
            id.strip_prefix("slide:").and_then(|n| n.parse::<u32>().ok()).and_then(|n| doc.slide_index(kition_slide_model::SlideId(n))).ok_or_else(
                || {
                    bad(
                        C,
                        format!(
                            "`target.part` is \"{id}\": no slide has it; a slide's id is \"slide:<n>\", as slide_check and slide_inspect give it"
                        ),
                    )
                },
            )?,
        ),
    };
    let object_id = text("objectId", OBJECT)?;
    let path = text("path", "an object's id or its field, \"<object id>.<field>\", as slide_check gives it")?;
    // `path` is the object, or one of its fields (`shape:<identity>.frame`).
    let path_object = path.map(|path| path.split_once('.').map_or(path, |(object, _)| object));
    if let (Some(object), Some(on)) = (object_id, path_object)
        && object != on
    {
        return Err(bad(C, format!("`target.path` \"{}\" is not a field of `target.objectId` \"{object}\"", path.unwrap_or_default())));
    }
    let named = object_id.map(|object| ("objectId", object)).or(path_object.map(|object| ("path", object)));
    let object = match named {
        None => None,
        Some((member, object)) => Some(object_place(doc, object).ok_or_else(|| {
            bad(
                C,
                format!(
                    "`target.{member}` is \"{}\": it names no slide or shape of this deck; it is {OBJECT}",
                    view.get(member).and_then(Value::as_str).unwrap_or(object)
                ),
            )
        })?),
    };
    match (part, object) {
        (Some(part), Some((on, _))) if part != on => {
            let (member, _) = named.unwrap_or(("objectId", ""));
            Err(bad(
                C,
                format!(
                    "`target.{member}` is on slide {} and `target.part` names slide {} (counted from 1): a check's target names one slide",
                    on + 1,
                    part + 1
                ),
            ))
        }
        (_, Some(place)) => Ok(place),
        (Some(index), None) => Ok((index, None)),
        (None, None) => {
            Err(bad(C, "`target` names no slide: a check's target gives `part` (\"slide:<n>\") or the object on it (`objectId`, `path`)"))
        }
    }
}

/// Where the object `id` is: the slide (index from 0) and the shape on it, none for a slide
/// (`slide:<n>`); a shape is `shape:<identity>`, or the address `shape:<slide id>/<n>`.
fn object_place(doc: &SlideFile, id: &str) -> Option<(usize, Option<ShapeId>)> {
    match crate::ToolId::parse(id)? {
        crate::ToolId::Slide(slide) => Some((doc.slide_index(slide)?, None)),
        crate::ToolId::Shape(slide, shape) => {
            let at = doc.slide_index(slide)?;
            kition_slide_model::find_shape(&doc.slides.get(at)?.shapes, shape).map(|shape| (at, Some(shape.id)))
        }
        crate::ToolId::Identity(identity) => doc.slides.iter().enumerate().find_map(|(at, slide)| {
            let mut found = None;
            kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
                if shape.identity == identity {
                    found = Some(shape.id);
                }
            });
            found.map(|shape| (at, Some(shape)))
        }),
    }
}

/// The part of slide `index` the shape `id` covers, in points: its box on the slide with the text
/// drawn past it, and [`OBJECT_MARGIN`] around them.
fn object_area(doc: &SlideFile, index: usize, id: ShapeId) -> Option<Rect> {
    let slide = doc.slides.get(index)?;
    let shape = kition_slide_model::find_shape(&slide.shapes, id)?;
    let ctx = kition_slide_model::resolve::Ctx::for_slide(doc, slide)?;
    let mut own = shape.xfrm.unwrap_or_else(|| kition_slide_model::resolve::xfrm(&ctx, shape));
    if let kition_slide_model::ShapeKind::Table(table) = &shape.kind {
        // A table is as tall as its rows are drawn.
        own.height = own.height.max(kition_slide_render::table_row_heights(&ctx, table, &kition_slide_text::NoFields).iter().sum());
    }
    let mut area = crate::fit::bounds(&out_of_groups(&slide.shapes, id, own));
    // The lines of a group's member are in its group's coordinates, not on the slide.
    if slide.shapes.iter().any(|top| top.id == id) {
        area = crate::fit::text_lines(&ctx, shape).into_iter().fold(area, |area, line| area.union(line));
    }
    let area = area.inflate(OBJECT_MARGIN, OBJECT_MARGIN);
    area.is_finite().then_some(area)
}

/// One slide, or the part of it an object covers, as a PNG, a pure function of the slide file and
/// the call: what `render_target` picks, at `scale` pixels per point (default 1, at most [`RENDER_MAX_SCALE`]), brought down so
/// neither side exceeds `maxSize` pixels, with date fields showing [`RENDER_DATE`]. The current
/// slide, the selection and the clock change nothing in it.
fn render(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.render";
    let st = s.doc()?;
    let doc = &st.doc;
    let (index, object) = render_target(doc, p)?;
    let area = object.and_then(|id| object_area(doc, index, id));
    let longest = match area {
        Some(area) => area.width().max(area.height()),
        None => doc.slide_size.width.max(doc.slide_size.height),
    }
    .max(1.0);
    let mut scale = match p.get("scale").filter(|v| !v.is_null()) {
        None => 1.0,
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0 && *x <= RENDER_MAX_SCALE)
            .ok_or_else(|| bad(C, format!("`scale` is {v}: pixels per point, more than 0 and at most {RENDER_MAX_SCALE}")))?,
    };
    if let Some(v) = p.get("maxSize").filter(|v| !v.is_null()) {
        let max = v.as_u64().filter(|m| RENDER_MAX_SIZE.contains(m)).ok_or_else(|| {
            bad(C, format!("`maxSize` is {v}: the longest side in pixels, {} to {}", RENDER_MAX_SIZE.start(), RENDER_MAX_SIZE.end()))
        })?;
        scale = scale.min(max as f64 / longest);
    }
    // An object can be far larger than the slide it is on.
    scale = scale.min(match area {
        Some(_) => *RENDER_MAX_SIZE.end() as f64 / longest,
        None => kition_slide_render::largest_scale(doc.slide_size),
    });
    let side = |points: f64| (points * scale).round().max(1.0) as u32;
    // The slide show's steps: what plays as the slide comes up, then one per click.
    let playback = kition_slide_render::Playback::new(doc, index);
    let steps = playback.built();
    let clicks = steps.len().saturating_sub(1);
    let click = match p.get("click").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| *n <= clicks).ok_or_else(|| {
            bad(
                C,
                format!(
                    "`click` is {v}: slide {} has {clicks} click{} of animations, so 0 (as it comes up) to {clicks}",
                    index + 1,
                    if clicks == 1 { "" } else { "s" }
                ),
            )
        })?),
    };
    let (y, m, d) = RENDER_DATE;
    let opts = kition_slide_render::RenderOpts {
        scale,
        edit: bool_or(p, "edit", false),
        now: Some(kition_slide_text::datetime::DateTime::new(y, m, d, 0, 0, 0)),
        offset: area.map_or((0.0, 0.0), |area| (-area.x0 * scale, -area.y0 * scale)),
        size: area.map(|area| (side(area.width()), side(area.height()))),
        clear: area.map(|_| BESIDE_SLIDE),
        ..Default::default()
    };
    let img = match click {
        None => kition_slide_render::render_slide(doc, index, &opts),
        Some(n) => {
            let done = &steps[..=n];
            kition_slide_render::render_slide_played(doc, index, &playback, &kition_slide_render::Moment { done, playing: None }, &opts)
        }
    };
    let slide_id = doc.slides.get(index).map(|slide| slide.id);
    Ok(json!({
        "png": base64_encode(&img.to_png()), "pixelWidth": img.width, "pixelHeight": img.height, "slide": index + 1, "slideId": slide_id,
        "scale": scale, "clicks": clicks
    }))
}

/// The slides `slides` (indexes from 0) as pictures in `format` (png or jpg), at `scale` pixels
/// per point and, for jpg, `quality`.
fn slide_pictures(doc: &SlideFile, slides: &[usize], format: &str, scale: f64, quality: u8) -> Vec<Vec<u8>> {
    slides
        .iter()
        .map(|i| {
            let img = kition_slide_render::render_slide(doc, *i, &kition_slide_render::RenderOpts { scale, ..Default::default() });
            if format == "png" { img.to_png() } else { img.to_jpeg(quality) }
        })
        .collect()
}

/// Refuses `key` (the resolution a call gives) when a slide's picture at it is larger than one can
/// be: `scale` is its pixels per point, `unit` what `key` counts in one pixel per point.
fn check_pixels(cmd: &str, p: &Value, key: &str, doc: &SlideFile, scale: f64, unit: f64) -> Result<()> {
    let largest = kition_slide_render::largest_scale(doc.slide_size);
    let Some(given) = given(p, key).filter(|_| scale > largest) else { return Ok(()) };
    let (w, h) = (doc.slide_size.width * scale, doc.slide_size.height * scale);
    Err(bad(
        cmd,
        format!(
            "`{key}` is {given}: a slide of this presentation would be {w:.0} by {h:.0} pixels; a picture has at most {} on a side and {} in all, so the largest `{key}` here is {}",
            kition_slide_render::MAX_SIDE,
            kition_slide_render::MAX_PIXELS,
            (largest * unit * 100.0).floor() / 100.0
        ),
    ))
}

/// The MIME type of an export format.
fn mime_of(format: &str) -> &'static str {
    match format {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "mp4" => "video/mp4",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "text/plain",
    }
}

/// One file's bytes as a call without `path` answers them.
fn file_answer(bytes: &[u8], extension: &str) -> Value {
    json!({"data": base64_encode(bytes), "extension": extension, "bytes": bytes.len()})
}

/// What of a presentation a `.pptx` of it does not hold.
#[derive(Default)]
struct NotInPowerPoint {
    /// The comment threads whose slide is deleted: a file has its threads on its slides.
    threads: usize,
    /// The threads whose object is deleted, which are on their slide there.
    unplaced: usize,
    /// The comments of people with an account, who are in the file by name alone.
    comments: usize,
    /// The pen strokes pressed harder in one place than in another.
    strokes: usize,
    /// The strokes of one point.
    dots: usize,
    /// The pictures of another saturation than their file's: what other programs open shows them as
    /// they are in it (Kition reads its own mark of the saturation there).
    pictures: usize,
    /// The charts other programs show as one of another type, such as a waterfall as columns.
    charts: usize,
}

impl NotInPowerPoint {
    fn of(doc: &SlideFile) -> Self {
        let mut left = NotInPowerPoint { threads: doc.orphans.len(), ..Default::default() };
        let local = crate::kdm_bridge::local_person().principal;
        for thread in doc.slides.iter().flat_map(|slide| &slide.comments) {
            left.unplaced += usize::from(thread.orphan.is_some());
            // The local person nobody signed in is nobody's account.
            let signed = |comment: &&kition_slide_model::Comment| !comment.author_id.is_empty() && comment.author_id != local;
            left.comments += std::iter::once(thread).chain(&thread.replies).filter(signed).count();
        }
        let layouts = doc.masters.iter().flat_map(|master| std::iter::once(&master.shapes).chain(master.layouts.iter().map(|layout| &layout.shapes)));
        for shapes in doc.slides.iter().map(|slide| &slide.shapes).chain(layouts) {
            kition_slide_model::walk(shapes, &mut |shape, _| match &shape.kind {
                kition_slide_model::ShapeKind::Ink { strokes } => {
                    for stroke in strokes {
                        let mut pressures = stroke.points.iter().map(|[.., pressure]| pressure);
                        let first = pressures.next();
                        left.strokes += usize::from(pressures.any(|pressure| Some(pressure) != first));
                        left.dots += usize::from(stroke.points.len() == 1);
                    }
                }
                kition_slide_model::ShapeKind::Picture { fill } => {
                    left.pictures += usize::from(fill.adjust.saturation.is_some_and(|saturation| saturation != 1.0));
                }
                kition_slide_model::ShapeKind::Chart(chart) => left.charts += usize::from(kition_slide_pptx::chart_of_another_type_there(chart)),
                _ => {}
            });
        }
        left
    }

    /// As an agent reads it, and the editor tells the person (`web/src/exportNote.ts` has its words in
    /// the editor's language).
    fn note(&self) -> Option<String> {
        let some = |n: usize, one: &str, more: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {more}")),
        };
        let left: Vec<String> = [
            some(self.threads, "comment thread of a deleted slide", "comment threads of deleted slides"),
            some(self.unplaced, "comment thread", "comment threads").map(|n| format!("the deleted object of {n}: the comments are on the slide")),
            some(self.comments, "comment", "comments").map(|n| format!("the account of who wrote {n}: the name is there")),
            some(self.strokes, "pen stroke", "pen strokes").map(|n| format!("the pressure of {n}")),
            some(self.dots, "pen dot", "pen dots"),
            some(self.pictures, "picture", "pictures").map(|n| format!("the saturation of {n}")),
            some(self.charts, "chart", "charts").map(|n| format!("the type of {n}: other programs show a column, bar, line, area or doughnut chart")),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!left.is_empty()).then(|| format!("The .pptx does not hold {}.", left.join("; ")))
    }
}

/// `file.export`: the slides in `format` (pdf, mp4, png, jpg, txt, the slides' text as an outline, or pptx, the
/// whole presentation as a PowerPoint file, with a `note` of what that does not hold), never changing the presentation. With `path` the file is written (several pictures as
/// `<stem>1.png`, `<stem>2.png`, …); without it one file is answered as base64 `data`, and several
/// pictures as outputs the host takes (`take_output`), named `<title> <slide>.<ext>`. A parameter
/// that does not apply to the format is refused ([`EXPORT_FORMAT_PARAMS`]).
fn export(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.export";
    let mut known = vec!["format", "path"];
    known.extend(EXPORT_FORMAT_PARAMS.iter().map(|(key, _)| *key));
    only_known(C, p, &known)?;
    let format = match given(p, "format") {
        None => return Err(bad(C, format!("missing `format`: one of {}", EXPORT_FORMATS.join(", ")))),
        Some(Value::String(f)) if EXPORT_FORMATS.contains(&f.as_str()) => f.clone(),
        Some(other) => return Err(bad(C, format!("`format` is {other}: one of {}", EXPORT_FORMATS.join(", ")))),
    };
    for (key, formats) in EXPORT_FORMAT_PARAMS {
        if given(p, key).is_some() && !formats.contains(&format.as_str()) {
            return Err(bad(C, format!("`{key}` does not apply to {format}: it is for {}", formats.join(", "))));
        }
    }
    check_number(C, p, "secondsPerSlide", 0.05, 3600.0, "seconds on an untimed slide")?;
    check_bool(C, p, "audio")?;
    if let Some(v) = given(p, "fps")
        && !v.as_u64().is_some_and(|fps| (1..=60).contains(&fps))
    {
        return Err(bad(C, "fps must be a whole number from 1 to 60"));
    }
    check_number(C, p, "scale", 0.01, 16.0, "pixels per point")?;
    check_number(C, p, "dpi", 36.0, 600.0, "the resolution of the PDF's pictures in dots per inch")?;
    if let Some(v) = given(p, "quality")
        && !v.as_u64().is_some_and(|q| (1..=100).contains(&q))
    {
        return Err(bad(C, format!("`quality` is {v}: the JPEG quality, a whole number from 1 to 100")));
    }
    check_layout(C, p)?;
    for key in ["includeHidden", "textLayer", "frame"] {
        check_bool(C, p, key)?;
    }
    let path = match given(p, "path") {
        None => None,
        Some(Value::String(path)) => {
            crate::disk::need(s, C)?;
            Some(path.clone())
        }
        Some(other) => return Err(bad(C, format!("`path` is {other}: a file path"))),
    };
    let st = s.doc()?;
    let count = st.doc.slides.len();
    let pages = pages_param(C, p, count)?;
    // A picture of one slide is the current one's without `pages`.
    let one = matches!(format.as_str(), "png" | "jpg").then(|| vec![st.selection.slide.min(count.saturating_sub(1))]);
    let shown = pages.clone().or(one).unwrap_or_else(|| slides_shown(&st.doc, bool_or(p, "includeHidden", false)));
    match format.as_str() {
        "txt" => {}
        "mp4" => s.media_here(Written::Film(&shown, bool_or(p, "audio", true)))?,
        "pptx" => s.media_here(Written::File)?,
        _ => s.media_here(Written::Pages(&shown))?,
    }
    // The files: (suggested name's slide number, bytes).
    let files: Vec<(Option<usize>, Vec<u8>)> = match format.as_str() {
        "png" | "jpg" => {
            if count == 0 {
                return Err(bad(C, "the deck has no slides to export"));
            }
            // A single-picture format writes the current slide without `pages`.
            let slides = pages.unwrap_or_else(|| vec![st.selection.slide.min(count - 1)]);
            let scale = f64_or(p, "scale", 2.0);
            check_pixels(C, p, "scale", &st.doc, scale, 1.0)?;
            let quality = p.get("quality").and_then(Value::as_u64).map_or(JPEG_QUALITY, |q| q.min(100) as u8);
            let pictures = slide_pictures(&st.doc, &slides, &format, scale, quality);
            slides.into_iter().map(Some).zip(pictures).collect()
        }
        "pdf" => {
            // On notes pages and handouts the slide is as large as its box on the paper.
            if str_param(p, "layout").is_none_or(|layout| layout == "slides") {
                check_pixels(C, p, "dpi", &st.doc, f64_or(p, "dpi", 0.0) / 72.0, 72.0)?;
            }
            vec![(None, pdf_bytes(&st.doc, p, pages)?)]
        }
        "mp4" => vec![(None, movie::encode(&st.doc, p, pages)?)],
        "pptx" => vec![(None, locked(st, "pptx", s.copy_bytes("pptx")?)?)],
        _ => vec![(None, save_bytes(&st.doc, "outline")?)],
    };
    let title = st.title();
    let note = if format == "pptx" { NotInPowerPoint::of(&st.doc).note() } else { None };
    let noted = |mut answer: Value| {
        if let Some(note) = note {
            answer["note"] = json!(note);
        }
        answer
    };
    match path {
        Some(path) => {
            if files.len() == 1 {
                let bytes = &files[0].1;
                write_file(s, C, &path, bytes)?;
                return Ok(noted(json!({"path": path, "bytes": bytes.len()})));
            }
            let mut written = vec![];
            for (k, (_, bytes)) in files.iter().enumerate() {
                let pth = std::path::Path::new(&path);
                let stem = pth.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "Slide".into());
                let ext = pth.extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| format.clone());
                let out = pth.with_file_name(format!("{stem}{}.{ext}", k + 1)).to_string_lossy().to_string();
                write_file(s, C, &out, bytes)?;
                written.push(out);
            }
            Ok(json!({"files": written}))
        }
        None if files.len() == 1 => Ok(noted(file_answer(&files[0].1, &format))),
        None => {
            s.outputs.clear();
            let outputs: Vec<_> = files
                .into_iter()
                .map(|(slide, bytes)| {
                    let name = format!("{title} {}.{format}", slide.map_or(0, |i| i + 1));
                    s.outputs.keep(bytes, &name, mime_of(&format))
                })
                .collect();
            Ok(kdm_model::kition_kit::outputs::answer(&outputs))
        }
    }
}

/// `file.saveCopy`: the presentation in the kit's own format (.kslide), written to `path` or
/// answered as base64 `data`; the open document stays where it is (its path and saved state).
fn save_copy(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.saveCopy";
    only_known(C, p, &["path"])?;
    keeps_password(s.doc()?, "kslide")?;
    let bytes = s.document_bytes_now("kslide")?;
    match given(p, "path") {
        None => Ok(file_answer(&bytes, "kslide")),
        Some(Value::String(path)) => {
            write_file(s, C, path, &bytes)?;
            Ok(json!({"path": path, "bytes": bytes.len()}))
        }
        Some(other) => Err(bad(C, format!("`path` is {other}: a file path"))),
    }
}

/// `file.print`: the pages to print as one PDF (base64 `data`), for the host's print: the slides
/// `pages` names (else every slide but the hidden ones), `copies` times over, laid out as
/// `layout` (slides, notes pages or handouts of `perPage`).
fn print(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.print";
    only_known(C, p, &["pages", "copies", "layout", "perPage"])?;
    check_layout(C, p)?;
    let copies = match given(p, "copies") {
        None => 1,
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=MAX_COPIES).contains(n))
            .ok_or_else(|| bad(C, format!("`copies` is {v}: a whole number from 1 to {MAX_COPIES}")))?,
    };
    let st = s.doc()?;
    let count = st.doc.slides.len();
    let slides = match pages_param(C, p, count)? {
        Some(slides) => slides,
        None => slides_shown(&st.doc, false),
    };
    if slides.is_empty() {
        return Err(bad(C, "there is no slide to print"));
    }
    s.media_here(Written::Pages(&slides))?;
    let mut repeated = Vec::with_capacity(slides.len() * copies as usize);
    for _ in 0..copies {
        repeated.extend_from_slice(&slides);
    }
    let bytes = pdf_bytes(&st.doc, p, Some(repeated))?;
    Ok(file_answer(&bytes, "pdf"))
}

fn close(s: &mut Session, _p: &Value) -> Result<Value> {
    let Some(i) = s.active_index() else { return Ok(json!({"closed": false})) };
    s.close_document(i);
    Ok(json!({"closed": true}))
}

/// The metadata fields `file.properties` reads and sets.
pub const METADATA: &[&str] = &["title", "subject", "author", "keywords", "description", "category", "company"];

/// A length in points as the facts show it: whole, else to one decimal.
fn points(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 { format!("{}", v.round()) } else { format!("{v:.1}") }
}

/// `file.properties`: the presentation's facts (`facts`: slides, hidden slides, slide size,
/// sections, comments, layouts and masters) and its metadata (`metadata`). Without `set` it reads;
/// with `set` (an object of metadata strings) it changes those fields in one undoable edit, and
/// answers the same.
fn properties(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.properties";
    only_known(C, p, &["set"])?;
    if let Some(set) = given(p, "set") {
        let Some(set) = set.as_object() else {
            return Err(bad(C, format!("`set` is {set}: an object of metadata fields ({})", METADATA.join(", "))));
        };
        for (key, value) in set {
            if !METADATA.contains(&key.as_str()) {
                return Err(bad(C, format!("`set.{key}` is not a metadata field: {}", METADATA.join(", "))));
            }
            if !value.is_string() {
                return Err(bad(C, format!("`set.{key}` is {value}: a string")));
            }
        }
        if !set.is_empty() {
            s.edit(|doc, _| {
                let pr = &mut doc.props;
                for (key, value) in set {
                    let slot = match key.as_str() {
                        "title" => &mut pr.title,
                        "subject" => &mut pr.subject,
                        "author" => &mut pr.author,
                        "keywords" => &mut pr.keywords,
                        "description" => &mut pr.description,
                        "category" => &mut pr.category,
                        _ => &mut pr.company,
                    };
                    *slot = value.as_str().unwrap_or_default().to_string();
                }
                Ok(())
            })?;
        }
    }
    let doc = &s.doc()?.doc;
    let pr = &doc.props;
    let fact = |label: &str, value: String| json!({"label": label, "value": value});
    let facts = vec![
        fact("Slides", doc.slides.len().to_string()),
        fact("Hidden slides", doc.slides.iter().filter(|slide| slide.hidden).count().to_string()),
        fact("Slide size", format!("{} × {} pt", points(doc.slide_size.width), points(doc.slide_size.height))),
        fact("Sections", doc.sections.len().to_string()),
        fact("Comments", (doc.slides.iter().map(|slide| slide.comments.len()).sum::<usize>() + doc.orphans.len()).to_string()),
        fact("Layouts", doc.masters.iter().map(|master| master.layouts.len()).sum::<usize>().to_string()),
        fact("Masters", doc.masters.len().to_string()),
    ];
    Ok(json!({
        "facts": facts,
        "metadata": {
            "title": pr.title,
            "subject": pr.subject,
            "author": pr.author,
            "keywords": pr.keywords,
            "description": pr.description,
            "category": pr.category,
            "company": pr.company,
        }
    }))
}

/// A presentation that a file holds, which there is something to go back to.
fn has_file(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(crate::DocState::has_file) {
        Ok(())
    } else {
        Err("no file holds this recovered presentation yet: save it first".into())
    }
}

fn revert(s: &mut Session, _p: &Value) -> Result<Value> {
    let st = s.doc_mut()?;
    st.back_to_file();
    st.history = crate::History { limit: st.history.limit, pushed: st.history.pushed, ..Default::default() };
    st.revision += 1;
    ok()
}

fn next_window(s: &mut Session, p: &Value) -> Result<Value> {
    let n = s.documents().len();
    if n == 0 {
        return ok();
    }
    let i = index_param(p, "index", "window.next")?.unwrap_or_else(|| (s.active_index().unwrap_or(0) + 1) % n);
    s.set_active(i.min(n - 1));
    ok()
}

fn recovery_dir(s: &Session) -> Result<std::path::PathBuf> {
    crate::disk::need(s, "file.recovery")?;
    s.recovery_dir.clone().ok_or_else(|| EngineError::Other("no recovery folder is set".into()))
}

fn recovery_save(s: &mut Session, _p: &Value) -> Result<Value> {
    let dir = recovery_dir(s)?;
    Ok(json!({"written": crate::recovery::save(s, &dir)?}))
}

fn recovery_list(s: &mut Session, _p: &Value) -> Result<Value> {
    let dir = recovery_dir(s)?;
    Ok(Value::Array(
        crate::recovery::list(&dir)
            .into_iter()
            .map(|(uid, mut m)| {
                if let Some(o) = m.as_object_mut() {
                    o.insert("uid".into(), json!(uid));
                }
                m
            })
            .collect(),
    ))
}

fn recovery_open(s: &mut Session, _p: &Value) -> Result<Value> {
    let dir = recovery_dir(s)?;
    Ok(json!({"opened": crate::recovery::open(s, &dir)?}))
}

/// Discards the entry `uid` names (the number `file.recovery.list` answers), or every entry when
/// `uid` is left out. A `uid` that is given but names no entry (of another type, `null`, or of an
/// entry that is not there) is refused and discards nothing: it never falls back to all of them.
fn recovery_discard(s: &mut Session, p: &Value) -> Result<Value> {
    let dir = recovery_dir(s)?;
    let entries = crate::recovery::list(&dir);
    match p.get("uid") {
        Some(given) => {
            let uid = given.as_u64().filter(|uid| entries.iter().any(|(entry, _)| entry == uid)).ok_or_else(|| {
                bad(
                    "file.recovery.discard",
                    format!("`uid` is {given}, which names no recovery entry: give a uid as file.recovery.list answers it (a number), or leave `uid` out to discard every entry"),
                )
            })?;
            crate::recovery::discard(&dir, uid);
        }
        None => {
            for (uid, _) in entries {
                crate::recovery::discard(&dir, uid);
            }
        }
    }
    ok()
}
