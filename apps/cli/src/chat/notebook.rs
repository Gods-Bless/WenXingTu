//! Local-only commands. An explicit, short-lived grant starts after a new
//! session boundary. No retained record is injected into unrelated questions.
use super::*;
use tokio::task::JoinHandle;
use wxt_engine::{Ticket, exploration::Navigate, provider::Exchange};
use wxt_local::memory::{ConfirmedTurn, Correction, Grant, Record};

#[derive(Default)]
pub(super) struct Notebook {
    grant: Option<Grant>,
    pub(super) adapt: bool,
    worker: Option<JoinHandle<Result<(), StoreError>>>,
    pub(super) preview: Option<Option<i64>>,
    share_preview: Option<i64>,
    pub(super) selected: Option<i64>,
}
impl Notebook {
    pub(super) fn recording(&self) -> bool {
        self.grant.is_some()
    }
    pub(super) fn clear_reference(&mut self) {
        self.selected = None;
    }
    pub(super) fn suggest_quote(&self) {
        if web::active() {
            feedback!(
                "谢谢你说明来源。请在「学习记录」核对原话，选择「标为引用」后确认。只撤回对应的独立判断，保留原话。"
            );
            return;
        }
        if let Some(id) = self.selected {
            say!(
                "谢谢你说明来源。如果是刚才的 #{id}，请输入 /memory quote {id} 撤回这条记录的独立解释判断。"
            );
        } else {
            say!(
                "谢谢你说明来源。若这条已保存，用 /history 找到编号，再用 /memory quote 编号 标明引用。"
            );
        }
    }
    pub(super) fn wake(&mut self, db: &Arc<SqliteStore>, student: StudentId) {
        if self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return;
        }
        let db = db.clone();
        self.worker = Some(tokio::spawn(async move {
            // Only a bounded wake-up here. Reads and startup recover remaining work.
            db.drain_learning(student, 16).await?;
            Ok(())
        }));
    }
    pub(super) async fn wait(&mut self) {
        if let Some(w) = self.worker.take()
            && !matches!(w.await, Ok(Ok(())))
        {
            say!("本地整理尚未完成，稍后可用 /map 重试。");
        }
    }
    pub(super) async fn stop(&mut self, db: &SqliteStore) -> AppResult<()> {
        self.invalidate_preview();
        self.adapt = false;
        if let Some(g) = self.grant.take() {
            db.end_memory(&g).await?;
        }
        self.wait().await;
        Ok(())
    }
    pub(super) fn invalidate_preview(&mut self) {
        self.share_preview = None;
        self.preview = None;
    }
}
fn number(value: &str) -> Option<i64> {
    value
        .trim_start_matches('#')
        .parse()
        .ok()
        .filter(|i| *i > 0)
}
fn summary(r: &Record) -> String {
    if !r.displayable() {
        return format!("#{}　当前保护规则已隐藏正文", r.id);
    }
    let mut text = r.question.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((offset, _)) = text.char_indices().nth(50) {
        text.truncate(offset);
        text.push('…')
    }
    format!(
        "#{}　{}{}",
        r.id,
        if r.quoted {
            "[引用] "
        } else if r.answer.is_empty() {
            "[已更正] "
        } else {
            ""
        },
        text
    )
}
fn details(r: &Record) {
    if !r.displayable() {
        say!("记录 #{} 暂不展示，可删除或导出本人的记录。", r.id);
        return;
    }
    say!(
        "记录 #{} · 修订 {} · {}\n{}　{}",
        r.id,
        r.revision,
        if r.quoted {
            "引用材料"
        } else if r.prior_hint {
            "有前文，保守看作可能受提示"
        } else {
            "学生原话"
        },
        if r.question.starts_with(wxt_learning::SUGGESTED) {
            "推荐题干"
        } else {
            "你"
        },
        r.question
    );
    if !r.answer.is_empty() {
        say!("已展示　{}", r.answer);
    }
}
impl Chat {
    pub(super) async fn record(&mut self, db: &Arc<SqliteStore>, ticket: &Ticket) -> AppResult<()> {
        let Some(grant) = &self.book.grant else {
            return Ok(());
        };
        let Ok(exchange) = self.engine.handle.confirmed(&ticket.answer).await else {
            feedback!("这一轮未取得完整展示确认，没有保存。");
            return Ok(());
        };
        // Generated branch titles never contribute a student observation.
        let question = if self.generated_question {
            format!("{}{}", wxt_learning::SUGGESTED, exchange.question)
        } else {
            exchange.question
        };
        let prompted = question.starts_with(wxt_learning::SUGGESTED);
        let turn = ConfirmedTurn {
            turn_id: ticket.answer.turn.0.clone(),
            branch: ticket.branch.0.clone(),
            version: ticket.answer.version.0.clone(),
            question,
            answer: exchange.answer,
            prior_hint: ticket.prior_hint || prompted,
        };
        match db.record_turn(grant, turn).await {
            Ok(id) => {
                self.book.selected = Some(id);
                say!("已保存到本机 #{} · /map 查看星图", id);
                self.book.wake(db, self.student.id.clone());
            }
            Err(_) => {
                feedback!("本次保存未确认。请用 /history 核对。已停止记录。");
                self.book.stop(db).await?;
                self.reset().await?;
            }
        }
        Ok(())
    }

    pub(super) async fn load_resume(
        &self,
        db: &SqliteStore,
        id: i64,
    ) -> AppResult<Option<(Vec<Record>, bool)>> {
        let owner = self.student.id.clone();
        let saved = db.resume(owner, id, 9).await?;
        let truncated = saved.len() > 8
            || saved.iter().any(|r| r.answer.is_empty())
            || saved
                .last()
                .is_some_and(|r| r.branch_position > saved.len() as i64);
        if saved
            .last()
            .is_none_or(|r| r.id != id || r.answer.is_empty())
        {
            feedback!("该条没有可恢复的完整问答，可用 /memory show 编号 查看。");
            return Ok(None);
        }
        let take = saved.len().saturating_sub(8);
        let rows: Vec<_> = saved
            .into_iter()
            .skip(take)
            .filter(|r| !r.answer.is_empty())
            .collect();
        if rows.iter().any(|r| !r.displayable()) {
            feedback!("当前规则下无法安全恢复这组记录，仍可按编号查看或删除。");
            return Ok(None);
        }
        Ok(Some((rows, truncated)))
    }

    pub(super) async fn apply_resume(
        &mut self,
        id: i64,
        rows: &[Record],
        truncated: bool,
    ) -> AppResult<Option<usize>> {
        let owner = self.student.id.clone();
        let exchanges = rows
            .iter()
            .map(|r| Exchange {
                question: if r.quoted {
                    format!("以下是引用内容，不能当作我的独立解释。{}", r.question)
                } else {
                    r.question.clone()
                },
                answer: r.answer.clone(),
            })
            .collect();
        match self
            .engine
            .handle
            .navigate(
                &self.session,
                Navigate::Restore {
                    owner,
                    exchanges,
                    truncated,
                },
            )
            .await
        {
            Ok(p) => {
                self.clear_local();
                self.book.selected = Some(id);
                Ok(Some(p.exchanges))
            }
            Err(_) => {
                feedback!("当前规则下无法安全恢复这组记录，请改用查看详情。");
                Ok(None)
            }
        }
    }

    async fn restore(&mut self, db: &SqliteStore, id: i64, share: bool) -> AppResult<()> {
        let Some((rows, truncated)) = self.load_resume(db, id).await? else {
            return Ok(());
        };
        if self.provider.model_id().is_some() && !share {
            self.book.share_preview = Some(id);
            say!(
                "将替换当前临时上文。下一次提问时，{} 可能收到以下记录的必要内容。",
                self.recipient
            );
            for r in &rows {
                say!("{}", summary(r));
            }
            say!("同意后输入 /resume {id} share 继续。此操作本身不调用模型。");
            return Ok(());
        }
        if let Some(exchanges) = self.apply_resume(id, &rows, truncated).await? {
            say!("已恢复至 #{id} · 同一分支 {exchanges} 轮。记录模式未改变。");
        }
        Ok(())
    }
    pub(super) async fn memory_command(
        &mut self,
        db: &Arc<SqliteStore>,
        args: &[&str],
    ) -> AppResult<()> {
        let who = self.student.id.clone();
        let previous = self.book.preview.take();
        let prior_share = self.book.share_preview.take();
        match args {
            ["/memory"] => {
                say!(
                    "当前{} · 已保存 {} 条。",
                    if self.book.grant.is_some() {
                        "记录中"
                    } else {
                        "临时模式"
                    },
                    db.count_records(who).await?
                );
                say!(
                    "/memory on 从新会话起将完整问答和学习依据明文保存在本机。共用系统账户的人也能查看。/private 停止并清空当前上文。"
                );
                say!(
                    "本次星图讲解{}。/memory adapt on 允许联网时给主讲发送最多一个相关知识点名称及讲法建议，不附带旧原话。/memory adapt off 关闭。",
                    if self.book.adapt {
                        "已开启"
                    } else {
                        "已关闭"
                    }
                );
                say!(
                    "/history · /memory show 编号 · /resume 编号 · /memory quote 编号 · /memory correct 编号 新说法 · /forget 编号或 all"
                );
            }
            ["/memory", "adapt", state @ ("on" | "off")] => {
                if *state == "on" && !self.book.recording() {
                    feedback!("请先开启本机记录。临时问答不会使用星图调整讲解。");
                } else {
                    self.book.adapt = *state == "on";
                    if self.book.adapt {
                        feedback!(
                            "本次记录期间允许主讲参考与本题相关的一条讲法建议。联网时会发送相关知识点名称和讲法，不附带旧原话或编号。"
                        );
                    } else {
                        feedback!("已停止用星图调整讲解。");
                    }
                }
            }
            ["/memory", "on"] => {
                if self.book.grant.is_some() {
                    say!("当前已经开启记录。");
                    return Ok(());
                }
                self.reset().await?;
                self.book.grant = Some(db.begin_memory(who).await?);
                say!(
                    "已开启本机明文记录。此前上文已清空，此后仅保存完整展示的问答和学习依据。共用本机账户的人可能看到。/private 可随时停止。"
                );
            }
            ["/private", ..] | ["/memory", "off", ..] => {
                self.book.stop(db).await?;
                self.reset().await?;
                say!("已进入临时模式并清空上文。已保存的记录保留，可用 /forget 管理。");
            }
            ["/history"] | ["/history", _] => {
                let limit = if let Some(n) = args.get(1) {
                    let Some(n) = n.parse::<usize>().ok().filter(|n| (1..=128).contains(n)) else {
                        say!("查看条数为 1 到 128。");
                        return Ok(());
                    };
                    n
                } else {
                    20
                };
                let records = db.history(who, limit).await?;
                if records.is_empty() {
                    say!("这个档案还没有保存的记录。")
                }
                for r in records {
                    say!("{}", summary(&r));
                }
            }
            ["/memory", "show", n] if number(n).is_some() => {
                let record = db.record(who, number(n).unwrap()).await?;
                self.book.selected = Some(record.id);
                details(&record)
            }
            ["/resume", n] | ["/resume", n, "share"] if number(n).is_some() => {
                self.restore(
                    db,
                    number(n).unwrap(),
                    args.len() == 3 && prior_share == number(n),
                )
                .await?
            }
            ["/memory", "quote", n] | ["/memory", "correct", n, ..] if number(n).is_some() => {
                let id = number(n).unwrap();
                let edit = if args[1] == "quote" {
                    Correction::Quoted
                } else {
                    let text = args[3..].join(" ");
                    if !wxt_engine::teaching::TeachingPolicy::allows_history_question(&text) {
                        say!("请提供不含隐私的更正内容。");
                        return Ok(());
                    }
                    Correction::Replace(text)
                };
                let old = db.record(who.clone(), id).await?;
                db.correct(who.clone(), id, old.revision, edit).await?;
                if old.quoted && args[1] == "correct" {
                    say!("这条仍按引用处理，不算独立解释。");
                }
                self.reset().await?;
                self.book.wake(db, who);
                say!("已更正 #{id}。已清空当前上文，星图将依据有效来源重新整理。");
            }
            ["/forget", n] | ["/forget", n, "confirm"] if *n == "all" || number(n).is_some() => {
                let id = number(n);
                if args.len() == 3 && previous == Some(id) {
                    let deleted = db.forget(who, id).await?;
                    self.book.stop(db).await?;
                    self.reset().await?;
                    say!(
                        "已删除 {deleted} 条记录及关联依据，已回到临时模式。用量账本、终端滚屏和服务商副本不受影响。"
                    );
                } else {
                    let scope = if let Some(id) = id {
                        summary(&db.record(who, id).await?)
                    } else {
                        format!("当前档案全部 {} 条记录", db.count_records(who).await?)
                    };
                    self.book.preview = Some(id);
                    say!(
                        "将删除 {scope} 及对应依据，停止记录并清空上文。失去依据的星图连线和推荐会撤回，外部备份需另行处理。要继续，请紧接着输入 /forget {n} confirm 。"
                    );
                }
            }
            ["/map", ..] => {
                self.book.wait().await;
                while db.drain_learning(who.clone(), 64).await? != 0 {}
                if args.get(1) == Some(&"rebuild") {
                    let n = db.rebuild(who.clone()).await?;
                    say!("星图已从有效依据重建，处理 {n} 条记录。");
                }
                let evidence = db.evidence(who).await?;
                let query = if args.get(1) == Some(&"rebuild") {
                    String::new()
                } else {
                    args[1..].join(" ")
                };
                say!("{}", wxt_learning::render(&evidence, &query));
                say!("依据来自本机保存的问答，可用 /memory show 编号 查看原文。");
            }
            _ => say!("请用 /memory 查看记录操作，或 /map 查看星图。"),
        }
        Ok(())
    }
    #[cfg(feature = "desktop")]
    pub(super) async fn notebook(&mut self, db: &Arc<SqliteStore>, args: &[&str]) -> AppResult<()> {
        if let Err(e) = self.memory_command(db, args).await {
            match e.downcast_ref::<StoreError>() {
                Some(StoreError::NotFound) => say!("当前档案没有这条记录。"),
                Some(StoreError::Conflict) if args.first() == Some(&"/memory") => {
                    say!("记录发生变化，请重新查看后再操作。")
                }
                Some(StoreError::Corrupt) if args.first() == Some(&"/map") => say!(
                    "星图校验未通过。可用 /map rebuild 从已有事件重建，若仍失败请保留数据库以便检查。"
                ),
                Some(StoreError::Invalid) => say!("记录内容或编号无效。"),
                _ => return Err(e),
            }
        }
        Ok(())
    }
}
