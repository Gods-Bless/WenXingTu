//! Reconstruct the active subject from confirmed student questions only.
//! No permanent tags, unconfirmed replies, or text from a sibling branch.
use super::{Exchange, TeachingError, changes_topic};

fn has(s: &str, words: &str) -> bool {
    words.split('|').any(|w| s.contains(w))
}

// Context boundaries are independent of the safety gate. In particular
// "… 。现在换个话题" must not sever the gate's view of adjacent turns.
pub(super) fn switch(q: &str) -> bool {
    super::guidance::outside_quotes(q)
        .split(['。', '！', '？', '\n'])
        .any(|part| changes_topic(part.trim().trim_start_matches("现在")))
}

fn hint(q: &str) -> Option<&str> {
    let (i, marker) = [
        "回到",
        "返回之前",
        "返回刚才",
        "再聊聊",
        "接着聊",
        "再说说",
        "接着说",
        "接着刚才",
        "再回头看",
    ]
    .into_iter()
    .filter_map(|m| q.find(m).map(|i| (i, m)))
    .min_by_key(|(i, _)| *i)?;
    let leading = &q[..i];
    if leading.ends_with(['没', '不', '别']) || has(leading, "不用回|不要回|别再|不是想|不想|“|「")
    {
        return None;
    }
    let rest = &q[i + marker.len()..];
    let name = rest
        .split(['，', ',', '。', '？', '?', '：', ':', '！', '!', '\n', '；'])
        .next()?
        .trim();
    let mut topic = name;
    for word in [
        "刚才",
        "刚刚",
        "先前",
        "之前",
        "前面",
        "原来",
        "最早",
        "最初",
        "最开始",
        "开头",
        "一开始",
        "的",
        "那个",
        "那道",
        "关于",
    ] {
        if let Some(t) = topic.strip_prefix(word) {
            topic = t.trim_start();
        }
    }
    let topic = topic.trim_matches(['“', '”', '「', '」', '‘', '’']);
    if topic.is_empty()
        || ["学校", "家里", "地球表面", "地面"]
            .iter()
            .any(|w| topic.starts_with(w))
    {
        return None;
    }
    Some(topic)
}

// Match a short object name, including a compound such as 红蓝车 → 蓝车.
// Common framing words cannot by themselves revive an unrelated conversation.
fn score(name: &str, source: &str) -> usize {
    let mut best = 0;
    let name: Vec<_> = name.chars().take(32).collect();
    for pair in name.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        if !a.is_alphabetic()
            || !b.is_alphabetic()
            || [a, b]
                .iter()
                .any(|c| "的了和是个那我你这有把再就吗呢在从".contains(*c))
        {
            continue;
        }
        let term: String = pair.iter().collect();
        if !"问题|话题|条件|刚才|之前|原来|时候|上次|最早|开始|原题|回到|修改|前面|解释|一次|继续|什么|那个|道题|现在|最初|最后|刚刚|上面|改成|改为|换成|还是|一下|部分|例子|多少|说过|怎么|还记|记得|第一|已经|改变|第二|单位".split('|').any(|w| w==term) && source.contains(&term) {
            best+=1;
        }
    }
    best
}

fn choose(
    groups: &[Vec<usize>],
    history: &[Exchange],
    q: &str,
) -> Result<Option<usize>, TeachingError> {
    // Reconstruct the subject of a single numbered return so "那再加…"
    // stays with it. Comparisons of multiple numbers have no unique subject.
    if has(q, "回到第|只解释第|返回第|接着第") {
        let mut numbers = super::ordinals(q);
        if let Some(i) = numbers.next().flatten()
            && numbers.next().is_none()
        {
            return Ok(groups.iter().position(|g| g.contains(&i)));
        }
    }
    let Some(name) = hint(q) else { return Ok(None) };
    let mut best = 0;
    let mut picked = None;
    for (id, group) in groups.iter().enumerate() {
        let value = group
            .iter()
            .map(|&i| score(name, &history[i].question))
            .max()
            .unwrap_or(0);
        if value > best {
            best = value;
            picked = Some(id);
        } else if value == best && best > 0 {
            picked = None;
        }
    }
    if picked.is_some() {
        return Ok(picked);
    }
    if best > 0 && groups.len() > 1 {
        return Err(TeachingError::NeedsClarification);
    }
    if best == 0
        && matches!(
            name,
            "问题" | "原题" | "那道题" | "话题" | "题目" | "题" | "主线"
        )
        && has(q, "最早|最初|最开始|一开始|开头|原题|原来的问题")
        && !groups.is_empty()
    {
        return Ok(Some(0));
    }
    if has(
        q,
        "回到之前的|回到刚才的|回到前面的|回到原来的|返回刚才的|回到刚刚的",
    ) && q.contains(['，', ',', '。', '：', ':', '！', '、', '；', '\n'])
        && !matches!(name, "问题" | "话题" | "题" | "例子" | "步骤")
    {
        return Err(TeachingError::NeedsClarification);
    }
    Ok(None)
}

// A return remains effective for the next short follow-up. An explicit
// switch always starts empty; the previous subject is not implicitly sent.
pub(super) fn active(history: &[Exchange], question: &str) -> Result<Vec<usize>, TeachingError> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut current = 0;
    for (i, e) in history.iter().enumerate() {
        if i == 0 || switch(&e.question) {
            current = groups.len();
            groups.push(Vec::new());
        } else if let Ok(Some(id)) = choose(&groups, history, &e.question) {
            current = id;
        }
        groups[current].push(i);
    }
    if let Some(id) = choose(&groups, history, question)? {
        current = id;
    }
    Ok(groups.into_iter().nth(current).unwrap_or_default())
}

// Preserve the original mention, even when it is neither the first nor
// the latest question. Do not take a guessed name from an assistant answer.
pub(super) fn source(history: &[Exchange], q: &str) -> Option<usize> {
    let name = hint(q)?;
    history
        .iter()
        .enumerate()
        .rev()
        .map(|(i, e)| (i, score(name, &e.question)))
        .filter(|&(_, n)| n > 0)
        .max_by_key(|&(_, n)| n)
        .map(|(i, _)| i)
}

pub(super) fn scale(q: &str) -> bool {
    q.split_once("比例尺")
        .is_some_and(|(_, after)| after.chars().any(|c| c.is_ascii_digit()))
}

pub(super) fn original(q: &str) -> bool {
    has(q, "我自己写|我写了|我在写|原句是|我的原句|我的版本")
}

// A new operation can survive a later correction to only one operand.
pub(super) fn addition(q: &str) -> bool {
    has(q, "再加入|又加入|再加了|接着加|这次加|又加了") && q.chars().any(|c| c.is_numeric())
}

// Keep at most three recent changes in addition to the original anchors.
// A correction to the distance need not supersede a correction to the speed.
pub(super) fn updates(q: &str) -> bool {
    super::judgment::later_condition(q)
        || super::judgment::changed(
            q,
            "改动|读串行|读错了|抄错了|分走|补回|补水|更正|纠正|说错|改为|改成|改一下|改下条件|换成|换为|改到|重新设|变成|改回|增加到|放大到|缩小到|减半|翻倍|不变|调到|现在是|改的是|取名|叫做|我想叫|我起名|指的方向",
        )
}

#[cfg(test)]
mod tests {
    use super::super::selected_history;
    use super::*;
    fn turns(items: &[&str]) -> Vec<Exchange> {
        items
            .iter()
            .map(|s| Exchange {
                question: s.to_string(),
                answer: "课堂举例，模型提到了风筝。".into(),
            })
            .collect()
    }
    #[test]
    fn switches_are_deliberate_and_precede_numbered_worksheet_labels() {
        let h = turns(&["月牙像小船", "算了。现在换个话题，海岛地图画得下吗？"]);
        assert!(selected_history(&h, "那画多大？").unwrap() == h[1..]);
        let q = "请换个话题，第一问：3+5等于多少？";
        assert!(selected_history(&h, q).unwrap().is_empty());
        assert!(!super::super::requires_full_history(q));
        assert!(!switch("题目是“第一问。换个话题，怎样理解？”"));
        assert!(!switch("换个方向走，还是东边吗？"));
        assert!(selected_history(&h, "回到刚才的冰川会怎样？").is_ok());
    }
    #[test]
    fn cross_subject_analogy_does_not_displace_an_edit() {
        let h = turns(&[
            "糖有10克",
            "水改成180克",
            "糖改成20克",
            "我想叫它甜星",
            "分半是100克，地图比例尺也这样吗？",
            "换个话题，讲地图",
        ]);
        assert!(selected_history(&h, "回到之前的甜星，改动顺序？").unwrap() == h[..5]);
    }
    #[test]
    fn named_and_numbered_returns_keep_the_source_and_the_followup() {
        let h = turns(&[
            "糖水的概念",
            "甲杯有30克糖",
            "那乙杯呢",
            "换个话题，月牙像船",
            "回到第二问，杯子多重？",
        ]);
        assert!(selected_history(&h[..4], "返回刚才的甲杯，糖有几克？").unwrap() == h[..3]);
        assert!(
            selected_history(&h[..4], "回到原题，为什么呢？").unwrap()
                == [h[0].clone(), h[2].clone()]
        );
        let t = selected_history(&h, "那再加十克呢？").unwrap();
        assert!(t.contains(&h[0]) && t.contains(&h[4]) && !t.contains(&h[3]));
        assert!(selected_history(&h, "回到第四问，想说什么？").unwrap() == h[3..4]);
        assert!(selected_history(&h, "明白了。回到第四问，想说什么？").unwrap() == h[3..4]);
        let revised = turns(&["甲杯有20克糖", "改为30克", "换个话题，星星怎么发光？"]);
        let q = "回到第一问，按后来修改的条件再算。";
        assert!(selected_history(&revised, q).unwrap().contains(&revised[1]));
        assert_eq!(super::super::question_index("十一"), Some(10));
        assert_eq!(super::super::question_index("二十三"), Some(22));
        assert_eq!(super::super::question_index("二十十"), None);
        assert!(selected_history(&h, "那就只解释第二问").unwrap() == h[..2]);
    }
    #[test]
    fn multiple_updates_survive_interleaved_topics_in_both_directions() {
        let h = turns(&[
            "甲杯有90克水和10克糖",
            "水改成180克",
            "糖改成20克",
            "这杯我想叫甜星号",
            "换个话题，海岛地图上1厘米代表500米",
            "把地图放大到2倍",
            "那每厘米是多少？",
            "回到刚才的甜星号，整杯多重？",
        ]);
        let t = selected_history(&h[..7], &h[7].question).unwrap();
        assert!(t == h[..4]);
        let t = selected_history(&h, "那再加10克水呢？").unwrap();
        assert!(t == [&h[..4], &h[7..]].concat());
        let t = selected_history(&h, "再回到放大后的海岛地图，4厘米代表多少？").unwrap();
        assert!(t == h[4..7]);
        assert!(
            selected_history(&h, "请换个话题，月球自己会发光吗？")
                .unwrap()
                .is_empty()
        );
        assert!(
            selected_history(&h, "回到之前的风筝，线长多少？").err()
                == Some(TeachingError::NeedsClarification)
        );
    }
    #[test]
    fn explicit_return_finds_a_compound_but_does_not_guess_between_two_topics() {
        let h = turns(&[
            "动画中的红车追蓝车",
            "起点换成240米",
            "红车改为20米每秒",
            "换个话题，李白的诗",
        ]);
        assert!(selected_history(&h, "回到之前的红蓝车，领先多少？").unwrap() == h[..3]);
        let h = turns(&["海岛地图", "换个话题，城市地图"]);
        assert!(selected_history(&h, "回到之前的地图，变成多长？").is_err());
        assert!(selected_history(&h, "回到之前的海岛地图，变成多长？").unwrap() == h[..1]);
    }
}
