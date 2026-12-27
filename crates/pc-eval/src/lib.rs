//! Turns a document into a solid.

pub mod conformance;
mod evaluator;
mod rims;

pub use evaluator::{Evaluation, Evaluator, Solid};
pub use rims::Prism;
