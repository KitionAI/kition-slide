//! Charts: a slide's chart is the shared stored chart (`kition_office_core::stored::Chart`,
//! `KitDrawing` 10.9), and this module is what Slide does with it: the kind of plot it draws, the
//! defaults a member left out has, its axes, scales, statistics and number formats, and the chart
//! description (`KitDrawing` 1.1, `kition_office_core::chart`) read from it and written back.
//!
//! A chart is described from the stored chart and a change written back by position, so a series
//! keeps its formatting. The chart part read from the file (`Chart::kept`) is patched to the new
//! description with the shared codec, so what Slide does not model survives the edit; the PPTX
//! writer reuses the patched part only when it reads back as the chart, and writes the chart from
//! the stored chart otherwise.

use kition_office_core::chart::{self as dm_chart, AxisSpec, ChartSpec, LabelsSpec, PointSpec, SeriesSpec, codec};
use kition_office_core::model as dm;
use kition_office_core::ops::DrawingError;

pub use kition_office_core::chart::{ChartKind, Grouping, LegendPos};
pub use kition_office_core::stored::{
    Area, Axis, AxisKind, AxisPos, BarType, Chart, ChartKept, ChartText, CrossBetween, Crosses, DataLabels, DataPoint, DataTable, ElementFormat,
    ErrorBars, LabelFormat, LabelPos, ManualLayout, NumberData, PointLabels, Series, SeriesName, TickLabelPos, TickMark, Trendline, UpDownBars,
    View3d,
};

use crate::style::{Color, Effects, Fill, Glow, Line, Shadow};

/// A trendline's kinds, as the stored chart keeps them and commands take and read them, each
/// with its DrawingML code (`ST_TrendlineType`), which only the file codecs write: the shared
/// chart's table.
pub const TRENDLINE_KINDS: [(&str, &str); 6] = dm_chart::TRENDLINE_WORDS;

/// Error bars' kinds, as stored and as commands take and read them, each with its DrawingML code
/// (`ST_ErrValType`): the shared chart's table. `custom` (amounts per point) is read from files,
/// not given by a command.
pub const ERROR_BAR_KINDS: [(&str, &str); 5] = dm_chart::ERROR_BAR_WORDS;

/// The DrawingML code of trendline kind `word`; `None` for a word that is not one.
pub fn trendline_code(word: &str) -> Option<&'static str> {
    dm_chart::trendline_ooxml(word)
}

/// The trendline kind a DrawingML code names; `None` for another code.
pub fn trendline_word(code: &str) -> Option<&'static str> {
    dm_chart::trendline_from_ooxml(code)
}

/// The DrawingML code of error bar kind `word`; `None` for a word that is not one.
pub fn error_bars_code(word: &str) -> Option<&'static str> {
    dm_chart::error_bars_ooxml(word)
}

/// The error bar kind a DrawingML code names; `None` for another code.
pub fn error_bars_word(code: &str) -> Option<&'static str> {
    dm_chart::error_bars_from_ooxml(code)
}

/// The words of `table`, for a refusal that lists them.
pub fn kind_words(table: &[(&str, &str)]) -> String {
    table.iter().map(|(word, _)| *word).collect::<Vec<_>>().join(", ")
}

/// The plot Slide draws for a chart: its stored type (`kind`, `{"other": element}` for the types
/// the description does not edit), a radar chart's `radarStyle`, and its series' own types (a
/// combination). Not stored: [`ChartExt::plot`] derives it, [`ChartExt::set_plot`] writes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlotKind {
    #[default]
    Column,
    StackedColumn,
    PercentColumn,
    Bar,
    StackedBar,
    PercentBar,
    Line,
    LineMarkers,
    StackedLine,
    Area,
    StackedArea,
    Pie,
    Doughnut,
    Scatter,
    Bubble,
    Radar,
    FilledRadar,
    Stock,
    Surface,
    Histogram,
    Pareto,
    BoxWhisker,
    Waterfall,
    Funnel,
    Treemap,
    Sunburst,
    Combo,
}

impl PlotKind {
    pub const MAIN: [PlotKind; 12] = [
        PlotKind::Column,
        PlotKind::Bar,
        PlotKind::Line,
        PlotKind::Area,
        PlotKind::Pie,
        PlotKind::Doughnut,
        PlotKind::Scatter,
        PlotKind::Radar,
        PlotKind::Waterfall,
        PlotKind::Funnel,
        PlotKind::Histogram,
        PlotKind::Treemap,
    ];
    /// Every plot, in the order `chart.insert` lists them.
    pub const ALL: [PlotKind; 27] = [
        PlotKind::Column,
        PlotKind::StackedColumn,
        PlotKind::PercentColumn,
        PlotKind::Bar,
        PlotKind::StackedBar,
        PlotKind::PercentBar,
        PlotKind::Line,
        PlotKind::LineMarkers,
        PlotKind::StackedLine,
        PlotKind::Area,
        PlotKind::StackedArea,
        PlotKind::Pie,
        PlotKind::Doughnut,
        PlotKind::Scatter,
        PlotKind::Bubble,
        PlotKind::Radar,
        PlotKind::FilledRadar,
        PlotKind::Waterfall,
        PlotKind::Funnel,
        PlotKind::Histogram,
        PlotKind::Pareto,
        PlotKind::Treemap,
        PlotKind::Sunburst,
        PlotKind::BoxWhisker,
        PlotKind::Stock,
        PlotKind::Surface,
        PlotKind::Combo,
    ];
    /// The plot whose [`PlotKind::word`] is `word`.
    pub fn from_word(word: &str) -> Option<PlotKind> {
        PlotKind::ALL.into_iter().find(|k| k.word() == word)
    }
    /// The word `chart.insert`'s and `chart.type`'s `kind` takes and `slide.inspect` reads
    /// (`column`, `stackedColumn`, `boxWhisker`).
    pub fn word(self) -> &'static str {
        match self {
            PlotKind::Column => "column",
            PlotKind::StackedColumn => "stackedColumn",
            PlotKind::PercentColumn => "percentColumn",
            PlotKind::Bar => "bar",
            PlotKind::StackedBar => "stackedBar",
            PlotKind::PercentBar => "percentBar",
            PlotKind::Line => "line",
            PlotKind::LineMarkers => "lineMarkers",
            PlotKind::StackedLine => "stackedLine",
            PlotKind::Area => "area",
            PlotKind::StackedArea => "stackedArea",
            PlotKind::Pie => "pie",
            PlotKind::Doughnut => "doughnut",
            PlotKind::Scatter => "scatter",
            PlotKind::Bubble => "bubble",
            PlotKind::Radar => "radar",
            PlotKind::FilledRadar => "filledRadar",
            PlotKind::Stock => "stock",
            PlotKind::Surface => "surface",
            PlotKind::Histogram => "histogram",
            PlotKind::Pareto => "pareto",
            PlotKind::BoxWhisker => "boxWhisker",
            PlotKind::Waterfall => "waterfall",
            PlotKind::Funnel => "funnel",
            PlotKind::Treemap => "treemap",
            PlotKind::Sunburst => "sunburst",
            PlotKind::Combo => "combo",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            PlotKind::Column => "Clustered Column",
            PlotKind::StackedColumn => "Stacked Column",
            PlotKind::PercentColumn => "100% Stacked Column",
            PlotKind::Bar => "Clustered Bar",
            PlotKind::StackedBar => "Stacked Bar",
            PlotKind::PercentBar => "100% Stacked Bar",
            PlotKind::Line => "Line",
            PlotKind::LineMarkers => "Line with Markers",
            PlotKind::StackedLine => "Stacked Line",
            PlotKind::Area => "Area",
            PlotKind::StackedArea => "Stacked Area",
            PlotKind::Pie => "Pie",
            PlotKind::Doughnut => "Doughnut",
            PlotKind::Scatter => "Scatter",
            PlotKind::Bubble => "Bubble",
            PlotKind::Radar => "Radar",
            PlotKind::FilledRadar => "Filled Radar",
            PlotKind::Stock => "Stock",
            PlotKind::Surface => "Surface",
            PlotKind::Histogram => "Histogram",
            PlotKind::Pareto => "Pareto",
            PlotKind::BoxWhisker => "Box and Whisker",
            PlotKind::Waterfall => "Waterfall",
            PlotKind::Funnel => "Funnel",
            PlotKind::Treemap => "Treemap",
            PlotKind::Sunburst => "Sunburst",
            PlotKind::Combo => "Combo",
        }
    }
    pub fn is_bar_like(self) -> bool {
        matches!(
            self,
            PlotKind::Column
                | PlotKind::StackedColumn
                | PlotKind::PercentColumn
                | PlotKind::Bar
                | PlotKind::StackedBar
                | PlotKind::PercentBar
                | PlotKind::Histogram
                | PlotKind::Pareto
                | PlotKind::Waterfall
        )
    }
    pub fn horizontal(self) -> bool {
        matches!(self, PlotKind::Bar | PlotKind::StackedBar | PlotKind::PercentBar | PlotKind::Funnel)
    }
    pub fn stacked(self) -> bool {
        matches!(
            self,
            PlotKind::StackedColumn
                | PlotKind::StackedBar
                | PlotKind::StackedLine
                | PlotKind::StackedArea
                | PlotKind::PercentColumn
                | PlotKind::PercentBar
        )
    }
    pub fn percent(self) -> bool {
        matches!(self, PlotKind::PercentColumn | PlotKind::PercentBar)
    }
    /// Whether this plot's series are drawn as lines (a line, scatter, radar that is not filled,
    /// or stock series): their colour is their line's and their markers', not a shape fill.
    pub fn draws_line(self) -> bool {
        matches!(self, PlotKind::Line | PlotKind::LineMarkers | PlotKind::StackedLine | PlotKind::Scatter | PlotKind::Radar | PlotKind::Stock)
    }

    /// The stored type of this plot: `KitDrawing` DR15's word, or for the types the description
    /// does not edit their DrawingML element (`c:` for the classic ones, the `cx:` layout for the
    /// 2016 ones). A stacked plot is its basic type with a [`PlotKind::grouping`], a filled radar
    /// is a radar (its `radarStyle` is `filled`), and a combination is its first series' type.
    pub fn kind(self) -> ChartKind {
        match self {
            PlotKind::Column | PlotKind::StackedColumn | PlotKind::PercentColumn | PlotKind::Combo => ChartKind::Column,
            PlotKind::Bar | PlotKind::StackedBar | PlotKind::PercentBar => ChartKind::Bar,
            PlotKind::Line | PlotKind::StackedLine => ChartKind::Line,
            PlotKind::LineMarkers => ChartKind::LineMarkers,
            PlotKind::Area | PlotKind::StackedArea => ChartKind::Area,
            PlotKind::Pie => ChartKind::Pie,
            PlotKind::Doughnut => ChartKind::Doughnut,
            PlotKind::Scatter => ChartKind::Scatter,
            PlotKind::Radar | PlotKind::FilledRadar => ChartKind::Radar,
            PlotKind::Bubble => ChartKind::Other("bubbleChart".into()),
            PlotKind::Stock => ChartKind::Other("stockChart".into()),
            PlotKind::Surface => ChartKind::Other("surfaceChart".into()),
            PlotKind::Histogram => ChartKind::Other("clusteredColumn".into()),
            PlotKind::Pareto => ChartKind::Other("paretoLine".into()),
            PlotKind::BoxWhisker => ChartKind::Other("boxWhisker".into()),
            PlotKind::Waterfall => ChartKind::Other("waterfall".into()),
            PlotKind::Funnel => ChartKind::Other("funnel".into()),
            PlotKind::Treemap => ChartKind::Other("treemap".into()),
            PlotKind::Sunburst => ChartKind::Other("sunburst".into()),
        }
    }

    /// How this plot's series stand: stacked, stacked to 100%, or side by side.
    pub fn grouping(self) -> Grouping {
        match self {
            PlotKind::StackedColumn | PlotKind::StackedBar | PlotKind::StackedLine | PlotKind::StackedArea => Grouping::Stacked,
            PlotKind::PercentColumn | PlotKind::PercentBar => Grouping::PercentStacked,
            _ => Grouping::Clustered,
        }
    }

    /// The plot of stored type `k` with grouping `g` (a radar drawn as a radar with markers; a
    /// line or area stacked to 100% drawn stacked, with its values as shares); `None` for an
    /// element Slide does not draw.
    pub fn of_kind(k: &ChartKind, g: Grouping) -> Option<PlotKind> {
        let stacked = !g.is_clustered();
        let percent = g == Grouping::PercentStacked;
        Some(match k {
            ChartKind::Column if percent => PlotKind::PercentColumn,
            ChartKind::Column if stacked => PlotKind::StackedColumn,
            ChartKind::Column => PlotKind::Column,
            ChartKind::Bar if percent => PlotKind::PercentBar,
            ChartKind::Bar if stacked => PlotKind::StackedBar,
            ChartKind::Bar => PlotKind::Bar,
            ChartKind::Line | ChartKind::LineMarkers if stacked => PlotKind::StackedLine,
            ChartKind::Line => PlotKind::Line,
            ChartKind::LineMarkers => PlotKind::LineMarkers,
            ChartKind::Area if stacked => PlotKind::StackedArea,
            ChartKind::Area => PlotKind::Area,
            ChartKind::Pie => PlotKind::Pie,
            ChartKind::Doughnut => PlotKind::Doughnut,
            ChartKind::Scatter => PlotKind::Scatter,
            ChartKind::Radar => PlotKind::Radar,
            ChartKind::Other(element) => match element.as_str() {
                "bubbleChart" => PlotKind::Bubble,
                "stockChart" => PlotKind::Stock,
                "surfaceChart" => PlotKind::Surface,
                "clusteredColumn" => PlotKind::Histogram,
                "paretoLine" => PlotKind::Pareto,
                "boxWhisker" => PlotKind::BoxWhisker,
                "waterfall" => PlotKind::Waterfall,
                "funnel" => PlotKind::Funnel,
                "treemap" => PlotKind::Treemap,
                "sunburst" => PlotKind::Sunburst,
                _ => return None,
            },
        })
    }
}

/// A waterfall bar: where it starts and ends, and whether it rises, falls or is a total.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterfallStep {
    pub from: f64,
    pub to: f64,
    pub kind: WaterfallKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterfallKind {
    Increase,
    Decrease,
    Total,
}

impl WaterfallKind {
    pub const ALL: [WaterfallKind; 3] = [WaterfallKind::Increase, WaterfallKind::Decrease, WaterfallKind::Total];
    pub fn label(self) -> &'static str {
        match self {
            WaterfallKind::Increase => "Increase",
            WaterfallKind::Decrease => "Decrease",
            WaterfallKind::Total => "Total",
        }
    }
}

/// What Slide reads from a stored series.
pub trait SeriesExt {
    /// Its name's text (empty for a reference, which a slide's chart does not hold).
    fn title(&self) -> &str;
    /// Its inline values (empty for a reference).
    fn vals(&self) -> &[Option<f64>];
    /// Its inline values to change (a reference becomes an empty list).
    fn vals_mut(&mut self) -> &mut Vec<Option<f64>>;
    /// A scatter or bubble series' X values; empty when it has none.
    fn xs(&self) -> &[Option<f64>];
    /// A bubble series' sizes; empty when it has none.
    fn bubble_sizes(&self) -> &[Option<f64>];
    /// Point `i`'s own look, when it has one.
    fn point(&self, i: usize) -> Option<&DataPoint>;
    /// Point `i`'s own look, made when it has none.
    fn point_mut(&mut self, i: usize) -> &mut DataPoint;
    /// The bars of this series as a waterfall: each point floats from the running total to the
    /// running total plus its value; a total point stands from zero to its value, and the
    /// running total carries on from it. Blank points draw nothing.
    fn waterfall(&self) -> Vec<Option<WaterfallStep>>;
}

fn inline(d: &NumberData) -> &[Option<f64>] {
    d.values().unwrap_or(&[])
}

/// Inline numbers to change: a reference becomes an empty list.
pub fn inline_mut(d: &mut NumberData) -> &mut Vec<Option<f64>> {
    match d {
        NumberData::Values(v) => v,
        NumberData::Ref(_) => {
            *d = NumberData::Values(Vec::new());
            inline_mut(d)
        }
    }
}

/// Numbers as a stored list: `None` for none.
pub fn numbers(v: Vec<Option<f64>>) -> Option<NumberData> {
    (!v.is_empty()).then_some(NumberData::Values(v))
}

impl SeriesExt for Series {
    fn title(&self) -> &str {
        match &self.name {
            SeriesName::Text(t) => t,
            SeriesName::Ref(_) => "",
        }
    }
    fn vals(&self) -> &[Option<f64>] {
        inline(&self.values)
    }
    fn vals_mut(&mut self) -> &mut Vec<Option<f64>> {
        inline_mut(&mut self.values)
    }
    fn xs(&self) -> &[Option<f64>] {
        self.x_values.as_ref().map(inline).unwrap_or(&[])
    }
    fn bubble_sizes(&self) -> &[Option<f64>] {
        self.sizes.as_ref().map(inline).unwrap_or(&[])
    }
    fn point(&self, i: usize) -> Option<&DataPoint> {
        self.points.iter().find(|p| p.index == i)
    }
    fn point_mut(&mut self, i: usize) -> &mut DataPoint {
        let at = match self.points.iter().position(|p| p.index == i) {
            Some(at) => at,
            None => {
                let at = self.points.partition_point(|p| p.index < i);
                self.points.insert(at, DataPoint { index: i, ..Default::default() });
                at
            }
        };
        &mut self.points[at]
    }
    fn waterfall(&self) -> Vec<Option<WaterfallStep>> {
        let mut running = 0.0;
        self.vals()
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let v = (*v).filter(|v| v.is_finite())?;
                Some(if self.totals.contains(&i) {
                    running = v;
                    WaterfallStep { from: 0.0, to: v, kind: WaterfallKind::Total }
                } else {
                    let from = running;
                    running += v;
                    WaterfallStep { from, to: running, kind: if v < 0.0 { WaterfallKind::Decrease } else { WaterfallKind::Increase } }
                })
            })
            .collect()
    }
}

/// What Slide reads from the text of a chart element: its run properties are the shared ones, its
/// colour the run's one colour, its effects the run's outer shadow and glow.
pub trait ChartTextExt {
    fn color(&self) -> Option<&Color>;
    fn set_color(&mut self, color: Option<Color>);
    fn shadow(&self) -> Option<&Shadow>;
    fn glow(&self) -> Option<&Glow>;
    /// The text has an effect list of its own (an empty one clears inherited effects).
    fn effects_explicit(&self) -> bool;
    /// Takes `parent`'s effect list when it has none of its own.
    fn inherit_effects(&mut self, parent: &ChartText);
}

impl ChartTextExt for ChartText {
    fn color(&self) -> Option<&Color> {
        match &self.props.fill {
            Some(Fill::Solid(c)) => Some(c),
            _ => None,
        }
    }
    fn set_color(&mut self, color: Option<Color>) {
        self.props.fill = color.map(Fill::Solid);
    }
    fn shadow(&self) -> Option<&Shadow> {
        self.props.effects.as_ref().and_then(|e| e.shadow.as_ref())
    }
    fn glow(&self) -> Option<&Glow> {
        self.props.effects.as_ref().and_then(|e| e.glow.as_ref())
    }
    fn effects_explicit(&self) -> bool {
        self.props.effects.is_some()
    }
    fn inherit_effects(&mut self, parent: &ChartText) {
        if self.props.effects.is_none() {
            self.props.effects.clone_from(&parent.props.effects);
        }
    }
}

/// The effects of a chart element's text: its outer shadow and glow, `explicit` when the text has
/// a list of its own (an empty one clears inherited effects).
pub fn text_effects(shadow: Option<Shadow>, glow: Option<Glow>, explicit: bool) -> Option<Effects> {
    (explicit || shadow.is_some() || glow.is_some()).then(|| Effects { shadow, glow, ..Default::default() })
}

/// What Slide reads from data labels.
pub trait LabelsExt {
    /// Whether they show anything.
    fn any(&self) -> bool;
    /// The labels of point `i`: its own when the file gives them, `None` when deleted or empty.
    fn point(&self, i: usize) -> Option<&DataLabels>;
}

impl LabelsExt for DataLabels {
    fn any(&self) -> bool {
        let f = &self.format;
        self.value || f.category || f.series || f.percent || f.bubble_size || f.points.iter().any(|p| p.labels.any())
    }
    fn point(&self, i: usize) -> Option<&DataLabels> {
        let f = &self.format;
        if f.deleted.contains(&i) {
            return None;
        }
        match f.points.iter().find(|p| p.index == i) {
            Some(p) => p.labels.any().then_some(&p.labels),
            None => (self.value || f.category || f.series || f.percent || f.bubble_size).then_some(self),
        }
    }
}

/// A change to chart text from the text formatting commands: the fields given are set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartTextChange {
    pub font: Option<String>,
    pub size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub color: Option<Color>,
}

impl ChartTextChange {
    pub fn is_empty(&self) -> bool {
        *self == ChartTextChange::default()
    }
}

/// The gap between bar clusters a bar chart without its own is drawn with, a fraction of a bar.
pub const GAP_WIDTH: f64 = 2.19;
/// The text size (points) of a chart Slide makes, and of a chart whose `text.fontSize` is set to
/// null (the kit's own): the size a 540 pt high slide's text is read at; its tick labels, legend
/// and data labels take it, its title is drawn larger.
pub const CHART_TEXT_SIZE: f64 = 14.0;
/// The overlap of clustered bars without their own.
pub const OVERLAP: f64 = -0.27;
/// A doughnut's hole without its own, a fraction of its size.
pub const HOLE_SIZE: f64 = 0.5;
/// The chart style and colour palette of a chart without its own.
pub const STYLE: u32 = 2;
pub const PALETTE: &str = "colorful1";

/// What Slide reads from and does to a stored chart.
pub trait ChartExt {
    /// The plot drawn: the stored type, a filled radar, or a combination when a series has a type
    /// of its own other than the chart's.
    fn plot(&self) -> PlotKind;
    /// The chart's own type, a combination's being its first series' (the stored `kind`).
    fn main_plot(&self) -> PlotKind;
    /// Series `s`'s type: its own, else the chart's.
    fn series_plot(&self, s: &Series) -> PlotKind;
    /// Makes the chart draw `p`: its stored type and radar style, and its series' own types (none
    /// unless a combination, whose series take [`ChartExt::set_combo_defaults`]).
    fn set_plot(&mut self, p: PlotKind);
    /// A combination chart's series without a type of their own take the default
    /// combination, Clustered Column – Line: the last series is a line, the others columns.
    fn set_combo_defaults(&mut self);
    fn gap(&self) -> f64;
    fn overlap_or_default(&self) -> f64;
    fn hole(&self) -> f64;
    fn style_number(&self) -> u32;
    fn palette_name(&self) -> &str;
    fn axis(&self, id: u32) -> Option<&Axis>;
    fn axis_mut(&mut self, id: u32) -> Option<&mut Axis>;
    /// The axis a chart made without axes of its own is drawn with (new charts in the editor):
    /// a value axis on the side has no line and carries the gridlines; a category axis a light line.
    fn default_axis(&self, kind: AxisKind, pos: AxisPos, id: u32, cross: u32) -> Axis;
    /// The ids of the axes the first series is drawn on: (category or X, value), as the renderer
    /// finds them; `None` for a chart without axes of its own.
    fn drawn_axes(&self) -> Option<(u32, u32)>;
    /// The grouping series `s` is drawn with: its own with its own type, else the chart's.
    fn series_grouping(&self, s: &Series) -> Grouping;
    /// Whether plot `p` of the chart (its own, or a series') is stacked to 100%.
    fn percent(&self, p: PlotKind) -> bool;
    /// The chart's main axes, made from the defaults when it has none (so they can be formatted):
    /// (category or X, value) ids.
    fn ensure_axes(&mut self) -> (u32, u32);
    /// Whether the value axis has major gridlines (a chart without axes of its own: the type's
    /// automatic axes, which do).
    fn value_gridlines(&self) -> bool;
    /// Shows or hides the value axis's major gridlines, giving the chart its axes when it has none
    /// and the change is not what the automatic axes already draw.
    fn set_value_gridlines(&mut self, on: bool);
    /// Value range across series (stacked sums for stacked types).
    fn value_range(&self) -> (f64, f64);
    /// The chart group's data labels: whether they show the values, where, and the rest of their
    /// settings; `None` when it has none.
    fn group_labels(&self) -> Option<DataLabels>;
    fn set_group_labels(&mut self, labels: Option<DataLabels>);
    /// Format all the chart's text, as with the whole chart selected: the chart's
    /// default text takes the change, and so do the title, legend, axes and data labels that
    /// set their own. A size keeps their proportions to the default (the title stays larger).
    fn format_text(&mut self, change: &ChartTextChange);
}

fn is_xy(p: PlotKind) -> bool {
    matches!(p, PlotKind::Scatter | PlotKind::Bubble)
}

impl ChartExt for Chart {
    fn plot(&self) -> PlotKind {
        let own = |s: &Series| s.kind.as_ref().is_some_and(|k| *k != self.kind || s.grouping.unwrap_or_default() != self.grouping);
        if self.series.iter().any(own) { PlotKind::Combo } else { self.main_plot() }
    }
    fn main_plot(&self) -> PlotKind {
        match PlotKind::of_kind(&self.kind, self.grouping).unwrap_or(PlotKind::Column) {
            PlotKind::Radar if self.radar_style.as_deref() == Some("filled") => PlotKind::FilledRadar,
            p => p,
        }
    }
    fn series_plot(&self, s: &Series) -> PlotKind {
        match &s.kind {
            Some(k) if *k != self.kind || s.grouping.unwrap_or_default() != self.grouping => {
                PlotKind::of_kind(k, s.grouping.unwrap_or_default()).unwrap_or(PlotKind::Column)
            }
            _ => self.main_plot(),
        }
    }
    fn series_grouping(&self, s: &Series) -> Grouping {
        self.grouping_of(s)
    }
    fn percent(&self, p: PlotKind) -> bool {
        if p == self.main_plot() {
            return self.grouping == Grouping::PercentStacked;
        }
        self.series.iter().any(|s| self.series_plot(s) == p && self.grouping_of(s) == Grouping::PercentStacked)
    }
    fn set_plot(&mut self, p: PlotKind) {
        if p == PlotKind::Combo {
            if self.plot() != PlotKind::Combo {
                let main = self.main_plot();
                for s in &mut self.series {
                    s.kind = None;
                    s.grouping = None;
                }
                self.kind = if main == PlotKind::Combo { ChartKind::Column } else { main.kind() };
                self.grouping = if main == PlotKind::Combo { Grouping::Clustered } else { main.grouping() };
            }
            self.set_combo_defaults();
            return;
        }
        // The types Slide offers name no 100% line or area: a stacked line or area the chart
        // already draws stacked to 100% stays so, another type picked takes its own grouping.
        let keeps = matches!(p, PlotKind::StackedLine | PlotKind::StackedArea) && self.percent(p);
        self.kind = p.kind();
        self.grouping = if keeps { Grouping::PercentStacked } else { p.grouping() };
        if p == PlotKind::FilledRadar {
            self.radar_style = Some("filled".into());
        } else if self.radar_style.as_deref() == Some("filled") {
            self.radar_style = None;
        }
        for s in &mut self.series {
            s.kind = None;
            s.grouping = None;
        }
    }
    fn set_combo_defaults(&mut self) {
        let n = self.series.len();
        for (i, s) in self.series.iter_mut().enumerate() {
            if s.kind.is_none() {
                s.kind = Some(if n > 1 && i + 1 == n { ChartKind::Line } else { ChartKind::Column });
            }
        }
        if let Some(first) = self.series.first().filter(|s| s.kind.is_some()) {
            self.kind = first.kind.clone().unwrap_or_default();
            self.grouping = first.grouping.unwrap_or_default();
        }
    }
    fn gap(&self) -> f64 {
        self.gap_width.unwrap_or(GAP_WIDTH)
    }
    fn overlap_or_default(&self) -> f64 {
        self.overlap.unwrap_or(OVERLAP)
    }
    fn hole(&self) -> f64 {
        self.hole_size.unwrap_or(HOLE_SIZE)
    }
    fn style_number(&self) -> u32 {
        self.style.unwrap_or(STYLE)
    }
    fn palette_name(&self) -> &str {
        self.palette.as_deref().unwrap_or(PALETTE)
    }
    fn axis(&self, id: u32) -> Option<&Axis> {
        self.axes.iter().find(|a| a.id == id)
    }
    fn axis_mut(&mut self, id: u32) -> Option<&mut Axis> {
        self.axes.iter_mut().find(|a| a.id == id)
    }
    fn default_axis(&self, kind: AxisKind, pos: AxisPos, id: u32, cross: u32) -> Axis {
        let grid = Color::from(kition_slide_color::Rgba::rgb(0xD9, 0xD9, 0xD9));
        let is_val = kind == AxisKind::Value && (!matches!(pos, AxisPos::Bottom | AxisPos::Top) || self.plot().horizontal());
        let mut text = ChartText::default();
        // Tick labels are the chart's own text size when it has one (a chart drawing.insert makes
        // has one that reads at slide scale), else 9 pt against the readers' 10 pt chart text.
        text.props.font_size = Some(self.text.props.font_size.unwrap_or(9.0));
        Axis {
            id,
            kind,
            position: pos,
            major_tick: Some(TickMark::None),
            minor_tick: Some(TickMark::None),
            label_position: Some(TickLabelPos::NextTo),
            stroke: Some(if is_val { Line::none() } else { Line::solid(grid.clone(), 0.75) }),
            major_gridlines: is_val.then(|| Line::solid(grid, 0.75)),
            cross_axis: cross,
            text,
            ..Default::default()
        }
    }
    fn drawn_axes(&self) -> Option<(u32, u32)> {
        let plot = self.plot();
        let horiz = plot.horizontal();
        let ids = self.series.first().map(|s| s.axes.clone()).unwrap_or_default();
        let [a, b, ..] = ids.as_slice() else { return None };
        let (x, y) = (self.axis(*a)?, self.axis(*b)?);
        let a_is_x = if is_xy(plot) {
            matches!(x.position, AxisPos::Bottom | AxisPos::Top) != horiz
        } else {
            x.kind != AxisKind::Value || y.kind == AxisKind::Value
        };
        Some(if a_is_x { (*a, *b) } else { (*b, *a) })
    }
    fn ensure_axes(&mut self) -> (u32, u32) {
        if let Some(ids) = self.drawn_axes() {
            return ids;
        }
        let plot = self.plot();
        let (cp, vp) = if plot.horizontal() { (AxisPos::Left, AxisPos::Bottom) } else { (AxisPos::Bottom, AxisPos::Left) };
        let cat = self.default_axis(if is_xy(plot) { AxisKind::Value } else { AxisKind::Category }, cp, 1, 2);
        let val = self.default_axis(AxisKind::Value, vp, 2, 1);
        self.axes = vec![cat, val];
        for s in &mut self.series {
            s.axes = vec![1, 2];
        }
        (1, 2)
    }
    fn value_gridlines(&self) -> bool {
        match self.drawn_axes() {
            Some((_, y)) => self.axis(y).is_some_and(|a| a.major_gridlines.is_some()),
            None => dm_chart::has_axes(&self.kind),
        }
    }
    fn set_value_gridlines(&mut self, on: bool) {
        if on == self.value_gridlines() {
            return;
        }
        let (_, y) = self.ensure_axes();
        if let Some(a) = self.axis_mut(y) {
            a.major_gridlines = on.then(grid_line);
        }
    }
    fn value_range(&self) -> (f64, f64) {
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 0.0;
        let plot = self.plot();
        let n = self.categories.len().max(self.series.iter().map(|s| s.vals().len()).max().unwrap_or(0));
        if plot == PlotKind::Waterfall {
            for step in self.series.iter().flat_map(SeriesExt::waterfall).flatten() {
                hi = hi.max(step.from.max(step.to));
                lo = lo.min(step.from.min(step.to));
            }
        } else if plot.stacked() {
            for i in 0..n {
                let (mut p, mut m) = (0.0, 0.0);
                for s in &self.series {
                    let v = s.vals().get(i).copied().flatten().unwrap_or(0.0);
                    if v >= 0.0 { p += v } else { m += v }
                }
                hi = hi.max(p);
                lo = lo.min(m);
            }
        } else {
            for s in &self.series {
                for v in s.vals().iter().flatten() {
                    if v.is_finite() {
                        hi = hi.max(*v);
                        lo = lo.min(*v);
                    }
                }
            }
        }
        if self.percent(plot) {
            return (0.0, 1.0);
        }
        let value = self.drawn_axes().and_then(|(_, y)| self.axis(y));
        (value.and_then(|a| a.min).unwrap_or(lo), value.and_then(|a| a.max).unwrap_or(hi))
    }
    fn group_labels(&self) -> Option<DataLabels> {
        (self.labels != DataLabels::default()).then(|| self.labels.clone())
    }
    fn set_group_labels(&mut self, labels: Option<DataLabels>) {
        self.labels = labels.unwrap_or_default();
    }
    fn format_text(&mut self, change: &ChartTextChange) {
        let old_size = self.text.props.font_size.unwrap_or(10.0);
        let ratio = change.size.map(|z| z / old_size.max(0.1));
        let apply = |t: &mut ChartText, base: bool| {
            if let Some(f) = &change.font {
                t.props.font_family = Some(f.clone());
            }
            if let Some(b) = change.bold {
                t.props.bold = Some(b);
            }
            if let Some(i) = change.italic {
                t.props.italic = Some(i);
            }
            if let Some(c) = &change.color {
                t.set_color(Some(c.clone()));
            }
            match (base, change.size, ratio) {
                (true, Some(z), _) => t.props.font_size = Some(z),
                (false, _, Some(r)) => t.props.font_size = t.props.font_size.map(|z| (z * r).clamp(1.0, 400.0)),
                _ => {}
            }
        };
        apply(&mut self.text, true);
        apply(&mut self.title_format.text, false);
        apply(&mut self.legend_format.text, false);
        apply(&mut self.labels.format.text, false);
        for a in &mut self.axes {
            apply(&mut a.text, false);
            apply(&mut a.title_format.text, false);
        }
        for s in &mut self.series {
            if let Some(l) = s.labels.as_mut() {
                apply(&mut l.format.text, false);
                for p in &mut l.format.points {
                    apply(&mut p.labels.format.text, false);
                }
            }
        }
    }
}

/// A chart of type `kind` without data: titled, its legend at the bottom, drawn with the type's
/// automatic axes (the value axis with gridlines).
pub fn blank(kind: PlotKind) -> Chart {
    let mut c = Chart { title: Some("Chart Title".into()), legend: Some(LegendPos::Bottom), ..Default::default() };
    c.set_plot(kind);
    c
}

/// Whether a chart's area takes `fill`: a colour, a gradient, a pattern, a picture or none. It is no
/// part of a group's fill and does not show the slide's background.
pub fn area_takes(fill: &Fill) -> bool {
    !matches!(fill, Fill::Group | Fill::Background)
}

/// `line` as the border of a chart's area holds it: its colour, width, preset dash, cap and join.
pub(crate) fn area_line(line: Line) -> Line {
    let dash = line.dash.filter(|dash| matches!(dash, crate::style::Dash::Preset(_)));
    let fill = line.fill.filter(|fill| area_takes(fill) && !matches!(fill, Fill::Picture(_)));
    Line { fill, dash, pen_align: None, miter_limit: None, ..line }
}

/// `effects` as a chart's area holds them: its outer shadow.
pub(crate) fn area_effects(effects: Effects) -> Effects {
    let shadow = effects.shadow.filter(|s| s.sx.abs() > 1e-6 && s.sy.abs() > 1e-6);
    Effects { shadow, ..Default::default() }
}

/// The sample data a new chart starts with (our own numbers).
pub fn sample(kind: PlotKind) -> Chart {
    let cats = ["Q1", "Q2", "Q3", "Q4"];
    let data = [[4.2, 2.6, 2.1], [2.8, 4.1, 2.4], [3.6, 1.9, 3.3], [4.7, 3.0, 5.1]];
    let mut c = blank(if kind == PlotKind::Combo { PlotKind::Column } else { kind });
    c.categories = cats.iter().map(|s| s.to_string()).collect();
    let n_series =
        if matches!(kind, PlotKind::Pie | PlotKind::Doughnut | PlotKind::Funnel | PlotKind::Waterfall | PlotKind::Treemap) { 1 } else { 3 };
    for s in 0..n_series {
        c.series.push(Series {
            name: SeriesName::Text(format!("Series {}", s + 1)),
            values: NumberData::Values(data.iter().map(|row| row.get(s).copied()).collect()),
            x_values: if kind == PlotKind::Scatter { numbers((1..=4).map(|x| Some(x as f64)).collect()) } else { None },
            ..Default::default()
        });
    }
    c.vary_colors = n_series == 1 && kind != PlotKind::Funnel;
    if kind == PlotKind::Combo {
        c.set_plot(PlotKind::Combo);
    }
    c
}

// ---------------------------------------------------------------------------------------------
// The description (`KitDrawing` 1.1, `kition_office_core::chart`)

/// A described colour as a stored one (the shared conversion), refused as `invalid-params` when
/// it names something the stored form has no word for.
fn described_color(c: &dm::Color) -> Result<Color, DrawingError> {
    kition_office_core::stored::stored_colour(c).map_err(|e| DrawingError::invalid(e.to_string()))
}

fn number_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { v.to_string() }
}

/// Error bars the description has: on the values, both ways, not custom amounts.
fn value_bars(e: &ErrorBars) -> bool {
    e.bar_type == BarType::Both && e.kind != "custom"
}

/// The error amount a description gives, stored (`kind` the stored word): left out, the type's
/// default (a percentage is a ratio of each value, 0.05 for 5%).
fn error_value(kind: &str, value: Option<f64>) -> Option<f64> {
    if kind == "standardError" { None } else { Some(value.unwrap_or(if kind == "percentage" { 0.05 } else { 1.0 })) }
}

/// Axis `id`'s scale, format, title and gridlines, as described (an axis with the id a described
/// axis takes when it names none, 1 for the X axis and 2 for the value axis, is described with
/// id 0); a chart without axes of its own is described with the type's automatic ones, the value
/// axis with gridlines.
fn axis_spec(c: &Chart, id: Option<u32>, value: bool) -> AxisSpec {
    let default_id = if value { 2 } else { 1 };
    match id.and_then(|i| c.axis(i)) {
        Some(a) => AxisSpec {
            id: if a.id == default_id { 0 } else { a.id },
            min: a.min,
            max: a.max,
            major: a.major.filter(|_| a.kind == AxisKind::Value),
            number_format: a.number_format.clone().filter(|f| !f.is_empty() && f != "General"),
            hidden: a.hidden,
            title: a.title.clone(),
            gridlines: a.major_gridlines.is_some(),
            gridline_stroke: a.major_gridlines.clone().filter(|line| *line != grid_line()),
        },
        None => AxisSpec { gridlines: value && dm_chart::has_axes(&c.kind), ..Default::default() },
    }
}

/// The paint that is series `s`'s colour, drawn as plot `kind`: its fill (the stored series
/// colour), except that a series drawn as a line with a solid line colour of its own (one read
/// from a file that gives both) is drawn, and so described, in that line colour.
pub fn series_paint(s: &Series, kind: PlotKind) -> Option<&Fill> {
    match &s.stroke.fill {
        Some(f @ Fill::Solid(_)) if kind.draws_line() => Some(f),
        _ => s.fill.as_ref(),
    }
}

/// Gives series `s`, drawn as a line, colour `fill` as its fill (the stored series colour, which
/// the writer puts on its line and markers): a solid colour its line or markers had of their own
/// gives way to it, as a marker's other settings (size, width, effects, a picture) do not.
fn set_line_colour(s: &mut Series, fill: Option<Fill>) {
    s.fill = fill;
    if matches!(s.stroke.fill, Some(Fill::Solid(_))) {
        s.stroke.fill = None;
    }
    if matches!(s.marker_fill, Some(Fill::Solid(_))) {
        s.marker_fill = None;
    }
    if let Some(line) = &mut s.marker_stroke
        && matches!(line.fill, Some(Fill::Solid(_)))
    {
        line.fill = None;
        if line.is_empty() {
            s.marker_stroke = None;
        }
    }
}

/// The marker symbol a series of plot `kind` with marker `marker` is saved with: its own, none
/// (automatic, `None`) on a line chart with markers and a scatter chart, else `none`.
pub fn saved_marker(marker: Option<&str>, kind: PlotKind) -> Option<&str> {
    match (marker, kind) {
        (Some(m), _) if !m.is_empty() => Some(m),
        (_, PlotKind::LineMarkers | PlotKind::Scatter) => None,
        _ => Some("none"),
    }
}

/// A Slide chart, described: the shared conversion, with the type Slide draws (a filled radar
/// is described by its element, a combination by its first series' type and each series' own),
/// a scatter chart's X values as its categories, every series as long as the categories, and the
/// main axes, secondary series, markers, points, trendlines and error bars as Slide draws them.
pub fn spec_of(c: &Chart) -> ChartSpec {
    let mut spec = ChartSpec::try_from(c).unwrap_or_default();
    let plot = c.plot();
    let main = c.main_plot();
    spec.kind = if main == PlotKind::FilledRadar { ChartKind::Other("radarChart".into()) } else { main.kind() };
    spec.grouping = if spec.kind.stacks() { c.grouping } else { Grouping::Clustered };
    let mut categories = c.categories.clone();
    if main == PlotKind::Scatter
        && let Some(first) = c.series.first().filter(|s| !s.xs().is_empty())
    {
        categories = first.xs().iter().map(|v| v.map(number_text).unwrap_or_default()).collect();
    }
    let n = categories.len().max(c.series.iter().map(|s| s.vals().len()).max().unwrap_or(0));
    categories.extend((categories.len()..n).map(|i| (i + 1).to_string()));
    spec.categories = categories;
    spec.series = c
        .series
        .iter()
        .map(|s| {
            let mut values = s.vals().to_vec();
            values.resize(n, None);
            let own = plot == PlotKind::Combo && s.kind.is_some() && c.series_plot(s) != main;
            SeriesSpec {
                name: s.title().to_string(),
                values,
                color: match series_paint(s, c.series_plot(s)) {
                    Some(Fill::Solid(color)) => kition_office_core::stored::described_colour(color).ok(),
                    _ => None,
                },
                kind: s.kind.as_ref().filter(|_| own).cloned(),
                grouping: s.grouping.filter(|g| own && !g.is_clustered() && s.kind.as_ref().is_some_and(ChartKind::stacks)),
                line_width: s.stroke.width,
                // A line chart without markers is its type, not a series' choice.
                marker: s.marker.clone().filter(|m| !(m == "none" && matches!(main, PlotKind::Line | PlotKind::StackedLine))),
                smooth: s.smooth,
                trendline: s.trendline.as_ref().map(trendline_spec).filter(|t| t.check().is_ok()),
                // On other axes than the first series': the secondary ones.
                secondary: !s.axes.is_empty() && c.series.first().is_some_and(|f| f.axes != s.axes),
                error_bars: s.error_bars.as_ref().filter(|e| value_bars(e)).map(error_bars_spec).filter(|e| e.check().is_ok()),
                // The points with one colour of their own.
                points: s
                    .points
                    .iter()
                    .filter(|p| p.index < n)
                    .filter_map(|p| match &p.fill {
                        Some(Fill::Solid(color)) => {
                            kition_office_core::stored::described_colour(color).ok().map(|color| PointSpec::new(p.index, color))
                        }
                        _ => None,
                    })
                    .collect(),
            }
        })
        .collect();
    spec.labels = LabelsSpec {
        value: c.labels.value,
        position: c.labels.position.map(|p| p.name().to_string()),
        number_format: c.labels.format.number_format.clone(),
    };
    spec.x_axis = axis_spec(c, c.drawn_axes().map(|a| a.0), false);
    spec.y_axis = axis_spec(c, c.drawn_axes().map(|a| a.1), true);
    spec.secondary_axis = match secondary_value_axis(c) {
        Some(id) if spec.has_secondary() => {
            let mut axis = axis_spec(c, Some(id), true);
            // Its id as described: 4, the secondary value axis's id in a chart a command made, is 0.
            axis.id = if id == dm_chart::SECONDARY_AXIS_ID { 0 } else { id };
            axis
        }
        _ => AxisSpec::default(),
    };
    spec
}

/// The id of the value axis the secondary series of `c` are drawn against (those on other axes
/// than the first series'), if any.
fn secondary_value_axis(c: &Chart) -> Option<u32> {
    let first = c.series.first()?;
    c.series
        .iter()
        .find(|s| !s.axes.is_empty() && s.axes != first.axes)?
        .axes
        .iter()
        .copied()
        .find(|id| c.axis(*id).is_some_and(|a| a.kind == AxisKind::Value))
}

/// A series' trendline, described (KitDrawing 1.1 DR16b), in the stored words.
fn trendline_spec(t: &Trendline) -> dm_chart::Trendline {
    dm_chart::Trendline {
        kind: t.kind.clone(),
        order: t.order,
        period: t.period,
        forward: t.forward.filter(|v| *v > 0.0),
        backward: t.backward.filter(|v| *v > 0.0),
    }
}

fn error_bars_spec(e: &ErrorBars) -> dm_chart::ErrorBars {
    dm_chart::ErrorBars { kind: e.kind.clone(), value: if e.kind == "standardError" { None } else { Some(e.value.unwrap_or(0.0)) } }
}

/// The light grey gridlines are drawn in.
fn grid_line() -> Line {
    Line::solid(Color::from(kition_slide_color::Rgba::rgb(0xD9, 0xD9, 0xD9)), 0.75)
}

/// The Slide plot of a described type and grouping the description edits.
fn plot_of(k: &ChartKind, g: Grouping) -> Option<PlotKind> {
    match k {
        ChartKind::Other(_) => None,
        k => PlotKind::of_kind(k, g),
    }
}

/// Writes axis description `want` into stored axis `a`, the members that differ from `was`.
fn apply_axis(a: &mut Axis, was: &AxisSpec, want: &AxisSpec) {
    if (want.min, want.max, &want.number_format, want.hidden) != (was.min, was.max, &was.number_format, was.hidden) {
        (a.min, a.max, a.number_format, a.hidden) = (want.min, want.max, want.number_format.clone(), want.hidden);
    }
    if want.major != was.major && a.kind == AxisKind::Value {
        a.major = want.major;
    }
    if want.title != was.title {
        a.title.clone_from(&want.title);
    }
    if (want.gridlines, &want.gridline_stroke) != (was.gridlines, &was.gridline_stroke) {
        a.major_gridlines = want.gridlines.then(|| want.gridline_stroke.clone().unwrap_or_else(grid_line));
    }
}

/// Writes description `spec` into `c`, changing only what differs from `before` (its description
/// when the change began), and keeps its kept part in step.
pub fn apply_spec(c: &mut Chart, before: &ChartSpec, spec: &ChartSpec) -> Result<(), DrawingError> {
    if spec == before {
        return Ok(());
    }
    // The words are checked before anything changes: an unknown one is refused with the words
    // there are, not left out.
    let label_position = match spec.labels.position.as_deref() {
        None => None,
        Some(word) => Some(LabelPos::parse(word).ok_or_else(|| {
            let words: Vec<&str> = LabelPos::ALL.iter().map(|p| p.name()).collect();
            DrawingError::unsupported("labels.position", format!("label position `{word}`: one of {}", words.join(", ")))
        })?),
    };
    for s in &spec.series {
        if let Some(t) = s.trendline.as_ref() {
            t.check()?;
        }
        if let Some(e) = s.error_bars.as_ref() {
            e.check()?;
        }
    }
    if (&spec.kind, spec.grouping) != (&before.kind, before.grouping) && matches!(before.kind, ChartKind::Other(_)) {
        return Err(DrawingError::unsupported("chart.kind", "this chart keeps its type"));
    }
    let main = if (&spec.kind, spec.grouping) != (&before.kind, before.grouping) {
        plot_of(&spec.kind, spec.grouping).ok_or_else(|| DrawingError::unsupported("chart.kind", "this chart keeps its type"))?
    } else {
        c.main_plot()
    };
    if spec.kind.is_pie() && spec.series.len() > 1 {
        return Err(DrawingError::invalid("a pie or doughnut chart shows one series"));
    }
    let own = |s: &SeriesSpec| s.kind.as_ref().is_some_and(|k| *k != spec.kind || spec.grouping_of(s) != spec.grouping);
    let combo = spec.series.iter().any(own);
    let mut series_types = Vec::with_capacity(spec.series.len());
    for s in &spec.series {
        series_types.push(match &s.kind {
            Some(k) if combo => {
                Some(plot_of(k, spec.grouping_of(s)).ok_or_else(|| DrawingError::unsupported("chart.series.kind", "this series keeps its type"))?)
            }
            _ => None,
        });
    }
    let types = |x: &ChartSpec| x.series.iter().map(|s| (s.kind.clone(), s.grouping)).collect::<Vec<_>>();
    if (&spec.kind, spec.grouping) != (&before.kind, before.grouping) || combo != (c.plot() == PlotKind::Combo) || types(spec) != types(before) {
        c.set_plot(main);
        if spec.kind.is_pie() {
            c.vary_colors = true;
        } else if before.kind.is_pie() {
            c.vary_colors = false;
        }
    }
    // The chart's text (`text`, office.Chart.TextMarks; a member's null: the kit's own): its size
    // is its tick labels' too; its colour, font and weight are all of its text's, as formatting
    // the whole chart's text sets them (the title, legend, axes and labels that set their own).
    let (want, was) = (&spec.text, &before.text);
    if want.font_size != was.font_size {
        let size = want.font_size.unwrap_or(CHART_TEXT_SIZE);
        c.text.props.font_size = Some(size);
        for axis in &mut c.axes {
            axis.text.props.font_size = Some(size);
        }
    }
    if want.color != was.color {
        let color = match &want.color {
            Some(color) => described_color(color)?,
            None => Color::theme(kition_slide_color::SchemeSlot::Text1),
        };
        c.format_text(&ChartTextChange { color: Some(color), ..Default::default() });
    }
    if want.font_family != was.font_family {
        match &want.font_family {
            Some(family) => c.format_text(&ChartTextChange { font: Some(family.clone()), ..Default::default() }),
            None => c.text.props.font_family = None,
        }
    }
    if want.bold != was.bold {
        match want.bold {
            Some(bold) => c.format_text(&ChartTextChange { bold: Some(bold), ..Default::default() }),
            None => c.text.props.bold = None,
        }
    }
    if spec.title != before.title {
        c.title.clone_from(&spec.title);
    }
    if spec.legend != before.legend {
        c.legend = spec.legend;
    }
    if spec.labels.value != before.labels.value {
        c.labels.value = spec.labels.value;
    }
    if spec.labels.position != before.labels.position {
        c.labels.position = label_position;
    }
    if spec.labels.number_format != before.labels.number_format {
        c.labels.format.number_format.clone_from(&spec.labels.number_format);
    }
    // The axes the chart is drawn with take their scale, format, title and gridlines (a chart
    // without axes of its own gets them when its axes are changed).
    if (spec.x_axis != before.x_axis || spec.y_axis != before.y_axis) && dm_chart::has_axes(&spec.kind) {
        let (x, y) = c.ensure_axes();
        if let Some(a) = c.axis_mut(y) {
            apply_axis(a, &before.y_axis, &spec.y_axis);
        }
        if let Some(a) = c.axis_mut(x) {
            apply_axis(a, &before.x_axis, &spec.x_axis);
        }
    }
    for (i, (want, out)) in spec.series.iter().zip(c.series.iter_mut()).enumerate() {
        let was = before.series.get(i);
        if was.map(|b| b.line_width) != Some(want.line_width) {
            out.stroke.width = want.line_width;
        }
        if was.map(|b| &b.marker) != Some(&want.marker) {
            out.marker.clone_from(&want.marker);
        }
        if was.map(|b| b.smooth) != Some(want.smooth) {
            out.smooth = want.smooth;
        }
        // A trendline or error bars given anew replace the series' first trendline, or its
        // error bars on the values; others it has stay.
        if was.map(|b| &b.trendline) != Some(&want.trendline) {
            match &want.trendline {
                Some(t) => {
                    let kept = out.trendline.clone().unwrap_or_default();
                    out.trendline = Some(Trendline {
                        kind: t.kind.clone(),
                        order: t.order,
                        period: t.period,
                        forward: t.forward.filter(|v| *v > 0.0),
                        backward: t.backward.filter(|v| *v > 0.0),
                        ..kept
                    });
                }
                None => {
                    out.trendline = if out.more_trendlines.is_empty() { None } else { Some(out.more_trendlines.remove(0)) };
                }
            }
        }
        if was.map(|b| &b.error_bars) != Some(&want.error_bars) {
            match &want.error_bars {
                Some(e) => {
                    out.error_bars = Some(ErrorBars { kind: e.kind.clone(), value: error_value(&e.kind, e.value), ..Default::default() });
                }
                // Removed: the next set along the values, if any, becomes the first.
                None if out.error_bars.as_ref().is_some_and(value_bars) => {
                    out.error_bars = if out.more_error_bars.is_empty() { None } else { Some(out.more_error_bars.remove(0)) };
                }
                None => {}
            }
        }
    }
    let scatter = main == PlotKind::Scatter;
    // A series' own type and grouping: its own plot's in a combination, else none.
    let type_of = |t: Option<PlotKind>| -> (Option<ChartKind>, Option<Grouping>) {
        let grouped = |p: PlotKind| Some(p.grouping()).filter(|g| !g.is_clustered());
        match t {
            Some(t) => (Some(t.kind()), grouped(t)),
            None if combo => (Some(main.kind()), grouped(main)),
            None => (None, None),
        }
    };
    if spec.categories != before.categories || spec.series.iter().map(|s| (&s.name, &s.values)).ne(before.series.iter().map(|s| (&s.name, &s.values)))
    {
        let x_values: Vec<Option<f64>> = spec.categories.iter().map(|t| t.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect();
        if !scatter || spec.categories != before.categories {
            c.categories.clone_from(&spec.categories);
        }
        let old = std::mem::take(&mut c.series);
        c.series = spec
            .series
            .iter()
            .enumerate()
            .map(|(i, s)| {
                // A new series looks like the one before it, without its point overrides.
                let mut out = old.get(i).cloned().unwrap_or_else(|| Series { smooth: old.last().is_some_and(|l| l.smooth), ..Default::default() });
                out.name = SeriesName::Text(s.name.clone());
                out.values = NumberData::Values(s.values.clone());
                if scatter {
                    out.x_values = Some(NumberData::Values(x_values.clone()));
                }
                out
            })
            .collect();
    }
    // Series moved to or from the secondary axes: a hidden category axis and a value axis on the
    // right, made for the first and removed after the last.
    if spec.series.iter().map(|s| s.secondary).ne(before.series.iter().map(|s| s.secondary)) && !spec.kind.is_pie() {
        let (x, y) = c.ensure_axes();
        let primary = c.series.first().map(|f| f.axes.clone()).filter(|a| a.len() >= 2).unwrap_or_else(|| vec![x, y]);
        let existing = c.series.iter().map(|s| s.axes.clone()).find(|a| a.len() >= 2 && *a != primary);
        let wants = spec.series.iter().any(|s| s.secondary);
        let sec = match existing {
            Some(a) => a,
            None if wants => {
                // The secondary value axis is 4 (its hidden category axis 3), as the description
                // states, unless the chart has those ids already.
                let free = |id: u32| c.axis(id).is_none();
                let next = c.axes.iter().map(|a| a.id).max().unwrap_or(0) + 1;
                let (sc, sv) = if free(3) && free(dm_chart::SECONDARY_AXIS_ID) { (3, dm_chart::SECONDARY_AXIS_ID) } else { (next, next + 1) };
                let mut cat = c.default_axis(AxisKind::Category, AxisPos::Bottom, sc, sv);
                cat.hidden = true;
                let mut val = c.default_axis(AxisKind::Value, AxisPos::Right, sv, sc);
                val.crosses = Some(Crosses::Max);
                val.major_gridlines = None;
                c.axes.push(cat);
                c.axes.push(val);
                vec![sc, sv]
            }
            None => Vec::new(),
        };
        for (want, out) in spec.series.iter().zip(c.series.iter_mut()) {
            out.secondary = want.secondary;
            out.axes = if want.secondary { sec.clone() } else { primary.clone() };
        }
        if !wants {
            c.axes.retain(|a| !sec.contains(&a.id));
        }
    }
    // The secondary value axis takes its scale, format, title and gridlines, also in the change
    // that made it (the secondary series' axes are there by now).
    if spec.has_secondary()
        && spec.secondary_axis != before.secondary_axis
        && let Some(id) = secondary_value_axis(c)
        && let Some(a) = c.axis_mut(id)
    {
        apply_axis(a, &before.secondary_axis, &spec.secondary_axis);
    }
    for (i, (s, out)) in spec.series.iter().zip(c.series.iter_mut()).enumerate() {
        let was = before.series.get(i);
        if s.color.as_ref() != was.and_then(|b| b.color.as_ref()) {
            let fill = s.color.as_ref().map(described_color).transpose()?.map(Fill::solid);
            // A series drawn as a line (as it is drawn after this change) has its colour on its
            // line and markers: the colour replaces a solid line or marker colour of its own.
            if series_types.get(i).copied().flatten().unwrap_or(main).draws_line() {
                set_line_colour(out, fill);
            } else {
                out.fill = fill;
            }
        }
        if Some(&s.points) != was.map(|b| &b.points) {
            set_points(out, &s.points)?;
        }
        (out.kind, out.grouping) = type_of(series_types.get(i).copied().flatten());
    }
    if combo && let Some(first) = c.series.first().filter(|s| s.kind.is_some()) {
        c.kind = first.kind.clone().unwrap_or_default();
        c.grouping = first.grouping.unwrap_or_default();
    }
    Ok(())
}

/// Series `out`'s points with a colour of their own become `points`: each takes its colour, and a
/// point that had one and is not listed loses it (and is no longer stored when nothing else of it is).
fn set_points(out: &mut Series, points: &[PointSpec]) -> Result<(), DrawingError> {
    for p in &mut out.points {
        if !points.iter().any(|q| q.index == p.index) {
            p.fill = None;
        }
    }
    out.points.retain(|p| *p != DataPoint { index: p.index, ..Default::default() });
    for p in points {
        out.point_mut(p.index).fill = Some(Fill::solid(described_color(&p.fill.color)?));
    }
    Ok(())
}

/// Kept part `raw` patched from what it says (`was`, the chart as Slide reads the part) to chart
/// `now`; `None` when the codec cannot read or patch it, or `now`'s type is one the description
/// does not edit.
pub fn patched_part(raw: &str, was: &Chart, now: &Chart) -> Option<String> {
    let (before, after) = (spec_of(was), spec_of(now));
    if matches!(after.kind, ChartKind::Other(_)) {
        return None;
    }
    let read = codec::read(raw).ok()?;
    codec::patch(raw, &carried(&read, &before, &after)).ok()
}

/// Axis description `want` with the id of the axis the part has (`read`).
fn part_axis(read: &AxisSpec, want: &AxisSpec) -> AxisSpec {
    AxisSpec { id: read.id, ..want.clone() }
}

fn carried(read: &ChartSpec, before: &ChartSpec, spec: &ChartSpec) -> ChartSpec {
    let mut t = read.clone();
    if (&spec.kind, spec.grouping) != (&before.kind, before.grouping) {
        (t.kind, t.grouping) = (spec.kind.clone(), spec.grouping);
    }
    if spec.title != before.title {
        t.title.clone_from(&spec.title);
    }
    if spec.legend != before.legend {
        t.legend = spec.legend;
    }
    if spec.labels != before.labels {
        t.labels.clone_from(&spec.labels);
    }
    if spec.text != before.text {
        t.text.clone_from(&spec.text);
    }
    if spec.categories != before.categories {
        t.categories.clone_from(&spec.categories);
    }
    if spec.x_axis != before.x_axis {
        t.x_axis = part_axis(&read.x_axis, &spec.x_axis);
    }
    if spec.y_axis != before.y_axis {
        t.y_axis = part_axis(&read.y_axis, &spec.y_axis);
    }
    if spec.secondary_axis != before.secondary_axis {
        t.secondary_axis = part_axis(&read.secondary_axis, &spec.secondary_axis);
    }
    if spec.series != before.series {
        t.series = spec
            .series
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let (was, part) = (before.series.get(i), read.series.get(i));
                // A colour, type or points the change left alone stay as the part has them.
                let color = match (was, part) {
                    (Some(w), Some(p)) if w.color == s.color => p.color.clone(),
                    _ => s.color.clone(),
                };
                let (kind, grouping) = match (was, part) {
                    (Some(w), Some(p)) if (&w.kind, w.grouping) == (&s.kind, s.grouping) => (p.kind.clone(), p.grouping),
                    _ => (s.kind.clone(), s.grouping),
                };
                let points = match (was, part) {
                    (Some(w), Some(p)) if w.points == s.points => p.points.clone(),
                    _ => s.points.clone(),
                };
                // Likewise its line, marker and smoothing.
                let look = |x: &SeriesSpec| (x.secondary, x.line_width, x.marker.clone(), x.smooth, x.trendline.clone(), x.error_bars.clone());
                let same = matches!((was, part), (Some(w), Some(_)) if look(w) == look(s));
                let from = if same { part.unwrap_or(s) } else { s };
                SeriesSpec {
                    name: s.name.clone(),
                    values: s.values.clone(),
                    color,
                    kind,
                    grouping,
                    line_width: from.line_width,
                    marker: from.marker.clone(),
                    smooth: from.smooth,
                    trendline: from.trendline.clone(),
                    error_bars: from.error_bars.clone(),
                    secondary: from.secondary,
                    points,
                }
            })
            .collect();
    }
    let n = t.categories.len();
    for s in &mut t.series {
        s.values.resize(n, None);
        s.points.retain(|p| p.index < n);
    }
    t
}

/// Part `xml`, written from chart `c` (one without a kept part), with the formatting the writer
/// leaves out (axis scales and formats, label positions, series' lines and markers) patched in.
/// `None` when there is nothing to add or the codec cannot read it.
pub fn formatted_part(xml: &str, c: &Chart) -> Option<String> {
    let read = codec::read(xml).ok()?;
    let want = spec_of(c);
    if matches!(want.kind, ChartKind::Other(_)) || matches!(read.kind, ChartKind::Other(_)) {
        return None;
    }
    let mut t = read.clone();
    // The axes' scales and formats; their titles and gridlines the writer wrote with their look.
    let scale = |read: &AxisSpec, want: &AxisSpec| AxisSpec { id: read.id, title: read.title.clone(), gridlines: read.gridlines, ..want.clone() };
    t.x_axis = scale(&read.x_axis, &want.x_axis);
    t.y_axis = scale(&read.y_axis, &want.y_axis);
    // The secondary value axis: the writer writes none, so the patch makes it, in full.
    if want.has_secondary() {
        t.secondary_axis =
            if read.has_secondary() { scale(&read.secondary_axis, &want.secondary_axis) } else { AxisSpec { id: 0, ..want.secondary_axis.clone() } };
    }
    t.labels.position = want.labels.position;
    if t.series.len() == want.series.len() {
        for (a, b) in t.series.iter_mut().zip(&want.series) {
            a.line_width = b.line_width;
            a.marker.clone_from(&b.marker);
            a.smooth = b.smooth;
            a.trendline.clone_from(&b.trendline);
            a.error_bars.clone_from(&b.error_bars);
            a.secondary = b.secondary;
        }
    }
    if t == read {
        return None;
    }
    codec::patch(xml, &t).ok()
}

/// The chart a `drawing.insert` of kind `chart` makes from its description, its text `text_size`
/// points (the chart's own text, which its legend and data labels take and its title enlarges),
/// its axes' tick labels too, so a chart on a slide reads as the slide's other text does.
pub fn new_chart(spec: &ChartSpec, text_size: f64) -> Result<Chart, DrawingError> {
    let kind = plot_of(&spec.kind, spec.grouping).ok_or_else(|| DrawingError::unsupported("chart.kind", "insert a chart of a type Slide makes"))?;
    let mut c = sample(kind);
    let before = spec_of(&c);
    // Left out, the text is the size given for the slide.
    let mut spec = spec.clone();
    spec.text.font_size.get_or_insert(text_size);
    let spec = &spec;
    apply_spec(&mut c, &before, spec)?;
    // Its text, tick labels and title in the theme's dark text colour (not the readers' grey) and
    // its data labels bold, unless the description's `text` gives a colour or a weight; its bars
    // wide (gap 90% of a bar) and its lines 2.25 pt, unless the description gives a line's width.
    // Its series take the theme's accents in order (the palette), unless it gives their colours.
    if spec.text.color.is_none() {
        c.text.set_color(Some(Color::theme(kition_slide_color::SchemeSlot::Text1)));
    }
    if spec.text.bold.is_none() {
        c.labels.format.text.props.bold = Some(true);
    }
    c.gap_width = Some(NEW_GAP_WIDTH);
    let lines: Vec<bool> =
        c.series.iter().map(|s| matches!(c.series_plot(s), PlotKind::Line | PlotKind::LineMarkers | PlotKind::StackedLine)).collect();
    for ((series, line), given) in c.series.iter_mut().zip(lines).zip(spec.series.iter().map(|s| s.line_width).chain(std::iter::repeat(None))) {
        if line && given.is_none() {
            series.stroke.width = Some(NEW_LINE_WIDTH);
        }
    }
    Ok(c)
}

/// The gap between bar clusters of a chart drawing.insert makes, a fraction of a bar's width.
pub const NEW_GAP_WIDTH: f64 = 0.9;
/// The width (points) of a line series of a chart drawing.insert makes.
pub const NEW_LINE_WIDTH: f64 = 2.25;

/// "Nice" axis scale: (min, max, major step) covering [lo, hi].
pub fn nice_scale(lo: f64, hi: f64) -> (f64, f64, f64) {
    let (lo, hi) = if lo.is_finite() && hi.is_finite() { (lo.min(hi), lo.max(hi)) } else { (0.0, 1.0) };
    let span = if hi - lo < 1e-12 { hi.abs().max(1.0) } else { hi - lo };
    let raw = span / 5.0;
    let mag = 10f64.powf(raw.log10().floor());
    let norm = raw / mag;
    let step = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 2.5 {
        2.5
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    } * mag;
    let min = (lo / step).floor() * step;
    let max = (hi / step).ceil() * step;
    let max = if (max - min).abs() < 1e-12 { min + step } else { max };
    (min, max, step)
}

/// An automatic value axis scale: the minimum is
/// zero unless every value sits far from it, the maximum the largest value plus 5% of the span,
/// rounded up to a major unit of 1, 2 or 5 × 10ⁿ chosen so the axis has at most `max_steps`
/// intervals. Fixed ends (`min`/`max`) and unit (`unit`) are kept. Returns (min, max, major).
pub fn auto_scale(lo: f64, hi: f64, min: Option<f64>, max: Option<f64>, unit: Option<f64>, max_steps: f64) -> (f64, f64, f64) {
    auto_scale_with_headroom(lo, hi, min, max, unit, max_steps, 0.05)
}

/// The automatic axis calculation with configurable upper headroom before nice-unit rounding.
/// Authored bounds and units remain authoritative. Lower-bound handling is unchanged.
pub fn auto_scale_with_headroom(
    lo: f64,
    hi: f64,
    min: Option<f64>,
    max: Option<f64>,
    unit: Option<f64>,
    max_steps: f64,
    upper_headroom: f64,
) -> (f64, f64, f64) {
    let upper_headroom = if upper_headroom.is_finite() { upper_headroom.clamp(0.0, 1.0) } else { 0.05 };
    let (mut lo, mut hi) = if lo.is_finite() && hi.is_finite() { (lo.min(hi), lo.max(hi)) } else { (0.0, 1.0) };
    if let Some(m) = min {
        lo = lo.max(m);
        hi = hi.max(m);
    }
    if let Some(m) = max {
        hi = hi.min(m);
        lo = lo.min(m);
    }
    // Where the axis starts before rounding.
    let mut a = if let Some(m) = min {
        m
    } else if lo >= 0.0 {
        if hi > lo && hi > 0.0 && (hi - lo) / hi < 1.0 / 6.0 { lo - (hi - lo) / 2.0 } else { 0.0 }
    } else {
        lo
    };
    let mut b = if let Some(m) = max {
        m
    } else if hi > 0.0 || (lo >= 0.0 && hi == 0.0) {
        hi + (hi - a) * upper_headroom
    } else if hi < 0.0 && hi > -((lo - hi) / 6.0) {
        0.0
    } else {
        hi
    };
    if min.is_none() && a < 0.0 {
        // Negative values: extend by 5% of the span as well.
        a -= (b - a).abs() * 0.05;
    }
    if (b - a).abs() < 1e-12 {
        if b == 0.0 {
            b = 1.0;
        } else if b > 0.0 {
            a = a.min(0.0);
            b = if a == b { b * 2.0 } else { b };
        } else {
            b = 0.0;
        }
    }
    let span = (b - a).abs().max(1e-12);
    let steps = max_steps.clamp(1.0, 1000.0);
    let unit = unit.filter(|u| *u > 0.0 && span / *u <= 10_000.0).unwrap_or_else(|| {
        let mut u = 10f64.powf((span / steps).log10().floor());
        loop {
            let mut found = None;
            for f in [1.0, 2.0, 5.0] {
                let c = u * f;
                let n = (if max.is_some() { b } else { (b / c - 1e-9).ceil() * c } - if min.is_some() { a } else { (a / c + 1e-9).floor() * c }) / c;
                if n <= steps + 1e-9 {
                    found = Some(c);
                    break;
                }
            }
            if let Some(c) = found {
                break c;
            }
            u *= 10.0;
            if !u.is_finite() {
                break span;
            }
        }
    });
    let lo_out = if min.is_some() { a } else { (a / unit + 1e-9).floor() * unit };
    let hi_out = if max.is_some() { b } else { (b / unit - 1e-9).ceil() * unit };
    let hi_out = if hi_out <= lo_out { lo_out + unit } else { hi_out };
    (lo_out, hi_out, unit)
}

/// The amounts an error bar extends below and above a point with value `v`, given the values
/// the statistics run over (`values`: every value of the chart's series for standard deviation
/// bars, which sit on their mean; the bar's own series for standard error bars).
pub fn error_amounts(e: &ErrorBars, values: &[Option<f64>], i: usize, v: f64) -> (f64, f64, Option<f64>) {
    let vals: Vec<f64> = values.iter().flatten().copied().filter(|v| v.is_finite()).collect();
    let n = vals.len() as f64;
    let val = e.value.unwrap_or(0.0);
    let (minus, plus, centre) = match e.kind.as_str() {
        "percentage" => (v.abs() * val, v.abs() * val, None),
        "standardDeviation" => {
            let mean = vals.iter().sum::<f64>() / n.max(1.0);
            let sd = if n > 1.0 { (vals.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt() } else { 0.0 };
            (sd * val, sd * val, Some(mean))
        }
        // The standard error of the mean: the sample standard deviation over sqrt(n) (callers pass the series' own values).
        "standardError" => {
            let mean = vals.iter().sum::<f64>() / n.max(1.0);
            let se = if n > 1.0 { (vals.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n * (n - 1.0))).sqrt() } else { 0.0 };
            (se, se, None)
        }
        "custom" => {
            let at = |d: &Option<NumberData>| d.as_ref().map(inline).and_then(|v| v.get(i).copied().flatten()).unwrap_or(0.0).abs();
            (at(&e.minus), at(&e.plus), None)
        }
        _ => (val.abs(), val.abs(), None),
    };
    match e.bar_type {
        BarType::Plus => (0.0, plus, centre),
        BarType::Minus => (minus, 0.0, centre),
        BarType::Both => (minus, plus, centre),
    }
}

/// The trendline's value at `x`, fitted to the points `(x, y)`; `None` when it can't be fitted.
pub fn trend_fn(t: &Trendline, pts: &[(f64, f64)]) -> Option<Box<dyn Fn(f64) -> f64>> {
    let fit_linear = |pts: &[(f64, f64)], intercept: Option<f64>| -> Option<(f64, f64)> {
        let n = pts.len() as f64;
        if n < 2.0 {
            return None;
        }
        if let Some(b) = intercept {
            let sxx: f64 = pts.iter().map(|(x, _)| x * x).sum();
            let sxy: f64 = pts.iter().map(|(x, y)| x * (y - b)).sum();
            return (sxx.abs() > 1e-12).then_some((sxy / sxx, b));
        }
        let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
        let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
        let sxx: f64 = pts.iter().map(|(x, _)| (x - mx).powi(2)).sum();
        let sxy: f64 = pts.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
        (sxx.abs() > 1e-12).then_some((sxy / sxx, my - sxy / sxx * mx))
    };
    match t.kind.as_str() {
        "exponential" => {
            let lp: Vec<(f64, f64)> = pts.iter().filter(|p| p.1 > 0.0).map(|(x, y)| (*x, y.ln())).collect();
            let (a, b) = fit_linear(&lp, t.intercept.filter(|v| *v > 0.0).map(f64::ln))?;
            Some(Box::new(move |x| (b + a * x).exp()))
        }
        "logarithmic" => {
            let lp: Vec<(f64, f64)> = pts.iter().filter(|p| p.0 > 0.0).map(|(x, y)| (x.ln(), *y)).collect();
            let (a, b) = fit_linear(&lp, None)?;
            Some(Box::new(move |x| if x > 0.0 { b + a * x.ln() } else { f64::NAN }))
        }
        "power" => {
            let lp: Vec<(f64, f64)> = pts.iter().filter(|p| p.0 > 0.0 && p.1 > 0.0).map(|(x, y)| (x.ln(), y.ln())).collect();
            let (a, b) = fit_linear(&lp, None)?;
            Some(Box::new(move |x| if x > 0.0 { (b + a * x.ln()).exp() } else { f64::NAN }))
        }
        "polynomial" => {
            let k = t.order.unwrap_or(2).clamp(2, 6) as usize;
            if pts.len() <= k {
                return None;
            }
            // Normal equations, solved by Gaussian elimination.
            let mut m = vec![vec![0.0; k + 2]; k + 1];
            for (x, y) in pts {
                for (r, row) in m.iter_mut().enumerate() {
                    for (c, cell) in row.iter_mut().take(k + 1).enumerate() {
                        *cell += x.powi((r + c) as i32);
                    }
                    row[k + 1] += y * x.powi(r as i32);
                }
            }
            for col in 0..=k {
                let piv = (col..=k).max_by(|a, b| m[*a][col].abs().total_cmp(&m[*b][col].abs()))?;
                m.swap(col, piv);
                let d = m[col][col];
                if d.abs() < 1e-12 {
                    return None;
                }
                let pivot = m[col].clone();
                for (r, row) in m.iter_mut().enumerate() {
                    if r != col {
                        let f = row[col] / d;
                        for (cell, p) in row.iter_mut().zip(&pivot).skip(col) {
                            *cell -= f * p;
                        }
                    }
                }
            }
            let coef: Vec<f64> = (0..=k).map(|r| m[r][k + 1] / m[r][r]).collect();
            Some(Box::new(move |x| coef.iter().enumerate().map(|(p, c)| c * x.powi(p as i32)).sum()))
        }
        "movingAverage" => None,
        _ => {
            let (a, b) = fit_linear(pts, t.intercept)?;
            Some(Box::new(move |x| b + a * x))
        }
    }
}

/// Formats a number with a spreadsheet number format code (the subset charts use: `General`,
/// digits and grouping, percentages, literals, dates). `None` means `General`.
pub fn format_number(v: f64, code: Option<&str>) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let code = code.unwrap_or("General");
    let sections: Vec<&str> = split_sections(code);
    let (sec, v) = match sections.as_slice() {
        [_, neg, ..] if v < 0.0 => (*neg, -v),
        [_, _, zero, ..] if v == 0.0 => (*zero, v),
        [first, ..] => (*first, v),
        [] => ("General", v),
    };
    let sec = strip_brackets(sec);
    if sec.trim().is_empty() || sec.eq_ignore_ascii_case("general") {
        return general(v);
    }
    if sec == "@" {
        return general(v);
    }
    if is_date_code(&sec) {
        return format_date(v, &sec);
    }
    format_digits(v, &sec)
}

fn split_sections(code: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut quoted = false;
    for (i, ch) in code.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(&code[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&code[start..]);
    out
}

/// Drops `[$-804]`, `[Red]` and similar bracketed parts (a currency `[$¥-804]` keeps its symbol).
fn strip_brackets(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find(']') else {
            rest = "";
            break;
        };
        let inner = &rest[i + 1..i + j];
        if let Some(cur) = inner.strip_prefix('$') {
            out.push_str(cur.split('-').next().unwrap_or(""));
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

fn general(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-9..1e11).contains(&a) {
        let s = format!("{:.5E}", v);
        // 1.23450E7 → 1.2345E+07
        if let Some((m, e)) = s.split_once('E') {
            let m = m.trim_end_matches('0').trim_end_matches('.');
            let e: i32 = e.parse().unwrap_or(0);
            return format!("{m}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
        }
        return s;
    }
    // Ten significant digits at most.
    let digits = (10 - (a.log10().floor() as i32 + 1)).clamp(0, 10) as usize;
    let s = format!("{v:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

fn is_date_code(s: &str) -> bool {
    let mut quoted = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            'y' | 'Y' | 'd' | 'D' if !quoted => return true,
            'm' | 'M' if !quoted && !s.contains('0') && !s.contains('#') => return true,
            _ => {}
        }
    }
    false
}

/// Days since 1899-12-30 (the 1900 date system as spreadsheets count it) → (year, month, day).
pub fn serial_date(v: f64) -> (i64, u32, u32) {
    let days = v.floor() as i64 - 25569; // → days since 1970-01-01
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn format_date(v: f64, code: &str) -> String {
    let (y, mo, d) = serial_date(v);
    let mut out = String::new();
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let run = chars[i..].iter().take_while(|c| c.eq_ignore_ascii_case(&ch)).count();
        match ch.to_ascii_lowercase() {
            '"' => {
                let end = chars[i + 1..].iter().position(|c| *c == '"').map(|p| i + 1 + p).unwrap_or(chars.len());
                out.extend(&chars[i + 1..end]);
                i = end + 1;
                continue;
            }
            '\\' => {
                if let Some(c) = chars.get(i + 1) {
                    out.push(*c);
                }
                i += 2;
                continue;
            }
            'y' => out.push_str(&if run <= 2 { format!("{:02}", y.rem_euclid(100)) } else { format!("{y}") }),
            'm' => out.push_str(&match run {
                1 => format!("{mo}"),
                2 => format!("{mo:02}"),
                3 => MONTHS.get(mo as usize - 1).map(|m| m[..3].to_string()).unwrap_or_default(),
                _ => MONTHS.get(mo as usize - 1).map(|m| m.to_string()).unwrap_or_default(),
            }),
            'd' => out.push_str(&if run == 1 { format!("{d}") } else { format!("{d:02}") }),
            '_' | '*' => {
                i += 2;
                continue;
            }
            '@' | ';' => {}
            _ => {
                for _ in 0..run {
                    out.push(ch);
                }
            }
        }
        i += run;
    }
    out
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn format_digits(v: f64, code: &str) -> String {
    // Split the code into literal prefix, the numeric pattern and a literal suffix.
    let chars: Vec<char> = code.chars().collect();
    let mut prefix = String::new();
    let mut suffix = String::new();
    let mut pattern = String::new();
    let mut seen_digit = false;
    let mut percent = 0;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let lit: Option<String> = match ch {
            '"' => {
                let end = chars[i + 1..].iter().position(|c| *c == '"').map(|p| i + 1 + p).unwrap_or(chars.len());
                let s: String = chars[i + 1..end.min(chars.len())].iter().collect();
                i = end + 1;
                Some(s)
            }
            '\\' => {
                let s = chars.get(i + 1).map(|c| c.to_string()).unwrap_or_default();
                i += 2;
                Some(s)
            }
            '_' => {
                i += 2;
                Some(" ".into())
            }
            '*' => {
                i += 2;
                Some(String::new())
            }
            '0' | '#' | '?' | '.' | ',' if ch != ',' || seen_digit => {
                seen_digit = true;
                pattern.push(ch);
                i += 1;
                None
            }
            '%' => {
                percent += 1;
                i += 1;
                Some("%".into())
            }
            'E' | 'e' if seen_digit => {
                pattern.push('E');
                i += 1;
                None
            }
            _ => {
                i += 1;
                Some(ch.to_string())
            }
        };
        if let Some(l) = lit {
            if seen_digit { suffix.push_str(&l) } else { prefix.push_str(&l) }
        }
    }
    if !seen_digit {
        return format!("{prefix}{suffix}");
    }
    let mut x = v * 100f64.powi(percent);
    let neg = x < 0.0;
    x = x.abs();
    let int_pat: &str = pattern.split('.').next().unwrap_or("");
    let frac_pat: &str = pattern.split_once('.').map(|(_, f)| f).unwrap_or("");
    // Trailing commas scale by 1000.
    let trailing = int_pat.len() - int_pat.trim_end_matches(',').len();
    x /= 1000f64.powi(trailing as i32);
    let group = int_pat.trim_end_matches(',').contains(',');
    let decimals = frac_pat.chars().filter(|c| matches!(c, '0' | '#' | '?')).count();
    let min_dec = frac_pat.chars().filter(|c| *c == '0').count();
    let min_int = int_pat.chars().filter(|c| *c == '0').count();
    let s = format!("{x:.decimals$}");
    let (ip, fp) = s.split_once('.').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((s.clone(), String::new()));
    let mut fp = fp;
    while fp.len() > min_dec && fp.ends_with('0') {
        fp.pop();
    }
    let mut ip = if ip == "0" && min_int == 0 { String::new() } else { ip };
    while ip.len() < min_int {
        ip.insert(0, '0');
    }
    if group && ip.len() > 3 {
        let mut g = String::new();
        for (k, ch) in ip.chars().enumerate() {
            if k > 0 && (ip.len() - k) % 3 == 0 {
                g.push(',');
            }
            g.push(ch);
        }
        ip = g;
    }
    let num = if fp.is_empty() { ip } else { format!("{ip}.{fp}") };
    let sign = if neg && x * 10f64.powi(decimals as i32) >= 0.5 { "-" } else { "" };
    format!("{sign}{prefix}{num}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_office_core::model::Color;
    use kition_slide_color::Rgb;

    #[test]
    fn nice_scale_covers() {
        let (a, b, s) = nice_scale(0.0, 5.1);
        assert!(a <= 0.0 && b >= 5.1 && s > 0.0);
        let (a, b, _) = nice_scale(f64::NAN, 3.0);
        assert!(a.is_finite() && b.is_finite());
        let (a, b, _) = nice_scale(7.0, 7.0);
        assert!(b > a);
    }

    #[test]
    fn automatic_upper_headroom_can_be_disabled_without_changing_cartesian_scales() {
        assert_eq!(auto_scale(1.8, 5.0, None, None, None, 10.0), (0.0, 6.0, 1.0));
        for (maximum, axis_maximum, unit) in [(5.0, 5.0, 0.5), (32.0, 35.0, 5.0), (34.0, 35.0, 5.0)] {
            assert_eq!(auto_scale_with_headroom(1.0, maximum, None, None, None, 10.0, 0.0), (0.0, axis_maximum, unit));
        }
        assert_eq!(auto_scale_with_headroom(1.0, 5.0, Some(2.0), Some(9.0), Some(2.0), 10.0, 0.0), (2.0, 9.0, 2.0));
        let (_, max, unit) = auto_scale_with_headroom(0.0, 5.0, None, None, Some(0.7), 10.0, 0.0);
        assert!((max - 5.6).abs() < 1e-12);
        assert_eq!(unit, 0.7);
        let (min, max, unit) = auto_scale_with_headroom(0.0, 0.0, None, None, None, 10.0, 0.0);
        assert!(min.is_finite() && max > min && unit > 0.0);
    }

    #[test]
    fn auto_scale_like_reference() {
        // Largest value 5 → 0..6 by 1; 4.5 with room for ten steps → 0..5 by 0.5.
        assert_eq!(auto_scale(0.0, 5.0, None, None, None, 10.0), (0.0, 6.0, 1.0));
        assert_eq!(auto_scale(2.5, 4.5, None, None, None, 10.0), (0.0, 5.0, 0.5));
        // 13 → 0..14 by 2, not 0..12.5 by 2.5.
        assert_eq!(auto_scale(0.0, 13.0, None, None, None, 10.0), (0.0, 14.0, 2.0));
        // Values far from zero keep a non-zero minimum.
        let (a, b, u) = auto_scale(100.0, 110.0, None, None, None, 10.0);
        assert!(a > 0.0 && a <= 100.0 && b >= 110.0 && u > 0.0, "{a} {b} {u}");
        // Fixed ends are kept.
        assert_eq!(auto_scale(0.0, 5.0, Some(1.0), Some(9.0), Some(2.0), 10.0), (1.0, 9.0, 2.0));
        // Negative values.
        let (a, b, _) = auto_scale(-3.0, 4.0, None, None, None, 10.0);
        assert!(a <= -3.0 && b >= 4.0);
        // Degenerate input never loops or panics.
        let (a, b, u) = auto_scale(f64::NAN, f64::INFINITY, None, None, None, 0.0);
        assert!(a.is_finite() && b > a && u > 0.0);
        // Equal values start at zero.
        assert_eq!(auto_scale(1.0, 1.0, None, Some(4.0), Some(1.0), 10.0), (0.0, 4.0, 1.0));
        let (a, b, _) = auto_scale(0.0, 0.0, None, None, None, 10.0);
        assert!(b > a);
    }

    #[test]
    fn error_bars_and_trendlines() {
        let vals = [Some(2.0), Some(4.0), Some(6.0)];
        let pct = ErrorBars { kind: "percentage".into(), bar_type: BarType::Minus, value: Some(1.0), ..Default::default() };
        assert_eq!(error_amounts(&pct, &vals, 1, 4.0), (4.0, 0.0, None));
        let se = ErrorBars { kind: "standardError".into(), ..Default::default() };
        let (m, p, _) = error_amounts(&se, &vals, 0, 2.0);
        // Sample standard deviation 2 over sqrt(3).
        assert!((m - 2.0 / 3.0f64.sqrt()).abs() < 1e-9 && m == p);
        let sd = ErrorBars { kind: "standardDeviation".into(), value: Some(1.0), ..Default::default() };
        let (m, _, c) = error_amounts(&sd, &vals, 0, 2.0);
        assert_eq!(c, Some(4.0));
        assert!((m - 2.0).abs() < 1e-9);
        let lin = Trendline { kind: "linear".into(), ..Default::default() };
        let f = trend_fn(&lin, &[(1.0, 3.0), (2.0, 5.0), (3.0, 7.0)]).unwrap();
        assert!((f(4.0) - 9.0).abs() < 1e-9);
        let poly = Trendline { kind: "polynomial".into(), order: Some(2), ..Default::default() };
        let f = trend_fn(&poly, &[(0.0, 1.0), (1.0, 2.0), (2.0, 5.0), (3.0, 10.0)]).unwrap();
        assert!((f(4.0) - 17.0).abs() < 1e-6);
        let exp = Trendline { kind: "exponential".into(), ..Default::default() };
        let f = trend_fn(&exp, &[(0.0, 1.0), (1.0, std::f64::consts::E)]).unwrap();
        assert!((f(2.0) - std::f64::consts::E.powi(2)).abs() < 1e-6);
        assert!(trend_fn(&lin, &[(1.0, 1.0)]).is_none());
    }

    #[test]
    fn number_formats() {
        assert_eq!(format_number(4.3, None), "4.3");
        assert_eq!(format_number(2.0, Some("General")), "2");
        assert_eq!(format_number(0.1 + 0.2, None), "0.3");
        assert_eq!(format_number(0.25, Some("0%")), "25%");
        assert_eq!(format_number(0.256, Some("0.0%")), "25.6%");
        assert_eq!(format_number(1234.5, Some("#,##0.00")), "1,234.50");
        assert_eq!(format_number(-3.0, Some("0.0")), "-3.0");
        assert_eq!(format_number(12.0, Some("0\"元\"")), "12元");
        assert_eq!(format_number(45000.0, Some("yyyy/m/d")), "2023/3/15");
        assert_eq!(format_number(45000.0, Some("m\"月\"d\"日\"")), "3月15日");
        assert_eq!(format_number(45000.0, Some("[$-804]mm/dd;@")), "03/15");
        assert_eq!(format_number(5.0, Some("0.0;(0.0)")), "5.0");
        assert_eq!(format_number(-5.0, Some("0.0;(0.0)")), "(5.0)");
    }

    #[test]
    fn sample_ranges() {
        let c = sample(PlotKind::StackedColumn);
        let (_, hi) = c.value_range();
        assert!(hi > 10.0);
        assert_eq!(sample(PlotKind::Pie).series.len(), 1);
    }

    #[test]
    fn a_chart_reads_and_writes_back_through_the_description() {
        let mut c = sample(PlotKind::Column);
        let before = spec_of(&c);
        assert_eq!((before.kind.clone(), before.series.len(), before.categories.len()), (ChartKind::Column, 3, 4));
        let mut spec = before.clone();
        spec.kind = ChartKind::Bar;
        spec.grouping = Grouping::Stacked;
        spec.series.truncate(2);
        spec.series[1].color = Some(Color::rgb(Rgb(1, 2, 3)));
        spec.categories.push("Q5".into());
        for s in &mut spec.series {
            s.values.push(Some(9.0));
        }
        spec.legend = Some(LegendPos::Top);
        apply_spec(&mut c, &before, &spec).unwrap();
        assert_eq!(spec_of(&c), spec);
        assert_eq!(c.plot(), PlotKind::StackedBar);
    }

    /// A line series' colour is stored as its fill and read back from it; a line colour of its own
    /// (from a file that gives one besides a shape fill) is what is drawn and described, and a new
    /// colour replaces it, with its markers' solid colours. A column series keeps its outline.
    #[test]
    fn a_line_series_colour_is_its_fill_and_replaces_a_line_colour_of_its_own() {
        let teal = Color::rgb(Rgb(0x00, 0x7B, 0x72));
        let mut c = sample(PlotKind::Line);
        let before = spec_of(&c);
        let mut spec = before.clone();
        spec.series[0].color = Some(teal.clone());
        apply_spec(&mut c, &before, &spec).unwrap();
        assert!(matches!(c.series[0].fill, Some(Fill::Solid(_))) && c.series[0].stroke.fill.is_none(), "{:?}", c.series[0]);
        assert_eq!(spec_of(&c), spec);
        // A line and markers coloured in a file: the line's colour is the series' colour, and a new
        // colour replaces the line's and the markers' solid ones (a marker's size stays).
        let green = Fill::solid(described_color(&Color::rgb(Rgb(0x00, 0xB0, 0x50))).unwrap());
        c.series[1].fill = Some(Fill::solid(described_color(&Color::rgb(Rgb(0xFF, 0, 0))).unwrap()));
        c.series[1].stroke.fill = Some(green.clone());
        c.series[1].marker_fill = Some(green.clone());
        c.series[1].marker_stroke = Some(Line { fill: Some(green.clone()), width: Some(1.0), ..Default::default() });
        let now = spec_of(&c);
        assert_eq!(now.series[1].color, Some(Color::rgb(Rgb(0x00, 0xB0, 0x50))));
        let mut next = now.clone();
        next.series[1].color = Some(teal.clone());
        apply_spec(&mut c, &now, &next).unwrap();
        let s = &c.series[1];
        assert!(s.stroke.fill.is_none() && s.marker_fill.is_none(), "{s:?}");
        assert_eq!(s.marker_stroke.as_ref().map(|l| (l.fill.clone(), l.width)), Some((None, Some(1.0))));
        assert_eq!(spec_of(&c), next);
        // A column series' outline is its own: a colour is its fill.
        let mut bars = sample(PlotKind::Column);
        bars.series[0].stroke.fill = Some(green.clone());
        let was = spec_of(&bars);
        let mut want = was.clone();
        want.series[0].color = Some(teal);
        apply_spec(&mut bars, &was, &want).unwrap();
        assert_eq!(bars.series[0].stroke.fill, Some(green));
        assert_eq!(spec_of(&bars), want);
    }

    #[test]
    fn a_combination_chart_keeps_its_series_types_and_other_types_keep_theirs() {
        let mut c = sample(PlotKind::Column);
        let before = spec_of(&c);
        let mut spec = before.clone();
        spec.series[2].kind = Some(ChartKind::Line);
        apply_spec(&mut c, &before, &spec).unwrap();
        assert_eq!(c.plot(), PlotKind::Combo);
        assert_eq!(c.series[2].kind, Some(ChartKind::Line));
        assert_eq!(spec_of(&c), spec);
        let mut w = sample(PlotKind::Waterfall);
        let b = spec_of(&w);
        let mut s = b.clone();
        s.kind = ChartKind::Pie;
        assert_eq!(apply_spec(&mut w, &b, &s).unwrap_err().code, "unsupported");
    }

    #[test]
    fn a_series_moves_to_the_secondary_axis_and_back() {
        let mut c = sample(PlotKind::Column);
        let spec = spec_of(&c);
        let raw = codec::write(&spec);
        c.kept.xml = Some(raw.clone());
        let was = c.clone();
        let axes = c.axes.len();
        let mut next = spec.clone();
        next.series[1].kind = Some(ChartKind::Line);
        next.series[1].secondary = true;
        apply_spec(&mut c, &spec, &next).unwrap();
        assert_eq!(c.plot(), PlotKind::Combo);
        assert_ne!(c.series[1].axes, c.series[0].axes);
        assert_eq!(c.axes.len(), axes.max(2) + 2);
        assert!(c.axes.iter().any(|a| a.position == AxisPos::Right && a.crosses == Some(Crosses::Max)));
        let now = spec_of(&c);
        assert_eq!((now.series[1].secondary, now.series[1].kind.clone(), now.series[0].secondary), (true, Some(ChartKind::Line), false));
        let back = codec::read(&patched_part(&raw, &was, &c).unwrap()).unwrap();
        // In their order: the line series keeps its place between the columns.
        assert_eq!(back.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Series 1", "Series 2", "Series 3"]);
        assert!(back.series[1].secondary);
        let mut flat = now.clone();
        flat.series[1].secondary = false;
        apply_spec(&mut c, &now, &flat).unwrap();
        assert_eq!(c.series[1].axes, c.series[0].axes);
        assert_eq!(c.axes.len(), axes.max(2));
    }

    #[test]
    fn trendlines_and_error_bars_map_both_ways_and_patch_the_part() {
        let mut c = sample(PlotKind::Line);
        c.series.truncate(1);
        let spec = spec_of(&c);
        let raw = codec::write(&spec);
        c.kept.xml = Some(raw.clone());
        let was = c.clone();
        let mut next = spec.clone();
        next.series[0].trendline = Some(dm_chart::Trendline { kind: "exponential".into(), forward: Some(2.0), ..Default::default() });
        next.series[0].error_bars = Some(dm_chart::ErrorBars { kind: "fixedValue".into(), value: Some(0.25) });
        apply_spec(&mut c, &spec, &next).unwrap();
        let (trend, bars) = (c.series[0].trendline.clone().unwrap_or_default(), c.series[0].error_bars.clone().unwrap_or_default());
        assert_eq!((trend.kind.as_str(), trend.forward), ("exponential", Some(2.0)));
        assert_eq!((bars.kind.as_str(), bars.value), ("fixedValue", Some(0.25)));
        assert_eq!(spec_of(&c), next);
        // Saving patches them into the kept part.
        let patched = patched_part(&raw, &was, &c).expect("the part patches");
        let back = codec::read(&patched).unwrap();
        assert_eq!(
            (back.series[0].trendline.clone(), back.series[0].error_bars.clone()),
            (next.series[0].trendline.clone(), next.series[0].error_bars.clone())
        );
        // Removed again.
        let mut none = next.clone();
        none.series[0].trendline = None;
        none.series[0].error_bars = None;
        apply_spec(&mut c, &next, &none).unwrap();
        assert!(c.series[0].trendline.is_none() && c.series[0].error_bars.is_none());
    }

    #[test]
    fn an_edit_leaves_the_kept_part_and_saving_patches_it() {
        let mut c = sample(PlotKind::Line);
        c.series.truncate(1);
        let spec = spec_of(&c);
        let raw = codec::write(&spec).replace("</c:chartSpace>", "<c:extLst><c:ext uri=\"{K}\"><kept/></c:ext></c:extLst></c:chartSpace>");
        c.kept.xml = Some(raw.clone());
        let was = c.clone();
        let mut next = spec.clone();
        next.title = Some("Trend".into());
        apply_spec(&mut c, &spec, &next).unwrap();
        assert_eq!(c.kept.xml.as_deref(), Some(raw.as_str()), "an edit does not touch the kept part");
        let patched = patched_part(&raw, &was, &c).expect("the part patches");
        assert!(patched.contains("<kept/>") && patched.contains("Trend"));
        assert!(patched_part("<c:chartSpace/>", &was, &c).is_none());
    }

    #[test]
    fn percent_stacked_is_kept_only_while_the_chart_has_a_stacked_line_or_area() {
        let percent = || {
            let mut c = sample(PlotKind::StackedArea);
            c.grouping = Grouping::PercentStacked;
            c
        };
        assert_eq!(percent().value_range(), (0.0, 1.0));
        // The type it already draws: still 100%.
        let mut c = percent();
        c.set_plot(PlotKind::StackedArea);
        assert_eq!(c.grouping, Grouping::PercentStacked);
        // A combination keeping an area plot: still 100%; the default combination has none.
        c.series[0].kind = Some(ChartKind::Area);
        c.series[0].grouping = Some(Grouping::PercentStacked);
        c.series[1].kind = Some(ChartKind::Line);
        c.set_plot(PlotKind::Combo);
        assert!(c.percent(PlotKind::StackedArea));
        let mut c = percent();
        c.set_plot(PlotKind::Combo);
        assert!(!c.percent(PlotKind::StackedArea) && c.grouping == Grouping::Clustered);
        assert!(c.series.iter().all(|s| s.grouping.is_none()));
        // Another type picked: its own grouping, never 100% for a line or area.
        for p in [PlotKind::Column, PlotKind::StackedLine, PlotKind::Area, PlotKind::PercentColumn] {
            let mut c = percent();
            c.set_plot(p);
            assert_eq!(c.grouping, p.grouping(), "{p:?}");
        }
        // Through the description: another kind clears it, another edit leaves it.
        let mut c = percent();
        let before = spec_of(&c);
        assert_eq!((before.kind.clone(), before.grouping), (ChartKind::Area, Grouping::PercentStacked));
        let mut titled = before.clone();
        titled.title = Some("Shares".into());
        apply_spec(&mut c, &before, &titled).unwrap();
        assert_eq!(c.grouping, Grouping::PercentStacked);
        let mut column = titled.clone();
        column.kind = ChartKind::Column;
        column.grouping = Grouping::Clustered;
        apply_spec(&mut c, &titled, &column).unwrap();
        assert_eq!(c.grouping, Grouping::Clustered);
    }

    #[test]
    fn removing_the_described_error_bars_brings_up_the_next_set() {
        let mut c = sample(PlotKind::Line);
        c.series.truncate(1);
        c.series[0].error_bars = Some(ErrorBars { kind: "fixedValue".into(), value: Some(1.0), ..Default::default() });
        let next = ErrorBars { kind: "percentage".into(), value: Some(0.05), ..Default::default() };
        c.series[0].more_error_bars = vec![next.clone()];
        let before = spec_of(&c);
        let mut none = before.clone();
        none.series[0].error_bars = None;
        apply_spec(&mut c, &before, &none).unwrap();
        assert_eq!((c.series[0].error_bars.as_ref(), c.series[0].more_error_bars.len()), (Some(&next), 0));
    }
}
