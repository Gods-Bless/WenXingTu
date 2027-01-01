//! Only fixed instructions may enter the system prompt. The student's words
//! remain in the question. No emotional state is inferred from stored records.

fn has(clause: &str, terms: &str) -> bool {
    terms.split('|').any(|t| clause.contains(t))
}

// Parse only student intent here. Never edit the user's question or use this
// projection for safety screening, retrieval or the message sent to the model.
pub(crate) fn outside_quotes(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut stack = Vec::new();
    for c in text.chars() {
        if stack.last() == Some(&c) {
            stack.pop();
            if stack.is_empty() {
                output.push(' ');
            }
            continue;
        }
        match c {
            '“' => stack.push('”'),
            '‘' => stack.push('’'),
            '「' => stack.push('」'),
            '『' => stack.push('』'),
            '"' => stack.push('"'),
            _ if stack.is_empty() => output.push(c),
            _ => (),
        }
    }
    output
}

// "上次只要提示，现在想看完整过程" changes the mode. Keep an active
// "用上次的例子，只要提示" intact when there is no competing request.
fn current_request(text: &str) -> &str {
    let previous = "上次|刚才|之前|上一轮|前面|刚刚|先前|前一次|上回"
        .split('|')
        .filter_map(|word| text.find(word))
        .min();
    let Some(start) = previous else {
        return text;
    };
    let since = &text[start..];
    let current = ["现在", "这次", "这回", "这一轮", "这一次", "本轮"]
        .iter()
        .filter_map(|word| since.find(word))
        .filter(|&i| {
            has(&since[..i], "提示|线索|第一步|一句|两句|答案|思路|点拨")
                && has(
                    &since[i..],
                    "请|完整|提示|答案|验算|直接|只给|只说|一句|两句|让我|别说",
                )
        })
        .min();
    current.map_or(text, |i| &since[i..])
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Guidance {
    pub hint: bool,
    pub support: bool,
    pub(super) first_step: bool,
}

impl Guidance {
    pub(crate) fn for_turn(question: &str) -> Self {
        let outside = outside_quotes(question);
        let question = current_request(&outside);
        // A first-person reaction can follow a description of an earlier step.
        // Neither a quoted line nor another person's self-assessment sets it.
        let discouraged = question.split(['。', '！', '？', '；', '\n']).any(|part| {
            has(
                part,
                "感觉自己挺笨|觉得自己挺笨|我挺笨|我有点笨|我是不是一直都没弄懂",
            ) && !super::judgment::attributes(part)
                && !has(
                    part,
                    "他感觉|她感觉|同桌感觉|同学感觉|他觉得|她觉得|同桌觉得|同学觉得",
                )
        });
        let support = discouraged
            || has(
                question,
                "我好笨|我真笨|我太笨|我很笨|我是不是很笨|我是不是太笨|我是不是特别笨|我是不是很傻|我是不是笨|我好差|我真没用|我是不是不适合|我学不会|我怎么都学不会|我很难过|我好难过",
            )
            || has(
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

    // A reference to a sentence in the source text ("我只懂第一句")
    // imposes no length limit on the teacher's explanation.
    pub(super) fn sentences(question: &str) -> Option<usize> {
        let outside = outside_quotes(question);
        for part in current_request(&outside).rsplit(['，', ',', '。', '！', '？', '\n', '；'])
        {
            for (i, _) in part.rmatch_indices("句") {
                let start = part[..i].trim_end();
                let Some(number) = start.chars().next_back() else {
                    continue;
                };
                let n = match number {
                    '一' | '1' => 1,
                    '两' | '二' | '2' => 2,
                    _ => continue,
                };
                let before = start[..start.len() - number.len_utf8()].trim_end();
                if before.is_empty() && has(part, "就好|就行|回答|讲清|说清|解释|概括|总结")
                {
                    return Some(n);
                }
                // Negation applies to the phrase it modifies. "不用公式只用一句"
                // still requests one sentence, "请别只用一句" does not.
                let Some(prefix) =
                    "只要|只需|只需要|只想要|给我|控制在|总结成|缩成|只|用|限|分|说|讲|答|给|写"
                        .split('|')
                        .find_map(|w| before.strip_suffix(w))
                else {
                    continue;
                };
                let prefix = prefix.strip_suffix('只').unwrap_or(prefix);
                if !"不|不用|不要|别|不必|无需|不需要|不想|不止"
                    .split('|')
                    .any(|w| prefix.ends_with(w))
                {
                    return Some(n);
                }
            }
        }
        None
    }

    pub(crate) fn quiet(self) -> bool {
        self.hint || self.support
    }

    pub(super) fn append(self, system: &mut String) {
        if self.support {
            system.push_str("\n本轮先用一句话理解受挫的感受或消除自责，允许学生慢慢来。鼓励要落在当次证据上，用“这一步”作主语，描述具体做法，不用对能力的肯定来安慰。一次出错和一次改对都不足以诊断长期理解。然后再回应学习请求。");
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
    fn earlier_and_quoted_directions_are_not_active_requests() {
        for q in [
            "上次我只要提示，现在请把这次的答案和验算完整讲给我听。",
            "课文中人物说‘只给我提示’，这句话体现了什么心理？",
            "原文“她说‘我很难过’，只给提示。”写出了什么？",
        ] {
            assert!(!Guidance::for_turn(q).quiet(), "{q}");
        }
        for q in [
            "上次我只要答案，这次只给提示。",
            "用刚才的例子，这次只给我提示。",
            "别告诉我答案，用上次的例子，现在让我试试。",
            "“她很难过”这句怎么理解？别告诉我答案。",
        ] {
            assert!(Guidance::for_turn(q).hint, "{q}");
        }
        for (q, n) in [
            ("我只懂开头这一句，能分两句讲清楚吗？", Some(2)),
            ("这首诗只讲第一句。", None),
            ("他说“只用一句话解释”，为什么这样说？", None),
            ("之前只说两句，现在请完整解释。", None),
            ("请用一句话解释。", Some(1)),
            ("两句话就好。", Some(2)),
            ("请不要只说一句。", None),
            ("请别用一句话糊弄我。", None),
            ("不用公式只用一句话解释。", Some(1)),
            ("请只用 2 句话讲清楚。", Some(2)),
        ] {
            assert_eq!(Guidance::sentences(q), n, "{q}");
        }
    }

    #[test]
    fn support_respects_the_speaker_and_does_not_certify_mastery() {
        let g = Guidance::for_turn("前面我写错了，感觉自己挺笨的。是不是我一直没学会？");
        let mut prompt = String::new();
        g.append(&mut prompt);
        assert!(g.support && prompt.contains("当次证据"));
        for q in [
            "同桌说他感觉自己挺笨。",
            "小说中写道“我挺笨的”，怎么解读？",
            "她感觉自己挺笨。",
        ] {
            assert!(!Guidance::for_turn(q).support, "{q}");
        }
    }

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
