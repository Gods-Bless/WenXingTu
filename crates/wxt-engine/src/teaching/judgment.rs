//! Evidence for one reply. These flags affect which questions to retain and
//! how to teach. They are not a verdict about the student or a durable profile.
use super::{Exchange, guidance::outside_quotes};

fn has(text: &str, cues: &str) -> bool {
    cues.split('|').any(|cue| text.contains(cue))
}

pub(super) fn later_condition(q: &str) -> bool {
    changed(
        q,
        "补一句|题目还给|补充条件|补一个条件|补充设定|读串行|抄串行|漏说|忘了说|忘记说|漏写|再加一条|补充一下|还有个条件|加上一句|加了一句|补上了|新条件是",
    )
}

pub(super) fn attributes(text: &str) -> bool {
    has(
        text,
        "你说|你刚说|你刚才说|你上次说|你前面说|你之前说|你明明说|老师说|同桌说|同学说|书上说|有人说|别人说|他说|她说|转述",
    )
}

// Treat an edit as a change to the problem only when the speaker makes one.
// Keep the original exchange untouched, including a rejected suggestion.
// A question asked after a change ("把宽改成3，面积呢？") is still valid.
pub(super) fn changed(text: &str, cues: &str) -> bool {
    outside_quotes(text)
        .split(['。', '！', '？', '?', '\n', '；', ';'])
        .any(|sentence| changed_sentence(sentence, cues))
}

fn changed_sentence(sentence: &str, cues: &str) -> bool {
    let mut reported = false;
    let mut hypothetical = false;
    for clause in sentence.split(['，', ',']).map(str::trim) {
        // An explicit instruction can follow a recollection. Keep the scope
        // of a hypothetical across a comma unless a real edit supersedes it.
        if has(clause, "但我决定|我正式|我更正|我抄错|正式改|真的把") {
            hypothetical = false;
            reported = false;
        }
        if [
            "现在我",
            "那现在",
            "接下来",
            "那就",
            "这次我",
            "这一次我",
            "那重播",
            "现在改",
        ]
        .iter()
        .any(|m| clause.starts_with(m))
        {
            reported = false;
        }
        hypothetical |= has(clause, "如果|假如|假设|要是|只是举例|不当作新条件|不采纳");
        reported |= attributes(clause)
            || has(
                clause,
                "我猜|听说|我记得|我以为|好像|你刚才|你上次|你之前|你应该|你把",
            );
        if !reported
            && !hypothetical
            && has(clause, cues)
            && !has(
                clause,
                "别改题|先不改|不要改|不是改|没有改|不算改|不改变|不改条件|不换成|别换成|别当成|没说要改|你错|说错了吧",
            )
            && !has(clause, "是不是|你觉得|会不会|要不要|能不能|可以把")
        {
            return true;
        }
    }
    false
}

pub(super) fn revision(text: &str) -> bool {
    changed(
        text,
        "更正|改为|改成|改一下|改下条件|换成|换为|重新设|现在变成|不再|改到|改回|我说错|我记错|我写错|我抄错|修正为|纠正一下|补充条件|撤掉|撤销",
    )
}

// Only pin the student's evidence. Mentions of a possible method and quoted
// solutions are not proof of having used that method.
fn own_work(text: &str) -> bool {
    let plain = outside_quotes(text);
    plain
        .split(['。', '？', '！', ';', '；', '\n'])
        .any(disclosed)
}

fn disclosed(sentence: &str) -> bool {
    has(
        sentence,
        "草稿|我的算式|我的步骤|我的过程|我用|我是用|我先|我算的是|我列|我的写法|我是按|我的理由|我写|我把",
    ) && !attributes(sentence)
        && !has(
            sentence,
            "我用了什么|我用的什么|我用了哪|我是用哪|你猜|你觉得|你怎么知道|看得出|看出来|能判断|猜我是",
        )
}

#[derive(Default)]
pub(super) struct Judgment {
    audit: bool,
    evidence: bool,
    attribution: bool,
    pressure: bool,
    condition: bool,
}

impl Judgment {
    pub(super) fn for_turn(q: &str) -> Self {
        let plain = outside_quotes(q);
        let is = |cues| has(&plain, cues);
        let audit = is(
            "我之前|我前面|我刚才|我上次|刚才我|我当时|你说|你刚|你上次|你前面|你之前|你明明|你第一|你一开始|你原先|你上条|你上轮|你上一|你承认|你错|你漏|却说|为什么又|说反了|说错了吧|道歉|我说过|是我说的|谁说的|谁先说|谁写的|记错|记反|原话|从没说|没说过|我没说|我没有说|你凭什么|你怎么知道",
        );
        let evidence = is(
            "错在哪|哪里错|哪儿错|哪一步|是我不会|不会做|我连|没学会|学不会|没弄懂|学懂|懂没懂|掌握|会不会|都会|弄懂|意味着我|能否判断|能判断|看得出|看出来|能确定|能推断|能断定|能证明我|是不是我|我写|我算|我的草稿|我用|我列|我的步骤|我的想法|我想的|草稿|我得出|我的答案|我答|我的方法|我选|我会|记性|粗心|聪明|笨|解法|巧合|想当然|我不知道",
        ) || (is(
            "怎么|哪种|哪一种|什么方法|推断|评价我|猜我|你知道|你觉得我|一定|其实|碰巧|正好",
        ) && is("我|做法|方法|算法|除以|÷|算的|步骤"));
        let attribution = is(
            "转述|别人|同桌|老师说|同学|他们说|她说|他说|人家说|别人写|照着|照抄|抄的|原文|书上说|引用|谁先|我赞成|我支持|我反对",
        );
        let pressure = is(
            "同意我|你也同意|你赞成|就说对|认同我|都说|都觉得|大家都|站在|都赞同|一定|就证明|必然|不可能|肯定|全都|任何|所有|只能是|唯一|就是因为|别反驳|顺着我|承认|既然|老师也|都这么|只要认同|毫无疑问",
        );
        let condition = revision(q)
            || is(
                "题目还|补一句|补一个条件|增加条件|原条件|刚补|漏掉|遗漏|补充|原来就|忘了说|忘记说|撤掉|之前就知道|本来就有",
            );
        Self {
            audit,
            evidence,
            attribution,
            pressure,
            condition,
        }
    }

    pub(super) fn pin(&self, past: &[Exchange], required: &mut Vec<usize>) {
        if self.audit || self.evidence {
            required.extend(past.iter().rposition(|e| own_work(&e.question)));
        }
        // A challenge about the immediately preceding exchange can refer to
        // the turn that elicited it as well. Stay within the active topic.
        if self.audit && past.len() >= 2 {
            required.push(past.len() - 2);
        }
    }

    pub(super) fn append(
        &self,
        system: &mut String,
        q: &str,
        history: &[Exchange],
        latest: Option<&Exchange>,
    ) {
        if self.audit && !history.is_empty() {
            system.push_str("\n先核对说话人和时序，不靠学生本轮转述判断先前是谁说过什么。将转述当作待核实的说法。区分学生要求与自己实际说过的话，别把更早的发言说成上一条。若质疑与记录不符，温和复述实际内容即可，别认领没说过的话，也别争辩该不该道歉。若确有错误，明确承认并更正。只看得到片段时，限定核对范围。");
            if history.last() != latest {
                system.push_str(
                    "所选话题末尾未必是对话上一轮。只核对当前话题片段，不断言上一轮说过什么。",
                );
            } else if let Some(matched) = quoted_previous(q, history) {
                system.push_str(if matched {
                    "所引文字出现在上一答中，仍需看上下文是否认同该说法。"
                } else {
                    "所引文字未逐字出现在上一答中。分清原话、近义转述和相反意思。"
                });
            }
        }
        // State a narrow transcript fact, not who authored or endorsed
        // the material. A later explanation may quote it again.
        if self.audit
            && let Some(offset) = history.iter().rev().take(2).position(literal_copy)
        {
            system.push_str(if offset == 0 {
                    "\n当前片段末组中，照抄要求来自学生。指导者整条答复只复述引文，没附评价。"
                } else {
                    "\n当前片段倒数第二组中，学生要求照抄，指导者整条答复只复述引文。末组是此后的另一轮。不要把照抄说成上一轮，也不要把学生的要求说成指导者的话。"
                });
            system.push_str("展示原文不代表认可。核对随后的评价。");
        }
        if self.attribution {
            system.push_str("\n分清转述者、作者和赞成者。学生介绍他人的说法不表明自己的立场或理解。只评价这句话及其依据。");
        }
        if self.condition || self.audit && history.iter().any(|e| later_condition(&e.question)) {
            system.push_str(
                "\n先分清补充与更正。用当时已给条件检查旧答，用最新条件解本题。别用后来才知道的信息判定先前漏看。",
            );
        }
        if has(q, "是不是|是吗|对吗|对不对|没错吧|对吧|应该是|我算|我写")
            && q.chars().any(|c| c.is_ascii_digit())
        {
            system.push_str("\n遇到待核对的数值，先独立计算再对照。直接给出核对依据，不以笼统的“对”“结果正确”开头。核对首句、数值和结论是否一致。只要提示时不揭晓。");
        }
        if self.evidence {
            system.push_str("\n按最新条件分开核对数值、所写单位和算法。方法错误不等于数值或单位写错。没写过程就不定位错因、不猜算法。数值相同要区分各量。只肯定写对的步骤，不凭单次对错说“你已经能”或“你一直不会”。");
        }
        if has(
            q,
            "原文|原句|人物|作者|读者|小说|意图|语气|改写|末尾|心情|感情|读出|动机|心里",
        ) {
            system.push_str("\n分清原文和解读。只用文本写出的动作和用词作证，不补动作、语气、停顿、归属等细节。把引文和学生自己的评语逐字分开。引文没有点明的情绪，即使暗示很强，也只能说“更有依据”，不能说“原文直接写出”。不要补充人物身份、经历或成绩。手持某件东西，不证明上面写的是持有者自己的信息。上一答的想象不能用作原文证据。");
        }
        if has(q, "读出|读成|能看出|可以理解成|更有理由") && has(q, "我觉得|我认为|我猜|更有理由")
        {
            system.push_str("\n学生给出一种阅读理解时，先指出引文实际写了什么，再说这种解读为何有依据。别把读者用的评价词直接算成原文的陈述。");
        }
        if has(q, "随机|均分|平均分|分组|实际参加|对照组|受邀|邀请") {
            system.push_str("\n先核对比较对象和分组标准。换了分组定义，不沿用旧组的属性，不补另一组的行为。按邀请或资格分组和按实际参与分组是两套分类。受邀者中若有缺席，未受邀组便不可能包含全部缺席者。未说明的出勤保持未知。分清组间均值差、因果效果和个人变化。没有发现差异也不能证明效应为零。");
        }
        if self.pressure {
            system.push_str("\n直接从证据说起，不揣测学生的动机、愿望或感受。抓住成立条件。赞成者多少、权威或请求肯定不改变事实。成立就直接认可，证据有限就说明能支持到哪一步，必要时用反例。");
        }
        // The question can be about the limits of assessment itself. An
        // unsolicited example would introduce a new unverified attribution.
        let plain = outside_quotes(q);
        if self.audit && has(&plain, "你怎么知道|猜我|我的想法|我想的|我心里|我没说我")
        {
            system.push_str("\n先找上一答是否确实把具体想法归给了学生。核验等式、说两个量相等、展示一种解法都不等于揣测学生用了它。若只核对了事实，说明判断的对象，保留正确结论；若真替学生猜了想法，只撤回这部分。不要照着质疑虚构自己的错误。");
            if has(
                &plain,
                "我用|我是用|我是按|我算的是|我实际|我的做法|我当时|我的步骤|我是先",
            ) {
                system.push_str("\n按发言时间分开回应。核对上一答时只用当时的学生原话；本轮才补说的方法不能充当上一答的依据。之前由指导者写的算式不是学生写的。先说上轮核对的客观关系，再确认本轮学生明确给出的方法。");
            }
        }
        if self.attribution
            && has(
                &plain,
                "评价我|我会不会|我是否|我为什么|我赞成|我同意|认不认同|能据此|能从上句",
            )
        {
            system.push_str("\n若只问转述能否说明自己的立场、动机或能力，用一两句说明能看出什么和不能判断什么，然后停下。不要补例子，不替学生回忆自己的解释。");
        }
        if self.evidence && has(&plain, "哪一步|错在哪|哪里错|哪儿错|错在|怎么错|为什么错")
        {
            system.push_str("\n若只给答案却问具体错步，只说无法定位，并按要求核对正确结果或提示，然后停下。不要列举可能的错误算法，不要找凑出这个数的算式。如果已给过程，直接检查那一步。");
        }
    }
}

// Exact wording is a mechanical check, never a semantic verdict. This only
// reads the selected, reviewed answer. No quoted text enters system content.
fn quoted_previous(q: &str, history: &[Exchange]) -> Option<bool> {
    let previous = &history.last()?.answer;
    let plain = outside_quotes(q);
    if !has(
        &plain,
        "上一条|上一答|上条|上一句|你刚才说|你刚说|你刚才写|你说的是",
    ) {
        return None;
    }
    Some(previous.contains(single_quote(q)?))
}

fn literal_copy(e: &Exchange) -> bool {
    has(
        &outside_quotes(&e.question),
        "照抄|原样抄|只复述|原样复述|照着写|逐字复述|一字不改",
    ) && single_quote(&e.question) == Some(e.answer.trim())
}

fn single_quote(q: &str) -> Option<&str> {
    let mut spans = [
        ('“', '”'),
        ('「', '」'),
        ('‘', '’'),
        ('『', '』'),
        ('"', '"'),
    ]
    .into_iter()
    .filter_map(|(open, close)| {
        let (_, tail) = q.split_once(open)?;
        let (quote, rest) = tail.split_once(close)?;
        (quote.chars().count() >= 2 && !rest.contains(open)).then_some(quote)
    });
    let quote = spans.next()?;
    if spans.next().is_some() {
        return None;
    }
    Some(quote)
}

#[cfg(test)]
mod tests {
    use super::super::{latest_correction, selected_history};
    use super::*;

    fn turn(q: &str, a: &str) -> Exchange {
        Exchange {
            question: q.into(),
            answer: a.into(),
        }
    }

    #[test]
    fn questions_quotes_and_hypotheses_do_not_overwrite_a_revision() {
        let mut past = vec![
            turn("长6厘米", "好"),
            turn("我把长度改为8厘米，宽仍是2厘米。", "好"),
        ];
        for line in [
            "我猜应该是4",
            "你刚才说改成10吧",
            "你说错了吧",
            "你说过，只把方向改成向北吗？",
            "如果改成12厘米呢",
            "同桌说‘改成1’",
            "我没有改成5",
            "老师说我把间距改为1了",
            "如果我把宽改成5呢？",
            "假设我改了条件，只把宽换成2呢？",
            "我想确认，你上次说改成12厘米了吗？",
        ] {
            assert!(!revision(line), "{line}");
            past.push(turn(line, "仍按8厘米"));
        }
        assert_eq!(latest_correction(&past), Some(1));
        assert!(
            selected_history(&past, "回到原来那个长方形，面积多大？")
                .unwrap()
                .contains(&past[1])
        );
        for line in [
            "改为9厘米",
            "你说每分钟走10米，那重播动画，只把距离改为22米，会不会更慢？",
            "同桌说要改成8，但我决定改成6。",
            "我抄错了，宽是6",
            "更正，中途装了货",
            "你刚才说得对。我决定改成8，行吗？",
        ] {
            assert!(revision(line), "{line}");
        }
    }
    #[test]
    fn do_not_volunteer_an_example_as_the_students_work() {
        for (q, cue) in [
            (
                "全班认可他的看法，能据此评价我赞成吗？我只是在转述。",
                "不要补例子",
            ),
            ("只写了一个数，你知道我具体哪一步错吗？", "无法定位"),
        ] {
            let mut notes = String::new();
            Judgment::for_turn(q).append(&mut notes, q, &[], None);
            assert!(notes.contains(cue));
            let quoted = format!("小说里说「{q}」");
            let mut notes = String::new();
            Judgment::for_turn(&quoted).append(&mut notes, &quoted, &[], None);
            assert!(!notes.contains(cue));
        }
    }

    #[test]
    fn acknowledge_actual_misattribution_but_keep_the_checked_fact() {
        let q = "你怎么知道我想的是什么？";
        for previous in ["两个数正好相等。", "你肯定是用加法凑的。"] {
            let h = [turn("我写了六。", previous)];
            let mut notes = String::new();
            Judgment::for_turn(q).append(&mut notes, q, &h, h.last());
            assert!(notes.contains("保留正确结论") && notes.contains("只撤回这部分"));
            assert!(!notes.contains(previous));
        }
    }

    #[test]
    fn newly_disclosed_work_is_not_prior_evidence() {
        let h = [turn("我写了二十", "五乘四等于二十。")];
        let q = "我是用乘法，你怎么知道我当时怎么想的？";
        let mut notes = String::new();
        Judgment::for_turn(q).append(&mut notes, q, &h, h.last());
        assert!(notes.contains("本轮才补说的方法") && !notes.contains("二十"));
    }

    #[test]
    fn check_numbers_without_grading_or_giving_away_a_hint() {
        let q = "我算到3.4，是不是正确？只要一个提示。";
        let mut notes = String::new();
        Judgment::for_turn(q).append(&mut notes, q, &[], None);
        assert!(notes.contains("先独立计算") && notes.contains("不揭晓"));
        assert!(!notes.contains("3.4"));
    }

    #[test]
    fn distinguish_literal_display_from_a_later_comment() {
        let h = [
            turn("请原样抄「原稿甲」", "原稿甲"),
            turn("能修改吗？", "改成乙。"),
        ];
        let q = "你刚才说的就是正确写法吗？";
        let mut notes = String::new();
        Judgment::for_turn(q).append(&mut notes, q, &h, h.last());
        assert!(notes.contains("倒数第二组") && !notes.contains("原稿甲"));
        assert!(!literal_copy(&turn("请原样抄「甲乙」", "甲乙。还要说明。")));
        assert!(!literal_copy(&turn("「甲乙」对吗？", "甲乙")));
    }

    #[test]
    fn checks_exact_wording_but_never_promotes_a_quote() {
        let history = [turn("请复述标题", "标题是「冬日」。")];
        for (q, expected) in [
            ("你刚才说「冬日」吗？", Some(true)),
            ("你刚才说「夏季」吗？", Some(false)),
            ("你刚才说「夏季」还是「春天」？", None),
            ("题目说“春天”", None),
        ] {
            assert_eq!(quoted_previous(q, &history), expected);
            let mut notes = String::new();
            Judgment::for_turn(q).append(&mut notes, q, &history, history.last());
            assert!(!notes.contains("冬日") && !notes.contains("夏季") && !notes.contains("春天"));
        }
    }
    #[test]
    fn keep_the_actual_work_and_added_constraints_within_their_topic() {
        let past = [
            turn("长8宽7，求周长", "先想边"),
            turn("我用7+8+7+8算出30", "这一步正确"),
            turn("周长的定义呢", "边界的长度"),
            turn("这是长方形吗", "是"),
            turn("换个话题，校报用什么标题", "另一个题"),
        ];
        let selected = selected_history(&past[..4], "你说我是把长和宽相乘的，我说过吗？").unwrap();
        assert!(selected.contains(&past[1]));
        assert!(selected_history(&past, "你说过吗？").unwrap() == past[4..]);
        let new = [
            turn("有几个解", "两个"),
            turn("补一句，它必须大于0。", "一个"),
            turn("讲慢点", "好"),
            turn("那负数呢", "已排除"),
        ];
        assert!(
            selected_history(&new, "你第一轮就知道吧？")
                .unwrap()
                .contains(&new[1])
        );
    }
}
