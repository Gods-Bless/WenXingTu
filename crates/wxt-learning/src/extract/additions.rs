//! Catalog v2 additions run *after* the frozen v1 pipeline. Require a short,
//! related span from one speaker. Unrelated clauses must not supply a reason.
use super::{Extractor, Finding, any, reason};
use crate::{Action, Check, Source, Support};

mod culture;
mod life;
mod sky;

const ALIASES: &[(&str, &[&str])] = &[
    ("light", &["阳光", "日光", "白光"]),
    (
        "spectrum",
        &[
            "色光",
            "可见光",
            "光谱",
            "蓝光",
            "红光",
            "颜色的光",
            "多种光",
        ],
    ),
    ("blue", &["蓝光", "蓝色的光", "蓝色光"]),
    (
        "air_path",
        &[
            "穿过大气",
            "斜穿大气",
            "穿过空气",
            "大气光路",
            "大气中的路",
            "穿越大气",
            "光在大气",
        ],
    ),
    (
        "sunset",
        &["日落", "落日", "夕阳", "晚霞", "太阳快落", "太阳落山"],
    ),
    (
        "similarity",
        &["相似三角形", "三角形相似", "相似比", "相似形", "相似图形"],
    ),
    ("shadow", &["影长", "杆影", "人影", "地影"]),
    ("eclipse", &["月食", "月蚀"]),
    ("phase", &["满月", "月牙", "月球的圆缺"]),
    (
        "orbit",
        &["月球轨道", "月球的轨道", "月球绕地球的轨道", "白道面"],
    ),
    (
        "salt",
        &[
            "盐水",
            "食盐",
            "盐溶解",
            "盐化开",
            "盐分",
            "盐还在",
            "溶盐",
            "溶解的盐",
        ],
    ),
    (
        "salinity",
        &["含盐量", "盐度", "盐的浓度", "盐水浓度", "湖水变咸"],
    ),
    (
        "root",
        &[
            "根部",
            "根毛",
            "植物的根",
            "树根",
            "根从土",
            "根能吸",
            "根可以吸",
            "根吸收",
            "根吸水",
            "根会吸",
            "根把水",
        ],
    ),
    (
        "moisture",
        &[
            "吸水",
            "吸收水",
            "植物含水",
            "植物体内的水",
            "水分",
            "叶片含水",
            "鲜重",
        ],
    ),
    ("dry_mass", &["干重", "干物质"]),
    ("enzyme", &["酶"]),
    (
        "browning",
        &["褐变", "变褐", "切面变色", "果肉变", "苹果变黑", "苹果变色"],
    ),
    (
        "oxygen",
        &[
            "氧气",
            "需氧",
            "吸氧",
            "运氧",
            "输送氧",
            "携带氧",
            "有氧代谢",
            "有氧呼吸",
        ],
    ),
    ("muscle", &["肌肉", "肌细胞"]),
    ("blood", &["血液", "血红蛋白", "红细胞", "血流"]),
    ("pulse", &["心率", "心跳快慢", "心跳次数"]),
    ("stroke", &["每搏量", "每搏输出量", "每次泵出", "每搏血量"]),
    (
        "output",
        &["心输出量", "每分钟泵出", "每分钟送出", "每分钟心脏泵出"],
    ),
    ("length", &["长度单位", "厘米", "毫米", "千米", "公里"]),
    (
        "ratio",
        &[
            "等比例",
            "同比例",
            "按比例缩",
            "按比例放",
            "按相同比例",
            "相同倍数",
            "同一倍数",
            "同比放大",
            "缩放比例",
        ],
    ),
    ("map_scale", &["比例尺", "图上距离"]),
    (
        "hyperbole",
        &[
            "夸张手法",
            "夸张的手法",
            "夸张的修辞",
            "夸张描写",
            "用夸张",
            "是夸张",
        ],
    ),
    ("poem_falls", &["飞流直下", "三千尺", "望庐山瀑布"]),
    ("source", &["史料", "历史材料", "史书", "历史文献"]),
    (
        "purpose",
        &[
            "写作目的",
            "创作目的",
            "编写目的",
            "写作意图",
            "作者的目的",
            "写作动机",
        ],
    ),
    (
        "costume",
        &[
            "画中服饰",
            "壁画里的衣",
            "壁画里的服",
            "壁画中的衣",
            "壁画中的服",
        ],
    ),
    (
        "exchange",
        &[
            "地区交流",
            "区域交流",
            "区域间",
            "区域往来",
            "地区往来",
            "文化往来",
            "文化交流",
            "促进交流",
        ],
    ),
    (
        "halving",
        &[
            "每次减半",
            "每次折半",
            "反复折半",
            "连续折半",
            "连续减半",
            "每次除以",
            "每次都减半",
            "反复减半",
            "连续对半",
            "每次减少一半",
        ],
    ),
    (
        "comparisons",
        &[
            "比较次数",
            "比较几次",
            "比较一次",
            "多比一次",
            "比较的次数",
            "最坏次数",
        ],
    ),
    ("character", &["字符", "汉字", "中文文字"]),
    (
        "encoding",
        &[
            "字符编码",
            "汉字编码",
            "unicode",
            "码位",
            "字符编号",
            "字符的编号",
            "utf-8",
        ],
    ),
    ("font", &["字体", "宋体", "楷体", "黑体"]),
    ("glyph", &["字形", "字的形状", "字的样子", "字的外形"]),
];

impl Extractor<'_> {
    pub(super) fn extend_catalog(&mut self) {
        let t = self.text;
        // Skip very long student input rather than claiming understanding
        // from truncated content. It can contain corrections at the end.
        if self.role == Source::Student && t.len() > 4096 {
            return;
        }
        for &(key, aliases) in ALIASES {
            if !self.has(key) && any(t, aliases) {
                self.record(key, Finding::unknown())
            }
        }
        if any(t, &["蓝光", "空气分子", "大气", "天空"]) && any(t, &["散射", "散开", "散到"])
        {
            self.record("scattering", Finding::unknown());
        }
        if self.has("dunhuang") && any(t, &["衣服", "服饰", "衣着", "衣裳", "服装"]) {
            self.record("costume", Finding::unknown());
        }
        if self.has("poem_falls") && t.contains("夸张") {
            self.record("hyperbole", Finding::unknown());
        }
        if self.has("character") && any(t, &["编号", "编码", "代码点"]) {
            self.record("encoding", Finding::unknown());
        }
        if self.has("font") && any(t, &["外观", "样子", "笔画", "形状", "长相", "长得"])
        {
            self.record("glyph", Finding::unknown());
        }

        // No cross-sentence assembly of student explanations. A teacher's
        // complete response may describe a target across several sentences.
        if self.role == Source::Teacher {
            self.classify(t);
        } else {
            for span in t.split(['。', '！', '!', '?', '？', '；', ';', '\n']) {
                if (8..=480).contains(&span.len()) {
                    self.classify(span);
                }
            }
            if !super::phrases::question(t)
                && any(
                    t,
                    &[
                        "\"",
                        "转述",
                        "课本写",
                        "教科书",
                        "网上说",
                        "人家说",
                        "原句",
                        "书中说",
                        "资料里",
                        "你说过",
                        "同桌说",
                        "课本里",
                        "转发",
                        "摘录",
                        "照念",
                        "照读",
                        "原话",
                        "背下来",
                        "复述",
                        "摘抄",
                        "转引",
                        "我照着念",
                        "读到",
                        "网友说",
                        "朋友说",
                        "同学告诉",
                    ],
                )
            {
                for item in self.hits.values_mut() {
                    item.support = Support::Quoted;
                }
            }
        }
    }

    fn classify(&mut self, t: &str) {
        self.sky(t);
        self.life(t);
        self.culture(t);
        if self.edition == super::Edition::Current {
            self.physical_relations(t);
        }
    }

    // Only a recognized mechanism or an explicit explanation can advance
    // beyond a claim. A contradictory statement wins within the same record.
    pub(super) fn assess(
        &mut self,
        key: &str,
        t: &str,
        claim: bool,
        mechanism: bool,
        contrary: bool,
    ) {
        if !claim && !contrary {
            return;
        }
        let uncertain = any(
            t,
            &[
                "假如",
                "不赞同",
                "不相信",
                "不能说",
                "不同意",
                "没说",
                "不应该",
                "我不认为",
                "是错",
                "说法错误",
                "没道理",
                "请判断",
                "假设",
                "反驳",
                "不是真的",
                "我否认",
                "毫无根据",
                "我怀疑",
                "不可以说",
                "说法有误",
            ],
        );
        let finding = if uncertain {
            Finding::unknown()
        } else if contrary {
            Finding::conflict()
        } else {
            Finding::matched(mechanism)
        };
        if let Some(old) = self.hits.get(key)
            && (old.conclusion == Check::Conflicting
                || old.action == Action::Explained && finding.conclusion != Check::Conflicting)
        {
            return;
        }
        self.record(key, finding)
    }

    // A discussed target is enough to suppress an invitation. A student's
    // knowledge claim needs the conditions as well as the linked mechanism.
    fn target(&mut self, key: &str, t: &str, ready: bool) {
        if ready {
            self.assess(key, t, true, reason(t), false);
            // Transfer requires a named source context, a new one and a
            // stated common mechanism. Hearing or quoting a comparison
            // must never inflate this personal evidence.
            if key == "red_sunset"
                && any(t, &["蓝天", "天空蓝", "天空发蓝", "天空是蓝"])
                && any(
                    t,
                    &[
                        "同一个原因",
                        "同样的道理",
                        "同样的原理",
                        "同一种",
                        "同样因为",
                        "让我想到",
                        "也能解释",
                    ],
                )
                && let Some(e) = self.hits.get_mut(key)
                && e.support == Support::Independent
                && e.action == Action::Explained
            {
                e.action = Action::Transferred;
            }
        } else if !self.has(key) {
            self.record(key, Finding::unknown());
        }
    }
}
