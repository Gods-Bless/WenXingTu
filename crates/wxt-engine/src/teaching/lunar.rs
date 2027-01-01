//! One reviewed classroom geometry case. An angular midpoint is not a date.
//! [USNO, illuminated disk fraction](https://aa.usno.navy.mil/downloads/reports/Tayloretal2011.pdf#page=16)
use super::{depth::Depth, guidance::Guidance};

pub(super) fn constraint(q: &str, depth: Depth, guidance: Guidance) -> Option<&'static str> {
    if guidance.quiet() || !q.contains("新月") {
        return None;
    }
    let q = q.replace([' ', '　'], "");
    let has = |terms: &str| terms.split('|').any(|word| q.contains(word));
    if !has("新月到上弦|新月至上弦|新月与上弦|新月和上弦")
        || !has("轨道中点|轨道的中点|轨道角度中点|轨道角度的中点|轨道弧中点|圆弧中点")
        || !has("从地球|在地球|地球上看|月盘|月牙")
        || !has("亮的部分|亮区|亮面|亮了多少|亮多少|亮四分之一|月牙")
        || has(
            "时间|天数|几天|第几天|亮度|光度|发光|表面|满月|下弦|椭圆|不是新月|并非新月|不是轨道|不在轨道|过了中点|不要讲月相",
        )
    {
        return None;
    }
    Some(match depth {
        Depth::Early | Depth::Concrete | Depth::Reframe | Depth::Mixed => {
            "\n按平行太阳光、忽略月食的圆轨道示意。新月到上弦的轨道角度中点，太阳照亮的半个球大多背对我们，能看到的那部分又挤在圆盘边上，所以看到细月牙，远不到半圆。问大小时可说月盘上约14.6%是亮的。上弦才是半圆。不要用三角函数。"
        }
        Depth::Mechanism => {
            "\n按圆轨道、太阳光平行、忽略月食的示意。从新月向上弦走过一半轨道角度为45°。从地球看，亮面靠近球的边缘，斜看时投影变窄。月盘亮区面积比例不会随角度等量增加，此时约14.6%，到上弦是50%。不要把轨道走过的比例当成亮区面积比例。"
        }
        Depth::Analysis | Depth::Extend => {
            "\n指导者推导，勿把推导出的角说成学生给的条件。假设圆轨道、平行太阳光、远距离正投影、忽略月食。从新月到上弦的90°转过一半，得地球处日月角距45°。推导亮区比例时说明：球面上晨昏圈可见的一半投影到月盘上是半椭圆。沿长轴方向半径 R 不变，垂直方向投影缩短为 R cos45°，所以月牙面积是半圆面积减去半椭圆面积，除以 πR² 得 (1−cos45°)/2≈14.6%。上弦时为50%。如需联系图注，月球处的相位角 i 与角距互补，(1+cos i)/2 是等价写法。"
        }
    })
}

// A request for a scientifically accurate one-line metaphor is different
// from asking to quote or analyse a poem. The model sometimes transfers
// the visible fraction of the lunar disk to the Sun, even after a correct
// geometry explanation. Only replace that specific failed creative task.
pub(super) fn checked_metaphor(q: &str, answer: &str) -> Option<&'static str> {
    let has = |s: &str, words: &str| words.split('|').any(|w| s.contains(w));
    if !has(q, "诗|意象")
        || !has(q, "改一句|写一句|改成一句|改写一句")
        || !has(q, "不让人误会|科学准确|科学上准确|符合科学|不误导|符合事实")
        || has(
            q,
            "逐字|引用|原文|不要写|别写|别改|不要改|保留数字|保留比例|必须|七字|五字|押韵|提示|日食",
        )
        || !has(answer, "月牙|弯月|新月")
        || !has(
            answer,
            "轮太阳|半个太阳|轮被照亮的太阳|被太阳照亮的月光|被照亮的月光|分之一的太阳|分之一光",
        )
    {
        return None;
    }
    Some("月牙弯成一只小碗，盛着从太阳借来的光。")
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIRST: &str = "图里是新月到上弦月之间的轨道中点。我选的是从地球看月亮。这时候我从地球上看，亮的部分有多大？为什么？";
    const NEXT: &str = "图里忽略月食，太阳光平行，选的是新月到上弦之间的轨道角度中点。从地球看，图上标了月盘亮区约占14.6%。走了一半为什么不是亮四分之一？";
    fn note(q: &str, grade: u8) -> Option<&'static str> {
        constraint(q, Depth::for_turn(grade, q), Guidance::for_turn(q))
    }

    #[test]
    fn protect_science_without_replacing_quotations_or_valid_lines() {
        let q = "能把这句诗改成一句符合科学的诗吗？";
        let bad = "月牙弯弯，露出四分之一轮太阳。";
        assert!(super::checked_metaphor(q, bad).is_some());
        assert!(super::checked_metaphor(q, "一弯新月映着阳光。").is_none());
        assert!(super::checked_metaphor("帮我逐字引用原文。", bad).is_none());
        assert!(super::checked_metaphor("请写一句日食诗，符合科学。", bad).is_none());
    }

    #[test]
    fn only_a_projected_disk_at_an_explicit_angular_midpoint() {
        assert!(note(FIRST, 5).unwrap().contains("细月牙"));
        assert!(note(NEXT, 8).unwrap().contains("到上弦是50%"));
        assert!(note(FIRST, 11).unwrap().contains("cos i"));
        assert!(note(FIRST, 11).unwrap().contains("半圆面积减去半椭圆面积"));
        assert!(
            !note(&format!("{NEXT}不用公式。"), 11)
                .unwrap()
                .contains("cos i")
        );
        for q in [
            "从地球看，新月到上弦时间过半时亮区多少？",
            "从地球看，新月到上弦的轨道中点，亮区的亮度是多少？",
            "从地球看，上弦到满月轨道中点的亮面呢？",
            "从地球看，新月到上弦的轨道中点是什么时候？",
            &format!("{FIRST}只给提示。"),
            &format!("{NEXT}我很沮丧。"),
        ] {
            assert!(note(q, 8).is_none(), "{q}");
        }
    }
}
