use super::{Rest, pinned, r, rs};

#[allow(unused_imports)]
use pinned as _;

// Group b: shape.*, the inserts of shapes, pictures, tables, charts and media, chart.*.
//
// Shared paths (read in the engine):
// - edit_shapes (cmd/mod.rs): `ids`/`id` else the selection, local numbers in the current tree;
//   a target without its own `frame` (the placeholders `$Title`, `$Body`) gets the box it inherits
//   from its layout placeholder (matched by `ph`) written into `frame`; a group member's box
//   goes through its group's `frame` and child space (`child`).
// - Session::edit: groups whose members' boxes changed are refit to their members' union (reads
//   every member's `frame`, writes the group's `frame` and child space); connectors glued to a shape
//   whose box or geometry changed are rerouted from both ends' sites (reads the connector's
//   `start` and `end` (glue), `geometry` (elbow or not), `frame`, the ends' `geometry` and `frame`;
//   rewrites the connector's `frame`, drops glue to a shape that is gone); shrink-to-fit bodies whose
//   box, geometry or text changed are refit (reads the layout and master placeholders' body and
//   list styles, the master's list styles and theme fonts, the deck's default text style; writes
//   the body's autofit).
// - add_shape (cmd/insert.rs): the new shape is named after the current tree's top-level shape
//   count ("Rectangle 13"), which the stored name keeps; its number only has to be unique.
// - Text boxes and art text are fitted to their text: the slide's layout (its master), the master's
//   theme fonts and the deck's default text style.
// - Media are deduplicated by their bytes: `RED` (the fixture's picture) reuses `$Media:red.png`.
// - A chart's members are entries of its Chart object, which the shape's `chart` names (and owns);
//   that object has no role, so its members are spelled `chart.<member>` on the chart shape.
pub const ROWS: &[Rest] = &[
    // shape.insert: appends to the current tree (or the slide onSlide names), named by its
    // shape count; no rect: a 72 pt box centred on the slide size. Default look is session state.
    r("shape.insert", r##"{"preset": "rect", "frame": {"x": 10, "y": 10, "width": 50, "height": 50}}"##, "part", &[("$S2", "~shapeCount", "-")]),
    r("shape.insert", r##"{"preset": "ellipse"}"##, "part", &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")]),
    r("shape.insert", r##"{"preset": "line", "frame": {"x": 10, "y": 10, "width": 50, "height": 0}}"##, "part", &[("$S2", "~shapeCount", "-")]),
    r(
        "shape.insert",
        r##"{"preset": "rect", "frame": {"x": 10, "y": 10, "width": 50, "height": 50}, "onSlide": 3}"##,
        "",
        &[("$S3", "~shapeCount", "*")],
    ),
    // textBox.insert: appends a text box named by shape count, then fits its box to the text
    // (layout -> master theme fonts, default text style); no rect: centred on the slide size.
    r(
        "textBox.insert",
        r##"{"frame": {"x": 10, "y": 10, "width": 200, "height": 40}, "text": "Hi"}"##,
        "part",
        &[("$S2", "layout,~shapeCount", "-"), ("$Master", "theme.fonts", "-"), ("root", "defaultTextStyle", "-")],
    ),
    r(
        "textBox.insert",
        r##"{"text": "Hi"}"##,
        "part",
        &[("$S2", "layout,~shapeCount", "-"), ("$Master", "theme.fonts", "-"), ("root", "defaultTextStyle,props.slideSize", "-")],
    ),
    r(
        "textBox.insert",
        r##"{"frame": {"x": 10, "y": 10, "width": 200, "height": 40}, "text": "Hi", "onSlide": 3}"##,
        "",
        &[("$S3", "layout,~shapeCount", "*"), ("$Master", "theme.fonts", "-"), ("root", "defaultTextStyle", "-")],
    ),
    // image.insert: a selected empty picture/content/body placeholder takes the picture (reads
    // the selection's `ph` and text, the placeholder's inherited box; replaces its kind,
    // frame, placeholder kind, text, alt text, media); else a new picture named by shape count, no
    // rect: fitted to and centred on the slide size. RED reuses $Media:red.png.
    r(
        "image.insert",
        r##"{"name": "b.png", "data": "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGNgYPgPRAAFAgH/wSuWnwAAAABJRU5ErkJggg==", "frame": {"x": 10, "y": 10, "width": 50, "height": 50}}"##,
        "part,selection",
        &[("$S2", "~shapeCount", "-"), ("$Rect", "placeholder", "-")],
    ),
    r(
        "image.insert",
        r##"{"name": "b.png", "data": "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGNgYPgPRAAFAgH/wSuWnwAAAABJRU5ErkJggg=="}"##,
        "part,selection",
        &[("$S2", "~shapeCount", "-"), ("$Rect", "placeholder", "-"), ("root", "props.slideSize", "-")],
    ),
    r(
        "image.insert",
        r##"{"name": "red.png", "data": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC", "frame": {"x": 10, "y": 10, "width": 50, "height": 50}}"##,
        "part,selection",
        &[("$S2", "~shapeCount", "-"), ("$Rect", "placeholder", "-"), ("$Media:red.png", "blob", "-")],
    ),
    // normalized after review: the setup's text.set wrote the placeholder its own box (edit_shapes), so
    // `xfrm_of` reads only that (cmd/mod.rs:293); the layout is not read.
    pinned(rs(
        r##"[["text.set", {"id": "$Body", "text": ""}], ["edit.select", {"ids": ["$Body"]}]]"##,
        "image.insert",
        r##"{"name": "b.png", "data": "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGNgYPgPRAAFAgH/wSuWnwAAAABJRU5ErkJggg=="}"##,
        "part,selection",
        &[("$Body", "text,kind,altText,placeholder,picture,media,frame", "-")],
    )),
    r(
        "image.insert",
        r##"{"name": "b.png", "data": "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGNgYPgPRAAFAgH/wSuWnwAAAABJRU5ErkJggg==", "frame": {"x": 10, "y": 10, "width": 50, "height": 50}, "onSlide": 3}"##,
        "",
        &[("$S3", "~shapeCount", "*")],
    ),
    // table.insert: a new table named by shape count; no rect: 80 % of the slide width.
    r(
        "table.insert",
        r##"{"rows": 2, "columns": 3, "frame": {"x": 10, "y": 10, "width": 300, "height": 80}, "data": [["x", "y"]]}"##,
        "part",
        &[("$S2", "~shapeCount", "-")],
    ),
    r("table.insert", r##"{"rows": 2, "columns": 3}"##, "part", &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")]),
    r(
        "table.insert",
        r##"{"rows": 2, "columns": 2, "frame": {"x": 10, "y": 10, "width": 300, "height": 80}, "onSlide": 3}"##,
        "",
        &[("$S3", "~shapeCount", "*")],
    ),
    // chart.insert: a new chart from the values, named by shape count; no rect: 70 % of the slide.
    r(
        "chart.insert",
        r##"{"kind": "pie", "frame": {"x": 10, "y": 10, "width": 200, "height": 150}, "categories": ["A", "B"], "series": [{"name": "S", "values": [1, 2]}]}"##,
        "part",
        &[("$S2", "~shapeCount", "-")],
    ),
    r("chart.insert", r##"{"kind": "line"}"##, "part", &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")]),
    r(
        "chart.insert",
        r##"{"kind": "column", "frame": {"x": 10, "y": 10, "width": 200, "height": 150}, "onSlide": 3}"##,
        "",
        &[("$S3", "~shapeCount", "*")],
    ),
    // audio.insert: new media and a clip named by shape count; no rect: a 48 pt box centred on
    // the slide size.
    r(
        "audio.insert",
        r##"{"name": "a.mp3", "data": "SUQzAwAAAAAAAA==", "frame": {"x": 10, "y": 10, "width": 48, "height": 48}}"##,
        "part",
        &[("$S2", "~shapeCount", "-")],
    ),
    r("audio.insert", r##"{"name": "a.mp3", "data": "SUQzAwAAAAAAAA=="}"##, "part", &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")]),
    r(
        "audio.insert",
        r##"{"name": "a.mp3", "data": "SUQzAwAAAAAAAA==", "frame": {"x": 10, "y": 10, "width": 48, "height": 48}, "onSlide": 3}"##,
        "",
        &[("$S3", "~shapeCount", "*")],
    ),
    // video.insert: new media (and poster) and a clip named by shape count; no rect: its natural
    // size fitted into the slide size.
    r(
        "video.insert",
        r##"{"name": "v.mp4", "data": "AAAAEGZ0eXBpc29tAAACAA==", "frame": {"x": 10, "y": 10, "width": 160, "height": 90}}"##,
        "part",
        &[("$S2", "~shapeCount", "-")],
    ),
    r(
        "video.insert",
        r##"{"name": "v.mp4", "data": "AAAAEGZ0eXBpc29tAAACAA=="}"##,
        "part",
        &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")],
    ),
    r(
        "video.insert",
        r##"{"name": "v.mp4", "data": "AAAAEGZ0eXBpc29tAAACAA==", "frame": {"x": 10, "y": 10, "width": 160, "height": 90}, "onSlide": 3}"##,
        "",
        &[("$S3", "~shapeCount", "*")],
    ),
    // artText.insert: its box always comes from the slide size; named by shape count; fitted to
    // its text (layout -> master theme fonts, default text style).
    r(
        "artText.insert",
        r##"{"text": "Wow", "style": 2}"##,
        "part",
        &[("$S2", "layout,~shapeCount", "-"), ("$Master", "theme.fonts", "-"), ("root", "defaultTextStyle,props.slideSize", "-")],
    ),
    r(
        "artText.insert",
        r##"{"text": "Wow", "onSlide": 3}"##,
        "",
        &[("$S3", "layout,~shapeCount", "*"), ("$Master", "theme.fonts", "-"), ("root", "defaultTextStyle,props.slideSize", "-")],
    ),
    // chart.type: id else the selection; reads the chart's type and grouping, series (their own
    // types, their count) and varyColors; writes type, grouping, series types, varyColors.
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.type",
        r##"{"id": "$Chart", "kind": "line"}"##,
        "",
        &[("$Chart", "chart.parts.grouping,chart.parts.kind,chart.parts.series,chart.parts.varyColors", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(rs(
        r##"[["edit.select", {"ids": ["$Chart"]}]]"##,
        "chart.type",
        r##"{"kind": "combo"}"##,
        "part,selection",
        &[("$Chart", "chart.parts.grouping,chart.parts.kind,chart.parts.series,chart.parts.varyColors", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.type",
        r##"{"id": 270, "kind": "bar"}"##,
        "part",
        &[("$Chart", "chart.parts.grouping,chart.parts.kind,chart.parts.series,chart.parts.varyColors", "address")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.type",
        r##"{"id": 270, "onSlide": 2, "kind": "bar"}"##,
        "",
        &[("$S2", "-", "*"), ("$Chart", "chart.parts.grouping,chart.parts.kind,chart.parts.series,chart.parts.varyColors", "address")],
    )),
    // chart.data: categories replaced; series replaced, each keeping the formatting of the old
    // series at its position (an edit of the series from their current value).
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.data",
        r##"{"id": "$Chart", "categories": ["A", "B"], "series": [{"name": "S", "values": [3, 4]}]}"##,
        "",
        &[("$Chart", "chart.parts.categories,chart.parts.series", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r("chart.data", r##"{"id": "$Chart", "categories": ["A", "B", "C"]}"##, "", &[("$Chart", "chart.parts.categories", "-")])),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(rs(
        r##"[["edit.select", {"ids": ["$Chart"]}]]"##,
        "chart.data",
        r##"{"series": [{"name": "S", "values": [3, 4], "color": {"rgb": "#00ff00"}}]}"##,
        "part,selection",
        &[("$Chart", "chart.parts.series", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.data",
        r##"{"id": 270, "onSlide": 2, "categories": ["A"]}"##,
        "",
        &[("$S2", "-", "*"), ("$Chart", "chart.parts.categories", "address")],
    )),
    // chart.options: each given option replaces its member; colors go per point when the chart
    // varies colours with one series, else per series (line types also colour the line).
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.options",
        r##"{"id": "$Chart", "title": "T", "legend": "bottom"}"##,
        "",
        &[("$Chart", "chart.parts.legend,chart.parts.title", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.options",
        r##"{"id": "$Chart", "gapWidth": 50, "overlap": 10}"##,
        "",
        &[("$Chart", "chart.parts.gapWidth,chart.parts.overlap", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r(
        "chart.options",
        r##"{"id": "$Chart", "colors": [{"rgb": "#ff0000"}]}"##,
        "",
        &[("$Chart", "chart.parts.kind,chart.parts.series,chart.parts.varyColors", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(rs(
        r##"[["edit.select", {"ids": ["$Chart"]}]]"##,
        "chart.options",
        r##"{"dataLabels": true, "gridlines": false, "palette": "colorful2"}"##,
        "part,selection",
        &[("$Chart", "chart.parts.axes,chart.parts.labels,chart.parts.palette,chart.parts.series", "-")],
    )),
    // normalized after review: a chart member is an entry of its Chart object's `parts` map, which the
    // change sets name `chart.parts.<member>` on the shape (kdm-model src/charts.rs:56).
    pinned(r("chart.options", r##"{"id": 270, "title": null}"##, "part", &[("$Chart", "chart.parts.title", "address")])),
    // smartGraphic.insert: appends link and node shapes named by shape count, groups them (a new
    // group named by count, then renamed) and sets the group's frame to the area; no rect: from
    // the slide size.
    r(
        "smartGraphic.insert",
        r##"{"kind": "process", "items": ["A", "B", "C"], "frame": {"x": 10, "y": 10, "width": 400, "height": 200}}"##,
        "part",
        &[("$S2", "~shapeCount", "-")],
    ),
    r("smartGraphic.insert", r##"{"kind": "cycle", "items": ["A", "B"]}"##, "part", &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")]),
    r(
        "smartGraphic.insert",
        r##"{"kind": "list", "items": ["A", "B"], "frame": {"x": 10, "y": 10, "width": 400, "height": 200}, "onSlide": 3}"##,
        "",
        &[("$S3", "~shapeCount", "*")],
    ),
    // actionButton.insert: a preset button with its relative-slide action, named by shape count;
    // no rect: a 48 pt box centred on the slide size.
    r(
        "actionButton.insert",
        r##"{"kind": "forward", "frame": {"x": 10, "y": 10, "width": 48, "height": 48}}"##,
        "part",
        &[("$S2", "~shapeCount", "-")],
    ),
    r("actionButton.insert", r##"{"kind": "home"}"##, "part", &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")]),
    // shape.connect: the ends' sites (their geometry and box; a placeholder's inherited box);
    // without id a new connector named by shape count; with id it rewrites that line's box and
    // glue, then reroutes it.
    r(
        "shape.connect",
        r##"{"from": "$Rect", "to": "$Oval"}"##,
        "",
        &[("$S2", "~shapeCount", "-"), ("$Rect", "geometry,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.connect",
        r##"{"from": "$Rect", "to": "$Oval", "fromSite": 0, "toSite": 2, "preset": "bentConnector3"}"##,
        "",
        &[("$S2", "~shapeCount", "-"), ("$Rect", "geometry,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.connect",
        r##"{"from": 263, "to": 264}"##,
        "part",
        &[("$S2", "~shapeCount", "-"), ("$Rect", "geometry,frame", "address"), ("$Oval", "geometry,frame", "address")],
    ),
    r(
        "shape.connect",
        r##"{"id": "$Line", "from": "$Oval", "to": "$Rect"}"##,
        "",
        &[("$Line", "end,geometry,start,frame", "-"), ("$Rect", "geometry,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.connect",
        r##"{"from": "$Title", "to": "$Oval"}"##,
        "",
        &[
            ("$S2", "layout,~shapeCount", "-"),
            ("$Title", "geometry,placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"),
            ("$Oval", "geometry,frame", "-"),
        ],
    ),
    // shape.freeform: inserts a rect (closed) or line (open) on the current tree, then sets its
    // custom geometry and box and names it "Freeform <shape count>".
    r("shape.freeform", r##"{"points": [[10, 10], [60, 10], [30, 50]], "closed": true}"##, "part", &[("$S2", "~shapeCount", "-")]),
    r("shape.freeform", r##"{"points": [[10, 10], [60, 10], [30, 50]], "smooth": true}"##, "part", &[("$S2", "~shapeCount", "-")]),
    r("shape.freeform", r##"{"points": [[10, 10], [60, 40]], "onSlide": 3}"##, "", &[("$S3", "~shapeCount", "*")]),
    // shape.move: without toSlide, edit_shapes on the box (absolute or relative), rerouting the
    // connectors glued to it, refitting its group. With toSlide: takes the shapes (and their
    // animations and comment anchors) off the current slide, renumbers them where the
    // destination's numbers collide, appends them there.
    r(
        "shape.move",
        r##"{"ids": ["$Rect"], "dx": 10, "dy": 5}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.move",
        r##"{"x": 120}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.move",
        r##"{"ids": [263], "onSlide": 2, "dx": 10}"##,
        "",
        &[("$S2", "-", "*"), ("$Rect", "geometry,frame", "address"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r("shape.move", r##"{"ids": ["$GA"], "x": 610}"##, "", &[("$GA", "frame", "-"), ("$Group", "children,child,frame", "-"), ("$GB", "frame", "-")]),
    r("shape.move", r##"{"ids": ["$Group"], "dy": 20}"##, "", &[("$Group", "frame", "-")]),
    r(
        "shape.move",
        r##"{"ids": ["$Title"], "dy": 5}"##,
        "",
        &[("$S2", "layout", "-"), ("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-")],
    ),
    r("shape.move", r##"{"ids": ["$Star"], "dx": 5}"##, "", &[("$Star", "frame", "-")]),
    r(
        "shape.move",
        r##"{"ids": ["$Rect"], "toSlide": "$S3"}"##,
        "",
        &[("$Rect", "*", "address"), ("$S2", "animations", "-"), ("$Thread", "anchor", "-"), ("$S3", "-", "-"), ("$Star", "-", "address")],
    ),
    // shape.resize: edit_shapes; reads the box (aspect, centre when rotated); reroutes, refits
    // the group; a shrink-to-fit placeholder's text is refit to the new size.
    r(
        "shape.resize",
        r##"{"ids": ["$Rect"], "width": 150, "lockAspect": true}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.resize",
        r##"{"height": 90}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.resize",
        r##"{"ids": [264], "width": 120}"##,
        "part",
        &[("$Oval", "geometry,frame", "address"), ("$Line", "end,geometry,start,frame", "-"), ("$Rect", "geometry,frame", "-")],
    ),
    r(
        "shape.resize",
        r##"{"ids": ["$GB"], "width": 100}"##,
        "",
        &[("$GB", "frame", "-"), ("$Group", "children,child,frame", "-"), ("$GA", "frame", "-")],
    ),
    r(
        "shape.resize",
        r##"{"ids": ["$Title"], "width": 300, "height": 60}"##,
        "",
        &[
            ("$S2", "layout", "-"),
            ("$Title", "text,geometry,placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "text,placeholder,style,frame", "-"),
            ("$Master/Title 1", "text,placeholder", "-"),
            ("$Master", "listStyles.title,theme.fonts", "-"),
            ("root", "defaultTextStyle", "-"),
        ],
    ),
    // normalized after review: the placeholder lookup compares the placeholders before the match: the
    // layout's by index, then kind (`resolve::find_ph`, resolve.rs:64), the master's by kind
    // (`master_ph`, resolve.rs:82); the title placeholders come first.
    pinned(r(
        "shape.resize",
        r##"{"ids": ["$Body"], "height": 100}"##,
        "",
        &[
            ("$S2", "layout", "-"),
            ("$Body", "text,geometry,placeholder,frame", "-"),
            ("$Layout:Title and Content/Content Placeholder 2", "text,placeholder,style,frame", "-"),
            ("$Master/Text Placeholder 2", "text,placeholder", "-"),
            ("$Layout:Title and Content/Title 1", "placeholder", "-"),
            ("$Master/Title 1", "placeholder", "-"),
            ("$Master", "listStyles.body,theme.fonts", "-"),
            ("root", "defaultTextStyle", "-"),
        ],
    )),
    // shape.delete: ids or id required (no selection); edit.delete removes them (and groups left
    // empty), the slide's animations of them (reads every animation's target); glue to them is
    // dropped and those connectors rerouted; a group losing a member is refit.
    r(
        "shape.delete",
        r##"{"ids": ["$Rect"]}"##,
        "",
        &[("$Rect", "*", "-"), ("$S2", "animations", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r("shape.delete", r##"{"id": "$Line"}"##, "", &[("$Line", "*", "-"), ("$S2", "animations", "-")]),
    r(
        "shape.delete",
        r##"{"ids": ["$GA"]}"##,
        "",
        &[("$GA", "*", "-"), ("$Group", "children,child,frame", "-"), ("$GB", "frame", "-"), ("$S2", "animations", "-")],
    ),
    r("shape.delete", r##"{"ids": ["$GA", "$GB"]}"##, "", &[("$GA", "*", "-"), ("$GB", "*", "-"), ("$Group", "*", "-"), ("$S2", "animations", "-")]),
    r(
        "shape.delete",
        r##"{"ids": [264], "onSlide": 2}"##,
        "",
        &[("$S2", "animations", "*"), ("$Oval", "*", "address"), ("$Line", "end,geometry,start,frame", "-"), ("$Rect", "geometry,frame", "-")],
    ),
    r("shape.delete", r##"{"id": "$Star"}"##, "", &[("$Star", "*", "-"), ("$S3", "animations", "-")]),
    // shape.setFrame: edit_shapes; omitted x/y/w/h keep the box's; reroutes, refits, refits a
    // shrink-to-fit placeholder's text.
    r(
        "shape.setFrame",
        r##"{"ids": ["$Rect"], "frame": {"x": 50, "y": 60, "width": 100, "height": 70}}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.setFrame",
        r##"{"frame": {"x": 50}}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.setFrame",
        r##"{"ids": ["$GA"], "frame": {"x": 590, "y": 90, "width": 80, "height": 60}}"##,
        "",
        &[("$GA", "frame", "-"), ("$Group", "children,child,frame", "-"), ("$GB", "frame", "-")],
    ),
    r(
        "shape.setFrame",
        r##"{"ids": ["$Title"], "frame": {"x": 60, "y": 20, "width": 400, "height": 80}}"##,
        "",
        &[
            ("$S2", "layout", "-"),
            ("$Title", "text,geometry,placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "text,placeholder,style,frame", "-"),
            ("$Master/Title 1", "text,placeholder", "-"),
            ("$Master", "listStyles.title,theme.fonts", "-"),
            ("root", "defaultTextStyle", "-"),
        ],
    ),
    // shape.rotate: edit_shapes; deg, or the box's rotation plus by; reroutes, refits.
    r(
        "shape.rotate",
        r##"{"ids": ["$Rect"], "by": 15}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.rotate",
        r##"{"rotation": 90}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.rotate",
        r##"{"ids": ["$GA"], "rotation": 45}"##,
        "",
        &[("$GA", "frame", "-"), ("$Group", "children,child,frame", "-"), ("$GB", "frame", "-")],
    ),
    r(
        "shape.rotate",
        r##"{"ids": ["$Title"], "by": 10}"##,
        "",
        &[("$S2", "layout", "-"), ("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-")],
    ),
    r("shape.rotate", r##"{"ids": ["$Star"], "by": 10}"##, "", &[("$Star", "frame", "-")]),
    // shape.flip: edit_shapes; toggles the box's flip; the glued ends' sites move with it.
    r(
        "shape.flip",
        r##"{"ids": ["$Rect"], "axis": "horizontal"}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.flip",
        r##"{"axis": "vertical"}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r("shape.flip", r##"{"ids": ["$Group"], "axis": "horizontal"}"##, "", &[("$Group", "frame", "-")]),
    r(
        "shape.flip",
        r##"{"ids": ["$Title"], "axis": "vertical"}"##,
        "",
        &[("$S2", "layout", "-"), ("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-")],
    ),
    // shape.adjust: edit_shapes; a preset's adjust values, missing ones filled with the preset's
    // defaults (an edit of the geometry); the glued connectors are rerouted; a shrink-to-fit
    // placeholder's text is refit to the new geometry.
    r("shape.adjust", r##"{"ids": ["$Star"], "index": 0, "value": 19000}"##, "", &[("$Star", "geometry", "-")]),
    r(
        "shape.adjust",
        r##"{"index": 0, "value": 10000}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.adjust",
        r##"{"ids": ["$Title"], "index": 0, "value": 10000}"##,
        "",
        &[
            ("$S2", "layout", "-"),
            ("$Title", "text,geometry,placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "text,placeholder,style,frame", "-"),
            ("$Master/Title 1", "text,placeholder", "-"),
            ("$Master", "listStyles.title,theme.fonts", "-"),
            ("root", "defaultTextStyle", "-"),
        ],
    ),
    // shape.change: edit_shapes; replaces the geometry with the preset; reroutes from the new
    // sites; a shrink-to-fit placeholder's text is refit.
    r(
        "shape.change",
        r##"{"ids": ["$Rect"], "preset": "roundRect"}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.change",
        r##"{"preset": "triangle"}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "shape.change",
        r##"{"ids": ["$Title"], "preset": "ellipse"}"##,
        "",
        &[
            ("$S2", "layout", "-"),
            ("$Title", "text,geometry,placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "text,placeholder,style,frame", "-"),
            ("$Master/Title 1", "text,placeholder", "-"),
            ("$Master", "listStyles.title,theme.fonts", "-"),
            ("root", "defaultTextStyle", "-"),
        ],
    ),
    r("shape.change", r##"{"ids": [278], "onSlide": 3, "preset": "star6"}"##, "", &[("$S3", "-", "*"), ("$Star", "geometry", "address")]),
    // shape.fill: edit_shapes on each target, a group's members instead of the group; a value
    // replaces the fill; transparency puts alpha on the shape's fill or on its effective fill
    // (shape style -> theme format fills, theme colours, colour map) resolved to RGB; picture adds
    // media first (RED reuses $Media:red.png).
    r("shape.fill", r##"{"ids": ["$Rect"], "color": {"rgb": "#ff0000"}}"##, "", &[("$Rect", "fill", "-")]),
    r("shape.fill", r##"{"none": true}"##, "part,selection", &[("$Rect", "fill", "-")]),
    r(
        "shape.fill",
        r##"{"ids": ["$Rect"], "opacity": 0.5}"##,
        "",
        &[("$S2", "layout", "-"), ("$Rect", "fill,style", "-"), ("$Master", "colorMap,theme.colors,theme.format", "-")],
    ),
    r(
        "shape.fill",
        r##"{"ids": ["$Group"], "gradient": {"stops": [{"position": 0, "color": {"rgb": "#ffffff"}}, {"position": 1, "color": {"rgb": "#000000"}}], "angle": 90}}"##,
        "",
        &[("$Group", "children", "-"), ("$GA", "fill", "-"), ("$GB", "fill", "-")],
    ),
    r(
        "shape.fill",
        r##"{"ids": ["$Rect"], "picture": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC"}"##,
        "",
        &[("$Rect", "fill", "-"), ("$Media:red.png", "blob", "-")],
    ),
    r(
        "shape.fill",
        r##"{"ids": ["$Title"], "color": {"theme": "accent2"}}"##,
        "",
        &[("$S2", "layout", "-"), ("$Title", "fill,placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-")],
    ),
    r("shape.fill", r##"{"ids": [263], "reset": true}"##, "part", &[("$Rect", "fill", "address")]),
    // shape.line: edit_shapes on each target (a group's members); edits the outline from its
    // current value (a width gives a missing colour tx1); reset clears it.
    r("shape.line", r##"{"ids": ["$Rect"], "width": 3}"##, "", &[("$Rect", "stroke", "-")]),
    r("shape.line", r##"{"color": {"rgb": "#0000ff"}, "dash": "dash"}"##, "part,selection", &[("$Rect", "stroke", "-")]),
    r("shape.line", r##"{"ids": ["$Group"], "none": true}"##, "", &[("$Group", "children", "-"), ("$GA", "stroke", "-"), ("$GB", "stroke", "-")]),
    r("shape.line", r##"{"ids": ["$Line"], "head": "oval", "tail": "none"}"##, "", &[("$Line", "stroke", "-")]),
    // shape.effects: edit_shapes on each target (a group's members); edits the effects from their
    // current value; reset clears them.
    r(
        "shape.effects",
        r##"{"ids": ["$Rect"], "shadow": "outer", "glow": {"color": {"rgb": "#ff0000"}, "size": 6}}"##,
        "",
        &[("$Rect", "effects", "-")],
    ),
    r("shape.effects", r##"{"reset": true}"##, "part,selection", &[("$Rect", "effects", "-")]),
    r(
        "shape.effects",
        r##"{"ids": ["$Group"], "softEdges": 4}"##,
        "",
        &[("$Group", "children", "-"), ("$GA", "effects", "-"), ("$GB", "effects", "-")],
    ),
    // shape.quickStyle: edit_shapes on each target (a group's members); replaces style, fill,
    // outline and effects; clears every text run's fill (an edit of the text).
    r("shape.quickStyle", r##"{"ids": ["$Rect"], "index": 9}"##, "", &[("$Rect", "text,effects,fill,stroke,style", "-")]),
    r("shape.quickStyle", r##"{"index": 3}"##, "part,selection", &[("$Rect", "text,effects,fill,stroke,style", "-")]),
    r(
        "shape.quickStyle",
        r##"{"ids": ["$Group"], "index": 20}"##,
        "",
        &[("$Group", "children", "-"), ("$GA", "text,effects,fill,stroke,style", "-"), ("$GB", "text,effects,fill,stroke,style", "-")],
    ),
    // shape.rename: edit_shapes (id or ids, else the selection); writes the name.
    r("shape.rename", r##"{"id": "$Rect", "name": "Box"}"##, "", &[("$Rect", "name", "-")]),
    r("shape.rename", r##"{"name": "Box"}"##, "part,selection", &[("$Rect", "name", "-")]),
    r("shape.rename", r##"{"id": 264, "name": "Ring"}"##, "part", &[("$Oval", "name", "address")]),
    r(
        "shape.rename",
        r##"{"id": "$Title", "name": "Heading"}"##,
        "",
        &[("$S2", "layout", "-"), ("$Title", "placeholder,name,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-")],
    ),
    // shape.altText: edit_shapes; writes the alt text, and decorative when given.
    r("shape.altText", r##"{"ids": ["$Pic"], "altText": "Red", "decorative": false}"##, "", &[("$Pic", "decorative,altText", "-")]),
    r("shape.altText", r##"{"altText": "A box"}"##, "part,selection", &[("$Rect", "altText", "-")]),
    r("shape.altText", r##"{"ids": ["$Group"], "altText": "Pair"}"##, "", &[("$Group", "altText", "-")]),
    // shape.hide: edit_shapes; visible given sets hidden, else toggles it (reads it).
    r("shape.hide", r##"{"ids": ["$Rect"], "hidden": true}"##, "", &[("$Rect", "hidden", "-")]),
    r("shape.hide", r##"{}"##, "part,selection", &[("$Rect", "hidden", "-")]),
    r("shape.hide", r##"{"ids": [278], "onSlide": 3, "hidden": false}"##, "", &[("$S3", "-", "*"), ("$Star", "hidden", "address")]),
    // shape.lock: edit_shapes; locked given sets it, else toggles it (reads it).
    r("shape.lock", r##"{"ids": ["$Oval"], "locked": true}"##, "", &[("$Oval", "locked", "-")]),
    r("shape.lock", r##"{}"##, "part,selection", &[("$Rect", "locked", "-")]),
    // shape.setDefault: copies the first selected shape's first run, fill, outline, effects and
    // style into the session's default look; the deck is not changed.
    r("shape.setDefault", r##"{}"##, "part,selection", &[]),
];
