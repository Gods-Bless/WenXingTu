//! Local, deterministic subject selection. Only trusted catalogue strings may
//! enter instructions. The student text remains in the user channel.
mod detour;
mod route;
use crate::provider::Exchange;
pub(crate) use detour::Suppressions;
pub(crate) use route::declined;
use route::{select, units};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Teacher {
    subject: &'static str,
    name: &'static str,
    remit: &'static str,
}

const fn teacher(subject: &'static str, name: &'static str, remit: &'static str) -> Teacher {
    Teacher {
        subject,
        name,
        remit,
    }
}

const LANGUAGE: Teacher = teacher(
    "语文",
    "语文·知言",
    "细读人物、原句和语境，先分清现实和想象，再按需解释意象",
);
const PHYSICS: Teacher = teacher(
    "物理",
    "物理·明澈",
    "从现象讲清机制，只有比较时才说明相同条件，不假定未给出的条件",
);
const MATH: Teacher = teacher(
    "数学",
    "数学·方圆",
    "把数量关系说清，先用直观推理，再按需列式并核对单位",
);
const CHEMISTRY: Teacher = teacher(
    "化学",
    "化学·微澜",
    "从可见变化联系到微观组成，区分现象与推断，只做文字讲解",
);
const BIOLOGY: Teacher = teacher(
    "生物",
    "生物·青禾",
    "从结构如何支持功能讲起，说明适用范围，避免把现象说成目的",
);
const GEOGRAPHY: Teacher = teacher(
    "地理",
    "地理·川岚",
    "对照地点、尺度和时间，追溯多种环境因素",
);
const ASTRONOMY: Teacher = teacher(
    "天文",
    "天文·望舒",
    "说清天体的位置、运动和观察视角，区分看到的样子与成因",
);
const HISTORY: Teacher = teacher(
    "历史",
    "历史·闻简",
    "从时代与材料出发，分清史实、推测和文学描写",
);
const ENGINEERING: Teacher = teacher(
    "工程与计算机",
    "工程与计算机·织桥",
    "从需求和约束解释结构或算法，说明解决什么问题和代价",
);
const FACULTY: [Teacher; 9] = [
    LANGUAGE,
    PHYSICS,
    MATH,
    CHEMISTRY,
    BIOLOGY,
    GEOGRAPHY,
    ASTRONOMY,
    HISTORY,
    ENGINEERING,
];

pub fn roster() -> String {
    FACULTY
        .iter()
        .map(|t| format!("{}　{}", t.name, t.remit))
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, Clone)]
pub struct Guide {
    teacher: Teacher,
    indices: Vec<usize>,
    reason: &'static str,
}

impl Guide {
    pub fn subject(&self) -> &'static str {
        self.teacher.subject
    }
    pub fn name(&self) -> &'static str {
        self.teacher.name
    }
    pub fn instruction(&self) -> String {
        format!(
            "{}。{}。仅补充本方向能解释的关键依据与必要条件，遵守原有教学边界和学生的篇幅要求，不署名、不重复其他部分。",
            self.name(),
            self.teacher.remit
        )
    }
    /// Use as a user message only, never as a system instruction.
    pub fn focus(&self, question: &str) -> String {
        let parts = units(question);
        let mut chosen = Vec::new();
        for &i in &self.indices {
            if i >= parts.len() {
                // A plan is bound to the layout of the current question.
                // A mismatched request is not a reason to send everything.
                return String::new();
            }
            if i > 0 && route::refers_back(parts[i]) {
                chosen.push(i - 1);
            }
            chosen.push(i);
        }
        chosen.sort_unstable();
        chosen.dedup();
        chosen
            .into_iter()
            .map(|i| parts[i])
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// Prefer an adviser covering a subquestion outside the primary guide's remit.
    pub(crate) fn complements(&self, lead: &Guide) -> bool {
        self.indices.iter().any(|i| !lead.indices.contains(i))
    }
    fn parts(&self) -> String {
        self.indices
            .iter()
            .map(|i| (i + 1).to_string())
            .collect::<Vec<_>>()
            .join("、")
    }
    pub(crate) fn topic(&self) -> String {
        format!("{}·第{}部分", self.subject(), self.parts())
    }
    fn purpose(&self) -> String {
        format!("{}，第{}部分，{}", self.name(), self.parts(), self.reason)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub guides: Vec<Guide>,
    declines: Vec<String>,
    suggestion: Option<&'static str>,
    quiet: bool,
    declined_topics: Vec<&'static str>,
}
impl Plan {
    pub fn instructions(&self) -> String {
        if self.guides.is_empty() {
            return String::new();
        }
        let mut s = String::from(
            "按学生原话逐项回答，分工仅供参考。合为一段连贯的讲解，不署名、不演对话、不重复，不把第二问当作可选拓展。超出分工的明确问题也要回应，不确定处说明条件。可选支线由终端提供，不额外追加拓展。",
        );
        for guide in &self.guides {
            s.push_str(&format!("\n{}。{}。", guide.purpose(), guide.teacher.remit));
        }
        s
    }
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.guides.is_empty() {
            parts.push("通用指导者　没有需要单独分工的问题。".to_owned());
        }
        for (i, g) in self.guides.iter().enumerate() {
            parts.push(format!(
                "{}　{}",
                if i == 0 { "主讲" } else { "补充" },
                g.purpose()
            ));
        }
        if !self.declines.is_empty() {
            parts.push(format!("未单独分工　{}", self.declines.join("，")));
        }
        parts.join("\n")
    }
    /// Automatic graph invitations only. An explicit question always goes
    /// through its own routing, even when that direction was declined.
    pub fn allows_link(&self, prompt: &str) -> bool {
        !self.quiet && detour::allows_link(prompt, &self.declined_topics)
    }
    pub fn suggestion(&self) -> Option<String> {
        self.suggestion.map(str::to_owned)
    }
}

/// The history must consist solely of confirmed exchanges on this branch.
pub fn plan(question: &str, history: &[Exchange]) -> Plan {
    plan_with_picture(question, history, None)
}

/// An explicitly selected figure can resolve a pronoun even when a later
/// exchange was about another subject. Direct questions still route first.
pub(crate) fn plan_with_picture(
    question: &str,
    history: &[Exchange],
    picture: Option<&crate::visual::Reference>,
) -> Plan {
    let guide = picture.and_then(|r| match r.topic() {
        "triangle" => Some(MATH),
        "binary-search" => Some(ENGINEERING),
        "dissolve" => Some(CHEMISTRY),
        _ => None,
    });
    select(question, history, guide)
}
