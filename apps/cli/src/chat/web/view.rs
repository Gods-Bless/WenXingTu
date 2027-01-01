use super::*;
use wxt_learning::{Kind, definition, display_question, project};
use wxt_local::memory::Record;

// Only the explicitly selected state of a confirmed diagram can be referenced.
// Browser navigation, presentation and the other turns are never sent as context.
#[derive(Default)]
pub(super) struct Browser {
    levels: Vec<Vec<Turn>>,
    next_exploration: u64,
    reference_rejected: bool,
    // Like collaboration mode, scoped to the current profile visit.
    pictures: PictureMode,
    reading_revision: u64,
    page: String,
    detail: Option<i64>,
    consent: bool,
    preview: Option<i64>,
    resume_preview: Option<i64>,
    note: String,
    graph_key: String,
    source_limit: usize,
}

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum PictureMode {
    #[default]
    Auto,
    Manual,
    Off,
}

fn short_question(r: &Record, max_chars: usize) -> String {
    if !r.displayable() {
        return "当前保护规则已隐藏正文".to_owned();
    }
    let clean = display_question(&r.question);
    let mut chars = clean.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

// Historical drawings are rebuilt from the currently visible text. Do not
// consult new evidence or reconstruct a figure for a quotation/correction.
fn record_diagram(r: &Record, grade: u8) -> Option<wxt_engine::visual::Diagram> {
    if r.quoted || r.answer.is_empty() || !r.displayable() {
        return None;
    }
    wxt_engine::visual::plan(grade, display_question(&r.question), &r.answer)
}

fn record(r: &Record) -> Value {
    if !r.displayable() {
        return json!({"id":r.id,"question":"当前保护规则已隐藏正文","hidden":true,"revision":r.revision});
    }
    json!({"id":r.id,"question":display_question(&r.question),"answer":r.answer,"quoted":r.quoted,"revision":r.revision,"hint":r.prior_hint,"suggested":r.question.starts_with(wxt_learning::SUGGESTED)})
}
async fn position(c: &Chat) -> AppResult<usize> {
    Ok(c.engine
        .handle
        .navigate(&c.session, Navigate::Position)
        .await?
        .depth)
}
impl Browser {
    fn resolve(&self, selection: &Selection) -> Option<wxt_engine::visual::Reference> {
        if self.pictures == PictureMode::Off || self.page != "ask" || self.detail.is_some() {
            return None;
        }
        let source = self
            .levels
            .last()?
            .iter()
            .find(|t| t.body["explorationId"].as_u64() == Some(selection.source))?;
        source.exploration.as_ref()?.reference(&selection.state)
    }

    fn set_pictures(&mut self, mode: PictureMode) {
        if mode == PictureMode::Off && self.pictures != mode {
            // Re-enabling pictures must not revive a previously issued handle.
            for turn in self.levels.iter_mut().flatten() {
                if let Some(body) = turn.body.as_object_mut() {
                    body.remove("reference");
                    if turn.exploration.is_some() {
                        self.next_exploration += 1;
                        body.insert("explorationId".into(), json!(self.next_exploration));
                    }
                }
            }
        }
        self.pictures = mode;
    }

    fn clear(&mut self) {
        self.levels.clear();
        // Let the page discard its draft and anchors only after a successful
        // change of conversation, including when a lost response is recovered.
        self.reading_revision += 1;
        self.detail = None;
        self.page = "ask".into();
        self.graph_key.clear();
    }

    async fn apply(&mut self, host: &mut Host, a: &Command) -> AppResult<()> {
        let text = a.text.trim();
        let op = a.op.as_str();
        if op != "delete" {
            self.preview = None
        }
        if op != "resume" {
            self.resume_preview = None
        }
        if let Some(c) = host.chat.as_mut()
            && op != "delete"
        {
            c.book.invalidate_preview()
        }
        if op == "profiles" {
            host.stop().await?;
            *self = Self {
                next_exploration: self.next_exploration,
                ..Self::default()
            };
            return Ok(());
        }
        if op == "grade" && (1..=12).contains(&a.grade) {
            if let Some(c) = host.chat.as_ref() {
                let grade = a.grade.to_string();
                if let Some(student) = select(&host.db, Some(c), &["grade", &grade]).await? {
                    host.switch(student).await?;
                    self.clear();
                    self.consent = false;
                    self.page = "settings".into();
                    self.note = format!(
                        "已调整为 {} 年级，并开启新的临时会话。已保存的学习记录不受影响。",
                        a.grade
                    );
                }
            }
            return Ok(());
        }
        if op == "create" || op == "choose" {
            if host.chat.is_some() {
                return Ok(());
            }
            let grade = a.grade.to_string();
            let index = a.id.to_string();
            let v = if op == "choose" {
                vec!["use", index.as_str()]
            } else {
                vec!["add", text, grade.as_str()]
            };
            if let Some(student) = select(&host.db, None, &v).await? {
                host.switch(student).await?;
                self.clear();
            } else {
                self.note = if op == "choose" {
                    "没有找到这个档案，请重新选择。"
                } else if !nickname(text) {
                    "请用 1 到 12 个汉字或字母，勿填真名。"
                } else if !(1..=12).contains(&a.grade) {
                    "请选择 1 到 12 年级。"
                } else {
                    "这个昵称已经用过了。请在上方选择已有档案，或换个昵称。"
                }
                .into();
            }
            return Ok(());
        }
        let Some(c) = host.chat.as_mut() else {
            return Ok(());
        };
        let db = &host.db;
        let id = a.id.to_string();
        let who = c.student.id.clone();
        match op {
            "ask" | "branch" | "open" | "detour" => {
                if c.local || host.opt.remote() && !self.consent {
                    self.note = "请先确认本次会话的外发范围。".into();
                    return Ok(());
                }
                if matches!(op, "ask" | "branch")
                    && (text.is_empty() || text.len() > 16384 || text.starts_with(['/', '／']))
                {
                    self.note = "请输入文字问题。网页不执行终端指令。".into();
                    return Ok(());
                }
                if OUTPUT.with(|o| o.stop.is_cancelled()) {
                    return Ok(());
                }
                let session = c.session.clone();
                let detour = c.detour.clone();
                let title = if op == "detour" {
                    let Some(q) = detour.as_deref() else {
                        return Ok(());
                    };
                    q
                } else if op == "open" {
                    c.links
                        .pending
                        .as_ref()
                        .map(|l| l.title)
                        .unwrap_or_default()
                } else {
                    text
                };
                let reference = if let Some(choice) = &a.reference {
                    // A draft attachment must never mask a local safety or
                    // privacy response, even when the figure is no longer valid.
                    if let Some(reply) = local_reply(text) {
                        self.note = format!("本地提示　{reply}");
                        return Ok(());
                    }
                    let Some(reference) = self.resolve(choice) else {
                        self.note = "这一步已失效。请重新选择图解或移除引用，草稿仍在。".into();
                        return Ok(());
                    };
                    use wxt_engine::exploration::{Intent, intent};
                    if !matches!(intent(text), Intent::Question)
                        || !wxt_engine::teaching::accepts_reference(text)
                    {
                        self.note = "要离开这道题，请先移除图解引用。".into();
                        return Ok(());
                    }
                    Some(reference)
                } else {
                    None
                };
                self.page = "ask".into();
                self.detail = None;
                let selected = reference.as_ref().zip(a.reference.as_ref()).map(|(reference,choice)| {
                    json!({"source":choice.source, "state":choice.state, "summary":reference.summary()})
                });
                match op {
                    "detour" => c.fork(db, &mut host.interrupt, &["/branch"]).await?,
                    "open" => c.discover(db, &mut host.interrupt, &["open"]).await?,
                    "branch" => c.fork(db, &mut host.interrupt, &["/branch", text]).await?,
                    "ask" if reference.is_some() => {
                        c.ask_prepared(db, &mut host.interrupt, Some(text), false, reference)
                            .await?;
                    }
                    _ => {
                        c.ask(db, &mut host.interrupt, Some(text)).await?;
                    }
                }
                if session != c.session {
                    self.clear();
                    return Ok(());
                }
                let depth = position(c).await?;
                self.levels.resize_with(depth + 1, Vec::new);
                if let Some(mut turn) = OUTPUT.with(|o| o.shown.take()) {
                    turn.body["question"] = json!(title);
                    turn.body["source"] = json!(c.book.selected);
                    if turn.exploration.is_some() {
                        self.next_exploration += 1;
                        turn.body["explorationId"] = json!(self.next_exploration);
                    }
                    if let Some(reference) = selected {
                        turn.body["reference"] = reference;
                        self.reference_rejected = false;
                    }
                    let rows = &mut self.levels[depth];
                    // A stable reading anchor even for repeated questions and a full window.
                    let previous = rows
                        .last()
                        .and_then(|r| r.body["number"].as_u64())
                        .unwrap_or(0);
                    turn.body["number"] = json!(previous + 1);
                    if rows.len() >= 20 {
                        let evicted = rows.remove(0);
                        if let Some(id) = evicted.body["explorationId"].as_u64() {
                            for t in rows.iter_mut().chain(std::iter::once(&mut turn)) {
                                if t.body["reference"]["source"].as_u64() == Some(id)
                                    && let Some(fields) = t.body.as_object_mut()
                                {
                                    fields.remove("reference");
                                }
                            }
                        }
                    }
                    rows.push(turn);
                }
            }
            "consent" => {
                self.consent = true;
            }
            "back" => {
                c.back().await?;
                self.levels.truncate(position(c).await? + 1);
                self.page = "ask".into();
            }
            "clear" => {
                c.reset().await?;
                self.clear();
            }
            "record" if !c.local && !c.book.recording() => {
                c.memory_command(db, &["/memory", "on"]).await?;
                self.clear();
            }
            "adapt" if !c.local && matches!(text, "on" | "off") => {
                c.memory_command(db, &["/memory", "adapt", text]).await?;
            }
            "private" => {
                c.memory_command(db, &["/private"]).await?;
                self.clear();
                self.note = "已停止记录并清空上文。未发送的草稿只留在当前页面。".into();
            }
            "page" if matches!(text, "ask" | "map" | "history" | "settings") => {
                self.page = text.into();
                self.detail = None;
            }
            "detail" if a.id > 0 => {
                db.record(who, a.id).await?;
                self.detail = Some(a.id);
            }
            "close" => {
                self.detail = None;
            }
            "quote" | "correct" if self.detail == Some(a.id) => {
                if op == "correct" {
                    let error = if text.is_empty() {
                        "更正内容不能为空，请写下你想改成的话。"
                    } else if text.len() > 16384 {
                        "更正内容太长，请缩短后再试。"
                    } else if !wxt_engine::teaching::TeachingPolicy::allows_history_question(text) {
                        "这段话未通过本机保护检查，请检查是否包含私人信息或危险操作。"
                    } else {
                        ""
                    };
                    if !error.is_empty() {
                        self.note = error.into();
                        return Ok(());
                    }
                }
                let page = self.page.clone();
                let args = if op == "quote" {
                    vec!["/memory", "quote", &id]
                } else {
                    vec!["/memory", "correct", &id, text]
                };
                c.memory_command(db, &args).await?;
                self.clear();
                self.page = page;
                self.note = "已更新记录并清空当前上文。关联将根据有效依据重新判断。".into();
            }
            "preview" if self.detail == Some(a.id) => {
                c.memory_command(db, &["/forget", &id]).await?;
                self.preview = Some(a.id);
            }
            "delete" if self.preview.take() == Some(a.id) && c.book.preview == Some(Some(a.id)) => {
                c.memory_command(db, &["/forget", &id, "confirm"]).await?;
                self.clear();
                self.page = "history".into();
                self.note =
                    "记录与对应依据已删除。已回到临时模式，原有记录其余部分不受影响。".into();
            }
            "resumePreview" if !c.local && self.detail == Some(a.id) => {
                if c.load_resume(db, a.id).await?.is_some() {
                    self.resume_preview = Some(a.id);
                }
            }
            "resume" if !c.local && self.resume_preview.take() == Some(a.id) => {
                if host.opt.remote() && !self.consent {
                    self.note = "请先确认本次会话的外发范围。".into();
                    return Ok(());
                }
                if let Some((rows, truncated)) = c.load_resume(db, a.id).await?
                    && let Some(count) = c.apply_resume(a.id, &rows, truncated).await?
                {
                    let turns = rows
                        .iter()
                        .enumerate()
                        .map(|(i, r)| Turn {
                            body: json!({
                                "number": i + 1,
                                "question": display_question(&r.question),
                                "answer": r.answer,
                                "diagram": record_diagram(r,c.student.grade),
                                "guides": [],
                                "source": r.id,
                            }),
                            exploration: None,
                        })
                        .collect();
                    self.clear();
                    self.levels.push(turns);
                    self.note = format!(
                        "已恢复至 #{}（共 {} 轮），现在可以接着往下问。",
                        a.id, count
                    );
                }
            }
            "pictures" if matches!(text, "auto" | "manual" | "off") => {
                self.set_pictures(match text {
                    "manual" => PictureMode::Manual,
                    "off" => PictureMode::Off,
                    _ => PictureMode::Auto,
                });
            }
            "setting" if matches!(text, "brief" | "normal" | "extend" | "focus") => {
                c.settings(db, Some(text)).await?;
            }
            "team" if matches!(text, "solo" | "joint" | "consult" | "review") && !c.local => {
                c.collaboration(&["/team", text]).await?;
                c.links.pending = None;
                c.detour = None;
            }
            "discovery" if matches!(text, "on" | "off" | "reset" | "skip" | "") => {
                let args = if text.is_empty() { vec![] } else { vec![text] };
                c.discover(db, &mut host.interrupt, &args).await?;
                if text.is_empty() && c.links.pending.is_none() {
                    self.note = "暂时没有合适的新联系。可以继续问你感兴趣的问题。".into()
                }
                if text == "skip" {
                    self.note = "已跳过这个主题。以后仍可以直接提问。".into()
                }
            }
            "graph" => {
                self.graph_key = text.to_owned();
                self.source_limit = 12;
            }
            "more" => {
                self.graph_key = text.to_owned();
                self.source_limit = (self.source_limit.max(12) + 24).min(20000);
            }
            _ => {
                self.note = "这个操作已失效，请重新选择。".into();
            }
        }
        Ok(())
    }

    pub(super) async fn process(&mut self, host: &mut Host, a: Command) -> AppResult<Value> {
        self.note.clear();
        self.reference_rejected = a.reference.is_some();
        if let Err(e) = self.apply(host, &a).await {
            match e.downcast_ref::<StoreError>() {
                Some(StoreError::NotFound | StoreError::Invalid | StoreError::Conflict) => {
                    self.note = "记录或选项已失效，请重新选择。".into();
                    self.detail = None;
                    self.preview = None;
                }
                _ => return Err(e),
            }
        }
        if self.note.is_empty() {
            self.note = OUTPUT.with(|o| o.notes.take()).join("\n");
        }
        let mut view = self.snapshot(host).await?;
        if self.reference_rejected {
            view["referenceRejected"] = json!(true);
        }
        if a.op == "private" {
            view["keepDraft"] = json!(true);
        }
        Ok(view)
    }
    pub(super) async fn snapshot(&mut self, host: &mut Host) -> AppResult<Value> {
        use wxt_engine::provider::PricingMode;
        let db = &host.db;
        let pricing_label = if host.opt.offline() {
            "offline"
        } else if host.opt.local() {
            "admin"
        } else {
            match host.opt.spec.pricing_mode {
                PricingMode::Estimated => "estimated",
                PricingMode::ProviderBilled => "provider-billed",
                PricingMode::LocalFree => "local-free",
            }
        };
        let service = if host.opt.offline() {
            json!({
                "kind": "offline",
                "name": "离线演示",
                "host": "",
                "model": "fixture",
                "pricing": "offline",
                "localModel": false,
                "requiresKey": false,
            })
        } else if host.opt.local() {
            json!({
                "kind": "admin",
                "name": "本机管理",
                "host": "",
                "model": "",
                "pricing": "admin",
                "localModel": false,
                "requiresKey": false,
            })
        } else {
            json!({
                "kind": host.opt.spec.kind.id(),
                "name": host.opt.spec.kind.display_name(),
                "host": host.opt.spec.host,
                "model": host.opt.spec.model,
                "pricing": pricing_label,
                "localModel": host.opt.local_model(),
                "requiresKey": host.opt.spec.kind.requires_key(),
            })
        };
        let mut limits = json!({"maxRequests":host.opt.max_requests,"budgetFen":host.opt.budget_fen});
        if let Some(max_tokens) = host.opt.effective_max_tokens() {
            limits["maxTokens"] = json!(max_tokens);
        }
        let mut v = json!({
            "mode":if host.opt.offline(){"offline"}else if host.opt.local(){"local"}else{"live"},
            "model":host.opt.spec.model,"consent":self.consent,
            "service":service,
            "limits":limits,
            "page":self.page,"notice":self.note,
            "examples":if host.opt.offline(){&examples::QUESTIONS[..]}else{&[]},
        });
        let Some(c) = host.chat.as_mut() else {
            v["profiles"] = json!(
                students(db)
                    .await?
                    .iter()
                    .enumerate()
                    .map(|(i, p)| json!({"id":i+1,"name":p.nickname,"grade":p.grade}))
                    .collect::<Vec<_>>()
            );
            return Ok(v);
        };
        let who = c.student.id.clone();
        let prefs = db.discovery(who.clone()).await?;
        v["profile"] = json!({"name":c.student.nickname,"grade":c.student.grade});
        v["readingRevision"] = json!(self.reading_revision);
        v["recording"] = json!(c.book.recording());
        v["adapt"] = json!(c.book.adapt);
        v["prefs"] = json!({"brief":c.preferences.brief,"extend":c.preferences.allow_extension,"links":!prefs.off,"team":format!("{:?}",c.mode).to_ascii_lowercase()});
        v["depth"] = json!(self.levels.len().saturating_sub(1));
        v["pictures"] = json!(self.pictures);
        let turns = self
            .levels
            .last()
            .into_iter()
            .flatten()
            .map(|turn| {
                let mut body = turn.body.clone();
                if self.pictures == PictureMode::Off {
                    if let Some(fields) = body.as_object_mut() {
                        fields.remove("diagram");
                        fields.remove("explorationId");
                        fields.remove("reference");
                    }
                } else if let Some(spec) = &turn.exploration {
                    body["exploration"] = json!(spec);
                }
                body
            })
            .collect();
        v["turns"] = Value::Array(turns);
        v["offer"] = json!(
            c.links
                .pending
                .as_ref()
                .map(|l| json!({"title":l.title,"why":l.why,"sources":l.sources}))
        );
        v["detour"] = json!(c.detour);
        if self.page == "history" {
            let rows = db.history(who.clone(), 128).await?;
            v["history"] = json!(
                rows.iter()
                    .map(|r| json!({"id":r.id,"question":short_question(r, 80),"quoted":r.quoted}))
                    .collect::<Vec<_>>()
            );
            v["count"] = json!(db.count_records(who.clone()).await?);
        }
        if self.page == "settings" {
            v["teachers"] = json!(wxt_engine::teachers::roster());
        }
        if self.page == "map" {
            match c.current_evidence(db).await {
                Ok(items) => {
                    let nodes=project(&items).into_iter().filter_map(|s|{
                        let d=definition(&s.key)?;
                        let limit=if s.key==self.graph_key{self.source_limit.max(12)}else{12};
                        let traces=s.traces.iter().rev().take(limit).map(|t|json!({"id":t.id,"label":t.evidence.describe()})).collect::<Vec<_>>();
                        let members=d.members.iter().map(|m|json!({"key":m.key,"role":m.role,"name":definition(m.key).map(|x|x.label)})).collect::<Vec<_>>();
                        Some(json!({"key":s.key,"name":s.label,"relation":s.kind==Kind::Relation,"summary":s.summary(),"condition":d.condition,"members":members,"traces":traces,"total":s.traces.len()}))
                    }).collect::<Vec<_>>();
                    v["graph"] = json!(nodes);
                }
                Err(_) => {
                    v["graph"] = json!([]);
                    v["notice"] = json!("星图暂时不可用，请检查本机存储。");
                    c.links.pending = None;
                    v["offer"] = Value::Null;
                }
            }
        }
        if let Some(id) = self.detail {
            let r = db.record(who.clone(), id).await?;
            v["detail"] = record(&r);
            if self.pictures != PictureMode::Off
                && let Some(diagram) = record_diagram(&r, c.student.grade)
            {
                v["detail"]["diagram"] = json!(diagram);
            }
            if self.preview == Some(id) {
                let items = c.current_evidence(db).await?;
                let mut touched = items
                    .iter()
                    .filter(|(n, _)| *n == id)
                    .map(|(_, e)| e.label.clone())
                    .collect::<Vec<_>>();
                touched.sort();
                touched.dedup();
                v["deleting"] = json!(touched);
            }
            if self.resume_preview == Some(id)
                && let Ok(Some((rows, truncated))) = c.load_resume(db, id).await
            {
                v["resumeTruncated"] = json!(truncated);
                v["resuming"] = json!(
                    rows.iter()
                        .map(|row| json!({"id": row.id, "question": short_question(row, 40)}))
                        .collect::<Vec<_>>()
                );
            }
        }
        let me = db.usage(host.opt.account().into(), Some(who)).await?;
        let all = db.usage(host.opt.account().into(), None).await?;
        let used = all
            .confirmed
            .cost_micros
            .saturating_add(all.pending.cost_micros)
            .saturating_add(all.reserved.cost_micros);
        let me_tokens = me.confirmed.input_tokens.saturating_add(me.confirmed.output_tokens);
        let all_tokens = all
            .confirmed
            .input_tokens
            .saturating_add(all.confirmed.output_tokens)
            .saturating_add(all.pending.input_tokens)
            .saturating_add(all.pending.output_tokens)
            .saturating_add(all.reserved.input_tokens)
            .saturating_add(all.reserved.output_tokens);
        let max_tokens = host.opt.effective_max_tokens();
        v["cost"] = json!({
            "calls":me.confirmed_requests,
            "pending":me.pending_requests,
            "reserved":me.reserved_requests,
            "paid":money(me.confirmed.cost_micros),
            "left":money((host.opt.budget_fen*10000).saturating_sub(used)),
            "remaining":host.opt.max_requests.saturating_sub(all.confirmed_requests+all.pending_requests+all.reserved_requests),
            "tokens":me_tokens,
            "maxTokens":max_tokens,
            "tokensLeft":max_tokens.map(|cap| cap.saturating_sub(all_tokens)),
            "pricing":pricing_label,
        });
        Ok(v)
    }
}
