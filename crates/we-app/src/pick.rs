//! From a point of the picture to the spot on the land under it.
//!
//! The iso renderer looks down at the land from the true-isometric height (35.26 degrees above
//! the ground) along one of eight headings, with no perspective: every pixel of the picture is a
//! parallel ray. The ray of a pixel is walked down from above the highest ground until it passes
//! below the land, then closed in on by halving the step. This matches how the renderer itself
//! places the picture (`viewBasis` and `pick` in the vendored engine).

/// How the renderer looks at the land, and the size of the picture the point is measured in
/// (any unit, as long as the point is measured in the same one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// What is in the middle of the picture, in the renderer's metres.
    pub target: [f64; 3],
    /// One of the renderer's eight headings.
    pub heading: i32,
    /// Metres shown from the top of the picture to the bottom.
    pub view_height: f64,
    pub width: f64,
    pub height: f64,
}

type V3 = [f64; 3];

#[cfg_attr(not(test), allow(dead_code))]
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn along(p: V3, d: V3, k: f64) -> V3 {
    [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k]
}

/// The picture's right, up and towards-the-eye directions for a heading.
fn basis(heading: i32) -> [V3; 3] {
    let h = heading.rem_euclid(we_iso::HEADINGS as i32);
    let turn = h as f64 / we_iso::HEADINGS as f64 * std::f64::consts::TAU;
    let (s, c) = turn.sin_cos();
    let elevation = (std::f64::consts::SQRT_2 / 2.0).atan();
    let (rise, run) = (elevation.sin(), elevation.cos());
    [
        [c, 0.0, -s],
        [-s * rise, run, -c * rise],
        [s * run, rise, c * run],
    ]
}

impl View {
    fn pixels_per_metre(&self) -> f64 {
        self.height / self.view_height.max(1e-6)
    }

    /// Where a place in the world shows in the picture, from its top left corner.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn project(&self, p: V3) -> (f64, f64) {
        let [right, up, _] = basis(self.heading);
        let d = [
            p[0] - self.target[0],
            p[1] - self.target[1],
            p[2] - self.target[2],
        ];
        let k = self.pixels_per_metre();
        (
            self.width / 2.0 + dot(d, right) * k,
            self.height / 2.0 - dot(d, up) * k,
        )
    }

    /// The place on the ground under a point of the picture. `ground(x, z)` gives the height of
    /// the land there, or `None` off the land; `low` and `high` bound every height it gives.
    /// `None` when the ray of that point misses the land.
    pub fn pick(
        &self,
        x: f64,
        y: f64,
        low: f64,
        high: f64,
        ground: impl Fn(f64, f64) -> Option<f64>,
    ) -> Option<V3> {
        let [right, up, to_eye] = basis(self.heading);
        let k = self.pixels_per_metre();
        let start = along(
            along(self.target, right, (x - self.width / 2.0) / k),
            up,
            (self.height / 2.0 - y) / k,
        );
        // The point on the ray at a height.
        let at = |h: f64| along(start, to_eye, (h - start[1]) / to_eye[1]);
        let above = |h: f64| {
            let p = at(h);
            ground(p[0], p[2]).is_none_or(|g| h > g)
        };
        // A quarter metre of height moves the ray about a third of a metre across the land.
        const STEP: f64 = 0.25;
        let mut h = high + STEP;
        while above(h) {
            h -= STEP;
            if h < low - STEP {
                return None;
            }
        }
        let mut step = STEP / 2.0;
        while step > 0.002 {
            if !above(h + step) {
                h += step;
            }
            step /= 2.0;
        }
        Some(at(h))
    }
}

/// A spot in the renderer's metres as decimetres from the map's north-west corner, the way the
/// sim counts: `shift` is how far the renderer moved the land (renderer metres = sim metres +
/// shift), and the sim's metres count from the middle of the first cell of `cell` metres.
/// `None` off a map `size` cells across.
pub fn to_spot(p: V3, shift: f64, cell: f64, size: usize) -> Option<(u16, u16)> {
    let dm = |v: f64| ((v - shift + cell / 2.0) * 10.0).round();
    let (x, y) = (dm(p[0]), dm(p[2]));
    let far = size as f64 * cell * 10.0;
    let inside = |v: f64| v >= 0.0 && v < far && v <= u16::MAX as f64;
    (inside(x) && inside(y)).then_some((x as u16, y as u16))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rolling ground with a ridge, 200 m across, from 0 to 200 in x and z.
    fn hills(x: f64, z: f64) -> Option<f64> {
        if !(0.0..200.0).contains(&x) || !(0.0..200.0).contains(&z) {
            return None;
        }
        Some(10.0 + 6.0 * (x / 23.0).sin() * (z / 31.0).cos() + 0.08 * z)
    }

    #[test]
    fn a_spot_on_the_ground_comes_back_from_its_pixel() {
        for heading in 0..8 {
            for &(view_height, width, height) in &[(80.0, 1280.0, 720.0), (25.0, 2880.0, 1800.0)] {
                let view = View {
                    target: [100.0, 14.0, 100.0],
                    heading,
                    view_height,
                    width,
                    height,
                };
                let mut seen = 0;
                for &(x, z) in &[(100.0, 100.0), (88.5, 112.25), (117.0, 93.0), (97.0, 103.5)] {
                    let p = [x, hills(x, z).unwrap(), z];
                    let (px, py) = view.project(p);
                    if !(0.0..width).contains(&px) || !(0.0..height).contains(&py) {
                        continue;
                    }
                    seen += 1;
                    let q = view.pick(px, py, 0.0, 40.0, hills).expect("hits the land");
                    let miss = (q[0] - x).hypot(q[2] - z);
                    // A ridge in front could hide the spot; then the ray meets that ridge,
                    // which projects back to the same pixel.
                    let (qx, qy) = view.project(q);
                    assert!((qx - px).abs() < 1e-6 && (qy - py).abs() < 1e-6);
                    assert!(
                        miss < 0.02 || hills(q[0], q[2]).unwrap() > p[1],
                        "heading {heading}: {p:?} came back as {q:?}"
                    );
                }
                assert!(seen >= 2);
            }
        }
    }

    #[test]
    fn the_middle_of_the_picture_is_under_the_target_on_flat_ground() {
        let flat = |_: f64, _: f64| Some(5.0);
        let view = View {
            target: [50.0, 5.0, 60.0],
            heading: 3,
            view_height: 40.0,
            width: 800.0,
            height: 600.0,
        };
        let q = view.pick(400.0, 300.0, 0.0, 10.0, flat).unwrap();
        assert!(
            (q[0] - 50.0).abs() < 0.01 && (q[2] - 60.0).abs() < 0.01,
            "{q:?}"
        );
        // Moving up the picture moves away from the eye on the ground.
        let far = view.pick(400.0, 100.0, 0.0, 10.0, flat).unwrap();
        let to_eye = basis(3)[2];
        assert!(dot([far[0] - q[0], 0.0, far[2] - q[2]], to_eye) < 0.0);
    }

    #[test]
    fn the_sky_and_the_sea_past_the_land_pick_nothing() {
        let view = View {
            target: [100.0, 14.0, 100.0],
            heading: 1,
            view_height: 600.0,
            width: 1000.0,
            height: 1000.0,
        };
        assert_eq!(view.pick(2.0, 2.0, 0.0, 40.0, hills), None);
    }

    #[test]
    fn spots_count_in_decimetres_from_the_corner() {
        // 4 m cells: the first cell's middle is sim metre 0, which is 2 m from the corner.
        assert_eq!(to_spot([0.0, 0.0, 0.0], 0.0, 4.0, 128), Some((20, 20)));
        assert_eq!(to_spot([13.0, 0.0, 7.5], 3.0, 4.0, 128), Some((120, 65)));
        assert_eq!(to_spot([-3.0, 0.0, 7.5], 0.0, 4.0, 128), None);
        assert_eq!(to_spot([600.0, 0.0, 7.5], 0.0, 4.0, 128), None);
    }
}
