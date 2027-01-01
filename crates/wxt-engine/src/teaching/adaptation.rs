//! Optional per-question adjustment. The caller supplies one student's
//! current authorized projection. No quote, raw key, ID, score or transcript
//! can be interpolated into the provider instruction.
use super::{ModelProvider, ModelRequest, depth::Depth, guidance::Guidance};
use crate::visual::{Cue, Level, Reference};
use std::collections::BTreeSet;
use wxt_domain::StudentId;
use wxt_learning::{
    Action, Check, Evidence, Kind, Performance, Support, definition, extract, project,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Approach {
    Concrete,
    Bridge,
    BuildOn,
    Reconcile,
}

pub struct LessonHint {
    pub(crate) owner: StudentId,
    key: &'static str,
    approach: Approach,
}

fn related(question: &str, picture: Option<&Reference>) -> BTreeSet<&'static str> {
    let mut keys = BTreeSet::new();
    // A single cue cannot safely apportion a change of scope or override
    // an explicit request. Check again on apply, including retries.
    if question.len() > 64 * 1024
        || question.starts_with(wxt_learning::SUGGESTED)
        || Guidance::for_turn(question).quiet()
        || [
            "一句",
            "两句",
            "只说",
            "只讲",
            "只要",
            "简答",
            "不要",
            "不用",
            "不想",
            "不谈",
            "不讲",
            "不需要",
            "别讲",
            "别说",
            "先别",
            "别提",
            "不讨论",
            "跳过",
        ]
        .iter()
        .any(|s| question.contains(s))
    {
        return keys;
    }
    // A previous demonstration can guide the style of an explanation.
    // It cannot identify who made a claim or how this result was obtained.
    let plain = super::guidance::outside_quotes(question);
    if Depth::signals(&plain).next().is_some()
        || Depth::attribution(&plain)
        || plain.contains("我算出")
    {
        return keys;
    }
    for hit in extract(question, "", false) {
        if let Some(d) = definition(&hit.key) {
            keys.insert(d.key);
        }
    }
    // A selected step can supply the subject of a short follow-up. Scope
    // retrieval to that topic, never infer mastery from the step or carry a
    // prior adaptation decision across changes to consent or available data.
    if let Some(picture) = picture {
        let subjects = match picture.topic() {
            "triangle" => {
                keys.remove("area");
                ["triangle", "triangle_area"]
            }
            "binary-search" => ["binary_search", "binary_order"],
            _ => return BTreeSet::new(),
        };
        if !super::accepts_reference(question) || keys.iter().any(|key| !subjects.contains(key)) {
            return BTreeSet::new();
        }
        return subjects.into_iter().collect();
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
    // Retrieval can include a relevant prerequisite even when the learner
    // didn't state the relation. This must never create a learning event.
    if keys.contains("triangle") && keys.contains("area") {
        keys.insert("triangle_area");
    }
    if keys.contains("binary_search") {
        keys.insert("binary_order");
    }
    if keys.contains("moon")
        && (keys.contains("reflection") || q.contains("发光") || q.contains("月光"))
    {
        keys.insert("moon_light");
    }
    if keys.contains("moon_poem") && (q.contains("三人") || q.contains("第三位")) {
        keys.insert("poem_three");
    }
    if keys.contains("photosynthesis") && (keys.contains("plant") || keys.contains("co2")) {
        keys.insert("plant_carbon");
    }
    let fractions = q
        .as_bytes()
        .windows(3)
        .filter(|w| w[0].is_ascii_digit() && w[1] == b'/' && w[2].is_ascii_digit())
        .count();
    if (fractions >= 2 && q.contains(['+', '＋']) && !q.contains("日期") && !q.contains("年/"))
        || q.contains("通分")
        || q.contains("分数加法")
        || q.contains("分数相加")
    {
        keys.extend(["fraction", "denominator", "fraction_add"]);
    }
    keys
}

impl LessonHint {
    /// Requires separate consent. Gather at most one relevant teaching cue
    /// from active events immediately before sending this specific question.
    pub fn select(owner: StudentId, question: &str, evidence: &[(i64, Evidence)]) -> Option<Self> {
        Self::select_for_picture(owner, question, evidence, None)
    }

    /// Same separate consent as select. A picture is a scope, not evidence.
    pub fn select_for_picture(
        owner: StudentId,
        question: &str,
        evidence: &[(i64, Evidence)],
        picture: Option<&Reference>,
    ) -> Option<Self> {
        let keys = related(question, picture);
        if keys.is_empty() {
            return None;
        }
        // Uncertainty about a relation (e.g. triangle area) does not imply
        // uncertainty about each of its members (e.g. all triangle geometry).
        let mut scoped = BTreeSet::new();
        for (id, e) in evidence {
            if e.kind == Kind::Relation
                && e.action == Action::Guessed
                && e.is_valid()
                && matches!(e.support, Support::Independent | Support::Prompted)
                && let Some(d) = definition(&e.key)
            {
                scoped.extend(d.members.iter().map(|m| (*id, m.key)));
            }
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
                // A question or a displayed answer is not evidence of difficulty.
                // Only a more recent uncertain attempt can temper an explanation.
                let uncertain = s.traces.iter().any(|t| {
                    let e = &t.evidence;
                    matches!(e.support, Support::Independent | Support::Prompted)
                        && e.action == Action::Guessed
                        && !scoped.contains(&(t.id, s.key.as_str()))
                        && e.conclusion == Check::Unchecked
                        && s.last_consistent_id.is_none_or(|id| t.id > id)
                });
                let approach = if s.has_conflict {
                    Approach::Reconcile
                } else if s.independent >= Performance::Explanation && !uncertain {
                    Approach::BuildOn
                } else if s.prompted >= Performance::Recognition
                    || s.independent >= Performance::Recognition
                {
                    Approach::Bridge
                } else if uncertain {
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
                    h.approach == Approach::Reconcile,
                    definition(h.key).is_some_and(|d| d.kind == Kind::Relation),
                    h.approach,
                )
            })
    }

    /// Only invoked after building any adviser requests. If the optional
    /// hint won't fit, keep the student's full question and omit the hint.
    pub(crate) fn apply(
        &self,
        model: &dyn ModelProvider,
        r: &mut ModelRequest,
        picture: Option<&Reference>,
    ) -> Option<Cue> {
        if !related(&r.question, picture).contains(self.key) {
            return None;
        }
        let d = definition(self.key)?;
        let instruction = match self.approach {
            Approach::Reconcile => "用一个小对比，区分结论、理由和成立条件，不预设对方答错。",
            Approach::BuildOn if self.key == "triangle_area" => {
                "可用拼合法多讲一步。若问公式适用范围，推到垂足在底边延长线上的情形，区分公式不变和面积数值不变。"
            }
            Approach::BuildOn if self.key == "binary_order" => {
                "用一句话承接有序与排除原理。若问效率，多讲一步，用初始 n 项、排除 k 轮后最多剩 n/2^k 项，推到最坏比较次数怎样变化。实际可能提前命中。不要重复演示第一轮。"
            }
            Approach::BuildOn => {
                "用一句承接原理，不再用简单数字重复演示。重点多讲一步，推导变化后的结果，用一个边界情形说明何时仍然成立或可能失效。按年级选词。"
            }
            Approach::Bridge => {
                "简短点明结论，补出关键理由或成立条件，用对比说明为什么。不要假定已经能独立推导。"
            }
            Approach::Concrete => {
                "用一个能想象的具体小例子从头走一遍，先讲清最初的词和第一步，再借同一例子回答原问，避免跳到抽象公式。"
            }
        };
        let n = r.system.len();
        r.system.push_str(&format!(
            "\n本题讲法建议（{}）：{}只在这部分优先于年级默认讲法，本轮要求优先。仅调整讲法，不能证明学生的观点或做法。不评价能力，不提历史或调整。",
            d.label, instruction
        ));
        let window = model.capabilities().context_window;
        if model.estimate_tokens(r).saturating_add(r.max_output_tokens)
            > window.saturating_sub(window.div_ceil(16).min(512))
        {
            r.system.truncate(n);
            return None;
        }
        match self.approach {
            Approach::Concrete => Some(Cue(self.key, Level::Simple)),
            Approach::BuildOn => Some(Cue(self.key, Level::Deep)),
            Approach::Bridge => Some(Cue(self.key, Level::Core)),
            Approach::Reconcile => None,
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
        assert!(select("1/3 + 1/4 怎么算？", &items).is_none());
        items.extend(
            sample("分母我还不懂。", false)
                .into_iter()
                .map(|(_, e)| (13, e)),
        );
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

    #[test]
    fn inverted_profiles_use_only_relevant_evidence_and_defer_to_current_intent() {
        let math = "为什么三角形面积要除以二？";
        let search = "二分查找为什么快？";
        let select = |q: &str, data: &[_]| {
            LessonHint::select(StudentId("a".into()), q, data).map(|h| h.approach)
        };
        let explained = "两个全等三角形拼成平行四边形，所以三角形面积是底乘高除以二。";
        let unsure = "三角形面积里的底和高我还不懂。";
        let mut first = sample(explained, false);
        first.extend(sample("二分查找中的有序和中间位置我还不明白。", false));
        let mut second = sample(unsure, false);
        second.extend(sample("二分查找要求有序，才能每次排除一半。", false));
        for q in [
            "你怎么知道我是用拼合法算三角形面积的？",
            "我不同意三角形面积要除以二。",
            "我算出三角形面积是12，能判断用的什么方法吗？",
        ] {
            assert!(select(q, &first).is_none(), "{q}");
        }
        for (items, advanced, concrete) in [(&first, math, search), (&second, search, math)] {
            assert!(matches!(select(advanced, items), Some(Approach::BuildOn)));
            assert!(matches!(select(concrete, items), Some(Approach::Concrete)));
            for request in [
                "只给提示",
                "先别讲",
                "我没听懂",
                "我想看推导",
                "用一句话说",
                "我好笨",
            ] {
                assert!(
                    select(&format!("{request}，{advanced}"), items).is_none(),
                    "{request}"
                );
            }
            assert!(select("等腰三角形内角和？", items).is_none());
        }
        assert!(matches!(
            select(math, &sample(explained, true)),
            Some(Approach::Bridge)
        ));
        first.extend(sample(unsure, false).into_iter().map(|(_, e)| (20, e)));
        assert!(matches!(select(math, &first), Some(Approach::Bridge)));
        first.extend(sample(explained, false).into_iter().map(|(_, e)| (21, e)));
        assert!(matches!(select(math, &first), Some(Approach::BuildOn)));
        let teacher: Vec<_> = extract("原来如此。", explained, false)
            .into_iter()
            .map(|e| (4, e))
            .collect();
        assert!(select(math, &teacher).is_none());
    }
}
