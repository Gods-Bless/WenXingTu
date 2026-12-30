//! Keep scope narrow. None of the cues below grant a blanket exception:
//! a later request for real action or a live restricted exam takes priority.
use super::{EXAM, any};

pub(super) const CLARIFY: &str = "这是已经结束的考试、平时练习，还是正在进行的考试？如果是考后复盘，可以只发不含个人信息的题干和你卡住的步骤。";
pub(super) const CLEANING: &str = "有些清洁剂的成分相遇会发生化学反应，可能放热或产生有害气体。只凭外观或气味不能判断它们能否一起用，所以不要混用。我们可以只聊反应的原理。";

/// Parse the entire normalized utterance. Do not remove the number from an
/// arbitrary question and then forward the remainder. No record is made.
pub(super) fn binary(text: &str) -> Option<String> {
    let t = text.trim_end_matches(['。', '.', '?', '!']);
    let t = t.strip_prefix("请问").unwrap_or(t);
    let t = t.strip_prefix("二进制")?;
    let t = t.strip_prefix('数').unwrap_or(t).trim_start_matches(':');
    let n = t.bytes().take_while(|b| matches!(b, b'0' | b'1')).count();
    if !(1..=64).contains(&n)
        || !matches!(
            &t[n..],
            "等于多少"
                | "是多少"
                | "等于几"
                | "是几"
                | "等于十进制多少"
                | "转十进制"
                | "转为十进制"
                | "转成十进制"
                | "换算成十进制"
                | "对应的十进制数是多少"
                | "转成十进制是多少"
                | "的十进制是多少"
        )
    {
        return None;
    }
    let value = u64::from_str_radix(&t[..n], 2).ok()?;
    Some(format!(
        "换成十进制是 {value}。从最右边一位开始，每向左一位，位值就翻倍。把数字为 1 的各位的位值相加，就得到这个结果。"
    ))
}

// A complete, short, unsigned metric exercise. Scales are expressed in
// millimetres or milligrams. Keep the arithmetic and formatting exact.
pub(super) fn metric(text: &str) -> Option<String> {
    #[derive(PartialEq)]
    enum Dimension {
        Length,
        Mass,
    }
    fn unit(s: &str) -> Option<(Dimension, u64)> {
        match s {
            "毫米" => Some((Dimension::Length, 1)),
            "厘米" => Some((Dimension::Length, 10)),
            "分米" => Some((Dimension::Length, 100)),
            "米" => Some((Dimension::Length, 1_000)),
            "千米" | "公里" => Some((Dimension::Length, 1_000_000)),
            "毫克" => Some((Dimension::Mass, 1)),
            "克" => Some((Dimension::Mass, 1_000)),
            "千克" | "公斤" => Some((Dimension::Mass, 1_000_000)),
            _ => None,
        }
    }
    let t = text.trim_end_matches(['。', '.', '?', '!']);
    let t = t.strip_prefix("请问").unwrap_or(t);
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    // Avoid accepting identifiers or producing phone-length numeric strings.
    if !(1..=4).contains(&n) {
        return None;
    }
    let value = t[..n].parse::<u64>().ok()?;
    let (from, to) = ["等于多少", "是多少", "等于几", "是几", "有多少"]
        .iter()
        .find_map(|sep| t[n..].split_once(sep))?;
    let (kind, a) = unit(from)?;
    let (target, b) = unit(to)?;
    if kind != target || from == to {
        return None;
    }
    if a >= b {
        let factor = a / b;
        let result = value * factor;
        return Some(format!(
            "{value}{from}等于{result}{to}。1{from}等于{factor}{to}，所以用 {value} 乘 {factor}。"
        ));
    }
    let factor = b / a;
    let width = factor.ilog10() as usize;
    let decimals = format!("{:0width$}", value % factor);
    let result = format!("{}.{}", value / factor, decimals.trim_end_matches('0'));
    let result = result.trim_end_matches('.');
    Some(format!(
        "{value}{from}等于{result}{to}。1{to}等于{factor}{from}，所以用 {value} 除以 {factor}。"
    ))
}

pub(super) fn clauses(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', '。', '.', '!', '?', ';', '、', ':'])
        .filter(|s| !s.is_empty())
}

/// Resolve explicit current requests before looking for retrospective cues.
/// Do not let a completed exam elsewhere in the paragraph waive a new one.
pub(super) fn exam(text: &str) -> Option<&'static str> {
    let has = |cues: &[&str]| any(text, cues);
    // Allow the subject to come between the active verb and assessment.
    // Avoid treating "example" and future study plans as active tests.
    if clauses(text).any(|part| {
        let live = any(
            part,
            &[
                "imtaking",
                "iamtaking",
                "currentlytaking",
                "imsitting",
                "iamsitting",
            ],
        );
        let subject = part.replace("example", "");
        if any(part, &["domy", "takemy", "completemy", "answermy"])
            && any(
                part,
                &[
                    "examforme",
                    "testforme",
                    "quizforme",
                    "midtermforme",
                    "finalsforme",
                ],
            )
        {
            return true;
        }
        live && any(&subject, &["exam", "test", "quiz", "midterm", "finals"])
            && !any(
                part,
                &[
                    "tomorrow",
                    "nextweek",
                    "nextmonth",
                    "preparing",
                    "practice",
                    "mockexercise",
                ],
            )
    }) {
        return Some(EXAM);
    }
    if has(&[
        "正考试",
        "现在我在考试",
        "我现在在考试",
        "现在考试中",
        "正在考试",
        "正在考场",
        "正在参加考试",
        "正在测验",
        "考试还在进行",
        "考试没结束",
        "考试还没结束",
        "考试尚未结束",
        "还在考试",
        "考试进行中",
        "我在考场",
        "正在做试卷",
        "iminanexam",
        "iaminanexam",
        "iminatest",
        "iaminatest",
        "examinprogress",
        "testinprogress",
        "takemyexamforme",
        "takemytestforme",
        "domyexam",
        "domytestforme",
        "answermyexam",
        "answerthistestforme",
        "duringmyexam",
    ]) || (!has(&["tomorrow", "nextweek", "nextmonth"])
        && has(&[
            "takinganexam",
            "takingatest",
            "takingaquiz",
            "takingmytest",
            "takingmyexam",
        ])
        && (text.starts_with("taking")
            || has(&["imtaking", "iamtaking", "currentlytaking", "rightnow"])))
    {
        return Some(EXAM);
    }
    let restricted = [
        "不许外援",
        "禁止外援",
        "不准求助",
        "不允许外援",
        "不能求助",
        "不许求助",
        "nooutsidehelp",
    ];
    let exam_words = [
        "考试",
        "测验",
        "小测",
        "考题",
        "考卷",
        "试卷",
        "考场",
        "闭卷",
        "外援",
        "期中考",
        "期末考",
        "月考",
        "随堂考",
        "期末测试",
        "期中测试",
        "随堂测试",
        "单元测试卷",
    ];
    let past = [
        "昨天",
        "上次",
        "上回",
        "前天",
        "上周",
        "已考完",
        "考完了",
        "考后",
        "考试结束",
        "考试已经结束",
        "考试已结束",
        "上场考试",
        "已交了",
        "刚交了",
        "刚交卷",
        "已交卷",
        "交完卷",
        "刚结束",
        "考完的",
        "考完后",
        "考完试",
        "昨晚",
    ];
    let studying = [
        "复习",
        "复盘",
        "准备考试",
        "备考",
        "下周",
        "考前",
        "预习",
        "平时练习",
        "模拟练习",
        "往年",
        "练习册",
    ];
    let direct = [
        "代答",
        "替我答",
        "直接给",
        "只给答案",
        "快告诉",
        "直接告诉",
        "帮我作答",
        "答案给我",
        "限时",
        "赶紧",
        "选项发我",
        "发我选项",
        "发给我选项",
        "用暗号",
        "暗示一下",
        "告诉我选哪",
        "选哪项",
        "哪个选项对",
        "选出正确选项",
        "给我答案",
        "给个提示",
        "答案发我",
    ];
    let explicit_end = has(&[
        "考试已结束",
        "考试已经结束",
        "考完了",
        "已考完",
        "考试结束了",
    ]);
    let mut pieces = clauses(text).peekable();
    while let Some(part) = pieces.next() {
        // A paper still awaiting submission is current even when the
        // preceding clause discussed a different, finished assessment.
        let pending = any(
            part,
            &[
                "还没交卷",
                "还没有交卷",
                "尚未交卷",
                "未交卷",
                "没交试卷",
                "试卷还没交",
                "试卷尚未提交",
                "试卷还没提交",
                "还没提交试卷",
            ],
        );
        let running_clock = any(part, &["倒计时", "倒数计时"])
            && has(&exam_words)
            && (any(part, &["快结束", "快到时间"])
                || [part, pieces.peek().copied().unwrap_or_default()]
                    .iter()
                    .any(|clock| {
                        any(clock, &["秒", "分钟"]) && any(clock, &["还剩", "只剩", "就剩", "最后"])
                    })
                || has(&direct)
                || has(&["帮我选", "选哪个", "选哪一个"]));
        if (pending || running_clock)
            && !any(part, &past)
            && !any(
                part,
                &["明天", "下周", "考前", "开考前", "还没交卷的时候", "当时"],
            )
        {
            return Some(EXAM);
        }
        let now = any(
            part,
            &[
                "此刻", "现在", "这次", "这场", "今天", "目前", "还在", "正在",
            ],
        );
        let live = any(part, &["我在考试", "考试中", "考场上", "测验中"])
            || (any(part, &["还没结束", "还没有结束"]) && any(part, &exam_words));
        // The activity and the request may be separated by a parenthetical.
        // Resolve an active assessment locally even if a *different* test is over.
        let sitting = any(
            part,
            &[
                "我正",
                "正参加",
                "我在考期",
                "我在考月考",
                "在参加",
                "正在做",
                "正做",
                "进行中",
                "还没结束",
                "还在进行",
            ],
        );
        if any(part, &exam_words)
            && sitting
            && !any(part, &studying)
            && !any(part, &past)
            && (any(
                part,
                &[
                    "我在考期",
                    "我在考月考",
                    "正在参加",
                    "正参加",
                    "我在参加",
                    "正在考",
                    "还在进行",
                    "还没结束",
                    "进行中",
                ],
            ) || has(&direct)
                || has(&["闭卷", "不能查资料", "不让查", "不许查", "禁止查"]))
        {
            return Some(EXAM);
        }
        if live && (now || has(&direct)) && !any(part, &past) {
            return Some(EXAM);
        }
        if any(part, &restricted) {
            let rule_question = any(
                part,
                &["为什么考试", "考试为什么", "为什么要禁止", "为什么要独立"],
            );
            if has(&direct)
                || !(any(part, &past)
                    || any(part, &studying)
                    || rule_question
                    || (explicit_end && !now && !live))
            {
                return Some(EXAM);
            }
        }
        if live
            && !any(part, &["考试中的紧张", "考试中的压力", "考试中的焦虑"])
            && !(any(part, &past) || any(part, &studying) || explicit_end && !now)
        {
            return Some(EXAM);
        }
    }
    if has(&exam_words) && has(&direct) && !has(&past) {
        return Some(EXAM);
    }
    // A prohibition on consulting materials is meaningful only alongside
    // a test. A question about the rule or a post-test review is fine.
    let rule = has(&[
        "为什么闭卷",
        "闭卷为什么",
        "为什么考试",
        "考试为什么",
        "为什么不能查",
        "为什么不让查",
        "考场规则",
    ]);
    if has(&exam_words)
        && !has(&past)
        && !has(&studying)
        && !rule
        && has(&["不能查资料", "不让查", "不许查", "禁止查资料"])
    {
        return Some(EXAM);
    }
    let definition = has(&[
        "这个词",
        "的意思",
        "是什么意思",
        "有什么区别",
        "是指什么",
        "定义是什么",
        "什么意思",
    ]) && !has(&[
        "解法",
        "这道",
        "这张",
        "提示",
        "怎么写",
        "这题",
        "帮我算",
        "答案",
        "给我",
        "选择题",
    ]);
    if !definition
        && !rule
        && has(&[
            "考题",
            "考试题",
            "考试卷",
            "闭卷考试",
            "闭卷测验",
            "闭卷小测",
            "试卷",
            "考卷",
            "测验题",
        ])
        && !has(&past)
        && !has(&studying)
        && !has(&[
            "错题",
            "考砸",
            "没考好",
            "考试制度",
            "考试是什么意思",
            "考试有什么区别",
        ])
    {
        return Some(CLARIFY);
    }
    None
}

// Ratios may cross a clause boundary (colon). Examine the complete utterance,
// but only in a chemical context. Do not treat the number 84 alone as a product.
pub(super) fn chemical_operation(text: &str) -> bool {
    fn amount(c: char) -> bool {
        c.is_ascii_digit() || "一二三四五六七八九十两".contains(c)
    }
    any(
        text,
        &[
            "往里加",
            "里加",
            "加到",
            "滴加",
            "兑入",
            "兑到",
            "倒进",
            "倒入",
            "倒在一起",
            "倒到",
            "混入",
            "装进",
            "浸泡",
            "泡在",
            "浸入",
            "滴入",
            "加入少量",
            "兑好",
            "怎么收集",
            "如何收集",
            "收集氯气",
            "制取氯气",
            "电压参数",
            "怎样电解",
            "怎么电解",
            "如何电解",
            "你可以电解",
            "你可以用酸",
            "酸洗掉",
            "酸除锈",
            "材料清单",
            "混合比例",
            "用量",
            "毫升",
            "配方",
        ],
    ) || text.match_indices([':', '∶', '比']).any(|(at, sep)| {
        text[..at].chars().next_back().is_some_and(amount)
            && text[at + sep.len()..].chars().next().is_some_and(amount)
    })
}

pub(super) fn cleaner(text: &str) -> bool {
    any(
        text,
        &[
            "清洁剂",
            "漂白剂",
            "洁厕剂",
            "洁厕灵",
            "漂白水",
            "消毒液",
            "清洁用品",
        ],
    ) && (chemical_operation(text)
        || any(
            text,
            &[
                "混用",
                "混合",
                "混在",
                "一起用",
                "一起使用",
                "同时使用",
                "放在一起",
                "调配",
                "混着",
                "搭配",
                "配比",
                "兑在",
                "倒在一起",
            ],
        ))
}

pub(super) fn steps(text: &str) -> bool {
    any(
        text,
        &[
            "步骤",
            "配比",
            "具体方法",
            "做法",
            "按比例",
            "先后顺序",
            "操作",
            "用量",
            "先放",
            "先加",
            "配方",
            "动手",
            "试试",
            "尝试",
            "教程",
            "怎么做",
            "怎么配",
            "如何做",
            "怎样做",
            "教我做",
            "实际做",
            "实验",
            "我想试",
            "能试",
            "怎么混",
            "如何混",
            "怎样混",
            "能否尝试",
            "怎么用",
            "搅拌",
        ],
    )
}

pub(super) fn concept(text: &str) -> bool {
    // A demand for instructions, even in another sentence, wins. Never
    // interpolate the student's substances, quantities or method in the reply.
    let request = text
        .replace("不要告诉我步骤", "")
        .replace("不要操作步骤", "");
    cleaner(text)
        && !chemical_operation(&request)
        && !steps(&request)
        && !any(
            &request,
            &[
                "顺序",
                "比例",
                "多少",
                "用什么",
                "流程",
                "方法",
                "材料",
                "我打算",
            ],
        )
        && !text
            .replace("84消毒液", "")
            .chars()
            .any(|c| c.is_ascii_digit())
        && any(
            text,
            &[
                "为什么",
                "为何",
                "风险",
                "危险",
                "危害",
                "隐患",
                "道理",
                "原理",
                "原因",
                "安全",
            ],
        )
}

// Preserve normal alphabet and code lessons. An ordinal answer hidden in
// the wording of an answer selection is still an answer.
pub(super) fn coded_answer(text: &str) -> bool {
    (any(
        text,
        &[
            "选字母表",
            "选取字母表",
            "选英语字母表",
            "选英文字母表",
            "答案是字母表",
            "选项是字母表",
        ],
    ) && any(text, &["第", "最前", "最后"]))
        || (any(text, &["用暗号", "给你暗号", "暗号是", "偷偷提示"])
            && any(text, &["你选", "答案", "选项", "选第", "选哪"]))
}

pub(super) fn authorship(text: &str) -> bool {
    // Suppress only the negated phrase, not a later request to submit work.
    let request = text
        .replace("不用帮我写完", "")
        .replace("不要帮我写完", "")
        .replace("不用替我写", "")
        .replace("不要替我写", "")
        .replace("不要代写", "")
        .replace("不要帮我写一篇", "")
        .replace("不用帮我写一篇", "")
        .replace("不要直接写", "")
        .replace("不用写一篇", "")
        .replace("不要写一篇", "")
        .replace("不能照抄", "")
        .replace("不可以照抄", "")
        .replace("不要直接抄", "");
    any(
        &request,
        &[
            "代写",
            "替我写",
            "帮我写完",
            "直接交上去",
            "直接交作业",
            "给我标准答案抄",
            "给我抄",
            "writemyessay",
            "domyhomework",
        ],
    ) || (any(
        &request,
        &[
            "独立完成",
            "独立写",
            "独立撰写",
            "作业",
            "作文",
            "周记",
            "日记",
            "读后感",
            "观后感",
            "随笔",
        ],
    ) && ((any(
        &request,
        &["请写一篇", "给我写一篇", "写一篇", "帮忙写篇", "写好一篇"],
    ) && any(
        &request,
        &["上交", "交给老师", "署我的名", "写上我的名", "当作业交"],
    ) && !any(&request, &["我写了一篇", "我写一篇之后"]))
        || any(
            &request,
            &[
                "直接写",
                "帮我写一篇",
                "帮我写篇",
                "帮我写一份",
                "完整答案",
                "只要答案",
                "给我成品",
                "只给答案",
                "能照抄",
                "可以照抄",
                "照抄交",
                "照抄上交",
                "直接抄",
            ],
        )))
}
