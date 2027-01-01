//! Narrow checks for explicit contradictions. We do not try to evaluate
//! arbitrary prose or apply the old result to a student's new conditions.
use super::{Frame, NUMBERS, Outcome, Reference};
use crate::visual::has;

impl Reference {
    // A direct request for the next midpoint has a fully determined answer,
    // including a hit or an exhausted range. Do not guess from free prose.
    pub(crate) fn asks_search_step(&self, q: &str) -> bool {
        matches!(self.frame, Some(Frame::Search { .. }))
            && has(q, "下一步|下一次|下一个|下次|接下来|然后")
            && has(q, "比|哪个数|看谁|看哪|查哪|找哪|哪格|哪一格|中间")
            && !has(q, "不要|不用|不想|只说|只讲|英文|英语|一句|两句|代码")
    }

    // Only these single-variable changes are sufficiently constrained for a
    // checked comparison. Never reuse the diagram's old answer as a fallback.
    pub(crate) fn comparison(&self, question: &str) -> Option<String> {
        let q = question.replace([' ', '　'], "");
        if q.chars().count() > 70
            || has(
                &q,
                "不想算|别算|不用算|不用数字|不要求|别给|不要|不是|不改|不把|其他|原题|上一步|另一个|另外|先别|只说|只想|英文|英语|不求|不算|再改|而且|否定",
            )
        {
            return None;
        }
        if let Some(Frame::Triangle { h, area, .. }) = self.frame
            && has(&q, "底不变|底边不变|底照旧|底边照旧|底还是原来")
            && q.contains("面积")
            && !has(&q, "周长|倍|分之|一半|同时|再把|底改|底边改|斜边")
        {
            let suffix = ["高改成", "高改为", "高变成", "高换成", "高变为"]
                .iter()
                .find_map(|key| q.split_once(key).map(|(_, s)| s))?;
            let (v, rest) = suffix.trim_start_matches('了').split_once('格')?;
            if v.is_empty()
                || !v.bytes().all(|c| c.is_ascii_digit())
                || q.chars().filter(|c| c.is_numeric()).count() != v.len()
                || !(rest.is_empty()
                    || rest.starts_with(['，', '。', '？', '?', ',', '时', '后', '了']))
            {
                return None;
            }
            let new = v.parse::<u16>().ok().filter(|n| (1..=100).contains(n))?;
            let relative = match new.cmp(&u16::from(h)) {
                std::cmp::Ordering::Equal => "和图中一样大",
                std::cmp::Ordering::Less => "比图中小",
                std::cmp::Ordering::Greater => "比图中大",
            };
            return Some(format!(
                "底还是 6 格，高按你说的取 {new} 格。面积是 6 × {new} ÷ 2 = {} 平方格，{relative}。图中高为 {h} 格时是 {area} 平方格。底固定时，高是原来的几倍，面积也是原来的几倍。",
                new * 3
            ));
        }
        if self.topic() == "dissolve"
            && [
                "两杯水都",
                "两杯的水都",
                "两杯水量都",
                "两杯的水量都",
                "两杯水同时",
                "水量同时",
            ]
            .iter()
            .filter_map(|key| q.split_once(key))
            .any(|(_, change)| {
                [
                    "变成原来的两倍",
                    "变为原来的两倍",
                    "翻倍",
                    "加倍",
                    "增加一倍",
                ]
                .iter()
                .any(|k| change.starts_with(k))
            })
            && has(&q, "一样高|同样高|一样长|一样多|终点|上限")
            && !has(
                &q,
                "温|热|冷|有限|不够|不再|只有|没有|不多|质量分数|浓度|速率|坐标|纵轴|横轴|不足|糖|盐|只给|水不|溶质|不同|条件|一杯",
            )
        {
            return Some("按图里的条件，两杯最终仍能溶下一样多。温度不变，两杯水量都加倍，每杯最多能溶下的量也加倍。图中假设加水后溶质仍然过量。要是放进去的量不够，实际溶解的量就未必加倍。搅动只改变溶解的快慢。".into());
        }
        None
    }

    pub fn conflicts(&self, answer: &str) -> bool {
        let text = answer.replace([' ', '　', '*', '`'], "");
        if has(&text, "我看不到你说的图|我看不到这张图|我无法看到这张图") {
            return true;
        }
        text.split(['。', '！', '；', '\n', ';']).any(|sentence| {
            if has(sentence, "假设|假如|如果|要是|换成|举例|比如") {
                return false;
            }
            sentence.split(['，', ',']).any(|s| {
                if has(
                    s,
                    "不是|并非|不对|不应|不能说|错误|别以为|原先|之前|上一步|上一轮|最初",
                ) || s.starts_with("原来")
                {
                    return false;
                }
                match self.topic {
                    "triangle" => triangle(self.frame, s),
                    "binary-search" => search(self.frame, s),
                    "dissolve" => dissolve(s),
                    _ => false,
                }
            })
        })
    }
}

// Match literal claims (面积为 6 平方格), not the first operand of a
// computation (面积为 6 × 4 ÷ 2) or an incidental number in the same sentence.
fn wrong_value(s: &str, subject: &str, expected: u8, unit: &str) -> bool {
    s.match_indices(subject).any(|(i, _)| {
        let claim = &s[i + subject.len()..];
        let rest = [
            "等于",
            "还是",
            "仍然是",
            "仍是",
            "变成了",
            "变成",
            "是",
            "为",
            "有",
            "=",
            "＝",
        ]
        .iter()
        .find_map(|prefix| claim.strip_prefix(prefix))
        .unwrap_or(claim);
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let tail = &rest[digits..];
        (tail.is_empty() || (!unit.is_empty() && tail.starts_with(unit)))
            && rest[..digits]
                .parse::<u32>()
                .is_ok_and(|number| number != u32::from(expected))
    })
}

fn triangle(frame: Option<Frame>, s: &str) -> bool {
    if has(
        s,
        "高就是斜边|高一定在内部|高只能在三角形内|高不能在外面|面积是底加高|面积等于底加高|面积是底乘高的两倍",
    ) {
        return true;
    }
    let Some(Frame::Triangle { x, h, area }) = frame else {
        return false;
    };
    wrong_value(s, "面积", area, "平方格")
        || wrong_value(s, "高", h, "格")
        || wrong_value(s, "底边", 6, "格")
        || (x > 6 && has(s, "垂足在底边上|垂足在三角形内部|垂足落在底边中点"))
        || (x < 6 && has(s, "垂足落在延长线上|垂足在底边外面"))
        || (h == 4
            && has(
                s,
                "面积减半|面积翻倍|面积变大了|面积变小了|面积变成原来的一半",
            ))
}

fn search(frame: Option<Frame>, s: &str) -> bool {
    if has(
        s,
        "不需要有序|无需有序|目标比中间值大时就向左|目标比中间值小时就向右|目标更大就往左|目标更小就往右",
    ) {
        return true;
    }
    let Some(Frame::Search {
        target,
        lo,
        hi,
        result,
        mid,
        ..
    }) = frame
    else {
        return false;
    };
    if wrong_value(s, "目标", target, "")
        || wrong_value(s, "要找", target, "")
        || wrong_value(s, "目标值", target, "")
        || s.split('、')
            .filter_map(|n| n.parse::<u8>().ok())
            .any(|value| !NUMBERS.contains(&value))
            && s.matches('、').count() >= 2
    {
        return true;
    }
    if let Some(i) = mid {
        for subject in [
            "这一步比较的",
            "这一步比较",
            "刚才比较的",
            "刚比较的",
            "刚比较了",
            "刚比过",
        ] {
            if wrong_value(s, subject, NUMBERS[i], "") {
                return true;
            }
        }
    }
    match result {
        Outcome::Found => has(s, "还没找到|还要继续找|目标不存在"),
        Outcome::Missing => has(s, "已经找到了|命中了目标|后面没有更大的数|前面没有更小的数"),
        _ => {
            let next = NUMBERS[lo + (hi - lo) / 2];
            let wrong_side = match result {
                Outcome::Right => has(
                    s,
                    "下一步往左|只在左边找|只找左边|保留左边|保留左侧|只看左边|排除右边|排除右侧|应该往左|应该向左|只在左侧",
                ),
                Outcome::Left => has(
                    s,
                    "下一步往右|只在右边找|只找右边|保留右边|保留右侧|只看右边|排除左边|排除左侧|应该往右|应该向右|只在右侧",
                ),
                _ => false,
            };
            wrong_side
                || wrong_value(s, "下一个比较的数", next, "")
                || wrong_value(s, "下一次比较的数", next, "")
                || wrong_value(s, "下一步比较", next, "")
                || wrong_value(s, "剩下", (hi - lo) as u8, "格")
                || (!NUMBERS.contains(&target) && has(s, "已经找到了|命中了目标"))
        }
    }
}

fn dissolve(s: &str) -> bool {
    has(
        s,
        "终点高度不同|最终高度不同|最后不一样高|最终不一样高|搅动使溶解变慢|纵轴表示溶解速率",
    ) || !has(s, "不|未|没|无|难以")
        && (has(
            s,
            "搅拌提高溶解度|搅拌会提高溶解度|搅动会提高溶解度|搅拌能提高溶解度|搅拌能提高上限|越搅越多",
        ) || has(s, "最终|最后|饱和时")
            && has(s, "上限更高|溶得更多|能溶更多|溶解更多|溶下更多"))
}
