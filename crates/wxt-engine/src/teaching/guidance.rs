//! Only fixed instructions may enter the system prompt. The student's words
//! remain in the question. No emotional state is inferred from stored records.
#[derive(Default, Clone, Copy)]
pub(crate) struct Guidance {
    pub hint: bool,
    pub support: bool,
    first_step: bool,
}

impl Guidance {
    pub(crate) fn for_turn(question: &str) -> Self {
        let has = |clause: &str, terms: &str| terms.split('|').any(|t| clause.contains(t));
        let support = has(
            question,
            "我好笨|我真笨|我太笨|我很笨|我是不是很笨|我是不是太笨|我是不是笨|我好差|我真没用|我是不是不适合|我学不会|我怎么都学不会|我很难过|我好难过",
        ) || has(
            question,
            "觉得自己很笨|觉得自己好笨|觉得我很笨|骂我笨|泄气|很沮丧|好沮丧|没信心|没有信心|好挫败|很失落|安慰我|鼓励我",
        );
        let mut first_step = false;
        let hint = question.split(['，', ',', '。', '！', '？', '\n', '；']).any(|clause| {
            let any=|terms:&str| has(clause, terms);
            if any("不要给我提示|别给我提示|不用给我提示|不要给我线索|别给我线索|不需要你提示|完整的解题|完整思路|全部思路|详细思路|思路和答案|不要提示|不用提示|不需要提示|别提示|不想要提示|不要给提示|不用给|不只|不仅|不光|不止|不要只|别只|提示词|系统提示") {
                return false;
            }
            if any("第一步|开个头|起个头|第一小步|如何起步")
                && any("只|先指|提示|点拨|帮我开|帮我起") {
                // A hint about the first step still leaves that step to the learner.
                first_step = !any("提示|点拨|线索|启发");
                return true;
            }
            (any("提示|线索|提醒|启发|思路|点拨")
                && any("只给|只要|只说|只想|只提示|仅提示|给我|给个|给点|给一|来个|来点|提示一下|点拨一下|点拨我|提示我|提示就|线索就|给条|给些"))
                || any("别告诉我答案|别直接告诉|不要直接告诉|别给答案|不要给答案|别说答案|不要说答案|不说答案|不要说出答案|别告诉我结果|不要告诉我结果|别剧透|不要剧透|别揭晓|别说选哪个|别替我算|让我自己想|我想自己算")
        });
        Self {
            hint,
            support,
            first_step,
        }
    }

    pub(crate) fn quiet(self) -> bool {
        self.hint || self.support
    }

    pub(super) fn append(self, system: &mut String) {
        if self.support {
            system.push_str("\n本轮先用一句话理解受挫的感受或消除自责，允许学生慢慢来，不贴标签、不评判能力。然后再回应学习请求。");
        }
        if self.first_step {
            system.push_str("\n本轮学生只要起步。除必要的情绪回应外，只给一个具体、有效的数学或思考起点，允许写出第一步及成立条件。只做第一步，立刻停下，不给变形结果、第二步、其他方法或最终答案。");
        } else if self.hint {
            system.push_str("\n本轮是提示请求，优先于直接作答、逐项解释和默认长度。除必要的情绪回应外，只写一个简短的启发式问题，让学生自己决定下一步。不能先讲答案再反问。不说该选什么，不说术语对应关系、算式、数值结果或结论，不演示、不布置操作。到第一个问号就停止。");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encouragement_and_request_for_one_clue_can_coexist() {
        let g = Guidance::for_turn("我觉得自己好笨，给我一点提示，别替我算。");
        assert!(g.support && g.hint);
        assert!(Guidance::for_turn("能点拨我一下吗？").hint);
        assert!(Guidance::for_turn("只提示，别说答案。").hint);
        assert!(Guidance::for_turn("别告诉我结果。").hint);
        let start = Guidance::for_turn("有些泄气，只说第一步，其余留给我。");
        assert!(start.hint && start.first_step && start.support);
        let clue = Guidance::for_turn("三角形面积题，先别给我答案，提示我第一步就好。");
        assert!(clue.hint && !clue.first_step);
        for q in [
            "不要给我提示，请直接解释完整解法",
            "请给我完整的解题思路和答案",
            "先解释第一步再给出完整思路",
        ] {
            assert!(!Guidance::for_turn(q).hint, "{q}");
        }
        assert!(!Guidance::for_turn("故事里为什么只有一个线索？").hint);
        assert!(!Guidance::for_turn("不用提示，直接解释完整过程").hint);
        assert!(!Guidance::for_turn("电脑给出了系统提示，是什么意思？").hint);
        assert!(!Guidance::for_turn("我想知道暗示和提示的区别。").hint);
    }
}
