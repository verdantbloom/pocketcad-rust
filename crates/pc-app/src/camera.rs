use pc_geom::mesh::{dot, sub};
use pc_geom::{Aabb, Vec3};

/// Tangent of half the vertical field of view in perspective.
const HALF_TAN: f64 = 0.315;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardView {
    Iso,
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl StandardView {
    /// In the order of the keys 0 to 6.
    pub const ALL: [Self; 7] =
        [Self::Iso, Self::Front, Self::Back, Self::Left, Self::Right, Self::Top, Self::Bottom];

    pub fn name(self) -> &'static str {
        match self {
            Self::Iso => "Isometric",
            Self::Front => "Front",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
        }
    }

    fn yaw_pitch(self) -> (f64, f64) {
        match self {
            Self::Iso => (-60.0, 30.0),
            Self::Front => (-90.0, 0.0),
            Self::Back => (90.0, 0.0),
            Self::Left => (180.0, 0.0),
            Self::Right => (0.0, 0.0),
            Self::Top => (-90.0, 90.0),
            Self::Bottom => (-90.0, -90.0),
        }
    }
}

/// Turntable camera: a point to look at, two angles with Z always up, and how many millimetres fit in
/// the height of the view. Screen positions are -1..1 from left to right and bottom to top.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    /// Direction from the target to the eye, in degrees.
    pub yaw: f64,
    pub pitch: f64,
    pub height: f64,
    pub perspective: bool,
}

impl Default for Camera {
    fn default() -> Self {
        let (yaw, pitch) = StandardView::Iso.yaw_pitch();
        Self { target: [0.0; 3], yaw, pitch, height: 100.0, perspective: false }
    }
}

impl Camera {
    /// Unit vectors to the right, up and toward the eye.
    pub fn axes(&self) -> [Vec3; 3] {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        [[-sy, cy, 0.0], [-sp * cy, -sp * sy, cp], [cp * cy, cp * sy, sp]]
    }

    pub fn set_view(&mut self, view: StandardView) {
        (self.yaw, self.pitch) = view.yaw_pitch();
    }

    /// Turns by the given degrees while `pivot` stays where it is on the screen.
    pub fn orbit(&mut self, yaw: f64, pitch: f64, pivot: Vec3) {
        let offset = sub(self.target, pivot);
        let seen = self.axes().map(|axis| dot(offset, axis));
        self.yaw = (self.yaw + yaw) % 360.0;
        self.pitch = (self.pitch + pitch).clamp(-90.0, 90.0);
        let axes = self.axes();
        self.target = std::array::from_fn(|k| pivot[k] + (0..3).map(|a| seen[a] * axes[a][k]).sum::<f64>());
    }

    fn slide(&mut self, right: f64, up: f64) {
        let axes = self.axes();
        for (k, t) in self.target.iter_mut().enumerate() {
            *t += right * axes[0][k] + up * axes[1][k];
        }
    }

    /// Moves the picture by fractions of the view height, right and up.
    pub fn pan(&mut self, right: f64, up: f64) {
        self.slide(-right * self.height, -up * self.height);
    }

    /// Scales the visible height while the point under (x, y) stays put.
    pub fn zoom(&mut self, factor: f64, x: f64, y: f64, aspect: f64) {
        let height = (self.height * factor).clamp(1e-3, 1e7);
        let shift = (self.height - height) / 2.0;
        self.slide(x * aspect * shift, y * shift);
        self.height = height;
    }

    pub fn fit(&mut self, bounds: &Aabb, aspect: f64) {
        self.target = bounds.centre();
        self.height = (bounds.diagonal() * 1.1 / aspect.min(1.0)).clamp(1e-3, 1e7);
    }

    /// Where a point is in the view, -1..1 across its height, or None when it is behind the eye.
    pub fn project(&self, p: Vec3) -> Option<[f64; 2]> {
        let offset = sub(p, self.target);
        let [x, y, z] = self.axes().map(|axis| dot(axis, offset) * 2.0 / self.height);
        let distance = 1.0 / HALF_TAN;
        let by = if self.perspective { distance / (distance - z) } else { 1.0 };
        (by > 0.0 && by.is_finite()).then_some([x * by, y * by])
    }

    /// Column-major matrix from millimetres relative to `origin` to clip space. Everything within
    /// `radius` of the target is between the near and far planes (in perspective, if in front of the eye).
    pub fn matrix(&self, origin: Vec3, radius: f64, aspect: f64) -> [f32; 16] {
        let offset = sub(origin, self.target);
        // x, y and z along the eye axes, with the target at zero.
        let [x, y, z] = self.axes().map(|a| [a[0], a[1], a[2], dot(a, offset)]);
        let scale = 2.0 / self.height;
        let clip: [[f64; 4]; 4] = if self.perspective {
            let distance = self.height / 2.0 / HALF_TAN;
            let near = (distance - radius).max(distance / 100.0);
            let far = distance + radius;
            let a = (far + near) / (far - near);
            let b = 2.0 * far * near / (far - near);
            [
                x.map(|v| v * scale / aspect * distance),
                y.map(|v| v * scale * distance),
                [-a * z[0], -a * z[1], -a * z[2], -a * z[3] + a * distance - b],
                [-z[0], -z[1], -z[2], distance - z[3]],
            ]
        } else {
            [
                x.map(|v| v * scale / aspect),
                y.map(|v| v * scale),
                z.map(|v| -v / radius),
                [0.0, 0.0, 0.0, 1.0],
            ]
        };
        std::array::from_fn(|i| clip[i % 4][i / 4] as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(c: &Camera, p: Vec3, aspect: f64) -> Vec3 {
        let m = c.matrix([0.0; 3], 500.0, aspect).map(f64::from);
        let row = |r: usize| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
        [row(0) / row(3), row(1) / row(3), row(2) / row(3)]
    }

    fn cameras() -> [Camera; 2] {
        let c = Camera { target: [3.0, -4.0, 5.0], height: 80.0, ..Default::default() };
        [c.clone(), Camera { perspective: true, ..c }]
    }

    fn near(a: Vec3, b: Vec3) {
        assert!((0..2).all(|k| (a[k] - b[k]).abs() < 1e-5), "{a:?} is not {b:?}");
    }

    #[test]
    fn the_target_is_in_the_middle_and_near_is_in_front() {
        for c in cameras() {
            let at = project(&c, c.target, 1.5);
            near(at, [0.0; 3]);
            let [_, up, back] = c.axes();
            let [x, y] = c.project([8.0, 1.0, 9.0]).expect("in front");
            near([x / 1.5, y, 0.0], project(&c, [8.0, 1.0, 9.0], 1.5));
            let closer = project(&c, std::array::from_fn(|k| c.target[k] + back[k]), 1.5);
            assert!(closer[2] < at[2]);
            assert!(at[2].abs() < 1.0);
            // Half a view height up from the target is the top edge.
            near(project(&c, std::array::from_fn(|k| c.target[k] + 40.0 * up[k]), 1.5), [0.0, 1.0, 0.0]);
        }
    }

    #[test]
    fn orbiting_keeps_the_pivot_in_place() {
        for mut c in cameras() {
            let pivot = [10.0, 2.0, -7.0];
            let before = project(&c, pivot, 1.0);
            c.orbit(33.0, 21.0, pivot);
            near(project(&c, pivot, 1.0), before);
        }
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let [mut c, _] = cameras();
        let axes = c.axes();
        let (x, y, aspect) = (0.5, -0.25, 1.6);
        let point = std::array::from_fn(|k| c.target[k] + 40.0 * (x * aspect * axes[0][k] + y * axes[1][k]));
        near(project(&c, point, aspect), [x, y, 0.0]);
        c.zoom(0.3, x, y, aspect);
        near(project(&c, point, aspect), [x, y, 0.0]);
    }

    #[test]
    fn front_and_top_views_are_the_usual_way_round() {
        let mut c = Camera::default();
        c.set_view(StandardView::Front);
        near(project(&c, [50.0, 9.0, 0.0], 1.0), [1.0, 0.0, 0.0]);
        near(project(&c, [0.0, 9.0, 50.0], 1.0), [0.0, 1.0, 0.0]);
        c.set_view(StandardView::Top);
        near(project(&c, [50.0, 0.0, 3.0], 1.0), [1.0, 0.0, 0.0]);
        near(project(&c, [0.0, 50.0, 3.0], 1.0), [0.0, 1.0, 0.0]);
    }
}
