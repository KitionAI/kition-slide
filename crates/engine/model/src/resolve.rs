//! Inheritance: effective position, fill, line, body and text properties of a shape, following
//! slide → layout placeholder → master placeholder → master text styles → theme.

use kition_slide_color::{ColorMap, ColorScheme, Rgba, SchemeSlot};
use kition_slide_geom::Xfrm;

use crate::style::{Color, ColorBase, Effects, Fill, FontCollection, Line};
use crate::text::{Autofit, LevelStyle, ListStyle, ParaProps, RunProps, TextBody, Underline, VerticalAlign};
use crate::theme::color_map_override;
use crate::{Background, Layout, Master, PhType, Shape, Slide, SlideFile};

/// Where a shape lives, for resolving inherited values.
#[derive(Clone, Copy)]
pub enum Owner {
    Slide,
    Layout,
    Master,
}

pub struct Ctx<'a> {
    pub pres: &'a SlideFile,
    pub master: &'a Master,
    pub layout: Option<&'a Layout>,
    pub owner: Owner,
    /// Which scheme colour `bg1`, `tx1`... stand for here: the slide's own map, else its
    /// layout's, else the master's.
    pub color_map: ColorMap,
    pub scheme: ColorScheme,
}

impl<'a> Ctx<'a> {
    pub fn for_slide(pres: &'a SlideFile, slide: &Slide) -> Option<Ctx<'a>> {
        let (master, layout) = pres.master_for(slide)?;
        let own = color_map_override(slide.raw_ext.as_deref()).or_else(|| layout.and_then(layout_color_map));
        Some(Ctx::new(pres, master, layout, Owner::Slide, own))
    }
    pub fn for_layout(pres: &'a SlideFile, master: &'a Master, layout: &'a Layout) -> Ctx<'a> {
        Ctx::new(pres, master, Some(layout), Owner::Layout, layout_color_map(layout))
    }
    pub fn for_master(pres: &'a SlideFile, master: &'a Master) -> Ctx<'a> {
        Ctx::new(pres, master, None, Owner::Master, None)
    }
    fn new(pres: &'a SlideFile, master: &'a Master, layout: Option<&'a Layout>, owner: Owner, own: Option<ColorMap>) -> Ctx<'a> {
        let color_map = own.unwrap_or(master.color_map);
        Ctx { pres, master, layout, owner, color_map, scheme: kition_slide_color::map_scheme(&master.theme.colors, &color_map) }
    }
    /// The master's shapes as this slide or layout shows them: in its colours.
    pub fn of_master(&self) -> Ctx<'a> {
        Ctx { pres: self.pres, master: self.master, layout: None, owner: Owner::Master, color_map: self.color_map, scheme: self.scheme.clone() }
    }
    /// The layout's shapes as this slide shows them: in its colours.
    pub fn of_layout(&self) -> Ctx<'a> {
        Ctx { owner: Owner::Layout, scheme: self.scheme.clone(), ..*self }
    }
    /// Resolve `bg1`/`tx1`/`bg2`/`tx2` through the colour map.
    pub fn map_slot(&self, slot: SchemeSlot) -> SchemeSlot {
        match slot {
            SchemeSlot::Background1 | SchemeSlot::Text1 | SchemeSlot::Background2 | SchemeSlot::Text2 => self.color_map.map(slot),
            other => other,
        }
    }
    pub fn color(&self, c: &Color, ph: Option<Rgba>) -> Rgba {
        let c = match &c.base {
            ColorBase::Theme(slot) => Color { base: ColorBase::Theme(self.map_slot(*slot)), ..c.clone() },
            _ => c.clone(),
        };
        kition_slide_color::resolve(&c, &self.master.theme.colors, ph)
    }
}

fn layout_color_map(layout: &Layout) -> Option<ColorMap> {
    color_map_override(layout.raw_ext.as_deref())
}

fn compatible(slide: PhType, other: PhType) -> bool {
    use PhType::*;
    match slide {
        Title | CtrTitle => matches!(other, Title | CtrTitle),
        SubTitle | Body | Obj | Chart | Table | ClipArt | Diagram | Media | Picture => {
            !matches!(other, Title | CtrTitle | Date | Footer | SlideNum | Header)
        }
        k => k == other,
    }
}

fn find_ph<'s>(shapes: &'s [Shape], shape: &Shape, by_idx: bool) -> Option<&'s Shape> {
    let ph = shape.ph.as_ref()?;
    if by_idx
        && ph.idx != 0
        && let Some(s) = shapes.iter().find(|s| s.ph.as_ref().is_some_and(|p| p.idx == ph.idx && compatible(ph.kind, p.kind)))
    {
        return Some(s);
    }
    // Same type first, then a compatible one.
    shapes
        .iter()
        .find(|s| s.ph.as_ref().is_some_and(|p| p.kind == ph.kind && (!by_idx || ph.idx == 0 || p.idx == ph.idx || ph.kind.is_title())))
        .or_else(|| shapes.iter().find(|s| s.ph.as_ref().is_some_and(|p| p.kind == ph.kind)))
        .or_else(|| shapes.iter().find(|s| s.ph.as_ref().is_some_and(|p| compatible(ph.kind, p.kind))))
}

fn master_ph(master: &Master, kind: PhType) -> Option<&Shape> {
    let want = match kind {
        PhType::Title | PhType::CtrTitle => PhType::Title,
        PhType::Date | PhType::Footer | PhType::SlideNum | PhType::Header => kind,
        _ => PhType::Body,
    };
    master.shapes.iter().find(|s| s.ph_type() == Some(want))
}

/// The layout and master placeholders a shape inherits from.
pub fn parents<'a>(ctx: &Ctx<'a>, shape: &Shape) -> (Option<&'a Shape>, Option<&'a Shape>) {
    let Some(ph) = shape.ph.as_ref() else { return (None, None) };
    match ctx.owner {
        Owner::Slide => {
            let lp = ctx.layout.and_then(|l| find_ph(&l.shapes, shape, true));
            let kind = lp.and_then(Shape::ph_type).unwrap_or(ph.kind);
            (lp, master_ph(ctx.master, kind))
        }
        Owner::Layout => (None, master_ph(ctx.master, ph.kind)),
        Owner::Master => (None, None),
    }
}

/// The text style group (title / body / other) a shape draws from.
pub fn master_list_style<'a>(ctx: &Ctx<'a>, shape: &Shape) -> &'a ListStyle {
    match shape.ph_type() {
        Some(PhType::Title | PhType::CtrTitle) => &ctx.master.title_style,
        Some(
            PhType::Body
            | PhType::Obj
            | PhType::SubTitle
            | PhType::Table
            | PhType::Chart
            | PhType::Diagram
            | PhType::Media
            | PhType::Picture
            | PhType::ClipArt,
        ) => &ctx.master.body_style,
        Some(_) => &ctx.master.other_style,
        None => &ctx.pres.default_text_style,
    }
}

pub fn xfrm(ctx: &Ctx, shape: &Shape) -> Xfrm {
    if let Some(x) = shape.xfrm {
        return x;
    }
    let (lp, mp) = parents(ctx, shape);
    lp.and_then(|s| s.xfrm).or_else(|| mp.and_then(|s| s.xfrm)).unwrap_or_else(|| {
        let sz = ctx.pres.slide_size;
        Xfrm::new(sz.width * 0.1, sz.height * 0.1, sz.width * 0.8, sz.height * 0.2)
    })
}

/// The geometry a shape draws: its own, or for a placeholder that names none (the plain
/// rectangle a shape without `a:prstGeom`/`a:custGeom` reads as), its layout's or master's
/// placeholder's.
pub fn geom<'b>(ctx: &Ctx<'b>, shape: &'b Shape) -> &'b crate::Geom {
    let plain = crate::plain_rect;
    if shape.ph.is_none() || !plain(&shape.geom) {
        return &shape.geom;
    }
    let (lp, mp) = parents(ctx, shape);
    [lp, mp].into_iter().flatten().map(|p| &p.geom).find(|g| !plain(g)).unwrap_or(&shape.geom)
}

/// Effective fill and the style colour (`phClr`) to resolve it with.
pub fn fill(ctx: &Ctx, shape: &Shape) -> (Option<Fill>, Option<Rgba>) {
    let (lp, mp) = parents(ctx, shape);
    for s in [Some(shape), lp, mp].into_iter().flatten() {
        if let Some(f) = &s.fill {
            return (Some(f.clone()), None);
        }
        if let Some(st) = &s.style {
            let (idx, col) = (&st.fill_ref.idx, &st.fill_ref.color);
            let ph = ctx.color(col, None);
            let f = match *idx {
                0 => Some(Fill::None),
                i if i >= 1001 => ctx.master.theme.format.bg_fills.get((i - 1001) as usize).cloned(),
                i => ctx.master.theme.format.fills.get((i - 1) as usize).cloned(),
            };
            return (f, Some(ph));
        }
    }
    if shape.text_box {
        return (Some(Fill::None), None);
    }
    (None, None)
}

pub fn line(ctx: &Ctx, shape: &Shape) -> (Line, Option<Rgba>) {
    let (lp, mp) = parents(ctx, shape);
    let mut out = Line::default();
    let mut ph = None;
    for s in [Some(shape), lp, mp].into_iter().flatten() {
        if let Some(l) = &s.line {
            out.inherit(l);
        }
        if let Some(st) = &s.style {
            let (idx, col) = (&st.line_ref.idx, &st.line_ref.color);
            if ph.is_none() {
                ph = Some(ctx.color(col, None));
            }
            if *idx == 0 {
                out.inherit(&Line::none());
            } else if let Some(l) = ctx.master.theme.format.lines.get((*idx - 1) as usize) {
                out.inherit(l);
            }
            break;
        }
    }
    (out, ph)
}

pub fn effects(ctx: &Ctx, shape: &Shape) -> (Option<Effects>, Option<Rgba>) {
    let (lp, mp) = parents(ctx, shape);
    for s in [Some(shape), lp, mp].into_iter().flatten() {
        if let Some(e) = &s.effects {
            return (Some(e.clone()), None);
        }
        if let Some(st) = &s.style {
            let (idx, col) = (&st.effect_ref.idx, &st.effect_ref.color);
            if *idx == 0 {
                return (None, None);
            }
            return (ctx.master.theme.format.effects.get((*idx - 1) as usize).cloned(), Some(ctx.color(col, None)));
        }
    }
    (None, None)
}

/// The body's frame (its members other than the paragraphs) with what it inherits and the
/// defaults filled in.
pub fn body(ctx: &Ctx, shape: &Shape) -> TextBody {
    let (lp, mp) = parents(ctx, shape);
    let mut b = shape.text.as_ref().map(TextBody::frame).unwrap_or_default();
    for s in [lp, mp].into_iter().flatten() {
        if let Some(t) = &s.text {
            b.inherit(t);
        }
    }
    b.inherit(&TextBody {
        insets: TextBody::DEFAULT_INSETS.map(Some),
        vertical_align: Some(if shape.ph.is_none() && !shape.text_box && !matches!(shape.kind, crate::ShapeKind::Table(_)) {
            VerticalAlign::Center
        } else {
            VerticalAlign::Top
        }),
        horizontal_center: Some(false),
        wrap: Some(true),
        // A body that names no autofit has none (DrawingML `bodyPr` without an autofit element),
        // a text box too: one that resizes to its text says so (`spAutoFit`), as `textBox.insert`
        // makes it.
        autofit: Some(Autofit::None),
        direction: Some(crate::text::TextDirection::Horizontal),
        rotation: Some(0.0),
        columns: Some(1),
        column_spacing: Some(0.0),
        rtl_columns: Some(false),
        upright: Some(false),
        ..Default::default()
    });
    b
}

/// Whether the shrink result `shape` draws with is a saved one, and the digest of the inputs it was
/// laid out from: Slide's own members beside the body, inherited with the autofit they go with
/// (from the shape, then each placeholder it inherits from, up to the first that sets `autofit`).
pub fn autofit_saved(ctx: &Ctx, shape: &Shape) -> (Option<bool>, Option<String>) {
    let (lp, mp) = parents(ctx, shape);
    let (mut saved, mut input) = (None, None);
    for s in [Some(shape), lp, mp].into_iter().flatten() {
        saved = saved.or(s.autofit_saved);
        if input.is_none() {
            input.clone_from(&s.autofit_input);
        }
        if s.text.as_ref().is_some_and(|t| t.autofit.is_some()) {
            break;
        }
    }
    (saved, input)
}

/// The merged level style (paragraph + run defaults) for paragraphs at `level` in `shape`.
pub fn level_style(ctx: &Ctx, shape: &Shape, level: u8) -> LevelStyle {
    let (lp, mp) = parents(ctx, shape);
    let mut out = LevelStyle::default();
    let add = |out: &mut LevelStyle, ls: Option<&LevelStyle>| {
        if let Some(l) = ls {
            out.para.inherit(&l.para);
            out.run.inherit(&l.run);
        }
    };
    if let Some(t) = &shape.text {
        add(&mut out, t.list_style.level(level));
    }
    for s in [lp, mp].into_iter().flatten() {
        if let Some(t) = &s.text {
            add(&mut out, t.list_style.level(level));
        }
    }
    // Shape style font reference (theme font + colour) sits above the defaults.
    if let Some(st) = shape.style.as_ref().or(lp.and_then(|s| s.style.as_ref())) {
        let font = match st.font_ref.idx {
            FontCollection::Major => Some("+mj-lt".to_string()),
            FontCollection::Minor => Some("+mn-lt".to_string()),
            FontCollection::None => None,
        };
        let r = RunProps { font_family: font, fill: st.font_ref.color.clone().map(Fill::solid), ..Default::default() };
        out.run.inherit(&r);
    }
    add(&mut out, master_list_style(ctx, shape).level(level));
    add(&mut out, ctx.pres.default_text_style.level(level));
    // Last resort.
    out.run.inherit(&RunProps {
        font_size: Some(18.0),
        font_family: Some("+mn-lt".into()),
        bold: Some(false),
        italic: Some(false),
        ..Default::default()
    });
    out.para.inherit(&ParaProps { margin_left: Some(0.0), indent: Some(0.0), align: Some(crate::text::Align::Left), ..Default::default() });
    out
}

/// Fully resolved run properties for `run` in paragraph `para` (explicit → paragraph style).
pub fn run(ctx: &Ctx, shape: &Shape, para: &crate::text::Paragraph, run: &RunProps) -> RunProps {
    let mut r = run.clone();
    let lvl = level_style(ctx, shape, para.level);
    r.inherit(&lvl.run);
    // Hyperlinked text is drawn in the theme's hyperlink colour and underlined,
    // unless the run itself sets a colour (the run's colour wins) or an underline
    // (`u="none"` removes it). Colours and underlines from list styles don't count.
    if r.link.is_some() {
        if run.fill.is_none() {
            r.fill = Some(Fill::solid(Color::theme(SchemeSlot::Hyperlink)));
        }
        if run.underline.is_none() {
            r.underline = Some(Underline::Single);
        }
    }
    r
}

pub fn para(ctx: &Ctx, shape: &Shape, para: &crate::text::Paragraph) -> ParaProps {
    let mut p = para.props.clone();
    let lvl = level_style(ctx, shape, para.level);
    p.inherit(&lvl.para);
    p
}

/// Concrete font family for a run (theme references resolved).
pub fn font_family(ctx: &Ctx, r: &RunProps) -> String {
    let f = r.font_family.as_deref().unwrap_or("+mn-lt");
    let name = crate::theme::theme_font(&ctx.master.theme, f);
    if name.is_empty() { ctx.master.theme.fonts.minor.latin.clone() } else { name }
}

/// Text colour of resolved run props.
pub fn text_color(ctx: &Ctx, r: &RunProps) -> Rgba {
    match &r.fill {
        Some(Fill::Solid(color)) => ctx.color(color, None),
        Some(Fill::Gradient(g)) => g.stops.first().map(|s| ctx.color(&s.color, None)).unwrap_or(Rgba::BLACK),
        Some(Fill::None) => Rgba::TRANSPARENT,
        _ => ctx.color(&Color::theme(SchemeSlot::Text1), None),
    }
}

/// The background fill (and its style colour) of a slide.
pub fn background(ctx: &Ctx, slide: Option<&Slide>) -> (Fill, Option<Rgba>) {
    let bg = slide.and_then(|s| s.background.as_ref()).or(ctx.layout.and_then(|l| l.background.as_ref())).or(ctx.master.background.as_ref());
    match bg {
        Some(Background::Fill { fill }) => (fill.clone(), None),
        Some(Background::ThemeStyle { index, color }) => {
            let ph = ctx.color(color, None);
            let f = ctx.master.theme.format.bg_fills.get(index.saturating_sub(1) as usize).cloned();
            (f.unwrap_or(Fill::solid(Color::from(ph))), Some(ph))
        }
        None => (Fill::solid(Color::theme(SchemeSlot::Background1)), None),
    }
}

/// Should the layout/master graphics (non-placeholder shapes) show behind this slide?
pub fn show_master_shapes(slide: &Slide, layout: Option<&Layout>) -> (bool, bool) {
    let show_layout = slide.show_master_shapes;
    let show_master = show_layout && layout.is_none_or(|l| l.show_master_shapes);
    (show_layout, show_master)
}
