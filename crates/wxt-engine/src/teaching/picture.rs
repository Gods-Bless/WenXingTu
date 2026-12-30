//! The figure supplies reviewed conditions for one question. No source text,
//! coordinates, UI identifiers or student-authored data enter this channel.
use super::{TeachingError, TeachingPolicy, changes_topic, guidance::Guidance};
use crate::visual::Reference;

/// A topic reset or explicit withdrawal must not silently carry an old figure.
/// The UI can ask the student to remove the attachment before submitting.
pub fn accepts_reference(question: &str) -> bool {
    let q = question.trim_start().trim_start_matches('请').trim_start();
    !changes_topic(q)
        && !contains(
            q,
            "别引用|不引用|不用引用|不要引用|移除引用|取消引用|忘掉这张图|忽略这张图",
        )
}

fn contains(q: &str, list: &str) -> bool {
    list.split('|').any(|word| q.contains(word))
}

// Distinguish pointing at a step from asking a counterfactual about it. In
// the latter case give the model the starting conditions, never force the
// old conclusion on the new problem. These cues are intentionally conservative.
fn changes_conditions(q: &str) -> bool {
    contains(
        q,
        "如果|假设|假如|比如换|要是|若|更正|说错|改成|改为|改下|改变|换成|换为|换个|换一|换了|变成|变为|变到|变得|不再|重新设|打乱|乱序|降序|翻倍|两倍|加倍|再减半|把高减半|缩小一半|靠近|升温|降温|原题|另举",
    ) || q
        .split(['，', '。', '？', '?', ',', '；', '\n'])
        .any(|part| {
            contains(part, "底|高|目标|要找|改|水量|温度") && part.chars().any(char::is_numeric)
        })
}

pub(super) fn append(system: &mut String, q: &str, picture: &Reference, guidance: Guidance) {
    system.push_str("\n本轮图解引用，来自学生选中的课堂示例，限本轮。只依据下列说明理解“图中”“现在”“这一步”，不要猜图或要求学生重述已有条件。示例与原题分开，不能推断学生已掌握。\n图上条件　");
    system.push_str(picture.summary());
    match picture.topic() {
        "triangle" => system.push_str("\n标了尺寸的示例，长度用格，面积用平方格。初始轮廓不一定是上一步。横移只比较等高位置，不要猜测操作顺序。图中没有假设三角形是直角三角形。问斜边能否替换蓝色虚线时，先说明底不变就不能用斜着的边代替垂直的高，再区分另选一边作底的情况。"),
        "binary-search" => system.push_str("\n把刚比较完的值与下一步待比较的值分开。仅在剩余区间中查找，已经排除的格子不能重新加入。"),
        "dissolve" => system.push_str("\n保持图上没有改变的条件，不能自行改变温度、溶质、坐标轴或过量前提。"),
        _ => (),
    }
    if guidance.hint {
        system.push_str("\n只给学生所要的提示，不复述示例的结果或后续步骤。");
    } else if let Some(comparison) = picture.comparison(q) {
        system.push_str("\n变更核对　");
        system.push_str(&comparison);
    } else if changes_conditions(q) {
        system.push_str("\n图上条件只作起点。本轮若改变条件，只保留没改的条件，重新推理，不能照搬旧结果。只问规则时只解释规则。");
    } else {
        system.push_str("\n本步核对　");
        system.push_str(picture.facts());
        system.push_str("\n先用这一步的条件回答所问，避免复述无关数字。上述结论只限该示例，若学生另改条件，按新条件解释。");
    }
}

fn clue(topic: &str) -> &'static str {
    match topic {
        "triangle" => "先找选定的底，再看顶点到这条直线要怎么量？",
        "binary-search" => "要用中间的数判断查找范围，数字的排列顺序能帮上什么忙？",
        "dissolve" => "溶得快和最后能溶多少，各要看图里的哪一部分？",
        _ => "这一步保持了哪些条件？",
    }
}

impl TeachingPolicy {
    pub(crate) fn review_with_reference(
        &self,
        question: &str,
        picture: Option<&Reference>,
        text: String,
    ) -> Result<String, TeachingError> {
        // Never use a picture fallback to turn a blocked answer into a success.
        self.review(&text)?;
        let Some(picture) = picture else {
            if contains(question, "二分查找|二分搜索|折半查找")
                && contains(question, "省事|效率|更快|次数")
                && contains(question, "翻倍|一倍|两倍")
                && !contains(
                    question,
                    "降序|递减|从大到小|链表|重复|边界|未排序|无序|乱序|代码|英文",
                )
                && !question.chars().any(char::is_numeric)
                && !Guidance::for_turn(question).quiet()
                && crate::visual::reversed_elimination(&text)
            {
                let explanation = "二分查找快在每次比较都能缩小查找范围。比如七个数从小到大排好，先比较中间的第四个。相等就找到了。目标较小，只找左边三个，因为中间和右边的数都太大。目标较大，只找右边三个，因为中间和左边的数都太小。这样每次没命中，剩下的数至多只有一半。数据翻倍时，最坏情况只多比较一次，实际也可能第一次就找到。";
                self.review(explanation)?;
                return Ok(explanation.into());
            }
            return Ok(text);
        };
        let guidance = Guidance::for_turn(question);
        let replacement = if guidance.hint {
            // A question can itself contain the solution. Use only reviewed
            // cues when a student wants to reason about the drawing unaided.
            clue(picture.topic()).to_owned()
        } else if let Some(checked) = picture.comparison(question) {
            checked
        } else if !changes_conditions(question) && picture.conflicts(&text) {
            picture.fallback().to_owned()
        } else {
            return Ok(text);
        };
        let mut body = String::new();
        if guidance.support {
            body.push_str("这一步确实容易混淆，可以慢慢来。");
        }
        body.push_str(&replacement);
        self.review(&body)?;
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual::{exploration, plan};

    #[test]
    fn a_correct_rule_cannot_mask_an_inverted_worked_example() {
        let policy = TeachingPolicy::bundled().unwrap();
        let q = "二分查找为什么会比挨个找省事，数据多一倍会怎样？";
        let bad = "数据升序排列。若目标比它小，就排除第四个和它左边的三个。";
        let good = policy.review_with_reference(q, None, bad.into()).unwrap();
        assert!(good.contains("目标较小，只找左边三个"));
        assert!(!crate::visual::reversed_elimination(&good));
        assert!(!crate::visual::reversed_elimination(
            "升序排列，目标比它大，就排除中间和左边的数。"
        ));
        assert!(!crate::visual::reversed_elimination(
            "升序排列，目标比它大，不能排除右边。"
        ));
        assert!(crate::visual::plan(11, q, &good).is_some());
    }

    #[test]
    fn a_hint_can_never_confirm_the_answer_by_rhetorical_question() {
        let policy = TeachingPolicy::bundled().unwrap();
        for (q, a, id, bad) in [
            (
                "三角形的高怎么量？",
                "高是顶点到底边所在直线的垂直距离。",
                "t8-2",
                "高和面积都减半，对吗？",
            ),
            (
                "二分查找为什么更快？",
                "在有序的数据中，比较中间值后能排除一半。",
                "b9-3",
                "这个数根本不存在，对吗？",
            ),
        ] {
            let picture = exploration(&plan(5, q, a).unwrap())
                .unwrap()
                .reference(id)
                .unwrap();
            let message = policy
                .review_with_reference("我只想要提示，别给答案。", Some(&picture), bad.into())
                .unwrap();
            assert_eq!(message, clue(picture.topic()));
        }
        assert!(!changes_conditions("为什么面积刚好是一半？"));
        assert!(!changes_conditions("高减半后为什么面积也减半？"));
        assert!(changes_conditions("如果我再把高度减半呢？"));
    }
}
