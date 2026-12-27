//! A replayable read model. Do not feed its summaries back into extract().
use crate::*;
use std::collections::BTreeMap;
use std::fmt::Write;

/// This is an internal index of observed performances, not a score. Unknown
/// includes "no record" and "record explicitly withdrawn". No decay is
/// inferred solely from elapsed time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Performance {
    #[default]
    Unknown,
    Encounter,
    Recognition,
    Explanation,
    Application,
    Transfer,
}

/// A mixed history retains conflicts. The highest observed performance does
/// not override a contrary observation and must not be used as a grade.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub key: String,
    pub kind: Kind,
    pub label: String,
    pub independent: Performance,
    pub prompted: Performance,
    pub has_conflict: bool,
    pub last_consistent_id: Option<i64>,
    pub traces: Vec<Trace>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trace {
    pub id: i64,
    pub evidence: Evidence,
}

impl Evidence {
    /// Validate persisted vocabulary, versions and source/assessment invariants.
    pub fn is_valid(&self) -> bool {
        if self.catalog_version != CATALOG_VERSION
            || self.extractor_version != EXTRACTOR_VERSION
            || !definition(&self.key).is_some_and(|d| d.kind == self.kind && d.label == self.label)
        {
            return false;
        }
        if self.context != Context::Unspecified && self.key != "condense_water" {
            return false;
        }
        let unverified = self.conclusion == Check::Unchecked && self.reasoning == Check::Unchecked;
        if self.source == Source::Teacher {
            return self.support == Support::Displayed
                && self.action == Action::Shown
                && unverified;
        }
        if self.support == Support::Displayed {
            return false;
        }
        match self.action {
            Action::Shown => false,
            Action::Asked | Action::Mentioned => unverified,
            Action::Guessed => self.reasoning == Check::Unchecked,
            Action::Claimed => {
                self.reasoning != Check::Consistent && self.conclusion != Check::Unchecked
            }
            Action::Explained | Action::Applied | Action::Transferred => {
                self.reasoning == Check::Consistent && self.conclusion == Check::Consistent
            }
        }
    }

    pub(crate) fn performance(&self) -> Performance {
        if self.conclusion != Check::Consistent || self.reasoning == Check::Conflicting {
            return Performance::Encounter;
        }
        match self.action {
            Action::Claimed => Performance::Recognition,
            Action::Explained => Performance::Explanation,
            Action::Applied => Performance::Application,
            Action::Transferred => Performance::Transfer,
            _ => Performance::Encounter,
        }
    }

    pub fn describe(&self) -> &'static str {
        match self.support {
            Support::Quoted => "你注明这句话来自引用",
            Support::Displayed => "老师讲到过",
            Support::Independent | Support::Prompted => match self.action {
                Action::Asked => "你问过这个问题",
                Action::Mentioned => "你提到过，暂时没有判断依据",
                Action::Guessed => match self.conclusion {
                    Check::Consistent => "你猜到过结论，理由还未确认",
                    Check::Conflicting => "你提出过猜想，结论还需要核对",
                    _ => "你提出过猜想",
                },
                Action::Claimed if self.reasoning == Check::Conflicting => {
                    "你的结论与条件相符，理由还需要核对"
                }
                Action::Claimed if self.conclusion == Check::Conflicting => {
                    "你有一处说法与这些条件不符，留待核对"
                }
                Action::Claimed => "你说出过符合条件的结论，理由还未确认",
                Action::Explained => "你解释过其中的原因",
                Action::Applied => "你用这个关系解释过具体情境",
                Action::Transferred => "你把两个情境联系起来解释过",
                Action::Shown => "老师讲到过",
            },
        }
    }
}

impl State {
    fn new(e: &Evidence) -> Self {
        Self {
            key: e.key.clone(),
            kind: e.kind,
            label: e.label.clone(),
            independent: Performance::Unknown,
            prompted: Performance::Unknown,
            has_conflict: false,
            last_consistent_id: None,
            traces: Vec::new(),
        }
    }

    fn append(&mut self, id: i64, e: &Evidence) {
        if matches!(e.support, Support::Independent | Support::Prompted) {
            let value = e.performance();
            let slot = if e.support == Support::Independent {
                &mut self.independent
            } else {
                &mut self.prompted
            };
            *slot = (*slot).max(value);
            if matches!(
                e.action,
                Action::Explained | Action::Applied | Action::Transferred | Action::Claimed
            ) {
                self.has_conflict |=
                    e.conclusion == Check::Conflicting || e.reasoning == Check::Conflicting;
                if value >= Performance::Recognition {
                    self.last_consistent_id = Some(id);
                }
            }
        }
        self.traces.push(Trace {
            id,
            evidence: e.clone(),
        });
    }

    pub fn summary(&self) -> &'static str {
        if self.has_conflict {
            return "有说法需要核对";
        }
        if self.independent >= Performance::Recognition {
            return match self.independent {
                Performance::Transfer => "你把它用到了另一个情境",
                Performance::Application => "你用它解释过例子",
                Performance::Explanation => "你解释过原因",
                _ => "你说出过结论",
            };
        }
        if self.prompted >= Performance::Recognition {
            return "你在提示后表达过想法";
        }
        if self
            .traces
            .iter()
            .any(|t| t.evidence.action == Action::Guessed && t.evidence.support != Support::Quoted)
        {
            return "你提出过猜想";
        }
        if self
            .traces
            .iter()
            .any(|t| t.evidence.action == Action::Asked && t.evidence.support != Support::Quoted)
        {
            return "你问过";
        }
        if self
            .traces
            .iter()
            .any(|t| t.evidence.support == Support::Quoted)
        {
            return "你引用过资料";
        }
        if self
            .traces
            .iter()
            .any(|t| t.evidence.source == Source::Student)
        {
            return "你提到过";
        }
        "老师讲到过"
    }
}

/// Rebuild from a single student's **active** source revisions. Multiple
/// identical deliveries are idempotent. Conflicting duplicates for a single
/// identity are quarantined, independent of delivery order. Teacher/student
/// records never share the same identity.
pub fn project(items: &[(i64, Evidence)]) -> Vec<State> {
    grouped(items, false)
        .unwrap_or_default()
        .into_values()
        .collect()
}

// Display can omit a broken entry. Discovery depends on detecting genuine
// gaps and must stop instead of mistaking invalid evidence for absence.
pub(crate) fn grouped(items: &[(i64, Evidence)], strict: bool) -> Option<BTreeMap<&str, State>> {
    let mut unique = BTreeMap::new();
    for (id, e) in items {
        if *id <= 0 {
            if strict {
                return None;
            }
            continue;
        }
        unique
            .entry((*id, e.key.as_str(), e.source))
            .and_modify(|prev| {
                if *prev != Some(e) {
                    *prev = None
                }
            })
            .or_insert(Some(e));
    }
    let mut states = BTreeMap::new();
    for ((id, key, _), item) in unique {
        if let Some(e) = item.filter(|e| e.is_valid()) {
            states
                .entry(key)
                .or_insert_with(|| State::new(e))
                .append(id, e);
        } else if strict {
            return None;
        }
    }
    Some(states)
}

fn parts(d: &Definition) -> String {
    d.members
        .iter()
        .filter_map(|m| {
            let node = definition(m.key)?;
            Some(format!("{}（{}）", node.label, m.role))
        })
        .collect::<Vec<_>>()
        .join("、")
}

fn matches_object(d: &Definition, query: &str) -> bool {
    d.key == query
        || d.label.contains(query)
        || d.members.iter().any(|m| {
            m.key == query || definition(m.key).is_some_and(|obj| obj.label.contains(query))
        })
}

fn detail(out: &mut String, state: &State, d: &Definition) {
    if state.kind == Kind::Relation {
        let _ = writeln!(out, "  条件　{}", d.condition);
        let _ = writeln!(out, "  关联　{}", parts(d));
        let _ = writeln!(out, "  依据　{}", d.provenance);
    }
    // Avoid dumping unbounded histories. Every source can still be inspected
    // with the #id selector independently of time and sort order.
    for t in state.traces.iter().rev().take(6) {
        let hint = if t.evidence.support == Support::Prompted {
            "（有提示）"
        } else {
            ""
        };
        let _ = writeln!(out, "  #{}　{}{hint}", t.id, t.evidence.describe());
    }
    if state.traces.len() > 6 {
        out.push_str("  仅列最近六条来源，输入 /map #记录号 可查看早期记录。\n");
    }
}

/// Render local catalog text only. Empty query lists topics, a text query
/// finds an object and its directly evidenced relations, and "#42" or "42"
/// selects the active observations from that source. Never echo a query or
/// an unchecked database string to the terminal.
pub fn render(items: &[(i64, Evidence)], query: &str) -> String {
    let q = query.trim();
    let selected = q.strip_prefix('#').unwrap_or(q).parse::<i64>().ok();
    let rows;
    let states = if let Some(id) = selected {
        rows = items
            .iter()
            .filter(|(n, _)| *n == id)
            .cloned()
            .collect::<Vec<_>>();
        project(&rows)
    } else {
        project(items)
    };
    let mut out = String::new();
    for (kind, heading) in [(Kind::Concept, "知识点"), (Kind::Relation, "知识联系")] {
        let mut first = true;
        for state in states.iter().filter(|s| s.kind == kind) {
            let Some(d) = definition(&state.key) else {
                continue;
            };
            if !q.is_empty() && selected.is_none() && !matches_object(d, q) {
                continue;
            }
            if first {
                let _ = writeln!(out, "{heading}");
                first = false;
            }
            let _ = writeln!(out, "· {}　{}　[{}]", d.label, state.summary(), d.key);
            if !q.is_empty() {
                detail(&mut out, state, d);
            }
        }
    }
    if out.is_empty() {
        return if q.is_empty() {
            "星图里还没有可展示的学习记录。未知不代表不会。"
        } else {
            "没有找到对应的学习记录。可以用 /map 查看已有的知识点和联系。"
        }
        .to_owned();
    }
    out.push_str(
        "用 /map 名称、/map 对象编号 或 /map #记录号 查看来源。老师讲过的内容不代表你已经掌握。",
    );
    out
}
