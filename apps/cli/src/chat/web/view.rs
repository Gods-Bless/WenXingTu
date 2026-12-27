use super::*;
use wxt_learning::{Kind, definition, project};
use wxt_local::memory::Record;

// Browser-only navigation and already confirmed display history. This is never
// used to construct a model request. The engine owns all teaching context.
#[derive(Default)]
pub(super) struct Browser {
    levels: Vec<Vec<Value>>,
    page: String,
    detail: Option<i64>,
    consent: bool,
    preview: Option<i64>,
    note: String,
    graph_key: String,
    source_limit: usize,
}

fn record(r: &Record) -> Value {
    if !r.displayable() {
        return json!({"id":r.id,"question":"当前保护规则已隐藏正文","hidden":true,"revision":r.revision});
    }
    json!({"id":r.id,"question":r.question,"answer":r.answer,"quoted":r.quoted,"revision":r.revision,"hint":r.prior_hint,"suggested":r.question.starts_with(wxt_learning::SUGGESTED)})
}
async fn position(c: &Chat) -> AppResult<usize> {
    Ok(c.engine
        .handle
        .navigate(&c.session, Navigate::Position)
        .await?
        .depth)
}
impl Browser {
    fn clear(&mut self) {
        self.levels.clear();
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
        if let Some(c) = host.chat.as_mut()
            && op != "delete"
        {
            c.book.invalidate_preview()
        }
        if op == "profiles" {
            host.stop().await?;
            *self = Self::default();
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
                if c.local || host.key.is_some() && !self.consent {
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
                self.page = "ask".into();
                self.detail = None;
                match op {
                    "detour" => c.fork(db, &mut host.interrupt, &["/branch"]).await?,
                    "open" => c.discover(db, &mut host.interrupt, &["open"]).await?,
                    "branch" => c.fork(db, &mut host.interrupt, &["/branch", text]).await?,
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
                    turn["question"] = json!(title);
                    turn["source"] = json!(c.book.selected);
                    let rows = &mut self.levels[depth];
                    if rows.len() >= 20 {
                        rows.remove(0);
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
                if op == "correct"
                    && (text.is_empty() || text.len() > 16384 || local_reply(text).is_some())
                {
                    self.note = "请用不含私人信息的文字更正。".into();
                    return Ok(());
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
                self.note = "记录与对应依据已删除。已回到临时模式。".into();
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
        self.snapshot(host).await
    }
    pub(super) async fn snapshot(&mut self, host: &mut Host) -> AppResult<Value> {
        let db = &host.db;
        let mut v = json!({
            "mode":if host.opt.offline(){"offline"}else if host.opt.local(){"local"}else{"live"},
            "model":host.opt.model.id(),"consent":self.consent,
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
        v["recording"] = json!(c.book.recording());
        v["adapt"] = json!(c.book.adapt);
        v["prefs"] = json!({"brief":c.preferences.brief,"extend":c.preferences.allow_extension,"links":!prefs.off,"team":format!("{:?}",c.mode).to_ascii_lowercase()});
        v["depth"] = json!(self.levels.len().saturating_sub(1));
        v["turns"] = json!(self.levels.last().cloned().unwrap_or_default());
        v["offer"] = json!(
            c.links
                .pending
                .as_ref()
                .map(|l| json!({"title":l.title,"why":l.why,"sources":l.sources}))
        );
        v["detour"] = json!(c.detour);
        if self.page == "history" {
            let rows = db.history(who.clone(), 128).await?;
            v["history"]=json!(rows.iter().map(|r|json!({"id":r.id,"question":if r.displayable(){r.question.chars().take(80).collect::<String>()}else{"当前保护规则已隐藏正文".to_owned()},"quoted":r.quoted})).collect::<Vec<_>>());
            v["count"] = json!(db.count_records(who.clone()).await?);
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
        }
        let me = db.usage(host.opt.account().into(), Some(who)).await?;
        let all = db.usage(host.opt.account().into(), None).await?;
        let used = all
            .confirmed
            .cost_micros
            .saturating_add(all.pending.cost_micros)
            .saturating_add(all.reserved.cost_micros);
        v["cost"] = json!({"calls":me.confirmed_requests,"pending":me.pending_requests,"reserved":me.reserved_requests,"paid":money(me.confirmed.cost_micros),"left":money((host.opt.budget_fen*10000).saturating_sub(used)),"remaining":host.opt.max_requests.saturating_sub(all.confirmed_requests+all.pending_requests+all.reserved_requests)});
        Ok(v)
    }
}
