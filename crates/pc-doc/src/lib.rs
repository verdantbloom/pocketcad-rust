//! The `.pcad` document, version 1: reading, checking, editing and writing.

mod diagnostic;
mod document;
mod feature;
mod validate;

pub use diagnostic::{Diagnostic, ErrorCode};
pub use document::{Document, number_to_json};
pub use feature::{Feature, FeatureType, Shape};
pub use pc_geom::BooleanOp;
pub use validate::{MAX_SEGMENTS, MIN_SEGMENTS};
