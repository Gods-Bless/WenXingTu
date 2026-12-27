//! Floating, fixed-volume and newly loaded objects have different premises.
use super::{Check, Edition, Extractor, Finding, any, reason};

// Require a move from fresh to salt water or a comparison in the
// corresponding direction. Reversing that comparison changes the answer.
fn higher_in_salt_water(t: &str) -> bool {
    let Some(fresh) = ["淡水", "河水", "河里", "江里"]
        .iter()
        .filter_map(|p| t.find(p))
        .min()
    else {
        return false;
    };
    let Some(salt) = ["海水", "海里", "咸水", "盐水"]
        .iter()
        .filter_map(|p| t.find(p))
        .min()
    else {
        return false;
    };
    fresh < salt || t[salt..fresh].contains('比')
}

impl Extractor<'_> {
    pub(super) fn buoyancy(&mut self) {
        let t = self.text;
        let floats = self.has("floating")
            || any(
                t,
                &[
                    "静止浮",
                    "重新浮",
                    "浮力等于船重",
                    "浮力等于总重",
                    "浮力=船重",
                ],
            );
        let same_weight = any(
            t,
            &[
                "总重不变",
                "重力不变",
                "总重没变",
                "总重量没变",
                "质量不变",
                "重量没变",
                "船重没变",
                "船重不变",
                "同重",
                "没装卸",
                "未装卸",
                "没有装卸",
                "货物没变",
                "重量相同",
                "重力相同",
                "船重相同",
                "总重量不变",
                "重量不变",
            ],
        );
        let loaded = any(
            t,
            &[
                "装货后",
                "加了货",
                "增加货",
                "多装",
                "装上",
                "加重",
                "载重增加",
                "总重增加",
                "重力增大",
                "装了一",
                "装载后",
                "加了载荷",
            ],
        ) && !same_weight
            && !any(t, &["没装货", "未装货", "没有装货", "不装货"]);
        let more = any(
            t,
            &[
                "浮力变大",
                "浮力增大",
                "浮力会变大",
                "浮力更大",
                "浮力增加",
                "浮力越大",
                "浮力也增大",
                "浮力也变大",
                "浮力就变大",
                "浮力也会变大",
                "浮力就越大",
                "浮力也增加",
            ],
        );
        let less = any(
            t,
            &[
                "浮力变小",
                "浮力减小",
                "浮力更小",
                "浮力越小",
                "浮力反而越小",
                "浮力会变小",
            ],
        );
        let equal = any(
            t,
            &[
                "浮力相同",
                "浮力不变",
                "浮力没变",
                "浮力没有变",
                "浮力一样",
                "浮力也不变",
                "浮力都相同",
                "浮力相等",
                "浮力仍然相同",
                "浮力也没变",
                "浮力却没变",
                "相同的浮力",
                "浮力大小不变",
                "浮力大小相同",
            ],
        );
        let balanced = any(
            t,
            &[
                "浮力等于重力",
                "浮力等于船重",
                "浮力等于总重",
                "浮力和重力平衡",
                "浮力与重力平衡",
                "浮力等于它的重力",
                "浮力大小等于重力",
                "浮力=重力",
                "重力等于浮力",
                "浮力等于自身重力",
                "浮力等于物重",
                "浮力都等于重力",
                "浮力始终等于重力",
                "浮力正好等于重力",
                "浮力都等于船的重力",
                "浮力等于船的重力",
                "浮力=船重",
                "浮力与重力相等",
                "浮力和重力相等",
            ],
        );
        let denser = any(
            t,
            &[
                "密度更大",
                "密度越大",
                "密度增大",
                "密度大",
                "密度较大",
                "密度变大",
                "水更密",
                "更密的液体",
            ],
        );
        let less_volume = any(
            t,
            &[
                "排水体积减小",
                "排水体积更小",
                "排水体积变小",
                "排开较少",
                "排开更少",
                "少排水",
                "排开的水更少",
                "排开的体积更小",
                "排开的水体积更小",
                "排水体积越小",
                "排开液体的体积越小",
                "排开水的体积减小",
                "排水体积小",
                "排开更小",
            ],
        );
        let fixed = any(
            t,
            &[
                "排水体积不变",
                "排开液体的体积不变",
                "排开液体体积不变",
                "排水体积相同",
                "相同的排水体积",
                "排开水的体积相同",
                "同样的排水体积",
                "排水体积固定",
            ],
        ) || (any(t, &["完全浸没", "全部浸没", "完全没入", "完全浸入"])
            && any(
                t,
                &["体积不变", "体积相同", "固定体积", "刚性", "同一个实心球"],
            ));
        let incomparable = any(
            t,
            &[
                "绳子",
                "绳拉",
                "用力压",
                "被压",
                "外力作用",
                "触底",
                "手按",
                "沉底",
            ],
        );
        if self.has("buoyancy")
            && (any(
                t,
                &[
                    "浮力=ρgv",
                    "f浮=ρ液gv排",
                    "浮力=液体密度×重力加速度×排开液体的体积",
                    "浮力等于排开液体的重力",
                    "浮力等于物体排开的液体所受的重力",
                ],
            ) || t.contains("阿基米德原理") && self.has("displacement") && self.has("density"))
        {
            let law = any(
                t,
                &[
                    "浮力=液体密度×重力加速度×排开液体的体积",
                    "浮力等于排开液体的重力",
                    "浮力等于物体排开的液体所受的重力",
                ],
            ) && !any(t, &["不是", "不等于", "不要", "不该"]);
            self.record(
                "buoyancy_law",
                if law {
                    Finding::matched(false)
                } else {
                    Finding::unknown()
                },
            );
        }
        if floats
            && !incomparable
            && self.has("buoyancy")
            && (balanced
                || equal
                || more
                || less
                || self.has("gravity")
                    && any(
                        t,
                        &[
                            "平衡",
                            "相等",
                            "相同",
                            "关系",
                            "相比",
                            "大于",
                            "小于",
                            "不等",
                            "比较",
                            "一样大",
                            "哪个大",
                        ],
                    ))
        {
            let finding = if fixed || (more || less) && equal {
                Finding::unknown()
            } else if (same_weight && (more || less))
                || any(t, &["浮力大于重力", "浮力小于重力", "浮力不等于重力"])
            {
                Finding::conflict()
            } else if balanced || equal && same_weight {
                let mut matched = Finding::matched(equal && same_weight && balanced && reason(t));
                if equal
                    && same_weight
                    && denser
                    && any(
                        t,
                        &["只因为密度", "仅仅因为密度", "只因为海水", "浮力与重力无关"],
                    )
                {
                    matched.reasoning = Check::Conflicting;
                }
                matched
            } else {
                Finding::unknown()
            };
            self.record("float_balance", finding);
        }
        if self.has("buoyancy") && denser && fixed && !floats {
            let g_unchanged = any(
                t,
                &[
                    "重力加速度相同",
                    "重力加速度不变",
                    "同一地点",
                    "同一地方",
                    "g不变",
                    "g相同",
                ],
            );
            let f = if g_unchanged && (less || equal) {
                Finding::conflict()
            } else if g_unchanged && more {
                let mut f = Finding::matched(
                    reason(t) && any(t, &["阿基米德", "ρgv", "排开液体的重力", "排开的水更重"]),
                );
                f.application = any(t, &["球", "石块", "铁块"]);
                f
            } else {
                Finding::unknown()
            };
            self.record("fixed_volume", f);
        }
        // Distinguish a change in fluid density from the average density of
        // a hull. Explicitly comparing draft in two fluids covers the topic,
        // even when a short answer alone does not prove the reasoning.
        let liquid = any(
            t,
            &[
                "海水",
                "淡水",
                "河水",
                "咸水",
                "盐水",
                "海里",
                "江里",
                "河里",
                "水的密度",
                "液体密度",
                "液体的密度",
                "水更密",
                "液体更密",
            ],
        );
        let depth_change = any(
            t,
            &[
                "吃水变浅",
                "吃水更浅",
                "吃水会变浅",
                "吃水较浅",
                "吃水浅",
                "吃水越浅",
                "浮得高",
                "浮得更高",
                "浮得更浅",
                "水线变低",
                "水线下移",
                "浸入水中的体积越小",
            ],
        );
        if !incomparable
            && !fixed
            && denser
            && (liquid
                || !any(
                    t,
                    &["船的密度", "船体密度", "平均密度", "钢的密度", "材料密度"],
                ))
            && (self.has("displacement") || any(t, &["浮得高", "浮得更高", "吃水变浅"]))
            && (same_weight || equal || balanced)
            && (floats || t.contains("船"))
        {
            let f = if same_weight && less_volume && equal && !more && !less {
                let mut f = Finding::matched(reason(t) && balanced);
                f.application = t.contains("船");
                f
            } else {
                Finding::unknown()
            };
            self.record("float_volume", f);
        } else if !fixed
            && !incomparable
            && !loaded
            && liquid
            && (depth_change || less_volume && (equal || balanced))
            && (denser
                || any(t, &["海水", "海里", "咸水", "盐水"])
                    && any(t, &["淡水", "河水", "河里", "江里"]))
        {
            self.record("float_volume", Finding::unknown());
        }
        // A short answer may name the two fluids in its reason rather
        // than the claim. Do not infer changed force from higher draft alone.
        if self.edition == Edition::Current
            && self.has("float_volume")
            && depth_change
            && !fixed
            && !incomparable
            && !loaded
            && !equal
            && !balanced
            && higher_in_salt_water(t)
            && (t.contains('船') || same_weight || t.contains("吃水"))
            && any(t, &["因为", "所以", "由于", "导致", "原因是"])
            && (more
                || any(
                    t,
                    &[
                        "浮力比河水大",
                        "浮力比淡水大",
                        "浮力比河水更大",
                        "浮力比淡水更大",
                        "浮力比河水的大",
                        "浮力比淡水的大",
                    ],
                ))
            && !any(
                t,
                &[
                    "淡水的浮力比",
                    "河水的浮力比",
                    "不同的船",
                    "两艘船",
                    "两条船",
                    "另一艘船",
                    "不是",
                    "不可能",
                    "不更高",
                    "没有浮",
                    "不会浮",
                    "没有变大",
                    "不会变大",
                    "没变大",
                    "没有吃水",
                    "不会吃水",
                    "变重",
                    "卸货",
                    "装卸了",
                    "没有变",
                    "比原来重",
                    "变轻",
                    "还没浮稳",
                    "尚未浮稳",
                    "沉入",
                    "浸没",
                    "浸入水中",
                    "瞬间",
                    "刚入水",
                    "刚进海",
                    "波浪",
                    "下沉",
                ],
            )
        {
            let mut f = Finding::matched(false);
            f.reasoning = Check::Conflicting;
            self.record("float_volume", f);
        }
        if floats
            && !incomparable
            && !fixed
            && loaded
            && (self.has("buoyancy") || self.has("displacement"))
        {
            let f = if equal || less {
                Finding::conflict()
            } else if more {
                Finding::matched(
                    reason(t)
                        && balanced
                        && any(t, &["总重增加", "重力增大", "重量增加", "总重变大"]),
                )
            } else {
                Finding::unknown()
            };
            self.record("float_load", f);
        }
        if self.has("hull") && self.has("displacement") && any(t, &["空心", "中空", "内部有空气"])
        {
            self.record("hull_volume", Finding::unknown());
        }
    }
}
