//! Sketches of the shared format, version 2: entities and constraints, closed profiles, and the solver.
//! Nothing here knows about files or the interface.

// "Not small enough" is written as `!(x <= limit)` on purpose, so that NaN fails too.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod corner;
mod equations;
mod linear;
mod model;
mod profile;
mod solver;

pub use corner::{CornerCut, CornerFault, CornerPlan, corner_size, plan_corner, shared_corner};
pub use model::{Constraint, ConstraintType, Entity, EntityKind, Plane, SAME, Sketch, Slot, ValueRule};
pub use profile::{ProfileError, contact, polyline, profile};
pub use solver::{Analysis, Drag, Failure, SOLVED, analyse, residual, solve};
