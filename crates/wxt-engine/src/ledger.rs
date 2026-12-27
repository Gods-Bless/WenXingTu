//! Storage ports. Only a successful first authorize_send may cause a network
//! request. Replaying a read or reservation never transfers that permission.
use std::{future::Future, pin::Pin};

use wxt_domain::{AttemptId, StudentId, StudentProfile, TurnId, Usage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    Invalid,
    NotFound,
    Conflict,
    BudgetExceeded,
    Unavailable,
    Corrupt,
    Incompatible,
    Busy,
    Closed,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "storage: {self:?}")
    }
}

impl std::error::Error for StoreError {}

pub type StoreFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, StoreError>> + Send + 'a>>;

/// Per account, or per (account, student). M0 counts cumulative local usage.
/// Amounts and token counts must fit a signed SQLite integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub max_cost_micros: u64,
    pub max_tokens: u64,
    pub max_requests: u64,
}

impl Default for Limit {
    fn default() -> Self {
        Self {
            max_cost_micros: i64::MAX as u64,
            max_tokens: i64::MAX as u64,
            max_requests: i64::MAX as u64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub cost_micros: u64,
    pub tokens: u64,
    pub requests: u64,
}

impl Totals {
    pub fn add_usage(&mut self, usage: Usage) -> Result<(), StoreError> {
        let cost_micros = self
            .cost_micros
            .checked_add(usage.cost_micros)
            .ok_or(StoreError::BudgetExceeded)?;
        let tokens = self
            .tokens
            .checked_add(usage.input_tokens)
            .and_then(|n| n.checked_add(usage.output_tokens))
            .ok_or(StoreError::BudgetExceeded)?;
        let requests = self
            .requests
            .checked_add(1)
            .ok_or(StoreError::BudgetExceeded)?;
        *self = Self {
            cost_micros,
            tokens,
            requests,
        };
        Ok(())
    }
}

impl Limit {
    pub fn check(self, mut used: Totals, next: Usage) -> Result<(), StoreError> {
        used.add_usage(next)?;
        if used.cost_micros > self.max_cost_micros
            || used.tokens > self.max_tokens
            || used.requests > self.max_requests
        {
            return Err(StoreError::BudgetExceeded);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reservation {
    pub attempt_id: AttemptId,
    pub turn_id: TurnId,
    pub student_id: StudentId,
    /// Stable non-secret local account identifier. Never the API key.
    pub account: String,
    pub model: String,
    pub estimated: Usage,
    pub account_limit: Limit,
    pub student_limit: Limit,
}

fn validate_usage(usage: Usage) -> Result<(), StoreError> {
    if usage.cost_micros > i64::MAX as u64
        || !matches!(usage.input_tokens.checked_add(usage.output_tokens), Some(t) if t <= i64::MAX as u64)
    {
        return Err(StoreError::Invalid);
    }
    Ok(())
}

impl Reservation {
    pub fn validate(&self) -> Result<(), StoreError> {
        validate_usage(self.estimated)?;
        if [
            &self.attempt_id.0,
            &self.turn_id.0,
            &self.student_id.0,
            &self.account,
            &self.model,
        ]
        .iter()
        .any(|s| s.trim().is_empty() || s.len() > 256 || s.chars().any(char::is_control))
            || [self.account_limit, self.student_limit]
                .iter()
                .any(|l| l.max_cost_micros.max(l.max_requests).max(l.max_tokens) > i64::MAX as u64)
        {
            return Err(StoreError::Invalid);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptState {
    Reserved,
    MayHaveSent,
    Pending,
    Released,
    Settled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub reservation: Reservation,
    pub state: AttemptState,
    pub actual: Option<Usage>,
}

impl Attempt {
    pub fn reserved(reservation: Reservation) -> Self {
        Self {
            reservation,
            state: AttemptState::Reserved,
            actual: None,
        }
    }

    pub fn accounted_usage(&self) -> Option<Usage> {
        (self.state != AttemptState::Released)
            .then_some(self.actual.unwrap_or(self.reservation.estimated))
    }

    pub fn authorize_send(&mut self) -> bool {
        if self.state != AttemptState::Reserved {
            return false;
        }
        self.state = AttemptState::MayHaveSent;
        true
    }

    pub fn cancel(&mut self) {
        self.state = match self.state {
            AttemptState::Reserved => AttemptState::Released,
            AttemptState::MayHaveSent => AttemptState::Pending,
            state => state,
        };
    }

    pub fn settle(&mut self, usage: Usage) -> Result<(), StoreError> {
        validate_usage(usage)?;
        match self.state {
            AttemptState::MayHaveSent | AttemptState::Pending => {
                self.actual = Some(usage);
                self.state = AttemptState::Settled;
                Ok(())
            }
            AttemptState::Settled if self.actual == Some(usage) => Ok(()),
            _ => Err(StoreError::Conflict),
        }
    }
}

pub trait UsageLedger: Send + Sync {
    fn reserve(&self, request: Reservation) -> StoreFuture<'_, Attempt>;
    fn authorize_send(&self, id: AttemptId) -> StoreFuture<'_, bool>;
    /// Also used for an interrupted response with unknown usage.
    fn cancel(&self, id: AttemptId) -> StoreFuture<'_, Attempt>;
    fn settle(&self, id: AttemptId, actual: Usage) -> StoreFuture<'_, Attempt>;
    fn get(&self, id: AttemptId) -> StoreFuture<'_, Option<Attempt>>;
}

pub trait ProfileRepository: Send + Sync {
    /// Start at version 1, increment once for each change. Exact replay is a no-op.
    fn save_profile(&self, profile: StudentProfile) -> StoreFuture<'_, StudentProfile>;
    fn get_profile(&self, id: StudentId) -> StoreFuture<'_, Option<StudentProfile>>;
}

/// Only explicit choices and a numeric reference to the host credential store.
/// The secret itself never crosses this boundary.
pub trait SettingsStore: Send + Sync {
    fn save_preferences(
        &self,
        id: StudentId,
        preferences: wxt_domain::Preferences,
    ) -> StoreFuture<'_, ()>;
    fn get_preferences(&self, id: StudentId) -> StoreFuture<'_, Option<wxt_domain::Preferences>>;
    fn bind_credential(&self, account: String, slot: u32) -> StoreFuture<'_, ()>;
    fn credential_slot(&self, account: String) -> StoreFuture<'_, Option<u32>>;
}
