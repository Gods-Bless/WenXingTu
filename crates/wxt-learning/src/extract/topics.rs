//! Topic-specific checks beyond force balance and density.
use super::{Context, Edition, Extractor, Finding, any, reason, v3, water_context};
impl Extractor<'_> {
    pub(super) fn optics(&mut self) {
        let t = self.text;
        let blocked = any(
            t,
            &["挡住", "遮住", "遮挡", "挡光", "照不到", "被挡", "被遮"],
        );
        let light = any(t, &["灯", "光", "照射", "阳光"]);
        if self.has("shadow")
            && light
            && (blocked || any(t, &["形成", "出现", "产生", "照出", "会有"]))
        {
            let f = if blocked
                && any(t, &["形成", "出现", "产生", "变暗", "就有", "光少", "更暗"])
                && !any(t, &["没有", "不会有", "不会形成", "不被挡", "不需要"])
            {
                Finding::matched(
                    reason(t)
                        && any(
                            t,
                            &["直线传播", "接收到的光", "光线减少", "照不到", "光变少"],
                        ),
                )
            } else {
                Finding::unknown()
            };
            self.record("cast_shadow", f);
        }
        if self.has("shadow") && any(t, &["两盏", "两束光", "两个光源", "双光源", "两支手电"])
        {
            let f = if any(t, &["不同方向", "不同位置", "位置不同", "不同的方向"])
                && any(t, &["两个影子", "两道影子", "两个影区"])
                && blocked
                && any(t, &["可能", "可以", "有时"])
            {
                Finding::matched(reason(t) && t.contains("重叠"))
            } else {
                Finding::unknown()
            };
            self.record("two_lights", f);
        }
        if self.has("moon") && any(t, &["太阳光", "阳光", "自己发光", "月亮发光", "月亮会发亮"])
        {
            let f = if any(
                t,
                &[
                    "反射太阳光",
                    "反射阳光",
                    "反射了太阳光",
                    "把太阳光反射",
                    "反射的太阳光",
                ],
            ) && !any(t, &["没有反射", "不反射", "不是反射"])
            {
                Finding::matched(reason(t) && any(t, &["本身不发光", "自己不发光", "不会自己发光"]))
            } else {
                Finding::unknown()
            };
            self.record("moon_light", f);
        }
        if self.has("phase")
            && any(
                t,
                &[
                    "绕地",
                    "绕着地",
                    "受光",
                    "亮面",
                    "照亮",
                    "被照",
                    "地球的影子",
                    "地球影子",
                    "月食",
                ],
            )
        {
            let f = if any(
                t,
                &[
                    "月相是地球影子",
                    "月相是地球的影子",
                    "月相是因为地球挡住",
                    "月相由地球的影子",
                ],
            ) {
                Finding::conflict()
            } else if any(t, &["绕地", "绕着地"])
                && any(t, &["受光", "亮面", "被照亮", "发亮部分"])
                && any(t, &["看到", "看见"])
                && any(t, &["变化", "改变", "不同", "不一样"])
            {
                Finding::matched(reason(t))
            } else {
                Finding::unknown()
            };
            self.record("moon_phase", f);
        }
        if self.has("season") && self.has("tilt") && t.contains("公转") {
            self.record(
                "tilt_seasons",
                Finding::matched(reason(t) && any(t, &["昼长", "昼夜长短", "日照", "阳光直射"])),
            );
        }
    }

    pub(super) fn water(&mut self) {
        let t = self.text;
        let current = self.edition == Edition::Current;
        let fog = current
            && any(
                t,
                &["起雾", "雾气", "结雾", "蒙上雾", "雾蒙蒙", "雾珠", "水雾"],
            );
        if self.has("vapor") && self.has("condensation") && (self.has("drop") || fog) {
            let cold = any(t, &["遇冷", "冷却", "降温", "降低", "露点", "变冷"])
                || current && any(t, v3::COOLING);
            let scene = water_context(t, self.edition);
            let sound = cold
                && !any(
                    t,
                    &[
                        "不会凝结",
                        "不能凝结",
                        "未凝结",
                        "没有凝结",
                        "加热后凝结",
                        "水珠变成水蒸气",
                        "水珠凝结成水蒸气",
                        "一定凝结",
                        "肯定凝结",
                        "只要遇冷就",
                    ],
                );
            let denied = current
                && any(
                    t,
                    &[
                        "不凝结",
                        "没凝结",
                        "并不会",
                        "不可能",
                        "不是凝结",
                        "不是由",
                        "不是水蒸气",
                        "只要",
                        "必然凝结",
                        "凝结不了",
                        "没有遇",
                        "没遇",
                        "不遇",
                        "错误",
                        "不一样",
                        "不同原理",
                        "不相同",
                        "不是一回事",
                        "没有关系",
                    ],
                );
            let f = if sound && !denied {
                let mut f = Finding::matched(
                    reason(t) && any(t, &["空气", "露点", "达到饱和"])
                        || current && scene != Context::Unspecified && v3::explicit_phase_change(t),
                );
                f.application = scene != Context::Unspecified;
                f.transfer = if current {
                    v3::compares(t)
                } else {
                    scene == Context::Both && any(t, &["都", "同样", "也是", "一样", "相同"])
                };
                f
            } else {
                Finding::unknown()
            };
            self.record("condense_water", f);
        }
        if self.has("evaporation") && self.has("heat") {
            let f = if any(t, &["蒸发放热", "蒸发会放热", "蒸发时放热", "蒸发不吸热"])
            {
                Finding::conflict()
            } else if any(
                t,
                &[
                    "蒸发吸热",
                    "蒸发要吸热",
                    "蒸发会吸热",
                    "蒸发时吸热",
                    "蒸发吸收热量",
                    "蒸发时吸收热量",
                ],
            ) {
                let mut f =
                    Finding::matched(reason(t) && any(t, &["降温", "温度下降", "变凉", "凉快"]));
                f.application = any(t, &["汗", "泳池", "游泳"]);
                f
            } else {
                Finding::unknown()
            };
            self.record("evaporation_heat", f);
        }
    }

    pub(super) fn other(&mut self) {
        let t = self.text;
        if self.has("photosynthesis")
            && self.has("co2")
            && any(
                t,
                &[
                    "吸收",
                    "消耗",
                    "需要",
                    "利用",
                    "合成",
                    "原料",
                    "关系",
                    "作为",
                    "释放",
                    "作用是",
                ],
            )
        {
            let f = if any(t, &["吸收二氧化碳", "利用二氧化碳", "以二氧化碳"])
                && !any(t, &["不吸收", "不用", "不利用"])
            {
                Finding::matched(reason(t) && any(t, &["合成有机物", "制造有机物", "合成糖类"]))
            } else {
                Finding::unknown()
            };
            self.record("plant_carbon", f);
        }
        if self.has("iron") && any(t, &["生锈", "铁锈"]) && self.has("oxidation") {
            self.record("iron_rust", Finding::unknown());
        }
        if self.has("denominator")
            && any(
                t,
                &["分数加", "分子相加", "分母相加", "同分母相加", "分子加起来"],
            )
        {
            let f = if t.contains("分母不变")
                && t.contains("分子相加")
                && any(t, &["同分母", "分母相同"])
            {
                Finding::matched(
                    reason(t) && any(t, &["同一个整体", "单位相同", "单位一样", "每份一样"]),
                )
            } else {
                Finding::unknown()
            };
            self.record("fraction_add", f);
        }
        if self.has("triangle") && self.has("area") && t.contains('底') && t.contains('高') {
            let f = if any(
                t,
                &[
                    "底乘高除以二",
                    "底乘高除以2",
                    "底乘以高再除以二",
                    "底乘高的一半",
                    "底×高÷2",
                    "底乘对应的高除以二",
                ],
            ) && !any(t, &["不是底", "不能用"])
            {
                Finding::matched(
                    reason(t) && any(t, &["全等", "两个一样"]) && t.contains("平行四边形"),
                )
            } else {
                Finding::unknown()
            };
            self.record("triangle_area", f);
        }
        if (self.has("moon_poem") || self.has("libai") || t.contains("诗人") && self.has("moon"))
            && any(t, &["三人", "第三位", "第三个", "三位", "月下独酌"])
            && any(t, &["影", "同伴"])
        {
            let f = if self.has("shadow")
                && any(t, &["明月", "月亮"])
                && any(t, &["诗人", "李白", "他自己"])
                && !any(t, &["没有", "不包括", "不包含"])
            {
                Finding::matched(false)
            } else {
                Finding::unknown()
            };
            self.record("poem_three", f);
        }
        if self.has("libai")
            && self.has("tang")
            && any(
                t,
                &["李白是唐", "李白生活在唐", "唐代诗人李白", "李白生活的朝代"],
            )
        {
            self.record("tang_poet", Finding::matched(false));
        }
        if self.has("silk_road")
            && self.has("dunhuang")
            && any(t, &["往来", "文化", "交流", "传播"])
        {
            self.record("silk_exchange", Finding::unknown());
        }
        if self.has("binary_search")
            && self.has("ordered")
            && any(
                t,
                &[
                    "必须",
                    "要求",
                    "需要",
                    "要先",
                    "依赖",
                    "前提",
                    "只能",
                    "为什么",
                    "条件",
                ],
            )
        {
            let f = if any(t, &["必须有序", "需要有序", "要求有序", "要先排好序"])
                && !any(t, &["不需要", "不要求", "不必须"])
            {
                Finding::matched(reason(t) && any(t, &["排除一半", "舍弃一半", "排掉一半"]))
            } else {
                Finding::unknown()
            };
            self.record("binary_order", f);
        }
    }
}
