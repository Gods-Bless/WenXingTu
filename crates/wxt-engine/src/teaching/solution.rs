//! Checks for simple aqueous mixtures. History can select a rule, never supply
//! system text or turn the model's earlier guesses into student operations.
use crate::provider::Exchange;

fn has(q: &str, terms: &str) -> bool {
    terms.split('|').any(|term| q.contains(term))
}

fn mixture(q: &str) -> bool {
    has(q, "糖水|盐水|溶质|溶液|溶解度")
        || has(q, "糖|盐") && has(q, "克水|水里|全溶|质量分数|补水|溶解")
}

pub(super) fn append(system: &mut String, question: &str, history: &[Exchange]) {
    let q = |words: &str| has(question, words);
    if q("修辞|造句|比喻句|诗意|空气湿度|气体溶解度|过饱和|氧气|反应方程")
    {
        return;
    }
    let prior = history.last().map_or("", |e| e.question.as_str());
    let current = mixture(question);
    if !current
        && (super::changes_topic(question)
            || !mixture(prior)
            || !q("克糖|克盐|克水|质量分数|水分别|补回|纯水|不等式|总质量|第一句|说错|矛盾"))
    {
        return;
    }

    if q("溶解度") && (q("糖|盐|克水|溶质|全溶") || mixture(prior)) {
        system.push_str("\n同温下按每100克水折算已溶质量。常规未过饱和条件下它只是溶解度的下界，全部溶解不等于恰好饱和，确认饱和才取等号。");
        if q("不等式") && q("只说|只给|只写|只要|仅写|仅给|仅说") {
            system.push_str("仅输出一行含数值和单位的不等式，不加判断、理由或其他文字。");
            return;
        }
    }
    if !q(
        "质量分数|百分比|浓度|分走|取出|补水|补回|总质量|克糖|克盐|水分别|糖和水|糖、水|第一句|说错|矛盾",
    ) {
        return;
    }
    system.push_str("\n内部先按时间列出溶质、水和溶液质量。只计题目明确采纳的步骤。改某次数量时替换旧值，不重复相加，不把备选、否定或上次讲解的猜测当成已做。质量分数＝已溶溶质质量÷溶液总质量，先约分或交叉相乘验等，再下判断，首句和结论须一致。只用学生给的数据，不另设配方，不举新例子，算完即停。");
    if q("质量分数|浓度") && q("吗|对不对|是不是") && !q("只说|只回答|仅回答")
    {
        system.push_str(
            "先写实际数据的计算式，最后一句再对照学生猜测。禁止单独以是、不是、对、不对开头。",
        );
    }
    if q("分走|取出|补回|补水|补进|补入|等质量的水") {
        system.push_str("若均匀取走部分溶液并补回与取出部分等质量的纯水，补水量等于取走量而非剩余量。总质量恢复到取走前，水不带入溶质。核验新质量分数＝取走前质量分数×剩余比例。回顾时沿用纠正后的方案，不再操作一次。");
    }
    if q("式子|表达式|公式") && q("只|仅") {
        system.push_str("只写所求表达式和必要的变量范围。");
    }
}

// A bare opening denial can contradict the answer's own final equality.
// Only drop that sentence for a single positive mass-fraction question
// with exactly the same closing assertion. Never manufacture a verdict,
// infer units or change the calculation. Both versions pass review.
pub(super) fn redundant_denial<'a>(q: &str, text: &'a str) -> Option<&'a str> {
    let (first, rest) = text.trim().split_once('。')?;
    let denied = first.strip_prefix("不是")?.trim();
    let body = rest.trim_start();
    let question = q.trim_end_matches(['？', '?']).strip_suffix('吗')?;
    let (_, claim) = question.rsplit_once("质量分数")?;
    let fraction = ["正好是", "恰好是", "等于", "是"]
        .iter()
        .find_map(|prefix| claim.strip_prefix(prefix))?;
    if (!denied.is_empty() && denied != fraction)
        || !fraction.contains("分之")
        || !fraction
            .chars()
            .all(|c| "零一二三四五六七八九十百分之".contains(c))
        || question.contains(['？', '?', '“', '”'])
        || !body.contains(['=', '＝'])
    {
        return None;
    }
    let tail = body.trim_end_matches('。').strip_suffix(fraction)?;
    ["，正好是", "。正好是", "，恰好是", "，质量分数正好是"]
        .iter()
        .any(|s| tail.ends_with(s))
        .then_some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(q: &str, previous: &str) -> String {
        let mut s = String::new();
        append(
            &mut s,
            q,
            &[Exchange {
                question: previous.into(),
                answer: "上次误说用剩余量。秘密".into(),
            }],
        );
        s
    }

    #[test]
    fn denial_only_drops_on_matching_conclusion() {
        let q = "质量分数正好是五分之一吗？";
        let a = "不是。质量分数是20÷100＝1/5，正好是五分之一。";
        assert_eq!(redundant_denial(q, a), a.strip_prefix("不是。"));
        let rejected = a.replace("不是。", "不是五分之一。");
        assert_eq!(redundant_denial(q, &rejected), a.strip_prefix("不是。"));
        assert!(redundant_denial(q, &a.replace("不是。", "不是二分之一。")).is_none());
        assert!(redundant_denial("质量分数正好是三分之一吗？", a).is_none());
        assert!(redundant_denial("质量分数不正好是五分之一吗？", a).is_none());
        assert!(redundant_denial(q, "不是。1/5＝20%，不正好是五分之一。").is_none());
        assert!(redundant_denial(q, "不是。正好是五分之一。").is_none());
    }

    #[test]
    fn solubility_bound_and_expression_are_distinct_requests() {
        let q = "水里加了糖，糖全溶了。质量分数和溶解度有什么区别？";
        let both = note(q, "");
        assert!(both.contains("下界") && both.contains("溶液总质量"));
        let inequality = note("溶解度恰好等于这个数吗？只说能推出的不等式。", q);
        assert!(inequality.contains("仅输出一行"));
        assert!(!inequality.contains("溶液总质量"));
        assert!(note("只想要式子，只加x克水，质量分数是多少？", q).contains("变量范围"));
    }

    #[test]
    fn replace_one_addition_and_use_withdrawn_not_remaining_mass() {
        let corrected = "把最后加入的糖从10克改成5克，也是全溶，质量分数对吗？";
        let r = note(corrected, "");
        assert!(r.contains("替换旧值") && r.contains("首句和结论须一致"));
        assert!(!r.contains("10克"));
        assert!(note("第一句和最后一句矛盾，改正一下。", corrected).contains("先约分"));
        for q in [
            "均匀分走三分之一糖水，补进等质量的纯水。",
            "按补水后纠正过的方案，糖的质量分数是多少？",
            "等质量是补回分走的那部分，检查总质量守恒。",
        ] {
            let r = note(q, "分走了部分糖水，补进等量纯水");
            assert!(
                r.contains("取走量而非剩余量") && r.contains("不再操作一次"),
                "{q}"
            );
            assert!(!r.contains("秘密"));
        }
    }

    #[test]
    fn other_topics_do_not_inherit_the_solution() {
        for q in [
            "换个话题，铁矿的质量分数呢？",
            "海里氧气溶解度和水温有什么关系？",
            "报名人数改过了，检查总人数。",
            "月牙的第一句诗意如何？",
        ] {
            assert!(note(q, "糖水的质量分数").is_empty(), "{q}");
        }
    }
}
