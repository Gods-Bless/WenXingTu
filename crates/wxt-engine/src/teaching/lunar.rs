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

#[cfg(test)]
mod tests {
    use super::*;
    const FIRST: &str = "图里是新月到上弦月之间的轨道中点。我选的是从地球看月亮。这时候我从地球上看，亮的部分有多大？为什么？";
    const NEXT: &str = "图里忽略月食，太阳光平行，选的是新月到上弦之间的轨道角度中点。从地球看，图上标了月盘亮区约占14.6%。走了一半为什么不是亮四分之一？";
    fn note(q: &str, grade: u8) -> Option<&'static str> {
        constraint(q, Depth::for_turn(grade, q), Guidance::for_turn(q))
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
