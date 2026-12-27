//! Extensions used only by the current extractor. Keep editions 1 and 2
//! reproducible so archives can be checked against the original observations.
use super::{Context, Extractor, Finding, any};

pub(super) fn glass_context(t: &str, base: Context) -> Context {
    let lens = any(t, &["眼镜", "镜片", "镜面", "护目镜"]);
    let window = any(
        t,
        &[
            "窗户",
            "窗玻璃",
            "窗子",
            "车窗",
            "玻璃窗",
            "窗上",
            "挡风玻璃",
        ],
    ) || (!lens
        && t.match_indices("玻璃").any(|(n, _)| {
            let tail = &t[n + "玻璃".len()..];
            !["瓶", "杯", "水杯", "水瓶", "罐", "镜片"]
                .iter()
                .any(|s| tail.starts_with(s))
        }));
    use Context::*;
    match (base, window, lens) {
        (Bottle, _, true) => BottleLens,
        (Bottle, true, _) => BottleWindow,
        (Dew, _, true) => DewLens,
        (Dew, true, _) => DewWindow,
        (Unspecified, true, true) => WindowLens,
        (Unspecified, true, false) => Window,
        (Unspecified, false, true) => Lens,
        _ => base,
    }
}

// One short comparison must name the two settings. A window elsewhere
// in the story cannot turn a single application into a transfer.
pub(super) fn compares(t: &str) -> bool {
    t.split(['。', '！', '!', ';', '；']).any(|span| {
        span.len() <= 600
            && matches!(
                super::water_context(span, super::Edition::Current),
                Context::Both
                    | Context::BottleLens
                    | Context::BottleWindow
                    | Context::DewLens
                    | Context::DewWindow
                    | Context::WindowLens
            )
            && any(
                span,
                &[
                    "和",
                    "与",
                    "跟",
                    "就像",
                    "像是",
                    "一样",
                    "一回事",
                    "同样",
                    "相同",
                    "也是",
                    "都",
                ],
            )
    }) && any(
        t,
        &[
            "都是",
            "都由",
            "都会",
            "同样",
            "也是",
            "一样",
            "相同",
            "一回事",
            "就像",
            "同一个原理",
        ],
    )
}

pub(super) const COOLING: &[&str] = &[
    "遇冷",
    "遇到冷",
    "遇上冷",
    "碰到冷",
    "碰上冷",
    "接触冷",
    "在冷",
    "在冰冷",
    "在冰凉",
    "接触到冷",
    "碰到冰凉",
    "遇到很冷",
    "碰到很冷",
    "遇到冰冷",
    "碰到冰冷",
    "遇到较冷",
    "遇到冰凉",
    "遇到较凉",
    "降温",
    "冷却",
    "露点",
    "变冷",
];

// A sequence of changes can express the mechanism without a conjunction.
// Require a single short, ordered explanation, not words scattered in the turn.
pub(super) fn explicit_phase_change(t: &str) -> bool {
    t.split(['。', '！', '!', '；', ';']).any(|s| {
        if s.len() > 480 || !any(s, &["空气", "达到饱和", "露点"]) {
            return false;
        }
        let Some((_, tail)) = s
            .split_once("水蒸气")
            .or_else(|| s.split_once("水蒸汽"))
            .or_else(|| s.split_once("水汽"))
        else {
            return false;
        };
        let Some((cool, _)) = tail
            .split_once("凝结")
            .or_else(|| tail.split_once("冷凝"))
            .or_else(|| tail.split_once("液化"))
        else {
            return false;
        };
        any(cool, COOLING) && !any(cool, &["不", "未", "没有"])
    })
}

fn earth_sync(t: &str) -> bool {
    // A Sun-synchronous orbit is defined by solar time, not Earth's spin.
    any(
        t,
        &[
            "地球同步卫星",
            "地球同步轨道",
            "地球静止卫星",
            "地球静止轨道",
        ],
    ) || any(t, &["同步卫星", "同步轨道"])
        && !any(
            t,
            &["太阳同步", "火星同步", "月球同步", "木星同步", "金星同步"],
        )
}

impl Extractor<'_> {
    pub(super) fn additional_concepts(&mut self) {
        let t = self.text;
        for (key, aliases) in [
            (
                "inertia_law",
                &[
                    "惯性定律",
                    "牛顿第一定律",
                    "牛顿运动第一定律",
                    "牛顿第一运动定律",
                    "牛顿第1定律",
                    "牛一律",
                ][..],
            ),
            (
                "motion_state",
                &["运动状态", "匀速直线运动", "速度不变", "保持静止"],
            ),
            ("hot_air_balloon", &["热气球", "热空气气球"]),
            (
                "rotation_period",
                &[
                    "地球自转周期",
                    "地球的自转周期",
                    "恒星日",
                    "地球自转一周",
                    "地球自转一圈",
                ],
            ),
        ] {
            if any(t, aliases) {
                self.record(key, Finding::unknown());
            }
        }
        if earth_sync(t) {
            self.record("geosynchronous", Finding::unknown());
        }
        if any(
            t,
            &["合外力", "合力为零", "合力等于零", "所受合力", "外力的合力"],
        ) {
            self.record("net_force", Finding::unknown());
        }
    }

    pub(super) fn physical_relations(&mut self, s: &str) {
        let has = |words: &[&str]| any(s, words);
        let uncertain = has(&[
            "并不是",
            "不等于",
            "不相等",
            "不同步",
            "不相同",
            "不一样",
            "可能",
            "不一定",
            "不是",
            "不保持",
            "不能",
            "不会",
            "不再",
            "反而",
            "偏大",
        ]);
        if self.has("inertia_law")
            && has(&[
                "合外力为零",
                "合力为零",
                "合外力等于零",
                "合力等于零",
                "不受外力",
                "没有受到外力",
            ])
            && has(&["静止", "匀速直线运动", "速度不变", "运动状态不变"])
        {
            let complete =
                has(&["速度不变", "运动状态不变"]) || has(&["静止"]) && has(&["匀速直线运动"]);
            if !uncertain
                && complete
                && !has(&[
                    "加速",
                    "减速",
                    "方向变化",
                    "静止不动是唯一",
                    "一定静止",
                    "必须静止",
                    "合力不为零",
                ])
            {
                self.assess("inertia_motion", s, true, true, false);
            } else if !self.has("inertia_motion") {
                self.record("inertia_motion", Finding::unknown());
            }
        }
        if has(&["热气球", "热空气气球"])
            && has(&["上升", "升空", "起升", "升起", "升起来", "飞起来"])
            && has(&["浮力", "密度"])
        {
            let lift = has(&[
                "浮力大于总重",
                "浮力超过总重",
                "浮力大于整个热气球的重力",
                "浮力比总重大",
                "浮力大于整体重力",
                "浮力超过整体重力",
                "浮力大于热气球的总重",
            ]);
            let density = has(&["加热", "受热", "变热", "升温"])
                && has(&[
                    "密度变小",
                    "密度减小",
                    "密度降低",
                    "密度下降",
                    "密度小于外界空气",
                    "密度比外面小",
                ]);
            if !uncertain && lift && !has(&["匀速上升", "悬停", "浮力不", "一定", "只要", "始终"])
            {
                self.assess("balloon_lift", s, true, density, false);
            } else if !self.has("balloon_lift") {
                self.record("balloon_lift", Finding::unknown());
            }
        }
        if earth_sync(s)
            && has(&[
                "公转周期",
                "绕地周期",
                "运行周期",
                "轨道周期",
                "绕地球一圈",
                "绕地球一周",
            ])
        {
            let matched = has(&[
                "地球自转周期",
                "地球的自转周期",
                "地球自转一周",
                "地球自转一圈",
            ]) && has(&["等于", "一样", "相等", "相同", "一致", "一样长", "相当于"])
                || has(&[
                    "为一个恒星日",
                    "是一个恒星日",
                    "等于一个恒星日",
                    "为1个恒星日",
                ]);
            if matched
                && !uncertain
                && !has(&[
                    "地球公转周期",
                    "所有同步卫星都静止",
                    "都相对地面静止",
                    "都是静止卫星",
                    "都在地面上空静止",
                    "所有同步卫星都是",
                    "周期大于",
                    "周期小于",
                    "周期短于",
                    "周期长于",
                    "一定静止",
                    "就是静止轨道",
                    "一定在赤道",
                    "一定是圆",
                    "都在赤道",
                    "完全静止",
                    "太阳日",
                    "正好24小时",
                ])
            {
                self.assess("sync_period", s, true, true, false);
            } else if !self.has("sync_period") {
                self.record("sync_period", Finding::unknown());
            }
        }
    }
}
