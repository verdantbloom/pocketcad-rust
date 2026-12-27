//! Meshes, the primitives of the shared format, polygons and measures. No kernel and no browser here.

pub mod angle;
pub mod matrix;
pub mod mesh;
pub mod polygon;
pub mod primitives;

pub use matrix::Affine;
pub use mesh::{Aabb, Face, Mesh};

pub type Vec2 = [f64; 2];
pub type Vec3 = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BooleanOp {
    Union,
    /// The first solid minus all others.
    Subtract,
    Intersect,
}
