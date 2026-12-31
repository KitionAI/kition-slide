//! What [`KitDocument::check`](kition_kit::KitDocument::check) reports on slides (KHP
//! A21): pictures and media the slide refers to but does not hold or cannot show, text that does not
//! fit its box or is drawn past the slide's edge, fonts drawn with a substitute, characters no font has, placeholders left
//! empty, shapes off or partly off the slide (measured by [`kition_slide_engine::fit`]), and
//! pictures without alt text, slides the renderer fails on, and effects too large to draw. Shapes
//! are named as `shape:<id>` (the ids the engine's commands take in `ids`) and, when the slide has a
//! KDM state, by their object id (`model.describe`); slides count from 1.
//!
//! Every slide is drawn once, as the show draws it at 1:1 ([`kition_slide_render::probe_slide`]).
//! Natively a renderer panic is caught and reported as `slide.render-failed`; a WebAssembly build
//! cannot catch one (it aborts the worker), which is why the renderer leaves out effects whose
//! extents it cannot draw instead (`slide.effects-dropped`) rather than reaching that panic.
//!
//! Codes: `slide.missing-media`, `slide.unreadable-picture`, `slide.render-failed`,
//! `slide.text-overflow`, `slide.text-overlap`, `slide.effects-dropped`, `slide.font-substituted`,
//! `slide.missing-glyph`, `slide.empty-placeholder`, `slide.off-slide`, `slide.text-off-slide`, `slide.partly-off-slide`,
//! `slide.missing-alt-text`.

use std::collections::{BTreeMap, BTreeSet};

use kition_kit::diagnostics::{Diagnostic, Severity, Target};
use kition_slide_engine::cmd::inspect::slide_tool_id;
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::text::TextBodyExt as _;
use kition_slide_model::{Background, Fill, MediaId, Shape, ShapeId, ShapeKind, SlideFile};
use serde_json::json;

/// One code the check reports: its severity and a one-sentence summary for the catalogue.
pub struct Entry {
    pub code: &'static str,
    pub severity: Severity,
    pub summary: &'static str,
    /// The kind of overflow the code reports (KHP A38, A40: `text` or `off-page`), for the codes
    /// that report one.
    pub overflow: Option<&'static str>,
}

const fn entry(code: &'static str, severity: Severity, summary: &'static str) -> Entry {
    Entry { code, severity, summary, overflow: None }
}

/// An entry whose code reports an overflow of kind `kind`.
const fn overflow(kind: &'static str, entry: Entry) -> Entry {
    Entry { overflow: Some(kind), ..entry }
}

/// Every code [`check`] reports that a file can carry, errors first: the catalogue shipped as
/// `agent/checks.json` (KHP A38), with one conformance fixture per code
/// (`conformance/check-<name>.kslide`). `slide.render-failed` is reported too but has no entry:
/// it needs a renderer panic, which no file is known to cause ([`UNCATALOGUED`]).
pub const CATALOGUE: &[Entry] = &[
    entry("slide.missing-media", Severity::Error, "A picture or media clip names bytes the slide file does not hold, so it shows nothing."),
    entry("slide.unreadable-picture", Severity::Error, "A picture's bytes are not a format the slide can show, so it draws nothing."),
    overflow(
        "text",
        entry(
            "slide.text-overflow",
            Severity::Warning,
            "Text does not fit its box, so it spills over the box's edge; a box that grows to fit its text is reported only when it has a fill or an outline or the text runs on over another object, and slide.text-overlap and slide.text-off-slide report what else it reaches.",
        ),
    ),
    entry("slide.text-overlap", Severity::Warning, "The laid-out lines of two text shapes on a slide overlap, so one is drawn over the other."),
    entry("slide.effects-dropped", Severity::Warning, "A shape's effects are too large to draw, so it is shown without them."),
    entry(
        "slide.font-substituted",
        Severity::Warning,
        "A run's font is not available here, so its text is drawn with a substitute and may wrap differently.",
    ),
    entry("slide.missing-glyph", Severity::Warning, "No font here has a character of the text, so it is drawn as an empty box."),
    overflow("off-page", entry("slide.off-slide", Severity::Warning, "A shape lies entirely outside the slide, so the show never displays it.")),
    overflow("off-page", entry("slide.text-off-slide", Severity::Warning, "Text is drawn past an edge of the slide, so the show cuts it off.")),
    entry("slide.empty-placeholder", Severity::Info, "A placeholder holds no text: the editor shows its prompt and the show shows nothing."),
    entry("slide.missing-alt-text", Severity::Info, "A picture has no alt text for screen readers."),
    entry(
        "slide.partly-off-slide",
        Severity::Info,
        "A shape reaches past an edge of the slide, so the show cuts it there; a deliberate bleed may stay.",
    ),
    entry("slide.small-text", Severity::Info, "Text is too small for the slide size."),
    entry("slide.low-contrast", Severity::Info, "Text has too little contrast against its backing."),
    entry("slide.empty-space", Severity::Info, "The content occupies a small part of the slide."),
    entry("slide.body-underuse", Severity::Info, "The content spans too little of the available body height."),
    entry("slide.overcrowded", Severity::Info, "The amount of text is difficult to read during a presentation."),
    entry("slide.card-empty-fill", Severity::Info, "A filled card has little text for its height or substantial unused space below its text."),
    entry("slide.card-centered-body", Severity::Info, "Multiple lines of card text are centered."),
    entry("slide.footer-position", Severity::Info, "The page number is away from the right margin."),
    entry("slide.background-change", Severity::Info, "The slide background differs from the preceding page."),
    entry("slide.repeated-layout", Severity::Info, "All surveyed content slides use the same arrangement."),
];

/// Codes [`check`] reports that no file is known to produce: a renderer panic.
pub const UNCATALOGUED: &[&str] = &["slide.render-failed"];

/// The catalogue as `agent/checks.json` holds it: code, severity, summary, and its fixture.
pub fn catalogue_json() -> serde_json::Value {
    serde_json::Value::Array(
        CATALOGUE
            .iter()
            .map(|entry| {
                let mut out = json!({
                    "code": entry.code,
                    "severity": entry.severity,
                    "summary": entry.summary,
                    "fixture": format!("check-{}.kslide", entry.code.trim_start_matches("slide.")),
                });
                if let Some(kind) = entry.overflow {
                    out["overflow"] = json!(kind);
                }
                out
            })
            .collect(),
    )
}

/// Everything the slide file's slides show that is worth fixing, errors first. Targets use the
/// same stored tool ids before KDM state initialization and after saving and reopening.
pub fn check(pres: &SlideFile) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let held: BTreeMap<MediaId, &kition_slide_model::MediaItem> = pres.media.iter().map(|item| (item.id, item)).collect();
    for (index, slide) in pres.slides.iter().enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let object = |id: ShapeId| slide.shape(id).filter(|shape| !shape.identity.is_empty()).map(kition_slide_engine::cmd::inspect::shape_tool_id);
        // A shape's target names it by its object id; `path` is the object, or the field of it the
        // finding is about (`<object id>.<field>`), as `set` writes it.
        let on_field = |shape: &Shape, field: Option<&str>| {
            let object_id = object(shape.id);
            Target {
                slide: Some(number),
                path: object_id.as_ref().map(|id| field_path(id, field)),
                object_id: object_id.map(Into::into),
                ..Target::default()
            }
        };
        let on = |shape: &Shape| on_field(shape, None);
        if let Some(Background::Fill { fill: Fill::Picture(picture) }) = &slide.background {
            media(
                &held,
                kition_slide_model::style::picture_media(picture),
                Target {
                    slide: Some(number),
                    path: Some(field_path(&slide_tool_id(slide.id), Some("background"))),
                    object_id: Some(slide_tool_id(slide.id).into()),
                    ..Target::default()
                },
                &mut found,
            );
        }
        let ctx = Ctx::for_slide(pres, slide);
        kition_slide_model::walk(&slide.shapes, &mut |shape, depth| {
            for id in media_of(shape) {
                media(&held, id, on(shape), &mut found);
            }
            if matches!(shape.kind, ShapeKind::Picture { .. }) && shape.alt_text.trim().is_empty() && !shape.decorative {
                found.push(
                    Diagnostic::new(
                        "slide.missing-alt-text",
                        Severity::Info,
                        format!("Picture \"{}\" has no alt text for screen readers.", shape.name),
                    )
                    .on(on_field(shape, Some("altText"))),
                );
            }
            // Group children are placed in their group's own coordinates: only top-level shapes
            // are measured against the slide and laid out.
            if depth > 0 || shape.hidden {
                return;
            }
            let Some(ctx) = &ctx else { return };
            let x = shape.xfrm.unwrap_or_else(|| resolve::xfrm(ctx, shape));
            let mut overflow = Vec::new();
            for finding in kition_slide_engine::fit::findings(pres, slide, number, shape) {
                let severity = if finding.warning { Severity::Warning } else { Severity::Info };
                let mut diagnostic = Diagnostic::new(finding.code, severity, finding.message);
                diagnostic =
                    if finding.code == "slide.text-overflow" { diagnostic.on(on(shape)) } else { diagnostic.on(on_field(shape, Some("frame"))) };
                if let Some((command, params)) = finding.fix {
                    diagnostic = diagnostic.fix(command, Some(params));
                }
                // Reported after the placeholder and region checks, as before.
                if finding.code == "slide.text-overflow" { overflow.push(diagnostic) } else { found.push(diagnostic) }
            }
            if let Some(ph) = &shape.ph
                && !ph.kind.is_footer_kind()
                && shape.text.as_ref().is_none_or(|body| body.text().trim().is_empty() && !body.has_field())
                && matches!(shape.kind, ShapeKind::Shape)
            {
                found.push(
                    Diagnostic::new(
                        "slide.empty-placeholder",
                        Severity::Info,
                        format!("Placeholder \"{}\" is empty: the editor shows its prompt, the show shows nothing.", shape.name),
                    )
                    .on(on(shape))
                    .fix("drawing.delete", Some(kition_slide_engine::fit::fix_params(shape, number, json!({})))),
                );
            }
            region_checks(ctx, shape, x, number, on(shape), &mut found);
            found.extend(overflow);
        });
        if index > 0 && background_appearance(pres, index) != background_appearance(pres, index - 1) {
            found.push(
                Diagnostic::new(
                    "slide.background-change",
                    Severity::Info,
                    format!("Slide {number} changes the deck background. Check the theme and background override."),
                )
                .on(Target { slide: Some(number), ..Target::default() }),
            );
        }
        if let Some(ctx) = &ctx
            && let Some(diagnostic) = body_use(ctx, &slide.shapes, number)
        {
            found.push(diagnostic);
        }
        if let Some(ctx) = &ctx {
            text_overlaps(ctx, &slide.shapes, number, &on, &mut found);
        }
        composition(pres, index, number, &mut found);
        rendered(pres, index, number, &object, &mut found);
        missing_glyphs(pres, index, number, &on, &mut found);
    }
    repeated_layout(pres, &mut found);
    let db = kition_slide_fonts::FontDb::global();
    for family in requested_fonts(pres).into_iter().filter(|family| !db.has_family(family)) {
        let used = db.face(&family, "Regular").family.clone();
        // A metric-compatible stand-in (Carlito for Calibri, Arimo for Arial…) keeps every line
        // where it was: a note. Any other is a warning: the text reflows here and differently in
        // each app without the font (an agent took the note for nothing to do).
        let compatible = METRIC_COMPATIBLE.iter().any(|(asked, stand_in)| family.eq_ignore_ascii_case(asked) && used.eq_ignore_ascii_case(stand_in));
        let (severity, advice) = if compatible {
            (Severity::Info, "with the same metrics, so lines stay where they are")
        } else {
            (
                Severity::Warning,
                "so its lines may wrap differently, and apps without it substitute their own font; use an installed family for the same look everywhere",
            )
        };
        // The family's Chinese, Japanese or Korean text has a face of its own: the stand-in has no such glyphs.
        let east_asian = kition_slide_fonts::east_asian_substitutes(&family).iter().find(|stand_in| db.has_family(stand_in));
        let drawn = match east_asian {
            Some(face) => format!("its East Asian text is drawn with \"{face}\" and its other text with \"{used}\""),
            None => format!("its text is drawn with \"{used}\""),
        };
        found.push(Diagnostic::new("slide.font-substituted", severity, format!("The font \"{family}\" is not available here; {drawn}, {advice}.")));
    }
    // A slide is named by its id (`agent.partIds`): the part a finding is on is `target.part`.
    for diagnostic in &mut found {
        if let Some(number) = diagnostic.target.slide.take() {
            let at = usize::try_from(number).ok().and_then(|n| n.checked_sub(1));
            diagnostic.target.part = at.and_then(|at| pres.slides.get(at)).map(|slide| kition_slide_engine::cmd::inspect::slide_tool_id(slide.id));
        }
    }
    found.sort_by_key(|diagnostic| diagnostic.severity);
    found
}

fn background_appearance(pres: &SlideFile, index: usize) -> Option<(Fill, Option<kition_slide_color::Rgba>)> {
    let slide = pres.slides.get(index)?;
    let ctx = Ctx::for_slide(pres, slide)?;
    let (fill, ph) = resolve::background(&ctx, Some(slide));
    match fill {
        Fill::Solid(color) => Some((Fill::solid(kition_slide_model::Color::from(ctx.color(&color, ph))), None)),
        other => Some((other, ph)),
    }
}

fn region_checks(ctx: &Ctx, shape: &Shape, x: kition_slide_geom::Xfrm, number: u32, target: Target, found: &mut Vec<Diagnostic>) {
    use kition_slide_model::text::{Align, RunKind};
    let Some(body) = shape.text.as_ref().filter(|b| !b.is_empty()) else { return };
    let size = ctx.pres.slide_size;
    let card = matches!(shape.kind, ShapeKind::Shape)
        && matches!(resolve::fill(ctx, shape).0, Some(Fill::Solid(_)))
        && x.width >= size.width * 0.12
        && x.height >= size.height * 0.12;
    let footer = x.y > size.height * 0.78 && x.height < size.height * 0.16;
    if !card && !footer {
        return;
    }
    let rect = kition_slide_render::shape_geometry(shape, x.width, x.height).text_rect;
    let layout = kition_slide_text::layout(
        ctx,
        shape,
        body,
        &kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: false, empty_bullets: false },
    );
    let Some(last) = layout.lines.last() else { return };
    let mut report =
        |code, msg: &str| found.push(Diagnostic::new(code, Severity::Info, format!("Slide {number}, {}. {msg}", shape.name)).on(target.clone()));
    let occupied: f64 = layout.lines.iter().filter(|line| line.end > line.start).map(|line| line.bottom - line.top).sum();
    if card && occupied < 0.4 * x.height {
        report("slide.card-empty-fill", "This card is mostly empty: add a detail line or use fewer, larger items.");
    } else if card && x.height - last.bottom > 0.43 * x.height && x.height - last.bottom > size.height * 0.08 {
        report("slide.card-empty-fill", "Fit this card to its text or reduce the row height.");
    }
    if card && layout.lines.iter().filter(|l| l.alignment == Some(Align::Center)).count() >= 2 {
        report("slide.card-centered-body", "Left-align the multi-line card copy.");
    }
    let copy = body.text();
    let field = body.paragraphs.iter().flat_map(|p| &p.runs).any(|r| matches!(&r.kind,RunKind::Field{field, ..} if field=="slideNumber"));
    let numeric = copy.rsplit(['/', '·', '|']).next().is_some_and(|last| last.trim().parse::<u32>().is_ok());
    if footer && (field || numeric || shape.ph_type() == Some(kition_slide_model::PhType::SlideNum)) && x.x + last.extent.1 < size.width * 0.88 {
        report("slide.footer-position", "Align the number to the right content margin.");
    }
}

/// Measure the vertical span of a handmade composition. A page-wide row can be
/// too shallow even when the bounding box of all slide objects fills the canvas.
fn body_use(ctx: &Ctx, shapes: &[Shape], number: u32) -> Option<Diagnostic> {
    use kition_slide_model::PhType;

    const MIN_PERCENT: f64 = 60.;
    let size = ctx.pres.slide_size;
    let (w, h) = (size.width, size.height);
    if w <= 0. || h <= 0. || shapes.iter().any(|s| s.name.starts_with("Page · ")) {
        return None;
    }
    let (mut body_top, mut body_bottom) = (0.0_f64, h);
    let mut frames = Vec::new();
    for shape in shapes.iter().filter(|s| !s.hidden) {
        let x = resolve::xfrm(ctx, shape);
        let top = x.y.max(0.);
        let bottom = (x.y + x.height).min(h);
        let width = (x.x + x.width).min(w) - x.x.max(0.);
        if width <= 0. || x.y >= h || x.y + x.height <= 0. || (width >= 0.95 * w && bottom - top >= 0.95 * h) {
            continue;
        }
        let ph = shape.ph_type();
        let has_text = shape.text.as_ref().is_some_and(|b| !b.is_empty());
        if matches!(shape.kind, ShapeKind::Shape) && (ph.is_some() || shape.text_box) && !has_text {
            continue;
        }
        let header = ph.is_some_and(|p| p.is_title() || matches!(p, PhType::Header | PhType::SubTitle));
        let footer = ph.is_some_and(PhType::is_footer_kind) && !header;
        // Ordinary text boxes, bands and horizontal rules often carry no role.
        let marginal = ph.is_none()
            && matches!(shape.kind, ShapeKind::Shape | ShapeKind::Connector { .. })
            && (has_text || bottom - top <= h * 0.02 || width >= w * 0.65);
        if header || (marginal && top <= h * 0.12 && bottom <= h * 0.24) {
            body_top = body_top.max(bottom);
        } else if footer || (marginal && top >= h * 0.82 && bottom - top <= h * 0.12) {
            body_bottom = body_bottom.min(top);
        } else if bottom > top && !matches!(shape.kind, ShapeKind::Connector { .. }) {
            frames.push((top, bottom));
        }
    }
    // Clip to the inferred body after seeing all shapes, independent of z-order.
    // A lone focal object on a cover or divider can intentionally be small.
    let (mut first, mut last, mut count) = (body_bottom, body_top, 0);
    for (top, bottom) in frames {
        let start = top.max(body_top);
        let end = bottom.min(body_bottom);
        if end > start {
            first = first.min(start);
            last = last.max(end);
            count += 1;
        }
    }
    if count < 2 {
        return None;
    }
    let percent = 100. * (last - first) / (body_bottom - body_top);
    (percent < MIN_PERCENT).then(|| {
        Diagnostic::new("slide.body-underuse", Severity::Info, format!(
            "Slide {number} content uses under {MIN_PERCENT}% of the body area ({}% of its height). Enlarge or spread the body content vertically.",
            percent.floor()
        )).on(Target { slide: Some(number), ..Target::default() })
    })
}

/// Rank composition suggestions below correctness findings. A lone focal object can
/// intentionally leave whitespace, for instance on a cover or divider.
fn composition(pres: &SlideFile, index: usize, number: u32, found: &mut Vec<Diagnostic>) {
    let Some(slide) = pres.slides.get(index) else { return };
    let mut text_boxes = 0;
    let mut words = 0;
    let mut cjk = 0;
    for body in slide.shapes.iter().filter(|s| !s.hidden).filter_map(|s| s.text.as_ref()) {
        let copy = body.text();
        if !copy.trim().is_empty() {
            text_boxes += 1;
        }
        // Spaces rarely separate Chinese and Japanese words. Count their characters
        // separately so short labels and paragraphs get comparable reading budgets.
        let ideograph = |c: char| matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x323af);
        cjk += copy.chars().filter(|&c| ideograph(c)).count();
        words += copy.split(|c: char| c.is_whitespace() || ideograph(c)).filter(|part| part.chars().any(char::is_alphanumeric)).count();
    }
    let page = Target { slide: Some(number), ..Target::default() };
    if words + cjk / 2 > 60 {
        found.push(Diagnostic::new("slide.overcrowded", Severity::Info,
            format!("Slide {number} contains about {words} spaced words and {cjk} CJK characters. Move detail into notes or split the argument across two pages.")).on(page.clone()));
    }
    for item in kition_slide_engine::design::slide_advice(pres, index) {
        let code = match item["code"].as_str() {
            Some("design.small-text") => "slide.small-text",
            Some("design.low-contrast") => "slide.low-contrast",
            Some("design.empty-space") if text_boxes >= 2 => "slide.empty-space",
            _ => continue,
        };
        let message = item["message"].as_str().unwrap_or_default();
        let shape = item["shapes"].get(0).and_then(|v| v.as_u64()).and_then(|id| u32::try_from(id).ok()).and_then(|id| slide.shape(ShapeId(id)));
        let target = shape.map_or_else(
            || page.clone(),
            |s| {
                let object_id = (!s.identity.is_empty()).then(|| kition_slide_engine::cmd::inspect::shape_tool_id(s));
                Target { path: object_id.as_ref().map(|id| field_path(id, None)), object_id: object_id.map(Into::into), ..page.clone() }
            },
        );
        found.push(Diagnostic::new(code, Severity::Info, format!("Slide {number}. {message}")).on(target));
    }
}

/// Compare coarse frames and object kinds so changing words or z-order does not make a
/// new layout. A blank master can carry entirely different authored compositions.
fn repeated_layout(pres: &SlideFile, found: &mut Vec<Diagnostic>) {
    use kition_slide_model::LayoutType;
    let mut first = None;
    let mut pages = Vec::new();
    for (index, slide) in pres.slides.iter().enumerate().skip(1) {
        let Some(ctx) = Ctx::for_slide(pres, slide) else { continue };
        if ctx.layout.is_some_and(|l| matches!(l.kind, LayoutType::Title | LayoutType::SectionHeader)) {
            continue;
        }
        let component = slide.shapes.iter().find_map(|s| s.name.strip_prefix("Page · "));
        if matches!(component, Some("hero" | "section" | "closing")) {
            continue;
        }
        let mut footprint = Vec::new();
        for shape in slide.shapes.iter().filter(|s| !s.hidden && !s.ph_type().is_some_and(|ph| ph.is_footer_kind())) {
            let x = resolve::xfrm(&ctx, shape);
            let (w, h) = (pres.slide_size.width.max(1.), pres.slide_size.height.max(1.));
            if x.width <= 0. || x.height <= 0. || x.y > h * 0.88 || (x.width >= w * 0.95 && x.height >= h * 0.95) {
                continue;
            }
            let grid = [x.x / w, x.y / h, x.width / w, x.height / h].map(|r| (r * 12.).round() as i32);
            footprint.push((shape.kind_name(), grid));
        }
        if footprint.is_empty() {
            continue;
        }
        if let Some(kind) = component {
            footprint = vec![(kind, [0; 4])];
        }
        footprint.sort_unstable();
        if first.as_ref().is_some_and(|layout| layout != &footprint) {
            return;
        }
        first.get_or_insert(footprint);
        pages.push(u32::try_from(index + 1).unwrap_or(u32::MAX));
    }
    if pages.len() >= 3
        && let Some(&number) = pages.first()
    {
        found.push(Diagnostic::new("slide.repeated-layout", Severity::Info,
            format!("Content slides {pages:?} share one arrangement. Choose a comparison, card grid or a single focal figure where it fits the message."))
            .on(Target { slide: Some(number), ..Target::default() }));
    }
}

/// What drawing slide `index` as the show does met: a renderer failure, or shapes drawn without
/// their effects because those reach past what the rasterizer can draw.
fn rendered(pres: &SlideFile, index: usize, number: u32, object: &dyn Fn(ShapeId) -> Option<String>, found: &mut Vec<Diagnostic>) {
    let probe = kition_slide_render::probe_slide(pres, index, &kition_slide_render::RenderOpts::default());
    if probe.panicked {
        found.push(
            Diagnostic::new("slide.render-failed", Severity::Error, format!("Slide {number} could not be drawn: the show displays it blank."))
                .on(Target { slide: Some(number), ..Target::default() }),
        );
    }
    let Some(slide) = pres.slides.get(index) else { return };
    for id in probe.effects_skipped {
        let mut name = None;
        kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
            if shape.id == id {
                name = Some(shape.name.clone());
            }
        });
        let (target, what) = match name {
            Some(name) => (
                Target {
                    slide: Some(number),
                    path: object(id).map(|object| field_path(&object, Some("effects"))),
                    object_id: object(id).map(Into::into),
                    ..Target::default()
                },
                format!("\"{name}\""),
            ),
            None => (Target { slide: Some(number), ..Target::default() }, "A shape of the slide's layout or master".to_owned()),
        };
        found.push(
            Diagnostic::new(
                "slide.effects-dropped",
                Severity::Warning,
                format!("{what} has shadow, glow, soft edge or reflection effects too large to draw; it is shown without them."),
            )
            .on(target),
        );
    }
}

/// The characters of a slide's text that no font has, each drawn as an empty box.
fn missing_glyphs(pres: &SlideFile, index: usize, number: u32, on: &dyn Fn(&Shape) -> Target, found: &mut Vec<Diagnostic>) {
    /// At most this many of them are named.
    const NAMED: usize = 20;
    let (mut count, mut letters) = (0, BTreeSet::new());
    for text in kition_slide_render::place_slide(pres, index, &kition_slide_render::RenderOpts::default()).texts {
        for run in &text.layout.runs {
            for (_, (_, c)) in run.glyphs.iter().zip(&run.cells).filter(|((gid, ..), (_, c))| *gid == 0 && !kition_slide_fonts::ignorable(*c)) {
                count += 1;
                letters.insert(*c);
            }
        }
    }
    let Some(slide) = pres.slides.get(index).filter(|_| count > 0) else { return };
    let mut target = None;
    kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
        if target.is_none() && shape.text.as_ref().is_some_and(|body| body.text().contains(|c| letters.contains(&c))) {
            target = Some(on(shape));
        }
    });
    let some: String = letters.iter().take(NAMED).collect();
    let more = letters.len().saturating_sub(NAMED);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    found.push(
        Diagnostic::new(
            "slide.missing-glyph",
            Severity::Warning,
            format!("Slide {number}: no font here has {count} characters of the text (\"{some}\"{more}): each is drawn as an empty box."),
        )
        .on(target.unwrap_or_else(|| Target { slide: Some(number), ..Target::default() })),
    );
}

/// The media a shape shows itself (its picture, video, audio, poster, preview, or picture fill).
fn media_of(shape: &Shape) -> Vec<MediaId> {
    let mut ids = Vec::new();
    match &shape.kind {
        ShapeKind::Picture { fill } => ids.push(kition_slide_model::style::picture_media(fill)),
        ShapeKind::Media(clip) => ids.extend([Some(clip.media), clip.poster].into_iter().flatten()),
        ShapeKind::Opaque { preview: Some(preview), .. } => ids.push(*preview),
        _ => {}
    }
    // A kept object's picture fill is its preview's.
    if let Some(Fill::Picture(picture)) = shape.own_fill()
        && !shape.is_kept()
    {
        ids.push(kition_slide_model::style::picture_media(picture));
    }
    ids
}

/// A target's path: the object `id`, or its field `field` (`<object id>.<field>`), the form `set`
/// writes.
fn field_path(id: &str, field: Option<&str>) -> String {
    match field {
        Some(field) => format!("{id}.{field}"),
        None => id.to_owned(),
    }
}

/// A missing media item, or a picture whose bytes are not a format the engine draws.
fn media(held: &BTreeMap<MediaId, &kition_slide_model::MediaItem>, id: MediaId, target: Target, found: &mut Vec<Diagnostic>) {
    match held.get(&id) {
        None => found.push(
            Diagnostic::new("slide.missing-media", Severity::Error, "The slide refers to a picture or media file it does not hold.").on(target),
        ),
        Some(item) if item.link.is_none() && item.data.is_empty() => {
            found.push(
                Diagnostic::new("slide.missing-media", Severity::Error, format!("\"{}\" is empty: the slide holds no bytes for it.", item.name))
                    .on(target),
            );
        }
        Some(item) if item.link.is_none() && item.content_type.starts_with("image/") && !picture_bytes(&item.data) => {
            found.push(
                Diagnostic::new(
                    "slide.unreadable-picture",
                    Severity::Error,
                    format!("\"{}\" is not a picture format the slide can show.", item.name),
                )
                .on(target),
            );
        }
        Some(_) => {}
    }
}

/// Whether `bytes` start like a picture format the renderer draws (PNG, JPEG, GIF, BMP, TIFF,
/// WebP, WMF, EMF, SVG).
fn picture_bytes(bytes: &[u8]) -> bool {
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    let svg = || {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_ascii_lowercase();
        head.contains("<svg")
    };
    starts(b"\x89PNG\r\n\x1a\n")
        || starts(b"\xff\xd8\xff")
        || starts(b"GIF8")
        || starts(b"BM")
        || starts(b"II*\0")
        || starts(b"MM\0*")
        || (starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
        || starts(b"\xd7\xcd\xc6\x9a")
        || starts(b"\x01\0\x09\0")
        || (starts(b"\x01\0\0\0") && bytes.get(40..44) == Some(b" EMF"))
        || svg()
}

/// `slide.text-overlap`: two top-level shapes whose laid-out text lines cross on the slide (a box
/// whose text wrapped or grew over the next one). Only text is compared with text, so text on a
/// filled card or panel, which holds no text of its own, is never reported; nor is a hidden shape.
/// Lines count as crossing when they share more than 2 pt across and a third of the shorter
/// line's height, so lines merely touching (their leading) are left alone. Text a filled shape
/// above it covers whole is not shown, so it overlaps nothing.
fn text_overlaps(ctx: &Ctx, shapes: &[Shape], number: u32, on: &dyn Fn(&Shape) -> Target, found: &mut Vec<Diagnostic>) {
    let laid: Vec<(&Shape, Vec<kition_slide_geom::Rect>)> =
        shapes.iter().map(|shape| (shape, kition_slide_engine::fit::text_lines(ctx, shape))).filter(|(_, lines)| !lines.is_empty()).collect();
    let covered = |lines: &[kition_slide_geom::Rect], above: &Shape| {
        let filled = matches!(resolve::fill(ctx, above).0, Some(fill) if !matches!(fill, Fill::None | Fill::Background | Fill::Group));
        let x = above.xfrm.unwrap_or_else(|| resolve::xfrm(ctx, above));
        filled
            && lines
                .iter()
                .all(|line| line.x0 >= x.x - 0.5 && line.x1 <= x.x + x.width + 0.5 && line.y0 >= x.y - 0.5 && line.y1 <= x.y + x.height + 0.5)
    };
    for (i, (a, lines_a)) in laid.iter().enumerate() {
        for (b, lines_b) in laid.iter().skip(i + 1) {
            if covered(lines_a, b) {
                continue;
            }
            let crossing = lines_a.iter().any(|la| {
                lines_b.iter().any(|lb| {
                    let across = la.x1.min(lb.x1) - la.x0.max(lb.x0);
                    let down = la.y1.min(lb.y1) - la.y0.max(lb.y0);
                    across > 2.0 && down > la.height().min(lb.height()) / 3.0
                })
            });
            if crossing {
                found.push(
                    Diagnostic::new(
                        "slide.text-overlap",
                        Severity::Warning,
                        format!(
                            "The text of \"{}\" (id {}) runs into the text of \"{}\" (id {}) on slide {number}: move or resize one of them, or shorten its text.",
                            a.name,
                            kition_slide_engine::cmd::inspect::shape_tool_id(a),
                            b.name,
                            kition_slide_engine::cmd::inspect::shape_tool_id(b)
                        ),
                    )
                    .on(on(a)),
                );
            }
        }
    }
}

/// Families and the bundled stand-ins drawn with their metrics (Kition Resources, the Chrome OS core
/// fonts): text set in either breaks its lines in the same places.
const METRIC_COMPATIBLE: &[(&str, &str)] = &[
    ("Calibri", "Carlito"),
    ("Cambria", "Caladea"),
    ("Arial", "Arimo"),
    ("Helvetica", "Arimo"),
    ("Times New Roman", "Tinos"),
    ("Times", "Tinos"),
    ("Courier New", "Cousine"),
];

/// The font families the slide's themes and text ask for (theme slots resolved to their families).
fn requested_fonts(pres: &SlideFile) -> BTreeSet<String> {
    let mut families = BTreeSet::new();
    let mut theme = BTreeMap::new();
    for master in &pres.masters {
        let fonts = &master.theme.fonts;
        for (slot, family) in [("+mj-lt", &fonts.major.latin), ("+mn-lt", &fonts.minor.latin)] {
            if !family.is_empty() {
                families.insert(family.clone());
                theme.entry(slot).or_insert_with(|| family.clone());
            }
        }
    }
    for slide in &pres.slides {
        kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
            for run in shape.text.iter().flat_map(|body| &body.paragraphs).flat_map(|paragraph| &paragraph.runs) {
                if let Some(name) = &run.props.font_family {
                    let family = theme.get(name.as_str()).cloned().unwrap_or_else(|| name.clone());
                    if !family.is_empty() && !family.starts_with('+') {
                        families.insert(family);
                    }
                }
            }
        });
    }
    families
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kition_slide_geom::Xfrm;
    use kition_slide_model::style::{PictureFill, PictureMode};
    use kition_slide_model::{MediaItem, PhType, Placeholder, ShapeId};

    use super::*;

    fn check_slide_file(pres: &SlideFile) -> Vec<Diagnostic> {
        check(pres)
    }

    fn codes(found: &[Diagnostic]) -> Vec<&str> {
        found.iter().map(|diagnostic| diagnostic.code.as_str()).collect()
    }

    fn picture(id: u32, media: u32) -> Shape {
        Shape {
            id: ShapeId(id),
            identity: format!("p{id}"),
            name: format!("Picture {id}"),
            xfrm: Some(Xfrm { x: 10.0, y: 10.0, width: 100.0, height: 100.0, ..Xfrm::default() }),
            kind: ShapeKind::Picture {
                fill: PictureFill { crop: [0.0; 4], mode: PictureMode::default(), ..kition_slide_model::style::picture_fill(MediaId(media)) },
            },
            ..Shape::default()
        }
    }

    fn slide_file(shapes: Vec<Shape>, media: Vec<MediaItem>) -> SlideFile {
        let mut pres = SlideFile::default();
        let mut slide = (*pres.slides.first().cloned().unwrap_or_default()).clone();
        slide.shapes = shapes;
        pres.slides = vec![Arc::new(slide)];
        pres.media = media;
        pres
    }

    #[test]
    fn a_new_slide_file_has_nothing_worse_than_notes() {
        let found = check_slide_file(&SlideFile::default());
        assert!(found.iter().all(|diagnostic| diagnostic.severity == Severity::Info), "{found:?}");
        assert!(kition_kit::diagnostics::check_diagnostics(&found).is_ok());
    }

    #[test]
    fn finds_missing_and_unreadable_pictures_and_missing_alt_text() {
        let png = MediaItem {
            id: MediaId(7),
            name: "ok.png".into(),
            content_type: "image/png".into(),
            data: Arc::new(b"\x89PNG\r\n\x1a\n....".to_vec()),
            link: None,
        };
        let junk = MediaItem {
            id: MediaId(8),
            name: "junk.png".into(),
            content_type: "image/png".into(),
            data: Arc::new(b"not a picture".to_vec()),
            link: None,
        };
        let mut described = picture(3, 7);
        described.alt_text = "A chart".into();
        let file = slide_file(vec![picture(2, 99), described, picture(4, 8)], vec![png, junk]);
        let found = check_slide_file(&file);
        let errors: Vec<_> = found.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect();
        assert_eq!(codes(&found)[..2], ["slide.missing-media", "slide.unreadable-picture"], "errors first: {found:?}");
        assert_eq!(errors[0].target.part, Some(kition_slide_engine::cmd::inspect::slide_tool_id(file.slides[0].id)));
        assert_eq!(errors[0].target.slide, None, "a slide is named by its id alone");
        assert_eq!(errors[0].target.path.as_deref(), Some("shape:p2"));
        let alt: Vec<_> =
            found.iter().filter(|diagnostic| diagnostic.code == "slide.missing-alt-text").map(|diagnostic| diagnostic.target.path.clone()).collect();
        assert_eq!(alt, [Some("shape:p2.altText".to_owned()), Some("shape:p4.altText".to_owned())]);
        assert!(kition_kit::diagnostics::check_diagnostics(&found).is_ok());
    }

    #[test]
    fn finds_shapes_off_the_slide_and_empty_placeholders() {
        let mut off = picture(5, 7);
        off.alt_text = "x".into();
        off.xfrm = Some(Xfrm { x: 2000.0, y: 10.0, width: 50.0, height: 50.0, ..Xfrm::default() });
        let empty = Shape {
            id: ShapeId(6),
            name: "Title 1".into(),
            xfrm: Some(Xfrm { x: 10.0, y: 10.0, width: 300.0, height: 60.0, ..Xfrm::default() }),
            ph: Some(Placeholder { kind: PhType::Title, ..Placeholder::default() }),
            ..Shape::default()
        };
        let png = MediaItem {
            id: MediaId(7),
            name: "ok.png".into(),
            content_type: "image/png".into(),
            data: Arc::new(b"\x89PNG\r\n\x1a\n".to_vec()),
            link: None,
        };
        let found = check_slide_file(&slide_file(vec![off, empty], vec![png]));
        assert!(codes(&found).contains(&"slide.off-slide"), "{found:?}");
        let placeholder = found.iter().find(|diagnostic| diagnostic.code == "slide.empty-placeholder").map(|diagnostic| diagnostic.fix.clone());
        assert_eq!(placeholder.flatten().map(|fix| fix.command), Some("drawing.delete".to_owned()));
    }

    /// One that is only a slide number, with no text saved for it, shows the number: it was reported
    /// as empty, to be deleted.
    #[test]
    fn a_placeholder_with_a_slide_number_alone_is_not_empty() {
        use kition_slide_model::text::{Paragraph, Run, RunKind, TextBody};
        let number = Run { kind: RunKind::Field { field: "slideNumber".into(), format: None }, ..Run::default() };
        let shape = Shape {
            id: ShapeId(6),
            xfrm: Some(Xfrm { x: 10.0, y: 10.0, width: 300.0, height: 60.0, ..Xfrm::default() }),
            ph: Some(Placeholder { kind: PhType::Title, ..Placeholder::default() }),
            text: Some(TextBody { paragraphs: vec![Paragraph { runs: vec![number], ..Paragraph::default() }], ..TextBody::default() }),
            ..Shape::default()
        };
        let found = check_slide_file(&slide_file(vec![shape], vec![]));
        assert!(!codes(&found).contains(&"slide.empty-placeholder"), "{found:?}");
    }

    #[test]
    fn recognises_picture_formats_by_their_bytes() {
        assert!(picture_bytes(b"\xff\xd8\xff\xe0rest"));
        assert!(picture_bytes(b"<?xml version=\"1.0\"?><svg xmlns=\"\"/>"));
        assert!(!picture_bytes(b"PK\x03\x04"));
    }

    #[test]
    fn reports_shapes_drawn_without_effects_too_large_to_draw() {
        use kition_slide_model::Effects;
        use kition_slide_model::style::Glow;
        let huge = Shape {
            id: ShapeId(7),
            identity: "h7".into(),
            name: "Halo".into(),
            xfrm: Some(Xfrm::new(100.0, 100.0, 200.0, 100.0)),
            effects: Some(Effects {
                glow: Some(Glow { color: kition_slide_model::Color::from(kition_slide_color::Rgba::rgb(255, 0, 0)), size: 1.0e6 }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let small = Shape {
            id: ShapeId(8),
            name: "Ring".into(),
            xfrm: Some(Xfrm::new(400.0, 100.0, 100.0, 100.0)),
            effects: Some(Effects { soft_edge: Some(4.0), ..Default::default() }),
            ..Default::default()
        };
        let file = slide_file(vec![huge, small], vec![]);
        let found = check_slide_file(&file);
        let dropped: Vec<_> = found.iter().filter(|diagnostic| diagnostic.code == "slide.effects-dropped").collect();
        assert_eq!(dropped.len(), 1, "{found:?}");
        assert_eq!(
            dropped[0].target,
            Target {
                part: Some(kition_slide_engine::cmd::inspect::slide_tool_id(file.slides[0].id)),
                path: Some("shape:h7.effects".into()),
                object_id: Some("shape:h7".into()),
                ..Target::default()
            }
        );
        assert!(!codes(&found).contains(&"slide.render-failed"));
    }
}
