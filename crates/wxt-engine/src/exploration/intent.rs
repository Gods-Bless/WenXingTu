//! Recognise deliberate navigation and attribution requests only. A quote
//! correction is a suggestion to the student, never an automatic write.
use super::Navigate;

#[derive(Debug)]
pub enum ReturnTo {
    Main,
    Topic(String),
}

pub enum Intent<'a> {
    Return(Navigate, &'a str),
    Quote,
    Question,
}

pub fn intent(line: &str) -> Intent<'_> {
    let line = line.trim();
    let (head, tail) = line
        .split_once(['，', ',', '。', '！', '!', '：', ':', '、', '；', ';', '\n'])
        .unwrap_or((line, ""));
    let head = head
        .trim()
        .trim_start_matches('请')
        .trim_start_matches('先');
    let tail = tail.trim();
    match head {
        "回到主线"
        | "返回主线"
        | "回到原题"
        | "回到原来的问题"
        | "回到原诗"
        | "回到最初的问题"
        | "回到最开始的问题" => {
            return Intent::Return(Navigate::Return(ReturnTo::Main), tail);
        }
        "回到上一级" | "返回上一级" | "回到上一层" => {
            return Intent::Return(Navigate::Back, tail);
        }
        _ => (),
    }
    for prefix in [
        "回到刚才的",
        "回到刚刚的",
        "回到之前的",
        "回到前面的",
        "回到原来的",
        "返回刚才的",
    ] {
        if let Some(topic) = head.strip_prefix(prefix) {
            let topic = topic
                .trim_end_matches("这个话题")
                .trim_end_matches("那个问题")
                .trim();
            if (2..=32).contains(&topic.chars().count())
                && !topic.contains(['？', '?', '“', '”', '/'])
                && !topic.ends_with(['吗', '呢', '吧'])
            {
                return Intent::Return(Navigate::Return(ReturnTo::Topic(topic.into())), tail);
            }
        }
    }
    let said = |terms: &[&str]| terms.iter().any(|s| line.contains(s));
    if !said(&[
        "？",
        "?",
        "为什么",
        "如何",
        "怎么",
        "没有抄",
        "没抄",
        "不是我抄",
        "不是抄",
        "不是我照着",
        "并非",
        "别人说",
        "他说",
        "她说",
        "“",
        "「",
        "\"",
    ]) && said(&[
        "那句话",
        "这句话",
        "那一段",
        "那段",
        "这段",
        "刚才",
        "刚刚",
        "上次",
        "那句",
        "上面",
        "我抄",
        "我是照着",
    ]) && (said(&[
        "我抄",
        "我照抄",
        "抄来的",
        "抄书上",
        "我引用",
        "我从书上抄",
        "摘自",
        "从书上抄",
    ]) || said(&["照着", "跟着", "照科普书"])
        && said(&["念的", "读的", "抄的", "背的", "写的"]))
    {
        return Intent::Quote;
    }
    Intent::Question
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_are_not_literary_mentions() {
        for q in [
            "读到‘回到原题’，这一句什么意思？",
            "我没抄那段。",
            "回到刚才的冰川会怎样？",
            "那段是我抄的吗？",
            "那句话不是我抄来的。",
            "这句话是我自己想的。",
        ] {
            assert!(matches!(intent(q), Intent::Question), "{q}");
        }
        for q in [
            "那句话是我抄书上的",
            "热气球那一段是我照着课本读的",
            "刚才是我抄的。",
        ] {
            assert!(matches!(intent(q), Intent::Quote), "{q}");
        }
        assert!(matches!(
            intent("返回主线，下一句呢？"),
            Intent::Return(_, "下一句呢？")
        ));
    }
}
