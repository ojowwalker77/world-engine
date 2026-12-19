//! An orthographic camera looking down at the land from a fixed slant, the diorama view.
//! Matrices are column-major, as the GPU reads them; depth runs 0..1 as wgpu wants.

/// A 4x4 matrix, columns first.
pub type Mat4 = [[f32; 4]; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The point on the ground at the middle of the screen, metres.
    pub target: [f32; 3],
    /// Turn around the vertical, radians; 0 looks north (towards -z).
    pub yaw: f32,
    /// How far the view tilts down from level, radians.
    pub pitch: f32,
    /// Half the height of the view, metres: smaller is closer.
    pub half_height: f32,
}

impl Camera {
    /// A view that frames a box of land.
    pub fn framing(lo: [f32; 3], hi: [f32; 3]) -> Self {
        let span = (hi[0] - lo[0]).max(hi[2] - lo[2]);
        Self {
            target: [
                (lo[0] + hi[0]) / 2.0,
                (lo[1] + hi[1]) / 2.0,
                (lo[2] + hi[2]) / 2.0,
            ],
            yaw: std::f32::consts::FRAC_PI_4,
            pitch: 30f32.to_radians(),
            half_height: span * 0.42,
        }
    }

    /// Which way the camera looks.
    fn forward(&self) -> [f32; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [-sy * cp, -sp, -cy * cp]
    }

    /// Move the target across the ground by a screen-space amount, in metres.
    pub fn pan(&mut self, right_m: f32, up_m: f32) {
        let (sy, cy) = self.yaw.sin_cos();
        // Right along the ground, and "up the screen" along the ground away from the camera.
        let right = [cy, 0.0, -sy];
        let away = [-sy, 0.0, -cy];
        let k = 1.0 / self.pitch.sin().max(0.2);
        for a in 0..3 {
            self.target[a] += right[a] * right_m + away[a] * up_m * k;
        }
    }

    /// The matrix that takes a world point to clip space, for a screen of this shape.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let f = self.forward();
        let dist = 1000.0;
        let eye = [
            self.target[0] - f[0] * dist,
            self.target[1] - f[1] * dist,
            self.target[2] - f[2] * dist,
        ];
        let view = look_at(eye, f, [0.0, 1.0, 0.0]);
        let h = self.half_height;
        let w = h * aspect;
        let proj = ortho(-w, w, -h, h, 1.0, 2.0 * dist);
        mul(proj, view)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    a.map(|v| v / l)
}

/// Right-handed view matrix from an eye and a looking direction.
fn look_at(eye: [f32; 3], forward: [f32; 3], up: [f32; 3]) -> Mat4 {
    let f = unit(forward);
    let s = unit(cross(f, up));
    let u = cross(s, f);
    [
        [s[0], u[0], -f[0], 0.0],
        [s[1], u[1], -f[1], 0.0],
        [s[2], u[2], -f[2], 0.0],
        [-dot(s, eye), -dot(u, eye), dot(f, eye), 1.0],
    ]
}

/// Right-handed orthographic projection with depth 0 at `near` and 1 at `far`.
fn ortho(l: f32, r: f32, b: f32, t: f32, near: f32, far: f32) -> Mat4 {
    [
        [2.0 / (r - l), 0.0, 0.0, 0.0],
        [0.0, 2.0 / (t - b), 0.0, 0.0],
        [0.0, 0.0, -1.0 / (far - near), 0.0],
        [
            -(r + l) / (r - l),
            -(t + b) / (t - b),
            -near / (far - near),
            1.0,
        ],
    ]
}

fn mul(a: Mat4, b: Mat4) -> Mat4 {
    let mut m = [[0.0; 4]; 4];
    for (c, col) in m.iter_mut().enumerate() {
        for (r, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    m
}

/// Apply a matrix to a point, returning clip coordinates divided by w.
#[cfg(test)]
pub fn project(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    let v = [p[0], p[1], p[2], 1.0];
    let o: [f32; 4] = std::array::from_fn(|r| (0..4).map(|k| m[k][r] * v[k]).sum());
    [o[0] / o[3], o[1] / o[3], o[2] / o[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_lands_mid_screen_and_inside_depth() {
        let cam = Camera::framing([0.0, 0.0, 0.0], [188.0, 12.0, 188.0]);
        let p = project(&cam.view_proj(16.0 / 9.0), cam.target);
        assert!(p[0].abs() < 1e-4 && p[1].abs() < 1e-4, "{p:?}");
        assert!((0.0..=1.0).contains(&p[2]));
    }

    #[test]
    fn whole_land_fits_on_screen() {
        let (lo, hi) = ([0.0, 0.0, 0.0], [188.0, 12.0, 188.0]);
        let cam = Camera::framing(lo, hi);
        let m = cam.view_proj(16.0 / 9.0);
        for x in [lo[0], hi[0]] {
            for y in [lo[1], hi[1]] {
                for z in [lo[2], hi[2]] {
                    let p = project(&m, [x, y, z]);
                    assert!(
                        p[0].abs() <= 1.0 && p[1].abs() <= 1.0,
                        "{x} {y} {z} -> {p:?}"
                    );
                    assert!((0.0..=1.0).contains(&p[2]));
                }
            }
        }
    }

    #[test]
    fn higher_ground_is_higher_on_screen() {
        let cam = Camera::framing([0.0, 0.0, 0.0], [100.0, 10.0, 100.0]);
        let m = cam.view_proj(1.0);
        let low = project(&m, [50.0, 0.0, 50.0]);
        let high = project(&m, [50.0, 10.0, 50.0]);
        assert!(high[1] > low[1]);
    }

    #[test]
    fn panning_right_moves_the_target_right_on_screen() {
        let cam = Camera::framing([0.0, 0.0, 0.0], [100.0, 10.0, 100.0]);
        let m = cam.view_proj(1.0);
        let mut moved = cam;
        moved.pan(10.0, 0.0);
        let p = project(&m, moved.target);
        assert!(p[0] > 0.0 && p[1].abs() < 1e-4, "{p:?}");
    }
}
