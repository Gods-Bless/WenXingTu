//! Domain facts and legal transitions. No executor, terminal, SQL or provider types.
use std::fmt;

macro_rules! identifiers {
    ($($id:ident),+) => { $(
        #[derive(Clone, Debug, Eq, Hash, PartialEq, PartialOrd, Ord)]
        pub struct $id(pub String);

        impl From<&str> for $id {
            fn from(value: &str) -> Self { Self(value.to_owned()) }
        }

        impl fmt::Display for $id {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) }
        }
    )+ };
}

identifiers!(
    StudentId,
    SessionId,
    BranchId,
    TurnId,
    TaskId,
    AttemptId,
    AnswerVersionId
);

#[derive(Clone, PartialEq, Eq)]
pub struct StudentProfile {
    pub id: StudentId,
    pub nickname: String,
    pub grade: u8,
    pub language: String,
    pub version: u64,
}

impl fmt::Debug for StudentProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StudentProfile")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl StudentProfile {
    pub fn is_valid(&self) -> bool {
        fn valid(s: &str, limit: usize) -> bool {
            !s.trim().is_empty() && s.len() <= limit && !s.chars().any(char::is_control)
        }
        valid(&self.id.0, 256)
            && valid(&self.nickname, 128)
            && valid(&self.language, 32)
            && (1..=12).contains(&self.grade)
            && (1..=i64::MAX as u64).contains(&self.version)
    }
}

/// Opaque session reference. A new incarnation must not accept old receipts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionKey {
    pub id: SessionId,
    pub epoch: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_micros: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    Temporary,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub brief: bool,
    pub allow_extension: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Student,
    Guide,
}

/// Text only in M0. Keep parts ordered so media can be added without changing the turn.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContentPart {
    Text(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub parts: Vec<ContentPart>,
}

impl Message {
    pub fn text(role: Role, content: String) -> Self {
        Self {
            role,
            parts: vec![ContentPart::Text(content)],
        }
    }
    pub fn as_text(&self) -> Option<&str> {
        match self.parts.as_slice() {
            [ContentPart::Text(body)] if !body.trim().is_empty() => Some(body),
            _ => None,
        }
    }
}

/// Sender and receiver both bind a receipt to this identity, never to "the current turn".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerKey {
    pub session: SessionKey,
    pub turn: TurnId,
    pub version: AnswerVersionId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayReceipt {
    pub answer: AnswerKey,
    /// Length of the confirmed UTF-8 prefix. None means outcome unknown.
    pub written: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Created,
    Preparing,
    Generating,
    Reviewing,
    Ready,
    Displaying,
    Completed,
    Partial,
    DisplayUnknown,
    Cancelled,
    TimedOut,
    Blocked,
    Failed,
}

impl Phase {
    pub fn terminal(self) -> bool {
        use Phase::*;
        matches!(
            self,
            Completed | Partial | DisplayUnknown | Cancelled | TimedOut | Blocked | Failed
        )
    }
}

#[derive(Debug)]
pub struct Turn {
    pub id: TurnId,
    phase: Phase,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidTransition;

impl Turn {
    pub fn new(id: TurnId) -> Self {
        Self {
            id,
            phase: Phase::Created,
        }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn advance(&mut self, to: Phase) -> Result<(), InvalidTransition> {
        use Phase::*;
        let allowed = match (self.phase, to) {
            (Created, Preparing)
            | (Preparing, Generating)
            | (Generating, Reviewing)
            | (Reviewing, Ready)
            | (Ready, Displaying)
            | (Displaying, Completed | Partial | DisplayUnknown) => true,
            (from, Cancelled | TimedOut | Failed | Blocked) => {
                !from.terminal() && from != Displaying
            }
            _ => false,
        };
        if !allowed {
            return Err(InvalidTransition);
        }
        self.phase = to;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_or_repeated_transitions_have_no_effect() {
        let mut turn = Turn::new("t".into());
        assert!(turn.advance(Phase::Ready).is_err());
        for next in [
            Phase::Preparing,
            Phase::Generating,
            Phase::Reviewing,
            Phase::Ready,
            Phase::Displaying,
        ] {
            turn.advance(next).unwrap();
        }
        assert!(turn.advance(Phase::Cancelled).is_err());
        turn.advance(Phase::Completed).unwrap();
        for next in [
            Phase::Ready,
            Phase::Completed,
            Phase::Failed,
            Phase::Cancelled,
        ] {
            assert!(turn.advance(next).is_err());
        }
        assert_eq!(turn.phase(), Phase::Completed);
    }

    #[test]
    fn cancelled_is_terminal_even_if_generation_finishes() {
        let mut turn = Turn::new("t".into());
        turn.advance(Phase::Preparing).unwrap();
        turn.advance(Phase::Generating).unwrap();
        turn.advance(Phase::Cancelled).unwrap();
        assert!(turn.advance(Phase::Reviewing).is_err());
        assert_eq!(turn.phase(), Phase::Cancelled);
    }
    #[test]
    fn profile_debug_never_contains_nickname() {
        let mut s = StudentProfile {
            id: "p".into(),
            nickname: "secret-name".into(),
            grade: 6,
            language: "zh-CN".into(),
            version: 1,
        };
        assert!(s.is_valid());
        assert!(!format!("{s:?}").contains("secret-name"));
        s.grade = 0;
        assert!(!s.is_valid());
    }
}
