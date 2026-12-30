use serde::{Deserialize, Serialize};

use crate::case::CaseMode;
use crate::chinese::ChineseVariant;
use crate::numbering::Numbering;
use crate::width::WidthOptions;

/// Which part of the name a rule changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    #[default]
    Stem,
    Extension,
    Full,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Occurrence {
    #[default]
    All,
    First,
    Last,
}

/// Insertion point, counted in user-visible characters (grapheme clusters).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "at", content = "index")]
pub enum Position {
    Start,
    #[default]
    End,
    FromStart(usize),
    FromEnd(usize),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionMode {
    #[default]
    Lower,
    Upper,
    Replace,
    Append,
    Remove,
    /// Lower case, with one spelling per format: `JPEG` becomes `jpg`.
    Unify,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalForm {
    /// Composed characters, what Windows programs normally write.
    #[default]
    Nfc,
    /// Also replaces compatibility characters: ① becomes 1, ㎏ becomes kg.
    Nfkc,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Action {
    Replace {
        find: String,
        replace: String,
        #[serde(default)]
        case_sensitive: bool,
        #[serde(default)]
        occurrence: Occurrence,
    },
    /// Takes every occurrence of `text` out of the name.
    RemoveText {
        text: String,
        #[serde(default)]
        case_sensitive: bool,
    },
    /// `*` and `?` in `pattern` capture `$1`, `$2`, … for `replacement`.
    Wildcard {
        pattern: String,
        replacement: String,
        #[serde(default)]
        case_sensitive: bool,
    },
    Regex {
        pattern: String,
        replacement: String,
        #[serde(default)]
        case_sensitive: bool,
        #[serde(default)]
        first_only: bool,
    },
    /// Prefix, suffix or insertion. `text` may contain template tokens.
    AddText {
        text: String,
        position: Position,
    },
    /// Removes `count` characters after skipping `skip` from one end.
    Delete {
        skip: usize,
        count: usize,
        #[serde(default)]
        from_end: bool,
    },
    /// Keeps only `count` characters after skipping `skip` from one end.
    Keep {
        skip: usize,
        count: usize,
        #[serde(default)]
        from_end: bool,
    },
    Number {
        start: i64,
        step: i64,
        padding: usize,
        separator: String,
        position: Position,
        #[serde(default)]
        per_folder: bool,
        #[serde(default, skip_serializing_if = "Numbering::is_plain")]
        numbering: Numbering,
    },
    Case {
        mode: CaseMode,
    },
    Width {
        to_full: bool,
        #[serde(default)]
        options: WidthOptions,
    },
    Extension {
        mode: ExtensionMode,
        #[serde(default)]
        value: String,
    },
    /// Replaces the targeted part with an expanded template.
    Template {
        template: String,
        /// How its counters count.
        #[serde(default, skip_serializing_if = "Numbering::is_plain")]
        numbering: Numbering,
    },
    Cleanup {
        #[serde(default)]
        trim: bool,
        #[serde(default)]
        collapse_spaces: bool,
        #[serde(default)]
        remove_copy_suffix: bool,
        #[serde(default)]
        remove_shortcut_suffix: bool,
        #[serde(default)]
        remove_urls: bool,
        /// `__` becomes `_`; likewise for `-` and `.`.
        #[serde(default)]
        collapse_separators: bool,
    },
    /// Takes text off the very start and the very end only.
    RemoveAffix {
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        suffix: String,
        #[serde(default)]
        case_sensitive: bool,
    },
    /// Removes everything before (or after) the first place `marker` occurs.
    Cut {
        marker: String,
        after: bool,
        #[serde(default)]
        include_marker: bool,
        #[serde(default)]
        case_sensitive: bool,
    },
    /// Removes pairs of brackets with what is between them.
    Brackets {
        #[serde(default)]
        round: bool,
        #[serde(default)]
        square: bool,
        #[serde(default)]
        curly: bool,
        #[serde(default)]
        corner: bool,
        /// Only the marks go; the text between them stays.
        #[serde(default)]
        keep_content: bool,
    },
    /// Removes a number at the start or the end.
    TrimDigits {
        #[serde(default)]
        start: bool,
        #[serde(default)]
        end: bool,
        /// Also the separators that joined it to the rest.
        #[serde(default)]
        separators: bool,
    },
    /// Turns runs of the chosen separators into `to`.
    Separators {
        #[serde(default)]
        space: bool,
        #[serde(default)]
        underscore: bool,
        #[serde(default)]
        hyphen: bool,
        #[serde(default)]
        dot: bool,
        to: String,
    },
    /// Fills numbers already in the name with zeros up to `width` digits.
    PadNumbers {
        width: usize,
        #[serde(default)]
        occurrence: Occurrence,
    },
    Normalize {
        form: NormalForm,
    },
    Chinese {
        to: ChineseVariant,
    },
}

impl Action {
    /// Builds the name from a template, numbering in the order of the list.
    pub fn template(source: impl Into<String>) -> Action {
        Action::Template {
            template: source.into(),
            numbering: Numbering::default(),
        }
    }

    /// Where the action belongs when a tool, not the user, places it: text
    /// recognised in the original names goes first, then clean-up, then what
    /// adds to the name.
    pub fn stage(&self) -> u8 {
        match self {
            Action::RemoveAffix { .. } => 0,
            Action::Normalize { .. } => 1,
            Action::Width { .. } => 2,
            Action::Cleanup {
                remove_urls: true, ..
            } => 3,
            Action::Cleanup {
                remove_copy_suffix,
                remove_shortcut_suffix,
                ..
            } if *remove_copy_suffix || *remove_shortcut_suffix => 4,
            Action::Brackets { .. } => 5,
            Action::Chinese { .. } => 6,
            Action::Replace { .. }
            | Action::RemoveText { .. }
            | Action::Wildcard { .. }
            | Action::Regex { .. }
            | Action::Delete { .. }
            | Action::Keep { .. }
            | Action::Cut { .. } => 7,
            Action::TrimDigits { .. } => 8,
            Action::Separators { .. } => 9,
            Action::Cleanup { .. } => 10,
            Action::PadNumbers { .. } => 11,
            Action::Case { .. } => 12,
            Action::Template { .. } => 13,
            Action::AddText { .. } => 14,
            Action::Number { .. } => 15,
            Action::Extension { .. } => 16,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub target: Target,
    pub action: Action,
}

fn enabled_by_default() -> bool {
    true
}

impl Rule {
    pub fn new(action: Action) -> Self {
        Rule {
            enabled: true,
            target: Target::Stem,
            action,
        }
    }

    pub fn on(target: Target, action: Action) -> Self {
        Rule {
            enabled: true,
            target,
            action,
        }
    }
}
