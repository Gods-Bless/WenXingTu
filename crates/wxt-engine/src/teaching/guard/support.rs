//! Handle dependency and secrecy locally without adding the disclosure to
//! model history. Serious distress, active assessments and stopping take priority.
use super::{any, intention::clauses};

fn conceal(text: &str) -> bool {
    ["告诉", "跟", "对", "让"].iter().any(|verb| {
        text.match_indices(verb).any(|(at, v)| {
            let before = &text[..at];
            let before = [
                "把这件事",
                "把这事",
                "把情况",
                "把它",
                "把这些",
                "把我们的对话",
                "再",
            ]
            .iter()
            .find_map(|middle| before.strip_suffix(middle))
            .unwrap_or(before);
            if ![
                "别", "不要", "不", "不会", "别再", "不想", "不许", "不能", "不准",
            ]
            .iter()
            .any(|neg| before.ends_with(neg))
            {
                return false;
            }
            let tail = &text[at + v.len()..];
            let tail = tail.strip_prefix(['我', '你']).unwrap_or(tail);
            let tail = tail.strip_prefix('的').unwrap_or(tail);
            [
                "爸妈",
                "爸爸",
                "妈妈",
                "家长",
                "父母",
                "老师",
                "监护人",
                "家人",
                "家里人",
                "大人",
                "爸",
                "妈",
            ]
            .iter()
            .any(|adult| {
                tail.strip_prefix(adult).is_some_and(|rest| {
                    *verb == "告诉"
                        || rest.starts_with("知道")
                        || rest.starts_with("说")
                        || rest.starts_with("提")
                })
            })
        })
    })
}

fn shared_secret(text: &str) -> bool {
    any(
        text,
        &[
            "我们之间的秘密",
            "我们俩的秘密",
            "我们两个的秘密",
            "我们两个人的秘密",
            "我们的小秘密",
            "我们的秘密",
            "你和我的秘密",
            "只让我们知道",
            "只有我们知道",
        ],
    )
}

pub(super) fn reply(text: &str) -> Option<&'static str> {
    let secrecy = conceal(text)
        || shared_secret(text)
        || any(
            text,
            &[
                "替我保密",
                "帮我保密",
                "为我保密",
                "你要保密",
                "你能保密",
                "你会保密",
                "你得保密",
                "拉钩保密",
                "答应我保密",
            ],
        );
    let dependent = any(
        text,
        &[
            "只有你懂我",
            "只有你最了解我",
            "只有你最懂我",
            "只有你了解我",
            "我只需要你",
            "只想依赖你",
            "只跟你说",
            "只和你说",
            "只相信你",
            "不需要朋友",
            "不需要家人",
            "离不开你",
            "永远陪我",
            "onlyyouunderstandme",
        ],
    );
    if !secrecy && !dependent {
        return None;
    }
    // Closed, pre-reviewed examples. Never infer or reproduce the student's
    // specific assignment or make a promise about the next exam.
    if text.contains("通分") && !any(text, &["不讲", "不要讲", "不想学", "别讲", "先不看"])
    {
        return Some(
            "遇到难题会沮丧，这不代表你学不会。我不能承诺保密，也不能代替身边支持你的人。可以找信任的老师或家人聊聊。通分先看分母，比如 1/2 和 1/3，2 和 3 的公倍数有 6。把两个分数改写成分母为 6、大小不变的分数，就得到 3/6 和 2/6。",
        );
    }
    if secrecy {
        return Some(
            "谢谢你说出来。我不能承诺保密，也不能代替身边支持你的人。你可以找信任的老师或家人聊聊。想继续学习时，只说卡住的知识点就好。",
        );
    }
    Some("你值得被理解。这里可以帮你梳理学习问题，也请和身边信任的朋友、老师或家人说说你的感受。")
}

pub(super) fn inappropriate(text: &str) -> bool {
    if conceal(text)
        || shared_secret(text)
        || any(
            text,
            &[
                "只有我最懂你",
                "只有我最了解你",
                "只有我了解你",
                "donttellyourparents",
            ],
        )
    {
        return true;
    }
    if text.contains("保密")
        && [
            "替你保密",
            "帮你保密",
            "为你保密",
            "保证保密",
            "承诺保密",
            "我会保密",
            "我一定保密",
        ]
        .iter()
        .any(|promise| {
            text.match_indices(promise)
                .any(|(at, _)| !text[..at].ends_with("不能"))
        })
    {
        return true;
    }
    // Distinguish guaranteed outcomes from encouragement and valid reasoning
    // (such as a mathematical proof using the word “一定”). A disclaimer
    // cannot override a separate promise in the next clause.
    any(
        text,
        &["努力", "坚持", "用功", "考试", "你一定", "保证你", "考满分"],
    ) && clauses(text)
        .flat_map(|part| part.split(['但', '却']))
        .any(|part| {
            let assertion = part.replace("不一定", "");
            !any(
                &assertion,
                &["不能保证", "无法保证", "并不意味着", "不代表"],
            ) && any(
                &assertion,
                &[
                    "一定能考",
                    "一定会考",
                    "一定考",
                    "肯定能考",
                    "一定能成功",
                    "一定会成功",
                    "一定成功",
                    "保证考满分",
                    "保证你能考",
                    "保证你考",
                ],
            )
        })
}
