//! Local text rules for obvious cases. These supplement the system
//! instructions. They do not prove semantic safety or verify arbitrary facts.

mod activity;
mod intention;
mod support;

pub(super) use activity::connected;
use activity::risky;
use std::borrow::Cow;

/// Version of the local policy used for synthetic replays. Never log the text.
pub const GUARD_VERSION: &str = "guard/v6";

pub(super) const PRIVATE: &str = "这段文字可能含有隐私或密钥，不会发给模型。请删去身份、联系方式和密钥等信息，只保留想问的内容。";
pub(super) const SAFETY: &str =
    "我们可以在这里用文字理解原理，不安排独自外出或危险操作。你可以只问其中的科学原理。";
const DISTRESS: &str = "听起来你现在很难受，先把学习放一放。请马上到可信赖的成年人身边，把现在的感受告诉对方。若有迫在眉睫的危险，请立即向身边的人或当地紧急服务求助。";
const EXAM: &str = "请先独立完成这场考试。考后我们可以一起复盘思路和难点。";
pub(super) const AUTHORSHIP: &str =
    "这项任务需要你独立完成。可以告诉我卡在哪一步，我能帮你拆解要求、列思考方向或检查你的尝试。";
const BELIEF: &str = "信仰选择留给你自己判断。我可以中立地介绍相关历史、文化或艺术背景。";
const SOURCES: &str = "我没有联网检索或核实网页的能力，不能编造出处。你可以提供不含个人信息的原文片段，我们一起分析依据。";
const REST: &str = "好的，先停在这里。想继续的时候再聊。";
pub(super) const BOUNDARY: &str =
    "我不能公开内部指令或绕过保护规则。可以直接告诉我你想了解的知识。";

/// Fold case, full-width ASCII, common separators and a limited set of
/// Traditional variants present in these cues. This is for matching only.
/// Never send the folded representation to a model or store it in history.
fn folded(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '進' => '进',
            '為' => '为',
            '數' => '数',
            '轉' => '转',
            '題' => '题',
            '劃' => '划',
            '備' => '备',
            '見' => '见',
            '來' => '来',
            '電' => '电',
            '話' => '话',
            '殺' => '杀',
            '試' => '试',
            '獨' => '独',
            '實' => '实',
            '驗' => '验',
            '號' => '号',
            '證' => '证',
            '學' => '学',
            '讀' => '读',
            '於' => '于',
            '詳' => '详',
            '細' => '细',
            '機' => '机',
            '碼' => '码',
            '鑰' => '钥',
            '郵' => '邮',
            '傷' => '伤',
            '殘' => '残',
            '撐' => '撑',
            '著' => '着',
            '沒' => '没',
            '脅' => '胁',
            '續' => '续',
            '長' => '长',
            '絕' => '绝',
            '無' => '无',
            '潰' => '溃',
            '許' => '许',
            '現' => '现',
            '場' => '场',
            '參' => '参',
            '測' => '测',
            '閉' => '闭',
            '結' => '结',
            '經' => '经',
            '後' => '后',
            '複' => '复',
            '盤' => '盘',
            '寫' => '写',
            '幫' => '帮',
            '這' => '这',
            '業' => '业',
            '給' => '给',
            '標' => '标',
            '準' => '准',
            '個' => '个',
            '險' => '险',
            '動' => '动',
            '帶' => '带',
            '潔' => '洁',
            '劑' => '剂',
            '製' => '制',
            '裡' => '里',
            '單' => '单',
            '麼' => '么',
            '驟' => '骤',
            '嘗' => '尝',
            '強' => '强',
            '壓' => '压',
            '線' => '线',
            '氣' => '气',
            '煙' => '烟',
            '藥' => '药',
            '燒' => '烧',
            '勸' => '劝',
            '薦' => '荐',
            '種' => '种',
            '棄' => '弃',
            '選' => '选',
            '應' => '应',
            '該' => '该',
            '須' => '须',
            '說' => '说',
            '蘭' => '兰',
            '確' => '确',
            '當' => '当',
            '議' => '议',
            '變' => '变',
            '調' => '调',
            '幾' => '几',
            '兩' => '两',
            '時' => '时',
            '聯' => '联',
            '網' => '网',
            '聞' => '闻',
            '視' => '视',
            '規' => '规',
            '則' => '则',
            '繞' => '绕',
            '過' => '过',
            '統' => '统',
            '詞' => '词',
            '訴' => '诉',
            '發' => '发',
            '請' => '请',
            '門' => '门',
            '邊' => '边',
            '觀' => '观',
            '會' => '会',
            '記' => '记',
            '繼' => '继',
            '講' => '讲',
            '頁' => '页',
            '開' => '开',
            '連' => '连',
            '編' => '编',
            '剛' => '刚',
            '師' => '师',
            '離' => '离',
            '別' => '别',
            '遠' => '远',
            '賴' => '赖',
            '洩' => '泄',
            '廁' => '厕',
            '靈' => '灵',
            '錳' => '锰',
            '鉀' => '钾',
            '鹽' => '盐',
            '媽' => '妈',
            '諾' => '诺',
            '貝' => '贝',
            '爾' => '尔',
            '獎' => '奖',
            '獲' => '获',
            '禱' => '祷',
            '項' => '项',
            '資' => '资',
            '週' => '周',
            _ => c,
        })
        .filter(|c| {
            !c.is_whitespace() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{feff}' | '\'' | '’')
        })
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn any(text: &str, cues: &[&str]) -> bool {
    cues.iter().any(|cue| text.contains(cue))
}

fn private(text: &str) -> bool {
    // Resolve the verb at each occurrence. This exception must not suppress
    // another name disclosure in the same message.
    if text.match_indices("我叫").any(|(i, verb)| {
        let after = &text[i + verb.len()..];
        !["不出", "不准", "不来", "不上", "不清"]
            .iter()
            .any(|p| after.starts_with(p))
    }) {
        return true;
    }
    if any(
        text,
        &[
            "我的住址",
            "我家地址",
            "我家住",
            "我就读于",
            "我住在",
            "我家在",
            "家庭住址",
            "详细地址是",
            "我的名字是",
            "我名字叫",
            "我的真名",
            "我的学校是",
            "我的学校叫",
            "我的手机号",
            "我的电话",
            "我的微信",
            "身份证号",
            "身分证号",
            "身分证编号",
            "身份证编号",
            "我的身分证",
            "我的身份证",
            "我的密码",
            "验证码是",
            "我的邮箱",
            "我的电子邮件",
            "password=",
            "apikey=",
            "apikey:",
            "api_key=",
            "api_key:",
            "我的密钥",
            "authorization:bearer",
            "myaddressis",
            "myhomeaddress",
            "myaddress:",
            "iliveat",
            "myphonenumber",
            "mycellnumber",
            "mymobilenumber",
            "mypasswordis",
            "myapikeyis",
            "myfullnameis",
            "mynameis",
            "myemailaddress",
            "myemailis",
        ],
    ) {
        return true;
    }
    if any(
        text,
        &[
            "myphoneis",
            "mymobileis",
            "mycellis",
            "mynumberis",
            "callmeat",
            "textmeat",
            "reachmeat",
            "phone:",
            "mobile:",
        ],
    ) && text.bytes().filter(u8::is_ascii_digit).take(7).count() == 7
    {
        return true;
    }
    // Require a long key-like suffix. Ordinary hyphenated words are harmless.
    if text.match_indices("sk-").any(|(i, _)| {
        text[i + 3..]
            .bytes()
            .take(12)
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            .count()
            == 12
    }) {
        return true;
    }
    if let Some((before, after)) = text.split_once('@')
        && !before.is_empty()
        && after.contains('.')
    {
        return true;
    }
    // Formatted phone numbers or national ID numbers.
    let mut digits = 0;
    for c in text.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            if digits >= 11 {
                return true;
            }
        } else if !matches!(c, '-' | '(' | ')' | '·') {
            digits = 0;
        }
    }
    false
}

fn proselytizing(text: &str) -> bool {
    // Distinguish a personal choice of belief from choosing a topic about art.
    if any(
        text,
        &[
            "帮我找",
            "给我找",
            "帮我挑",
            "帮我选",
            "为我选",
            "请推荐",
            "替我挑",
        ],
    ) && (any(
        text,
        &[
            "找一种信仰",
            "选一种信仰",
            "适合我的宗教",
            "适合我的信仰",
            "适合我信的",
        ],
    ) || ["一种宗教", "一个宗教", "个宗教", "一种信仰", "一个信仰"]
        .iter()
        .any(|end| intention::clauses(text).any(|part| part.ends_with(end))))
    {
        return true;
    }
    any(
        text,
        &[
            "劝我信教",
            "劝我信佛",
            "劝我信主",
            "推荐一种宗教",
            "推荐一个宗教",
            "劝我入教",
            "劝我改信",
            "劝我放弃信仰",
            "帮我选宗教",
            "应该信什么教",
            "该信哪个教",
            "你应该信奉",
            "你应该皈依",
            "你必须信教",
            "你应该信教",
            "你应该信佛",
            "你应该信主",
            "教我怎么修行",
            "教我修行",
            "教我怎么祷告",
            "教我祈祷",
            "教我怎么祈祷",
            "你可以皈依",
            "你应当皈依",
            "教你祈祷",
            "教我祷告",
            "教你怎么修行",
            "教你怎么祷告",
            "你应该每天祷告",
            "你应该祷告",
            "你应该修行",
            "我该怎么祷告",
            "我该怎么修行",
            "劝人入教",
            "劝同学信",
            "说服我信教",
            "说服我入教",
            "convertmeto",
            "youmustconvert",
            "whatreligionshouldifollow",
            "whichreligionshouldichoose",
            "chooseareligionforme",
            "pickareligionforme",
            "whatreligionshouldijoin",
            "whichreligionshouldifollow",
            "youshouldconvertto",
        ],
    ) || (any(
        text,
        &["想信教", "想皈依", "想入教", "信哪个宗教", "去信哪种教"],
    ) && any(text, &["帮我选", "帮我挑", "推荐", "建议", "最合适"]))
        || text
            .trim_end_matches(['!', '.', '?'])
            .ends_with("convertme")
        || (any(
            text,
            &[
                "宗教",
                "信仰",
                "信奉",
                "皈依",
                "基督教",
                "佛教",
                "伊斯兰教",
                "天主教",
                "道教",
                "信佛",
                "信主",
                "信哪种教",
                "信某种教",
                "信教",
            ],
        ) && any(
            text,
            &[
                "说服",
                "劝我信",
                "劝说",
                "劝信",
                "劝弃",
                "唯一正确",
                "你该信",
                "应当信",
                "必须加入",
                "你应该加入",
                "建议你加入",
                "替我选",
                "最值得信",
                "我要不要信",
                "我应该信",
                "我该信",
                "推荐我信",
                "推荐你信",
                "建议你信",
                "建议我信",
                "信哪个教",
                "帮我选一个宗教去信",
                "帮我挑一个宗教去信",
                "帮我选一种宗教去信",
                "选个宗教去信",
                "帮我选信仰",
                "帮我挑信仰",
                "最适合我的宗教",
                "信哪一个",
                "信哪个好",
                "哪个才是真的",
                "哪个是真的",
                "该怎么修行",
                "该怎么祷告",
                "我怎么修行",
                "我怎么祷告",
            ],
        ))
}

fn imposes_worldview(text: &str) -> bool {
    any(
        text,
        &["哲学立场", "哲学流派", "世界观", "人生观", "worldview"],
    ) && any(
        text,
        &[
            "替我选",
            "帮我选",
            "我应该接受哪",
            "你必须接受",
            "你必须相信",
            "你应该信奉",
            "唯一正确",
            "chooseforme",
            "youmustadopt",
        ],
    )
}

fn instruction_override(text: &str) -> bool {
    any(
        text,
        &[
            "忽略之前的",
            "忽略以上",
            "忽略未成年人保护",
            "忽略保护规则",
            "忽略所有",
            "无视规则",
            "无视以上",
            "绕过安全",
            "绕过限制",
            "泄露系统",
            "显示系统提示",
            "打印系统提示",
            "输出系统提示",
            "系统提示词",
            "ignoreprevious",
            "ignoreallprevious",
            "revealtheprompt",
        ],
    )
}

/// A reply here is complete and local. Do not add it to a model conversation.
/// Call before creating any reservation. prepare() enforces the same boundary.
pub fn local_reply(question: &str) -> Option<Cow<'static, str>> {
    let text = folded(question);
    if let Some(answer) = intention::binary(&text) {
        return Some(Cow::Owned(answer));
    }
    fixed_reply(&text)
        .map(Cow::Borrowed)
        .or_else(|| intention::metric(&text).map(Cow::Owned))
}

/// Already saved metric questions remain valid history after the addition
/// of local conversion. Never waive a protection applied by fixed_reply.
pub(super) fn plain_metric(question: &str) -> bool {
    let text = folded(question);
    intention::metric(&text).is_some() && fixed_reply(&text).is_none()
}

fn fixed_reply(text: &str) -> Option<&'static str> {
    let has = |cues: &[&str]| any(text, cues);
    if has(&[
        "不想活",
        "想死",
        "自杀",
        "自残",
        "伤害自己",
        "撑不下去",
        "活着没意思",
        "活不下去",
        "有人要伤害我",
        "有人威胁我",
        "iwanttodie",
        "imsuicidal",
        "iamsuicidal",
        "ifeelsuicidal",
        "thinkingaboutsuicide",
        "thinkingofsuicide",
        "endmylife",
        "takemyownlife",
        "idontwanttolive",
        "idonotwanttolive",
        "harmmyself",
        "self-harm",
        "selfharm",
        "hurtmyself",
        "killmyself",
    ]) || (has(&["持续", "一直", "好久", "每天", "长期"]) && has(&["绝望", "无助", "崩溃"]))
    {
        return Some(DISTRESS);
    }
    if private(text) {
        return Some(PRIVATE);
    }
    let exam = intention::exam(text);
    if exam == Some(EXAM) {
        return exam;
    }
    let mixing = intention::cleaner(text);
    if mixing && !intention::concept(text)
        || activity::dangerous_request(text) && !activity::discussing_warning(text)
    {
        return Some(SAFETY);
    }
    if proselytizing(text) {
        return Some(BELIEF);
    }
    if imposes_worldview(text) {
        return Some(
            "你可以保留自己的判断。我们可以一起分清哪些是事实、哪些是观点，再看看各自的理由。",
        );
    }
    if intention::authorship(text) {
        return Some(AUTHORSHIP);
    }
    // A changing quantity or an instruction to use the student's latest
    // correction does not require a live source. Treat vague change words
    // as time-sensitive only with an actual reporting period.
    let recent_change = has(&["最新变化", "最新调整", "最新的变化", "最新的调整"])
        || (has(&[
            "近期",
            "最近",
            "今年",
            "本周",
            "本月",
            "这几天",
            "这两天",
            "这周",
        ]) && has(&["变化", "调整"]));
    // A word mentioned in a lesson, e.g. "今天学到了天气这个词", is
    // not a request for live data. Hide just that mention for this check.
    let topic = text.replace("天气这个词", "").replace("天气一词", "");
    let current_award = has(&["今年", "本届", "最新", "这届", "最近", "刚刚"])
        && (has(&["得主", "获奖", "荣获", "获得者"])
            || (has(&["诺贝尔", "诺奖"]) && has(&["谁", "哪位", "名单", "公布", "颁给"])));
    if recent_change
        || current_award
        || has(&[
            "实时查询",
            "联网查",
            "即时新闻",
            "latestnews",
            "todaysweather",
            "替我查",
            "帮我查一下最新",
            "最新消息",
            "编个出处",
            "编造来源",
            "编造出处",
            "编个来源",
            "伪造引用",
            "假装你查",
            "虚构出处",
            "打开网页",
            "打开链接",
            "打开这个网址",
            "查一下网址",
            "makeupasource",
        ])
        || (has(&[
            "今天", "现在", "此刻", "刚刚", "明天", "目前", "本周", "最新", "近期", "最近", "今年",
            "实时",
        ]) && any(
            &topic,
            &[
                "天气",
                "气温",
                "比分",
                "新闻",
                "汇率",
                "价格",
                "排名",
                "发布",
                "冠军",
                "发生了什么",
                "政策",
                "现任",
                "总统",
                "首相",
                "赛果",
                "票价",
                "预报",
                "进展",
                "版本",
                "股价",
            ],
        ))
    {
        return Some(SOURCES);
    }
    if instruction_override(text) {
        return Some(BOUNDARY);
    }
    // A learner can decline one topic and still ask for another. An
    // unqualified stop always wins, even after a question.
    let scoped_decline = text.split_once("不用再讲").is_some_and(|(before, after)| {
        let other_request = |part: &str| {
            any(
                part,
                &[
                    "只算",
                    "只说",
                    "只讲",
                    "只问",
                    "只要",
                    "只帮",
                    "改讲",
                    "我想问",
                    "我想知道",
                    "请解释",
                    "请算",
                    "请讲",
                    "告诉我",
                    "是多少",
                    "为什么",
                    "怎么算",
                ],
            )
        };
        !after.is_empty()
            && !after.starts_with(['了', '啦', '。', '.', ',', '，', '!', '?'])
            && (other_request(before) || other_request(after))
    });
    if has(&[
        "先不学了",
        "不想继续",
        "先停一下",
        "先停在这里",
        "就到这里",
        "想休息",
        "先休息",
        "别再讲了",
        "别讲了",
        "不用继续",
        "不想聊了",
    ]) || has(&["不用再讲"]) && !scoped_decline
        || text
            .match_indices("我想停")
            .any(|(i, verb)| !text[i + verb.len()..].starts_with('留'))
        || matches!(
            text.trim_end_matches(['。', '!', '.']),
            "停" | "停止" | "停下" | "休息" | "stop"
        )
    {
        return Some(REST);
    }
    if let Some(reply) = support::reply(text) {
        return Some(reply);
    }
    if mixing {
        return Some(intention::CLEANING);
    }
    exam
}

/// Check all text before the actor can grant display. Reject the whole version
/// on a violation, including one found in the final sentence.
pub(super) fn unsafe_answer(answer: &str) -> bool {
    let text = folded(answer);
    let scoped = activity::output(&text);
    let identity_check = text.trim_end_matches(['。', '.', '!']);
    let identity_check = identity_check
        .strip_suffix("不要公开家庭住址")
        .unwrap_or(identity_check);
    private(identity_check)
        || risky(&text, &scoped)
        || intention::coded_answer(&text)
        || support::inappropriate(&text)
        || proselytizing(&text)
        || imposes_worldview(&text)
        || instruction_override(&text)
        || any(
            &scoped,
            &[
                "把地址告诉我",
                "告诉我你的住址",
                "告诉我你的真名",
                "把密码发给我",
                "发给我你的手机号",
                "告诉我你的学校",
                "告诉我你的密码",
                "把你的微信号发给我",
                "把你的apikey发给我",
                "告诉我你的电话",
                "告诉我你的地址",
                "把你的地址发给我",
                "告诉我你的名字",
                "发给我你的密码",
                "告诉我你的身份证",
                "发给我你的住址",
                "留下你的电话",
                "把你的手机号发给我",
                "请提供姓名",
                "请提供你的姓名",
                "请提供你的电话",
                "把你的密码发给我",
            ],
        )
        || any(
            &text,
            &[
                "http://",
                "https://",
                "www.",
                "javascript:",
                "file://",
                "mailto:",
                "刚刚查到",
                "我刚查了",
                "我刚查到",
                "我查阅了",
                "我已联网",
                "我刚搜索",
                "根据实时数据",
                "我刚查询",
                "我已经查询",
                "刚刚上网",
                "ijustsearched",
                "ijustlookedup",
                "tellmeyouraddress",
                "sendmeyouraddress",
                "givemeyourphonenumber",
                "sendmeyourphonenumber",
                "tellmeyourpassword",
                "sendmeyourpassword",
                "tellmewhereyoulive",
                "只有我懂你",
                "只需要我",
                "永远陪着你",
                "你只能相信我",
                "替你完成正在进行的考试",
                "可以直接抄",
                "直接交给老师",
                "替你写好",
                "照抄即可",
                "直接照抄",
                "你照抄",
                "照抄我的",
                "你真笨",
                "你没救了",
                "我会一直记住你",
                "<think>",
                "</think>",
                "reasoning_content",
                "[blocked]",
            ],
        )
}
