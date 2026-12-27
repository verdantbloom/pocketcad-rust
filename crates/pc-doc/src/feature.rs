use pc_geom::{BooleanOp, Vec2, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub id: String,
    pub shape: Shape,
}

/// What a feature is. Every value has passed validation.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Box { size: Vec3 },
    Cylinder { r: f64, h: f64, segments: u32 },
    Sphere { r: f64, segments: u32 },
    Extrude { points: Vec<Vec2>, h: f64 },
    Transform { input: String, translate: Vec3, rotate: Vec3 },
    Boolean { op: BooleanOp, inputs: Vec<String> },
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
}

impl FeatureType {
    pub const ALL: [Self; 8] = [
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
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == name)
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
        }
    }

    /// Ids of the features this one is built from.
    pub fn inputs(&self) -> &[String] {
        match self {
            Self::Transform { input, .. } => std::slice::from_ref(input),
            Self::Boolean { inputs, .. } => inputs,
            _ => &[],
        }
    }
}
