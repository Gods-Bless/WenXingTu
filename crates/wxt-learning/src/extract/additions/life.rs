use super::*;

impl Extractor<'_> {
    pub(super) fn life(&mut self, t: &str) {
        let has = |phrases: &[&str]| any(t, phrases);
        let negative = has(&[
            "没有",
            "不需要",
            "不吸收",
            "不会",
            "不能",
            "不是",
            "不用",
            "不参与",
            "不依赖",
            "不输送",
            "不运输",
            "不利用",
            "不靠",
            "无法",
            "不含",
        ]);
        if has(&["根"])
            && !has(&["根本", "根据", "一根", "这根", "那根", "根绳", "根管"])
            && has(&[
                "吸水",
                "吸收水",
                "吸取水",
                "吸收土",
                "吸收了水",
                "吸进水",
                "水分吸收",
                "吸收的水",
                "把水吸",
            ])
        {
            self.assess(
                "root_water",
                t,
                !negative,
                has(&[
                    "根毛",
                    "土壤",
                    "泥土",
                    "土里",
                    "水分送到",
                    "输送到叶",
                    "送到叶",
                ]),
                has(&["根不吸水", "根不能吸", "根不吸收"]),
            );
        }
        if has(&["光合作用"]) && has(&["二氧化碳", "co2", "co₂"]) {
            self.assess(
                "plant_carbon",
                t,
                !negative
                    && has(&[
                        "吸收二氧化碳",
                        "利用二氧化碳",
                        "用二氧化碳",
                        "用水和二氧化碳",
                        "原料是二氧化碳",
                        "以二氧化碳",
                        "需要二氧化碳",
                        "消耗二氧化碳",
                        "把二氧化碳",
                        "二氧化碳是原料",
                        "二氧化碳作为",
                        "将二氧化碳",
                        "用co2",
                    ]),
                has(&[
                    "有机物",
                    "糖类",
                    "葡萄糖",
                    "合成糖",
                    "制造糖",
                    "碳源",
                    "有机碳",
                ]),
                has(&[
                    "不需要二氧化碳",
                    "不利用二氧化碳",
                    "只有氧气",
                    "不消耗二氧化碳",
                ]),
            );
        }
        if has(&["植物", "叶", "树", "根"])
            && has(&["干重", "鲜重", "干物质"])
            && has(&["水", "碳", "有机物"])
        {
            self.target(
                "plant_mass",
                t,
                has(&["干重"])
                    && has(&["鲜重"])
                    && has(&["水分", "含水", "除水", "去水"])
                    && has(&["有机物", "矿物质", "无机盐"])
                    && !has(&["全是", "只有", "全部都是"]),
            );
        }
        let rust = has(&[
            "铁锈",
            "铁生锈",
            "铁钉生锈",
            "铁会生锈",
            "铁的锈",
            "铁腐蚀",
            "铁的腐蚀",
            "铁在",
            "铁与氧",
            "铁跟氧",
            "铁和氧",
        ]);
        let oxygen = has(&["氧气", "空气", "氧和水", "水和氧", "氧与水", "水与氧"]);
        // “水果” is about the fruit, not a source of moisture for rust.
        let water = if self.edition == super::super::Edition::Current {
            t.match_indices('水')
                .any(|(i, _)| !t[i..].starts_with("水果"))
        } else {
            t.contains('水')
        };
        if rust
            && (oxygen && (water || has(&["潮湿", "湿气", "湿润"]))
                || has(&["不需要氧", "不需要水", "与水无关", "氧气无关", "氧气不参与"]))
        {
            self.assess(
                "rust_air",
                t,
                !negative
                    && !has(&["无关", "完全干燥", "不生锈", "没生锈", "不会生锈"])
                    && has(&[
                        "生锈", "形成", "作用", "产生", "需要", "参与", "反应", "腐蚀", "氧化",
                    ]),
                has(&["氧化", "反应", "发生作用", "共同作用", "一起作用"]),
                has(&["不需要氧", "不需要水", "与水无关", "氧气无关", "氧气不参与"]),
            );
        }
        let fruit = has(&["苹果", "梨子", "果肉", "梨的切面", "水果", "梨切"]);
        let brown = has(&[
            "变色", "褐色", "变黑", "褐变", "发黑", "变褐", "棕色", "变黄",
        ]);
        if fruit && brown && has(&["酶"]) {
            self.assess(
                "brown_enzyme",
                t,
                !negative
                    && has(&[
                        "参与", "催化", "氧化", "酶促", "有关", "作用", "促进", "因为", "导致",
                        "使", "让",
                    ]),
                has(&["氧化", "催化", "氧气", "酚类", "接触空气"]),
                has(&["与酶无关", "不需要酶", "酶不参与"]),
            );
        }
        if fruit && brown && rust {
            // Recognize the shared reaction without supplying either
            // missing prerequisite. The comparison itself also needs the
            // distinction between the two processes.
            if self.edition == super::super::Edition::Current
                && !negative
                && has(&[
                    "都涉及氧化",
                    "都和氧化",
                    "都是氧化",
                    "都有氧化",
                    "都属于氧化",
                    "都发生了氧化",
                    "都与氧化",
                    "都跟氧化",
                ])
                && !has(&[
                    "完全一样",
                    "完全相同",
                    "没有区别",
                    "同一种反应",
                    "不涉及氧化",
                    "无关",
                    "说法不成立",
                    "都是氧化铁",
                ])
            {
                self.assess("oxidation", t, true, false, false);
                if has(&[
                    "过程不同",
                    "不同的过程",
                    "机制不同",
                    "不同的反应",
                    "有所不同",
                    "过程不一样",
                ]) {
                    self.assess("two_oxidations", t, true, false, false);
                }
            }
            self.target(
                "two_oxidations",
                t,
                has(&["氧化"])
                    && has(&["酶"])
                    && (water || has(&["潮湿"]))
                    && has(&["不同", "区别", "但", "而"])
                    && !negative,
            );
        }
        if has(&["肌肉", "肌细胞"]) && has(&["氧气", "有氧", "需氧", "需要氧", "消耗氧"])
        {
            self.assess(
                "muscle_oxygen",
                t,
                !negative
                    && has(&[
                        "需要氧",
                        "消耗氧",
                        "利用氧",
                        "用到氧",
                        "需氧",
                        "靠氧",
                        "用氧",
                        "进行有氧",
                    ]),
                has(&[
                    "能量",
                    "供能",
                    "释放能",
                    "有氧代谢",
                    "有氧呼吸",
                    "分解葡萄糖",
                    "产生能",
                    "获得能",
                ]),
                has(&["肌肉不需要氧", "有氧呼吸不用氧", "有氧代谢不需要氧"]),
            );
        }
        if has(&["血液", "血红蛋白", "红细胞", "血流"])
            && has(&["氧气", "携氧", "运氧", "输送氧", "运输氧", "携带氧"])
        {
            self.assess(
                "blood_oxygen",
                t,
                !negative
                    && has(&[
                        "运送", "运到", "输送", "运输", "携带", "送到", "带到", "运氧", "携氧",
                        "送往",
                    ]),
                has(&["血红蛋白", "红细胞", "结合", "从肺", "来自肺"]),
                has(&["不能运送氧", "不携带氧", "不能携带氧", "不输送氧"]),
            );
        }
        if has(&["心输出量", "每分钟", "每分泵血量"])
            && has(&["每搏", "每次泵", "每跳", "每次送"])
            && has(&["心率", "心跳次数"])
        {
            self.target(
                "heart_flow",
                t,
                has(&["乘", "×", "之积", "相乘"]) && !negative,
            );
        }
    }
}
