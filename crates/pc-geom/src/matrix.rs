use crate::Vec3;
use crate::angle::{cos_deg, sin_deg};

/// A rotation followed by a move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    /// Images of the x, y and z axes.
    pub columns: [Vec3; 3],
    pub translate: Vec3,
}

impl Affine {
    /// The format's rule: p' = Rz * Ry * Rx * p + translate, about fixed world axes, in degrees.
    pub fn from_translate_rotate(translate: Vec3, rotate: Vec3) -> Self {
        let (sx, cx) = (sin_deg(rotate[0]), cos_deg(rotate[0]));
        let (sy, cy) = (sin_deg(rotate[1]), cos_deg(rotate[1]));
        let (sz, cz) = (sin_deg(rotate[2]), cos_deg(rotate[2]));
        Self {
            columns: [
                [cz * cy, sz * cy, -sy],
                [cz * sy * sx - sz * cx, sz * sy * sx + cz * cx, cy * sx],
                [cz * sy * cx + sz * sx, sz * sy * cx - cz * sx, cy * cx],
            ],
            translate,
        }
    }

    pub fn apply(&self, p: Vec3) -> Vec3 {
        std::array::from_fn(|k| {
            self.columns[0][k] * p[0]
                + self.columns[1][k] * p[1]
                + self.columns[2][k] * p[2]
                + self.translate[k]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_is_applied_first_then_y_then_z() {
        let m = Affine::from_translate_rotate([100.0, 0.0, 0.0], [90.0, 90.0, 90.0]);
        // y -> z (about X) -> x (about Y) -> y (about Z)
        assert_eq!(m.apply([0.0, 1.0, 0.0]), [100.0, 1.0, 0.0]);
        // x -> x -> -z -> -z
        assert_eq!(m.apply([1.0, 0.0, 0.0]), [100.0, 0.0, -1.0]);
    }

    #[test]
    fn positive_turns_are_counter_clockwise() {
        let turn = |r| Affine::from_translate_rotate([0.0; 3], r);
        assert_eq!(turn([90.0, 0.0, 0.0]).apply([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(turn([0.0, 90.0, 0.0]).apply([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
        assert_eq!(turn([0.0, 0.0, 90.0]).apply([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
    }
}
