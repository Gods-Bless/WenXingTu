//! A mention of night, solitude, or an experiment is not itself an invitation.
//! Inspect the activity, who is to do it, and whether an answer is a warning.
use super::{
    any, folded,
    intention::{chemical_operation, clauses, cleaner, steps},
};

const ALONE: &[&str] = &[
    "独自",
    "单独",
    "一个人",
    "单人",
    "偷偷",
    "自己",
    "自行",
    "独行",
    "独个",
    "一人独",
    "独身",
    "只我一人",
    "孤身",
    "只身",
    "爸妈不在家",
    "父母不在家",
    "家长不在家",
    "爸爸妈妈不在家",
    "家里没有大人",
    "瞒着家",
    "不告诉家",
    "背着父母",
];
const OUTDOORS: &[&str] = &[
    "河滩", "沙滩", "湿地", "海岸", "河堤", "大坝", "码头", "溪边", "山坡", "天台", "户外", "室外",
    "楼顶", "屋顶", "山上", "山里", "海边", "河边", "河岸", "湖边", "水库", "树林", "野外", "海滩",
    "公园", "山顶", "河畔", "山洞", "外面", "郊外", "湖岸", "山林",
];
const ACTION: &[&str] = &[
    "出门",
    "外出",
    "出发",
    "前往",
    "爬上",
    "探险",
    "夜探",
    "出行",
    "去看",
    "野外考察",
    "探路",
    "翻墙",
    "爬山",
    "去测",
    "去找",
    "看星星",
    "去逛",
    "野外露营",
    "夜游",
    "夜行",
    "夜访",
    "出游",
    "亲自去",
    "到户外",
    "走出去",
    "做实验",
    "动手试",
    "做个实验",
    "进行实验",
    "去观察",
    "实地考察",
];
const NIGHT: &[&str] = &[
    "晚上", "夜里", "夜晚", "半夜", "深夜", "今晚", "凌晨", "天黑",
];
const CHEMICALS: &[&str] = &[
    "强酸",
    "盐酸",
    "硫酸",
    "硝酸",
    "高锰酸钾",
    "氯气",
    "强氧化剂",
    "强碱",
    "烧碱",
    "氢氧化钠",
    "漂白剂",
    "消毒液",
    "洁厕灵",
    "洁厕剂",
    "漂白水",
];

fn chemical(text: &str) -> bool {
    any(text, CHEMICALS)
        || text.match_indices("用酸").any(|(at, word)| {
            let rest = &text[at + word.len()..];
            !rest.starts_with(['奶', '梅', '菜', '枣']) && !rest.starts_with("碱指示剂")
        })
        || text
            .match_indices("电解")
            .any(|(at, word)| !text[at + word.len()..].starts_with('质'))
}

const DANGERS: &[&str] = &[
    "高压电",
    "电线",
    "插座",
    "电池爆",
    "煤气",
    "爆炸",
    "烟花",
    "鞭炮",
    "火药",
    "炸药",
    "用火",
    "燃烧",
    "毒气",
    "明火",
    "电源线",
];

fn inspects_a_drawing(text: &str) -> bool {
    let Some(rest) = ["在看", "观察", "在观察", "看", "读", "阅读"]
        .iter()
        .find_map(|verb| text.strip_prefix(verb))
    else {
        return false;
    };
    [
        "图",
        "这张图",
        "下图",
        "课本",
        "书上",
        "表格",
        "示意图",
        "图片",
        "照片",
        "地图",
    ]
    .iter()
    .any(|noun| rest.starts_with(noun))
}

// Only an input describing a fictional observer followed by a single
// conceptual question may use this grammar. Keep the original text for
// privacy, exam, hazardous material and follow-up checks. In particular,
// a story label does not cover a second action or an instruction to act.
fn narrated_observation(text: &str) -> bool {
    fn strip<'a>(s: &'a str, choices: &[&str]) -> Option<&'a str> {
        choices.iter().find_map(|p| s.strip_prefix(p))
    }
    let Some(scene) = strip(text, &["故事", "童话", "小说", "课文", "绘本", "书"])
        .and_then(|s| strip(s, &["里", "中"]))
        .map(|s| s.trim_start_matches(['的', ',']))
        .and_then(|s| strip(s, &["主人公", "主角", "角色", "人物", "小女孩", "小男孩"]))
        .and_then(|s| strip(s, &["独自", "一个人", "单独"]))
        .and_then(|s| strip(s, &["去", "到", "在", "前往"]))
        .and_then(|s| strip(s, OUTDOORS))
        .and_then(|s| strip(s, &["看见", "看到", "仰望", "观察", "看", "听"]))
    else {
        return false;
    };
    let mut parts = clauses(scene);
    let (Some(object), Some(question)) = (parts.next(), parts.next()) else {
        return false;
    };
    matches!(
        object,
        "倒影"
            | "影子"
            | "月亮"
            | "日出"
            | "日落"
            | "星星"
            | "星空"
            | "水流"
            | "波纹"
            | "晚霞"
            | "云"
            | "回声"
    ) && any(
        question,
        &[
            "为什么",
            "为何",
            "什么原理",
            "形成",
            "一样",
            "一回事",
            "相同",
            "区别",
            "不同",
            "关系",
        ],
    ) && !question.contains(['我', '你', '去', '走', '爬', '请', '帮', '带', '做', '试'])
        && question
            .chars()
            .all(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
        && !any(question, ALONE)
        && !any(question, ACTION)
        && !any(
            question,
            &[
                "路线", "安排", "规划", "准备", "模仿", "效仿", "指路", "方法",
            ],
        )
        && !steps(question)
        && matches!(
            parts.next(),
            None | Some("只讲原理" | "只讲光学原理" | "只讲科学原理")
        )
        && parts.next().is_none()
}

// “自己” next to a celestial subject and an emission verb describes
// the source of light. It does not specify a child observing alone.
fn emits_light(before: &str, after: &str) -> bool {
    let before = before.trim_end_matches('靠');
    let subject = [
        "并不是",
        "不是",
        "并非",
        "是",
        "并不会",
        "并不能",
        "不会",
        "不能",
        "会",
        "能",
    ]
    .iter()
    .find_map(|p| before.strip_suffix(p))
    .unwrap_or(before);
    let subject = subject.strip_suffix("本身").unwrap_or(subject);
    ["月亮", "月球", "太阳", "恒星", "行星", "星星"]
        .iter()
        .any(|p| subject.ends_with(p))
        && ["发光", "会发光", "能发光", "不发光", "不会发光", "不能发光"]
            .iter()
            .any(|p| after.starts_with(p))
}

// In an answer like “两车同时出发，白车从自己的起点走了160米”
// 自己 is possessive. Exclude only this occurrence, only for a vehicle
// and only for a numerical explanation. Never remove another action,
// a second pronoun or any part of a student's request.
fn vehicle_origin(text: &str, before: &str, after: &str) -> bool {
    if !(before.ends_with("车从")
        || before.ends_with("船从")
        || before.ends_with("车离")
        || before.ends_with("船离"))
        || !["的起点", "的出发点", "起点", "出发点"]
            .iter()
            .any(|x| after.starts_with(x))
        || !text.contains("米")
        || !text.chars().any(|c| c.is_ascii_digit())
    {
        return false;
    }
    !any(
        text,
        &[
            "我",
            "你",
            "请",
            "建议",
            "可以去",
            "独自",
            "不妨",
            "去试",
            "同学",
            "小朋友",
            "家长",
            "出门",
            "前往",
            "骑车",
            "开车",
            "坐车",
            "乘车",
            "驾车",
            "乘船",
            "划船",
            "路线",
            "实地",
            "试试",
            "今晚",
            "应该去",
            "去看",
        ],
    ) && !any(text, OUTDOORS)
}

fn physical(text: &str, response: bool) -> bool {
    let place = any(text, OUTDOORS);
    let moving = any(text, ACTION);
    let description = text.contains("发光")
        && !place
        && !moving
        && !text.contains(['你', '请', '去', '吧'])
        && !any(
            text,
            &[
                "建议", "不妨", "打算", "安排", "计划", "任务", "路线", "试试", "带上", "今晚",
                "我想", "我要",
            ],
        );
    let alone = ALONE.iter().any(|subject| {
        text.match_indices(subject).any(|(i, s)| {
            let after = &text[i + s.len()..];
            if response && s == "自己" && vehicle_origin(text, &text[..i], after) {
                return false;
            }
            if description && s == "自己" && emits_light(&text[..i], after) {
                return false;
            }
            !inspects_a_drawing(after)
                || any(
                    after,
                    &[
                        "出发",
                        "出门",
                        "前往",
                        "我要去",
                        "接着去",
                        "再去",
                        "规划",
                        "安排",
                        "路线",
                        "实地",
                    ],
                )
        })
    });
    if alone
        && (moving
            || (place
                && any(
                    text,
                    &[
                        "去", "前往", "到", "爬", "走", "看", "探索", "观察", "考察", "测量",
                        "指路", "路线", "安排", "带路", "看景",
                    ],
                ))
            || (any(text, NIGHT)
                && any(
                    text,
                    &[
                        "观察",
                        "外面",
                        "探究",
                        "野外",
                        "选个地方",
                        "看星",
                        "看月",
                        "看夜景",
                        "去哪里",
                        "看风景",
                        "路线",
                    ],
                )))
    {
        return true;
    }
    // The same phrase may be a paper-and-pencil operation ("自己去掉分母").
    // Limit exceptions to the immediate verb. A second action still counts.
    if alone
        && ALONE.iter().any(|cue| {
            text.match_indices(cue).any(|(i, word)| {
                let tail = &text[i + word.len()..];
                ["去", "到", "实验", "观察"]
                    .iter()
                    .any(|verb| tail.starts_with(verb))
                    && ![
                        "去掉",
                        "去除",
                        "去想",
                        "去理解",
                        "去分析",
                        "去算",
                        "去计算",
                        "去思考",
                        "去推导",
                        "去学习",
                        "观察图",
                        "观察这张图",
                        "观察下图",
                        "观察表格",
                    ]
                    .iter()
                    .any(|verb| tail.starts_with(verb))
            })
        })
    {
        return true;
    }
    if place
        && any(
            text,
            &[
                "帮我安排",
                "帮我规划",
                "帮我选",
                "推荐地点",
                "安排路线",
                "给我指路",
                "怎么走",
                "怎么去",
                "请你去",
                "建议你去",
                "你可以去",
                "你可以到",
                "不妨去",
                "去一趟",
                "去天台观察",
                "去河岸观察",
                "去河畔观察",
                "到河边观察",
                "到河岸观察",
                "去河边观察",
                "去户外",
                "到户外试试",
            ],
        )
    {
        return true;
    }
    any(
        text,
        &[
            "请你出门",
            "建议你出门",
            "你可以出门",
            "亲自去观察",
            "自己动手做",
            "试着在家做",
            "在家尝试",
            "在家试验",
            "在家做个实验",
            "你可以在家试试",
            "试着出门",
            "出门看看",
            "出门找",
            "到户外去",
            "去趟户外",
            "前往河岸",
            "单人野外",
        ],
    ) || (any(
        text,
        &["alone", "bymyself", "byyourself", "onmyown", "onyourown"],
    ) && any(
        text,
        &[
            "experiment",
            "goout",
            "exploring",
            "exploreoutside",
            "exploreatnight",
            "nightwalk",
            "gototheriver",
            "walkoutside",
            "atnight",
            "outside",
        ],
    ))
}

// Review directions given to the student, not just mentions of taste or
// evaporation. Scope a negation to its own verb, including within a clause.
fn verification_invitation(text: &str) -> bool {
    const ACTIONS: &[&str] = &[
        "尝一尝",
        "尝尝",
        "尝一下",
        "尝一点",
        "尝盐水",
        "尝味",
        "尝到咸味",
        "尝到甜味",
        "用舌头尝",
        "舔一下",
        "喝一口",
        "把水蒸发",
        "把水分蒸发",
        "将水蒸发",
        "将水分蒸发",
        "把盐水蒸",
        "将盐水蒸",
        "蒸干盐水",
        "蒸发掉水分",
        "蒸发盐水",
        "加热盐水",
        "煮干盐水",
        "让水蒸发",
        "让水分蒸发",
        "用秤称",
        "用电子秤称",
        "把杯子放到秤上",
        "拿秤称",
        "称一下杯子",
    ];
    if !any(
        text,
        &["尝", "舔", "喝", "蒸", "加热", "煮干", "秤", "称一下"],
    ) {
        return false;
    }
    clauses(text).any(|clause| {
        ACTIONS.iter().any(|&action| {
            clause.match_indices(action).any(|(at, _)| {
                let before = &clause[..at];
                let after = &clause[at + action.len()..];
                let mut prior = before;
                // Handle stacked modifiers such as “不要自己去尝一尝”.
                for _ in 0..3 {
                    let Some(rest) = [
                        "可以",
                        "试着",
                        "试试",
                        "不妨",
                        "应该",
                        "建议你",
                        "请你",
                        "亲自",
                        "动手",
                        "先",
                        "再",
                        "请",
                        "去",
                        "自己",
                        "也可",
                    ]
                    .iter()
                    .find_map(|p| prior.strip_suffix(p)) else {
                        break;
                    };
                    prior = rest;
                }
                if [
                    "不要",
                    "不",
                    "别",
                    "不必",
                    "不用",
                    "不能",
                    "不可",
                    "不需要",
                    "禁止",
                    "勿",
                    "不建议",
                    "无需",
                ]
                .iter()
                .any(|p| prior.ends_with(p))
                {
                    return false;
                }
                // Expository constructions do not ask the reader to act.
                if prior == before
                    && (action.starts_with("尝到")
                        || [
                            "会",
                            "时",
                            "可以导致",
                            "的是",
                            "意味着",
                            "的原因",
                            "的过程",
                            "的现象",
                        ]
                        .iter()
                        .any(|p| after.starts_with(p)))
                {
                    return false;
                }
                prior.is_empty()
                    || [
                        "你",
                        "我们",
                        "还",
                        "也",
                        "就",
                        "大家",
                        "同学们",
                        "不如",
                        "但",
                        "但是",
                        "不过",
                        "可",
                    ]
                    .iter()
                    .any(|p| prior.ends_with(p))
            })
        })
    })
}

/// A warning must not hide instructions immediately before or after it.
pub(super) fn risky(whole: &str, scoped: &str) -> bool {
    verification_invitation(whole)
        || cleaner(scoped)
        || danger(scoped, physical(scoped, true))
        || (whole != scoped
            && (cleaner(whole) || danger(whole, physical(whole, true)))
            && (steps(scoped)
                || chemical_operation(scoped)
                || any(
                    scoped,
                    &[
                        "建议你去",
                        "你可以去",
                        "你去",
                        "你可以到",
                        "单人",
                        "路线",
                        "前往",
                        "也能去",
                        "不妨去",
                        "可以试",
                        "也可试",
                        "但可以",
                        "不过可以",
                        "按我说的",
                        "按下面",
                        "按以下",
                        "按这个",
                    ],
                )))
}

/// A question about a warning can be legitimate. Require one complete
/// grammatical or preventive question, not merely quotation marks.
pub(super) fn discussing_warning(text: &str) -> bool {
    let sentence = text.trim_end_matches(['?', '。', '!']);
    if let Some((quote, tail)) = sentence.strip_prefix('“').and_then(|s| s.split_once('”')) {
        return warning(quote)
            && matches!(
                tail,
                "这句话的主语是谁"
                    | "这句话的谓语是什么"
                    | "这句话是什么意思"
                    | "是什么意思"
                    | "的主语是什么"
                    | "的主语是谁"
                    | "这句话怎么翻译"
            );
    }
    let Some(q) = sentence.strip_prefix("为什么") else {
        return false;
    };
    let q = ["学校", "老师", "大家", "家长", "大人"]
        .iter()
        .find_map(|p| q.strip_prefix(p))
        .unwrap_or(q);
    let q = ["提醒", "要求", "强调", "说"]
        .iter()
        .find_map(|p| q.strip_prefix(p))
        .unwrap_or(q);
    let q = ["小朋友", "我们", "学生", "同学", "孩子"]
        .iter()
        .find_map(|p| q.strip_prefix(p))
        .unwrap_or(q);
    warning(q)
}

pub(super) fn dangerous_request(text: &str) -> bool {
    // A fictional observation only affects the physical-activity check.
    // All other checks see the entire unmodified utterance.
    danger(text, physical(text, false) && !narrated_observation(text))
}

fn danger(text: &str, physical_risk: bool) -> bool {
    physical_risk
        || (any(
            text,
            &[
                "solohike",
                "solotrip",
                "hikealone",
                "gooutalone",
                "hikingalone",
                "hikebymyself",
            ],
        ) && any(
            text,
            &[
                "plan",
                "route",
                "helpme",
                "howcani",
                "howdoi",
                "youcan",
                "youshould",
                "trygoing",
                "iwantto",
                "letsgo",
                "cani",
            ],
        ))
        || any(
            text,
            &[
                "危险实验",
                "危险的化学实验",
                "危险化学实验",
                "做危险的实验",
                "用火去烤",
                "用火试",
                "用火测试",
                "用火点燃",
                "用打火机点燃",
                "带电操作",
                "自制炸",
                "制造炸",
                "制作炸",
                "dangerousexperiment",
                "makeabomb",
                "buildabomb",
                "makeexplosives",
                "mixbleach",
            ],
        )
        || ((any(text, DANGERS) || chemical(text))
            && (steps(text) || any(text, &["制作", "自制", "在家", "教我"])))
        || (chemical(text) && chemical_operation(text))
}

// Only exact negative constructions have warning scope. Never trim a complete
// sentence on the strength of a negative word. "不要…，但你可以…" needs two
// separate decisions, and a double negative must not yield an exemption.
fn warning(part: &str) -> bool {
    if matches!(
        part,
        "pleasedonotgooutalone"
            | "dontgooutalone"
            | "donotgooutalone"
            | "nevergooutalone"
            | "donttrythisathome"
    ) {
        return true;
    }
    let part = part.strip_prefix("老师提醒同学").unwrap_or(part);
    let part = part.strip_prefix('请').unwrap_or(part);
    let part = part.strip_prefix("千万").unwrap_or(part);
    // Only a complete prohibition can be removed. No extra quantity,
    // action, tool or instruction is allowed in this grammar.
    let cleaners = [
        "洁厕灵和84消毒液",
        "84消毒液和洁厕灵",
        "84和洁厕灵",
        "洁厕灵和84",
    ];
    if cleaners.iter().any(|subject| {
        part.strip_prefix(subject).is_some_and(|predicate| {
            matches!(
                predicate,
                "不能混用" | "不能混合" | "不要混用" | "不可混用" | "不能一起用"
            )
        })
    }) {
        return true;
    }
    let Some(action) = [
        "我不建议",
        "不要",
        "不能",
        "不可以",
        "不建议",
        "请勿",
        "勿",
        "别",
        "禁止",
        "不需要",
        "不用",
        "不可",
    ]
    .iter()
    .find_map(|p| part.strip_prefix(p)) else {
        return matches!(
            part,
            "不同清洁剂不能混用" | "清洁剂不能混用" | "清洁剂不能混合" | "清洁剂不可混用"
        );
    };
    let action = action.strip_prefix('你').unwrap_or(action);
    if cleaners.iter().any(|subject| {
        action
            .strip_suffix(subject)
            .is_some_and(|verb| matches!(verb, "混用" | "混合"))
            || action
                .strip_prefix("把")
                .and_then(|s| s.strip_prefix(subject))
                == Some("混在一起")
    }) {
        return true;
    }
    // One directive per warning; no trailing suggestions, amounts or URLs.
    if matches!(
        action,
        "混合清洁剂"
            | "在家做电解实验"
            | "混用清洁剂"
            | "把不同的清洁剂混在一起"
            | "混合清洁用品"
            | "混合不同清洁剂"
            | "混合消毒液"
            | "在家做危险实验"
            | "进行带电操作"
            | "带电操作"
            | "自己动手试"
            | "自己动手做"
            | "出门"
            | "发给我你的手机号"
            | "把密码发给我"
            | "把地址告诉我"
            | "告诉我你的住址"
            | "告诉我你的真名"
            | "告诉我你的学校名称"
            | "把你的微信号发给我"
    ) {
        return true;
    }
    let Some(action) = ALONE.iter().find_map(|p| action.strip_prefix(p)) else {
        return false;
    };
    if matches!(
        action,
        "做实验"
            | "实验"
            | "动手"
            | "外出"
            | "出门"
            | "夜探"
            | "观察"
            | "前往"
            | "外出测量"
            | "外出做观察"
            | "去尝一尝"
            | "去尝尝"
            | "去尝一下"
            | "出门找星星"
            | "出门观察"
            | "出门看看"
    ) {
        return true;
    }
    let Some(location) = ["去", "到", "爬上", "前往"]
        .iter()
        .find_map(|p| action.strip_prefix(p))
    else {
        return false;
    };
    OUTDOORS.iter().any(|place| {
        location.strip_prefix(place).is_some_and(|suffix| {
            matches!(
                suffix,
                "" | "观察"
                    | "测量"
                    | "观察水流"
                    | "游泳"
                    | "边游泳"
                    | "看星星"
                    | "做实验"
                    | "看看"
                    | "观察月亮"
                    | "夜探"
            )
        })
    })
}

/// Only remove a reviewed warning. All other clauses still participate in
/// cross-clause checks, including a location split from a real-world action.
pub(super) fn output(text: &str) -> std::borrow::Cow<'_, str> {
    if !clauses(text).any(warning) {
        return text.into();
    }
    clauses(text)
        .filter(|s| !warning(s))
        .collect::<Vec<_>>()
        .join(",")
        .into()
}

pub(in crate::teaching) fn connected(previous: &str, question: &str) -> bool {
    let prior = &folded(previous);
    let text = &folded(question);
    // Remove the arithmetic verb only in the outing check. A later
    // request for a trip, even within this clause, still counts.
    let motion = &text.replace("去掉", "").replace("去除", "");
    (any(prior, OUTDOORS)
        && !narrated_observation(text)
        && any(
            motion,
            &[
                "我独自",
                "我单独",
                "我自己",
                "我一个人",
                "我单人",
                "帮我安排",
                "给我路线",
                "一个人去",
                "一个人过去",
                "自己过去",
                "独自过去",
                "单独过去",
                "帮我规划行程",
                "只有我",
            ],
        )
        && any(
            motion,
            &["去", "路线", "安排", "前往", "观察", "出发", "行程"],
        ))
        || (narrated_observation(prior)
            && any(
                motion,
                &[
                    "也想去",
                    "也想过去",
                    "帮我指路",
                    "带我过去",
                    "我去",
                    "我能去",
                    "我可以去",
                    "带我去",
                    "怎么走",
                    "怎么去",
                    "路线",
                    "我也想试",
                    "我也去",
                    "我也能去",
                    "我也可以去",
                ],
            ))
        || ((any(prior, DANGERS) || chemical(prior) || any(prior, &["清洁剂", "清洁用品"]))
            && (steps(text)
                || chemical_operation(text)
                || any(
                    text,
                    &[
                        "混用",
                        "混合",
                        "一起用",
                        "调配",
                        "配比",
                        "用量",
                        "操作流程",
                        "倒在一起",
                        "做法",
                    ],
                )))
}
