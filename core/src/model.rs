use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lesson {
    pub start: i64,
    pub end: i64,
    pub title: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub teacher: String,
    /// what the lesson is about (the event's own title) when `title` is the subject
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub cancelled: bool,
    /// the teacher is marked absent (set by `absence::apply`)
    #[serde(default)]
    pub absent: bool,
}

/// A teacher who is away for a period.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Absence {
    pub teacher: String,
    pub start: i64,
    pub end: i64,
    #[serde(default)]
    pub note: String,
    /// lesson periods (1-based) the teacher is away; empty = the whole period `start..end`
    #[serde(default)]
    pub periods: Vec<u8>,
}

/// What the phone hands to the watch.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    /// local-naive time the phone made this
    pub generated: i64,
    pub lessons: Vec<Lesson>,
    pub absences: Vec<Absence>,
    /// something the user should know (e.g. "Campus Impuls login expired"), empty when all is well
    #[serde(default)]
    pub notice: String,
    /// absences come from Campus Impuls (so "none absent" really means none)
    #[serde(default)]
    pub absences_known: bool,
}

impl Snapshot {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }
    pub fn from_json(s: &str) -> Snapshot {
        serde_json::from_str(s).unwrap_or_default()
    }
}
