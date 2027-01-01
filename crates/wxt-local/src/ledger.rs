use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use wxt_domain::{AttemptId, StudentId, TurnId, Usage};
use wxt_engine::ledger::{
    Attempt, AttemptState, Limit, Reservation, StoreError, StoreFuture, Totals, UsageLedger,
};

use crate::{DbResult, Priority, SqliteStore};

fn state_name(state: AttemptState) -> &'static str {
    match state {
        AttemptState::Reserved => "reserved",
        AttemptState::MayHaveSent => "sending",
        AttemptState::Pending => "pending",
        AttemptState::Released => "released",
        AttemptState::Settled => "settled",
    }
}

fn load(conn: &Connection, id: AttemptId) -> DbResult<Option<Attempt>> {
    let mut stmt = conn.prepare_cached("SELECT * FROM model_attempts WHERE attempt_id=?")?;
    let mut rows = stmt.query([&id.0])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let state = match row.get::<_, String>("state")?.as_str() {
        "reserved" => AttemptState::Reserved,
        "sending" => AttemptState::MayHaveSent,
        "pending" => AttemptState::Pending,
        "released" => AttemptState::Released,
        "settled" => AttemptState::Settled,
        _ => return Err(StoreError::Corrupt.into()),
    };
    let actual = if state == AttemptState::Settled {
        Some(Usage {
            input_tokens: row.get("actual_in")?,
            output_tokens: row.get("actual_out")?,
            cost_micros: row.get("actual_cost")?,
        })
    } else {
        None
    };
    let reservation = Reservation {
        attempt_id: id,
        turn_id: TurnId(row.get("turn_id")?),
        student_id: StudentId(row.get("student_id")?),
        account: row.get("account")?,
        model: row.get("model")?,
        estimated: Usage {
            input_tokens: row.get("estimated_in")?,
            output_tokens: row.get("estimated_out")?,
            cost_micros: row.get("estimated_cost")?,
        },
        account_limit: Limit {
            max_cost_micros: row.get("account_cost")?,
            max_tokens: row.get("account_tokens")?,
            max_requests: row.get("account_requests")?,
        },
        student_limit: Limit {
            max_cost_micros: row.get("student_cost")?,
            max_tokens: row.get("student_tokens")?,
            max_requests: row.get("student_requests")?,
        },
    };
    Ok(Some(Attempt {
        reservation,
        state,
        actual,
    }))
}

/// Cumulative local accounting for one account, optionally scoped to one student.
/// For a real provider, confirmed tokens are reported by the API. Their cost
/// uses the local rate at settlement, not a provider invoice. Outstanding
/// amounts are provisional holds and must not be displayed as charges.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UsageReport {
    pub confirmed: Usage,
    pub confirmed_requests: u64,
    pub pending: Usage,
    pub pending_requests: u64,
    pub reserved: Usage,
    pub reserved_requests: u64,
}

impl UsageReport {
    fn include(&mut self, state: &str, usage: Usage) -> Result<(), StoreError> {
        let (sum, count) = match state {
            "settled" => (&mut self.confirmed, &mut self.confirmed_requests),
            "sending" | "pending" => (&mut self.pending, &mut self.pending_requests),
            "reserved" => (&mut self.reserved, &mut self.reserved_requests),
            _ => return Err(StoreError::Corrupt),
        };
        let add = |n: u64, next| n.checked_add(next).ok_or(StoreError::BudgetExceeded);
        sum.input_tokens = add(sum.input_tokens, usage.input_tokens)?;
        sum.output_tokens = add(sum.output_tokens, usage.output_tokens)?;
        sum.cost_micros = add(sum.cost_micros, usage.cost_micros)?;
        *count = add(*count, 1)?;
        Ok(())
    }
}

/// Both admission and reporting read the same rows. Pending attempts hold
/// estimates until settlement replaces them. Released attempts count nowhere.
fn scan_account(
    conn: &Connection,
    account: &str,
    student: Option<&StudentId>,
    mut visit: impl FnMut(bool, &str, Usage) -> Result<(), StoreError>,
) -> DbResult<()> {
    // Checked Rust arithmetic avoids SQLite's signed SUM overflow and floats.
    let mut stmt = conn.prepare_cached(
        "SELECT ?1 IS NULL OR student_id=?1, coalesce(actual_in, estimated_in),
                coalesce(actual_out, estimated_out), coalesce(actual_cost, estimated_cost), state
         FROM model_attempts WHERE state <> 'released' AND account=?2",
    )?;
    let mut rows = stmt.query(params![student.map(|id| &id.0), account])?;
    while let Some(row) = rows.next()? {
        let usage = Usage {
            input_tokens: row.get(1)?,
            output_tokens: row.get(2)?,
            cost_micros: row.get(3)?,
        };
        let state = row.get_ref(4)?.as_str().map_err(|_| StoreError::Corrupt)?;
        visit(row.get(0)?, state, usage)?;
    }
    Ok(())
}

fn validate_account(account: &str) -> Result<(), StoreError> {
    if account.trim().is_empty() || account.len() > 256 || account.chars().any(char::is_control) {
        return Err(StoreError::Invalid);
    }
    Ok(())
}

fn stored_limits(conn: &Connection, account: &str) -> DbResult<Option<(u64, u64)>> {
    let limits = conn
        .query_row(
            "SELECT budget_fen,max_requests FROM account_limits WHERE account=?",
            [account],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((fen, count)) = limits
        && !matches!((fen, count), (1..=10_000, 1..=1_000))
    {
        return Err(StoreError::Corrupt.into());
    }
    Ok(limits)
}

const DEFAULT_LIMITS: (u64, u64) = (100, 60);

impl SqliteStore {
    /// Opt-in CLI guard. The account policy is the durable marker, so old
    /// installations are covered even if the data directory is renamed. A
    /// mixed legacy store is ambiguous and must never be reclassified here.
    /// SDK hosts using arbitrary account names need not opt in.
    pub async fn ensure_mode(&self, replay: bool) -> Result<(), StoreError> {
        let account = if replay { "offline" } else { "deepseek" };
        self.ensure_mode_for(replay, account.to_owned()).await
    }

    /// Multi-provider CLI guard: strictly isolates `"offline"` (replay demo)
    /// from all formal accounts (`deepseek`, `openai`, `anthropic`, `gemini`,
    /// `openai-compat`, `local`) while allowing formal accounts to share the
    /// same formal profile directory.
    pub async fn ensure_mode_for(&self, replay: bool, account: String) -> Result<(), StoreError> {
        validate_account(&account)?;
        if replay && account != "offline" || !replay && account == "offline" {
            return Err(StoreError::Invalid);
        }
        self.submit(Priority::Normal, move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let conflict = if replay {
                tx.prepare("SELECT 1 FROM account_limits WHERE account<>'offline'")?
                    .exists([])?
                    || tx
                        .prepare("SELECT 1 FROM model_attempts WHERE account<>'offline'")?
                        .exists([])?
            } else {
                stored_limits(&tx, "offline")?.is_some()
                    || tx
                        .prepare("SELECT 1 FROM model_attempts WHERE account='offline'")?
                        .exists([])?
            };
            if conflict {
                return Err(StoreError::Conflict.into());
            }
            if stored_limits(&tx, &account)?.is_none() {
                tx.execute(
                    "INSERT INTO account_limits(account,budget_fen,max_requests) VALUES(?,?,?)",
                    params![account, DEFAULT_LIMITS.0, DEFAULT_LIMITS.1],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    /// Set only explicitly supplied limits and return the effective cumulative
    /// account policy. New accounts start at 100 fen and 60 requests.
    /// Policy changes govern new reservations, never past attempts or holds.
    pub async fn limits(
        &self,
        account: String,
        budget_fen: Option<u64>,
        max_requests: Option<u64>,
    ) -> Result<(u64, u64), StoreError> {
        validate_account(&account)?;
        self.submit(Priority::Normal, move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let previous = stored_limits(&tx, &account)?;
            let (fen, count) = previous.unwrap_or(DEFAULT_LIMITS);
            let next = (budget_fen.unwrap_or(fen), max_requests.unwrap_or(count));
            if !matches!(next, (1..=10_000, 1..=1_000)) {
                return Err(StoreError::Invalid.into());
            }
            if previous != Some(next) {
                tx.execute(
                    "INSERT INTO account_limits(account,budget_fen,max_requests) VALUES(?,?,?)
                     ON CONFLICT(account) DO UPDATE SET
                       budget_fen=excluded.budget_fen,max_requests=excluded.max_requests",
                    params![account, next.0, next.1],
                )?;
            }
            tx.commit()?;
            Ok(next)
        })
        .await
    }

    pub async fn usage(
        &self,
        account: String,
        student: Option<StudentId>,
    ) -> Result<UsageReport, StoreError> {
        validate_account(&account)?;
        self.submit(Priority::Normal, move |conn| {
            if let Some(id) = &student {
                crate::profiles::require_student(conn, id)?;
            }
            let mut report = UsageReport::default();
            let mut total = Totals::default();
            scan_account(conn, &account, student.as_ref(), |matches, state, usage| {
                if matches {
                    // Also protect consumers summing input + output or all three categories.
                    total.add_usage(usage)?;
                    report.include(state, usage)?;
                }
                Ok(())
            })?;
            Ok(report)
        })
        .await
    }
}

fn check_budget(conn: &Connection, r: &Reservation) -> DbResult<()> {
    let mut account = Totals::default();
    let mut student = Totals::default();
    scan_account(
        conn,
        &r.account,
        Some(&r.student_id),
        |matches, _, usage| {
            account.add_usage(usage)?;
            if matches {
                student.add_usage(usage)?;
            }
            Ok(())
        },
    )?;
    r.account_limit.check(account, r.estimated)?;
    // Enforce the persisted ceiling even when a host presents a stale,
    // looser policy. A stricter per-request snapshot is still binding.
    if let Some((fen, max_requests)) = stored_limits(conn, &r.account)? {
        Limit {
            max_cost_micros: fen * 10_000,
            max_requests,
            ..Limit::default()
        }
        .check(account, r.estimated)?;
    }
    r.student_limit.check(student, r.estimated)?;
    Ok(())
}

fn reserve(conn: &mut Connection, r: Reservation) -> DbResult<Attempt> {
    r.validate()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = load(&tx, r.attempt_id.clone())? {
        return if existing.reservation == r {
            Ok(existing)
        } else {
            Err(StoreError::Conflict.into())
        };
    }
    crate::profiles::require_student(&tx, &r.student_id)?;
    check_budget(&tx, &r)?;
    tx.execute(
        "INSERT INTO model_attempts(
           attempt_id,turn_id,student_id,account,model,estimated_in,estimated_out,estimated_cost,
           account_cost,account_tokens,account_requests,student_cost,student_tokens,student_requests,state)
         VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,'reserved')",
        params![
            r.attempt_id.0, r.turn_id.0, r.student_id.0, r.account, r.model,
            r.estimated.input_tokens, r.estimated.output_tokens, r.estimated.cost_micros,
            r.account_limit.max_cost_micros, r.account_limit.max_tokens, r.account_limit.max_requests,
            r.student_limit.max_cost_micros, r.student_limit.max_tokens, r.student_limit.max_requests,
        ],
    )?;
    tx.commit()?;
    Ok(Attempt::reserved(r))
}

/// Run the same state transition as the memory adapter. Permission to send is
/// returned only after the transition commits, never on an idempotent replay.
fn transition<T>(
    conn: &mut Connection,
    id: AttemptId,
    update: impl FnOnce(&mut Attempt) -> Result<T, StoreError>,
) -> DbResult<(Attempt, T)> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut attempt = load(&tx, id)?.ok_or(StoreError::NotFound)?;
    let old = attempt.state;
    let outcome = update(&mut attempt)?;
    if old != attempt.state {
        let changed = tx.execute(
            "UPDATE model_attempts SET state=?,actual_in=?,actual_out=?,actual_cost=?
             WHERE attempt_id=? AND state=?",
            params![
                state_name(attempt.state),
                attempt.actual.map(|u| u.input_tokens),
                attempt.actual.map(|u| u.output_tokens),
                attempt.actual.map(|u| u.cost_micros),
                attempt.reservation.attempt_id.0,
                state_name(old),
            ],
        )?;
        if changed != 1 {
            return Err(StoreError::Conflict.into());
        }
    }
    tx.commit()?;
    Ok((attempt, outcome))
}

impl UsageLedger for SqliteStore {
    fn reserve(&self, request: Reservation) -> StoreFuture<'_, Attempt> {
        self.submit(Priority::Normal, move |conn| reserve(conn, request))
    }

    fn authorize_send(&self, id: AttemptId) -> StoreFuture<'_, bool> {
        self.submit(Priority::Normal, move |conn| {
            transition(conn, id, |attempt| Ok(attempt.authorize_send()))
                .map(|(_, permission)| permission)
        })
    }

    fn cancel(&self, id: AttemptId) -> StoreFuture<'_, Attempt> {
        self.submit(Priority::Finalize, move |conn| {
            transition(conn, id, |attempt| {
                attempt.cancel();
                Ok(())
            })
            .map(|(a, _)| a)
        })
    }

    fn settle(&self, id: AttemptId, actual: Usage) -> StoreFuture<'_, Attempt> {
        self.submit(Priority::Finalize, move |conn| {
            transition(conn, id, |attempt| attempt.settle(actual)).map(|(a, _)| a)
        })
    }

    fn get(&self, id: AttemptId) -> StoreFuture<'_, Option<Attempt>> {
        self.submit(Priority::Normal, move |conn| load(conn, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wxt_domain::StudentProfile;
    use wxt_engine::ledger::ProfileRepository;

    async fn setup(store: &SqliteStore) -> Reservation {
        let id = StudentId::from("a");
        store
            .save_profile(StudentProfile {
                id: id.clone(),
                nickname: "小禾".into(),
                grade: 6,
                language: "zh-CN".into(),
                version: 1,
            })
            .await
            .unwrap();

        Reservation {
            attempt_id: "x".into(),
            turn_id: "t".into(),
            student_id: id,
            account: "fixture".into(),
            model: "offline".into(),
            estimated: Usage::default(),
            account_limit: Limit::default(),
            student_limit: Limit::default(),
        }
    }

    async fn pause_worker(store: &SqliteStore) -> std::sync::mpsc::Sender<()> {
        let (resume, paused) = std::sync::mpsc::channel();
        let (entered, ready) = tokio::sync::oneshot::channel();
        store
            .sender
            .as_ref()
            .unwrap()
            .send(Box::new(move |_| {
                let _ = entered.send(());
                let _ = paused.recv();
            }))
            .await
            .unwrap();
        ready.await.unwrap();
        resume
    }

    // Poll once to reach either the admission barrier or the reply channel,
    // then abandon the pending request without releasing the worker.
    async fn abandon<T>(mut request: StoreFuture<'_, T>) {
        let pending = std::future::poll_fn(|cx| {
            std::task::Poll::Ready(request.as_mut().poll(cx).is_pending())
        })
        .await;
        assert!(pending);
    }

    #[tokio::test]
    async fn saturated_normal_queue_keeps_room_for_finalization() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path()).unwrap();
        store.reserve(setup(&store).await).await.unwrap();
        let resume = pause_worker(&store).await;
        let remaining = || store.sender.as_ref().unwrap().capacity();
        for _ in 0..crate::QUEUE_SIZE - crate::FINALIZE_HEADROOM {
            abandon(store.get("x".into())).await;
        }
        assert_eq!(remaining(), crate::FINALIZE_HEADROOM);
        // Authorization waits for admission and can still be withdrawn.
        abandon(store.authorize_send("x".into())).await;
        assert_eq!(remaining(), crate::FINALIZE_HEADROOM);
        // Finalization reaches the worker even when its own caller disappears.
        abandon(store.cancel("x".into())).await;
        assert_eq!(remaining(), crate::FINALIZE_HEADROOM - 1);
        resume.send(()).unwrap();
        assert_eq!(
            store.get("x".into()).await.unwrap().unwrap().state,
            AttemptState::Released
        );
    }

    #[tokio::test]
    async fn db06_lost_reply_after_enqueue_never_grants_twice() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path()).unwrap();
        store.reserve(setup(&store).await).await.unwrap();
        let resume = pause_worker(&store).await;
        abandon(store.authorize_send("x".into())).await;
        resume.send(()).unwrap();
        assert_eq!(
            store.get("x".into()).await.unwrap().unwrap().state,
            AttemptState::MayHaveSent
        );
        assert!(!store.authorize_send("x".into()).await.unwrap());
    }

    #[tokio::test]
    async fn db06_db09_reopen_after_lost_reserve_and_settle_acknowledgments() {
        let dir = tempfile::tempdir().unwrap();
        for settle in [false, true] {
            let store = SqliteStore::open(dir.path()).unwrap();
            let mut request = setup(&store).await;
            let id: AttemptId = if settle { "paid" } else { "held" }.into();
            request.attempt_id = id.clone();
            request.account_limit.max_requests = 1;
            let usage = Usage {
                cost_micros: 8,
                ..Default::default()
            };
            if settle {
                store.reserve(request.clone()).await.unwrap();
                assert!(store.authorize_send(id.clone()).await.unwrap());
            }
            let resume = pause_worker(&store).await;
            if settle {
                abandon(store.settle(id.clone(), usage)).await;
            } else {
                abandon(store.reserve(request.clone())).await;
            }
            resume.send(()).unwrap();
            store.shutdown().await.unwrap();
            let reopened = SqliteStore::open(dir.path()).unwrap();
            let entry = reopened.reserve(request).await.unwrap();
            assert!(!reopened.authorize_send(id.clone()).await.unwrap());
            if settle {
                assert_eq!(entry.actual, Some(usage));
                assert_eq!(reopened.settle(id, usage).await.unwrap(), entry);
            } else {
                assert_eq!(entry.state, AttemptState::Released);
            }
            reopened.shutdown().await.unwrap();
        }
    }

    #[tokio::test]
    async fn db12_sqlite_full_mid_reservation_does_not_authorize_send() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path()).unwrap();
        let request = setup(&store).await;
        store
            .submit(Priority::Normal, |db| {
                db.execute_batch(
                    "CREATE TABLE simulate_full(data BLOB) STRICT;
                 CREATE TEMP TRIGGER inject AFTER INSERT ON model_attempts BEGIN
                     INSERT INTO simulate_full VALUES(zeroblob(524288));
                 END;",
                )?;
                let pages: u64 = db.pragma_query_value(None, "page_count", |r| r.get(0))?;
                let allowed: u64 =
                    db.pragma_update_and_check(None, "max_page_count", pages, |r| r.get(0))?;
                assert_eq!(allowed, pages);
                Ok(())
            })
            .await
            .unwrap();

        let outcome = store.reserve(request).await;
        assert_eq!(outcome, Err(StoreError::Unavailable));
        assert_eq!(store.get("x".into()).await.unwrap(), None);
        assert_eq!(
            store.authorize_send("x".into()).await,
            Err(StoreError::NotFound)
        );
    }
}
