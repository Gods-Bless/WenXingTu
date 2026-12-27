//! Optional per-question adjustment. The caller supplies one student's
//! current authorized projection. No quote, raw key, ID, score or transcript
//! can be interpolated into the provider instruction.
use super::{ModelProvider, ModelRequest};
use std::collections::BTreeSet;
use wxt_domain::StudentId;
use wxt_learning::{Evidence, Kind, Performance, definition, extract, project};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Approach {
    Concrete,
    BuildOn,
    Reconcile,
}

pub struct LessonHint {
    pub(crate) owner: StudentId,
    key: &'static str,
    approach: Approach,
}

fn related(question: &str) -> BTreeSet<&'static str> {
    let mut keys = BTreeSet::new();
    for hit in extract(question, "", false) {
        if let Some(d) = definition(&hit.key) {
            keys.insert(d.key);
        }
    }
    if keys.contains("geosynchronous") {
        keys.insert("sync_period");
    }
    if keys.contains("inertia_law") {
        keys.insert("inertia_motion");
    }
    if keys.contains("hot_air_balloon") {
        keys.insert("balloon_lift");
    }
    let q = question.replace([' ', '　'], "");
    let fractions = q
        .as_bytes()
        .windows(3)
        .filter(|w| w[0].is_ascii_digit() && w[1] == b'/' && w[2].is_ascii_digit())
        .count();
    if fractions >= 2 && q.contains(['+', '＋']) || q.contains("通分") || q.contains("分数加")
    {
        keys.extend(["fraction", "denominator", "fraction_add"]);
    }
    keys
}

impl LessonHint {
    /// Requires separate consent. Gather at most one relevant teaching cue
    /// from active events immediately before sending this specific question.
    pub fn select(owner: StudentId, question: &str, evidence: &[(i64, Evidence)]) -> Option<Self> {
        if question.len() > 64 * 1024 || question.starts_with(wxt_learning::SUGGESTED) {
            return None;
        }
        let keys = related(question);
        if keys.is_empty() {
            return None;
        }
        let selected: Vec<_> = evidence
            .iter()
            .filter(|(_, e)| keys.contains(e.key.as_str()))
            .cloned()
            .collect();
        project(&selected)
            .into_iter()
            .filter_map(|s| {
                let d = definition(&s.key)?;
                let approach = if s.has_conflict {
                    Approach::Reconcile
                } else if s.independent >= Performance::Explanation {
                    Approach::BuildOn
                } else if s.prompted >= Performance::Recognition
                    || s.traces.iter().any(|t| {
                        t.evidence.support == wxt_learning::Support::Independent
                            && t.evidence.action == wxt_learning::Action::Asked
                    })
                {
                    Approach::Concrete
                } else {
                    return None;
                };
                Some(Self {
                    owner: owner.clone(),
                    key: d.key,
                    approach,
                })
            })
            .max_by_key(|h| {
                (
                    h.approach,
                    definition(h.key).is_some_and(|d| d.kind == Kind::Relation),
                )
            })
    }

    /// Only invoked after building any adviser requests. If the optional
    /// hint won't fit, keep the student's full question and omit the hint.
    pub(crate) fn apply(&self, model: &dyn ModelProvider, r: &mut ModelRequest) {
        if !related(&r.question).contains(self.key) {
            return;
        }
        let Some(d) = definition(self.key) else {
            return;
        };
        let instruction = match self.approach {
            Approach::Reconcile => "用一个小对比，区分结论、理由和成立条件，不预设对方答错。",
            Approach::BuildOn => {
                "可从已有原理多讲一步因果，避免重复入门定义。仍按年级选词，不主动越级列公式。"
            }
            Approach::Concrete => "可先用直观例子拆开第一步，再解释符号，不预设已经学过。",
        };
        let n = r.system.len();
        r.system.push_str(&format!(
            "\n本题讲法建议（{}）：{}本轮明确要求优先。不评价能力，也不提历史。",
            d.label, instruction
        ));
        let window = model.capabilities().context_window;
        if model.estimate_tokens(r).saturating_add(r.max_output_tokens)
            > window.saturating_sub(window.div_ceil(16).min(512))
        {
            r.system.truncate(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wxt_learning::mark_quoted;
    fn sample(s: &str, prior: bool) -> Vec<(i64, Evidence)> {
        extract(s, "从老师的讲解里不能判断能力。", prior)
            .into_iter()
            .map(|e| (12, e))
            .collect()
    }
    #[test]
    fn same_owner_separate_subjects_no_copied_or_retired_evidence() {
        let who = StudentId("private".into());
        let mut items = sample("地球同步卫星的公转周期等于地球自转周期。", false);
        items.extend(sample("分数的分母是什么？", false));
        let select = |question: &str, items: &[_]| {
            LessonHint::select(who.clone(), question, items).map(|h| h.approach)
        };
        let sky = "同步卫星的轨道为什么那么高？";
        assert!(matches!(select(sky, &items), Some(Approach::BuildOn)));
        assert!(matches!(
            select("1/3 + 1/4 怎么算？", &items),
            Some(Approach::Concrete)
        ));
        assert!(select("为什么会下雨？", &items).is_none());
        assert!(select("太阳同步轨道与赤道有什么关系？", &items).is_none());
        for (_, x) in &mut items {
            mark_quoted(x);
        }
        assert!(select(sky, &items).is_none());
        assert!(select(sky, &[]).is_none());
        let hinted = sample("地球同步卫星的公转周期等于地球自转周期。", true);
        assert!(!matches!(select(sky, &hinted), Some(Approach::BuildOn)));
        let conflict = sample("浮得更高！因为海水的浮力比河水大，把船托起来了。", false);
        assert!(matches!(
            select("同一艘船从河水里开到海水里，为什么会浮得更高？", &conflict),
            Some(Approach::Reconcile)
        ));
    }
}
