//! The notebook supplies current evidence. No candidate carries a transcript,
//! and no model call is made until the student requests an explanation.
use super::*;
use wxt_learning::{Evidence, Opportunity, SUGGESTED, Trigger};
use wxt_local::discovery::Decision;

#[derive(Default)]
pub(super) struct Links {
    pub(super) pending: Option<Opportunity>,
    // One invitation per visit. /new and /back don't get around the limit.
    pub(super) invited: bool,
}

impl Chat {
    pub(super) async fn current_evidence(
        &mut self,
        db: &SqliteStore,
    ) -> Result<Vec<(i64, Evidence)>, StoreError> {
        let who = self.student.id.clone();
        self.book.wait().await;
        while db.drain_learning(who.clone(), 64).await? != 0 {}
        db.evidence(who).await
    }

    fn show_link(&mut self, link: Opportunity) {
        let ids = link
            .sources
            .iter()
            .map(|i| format!("#{i}"))
            .collect::<Vec<_>>()
            .join("、");
        say!("星图发现　{}", link.title);
        say!("为什么想到它　{} · 本机依据 {ids}", link.why);
        if self.local {
            say!("/discover skip 跳过。进入问答模式后可重新查看。");
        } else {
            say!(
                "输入 /discover open 讲解（按当前模式计用量），/discover skip 跳过，或继续问自己的问题。"
            );
        }
        self.links.invited = true;
        self.links.pending = Some(link);
    }

    /// Only newly confirmed answers with an active recording grant may
    /// trigger automatic use of the graph. A backlog suppresses invitations.
    pub(super) async fn offer(
        &mut self,
        db: &SqliteStore,
        ticket: &wxt_engine::Ticket,
    ) -> AppResult<bool> {
        let current = self.engine.handle.confirmed(&ticket.answer).await?;
        if self.links.invited
            || self.mode == Mode::Solo
            || !wxt_learning::allow_extension(&current.question, &current.answer)
        {
            return Ok(true);
        }
        if !self.book.recording() {
            return Ok(false);
        }
        let who = self.student.id.clone();
        let mut settings = db.discovery(who.clone()).await?;
        if settings.off {
            return Ok(true);
        }
        self.book.wait().await;
        if db.drain_learning(who.clone(), 16).await? == 16 {
            return Ok(true);
        }
        let evidence = db.evidence(who.clone()).await?;
        settings.skipped.append(&mut settings.seen);
        let trigger = Trigger::Automatic {
            question: &current.question,
            answer: &current.answer,
        };
        let Some(link) = wxt_learning::discover(&evidence, trigger, &settings.skipped) else {
            return Ok(false);
        };
        if !ticket.panel.plan.allows_link(link.prompt) {
            return Ok(true);
        }
        db.set_discovery(who, Decision::Seen(link.key.into()))
            .await?;
        self.show_link(link);
        Ok(true)
    }

    pub(super) async fn discover(
        &mut self,
        db: &Arc<SqliteStore>,
        interrupt: &mut Interrupt,
        args: &[&str],
    ) -> AppResult<()> {
        self.detour = None;
        let who = self.student.id.clone();
        let action = match args {
            ["on"] => Some((
                Decision::On,
                "已开启关联发现。自动邀请还需 /memory on 和 /settings extend，简答时保持安静。",
            )),
            ["off"] => Some((Decision::Off, "已关闭关联发现。输入 /discover on 恢复。")),
            ["reset"] => Some((Decision::Reset, "已清空已看和跳过记录，开关保持不变。")),
            ["skip"] => {
                let Some(link) = self.links.pending.take() else {
                    feedback!("当前没有待处理的关联。");
                    return Ok(());
                };
                Some((
                    Decision::Skip(link.key.into()),
                    "已跳过这条关联，以后不再提示。/discover reset 可清空选择。",
                ))
            }
            [] | ["open"] => None,
            _ => {
                say!("使用 /discover 查看一条关联，或加上 open、skip、off、on、reset。");
                return Ok(());
            }
        };
        if let Some((decision, note)) = action {
            db.set_discovery(who, decision).await?;
            self.links.pending = None;
            say!("{note}");
            return Ok(());
        }
        let prefs = db.discovery(who).await?;
        if prefs.off {
            say!("关联发现已关闭。输入 /discover on 恢复。");
            return Ok(());
        }
        let pending = self.links.pending.take();
        let Ok(evidence) = self.current_evidence(db).await else {
            feedback!("星图暂未就绪。可用 /map 检查，未发起讲解。");
            return Ok(());
        };
        if args.is_empty() {
            if let Some(link) = wxt_learning::discover(&evidence, Trigger::Manual, &prefs.skipped) {
                self.show_link(link);
            } else {
                say!("目前没有合适的新关联。只参考已保存的学习依据，可用 /map 查看。");
            }
            return Ok(());
        }
        if self.local {
            say!("本地管理模式不发起讲解。");
            return Ok(());
        }
        let Some(link) = pending.filter(|x| wxt_learning::is_current(&evidence, x, &prefs.skipped))
        else {
            feedback!("没有有效的待讲解关联。请先用 /discover 查看。");
            return Ok(());
        };
        // No source text or record identifiers leave the local notebook.
        // An explicit introduction identifies the fixed question as suggested.
        let prompt = format!("{SUGGESTED}{}", link.prompt);
        let position = self
            .engine
            .handle
            .navigate(&self.session, Navigate::Position)
            .await?;
        if position.exchanges == 0 {
            self.ask(db, interrupt, Some(&prompt)).await?;
        } else {
            self.fork(db, interrupt, &["/branch", &prompt]).await?;
        }
        Ok(())
    }
}
