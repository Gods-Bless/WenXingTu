//! An invitation requires an explanatory task. A moon in a poem, a number
//! in a count or a device in a historical question does not qualify alone.
use super::*;
use crate::teaching::local_reply;

const GUIDE_LIMIT: usize = 3;
const UNIT_LIMIT: usize = 12;

// Split only at independent question boundaries, not decimal points or
// commas that often separate the premise from the actual question. Retain
// the entire tail in the last unit. Never silently discard extra questions.
pub(super) fn units(question: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut tail = question;
    while parts.len() < UNIT_LIMIT - 1 {
        let Some((i, mark)) = tail.match_indices(['?', '？', ';', '；', '\n']).next() else {
            break;
        };
        let (unit, next) = tail.split_at(i + mark.len());
        tail = next;
        if !unit
            .trim_matches(['?', '？', ';', '；', '\n', ' '])
            .is_empty()
        {
            parts.push(unit.trim());
        }
    }
    if !tail.trim().is_empty() {
        parts.push(tail.trim());
    }
    parts
}

pub(super) fn any(text: &str, alternatives: &str) -> bool {
    alternatives.split('|').any(|cue| text.contains(cue))
}

fn starts(text: &str, alternatives: &str) -> bool {
    alternatives
        .split('|')
        .any(|cue| text.trim_start_matches('请').starts_with(cue))
}

pub(super) fn refers_back(text: &str) -> bool {
    starts(
        text,
        "那|这|它|上面|如果换|接着|继续|为什么会这样|why is that|what if",
    ) || any(
        text,
        "它们|如果它|假如它|如果他|其中的|这里|上述|其中|刚才|这两|此时|同样|前面|它的|前一问|分别|据此|这个|这种|这条|这个结果|这一现象|这一变化|这个过程",
    )
}

// Explicitly distinguish requested coverage from declining a detour. E.g.
// “不要用物理公式” is not an instruction to drop an entire physics question.
pub(crate) fn declined(text: &str, topic: &str) -> bool {
    text.match_indices(topic).any(|(i, _)| {
        let before = text[..i].trim_end();
        let after = text[i + topic.len()..].trim_start();
        let after = ["的部分", "的内容", "这一块", "这部分"]
            .iter()
            .find_map(|suffix| after.strip_prefix(suffix))
            .unwrap_or(after);
        if ["别跳过", "不要跳过", "别略过", "不要略过", "不能跳过"]
            .iter()
            .any(|p| before.ends_with(p))
        {
            return false;
        }
        [
            "不讲",
            "不谈",
            "不从",
            "不要从",
            "先别从",
            "不用从",
            "不想从",
            "不要讲",
            "别看",
            "别聊",
            "不用讲",
            "跳过",
            "略过",
            "不需要",
            "不要补",
            "不补",
            "不用补",
            "不想补",
            "不想听",
            "别讲",
            "别展开",
            "不要加",
            "不要提",
            "不看",
            "不学",
            "不聊",
            "不想看",
            "不想学",
            "不想聊",
            "别说",
            "不讨论",
            "不要展开",
            "先放下",
        ]
        .iter()
        .any(|prefix| before.ends_with(prefix))
            || starts(after, "先跳过|先不看|先不讲|先别讲|先不聊|就算了|先放一放|没兴趣|没啥兴趣|不感兴趣|不太感兴趣")
    })
}

fn scope(text: &str) -> Vec<Teacher> {
    let mut skipped = Vec::new();
    let mut only = Vec::new();
    for teacher in FACULTY {
        if declined(text, teacher.subject)
            || teacher == ENGINEERING && declined(text, "机器人")
            || teacher == MATH
                && ["面积平方", "相似三角形", "平方关系"]
                    .iter()
                    .any(|topic| declined(text, topic))
        {
            skipped.push(teacher);
            continue;
        }
        for (i, _) in text.match_indices(teacher.subject) {
            let before = &text[..i];
            if ["只讲", "只说", "只谈", "只从", "只要", "只想听"]
                .iter()
                .any(|prefix| before.ends_with(prefix))
            {
                only.push(teacher);
                break;
            }
        }
    }
    if any(text, "不讲诗|跳过诗意|不分析诗句") {
        skipped.push(LANGUAGE);
    }
    if declined(text, "算术") {
        skipped.push(MATH);
    }
    // A restriction on one sub-question must not silence a second one.
    if ["只讲诗意", "只谈诗意", "只分析诗意", "只聊修辞", "只讲修辞"]
        .iter()
        .any(|cue| {
            text.match_indices(cue).any(|(i, _)| {
                let before = &text[..i];
                ![
                    "不要",
                    "不用",
                    "不能",
                    "不必",
                    "别",
                    "不",
                    "第一部分",
                    "第一问",
                    "先",
                ]
                .iter()
                .any(|p| before.ends_with(p))
                    && text[i + cue.len()..]
                        .trim_matches(['。', '？', '！', '?', '!', ' ', '吧', '就', '好', '了'])
                        .is_empty()
            })
        })
    {
        only.push(LANGUAGE);
    }
    FACULTY
        .into_iter()
        .filter(|t| skipped.contains(t) || !only.is_empty() && !only.contains(t))
        .collect()
}

fn explicit(s: &str, t: Teacher) -> bool {
    s.match_indices(t.subject).any(|(i, _)| {
        let (before, rest) = s.split_at(i);
        let after = &rest[t.subject.len()..];
        let clause = after
            .split(['，', '。', '？', '！', ',', '?', '!', '；', ';'])
            .next()
            .unwrap_or(after);
        starts(after, "老师|角度|的角度|方面|视角|知识")
            || (before.ends_with('从') || before.ends_with('用'))
                && starts(after, "上看|上说|来说|来看|来讲|出发|的角度")
            || starts(after, "和|与|、|及")
                && any(clause, "角度|方面|视角|来看|来说|来讲|出发|老师")
            || ["只讲", "只说", "只谈", "只从", "只想听"]
                .iter()
                .any(|prefix| before.ends_with(prefix))
    })
}

// A topic named as the source of frustration need not be a request for
// subject tutoring. Keep separate, explicit academic questions eligible.
fn encouragement(s: &str) -> bool {
    any(
        s,
        "鼓励我|我是不是很笨|我真笨|我好笨|我太笨|不适合学|我很沮丧|我好难过|我有些难过|我没有信心|我觉得自己很差|考得太差|没考好|好失败|我好焦虑|am i stupid|i am stupid",
    ) && !any(
        s,
        "请解释|为什么不能|怎样算|怎么算|能讲|讲讲|帮我检查|再教|再讲|检查我的|重讲",
    )
}

// Distinguish the optical path of daylight from sunset times, the
// geographic water balance of a lake from buoyancy, and a location from a
// request for historical evidence. A single place name does not imply both.
fn lake_water(s: &str) -> bool {
    !any(
        s,
        "吃水|漂浮|浮力|船|游泳|诗|比喻|童话|笑话|折射|看起来|显得",
    ) && (any(s, "内流湖|内陆湖|封闭湖|盐湖") && any(s, "盐度|水|补给|盐分|溶盐|蒸发")
        || any(s, "湖水|湖里的水") && any(s, "去哪|离开|水量|补给|盐度|干涸|蒸发|减少|变咸"))
}

fn sunlight_distance(s: &str) -> bool {
    any(s, "太阳|日地")
        && any(s, "地球|行星|火星|日地")
        && any(s, "距离|远一倍|远两倍|远了|远些|变远|近一半|靠近")
        && any(s, "阳光|光强|太阳光|辐照|接受的能量|收到的能量")
        && any(s, "倍|一半|减少|变强|变弱|多少|强度|四分之一")
}

// The area available for exchange or contact can explain a process without
// requiring geometry. Keep an explicit calculation or a separate area task.
fn area_task(s: &str) -> bool {
    s.contains("面积")
        && !declined(s, "面积")
        && s.split(['，', ',', '。']).any(|clause| {
            if !clause.contains("面积") {
                return false;
            }
            let functional = any(
                clause,
                "接触面积|交换面积|吸收面积|散热面积|受力面积|受压面积",
            ) || any(clause, "增大|增加|扩大|减小")
                && any(clause, "肺泡|绒毛|鳃丝|根毛");
            !functional || any(clause, "求|计算|算出|怎么算|是多少|有多大|几倍|平方|公式")
        })
}

// A speed definition may be part of the student's reasoning. Keep unrelated
// arithmetic in the same question eligible for its own guide.
fn arithmetic(s: &str) -> bool {
    let numbers = s.chars().any(|c| c.is_ascii_digit());
    // Two fractions joined by a spoken operator, not an isolated date or URL.
    let fraction = |term: &str| {
        term.as_bytes()
            .windows(3)
            .any(|w| w[1] == b'/' && w[0].is_ascii_digit() && w[2].is_ascii_digit())
    };
    if s.split_once(['加', '减', '乘', '除'])
        .is_some_and(|(a, b)| fraction(a) && fraction(b))
    {
        return true;
    }
    let speed = any(s, "速度|速率|时速") && any(s, "时间|用时");
    s.match_indices("除以")
        .chain(s.match_indices(['+', '×', '÷', '=']).filter(|_| numbers))
        .any(|(i, op)| {
            let left = s[..i].trim_end();
            !(speed
                && match op {
                    "除以" | "÷" => ["路程", "距离", "位移", "里程"]
                        .iter()
                        .any(|x| left.ends_with(x)),
                    "=" => ["速度", "速率", "时速"].iter().any(|x| left.ends_with(x)),
                    _ => false,
                })
        })
}

fn ordered(s: &str) -> [Teacher; FACULTY.len()] {
    let mut order = FACULTY;
    // Phase change and concentration support, but don't displace, an
    // explicit question about a lake's water budget.
    let preferred = if lake_water(s) {
        GEOGRAPHY
    } else if sunlight_distance(s) {
        ASTRONOMY
    } else {
        return order;
    };
    if let Some(index) = order.iter().position(|&t| t == preferred) {
        order[..=index].rotate_right(1);
    }
    order
}

pub(super) fn reason(s: &str, t: Teacher) -> Option<&'static str> {
    if encouragement(s) {
        return None;
    }
    if explicit(s, t) {
        return Some("指定的解释角度");
    }
    let has = |cues: &str| any(s, cues);
    let verse = has(
        "诗|詩|李白|杜甫|苏轼|静夜思|望庐山瀑布|明月几时有|邀明月|对影成三人|舉杯邀|月下独酌|一去二三里|烟村四五家|大漠孤烟直|长河落日圆|poem|poetry",
    );
    let phase = has(
        "月相|月食|月蝕|月蚀|阴晴圆缺|圆缺|月亮变弯|月牙|上弦月|满月时|月圆时|月亮最圆|月亮圆|满月的位置|lunar eclipse|moon phase|phases of the moon",
    ) || has("月亮|月儿|月球")
        && has("有时圆|有时候圆|有时弯|有时候弯|像小船|一会儿圆");
    let structure = has("桁架|桥梁|造桥|船体结构|桥墩|建筑结构|结构设计");
    let era = has(
        "哪个朝代|什么时候发明|谁发明|发明于|古代|古人|唐代|唐朝|宋朝|历史上|史实|历史背景|朝代|哪一年发明",
    );
    let history_task =
        has("哪个朝代|什么朝代|哪一朝|哪个年代|生于|生活在哪|历史背景|时代背景|时代的|哪一年|史实");
    let location = has("敦煌|河西走廊") && has("位置|在哪|位于|坐落|地理|地处|坐标");
    // A poem can frame a distinct question about the observed phenomenon.
    // Read the physical predicates inside each clause, not just a noun in a verse.
    let appearance = s.split(['，', ',', '。', '！', '!']).any(|clause| {
        any(clause, "落日|日落|夕阳|太阳")
            && !any(clause, "意象|表达|象征|修辞|比喻|形容|用意|滤镜|画中")
            && (any(clause, "看起来|看上去|显得|看着|看似")
                && any(clause, "大|更圆|变圆|发红|偏红|变小|变扁")
                || any(clause, "为什么|为何|怎么会") && any(clause, "变红|偏红|更大|变大|发红"))
    });
    let daylight = verse
        && s.split(['，', ',', '。', '！', '!']).any(|clause| {
            any(clause, "阳光|太阳光|夕阳|落日|光线")
                && any(
                    clause,
                    "光程|穿过空气|穿越大气|经过空气|经过更多空气|直射光|散射光|散射",
                )
                && any(clause, "为何|为什么|怎么|为什么会|真的|能否|会不会")
                && !any(clause, "写成|比喻|象征|表达|用了|修辞")
        })
        || !verse
            && !has("拟人|成语|象征|比喻|意象|修辞|造句|书名|写作文|表达什么|摄影|滤镜")
            && ((has("太阳光|阳光|白光")
                && has("白色|是白|分光|色光|多种颜色|很多颜色|不同颜色|几种颜色|光谱"))
                || (has("阳光|太阳光|落日的光|日落的光|光线") && has("走得远|走得更远"))
                || (has("阳光|太阳光|日落|落日|夕阳|傍晚|太阳低|太阳越低|日出")
                    && has(
                        "光路|穿过大气|穿越大气|穿过空气|经过空气|经过更多空气|斜着穿|斜穿|光程|太阳偏红|太阳变红|偏红的太阳|直射光|散射光",
                    ))
                || (has("日落|落日|太阳落山|夕阳") && has("偏红|变红|红色|发红|呈红")));
    let reflection = has("倒影|水中的像|水面上的像|映在水里")
        && has("波纹|水面|波浪|涟漪|起伏|水里|镜子|影子")
        && has("为什么|原理|如何|怎么|一样吗|区别|成因|形成|变化")
        && !has("修辞手法|象征什么|比喻什么|什么意象");
    let optics = reflection
        || daylight
        || has(
            "影子|人影|影长|影子的长|光源|光的传播|手影|光线|反射|折射|散射|射入|遮光|月光|两盏灯|兩盞燈|投影|shadow|refraction|reflection",
        );
    let light_task = !declined(s, "光学")
        && (reflection
            || has(
                "照出|投出|怎么形成|如何形成|怎样形成|成因|为什么会有影|为什么能有影|光学|物理原理|折射|光源|遮挡|光线怎么|反射定律|如何出现|月光能|月光真|能留下|照出来|地上出现",
            ));
    let comparison = has(
        "长度比|相似三角形|用比例|求比例|成比例|正比例|反比例|成正比|成反比|百分比|百分之|比值|比率|比例尺|倍数|变化率|百分数|推导公式|percent|ratio of",
    ) || (has("求|算|是多少|怎么比") && has("的比例"))
        || (has("影长|人影|杆影") && has("杆高|身高|物高") && has("算|计算|推断|估计|多长"));
    // A passage may describe a real phenomenon while the task is to
    // compare two readings of the sentence. Other questions have their own unit.
    let wording_change = has("删去|删掉|去掉|省略|换成|改成|替换")
        && has("读起来|念起来|语气|句意|表达效果|这句话的意思")
        && has("不同|一样|区别|变化|改变|影响|差别|差异");
    let reading = has("这段文字|文章|故事|句子|这句话|用词|对话|描写|结尾|开头|前文|下文")
        && has("表达效果|表达作用|这样写有什么|这样写有何|照应|呼应|这样写的好处");
    let literal = !verse
        && !wording_change
        && !reading
        && !has("修辞|比喻|象征|拟人|造句|童话|续写|词义|字义");
    // A pupil may describe the phenomenon before knowing its scientific term.
    // Pair the observed change with the object to avoid routing every mention.
    match t {
        LANGUAGE if reading => Some("联系前后文理解表达效果"),
        MATH if literal
            && has("平均每小时|平均每分钟|平均一小时|平均一分钟")
            && has("往返|来回|去程|回程|返程|原路|全程|两段")
            && has("每小时|每分钟")
            && has("千米|公里|米")
            && has("走|跑|行驶|骑|行了|开了") =>
        {
            Some("分段行程中总路程与总时间的比")
        }
        HISTORY
            if literal
                && has("古时|从前|过去|古代|当年|旧时|朝代|那时|清代|明代")
                && has("运河|港口|水路|陆路|铁路|商路|码头|驿道")
                && has("生意|兴旺|冷清|繁荣|衰落|贸易|商业|兴衰")
                && has("影响|改变|为何|为什么|怎么|原因|关系") =>
        {
            Some("交通变化与市镇兴衰")
        }
        MATH if literal
            && has(
                "单价|每件|每张|每本|每份|每个|每次|每人|每小时|每分钟|每公里|每千米|每天|每月|按次|按件",
            )
            && has("元|块钱|收费|费用|总价|单价|价格")
            && has("便宜|划算|合算|省钱|更省|同价|一样贵|费用最低|总价最低|最少花")
            && has("至少|至多|最少|最多|多少|几次|几件|几张|几个|几本|几天|几人|几公里") =>
        {
            Some("比较计费方式与数量限制")
        }
        PHYSICS
            if literal
                && (has("平均速度|平均速率|平均时速")
                    && has(
                        "路程|位移|往返|来回|去程|回程|返程|原路|全程|两段|千米/时|公里/小时|米/秒|km/h|m/s",
                    )
                    || has("速度|速率|时速")
                        && has("路程|位移")
                        && has("时间|用时")
                        && has("除以|÷")) =>
        {
            Some("分段运动中的路程、时间与平均速度")
        }
        BIOLOGY
            if literal
                && has("肺泡|小肠|肠绒毛|毛细血管|鳃丝|根毛")
                && has("吸收|交换|扩散|运输|氧气|血流|结构|壁薄|壁很薄") =>
        {
            Some("物质交换的途径与结构功能")
        }
        LANGUAGE
            if wording_change
                || has("读起来|念起来") && has("感觉|效果|节奏|韵律")
                || has("连着写|连用|反复用") && has("数字|数词|词语") =>
        {
            Some("用词、节奏与阅读感受")
        }
        PHYSICS
            if literal
                && has("车|船|跑步|两人")
                && (has("参照物|相对速度|相对运动")
                    || has("追赶|追及|追上|赶上")
                        && has("匀速|同向|每秒|每小时|速度|车速|船速|一样快|同速|间隔")) =>
        {
            Some("相对运动与间距变化")
        }
        PHYSICS if literal && has("船身|船帆|帆船") && has("近大远小|先看不见|先消失") => {
            Some("视角变化与视线遮挡")
        }
        PHYSICS
            if literal
                && has("车厢|车内|车里|车顶|公交车|汽车|列车|火车|高铁|地铁|船舱")
                && has("加速|减速|刹车|急停|起步|启动|匀速|转弯")
                && (has("掉下|掉落|脱离|下落|松手|放手|抛起|抛出|跳起|水滴|小球")
                    && has("落点|落在|落到|落哪|偏向|偏到|轨迹|往哪偏|相对车")
                    || has("前倾|后仰|向前倒|往前倒|向后倒|往后倒|倒向哪")) =>
        {
            Some("车船运动与物体的相对位置")
        }
        BIOLOGY
            if literal
                && has("树木|大树|小树|树干|树苗|幼苗|枝干|盆栽")
                && has("长大|长高|长成|增重|变重|长粗|变粗|长出|生长")
                && has("重量|质量|木头|木材|物质|养分|土壤|泥土|树干")
                && has("从哪里来|从哪儿来|从哪来|哪里来的|哪儿来的|哪来的|来自|来源|靠什么") =>
        {
            Some("生长时增加的物质从哪里来")
        }
        GEOGRAPHY
            if literal
                && has("海边|海岸|海面|海上|沿海|海风|陆风|湖边|湖面|湖岸")
                && has("白天|夜里|夜晚|晚上|夜间|日间|昼夜|早晚|日夜")
                && has("风向|风从|风往|风是从|吹向|吹往|往岸上吹|往海上吹|海风|陆风")
                && has("为什么|为何|怎么吹|怎么变|怎么会|原因|原理|哪边|哪个方向|从哪") =>
        {
            Some("水陆温差与昼夜风向变化")
        }
        HISTORY
            if literal
                && has(
                    "县志|地方志|府志|村志|族谱|家谱|碑文|碑刻|旧档案|史书|旧报纸|老报纸|老账本",
                )
                && has("记载|记录|记述|记为|记着|记的|说法|证据")
                && has(
                    "矛盾|冲突|印证|互证|可信|可靠|一致|同时为真|都是真的|采信|证明|核实|核对",
                ) =>
        {
            Some("比较记载的范围与可信程度")
        }
        ENGINEERING
            if literal
                && !era
                && has("网站|平台|网页|服务器|系统|数据库|应用")
                && has("预约|预订|订座|订票|下单|买票|抢票|抢购|选座|售票|库存|报名|扣款|付款")
                && (has("重复|超卖|扣两次|扣了两次")
                    || has("同时|并发")
                        && has("同一|同个|相同|最后一|唯一")
                        && has("成功|冲突|占用|只能|只给|只卖|抢到"))
                && has("避免|防止|杜绝|只能|不重复|不超卖|不让|如何防|怎么防|怎样防") =>
        {
            Some("多次请求下的资源分配和重复处理")
        }
        HISTORY
            if has("水能载舟|水能覆舟|亦能覆舟|亦可覆舟")
                && has("比喻|含义|寓意|意思|指什么|指谁|道理|典故|出自|说的") =>
        {
            Some("典故的原意与时代语境")
        }
        ASTRONOMY
            if !verse
                && (has("火星|水星|金星|木星|月球|月面|行星") && has("太阳|月亮|地球")
                    || has("地球") && has("太阳|月亮"))
                && has("上看|从|望向|望去|观察|看起来|看上去")
                && has("多大|大小|变大|变小|变亮|样子|尺寸|更大|更小|看着大|视直径") =>
        {
            Some("从不同地点观测天体的视大小")
        }
        LANGUAGE if has("童话|剧本|小说|故事") && has("台词|对白|说的话|写一句|编一句|续写") => {
            Some("人物语气与创意表达")
        }
        ASTRONOMY
            if has("童话|剧本|小说|故事")
                && has("台词|对白|说的话|写一句|编一句|续写")
                && !has("科学上|现实中") =>
        {
            None
        }
        PHYSICS if !verse && has("闪电|电光") && has("雷声|打雷|听到雷") => {
            Some("声与光的传播时间")
        }
        GEOGRAPHY if has("迎风坡|背风坡|地形雨") && has("雨|气温|降水|空气") => {
            Some("地形对降水的影响")
        }
        PHYSICS if has("迎风坡|背风坡|地形雨") && has("气压|物理|膨胀|凝结|降温") => {
            Some("空气升降中的压强和温度变化")
        }
        BIOLOGY
            if !verse
                && has("猫|动物")
                && has("胡须|胡子|触须")
                && has("感觉|知道|碰到|感知|作用") =>
        {
            Some("触觉感受和信号传递")
        }
        MATH if has("每页|一页|每车|每箱|每排")
            && has("最多|排满|装满|放满")
            && has("几页|几格|几排|几辆|几箱|还剩|空几") =>
        {
            Some("分组容量与余数")
        }
        MATH if has("小数|比大小|比较大小")
            && (has("位值|十分位|百分位")
                || s.contains('.') && s.chars().any(|c| c.is_ascii_digit())) =>
        {
            Some("小数的位值与比较")
        }
        ENGINEERING if has("python|程序|编程|代码") && has("下标|索引|越界|列表|数组|[") => {
            Some("程序中的数据访问与索引")
        }
        MATH if has("python|程序|编程|代码") && has("索引|下标|[") && !has("数学|方程|概率") => {
            None
        }
        MATH if has("平均身高|平均体重|平均分|平均成绩|人均")
            && has("全队|全班|合并|总体|两组|人数") =>
        {
            Some("分组平均与人数的关系")
        }
        MATH if has("鸡兔同笼|鸡和兔") && has("脚|腿|头") => Some("数量关系与假设"),
        MATH if has("正整数|乘积|的积") && has("倍数|整除") => Some("倍数和因数的关系"),
        PHYSICS if has("弦长|琴弦|吉他弦") && has("频率|八度|音高") => {
            Some("弦振动与音高")
        }
        PHYSICS if has("红光|蓝光|绿光|单色光") && has("照射|只打|幕布|布料|彩纸") => {
            Some("光的叠加与选择性反射")
        }
        LANGUAGE
            if has("童话|故事|小说")
                && (has("编个|讲个|想听|写个|开口")
                    || has("结尾|开头") && has("写|改|编|讲|怎样|怎么|为什么|什么|如何|哪")) =>
        {
            Some("故事情节与角色表达")
        }
        ASTRONOMY if sunlight_distance(s) => Some("日地距离与接收到的太阳辐射"),
        PHYSICS if sunlight_distance(s) => Some("同一光源的光照强度随距离如何变化"),
        PHYSICS if appearance => Some("区分太阳的视大小、形状与视觉感受"),
        PHYSICS
            if has("声音|声响|声波|光在|光线")
                && has("传得快|传得慢|传的快|传的慢|传播快|传播速度|传得更|传得比较")
                && has("空气|水里|水中|介质|金属|真空|玻璃") =>
        {
            Some("比较声、光在不同介质中的传播速度")
        }
        PHYSICS
            if has("船|小舟|轮渡")
                && has("会翻|翻了|翻船|倾覆|稳性|翻过来")
                && has("为什么|什么情况|容易|怎样|如何|怎么|真的|什么条件|会不会")
                && !has("诗意|比喻|象征|成语|谚语|修辞|造句") =>
        {
            Some("船的稳定性与倾覆条件")
        }
        PHYSICS
            if !verse
                && (has("摸起来|摸上去|手感|摸着|碰起来|手摸")
                    && has("温度|同温|发凉|更凉|更冷|冰凉|烫手")
                    || has("衣服|毛衣|被子|棉被|羽绒服|棉衣|保温杯")
                        && has("散热|保温|保暖|热量|发热|暖和"))
                && !has("比喻|修辞|拟人|造句") =>
        {
            Some("温度、触感与传热的区别")
        }
        PHYSICS
            if has("远近|越远|离得远|离得近|离眼睛|距离")
                && has("看起来|看上去|看到的|显得")
                && has("大小|变小|变大|越小|越大")
                && !has("天体|地球|行星|太阳|月亮|月球|日落|夕阳|星星") =>
        {
            Some("距离与物体的视角")
        }
        PHYSICS if daylight => Some("区分太阳光的成分、传播路径和散射条件"),
        ASTRONOMY if daylight && !has("日落时间|几点|太阳位置|月相|公转|自转") => {
            None
        }
        MATH if has("折半") && has("变成|一半|原来|多少")
            || has("厘米|千米|毫米") && has("换算|米等于|等于多少米|米是多少") =>
        {
            Some("数量变化与单位换算")
        }
        GEOGRAPHY if lake_water(s) => Some("湖泊的水量收支和溶盐变化"),
        GEOGRAPHY
            if location
                || has("交通路线|交通线") && has("促进交流|区域往来|文化交流")
                || has("河西走廊") && has("交通|往来|交流|通道|地形")
                || has("绿洲") && !has("比喻|修辞|象征|寓意|童话")
                || has("图例") && has("作用|什么用|怎么看|有哪些|表示什么|符号|地图") =>
        {
            Some("地理位置和地图信息")
        }
        HISTORY if location && !era && !history_task && !has("证据|史料|年代|籍贯") => None,
        // The characters 氧化 are part of 二氧化碳. A photosynthesis
        // question alone does not request a second explanation of oxidation.
        CHEMISTRY
            if has("二氧化碳")
                && has("光合作用")
                && !has("化学|氧化反应|化合价|氧化还原|碳元素|水分子|原子") =>
        {
            None
        }
        LANGUAGE if has("史料") && has("作者") && !verse && !has("修辞|措辞|比喻") => {
            None
        }
        BIOLOGY
            if !verse
                && has("鲸|海豚|蝙蝠|企鹅|鲨鱼|海豹")
                && has(
                    "分类|属于|算不算|是哪一类|是什么类|是鱼|不是鱼|鱼类|哺乳|用肺|用鳃|胎生|卵生|是鸟|鸟那|鸟的|鸟一类|会飞",
                )
                && !has("比喻|修辞|象征|寓意|童话|儿歌") =>
        {
            Some("依据身体特征和生命过程判断分类")
        }
        CHEMISTRY
            if has("坚果|瓜子|核桃|花生|油脂|杏仁|食用油|饼干|油炸食品")
                && has("哈喇|哈啦|哈拉味|酸败|油耗味|油腥味|油脂变质|油脂变味")
                && !has("写作|词义|造句|修辞|怎么读|怎么写") =>
        {
            Some("油脂变化及包装对氧气接触的影响")
        }
        CHEMISTRY
            if has("颜料|色料")
                && has(
                    "成分|原料|材料|颜料有哪些|有哪些颜料|什么做颜料|什么做色料|什么制作|什么制颜料|什么做的|什么制成|什么制的|组成|矿物|变色的原因",
                ) =>
        {
            Some("颜料的物质组成和变化条件")
        }
        CHEMISTRY
            if has("柠檬汁|柠檬酸|维生素c|抗氧化剂")
                && has("防止变黑|防变黑|变褐|褐变|防止发黑|防止变色|变黑|抗氧化") =>
        {
            Some("变化条件和抗氧化作用")
        }
        CHEMISTRY if has("溶盐|析盐|盐溶液") && has("盐度|浓度|饱和|蒸发") => {
            Some("溶液组成与浓度的变化条件")
        }
        BIOLOGY
            if !verse
                && ((has("叶片|树根|根部")
                    && has("水分|水来|水从|含水|吸水|水怎|吸收|输送")
                    && !has("露水|露珠|凝结|水珠"))
                    || has("鲜重|干重") && has("有机物|水分|叶片|碳源")
                    || has("有氧呼吸|每搏输出量|心输出量|泵血|体循环|肺循环")
                    || has("心率|心室|肌肉") && has("血|氧气|泵|运动|有氧|耗氧")) =>
        {
            Some("生命过程中的物质来源与运输")
        }
        ENGINEERING
            if !verse
                && (has("二分查找|二分搜索|折半查找|按序查找")
                    || has("有序表|有序数组|排好序的") && has("查找|找元素|比较|中间|搜索")) =>
        {
            Some("有序查找与范围缩减")
        }
        ENGINEERING
            if !verse
                && !has("书法|写法|手写|字义|造句|修辞|比喻")
                && (has("汉字|字符|中文|文字") && has("屏幕上|显示器|渲染|unicode|字符编号")
                    || has("字体") && has("切换|更换|换了|换字体|字形|保存的文字")) =>
        {
            Some("文字表示与显示机制")
        }
        LANGUAGE
            if has("测量|实测|真实长度|真有那么|实际长度")
                && has("千尺|万丈|千丈|诗中|诗句|诗里") =>
        {
            Some("文学描写与实测依据")
        }
        LANGUAGE
            if has("白发三千丈|白髮三千丈|疑是银河|飞流直下|危楼高百尺|古句|夸张|拟物|用典")
                && !history_task =>
        {
            Some("文学表达与字面意思")
        }
        PHYSICS
            if !verse
                && has("白气|白雾|雾气|起雾|水雾|白霜")
                && has("呼出|哈出|吐气|冬天|水壶|玻璃|镜片|锅盖|开水|天冷") =>
        {
            Some("水的相变与可见现象")
        }
        PHYSICS
            if has("火车|高铁|车窗|坐车|汽车|动车|地铁")
                && has("后退|往后|倒退|倒着跑|后面跑|相对运动|参照物") =>
        {
            Some("运动与参照物")
        }
        PHYSICS
            if has("水面|水下|泳池|水里|鱼缸|水池|河底")
                && has("看起来|看上去|显得|好像")
                && has("浅|弯|断|变大|偏移") =>
        {
            Some("水与空气之间的光路")
        }
        BIOLOGY
            if has("苹果|梨子|水果|果肉|土豆|香蕉|马铃薯|茄子")
                && has("发黄|发黑|褐色|变黑|变色|褐变|变褐") =>
        {
            Some("植物组织变化与酶的作用")
        }
        CHEMISTRY
            if (has("糖|盐|粉末")
                && has("水里|水中|倒入水|加水|溶于水|溶在水")
                && has("消失|不见|看不到|化开|化掉|融进|溶于|溶在"))
                || (has("肥皂|香皂|洗洁精|洗衣粉|洗手液|洗涤剂") && has("洗|油|污渍|乳化")) =>
        {
            Some("溶解、混合与清洁原理")
        }
        GEOGRAPHY
            if has("山顶|山脚|高原|高山|山腰") && has("气候|冷|热|凉|积雪|温度|稀薄|雪线") =>
        {
            Some("高度与环境差异")
        }
        ASTRONOMY
            if !verse
                && !history_task
                && !optics
                && has(
                    "月亮|月儿|太阳|星空|星辰|北极星|金星|水星|火星|木星|土星|天王星|海王星|北斗七星",
                )
                && has(
                    "看见|看不见|看到|看得见|出现|还挂着|太阳都出来|白天|傍晚|升起|落下|东边|西边|晨星|夜空|亮度|方位|绕着",
                ) =>
        {
            Some("天体位置与可见时间")
        }
        ENGINEERING
            if !verse
                && has("手机|平板|手表|设备|触摸屏|触控屏|电脑|相机|电子屏|导航仪")
                && has("计步|步数|定位|识别|解锁|指纹|触摸|触控|手指|感应|感知|防抖|对焦") =>
        {
            Some("感测与信息处理")
        }
        LANGUAGE
            if verse
                && !history_task
                && (!light_task
                    || has(
                        "第三|诗意|表达|指谁|三人是谁|分别是谁|意思|意象|感情|拟人|修辞|象征|诗中|写了谁",
                    )) =>
        {
            Some("诗句的语境与意象")
        }
        LANGUAGE
            if has(
                "成语|语文|拟人|小说|末尾那句|措辞|修辞|用了什么写法|采用了什么写法|表现手法|写作手法|短文|病句|段落|字义|词义|词语|标点|造句|近义词|反义词|文言|古文|对联|押韵|叙事|散文|作文|阅读理解|文中的|用了比喻|比喻句|作者|谚语|metaphor|idiom",
            ) =>
        {
            Some("语言表达与文本依据")
        }
        PHYSICS
            if optics && (!verse || light_task) && (!phase || has("反射定律|折射|光学原理")) =>
        {
            Some("光从哪里来，传播中发生了什么")
        }
        PHYSICS
            if (!verse || light_task)
                && has(
                    "天空是蓝|天空为什么|蓝天|晚霞|彩虹|天空会变蓝|天空呈|sky blue|sky is blue",
                ) =>
        {
            Some("光在空气中的传播")
        }
        GEOGRAPHY
            if !verse
                && has("海水|河水|海里|海洋|湖水|江水")
                && has("咸|盐分|的盐|盐从|盐是|盐度")
                && !has("浮力|漂浮|浮稳|吃水|浸没|溶解|蒸发") =>
        {
            Some("盐分来源、迁移和积累")
        }
        PHYSICS if has("水线|载重线|吃水线") && has("船|货轮|轮渡|游艇") && !verse => {
            Some("船舶吃水与漂浮状态")
        }
        PHYSICS
            if has(
                "浮力|漂浮|浮稳|浮沉|浮在|浮起来|浮得|会浮|能浮|为什么浮|能漂|会沉到|沉下去|上浮|不下沉|浮着|沉底|下沉|潜艇|潜水艇|排开水|排水体积|吃水|下潜|浸没|buoyan|ship float|boats float",
            ) =>
        {
            Some("受力、排水与成立条件")
        }
        PHYSICS
            if has(
                "水珠|露水|露珠|结露|凝结|凝华|汽化|液化|蒸发|沸腾|熔化|热量|吸热|放热|导热|凝固|融化|水蒸气|evaporation|condensation",
            ) && !has("化学反应") =>
        {
            Some("能量变化与物态")
        }
        // In “这个改动能说明什么” the two characters span a word boundary.
        PHYSICS
            if s.match_indices("动能").any(|(i, _)| {
                !s[..i].ends_with(['改', '举', '活', '行', '搅', '移', '启', '互'])
            }) =>
        {
            Some("物理量及其变化规律")
        }
        PHYSICS
            if has(
                "惯性|牛顿第一定律|热气球|重力|引力|加速度|摩擦力|弹力|杠杆|压强|力学|磁铁|电流|电阻|电路|电压|声波|声速|声音的传播|声音是怎么|声音是怎样|声音为什么|力的作用|密度|能量守恒|回声|光速|物理量|gravity|friction|force of",
            ) && !has("人口密度|细胞密度|密度图") =>
        {
            Some("物理量及其变化规律")
        }
        MATH if has("几分之几|占几成|占多少|还剩原来|还剩下原来")
            && has("一半|剩下|几分之几|总数|原来|分成|用掉|用去")
            && !has("诗意|修辞|比喻") =>
        {
            Some("分清每次取的是哪个整体的一部分")
        }
        MATH if has("随机抽|随机摸|摸到|抽到|抽中|摸中")
            && has("几分之几|可能性有多大|机会多大|几成|几率|可能性是多少") =>
        {
            Some("等可能结果与样本总数")
        }
        MATH if comparison => Some("数量关系与比例"),
        MATH if !structure
            && (has(
                "三角形|圆周率|正方形|勾股|梯形|直径|半径|平行四边形|几何|体积公式|周长|geometry|triangle",
            ) || area_task(s)) =>
        {
            Some("几何关系与推导")
        }
        MATH if has("分数") && !has("质量分数|体积分数|摩尔分数")
            || has(
                "分子分母|分母|分之一|分之二|小数|等式|方程|函数|质数|素数|奇数|偶数|因数|加法|减法|乘法|除法|有理数|负数|平方根|数列|代数|概率|统计图|平均数|中位数|二进制|fraction|equation|probability",
            )
            || arithmetic(s) =>
        {
            Some("运算与推理")
        }
        CHEMISTRY
            if has(
                "化学|分子结构|水分子|原子|元素周期|化合物|溶液|溶解|质量分数|摩尔分数|酸碱|氧化|生锈|铁锈|燃烧|化合价|离子|催化剂|化学式|molecule|rusting|dissolve|chemical",
            ) || has("糖|盐|溶质") && has("溶得|能溶|溶不|溶化|溶了|饱和溶液") =>
        {
            Some("组成或物质变化")
        }
        BIOLOGY
            if has(
                "小狗|小猫|树叶|叶子|黄叶|植物|动物|细胞|叶绿素|光合作用|呼吸作用|呼吸系统|发芽|种子|食物链|生态|遗传|基因|进化|心跳|心脏|血液|神经|人体|消化|新陈代谢|鸟类|冬眠|昆虫|细菌|花粉|授粉|photosynthesis|cell division|ecosystem|genetic",
            ) && !has("露水|水珠|露珠|凝结|动物园地图") =>
        {
            Some("生命过程与结构功能")
        }
        GEOGRAPHY
            if has(
                "山脉|地形|雨林|海水为什么咸|为什么海水是咸|河流|洋流|地震|火山|板块|气候|赤道|季风|沙漠|大陆|海拔|经度|纬度|海陆|地貌|风化|降水|长江|黄河|暴雨|台风|时区|地图|人口密度|气温|气压带|climate|earthquake|mountains",
            ) =>
        {
            Some("地理位置与环境因素")
        }
        ASTRONOMY
            if !verse
                && (!optics || phase || has("天文|公转|自转"))
                && (phase
                    || has(
                        "天文|星球|恒星|行星|太阳系|银河系|流星|黑洞|宇宙|星座|卫星|地球同步轨道|彗星|公转|自转|四季|日食|天体|星星|月球|月亮为什么|月亮为何|月亮会发光|月亮的光|太阳为什么|星系|stars|solar system|orbit|black hole|seasons",
                    ))
                && !has("四季如春|四季常青|历史背景") =>
        {
            Some("天体运动与观察视角")
        }
        HISTORY
            if has("原始测量记录|历史记载|史书记录") && has("证明|能查|当时|当年|出自|出处") =>
        {
            Some("材料能支持什么历史判断")
        }
        HISTORY
            if history_task
                || (!verse
                    && (era
                        || has(
                            "敦煌|丝绸之路|丝路|文物|考古|史料|科举|朝廷|长城|历法|文明起源|工业革命|秦始皇|三国|战国|明朝|清朝|历史|dynasty|ancient",
                        ))) =>
        {
            Some("时代背景与史料")
        }
        ENGINEERING
            if !era
                && (structure
                    || has(
                        "算法|编程|计算机|机器人|机器学习|人工智能|程序|编码|字节|字符集|汉字编码|电脑|网络协议|互联网|操作系统|排序|数据结构|循环语句|代码|传感器|芯片|打印机|发动机|降落伞|船体|船身为什么做|为什么做成空心|为什么造|怎样设计|工程师|拱桥|桥面|algorithm|computer|engineering|programming",
                    )) =>
        {
            Some("设计约束与实现原理")
        }
        _ => None,
    }
}

fn fresh(s: &str) -> bool {
    starts(
        s,
        "换个话题|换个问题|另一个问题|换一道题|不说这个了|新问题|新的问题|new question",
    )
}

fn continuing(s: &str) -> bool {
    !fresh(s)
        && (refers_back(s)
            || starts(
                s,
                "支线里换成|换成|把条件换|改成|把原来|那换|换个比方|换种|再说|再解释|再讲|我还是|为什么呢|没明白|简单点|说简单|第三位|第三个|更正|why?|why？",
            ))
}

// Do not classify from teacher statements. An aside, error or generated
// question in the previous answer is not evidence of the student's intent.
fn prior(history: &[Exchange]) -> Option<Teacher> {
    for exchange in history.iter().rev().take(4) {
        let q = exchange.question.trim().to_ascii_lowercase();
        let skipped = scope(&q);
        if let Some(teacher) = ordered(&q)
            .iter()
            .find(|&&t| reason(&q, t).is_some() && !skipped.contains(&t))
        {
            return Some(*teacher);
        }
        if !continuing(&q) {
            break;
        }
    }
    None
}

pub(super) fn select(question: &str, history: &[Exchange], picture: Option<Teacher>) -> Plan {
    let mut plan = Plan::default();
    if question.is_empty() || question.len() > 64 * 1024 || local_reply(question).is_some() {
        return plan;
    }
    let full = question.to_ascii_lowercase();
    plan.quiet = crate::teaching::guidance::Guidance::for_turn(&full).quiet();
    let skipped = scope(&full);
    let mut overflow = Vec::new();
    // In a calculation follow-up, 算法 may refer to a student's arithmetic
    // rather than to a computer algorithm. Respect explicit programming cues.
    let arithmetic = full.contains("算法")
        && any(&full, "哪一种|哪种|我用|我的算法|我写|这么算|这种算法")
        && !any(
            &full,
            "编程|计算机|程序|排序|代码|数据结构|复杂度|搜索|python",
        )
        && prior(history) == Some(MATH);
    let parts = units(&full);
    for (i, &q) in parts.iter().enumerate() {
        for t in ordered(q) {
            if skipped.contains(&t) || arithmetic && t == ENGINEERING {
                continue;
            }
            let Some(reason) = reason(q, t).or_else(|| {
                if i > 0
                    && t == CHEMISTRY
                    && (refers_back(q) || any(q, "变色|氧化"))
                    && any(q, "柠檬汁|柠檬酸|维生素c|抗氧化剂")
                    && any(q, "延缓|防止|减缓|减慢|阻止|减轻")
                    && any(parts[i - 1], "褐变|变褐|变黑|发黑|变色")
                    && any(parts[i - 1], "水果|苹果|切面|果肉|梨子|土豆|香蕉|马铃薯")
                {
                    return Some("褐变速度与抗氧化条件");
                }
                (i > 0
                    && t == PHYSICS
                    && starts(q, "那光呢|那声音呢|那声波呢|那光线呢")
                    && any(parts[i - 1], "声|光")
                    && any(parts[i - 1], "传|速度|快|慢"))
                .then_some("同一条件下比较声和光")
            }) else {
                continue;
            };
            if let Some(guide) = plan.guides.iter_mut().find(|g| g.teacher == t) {
                guide.indices.push(i);
            } else if plan.guides.len() < GUIDE_LIMIT {
                plan.guides.push(Guide {
                    teacher: t,
                    indices: vec![i],
                    reason,
                });
            } else if !overflow.contains(&t) {
                overflow.push(t);
            }
        }
    }
    if plan.guides.is_empty()
        && !encouragement(&full)
        && (picture.is_some() || continuing(&full) || arithmetic)
        && let Some(t) = picture.or_else(|| prior(history))
        && !skipped.contains(&t)
    {
        plan.guides.push(Guide {
            teacher: t,
            indices: vec![0],
            reason: if picture.is_some() {
                "承接本轮选中的图解"
            } else {
                "承接本分支最近的提问"
            },
        });
    }
    if !plan.quiet && !plan.guides.is_empty() && !encouragement(&full) && skipped.is_empty() {
        plan.suggestion = detour::suggestion(&full);
    }
    detour::record_declines(&mut plan.declined_topics, question);
    Suppressions::from_history(history).apply(&mut plan);
    let no_task: Vec<_> = FACULTY
        .into_iter()
        .filter(|t| {
            !plan.guides.iter().any(|g| g.teacher == *t)
                && !skipped.contains(t)
                && !overflow.contains(t)
        })
        .collect();
    for (teachers, why) in [
        (&skipped, "按学生要求跳过"),
        (&overflow, "已达三位，由主讲兼顾"),
        (&no_task, "没有独立问题需要补充"),
    ] {
        if !teachers.is_empty() {
            let names = teachers
                .iter()
                .map(|t| t.subject)
                .collect::<Vec<_>>()
                .join("、");
            plan.declines.push(format!("{names}（{why}）"));
        }
    }
    plan
}
