use pc_geom::{BooleanOp, Vec2, Vec3};
use pc_sketch::Sketch;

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
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::BASIC.into_iter().chain([Self::Sketch, Self::Pad]).find(|t| t.as_str() == name)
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
        }
    }

    /// Everything but a sketch gives a solid.
    pub fn is_solid(&self) -> bool {
        !matches!(self, Self::Sketch(_))
    }

    /// Ids of the features this one is built from.
    pub fn inputs(&self) -> &[String] {
        match self {
            Self::Transform { input, .. } | Self::Pad { sketch: input, .. } => std::slice::from_ref(input),
            Self::Boolean { inputs, .. } => inputs,
            _ => &[],
        }
    }
}
