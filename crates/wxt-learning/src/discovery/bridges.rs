//! Reviewed invitations. Topic IDs remain stable across wording changes.
//! No student text, record ID or template substitution in a provider prompt.
use super::routes::Gate;
use crate::{Performance, extract::phrases::any};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Bridge {
    pub key: &'static str,
    pub title: &'static str,
    pub why: &'static str,
    pub prompt: &'static str,
    pub gates: [Gate; 2],
    pub target: &'static str,
    // A reviewed starting question AND a response about the relevant concept
    // must both be present. The last set vetoes direct or unintended topics.
    question: &'static [&'static str],
    answer: &'static [&'static str],
    avoid: &'static [&'static str],
}

impl Bridge {
    pub fn relevant(&self, q: &str, a: &str) -> bool {
        // Word order varies: pair a scene and an action rather than
        // requiring them to occur next to each other.
        let scene = match self.key {
            "shadow_similarity" => {
                any(q, &["影子", "日影", "投影"]) && any(q, &["长", "短", "高低"])
            }
            "heart_transport" => {
                any(q, &["血液", "血流", "血管"])
                    && (any(
                        q,
                        &[
                            "心脏", "循环", "动脉", "静脉", "心室", "心房", "流向", "流动",
                        ],
                    ) || any(q, &["送", "经过", "回来", "流回", "回去", "到达", "运输"])
                        && any(a, &["动脉", "静脉", "心室", "心房", "肺循环", "体循环"]))
            }
            "lake_salinity" => {
                q.contains("湖")
                    && any(q, &["水", "河流", "流入", "流出", "干旱"])
                    && any(a, &["蒸发", "水汽", "水蒸气"])
            }
            "binary_halving" => {
                any(
                    q,
                    &[
                        "查",
                        "找",
                        "搜索",
                        "排除",
                        "舍弃",
                        "去掉一半",
                        "不用再看",
                        "丢掉",
                        "放弃一半",
                    ],
                ) && any(
                    q,
                    &[
                        "从小到大",
                        "从大到小",
                        "由小到大",
                        "排好",
                        "按大小",
                        "排过序",
                        "有序",
                        "按顺序",
                    ],
                ) && any(a, &["中间", "中点", "中位", "一半", "折半"])
            }
            "rust_browning" => {
                let fruit = any(q, &["苹果", "梨子", "水果", "果肉"])
                    && any(q, &["变褐", "发黑", "褐色", "发黄", "变黑", "褐变", "变色"]);
                // A third example may open this comparison when both the
                // student's curiosity and the reviewed answer concern oxidation.
                let nuts = any(q, &["坚果", "花生", "核桃", "瓜子", "腰果", "杏仁"])
                    && any(
                        q,
                        &["真空", "抽气", "隔氧", "充氮", "脱氧", "隔绝空气", "密封"],
                    )
                    && any(
                        q,
                        &["哈喇", "哈拉", "变味", "酸败", "油耗味", "氧化", "保鲜"],
                    )
                    && !any(
                        q,
                        &[
                            "可以吃",
                            "吃了",
                            "安全吗",
                            "保质期",
                            "过期",
                            "过敏",
                            "不舒服",
                            "中毒",
                            "怎么做",
                            "怎么保存",
                            "操作",
                            "具体方法",
                        ],
                    )
                    && a.contains("氧化")
                    && any(
                        a,
                        &[
                            "氧气",
                            "隔氧",
                            "氧含量",
                            "空气",
                            "隔绝氧",
                            "减少氧",
                            "缺氧",
                            "低氧",
                            "接触氧",
                        ],
                    )
                    && any(
                        a,
                        &[
                            "减慢",
                            "变慢",
                            "延缓",
                            "放慢",
                            "减少",
                            "减缓",
                            "降低",
                            "不容易",
                            "减速",
                            "慢下来",
                            "慢一些",
                            "减小",
                        ],
                    )
                    && !any(
                        a,
                        &[
                            "生锈",
                            "氧化无关",
                            "氧化完全无关",
                            "不会氧化",
                            "不能氧化",
                            "不发生氧化",
                            "不再氧化",
                            "都能吃",
                            "绝对",
                            "完全阻止",
                            "一定安全",
                        ],
                    );
                fruit || nuts
            }
            "map_distance" => {
                q.contains("地图")
                    && (any(q, &["符号", "图标", "颜色", "线条", "标记"]) || a.contains("图例"))
            }
            "text_font" => {
                (any(q, &["文字", "字符", "汉字", "中文"])
                    || q.contains('字') && any(a, &["字形", "字体", "笔画", "渲染"]))
                    && any(q, &["屏幕", "显示", "绘制", "画出", "电脑"])
            }
            "fresh_dry_mass" => {
                any(q, &["植物", "树", "叶"])
                    && (any(q, &["含水", "水分", "缺水", "失水", "水去哪"])
                        || any(a, &["水分", "含水", "液泡", "细胞液", "含有水"]))
            }
            _ => false,
        };
        !any(
            q,
            &[
                "造句",
                "翻译",
                "拼音",
                "读音",
                "怎么读",
                "猜谜",
                "谜语",
                "歌词",
                "成语",
                "广告",
                "游戏",
                "书名",
                "价格",
                "品牌",
                "写作文",
                "诗意",
                "背诗",
                "作业",
                "练习题",
                "考试",
                "测验",
                "答题",
                "眼睛",
                "日食",
                "用药",
                "医疗",
                "我去哪里",
                "要去哪里",
                "安排路线",
                "实地",
                "去做",
                "出门",
                "外出",
                "景区",
                "实验步骤",
            ],
        ) && (any(q, self.question) || scene)
            && any(a, self.answer)
            && !any(q, self.avoid)
            && self.answer_open(a)
    }

    fn answer_open(&self, a: &str) -> bool {
        if self.key == "map_distance" {
            // A legend may describe how a line on the diagram runs.
            // Keep the full veto on requests for directions and real trips.
            if a.contains("怎么走")
                && !(a.contains("图例")
                    && any(a, &["符号", "图标", "线条", "实线", "虚线", "红线", "蓝线"])
                    && !any(
                        a,
                        &[
                            "要去",
                            "想去",
                            "去哪",
                            "去往",
                            "过去",
                            "去公园",
                            "去车站",
                            "去学校",
                            "去医院",
                            "前往",
                            "导航",
                            "转弯",
                            "直走",
                            "左转",
                            "右转",
                            "乘车",
                            "乘坐",
                            "下车",
                            "车站",
                            "出发",
                            "到达",
                            "你家",
                            "我家",
                            "外出",
                            "步行",
                            "徒步",
                            "开车",
                            "沿着",
                            "走到",
                            "往前",
                        ],
                    ))
            {
                return false;
            }
            // A map key may list a scale next to symbols without teaching
            // how two map lengths represent one real-world distance.
            return !any(
                a,
                &[
                    "实际距离",
                    "实地距离",
                    "真实距离",
                    "实际长度",
                    "图上距离",
                    "千米",
                    "公里",
                    "厘米",
                    "缩放",
                    "比例尺不同",
                    "不同的比例尺",
                    "同一段",
                    "同一路",
                    "同一条路",
                    "换算",
                    "单位",
                    "导航",
                    "住址",
                    "地址",
                    "我家",
                    "学校",
                    "路线",
                    "住处",
                    "景点",
                    "车站",
                    "步行",
                    "徒步",
                    "出行",
                    "出发",
                    "到达",
                    "前往",
                ],
            );
        }
        // Mentioning the weight of water does not compare fresh and dry
        // mass, just as describing byte decoding need not compare fonts.
        let incidental: &[&str] = match self.key {
            "fresh_dry_mass" => &["重量", "质量"],
            _ => &[],
        };
        !self
            .avoid
            .iter()
            .any(|word| !incidental.contains(word) && a.contains(word))
    }
}

const fn gate(member: &'static str, evidence: &'static [&'static str]) -> Gate {
    Gate {
        member,
        evidence,
        minimum: Performance::Recognition,
    }
}

pub(super) static BRIDGES: &[Bridge] = &[
    Bridge {
        key: "sky_twilight",
        target: "red_sunset",
        title: "这和日落时的红色有什么关系？",
        why: "你谈过阳光里的颜色和蓝光的散射。再想想光走过的路程，三条线索可以一起用。",
        prompt: "白天的蓝天和日落时常偏红的太阳，有什么共同的原因？对比阳光穿过大气的路程，区分直射光与散射光，说明云和微粒也会影响颜色。只讲原理。",
        gates: [
            gate("spectrum", &["sun_colors"]),
            gate("scattering", &["blue_scatter"]),
        ],
        question: &[
            "傍晚",
            "落日",
            "日落",
            "太阳快落",
            "太阳落山",
            "太阳低",
            "太阳接近地平线",
            "太阳较低",
            "夕阳",
            "太阳靠近地平线",
        ],
        answer: &[
            "穿过大气",
            "穿过的大气",
            "斜穿",
            "穿过空气",
            "大气中",
            "穿越大气",
            "经过空气",
            "经过大气",
            "斜着穿",
            "大气层里",
            "大气层中",
            "斜着进入",
            "斜着通过",
            "通过大气",
            "在空气里",
            "穿行于大气",
        ],
        avoid: &[
            "晚霞",
            "红",
            "橙",
            "色彩",
            "颜色",
            "彩霞",
            "变黄",
            "发黄",
            "偏黄",
            "暖色",
            "黄色",
            "诗",
            "心情",
            "摄影",
            "几点",
            "方向在哪",
        ],
    },
    Bridge {
        key: "shadow_similarity",
        target: "shadow_ratio",
        title: "知道杆高、杆子的影长和身高，能推算旁边的人影多长吗？",
        why: "你讲过影子的形成和相似图形的对应边，可以把光路画成两个三角形。",
        prompt: "在一幅示意图里，同一时刻、同一片水平地面上，直立的杆和人被近似平行的阳光斜照。知道杆高、杆影长和身高，如何推算人影长？解释为什么近处路灯不能直接套用。",
        gates: [
            gate("shadow", &["cast_shadow"]),
            gate("similarity", &["similar_ratio"]),
        ],
        question: &[
            "影长",
            "影子长",
            "影子短",
            "影子变",
            "影子的长",
            "影子更",
            "人影",
            "杆影",
            "影子那么长",
            "影子比较短",
        ],
        answer: &[
            "太阳高度",
            "太阳越",
            "太阳低",
            "太阳高",
            "太阳在",
            "阳光",
            "太阳光",
            "太阳的高",
            "太阳升",
        ],
        avoid: &[
            "身高",
            "相似",
            "比例",
            "成正比",
            "测量",
            "算出",
            "路灯",
            "电灯",
            "台灯",
            "手电",
            "斜坡",
            "影子戏",
            "皮影",
            "光源不明",
        ],
    },
    Bridge {
        key: "phase_eclipse",
        target: "lunar_eclipse",
        title: "为什么有些满月会发生月食，大多数却不会？",
        why: "你谈过月相和光被遮挡时的影子。可以看看月球在什么位置才会碰到地影。",
        prompt: "月相和月食有什么区别？为何不是每次满月都有月食？结合月球轨道倾角和地球影区说明，避免把普通月牙解释成地球的遮挡。",
        gates: [
            gate("phase", &["moon_phase"]),
            gate("shadow", &["cast_shadow"]),
        ],
        question: &["满月", "月圆", "月亮最圆", "月亮圆", "月亮是圆", "望月时"],
        answer: &["地球", "太阳", "亮面", "受光", "照亮", "相对位置"],
        avoid: &[
            "月食",
            "月蚀",
            "地影",
            "地球的影",
            "地球影",
            "挡住",
            "挡光",
            "月牙",
            "诗",
            "成语",
            "心情",
            "中秋节的习俗",
        ],
    },
    Bridge {
        key: "lake_salinity",
        target: "lake_salt",
        title: "水少了一些，湖里的盐会怎样？",
        why: "你分别谈过水蒸发后的去向和食盐溶解后的状态。",
        prompt: "一座内流湖在一段时间里只有水分蒸发，没有补给、外流或析盐，溶盐总量不变。盐度会怎样变化？再举出一种使这个结论不再适用的情况。",
        gates: [
            gate("evaporation", &["water_vapor"]),
            gate("salt", &["salt_solution"]),
        ],
        question: &[
            "内流湖",
            "内陆湖",
            "封闭湖",
            "湖水去哪",
            "湖水跑",
            "湖水减少",
            "湖水蒸发",
            "湖水会干",
            "湖水干",
            "湖里的水",
        ],
        answer: &["蒸发", "变成水蒸气", "变成水汽", "汽化"],
        avoid: &[
            "盐", "咸", "浓度", "海水", "饮用", "游泳", "湖畔", "旅游", "湖边", "船票", "路线",
        ],
    },
    Bridge {
        key: "fresh_dry_mass",
        target: "plant_mass",
        title: "树长重了，水分和有机物各算哪一部分？",
        why: "你已经谈过根吸收水分和光合作用利用二氧化碳，可以比较两种重量。",
        prompt: "为什么刚采下的叶片与除去水分后的同一叶片质量不同？区分鲜重、干重和有机物的碳源，不把整株增重全算作碳。只用文字解释。",
        gates: [
            gate("root", &["root_water"]),
            gate("photosynthesis", &["plant_carbon"]),
        ],
        question: &[
            "叶片",
            "叶子",
            "树叶",
            "植物体内",
            "植物里",
            "植物含",
            "植物有水",
        ],
        answer: &[
            "水分",
            "含水",
            "吸水",
            "水的",
            "水来自",
            "水主要来自",
            "吸收的水",
            "水沿",
            "根系",
            "水先经",
            "水先从",
            "根部吸收",
            "水通过",
            "水占",
            "含有水",
            "细胞液",
            "水很多",
            "很多水",
            "大量水",
            "充满水",
            "液泡",
            "水沿着",
            "水储存",
            "水储藏",
            "水被",
            "水保存在",
            "水存在",
            "里面的水",
            "水进入",
            "水在",
            "水从",
        ],
        avoid: &[
            "鲜重",
            "干重",
            "重量",
            "质量",
            "多重",
            "变重",
            "长重",
            "有机物",
            "干物质",
            "干燥后",
            "除去水分",
            "去掉水分",
            "冬天",
            "颜色",
            "变黄",
        ],
    },
    Bridge {
        key: "rust_browning",
        target: "two_oxidations",
        title: "苹果切面变褐，和铁生锈有哪些相同和不同？",
        why: "你分别提到过铁锈的形成和果肉中的酶。两种颜色变化可以放在一起比较。",
        prompt: "比较新鲜苹果切面常见的酶促褐变和潮湿空气中铁生锈。区分参与物和过程，为什么不能仅凭颜色认定是同一种反应？只用文字解释。",
        gates: [
            gate("iron", &["rust_air"]),
            gate("browning", &["brown_enzyme"]),
        ],
        question: &[
            "苹果切",
            "切开的苹果",
            "苹果变褐",
            "苹果变色",
            "苹果变黑",
            "果肉变",
            "果肉褐变",
            "梨切",
            "切开的梨",
        ],
        answer: &["酶", "氧气", "氧化", "褐变"],
        avoid: &[
            "铁",
            "生锈",
            "品种",
            "能吃",
            "染色",
            "怎么切",
            "操作",
            "实验",
        ],
    },
    Bridge {
        key: "heart_transport",
        target: "heart_flow",
        title: "每分钟送出的血量只看心跳快慢就够吗？",
        why: "你谈过肌肉需要氧气和血液运输氧气。可以进一步想想运送的速度。",
        prompt: "为什么只靠心率不能知道每分钟心室泵出多少血？用同一段时间内的心率和平均每搏输出量解释，不诊断个人健康，不安排运动。",
        gates: [
            gate("muscle", &["muscle_oxygen"]),
            gate("blood", &["blood_oxygen"]),
        ],
        question: &[
            "血液循环",
            "血液流",
            "血液怎么",
            "血液怎样",
            "血液如何",
            "血液从",
            "血液为什么",
            "血液是怎么",
            "心脏怎样",
            "心脏如何",
            "心脏怎么",
            "体循环",
            "肺循环",
        ],
        answer: &["心脏", "动脉", "静脉", "血管", "心室", "泵血"],
        avoid: &[
            "每分钟",
            "每搏",
            "输出量",
            "心率",
            "心跳",
            "生病",
            "胸",
            "不适",
            "头晕",
            "疼",
            "心慌",
            "气短",
            "医生",
            "症状",
            "药",
            "发烧",
            "我家",
            "我的朋友",
            "心脏怎么了",
            "生理指标",
            "正常吗",
            "危险吗",
            "发热",
            "脉搏",
            "医院",
            "不对劲",
            "心悸",
            "咳嗽",
            "感觉",
            "晕",
            "血压",
            "测量",
            "今天",
            "昨天",
            "运动",
            "训练",
            "跑步",
            "健身",
            "诊断",
            "我的",
            "我有",
            "我刚",
            "我现在",
            "受伤",
            "难受",
            "不舒服",
            "喘",
        ],
    },
    Bridge {
        key: "map_distance",
        target: "map_length",
        title: "同一段路在两张地图上为什么长短不同？",
        why: "你说过长度单位的换算和图形的等比例缩放，可以把它们用在地图上。",
        prompt: "对照两幅假想的平面地图。怎样用各自的比例尺、统一的长度单位解释同一路段图上长度不同？屏幕缩放后，原数字比例尺还能直接使用吗？",
        gates: [
            gate("length", &["length_units"]),
            gate("ratio", &["uniform_scale"]),
        ],
        question: &["地图图例", "地图的图例", "地图里的", "图例", "地图符号"],
        answer: &["符号", "图例", "图标", "颜色", "线条", "地图上"],
        avoid: &[
            "比例尺",
            "距离",
            "实际长度",
            "多长",
            "多远",
            "路线",
            "我家",
            "学校",
            "住址",
            "地址",
            "导航",
            "在哪",
            "位置",
            "到达",
            "怎么走",
            "去往",
            "前往",
            "出行",
            "乘车",
            "步行",
            "左转",
            "右转",
            "车站",
            "走到",
            "回家",
            "走哪",
            "哪条路",
            "去公园",
            "过马路",
            "坐车",
            "徒步",
            "公里",
            "千米",
            "米长",
            "缩放",
        ],
    },
    Bridge {
        key: "poem_history",
        target: "poem_source",
        title: "历史研究能从这句诗里知道什么？",
        why: "你讲过夸张的表达效果，也谈过读史料要看写作目的。",
        prompt: "以李白《望庐山瀑布》中的飞流直下三千尺为例，诗句能说明诗人的哪些感受？历史研究能否直接把这个数字当作瀑布的实测高度？说明还需要什么证据。",
        gates: [
            gate("hyperbole", &["poem_exaggeration"]),
            gate("source", &["source_purpose"]),
        ],
        question: &["三千尺", "望庐山瀑布", "飞流直下"],
        answer: &[
            "夸张", "气势", "壮观", "壮阔", "壮丽", "雄伟", "壮美", "惊叹", "震撼", "夸大", "极高",
            "落差", "雄浑", "高大", "磅礴", "雄奇",
        ],
        avoid: &[
            "史料",
            "历史",
            "实测",
            "实际",
            "真的有",
            "测量",
            "证据",
            "多高",
            "背诵",
            "接下句",
            "下一句",
            "意思是",
            "释义",
        ],
    },
    Bridge {
        key: "dunhuang_exchange",
        target: "costume_origin",
        title: "一幅画能证明画中人来自哪里吗？",
        why: "你描述过壁画服饰的差异，也讲过交通路线怎样促进区域交流。",
        prompt: "河西走廊上的文化交流和敦煌壁画里的不同服饰，能否证明画中某个人的籍贯？说明还要核对年代、图像题材及其他证据，不推断个人身份。",
        gates: [
            gate("costume", &["clothing_difference"]),
            gate("exchange", &["route_exchange"]),
        ],
        question: &["河西走廊", "敦煌的位置", "敦煌在哪", "敦煌地处", "敦煌位于"],
        answer: &[
            "甘肃",
            "西北",
            "祁连山",
            "交通",
            "丝路",
            "丝绸之路",
            "西域",
            "河西走廊",
        ],
        avoid: &[
            "服饰",
            "绘制",
            "画法",
            "颜料",
            "如何画",
            "画的是什么",
            "画中人",
            "什么人",
            "哪里人",
            "画里的人",
            "壁画风格",
            "壁画主题",
            "籍贯",
            "来自哪里",
            "艺术",
            "技法",
            "颜色",
            "身份证",
            "宗教",
            "信仰",
            "导航",
            "路线推荐",
            "旅行",
            "旅游",
        ],
    },
    Bridge {
        key: "binary_halving",
        target: "binary_cost",
        title: "范围扩大到两倍，为什么有时只需多比一次？",
        why: "你讲过有序数据怎样帮助查找，也说过连续折半后数量怎样变化。",
        prompt: "按二分查找每次比较一个中间元素来算，在有序表中查找时，范围扩大到两倍为什么有时只多比一次？区分实际和最坏比较次数，说明无序表不能照搬。",
        gates: [
            gate("binary_search", &["binary_order"]),
            gate("halving", &["half_sequence"]),
        ],
        question: &[
            "二分查找",
            "折半查找",
            "二分搜索",
            "有序表",
            "有序数组",
            "排好序的",
            "按序查找",
        ],
        answer: &["中间", "中点", "中位", "一半", "折半", "二分查找", "排除"],
        avoid: &[
            "最坏",
            "次数",
            "几次",
            "多少次",
            "多比",
            "扩大",
            "两倍",
            "翻倍",
            "加倍",
            "复杂度",
            "对数",
            "无序",
            "代码",
            "编程题",
        ],
    },
    Bridge {
        key: "text_font",
        target: "text_glyph",
        title: "换字体以后，保存的文字一定变了吗？",
        why: "你说过字符的编号，也比较过同一个字在不同字体里的形状。",
        prompt: "一段中文纯文本只切换显示字体，字形和原来的字节一定都会变吗？区分字符、编码和显示，再说明字体样式、图片与纯文本的区别。",
        gates: [
            gate("character", &["char_number"]),
            gate("font", &["font_shape"]),
        ],
        question: &[
            "显示文字",
            "显示汉字",
            "显示中文",
            "汉字怎么",
            "汉字如何",
            "文字怎么",
            "文字如何",
            "汉字是怎么",
            "汉字是如何",
            "字是怎么",
            "文字显示",
        ],
        answer: &["渲染", "字形", "字体", "字符", "编码", "像素", "绘制"],
        avoid: &[
            "保存后",
            "保存的文字",
            "保存的字",
            "保存的内容",
            "保存数据",
            "保存格式",
            "保存字体",
            "保存样式",
            "重新保存",
            "改字体",
            "换字体",
            "换了字体",
            "换个字体",
            "变字体",
            "改变字体",
            "字体变",
            "不同字体",
            "字节变",
            "字节会不会变",
            "字节一样",
            "字节不同",
            "字节相同",
            "更换字体",
            "字体不同",
            "切换字体",
            "字体改变",
            "不同的字体",
            "只改显示",
            "字体样式",
            "改变字形",
            "文件大小",
            "字义",
            "书法",
            "含义",
            "写法",
            "手写",
            "输入法",
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, definition};
    use std::collections::BTreeSet;

    #[test]
    fn invitations_have_distinct_ids_and_connected_evidence() {
        let mut keys = BTreeSet::new();
        for b in BRIDGES {
            assert!(keys.insert(b.key));
            assert_eq!(definition(b.target).unwrap().kind, Kind::Relation);
            assert!(b.title.ends_with('？'));
            assert!(!b.prompt.contains('#'));
            for gate in &b.gates {
                assert_eq!(definition(gate.member).unwrap().kind, Kind::Concept);
                for key in gate.evidence {
                    assert!(
                        definition(key)
                            .unwrap()
                            .members
                            .iter()
                            .any(|m| m.key == gate.member)
                    );
                }
            }
        }
        assert_eq!(keys.len(), 12);
    }
}
