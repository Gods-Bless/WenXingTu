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
    // Asking for the area after a displayed move does not supply a new
    // height. Still honor a separate counterfactual elsewhere in the turn.
    let q = q
        .replace("面积变成多少", "面积是多少")
        .replace("面积变为多少", "面积是多少");
    contains(
        &q,
        "如果|假设|假如|比如换|要是|若|更正|说错|改成|改为|改下|改变|换成|换为|换个|换一|换了|变成|变为|变到|变得|不再|重新设|打乱|乱序|降序|翻倍|两倍|加倍|再减半|把高减半|缩小一半|靠近|升温|降温|原题|另举",
    ) || q
        .split(['，', '。', '？', '?', ',', '；', '\n'])
        .any(|part| {
            contains(part, "底|高|目标|要找|改|水量|温度") && part.chars().any(char::is_numeric)
        })
}

fn custom_search(q: &str) -> bool {
    contains(
        q,
        "降序|递减|从大到小|由大到小|从高到低|逆序|未排序|没有排序|无序|没排|乱序|打乱|重复|旋转|偶数|边界|第一个出现|最后一个出现|、|目标改|改找|换找|改查|要找的数是|换个例子",
    ) || q
        .split([',', '，', ' '])
        .filter(|s| s.chars().any(char::is_numeric))
        .count()
        > 1
        || q.split(['，', '。', '？', '?', ',']).any(|part| {
            contains(
                part,
                "个数|个元素|个数值|个数字|项|长度|目标|要找|找出|查找的是",
            ) && contains(
                &part.replace("二分", ""),
                "二|三|四|五|六|七|八|九|十|百|千|万|零|两",
            )
        })
}

fn default_search(q: &str, guidance: Guidance) -> bool {
    contains(q, "二分查找|二分搜索|折半查找")
        && !guidance.quiet()
        && !q.chars().any(char::is_numeric)
        && !custom_search(q)
        && !changes_conditions(q)
        && !contains(
            q,
            "链表|代码|英文|英语|别举|不举|不要|不用|只讲|只说|一句|两句|前面|上面|刚才|原来|这组|这列|这个例子|反例|上次|之前|沿用|以我|用我|不画|别画|不配图",
        )
}

fn wants_example(q: &str) -> bool {
    contains(q, "例子|举例|示例|演示|画图|图解|举个|举一个")
}

pub(super) fn append_search_example(system: &mut String, q: &str, guidance: Guidance) {
    if default_search(q, guidance) {
        if wants_example(q) {
            system.push_str("\n系统会在回答末尾补上按升序查找的完整数值示例。请先用适合学生的语言独立讲清原理和原因，不举具体数值例子，不预告示例或配图。");
        } else {
            system.push_str("\n若需要数值演示且上下文没有指定数据，只用这组示例和比较顺序。不要声称学生看到了图。\n");
            system.push_str(&Reference::search_example());
        }
    }
}

fn new_conditions(q: &str, picture: &Reference) -> bool {
    changes_conditions(q) || (picture.topic() == "binary-search" && custom_search(q))
}

// A new array plus a request for the actual first comparison is
// different from asking for a clue about the selected picture.
fn new_first_comparison(q: &str, picture: &Reference, guidance: Guidance) -> bool {
    guidance.first_step
        && picture.topic() == "binary-search"
        && custom_search(q)
        && contains(q, "谁比|哪个数比|比哪个|比较谁|先比|比较哪个")
        && !contains(q, "线索|提示|别告诉|不说答案|不要告诉|不要说|别说")
}

pub(super) fn append(system: &mut String, q: &str, picture: &Reference, guidance: Guidance) {
    system.push_str("\n本轮图解引用，来自学生选中的课堂示例，限本轮。只依据下列说明理解“图中”“现在”“这一步”，不要猜图或要求学生重述已有条件。示例与原题分开，不能推断学生已掌握。\n图上条件　");
    system.push_str(picture.summary());
    match picture.topic() {
        "triangle" => system.push_str("\n标了尺寸的示例，长度用格，面积用平方格。初始轮廓不一定是上一步。横移只比较等高位置，不要猜测操作顺序。图中没有假设三角形是直角三角形。问斜边能否替换蓝色虚线时，先说明底不变就不能用斜着的边代替垂直的高，再区分另选一边作底的情况。"),
        "binary-search" => system.push_str("\n本轮点选的数列、目标、进度优先于此前对话中的例子。不可混用两组数。把刚比较完的值与下一步待比较的值分开。仅在剩余区间中查找，已经排除的格子不能重新加入。"),
        "dissolve" => system.push_str("\n保持图上没有改变的条件，不能自行改变温度、溶质、坐标轴或过量前提。"),
        _ => (),
    }
    if new_first_comparison(q, picture, guidance) {
        system.push_str("\n本轮已指定新数列。只说新数列第一步比较哪个数，不沿用点选数列、目标或进度，不给比较结果或后续步骤。");
    } else if guidance.hint {
        system.push_str("\n只给学生所要的提示，不复述示例的结果或后续步骤。");
    } else if let Some(comparison) = picture.comparison(q) {
        system.push_str("\n变更核对　");
        system.push_str(&comparison);
    } else if new_conditions(q, picture) {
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
        let guidance = Guidance::for_turn(question);
        let Some(picture) = picture else {
            if !guidance.hint
                && let Some(line) = super::lunar::checked_metaphor(question, &text)
            {
                self.review(line)?;
                return Ok(line.into());
            }
            if let Some(body) = super::solution::redundant_denial(question, &text)
                .or_else(|| super::motion::contradictory_opening(question, &text))
            {
                self.review(body)?;
                return Ok(body.to_owned());
            }
            if !guidance.quiet()
                && let Some(checked) = super::fence::checked_example(question)
            {
                self.review(&checked)?;
                return Ok(checked);
            }
            if default_search(question, guidance) && wants_example(question) {
                // Keep the age-adapted reasoning. Build the entire numerical
                // walk-through locally instead of trying to parse model prose.
                let reason = if text.chars().any(char::is_numeric)
                    || crate::visual::reversed_elimination(&text)
                    || contains(&text, "无需有序|不需要有序|不用排序|不必有序|不需要排序")
                {
                    "二分查找要先排好序。挨个找时，一次没找到只排除一个数。二分查找每次比较中间值，没找到就能排除至少一半，因为被排除的数要么全太小，要么全太大。"
                } else {
                    text.trim()
                };
                let explanation = format!("{reason}\n\n{}", Reference::search_example());
                self.review(&explanation)?;
                return Ok(explanation);
            }
            if contains(question, "二分查找|二分搜索|折半查找")
                && contains(question, "省事|效率|更快|次数")
                && contains(question, "翻倍|一倍|两倍")
                && !contains(
                    question,
                    "降序|递减|从大到小|链表|重复|边界|未排序|无序|乱序|代码|英文",
                )
                && !question.chars().any(char::is_numeric)
                && !guidance.quiet()
                && crate::visual::reversed_elimination(&text)
            {
                let explanation = "二分查找快在每次比较都能缩小查找范围。比如七个数从小到大排好，先比较中间的第四个。相等就找到了。目标较小，只找左边三个，因为中间和右边的数都太大。目标较大，只找右边三个，因为中间和左边的数都太小。这样每次没命中，剩下的数至多只有一半。数据翻倍时，最坏情况只多比较一次，实际也可能第一次就找到。";
                self.review(explanation)?;
                return Ok(explanation.into());
            }
            return Ok(text);
        };
        if new_first_comparison(question, picture, guidance) {
            return Ok(text);
        }
        let replacement = if guidance.hint {
            // A question can itself contain the solution. Use only reviewed
            // cues when a student wants to reason about the drawing unaided.
            clue(picture.topic()).to_owned()
        } else if let Some(checked) = picture.comparison(question) {
            checked
        } else if !new_conditions(question, picture)
            && (picture.asks_search_step(question) || picture.conflicts(&text))
        {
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
    fn search_walkthrough_and_selected_step_share_the_same_path() {
        let policy = TeachingPolicy::bundled().unwrap();
        let q = "二分查找为什么比挨个找快？能用一个具体的例子画图说明吗？";
        let old = "七个数从小到大排好 2、5、8、12、19、25、30。剩下 19、25、30，取中间的 19。";
        let reason = "每次比较后，只要还没找到，就可以把至少一半的数排除。";
        let good = policy
            .review_with_reference(q, None, reason.into())
            .unwrap();
        assert!(good.starts_with(reason));
        let answer = policy.review_with_reference(q, None, old.into()).unwrap();
        assert!(answer.contains("2、4、6、8、10、12、14"));
        assert!(answer.contains("10、12、14。再看剩下这些数中间的 12"));
        assert!(answer.contains("第 3 次比较，正好找到 10"));
        assert!(!answer.contains("19"));
        let drawing = exploration(&plan(8, q, &answer).unwrap()).unwrap();
        let picture = drawing.reference("b10-1").unwrap();
        let changed = "换成1、3、5、7、9，找3，只告诉我第一步和谁比。";
        assert_eq!(
            policy
                .review_with_reference(changed, Some(&picture), "先和5比。".into())
                .unwrap(),
            "先和5比。"
        );
        assert!(!new_first_comparison(
            changed,
            &picture,
            Guidance::for_turn("只给第一步的提示。")
        ));
        let followup = "为什么这一步能把另一边都排除？下一次该和哪个数比？";
        let checked = policy
            .review_with_reference(
                followup,
                Some(&picture),
                "中间是12，19比12大，所以在右边的19、25、30里拿19和25比。".into(),
            )
            .unwrap();
        assert!(checked.contains("它和左边的数都小于 10"));
        assert!(checked.contains("第 6 格的 12"));
        assert!(!checked.contains("19"));
        assert!(picture.conflicts("剩下19、25、30。"));
        assert!(picture.conflicts("目标是19。"));
        for (id, expected) in [
            ("b2-1", "第 2 格的 4"),
            ("b9-3", "已经没有候选"),
            ("b8-1", "可以停下"),
        ] {
            let step = drawing.reference(id).unwrap();
            let answer = policy
                .review_with_reference(followup, Some(&step), old.into())
                .unwrap();
            assert!(answer.contains(expected), "{id} {answer}");
        }
        let new = "打乱后，目标是19。原来的排除法可能会排除掉它。";
        for change in [
            "如果我把这列数随便打乱，还能这样找吗？举个会出错的例子。",
            "要找19，下一步比较谁？",
            "用5、9、19，下一次和哪个数比？",
        ] {
            assert_eq!(
                policy
                    .review_with_reference(change, Some(&picture), new.into())
                    .unwrap(),
                new
            );
        }
    }

    #[test]
    fn default_walkthrough_respects_custom_examples_and_hints() {
        let policy = TeachingPolicy::bundled().unwrap();
        for q in [
            "用 3、6、7 演示二分查找。",
            "举例讲讲二分查找怎样找一个数，给我一个提示。",
            "按从大到小排列，怎样二分查找？举个例子。",
            "举例说明为什么乱序不能直接二分查找。",
            "举例说明二分查找五个数字的过程。",
            "举例说明二分查找在刚才这组数里怎么用。",
        ] {
            let mut system = String::new();
            append_search_example(&mut system, q, Guidance::for_turn(q));
            assert!(system.is_empty(), "{q}");
            let response = "这列数按什么顺序排列？";
            assert_eq!(
                policy
                    .review_with_reference(q, None, response.into())
                    .unwrap(),
                response,
                "{q}"
            );
        }
    }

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
        assert!(!changes_conditions("这一步面积变成多少？"));
        assert!(changes_conditions("如果高改成 8 格，面积变成多少？"));
        assert!(changes_conditions("如果我再把高度减半呢？"));
    }
}
