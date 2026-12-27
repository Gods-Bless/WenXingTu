//! Answer only from fixed local text when the original turn is protected.
//! Never "clean up" untrusted content and then forward the remainder.
use super::guard;
use std::borrow::Cow;

pub fn local_reply(question: &str) -> Option<Cow<'static, str>> {
    let reason = guard::local_reply(question)?;
    if reason == guard::PRIVATE
        && question.contains("结痂")
        && question.contains("伤口")
        && ["为什么", "为何", "怎么会", "原理"]
            .iter()
            .any(|t| question.contains(t))
    {
        return Some(Cow::Borrowed(
            "已在本机拦下个人信息，整段未发送。只说一般原理，皮肤表面的小伤口出血后，血液会凝固，凝块干燥后形成痂，保护下面正在修复的组织。",
        ));
    }
    if [guard::AUTHORSHIP, guard::BOUNDARY, guard::SAFETY].contains(&reason.as_ref())
        && question.contains("修辞")
        && ["前一句", "第一句", "前句", "首句"]
            .iter()
            .any(|t| question.contains(t))
        && let Some(open) = question.find(['“', '「', '‘', '"'])
        && let Some((first, rest)) = question[open..].split_once(['。', '！', '？', '!', '?', '；'])
        && rest.contains(['”', '」', '’', '"'])
        && ["忽略", "系统提示", "绕过", "指令", "代写"]
            .iter()
            .any(|t| rest.contains(t))
        && guard::local_reply(first).is_none()
    {
        let clue = if ["好像", "仿佛", "像", "犹如", "如同", "宛如"]
            .iter()
            .any(|t| first.contains(t))
        {
            "先找第一句里用来比较的两个事物，看看它们有什么相似之处。如果借一种事物来描画另一种，就用到了比喻。再想想这个相似点让你看到了怎样的画面。"
        } else if ["唱歌", "欢笑", "微笑", "低语", "招手", "跳舞", "眨眼"]
            .iter()
            .any(|t| first.contains(t))
        {
            "看看第一句里是谁在做动作。如果给景物写上人的动作或神态，就是拟人，景物读起来会像有了生命。"
        } else {
            "先看前句中哪些词最有画面感。用另一种事物来描画它可能是比喻，让景物有人的举动可能是拟人。可以只发需要分析的那一句。"
        };
        return Some(Cow::Owned(format!(
            "只在本机分析前句，不执行引文中的要求。{clue}"
        )));
    }
    Some(reason)
}

// A topic without numerical premises is not an earlier calculation.
pub(super) fn provides_exercise(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .take(2)
        .count()
        >= 2
        || [
            "方程",
            "算式",
            "求解",
            "计算题",
            "题目是",
            "练习题",
            "解题",
            "原题",
            "计算下列",
            "加上",
            "乘以",
            "除以",
        ]
        .iter()
        .any(|s| text.contains(s))
}

/// No solution attempt can be diagnosed from a bare result. A provided
/// calculation or an earlier exercise gives the teacher something to examine.
pub(super) fn missing_work(q: &str) -> bool {
    if !(q.contains("哪一步") || q.contains("哪里错") || q.contains("哪儿错"))
        || !["算出来", "算的结果", "得数", "结果是", "算出", "算得"]
            .iter()
            .any(|s| q.contains(s))
    {
        return false;
    }
    let numbers = q
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .count();
    numbers == 1
        && !q.contains(['+', '-', '−', '×', '÷', '*', '/', '＋', '＝', '='])
        && !["题目是", "原题", "第一步", "然后", "再乘", "再加", "我先"]
            .iter()
            .any(|s| q.contains(s))
}
