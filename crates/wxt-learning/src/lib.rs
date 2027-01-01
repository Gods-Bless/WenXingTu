//! Local, deterministic evidence extraction and rebuildable views.
//!
//! Only use an authorized, fully displayed exchange. The caller owns consent,
//! source revision checks, and retrieval of one student's active records.
//! Nothing in this crate performs I/O, calls a model, or stores chat text.
mod catalog;
mod discovery;
pub use catalog::{Definition, Member, definition, definition_at};
pub use discovery::{
    Opportunity, Trigger, allow_extension, discover, display_question, is_current,
};

/// Provider-facing prefix of generated discovery prompts. They are never
/// treated as a student statement, even when the student chose to open one.
pub const SUGGESTED: &str = "请讲解这条星图推荐的问题（题干由系统提供）：";
mod extract;
mod project;
pub use extract::{extract, extract_v1, extract_v2, extract_v3};
pub use project::{Performance, State, Trace, project, render};
use serde::{Deserialize, Serialize};

pub const EXTRACTOR_VERSION: u32 = 6;
pub const PROJECTOR_VERSION: u32 = 1;
pub const CATALOG_VERSION: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Concept,
    Relation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Source {
    Student,
    Teacher,
}

/// Provenance and correctness are independent. A sound quotation is still a
/// quotation. A teacher having shown something never establishes understanding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Support {
    Independent,
    Prompted,
    Quoted,
    Displayed,
}

/// The directly observable event. The extractor deliberately has no
/// "mastered" outcome, even for a convincing explanation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Asked,
    Mentioned,
    Guessed,
    Claimed,
    Explained,
    Applied,
    Transferred,
    Shown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Check {
    Unchecked,
    Consistent,
    Conflicting,
}

/// A local scenario tag, not an excerpt or identifier. Separate contexts
/// matter when deciding whether two examples have already been connected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Context {
    #[default]
    Unspecified,
    Bottle,
    Dew,
    /// Historical spelling for the specific Bottle + Dew comparison.
    Both,
    Window,
    Lens,
    BottleWindow,
    BottleLens,
    DewWindow,
    DewLens,
    WindowLens,
}

/// One entry per (source record, role, object). Labels are public catalog
/// values, never excerpts, automated summaries or interpolated model output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub key: String,
    pub kind: Kind,
    pub label: String,
    pub source: Source,
    #[serde(default)]
    pub context: Context,
    pub support: Support,
    pub action: Action,
    pub conclusion: Check,
    pub reasoning: Check,
    pub extractor_version: u32,
    pub catalog_version: u32,
}

/// A correction must not rewrite teacher observations or certify the words
/// being quoted. The caller persists this edit as a new source revision.
pub fn mark_quoted(e: &mut Evidence) {
    if e.source == Source::Student {
        e.support = Support::Quoted;
    }
}
