//! Every text of the interface. Messages about documents come from the crates below.

use pc_doc::{CornerRefused, Document, FeatureType, Place, Refused, Shape};
use pc_sketch::{Constraint, ConstraintType, CornerFault, EntityKind, Plane, Sketch};

use crate::app::messages;
use crate::panels::show_number;
use crate::rim_panel::Role;
use crate::sketcher::Tool;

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
pub const DELETE: &str = "Delete";
pub const NOT_DELETED: &str = "Other steps are built on this one, or it is the only solid.";
pub const UNDO: &str = "Undo";
pub const REDO: &str = "Redo";
pub const NEW_SKETCH: &str = "New sketch";
pub const EDIT_SKETCH: &str = "Edit sketch";
pub const FINISH: &str = "Finish sketch";
pub const SKETCH: &str = "Sketch";
pub const PLANE: &str = "Plane";
pub const OFFSET: &str = "Offset";
pub const CONSTRUCTION: &str = "Construction";
pub const CONSTRUCTION_HELP: &str = "Construction curves guide the others and are not part of the solid.";
pub const AUTO_LEVEL: &str = "Auto H/V";
pub const AUTO_LEVEL_HELP: &str = "New lines drawn level or upright are kept so, with a constraint.";
pub const MENU: &str = "Menu";
pub const DETAILS: &str = "Details";
pub const PAD: &str = "Pad";
pub const PAD_HELP: &str = "Makes a solid of its own from the sketch. It becomes the result.";
pub const PAD_JOIN: &str = "Pad onto result";
pub const PAD_JOIN_HELP: &str = "Makes a solid from the sketch and joins it to the result.";
pub const POCKET: &str = "Pocket";
pub const POCKET_HELP: &str = "Cuts the shape of the sketch out of the result.";
pub const THROUGH: &str = "Cut through all";
pub const NO_PAD: &str = "This sketch cannot be padded yet";
pub const CONSTRAINTS: &str = "Constraints";
pub const ADD_CONSTRAINT: &str = "Add a constraint";
pub const SELECTED: &str = "Selected";
pub const MEASURE: &str = "only measure";
pub const MEASURE_HELP: &str = "A size that is only measured does not hold anything.";
pub const MEASURE_INSTEAD: &str = "Add it as a measured size";
pub const FULLY: &str = "Fully constrained: 0 degrees of freedom.";
pub const REDUNDANT: &str = "These say something that others say already. Any one of them can go:";
pub const UNSOLVED: &str =
    "The sizes stored in this sketch do not meet its constraints. The next change will move things.";
pub const UNKNOWN: &str = "Unknown";
pub const LOCKED: &str = "This sketch has a constraint of a kind this app does not know, so it can be looked at but not \
    changed. Delete that constraint, marked Unknown in the list, to edit the sketch.";
pub const TOO_SMALL: &str =
    "This size is 0 now. Use \"Same place\" or \"On curve\" instead, or move the parts apart first.";
pub const ROUND: &str = "Round";
pub const BEVEL: &str = "Bevel";
pub const ROUND_CORNER: &str = "Round corner";
pub const BEVEL_CORNER: &str = "Bevel corner";
pub const CORNER_NEEDS: &str = "Select two lines that meet, or the point where they meet.";
pub const EDGES: &str = "Round or bevel edges";
pub const EDGES_TAKEN: &str = "done already";
pub const UPRIGHT_EDGES: &str = "Upright edges are rounded as corners of a sketch, before it is padded.";
pub const OTHER_OPENINGS: &str = "The opening can be done where the sketch lies on the face. For the far end of a hole \
    that goes through, make a second pocket from there.";
pub const NO_OPENING: &str = "The opening cannot be rounded here, because the sketch does not lie on the face that \
    the pocket opens in. Move the sketch to that face with its offset.";
pub const NO_FOOT: &str =
    "The foot cannot be rounded here, because the sketch does not lie on a face of the part.";
pub const NOT_ROUNDED: &str = "This edge cannot be rounded or bevelled";
pub const RADIUS: &str = "Radius";
pub const STEPS: &str = "Steps";
pub const ALONG_FACE: &str = "Into face";
pub const ALONG_WALL: &str = "Along wall";
pub const WHERE: &str = "Where";
pub const WHICH: &str = "Which edges";
pub const SINGLE_SIDES: &str = "Choose single sides";
pub const NO_OUTLINE: &str = "There is no outline to choose from until the sketch is closed.";
pub const ONE_EDGE: &str = "At least one edge has to stay chosen. To take them all away, delete this step.";
pub const PICK_EDGES: &str = "Or click the edges in the view.";
pub const IS_BLOCKED: &str = "This step waits for one before it that has an error.";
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

pub const HELP_ROWS: [(&str, &str); 10] = [
    ("Turn", "drag"),
    ("Move", "right drag, or Shift + drag"),
    ("Zoom", "wheel, or pinch"),
    ("Fit the part", "F, or double click in the view"),
    ("Views", "0 isometric, 1 to 6 the sides"),
    ("Step a number", "Up and Down in its field, Shift for 10"),
    ("Open, save", "Ctrl+O, Ctrl+S"),
    ("Undo, redo", "Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y"),
    ("In a sketch", "click to select, drag to move"),
    ("Stop drawing", "Escape, or the Select tool"),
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
        FeatureType::Round => "Round",
        FeatureType::Bevel => "Bevel",
    }
}

/// Why the edges of a step cannot be rounded.
pub fn no_edges(kind: FeatureType) -> &'static str {
    match kind {
        FeatureType::Sphere => "A sphere has no edges to round.",
        FeatureType::Transform => {
            "Edges cannot be rounded after a move. Select the step that was moved, and do it there."
        }
        _ => {
            "Edges made by joining or cutting cannot be rounded here. Select the box, pad, pocket or other step \
             with the outline, and do it there: for a pocket its opening and floor, for a joined pad its foot."
        }
    }
}

/// Where on an outline, for what the solid is used for.
pub fn place(role: Role, at: Place, plane: Plane) -> &'static str {
    match (role, at) {
        (Role::Cutter, Place::Mouth | Place::Foot) => "Pocket opening",
        (Role::Cutter, _) => "Pocket floor",
        (Role::Boss, Place::Mouth | Place::Foot) => "Foot, where it meets the part",
        (_, Place::Mouth) => "Plane of the sketch, wider above",
        (_, Place::Foot) => "Plane of the sketch, wider below",
        (_, end) => match (plane, end == Place::Top) {
            (Plane::XY, true) => "Top",
            (Plane::XY, false) => "Bottom",
            (Plane::XZ, true) => "End toward -Y",
            (Plane::XZ, false) => "End toward +Y",
            (Plane::YZ, true) => "End toward +X",
            (Plane::YZ, false) => "End toward -X",
        },
    }
}

/// A side of an outline, from its name in the file. `show` hides names when they must not be seen.
pub fn side(doc: &Document, prism: usize, name: &str, show: impl Fn(&str) -> String) -> String {
    match &doc.features()[prism].shape {
        Shape::Pad { sketch, .. } => {
            let sketch = doc.position(sketch).and_then(|i| doc.sketch(i));
            let kind = sketch.and_then(|s| Some(entity(&s.entities[s.find(name)?].kind))).unwrap_or(UNKNOWN);
            format!("{kind} {}", show(name))
        }
        Shape::Extrude { .. } => format!("Side {}", name.parse::<u32>().map_or(0, |n| n + 1)),
        Shape::Box { .. } => {
            let (axis, sign) = name.split_at(1);
            format!("Side toward {sign}{}", axis.to_uppercase())
        }
        _ => "Side".into(),
    }
}

/// A whole outline, known by one of its sides.
pub fn outline(hole: bool, side: &str, count: usize) -> String {
    let what = if hole { "Hole" } else { "Outline" };
    if count > 1 { format!("{what} with {side}") } else { format!("{what}: {side}") }
}

/// Why a corner of a sketch was not rounded or bevelled.
pub fn corner_refused(sketch: &Sketch, why: &CornerRefused) -> String {
    let fault = match why {
        CornerRefused::Other(refused) => return self::refused(sketch, refused),
        CornerRefused::Fault(fault) => fault,
    };
    match fault {
        CornerFault::Locked => LOCKED,
        CornerFault::Unsolved => {
            "Nothing was changed: the sketch does not meet its constraints. Change a size to solve it first."
        }
        CornerFault::Corner => {
            "Nothing was changed: this is no corner of two lines. Choose two lines that end in the same point, where \
             no other line or arc ends. Construction lines do not count."
        }
        CornerFault::Angle => "Nothing was changed: these lines are nearly in line, so there is no corner to cut.",
        CornerFault::Size => "Nothing was changed: the size is too large, or the lines are too short for it.",
        CornerFault::Tangent => {
            "Nothing was changed: a tangent constraint holds this corner. Delete that constraint first."
        }
    }
    .into()
}

/// A new size of a corner that is too large.
pub fn overrun(line: &str) -> String {
    format!("Nothing was changed: this is too large for the line \"{line}\".")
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

pub fn plane(plane: Plane) -> &'static str {
    match plane {
        Plane::XY => "XY, from above",
        Plane::XZ => "XZ, from the front",
        Plane::YZ => "YZ, from the right",
    }
}

/// Along the normal of a sketch, and against it.
pub fn directions(plane: Plane) -> [&'static str; 2] {
    match plane {
        Plane::XY => ["Toward +Z", "Toward -Z"],
        Plane::XZ => ["Toward -Y", "Toward +Y"],
        Plane::YZ => ["Toward +X", "Toward -X"],
    }
}

pub fn tool(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "Select",
        Tool::Line => "Line",
        Tool::Rectangle => "Rectangle",
        Tool::Circle => "Circle",
        Tool::Arc => "Arc",
        Tool::Point => "Point",
    }
}

/// What to do next with a tool, after `placed` clicks.
pub fn hint(tool: Tool, placed: usize) -> &'static str {
    match (tool, placed) {
        (Tool::Select, _) => "Click to select, empty space to clear. Drag to move.",
        (Tool::Line, 0) => "Line: click the first point.",
        (Tool::Line, _) => "Line: click the next point, or the last one again to stop.",
        (Tool::Rectangle, 0) => "Rectangle: click one corner.",
        (Tool::Rectangle, _) => "Rectangle: click the opposite corner.",
        (Tool::Circle, 0) => "Circle: click the centre.",
        (Tool::Circle, _) => "Circle: click how far it reaches.",
        (Tool::Arc, 0) => "Arc: click the centre.",
        (Tool::Arc, 1) => "Arc: click where it starts.",
        (Tool::Arc, _) => "Arc: click where it ends.",
        (Tool::Point, _) => "Point: click where it goes.",
    }
}

pub fn freedom(dof: usize) -> String {
    match dof {
        0 => FULLY.into(),
        1 => "1 degree of freedom: something can still move.".into(),
        n => format!("{n} degrees of freedom: things can still move."),
    }
}

/// The same in the narrow row under the view of a phone.
pub fn short_hint(tool: Tool, placed: usize) -> &'static str {
    match (tool, placed) {
        (Tool::Select, _) => "Tap to select, drag to move.",
        (Tool::Line, 0) => "Tap the first point.",
        (Tool::Line, _) => "Tap the next, or the last to stop.",
        (Tool::Rectangle, 0) => "Tap one corner.",
        (Tool::Rectangle, _) => "Tap the opposite corner.",
        (Tool::Circle | Tool::Arc, 0) => "Tap the centre.",
        (Tool::Circle, _) => "Tap how far it reaches.",
        (Tool::Arc, 1) => "Tap where it starts.",
        (Tool::Arc, _) => "Tap where it ends.",
        (Tool::Point, _) => "Tap where it goes.",
    }
}

pub fn short_freedom(dof: usize) -> String {
    match dof {
        0 => "Fully constrained".into(),
        1 => "1 degree of freedom".into(),
        n => format!("{n} degrees of freedom"),
    }
}

pub fn selected(count: usize) -> String {
    format!("{count} selected")
}

pub fn constraint(kind: ConstraintType) -> &'static str {
    use ConstraintType as T;
    match kind {
        T::Coincident => "Same place",
        T::PointOn => "On curve",
        T::Horizontal => "Horizontal",
        T::Vertical => "Vertical",
        T::Parallel => "Parallel",
        T::Perpendicular => "Square",
        T::Equal => "Equal size",
        T::Tangent => "Tangent",
        T::Symmetric => "Symmetric",
        T::Midpoint => "Midpoint",
        T::Fix => "Fixed",
        T::Distance => "Distance",
        T::DistanceX => "Distance X",
        T::DistanceY => "Distance Y",
        T::Radius => "Radius",
        T::Diameter => "Diameter",
        T::Angle => "Angle",
    }
}

/// What to select for it.
pub fn needs(kind: ConstraintType) -> &'static str {
    use ConstraintType as T;
    match kind {
        T::Coincident => "Select two points.",
        T::PointOn => "Select a point and a line, circle or arc.",
        T::Horizontal | T::Vertical => "Select a line or two points.",
        T::Parallel | T::Perpendicular => "Select two lines.",
        T::Equal => "Select two lines, or two circles or arcs.",
        T::Tangent => "Select a line and a circle or arc, or two circles or arcs.",
        T::Symmetric => "Select two points, then a line or the point in the middle.",
        T::Midpoint => "Select a point and a line.",
        T::Fix => "Select a point.",
        T::Distance => "Select a line, two points, or a point and a line.",
        T::DistanceX | T::DistanceY => "Select a line or two points.",
        T::Radius | T::Diameter => "Select a circle or arc.",
        T::Angle => "Select two lines. It is measured counter-clockwise from the first.",
    }
}

/// The mark in the drawing for a constraint that has no size.
pub fn mark(kind: Option<ConstraintType>) -> &'static str {
    use ConstraintType as T;
    match kind {
        None => "?",
        Some(T::Coincident) => "•",
        Some(T::PointOn) => "on",
        Some(T::Horizontal) => "H",
        Some(T::Vertical) => "V",
        Some(T::Parallel) => "//",
        Some(T::Perpendicular) => "⊥",
        Some(T::Equal) => "=",
        Some(T::Tangent) => "T",
        Some(T::Symmetric) => "S",
        Some(T::Midpoint) => "M",
        Some(T::Fix) => "F",
        Some(_) => "",
    }
}

pub fn unit(kind: ConstraintType) -> &'static str {
    if kind == ConstraintType::Angle { "°" } else { "mm" }
}

pub fn entity(kind: &EntityKind) -> &'static str {
    match kind {
        EntityKind::Point { .. } => "Point",
        EntityKind::Line { .. } => "Line",
        EntityKind::Circle { .. } => "Circle",
        EntityKind::Arc { .. } => "Arc",
    }
}

/// A constraint in words, with the names it holds in quotes.
pub fn describe(sketch: &Sketch, k: &Constraint) -> String {
    let Some(kind) = k.kind else {
        return format!("{UNKNOWN} \"{}\"", k.id);
    };
    let refs: Vec<String> = k.refs.iter().map(|&r| format!("\"{}\"", sketch.entities[r].id)).collect();
    let value = k.value.map_or_else(String::new, |v| format!(" = {} {}", show_number(v), unit(kind)));
    format!("{} of {}{value}", constraint(kind), refs.join(" and "))
}

/// Why a change to a sketch was not made. `sketch` is the one before it.
pub fn refused(sketch: &Sketch, why: &Refused) -> String {
    match why {
        Refused::Conflicting(ids) => {
            let mut list: Vec<String> = sketch
                .constraints
                .iter()
                .filter(|k| ids.contains(&k.id))
                .map(|k| describe(sketch, k))
                .collect();
            if ids.iter().any(|id| sketch.find_constraint(id).is_none()) {
                list.push("the new one".into());
            }
            format!("Nothing was changed: these cannot all be true at once: {}.", list.join("; "))
        }
        Refused::Collapsed => "Nothing was changed: a line or radius would have to shrink to nothing.".into(),
        Refused::ReadOnly(_) => LOCKED.into(),
        Refused::Invalid(problems) => messages(problems.clone()).join(" "),
    }
}
