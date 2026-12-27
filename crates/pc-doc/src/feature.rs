use pc_geom::{BooleanOp, Vec2, Vec3};
use pc_sketch::Sketch;

/// The capabilities of version 2 this app has.
pub(crate) const SKETCH: &str = "sketch";
pub(crate) const RIMS: &str = "rims";

#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub id: String,
    pub shape: Shape,
}

/// What a feature is. Every value has passed validation.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Box {
        size: Vec3,
    },
    Cylinder {
        r: f64,
        h: f64,
        segments: u32,
    },
    Sphere {
        r: f64,
        segments: u32,
    },
    Extrude {
        points: Vec<Vec2>,
        h: f64,
    },
    Transform {
        input: String,
        translate: Vec3,
        rotate: Vec3,
    },
    Boolean {
        op: BooleanOp,
        inputs: Vec<String>,
    },
    /// Not a solid.
    Sketch(Sketch),
    /// From `-h2` to `h` along the normal of the sketch.
    Pad {
        sketch: String,
        h: f64,
        h2: f64,
    },
    Rim(Rim),
}

/// A round or bevel: the outline of a prism, treated where its walls meet an end or pass the sketch plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Rim {
    pub input: String,
    pub at: Place,
    pub cut: Cut,
    pub edges: Edges,
}

/// Where on a prism a rim is. Only a pad has a mouth and a foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Top,
    Bottom,
    /// The sketch plane, wider from below.
    Mouth,
    /// The sketch plane, wider from above.
    Foot,
}

impl Place {
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Mouth, Self::Foot];

    /// The word used in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Mouth => "mouth",
            Self::Foot => "foot",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == name)
    }

    pub fn on_plane(self) -> bool {
        matches!(self, Self::Mouth | Self::Foot)
    }

    /// May one chain hold both?
    pub fn goes_with(self, other: Self) -> bool {
        use Place::{Bottom, Foot, Mouth, Top};
        !matches!(
            (self, other),
            (Top, Mouth) | (Mouth, Top) | (Bottom, Foot) | (Foot, Bottom) | (Mouth, Foot) | (Foot, Mouth)
        )
    }
}

/// The shape of a rim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    Round {
        r: f64,
        segments: u32,
    },
    /// `d` into the end face, `d2` along the wall.
    Bevel {
        d: f64,
        d2: f64,
    },
}

/// Which edges a rim takes.
#[derive(Clone, Debug, PartialEq)]
pub enum Edges {
    All,
    /// Whole loops of a pad, each named by any entity in it.
    Loops(Vec<String>),
    Sides(Vec<String>),
}

impl Edges {
    pub fn names(&self) -> &[String] {
        match self {
            Self::All => &[],
            Self::Loops(names) | Self::Sides(names) => names,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureType {
    Box,
    Cylinder,
    Sphere,
    Extrude,
    Transform,
    Union,
    Subtract,
    Intersect,
    Sketch,
    Pad,
    Round,
    Bevel,
}

impl FeatureType {
    /// The types of version 1, which can be added with starting values.
    pub const BASIC: [Self; 8] = [
        Self::Box,
        Self::Cylinder,
        Self::Sphere,
        Self::Extrude,
        Self::Transform,
        Self::Union,
        Self::Subtract,
        Self::Intersect,
    ];

    /// The word used in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Cylinder => "cylinder",
            Self::Sphere => "sphere",
            Self::Extrude => "extrude",
            Self::Transform => "transform",
            Self::Union => "union",
            Self::Subtract => "subtract",
            Self::Intersect => "intersect",
            Self::Sketch => "sketch",
            Self::Pad => "pad",
            Self::Round => "round",
            Self::Bevel => "bevel",
        }
    }

    /// The capability a document with this type must list. None for the types of version 1.
    pub fn capability(self) -> Option<&'static str> {
        match self {
            Self::Sketch | Self::Pad => Some(SKETCH),
            Self::Round | Self::Bevel => Some(RIMS),
            _ => None,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let second = [Self::Sketch, Self::Pad, Self::Round, Self::Bevel];
        Self::BASIC.into_iter().chain(second).find(|t| t.as_str() == name)
    }
}

impl Shape {
    pub fn feature_type(&self) -> FeatureType {
        match self {
            Self::Box { .. } => FeatureType::Box,
            Self::Cylinder { .. } => FeatureType::Cylinder,
            Self::Sphere { .. } => FeatureType::Sphere,
            Self::Extrude { .. } => FeatureType::Extrude,
            Self::Transform { .. } => FeatureType::Transform,
            Self::Boolean { op: BooleanOp::Union, .. } => FeatureType::Union,
            Self::Boolean { op: BooleanOp::Subtract, .. } => FeatureType::Subtract,
            Self::Boolean { op: BooleanOp::Intersect, .. } => FeatureType::Intersect,
            Self::Sketch(_) => FeatureType::Sketch,
            Self::Pad { .. } => FeatureType::Pad,
            Self::Rim(Rim { cut: Cut::Round { .. }, .. }) => FeatureType::Round,
            Self::Rim(Rim { cut: Cut::Bevel { .. }, .. }) => FeatureType::Bevel,
        }
    }

    /// Everything but a sketch gives a solid.
    pub fn is_solid(&self) -> bool {
        !matches!(self, Self::Sketch(_))
    }

    /// Has walls and end faces whose outline can be rounded, or is a round or bevel on such a solid.
    pub fn is_prism(&self) -> bool {
        matches!(
            self,
            Self::Box { .. } | Self::Cylinder { .. } | Self::Extrude { .. } | Self::Pad { .. } | Self::Rim(_)
        )
    }

    /// Ids of the features this one is built from.
    pub fn inputs(&self) -> &[String] {
        match self {
            Self::Transform { input, .. }
            | Self::Pad { sketch: input, .. }
            | Self::Rim(Rim { input, .. }) => std::slice::from_ref(input),
            Self::Boolean { inputs, .. } => inputs,
            _ => &[],
        }
    }
}
