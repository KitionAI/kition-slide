//! What Kition holds of a chart and a chart part has no place for, in the extension list of the part
//! under Kition's own URI, which other programs skip: the type of a chart that is written as one of
//! another type (a waterfall as columns), its totals and its colour palette. A part without it reads
//! as before.

use kition_slide_model::Chart;
use kition_slide_model::chart::{ChartExt, PlotKind};

use crate::xml::{El, Node, W};

const URI: &str = "https://kition.ai/ns/slide/chart/1";

/// The type a chart of type `kind` is written as: the elements of a chart part that is written anew
/// have no word for the types that are not their own here.
pub(crate) fn written_as(kind: PlotKind) -> PlotKind {
    match kind {
        PlotKind::Waterfall | PlotKind::Histogram | PlotKind::Pareto | PlotKind::Treemap | PlotKind::BoxWhisker => PlotKind::Column,
        PlotKind::Funnel => PlotKind::Bar,
        PlotKind::Sunburst => PlotKind::Doughnut,
        PlotKind::Stock => PlotKind::Line,
        PlotKind::Surface => PlotKind::Area,
        kind => kind,
    }
}

/// The type the elements of the part `root` say, whatever its extension says.
fn type_of(root: &El) -> Option<PlotKind> {
    let mut root = root.clone();
    crate::read::resolve_mc(&mut root, 0);
    crate::read::chart_from_el(&root).map(|chart| chart.plot())
}

/// Whether other programs show `chart` of a `.pptx` as one of another type: not one that is kept in the
/// elements of its type, as a file gave it.
pub(crate) fn another_type_there(chart: &Chart) -> bool {
    let kind = chart.plot();
    let part = || crate::xml::parse(chart.kept.xml.as_ref()?.as_bytes()).ok();
    written_as(kind) != kind && part().and_then(|part| type_of(&part.root)) != Some(kind)
}

/// `chart` as the elements of its part say it, which say it is of type `part`.
pub(crate) fn without(mut chart: Chart, part: PlotKind) -> Chart {
    let (kind, written) = (chart.plot(), written_as(chart.plot()));
    if kind != part && kind != written {
        chart.set_plot(written);
    }
    chart.palette = None;
    for series in &mut chart.series {
        series.totals.clear();
    }
    chart
}

fn is_own(node: &Node) -> bool {
    matches!(node, Node::El(ext) if ext.attr("uri") == Some(URI))
}

/// `local` in the namespace of the part's root, by the prefix it has there.
fn named(root: &El, local: &str) -> String {
    root.name.rsplit_once(':').map_or_else(|| local.to_string(), |(prefix, _)| format!("{prefix}:{local}"))
}

/// The extension of `chart` in the part `root`; `None` when there is nothing to say.
fn element(root: &El, chart: &Chart) -> Option<El> {
    let mut attrs = Vec::new();
    let kind = chart.plot();
    if written_as(kind) != kind && type_of(root) != Some(kind) {
        attrs.push(("kind".to_string(), kind.word().to_string()));
    }
    if let Some(palette) = &chart.palette {
        attrs.push(("palette".to_string(), palette.clone()));
    }
    let totals: Vec<Node> = chart
        .series
        .iter()
        .enumerate()
        .filter(|(_, series)| !series.totals.is_empty())
        .map(|(at, series)| {
            let points: Vec<String> = series.totals.iter().map(usize::to_string).collect();
            let attrs = vec![("series".to_string(), at.to_string()), ("points".to_string(), points.join(" "))];
            Node::El(El { name: "k:totals".into(), attrs, children: vec![] })
        })
        .collect();
    if attrs.is_empty() && totals.is_empty() {
        return None;
    }
    attrs.insert(0, ("xmlns:k".to_string(), URI.to_string()));
    let own = El { name: "k:chart".into(), attrs, children: totals };
    Some(El { name: named(root, "ext"), attrs: vec![("uri".into(), URI.into())], children: vec![Node::El(own)] })
}

/// The part `xml` of `chart`, saying in the extension what its elements do not, and nothing it said
/// there that is so no more.
pub(crate) fn put(xml: Vec<u8>, chart: &Chart) -> Vec<u8> {
    let said = std::str::from_utf8(&xml).is_ok_and(|text| text.contains(URI));
    let kind = chart.plot();
    if !said && written_as(kind) == kind && chart.palette.is_none() && chart.series.iter().all(|series| series.totals.is_empty()) {
        return xml;
    }
    let Ok(doc) = crate::xml::parse(&xml) else { return xml };
    let mut root = doc.root;
    let own = element(&root, chart);
    if !said && own.is_none() {
        return xml;
    }
    // The list is the last of the part's elements.
    let list = root.children.iter().position(|node| matches!(node, Node::El(list) if list.is("extLst")));
    let mut list = match list.map(|at| root.children.remove(at)) {
        Some(Node::El(list)) => list,
        _ => El { name: named(&root, "extLst"), ..Default::default() },
    };
    let at = list.children.iter().position(is_own).unwrap_or(list.children.len());
    list.children.retain(|node| !is_own(node));
    if let Some(own) = own {
        list.children.insert(at, Node::El(own));
    }
    if list.elements().next().is_some() {
        root.children.push(Node::El(list));
    }
    let mut w = W::new();
    w.raw(&root.to_xml());
    w.finish()
}

/// Reads the extension of the part `root` into `chart`, which its elements were read into. A type is
/// taken while the elements are the ones it is written with: another program that made the chart one
/// of another type has the word.
pub(crate) fn read(root: &El, chart: &mut Chart) {
    let list = root.child("extLst");
    let own = list.and_then(|list| list.children_named("ext").find(|ext| ext.attr("uri") == Some(URI))).and_then(|ext| ext.child("chart"));
    let Some(own) = own else { return };
    let part = match chart.plot() {
        PlotKind::LineMarkers => PlotKind::Line,
        part => part,
    };
    if let Some(kind) = own.attr("kind").and_then(PlotKind::from_word).filter(|kind| *kind != part && written_as(*kind) == part) {
        chart.set_plot(kind);
    }
    let palette = own.attr("palette").filter(|name| name.len() <= 32 && name.chars().all(|c| c.is_ascii_alphanumeric()));
    chart.palette = palette.filter(|name| !name.is_empty()).map(String::from);
    for totals in own.children_named("totals") {
        let series = totals.u32("series").and_then(|at| chart.series.get_mut(usize::try_from(at).ok()?));
        if let (Some(series), Some(points)) = (series, totals.attr("points")) {
            series.totals = points.split_ascii_whitespace().filter_map(|at| at.parse().ok()).collect();
        }
    }
}
