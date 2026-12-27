//! Deterministic in-memory substitutes for isolated runs and contract tests.
//! Deliberately keeps no prompts, answers or credential values.
use crate::ledger::{
    Attempt, ProfileRepository, Reservation, StoreError, StoreFuture, Totals, UsageLedger,
};
use std::{collections::HashMap, sync::Mutex};
use wxt_domain::{AttemptId, StudentId, StudentProfile, Usage};

#[derive(Default)]
struct Records {
    profiles: HashMap<StudentId, StudentProfile>,
    attempts: HashMap<AttemptId, Attempt>,
}

impl Records {
    fn reserve(&mut self, request: Reservation) -> Result<Attempt, StoreError> {
        request.validate()?;
        // Idempotent retries must work even if this reservation exhausted the limit.
        if let Some(old) = self.attempts.get(&request.attempt_id) {
            return if old.reservation == request {
                Ok(old.clone())
            } else {
                Err(StoreError::Conflict)
            };
        }
        if !self.profiles.contains_key(&request.student_id) {
            return Err(StoreError::NotFound);
        }
        let mut account = Totals::default();
        let mut student = Totals::default();
        for old in self.attempts.values() {
            if old.reservation.account != request.account {
                continue;
            }
            if let Some(usage) = old.accounted_usage() {
                account.add_usage(usage)?;
                if old.reservation.student_id == request.student_id {
                    student.add_usage(usage)?;
                }
            }
        }
        request.account_limit.check(account, request.estimated)?;
        request.student_limit.check(student, request.estimated)?;
        let entry = Attempt::reserved(request);
        self.attempts
            .insert(entry.reservation.attempt_id.clone(), entry.clone());
        Ok(entry)
    }

    fn attempt(&mut self, id: &AttemptId) -> Result<&mut Attempt, StoreError> {
        self.attempts.get_mut(id).ok_or(StoreError::NotFound)
    }
}

#[derive(Default)]
pub struct MemoryStore {
    records: Mutex<Records>,
}

impl MemoryStore {
    /// No await or external side effect inside the critical section. Admission
    /// and insertion observe the same snapshot even for two different students.
    fn transaction<T>(
        &self,
        op: impl FnOnce(&mut Records) -> Result<T, StoreError> + Send + 'static,
    ) -> StoreFuture<'_, T> {
        Box::pin(async move {
            let mut records = self.records.lock().map_err(|_| StoreError::Unavailable)?;
            op(&mut records)
        })
    }
}

impl ProfileRepository for MemoryStore {
    fn save_profile(&self, profile: StudentProfile) -> StoreFuture<'_, StudentProfile> {
        self.transaction(move |records| {
            if !profile.is_valid() {
                return Err(StoreError::Invalid);
            }
            let old = records.profiles.get(&profile.id);
            if old == Some(&profile) {
                return Ok(profile);
            }
            if profile.version != old.map_or(1, |previous| previous.version + 1) {
                return Err(StoreError::Conflict);
            }
            records.profiles.insert(profile.id.clone(), profile.clone());
            Ok(profile)
        })
    }

    fn get_profile(&self, id: StudentId) -> StoreFuture<'_, Option<StudentProfile>> {
        self.transaction(move |records| Ok(records.profiles.get(&id).cloned()))
    }
}

impl UsageLedger for MemoryStore {
    fn reserve(&self, request: Reservation) -> StoreFuture<'_, Attempt> {
        self.transaction(move |records| records.reserve(request))
    }

    fn authorize_send(&self, id: AttemptId) -> StoreFuture<'_, bool> {
        self.transaction(move |records| Ok(records.attempt(&id)?.authorize_send()))
    }

    fn cancel(&self, id: AttemptId) -> StoreFuture<'_, Attempt> {
        self.transaction(move |records| {
            let entry = records.attempt(&id)?;
            entry.cancel();
            Ok(entry.clone())
        })
    }

    fn settle(&self, id: AttemptId, actual: Usage) -> StoreFuture<'_, Attempt> {
        self.transaction(move |records| {
            let entry = records.attempt(&id)?;
            entry.settle(actual)?;
            Ok(entry.clone())
        })
    }

    fn get(&self, id: AttemptId) -> StoreFuture<'_, Option<Attempt>> {
        self.transaction(move |records| Ok(records.attempts.get(&id).cloned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{AttemptState, Limit};

    fn student(id: &str) -> StudentProfile {
        StudentProfile {
            id: id.into(),
            nickname: "小禾".into(),
            grade: 6,
            language: "zh".into(),
            version: 1,
        }
    }

    fn request(student: &str, attempt: &str) -> Reservation {
        Reservation {
            student_id: student.into(),
            account: "family".into(),
            model: "mock".into(),
            turn_id: "turn".into(),
            attempt_id: attempt.into(),
            estimated: Usage {
                input_tokens: 2,
                output_tokens: 3,
                cost_micros: 10,
            },
            student_limit: Limit {
                max_requests: 1,
                ..Limit::default()
            },
            account_limit: Limit {
                max_cost_micros: 10,
                ..Limit::default()
            },
        }
    }

    #[tokio::test]
    async fn profile_writes_are_versioned_and_exact_replays_are_safe() {
        let store = MemoryStore::default();
        let mut profile = student("a");
        store.save_profile(profile.clone()).await.unwrap();
        store.save_profile(profile.clone()).await.unwrap();
        profile.grade = 7;
        assert_eq!(
            store.save_profile(profile.clone()).await,
            Err(StoreError::Conflict)
        );
        profile.version += 1;
        store.save_profile(profile.clone()).await.unwrap();
        assert_eq!(store.get_profile("a".into()).await.unwrap(), Some(profile));
        assert_eq!(store.get_profile("b".into()).await.unwrap(), None);
    }

    #[tokio::test]
    async fn reservations_leave_only_one_send_right_and_hold_unknown_fees() {
        let store = MemoryStore::default();
        for id in ["a", "b"] {
            store.save_profile(student(id)).await.unwrap();
        }
        let a = request("a", "1");
        let id = a.attempt_id.clone();
        let b = request("b", "2");
        let reserved = store.reserve(a.clone()).await.unwrap();
        assert_eq!(store.reserve(a).await.unwrap(), reserved);
        assert_eq!(
            store.reserve(request("b", "1")).await,
            Err(StoreError::Conflict)
        );
        assert!(store.authorize_send(id.clone()).await.unwrap());
        assert!(!store.authorize_send(id.clone()).await.unwrap());
        assert_eq!(
            store.cancel(id.clone()).await.unwrap().state,
            AttemptState::Pending
        );
        assert_eq!(
            store.reserve(b.clone()).await,
            Err(StoreError::BudgetExceeded)
        );

        let actual = Usage::default();
        store.settle(id.clone(), actual).await.unwrap();
        store.settle(id.clone(), actual).await.unwrap();
        assert_eq!(
            store.settle(id, b.estimated).await,
            Err(StoreError::Conflict)
        );
        // Actual cost was zero, but the request still counts against A's limit.
        assert_eq!(
            store.reserve(request("a", "3")).await,
            Err(StoreError::BudgetExceeded)
        );
        store.reserve(b).await.unwrap();
        store.cancel("2".into()).await.unwrap();
        assert!(!store.authorize_send("2".into()).await.unwrap());
        store.reserve(request("b", "4")).await.unwrap();
    }
}
