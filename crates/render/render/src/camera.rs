//! A shape's 3-D rotation: the camera of its `a:scene3d` turns the shape's plane about the shape's
//! centre, and `a:sp3d` gives it depth. Lights, bevels and contours are not drawn.

use kition_office_core::xml::{Element, Xml as _};
use kition_slide_model::Color;
use kition_slide_model::drawingml::{color_in, local};
use kurbo::{Affine, BezPath, ParamCurve as _, PathEl, PathSeg, Point, Shape as _, Vec2};

/// The turns (latitude, longitude, revolution, in 1/60000 degree) of the cameras that have some
/// of their own.
const PRESETS: &[(&str, [i32; 3])] = &[
    ("isometricBottomDown", [2_124_000, 18_882_000, 17_988_000]),
    ("isometricBottomUp", [2_124_000, 2_718_000, 3_612_000]),
    ("isometricLeftDown", [2_100_000, 2_700_000, 0]),
    ("isometricLeftUp", [19_500_000, 2_700_000, 0]),
    ("isometricOffAxis1Left", [1_080_000, 3_840_000, 0]),
    ("isometricOffAxis1Right", [1_080_000, 20_040_000, 0]),
    ("isometricOffAxis1Top", [18_078_000, 18_390_000, 3_456_000]),
    ("isometricOffAxis2Left", [1_080_000, 1_560_000, 0]),
    ("isometricOffAxis2Right", [1_080_000, 17_760_000, 0]),
    ("isometricOffAxis2Top", [18_078_000, 3_210_000, 18_144_000]),
    ("isometricOffAxis3Bottom", [3_522_000, 18_390_000, 18_144_000]),
    ("isometricOffAxis3Left", [20_520_000, 3_840_000, 0]),
    ("isometricOffAxis3Right", [20_520_000, 20_040_000, 0]),
    ("isometricOffAxis4Bottom", [3_522_000, 3_210_000, 3_456_000]),
    ("isometricOffAxis4Left", [20_520_000, 1_560_000, 0]),
    ("isometricOffAxis4Right", [20_520_000, 17_760_000, 0]),
    ("isometricRightDown", [19_500_000, 18_900_000, 0]),
    ("isometricRightUp", [2_100_000, 18_900_000, 0]),
    ("isometricTopDown", [19_476_000, 2_718_000, 17_988_000]),
    ("isometricTopUp", [19_476_000, 18_882_000, 3_612_000]),
    ("perspectiveAbove", [20_400_000, 0, 0]),
    ("perspectiveAboveLeftFacing", [2_358_000, 858_000, 20_466_000]),
    ("perspectiveAboveRightFacing", [2_358_000, 20_742_000, 1_134_000]),
    ("perspectiveBelow", [1_200_000, 0, 0]),
    ("perspectiveContrastingLeftFacing", [624_000, 2_634_000, 21_384_000]),
    ("perspectiveContrastingRightFacing", [624_000, 18_966_000, 216_000]),
    ("perspectiveHeroicExtremeLeftFacing", [486_000, 2_070_000, 21_426_000]),
    ("perspectiveHeroicExtremeRightFacing", [486_000, 19_530_000, 174_000]),
    ("perspectiveHeroicLeftFacing", [20_940_000, 858_000, 156_000]),
    ("perspectiveHeroicRightFacing", [20_940_000, 20_742_000, 21_444_000]),
    ("perspectiveLeft", [0, 1_200_000, 0]),
    ("perspectiveRelaxed", [18_576_000, 0, 0]),
    ("perspectiveRelaxedModerately", [19_488_000, 0, 0]),
    ("perspectiveRight", [0, 20_400_000, 0]),
];

/// Below this share of its area a turned shape is seen from its edge: it is drawn unturned.
const EDGE_ON: f64 = 0.02;

/// A shape's camera and depth. Lengths are pixels of the output.
pub(crate) struct Camera {
    /// The turn: x to the right, y down, z towards the viewer.
    turn: [[f64; 3]; 3],
    /// How far the eye is from the shape's centre; none without perspective.
    eye: Option<f64>,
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
        let doc = kition_office_core::xml::parse(&format!("<r>{raw}</r>")).ok()?;
        let child = |e: &Element, name: &str| e.qels().find(|c| local(*c) == name).cloned();
        let camera = child(&child(&doc.root, "scene3d")?, "camera")?;
        let preset = camera.qattr("prst").unwrap_or_default();
        // An oblique camera leaves the front as it is and slants the depth.
        if preset.starts_with("oblique") || preset.starts_with("legacyOblique") {
            return None;
        }
        let number = |e: &Element, name: &str| e.qattr(name).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
        let angles = match child(&camera, "rot") {
            Some(rot) => ["lat", "lon", "rev"].map(|a| number(&rot, a).unwrap_or(0.0)),
            None => PRESETS.iter().find(|(name, _)| *name == preset)?.1.map(f64::from),
        };
        let [lat, lon, rev] = angles.map(|a| (a / 60_000.0).rem_euclid(360.0).to_radians());
        if [lat, lon, rev].iter().all(|a| a.sin().abs() < 1e-6 && a.cos() > 0.0) {
            return None;
        }
        let ((sa, ca), (so, co), (sr, cr)) = (lat.sin_cos(), lon.sin_cos(), rev.sin_cos());
        // About the upright axis, then the level one, then the line of sight (counter-clockwise).
        let (x, y, z) = ([co, 0.0, -so], [so * sa, ca, co * sa], [so * ca, -sa, co * ca]);
        let mix = |a: f64, b: f64| [a * x[0] + b * y[0], a * x[1] + b * y[1], a * x[2] + b * y[2]];
        let turn = [mix(cr, sr), mix(-sr, cr), z];
        let perspective = preset.starts_with("perspective") || preset.starts_with("legacyPerspective");
        // The field of view (45 degrees unless given) takes in the slide's width.
        let eye = perspective.then(|| {
            let fov = (number(&camera, "fov").unwrap_or(2_700_000.0) / 60_000.0).clamp(1.0, 170.0);
            width / 2.0 * scale / (fov / 2.0).to_radians().tan()
        });
        let solid = child(&doc.root, "sp3d");
        let depth = solid.as_ref().and_then(|s| number(s, "extrusionH")).unwrap_or(0.0).clamp(0.0, 27_273_042_316_900.0);
        let side = solid.and_then(|s| child(&s, "extrusionClr")).and_then(|c| color_in(&c));
        Some(Camera { turn, eye, depth: depth / 12_700.0 * scale, side })
    }

    /// The camera of a shape that is not drawn in perspective: a picture is not bent.
    pub fn without_perspective(self) -> Camera {
        Camera { eye: None, ..self }
    }

    /// A `w` x `h` shape drawn with `m`, turned. None when it is seen from its edge.
    pub fn turned(&self, m: Affine, w: f64, h: f64) -> Option<Turned<'_>> {
        let centre = (m * Point::new(w / 2.0, h / 2.0)).to_vec2();
        let [x, y, _] = self.turn;
        let plane = Affine::new([x[0], y[0], x[1], y[1], 0.0, 0.0]);
        if plane.determinant().abs() < EDGE_ON || m.determinant().abs() < 1e-12 {
            return None;
        }
        Some(Turned { camera: self, flat: m, centre, m: Affine::translate(centre) * plane * Affine::translate(-centre) * m })
    }
}

impl Turned<'_> {
    /// Where a point of the shape's plane, `back` pixels behind it, is drawn.
    fn seen(&self, p: Point, back: f64) -> Point {
        let q = (self.flat * p).to_vec2() - self.centre;
        let at = |row: [f64; 3]| row[0] * q.x + row[1] * q.y - row[2] * back;
        let [x, y, z] = self.camera.turn.map(at);
        // What comes close to the eye stops there.
        let near = self.camera.eye.map_or(1.0, |eye| eye / (eye - z).max(eye * 0.1));
        (self.centre + Vec2::new(x, y) * near).to_point()
    }

    /// `path` so that drawing it with `m` shows it in perspective.
    pub fn bent(&self, path: &BezPath) -> BezPath {
        if self.camera.eye.is_none() {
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
        let (depth, turn) = (self.camera.depth, self.camera.turn);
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
    fn a_shape_seen_from_its_edge_is_drawn_unturned() {
        let cam = camera(&scene(r#"<a:camera prst="orthographicFront"><a:rot lat="5400000" lon="0" rev="0"/></a:camera>"#)).unwrap();
        assert!(cam.turned(Affine::IDENTITY, 100.0, 100.0).is_none());
    }
}
