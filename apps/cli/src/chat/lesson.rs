use super::*;
use wxt_engine::{
    Ticket,
    exploration::{Mode, Navigate},
    teachers,
};

pub(super) fn label(mode: Mode) -> &'static str {
    match mode {
        Mode::Solo => "通用指导者 · 一次",
        Mode::Joint => "联合讲解 · 一次",
        Mode::Consult => "按需补充 · 最多两次",
        Mode::Review => "独立评议 · 最多四次",
    }
}
fn parse(v: &str) -> Option<Mode> {
    match v {
        "solo" => Some(Mode::Solo),
        "joint" => Some(Mode::Joint),
        "consult" => Some(Mode::Consult),
        "review" => Some(Mode::Review),
        _ => None,
    }
}
impl Chat {
    pub(super) fn clear_local(&mut self) {
        self.links.pending = None;
        self.detour = None;
        self.retry = None;
        self.plan = None;
        self.book.invalidate_preview();
        self.book.clear_reference();
    }
    pub(super) async fn reset(&mut self) -> AppResult<()> {
        let h = &self.engine.handle;
        self.session = h.open(self.student.clone()).await?;
        h.navigate(&self.session, Navigate::Mode(self.mode)).await?;
        self.clear_local();
        Ok(())
    }
    pub(super) async fn collaboration(&mut self, words: &[&str]) -> AppResult<()> {
        match words {
            ["/teachers"] => {
                say!("{}", teachers::roster());
                if let Some(plan) = &self.plan {
                    say!("上次讲解分工\n{}", plan.describe());
                }
            }
            ["/team", name] if parse(name).is_some() => {
                let mode = parse(name).unwrap();
                self.engine
                    .handle
                    .navigate(&self.session, Navigate::Mode(mode))
                    .await?;
                self.mode = mode;
                self.clear_local();
                say!("本档案本次会话使用{}。每次尝试独立占用额度。", label(mode));
            }
            ["/branches"] => {
                let p = self
                    .engine
                    .handle
                    .navigate(&self.session, Navigate::Position)
                    .await?;
                say!(
                    "主线{} · 当前上下文 {} 轮。/branch 问题 进入支线，/back 返回上一级。",
                    " → 支线".repeat(p.depth),
                    p.exchanges
                );
            }
            ["/back"] => self.back().await?,
            _ => say!(
                "当前{}。可选 /team solo、joint、consult 或 review。多科时后两种模式会增加请求和费用。",
                label(self.mode)
            ),
        }
        Ok(())
    }
    pub(super) async fn back(&mut self) -> AppResult<()> {
        match self
            .engine
            .handle
            .navigate(&self.session, Navigate::Back)
            .await
        {
            Ok(pos) => {
                self.clear_local();
                say!(
                    "已回到{}，支线回答没有加入当前上文。",
                    if pos.depth == 0 {
                        "主线"
                    } else {
                        "上一级"
                    }
                );
            }
            Err(EngineError::Invalid) => feedback!("当前已在主线。"),
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
    pub(super) async fn fork(
        &mut self,
        db: &Arc<SqliteStore>,
        interrupt: &mut Interrupt,
        words: &[&str],
    ) -> AppResult<()> {
        let q = if words.len() > 1 {
            words[1..].join(" ")
        } else {
            // A second explicit /branch may continue the selected guided
            // path. Do not advertise that second step or charge on silence.
            let continuation = || {
                if web::active()
                    || !self.generated_question
                    || self.links.pending.is_some()
                    || !self.preferences.allow_extension
                    || self.preferences.brief
                {
                    return None;
                }
                self.plan.as_ref()?.suggestion()
            };
            let Some(q) = self.detour.take() else {
                if let Some(next) = continuation() {
                    say!("可继续了解　{next}　再次输入 /branch 才会发起讲解。");
                    self.detour = Some(next);
                } else {
                    say!("请用 /branch 加上想追问的问题。");
                }
                return Ok(());
            };
            q
        };
        if let Some(reply) = local_reply(&q) {
            feedback!("本地提示　{reply}");
            return Ok(());
        }
        if q.starts_with(['/', '／']) {
            say!("支线需要一个问题。");
            return Ok(());
        }
        match self
            .engine
            .handle
            .navigate(&self.session, Navigate::Fork)
            .await
        {
            Ok(pos) => {
                self.clear_local();
                say!("已进入第 {} 层支线。输入 /back 返回。", pos.depth);
                if words.len() == 1 {
                    say!("已选择支线　{q}");
                }
                if !self
                    .ask_with_origin(db, interrupt, Some(&q), words.len() == 1)
                    .await?
                    && self.retry.is_none()
                {
                    self.back().await?;
                }
            }
            Err(EngineError::Invalid) => feedback!("先完成一次问答再开支线，最多六层。"),
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
    pub(super) fn explain_team(&mut self, t: &Ticket) {
        if self.mode == Mode::Solo {
            return;
        }
        let panel = &t.panel;
        let planned = panel
            .plan
            .guides
            .iter()
            .map(|g| g.name())
            .collect::<Vec<_>>();
        if !planned.is_empty() {
            say!("本轮分工　{}", planned.join(" · "));
        }
        if !panel.advisers.is_empty() {
            say!(
                "主讲收到 {} / {} 份已检查的参考意见。未就绪的部分由主讲独立处理。",
                panel.included(),
                panel.advisers.len()
            );
        }
        let missing = panel.unchecked_topics();
        if !missing.is_empty() {
            feedback!(
                "{} 的补充意见暂未核对完，这部分由主讲独立解答。",
                missing.join("、")
            );
        }
        self.plan = Some(panel.plan.clone());
    }
    pub(super) async fn turn_usage(&self, db: &SqliteStore, t: &Ticket) -> AppResult<()> {
        let mut totals = wxt_domain::Usage::default();
        let (mut count, mut pending, mut held) = (0u64, 0u64, 0u64);
        for id in std::iter::once(&t.attempt).chain(t.panel.advisers.iter()) {
            if let Some(a) = db.get(id.clone()).await? {
                if a.accounted_usage().is_none() {
                    continue;
                }
                held = held.saturating_add(a.reservation.estimated.cost_micros);
                if let Some(u) = a.actual {
                    count += 1;
                    totals.input_tokens = totals.input_tokens.saturating_add(u.input_tokens);
                    totals.output_tokens = totals.output_tokens.saturating_add(u.output_tokens);
                    totals.cost_micros = totals.cost_micros.saturating_add(u.cost_micros);
                } else {
                    pending += 1;
                }
            }
        }
        use wxt_engine::provider::PricingMode;
        if count != 0 && (self.details || !self.local && self.provider.model_id().is_none()) {
            if self.provider.model_id().is_none() {
                say!(
                    "模拟用量 {} 次 · {} 入 / {} 出 · 无实际费用",
                    count,
                    totals.input_tokens,
                    totals.output_tokens
                );
            } else {
                match self.provider.pricing_mode() {
                    PricingMode::Estimated => say!(
                        "已确认 {} 次 · 用量 {} 入 / {} 出 · 参考价估算 {} · 本轮预留 {}",
                        count,
                        totals.input_tokens,
                        totals.output_tokens,
                        money(totals.cost_micros),
                        money(held)
                    ),
                    PricingMode::ProviderBilled => say!(
                        "已确认 {} 次 · 用量 {} 入 / {} 出 · 按服务商账单（无内置单价）",
                        count,
                        totals.input_tokens,
                        totals.output_tokens
                    ),
                    PricingMode::LocalFree => say!(
                        "已确认 {} 次 · 用量 {} 入 / {} 出 · 本机免费",
                        count,
                        totals.input_tokens,
                        totals.output_tokens
                    ),
                }
            }
        }
        if !self.details && count != 0 && self.provider.model_id().is_some() {
            match self.provider.pricing_mode() {
                PricingMode::Estimated => {
                    say!("本轮 {count} 次 · 估算 {}", money(totals.cost_micros));
                }
                PricingMode::ProviderBilled => say!(
                    "本轮 {count} 次 · {} 入 / {} 出 · 按服务商账单",
                    totals.input_tokens,
                    totals.output_tokens
                ),
                PricingMode::LocalFree => say!(
                    "本轮 {count} 次 · {} 入 / {} 出 · 本机免费",
                    totals.input_tokens,
                    totals.output_tokens
                ),
            }
        }
        if pending != 0 {
            say!("仍有 {pending} 次用量待核对，稍后可用 /usage 查看。");
        }
        Ok(())
    }
}
