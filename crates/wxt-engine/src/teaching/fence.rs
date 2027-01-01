//! A narrow arithmetic check for the maximum-area rectangle beside one wall.
//! Only the student's stated fence length is used, never a model's answer.
use crate::provider::Exchange;

fn has(q: &str, words: &str) -> bool {
    words.split('|').any(|word| q.contains(word))
}

fn excluded(q: &str) -> bool {
    super::changes_topic(q)
        || has(
            q,
            "三角形|梯形|圆|平行四边形|多边形|菱形|两块地|换题|换成|两面墙|两堵墙|不靠墙|不够长|不够用|有限长|墙只有|墙长为|墙太短|墙不够|门|缺口|开口|隔开|两块|分隔|留出|剩余|至少|至多|不超过|不得|长宽比|长比宽|宽比长|相差|倍|整数|半米|米半|分之|点|约|负|-|−|.|．|/|%",
        )
}

fn digits(q: &str) -> impl Iterator<Item = &str> {
    q.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
}

// Require a length explicitly attached to the fence, not the wall or one side.
fn total(q: &str) -> Option<u64> {
    if excluded(q)
        || !has(q, "长方形|矩形")
        || !q.contains("面积")
        || !(has(q, "最大|最优|尽量大") || has(q, "越接近") && has(q, "越大"))
    {
        return None;
    }
    let mut values = digits(q);
    let raw = values.next()?;
    let (before, after) = q.split_once(raw)?;
    let after = after.strip_prefix('米')?;
    let linked = ["围栏", "的围栏", "长的围栏", "篱笆", "的篱笆"]
        .iter()
        .any(|s| after.starts_with(s))
        || [
            "围栏长",
            "围栏总长",
            "围栏共",
            "围栏一共",
            "围栏有",
            "篱笆长",
        ]
        .iter()
        .any(|s| before.trim_end_matches(['是', '为']).ends_with(s));
    let n = u64::from(raw.parse::<u32>().ok()?);
    (linked && !raw.starts_with('0') && n.is_multiple_of(4) && values.next().is_none()).then_some(n)
}

fn optimum(q: &str, history: &[Exchange]) -> Option<u64> {
    if excluded(q) || !q.contains('墙') || !has(q, "三边|三条边|三面") {
        return None;
    }
    if digits(q).next().is_some() {
        return total(q);
    }
    if !has(q, "刚才|漏说|改成|这些围栏|还是|原来") || !has(q, "正方形|最大|最优")
    {
        return None;
    }
    let prior = history.last()?.question.replace([' ', '　'], "");
    total(&prior)
}

fn closed(q: &str) -> Option<(u64, u64, u64)> {
    // For a whole fence, compare the optimum with a nearby rectangle.
    // Both examples must use the same length and the same scale as the chart.
    if !has(
        q,
        "墙|河|边界|侧|靠|三边|三条边|三面|不围|不含|只围两|不许|不能|缺|分开|不等|拼接|不同",
    ) && has(
        q,
        "完整四边|四条边|四边都|四边全|围一圈|围栏围一个长方形|围栏围成长方形",
    ) && let Some(n @ 8..=400) = total(q)
    {
        let m = n / 4;
        let step = if has(q, "完整四边|四条边|四边都|四边全|围一圈") {
            1
        } else {
            (m / 4).max(1)
        };
        let (x, y) = (m + step, m - step);
        return Some((m, x, y));
    }
    None
}

// Restrict the worked example to one fully specified, unconstrained rectangle.
// Retain the model's own answer for custom methods, follow-ups and other tasks.
pub(super) fn checked_example(question: &str) -> Option<String> {
    let q = question.replace([' ', '　'], "");
    if !has(&q, "围栏|篱笆")
        || excluded(&q)
        || has(
            &q,
            "先别|不想|不要|不画|不用|不需要|提示|思路|一步|只答|只说|只讲|只算|只要|别算|别画|句|证明|英文|英语|方程|函数|代数|导数|再问|刚才|上次|上面|上题|之前|原来|如果改|改成|求周长|价格|造价|成本|比较两|两个长方形|两块|几种|另一个|另有|还想|直角|怎么看|怎么画|画法|坐标",
        )
        || q.matches(['？', '?']).count() > 2
    {
        return None;
    }
    if has(&q, "配图|画图|画出来|图示|图解")
        && let Some((m, x, y)) = closed(&q)
    {
        let n = m * 4;
        let sum = m * 2;
        let area = m * m;
        let smaller = x * y;
        return Some(format!(
            "四条边都要围，周长{n}米，所以长加宽是{sum}米。长和宽都是{m}米时面积最大，为{area}平方米。\n\n比如长{x}米、宽{y}米，面积{x}×{y}＝{smaller}平方米。\n\n为什么长宽越接近，面积越大？想象从正方形的一边挪一段给另一边。周长没变，剪下的长条补到另一边时，会多出一个小正方形，不能补进新长方形。挪得越少，缺的那一小块越小，两边一样长时就没有损失。"
        ));
    }
    if !has(&q, "足够长|墙够长|墙很长|无限长")
        || !has(&q, "长宽各|长和宽|长宽分别|长与宽|长宽怎么")
        || has(&q, "绘制|配图|画图|图解|四面|四边|四条边")
    {
        return None;
    }
    let n = optimum(&q, &[])?;
    let parallel = n / 2;
    let depth = n / 4;
    Some(format!(
        "沿墙的边长{parallel}米，垂直墙的两条边各长{depth}米，这时面积最大。\n\n想象沿墙把长方形翻一份，拼成一个大长方形。墙在中间，两份围栏正好围住外面的四条边。大长方形周长是{n}×2＝{}米，面积是原来的两倍。周长固定时，拼成正方形面积最大，每边长{parallel}米。\n\n折回去时，沿墙的边不变，垂直墙的边减半。核对一下，围栏只围对面的长边和两条短边，{parallel}＋{depth}＋{depth}＝{n}米。",
        n * 2
    ))
}

pub(super) fn append(system: &mut String, question: &str, history: &[Exchange]) {
    let q = question.replace([' ', '　'], "");
    if excluded(&q) {
        return;
    }
    if let Some((m, x, y)) = closed(&q) {
        let n = 4 * m;
        system.push_str(&format!("\n四条边都要围，周长{n}米。仅用两种方案说明。先说明长和宽都是{m}米时面积最大，为{}平方米。再比较长{x}米、宽{y}米，面积{x}×{y}＝{}平方米。解释从正方形把同样长度从一边移给另一边，面积损失等于移走长度的平方。最后落在学生问的数学结论上。",m*m,x*y));
        return;
    }
    let perimeter = q.contains("周长");
    let usage = has(&q, "围栏|篱笆") && has(&q, "用了|用掉|只核对|只查|用量");
    let check = (perimeter || usage) && !has(&q, "最大|最优");
    let n = if check {
        if has(&q, "正方形|另一|另一个|改成|换个|新题|假设|如果") {
            return;
        }
        let Some((last, prior)) = history.split_last() else {
            return;
        };
        optimum(&last.question.replace([' ', '　'], ""), prior)
    } else {
        optimum(&q, history)
    };
    let Some(n) = n else { return };
    let parallel = n / 2;
    let depth = n / 4;
    if check {
        // Supplied dimensions may confirm the preceding result but never
        // silently change the problem or become a second optimization.
        let values = digits(&q).count();
        if values != 0
            && !(usage
                && values == 2
                && q.contains(&format!("沿墙那条边长{parallel}米"))
                && q.contains(&format!("两条短边各{depth}米")))
        {
            return;
        }
        system.push_str("\n只核对本轮所问的量，不重新求最优方案，不计算面积。");
        if perimeter {
            let p = 2 * (parallel + depth);
            system.push_str(&format!("完整周长包括贴墙边，沿墙及对面各{parallel}米，垂墙两边各{depth}米。四边共{parallel}＋{depth}＋{parallel}＋{depth}＝{p}米。"));
        }
        if usage {
            system.push_str(&format!(
                "只免贴墙边，对面长边仍要围。三边围栏是{parallel}＋{depth}＋{depth}＝{n}米。"
            ));
        }
        return;
    }
    let area = parallel * depth;
    let p = 2 * (parallel + depth);
    system.push_str(&format!("\n按墙足够长、只围另三边核算。沿墙翻一份时，平行墙的长度不变，垂直墙的进深才变成两倍。拼成边长{parallel}米的正方形时面积最大。回到原矩形，贴墙边和对面边各{parallel}米，两条垂墙边各{depth}米。只围对面长边和两条垂墙边，{parallel}＋{depth}＋{depth}＝{n}米。最大面积{area}平方米。完整四边周长{p}米。只选学生问到的量回答，没问周长就不提周长。"));
}

#[cfg(test)]
mod tests {
    use super::*;
    const CY: &str = "长方形有一面挨着一堵足够长的墙，只围其余三边，一共有32米的围栏。面积最大的时候长宽各是多少？";
    const F: &str = "20米长的围栏围一个长方形，长和宽怎么选面积会最大？";
    const WALL: &str = "刚才漏说了，一面靠墙，只围另外三面，那还是正方形吗？";

    fn note(q: &str, prior: &[&str]) -> String {
        let history: Vec<_> = prior
            .iter()
            .map(|s| Exchange {
                question: (*s).into(),
                answer: "沿墙8米。".into(),
            })
            .collect();
        let mut s = String::new();
        append(&mut s, q, &history);
        s
    }

    #[test]
    fn verified_examples_have_exact_dimensions_and_matching_picture() {
        let result = checked_example(CY).unwrap();
        assert!(result.contains("16＋8＋8＝32米"));
        assert!(result.contains("32×2＝64米"));
        for q in [
            format!("{F}请配图。"),
            "长方形菜地。44米围栏正好围完整四边，为什么长宽越接近，面积反而会越大？能画出来吗？"
                .into(),
        ] {
            let text = checked_example(&q).unwrap();
            assert!(crate::visual::plan(5, &q, &text).is_some());
        }
        for extra in [
            "只说一句话",
            "请用方程",
            "只给提示",
            "有一个门",
            "另一个长方形呢",
        ] {
            assert!(checked_example(&format!("{CY}{extra}")).is_none());
        }
    }

    #[test]
    fn mirror_doubles_only_the_depth() {
        let s = note(CY, &[]);
        assert!(s.contains("沿墙翻") && s.contains("16＋8＋8＝32") && s.contains("128平方米"));
        let p = note("只算四条边的完整周长是多少米，不用再讲面积。", &[CY]);
        assert!(p.contains("＝48米") && !p.contains("32米") && !p.contains("平方米"));
        assert!(note(WALL, &[F]).contains("10＋5＋5＝20"));
        assert!(note("你算的是哪条边沿着墙？能算一遍周长检查吗？", &[F, WALL]).contains("＝30米"));
    }

    #[test]
    fn verify_a_matching_claim_without_answering_other_questions() {
        let h = [
            "长方形菜地。44米围栏正好围完整四边，为什么长宽越接近，面积反而会越大？",
            "如果一整边可以贴着一堵足够长的墙，那边不用围，剩下三边正好用完这些围栏。我还能照搬刚才的正方形吗？",
        ];
        let q = "朋友说沿墙那条边长22米，两条短边各11米。只帮我查用了几米围栏，别算面积。";
        let s = note(q, &h);
        assert!(s.contains("22＋11＋11＝44") && !s.contains("周长") && !s.contains("平方米"));
        assert!(note(&q.replace("22米", "21米"), &h).is_empty());
    }

    #[test]
    fn reject_ambiguous_limits_other_topics_and_incomplete_data() {
        for value in [
            "31米",
            "32.4米",
            "32厘米",
            "32米并留2米",
            "32米并开门",
            "墙长32米，缺少",
        ] {
            assert!(note(&CY.replace("32米", value), &[]).is_empty(), "{value}");
        }
        assert!(note(F, &[]).contains("6×4＝24"));
        let q = "长方形菜地。44米围栏正好围完整四边，为什么长宽越接近，面积反而会越大？";
        let proof = note(q, &[]);
        assert!(proof.contains("121平方米") && proof.contains("12×10＝120"));
        assert!(note(&q.replace("44米", "44.5米"), &[]).is_empty());
        assert!(note(&q.replace("正好", "留出一个门再"), &[]).is_empty());
        assert!(note(WALL, &[F, "现在讨论光合作用"]).is_empty());
        assert!(note("换个问题，三角形周长是多少？", &[CY]).is_empty());
    }
}
