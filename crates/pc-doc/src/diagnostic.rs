use std::fmt;

/// Error codes of the shared format, plus `Kernel` for a failure while calculating the solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    Invalid,
    /// The file needs something this app does not have.
    Unsupported,
    /// A sketch has no usable closed outline.
    Profile,
    /// A round or bevel names an edge that is not there any more.
    BrokenRef,
    /// A round or bevel does not fit.
    Rim,
    EmptyResult,
    Kernel,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invalid => "E_INVALID",
            Self::Unsupported => "E_UNSUPPORTED",
            Self::Profile => "E_PROFILE",
            Self::BrokenRef => "E_BROKEN_REF",
            Self::Rim => "E_RIM",
            Self::EmptyResult => "E_EMPTY_RESULT",
            Self::Kernel => "E_KERNEL",
        }
    }
}

/// One problem, as a sentence for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: ErrorCode,
    /// The offending feature, when there is one. The message always contains it too.
    pub feature: Option<String>,
    pub message: String,
}

impl Diagnostic {
    pub fn document(message: impl Into<String>) -> Self {
        Self { code: ErrorCode::Invalid, feature: None, message: message.into() }
    }

    pub fn feature(code: ErrorCode, id: &str, message: impl fmt::Display) -> Self {
        Self { code, feature: Some(id.into()), message: format!("Feature \"{id}\": {message}") }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}
