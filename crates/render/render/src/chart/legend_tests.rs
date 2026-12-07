use super::*;
use kition_slide_model::SlideFile;

fn with_env<T>(c: &Chart, f: impl FnOnce(&Env<'_>) -> T) -> T {
    let p = SlideFile::default();
    let rctx = Ctx::for_slide(&p, &p.slides[0]).unwrap();
    let base = Txt {
        font: Some("Inter".into()),
        font_ea: None,
        font_cs: None,
        size: 16.0,
        spacing: None,
        bold: false,
        italic: false,
        color: Rgba::BLACK,
        rot: None,
    };
    f(&Env { rctx: &rctx, c, m: Affine::IDENTITY, pal: Pal { rctx: &rctx, scheme: None }, base, size: (400.0, 200.0) })
}

fn order(c: &Chart) -> Vec<usize> {
    with_env(c, |e| legend_entries(e).into_iter().filter_map(|entry| entry.series).collect())
}

#[test]
fn stacked_legend_order_depends_on_stack_direction_and_legend_position() {
    for kind in [PlotKind::StackedColumn, PlotKind::PercentColumn, PlotKind::StackedLine, PlotKind::StackedArea] {
        let mut c = kition_slide_model::chart::sample(kind);
        c.legend = Some(LegendPos::Right);
        assert_eq!(order(&c), [2, 1, 0]);
        for pos in ["t", "b", "l", "tr"] {
            c.legend = Some(LegendPos::from_ooxml(pos));
            assert_eq!(order(&c), [0, 1, 2], "top/bottom and unverified side positions keep source order");
        }
    }
    for kind in [PlotKind::StackedBar, PlotKind::PercentBar] {
        let mut c = kition_slide_model::chart::sample(kind);
        for pos in ["r", "t", "b"] {
            c.legend = Some(LegendPos::from_ooxml(pos));
            assert_eq!(order(&c), [0, 1, 2]);
        }
    }
    for kind in [PlotKind::Column, PlotKind::Line, PlotKind::Area] {
        let mut c = kition_slide_model::chart::sample(kind);
        c.legend = Some(LegendPos::Right);
        assert_eq!(order(&c), [0, 1, 2]);
    }
    let mut c = kition_slide_model::chart::sample(PlotKind::Bar);
    for pos in ["r", "t", "b"] {
        c.legend = Some(LegendPos::from_ooxml(pos));
        assert_eq!(order(&c), [2, 1, 0], "clustered bars retain their existing order");
    }
}

#[test]
fn reordered_and_deleted_legend_entries_keep_their_series_paint_and_names() {
    for kind in [PlotKind::StackedColumn, PlotKind::StackedBar] {
        let mut c = kition_slide_model::chart::sample(kind);
        c.legend = Some(LegendPos::Right);
        let colors = [Rgba::rgb(240, 20, 20), Rgba::rgb(20, 180, 20), Rgba::rgb(20, 20, 240)];
        for (i, s) in c.series.iter_mut().enumerate() {
            s.name = SeriesName::Text(format!("Series {i}"));
            s.fill = Some(Fill::solid(Color::from(colors[i])));
            s.stroke = Line { fill: Some(Fill::None), ..Default::default() };
        }
        c.legend_deleted.push(1);
        let original = c.clone();
        with_env(&c, |e| {
            let entries = legend_entries(e);
            let expected = if kind == PlotKind::StackedColumn { [2, 0] } else { [0, 2] };
            assert_eq!(entries.iter().filter_map(|entry| entry.series).collect::<Vec<_>>(), expected);
            let layout = legend_layout(e, &entries, &e.base, "r", Rect::new(0.0, 0.0, 400.0, 200.0), 400.0, 200.0);
            let mut ctx = RenderContext::new_with(400, 200, vello_cpu::RenderSettings { num_threads: 0, ..Default::default() });
            ctx.set_paint(color(Rgba::WHITE, 1.0));
            ctx.fill_rect(&Rect::new(0.0, 0.0, 400.0, 200.0));
            draw_legend(&mut ctx, e, &entries, &layout, &e.base);
            let image = crate::Renderer::default().finish(ctx, 400, 200);
            for ((entry, (key, _)), i) in entries.iter().zip(&layout.items).zip(expected) {
                assert_eq!(entry.text, c.series[i].title());
                assert_eq!(entry.fill, c.series[i].fill);
                let point = key.center();
                assert_eq!(image.pixel(point.x as u32, point.y as u32), [colors[i].r, colors[i].g, colors[i].b, 255]);
            }
        });
        assert_eq!(c, original, "legend layout must not reorder the chart's data");
    }
}

#[test]
fn mixed_groups_and_reversed_value_axes_keep_existing_order() {
    let mut c = kition_slide_model::chart::sample(PlotKind::StackedColumn);
    c.legend = Some(LegendPos::Right);
    c.series[1].kind = Some(PlotKind::Line.kind());
    assert_eq!(order(&c), [0, 1, 2]);
    c.series[1].kind = None;
    c.axes = vec![
        Axis { id: 1, kind: AxisKind::Category, position: AxisPos::Bottom, cross_axis: 2, ..Default::default() },
        Axis { id: 2, kind: AxisKind::Value, position: AxisPos::Left, reversed: true, cross_axis: 1, ..Default::default() },
    ];
    for s in &mut c.series {
        s.axes = vec![1, 2];
    }
    assert_eq!(order(&c), [0, 1, 2]);
    c.axes[1].reversed = false;
    c.axes.push(Axis { id: 3, kind: AxisKind::Value, position: AxisPos::Right, cross_axis: 1, ..Default::default() });
    c.series[1].axes = vec![1, 3];
    assert_eq!(order(&c), [0, 1, 2]);
}
