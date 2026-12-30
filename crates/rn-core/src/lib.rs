//! Pure renaming engine. Nothing in this crate touches the file system.

mod analyze;
mod case;
mod chinese;
mod command;
mod diff;
mod filter;
mod infer;
mod meta;
mod numbering;
mod pick;
mod pipeline;
mod rules;
mod template;
mod tidy;
mod width;

pub use analyze::{Analysis, Finding, NamedItem, Note, Suggestion, analyze};
pub use case::{CaseMode, convert_case};
pub use chinese::{ChineseVariant, convert_chinese, has_simplified};
pub use command::{Clause, Meaning, Question, Unsupported, arrange, read_command};
pub use diff::{Span, changed_spans};
pub use filter::NameFilter;
pub use infer::{Example, infer};
pub use meta::{ExifData, Id3Data, MetaNeeds, Metadata};
pub use numbering::{Existing, NumberOrder, Numbering};
pub use pick::{Edit, Generalize, picked_text, rules_for, snap_to_characters};
pub use pipeline::{ApplyError, Batch, CompileError, NameInput, Pipeline, join_name, split_name};
pub use rules::{Action, ExtensionMode, NormalForm, Occurrence, Position, Rule, Target};
pub use template::{
    Block, Counter, CounterStyle, DEFAULT_DATE_FORMAT, DateSource, ExifField, Id3Field, ImageField,
    TemplateError, is_valid_date_format, parse_template, template_source,
};
pub use tidy::BracketKind;
pub use width::{WidthOptions, to_full_width, to_half_width};
