//! Shared session host. The browser adapter accepts typed actions only.
//! Status text stays local to the current task. Never echo a Web session to stdout.
// Only explicit user-facing reports go to the browser. Normal terminal formatting
// and prompts stay out of the transport.
macro_rules! say {
    ($($arg:tt)*) => { if !$crate::chat::web::active(){println!($($arg)*)} };
}
macro_rules! feedback {
    ($($arg:tt)*) => { $crate::chat::web::notice(format_args!($($arg)*)) };
}
mod discovery;
mod lesson;
mod notebook;
#[cfg(feature = "desktop")]
mod transfer;
mod web;
use crate::{AppResult, Interrupt, options::Options};
#[cfg(feature = "desktop")]
use crate::{
    options,
    terminal::{Terminal, display, interrupts},
};
use std::{io::IsTerminal, sync::Arc, time::Instant};
pub use web::{Mobile, MobileService};
use wxt_domain::{AnswerKey, Phase, Preferences, SessionKey, StudentId, StudentProfile};
use wxt_engine::{
    Engine, EngineError,
    credentials::Credential,
    exploration::{Mode, Navigate},
    ledger::{ProfileRepository, SettingsStore, StoreError, UsageLedger},
    provider::{ModelError, ModelProvider},
    teachers::Plan,
    teaching::{TeachingError, local_reply},
};
use wxt_local::SqliteStore;

#[cfg(feature = "desktop")]
const PROBE: &str = "system-check";
const COMMANDS: &str = "/new 或 /clear  清空本次上文    /retry  明确重试上一条暂时失败的问题
/profile  列出档案    /profile add 昵称 年级 [zh-CN|zh-TW|en]    /profile use 编号
/profile grade 年级    /settings [brief|normal|extend|focus]  查看或修改讲解偏好
/model  查看接收方    /model use 模型名  同意同一服务内切换模型，保留本次必要上文
/teachers  名单和上轮分工    /team [solo|joint|consult|review]  调整协作与费用
/branch 问题  进入支线    /branches  当前位置    /back  回到原题
/memory  记录说明    /memory on  此后明文保存    /private  停止保存
/memory adapt on|off  同意或停止按星图调整讲解，联网时向主讲发送至多一项相关知识名称和讲法建议
/history  最近记录    /resume 编号  恢复问答    /forget 编号或 all  预览删除
/map [对象或#编号]  本机星图和依据    /map rebuild  重建
/discover  看一条关联及理由    /discover open  继续讲解    /discover skip  跳过
/discover off|on  关闭或恢复关联    /discover reset  清空已看和跳过记录
/export 文件路径  预览导出    /import [new | as 新昵称] 文件路径  预览恢复
/details on|off  显示或收起逐轮耗时与用量详情
/usage  本档案用量与共享额度    /exit  退出    Ctrl+C  停止当前回答";

// Normalize command syntax only. Never change a student's text, names or quotes.
#[cfg(feature = "desktop")]
fn command_tokens(line: &str) -> Vec<String> {
    let fold = |word: &str| {
        word.chars()
            .map(|ch| {
                match ch {
                    '！'..='～' => char::from_u32(ch as u32 - 0xfee0).unwrap_or(ch),
                    _ => ch,
                }
                .to_ascii_lowercase()
            })
            .collect::<String>()
    };
    let mut parts = line.split_whitespace();
    let command = fold(parts.next().unwrap_or_default());
    let mut out = vec![command];
    for (i, word) in parts.enumerate() {
        let syntax = match out[0].as_str() {
            "/profile" => i == 0 || out.get(1).is_some_and(|v| v != "add"),
            "/memory" => i < 2,
            "/model" => i == 0,
            "/resume" | "/forget" | "/settings" | "/team" | "/discover" | "/details" => true,
            _ => false,
        };
        out.push(if syntax { fold(word) } else { word.to_owned() });
    }
    out
}

fn money(micros: u64) -> String {
    format!("¥{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

#[cfg(feature = "desktop")]
fn notice(opt: &Options) {
    use wxt_engine::provider::PricingMode;
    if opt.local() {
        say!("本地管理 · 不联网，不模拟回答。可查看星图、管理档案、导出或恢复。");
    } else if opt.offline() {
        say!(
            "离线演练 · 不联网，仅回放固定月光答案，模拟用量无实际费用。档案和星图保存在独立的 replay 子目录。"
        );
    } else if opt.local_model() {
        say!(
            "接收方为本机模型（{}）· {}。仅连接本机回环地址，不向外部云端发送数据，失败也不回退云端。",
            opt.spec.host,
            opt.spec.model
        );
        say!(
            "本机模型无 API 费用。此目录累计上限 {} 次、{} Token。",
            opt.max_requests,
            opt.effective_max_tokens().unwrap_or(0)
        );
    } else {
        say!(
            "接收方为 {}（{}）· {}。将发送问题、必要上文和教学要求（含年级、语言及偏好）。",
            opt.spec.kind.display_name(),
            opt.spec.host,
            opt.spec.model
        );
        match opt.spec.pricing_mode {
            PricingMode::Estimated => say!(
                "第三方可能处理和留存内容并收费。请勿输入个人信息。此目录累计限额 {} 分、{} 次（参考价表本地估算，以服务商账单为准）。",
                opt.budget_fen,
                opt.max_requests
            ),
            PricingMode::ProviderBilled | PricingMode::LocalFree => say!(
                "第三方可能处理和留存内容并收费。请勿输入个人信息。该模型无内置单价，按服务商账单计费；本机累计上限 {} 次、{} Token。",
                opt.max_requests,
                opt.effective_max_tokens().unwrap_or(0)
            ),
        }
    }
}

fn message(error: EngineError) -> String {
    use EngineError::*;
    use ModelError as M;
    match error {
        Teaching(TeachingError::NeedsClarification) => {
            "请补充原题或关键条件。".into()
        }
        Teaching(TeachingError::Blocked) => "本次内容未通过本地保护检查，未展示回答。普通问题也可能被误拦，可以换个说法。请勿提供私人信息。已发送的请求可能计费。".into(),
        Teaching(e) => e.to_string(),
        Storage(StoreError::BudgetExceeded) => {
            "剩余额度不足，未发起调用。".into()
        }
        Storage(_) => "账本不可用，请退出后检查本地数据目录。".into(),
        Model(M::Authentication) => "服务未接受凭据，请检查密钥或服务权限。".into(),
        Model(M::InsufficientBalance) => "服务账户余额不足。".into(),
        Model(M::ModelNotFound) => "模型名称或接口路径不被服务接受（404），请检查 --model 与 --base-url。".into(),
        Model(M::InvalidRequest) => "请求参数不被服务接受（400），请检查模型配置或缩短问题。".into(),
        Model(M::RateLimited) => "服务正在限流，请稍后再试。".into(),
        Model(M::Unavailable) => "服务暂时不可用。".into(),
        Model(M::Network) => "连接未完成，请检查网络。".into(),
        Model(M::Refused) => "这个请求没有可展示的回答。可以换个角度问相关原理。".into(),
        Model(M::Truncated | M::TooLarge) => "回答过长，未展示残稿。请把问题缩小一些。".into(),
        Model(M::Interrupted | M::Protocol) => "响应中断或格式异常，未展示残稿。".into(),
        Timeout | Model(M::Timeout) => "本次等待超时。".into(),
        Busy => "正在处理上一次操作，请稍后再试。".into(),
        Unauthorized => "档案或模型尚未获准外发。".into(),
        Stale => "这一轮已经失效。".into(),
        _ => "本轮没有完成，请重新提问。".into(),
    }
}

struct Chat {
    engine: Engine,
    provider: Arc<dyn ModelProvider>,
    session: SessionKey,
    student: StudentProfile,
    preferences: Preferences,
    retry: Option<AnswerKey>,
    mode: Mode,
    plan: Option<Plan>,
    book: notebook::Notebook,
    links: discovery::Links,
    recipient: String,
    local: bool,
    details: bool,
    detour: Option<String>,
    generated_question: bool,
}

impl Chat {
    async fn open(
        db: &Arc<SqliteStore>,
        opt: &Options,
        key: Option<&Credential>,
        student: StudentProfile,
    ) -> AppResult<Self> {
        let preferences = db
            .get_preferences(student.id.clone())
            .await?
            .unwrap_or_default();
        let provider = if web::active() && opt.offline() {
            web::examples::provider()?
        } else {
            opt.session_provider(key)?
        };
        let engine = Engine::start(
            provider.clone(),
            db.clone(),
            opt.config(student.id.clone(), preferences),
        )?;
        let session = engine.handle.open(student.clone()).await?;
        let mode = if opt.check { Mode::Solo } else { Mode::Joint };
        engine
            .handle
            .navigate(&session, Navigate::Mode(mode))
            .await?;
        let mut book = notebook::Notebook::default();
        if !opt.check {
            book.wake(db, student.id.clone());
        }
        let recipient = if opt.local_model() {
            format!("本机模型（{}）", opt.spec.host)
        } else if opt.spec.kind == wxt_model::ProviderKind::OpenAiCompatible {
            format!("{}（{}）", opt.spec.kind.display_name(), opt.spec.host)
        } else {
            opt.spec.kind.display_name().to_owned()
        };
        Ok(Self {
            links: discovery::Links::default(),
            recipient,
            local: opt.local(),
            details: !web::active() && !std::io::stdin().is_terminal(),
            detour: None,
            generated_question: false,
            mode,
            plan: None,
            book,
            engine,
            provider,
            session,
            student,
            preferences,
            retry: None,
        })
    }
    async fn ask(
        &mut self,
        db: &Arc<SqliteStore>,
        interrupt: &mut Interrupt,
        question: Option<&str>,
    ) -> AppResult<bool> {
        use wxt_engine::exploration::{Intent, intent};
        if let Some(line) = question
            && local_reply(line).is_none()
        {
            match intent(line) {
                Intent::Quote => {
                    self.book.suggest_quote();
                    return Ok(false);
                }
                Intent::Return(action, followup) => {
                    if followup.starts_with(['/', '／']) {
                        feedback!("请把操作指令与问题分开输入。本次未返回或发送。");
                        return Ok(false);
                    }
                    if let Some(reply) = local_reply(followup) {
                        feedback!("本地提示　{reply}");
                        return Ok(false);
                    }
                    // In the main conversation a named return with a question
                    // is a reference, not a branch switch. Keep its subject for
                    // history selection, delivery and the student's own record.
                    let handle = &self.engine.handle;
                    if !followup.is_empty()
                        && matches!(action, Navigate::Return(_))
                        && handle
                            .navigate(&self.session, Navigate::Position)
                            .await?
                            .depth
                            == 0
                    {
                        return self.ask_with_origin(db, interrupt, Some(line), false).await;
                    }
                    match handle.navigate(&self.session, action).await {
                        Ok(pos) => {
                            self.clear_local();
                            feedback!(
                                "已回到{}，支线回答没有加入当前上文。",
                                if pos.depth == 0 {
                                    "主线"
                                } else {
                                    "上一级话题"
                                }
                            );
                            if !followup.is_empty() {
                                return self
                                    .ask_with_origin(db, interrupt, Some(followup), false)
                                    .await;
                            }
                        }
                        Err(EngineError::Teaching(TeachingError::NeedsClarification)) => {
                            feedback!("没有找到这条主线问题。请先返回上一级或说明原题。")
                        }
                        Err(EngineError::Invalid) => feedback!("当前已在主线。"),
                        Err(e) => return Err(e.into()),
                    }
                    return Ok(false);
                }
                Intent::Question => {}
            }
        }
        self.ask_with_origin(db, interrupt, question, false).await
    }
    async fn ask_with_origin(
        &mut self,
        db: &Arc<SqliteStore>,
        interrupt: &mut Interrupt,
        question: Option<&str>,
        generated: bool,
    ) -> AppResult<bool> {
        self.ask_prepared(db, interrupt, question, generated, None)
            .await
    }
    async fn ask_prepared(
        &mut self,
        db: &Arc<SqliteStore>,
        interrupt: &mut Interrupt,
        question: Option<&str>,
        generated: bool,
        reference: Option<wxt_engine::visual::Reference>,
    ) -> AppResult<bool> {
        // Keep the origin across an explicit retry of this same question.
        if question.is_some() {
            self.generated_question = generated;
        }
        if self.local {
            say!("本地管理模式不回答问题。输入 /help 查看档案和星图操作。");
            return Ok(false);
        }
        self.links.pending = None;
        self.detour = None;
        self.plan = None;
        self.book.invalidate_preview();
        self.book.clear_reference();
        let handle = self.engine.handle.clone();
        let h = &handle;
        let t0 = Instant::now();
        let pending = match question {
            Some(q) => {
                self.retry = None;
                if let Some(reply) = local_reply(q) {
                    feedback!("本地提示　{reply}");
                    return Ok(false);
                }
                if web::stopping() {
                    feedback!("已停止，未发起讲解。");
                    return Ok(false);
                }
                let hint = if !generated
                    && self.book.recording()
                    && self.book.adapt
                    && !q.starts_with(wxt_learning::SUGGESTED)
                {
                    let load = async {
                        // Leave the queue and the student conversation usable
                        // on a cold upgrade or a long rebuild. No stale hints.
                        let who = self.student.id.clone();
                        if db.drain_learning(who.clone(), 16).await? == 16 {
                            return Ok(vec![]);
                        }
                        db.evidence(who).await
                    };
                    let snapshot = tokio::select! {
                        biased;
                        _=interrupt.recv()=>{feedback!("已取消，未发起讲解。");return Ok(false);}
                        _=web::cancelled()=>{feedback!("已停止，未发起讲解。");return Ok(false);}
                        data=tokio::time::timeout(std::time::Duration::from_millis(500),load)=>data.unwrap_or(Err(StoreError::Unavailable)),
                    };
                    match snapshot {
                        Ok(items) => wxt_engine::teaching::LessonHint::select_for_picture(
                            self.student.id.clone(),
                            q,
                            &items,
                            reference.as_ref(),
                        ),
                        Err(_) => {
                            feedback!("本机星图暂不可用，本次按普通方式讲解。");
                            None
                        }
                    }
                } else {
                    None
                };
                if web::stopping() {
                    return Ok(false);
                }
                tokio::select! {
                    biased;
                    _=interrupt.recv()=>{feedback!("已取消。");return Ok(false);}
                    result=h.ask_with_reference(&self.session,q,hint,reference)=>result,
                }
            }
            None => match self.retry.take() {
                Some(previous) => h.retry(&previous).await,
                None => {
                    say!("没有可重试的请求。");
                    return Ok(false);
                }
            },
        };
        let mut ticket = match pending {
            Ok(t) => t,
            Err(EngineError::Teaching(TeachingError::NeedsClarification))
                if question.is_some_and(|q| {
                    q.contains("哪一步") || q.contains("哪里错") || q.contains("哪儿错")
                }) =>
            {
                feedback!("能把原题和当时的计算过程一起发来吗？");
                return Ok(false);
            }
            Err(e) => {
                feedback!("{}", message(e));
                return Ok(false);
            }
        };
        if !ticket.panel.advisers.is_empty() {
            say!(
                "正在核对各科意见，最多 {} 次调用，可按 Ctrl+C 中止。",
                ticket.panel.advisers.len() + 1
            );
        }
        let status = tokio::select! {
            biased;
            _=interrupt.recv()=>{ticket.cancel(); ticket.wait_finished().await?}
            _=web::cancelled()=>{ticket.cancel(); ticket.wait_finished().await?}
            ready=ticket.wait_ready()=>ready?,
        };
        let mut complete = false;
        match status.phase {
            Phase::Ready => {
                let ready = t0.elapsed();
                let displayed = if web::active() {
                    web::deliver(h, &mut ticket, question).await
                } else {
                    #[cfg(feature = "desktop")]
                    {
                        display(h, &mut ticket, interrupt).await
                    }
                    #[cfg(not(feature = "desktop"))]
                    {
                        return Err("移动端未连接。".into());
                    }
                };
                match displayed {
                    Ok(Phase::Completed) => {
                        complete = true;
                        if self.details {
                            if let Some(ms) = self.provider.first_chunk_ms(&ticket.attempt) {
                                print!("主讲首片 {} ms · ", ms);
                            }
                            say!(
                                "审核就绪 {} ms · 本轮 {} ms",
                                ready.as_millis(),
                                t0.elapsed().as_millis()
                            );
                        }
                    }
                    Ok(_) => feedback!("已停止输出。本次回答不加入上文。"),
                    Err(e) => return Err(e),
                }
            }
            Phase::Cancelled => feedback!("已取消。已发送的请求仍可能计费，可稍后查看 /usage。"),
            _ => {
                let err = status.error.unwrap_or(EngineError::Task);
                feedback!("{}", message(err));
                if err.allows_manual_retry() {
                    self.retry = Some(ticket.answer.clone());
                    say!("上次请求可能已产生费用。仅输入 /retry 才会重新调用。");
                }
            }
        }
        if complete {
            self.explain_team(&ticket);
            self.record(db, &ticket).await?;
            if self.preferences.allow_extension
                && !self.preferences.brief
                && !self.offer(db, &ticket).await.unwrap_or(true)
                && let Some(q) = ticket.panel.plan.suggestion()
            {
                say!("可选支线　{q} 输入 /branch 继续，或直接问别的。");
                self.links.invited = true;
                self.detour = Some(q);
            }
        }
        self.turn_usage(db, &ticket).await?;
        Ok(complete)
    }
    #[cfg(feature = "desktop")]
    async fn usage(&self, db: &SqliteStore, opt: &Options) -> AppResult<()> {
        use wxt_engine::provider::PricingMode;
        let me = db
            .usage(opt.account().into(), Some(self.student.id.clone()))
            .await?;
        let all = db.usage(opt.account().into(), None).await?;
        let occupied = all
            .confirmed
            .cost_micros
            .saturating_add(all.pending.cost_micros)
            .saturating_add(all.reserved.cost_micros);
        let requests = all.confirmed_requests + all.pending_requests + all.reserved_requests;
        let used_tokens = all
            .confirmed
            .input_tokens
            .saturating_add(all.confirmed.output_tokens)
            .saturating_add(all.pending.input_tokens)
            .saturating_add(all.pending.output_tokens)
            .saturating_add(all.reserved.input_tokens)
            .saturating_add(all.reserved.output_tokens);
        if opt.offline() {
            say!("以下为模拟用量和额度，无实际费用。");
        } else if opt.local_model() {
            say!("以下为本机模型（{}）用量，无 API 费用。", opt.spec.host);
        } else if opt.spec.pricing_mode == PricingMode::ProviderBilled {
            say!(
                "当前模型（{}）无内置单价，费用以服务商账单为准，本机按次数与 Token 上限控制。",
                opt.spec.model
            );
        }
        if opt.offline() || opt.spec.pricing_mode == PricingMode::Estimated {
            say!(
                "本档案已确认 {} 次 · 输入 {} / 输出 {} Token · 费用估算 {}",
                me.confirmed_requests,
                me.confirmed.input_tokens,
                me.confirmed.output_tokens,
                money(me.confirmed.cost_micros)
            );
            say!(
                "待核对 {} 次 {} · 预留 {} 次 {} · 共享剩余 {} 次 {}",
                me.pending_requests,
                money(me.pending.cost_micros),
                me.reserved_requests,
                money(me.reserved.cost_micros),
                opt.max_requests.saturating_sub(requests),
                money((opt.budget_fen * 10_000).saturating_sub(occupied))
            );
        } else {
            let max_tokens = opt.effective_max_tokens().unwrap_or(0);
            say!(
                "本档案已确认 {} 次 · 输入 {} / 输出 {} Token · {}",
                me.confirmed_requests,
                me.confirmed.input_tokens,
                me.confirmed.output_tokens,
                if opt.local_model() {
                    "本机免费"
                } else {
                    "按服务商账单"
                }
            );
            say!(
                "待核对 {} 次 · 预留 {} 次 · 共享剩余 {} 次 · 剩余 Token 上限 {}",
                me.pending_requests,
                me.reserved_requests,
                opt.max_requests.saturating_sub(requests),
                max_tokens.saturating_sub(used_tokens)
            );
        }
        Ok(())
    }
    async fn settings(&mut self, db: &SqliteStore, setting: Option<&str>) -> AppResult<()> {
        let mut p = self.preferences;
        match setting {
            Some("brief") => p.brief = true,
            Some("normal") => p.brief = false,
            Some("extend") => p.allow_extension = true,
            Some("focus") => p.allow_extension = false,
            None => (),
            _ => {
                say!("{COMMANDS}");
                return Ok(());
            }
        }
        if self.preferences != p {
            self.links.pending = None;
            self.detour = None;
            db.save_preferences(self.student.id.clone(), p).await?;
            self.engine.handle.preferences(&self.session, p).await?;
            self.preferences = p;
        }
        say!(
            "讲解偏好　{} · {}",
            if p.brief { "简答" } else { "常规" },
            if p.allow_extension {
                "允许可选拓展"
            } else {
                "只答当前问题"
            }
        );
        Ok(())
    }
}

fn grade(text: &str) -> Option<u8> {
    text.parse().ok().filter(|n| (1..=12).contains(n))
}
fn nickname(value: &str) -> bool {
    (1..=12).contains(&value.chars().count())
        && value.chars().all(char::is_alphabetic)
        && local_reply(value).is_none()
}
fn profile(id: StudentId, name: &str, grade: u8, language: &str) -> StudentProfile {
    StudentProfile {
        id,
        nickname: name.into(),
        grade,
        language: language.into(),
        version: 1,
    }
}
async fn students(db: &SqliteStore) -> AppResult<Vec<StudentProfile>> {
    Ok(db
        .profiles()
        .await?
        .into_iter()
        .filter(|p| !p.id.0.starts_with("system-"))
        .collect())
}
async fn select(
    db: &SqliteStore,
    active: Option<&Chat>,
    args: &[&str],
) -> AppResult<Option<StudentProfile>> {
    let profiles = students(db).await?;
    match args {
        [] => {
            for (i, p) in profiles.iter().enumerate() {
                if !nickname(&p.nickname) {
                    continue;
                }
                let marker = if active.is_some_and(|a| a.student.id == p.id) {
                    "*"
                } else {
                    " "
                };
                say!("{marker} {}　{}　{} 年级", i + 1, p.nickname, p.grade);
            }
            say!("用 /profile add 昵称 年级 新建，或 /profile use 编号 切换。");
        }
        ["use", n] => {
            if let Some(p) = n
                .parse::<usize>()
                .ok()
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| profiles.get(i))
            {
                return Ok(Some(p.clone()));
            } else {
                feedback!("没有该编号。");
            }
        }
        ["add", name, g, ..] if (args.len() == 3 || args.len() == 4) && nickname(name) => {
            let lang = args.get(3).copied().unwrap_or("zh-CN");
            if let Some(g) = grade(g)
                && matches!(lang, "zh-CN" | "zh-TW" | "en")
            {
                if profiles.iter().any(|p| p.nickname == *name) {
                    feedback!("昵称已使用，请用 /profile use 编号 选择已有档案。");
                    return Ok(None);
                }
                let id = StudentId(format!("student-{:08}", profiles.len() + 1));
                let p = profile(id, name, g, lang);
                return Ok(Some(db.save_profile(p).await?));
            }
            feedback!("年级为 1 到 12，语言可选 zh-CN、zh-TW、en。");
        }
        ["grade", g] if active.is_some() && grade(g).is_some() => {
            let mut p = active.unwrap().student.clone();
            p.grade = grade(g).unwrap();
            p.version += 1;
            return Ok(Some(db.save_profile(p).await?));
        }
        _ => feedback!("使用 /profile add 小禾 6 ，请用 1 至 12 个汉字或字母作为昵称，不填真名。"),
    }
    Ok(None)
}

struct Host {
    interrupt: Interrupt,
    db: Arc<SqliteStore>,
    opt: Options,
    key: Option<Credential>,
    chat: Option<Chat>,
}
impl Host {
    async fn stop(&mut self) -> AppResult<()> {
        if let Some(mut c) = self.chat.take() {
            let ended = c.book.stop(&self.db).await;
            c.engine.shutdown().await?;
            ended?;
        }
        Ok(())
    }
    async fn switch(&mut self, p: StudentProfile) -> AppResult<()> {
        self.stop().await?;
        if !nickname(&p.nickname) || !matches!(p.language.as_str(), "zh" | "zh-CN" | "zh-TW" | "en")
        {
            return Err("档案字段不符合要求。".into());
        }
        say!(
            "当前档案　{} · {} 年级 · {}。已开启新的临时会话。",
            p.nickname,
            p.grade,
            p.language
        );
        self.chat = Some(Chat::open(&self.db, &self.opt, self.key.as_ref(), p).await?);
        Ok(())
    }
    #[cfg(feature = "desktop")]
    async fn interact(&mut self) -> AppResult<()> {
        let profiles = students(&self.db).await?;
        if !self.opt.local() {
            say!(
                "欢迎来到问星图。可以随时让我换种讲法。默认临时问答，退出后不恢复对话。/memory on 可从新会话开始在本机明文保存。"
            );
        }
        if profiles.len() == 1 {
            self.switch(profiles[0].clone()).await?;
        } else {
            select(&self.db, None, &[]).await?;
        }
        if self.chat.is_none() {
            say!("例如输入 /profile add 小禾 6 创建六年级档案。请使用昵称。");
        }
        if self.opt.local() {
            say!("/history 查看记录，/map 查看星图，/import 文件路径 恢复个人档案。");
        } else {
            say!("选好档案后直接提问。/teachers 查看老师，/help 查看操作。");
        }
        let mut terminal = Terminal::start()?;
        let mut transfer_preview = None;
        while let Some(line) = terminal
            .next(
                &mut self.interrupt,
                self.chat.as_ref().is_some_and(|c| c.book.recording()),
            )
            .await?
        {
            let line = line.trim();
            if line.is_empty() {
                transfer_preview = None;
                if let Some(c) = self.chat.as_mut() {
                    c.book.invalidate_preview();
                }
                continue;
            }
            let tokens;
            let words: Vec<&str> = if line.starts_with(['/', '／']) {
                tokens = command_tokens(line);
                tokens.iter().map(String::as_str).collect()
            } else {
                line.split_whitespace().collect()
            };
            if !matches!(words.first(), Some(&"/forget" | &"/resume"))
                && let Some(c) = self.chat.as_mut()
            {
                c.book.invalidate_preview();
            }
            if let Some(&command @ ("/import" | "/export")) = words.first() {
                self.transfer(command, line, &mut transfer_preview).await?;
                continue;
            }
            transfer_preview = None;
            match &words[..] {
                ["/exit", ..] => break,
                ["/help"] => {
                    say!("{COMMANDS}");
                    continue;
                }
                ["/profile", args @ ..] => {
                    // A failed handoff must not silently answer as the prior student.
                    if !matches!(args.first(), None | Some(&"grade")) {
                        self.stop().await?;
                    }
                    if let Some(p) = select(&self.db, self.chat.as_ref(), args).await? {
                        self.switch(p).await?;
                    }
                    continue;
                }
                _ => (),
            }
            let Some(c) = self.chat.as_mut() else {
                say!("请先选择档案，或输入 /profile add 小禾 6 创建档案。");
                continue;
            };
            match &words[..] {
                ["/discover", args @ ..] => c.discover(&self.db, &mut self.interrupt, args).await?,
                ["/memory", "on"] | ["/branch" | "/retry", ..] if self.opt.local() => {
                    say!("本地管理模式不进行问答或开启记录。")
                }
                ["/teachers" | "/team" | "/branches" | "/back", ..] => {
                    c.collaboration(&words).await?
                }
                ["/branch", ..] => c.fork(&self.db, &mut self.interrupt, &words).await?,
                [
                    "/memory" | "/private" | "/history" | "/resume" | "/forget" | "/map",
                    ..,
                ] => c.notebook(&self.db, &words).await?,
                ["/new" | "/clear"] => {
                    c.reset().await?;
                    say!("本次上文已清除。终端滚屏和服务商副本不受影响。");
                }
                ["/retry"] => {
                    c.ask(&self.db, &mut self.interrupt, None).await?;
                }
                ["/details", state @ ("on" | "off")] => {
                    c.details = *state == "on";
                    say!(
                        "本次会话{}逐轮耗时与用量详情。/usage 可随时查看累计账本。",
                        if c.details { "显示" } else { "收起" }
                    );
                }
                ["/usage"] => c.usage(&self.db, &self.opt).await?,
                ["/settings", args @ ..] if args.len() <= 1 => {
                    c.settings(&self.db, args.first().copied()).await?
                }
                ["/model"] => {
                    notice(&self.opt);
                    if self.opt.remote() {
                        if self.opt.spec.kind == wxt_model::ProviderKind::DeepSeek {
                            say!(
                                "输入 /model use flash 或 /model use pro 切换并保留必要上文。Pro 的预估单价更高。"
                            );
                        } else {
                            say!(
                                "输入 /model use <模型名> 在同一服务（{}）内切换模型并保留必要上文。",
                                self.opt.spec.host
                            );
                        }
                    }
                }
                ["/model", "use", name] if self.opt.remote() => {
                    let target = if self.opt.spec.kind == wxt_model::ProviderKind::DeepSeek {
                        options::deployment(name)
                            .map(wxt_model::ProviderSpec::deepseek)
                            .ok_or("模型可选 flash 或 pro。")
                    } else {
                        self.opt.spec.with_model(name).map_err(|e| e.message())
                    };
                    match target {
                        Ok(next_spec) => {
                            let provider =
                                options::provider_for_spec(&next_spec, self.key.as_ref())?;
                            match c
                                .engine
                                .handle
                                .change_model(&c.session, next_spec.model.clone(), provider.clone())
                                .await
                            {
                                Ok(()) => {
                                    c.provider = provider;
                                    c.clear_local();
                                    self.opt.spec = next_spec;
                                    notice(&self.opt);
                                }
                                Err(EngineError::Unauthorized) => {
                                    say!(
                                        "目标模型与当前计费上限模式不同，请重启并以 --model {} 启动。",
                                        next_spec.model
                                    );
                                }
                                Err(e) => return Err(e.into()),
                            }
                        }
                        Err(msg) => say!("{msg}"),
                    }
                }
                _ if line.starts_with(['/', '／']) => {
                    say!("未识别的命令，输入 /help 查看操作。")
                }
                _ => {
                    c.ask(&self.db, &mut self.interrupt, Some(line)).await?;
                }
            }
        }
        Ok(())
    }
    #[cfg(feature = "desktop")]
    async fn check(&mut self) -> AppResult<()> {
        let student = self
            .db
            .save_profile(profile(PROBE.into(), "小禾", 6, "zh-CN"))
            .await?;
        self.switch(student).await?;
        let c = self.chat.as_mut().unwrap();
        if !c
            .ask(
                &self.db,
                &mut self.interrupt,
                Some("月光也能照出影子吗？请只用一句话回答。"),
            )
            .await?
        {
            return Err("没有收到可展示的完整回答，未自动重试。".into());
        }
        say!("连接检查完成。");
        Ok(())
    }
}

impl Host {
    async fn open(
        mut opt: Options,
        key: Option<Credential>,
        interrupt: Interrupt,
    ) -> AppResult<Self> {
        let db = Arc::new(SqliteStore::open(&opt.dir)?);
        if let Err(e) = db
            .ensure_mode_for(opt.offline(), opt.account().into())
            .await
        {
            Arc::try_unwrap(db)
                .map_err(|_| "数据库仍在使用。")?
                .shutdown()
                .await?;
            return Err(match e {
                StoreError::Conflict => {
                    "数据目录用途不匹配。演练与正式档案不能混用，请核对 --data-dir 路径。".into()
                }
                _ => e.into(),
            });
        }
        (opt.budget_fen, opt.max_requests) = db
            .limits(opt.account().into(), opt.overrides.0, opt.overrides.1)
            .await?;
        if opt.keychain() {
            db.bind_credential(opt.account().into(), 1).await?;
        }
        Ok(Self {
            interrupt,
            db,
            opt,
            key,
            chat: None,
        })
    }

    async fn close(mut self) -> AppResult<()> {
        let stopped = self.stop().await;
        Arc::try_unwrap(self.db)
            .map_err(|_| "数据库仍在使用。")?
            .shutdown()
            .await?;
        stopped
    }
}

#[cfg(feature = "desktop")]
pub async fn run(opt: Options, web: bool) -> AppResult<()> {
    let key = opt.credential()?;
    let mut host = Host::open(opt, key, interrupts()?).await?;
    if !web {
        notice(&host.opt);
    }
    let result = if web {
        web::serve(&mut host).await
    } else if host.opt.check {
        host.check().await
    } else {
        host.interact().await
    };
    host.close().await?;
    result
}
