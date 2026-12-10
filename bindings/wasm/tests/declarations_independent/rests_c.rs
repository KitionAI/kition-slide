use super::{Rest, pinned, r, rs};

#[allow(unused_imports)]
use pinned as _;

pub const ROWS: &[Rest] = &[
    // image.crop: edit_shapes on ids/id (local_id on the slide) else the selection; edits the crop
    // entries of a picture's fill (picture) from their current values; a non-picture is left
    // alone, but a placeholder without a frame gets its layout placeholder's frame written first.
    r("image.crop", r##"{"ids": ["$Pic"], "left": 0.1}"##, "", &[("$Pic", "picture", "-")]),
    r("image.crop", r##"{"ids": [273], "onSlide": 2, "top": 0.2}"##, "", &[("$Pic", "picture", "address"), ("$S2", "-", "*")]),
    r("image.crop", r##"{"ids": [273], "right": 0.2}"##, "part", &[("$Pic", "picture", "address")]),
    rs(r##"[["edit.select", {"ids": ["$Pic"]}]]"##, "image.crop", r##"{"bottom": 0.1}"##, "part,selection", &[("$Pic", "picture", "-")]),
    r("image.crop", r##"{"left": 0.1}"##, "part,selection", &[("$Rect", "-", "-")]),
    r(
        "image.crop",
        r##"{"ids": ["$Title"], "left": 0.1}"##,
        "",
        &[("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"), ("$S2", "layout", "-")],
    ),
    // image.adjust: as image.crop; edits fill.adjust and fill.adjust.opacity (picture) from their values.
    r("image.adjust", r##"{"ids": ["$Pic"], "brightness": 0.2, "opacity": 0.5}"##, "", &[("$Pic", "picture", "-")]),
    r("image.adjust", r##"{"ids": ["$Pic"], "reset": true, "grayscale": true}"##, "", &[("$Pic", "picture", "-")]),
    r("image.adjust", r##"{"ids": [273], "onSlide": 2, "contrast": 0.3}"##, "", &[("$Pic", "picture", "address"), ("$S2", "-", "*")]),
    rs(r##"[["edit.select", {"ids": ["$Pic"]}]]"##, "image.adjust", r##"{"saturation": 2}"##, "part,selection", &[("$Pic", "picture", "-")]),
    r("image.adjust", r##"{"brightness": 0.2}"##, "part,selection", &[("$Rect", "-", "-")]),
    // image.reset: as image.crop; resets a picture's adjust/crop (picture, fill.media
    // kept) and, for ANY target, replaces its effects and outline with none.
    r("image.reset", r##"{"ids": ["$Pic"]}"##, "", &[("$Pic", "effects,stroke,picture", "-")]),
    r("image.reset", r##"{"ids": [273], "onSlide": 2}"##, "", &[("$Pic", "effects,stroke,picture", "address"), ("$S2", "-", "*")]),
    // normalized after review: engine fix 1ad182d, image.reset writes a non-picture's outline
    // and effects no more (crates/engine/engine/src/cmd/shape.rs picture_reset).
    pinned(r("image.reset", r##"{}"##, "part,selection", &[("$Rect", "-", "-")])),
    // normalized after review: engine fix 1ad182d, as above; edit_shapes still stores the
    // placeholder's inherited frame (crates/engine/engine/src/cmd/mod.rs edit_shapes).
    pinned(r(
        "image.reset",
        r##"{"ids": ["$Title"]}"##,
        "",
        &[("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"), ("$S2", "layout", "-")],
    )),
    // image.change: adds the bytes as a media item (reusing one with the same bytes), then on the
    // targets sets fill.media and clears the crop (picture, keeping adjust) and the media ref.
    r("image.change", r##"{"ids": ["$Pic"], "data": "AAAA", "name": "x.png"}"##, "", &[("$Pic", "picture,media", "-")]),
    r(
        "image.change",
        r##"{"ids": ["$Pic"], "data": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC", "name": "red.png"}"##,
        "",
        &[("$Pic", "picture,media", "-"), ("$Media:red.png", "blob", "-")],
    ),
    r("image.change", r##"{"ids": [273], "onSlide": 2, "data": "AAAA"}"##, "", &[("$Pic", "picture,media", "address"), ("$S2", "-", "*")]),
    rs(r##"[["edit.select", {"ids": ["$Pic"]}]]"##, "image.change", r##"{"data": "AAAA"}"##, "part,selection", &[("$Pic", "picture,media", "-")]),
    r("image.change", r##"{"data": "AAAA"}"##, "part,selection", &[("$Rect", "-", "-")]),
    // media.options: edit_shapes; edits the given playback members of a media clip (clip) from
    // its current options; other kinds are left alone.
    r("media.options", r##"{"ids": ["$Video"], "loop": true, "volume": 0.5}"##, "", &[("$Video", "clip", "-")]),
    r("media.options", r##"{"ids": [276], "onSlide": 2, "autoplay": true}"##, "", &[("$Video", "clip", "address"), ("$S2", "-", "*")]),
    rs(r##"[["edit.select", {"ids": ["$Video"]}]]"##, "media.options", r##"{"trimStart": 500}"##, "part,selection", &[("$Video", "clip", "-")]),
    r("media.options", r##"{"ids": ["$Pic"], "loop": true}"##, "", &[("$Pic", "-", "-")]),
    // drawing.insert: a new shape/text box/chart appended to the current slide; its name counts the
    // slide's top-level shapes; without a frame it is placed from the slide size.
    r(
        "drawing.insert",
        r##"{"geometry": {"preset": "rect"}, "frame": {"x": 10, "y": 10, "width": 50, "height": 50}}"##,
        "part",
        &[("$S2", "~shapeCount", "-")],
    ),
    r(
        "drawing.insert",
        r##"{"kind": "textBox", "text": {"paragraphs": [{"runs": [{"text": "Hi"}]}]}}"##,
        "part",
        &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")],
    ),
    r(
        "drawing.insert",
        r##"{"kind": "chart", "chart": {"kind": "bar", "categories": ["A"], "series": [{"name": "S", "values": [1]}]}}"##,
        "part",
        &[("$S2", "~shapeCount", "-"), ("root", "props.slideSize", "-")],
    ),
    r(
        "drawing.insert",
        r##"{"onSlide": 3, "geometry": {"preset": "ellipse"}, "frame": {"x": 10, "y": 10, "width": 50, "height": 50}}"##,
        "",
        &[("$S3", "~shapeCount", "-")],
    ),
    // drawing.delete: ids required, drawing kinds only, then edit.delete: removes the shapes (from
    // their group too; an emptied group goes), the slide's animations of them (the animation list is
    // filtered); reroute unglues a connector from a removed end; refit re-fits a group losing a member.
    // normalized after review: the deleted shape is held on every
    // field, as edit.delete's rows hold it (drawing.delete delegates to edit.delete, drawing.rs:321)
    // and the earlier end-to-end tests outside.rs integer_single_ids_hold_the_shape_and_the_numbered_slide
    // and n_a_target_named_by_id_... require: deleting replaces the shape whole (a lost update).
    pinned(r(
        "drawing.delete",
        r##"{"ids": ["$Rect"]}"##,
        "",
        &[("$Rect", "*", "-"), ("$S2", "animations", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    )),
    pinned(r("drawing.delete", r##"{"ids": ["$Text"]}"##, "", &[("$Text", "*", "-"), ("$S2", "animations", "-")])),
    pinned(r("drawing.delete", r##"{"ids": [271], "onSlide": 2}"##, "", &[("$Text", "*", "address"), ("$S2", "animations", "*")])),
    pinned(r(
        "drawing.delete",
        r##"{"ids": ["$GA"]}"##,
        "",
        &[("$GA", "*", "-"), ("$S2", "animations", "-"), ("$Group", "children,child,frame", "-"), ("$GB", "frame", "-")],
    )),
    pinned(r("drawing.delete", r##"{"ids": ["$Star"]}"##, "", &[("$Star", "*", "-"), ("$S3", "animations", "-")])),
    // drawing.transform: ids required; each object's slide frame (a placeholder's from its layout)
    // set (frame) or changed (dx, dy, rotateBy, flips) and written as xfrm; a group member's frame
    // in its group's space and the group refit to its members (as shape.setFrame); a moved end
    // reroutes its glued connector (a glued connector moved snaps back to its sites).
    r(
        "drawing.transform",
        r##"{"ids": ["$Rect"], "dx": 10}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "drawing.transform",
        r##"{"id": "$Rect", "frame": {"x": 0, "y": 0, "width": 100, "height": 100}}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r("drawing.transform", r##"{"ids": ["$Text"], "rotateBy": 90, "flipH": true}"##, "", &[("$Text", "frame", "-")]),
    r(
        "drawing.transform",
        r##"{"ids": ["$Title"], "dy": 5}"##,
        "",
        &[("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"), ("$S2", "layout", "-")],
    ),
    r("drawing.transform", r##"{"ids": ["$Group"], "dx": 10}"##, "", &[("$Group", "frame", "-")]),
    r("drawing.transform", r##"{"ids": ["$GA"], "dx": 6}"##, "", &[("$GA", "frame", "-"), ("$Group", "child,frame", "-"), ("$GB", "frame", "-")]),
    r("drawing.transform", r##"{"ids": [278], "onSlide": 3, "dx": 10}"##, "", &[("$Star", "frame", "address"), ("$S3", "-", "*")]),
    // drawing.format: ids required; replaces the fill or geometry, merges the stroke into the outline
    // and the shadow/glow into the effects; a placeholder's frame is materialised; a new geometry
    // moves the sites a glued connector is routed to.
    r("drawing.format", r##"{"ids": ["$Rect"], "fill": {"color": {"rgb": "#FF0000"}}}"##, "", &[("$Rect", "fill", "-")]),
    r("drawing.format", r##"{"ids": ["$Rect"], "stroke": {"color": {"rgb": "#00FF00"}}}"##, "", &[("$Rect", "stroke", "-")]),
    r("drawing.format", r##"{"ids": ["$Text"], "effects": {"shadow": {"color": {"rgb": "#000000"}}}}"##, "", &[("$Text", "effects", "-")]),
    r(
        "drawing.format",
        r##"{"ids": ["$Rect"], "geometry": {"preset": "ellipse"}}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "drawing.format",
        r##"{"ids": ["$Title"], "fill": {"color": {"rgb": "#FF0000"}}}"##,
        "",
        &[("$Title", "fill,placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"), ("$S2", "layout", "-")],
    ),
    r(
        "drawing.format",
        r##"{"ids": [271], "onSlide": 2, "fill": {"color": {"rgb": "#FF0000"}}}"##,
        "",
        &[("$Text", "fill", "address"), ("$S2", "-", "*")],
    ),
    // drawing.text: one object; new paragraphs over the old body (each takes the old paragraph's
    // props and first run's props), or a text object without paragraphs (verticalAlign, insets,
    // wrap, autofit, warp) that lays the text out; then a body that autofits its shape (a text box
    // by default) re-fits the frame from the text's layout.
    r(
        "drawing.text",
        r##"{"ids": ["$Rect"], "text": {"paragraphs": [{"runs": [{"text": "Hi"}]}]}}"##,
        "",
        &[("$Rect", "text.paragraphs,text.props", "-")],
    ),
    r("drawing.text", r##"{"ids": ["$Rect"], "text": {"verticalAlign": "top"}}"##, "", &[("$Rect", "text.paragraphs,text.props", "-")]),
    r("drawing.text", r##"{"ids": ["$Rect"], "warp": "textArchUp"}"##, "", &[("$Rect", "text.paragraphs,text.props", "-")]),
    r(
        "drawing.text",
        r##"{"ids": ["$Text"], "text": {"paragraphs": [{"runs": [{"text": "A longer note that wraps"}]}]}}"##,
        "",
        &[("$Text", "text,kind,geometry,frame", "-"), ("root", "defaultTextStyle", "-"), ("$Master", "theme.fonts", "-")],
    ),
    r(
        "drawing.text",
        r##"{"ids": ["$Title"], "text": {"paragraphs": [{"runs": [{"text": "New"}]}]}}"##,
        "",
        &[
            ("$Title", "text.paragraphs,text.props,placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "text.props,placeholder,frame", "-"),
            ("$Master/Title 1", "text.props", "-"),
            ("$S2", "layout", "-"),
        ],
    ),
    r(
        "drawing.text",
        r##"{"ids": [263], "onSlide": 2, "text": {"paragraphs": [{"runs": [{"text": "Hi"}]}]}}"##,
        "",
        &[("$Rect", "text.paragraphs,text.props", "address"), ("$S2", "-", "*")],
    ),
    // drawing.arrange: ids required, top-level only; the slide's stack reordered; what moves past
    // whom depends on where the objects are.
    r("drawing.arrange", r##"{"ids": ["$Rect"], "order": "front"}"##, "", &[("$Rect", "-", "*")]),
    r("drawing.arrange", r##"{"ids": ["$Rect"], "order": "back"}"##, "", &[("$Rect", "-", "*")]),
    r("drawing.arrange", r##"{"ids": ["$Rect"], "order": "forward"}"##, "", &[("$Rect", "-", "*"), ("$Oval", "-", "*")]),
    r("drawing.arrange", r##"{"ids": ["$Rect"], "order": "backward"}"##, "", &[("$Rect", "-", "*"), ("$Body", "-", "*")]),
    r("drawing.arrange", r##"{"ids": [263], "onSlide": 2, "order": "front"}"##, "", &[("$Rect", "-", "*"), ("$S2", "-", "*")]),
    // drawing.reconnect: one connector's end glued to `to` at `site` (start or end) or left free (moved
    // to `point`); reroute then routes the connector (xfrm) from its glued ends' sites.
    r(
        "drawing.reconnect",
        r##"{"ids": ["$Line"], "end": "end", "to": "$Text", "site": 0}"##,
        "",
        &[("$Line", "end,geometry,start,frame", "-"), ("$Rect", "geometry,frame", "-"), ("$Text", "geometry,frame", "-")],
    ),
    r(
        "drawing.reconnect",
        r##"{"ids": ["$Line"], "end": "end", "point": [500, 500]}"##,
        "",
        &[("$Line", "end,geometry,start,frame", "-"), ("$Rect", "geometry,frame", "-")],
    ),
    r(
        "drawing.reconnect",
        r##"{"ids": ["$Line"], "end": "start"}"##,
        "",
        &[("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "drawing.reconnect",
        r##"{"ids": [265], "onSlide": 2, "end": "start", "to": 271, "site": 1}"##,
        "",
        &[
            ("$Line", "end,geometry,start,frame", "address"),
            ("$Oval", "geometry,frame", "-"),
            ("$Text", "geometry,frame", "address"),
            ("$S2", "-", "*"),
        ],
    ),
    // drawing.connect: shape.connect between two shapes of the slide: their sites (slide frame,
    // geometry) pick and place the ends; a new connector named from the slide's shape count.
    r(
        "drawing.connect",
        r##"{"from": "$Rect", "to": "$Text"}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Text", "geometry,frame", "-"), ("$S2", "~shapeCount", "-")],
    ),
    r(
        "drawing.connect",
        r##"{"from": "$Rect", "to": "$Oval", "fromSite": 3, "toSite": 1, "geometry": {"preset": "bentConnector3"}}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Oval", "geometry,frame", "-"), ("$S2", "~shapeCount", "-")],
    ),
    r(
        "drawing.connect",
        r##"{"from": "$Title", "to": "$Text"}"##,
        "",
        &[
            ("$Title", "geometry,placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"),
            ("$S2", "layout,~shapeCount", "-"),
            ("$Text", "geometry,frame", "-"),
        ],
    ),
    r(
        "drawing.connect",
        r##"{"from": 263, "to": 264}"##,
        "part",
        &[("$Rect", "geometry,frame", "address"), ("$Oval", "geometry,frame", "address"), ("$S2", "~shapeCount", "-")],
    ),
    // drawing.group: ids required, top-level drawing objects, then arrange.group: members (frames
    // materialised, placeholder link dropped) moved into a new group placed where the topmost was,
    // named from the shape count; reroute drops glue to the grouped shapes (top-level lookup).
    r(
        "drawing.group",
        r##"{"ids": ["$Rect", "$Oval"]}"##,
        "",
        &[
            ("$Rect", "placeholder,frame", "*"),
            ("$Oval", "placeholder,frame", "*"),
            ("$S2", "~shapeCount", "-"),
            ("$Line", "end,geometry,start,frame", "-"),
        ],
    ),
    r(
        "drawing.group",
        r##"{"ids": ["$Text", "$Chart"]}"##,
        "",
        &[("$Text", "placeholder,frame", "*"), ("$Chart", "placeholder,frame", "*"), ("$S2", "~shapeCount", "-")],
    ),
    r(
        "drawing.group",
        r##"{"ids": ["$Title", "$Text"]}"##,
        "",
        &[
            ("$Title", "placeholder,frame", "*"),
            ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"),
            ("$S2", "layout,~shapeCount", "-"),
            ("$Text", "placeholder,frame", "*"),
        ],
    ),
    r(
        "drawing.group",
        r##"{"ids": [271, 270], "onSlide": 2}"##,
        "",
        &[("$Text", "placeholder,frame", "*"), ("$Chart", "placeholder,frame", "*"), ("$S2", "~shapeCount", "*")],
    ),
    // drawing.ungroup: ids required, top-level groups, then arrange.ungroup: members back where the
    // group was, frames mapped from the group's child space to its frame.
    r("drawing.ungroup", r##"{"ids": ["$Group"]}"##, "", &[("$Group", "children,child,frame", "*"), ("$GA", "frame", "*"), ("$GB", "frame", "*")]),
    r(
        "drawing.ungroup",
        r##"{"ids": [268], "onSlide": 2}"##,
        "",
        &[("$Group", "children,child,frame", "*"), ("$GA", "frame", "*"), ("$GB", "frame", "*"), ("$S2", "-", "*")],
    ),
    // drawing.chart: one chart; its spec changed and applied onto the chart model: only the parts
    // the change names are written (a type with the series' own types and the colours of a pie;
    // series with their secondary axes; axes, which a chart without its own gets and its series
    // name).
    r("drawing.chart", r##"{"ids": ["$Chart"], "title": "Sales"}"##, "", &[("$Chart", "chart.parts.title", "-")]),
    r(
        "drawing.chart",
        r##"{"ids": ["$Chart"], "kind": "bar", "series": [{"name": "S", "values": [3, 4]}]}"##,
        "",
        &[("$Chart", "chart.parts.axes,chart.parts.grouping,chart.parts.kind,chart.parts.radarStyle,chart.parts.series,chart.parts.varyColors", "-")],
    ),
    r("drawing.chart", r##"{"ids": [270], "onSlide": 2, "legend": "top"}"##, "", &[("$Chart", "chart.parts.legend", "address"), ("$S2", "-", "*")]),
    // drawing.ink: strokes added to the slide's ink layer (the last ink shape on it), or a new
    // full-slide ink layer (slide size) when it has none (the fixture's slides have none).
    r("drawing.ink", r##"{"strokes": [{"points": [[10, 10], [50, 50]]}]}"##, "part", &[("$S2", "-", "-"), ("root", "props.slideSize", "-")]),
    r(
        "drawing.ink",
        r##"{"onSlide": 3, "strokes": [{"tool": "highlighter", "points": [[10, 10], [50, 50]]}]}"##,
        "",
        &[("$S3", "-", "*"), ("root", "props.slideSize", "-")],
    ),
    // drawing.erase: the strokes of the slide's ink layers the path touches are deleted; on the
    // fixture no slide has ink, so nothing is written.
    r("drawing.erase", r##"{"path": [[10, 10], [50, 50]]}"##, "part", &[]),
    r("drawing.erase", r##"{"x": 100, "y": 100, "radius": 10}"##, "part", &[]),
    // arrange.bringToFront: targets (ids, else selection); top-level shapes moved to the top of the
    // slide's list (group members are not in it: nothing moves).
    r("arrange.bringToFront", r##"{"ids": ["$Rect"]}"##, "", &[("$Rect", "-", "*")]),
    r("arrange.bringToFront", r##"{}"##, "part,selection", &[("$Rect", "-", "*")]),
    r("arrange.bringToFront", r##"{"ids": [278], "onSlide": 3}"##, "", &[("$Star", "-", "*"), ("$S3", "-", "*")]),
    r("arrange.bringToFront", r##"{"ids": ["$GA"]}"##, "", &[("$GA", "-", "-")]),
    // arrange.bringForward: each target swapped with the shape above it.
    r("arrange.bringForward", r##"{"ids": ["$Rect"]}"##, "", &[("$Rect", "-", "*"), ("$Oval", "-", "*")]),
    r("arrange.bringForward", r##"{}"##, "part,selection", &[("$Rect", "-", "*"), ("$Oval", "-", "*")]),
    r("arrange.bringForward", r##"{"ids": [263], "onSlide": 2}"##, "", &[("$Rect", "-", "*"), ("$Oval", "-", "*"), ("$S2", "-", "*")]),
    // arrange.sendBackward: each target swapped with the shape below it.
    r("arrange.sendBackward", r##"{"ids": ["$Rect"]}"##, "", &[("$Rect", "-", "*"), ("$Body", "-", "*")]),
    r("arrange.sendBackward", r##"{}"##, "part,selection", &[("$Rect", "-", "*"), ("$Body", "-", "*")]),
    r("arrange.sendBackward", r##"{"ids": [263]}"##, "part", &[("$Rect", "-", "*"), ("$Body", "-", "*")]),
    // arrange.sendToBack: targets moved to the bottom of the slide's list.
    r("arrange.sendToBack", r##"{"ids": ["$Rect"]}"##, "", &[("$Rect", "-", "*")]),
    r("arrange.sendToBack", r##"{}"##, "part,selection", &[("$Rect", "-", "*")]),
    r("arrange.sendToBack", r##"{"ids": [278], "onSlide": 3}"##, "", &[("$Star", "-", "*"), ("$S3", "-", "*")]),
    // arrange.reorder: one top-level shape (by number) moved to stack index `index` (0 = back): the
    // shapes below that index decide where it lands.
    r("arrange.reorder", r##"{"id": "$Rect", "index": 0}"##, "", &[("$Rect", "-", "*")]),
    r("arrange.reorder", r##"{"id": "$Rect", "index": 1}"##, "", &[("$Rect", "-", "*"), ("$Title", "-", "*")]),
    r("arrange.reorder", r##"{"id": 263, "onSlide": 2, "index": 0}"##, "", &[("$Rect", "-", "*"), ("$S2", "-", "*")]),
    r("arrange.reorder", r##"{"id": 263, "index": 0}"##, "part", &[("$Rect", "-", "*")]),
    // arrange.group: targets (ids, else selection; two or more top-level shapes) moved into a new
    // group (frames materialised, placeholder link dropped) where the topmost was, named from the
    // shape count; reroute drops a connector's glue to a grouped shape.
    r(
        "arrange.group",
        r##"{"ids": ["$Rect", "$Oval"]}"##,
        "",
        &[
            ("$Rect", "placeholder,frame", "*"),
            ("$Oval", "placeholder,frame", "*"),
            ("$S2", "~shapeCount", "-"),
            ("$Line", "end,geometry,start,frame", "-"),
        ],
    ),
    rs(
        r##"[["edit.select", {"ids": ["$Text", "$Pic"]}]]"##,
        "arrange.group",
        r##"{}"##,
        "part,selection",
        &[("$Text", "placeholder,frame", "*"), ("$Pic", "placeholder,frame", "*"), ("$S2", "~shapeCount", "-")],
    ),
    r(
        "arrange.group",
        r##"{"ids": ["$Title", "$Text"]}"##,
        "",
        &[
            ("$Title", "placeholder,frame", "*"),
            ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"),
            ("$S2", "layout,~shapeCount", "-"),
            ("$Text", "placeholder,frame", "*"),
        ],
    ),
    r(
        "arrange.group",
        r##"{"ids": [271, 273], "onSlide": 2}"##,
        "",
        &[("$Text", "placeholder,frame", "*"), ("$Pic", "placeholder,frame", "*"), ("$S2", "~shapeCount", "*")],
    ),
    // arrange.ungroup: targets (ids, else selection); each top-level group replaced by its members
    // where it was, their frames mapped through the group's frame and child space; others untouched.
    r("arrange.ungroup", r##"{"ids": ["$Group"]}"##, "", &[("$Group", "children,child,frame", "*"), ("$GA", "frame", "*"), ("$GB", "frame", "*")]),
    rs(
        r##"[["edit.select", {"ids": ["$Group"]}]]"##,
        "arrange.ungroup",
        r##"{}"##,
        "part,selection",
        &[("$Group", "children,child,frame", "*"), ("$GA", "frame", "*"), ("$GB", "frame", "*")],
    ),
    r("arrange.ungroup", r##"{}"##, "part,selection", &[("$Rect", "-", "-")]),
    r(
        "arrange.ungroup",
        r##"{"ids": [268], "onSlide": 2}"##,
        "",
        &[("$Group", "children,child,frame", "*"), ("$GA", "frame", "*"), ("$GB", "frame", "*"), ("$S2", "-", "*")],
    ),
    // arrange.regroup: after an Ungroup in the undo history, arrange.group on the current selection.
    rs(
        r##"[["arrange.ungroup", {"ids": ["$Group"]}], ["edit.select", {"ids": ["$GA", "$GB"]}]]"##,
        "arrange.regroup",
        r##"{}"##,
        "part,selection",
        &[("$GA", "placeholder,frame", "*"), ("$GB", "placeholder,frame", "*"), ("$S2", "~shapeCount", "-")],
    ),
    // arrange.align: targets' slide boxes (through their groups) aligned to the slide (one object,
    // or to: slide) or to the targets' union; edit_shapes writes the moved frames (a group member's
    // back in its group's space, the group refit); a moved end reroutes its connector.
    r(
        "arrange.align",
        r##"{"horizontal": "left", "ids": ["$Rect"]}"##,
        "",
        &[
            ("$Rect", "geometry,frame", "-"),
            ("root", "props.slideSize", "-"),
            ("$Line", "end,geometry,start,frame", "-"),
            ("$Oval", "geometry,frame", "-"),
        ],
    ),
    r(
        "arrange.align",
        r##"{"horizontal": "right"}"##,
        "part,selection",
        &[
            ("$Rect", "geometry,frame", "-"),
            ("root", "props.slideSize", "-"),
            ("$Line", "end,geometry,start,frame", "-"),
            ("$Oval", "geometry,frame", "-"),
        ],
    ),
    r("arrange.align", r##"{"vertical": "top", "ids": ["$Rect", "$Text"]}"##, "", &[("$Rect", "frame", "-"), ("$Text", "frame", "-")]),
    r(
        "arrange.align",
        r##"{"horizontal": "center", "ids": ["$Title"]}"##,
        "",
        &[
            ("$Title", "placeholder,frame", "-"),
            ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"),
            ("$S2", "layout", "-"),
            ("root", "props.slideSize", "-"),
        ],
    ),
    r(
        "arrange.align",
        r##"{"horizontal": "left", "ids": ["$GA"]}"##,
        "",
        &[("$GA", "frame", "-"), ("$Group", "child,frame", "-"), ("$GB", "frame", "-"), ("root", "props.slideSize", "-")],
    ),
    r(
        "arrange.align",
        r##"{"vertical": "bottom", "ids": [278], "onSlide": 3}"##,
        "",
        &[("$Star", "frame", "address"), ("$S3", "-", "*"), ("root", "props.slideSize", "-")],
    ),
    // arrange.distribute: targets' slide boxes spread across the slide (to: slide, or fewer than
    // three) or between the outermost; frames written as arrange.align does.
    r(
        "arrange.distribute",
        r##"{"direction": "horizontal", "ids": ["$Rect", "$Oval"]}"##,
        "",
        &[
            ("$Rect", "geometry,frame", "-"),
            ("$Oval", "geometry,frame", "-"),
            ("root", "props.slideSize", "-"),
            ("$Line", "end,geometry,start,frame", "-"),
        ],
    ),
    r(
        "arrange.distribute",
        r##"{"direction": "vertical", "to": "selection", "ids": ["$Rect", "$Oval", "$Text"]}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Oval", "geometry,frame", "-"), ("$Text", "frame", "-"), ("$Line", "end,geometry,start,frame", "-")],
    ),
    r(
        "arrange.distribute",
        r##"{"direction": "horizontal"}"##,
        "part,selection",
        &[
            ("$Rect", "geometry,frame", "-"),
            ("root", "props.slideSize", "-"),
            ("$Line", "end,geometry,start,frame", "-"),
            ("$Oval", "geometry,frame", "-"),
        ],
    ),
    r(
        "arrange.distribute",
        r##"{"direction": "vertical", "ids": [278], "onSlide": 3}"##,
        "",
        &[("$Star", "frame", "address"), ("$S3", "-", "*"), ("root", "props.slideSize", "-")],
    ),
    // arrange.rotateLeft: shape.rotate by -90 through edit_shapes: each target's rotation changed
    // (placeholder frame materialised; group member through its group, the group refit); a turned
    // end reroutes its connector.
    r(
        "arrange.rotateLeft",
        r##"{"ids": ["$Rect"]}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "arrange.rotateLeft",
        r##"{}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "arrange.rotateLeft",
        r##"{"ids": ["$Title"]}"##,
        "",
        &[("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"), ("$S2", "layout", "-")],
    ),
    r("arrange.rotateLeft", r##"{"ids": ["$GA"]}"##, "", &[("$GA", "frame", "-"), ("$Group", "child,frame", "-"), ("$GB", "frame", "-")]),
    // arrange.rotateRight: shape.rotate by 90, as arrange.rotateLeft.
    r(
        "arrange.rotateRight",
        r##"{"ids": ["$Rect"]}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "arrange.rotateRight",
        r##"{}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r("arrange.rotateRight", r##"{"ids": ["$GA"]}"##, "", &[("$GA", "frame", "-"), ("$Group", "child,frame", "-"), ("$GB", "frame", "-")]),
    r("arrange.rotateRight", r##"{"ids": [278], "onSlide": 3}"##, "", &[("$Star", "frame", "address"), ("$S3", "-", "*")]),
    // arrange.flipHorizontal: shape.flip horizontal: each target's flipH toggled (as rotate).
    r(
        "arrange.flipHorizontal",
        r##"{"ids": ["$Rect"]}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "arrange.flipHorizontal",
        r##"{}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "arrange.flipHorizontal",
        r##"{"ids": ["$Title"]}"##,
        "",
        &[("$Title", "placeholder,frame", "-"), ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"), ("$S2", "layout", "-")],
    ),
    r("arrange.flipHorizontal", r##"{"ids": ["$GA"]}"##, "", &[("$GA", "frame", "-"), ("$Group", "child,frame", "-"), ("$GB", "frame", "-")]),
    // arrange.flipVertical: shape.flip vertical, as arrange.flipHorizontal.
    r(
        "arrange.flipVertical",
        r##"{"ids": ["$Oval"]}"##,
        "",
        &[("$Oval", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Rect", "geometry,frame", "-")],
    ),
    r(
        "arrange.flipVertical",
        r##"{}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r("arrange.flipVertical", r##"{"ids": [271], "onSlide": 2}"##, "", &[("$Text", "frame", "address"), ("$S2", "-", "*")]),
    // arrange.nudge: shape.move by dx, dy through edit_shapes (as rotate: placeholder frame
    // materialised, group member through its group and the group refit, connector rerouted).
    r(
        "arrange.nudge",
        r##"{"dx": 6, "dy": 0, "ids": ["$Rect"]}"##,
        "",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "arrange.nudge",
        r##"{"dx": 0, "dy": 1}"##,
        "part,selection",
        &[("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-"), ("$Oval", "geometry,frame", "-")],
    ),
    r(
        "arrange.nudge",
        r##"{"dx": 6, "dy": 0, "ids": ["$Body"]}"##,
        "",
        &[("$Body", "placeholder,frame", "-"), ("$Layout:Title and Content/Content Placeholder 2", "placeholder,frame", "-"), ("$S2", "layout", "-")],
    ),
    r(
        "arrange.nudge",
        r##"{"dx": 6, "dy": 0, "ids": ["$GB"]}"##,
        "",
        &[("$GB", "frame", "-"), ("$Group", "child,frame", "-"), ("$GA", "frame", "-")],
    ),
    r("arrange.nudge", r##"{"dx": 6, "dy": 0, "ids": [278], "onSlide": 3}"##, "", &[("$Star", "frame", "address"), ("$S3", "-", "*")]),
    // shape.merge: targets (ids, else selection; shapes or pictures, no lines): their outlines
    // (slide frame, geometry) combined; the results copy the first one (every member, text on the
    // first piece), take its place in the stack and replace the targets; reroute unglues $Line.
    r(
        "shape.merge",
        r##"{"operation": "union", "ids": ["$Rect", "$Oval"]}"##,
        "",
        &[("$Rect", "*", "*"), ("$Oval", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-")],
    ),
    rs(
        r##"[["edit.select", {"ids": ["$Oval", "$Rect"]}]]"##,
        "shape.merge",
        r##"{"operation": "subtract"}"##,
        "part,selection",
        &[("$Oval", "*", "*"), ("$Rect", "geometry,frame", "-"), ("$Line", "end,geometry,start,frame", "-")],
    ),
    r("shape.merge", r##"{"operation": "fragment", "ids": ["$Text", "$Pic"]}"##, "", &[("$Text", "*", "*"), ("$Pic", "geometry,frame", "-")]),
    r(
        "shape.merge",
        r##"{"operation": "intersect", "ids": ["$Title", "$Text"]}"##,
        "",
        &[
            ("$Title", "*", "*"),
            ("$Layout:Title and Content/Title 1", "placeholder,frame", "-"),
            ("$S2", "layout", "-"),
            ("$Text", "geometry,frame", "-"),
        ],
    ),
    r(
        "shape.merge",
        r##"{"operation": "combine", "ids": [263, 264], "onSlide": 2}"##,
        "",
        &[("$Rect", "*", "*"), ("$Oval", "geometry,frame", "address"), ("$Line", "end,geometry,start,frame", "-"), ("$S2", "-", "*")],
    ),
];
