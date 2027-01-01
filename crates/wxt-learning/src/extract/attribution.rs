//! Extractor 6. A teacher's example in the student's text is not evidence
//! of the student's method. Scope a clearly marked response separately so
//! the quotation cannot supply either its conclusion or its explanation.
use super::{Edition, analyze, any, before_feedback, normalized, question, quoted};
use crate::{Action, Check, Evidence, Source, Support, mark_quoted};
use std::collections::BTreeMap;

fn reported(t: &str) -> bool {
    // Match a speaker, a short time reference and the reporting verb
    // together. A bare "你" or "我想跟你说" is not an attribution.
    let earlier = ["你", "老师", "同学", "指导者"].iter().any(|speaker| {
        t.split(speaker).skip(1).any(|after| {
            [
                "刚才",
                "刚刚",
                "刚",
                "上次",
                "上面",
                "之前",
                "前面",
                "上轮",
                "上一轮",
                "原本",
                "明明",
            ]
            .iter()
            .any(|time| {
                after.strip_prefix(time).is_some_and(|tail| {
                    [
                        "说",
                        "写",
                        "讲",
                        "举",
                        "给的例子",
                        "的例子",
                        "的说法",
                        "告诉我",
                    ]
                    .iter()
                    .any(|verb| tail.starts_with(verb))
                })
            })
        })
    });
    earlier
        || quoted(t)
        || any(
            t,
            &[
                "刚才你说",
                "上次你说",
                "你给我举",
                "你给我的例子",
                "你说过",
                "是你说的",
                "你说的例子",
                "你给的例子",
                "你举的",
                "你举例",
                "你举过",
                "你给出的例子",
                "你拿来举例",
                "你给的示例",
                "你的例子",
                "你的说法",
                "指导者说",
                "同桌说",
                "有人说",
                "别人写",
                "同学写",
                "他们说",
                "她们说",
                "他说",
                "她说",
                "你告诉过我",
                "教师说",
                "老师举的例子",
                "原话",
                "原句",
                "照念",
                "照读",
                "转述",
                "复述",
                "课本写",
                "课本里",
            ],
        )
        || t.starts_with("你说")
        || t.starts_with("我记得你说")
}

fn explicit_response(t: &str) -> Option<(&str, &str)> {
    let (prior, own) = t.rsplit_once(['。', '！', '!', '；', ';'])?;
    let own = own.trim();
    (reported(prior)
        && [
            "我自己认为",
            "我自己想的是",
            "我自己的解释",
            "我的想法是",
            "我的判断是",
            "我认为",
            "但我认为",
        ]
        .iter()
        .any(|cue| own.starts_with(cue))
        && !reported(own))
    .then_some((prior, own))
}

fn limit_method(text: &str, items: &mut [Evidence]) {
    let trial = any(
        text,
        &[
            "我拿不准",
            "我没把握",
            "我没有把握",
            "我没想好",
            "我只是试",
            "试一种可能",
            "试试这个说法",
            "试着猜",
            "可能只是",
            "我觉得有可能",
            "或许",
        ],
    );
    // Testing the implications of a premise does not assert that premise.
    let unasserted = any(
        text,
        &[
            "只是假设",
            "只是个假设",
            "只是一个假设",
            "假设一下",
            "先假设",
            "先假定",
            "假设成立",
            "不代表我认同",
            "我不认同",
            "我不同意",
            "不是我的想法",
            "不是我的判断",
            "不是我的答案",
            "不是我说的",
            "我从没说",
            "我没说过",
            "我没这么说",
            "我没有这么说",
            "我没这样说",
            "我没这么想",
        ],
    );
    let no_reason = any(
        text,
        &[
            "没写步骤",
            "没写出步骤",
            "未写步骤",
            "没列步骤",
            "没写解题步骤",
            "没写解题过程",
            "没说步骤",
            "没写过程",
            "没写推理",
            "没写理由",
            "没讲理由",
            "没说理由",
            "没说怎么算",
            "没说我怎么",
            "只写了答案",
            "只给了答案",
            "只写了结果",
            "只记得结论",
            "仅有结论",
            "只写了结论",
            "没有写推理",
            "没有写过程",
            "没有写步骤",
            "没有写理由",
            "没有给理由",
            "没有说明理由",
            "没有给出理由",
            "没有说过理由",
        ],
    );
    let denied = unasserted || (!no_reason && any(text, &["我没有说", "我没说", "我并没说"]));
    // “这是我记下的两句” describes the source, not a causal link.
    let description = text.contains("这是") && !super::reason(&text.replace("这是", ""));
    for e in items.iter_mut().filter(|e| e.support != Support::Quoted) {
        if matches!(e.action, Action::Asked | Action::Mentioned) {
            continue;
        }
        if denied {
            e.action = Action::Mentioned;
            e.conclusion = Check::Unchecked;
            e.reasoning = Check::Unchecked;
        } else if trial {
            e.action = Action::Guessed;
            e.reasoning = Check::Unchecked;
        } else if (no_reason || description) && e.reasoning != Check::Unchecked {
            // Removing a conflicting reason must never promote a previously
            // unsupported answer to validated recognition.
            if e.reasoning == Check::Conflicting {
                e.action = Action::Mentioned;
                e.conclusion = Check::Unchecked;
            } else {
                e.action = Action::Claimed;
            }
            e.reasoning = Check::Unchecked;
        }
    }
}

pub(super) fn limit(raw: &str, items: &mut Vec<Evidence>) {
    if items.is_empty() {
        return;
    }
    let normalized = normalized(raw);
    let text = before_feedback(&normalized);
    if question(text) {
        return;
    }
    // Never infer where a quoted dialogue ends, including quotation marks
    // removed during normalization. Preserve the original record for review.
    let dialogue = raw.contains(['“', '”', '‘', '’', '「', '」', '"', '『', '』']);
    if !dialogue && !reported(text) {
        limit_method(text, items);
        return;
    }
    if !dialogue
        && let Some((prior, own)) =
            explicit_response(text.trim_end_matches(['。', '！', '!', '；', ';']))
    {
        // Re-run each span on its own. A supplied example counts as a hint.
        // For a given key the student's own observation takes precedence.
        let mut distinct = BTreeMap::new();
        for mut e in analyze(prior, Source::Student, false, Edition::Current) {
            mark_quoted(&mut e);
            distinct.insert(e.key.clone(), e);
        }
        let mut response = analyze(own, Source::Student, true, Edition::Current);
        limit_method(own, &mut response);
        for e in response {
            distinct.insert(e.key.clone(), e);
        }
        *items = distinct.into_values().collect();
    } else {
        items.iter_mut().for_each(mark_quoted);
    }
}
