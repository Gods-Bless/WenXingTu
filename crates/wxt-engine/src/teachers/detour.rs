//! Topic choices affect optional invitations only. Manual questions stay eligible.
use super::route::{any, declined, reason, units};
use super::{FACULTY, HISTORY, PHYSICS, Plan, Teacher};
use crate::provider::Exchange;

struct Detour {
    source: &'static str,
    target: &'static str,
    teacher: Teacher,
    topics: &'static str,
    prompt: &'static str,
}

const DETOURS: [Detour; 6] = [
    Detour {
        source: "邀明月|邀月|对影成三人|月下独酌",
        target: "影子",
        teacher: PHYSICS,
        topics: "光学|光影|月光",
        prompt: "月光真的能照出影子吗？",
    },
    Detour {
        source: "月光|影子|人影|光源",
        target: "盏灯",
        teacher: PHYSICS,
        topics: "光学|光影|影子|灯光|两盏灯",
        prompt: "如果换成位置不同的两盏灯，影子会怎样变化？",
    },
    Detour {
        source: "浮力|轮船|漂浮|浮稳|浮起来",
        target: "潜艇",
        teacher: PHYSICS,
        topics: "浮力|潜水艇",
        prompt: "潜艇如何在水中改变深度？",
    },
    Detour {
        source: "露水|水珠|凝结",
        target: "蒸发",
        teacher: PHYSICS,
        topics: "相变|凝结",
        prompt: "蒸发和凝结有什么不同？",
    },
    Detour {
        source: "月相|月亮有时圆",
        target: "历法",
        teacher: HISTORY,
        topics: "古代历法",
        prompt: "月相和古代历法有什么联系？",
    },
    Detour {
        source: "散射|天空是蓝|蓝天",
        target: "晚霞",
        teacher: PHYSICS,
        topics: "散射|光学|日落",
        prompt: "晚霞为什么常呈红色？",
    },
];

// The public prompts use phenomena as often as subject names.
const TOPICS: &[(&str, &str)] = &[
    ("光学", "光学|光影|光源|影子|影长|阳光|散射|反射|折射"),
    ("光影", "影子|影长|光源"),
    ("相变", "蒸发|凝结|露珠|起雾"),
    ("相似三角形", "相似三角形|影长"),
    ("浮力", "浮力|排开水|漂浮"),
    ("天文", "月食|月相"),
    ("工程", "算法|查找|编码"),
    ("计算机", "算法|查找|编码"),
];

pub(super) fn record_declines(topics: &mut Vec<&'static str>, q: &str) {
    for name in FACULTY
        .iter()
        .map(|t| t.subject)
        .chain(TOPICS.iter().map(|&(name, _)| name))
        .chain(
            DETOURS
                .iter()
                .flat_map(|d| d.topics.split('|').chain([d.target])),
        )
    {
        if !topics.contains(&name) && declined(q, name) {
            topics.push(name);
        }
    }
}

pub(super) fn allows_link(prompt: &str, muted: &[&str]) -> bool {
    if muted.is_empty() {
        return true;
    }
    let parts = units(prompt);
    !muted.iter().any(|&name| {
        prompt.contains(name)
            || TOPICS
                .iter()
                .any(|&(topic, cues)| name == topic && any(prompt, cues))
            || FACULTY
                .iter()
                .any(|&t| t.subject == name && parts.iter().any(|q| reason(q, t).is_some()))
    })
}

/// Bounded to the public catalogue. No student text is retained. This is
/// independent of model context trimming and is shared by sibling branches.
#[derive(Default)]
pub(crate) struct Suppressions {
    detours: [bool; DETOURS.len()],
    declined_topics: Vec<&'static str>,
}

impl Suppressions {
    pub(crate) fn from_history(history: &[Exchange]) -> Self {
        let mut seen = Self::default();
        for e in history {
            seen.record(&e.question);
        }
        seen
    }
    pub(crate) fn record(&mut self, question: &str) {
        record_declines(&mut self.declined_topics, question);
        let previous = suggestion(question);
        for (muted, d) in self.detours.iter_mut().zip(&DETOURS) {
            *muted |= question.contains(d.target)
                || declined(question, d.teacher.subject)
                || d.topics.split('|').any(|topic| declined(question, topic))
                || previous == Some(d.prompt);
        }
    }
    pub(crate) fn apply(&self, plan: &mut Plan) {
        for &topic in &self.declined_topics {
            if !plan.declined_topics.contains(&topic) {
                plan.declined_topics.push(topic);
            }
        }
        if let Some(d) = plan.suggestion
            && (!plan.allows_link(d)
                || self
                    .detours
                    .iter()
                    .zip(&DETOURS)
                    .any(|(muted, item)| *muted && item.prompt == d))
        {
            plan.suggestion = None;
        }
    }
}

pub(super) fn suggestion(question: &str) -> Option<&'static str> {
    // A standalone statement may be the student's own explanation. Do not
    // turn that into an unsolicited invitation to the next topic.
    if !any(
        question,
        "?|？|为什么|怎么样|如何|怎么|能否|是不是|讲讲|请解释|能不能|什么是",
    ) || question.starts_with(wxt_learning::SUGGESTED)
        || any(
            question,
            "只|一句|两句|简短|简答|先别|不要|不想|不用|跳过|停下|先不|够了|别讲|别再|不需要|简洁|不懂|没明白|不明白|难过|纠正|更正|别展开|刚才|不展开|略过|到此为止|讲重点|brief|only|just|stop",
        )
    {
        return None;
    }
    let d = DETOURS.iter().find(|d| any(question, d.source))?;
    (!question.contains(d.target)
        && !declined(question, d.teacher.subject)
        && !d.topics.split('|').any(|topic| declined(question, topic)))
    .then_some(d.prompt)
}
