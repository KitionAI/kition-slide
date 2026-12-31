use super::*;
use kition_slide_model::chart::PlotKind;
use kition_slide_model::style::Color;
use kition_slide_model::text::TextBody;
use kition_slide_model::{Geom, Shape, ShapeId, ShapeKind, SlideFile, Table, Xfrm};

fn slide_file_with(shapes: Vec<Shape>) -> SlideFile {
    let mut p = SlideFile::default();
    let s = std::sync::Arc::make_mut(&mut p.slides[0]);
    s.shapes = shapes;
    p
}

#[test]
fn blank_slide_renders_white_background() {
    let p = SlideFile::default();
    let img = render_slide(&p, 0, &RenderOpts { scale: 0.25, ..Default::default() });
    assert_eq!((img.width, img.height), (240, 135));
    assert_eq!(img.pixel(5, 5), [255, 255, 255, 255]);
}

#[test]
fn shape_fill_uses_theme_accent() {
    let sh = Shape {
        id: ShapeId(500),
        xfrm: Some(Xfrm::new(100.0, 100.0, 200.0, 100.0)),
        style: Some(kition_slide_model::style::accent_style(kition_slide_color::SchemeSlot::Accent1)),
        ..Default::default()
    };
    let p = slide_file_with(vec![sh]);
    let img = render_slide(&p, 0, &RenderOpts { scale: 1.0, ..Default::default() });
    let accent = kition_slide_color::SchemeExt::rgba(&p.masters[0].theme.colors, kition_slide_color::SchemeSlot::Accent1);
    let px = img.pixel(200, 150);
    assert!((px[0] as i32 - accent.r as i32).abs() <= 2 && (px[2] as i32 - accent.b as i32).abs() <= 2, "{px:?} vs {accent:?}");
    assert_eq!(img.pixel(50, 50), [255, 255, 255, 255]);
}

/// A picture asked for past the largest one is smaller, not cut: both sides have one scale.
#[test]
fn a_picture_past_the_largest_shows_the_whole_slide() {
    let red = Shape {
        id: ShapeId(500),
        xfrm: Some(Xfrm::new(3900.0, 0.0, 100.0, 10.0)),
        fill: Some(kition_slide_model::Fill::solid(Color::rgb(kition_slide_model::Rgb(255, 0, 0)))),
        ..Default::default()
    };
    let mut p = slide_file_with(vec![red]);
    p.slide_size = kition_slide_model::Size::new(4000.0, 10.0);
    let img = render_slide(&p, 0, &RenderOpts { scale: 8.0, ..Default::default() });
    assert_eq!((img.width, img.height), (MAX_SIDE, 40));
    assert_eq!((img.pixel(15_990, 20), img.pixel(15_500, 20)), ([255, 0, 0, 255], [255, 255, 255, 255]));
    let square = largest_scale(kition_slide_model::Size::new(4000.0, 4000.0));
    assert!(square < 4.0 && (4000.0 * square).powi(2) <= MAX_PIXELS as f64);
}

/// A slide with its own colour mapping shows the master's background and drawings in it too.
#[test]
fn a_slides_own_colour_mapping_paints_what_its_master_shows() {
    let mut p = SlideFile::default();
    let sh = Shape {
        id: ShapeId(500),
        xfrm: Some(Xfrm::new(100.0, 100.0, 200.0, 100.0)),
        fill: Some(kition_slide_model::Fill::solid(Color::theme(kition_slide_color::SchemeSlot::Text1))),
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut p.masters[0]).shapes.push(sh);
    let opts = RenderOpts { scale: 0.5, ..Default::default() };
    let img = render_slide(&p, 0, &opts);
    let (background, drawing) = (img.pixel(5, 5), img.pixel(100, 75));
    assert_ne!(background, drawing);
    let own = r#"<a:overrideClrMapping bg1="dk1" tx1="lt1" bg2="dk2" tx2="lt2"/>"#;
    std::sync::Arc::make_mut(&mut p.slides[0]).raw_ext = Some(own.into());
    let img = render_slide(&p, 0, &opts);
    assert_eq!((img.pixel(5, 5), img.pixel(100, 75)), (drawing, background));
}

/// A slide whose mapping gives the first accent to the background and another to the accent shows
/// what its master draws in the first accent.
#[test]
fn a_slides_own_colour_mapping_paints_its_accents() {
    let accent = |slot| Shape {
        id: ShapeId(500),
        xfrm: Some(Xfrm::new(100.0, 100.0, 200.0, 100.0)),
        fill: Some(kition_slide_model::Fill::solid(Color::theme(slot))),
        ..Default::default()
    };
    let opts = RenderOpts { scale: 0.5, ..Default::default() };
    let mut p = SlideFile::default();
    std::sync::Arc::make_mut(&mut p.masters[0]).shapes.push(accent(kition_slide_color::SchemeSlot::Accent3));
    let third = render_slide(&p, 0, &opts).pixel(100, 75);
    std::sync::Arc::make_mut(&mut p.masters[0]).shapes = vec![accent(kition_slide_color::SchemeSlot::Accent1)];
    let first = render_slide(&p, 0, &opts).pixel(100, 75);
    let own = r#"<a:overrideClrMapping bg1="accent1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent3"/>"#;
    std::sync::Arc::make_mut(&mut p.slides[0]).raw_ext = Some(own.into());
    let img = render_slide(&p, 0, &opts);
    assert_eq!((img.pixel(5, 5), img.pixel(100, 75)), (first, third), "the background in the first accent, the drawing not");
    assert_ne!(first, third);
}

#[test]
fn text_draws_ink() {
    let mut sh = Shape { id: ShapeId(501), xfrm: Some(Xfrm::new(0.0, 0.0, 960.0, 540.0)), text_box: true, ..Default::default() };
    let mut t = TextBody::plain("HELLO WORLD");
    t.paragraphs[0].runs[0].props.font_size = Some(120.0);
    sh.text = Some(t);
    let p = slide_file_with(vec![sh]);
    let img = render_slide(&p, 0, &RenderOpts { scale: 0.5, ..Default::default() });
    let dark = img.pixels.as_chunks::<4>().0.iter().filter(|px| px[0] < 128).count();
    assert!(dark > 500, "dark pixels {dark}");
}

#[test]
fn every_preset_renders_without_panic() {
    let shapes: Vec<Shape> = kition_slide_geom::preset::CATALOG
        .iter()
        .enumerate()
        .map(|(i, pr)| Shape {
            id: ShapeId(1000 + i as u32),
            xfrm: Some(Xfrm::new((i % 16) as f64 * 60.0, (i / 16) as f64 * 55.0, 50.0, 45.0)),
            geom: Geom::preset(pr.name),
            style: Some(kition_slide_model::style::accent_style(kition_slide_color::SchemeSlot::Accent2)),
            ..Default::default()
        })
        .collect();
    let p = slide_file_with(shapes);
    let img = render_slide(&p, 0, &RenderOpts { scale: 1.0, edit: true, ..Default::default() });
    assert_eq!(img.width, 960);
}

#[test]
fn effects_tables_charts_render() {
    let mut sh = Shape {
        id: ShapeId(600),
        xfrm: Some(Xfrm::new(50.0, 50.0, 200.0, 100.0)),
        style: Some(kition_slide_model::style::accent_style(kition_slide_color::SchemeSlot::Accent1)),
        ..Default::default()
    };
    sh.effects = Some(kition_slide_model::Effects {
        shadow: Some(kition_slide_model::style::Shadow {
            color: Color::from(kition_slide_color::Rgba::BLACK),
            blur: 8.0,
            distance: 6.0,
            angle: 45.0,
            sx: 1.0,
            sy: 1.0,
            kx: 0.0,
            ky: 0.0,
            align: None,
            rotate_with_shape: false,
        }),
        glow: Some(kition_slide_model::style::Glow { color: Color::from(kition_slide_color::Rgba::rgb(255, 200, 0)), size: 6.0 }),
        soft_edge: Some(4.0),
        ..Default::default()
    });
    let mut t = Table::new(3, 3, 300.0, 30.0);
    t.cell_mut(0, 0).unwrap().text = TextBody::plain("Head");
    let tbl = Shape { id: ShapeId(601), xfrm: Some(Xfrm::new(300.0, 50.0, 300.0, 90.0)), kind: ShapeKind::Table(t), ..Default::default() };
    let mut charts = vec![];
    for (i, k) in [
        PlotKind::Column,
        PlotKind::Bar,
        PlotKind::Line,
        PlotKind::Pie,
        PlotKind::Doughnut,
        PlotKind::Area,
        PlotKind::Scatter,
        PlotKind::StackedColumn,
    ]
    .iter()
    .enumerate()
    {
        charts.push(Shape {
            id: ShapeId(700 + i as u32),
            xfrm: Some(Xfrm::new(i as f64 * 110.0, 300.0, 100.0, 100.0)),
            kind: ShapeKind::Chart(Box::new(kition_slide_model::chart::sample(*k))),
            ..Default::default()
        });
    }
    let mut all = vec![sh, tbl];
    all.extend(charts);
    let p = slide_file_with(all);
    let img = render_slide(&p, 0, &RenderOpts { scale: 1.0, ..Default::default() });
    // Shadow darkens below-right of the shape.
    let px = img.pixel(258, 156);
    assert!(px[0] < 250, "{px:?}");
}

#[test]
fn placeholder_prompts_only_in_edit_view() {
    let p = SlideFile::default();
    let edit = render_slide(&p, 0, &RenderOpts { scale: 0.5, edit: true, ..Default::default() });
    let show = render_slide(&p, 0, &RenderOpts { scale: 0.5, ..Default::default() });
    let ink = |i: &Image| i.pixels.as_chunks::<4>().0.iter().filter(|px| px[0] < 200).count();
    assert!(ink(&edit) > 100);
    assert_eq!(ink(&show), 0);
}

#[test]
fn png_encodes() {
    let p = SlideFile::default();
    let img = render_slide(&p, 0, &RenderOpts { scale: 0.1, ..Default::default() });
    let png = img.to_png();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(!img.to_jpeg(80).is_empty());
}

#[test]
fn crop_dest_math() {
    let r = crop_dest(Rect::new(0.0, 0.0, 100.0, 100.0), [0.5, 0.0, 0.0, 0.0]);
    assert!((r.x0 + 100.0).abs() < 1e-9 && (r.width() - 200.0).abs() < 1e-9);
    let r = crop_dest(Rect::new(0.0, 0.0, 100.0, 100.0), [f64::NAN, 2.0, -50.0, 0.0]);
    assert!(r.x0.is_finite() && r.y1.is_finite());
}

#[test]
fn custom_path_parse() {
    let p = parse_path("M 0 0 L 10 0 C 1 2 3 4 5 6 Q 1 1 2 2 Z garbage L x y");
    assert!(p.elements().len() >= 5);
    assert!(parse_path("").elements().is_empty());
}

#[test]
fn a_cells_stored_shrink_is_the_saved_result_even_when_the_text_overflows() {
    // No engine step fits a cell's text: its stored scale is the file's saved result, as an
    // imported shape's is. A merged cell keeps its stored height, so its text can overflow.
    let text = (0..10).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
    let table = |row: f64| {
        let mut t = Table::new(2, 1, 300.0, row);
        let top = t.cell_mut(0, 0).unwrap();
        top.text = TextBody::plain(&text);
        top.text.autofit = Some(kition_slide_model::text::Autofit::Shrink { font_scale: 0.9, line_spacing_reduction: 0.0 });
        top.row_span = 2;
        t.cell_mut(1, 0).unwrap().v_merge = true;
        t
    };
    let placed_layout = |t: Table| {
        let h = t.rows.iter().map(|r| r.height).sum();
        let tbl = Shape { id: ShapeId(611), xfrm: Some(Xfrm::new(0.0, 0.0, 300.0, h)), kind: ShapeKind::Table(t), ..Default::default() };
        let p = slide_file_with(vec![tbl]);
        place_slide(&p, 0, &RenderOpts::default()).texts.into_iter().next().expect("the cell's text").layout
    };
    let roomy = placed_layout(table(1000.0));
    assert_eq!(roomy.font_scale, 0.9);
    // Rows 5% short of the text at the stored scale.
    let short = (roomy.content_height / 1.05 + 7.2) / 2.0;
    let l = placed_layout(table(short));
    assert_eq!(l.font_scale, 0.9);
    assert!(l.overflow);
}

#[test]
fn a_table_is_drawn_in_the_style_its_file_defines() {
    const STYLES: &str = r#"<a:tblStyleLst xmlns:a="x"><a:tblStyle styleId="{0A1B}" styleName="Plain">
      <a:wholeTbl><a:tcStyle><a:tcBdr><a:insideH><a:ln w="50800"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></a:insideH></a:tcBdr>
        <a:fill><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>
      <a:firstCol><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:fill></a:tcStyle></a:firstCol>
    </a:tblStyle></a:tblStyleLst>"#;
    let mut t = Table::new(2, 2, 200.0, 50.0);
    (t.style, t.first_col) = ("{0A1B}".into(), true);
    let table = Shape { id: ShapeId(610), xfrm: Some(Xfrm::new(100.0, 100.0, 200.0, 100.0)), kind: ShapeKind::Table(t), ..Default::default() };
    let mut p = slide_file_with(vec![table]);
    let accent = kition_slide_color::SchemeExt::rgba(&p.masters[0].theme.colors, kition_slide_color::SchemeSlot::Accent1);
    let opts = RenderOpts { scale: 1.0, ..Default::default() };
    // A style no part defines is drawn as the default one, whose header is filled.
    assert_eq!(render_slide(&p, 0, &opts).pixel(250, 110), [accent.r, accent.g, accent.b, 255]);
    let part = kition_slide_model::MediaId(900);
    p.media.push(kition_slide_model::MediaItem { id: part, data: std::sync::Arc::new(STYLES.as_bytes().to_vec()), ..Default::default() });
    p.kept_parts.push(kition_slide_model::KeptPart {
        name: "ppt/tableStyles.xml".into(),
        media: part,
        from: "presentation".into(),
        rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles".into(),
        ..Default::default()
    });
    let img = render_slide(&p, 0, &opts);
    let (first, header, between, edge) = (img.pixel(150, 110), img.pixel(250, 110), img.pixel(250, 150), img.pixel(250, 199));
    assert_eq!((first, header, between), ([0, 255, 0, 255], [255, 255, 255, 255], [255, 0, 0, 255]));
    assert_eq!(edge, [255, 255, 255, 255], "no line at the table's edge");
}

#[test]
fn a_shape_is_drawn_as_its_camera_shows_it() {
    let raw = r#"<a:scene3d xmlns:a="urn:a"><a:camera prst="perspectiveRelaxedModerately" fov="5400000"><a:rot lat="17390630" lon="0" rev="0"/></a:camera></a:scene3d><a:sp3d xmlns:a="urn:a" extrusionH="127000"/>"#;
    let blue = [0, 0, 255, 255];
    let deck = slide_file_with(vec![Shape {
        id: ShapeId(620),
        xfrm: Some(Xfrm::new(200.0, 100.0, 400.0, 200.0)),
        fill: Some(Fill::solid(Color::rgb(kition_slide_model::Rgb(0, 0, 255)))),
        line: Some(Line::none()),
        effects: Some(Effects { raw3d: Some(raw.into()), ..Default::default() }),
        ..Default::default()
    }]);
    let opts = RenderOpts { scale: 1.0, ..Default::default() };
    let img = render_slide(&deck, 0, &opts);
    // Laid back 70 degrees: a third as high, narrow behind and wide in front, its front side under it.
    let row = |img: &Image, y: u32| (0..960).filter(|&x| img.pixel(x, y) == blue).count();
    assert_eq!((img.pixel(400, 200), img.pixel(400, 130), img.pixel(400, 270)), (blue, [255; 4], [255; 4]));
    let (behind, front) = (row(&img, 175), row(&img, 235));
    assert!(behind < 370 && front > 430, "{behind} behind, {front} in front");
    let side = img.pixel(400, 245);
    assert!(side[2] > 150 && side[2] < 250 && side[0] == 0, "the side is a darker blue: {side:?}");
    // While its text is edited it lies flat, where the editor's caret is.
    let flat = render_slide(&deck, 0, &RenderOpts { edit: true, editing: Some(ShapeId(620)), ..opts });
    assert_eq!((flat.pixel(400, 110), row(&flat, 200)), (blue, 400));
}

#[test]
fn a_tables_shadow_and_reflection_come_from_its_filled_cells() {
    use kition_slide_model::style::{RectAlign, Reflection, Shadow};
    let draw = |effects: Effects, clear: bool| {
        let mut t = Table::new(2, 2, 200.0, 50.0);
        t.style = "none".into();
        for cell in t.rows.iter_mut().flat_map(|row| &mut row.cells) {
            cell.fill = Some(Fill::solid(Color::rgb(kition_slide_model::Rgb(0, 0, 255))));
        }
        if clear {
            t.cell_mut(1, 1).unwrap().fill = Some(Fill::None);
        }
        let frame = Some(Xfrm::new(100.0, 100.0, 200.0, 100.0));
        let table = Shape { id: ShapeId(610), xfrm: frame, kind: ShapeKind::Table(t), effects: Some(effects), ..Default::default() };
        render_slide(&slide_file_with(vec![table]), 0, &RenderOpts { scale: 1.0, ..Default::default() })
    };
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    // A shadow 20 points to the right, black: under the cells that have a fill only.
    let shadow = Shadow { distance: 20.0, ..Shadow::new(Color::rgb(kition_slide_model::Rgb(0, 0, 0))) };
    let img = draw(Effects { shadow: Some(shadow.clone()), ..Default::default() }, true);
    assert_eq!((img.pixel(150, 125), img.pixel(310, 125), img.pixel(310, 175)), ([0, 0, 255, 255], [0, 0, 0, 255], WHITE));
    // One a fifth as high stands on the edge it is aligned to: over the top or, flipped, below.
    let low = Shadow { distance: 0.0, sy: -0.2, align: Some(RectAlign::Bottom), ..shadow };
    let img = draw(Effects { shadow: Some(low), ..Default::default() }, false);
    assert_eq!((img.pixel(150, 210), img.pixel(150, 230)), ([0, 0, 0, 255], WHITE));
    // The reflection begins at the bottom edge and fades out over half the height.
    let reflection = Reflection { start_alpha: 1.0, end_alpha: 0.0, end_pos: 0.5, ..Default::default() };
    let img = draw(Effects { reflection: Some(reflection), ..Default::default() }, false);
    let (near, far) = (img.pixel(150, 203), img.pixel(150, 270));
    assert!(near[2] == 255 && near[0] < 40, "the cells' blue: {near:?}");
    assert_eq!(far, WHITE);
}

#[test]
fn table_rows_of_zero_height_grow_to_fit_text() {
    // pandoc and python-pptx write `<a:tr h="0">`: the stored row height is only a minimum.
    let mut t = Table::new(3, 2, 300.0, 0.0);
    for (r, row) in [["Col A", "Col B"], ["1", "alpha"], ["2", "beta"]].iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            t.cell_mut(r, c).unwrap().text = TextBody::plain(text);
        }
    }
    let tbl = Shape { id: ShapeId(610), xfrm: Some(Xfrm::new(100.0, 100.0, 300.0, 0.0)), kind: ShapeKind::Table(t.clone()), ..Default::default() };
    let p = slide_file_with(vec![tbl]);
    let ctx = kition_slide_model::resolve::Ctx::for_slide(&p, &p.slides[0]).unwrap();
    let hs = crate::table::row_heights(&ctx, &t, &kition_slide_text::NoFields);
    assert_eq!(hs.len(), 3);
    assert!(hs.iter().all(|h| *h > 10.0), "{hs:?}");
    let tops: Vec<f64> = crate::table::cell_rects(&t, &hs).iter().filter(|(_, c, _)| *c == 0).map(|(_, _, r)| r.y0).collect();
    assert!(tops.len() == 3 && tops.windows(2).all(|w| w[1] > w[0] + 10.0), "{tops:?}");
    // A taller stored height is kept.
    let mut tall = t;
    tall.rows[1].height = 200.0;
    assert_eq!(crate::table::row_heights(&ctx, &tall, &kition_slide_text::NoFields)[1], 200.0);
    // The PDF text layer gets every cell's text, rows one below the other.
    let placed = place_slide(&p, 0, &RenderOpts::default());
    let top = |s: &str| {
        let pt = placed.texts.iter().find(|pt| pt.body.text() == s).unwrap_or_else(|| panic!("no placed text {s:?}"));
        (pt.transform * kurbo::Point::new(0.0, pt.layout.lines[0].top)).y
    };
    assert!(top("Col A") < top("1") && top("1") < top("2"));
    assert!((top("alpha") - top("1")).abs() < 1.0 && (top("beta") - top("2")).abs() < 1.0);
    assert!(top("Col B") >= 100.0);
}

#[test]
fn blend_ends_match_the_slides_and_mixes_backdrops() {
    let sh = Shape {
        id: ShapeId(500),
        xfrm: Some(Xfrm::new(100.0, 100.0, 200.0, 100.0)),
        style: Some(kition_slide_model::style::accent_style(kition_slide_color::SchemeSlot::Accent1)),
        ..Default::default()
    };
    let mut p = slide_file_with(vec![sh.clone()]);
    let mut dark = (*p.slides[0]).clone();
    dark.background =
        Some(kition_slide_model::Background::Fill { fill: kition_slide_model::Fill::solid(Color::from(kition_slide_color::Rgba::rgb(0, 0, 0))) });
    p.slides.push(std::sync::Arc::new(dark));
    let o = RenderOpts { scale: 0.5, ..Default::default() };
    let shapes = vec![(sh, false)];
    // At the ends the frame is the slide itself; the shape stays opaque throughout.
    assert_eq!(render_blend(&p, 0, 1, 1.0, &shapes, &[], &[], &o).pixels, render_slide(&p, 1, &o).pixels);
    let mid = render_blend(&p, 0, 1, 0.5, &shapes, &[], &[], &o);
    let px = mid.pixel(5, 5);
    assert!((px[0] as i32 - 128).abs() <= 3, "{px:?}");
    assert_eq!(mid.pixel(100, 75), render_slide(&p, 1, &o).pixel(100, 75));
    // Hostile input: bad indices and NaN never panic.
    assert_eq!(render_blend(&p, 0, 9, 0.5, &shapes, &[], &[], &o).width, 0);
    let _ = render_blend(&p, 0, 1, f64::NAN, &shapes, &[], &[], &o);
}

fn text_shape(id: u32, text: &str, x: f64, y: f64) -> Shape {
    let mut t = TextBody::plain(text);
    for p in &mut t.paragraphs {
        for r in &mut p.runs {
            r.props.font_size = Some(40.0);
        }
    }
    Shape { id: ShapeId(id), xfrm: Some(Xfrm::new(x, y, 600.0, 120.0)), text_box: true, text: Some(t), ..Default::default() }
}

#[test]
fn morph_text_tokens_are_words_or_characters() {
    let p = SlideFile::default();
    let rctx = Ctx::for_slide(&p, &p.slides[0]).unwrap();
    let s = text_shape(1, "Hello big  world\nHello", 0.0, 0.0);
    let l = kition_slide_text::layout(
        &rctx,
        &s,
        s.text.as_ref().unwrap(),
        &Opts {
            rect: Rect::new(0.0, 0.0, 600.0, 120.0),
            fields: &kition_slide_text::NoFields,
            prompt_color: None,
            no_shrink: false,
            empty_bullets: false,
        },
    );
    assert_eq!(morph_text::token_keys(&l, false), ["Hello", "big", "world", "Hello"]);
    assert_eq!(morph_text::token_keys(&l, true).concat(), "Hellobigworld".to_string() + "Hello");
    assert_eq!(morph_text::token_keys(&l, true).len(), 18);
}

#[test]
fn morph_text_ends_match_the_slides() {
    let from = Xfrm::new(100.0, 60.0, 600.0, 120.0);
    let to = Xfrm::new(200.0, 300.0, 600.0, 120.0);
    let mut p = slide_file_with(vec![text_shape(1, "Hello wide world", from.x, from.y)]);
    let mut b = (*p.slides[0]).clone();
    b.shapes = vec![text_shape(1, "world says Hello", to.x, to.y)];
    p.slides.push(std::sync::Arc::new(b));
    let o = RenderOpts { scale: 0.5, ..Default::default() };
    let frame = |t: f64| {
        let x = Xfrm::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t, 600.0, 120.0);
        let mut sb = text_shape(10, "world says Hello", 0.0, 0.0);
        let mut sa = text_shape(11, "Hello wide world", 0.0, 0.0);
        sb.xfrm = Some(x);
        sa.xfrm = Some(x);
        let tm = TextMorph { old: ShapeId(11), new: ShapeId(10), from, to, chars: false, t };
        render_blend(&p, 0, 1, t, &[(sb, false), (sa, true)], &[tm], &[], &o)
    };
    // Warm up: faces load lazily (a background scan runs), so the first render may still fall back.
    let _ = (render_slide(&p, 0, &o), render_slide(&p, 1, &o), frame(0.5));
    let close = |a: &Image, b: &Image| a.pixels.iter().zip(&b.pixels).filter(|(x, y)| x.abs_diff(**y) > 8).count();
    let d0 = close(&frame(0.0), &render_slide(&p, 0, &o));
    assert!(d0 < 40, "start differs {d0}");
    let d1 = close(&frame(1.0), &render_slide(&p, 1, &o));
    assert!(d1 < 40, "end differs {d1}");
    // Halfway the shared words are on their way: ink between the two texts' rows.
    let mid = frame(0.5);
    let ink = (95..140).flat_map(|y| (0..480).map(move |x| (x, y))).filter(|&(x, y)| mid.pixel(x, y)[0] < 128).count();
    assert!(ink > 50, "ink {ink}");
}

/// A text box holding one run of `kind` (a field type, or plain text for `None`) saved as `saved`.
fn field_shape(kind: Option<&str>, saved: &str) -> Shape {
    let mut sh = text_shape(1, saved, 40.0, 40.0);
    if let (Some(k), Some(run)) = (kind, sh.text.as_mut().and_then(|t| t.paragraphs[0].runs.first_mut())) {
        run.kind = kition_slide_model::text::RunKind::Field { field: k.into(), format: None };
    }
    sh
}

#[test]
fn date_fields_show_the_date_in_their_format() {
    use kition_slide_text::datetime::DateTime;
    let fri = DateTime::new(2026, 10, 9, 20, 5, 7);
    let at = |p: &SlideFile, now: DateTime| render_slide(p, 0, &RenderOpts { scale: 0.5, now: Some(now), ..Default::default() });
    let mut p = slide_file_with(vec![field_shape(Some("dateTime"), "1/1/2000")]);
    let _ = at(&p, fri); // faces load lazily
    // The field shows the date (it changes with the clock), not its saved text.
    let a = at(&p, fri);
    assert!(diff_px(&a, &at(&p, DateTime::new(2027, 3, 4, 0, 0, 0))) > 0);
    let shown = slide_file_with(vec![field_shape(None, "10/9/2026")]);
    assert_eq!(diff_px(&a, &at(&shown, fri)), 0, "a date field without a format is M/d/yyyy");
    // Another slide's fixed date (a slide file-wide Header & Footer text) doesn't replace it.
    p.header_footer.date_text = "Fixed on another slide".into();
    assert_eq!(diff_px(&a, &at(&p, fri)), 0);
    // Every pattern is written out; the run's language orders numeric dates.
    let f = Renderer::fields(&p, 0, &RenderOpts { now: Some(fri), ..Default::default() });
    assert_eq!(f.field_in("dateTime", Some("MMMM d, yyyy"), Some("en-US")).as_deref(), Some("October 9, 2026"));
    assert_eq!(f.field_in("datetimeFigureOut", None, Some("en-GB")).as_deref(), Some("09/10/2026"));
    assert_eq!(f.field_in("dateTime", Some("h:mm:ss a"), None).as_deref(), Some("8:05:07 PM"));
    assert_eq!(f.field("slideNumber").as_deref(), Some("1"));
    // A date the app can't compute (no clock, unknown type, other-language names) keeps the saved text.
    assert_eq!(SlideFields { now: None, ..f }.field("dateTime"), None);
    let unknown = slide_file_with(vec![field_shape(Some("datetime99"), "Saved text")]);
    let plain = slide_file_with(vec![field_shape(None, "Saved text")]);
    assert_eq!(diff_px(&at(&unknown, fri), &at(&plain, fri)), 0);
    // An explicit override still wins.
    let o = RenderOpts { date_text: Some("Today".into()), now: Some(fri), ..Default::default() };
    assert_eq!(Renderer::fields(&p, 0, &o).field("dateTime").as_deref(), Some("Today"));
}

/// Channel values that differ noticeably between two images of the same size.
fn diff_px(a: &Image, b: &Image) -> usize {
    a.pixels.iter().zip(&b.pixels).filter(|(x, y)| x.abs_diff(**y) > 64).count()
}

/// Two 8×8 frames, red then blue, 100 ms each.
fn two_frame_gif() -> Vec<u8> {
    use image::{Delay, Frame, Rgba, RgbaImage};
    let frame = |c: [u8; 4]| Frame::from_parts(RgbaImage::from_pixel(8, 8, Rgba(c)), 0, 0, Delay::from_numer_denom_ms(100, 1));
    let mut out = Vec::new();
    image::codecs::gif::GifEncoder::new(&mut out).encode_frames([frame([255, 0, 0, 255]), frame([0, 0, 255, 255])]).expect("gif");
    out
}

#[test]
fn animated_gif_shows_the_frame_for_its_time() {
    let mut p = SlideFile::default();
    let media = p.add_media("a.gif", "image/gif", two_frame_gif());
    let fill = kition_slide_model::style::picture_fill(media);
    let sh = Shape { id: ShapeId(600), xfrm: Some(Xfrm::new(0.0, 0.0, 960.0, 540.0)), kind: ShapeKind::Picture { fill }, ..Default::default() };
    std::sync::Arc::make_mut(&mut p.slides[0]).shapes = vec![sh];
    let at = |t: Option<f64>| {
        let times: Vec<(ShapeId, f64)> = t.map(|t| vec![(ShapeId(600), t)]).unwrap_or_default();
        render_slide(&p, 0, &RenderOpts { scale: 0.1, gif_times: &times, ..Default::default() }).pixel(48, 27)
    };
    let red = |px: [u8; 4]| px[0] > 200 && px[2] < 60;
    let blue = |px: [u8; 4]| px[2] > 200 && px[0] < 60;
    assert!(red(at(None)), "no time: the first frame, as exports draw it");
    assert!(red(at(Some(0.05))));
    assert!(blue(at(Some(0.15))));
    assert!(red(at(Some(0.25))), "it loops");
    let bytes = p.media(media).map(|m| m.data.clone()).expect("media");
    let adj = Default::default();
    assert_eq!(gif_frame(&bytes, &adj, 0.15).map(|f| f.0), Some(1));
    assert_eq!(gif_frame(&bytes, &adj, f64::NAN).map(|f| f.0), Some(0));
    assert!(gif_frame(&std::sync::Arc::new(b"\x89PNG".to_vec()), &adj, 0.0).is_none());
}

#[test]
fn morph_path_ends_match_the_slides() {
    let from = Xfrm::new(100.0, 100.0, 200.0, 200.0);
    let to = Xfrm::new(500.0, 150.0, 300.0, 150.0);
    let form = |id: u32, g: &str, x: Xfrm| Shape {
        id: ShapeId(id),
        xfrm: Some(x),
        geom: Geom::preset(g),
        style: Some(kition_slide_model::style::accent_style(kition_slide_color::SchemeSlot::Accent1)),
        ..Default::default()
    };
    let mut p = slide_file_with(vec![form(1, "ellipse", from)]);
    let mut b = (*p.slides[0]).clone();
    b.shapes = vec![form(1, "star5", to)];
    p.slides.push(std::sync::Arc::new(b));
    let o = RenderOpts { scale: 0.5, ..Default::default() };
    let frame = |t: f64| {
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        let x = Xfrm::new(lerp(from.x, to.x), lerp(from.y, to.y), lerp(from.width, to.width), lerp(from.height, to.height));
        let pm = PathMorph { id: ShapeId(10), from: Geom::preset("ellipse"), from_box: from, to_box: to, t };
        render_blend(&p, 0, 1, t, &[(form(10, "star5", x), false)], &[], &[pm], &o)
    };
    // The morph splits the outlines into more curves, which flatten slightly differently: edge pixels
    // may differ a little, a different shape differs a lot.
    let differ = |a: &Image, b: &Image| a.pixels.iter().zip(&b.pixels).filter(|(x, y)| x.abs_diff(**y) > 60).count();
    // At the start the star is still the circle, at the end the star.
    let d0 = differ(&frame(0.0), &render_slide(&p, 0, &o));
    assert!(d0 < 40, "start differs {d0}");
    let d1 = differ(&frame(1.0), &render_slide(&p, 1, &o));
    assert!(d1 < 40, "end differs {d1}");
    // Without the morph the start would show the star.
    let star = render_blend(&p, 0, 1, 0.0, &[(form(10, "star5", from), false)], &[], &[], &o);
    assert!(differ(&star, &render_slide(&p, 0, &o)) > 400);
    // Halfway the shape is filled around the middle of its box.
    let mid = frame(0.5);
    let c = (from.center().to_vec2() + to.center().to_vec2()) * 0.5 * 0.5;
    assert_ne!(mid.pixel(c.x as u32, c.y as u32), [255, 255, 255, 255]);
}

#[test]
fn morph_path_fades_a_fill_only_one_side_has() {
    let bx = Xfrm::new(100.0, 100.0, 200.0, 200.0);
    let form = |id: u32, g: &str| Shape {
        id: ShapeId(id),
        xfrm: Some(bx),
        geom: Geom::preset(g),
        style: Some(kition_slide_model::style::accent_style(kition_slide_color::SchemeSlot::Accent1)),
        ..Default::default()
    };
    let mut p = slide_file_with(vec![form(1, "rect")]);
    let mut b = (*p.slides[0]).clone();
    b.shapes = vec![form(1, "line")];
    p.slides.push(std::sync::Arc::new(b));
    let o = RenderOpts { scale: 0.5, ..Default::default() };
    let at = |t: f64| {
        let pm = PathMorph { id: ShapeId(10), from: Geom::preset("rect"), from_box: bx, to_box: bx, t };
        // A point near the line but not on it: inside the shape all the way.
        render_blend(&p, 0, 1, t, &[(form(10, "line"), false)], &[], &[pm], &o).pixel(110, 90)
    };
    let (full, half, none) = (at(0.0), at(0.5), at(1.0));
    assert_eq!(none, [255, 255, 255, 255]);
    assert!(full[0] < 128, "{full:?}");
    // Halfway the fill is half there: between the full colour and the white slide.
    assert!(half[0] > full[0] + 40 && half[0] < 215, "{half:?} vs {full:?}");
}

#[test]
fn text_transform_unmirrors_flips() {
    // Asymmetric text rect in a 100×50 box: flips move the rect, never mirror the text.
    let tr = Rect::new(10.0, 0.0, 40.0, 50.0);
    let at = |x: Xfrm, p: Point| text_transform(x.affine(), tr, 0.0) * p;
    let near = |a: Point, b: Point| (a - b).hypot() < 1e-9;
    let base = Xfrm::new(0.0, 0.0, 100.0, 50.0);
    // flipH: the rect moves to 60..90 and the text still runs left to right.
    let h = Xfrm { flip_h: true, ..base };
    assert!(near(at(h, Point::new(10.0, 0.0)), Point::new(60.0, 0.0)));
    assert!(near(at(h, Point::new(40.0, 50.0)), Point::new(90.0, 50.0)));
    // flipV: the text is turned 180° in its (vertically mirrored) rect.
    let v = Xfrm { flip_v: true, ..base };
    assert!(near(at(v, Point::new(10.0, 0.0)), Point::new(40.0, 50.0)));
    assert!(near(at(v, Point::new(40.0, 50.0)), Point::new(10.0, 0.0)));
    // Both flips: the same as a 180° turn.
    let hv = Xfrm { flip_h: true, flip_v: true, ..base };
    let turned = Xfrm { rotation: 180.0, ..base };
    for p in [Point::new(10.0, 0.0), Point::new(40.0, 50.0), Point::new(25.0, 10.0)] {
        assert!(near(at(hv, p), at(turned, p)));
    }
    // Unflipped and hostile input: plain transform, nothing NaN from the helper itself.
    assert_eq!(text_transform(base.affine(), tr, 0.0), base.affine());
    let _ = text_transform(h.affine(), Rect::new(f64::NAN, 0.0, f64::INFINITY, 1.0), f64::NAN);
}

/// Slide with text box `x` holding left-aligned, asymmetric text.
fn flipped_text(x: Xfrm, group: Option<Xfrm>) -> Image {
    let mut s = text_shape(1, "Fly 42 RJ", 0.0, 0.0);
    s.xfrm = Some(x);
    let s = match group {
        Some(g) => Shape {
            id: ShapeId(2),
            xfrm: Some(g),
            kind: ShapeKind::Group { children: vec![s], child: Xfrm::new(0.0, 0.0, 600.0, 120.0) },
            ..Default::default()
        },
        None => s,
    };
    render_slide(&slide_file_with(vec![s]), 0, &RenderOpts { scale: 0.5, ..Default::default() })
}

fn differing(a: &Image, b: &Image) -> usize {
    a.pixels.iter().zip(&b.pixels).filter(|(x, y)| x.abs_diff(**y) > 64).count()
}

#[test]
fn flipped_shapes_draw_readable_text() {
    let base = Xfrm::new(180.0, 200.0, 600.0, 120.0);
    let plain = flipped_text(base, None);
    // Warm up: faces load lazily, so the first render may still fall back.
    let plain = if differing(&plain, &flipped_text(base, None)) > 0 { flipped_text(base, None) } else { plain };
    let turned = flipped_text(Xfrm { rotation: 180.0, ..base }, None);
    assert!(differing(&plain, &turned) > 200, "the comparisons below must mean something");
    // flipH: text as unflipped (the text box is symmetric). flipV and both: turned 180°.
    let d = differing(&plain, &flipped_text(Xfrm { flip_h: true, ..base }, None));
    assert!(d < 40, "flipH mirrored the text: {d}");
    let d = differing(&turned, &flipped_text(Xfrm { flip_v: true, ..base }, None));
    assert!(d < 40, "flipV mirrored the text: {d}");
    let d = differing(&turned, &flipped_text(Xfrm { flip_h: true, flip_v: true, ..base }, None));
    assert!(d < 40, "flipH+flipV: {d}");
    // Rotation then flipH: still the rotated text, not its mirror image.
    let rot = Xfrm { rotation: 30.0, ..base };
    let d = differing(&flipped_text(rot, None), &flipped_text(Xfrm { flip_h: true, ..rot }, None));
    assert!(d < 40, "rotated flipH: {d}");
    // Groups: a flipped group's text isn't mirrored; a flipped child in a flipped group neither.
    let child = Xfrm::new(0.0, 0.0, 600.0, 120.0);
    let d = differing(&plain, &flipped_text(child, Some(Xfrm { flip_h: true, ..base })));
    assert!(d < 40, "group flipH: {d}");
    let d = differing(&plain, &flipped_text(Xfrm { flip_h: true, ..child }, Some(Xfrm { flip_h: true, ..base })));
    assert!(d < 40, "flipH child in flipH group: {d}");
    let d = differing(&turned, &flipped_text(child, Some(Xfrm { flip_v: true, ..base })));
    assert!(d < 40, "group flipV: {d}");
}

/// A text box with one run of `props` (40 pt).
fn run_slide_file(props: kition_slide_model::RunProps) -> SlideFile {
    let mut sh = text_shape(1, "Linked text", 40.0, 40.0);
    if let Some(run) = sh.text.as_mut().and_then(|t| t.paragraphs[0].runs.first_mut()) {
        run.props = kition_slide_model::RunProps { font_size: Some(40.0), ..props };
    }
    slide_file_with(vec![sh])
}

#[test]
fn hyperlinks_draw_in_the_hyperlink_colour_underlined() {
    use kition_slide_model::RunProps;
    use kition_slide_model::text::{Action, Hyperlink};
    let o = RenderOpts { scale: 0.5, ..Default::default() };
    let px = |p: &SlideFile| render_slide(p, 0, &o);
    let diff = |a: &Image, b: &Image| a.pixels.iter().zip(&b.pixels).filter(|(x, y)| x.abs_diff(**y) > 64).count();
    let link = Some(Hyperlink { action: Action::Url { url: "https://example.org".into() }, tooltip: String::new(), highlight_click: false });
    let hlink = Some(Fill::solid(Color::theme(kition_slide_color::SchemeSlot::Hyperlink)));
    let red = Some(Fill::solid(Color::from(Rgba::rgb(200, 0, 0))));
    let _ = px(&run_slide_file(RunProps::default())); // faces load lazily
    let linked = px(&run_slide_file(RunProps { link: link.clone(), ..Default::default() }));
    assert!(diff(&linked, &px(&run_slide_file(RunProps::default()))) > 100, "a link doesn't look like plain text");
    // Exactly the theme's hyperlink colour, single underline.
    let styled = px(&run_slide_file(RunProps { fill: hlink, underline: Some(kition_slide_model::text::Underline::Single), ..Default::default() }));
    assert_eq!(diff(&linked, &styled), 0);
    // A colour on the run itself wins; u="none" drops the underline.
    let own = px(&run_slide_file(RunProps {
        link: link.clone(),
        fill: red.clone(),
        underline: Some(kition_slide_model::text::Underline::None),
        ..Default::default()
    }));
    assert_eq!(diff(&own, &px(&run_slide_file(RunProps { fill: red.clone(), ..Default::default() }))), 0);
    let own = px(&run_slide_file(RunProps { link, fill: red.clone(), ..Default::default() }));
    assert_eq!(
        diff(&own, &px(&run_slide_file(RunProps { fill: red, underline: Some(kition_slide_model::text::Underline::Single), ..Default::default() }))),
        0
    );
}

#[test]
fn table_cell_diagonals_are_drawn() {
    let mut t = Table::new(1, 1, 100.0, 100.0);
    t.style = "none".into();
    let red = kition_slide_model::style::Line {
        fill: Some(Fill::solid(Color::from(kition_slide_color::Rgba::rgb(255, 0, 0)))),
        width: Some(4.0),
        ..Default::default()
    };
    t.cell_mut(0, 0).unwrap().diagonal_down = Some(red);
    let tbl = Shape { id: ShapeId(1), xfrm: Some(Xfrm::new(100.0, 100.0, 100.0, 100.0)), kind: ShapeKind::Table(t), ..Default::default() };
    let img = render_slide(&slide_file_with(vec![tbl]), 0, &RenderOpts { scale: 1.0, ..Default::default() });
    let on = img.pixel(150, 150);
    let off = img.pixel(180, 120);
    assert!(on[0] > 200 && on[1] < 80, "the diagonal crosses the centre: {on:?}");
    assert!(off[1] > 200, "the opposite corner stays clear: {off:?}");
}

#[test]
fn empty_smart_graphic_paragraphs_show_their_prompts_in_their_formatting() {
    // A node with an empty first paragraph and a filled second: only the empty one shows its prompt,
    // in the paragraph's end formatting; a prompt beyond the paragraphs gets a paragraph like the last.
    use kition_slide_model::text::{Paragraph, Run, RunProps};
    let props = RunProps { font_size: Some(20.0), ..Default::default() };
    let body = TextBody {
        paragraphs: vec![
            Paragraph { end_props: props.clone(), ..Default::default() },
            Paragraph { runs: vec![Run::with("Kept", props.clone())], ..Default::default() },
        ],
        ..Default::default()
    };
    let shown = with_prompts(&body, &[Some("[Text]".into()), Some("[Other]".into()), Some("[More]".into())]).expect("prompts show");
    let texts: Vec<String> = shown.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect()).collect();
    assert_eq!(texts, ["[Text]", "Kept", "[More]"]);
    assert_eq!(shown.paragraphs[0].runs[0].props.font_size, Some(20.0));
    assert!(with_prompts(&body, &[None]).is_none() && with_prompts(&body, &[]).is_none());
}

/// A title with fields reads as the slide shows it: today's date in its pattern and the slide's
/// number, not the text saved for them. Capitals are a look, not its letters.
#[test]
fn a_shown_title_has_its_fields_values() {
    use kition_slide_model::text::{Caps, Run, RunKind};
    let mut p = SlideFile::default();
    let field = |field: &str, format: Option<&str>, saved: &str| Run {
        text: saved.into(),
        kind: RunKind::Field { field: field.into(), format: format.map(Into::into) },
        ..Default::default()
    };
    let now = kition_slide_text::datetime::DateTime::now_local();
    let opts = RenderOpts { now: Some(now), ..Default::default() };
    let slide = Arc::make_mut(&mut p.slides[0]);
    let title = slide.shapes.iter_mut().find(|shape| shape.ph_type().is_some_and(PhType::is_title)).unwrap();
    let mut word = Run { text: "Plan ".into(), ..Default::default() };
    word.props.caps = Some(Caps::All);
    title.text = Some(TextBody::plain(""));
    title.text.as_mut().unwrap().paragraphs[0].runs =
        vec![word, field("dateTime", None, "saved"), Run { text: " / ".into(), ..Default::default() }, field("slideNumber", None, "")];
    let lang = resolve::Ctx::for_slide(&p, &p.slides[0]).map(|ctx| {
        let title = p.slides[0].title_shape().unwrap();
        let paragraph = &title.text.as_ref().unwrap().paragraphs[0];
        resolve::run(&ctx, title, paragraph, &paragraph.runs[1].props).lang
    });
    let today = datetime::field_text("dateTime", None, lang.flatten().as_deref(), now).unwrap();
    assert_eq!(shown_title(&p, 0, &opts), format!("Plan {today} / 1"));
    let named = RenderOpts { date_text: Some("a day".into()), ..opts };
    assert_eq!(shown_title(&p, 0, &named), "Plan a day / 1");
}

/// A footer in the notes is the one the slides show, as it is on a slide, not nothing.
#[test]
fn notes_have_the_footer_of_the_slides() {
    use kition_slide_model::text::{Paragraph, Run, RunKind};
    let mut p = SlideFile::default();
    p.header_footer.footer_text = "Draft".into();
    let footer = Run { text: "old".into(), kind: RunKind::Field { field: "footer".into(), format: None }, ..Default::default() };
    let runs = vec![Run { text: "See: ".into(), ..Default::default() }, footer];
    Arc::make_mut(&mut p.slides[0]).notes = TextBody { paragraphs: vec![Paragraph { runs, ..Default::default() }], ..Default::default() };
    let notes = lay_out_notes(&p, 0, 400.0, 12.0, &RenderOpts::default()).unwrap();
    assert_eq!(notes.layout.shown[0].between((0, usize::MAX)), "See: Draft");
    // A number alone, with no text saved for it, is a note too.
    let number = Run { kind: RunKind::Field { field: "slideNumber".into(), format: None }, ..Default::default() };
    Arc::make_mut(&mut p.slides[0]).notes =
        TextBody { paragraphs: vec![Paragraph { runs: vec![number], ..Default::default() }], ..Default::default() };
    let notes = lay_out_notes(&p, 0, 400.0, 12.0, &RenderOpts::default()).unwrap();
    assert_eq!(notes.layout.shown[0].between((0, usize::MAX)), "1");
}

/// An emoji is drawn in its own colours, in text filled with a gradient too, and fades with the text.
#[test]
fn an_emoji_is_drawn_in_its_own_colours() {
    use kition_slide_model::style::{Gradient, GradientStop};
    let reds = |fill: Option<Fill>, alpha: f64| {
        // A red heart.
        let mut shape = text_shape(2, "\u{2764}\u{fe0f}", 40.0, 40.0);
        for run in shape.text.iter_mut().flat_map(|body| &mut body.paragraphs).flat_map(|para| &mut para.runs) {
            run.props.font_size = Some(60.0);
            run.props.fill =
                fill.clone().or_else(|| Some(Fill::solid(Color::from(Rgba::rgb(0, 0, 0).with_alpha(kition_slide_color::alpha_byte(alpha))))));
        }
        let image = render_slide(&slide_file_with(vec![shape]), 0, &RenderOpts { scale: 1.0, ..Default::default() });
        let count = |is: &dyn Fn([u8; 4]) -> bool| image.pixels.as_chunks::<4>().0.iter().filter(|px| is(**px)).count();
        (count(&|[r, g, b, _]| r > 180 && g < 90 && b < 90), count(&|[r, g, b, _]| r > 220 && g > 90 && g < 230 && b > 90 && b < 230))
    };
    if !kition_slide_fonts::FontDb::global().has_family(kition_slide_fonts::EMOJI_FAMILY) {
        eprintln!("skipped: no kition-resources checkout");
        return;
    }
    let (red, _) = reds(None, 1.0);
    assert!(red > 400, "{red} red pixels");
    let stop = |pos: f64, blue: u8| GradientStop { pos, color: Color::from(Rgba::rgb(0, 0, blue)) };
    let blue = Gradient::linear(vec![stop(0.0, 255), stop(1.0, 90)], 0.0);
    assert_eq!(reds(Some(Fill::Gradient(blue)), 1.0).0, red, "whatever the text is filled with");
    let (faded, pale) = reds(None, 0.5);
    assert!(faded < red / 10 && pale > 400, "half as strong: {faded} red, {pale} pale");
}

/// A sign that is no emoji by itself is drawn in the text's colour.
#[test]
fn a_check_mark_is_drawn_in_the_texts_colour() {
    if !kition_slide_fonts::FontDb::global().has_family("Noto Sans Symbols 2") {
        eprintln!("skipped: no kition-resources checkout");
        return;
    }
    let mut shape = text_shape(2, "\u{2714}\u{2699}", 40.0, 40.0);
    for run in shape.text.iter_mut().flat_map(|body| &mut body.paragraphs).flat_map(|para| &mut para.runs) {
        run.props.font_size = Some(60.0);
        run.props.fill = Some(Fill::solid(Color::from(Rgba::rgb(230, 0, 0))));
    }
    let image = render_slide(&slide_file_with(vec![shape]), 0, &RenderOpts { scale: 1.0, ..Default::default() });
    let count = |is: &dyn Fn([u8; 4]) -> bool| image.pixels.as_chunks::<4>().0.iter().filter(|px| is(**px)).count();
    let red = count(&|[r, g, b, _]| r > 200 && g < 40 && b < 40);
    assert!(red > 400, "{red} red pixels");
    assert_eq!(count(&|[r, ..]| r < 200), 0, "none in another colour");
}
