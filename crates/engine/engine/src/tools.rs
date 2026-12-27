//! Pointer tools. Gestures arrive in slide coordinates (points) through [`Session::pointer`] from
//! the web editor or the headless executable alike; each finished gesture is one undo step.

use std::sync::Arc;

mod table;

use kition_slide_geom::{Affine, Point, Rect, Vec2, Xfrm};
use kition_slide_model::{Shape, ShapeId, ShapeKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cmd::{self, shape_affine, slide_xfrm_of, xfrm_of};
use crate::{HistoryEntry, Result, Session, TextSel};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PointerKind {
    #[default]
    Down,
    Drag,
    Up,
    Move,
    DoubleClick,
    TripleClick,
    /// A right-click (or Ctrl+click on the Mac): chooses what the context menu is for
    /// ([`Session::context_target`]) and starts nothing.
    Context,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub cmd: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub x: f64,
    pub y: f64,
    pub mods: Mods,
    /// Hit tolerance in points: [`TOL_PX`] screen pixels at the current zoom. The handles' reach
    /// and the rotation handle's place, which are fixed on screen, are measured from it.
    pub tol: f64,
}

/// The screen pixels a pointer event's `tol` stands for: `tol` is this many pixels in points.
pub const TOL_PX: f64 = 4.0;
/// A press this close to a handle's centre (screen pixels) takes the handle: a resize handle, an
/// adjust handle, a line's end (the handles are drawn 9 px across).
pub const HANDLE_REACH_PX: f64 = 7.0;
/// The rotation handle's reach (screen pixels; it is drawn 13 px across).
pub const ROTATE_REACH_PX: f64 = 8.0;
/// The rotation handle's centre sits this far above the middle of the top edge, in screen pixels
/// whatever the zoom (about 18 px).
pub const ROTATE_GAP_PX: f64 = 18.0;
/// The width of the text box a click of the Text Box tool, or a double-click on the empty slide,
/// makes, wrapping its text and one line high until more is typed.
pub const TEXT_BOX_WIDTH_PT: f64 = 320.0;
/// A Text Box tool drag narrower than this (a drag mostly down) makes the clicked box instead.
const NARROWEST_DRAGGED_BOX_PT: f64 = 10.0;
/// Around a selected object's frame, a press this close (screen pixels) that hits nothing else is
/// a press on that object: a handle missed by a little keeps the selection and moves the object,
/// and never clears the selection as a press on the empty slide does.
pub const FRAME_BAND_PX: f64 = 10.0;

/// A press moves its object once the pointer is this far from where it went down (screen pixels;
/// 1–3 px leave it, 4 px move it). Half a pixel under, so a 4 px move is never lost to
/// rounding.
pub const DRAG_START_PX: f64 = 3.5;
/// Free rotation lands on whole degrees, Shift on multiples of this.
pub const ROTATE_STEP_DEG: f64 = 15.0;
/// Gaps narrower than this (points) are no spacing to repeat.
const MIN_GAP_PT: f64 = 1.0;

/// Points per screen pixel, from a pointer event's tolerance.
pub fn px_of(tol: f64) -> f64 {
    if tol.is_finite() && tol > 0.0 { tol / TOL_PX } else { 1.0 }
}

/// Where a selected frame's handles are, at `px` points per screen pixel: the 8 resize handles
/// (NW, N, NE, E, SE, S, SW, W) on the frame, and the rotation handle [`ROTATE_GAP_PX`] above the
/// middle of its top edge, in its rotated (and flipped) frame. The one place both the hit test and
/// the handles drawn on the canvas take them from.
pub fn handles(x: &Xfrm, px: f64) -> ([Point; 8], Point) {
    let (pts, _) = box_handles(x);
    let up = if x.flip_v { 1.0 } else { -1.0 };
    let gap = ROTATE_GAP_PX * if px.is_finite() && px > 0.0 { px } else { 1.0 };
    let rot = Affine::translate(Vec2::new(x.x + x.width / 2.0, x.y + x.height / 2.0))
        * Affine::rotate(x.rotation.to_radians())
        * Point::new(0.0, up * (x.height / 2.0 + gap));
    (pts, rot)
}

/// What the pointer would do where it is, for its shape on screen ([`Session::pointing`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Pointing {
    /// Nothing under the pointer (a press clears the selection and starts a marquee).
    Default,
    /// An object a press selects and a drag moves.
    Move,
    /// Text a press puts the caret in (or text being selected).
    Text,
    /// A resize handle: `angle` is the direction it pulls on screen, in degrees from 0 (→) to
    /// 180, after the object's rotation and flips.
    Resize {
        angle: f64,
    },
    Rotate,
    /// A shape's adjust handle.
    Adjust,
    /// A line's end.
    LineEnd,
    /// A table's grid line between columns (`vertical`) or rows.
    Divider {
        vertical: bool,
    },
    /// A drawing tool: a press starts a shape, a line or a stroke.
    Draw,
    /// The text box tool.
    TextTool,
    /// Format Painter or Animation Painter is loaded: a press paints.
    Copy,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ToolKind {
    #[default]
    Select,
    /// Draw a preset shape.
    Shape {
        preset: String,
    },
    TextBox,
    /// Ink: pen (`pen`, `highlighter`) or `eraser`.
    Ink {
        mode: String,
        color: kition_slide_color::Rgba,
        width: f64,
    },
}

/// What a point hits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Hit {
    /// Resize handle 0..8: NW, N, NE, E, SE, S, SW, W.
    Resize {
        id: ShapeId,
        handle: u8,
    },
    Rotate {
        id: ShapeId,
    },
    Adjust {
        id: ShapeId,
        index: usize,
    },
    /// Line end 0/1 of a line-like shape.
    LineEnd {
        id: ShapeId,
        end: u8,
    },
    Shape {
        id: ShapeId,
        text: bool,
    },
    /// An interior grid line of a table: the line before column (or row) `index`.
    TableDivider {
        id: ShapeId,
        vertical: bool,
        index: usize,
    },
}

#[derive(Clone, Debug)]
enum Drag {
    Move {
        ids: Vec<ShapeId>,
        start: Point,
        origs: Vec<(ShapeId, Xfrm)>,
        moved: bool,
        /// Alt at the press: the drag moves a copy, made when the pointer first moves.
        duplicate: bool,
        /// The drag moves a copy (Alt at the press): it lands where the pointer puts it, with no
        /// grid or guide pulling it.
        copy: bool,
        enter_text: Option<(ShapeId, Point)>,
        /// A press on a member of the group selected alone: a click (no drag) selects that
        /// member; a drag moves the group.
        pick: Option<ShapeId>,
    },
    /// A resize handle of `id` (its frame `orig` on the slide when the press came), and the other
    /// selected objects (`others`), which scale by the same ratio about their own opposite handle.
    Resize {
        id: ShapeId,
        handle: u8,
        orig: Xfrm,
        start: Point,
        others: Vec<(ShapeId, Xfrm)>,
    },
    LineEnd {
        id: ShapeId,
        end: u8,
        orig: Xfrm,
    },
    Rotate {
        ids: Vec<ShapeId>,
        center: Point,
        start: f64,
        origs: Vec<(ShapeId, Xfrm)>,
    },
    Adjust {
        id: ShapeId,
        index: usize,
        orig: Xfrm,
    },
    Marquee {
        start: Point,
        add: bool,
    },
    Create {
        start: Point,
    },
    TextSelect {
        shape: ShapeId,
    },
    Cells {
        shape: ShapeId,
        anchor: (usize, usize),
    },
    /// A table grid line, from the column widths and drawn row heights when the drag began.
    Divider {
        id: ShapeId,
        vertical: bool,
        index: usize,
        start: Point,
        cols: Vec<f64>,
        rows: Vec<f64>,
    },
    Ink {
        points: Vec<(f64, f64, f32)>,
    },
    /// The eraser's sweep: what it touches is erased on release, as one step.
    Erase {
        gesture: kition_office_core::ink::EraserGesture,
    },
    /// Freeform drawing (`freeform` polygon, `curve`, `scribble`): placed points; `pressed` while
    /// the button is down (dragging adds scribbled points).
    Freeform {
        mode: String,
        points: Vec<Point>,
        pressed: bool,
    },
}

impl Drag {
    /// Whether the drag only selects (words, cells, a marquee): all a person who may only comment
    /// drags.
    fn only_selects(&self) -> bool {
        matches!(self, Drag::Marquee { .. } | Drag::TextSelect { .. } | Drag::Cells { .. })
    }
}

/// Shape-gallery names that draw a freeform path instead of a preset.
pub const FREEFORM_TOOLS: [(&str, &str); 3] = [("curve", "Curve"), ("freeform", "Freeform: Shape"), ("scribble", "Freeform: Scribble")];

pub fn is_freeform_tool(name: &str) -> bool {
    FREEFORM_TOOLS.iter().any(|f| f.0 == name)
}

/// A snapping guide line to draw (slide coordinates): vertical (x) or horizontal (y).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Guide {
    pub vertical: bool,
    pub pos: f64,
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ToolState {
    pub kind: ToolKind,
    /// Keep the tool after one use: lock drawing mode (the shape gallery's context
    /// menu), until Escape or another tool. Choosing a tool ([`Session::set_tool`]) clears it.
    pub sticky: bool,
    drag: Option<Drag>,
    pub marquee: Option<Rect>,
    pub preview: Option<Xfrm>,
    pub guides: Vec<Guide>,
    pub hover: Option<Hit>,
    pub ink_preview: Vec<(f64, f64, f32)>,
    /// Connection sites to show (slide coordinates) while drawing or dragging a line end, and the
    /// site the end would glue to.
    pub sites: Vec<Point>,
    pub glue: Option<Point>,
    /// Freeform being drawn: points so far (plus the rubber-band point), smoothed, and whether
    /// the pointer is over the start (closing the shape).
    pub path_preview: Vec<Point>,
    pub path_smooth: bool,
    pub path_closing: bool,
    /// The text box the Text Box tool just made, until something is typed in it or it is left
    /// ([`Session::drop_left_box`]).
    made_box: Option<ShapeId>,
    fresh_box: Option<FreshBox>,
}

/// A text box the Text Box tool made, as the document was right after: left without
/// anything typed in it, it goes as if it had never been made.
#[derive(Clone, Debug)]
struct FreshBox {
    uid: u64,
    id: ShapeId,
    doc: Arc<kition_slide_model::SlideFile>,
    pushed: u64,
}

impl ToolState {
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// A freeform path is being drawn (Enter/Escape/double-click finish it).
    pub fn drawing_freeform(&self) -> bool {
        matches!(self.drag, Some(Drag::Freeform { .. }))
    }
}

/// Handle positions (8 resize + rotate) and resizing come from the shared drawing code.
pub use kition_office_core::edit::{box_handles, resize_box};

impl Session {
    pub fn set_tool(&mut self, kind: ToolKind) {
        self.tool.kind = kind;
        self.tool.sticky = false;
        self.tool.drag = None;
        self.tool.preview = None;
        self.tool.marquee = None;
    }

    /// What's under `p` on the current slide: a selected object's handles first (the nearest
    /// within reach; a locked object's handles take nothing), then the objects, topmost first,
    /// then the band around a selected frame. A group is one object until one of its members is
    /// selected: then a press inside it finds its member under the pointer (a member
    /// that is a group is one object again until one of its own members is selected).
    pub fn hit_test(&self, p: Point, tol: f64) -> Option<Hit> {
        let st = self.active()?;
        let px = px_of(tol);
        let reach = HANDLE_REACH_PX * px;
        // Handles of selected shapes first.
        if st.selection.text.is_none() || st.selection.shapes.len() == 1 {
            for id in st.selection.shapes.iter().rev() {
                let Some(sh) = st.shape(*id) else { continue };
                if sh.locked {
                    continue;
                }
                let x = slide_xfrm_of(&st.doc, &st.selection, sh);
                if sh.is_line() {
                    let a = x.affine();
                    let ends = [(0u8, a * Point::new(0.0, 0.0)), (1u8, a * Point::new(x.width, x.height))];
                    if let Some((end, _)) = nearest(ends.iter().map(|(end, q)| (*end, (*q - p).hypot())), reach) {
                        return Some(Hit::LineEnd { id: *id, end });
                    }
                    continue;
                }
                let own = xfrm_of(&st.doc, &st.selection, sh);
                let geo = kition_slide_render::shape_geometry(sh, own.width, own.height);
                let a = shape_affine(st, sh);
                if let Some((index, _)) = nearest(geo.handles.iter().map(|hd| (hd.index, (a * hd.pos - p).hypot())), reach) {
                    return Some(Hit::Adjust { id: *id, index });
                }
                let (pts, rot) = handles(&x, px);
                if (rot - p).hypot() <= ROTATE_REACH_PX * px && st.selection.text.is_none() {
                    return Some(Hit::Rotate { id: *id });
                }
                if let Some((handle, _)) = nearest(pts.iter().enumerate().map(|(i, q)| (i as u8, (*q - p).hypot())), reach) {
                    return Some(Hit::Resize { id: *id, handle });
                }
            }
        }
        // Shapes, topmost first; into a group whose member is selected.
        for sh in st.shapes().iter().rev() {
            if sh.hidden || sh.locked {
                continue;
            }
            let x = xfrm_of(&st.doc, &st.selection, sh);
            if let Some(h) = hit_shape(st, sh, x, Affine::IDENTITY, p, tol) {
                return Some(member_hit(st, sh, x, Affine::IDENTITY, p, tol, 0).unwrap_or(h));
            }
        }
        // Just outside a selected object's frame: that object, not the empty slide.
        let band = FRAME_BAND_PX * px;
        for id in st.selection.shapes.iter().rev() {
            let Some(sh) = st.shape(*id) else { continue };
            if sh.is_line() || sh.hidden || sh.locked {
                continue;
            }
            let x = slide_xfrm_of(&st.doc, &st.selection, sh);
            let local = x.affine().inverse() * p;
            if local.x >= -band && local.y >= -band && local.x <= x.width + band && local.y <= x.height + band {
                return Some(Hit::Shape { id: *id, text: false });
            }
        }
        None
    }

    /// The group directly holding every selected object, when they are members of one group: what
    /// Escape goes back to.
    pub fn group_of_selection(&self) -> Option<ShapeId> {
        let st = self.active()?;
        let mut parents = st.selection.shapes.iter().map(|id| cmd::groups_holding(st.shapes(), *id).last().copied());
        let first = parents.next()??;
        parents.all(|p| p == Some(first)).then_some(first)
    }

    /// The member of group `id` under `p` (its topmost one), whatever is selected: what a click on
    /// a selected group selects.
    pub fn member_at(&self, id: ShapeId, p: Point, tol: f64) -> Option<ShapeId> {
        let st = self.active()?;
        let group = st.shape(id)?;
        let (gx, space) = drawn_frame(st, group);
        member_frames(st, group, gx, space)
            .into_iter()
            .rev()
            .filter(|(c, ..)| !c.hidden && !c.locked)
            .find(|(c, cx, sp)| hit_shape(st, c, *cx, *sp, p, tol).is_some())
            .map(|(c, ..)| c.id)
    }

    /// What a press at `p` (the pointer's last place on the slide, if it is on it) would do, for
    /// the pointer's shape: a gesture under way keeps its own; a loaded painter paints; a drawing
    /// tool draws; otherwise what [`Session::hit_test`] finds there. Text is only where a press
    /// puts the caret: the text being edited, a text box or placeholder, a table's cells, and the
    /// lines of a selected shape's text (not a shape without text).
    pub fn pointing(&self, p: Option<Point>, tol: f64) -> Pointing {
        let Some(st) = self.active() else { return Pointing::Default };
        if let Some(drag) = &self.tool.drag {
            return match drag {
                Drag::Move { moved: true, .. } => Pointing::Move,
                Drag::Resize { id, handle, .. } => {
                    st.shape(*id).map_or(Pointing::Default, |sh| resize_pointing(&slide_xfrm_of(&st.doc, &st.selection, sh), *handle))
                }
                Drag::Rotate { .. } => Pointing::Rotate,
                Drag::Adjust { .. } => Pointing::Adjust,
                Drag::LineEnd { .. } => Pointing::LineEnd,
                Drag::TextSelect { .. } => Pointing::Text,
                Drag::Divider { vertical, .. } => Pointing::Divider { vertical: *vertical },
                Drag::Create { .. } | Drag::Ink { .. } | Drag::Erase { .. } | Drag::Freeform { .. } => Pointing::Draw,
                Drag::Move { .. } | Drag::Marquee { .. } | Drag::Cells { .. } => self.pointing_at(p, tol),
            };
        }
        match &self.tool.kind {
            ToolKind::Select => {}
            ToolKind::TextBox => return Pointing::TextTool,
            ToolKind::Shape { .. } | ToolKind::Ink { .. } => return Pointing::Draw,
        }
        if self.painter.is_some() || self.anim_painter.is_some() {
            return Pointing::Copy;
        }
        self.pointing_at(p, tol)
    }

    fn pointing_at(&self, p: Option<Point>, tol: f64) -> Pointing {
        let Some(st) = self.active() else { return Pointing::Default };
        let Some(p) = p.filter(|p| p.x.is_finite() && p.y.is_finite()) else { return Pointing::Default };
        if matches!(self.tool.kind, ToolKind::Select)
            && let Some(Hit::TableDivider { vertical, .. }) = self.table_divider_hit(p, tol)
        {
            return Pointing::Divider { vertical };
        }
        let hit = self.hit_test(p, tol);
        match hit {
            Some(Hit::Resize { id, handle }) => {
                st.shape(id).map_or(Pointing::Default, |sh| resize_pointing(&slide_xfrm_of(&st.doc, &st.selection, sh), handle))
            }
            Some(Hit::Rotate { .. }) => Pointing::Rotate,
            Some(Hit::Adjust { .. }) => Pointing::Adjust,
            Some(Hit::LineEnd { .. }) => Pointing::LineEnd,
            Some(Hit::TableDivider { vertical, .. }) => Pointing::Divider { vertical },
            Some(Hit::Shape { id, .. }) => {
                // The table cell being edited takes the caret anywhere in it.
                if let Some(t) = &st.selection.text
                    && !t.notes
                    && t.shape == id
                    && let Some(cell) = t.cell
                    && table::hit_cell(st, id, p) == Some(cell)
                {
                    return Pointing::Text;
                }
                let Some(sh) = st.shape(id) else { return Pointing::Default };
                if matches!(sh.kind, ShapeKind::Table(_)) {
                    let x = xfrm_of(&st.doc, &st.selection, sh);
                    let local = x.affine().inverse() * p;
                    let within = local.x >= tol && local.y >= tol && local.x <= x.width - tol && local.y <= x.height - tol;
                    // A press in a cell edits it; the frame moves the table.
                    return if within && table::hit_cell(st, id, p).is_some() { Pointing::Text } else { Pointing::Move };
                }
                if text_press(st, id, p, tol) && !in_several(st, id) { Pointing::Text } else { Pointing::Move }
            }
            None => Pointing::Default,
        }
    }

    /// Whether the pointer at `p` is the text cursor: a press there places the caret, or text is
    /// being selected ([`Session::pointing`]).
    pub fn over_text(&self, p: Point, tol: f64) -> bool {
        self.pointing(Some(p), tol) == Pointing::Text
    }

    /// Feed a pointer event to the active tool. Returns what happened (for agents). What it
    /// changed is written to the document's KDM state (a gesture's when it ends: one step).
    pub fn pointer(&mut self, ev: PointerEvent) -> Result<Value> {
        // A press (a click that puts the caret anywhere, even where it was) ends a run of typing
        // or nudges.
        if !matches!(ev.kind, PointerKind::Move | PointerKind::Drag | PointerKind::Up) {
            self.end_run();
        }
        let r = self.pointer_event(ev);
        self.sync_all_kdm();
        if let Some(id) = self.tool.made_box.take()
            && let Some(st) = self.active()
        {
            self.tool.fresh_box = Some(FreshBox { uid: st.uid, id, doc: st.doc.clone(), pushed: st.history.pushed });
        }
        self.drop_left_box();
        r
    }

    /// The text box the Text Box tool made goes when the person leaves it with nothing typed in it:
    /// it is taken back as an undo would, and leaves no step to redo,
    /// while the selection stays where the person put it. One typed in, or changed since in any
    /// other way, stays.
    pub(crate) fn drop_left_box(&mut self) {
        let Some(fresh) = self.tool.fresh_box.take() else { return };
        let Some(st) = self.active() else { return };
        if st.uid == fresh.uid && st.selection.text.as_ref().is_some_and(|t| t.shape == fresh.id && !t.notes) {
            self.tool.fresh_box = Some(fresh);
            return;
        }
        let untouched = st.uid == fresh.uid
            && Arc::ptr_eq(&st.doc, &fresh.doc)
            && st.history.pushed == fresh.pushed
            && st.interaction.is_none()
            && st.history.undo.last().is_some_and(|e| !e.agent);
        if !untouched || self.acts_as_agent() {
            return;
        }
        let selection = st.selection.clone();
        if self.execute("edit.undo", &json!({"scope": "person"})).is_err() {
            return;
        }
        if let Some(st) = self.active_mut() {
            if let Some(i) = st.history.redo.iter().rposition(|e| !e.agent) {
                st.history.redo.remove(i);
            }
            st.selection = selection;
            crate::clamp_selection(st);
            st.revision += 1;
        }
    }

    fn pointer_event(&mut self, ev: PointerEvent) -> Result<Value> {
        let tol = if ev.tol > 0.0 { ev.tol } else { 4.0 };
        let p = Point::new(ev.x, ev.y);
        if !(p.x.is_finite() && p.y.is_finite()) {
            return Ok(Value::Null);
        }
        // A person who may only comment selects (shapes, words, cells, a marquee) and changes
        // nothing: a drag that would move, size, turn or draw does nothing for them.
        if self.comment_only.is_some() && matches!(ev.kind, PointerKind::Drag) && !self.tool.drag.as_ref().is_some_and(Drag::only_selects) {
            return Ok(Value::Null);
        }
        match ev.kind {
            PointerKind::Move => {
                if let Some(Drag::Freeform { points, mode, .. }) = &self.tool.drag {
                    let closing = points.len() > 2 && points.first().is_some_and(|s| (*s - p).hypot() <= tol * 2.0);
                    let mut v = points.clone();
                    v.push(p);
                    self.tool.path_preview = v;
                    self.tool.path_smooth = mode == "curve";
                    self.tool.path_closing = closing;
                    return Ok(Value::Null);
                }
                let hit = self.hit_test(p, tol);
                self.tool.hover = match hit {
                    Some(Hit::Shape { .. }) if matches!(self.tool.kind, ToolKind::Select) => self.table_divider_hit(p, tol).or(hit),
                    hit => hit,
                };
                let line_tool = matches!(&self.tool.kind, ToolKind::Shape { preset } if kition_slide_geom::preset::is_line_like(preset));
                if line_tool {
                    self.update_sites(p, tol, None);
                } else {
                    self.tool.sites.clear();
                    self.tool.glue = None;
                }
                Ok(Value::Null)
            }
            PointerKind::Down => self.down(p, ev.mods, tol),
            PointerKind::Drag => self.drag(p, ev.mods, tol),
            PointerKind::Up => self.up(p, ev.mods),
            PointerKind::DoubleClick => self.double_click(p, tol),
            PointerKind::TripleClick => {
                if self.active().is_some_and(|d| d.selection.text.is_some()) {
                    self.execute("text.selectParagraph", &json!({}))
                } else {
                    Ok(Value::Null)
                }
            }
            PointerKind::Context => self.context_press(p, tol),
        }
    }

    /// A right-click: settles what the context menu is for, as a
    /// press would choose it, without starting a gesture, entering text or leaving an undo step.
    /// In the text being edited (its frame, and a little around it) the caret and the selected
    /// characters stay; in the cells selected in a table they stay selected; on a selected object,
    /// its handles or the band along its frame the selection stays, several objects too; in a
    /// table's cells the caret goes into the cell pressed; on another object that one alone is
    /// selected; on the empty slide nothing is. With a tool other than Select, or a gesture under
    /// way, nothing changes. Answers [`Session::context_target`].
    fn context_press(&mut self, p: Point, tol: f64) -> Result<Value> {
        if matches!(self.tool.kind, ToolKind::Select) && self.tool.drag.is_none() {
            self.context_select(p, tol)?;
        }
        Ok(self.context_target())
    }

    fn context_select(&mut self, p: Point, tol: f64) -> Result<()> {
        let st = self.doc()?;
        if let Some(t) = st.selection.text.as_ref().filter(|t| !t.notes) {
            let keep = match t.cell {
                Some(cell) => table::hit_cell(st, t.shape, p).and_then(|(r, c)| table_owner(st, t.shape, r, c)) == Some(cell),
                None => st.shape(t.shape).is_some_and(|sh| {
                    let x = xfrm_of(&st.doc, &st.selection, sh);
                    let local = shape_affine(st, sh).inverse() * p;
                    local.x >= -tol && local.y >= -tol && local.x <= x.width + tol && local.y <= x.height + tol
                }),
            };
            if keep {
                return Ok(());
            }
        }
        if let Some((id, ..)) = st.selection.cells
            && let Some(cell) = table::hit_cell(st, id, p)
            && let Some((from, to)) = cmd::table::selected_range(st, id)
            && (from.0..=to.0).contains(&cell.0)
            && (from.1..=to.1).contains(&cell.1)
        {
            return Ok(());
        }
        match self.hit_test(p, tol) {
            // Handles are a selected object's.
            Some(Hit::Resize { .. } | Hit::Rotate { .. } | Hit::Adjust { .. } | Hit::LineEnd { .. }) => Ok(()),
            Some(Hit::Shape { id, .. } | Hit::TableDivider { id, .. }) => {
                let st = self.doc()?;
                if let Some(cell) = context_cell(st, id, p, tol) {
                    self.execute("text.edit", &json!({"id": id, "cell": [cell.0, cell.1]}))?;
                    let st = self.doc()?;
                    let pos = st.shape(id).map(|sh| text_pos(st, sh, p)).unwrap_or((0, 0));
                    self.execute("text.select", &json!({"anchor": pos, "caret": pos}))?;
                    return Ok(());
                }
                if st.selection.text.is_none() && st.selection.cells.is_none() && st.selection.shapes.contains(&id) {
                    return Ok(());
                }
                self.select(|_, sel| {
                    sel.shapes = vec![id];
                    sel.text = None;
                    sel.cells = None;
                })
            }
            None => self.select(|_, sel| {
                sel.shapes.clear();
                sel.text = None;
                sel.cells = None;
            }),
        }
    }

    /// What a context menu is for now: `menu` is `text` while text on the slide is
    /// edited, `cell` while a table's cell is edited or its cells are selected, `objects` with
    /// objects selected, `slide` with nothing; `ids` and `kinds` are the selected objects'.
    pub fn context_target(&self) -> Value {
        let Some(st) = self.active() else { return json!({"menu": "slide", "ids": [], "kinds": []}) };
        let menu = match st.selection.text.as_ref().filter(|t| !t.notes) {
            Some(t) if t.cell.is_some() => "cell",
            Some(_) => "text",
            None if st.selection.cells.is_some() => "cell",
            None if !st.selection.shapes.is_empty() => "objects",
            None => "slide",
        };
        let ids: Vec<u32> = st.selection.shapes.iter().map(|id| id.0).collect();
        let kinds: Vec<&str> = st.selected_shapes().iter().map(|sh| sh.kind_name()).collect();
        json!({"menu": menu, "ids": ids, "kinds": kinds})
    }

    fn begin(&mut self, label: &str) {
        let origin = self.origin();
        if let Some(st) = self.active_mut()
            && st.interaction.is_none()
        {
            st.interaction = Some(crate::Interaction {
                id: crate::next_edit(),
                label: label.into(),
                doc: st.doc.clone(),
                selection: st.selection.clone(),
                origin,
                followed: false,
            });
        }
    }

    /// Ends a gesture where it is (a merged draft or a restored version takes the document): what
    /// it changed so far is its one undo step, and its later pointer events do nothing.
    pub(crate) fn end_gesture(&mut self) {
        if self.active().is_none_or(|st| st.interaction.is_none()) {
            return;
        }
        self.tool.drag = None;
        self.tool.preview = None;
        self.tool.marquee = None;
        self.tool.guides.clear();
        self.tool.sites.clear();
        self.tool.glue = None;
        self.tool.ink_preview.clear();
        self.commit();
    }

    /// Escape mid-gesture: drop the drag and put back what its live preview changed (no undo
    /// step); what someone else changed meanwhile stays. Returns whether a gesture was under way.
    pub fn cancel_gesture(&mut self) -> bool {
        if self.tool.drag.is_none() || self.tool.drawing_freeform() {
            return false;
        }
        self.tool.drag = None;
        self.tool.preview = None;
        self.tool.marquee = None;
        self.tool.guides.clear();
        self.tool.sites.clear();
        self.tool.glue = None;
        self.tool.ink_preview.clear();
        if let Some(st) = self.active_mut()
            && let Some(i) = st.interaction.take()
        {
            st.cancel_interaction(i);
        }
        true
    }

    fn commit(&mut self) {
        if let Some(st) = self.active_mut()
            && let Some(i) = st.interaction.take()
            && !Arc::ptr_eq(&i.doc, &st.doc)
            && !(i.followed && st.only_followed(&i))
        {
            crate::push_undo(
                st,
                HistoryEntry { label: i.label, doc: i.doc, selection: i.selection, id: i.id, number: 0, steps: 0, idle: false, agent: false },
            );
        }
    }

    fn down(&mut self, p: Point, mods: Mods, tol: f64) -> Result<Value> {
        if let Some(Drag::Freeform { mode, mut points, .. }) = self.tool.drag.clone() {
            // Next click of a freeform: close on the start point, else add a vertex.
            if points.len() > 2 && points.first().is_some_and(|s| (*s - p).hypot() <= tol * 2.0) {
                self.tool.drag = Some(Drag::Freeform { mode, points, pressed: false });
                return self.finish_freeform(true);
            }
            points.push(p);
            self.tool.path_preview = points.clone();
            self.tool.drag = Some(Drag::Freeform { mode, points, pressed: true });
            return Ok(Value::Null);
        }
        match self.tool.kind.clone() {
            ToolKind::Shape { preset } if is_freeform_tool(&preset) => {
                self.tool.drag = Some(Drag::Freeform { mode: preset.clone(), points: vec![p], pressed: true });
                self.tool.path_preview = vec![p];
                self.tool.path_smooth = preset == "curve";
                self.tool.path_closing = false;
                return Ok(Value::Null);
            }
            ToolKind::Shape { .. } | ToolKind::TextBox => {
                self.tool.drag = Some(Drag::Create { start: p });
                self.tool.preview = Some(Xfrm::new(p.x, p.y, 0.0, 0.0));
                return Ok(Value::Null);
            }
            ToolKind::Ink { mode, .. } => {
                if mode == "eraser" {
                    self.tool.drag = Some(Drag::Erase {
                        gesture: kition_office_core::ink::EraserGesture::start(p, (tol * 2.0).max(crate::cmd::ink::ERASER_RADIUS)),
                    });
                    self.tool.path_preview = vec![p];
                    return Ok(Value::Null);
                }
                self.tool.drag = Some(Drag::Ink { points: vec![(p.x, p.y, 0.5)] });
                self.tool.ink_preview = vec![(p.x, p.y, 0.5)];
                return Ok(Value::Null);
            }
            ToolKind::Select => {}
        }
        if self.table_down(p, mods, tol)? {
            return Ok(Value::Null);
        }
        let st = self.doc()?;
        // A press on the text being edited moves the caret / starts a text selection; on the band
        // along its frame it takes the object, which a drag moves.
        if let Some(t) = st.selection.text.clone()
            && !t.notes
            && t.cell.is_none()
            && let Some(sh) = st.shape(t.shape)
            && text_press(st, t.shape, p, tol)
            && !matches!(self.hit_test(p, tol), Some(Hit::Resize { .. } | Hit::Rotate { .. } | Hit::Adjust { .. }))
        {
            let pos = text_pos(st, sh, p);
            let shift = mods.shift;
            self.select(|_, sel| {
                if let Some(tt) = sel.text.as_mut() {
                    tt.caret = pos;
                    if !shift {
                        tt.anchor = pos;
                    }
                }
            })?;
            self.tool.drag = Some(Drag::TextSelect { shape: t.shape });
            return Ok(json!({"caret": [pos.0, pos.1]}));
        }
        let hit = self.hit_test(p, tol);
        let st = self.doc()?;
        match hit {
            Some(Hit::Resize { id, handle }) => {
                let orig = st.shape(id).map(|s| slide_xfrm_of(&st.doc, &st.selection, s)).unwrap_or_default();
                // Several selected: the others scale with it, the locked ones stay.
                let others: Vec<(ShapeId, Xfrm)> = if st.selection.shapes.contains(&id) && st.selection.text.is_none() {
                    st.selection
                        .shapes
                        .iter()
                        .filter(|o| **o != id)
                        .filter_map(|o| st.shape(*o))
                        .filter(|o| !o.locked)
                        .map(|o| (o.id, slide_xfrm_of(&st.doc, &st.selection, o)))
                        .collect()
                } else {
                    vec![]
                };
                self.begin("Size");
                self.tool.drag = Some(Drag::Resize { id, handle, orig, start: p, others });
            }
            Some(Hit::LineEnd { id, end }) => {
                let orig = st.shape(id).map(|s| slide_xfrm_of(&st.doc, &st.selection, s)).unwrap_or_default();
                self.begin("Size");
                self.tool.drag = Some(Drag::LineEnd { id, end, orig });
            }
            Some(Hit::Rotate { id }) => {
                let ids: Vec<ShapeId> = if st.selection.shapes.contains(&id) { st.selection.shapes.clone() } else { vec![id] };
                let origs: Vec<(ShapeId, Xfrm)> =
                    ids.iter().filter_map(|i| st.shape(*i).filter(|s| !s.locked).map(|s| (*i, slide_xfrm_of(&st.doc, &st.selection, s)))).collect();
                let center = st.shape(id).map(|s| slide_xfrm_of(&st.doc, &st.selection, s).center()).unwrap_or(p);
                let start = (p.y - center.y).atan2(p.x - center.x);
                self.begin("Rotate");
                self.tool.drag = Some(Drag::Rotate { ids, center, start, origs });
            }
            Some(Hit::Adjust { id, index }) => {
                let orig = st.shape(id).map(|s| xfrm_of(&st.doc, &st.selection, s)).unwrap_or_default();
                self.begin("Adjust Shape");
                self.tool.drag = Some(Drag::Adjust { id, index, orig });
            }
            Some(Hit::Shape { id, .. }) => {
                let selected = st.selection.shapes.contains(&id);
                let toggle = mods.shift || mods.cmd;
                // A press on a shape's text puts the caret there at once, selected or not, and a
                // drag from it selects text; anywhere else on the shape it takes
                // the object. One of several selected shapes moves with the others: a click
                // without a drag on its text puts the caret there.
                let painting = self.painter.is_some() || self.anim_painter.is_some();
                let on_text = !toggle && !painting && text_press(st, id, p, tol);
                if on_text
                    && !in_several(st, id)
                    && let Some(sh) = st.shape(id)
                {
                    let pos = text_pos(st, sh, p);
                    self.execute("text.edit", &json!({"id": id, "at": [pos.0, pos.1]}))?;
                    self.tool.drag = Some(Drag::TextSelect { shape: id });
                    return Ok(json!({"caret": [pos.0, pos.1], "editing": id}));
                }
                let ids: Vec<ShapeId> = if toggle {
                    let mut v = st.selection.shapes.clone();
                    if selected {
                        v.retain(|x| *x != id);
                    } else {
                        v.push(id);
                    }
                    v
                } else if selected {
                    st.selection.shapes.clone()
                } else {
                    vec![id]
                };
                // A click on a member of the group selected alone selects that member; a drag
                // moves the whole group.
                let pick = (!toggle && !painting && selected && st.selection.shapes.len() == 1).then(|| self.member_at(id, p, tol)).flatten();
                let origs: Vec<(ShapeId, Xfrm)> =
                    ids.iter().filter_map(|i| st.shape(*i).filter(|s| !s.locked).map(|s| (*i, slide_xfrm_of(&st.doc, &st.selection, s)))).collect();
                let enter_text = on_text.then_some((id, p));
                let ids2 = ids.clone();
                self.select(|_, sel| {
                    sel.shapes = ids2;
                    sel.text = None;
                    sel.cells = None;
                })?;
                self.tool.drag = Some(Drag::Move { ids, start: p, origs, moved: false, duplicate: mods.alt, copy: mods.alt, enter_text, pick });
                // Format Painter applies on click.
                if self.painter.is_some() && !toggle {
                    let _ = self.execute("format.painterApply", &json!({"ids": [id]}));
                }
                // Animation Painter applies on click.
                if self.anim_painter.is_some() && !toggle {
                    let _ = self.execute("animation.painterApply", &json!({"ids": [id]}));
                }
            }
            // `hit_test` reports shapes; grid lines are found (and dragged) by `table_down`.
            Some(Hit::TableDivider { .. }) => {}
            None => {
                let add = mods.shift || mods.cmd;
                self.select(|_, sel| {
                    sel.text = None;
                    sel.cells = None;
                    if !add {
                        sel.shapes.clear();
                    }
                })?;
                self.tool.drag = Some(Drag::Marquee { start: p, add });
                self.tool.marquee = Some(Rect::from_points(p, p));
            }
        }
        Ok(json!({"hit": serde_json::to_value(&hit).unwrap_or_default()}))
    }

    fn drag(&mut self, p: Point, mods: Mods, tol: f64) -> Result<Value> {
        let Some(drag) = self.tool.drag.clone() else { return Ok(Value::Null) };
        match drag {
            Drag::Move { ids, start, origs, moved, duplicate, copy, enter_text, pick } => {
                let mut d = p - start;
                if !moved && d.hypot() < DRAG_START_PX * px_of(tol) {
                    return Ok(Value::Null);
                }
                if !moved {
                    self.begin(if duplicate { "Duplicate" } else { "Move" });
                    if duplicate {
                        // Alt-drag: drag a copy, leave the original.
                        self.execute_dup_in_place(&ids)?;
                    }
                }
                let ids_now = if duplicate { self.doc()?.selection.shapes.clone() } else { ids.clone() };
                // Shift keeps the move on one axis: the snap does not pull it off it either.
                let lock = mods.shift.then_some(d.x.abs() > d.y.abs());
                match lock {
                    Some(true) => d.y = 0.0,
                    Some(false) => d.x = 0.0,
                    None => {}
                }
                // Smart guides on the moved group's bounds.
                let bounds = origs.iter().map(|(_, x)| x.bounds()).reduce(|a, b| a.union(b)).unwrap_or_default();
                let moved_b = bounds + d;
                // Cmd is a plain move that snaps as ever; a copy follows the pointer.
                let (mut snap, [across_guides, down_guides]) = self.snap_rect(moved_b, &ids_now, tol * 1.5, !copy);
                match lock {
                    Some(true) => snap.y = 0.0,
                    Some(false) => snap.x = 0.0,
                    None => {}
                }
                d += snap;
                self.tool.guides = match lock {
                    Some(true) => across_guides,
                    Some(false) => down_guides,
                    None => across_guides.into_iter().chain(down_guides).collect(),
                };
                let origs2: Vec<(ShapeId, Xfrm)> =
                    if duplicate { ids_now.iter().copied().zip(origs.iter().map(|o| o.1)).collect() } else { origs.clone() };
                self.edit(|doc, sel| {
                    // The frames are on the slide; a group member's goes back into its group.
                    let stored: Vec<(ShapeId, Xfrm)> =
                        origs2.iter().map(|(id, o)| (*id, cmd::stored_xfrm_of(doc, sel, *id, Xfrm { x: o.x + d.x, y: o.y + d.y, ..*o }))).collect();
                    let list = crate::shapes_mut(doc, sel).ok_or_else(|| cmd::bad("move", "no slide"))?;
                    for (id, x) in stored {
                        if let Some(sh) = kition_slide_model::find_shape_mut(list, id) {
                            sh.xfrm = Some(x);
                        }
                    }
                    // A connector dragged away from shapes that stay put comes unglued at those ends.
                    let moved: Vec<ShapeId> = origs2.iter().map(|o| o.0).collect();
                    for sh in list.iter_mut().filter(|s| moved.contains(&s.id)) {
                        if let ShapeKind::Connector { start, end } = &mut sh.kind {
                            for c in [start, end] {
                                if c.is_some_and(|c| !moved.contains(&c.shape)) {
                                    *c = None;
                                }
                            }
                        }
                    }
                    Ok(())
                })?;
                self.tool.drag = Some(Drag::Move {
                    ids: ids_now,
                    start,
                    origs: origs2,
                    moved: true,
                    duplicate: false,
                    copy,
                    enter_text: enter_text.filter(|_| false),
                    pick: pick.filter(|_| false),
                });
            }
            Drag::Resize { id, handle, orig, start, others } => {
                // Shift keeps the proportions, Cmd grows about the centre, Alt lets
                // the edges follow the pointer with no grid or guide pulling them.
                let keep_aspect = mods.shift || self.is_picture(id);
                let nx = resize_box(&orig, handle, p - start, keep_aspect, mods.cmd);
                let mut moving: Vec<ShapeId> = others.iter().map(|o| o.0).collect();
                moving.push(id);
                let nx = if mods.alt || keep_aspect { nx } else { self.snap_resize(nx, handle, &moving, mods.cmd, tol) };
                if mods.alt || keep_aspect {
                    self.tool.guides.clear();
                }
                self.set_xfrm(id, nx)?;
                // The other selected objects scale by the same ratio, each about its own opposite
                // handle (its centre with Cmd); a picture keeps its proportions on a corner.
                let ratio = |now: f64, was: f64, flipped: bool| if was.abs() > 1e-9 { now / was * if flipped { -1.0 } else { 1.0 } } else { 1.0 };
                let (kx, ky) = (ratio(nx.width, orig.width, nx.flip_h != orig.flip_h), ratio(nx.height, orig.height, nx.flip_v != orig.flip_v));
                for (other, o) in &others {
                    let (kx, ky) = if self.is_picture(*other) && matches!(handle, 0 | 2 | 4 | 6) {
                        let k = if (kx.abs() - 1.0).abs() >= (ky.abs() - 1.0).abs() { kx.abs() } else { ky.abs() };
                        (k.copysign(kx), k.copysign(ky))
                    } else {
                        (kx, ky)
                    };
                    self.set_xfrm(*other, scale_box(o, handle, kx, ky, mods.cmd))?;
                }
            }
            Drag::LineEnd { id, end, orig } => {
                let a = orig.affine();
                let (p0, p1) = (a * Point::new(0.0, 0.0), a * Point::new(orig.width, orig.height));
                let mut q = p;
                let other = if end == 0 { p1 } else { p0 };
                if mods.shift {
                    q = constrain_45(other, q);
                }
                let glue = self.update_sites(q, tol, Some(id));
                if let Some((_, _, at)) = glue {
                    q = at;
                }
                let (s0, s1) = if end == 0 { (q, p1) } else { (p0, q) };
                self.set_xfrm(id, line_xfrm(s0, s1, orig.rotation))?;
                self.edit(|doc, sel| {
                    if let Some(list) = crate::shapes_mut(doc, sel) {
                        crate::connect::set_glue(list, id, end, glue.map(|g| (g.0, g.1)));
                    }
                    Ok(())
                })?;
            }
            Drag::Rotate { ids, center, start, origs } => {
                let ang = (p.y - center.y).atan2(p.x - center.x);
                let mut delta = (ang - start).to_degrees();
                // Whole degrees, Shift multiples of 15°, for the first object's angle;
                // the others turn by the same amount.
                let step = if mods.shift { ROTATE_STEP_DEG } else { 1.0 };
                if let Some((_, first)) = origs.first() {
                    delta = ((first.rotation + delta) / step).round() * step - first.rotation;
                }
                for (id, o) in &origs {
                    let r = o.rotation + delta;
                    let mut nx = *o;
                    nx.rotation = ((r % 360.0) + 360.0) % 360.0;
                    if ids.len() > 1 {
                        // Rotate positions around the common centre too.
                        let c = o.center();
                        let rc = Affine::translate(center.to_vec2()) * Affine::rotate(delta.to_radians()) * Affine::translate(-center.to_vec2()) * c;
                        nx.x = rc.x - o.width / 2.0;
                        nx.y = rc.y - o.height / 2.0;
                    }
                    self.set_xfrm(*id, nx)?;
                }
            }
            Drag::Adjust { id, index, orig } => {
                let st = self.doc()?;
                let Some(sh) = st.shape(id).cloned() else { return Ok(Value::Null) };
                let local = shape_affine(st, &sh).inverse() * p;
                let geo = kition_slide_render::shape_geometry(&sh, orig.width, orig.height);
                let Some(h) = geo.handles.iter().find(|h| h.index == index) else { return Ok(Value::Null) };
                let free2d = matches!(sh.geom.preset_name(), Some(n) if n.contains("Callout") && !n.contains("Arrow"));
                let vals: Vec<(usize, f64)> = if free2d {
                    let dx = (local.x - orig.width / 2.0) / orig.width.max(1e-6) * 1e5;
                    let dy = (local.y - orig.height / 2.0) / orig.height.max(1e-6) * 1e5;
                    vec![(0, dx.round()), (1, dy.round())]
                } else {
                    vec![(index, h.value_at(local))]
                };
                self.edit(|doc, sel| {
                    let list = crate::shapes_mut(doc, sel).ok_or_else(|| cmd::bad("adjust", "no slide"))?;
                    if let Some(sh) = kition_slide_model::find_shape_mut(list, id) {
                        for (i, v) in &vals {
                            kition_slide_model::set_adjust(&mut sh.geom, *i, *v);
                        }
                    }
                    Ok(())
                })?;
            }
            Drag::Marquee { start, .. } => {
                self.tool.marquee = Some(Rect::from_points(start, p));
            }
            Drag::Create { start } => {
                let line = matches!(&self.tool.kind, ToolKind::Shape { preset } if kition_slide_geom::preset::is_line_like(preset));
                let x = if line {
                    let mut q = if mods.shift { constrain_45(start, p) } else { p };
                    if let Some((_, _, at)) = self.update_sites(q, tol, None) {
                        q = at;
                    }
                    let s0 = self.glue_at(start, tol).map(|g| g.2).unwrap_or(start);
                    line_xfrm(s0, q, 0.0)
                } else {
                    // Shift draws a square, Cmd draws from the centre (the press is the
                    // middle), both together a square about the press.
                    let d = p - start;
                    let (mut w, mut h) = (d.x.abs(), d.y.abs());
                    if mods.shift {
                        w = w.max(h);
                        h = w;
                    }
                    let r = if mods.cmd {
                        Rect::new(start.x - w, start.y - h, start.x + w, start.y + h)
                    } else {
                        let corner = start + Vec2::new(if d.x < 0.0 { -w } else { w }, if d.y < 0.0 { -h } else { h });
                        Rect::from_points(start, corner)
                    };
                    Xfrm::new(r.x0, r.y0, r.width(), r.height())
                };
                self.tool.preview = Some(x);
            }
            Drag::Divider { id, vertical, index, start, cols, rows } => {
                self.table_divider_drag(id, vertical, index, p - start, &cols, &rows)?;
            }
            Drag::Cells { shape, anchor } => {
                let st = self.doc()?;
                if let Some(cell) = table::hit_cell(st, shape, p)
                    && st.selection.cells != Some((shape, anchor, cell))
                {
                    self.execute("table.selectCells", &json!({"id": shape, "from": anchor, "to": cell}))?;
                }
            }
            Drag::TextSelect { shape } => {
                let st = self.doc()?;
                if let Some(anchor) = st.selection.text.as_ref().and_then(|t| t.cell)
                    && let Some(cell) = table::hit_cell(st, shape, p)
                    && cell != anchor
                {
                    self.execute("table.selectCells", &json!({"id": shape, "from": anchor, "to": cell}))?;
                    self.tool.drag = Some(Drag::Cells { shape, anchor });
                    return Ok(Value::Null);
                }
                // Only a caret that moved changes the selection: the drag reports far more often
                // than it crosses a character, and each change repaints the whole view.
                if let Some(sh) = st.shape(shape)
                    && let pos = text_pos(st, sh, p)
                    && st.selection.text.as_ref().is_some_and(|t| t.caret != pos)
                {
                    self.select(|_, sel| {
                        if let Some(t) = sel.text.as_mut() {
                            t.caret = pos;
                        }
                    })?;
                }
            }
            Drag::Freeform { mode, mut points, pressed } => {
                // Dragging scribbles (except for curves, which only take clicked points).
                if pressed && mode != "curve" && points.last().is_none_or(|l| (*l - p).hypot() >= 1.5) {
                    points.push(p);
                }
                let mut v = points.clone();
                if mode == "curve" {
                    v.push(p);
                }
                self.tool.path_preview = v;
                self.tool.drag = Some(Drag::Freeform { mode, points, pressed });
            }
            Drag::Ink { mut points } => {
                points.push((p.x, p.y, 0.5));
                self.tool.ink_preview = points.clone();
                self.tool.drag = Some(Drag::Ink { points });
            }
            Drag::Erase { mut gesture } => {
                gesture.drag(p);
                self.tool.path_preview = gesture.path().to_vec();
                self.tool.drag = Some(Drag::Erase { gesture });
            }
        }
        Ok(Value::Null)
    }

    fn up(&mut self, p: Point, mods: Mods) -> Result<Value> {
        let drag = self.tool.drag.take();
        self.tool.guides.clear();
        self.tool.sites.clear();
        self.tool.glue = None;
        let mut out = Value::Null;
        match drag {
            Some(Drag::Move { moved: false, pick: Some(member), .. }) => {
                // A click on a member of the selected group: that member alone.
                self.select(|_, sel| {
                    sel.shapes = vec![member];
                    sel.text = None;
                    sel.cells = None;
                })?;
                out = json!({"selected": [member]});
            }
            Some(Drag::Move { moved: false, enter_text: Some((id, at)), .. }) => {
                // A click on the text of one of several selected shapes: caret at the click.
                let st = self.doc()?;
                if let Some(sh) = st.shape(id) {
                    let pos = text_pos(st, sh, at);
                    self.execute("text.edit", &json!({"id": id, "at": [pos.0, pos.1]}))?;
                    out = json!({"editing": id});
                }
            }
            Some(Drag::Marquee { start, add }) => {
                let r = Rect::from_points(start, p);
                self.tool.marquee = None;
                if r.width() > 1.0 || r.height() > 1.0 {
                    let st = self.doc()?;
                    let ids: Vec<ShapeId> = st
                        .shapes()
                        .iter()
                        .filter(|s| !s.hidden && !s.locked)
                        .filter(|s| contains_rect(r, xfrm_of(&st.doc, &st.selection, s).bounds()))
                        .map(|s| s.id)
                        .collect();
                    self.select(|_, sel| {
                        if add {
                            for i in &ids {
                                if !sel.shapes.contains(i) {
                                    sel.shapes.push(*i);
                                }
                            }
                        } else {
                            sel.shapes = ids.clone();
                        }
                    })?;
                    out = json!({"selected": ids});
                }
            }
            Some(Drag::Create { start }) => {
                let kind = self.tool.kind.clone();
                let preview = self.tool.preview.take();
                let dragged = (p - start).hypot() > 2.0;
                let res = match &kind {
                    ToolKind::Shape { preset } => {
                        let line = kition_slide_geom::preset::is_line_like(preset);
                        let rect = match preview.filter(|_| dragged) {
                            Some(x) => x,
                            None if line => Xfrm::new(start.x, start.y, 72.0, 0.0),
                            None => Xfrm::new(start.x, start.y, 72.0, 72.0),
                        };
                        let r = self.execute("shape.insert", &json!({"preset": preset, "frame": {"x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height, "flipH": rect.flip_h, "flipV": rect.flip_v}}))?;
                        if let (Some(id), Some(x)) = (r.get("id").and_then(Value::as_u64), preview.filter(|_| dragged && line)) {
                            let id = ShapeId(id as u32);
                            let _ = self.set_xfrm_cmd(id, x);
                            // Glue the ends that landed on connection sites.
                            let (p0, p1) = crate::connect::endpoints(&x);
                            let (g0, g1) = (self.glue_at(p0, 4.0), self.glue_at(p1, 4.0));
                            if g0.is_some() || g1.is_some() {
                                let _ = self.edit(|doc, sel| {
                                    if let Some(list) = crate::shapes_mut(doc, sel) {
                                        crate::connect::set_glue(list, id, 0, g0.map(|g| (g.0, g.1)));
                                        crate::connect::set_glue(list, id, 1, g1.map(|g| (g.0, g.1)));
                                    }
                                    Ok(())
                                });
                            }
                        }
                        r
                    }
                    ToolKind::TextBox => {
                        // A click puts a 320 pt box at the press, a drag makes it as
                        // wide as the drag; one line high either way, wrapping, growing down.
                        let (at, w) = match preview.filter(|x| dragged && x.width >= NARROWEST_DRAGGED_BOX_PT) {
                            Some(x) => (Point::new(x.x, x.y), x.width),
                            None => (start, TEXT_BOX_WIDTH_PT),
                        };
                        self.new_text_box(at, w)?
                    }
                    _ => Value::Null,
                };
                if !self.tool.sticky {
                    self.tool.kind = ToolKind::Select;
                }
                out = res;
            }
            Some(Drag::Freeform { mode, points, .. }) => {
                if mode == "scribble" {
                    // A scribble ending back at its start closes into a filled shape.
                    let closed = points.len() > 3 && points.first().zip(points.last()).is_some_and(|(a, b)| (*a - *b).hypot() <= 6.0);
                    self.tool.drag = Some(Drag::Freeform { mode, points, pressed: false });
                    return self.finish_freeform(closed);
                }
                // Polygon / curve: keep going until double-click, Enter or a click on the start.
                self.tool.drag = Some(Drag::Freeform { mode, points, pressed: false });
                return Ok(Value::Null);
            }
            Some(Drag::Ink { points }) => {
                self.tool.ink_preview.clear();
                if points.len() > 1 {
                    self.begin("Ink");
                    out = self.add_ink(points)?;
                }
            }
            Some(Drag::Erase { gesture }) => {
                self.tool.path_preview.clear();
                self.begin("Erase");
                let n = crate::cmd::ink::erase_strokes(self, &gesture)?;
                out = json!({ "erased": n });
            }
            Some(Drag::Resize { id, others, .. }) => {
                self.commit();
                for id in std::iter::once(id).chain(others.iter().map(|o| o.0)) {
                    let _ = cmd::text::fit_text_box(self, id);
                    self.refit_after_resize(id)?;
                }
            }
            Some(_) => self.commit(),
            None => {}
        }
        // Any open interaction (move etc.) ends here.
        self.commit();
        let _ = mods;
        Ok(out)
    }

    fn double_click(&mut self, p: Point, tol: f64) -> Result<Value> {
        if let Some(Drag::Freeform { mode, mut points, .. }) = self.tool.drag.clone() {
            // The double-click's own click added a duplicate vertex.
            while points.len() > 2 && points.last().zip(points.get(points.len() - 2)).is_some_and(|(a, b)| (*a - *b).hypot() <= tol) {
                points.pop();
            }
            self.tool.drag = Some(Drag::Freeform { mode, points, pressed: false });
            return self.finish_freeform(false);
        }
        if !matches!(self.tool.kind, ToolKind::Select) {
            // Double-click while drawing: lock drawing mode off.
            self.tool.sticky = false;
            return Ok(Value::Null);
        }
        let st = self.doc()?;
        if st.selection.text.is_some() {
            return self.execute("text.selectWord", &json!({}));
        }
        match self.hit_test(p, tol) {
            None => {
                // A double-click on the empty slide makes a text box there to type in,
                // as the Text Box tool's click does (left empty, it goes).
                let size = st.doc.slide_size;
                if p.x >= 0.0 && p.y >= 0.0 && p.x < size.width && p.y < size.height {
                    return self.new_text_box(p, TEXT_BOX_WIDTH_PT);
                }
                Ok(Value::Null)
            }
            Some(Hit::Shape { id, .. }) => {
                let st = self.doc()?;
                let Some(sh) = st.shape(id).cloned() else { return Ok(Value::Null) };
                match &sh.kind {
                    ShapeKind::Table(_) => {
                        if let Some(cell) = table::hit_cell(st, id, p) {
                            self.execute("text.edit", &json!({"id": id, "cell": cell}))?;
                            let st = self.doc()?;
                            let pos = text_pos(st, &sh, p);
                            return self.execute("text.selectWord", &json!({"at": pos}));
                        }
                        Ok(Value::Null)
                    }
                    ShapeKind::Shape | ShapeKind::Connector { .. } if !sh.is_line() => {
                        let pos = text_pos(st, &sh, p);
                        self.execute("text.edit", &json!({"id": id, "at": [pos.0, pos.1]}))?;
                        self.execute("text.selectWord", &json!({}))
                    }
                    ShapeKind::Group { .. } => {
                        // Into the text of the member under the pointer, through groups in groups
                        // (the member becomes the selection).
                        let mut at = id;
                        for _ in 0..32 {
                            match self.member_at(at, p, tol) {
                                Some(member) => at = member,
                                None => break,
                            }
                            if !self.active().and_then(|st| st.shape(at)).is_some_and(|m| matches!(m.kind, ShapeKind::Group { .. })) {
                                break;
                            }
                        }
                        let st = self.doc()?;
                        match st.shape(at).filter(|m| at != id && matches!(m.kind, ShapeKind::Shape) && !m.is_line()) {
                            Some(member) => {
                                let pos = text_pos(st, member, p);
                                self.execute("text.edit", &json!({"id": at, "at": [pos.0, pos.1]}))?;
                                self.execute("text.selectWord", &json!({}))
                            }
                            None => Ok(Value::Null),
                        }
                    }
                    _ => {
                        self.ui_requests.push(crate::UiRequest::Pane { id: "format".into() });
                        Ok(Value::Null)
                    }
                }
            }
            _ => Ok(Value::Null),
        }
    }

    /// A text box `w` wide at `at` with its top left there, wrapping its text, one line high, with
    /// the caret in it; it goes if left before anything is typed in it ([`Session::drop_left_box`]).
    fn new_text_box(&mut self, at: Point, w: f64) -> Result<Value> {
        let r = self.execute("textBox.insert", &json!({"frame": {"x": at.x, "y": at.y, "width": w, "height": 30.0}}))?;
        self.tool.made_box = r.get("id").and_then(Value::as_u64).and_then(|id| u32::try_from(id).ok()).map(ShapeId);
        Ok(r)
    }

    fn is_picture(&self, id: ShapeId) -> bool {
        self.active().and_then(|d| d.shape(id)).is_some_and(|s| matches!(s.kind, ShapeKind::Picture { .. } | ShapeKind::Media(_)))
    }

    /// End the freeform being drawn: create the shape (if it has at least two points).
    pub fn finish_freeform(&mut self, closed: bool) -> Result<Value> {
        let Some(Drag::Freeform { mode, points, .. }) = self.tool.drag.take() else { return Ok(Value::Null) };
        self.tool.path_preview.clear();
        self.tool.path_closing = false;
        if !self.tool.sticky {
            self.tool.kind = ToolKind::Select;
        }
        if points.len() < 2 {
            return Ok(Value::Null);
        }
        let pts: Vec<[f64; 2]> = points.iter().map(|q| [q.x, q.y]).collect();
        self.execute("shape.freeform", &json!({"points": pts, "closed": closed, "smooth": mode == "curve"}))
    }

    /// The connection site within glue range of `p` (excluding shape `exclude`).
    fn glue_at(&self, p: Point, tol: f64) -> Option<(ShapeId, u32, Point)> {
        let st = self.active()?;
        crate::connect::nearest_site(&st.doc, &st.selection, st.shapes(), p, (tol * 2.0).max(6.0), None)
    }

    /// Show the sites of the shape near `p` and return the site an end at `p` would glue to.
    fn update_sites(&mut self, p: Point, tol: f64, exclude: Option<ShapeId>) -> Option<(ShapeId, u32, Point)> {
        let (sites, glue) = match self.active() {
            Some(st) => {
                let shapes = st.shapes();
                let near = crate::connect::site_shape_at(&st.doc, &st.selection, shapes, p, tol * 3.0, exclude);
                let sites = near
                    .and_then(|id| shapes.iter().find(|s| s.id == id))
                    .map(|s| crate::connect::sites(&st.doc, &st.selection, s))
                    .unwrap_or_default();
                (sites, crate::connect::nearest_site(&st.doc, &st.selection, shapes, p, (tol * 2.0).max(6.0), exclude))
            }
            None => (vec![], None),
        };
        self.tool.sites = sites;
        self.tool.glue = glue.map(|g| g.2);
        glue
    }

    fn set_xfrm(&mut self, id: ShapeId, x: Xfrm) -> Result<()> {
        // Rows scale from their drawn heights: a stored height is only a minimum (often 0).
        let drawn = self.active().and_then(|st| match &st.shape(id)?.kind {
            ShapeKind::Table(t) => Some(table_rows(st, t)),
            _ => None,
        });
        self.edit(|doc, sel| {
            // `x` is on the slide; a group member stores it in its group's child space.
            let x = cmd::stored_xfrm_of(doc, sel, id, x);
            let list = crate::shapes_mut(doc, sel).ok_or_else(|| cmd::bad("tool", "no slide"))?;
            if let Some(sh) = kition_slide_model::find_shape_mut(list, id) {
                sh.xfrm = Some(x);
                if let ShapeKind::Table(t) = &mut sh.kind {
                    // Tables resize their columns and rows proportionally.
                    let heights: Vec<f64> = match &drawn {
                        Some(d) if d.len() == t.rows.len() => d.clone(),
                        _ => t.rows.iter().map(|r| r.height).collect(),
                    };
                    let (tw, th) = (t.width().max(1e-6), heights.iter().map(|h| h.max(0.0)).sum::<f64>());
                    let kx = x.width / tw;
                    t.cols.iter_mut().for_each(|c| *c *= kx);
                    if th > 1e-6 {
                        let ky = x.height / th;
                        t.rows.iter_mut().zip(&heights).for_each(|(r, h)| r.height = h.max(0.0) * ky);
                    }
                }
            }
            Ok(())
        })
    }

    fn set_xfrm_cmd(&mut self, id: ShapeId, x: Xfrm) -> Result<Value> {
        self.execute("shape.setFrame", &json!({"id": id, "frame": {"x": x.x, "y": x.y, "width": x.width, "height": x.height}}))?;
        if x.flip_h || x.flip_v {
            self.edit(|doc, sel| {
                if let Some(sh) = crate::shapes_mut(doc, sel).and_then(|l| kition_slide_model::find_shape_mut(l, id))
                    && let Some(xx) = sh.xfrm.as_mut()
                {
                    xx.flip_h = x.flip_h;
                    xx.flip_v = x.flip_v;
                }
                Ok(())
            })?;
        }
        Ok(Value::Null)
    }

    fn refit_after_resize(&mut self, id: ShapeId) -> Result<()> {
        // A text box resized by hand keeps wrapping at its new width.
        let st = self.doc()?;
        if st.shape(id).is_some_and(|s| s.text_box) {
            let _ = cmd::text::fit_text_box(self, id);
        }
        Ok(())
    }

    fn execute_dup_in_place(&mut self, ids: &[ShapeId]) -> Result<()> {
        self.edit(|doc, sel| {
            let list = cmd::current_shapes(doc, sel).cloned().unwrap_or_default();
            let mut copies: Vec<Shape> = list.iter().filter(|x| ids.contains(&x.id)).cloned().collect();
            let boxes: Vec<Xfrm> = copies.iter().map(|c| xfrm_of(doc, sel, c)).collect();
            cmd::edit::reid(doc, &mut copies);
            for (c, b) in copies.iter_mut().zip(boxes) {
                c.xfrm = Some(b);
                c.ph = None;
            }
            // A group member's copy goes into the same group, in front of its members.
            let mut inner: Vec<(ShapeId, Shape)> = vec![];
            for id in ids.iter().filter(|id| !list.iter().any(|x| x.id == **id)) {
                let Some(parent) = cmd::groups_holding(&list, *id).last().copied() else { continue };
                let Some(member) = kition_slide_model::find_shape(&list, *id) else { continue };
                let mut copy = vec![member.clone()];
                cmd::edit::reid(doc, &mut copy);
                inner.extend(copy.into_iter().map(|mut c| {
                    c.ph = None;
                    (parent, c)
                }));
            }
            let new_ids: Vec<ShapeId> = copies.iter().map(|c| c.id).chain(inner.iter().map(|(_, c)| c.id)).collect();
            let shapes = crate::shapes_mut(doc, sel).ok_or_else(|| cmd::bad("duplicate", "no slide"))?;
            shapes.extend(copies);
            for (parent, copy) in inner {
                if let Some(children) = kition_slide_model::find_shape_mut(shapes, parent).and_then(|g| g.children_mut()) {
                    children.push(copy);
                }
            }
            sel.shapes = new_ids;
            Ok(())
        })
    }

    /// What a moved or resized box's edges and centres snap to, with the box each guide is drawn
    /// along: the slide's edges and middle and every other visible shape's edges and centres. None
    /// with smart guides off.
    fn snap_targets(&self, exclude: &[ShapeId]) -> (Vec<(f64, Rect)>, Vec<(f64, Rect)>) {
        let Some(st) = self.active() else { return (vec![], vec![]) };
        if !self.prefs.smart_guides {
            return (vec![], vec![]);
        }
        let size = st.doc.slide_size;
        let mut xs: Vec<(f64, Rect)> = vec![
            (0.0, Rect::new(0.0, 0.0, 0.0, size.height)),
            (size.width / 2.0, Rect::new(size.width / 2.0, 0.0, size.width / 2.0, size.height)),
            (size.width, Rect::new(size.width, 0.0, size.width, size.height)),
        ];
        let mut ys: Vec<(f64, Rect)> = vec![
            (0.0, Rect::new(0.0, 0.0, size.width, 0.0)),
            (size.height / 2.0, Rect::new(0.0, size.height / 2.0, size.width, size.height / 2.0)),
            (size.height, Rect::new(0.0, size.height, size.width, size.height)),
        ];
        for b in self.snap_boxes(exclude) {
            for x in [b.x0, b.center().x, b.x1] {
                xs.push((x, b));
            }
            for y in [b.y0, b.center().y, b.y1] {
                ys.push((y, b));
            }
        }
        (xs, ys)
    }

    /// The bounds on the slide of what a moved or resized `exclude` lines up with: every other
    /// visible shape on the slide; for a group member, not the groups holding it (they follow it)
    /// but the other members of those groups.
    fn snap_boxes(&self, exclude: &[ShapeId]) -> Vec<Rect> {
        let Some(st) = self.active() else { return vec![] };
        let holding: Vec<ShapeId> = exclude.iter().flat_map(|id| cmd::groups_holding(st.shapes(), *id)).collect();
        fn walk(st: &crate::DocState, list: &[Shape], exclude: &[ShapeId], holding: &[ShapeId], depth: usize, out: &mut Vec<Rect>) {
            for sh in list {
                if exclude.contains(&sh.id) || sh.hidden {
                    continue;
                }
                if holding.contains(&sh.id) {
                    if depth < 32 {
                        walk(st, sh.children(), exclude, holding, depth + 1, out);
                    }
                    continue;
                }
                out.push(slide_xfrm_of(&st.doc, &st.selection, sh).bounds());
            }
        }
        let mut out = vec![];
        walk(st, st.shapes(), exclude, &holding, 0, &mut out);
        out
    }

    /// The grid's pull on `v`: how far to the nearest grid line, with snap to grid on.
    fn grid_pull(&self, v: f64) -> Option<f64> {
        let step = self.prefs.grid_spacing;
        (self.prefs.snap_to_grid && step.is_finite() && step > 0.0).then(|| kition_slide_geom::snap(v, step) - v)
    }

    /// Smart guides: snap `r` edges/centres to the slide and other shapes, or to an equal spacing
    /// with its neighbours, whichever is nearer, else its top-left corner to the grid. Returns the
    /// offset to apply and the guides to draw for each axis (across, then down). Off (`enabled`
    /// false), the box follows the pointer.
    fn snap_rect(&self, r: Rect, exclude: &[ShapeId], tol: f64, enabled: bool) -> (Vec2, [Vec<Guide>; 2]) {
        if !enabled {
            return (Vec2::ZERO, [vec![], vec![]]);
        }
        let (xs, ys) = self.snap_targets(exclude);
        let mut off = Vec2::ZERO;
        let mut guides = [vec![], vec![]];
        let edge_x = nearest_target(&[r.x0, r.center().x, r.x1], &xs, tol);
        let gap_x = self.equal_gap(r, exclude, 0, tol);
        match (edge_x, gap_x) {
            (edge, Some((d, marks))) if edge.is_none_or(|(e, _, _)| d.abs() < e.abs()) => {
                off.x = d;
                guides[0] = marks;
            }
            (Some((d, x, b)), _) => {
                off.x = d;
                let rr = r + Vec2::new(d, 0.0);
                guides[0].push(Guide { vertical: true, pos: x, from: b.y0.min(rr.y0), to: b.y1.max(rr.y1) });
            }
            _ => off.x = self.grid_pull(r.x0).unwrap_or(0.0),
        }
        let edge_y = nearest_target(&[r.y0, r.center().y, r.y1], &ys, tol);
        let gap_y = self.equal_gap(r, exclude, 1, tol);
        match (edge_y, gap_y) {
            (edge, Some((d, marks))) if edge.is_none_or(|(e, _, _)| d.abs() < e.abs()) => {
                off.y = d;
                guides[1] = marks;
            }
            (Some((d, y, b)), _) => {
                off.y = d;
                let rr = r + Vec2::new(0.0, d);
                guides[1].push(Guide { vertical: false, pos: y, from: b.x0.min(rr.x0), to: b.x1.max(rr.x1) });
            }
            _ => off.y = self.grid_pull(r.y0).unwrap_or(0.0),
        }
        (off, guides)
    }

    /// Equal spacing along `axis` (0 across, 1 down) among the shapes level with `r`:
    /// the move that leaves `r` as far from its neighbour as that neighbour is from the next one,
    /// or as far from both neighbours between which it lies, if `tol` or nearer. Answers the move
    /// and the marks to draw: a line across each of the equal gaps with a tick at each end.
    fn equal_gap(&self, r: Rect, exclude: &[ShapeId], axis: usize, tol: f64) -> Option<(f64, Vec<Guide>)> {
        if self.active().is_none() || !self.prefs.smart_guides {
            return None;
        }
        let span = |b: &Rect| if axis == 0 { (b.x0, b.x1) } else { (b.y0, b.y1) };
        let side = |b: &Rect| if axis == 0 { (b.y0, b.y1) } else { (b.x0, b.x1) };
        let ((lo, hi), (c0, c1)) = (span(&r), side(&r));
        let level: Vec<Rect> = self.snap_boxes(exclude).into_iter().filter(|b| b.is_finite() && side(b).0 < c1 && side(b).1 > c0).collect();
        let mut before: Vec<Rect> = level.iter().filter(|b| span(b).1 <= lo + tol && span(b).0 < lo).copied().collect();
        before.sort_by(|a, b| span(b).1.total_cmp(&span(a).1));
        let mut after: Vec<Rect> = level.iter().filter(|b| span(b).0 >= hi - tol && span(b).1 > hi).copied().collect();
        after.sort_by(|a, b| span(a).0.total_cmp(&span(b).0));
        // A gap from `from` to `to` along the axis, between boxes `p` and `q`: marked halfway across
        // where both are.
        let mark = |from: f64, to: f64, p: &Rect, q: &Rect| {
            let (a0, a1) = (side(p).0.max(side(q).0), side(p).1.min(side(q).1));
            (from, to, if a0 <= a1 { (a0 + a1) / 2.0 } else { (c0 + c1) / 2.0 })
        };
        let mut best: Option<(f64, Vec<(f64, f64, f64)>)> = None;
        let mut consider = |d: f64, gaps: Vec<(f64, f64, f64)>| {
            if d.abs() <= tol && best.as_ref().is_none_or(|(b, _)| d.abs() < b.abs()) {
                best = Some((d, gaps));
            }
        };
        let width = hi - lo;
        if let Some(a) = before.first()
            && let Some(b) = before.iter().find(|b| span(b).1 <= span(a).0)
        {
            let gap = span(a).0 - span(b).1;
            if gap > MIN_GAP_PT {
                let at = span(a).1 + gap;
                let moved = r + if axis == 0 { Vec2::new(at - lo, 0.0) } else { Vec2::new(0.0, at - lo) };
                consider(at - lo, vec![mark(span(b).1, span(a).0, b, a), mark(span(a).1, at, a, &moved)]);
            }
        }
        if let Some(a) = after.first()
            && let Some(b) = after.iter().find(|b| span(b).0 >= span(a).1)
        {
            let gap = span(b).0 - span(a).1;
            if gap > MIN_GAP_PT {
                let at = span(a).0 - gap;
                let moved = r + if axis == 0 { Vec2::new(at - hi, 0.0) } else { Vec2::new(0.0, at - hi) };
                consider(at - hi, vec![mark(at, span(a).0, &moved, a), mark(span(a).1, span(b).0, a, b)]);
            }
        }
        if let (Some(a), Some(b)) = (before.first(), after.first()) {
            let gap = (span(b).0 - span(a).1 - width) / 2.0;
            if gap > MIN_GAP_PT {
                let at = span(a).1 + gap;
                let moved = r + if axis == 0 { Vec2::new(at - lo, 0.0) } else { Vec2::new(0.0, at - lo) };
                consider(at - lo, vec![mark(span(a).1, at, a, &moved), mark(at + width, span(b).0, &moved, b)]);
            }
        }
        let (d, gaps) = best?;
        // The ticks: as long as the snapping reach (4 screen pixels either way).
        let tick = tol / 1.5;
        let mut marks = vec![];
        for (from, to, at) in gaps {
            marks.push(Guide { vertical: axis == 1, pos: at, from, to });
            for end in [from, to] {
                marks.push(Guide { vertical: axis == 0, pos: end, from: at - tick, to: at + tick });
            }
        }
        Some((d, marks))
    }

    /// A resize's snap: only the dragged edges move, each to a guide (another shape's or the
    /// slide's edge or centre) or else to the grid. `centred` (Cmd): the opposite
    /// edge moves the other way by as much, so the centre stays.
    fn snap_resize(&mut self, x: Xfrm, handle: u8, ids: &[ShapeId], centred: bool, tol: f64) -> Xfrm {
        if x.rotation != 0.0 {
            self.tool.guides.clear();
            return x;
        }
        let r = x.rect();
        let (xs, ys) = self.snap_targets(ids);
        let tol = tol * 1.5;
        let mut nx = x;
        let mut guides = vec![];
        // The dragged edge on each axis: -1 the low one (left, top), 1 the high one, 0 none.
        let side_x = if matches!(handle, 0 | 6 | 7) {
            -1.0
        } else if matches!(handle, 2..=4) {
            1.0
        } else {
            0.0
        };
        let side_y = if matches!(handle, 0..=2) {
            -1.0
        } else if matches!(handle, 4..=6) {
            1.0
        } else {
            0.0
        };
        let mut pulls = [None, None];
        for (axis, side) in [side_x, side_y].into_iter().enumerate() {
            if side == 0.0 {
                continue;
            }
            let (lo, hi) = if axis == 0 { (r.x0, r.x1) } else { (r.y0, r.y1) };
            let edge = if side < 0.0 { lo } else { hi };
            let targets = if axis == 0 { &xs } else { &ys };
            pulls[axis] = match nearest_target(&[edge], targets, tol) {
                Some((d, pos, b)) => Some((d, Some((pos, b)))),
                None => self.grid_pull(edge).map(|d| (d, None)),
            };
        }
        if let Some((d, _)) = pulls[0] {
            let (dx, dw) = if side_x < 0.0 { (d, -d) } else { (0.0, d) };
            let (dx, dw) = if centred { (dx - if side_x < 0.0 { 0.0 } else { d }, dw * 2.0) } else { (dx, dw) };
            nx.x += dx;
            nx.width += dw;
        }
        if let Some((d, _)) = pulls[1] {
            let (dy, dh) = if side_y < 0.0 { (d, -d) } else { (0.0, d) };
            let (dy, dh) = if centred { (dy - if side_y < 0.0 { 0.0 } else { d }, dh * 2.0) } else { (dy, dh) };
            nx.y += dy;
            nx.height += dh;
        }
        nx.width = nx.width.max(0.0);
        nx.height = nx.height.max(0.0);
        let rr = nx.rect();
        if let Some((_, Some((pos, b)))) = pulls[0] {
            guides.push(Guide { vertical: true, pos, from: b.y0.min(rr.y0), to: b.y1.max(rr.y1) });
        }
        if let Some((_, Some((pos, b)))) = pulls[1] {
            guides.push(Guide { vertical: false, pos, from: b.x0.min(rr.x0), to: b.x1.max(rr.x1) });
        }
        self.tool.guides = guides;
        nx
    }

    fn add_ink(&mut self, points: Vec<(f64, f64, f32)>) -> Result<Value> {
        let ToolKind::Ink { mode, color, width } = self.tool.kind.clone() else { return Ok(Value::Null) };
        // Simplified to within a tenth of the pen's width, as every kit's pen stroke is.
        let raw: Vec<[f64; 3]> = points.iter().map(|(x, y, p)| [*x, *y, f64::from(*p)]).collect();
        let points = kition_office_core::ink::simplify(&raw, (width / 10.0).clamp(0.05, 1.0));
        let tool = kition_slide_model::InkTool::parse(&mode).unwrap_or_default();
        let stroke = kition_slide_model::ink_stroke(tool, color, width, points);
        let id = crate::cmd::ink::push_strokes(self, vec![stroke])?;
        Ok(json!({"ink": id}))
    }
}

fn is_text_first(st: &crate::DocState, id: ShapeId) -> bool {
    st.shape(id).is_some_and(|s| s.ph.is_some() || s.text_box)
}

/// Whether a press at `p` on shape `id` puts the caret in its text, selected or not, edited or not:
/// anywhere inside a text box's or a placeholder's frame, on the
/// lines of any other shape's text (the whole width of its lines while it is edited). Never on the
/// band along the frame's edge ([`TOL_PX`] wide, inside the frame), which takes the object: a drag
/// there moves it, even while its text is edited. The one rule both a press and
/// the pointer's shape ([`Session::pointing`]) follow.
pub(crate) fn text_press(st: &crate::DocState, id: ShapeId, p: Point, tol: f64) -> bool {
    let Some(sh) = st.shape(id) else { return false };
    if !matches!(sh.kind, ShapeKind::Shape) || sh.is_line() {
        return false;
    }
    let x = xfrm_of(&st.doc, &st.selection, sh);
    let local = shape_affine(st, sh).inverse() * p;
    if !(local.x >= tol && local.y >= tol && local.x <= x.width - tol && local.y <= x.height - tol) {
        return false;
    }
    let edited = st.selection.text.as_ref().is_some_and(|t| t.shape == id && !t.notes && t.cell.is_none());
    is_text_first(st, id) || over_lines(st, sh, p, tol, edited)
}

/// The cell of table `id` a right-click at `p` puts the caret in: one inside the table's frame, not
/// on the band along it (which takes the table, as a press there does).
fn context_cell(st: &crate::DocState, id: ShapeId, p: Point, tol: f64) -> Option<(usize, usize)> {
    let sh = st.shape(id)?;
    if !matches!(sh.kind, ShapeKind::Table(_)) {
        return None;
    }
    let x = xfrm_of(&st.doc, &st.selection, sh);
    let local = x.affine().inverse() * p;
    if local.x < tol || local.y < tol || local.x > x.width - tol || local.y > x.height - tol {
        return None;
    }
    let (r, c) = table::hit_cell(st, id, p)?;
    table_owner(st, id, r, c)
}

/// The cell that owns cell (`r`, `c`) of table `id` (itself, or the merged cell it is part of).
fn table_owner(st: &crate::DocState, id: ShapeId, r: usize, c: usize) -> Option<(usize, usize)> {
    match &st.shape(id)?.kind {
        ShapeKind::Table(table) => table.cell_owner(r, c),
        _ => None,
    }
}

/// Whether shape `id` is one of several shapes selected (none of whose text is edited): a press on
/// it takes them all.
fn in_several(st: &crate::DocState, id: ShapeId) -> bool {
    st.selection.text.is_none() && st.selection.shapes.len() > 1 && st.selection.shapes.contains(&id)
}

/// Frame `o` scaled by `kx` across and `ky` down (negative: turned over) as resize handle `handle`
/// pulls it, its opposite handle staying where it is (its centre with `centred`): how each of
/// several selected objects follows the one whose handle is dragged.
pub fn scale_box(o: &Xfrm, handle: u8, kx: f64, ky: f64, centred: bool) -> Xfrm {
    let finite = |k: f64| if k.is_finite() { k } else { 1.0 };
    let (kx, ky) = (finite(kx), finite(ky));
    // The edges the handle pulls, in the frame's own axes: the anchor is the other side.
    let (kx, ax) = match handle {
        0 | 6 | 7 => (kx, 1.0),
        2..=4 => (kx, 0.0),
        _ => (1.0, 0.5),
    };
    let (ky, ay) = match handle {
        0..=2 => (ky, 1.0),
        4..=6 => (ky, 0.0),
        _ => (1.0, 0.5),
    };
    let (ax, ay) = if centred { (0.5, 0.5) } else { (ax, ay) };
    let anchor = o.affine() * Point::new(ax * o.width, ay * o.height);
    let mut n = Xfrm {
        x: 0.0,
        y: 0.0,
        width: o.width * kx.abs(),
        height: o.height * ky.abs(),
        rotation: o.rotation,
        flip_h: o.flip_h != (kx < 0.0),
        flip_v: o.flip_v != (ky < 0.0),
    };
    let at = n.affine() * Point::new(ax * n.width, ay * n.height);
    n.x = anchor.x - at.x;
    n.y = anchor.y - at.y;
    n
}

/// The key of the nearest of `items` (key, distance) within `reach`.
fn nearest<K: Copy>(items: impl Iterator<Item = (K, f64)>, reach: f64) -> Option<(K, f64)> {
    items.filter(|(_, d)| d.is_finite() && *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The direction resize handle `handle` of frame `x` pulls on screen, from 0° to 180°.
fn resize_pointing(x: &Xfrm, handle: u8) -> Pointing {
    const DIRS: [(f64, f64); 8] = [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0)];
    let Some(&(dx, dy)) = DIRS.get(usize::from(handle)) else { return Pointing::Move };
    let local = Point::new(if x.flip_h { -dx } else { dx }, if x.flip_v { -dy } else { dy });
    let d = Affine::rotate(x.rotation.to_radians()) * local;
    let angle = d.y.atan2(d.x).to_degrees().rem_euclid(180.0);
    Pointing::Resize { angle: if angle.is_finite() { angle } else { 0.0 } }
}

/// Whether `p` is on the lines of shape `sh`'s text (not on the shape's empty space): on their words,
/// or (`whole`, the text being edited) anywhere across them, empty lines too.
fn over_lines(st: &crate::DocState, sh: &Shape, p: Point, tol: f64, whole: bool) -> bool {
    let t = TextSel { shape: sh.id, ..Default::default() };
    let Some(layout) = cmd::text::layout_for(st, &t) else { return false };
    let x = xfrm_of(&st.doc, &st.selection, sh);
    let rect = kition_slide_render::shape_geometry(sh, x.width, x.height).text_rect;
    let local = kition_slide_render::text_transform(shape_affine(st, sh), rect, layout.rotation).inverse() * p;
    layout.lines.iter().any(|l| {
        let (x0, x1) = if whole { (layout.inner.x0, layout.inner.x1) } else { l.extent };
        x1 > x0 && Rect::new(x0, l.top, x1, l.bottom).inflate(tol, tol).contains(local)
    })
}

fn contains_rect(outer: Rect, inner: Rect) -> bool {
    inner.x0 >= outer.x0 && inner.y0 >= outer.y0 && inner.x1 <= outer.x1 && inner.y1 <= outer.y1
}

/// The target nearest to any of `edges` within `tol`: how far to move, where to, and the box its
/// guide is drawn along.
fn nearest_target(edges: &[f64], targets: &[(f64, Rect)], tol: f64) -> Option<(f64, f64, Rect)> {
    let mut best: Option<(f64, f64, Rect)> = None;
    for edge in edges {
        for (at, b) in targets {
            let d = at - edge;
            if d.abs() <= tol && best.is_none_or(|(bd, _, _)| d.abs() < bd.abs()) {
                best = Some((d, *at, *b));
            }
        }
    }
    best
}

fn constrain_45(a: Point, b: Point) -> Point {
    let d = b - a;
    let ang = d.y.atan2(d.x);
    let snapped = (ang / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
    let len = d.hypot();
    a + Vec2::new(snapped.cos(), snapped.sin()) * len
}

/// A line-like shape's box for endpoints `a` → `b` (flips encode direction).
pub fn line_xfrm(a: Point, b: Point, _rot: f64) -> Xfrm {
    let r = Rect::from_points(a, b);
    Xfrm { x: r.x0, y: r.y0, width: r.width(), height: r.height(), rotation: 0.0, flip_h: b.x < a.x, flip_v: b.y < a.y }
}

/// The frame shape `sh` is drawn in and the transform from that frame's parent space to the slide
/// (identity for a shape on the slide itself), as the renderer draws a group's members.
fn drawn_frame(st: &crate::DocState, sh: &Shape) -> (Xfrm, Affine) {
    let own = (xfrm_of(&st.doc, &st.selection, sh), Affine::IDENTITY);
    let holders = cmd::groups_holding(st.shapes(), sh.id);
    let Some(mut group) = holders.first().and_then(|g| st.shapes().iter().find(|s| s.id == *g)) else { return own };
    let mut gx = xfrm_of(&st.doc, &st.selection, group);
    let mut space = Affine::IDENTITY;
    for next in holders.iter().skip(1).copied().chain(std::iter::once(sh.id)) {
        let Some((c, cx, sp)) = member_frames(st, group, gx, space).into_iter().find(|(c, ..)| c.id == next) else { break };
        if next == sh.id {
            return (cx, sp);
        }
        (group, gx, space) = (c, cx, sp);
    }
    own
}

/// Group `group`'s members, each with the frame it is drawn in and the transform from that frame's
/// parent space to the slide, for `gx` the group's frame in `space`. As the renderer draws them: a
/// group that scales its child space scales each member's frame, not its contents.
fn member_frames<'a>(st: &crate::DocState, group: &'a Shape, gx: Xfrm, space: Affine) -> Vec<(&'a Shape, Xfrm, Affine)> {
    let ShapeKind::Group { children, child } = &group.kind else { return vec![] };
    let ch = Rect::new(child.x, child.y, child.x + child.width, child.y + child.height);
    let unscaled = (child.width.abs() < 1e-9 || (gx.width / child.width - 1.0).abs() < 1e-9)
        && (child.height.abs() < 1e-9 || (gx.height / child.height - 1.0).abs() < 1e-9);
    children
        .iter()
        .map(|c| {
            let cx = xfrm_of(&st.doc, &st.selection, c);
            if unscaled || matches!(c.kind, ShapeKind::Ink { .. }) {
                (c, cx, space * kition_slide_geom::group_child_affine(&gx, ch))
            } else {
                (c, kition_slide_geom::group_child_xfrm(&gx, ch, &cx), space * gx.affine())
            }
        })
        .collect()
}

/// The member of group `group` (drawn in frame `gx` in `space`) a press at `p` takes once one of
/// the group's members is selected: the topmost member under `p`, and inside a member that is a
/// group the same again. `None` while nothing inside the group is selected (the group is one
/// object then) or no member is under `p`.
fn member_hit(st: &crate::DocState, group: &Shape, gx: Xfrm, space: Affine, p: Point, tol: f64, depth: usize) -> Option<Hit> {
    if depth > 32 || !matches!(group.kind, ShapeKind::Group { .. }) {
        return None;
    }
    let entered = st.selection.shapes.iter().any(|id| cmd::groups_holding(st.shapes(), *id).contains(&group.id));
    if !entered {
        return None;
    }
    for (c, cx, sp) in member_frames(st, group, gx, space).into_iter().rev() {
        if c.hidden || c.locked {
            continue;
        }
        if let Some(h) = hit_shape(st, c, cx, sp, p, tol) {
            return Some(member_hit(st, c, cx, sp, p, tol, depth + 1).unwrap_or(h));
        }
    }
    None
}

/// What a press at `p` hits of shape `sh`, drawn in frame `x` in `space` (see [`member_frames`]).
fn hit_shape(st: &crate::DocState, sh: &Shape, x: Xfrm, space: Affine, p: Point, tol: f64) -> Option<Hit> {
    let inv = (space * x.affine()).inverse();
    let local = inv * p;
    match &sh.kind {
        ShapeKind::Group { .. } => {
            // A group is hit when any child is hit; the group is what gets selected.
            for (_, cx, sp) in member_frames(st, sh, x, space).into_iter().rev() {
                let cl = (sp * cx.affine()).inverse() * p;
                if cl.x >= -tol && cl.y >= -tol && cl.x <= cx.width + tol && cl.y <= cx.height + tol {
                    return Some(Hit::Shape { id: sh.id, text: false });
                }
            }
            None
        }
        ShapeKind::Ink { strokes } => {
            let q = space.inverse() * p;
            for s in strokes {
                if s.points.iter().any(|[px, py, _]| (Point::new(*px, *py) - q).hypot() <= tol + s.width) {
                    return Some(Hit::Shape { id: sh.id, text: false });
                }
            }
            None
        }
        _ => {
            if sh.is_line() {
                let geo = kition_slide_render::shape_geometry(sh, x.width, x.height);
                let lw = sh.line.as_ref().and_then(|l| l.width).unwrap_or(1.0);
                if kition_slide_geom::near_path(&geo.outline(), local, tol.max(lw)) {
                    return Some(Hit::Shape { id: sh.id, text: false });
                }
                return None;
            }
            let inside = local.x >= -tol && local.y >= -tol && local.x <= x.width + tol && local.y <= x.height + tol;
            if !inside {
                return None;
            }
            let has_text = matches!(sh.kind, ShapeKind::Shape) && (sh.text.as_ref().is_some_and(|t| !t.is_empty()) || sh.ph.is_some() || sh.text_box);
            // Empty interiors of unfilled, text-less shapes don't catch clicks.
            let filled = !matches!(sh.fill, Some(kition_slide_model::Fill::None)) || sh.style.is_some();
            let geo = kition_slide_render::shape_geometry(sh, x.width, x.height);
            let in_geo = {
                use kition_slide_geom::KurboShape;
                geo.outline().winding(local) != 0 || kition_slide_geom::near_path(&geo.outline(), local, tol)
            };
            if has_text
                || sh.ph.is_some()
                || matches!(
                    sh.kind,
                    ShapeKind::Picture { .. } | ShapeKind::Table(_) | ShapeKind::Chart(_) | ShapeKind::Media(_) | ShapeKind::Opaque { .. }
                )
                || (filled && in_geo)
                || kition_slide_geom::near_path(&geo.outline(), local, tol)
            {
                return Some(Hit::Shape { id: sh.id, text: has_text || matches!(sh.kind, ShapeKind::Shape) });
            }
            None
        }
    }
}

/// Text position under slide point `p` in shape `sh`.
pub fn text_pos(st: &crate::DocState, sh: &Shape, p: Point) -> (usize, usize) {
    let x = xfrm_of(&st.doc, &st.selection, sh);
    let cell = st.selection.text.as_ref().filter(|t| t.shape == sh.id).and_then(|t| t.cell);
    let t = TextSel { shape: sh.id, cell, ..Default::default() };
    match cmd::text::layout_for(st, &t) {
        Some(l) => {
            // The text's own transform: flips don't mirror text, vertical text is turned.
            let tr = cell
                .and_then(|cell| cmd::table::cell_rect(st, sh.id, cell))
                .unwrap_or_else(|| kition_slide_render::shape_geometry(sh, x.width, x.height).text_rect);
            let local = kition_slide_render::text_transform(shape_affine(st, sh), tr, l.rotation).inverse() * p;
            let h = l.hit(local);
            (h.para, h.ch)
        }
        None => (0, 0),
    }
}

/// Row heights of table `t` as drawn: rows grow to fit their text.
pub fn table_rows(st: &crate::DocState, t: &kition_slide_model::Table) -> Vec<f64> {
    cmd::table_drawn_heights(&st.doc, &st.selection, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_corner_and_flip() {
        let o = Xfrm::new(100.0, 100.0, 100.0, 50.0);
        let n = resize_box(&o, 4, Vec2::new(20.0, 10.0), false, false);
        assert!((n.x - 100.0).abs() < 1e-9 && (n.width - 120.0).abs() < 1e-9 && (n.height - 60.0).abs() < 1e-9);
        let n = resize_box(&o, 0, Vec2::new(10.0, 10.0), false, false);
        assert!((n.x - 110.0).abs() < 1e-9 && (n.width - 90.0).abs() < 1e-9);
        let n = resize_box(&o, 3, Vec2::new(-150.0, 0.0), false, false);
        assert!(n.flip_h && (n.width - 50.0).abs() < 1e-9 && (n.x - 50.0).abs() < 1e-9);
        let n = resize_box(&o, 4, Vec2::new(100.0, 0.0), true, false);
        assert!((n.width / n.height - 2.0).abs() < 1e-9);
        let n = resize_box(&o, 3, Vec2::new(10.0, 0.0), false, true);
        assert!((n.width - 120.0).abs() < 1e-9 && (n.x - 90.0).abs() < 1e-9);
    }

    #[test]
    fn resize_rotated_keeps_opposite_corner() {
        let o = Xfrm { x: 100.0, y: 100.0, width: 100.0, height: 50.0, rotation: 90.0, ..Default::default() };
        let anchor = o.affine() * Point::new(0.0, 0.0);
        let n = resize_box(&o, 4, Vec2::new(-10.0, 30.0), false, false);
        let anchor2 = n.affine() * Point::new(0.0, 0.0);
        assert!((anchor - anchor2).hypot() < 1e-6, "{anchor:?} {anchor2:?}");
    }
}
