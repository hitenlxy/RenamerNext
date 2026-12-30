//! Turns proposed names into a plan and finds everything that could go wrong.
//! Nothing here changes the file system.

mod name;
mod plan;
mod protect;

pub use name::validate_name;
pub use plan::{Check, Plan, PlanEntry, Proposal, RenameRequest, check};
pub use protect::Protection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    MissingValue(&'static str),
    EmptyName,
    IllegalCharacter(char),
    TrailingDotOrSpace,
    ReservedName,
    NameTooLong,
    PathTooLong,
    DuplicateTarget,
    TargetExists,
    DuplicateItem,
    SourceMissing,
    InUse,
    AccessDenied,
    ProtectedLocation,
    UnsupportedPath,
    /// Longer than 260 characters; some older programs cannot open it.
    LongPath,
    LeadingSpaceOrDot,
    ExtensionChanged,
    ReadOnly,
    Link,
    Hidden,
    CaseOnly,
    UsesTemporaryName,
}

impl Issue {
    pub fn severity(&self) -> Severity {
        use Issue::*;
        match self {
            MissingValue(_) | EmptyName | IllegalCharacter(_) | TrailingDotOrSpace
            | ReservedName | NameTooLong | PathTooLong | DuplicateTarget | TargetExists
            | DuplicateItem | SourceMissing | InUse | AccessDenied | ProtectedLocation
            | UnsupportedPath => Severity::Error,
            LongPath | LeadingSpaceOrDot | ExtensionChanged | ReadOnly | Link | Hidden => {
                Severity::Warning
            }
            CaseOnly | UsesTemporaryName => Severity::Info,
        }
    }
}
