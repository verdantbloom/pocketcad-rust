//! Solids and booleans. Everything the app knows about a geometry kernel is in this crate.

mod manifold;

pub use manifold::ManifoldKernel;

use pc_geom::{Affine, BooleanOp, Mesh};

/// What the app needs from a kernel. Errors are sentences without a final full stop.
pub trait Kernel {
    type Solid: Clone;

    /// The mesh must be closed.
    fn import(&self, mesh: &Mesh) -> Result<Self::Solid, String>;
    fn transform(&self, solid: &Self::Solid, by: &Affine) -> Result<Self::Solid, String>;
    /// `solids` must not be empty.
    fn boolean(&self, op: BooleanOp, solids: &[&Self::Solid]) -> Result<Self::Solid, String>;
    /// An empty solid gives an empty mesh.
    fn export(&self, solid: &Self::Solid) -> Mesh;
}
