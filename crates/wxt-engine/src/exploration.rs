//! Navigation is owned by the session, not by model text or terminal buffers.
mod intent;
use crate::{
    EngineError, Result,
    provider::Exchange,
    teaching::{TeachingError, TeachingPolicy},
};
pub use intent::{Intent, ReturnTo, intent};
use wxt_domain::{BranchId, SessionKey, StudentId};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum Mode {
    #[default]
    Solo,
    Joint,
    Consult,
    Review,
}

pub enum Navigate {
    Position,
    Fork,
    Back,
    Return(ReturnTo),
    Mode(Mode),
    /// The host selects the student's own confirmed, explicitly authorized exchanges.
    Restore {
        owner: StudentId,
        exchanges: Vec<Exchange>,
        truncated: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    pub branch: BranchId,
    pub depth: usize,
    pub exchanges: usize,
    pub mode: Mode,
}

pub(crate) struct Trail {
    branch: BranchId,
    pub mode: Mode,
    parents: Vec<(BranchId, Vec<Exchange>, bool)>,
}

impl Trail {
    pub fn new(session: &SessionKey) -> Self {
        Self {
            branch: BranchId(format!("{}-main", session.id)),
            mode: Mode::Solo,
            parents: vec![],
        }
    }
    pub fn position(&self, exchanges: usize) -> Position {
        Position {
            branch: self.branch.clone(),
            depth: self.parents.len(),
            exchanges,
            mode: self.mode,
        }
    }
    pub fn change(
        &mut self,
        action: Navigate,
        fresh: BranchId,
        student: &StudentId,
        history: &mut Vec<Exchange>,
        evicted: &mut bool,
        policy: &TeachingPolicy,
    ) -> Result<Position> {
        match action {
            Navigate::Position => (),
            Navigate::Mode(mode) => self.mode = mode,
            Navigate::Fork => {
                if history.is_empty() || self.parents.len() >= 6 {
                    return Err(EngineError::Invalid);
                }
                // Preserve the exact parent and use the same bounded selector for the child.
                self.parents.push((
                    std::mem::replace(&mut self.branch, fresh),
                    history.clone(),
                    *evicted,
                ));
            }
            Navigate::Return(target) => {
                // Parent snapshots include their ancestors. Choose the earliest
                // matching question, never an incidental mention by a teacher.
                let depth = match target {
                    ReturnTo::Main => 0,
                    ReturnTo::Topic(name) => {
                        if !(2..=32).contains(&name.chars().count()) {
                            return Err(EngineError::Invalid);
                        }
                        let matches =
                            |items: &[Exchange]| items.iter().any(|e| e.question.contains(&name));
                        self.parents
                            .iter()
                            .position(|(_, items, _)| matches(items))
                            .or_else(|| (self.parents.is_empty() && matches(history)).then_some(0))
                            .ok_or(TeachingError::NeedsClarification)?
                    }
                };
                if depth < self.parents.len() {
                    (self.branch, *history, *evicted) = self.parents.remove(depth);
                    self.parents.truncate(depth);
                }
            }
            Navigate::Back => {
                (self.branch, *history, *evicted) =
                    self.parents.pop().ok_or(EngineError::Invalid)?;
            }
            Navigate::Restore {
                owner,
                exchanges,
                truncated,
            } => {
                if &owner != student {
                    return Err(EngineError::Unauthorized);
                }
                if exchanges.is_empty() || exchanges.len() > 8 {
                    return Err(EngineError::Invalid);
                }
                let mut prior = None;
                for e in &exchanges {
                    policy.review_exchange(prior, e)?;
                    prior = Some(e);
                }
                self.parents.clear();
                self.branch = fresh;
                *history = exchanges;
                *evicted = truncated;
            }
        }
        Ok(self.position(history.len()))
    }
}
