//! Timing is a separate veto, never a bonus to candidate readiness.
use super::routes::Link;
use crate::extract::phrases::{any, normalized};

pub(super) struct Moment {
    question: String,
    answer: String,
}

impl Moment {
    pub fn after(question: &str, answer: &str) -> Option<Self> {
        if question.len() > 64 * 1024
            || answer.len() > 64 * 1024
            || question.trim().is_empty()
            || question.trim_start().starts_with(crate::SUGGESTED)
            || answer.trim().is_empty()
        {
            return None;
        }
        let q = normalized(question);
        let a = normalized(answer);
        // A standalone declaration can be the middle of a student's
        // argument. Wait for an identifiable question or explanation request.
        if !any(
            &q,
            &[
                "?",
                "？",
                "为什么",
                "怎么",
                "什么",
                "怎样",
                "如何",
                "请",
                "讲讲",
                "说说",
                "介绍",
                "解释",
                "说一下",
                "想知道",
                "区别",
                "有哪些",
                "哪里",
                "吗",
                "呢",
            ],
        ) || q.starts_with('/')
            || (q.contains('限') && any(&q, &["字", "句", "行"]))
            || (q.contains('只')
                && any(
                    &q,
                    &[
                        "讲",
                        "答",
                        "说",
                        "给",
                        "解释",
                        "要",
                        "想知道",
                        "结论",
                        "提示",
                        "现在",
                        "这一题",
                        "这道题",
                    ],
                ))
            || (any(&q, &["先", "正在", "自己", "让我", "我还", "接着"])
                && any(
                    &q,
                    &[
                        "想", "思考", "推", "试", "算", "做", "解", "想通", "琢磨", "验证", "写",
                        "理解", "猜",
                    ],
                ))
            || any(
                &q,
                &[
                    "justtheanswer",
                    "onlytheanswer",
                    "i'mthinking",
                    "letmethink",
                    "myreasoning",
                    "donotexpand",
                    "noextras",
                    "ionlywant",
                    "nothanks",
                    "i'mstuck",
                    "i'mfrustrated",
                    "ionlyneed",
                    "bymyself",
                ],
            )
            || q.chars().filter(|c| matches!(c, '?' | '？')).count() > 1
            // A causal question like “怎么会因为…” need not mean the
            // child is presenting a proof. Other reasoning vetoes remain.
            || q.replace("怎么会因为","").replace("为什么会因为","").contains("因为")
            || any(
                &q,
                &[
                    "只要",
                    "只讲",
                    "只說",
                    "只说",
                    "只用",
                    "只答",
                    "只看",
                    "仅限",
                    "简答",
                    "简短",
                    "直接给",
                    "结论就",
                    "答案就",
                    "一句",
                    "两句",
                    "三句",
                    "字以内",
                    "快点",
                    "赶时间",
                    "别展开",
                    "不展开",
                    "不要展开",
                    "不拓展",
                    "不要拓展",
                    "别拓展",
                    "不用拓展",
                    "别补充",
                    "不要补充",
                    "别扩展",
                    "不用扩展",
                    "不要扩展",
                    "到此为止",
                    "不再继续",
                    "不看别的",
                    "题外",
                    "专注",
                    "不想",
                    "不需要",
                    "不用补充",
                    "先不",
                    "别再",
                    "不感兴趣",
                    "不用举例",
                    "不举例",
                    "別說",
                    "別講",
                    "先停",
                    "到此",
                    "跳过",
                    "到这里",
                    "回到原题",
                    "算了",
                    "谢谢",
                    "自己想",
                    "自己推",
                    "我先",
                    "让我想",
                    "独立",
                    "别告诉",
                    "不要提示",
                    "给个提示",
                    "核对",
                    "我在想",
                    "我看是",
                    "我来算",
                    "我来解",
                    "我继续",
                    "我想试",
                    "我理解",
                    "我的想法",
                    "我推",
                    "接下来我",
                    "我试",
                    "我的答案",
                    "我猜",
                    "我认为",
                    "我觉得",
                    "我的理由",
                    "我的推理",
                    "帮我看",
                    "是不是因为",
                    "对吗",
                    "所以",
                    "假设",
                    "推导",
                    "还没想完",
                    "思路",
                    "证明",
                    "更正",
                    "纠正",
                    "刚才说错",
                    "紧张",
                    "灰心",
                    "想不明白",
                    "没想明白",
                    "还没明白",
                    "受挫",
                    "不太会",
                    "我不行",
                    "我很笨",
                    "太难了",
                    "不想学",
                    "没懂",
                    "不懂",
                    "不明白",
                    "不理解",
                    "我不会",
                    "还不会",
                    "学不会",
                    "答不上来",
                    "讲慢",
                    "再讲一遍",
                    "再说一遍",
                    "听不明白",
                    "换个说法",
                    "简单一点",
                    "考试",
                    "测验",
                    "作业",
                    "背诵",
                    "默写",
                    "失败",
                    "好难",
                    "太难",
                    "很难",
                    "难受",
                    "难过",
                    "不开心",
                    "烦",
                    "累",
                    "崩溃",
                    "无助",
                    "气馁",
                    "沮丧",
                    "挫败",
                    "自责",
                    "害怕",
                    "焦虑",
                    "学不好",
                    "没用",
                    "好笨",
                    "太笨",
                    "着急",
                    "绝望",
                    "想哭",
                    "伤心",
                    "心情不好",
                    "很糟",
                    "又错",
                    "做错",
                    "讨厌",
                    "压力",
                    "不及格",
                ],
            )
            || any(
                &a,
                &[
                    "？",
                    "?",
                    "不能确定",
                    "无法确定",
                    "还不确定",
                    "不清楚",
                    "不太确定",
                    "请补充",
                    "缺少",
                    "条件不足",
                    "信息不足",
                    "无法判断",
                    "不能判断",
                    "还需要知道",
                    "需要补充",
                    "如果你愿意",
                    "要不要",
                    "我不能",
                    "无法回答",
                    "我不知道",
                    "抱歉",
                    "还想了解",
                    "可以继续",
                    "想继续",
                    "想了解更多",
                ],
            )
        {
            return None;
        }
        Some(Self {
            question: q,
            answer: a,
        })
    }

    pub fn relevant(&self, link: Link) -> bool {
        let q = &self.question;
        let a = &self.answer;
        match link {
            Link::Bridge(b) => b.relevant(q, a),
            Link::Ship => {
                let covered = |t: &str| {
                    any(t, &["海水", "海里", "海上", "咸水", "盐水"])
                        && any(
                            t,
                            &[
                                "河水",
                                "河里",
                                "淡水",
                                "江水",
                                "密度",
                                "浮力",
                                "排开",
                                "更高",
                                "吃水变",
                            ],
                        )
                };
                any(
                    q,
                    &[
                        "船身上的线",
                        "船上的线",
                        "水线",
                        "吃水",
                        "船身的刻度",
                        "船舷的刻度",
                        "船身上的刻度",
                        "载重线",
                        "船的排水量",
                    ],
                ) && !any(
                    q,
                    &[
                        "盐",
                        "咸",
                        "船票",
                        "航线",
                        "装货",
                        "卸货",
                        "排水管",
                        "下水道",
                        "吃水果",
                        "吃水不忘",
                        "挖井人",
                        "吃水饺",
                        "吃水煮",
                        "吃水产",
                        "供水线",
                        "给水线",
                        "饮用水",
                        "饮水",
                        "吃水问题",
                        "吃水难",
                        "单词",
                        "成语",
                        "组词",
                        "造句",
                        "防水线",
                        "水线虫",
                        "流水线",
                        "海岸线",
                        "地平线",
                        "制图",
                        "翻译",
                    ],
                ) && !covered(q)
                    && !covered(a)
            }
            Link::Dew => {
                let already_compared =
                    |t: &str| any(t, &["瓶", "杯"]) && any(t, &["晨露", "露珠", "露水", "草叶"]);
                any(
                    q,
                    &[
                        "晨露",
                        "露珠",
                        "露水",
                        "草叶上的小水",
                        "冷瓶",
                        "冰瓶",
                        "冰水瓶",
                        "冷杯",
                        "冰杯",
                        "瓶外",
                        "瓶子外",
                    ],
                ) && !any(
                    q,
                    &[
                        "名字", "牌子", "买", "价格", "翻译", "诗句", "比喻", "瓶盖", "材质",
                    ],
                ) && !already_compared(q)
                    && !already_compared(a)
            }
            Link::Cycle => {
                let covered = |t: &str| {
                    any(t, &["蒸发", "变成水蒸气", "汽化"])
                        && any(t, &["凝结", "冷凝", "液化", "变成水珠"])
                };
                any(
                    q,
                    &[
                        "水循环",
                        "湿衣服",
                        "晾衣",
                        "衣服晾干",
                        "玻璃起雾",
                        "窗户起雾",
                        "衣服干",
                        "空气湿度",
                    ],
                ) && !any(q, &["材质", "购买", "翻译", "洗衣液", "型号"])
                    && !covered(q)
                    && !covered(a)
            }
            Link::Poem => {
                let covered =
                    |t: &str| any(t, &["云遮", "月光被", "光源", "光线", "挡住", "照不到"]);
                any(
                    q,
                    &[
                        "对影成三人",
                        "月下独酌",
                        "举杯邀明月",
                        "李白邀月",
                        "李白的影子",
                    ],
                ) && !any(
                    q,
                    &[
                        "作者",
                        "哪一年",
                        "朝代",
                        "拼音",
                        "翻译",
                        "怎么读",
                        "读音",
                        "背诵",
                        "几个字",
                    ],
                ) && !covered(q)
                    && !covered(a)
            }
        }
    }
}
