//! Triangle-area explanations. Only choose fixed teaching notes here. A past
//! reply can disambiguate a follow-up, but never becomes an attached figure.
use super::{depth::Depth, guidance::Guidance};
use crate::provider::Exchange;

pub(super) fn append(system: &mut String, grade: u8, question: &str, history: &[Exchange]) {
    let has = |terms: &str| terms.split('|').any(|t| question.contains(t));
    if Guidance::for_turn(question).quiet() || has("球面|立体|三棱锥|曲面") {
        return;
    }
    let previous = history.last().filter(|e| {
        e.question.contains("三角形")
            || e.answer.contains("三角形")
            || (e.answer.contains("顶点到底边所在直线") && e.answer.contains("面积"))
    });
    if !has("三角形") && (previous.is_none() || has("四边形|梯形|矩形|正方形|长方形|多边形|圆形"))
    {
        return;
    }

    let moving = has(
        "平移|横移|等高|歪|跨过底边|移到|移动顶点|顶点移动|移动了|改变高度|高减半|高不变|高改成|高变成|底不变|底改成",
    );
    let outside = has("延长线|垂足在外|高在外") && has("面积|底|高");
    let proof = has("面积")
        && (has("除以|÷|二分之一|推导|证明|拼") || has("一半") && has("平行四边形|矩形|长方形"));
    if !(proof || outside || moving && has("面积|顶点|高|一半|平方格|向量")) {
        return;
    }

    let depth = Depth::for_turn(grade, question);
    if has("向量|行列式|叉积|外积")
        && !has(
            "不用向量|不用叉积|别用向量|不要用向量|不用行列式|没学过向量|不懂向量|不会用向量|不用公式|不用字母",
        )
        && !matches!(depth, Depth::Reframe)
    {
        system.push_str("\n向量法只推所问的一步。固定底边AB，令u=向量AB，v=向量AC，D=det(u,v)是有向面积的两倍，普通面积为|D|/2。若只移动C，位移w，只有v变成v+w，所以D'=D+det(u,w)。沿底边方向移动时w=tu，新增项为零。不能说给两向量同加w就保持叉积。比较起终点时，普通面积相等也可能是D'=-D（跨到底边另一侧且等距），不能把有向面积变化的绝对值当普通面积变化。");
        return;
    }

    let simple = matches!(
        depth,
        Depth::Early | Depth::Concrete | Depth::Reframe | Depth::Mixed
    ) || has("不用公式|不用字母|不要公式|不要坐标|不用坐标");
    if outside {
        system.push_str(if simple {
            "\n沿用原来的底。把底边想成画在一条长直线上的一段，延长只为从顶点直直地量高，底边的两个端点没动。"
        } else {
            "\n解释为什么底不延长。例如垂足H落在底边AB的B端外，A、B、H依次排列。用同高的两个直角三角形面积相减，得到(AH−BH)×CH÷2，而AH−BH恰是AB。按题中方向和字母调整。"
        });
    }
    if moving && !proof && !outside {
        system.push_str("\n只比较学生所问的两步。底边固定时，沿底边方向平移顶点不改变垂直距离。");
        if !simple || has("另一侧|对面|跨过|翻到|对称") {
            system.push_str("比较起终点看高是否相同，跨到底边另一侧也可能等高。");
        }
        if previous.is_some() {
            system.push_str("若沿用上轮示例，以已说出的结束值为这次起点。若上轮高已减半，初始高是上轮结束高的两倍，不能再减半一次。若这轮另改底或高，按新条件重算。没给数值就不编数，不声称能看到旧图。");
        }
    }
    if !proof || has("不用拼|不要拼|不想拼|不拼|别拼|不想用拼|不必证明|不用证明|只要结论")
    {
        return;
    }
    if simple {
        system.push_str("\n想象两份相同的三角形拼成平行四边形，一份只占一半。");
        let conditions = question
            .replace([' ', '　'], "")
            .replace("除以2", "")
            .replace("÷2", "");
        if !conditions.chars().any(char::is_numeric)
            && !has("厘米|平方|格|不用举例|不要举例|不举例|不要数字")
        {
            system.push_str("若没有给定数据或先前例子，用一个明确标为假设的方格例子，底6格、高4格，拼好共24平方格，原来一份12平方格。底和高的单位用格，面积单位始终写平方格，不简写成格。");
        }
    } else if matches!(depth, Depth::Mechanism) {
        system.push_str("\n解释拼合成立的原因。绕非底边中点旋转半圈，这条边两端互换，副本和原件恰好共用这条边。另两组对应边分别平行且相等。说明两份全等为何要除以二。若问歪斜，用两条平行线之间距离处处相等解释等高。");
    } else {
        system.push_str("\n简述除以二的几何理由后，给出一般关系。可取底边两端为(0,0)、(b,0)，b>0，顶点(x,y)，高为|y|，面积为b|y|/2。若问顶点移动，指出x不影响结果，比较起终点时即使y变号，只要绝对值相等面积也相同。不重复结论。");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(grade: u8, q: &str, history: &[Exchange]) -> String {
        let mut s = String::new();
        append(&mut s, grade, q, history);
        s
    }

    const AREA: &str = "三角形面积为什么要除以二？顶点歪到旁边也一样吗？";

    #[test]
    fn different_arguments_and_explicit_requests() {
        assert!(note(5, AREA, &[]).contains("24平方格"));
        assert!(note(5, "三角形面积为什么除以 2？", &[]).contains("24平方格"));
        assert!(note(8, AREA, &[]).contains("两端互换"));
        assert!(note(11, AREA, &[]).contains("b|y|/2"));
        assert!(!note(11, &format!("{AREA}不用公式。"), &[]).contains("b|y|"));
        assert!(!note(5, &format!("{AREA}底8格"), &[]).contains("24平方格"));
        assert!(note(5, &format!("{AREA}只给我提示。"), &[]).is_empty());
        assert!(note(8, "三角形面积为什么除以二？不用拼图。", &[]).is_empty());
        assert!(note(5, "三角形的顶点和高有什么关系？", &[]).is_empty());
    }

    #[test]
    fn follow_up_uses_only_visible_context_and_respects_changed_conditions() {
        let history = [Exchange {
            question: "和开始比少了多少？".into(),
            answer: "高为 2 格，是顶点到底边所在直线的距离，面积减半。私有内容".into(),
        }];
        let q = "那我把顶点往左平移，底和高都不变，面积又少一半吗？";
        let s = note(5, q, &history);
        assert!(s.contains("初始高") && s.contains("按新条件重算"));
        assert!(!s.contains("私有内容") && !s.contains("24平方格"));
        assert!(note(5, "那高改成3格后面积是多少？", &history).contains("按新条件重算"));
        assert!(note(5, q, &[]).is_empty());
        assert!(note(5, "那梯形平移后面积也不变吗？", &history).is_empty());
    }

    #[test]
    fn extension_and_vector_questions_keep_the_original_base() {
        let history = [Exchange {
            question: AREA.into(),
            answer: "沿底边方向移动。".into(),
        }];
        let q = "高落在底的延长线上，为什么还能用原来的底？";
        assert!(note(8, q, &history).contains("AH−BH"));
        let q = "我已经会用向量了，换个方法说明平移顶点为什么不影响面积。";
        let s = note(11, q, &history);
        assert!(s.contains("D'=D+det(u,w)") && s.contains("D'=-D"));
        assert!(!note(11, "不用向量，为什么平移顶点面积不变？", &history).contains("det("));
    }
}
