//! A shape's 3-D rotation: the camera of its `a:scene3d` ([`kition_office_core::camera`]) turns the
//! shape's plane about the shape's centre, and `a:sp3d` gives it depth. Lights, bevels and contours are
//! not drawn.

use kition_office_core::camera::Camera as View;
use kition_office_core::xml::{Element, Xml as _};
use kition_slide_model::Color;
use kition_slide_model::drawingml::{color_in, local};
use kurbo::{Affine, BezPath, ParamCurve as _, PathEl, PathSeg, Point, Shape as _, Vec2};

/// A shape's camera and depth. Lengths are pixels of the output.
pub(crate) struct Camera {
    view: View,
    depth: f64,
    /// The colour of the sides, when it is not the shape's fill.
    pub side: Option<Color>,
}

/// One side of a turned shape with depth, and how lit it is (0 to 1).
pub(crate) struct Side {
    pub path: BezPath,
    pub light: f64,
}

/// A shape as its camera shows it.
pub(crate) struct Turned<'a> {
    camera: &'a Camera,
    flat: Affine,
    centre: Vec2,
    /// Where the shape's own coordinates are drawn, its perspective left out.
    pub m: Affine,
}

impl Camera {
    /// The camera of a shape's 3-D settings as the file has them (`raw`), on a slide `width`
    /// wide drawn at `scale`. None when it looks at the shape from the front.
    pub fn read(raw: &str, width: f64, scale: f64) -> Option<Camera> {
        let view = View::read(raw, width * scale)?;
        let doc = kition_office_core::xml::parse(&format!("<r>{raw}</r>")).ok()?;
        let child = |e: &Element, name: &str| e.qels().find(|c| local(*c) == name).cloned();
        let number = |e: &Element, name: &str| e.qattr(name).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
        let solid = child(&doc.root, "sp3d");
        let depth = solid.as_ref().and_then(|s| number(s, "extrusionH")).unwrap_or(0.0).clamp(0.0, 27_273_042_316_900.0);
        let side = solid.and_then(|s| child(&s, "extrusionClr")).and_then(|c| color_in(&c));
        Some(Camera { view, depth: depth / 12_700.0 * scale, side })
    }

    /// The camera of a shape that is not drawn in perspective: a picture is not bent.
    pub fn without_perspective(self) -> Camera {
        Camera { view: View { eye: None, ..self.view }, ..self }
    }

    /// A `w` x `h` shape drawn with `m`, turned. None when it is seen from its edge.
    pub fn turned(&self, m: Affine, w: f64, h: f64) -> Option<Turned<'_>> {
        let centre = (m * Point::new(w / 2.0, h / 2.0)).to_vec2();
        // Seen from its edge a shape is drawn unturned.
        if self.view.edge_on() || m.determinant().abs() < 1e-12 {
            return None;
        }
        let [x, y, _] = self.view.turn;
        let plane = Affine::new([x[0], y[0], x[1], y[1], 0.0, 0.0]);
        Some(Turned { camera: self, flat: m, centre, m: Affine::translate(centre) * plane * Affine::translate(-centre) * m })
    }
}

impl Turned<'_> {
    /// Where a point of the shape's plane, `back` pixels behind it, is drawn.
    fn seen(&self, p: Point, back: f64) -> Point {
        (self.centre + self.camera.view.seen_behind((self.flat * p).to_vec2() - self.centre, back)).to_point()
    }

    /// `path` so that drawing it with `m` shows it in perspective.
    pub fn bent(&self, path: &BezPath) -> BezPath {
        if self.camera.view.eye.is_none() {
            return path.clone();
        }
        let back = self.m.inverse();
        let at = |p: Point| back * self.seen(p, 0.0);
        // A straight line stays one; a curve is bent in short pieces.
        const PIECES: usize = 8;
        let mut out = BezPath::new();
        let mut last = Point::ZERO;
        let mut start = Point::ZERO;
        let curve = |out: &mut BezPath, seg: PathSeg| {
            for i in 0..PIECES {
                let part = seg.subsegment(i as f64 / PIECES as f64..(i + 1) as f64 / PIECES as f64).to_cubic();
                out.curve_to(at(part.p1), at(part.p2), at(part.p3));
            }
        };
        for el in path.iter() {
            match el {
                PathEl::MoveTo(p) => {
                    out.move_to(at(p));
                    start = p;
                }
                PathEl::LineTo(p) => out.line_to(at(p)),
                PathEl::QuadTo(a, p) => curve(&mut out, PathSeg::Quad(kurbo::QuadBez::new(last, a, p))),
                PathEl::CurveTo(a, b, p) => curve(&mut out, PathSeg::Cubic(kurbo::CubicBez::new(last, a, b, p))),
                PathEl::ClosePath => out.close_path(),
            }
            last = el.end_point().unwrap_or(start);
        }
        out
    }

    /// The sides of `path`'s depth in output pixels, those that face away first. The shape's face
    /// covers what it hides of them. None without depth, or when the shape is seen from behind.
    pub fn sides(&self, path: &BezPath) -> Vec<Side> {
        let (depth, turn) = (self.camera.depth, self.camera.view.turn);
        if depth <= 0.0 || turn[2][2] <= 0.0 {
            return Vec::new();
        }
        let mut lines: Vec<(Point, Point)> = Vec::new();
        let (mut last, mut start) = (Point::ZERO, Point::ZERO);
        let fine = 0.2 / crate::scale_of(self.flat).max(1e-6);
        kurbo::flatten(path.iter(), fine, |el| match el {
            PathEl::MoveTo(p) => (last, start) = (p, p),
            PathEl::LineTo(p) => {
                lines.push((last, p));
                last = p;
            }
            PathEl::ClosePath => {
                lines.push((last, start));
                last = start;
            }
            _ => {}
        });
        // Which way is out, from the way the outline goes round.
        let round = if path.area() * self.flat.determinant() < 0.0 { -1.0 } else { 1.0 };
        let mut sides: Vec<(bool, Side)> = lines
            .into_iter()
            .filter_map(|(a, b)| {
                let along = self.flat * b - self.flat * a;
                let length = along.hypot();
                if length < 1e-9 {
                    return None;
                }
                let out = Vec2::new(along.y, -along.x) * (round / length);
                let normal = turn.map(|row| row[0] * out.x + row[1] * out.y);
                // Light from above, a little from the left.
                let lit = (-0.4 * normal[0] - 0.7 * normal[1] + 0.6 * normal[2]).max(0.0);
                let mut path = BezPath::new();
                path.move_to(self.seen(a, 0.0));
                path.line_to(self.seen(b, 0.0));
                path.line_to(self.seen(b, depth));
                path.line_to(self.seen(a, depth));
                path.close_path();
                Some((normal[2] > 0.0, Side { path, light: (0.7 + 0.3 * lit).min(1.0) }))
            })
            .collect();
        sides.sort_by_key(|(faces, _)| *faces);
        sides.into_iter().map(|(_, side)| side).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(xml: &str) -> Option<Camera> {
        Camera::read(xml, 960.0, 1.0)
    }

    fn scene(camera: &str) -> String {
        format!(r#"<a:scene3d xmlns:a="urn:a">{camera}<a:lightRig rig="threePt" dir="t"/></a:scene3d>"#)
    }

    fn close(a: Point, b: (f64, f64)) {
        assert!((a.x - b.0).abs() < 0.6 && (a.y - b.1).abs() < 0.6, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_camera_from_the_front_turns_nothing() {
        for front in [
            r#"<a:camera prst="orthographicFront"/>"#,
            r#"<a:camera prst="orthographicFront"><a:rot lat="0" lon="0" rev="0"/></a:camera>"#,
            r#"<a:camera prst="perspectiveFront"/>"#,
            r#"<a:camera prst="obliqueTopRight"/>"#,
        ] {
            assert!(camera(&scene(front)).is_none(), "{front}");
        }
        assert!(camera("").is_none() && camera("<a:scene3d").is_none());
    }

    #[test]
    fn an_isometric_side_keeps_its_height_and_falls_to_the_right() {
        let cam = camera(&scene(r#"<a:camera prst="isometricLeftDown"/>"#)).unwrap();
        let seen = cam.turned(Affine::IDENTITY, 100.0, 100.0).unwrap();
        // 45 degrees about the upright axis, 35 about the level one.
        close(seen.m * Point::new(0.0, 0.0), (50.0 - 35.36, 50.0 - 40.96 - 20.28));
        close(seen.m * Point::new(100.0, 0.0), (50.0 + 35.36, 50.0 - 40.96 + 20.28));
        close(seen.m * Point::new(0.0, 100.0), (50.0 - 35.36, 50.0 + 40.96 - 20.28));
    }

    #[test]
    fn a_shape_laid_down_in_perspective_is_wider_in_front() {
        // The arrow of a timeline: 548.5 by 223.2 points, laid back 70 degrees.
        let xml = scene(r#"<a:camera prst="perspectiveRelaxedModerately" fov="5400000"><a:rot lat="17390630" lon="0" rev="0"/></a:camera>"#);
        let cam = camera(&xml).unwrap();
        let seen = cam.turned(Affine::IDENTITY, 548.5, 223.2).unwrap();
        let mut face = BezPath::new();
        face.move_to((0.0, 55.8));
        face.line_to((548.5, 111.6));
        face.line_to((0.0, 167.4));
        face.close_path();
        let shown: Vec<Point> = seen.bent(&face).iter().filter_map(|el| el.end_point()).map(|p| seen.m * p).collect();
        // Measured in the page another program made of it: 0.90 and 1.12 of the half width.
        assert!((shown[0].x - (274.25 - 0.90 * 274.25)).abs() < 3.0, "{shown:?}");
        close(shown[1], (548.5, 111.6));
        assert!((shown[2].x - (274.25 - 1.12 * 274.25)).abs() < 3.0, "{shown:?}");
        assert!(shown[2].y - shown[0].y < 45.0, "it lies: {shown:?}");
    }

    #[test]
    fn depth_shows_the_sides_that_are_turned_to_the_viewer() {
        let xml = scene(r#"<a:camera prst="orthographicFront"><a:rot lat="19800000" lon="0" rev="0"/></a:camera>"#)
            + r#"<a:sp3d xmlns:a="urn:a" extrusionH="254000"><a:extrusionClr><a:srgbClr val="FF0000"/></a:extrusionClr></a:sp3d>"#;
        let cam = camera(&xml).unwrap();
        assert!(cam.side.is_some());
        let seen = cam.turned(Affine::IDENTITY, 100.0, 100.0).unwrap();
        let sides = seen.sides(&kurbo::Rect::new(0.0, 0.0, 100.0, 100.0).to_path(0.1));
        // Laid back 30 degrees the lower side comes last, 20 points deep, from the lower edge down.
        let low = sides.last().unwrap().path.bounding_box();
        assert!(sides.len() == 4 && (low.y0 - 93.3).abs() < 0.1 && (low.height() - 10.0).abs() < 0.1, "{low:?}");
        assert!(
            camera(&scene(r#"<a:camera prst="isometricLeftDown"/>"#))
                .unwrap()
                .turned(Affine::IDENTITY, 1.0, 1.0)
                .unwrap()
                .sides(&BezPath::new())
                .is_empty()
        );
    }

    #[test]
    fn a_heroic_extreme_camera_sees_from_closer_by() {
        // Its own field of view is 80 degrees where the file gives none, so the nearer side is much taller.
        let sides = |preset: &str| {
            let cam = camera(&scene(&format!(r#"<a:camera prst="{preset}"/>"#))).unwrap();
            let seen = cam.turned(Affine::IDENTITY, 400.0, 200.0).unwrap();
            let at = |x: f64, y: f64| seen.seen(Point::new(x, y), 0.0);
            (at(0.0, 200.0).y - at(0.0, 0.0).y, at(400.0, 200.0).y - at(400.0, 0.0).y)
        };
        let (left, right) = sides("perspectiveHeroicExtremeLeftFacing");
        assert!((left / right).max(right / left) > 1.35, "{left} {right}");
        let (left, right) = sides("perspectiveLeft");
        assert!((left / right).max(right / left) < 1.25, "{left} {right}");
    }

    #[test]
    fn a_shape_seen_from_its_edge_is_drawn_unturned() {
        let cam = camera(&scene(r#"<a:camera prst="orthographicFront"><a:rot lat="5400000" lon="0" rev="0"/></a:camera>"#)).unwrap();
        assert!(cam.turned(Affine::IDENTITY, 100.0, 100.0).is_none());
    }
}
