//! The `.pcad` document, versions 1 and 2: reading, checking, editing and writing.

mod diagnostic;
mod document;
mod feature;
mod sketch;
mod validate;

pub use diagnostic::{Diagnostic, ErrorCode};
pub use document::{Document, number_to_json};
pub use feature::{Cut, Edges, Feature, FeatureType, Place, Rim, Shape};
pub use pc_geom::BooleanOp;
pub use sketch::{Corner, CornerRefused, Refused, SketchDraft, read_sketch};
pub use validate::{MAX_SEGMENTS, MIN_SEGMENTS};
