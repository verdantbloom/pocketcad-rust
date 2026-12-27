//! Every text of the interface. Messages about documents come from the crates below.

use pc_doc::FeatureType;

pub const NEW: &str = "New";
pub const OPEN: &str = "Open";
pub const SAVE: &str = "Save";
pub const EXPORT_STL: &str = "Export STL";
pub const FIT: &str = "Fit";
pub const VIEW: &str = "View";
pub const PERSPECTIVE: &str = "Perspective";
pub const HELP: &str = "Help";
pub const FEEDBACK: &str = "Feedback";
pub const NO_FEEDBACK: &str = "The feedback form did not load";
pub const RELOAD: &str = "Reload the page to try again.";
pub const CLOSE: &str = "Close";
pub const NAME: &str = "Name";
pub const FEATURES: &str = "Features";
pub const ADD: &str = "Add step";
pub const DELETE_LAST: &str = "Delete last";
pub const RESULT: &str = "result";
pub const SET_ROOT: &str = "Show as result";
pub const IS_ROOT: &str = "This step is the result: it is shown and exported.";
pub const FAILED: &str = "error";
pub const BLOCKED: &str = "blocked";
pub const INPUT: &str = "Input";
pub const BASE: &str = "Base";
pub const CUT: &str = "Cut away";
pub const ADD_INPUT: &str = "Add input";
pub const REMOVE: &str = "Remove";
pub const POINTS: &str = "Points, one \"x, y\" per line";
pub const MOVE: &str = "Move";
pub const TURN: &str = "Turn, about X then Y then Z";
pub const NO_RESULT: &str = "No result";
pub const NO_STL: &str = "No STL was written";
pub const NO_SOLID: &str = "There is no solid to export. The message in the view says why.";
pub const DISCARD_TITLE: &str = "Discard the changes that are not saved?";
pub const DISCARD: &str = "Discard";
pub const KEEP: &str = "Keep editing";
pub const REFUSED: &str = "The change was refused";
pub const UNSAVED: &str = "There are changes that are not saved.";
pub const UNTITLED: &str = "Untitled";
pub const ABOUT: &str = "pocketcad is free software under the 0BSD licence. Files stay on your device. \
    Lengths are in millimetres, angles in degrees, Z is up.";
pub const LICENCES: &str = "Licences of the packages it includes";

pub const HELP_ROWS: [(&str, &str); 7] = [
    ("Turn", "drag"),
    ("Move", "right drag, or Shift + drag"),
    ("Zoom", "wheel, or pinch"),
    ("Fit the part", "F, or double click in the view"),
    ("Views", "0 isometric, 1 to 6 the sides"),
    ("Step a number", "Up and Down in its field, Shift for 10"),
    ("Open, save", "Ctrl+O, Ctrl+S"),
];

pub fn feature_type(kind: FeatureType) -> &'static str {
    match kind {
        FeatureType::Box => "Box",
        FeatureType::Cylinder => "Cylinder",
        FeatureType::Sphere => "Sphere",
        FeatureType::Extrude => "Extrude",
        FeatureType::Transform => "Move / turn",
        FeatureType::Union => "Union",
        FeatureType::Subtract => "Subtract",
        FeatureType::Intersect => "Intersect",
        FeatureType::Sketch => "Sketch",
        FeatureType::Pad => "Pad",
    }
}

pub fn not_opened(name: &str) -> String {
    format!("\"{name}\" was not opened")
}

pub fn not_a_number(text: &str) -> String {
    if text.is_empty() { "Enter a number.".into() } else { format!("\"{text}\" is not a number.") }
}

pub fn bad_point(line: usize) -> String {
    format!("Line {line} must be two numbers, such as 10, 5.")
}
