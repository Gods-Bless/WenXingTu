//! These are explanatory schematics, not observations or primary sources.
//! Require support in both the question and the released explanation.
use super::*;

pub(super) fn plan(q: &str, a: &str, level: Level) -> Option<Diagram> {
    if has(
        q,
        "童话|象征|诗句|修辞|造句|写作文|不讲光合|不讲历史|不谈历史|不讨论溶解",
    ) {
        return None;
    }
    let wood = has(q, "树干|木头|木材|树木|小树|大树|树苗")
        && has(q, "来|生长|长大|长成|长粗|变粗|干重|增重|变重|土壤|泥土");
    let green = wood
        || has(q, "光合作用|光合产物")
        || has(q, "植物|叶子|叶片|绿叶") && has(q, "制造|养分|增重|长大|吸收二氧化碳");
    let sugar = has(q, "糖");
    let salt = has(q, "食盐|盐粒|盐水|盐溶|盐放|盐加|搅盐|盐的溶解");
    let stir = (sugar || salt) && has(q, "搅|摇动") && has(q, "溶|化开|化得|看不见|不见了");
    let silk = has(q, "丝绸之路|丝路")
        && has(
            q,
            "路网|一条|多条|线路|路线|直路|笔直|文化|交流|传|运|贸易|商人|往来|交换|联系",
        );
    let records = has(q, REGION) && has(q, HOUSEHOLD) && has(q, HARVEST);
    match (green, stir, silk, records) {
        (true, false, false, false)
            if !has(
                q,
                "夜里|夜间|晚上|黑暗|呼吸|动物|藻类|细菌|蘑菇|无光|不见光",
            ) && ![q, a].iter().any(|s| has(s, "仙人掌|绿色茎|绿色的茎|靠茎|茎进行光合|无叶|没有叶|叶片退化|水生植物|水草|藻类"))
                && has(a, "二氧化碳|CO₂|CO2")
                && has(a, "水")
                && has(a, "糖|有机物|养分")
                && has(a, "阳光|太阳光|光能|光合作用|光照")
                && has(a, "叶|植物|树")
                && !has(
                    a,
                    "无法进行光合|不会进行光合|没有光合作用|不能进行光合|阳光变成了碳|碳主要来自土|不需要水|不需要光|不需要二氧化碳|释放的是二氧化碳",
                ) =>
        {
            Some(plant(level, wood))
        }
        (false, true, false, false)
            if sugar != salt
                && !has(
                    q,
                    "升温|加热|温度变化|热水|冷水|冰水|蒸发|糖浆|糖果|肥皂|酸碱|酒精|乙醇|油|非水|碳酸|反应",
                )
                // Both curves start with fresh water and excess solid.
                && !has(q, "已饱和|已经饱和|已经达到饱和|过饱和|饱和的|饱和了|饱和溶液|饱和盐水|饱和糖水|已经溶不下")
                && has(a, "快|加速|速率|缩短")
                && !has(
                    a,
                    "搅拌会减慢|搅动会减慢|搅拌会让溶解变慢|搅拌不能加快|并不会加快|搅拌不会加快",
                )
                && has(a, "溶解|溶下|溶掉|化开")
                && has(a, "搅|摇动|混合")
                && has(a, if sugar { "糖|溶质" } else { "盐|溶质" })
                && !higher_limit(a) =>
        {
            Some(dissolve(level, sugar))
        }
        (false, false, true, false)
            if !has(q, "海上|海路|航线|现代|一带一路")
                && (!has(a, "海上|海路|航线") || has(a, "陆上|陆路|陆地|沙漠|绿洲|草原|驼队"))
                // The question already identifies the Silk Road. An answer
                // may use pronouns but still has to describe the network.
                && has(a, "丝路|丝绸之路|商路|商队|道路|路线|沿途|商人|绿洲|驿站")
                && has(
                    a,
                    "多条|许多条|很多条|路网|网络|多种路线|不同路线|不同的路线|岔路|分岔|支路|分叉|多条道路|一张网|连起来的网|交错|一张大网|多条路径|分支路线|一组路线|一系列路线|好几条|一系列|不止一条|互相连通|相互连通|交织|许多支线|不是只有一条|不只一条|不是一条|并非一条|陆路也有海路|陆路和海路",
                )
                && has(a, "贸易|商人|交流|文化|往来|物品|商品|货物")
                && !has(a, "确实只有一条|唯一通道|只运丝绸。|从来没有贸易") =>
        {
            Some(trade(level))
        }
        (false, false, false, true)
            if harvest_accounts(q, a)
                && has(a, "丰收|收成|粮食产量")
                && has(a, "借粮|缺粮|余粮|口粮")
                && has(a, "一户|一家|单户|农户|个别|家庭|每户|这户|那户|这家|那家|账本|账簿")
                && has(
                    a,
                    "不一定|未必|可以同时|能同时成立|可能同时|可以都成立|能并存|不矛盾|不必然|可以并存|并不冲突|没有矛盾|未见得",
                )
                && !has(a, "两者必然矛盾|一定是假的|说明县志造假|不能同时成立|不能并存|不能都成立|不可能同时") =>
        {
            Some(sources(level, q.contains("借粮")))
        }
        _ => None,
    }
}

// The same words describe the opposite situation when the sources trade
// places. Only label a fact that can be tied to its source within a clause.
const REGION: &str = "县志|地方志|全县|全村";
const HOUSEHOLD: &str = "账本|账簿|一户|一家|单户|这户";
const HARVEST: &str = "丰收|收成好|好收成";
fn harvest_accounts(q: &str, a: &str) -> bool {
    let scoped = |s: &str, source: &str, fact: &str| {
        s.split(['，', '。', '；', ',', ';', '\n']).any(|part| {
            fact.split('|').any(|term| {
                let Some((before, _)) = part.split_once(term) else {
                    return false;
                };
                let last = |words: &str| words.split('|').filter_map(|w| before.rfind(w)).max();
                let other = if source == REGION { HOUSEHOLD } else { REGION };
                last(source) > last(other)
            })
        })
    };
    let shortage = "借粮|缺粮|没粮|吃不饱|断粮";
    scoped(q, REGION, HARVEST)
        && scoped(q, HOUSEHOLD, shortage)
        && !has(
            q,
            "没丰收|没有丰收|未丰收|并非丰收|没有借粮|没借粮|不缺粮|并不缺粮",
        )
        && ![q, a]
            .iter()
            .any(|s| scoped(s, REGION, shortage) && scoped(s, HOUSEHOLD, HARVEST))
}

fn higher_limit(a: &str) -> bool {
    // A larger amount at an earlier time is compatible with equal plateaus.
    let equal_limit = has(a, "上限相同|上限不变|最终一样多|最后一样多|不会让上限变高");

    a.split(['，','。','！','；',',','\n']).any(|s|
        has(s,"越搅越多|提高溶解度|增大溶解度|增加溶解度|溶解度变大|溶解度会变大|能溶下更多|溶解更多|能溶更多|可以溶下更多|发生了化学变化|溶得更多|溶得越多")
        && !has(s,"不|没|无|并非|难以")
        && !(equal_limit && has(s,"同样时间内|相同时间内|短时间内|同一时刻")
             && !has(s,"溶解度|最终|上限|最后|化学变化|越搅越多")))
}

fn plant(level: Level, wood: bool) -> Diagram {
    let (title, caption) = match (wood, level) {
        (true, Level::Simple) => (
            "树怎样长出木头",
            "叶子借助阳光，用空气中的二氧化碳和水制造糖。树会用一部分糖长出木头。",
        ),
        (true, Level::Core) => (
            "从叶片到树干",
            "根吸收水和矿物质。叶片利用光能制造糖，糖运到树干后能转化为木材里的纤维素。",
        ),
        (true, Level::Deep) => (
            "木材中的碳来自哪里",
            "有机物还会被呼吸消耗。积累下来的碳主要来自空气中的二氧化碳，鲜木的质量还包括水。",
        ),
        (false, Level::Simple) => (
            "绿叶怎样制造养分",
            "叶子借助阳光，把二氧化碳和水变成糖等养分，同时放出氧气。",
        ),
        (false, Level::Core) => (
            "光合作用的原料和产物",
            "以绿树为例。光提供能量，根吸收的水运到叶片，叶片还会从空气中吸收二氧化碳。",
        ),
        (false, Level::Deep) => (
            "光合作用中的物质与能量",
            "有机物中的碳来自二氧化碳，光能转化为化学能。图中只看光合作用，未扣除呼吸消耗。",
        ),
    };
    let mut d = Diagram::new("plant", title, caption, level, 228);
    let simple = level == Level::Simple;
    d.rect((13, 165), 209, 53, SAND, NONE);
    // Radial roots and a separate blue input path for water.
    d.poly(&[(150, 79), (164, 79), (168, 168), (144, 168)], GOLD, NONE);
    for x in [105, 135, 171, 203] {
        d.line((156, 166), (x, 203), GOLD);
    }
    for (x, y, r) in [(132, 81, 35), (158, 53, 38), (184, 82, 36), (156, 94, 32)] {
        d.circle((x, y), r, MINT, NONE);
    }
    d.circle((39, 36), 25, SAND, NONE);
    d.circle((39, 36), 15, GOLD, NONE);
    d.small((39, 77), if simple { "阳光" } else { "光能" }, GOLD);
    d.arrow((72, 41), (114, 58), GOLD);
    d.small((46, 117), "二氧化碳", INK);
    d.arrow((81, 114), (113, 95), TEAL);
    d.text((158, 75), if simple { "叶片" } else { "光合作用" }, TEAL);
    d.text((44, 190), if simple { "水" } else { "根吸水" }, BLUE);
    d.arrow((77, 190), (123, 178), BLUE);
    d.arrow((134, 164), (134, 123), BLUE);
    d.arrow((209, 63), (238, 63), TEAL);
    d.rect((243, 42), 105, 42, MINT, NONE);
    d.text(
        (295, 63),
        if level == Level::Deep {
            "糖等有机物"
        } else {
            "糖"
        },
        TEAL,
    );
    if wood {
        d.arrow((295, 91), (295, 135), TEAL);
    } else {
        d.arrow((202, 111), (241, 149), BLUE);
    }
    d.rect((242, 142), 106, 42, if wood { SAND } else { SKY }, NONE);
    let target = match (wood, level) {
        (true, Level::Simple) => "木头",
        (true, Level::Core) => "木材成分",
        (true, Level::Deep) => "纤维素等",
        _ => "氧气",
    };
    d.text((295, 163), target, if wood { GOLD } else { BLUE });
    if wood && !simple {
        d.small((295, 203), "树干中积累", INK);
    }
    if level == Level::Deep {
        d.small((158, 97), "固定碳", TEAL);
    }
    d
}

fn dissolve(level: Level, sugar: bool) -> Diagram {
    let material = if sugar { "糖" } else { "盐" };
    let title = if sugar {
        "搅动对糖溶解的影响"
    } else {
        "搅动对盐溶解的影响"
    };
    if level == Level::Simple {
        let mut d = Diagram::new(
            "dissolve",
            title,
            format!(
                "假设水一样多、温度相同，{material}都多到有剩余。条越长，溶进去的{material}越多。搅动通常能让它更快溶进去。"
            ),
            level,
            224,
        );
        d.source = Some(Source::Dissolve { material });
        for (y, label, slow, fast) in [
            (23, "过了同样一小会儿", 73, 149),
            (127, "等到都溶不下更多", 222, 222),
        ] {
            d.text((180, y), label, INK);
            for (offset, action, length, color) in
                [(32, "有搅动", fast, TEAL), (63, "没搅动", slow, GOLD)]
            {
                d.small((52, y + offset), action, INK);
                d.rect((94, y + offset - 7), 222, 14, SKY, NONE);
                d.rect((94, y + offset - 7), length, 14, color, NONE);
            }
        }
        return d;
    }
    let deep = level == Level::Deep;
    let caption = if deep {
        "同温、等量水且晶体有剩余。饱和时溶解与结晶速率相等，溶解量保持稳定。曲线只示意趋势。"
    } else {
        "同温、等量水且溶质过量。搅动使颗粒周围的浓溶液更快散开，两条曲线最终达到相同上限。"
    };
    let mut d = Diagram::new(
        "dissolve",
        title,
        caption,
        level,
        if deep { 281 } else { 223 },
    );
    d.source = Some(Source::Dissolve { material });
    d.small((75, 18), format!("已溶的{material}量"), INK);
    d.arrow((28, 180), (28, 33), INK);
    d.arrow((28, 180), (337, 180), INK);
    d.small((305, 201), "时间", INK);
    d.dash((32, 52), (329, 52), GRAY);
    d.small((281, 32), "相同的上限", INK);
    // Qualitative sampled curves. The vertical axis is mass, not rate.
    for (xs, color) in [([60, 115, 173, 263], GOLD), ([39, 54, 75, 125], TEAL)] {
        let mut prev = (29, 180);
        for point in [
            (xs[0], 126),
            (xs[1], 81),
            (xs[2], 59),
            (xs[3], 52),
            (329, 52),
        ] {
            d.line(prev, point, color);
            prev = point;
        }
        d.circle((xs[3], 52), 4, color, NONE);
    }
    d.small((141, 28), "有搅动", TEAL);
    d.line((172, 68), (179, 80), GOLD);
    d.small((186, 94), "没搅动", GOLD);
    if deep {
        d.rect((15, 219), 330, 49, MINT, NONE);
        d.text((74, 244), "剩余晶体", TEAL);
        d.arrow((128, 236), (224, 236), TEAL);
        d.arrow((224, 252), (128, 252), TEAL);
        d.text((280, 244), "饱和溶液", TEAL);
    }
    d
}

fn trade(level: Level) -> Diagram {
    let caption = match level {
        Level::Simple => "货物可以在中途换人接着运。线表示可能的往来，不代表真实地理位置。",
        Level::Core => {
            "商人能分段交换货物，人们也会交流知识和技艺。这是往来关系示意，线路随时代变化。"
        }
        Level::Deep => {
            "示意一种可能。物品可以中途转手，出土地点无法证明某人走过全程。具体路线要结合沿途遗物与文献。"
        }
    };
    let mut d = Diagram::new(
        "silk-road",
        "商路相连 · 以陆上丝路为例",
        caption,
        level,
        218,
    );
    let nodes = [(45, 103), (136, 54), (155, 157), (240, 95), (315, 129)];
    for (i, j) in [(0, 1), (1, 3), (3, 4), (0, 2), (2, 3), (2, 4)] {
        d.line(
            nodes[i],
            nodes[j],
            if i == 2 || j == 2 { GOLD } else { TEAL },
        );
    }
    // Schematic hubs only. This is not a map or an assertion of a
    // particular path, direction of travel or provenance of an artifact.
    let labels = match level {
        Level::Simple => ["一座城", "沿途小镇", "绿洲", "市集", "另一座城"],
        Level::Core => ["商队出发", "沿途市镇", "绿洲补给", "交换货物", "接力远行"],
        Level::Deep => ["货物产地", "中转节点", "另一条路线", "贸易交汇", "货物出土"],
    };
    for (i, (x, y)) in nodes.into_iter().enumerate() {
        let (light, dark) = if i == 2 { (SAND, GOLD) } else { (MINT, TEAL) };
        d.circle((x, y), 16, light, dark);
        d.circle((x, y), 5, dark, NONE);
        let above = matches!(i, 0 | 1 | 3);
        d.small((x, if above { y - 31 } else { y + 31 }), labels[i], INK);
    }
    d
}

fn sources(level: Level, loan: bool) -> Diagram {
    let (left, right, caption) = match level {
        Level::Simple => (
            "一大片地方",
            "一家人",
            "一个地方收成好，也可能有一家人粮食不够。缺粮的具体原因还不知道。",
        ),
        Level::Core => (
            "整体收成",
            "家中口粮",
            "粮食收得多，不等于每户留下的粮食都多。还要比较记录的时间和范围。",
        ),
        Level::Deep => (
            "区域概况",
            "个体收支",
            "若要区分局部歉收和收支负担，可分别核对分村收成与该户租税记录。图中没有实测数量。",
        ),
    };
    let mut d = Diagram::new("sources", "题中两份记载的范围示意", caption, level, 205);
    for (x, label, sub, color, fill) in [
        (94, left, "丰收", TEAL, MINT),
        (266, right, if loan { "借粮" } else { "缺粮" }, RED, ROSE),
    ] {
        d.rect((x - 78, 12), 156, 179, fill, NONE);
        d.text((x, 37), label, color);
        d.text((x, 163), sub, INK);
    }
    // Magnifying a single household conveys different scopes. No axes
    // or scales that could be mistaken for measured quantities.
    for (x, y, r) in [
        (62, 79, 16),
        (111, 77, 16),
        (89, 114, 16),
        (132, 117, 16),
        (51, 117, 16),
        (266, 101, 32),
    ] {
        let c = if x > 180 { RED } else { TEAL };
        d.rect((x - r + 3, y - r / 3), 2 * r - 6, r, WHITE, c);
        d.poly(&[(x - r, y - r / 3), (x, y - r), (x + r, y - r / 3)], c, c);
        d.rect((x - r / 5, y + r / 6), 2 * r / 5, r / 2, c, NONE);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    const WOOD: &str = "小树长成大树，新长出来的木头是从哪里来的？";
    const LEAF: &str = "叶子在阳光下把空气中的二氧化碳和水制成糖，糖可以转化为木材。";
    const SUGAR: &str = "一直搅拌能让水溶下更多糖吗？";
    const MIX: &str = "搅拌常使糖溶解得更快，却不会提高溶解度。";
    const ROAD: &str = "丝绸之路怎样联系各地的商人？";
    const HUB: &str = "丝绸之路包括多条商路，商人分段交换货物。";
    #[test]
    fn check_both_places_and_accounts_when_the_wording_changes() {
        let q = "一户人家借粮，县志说全县丰收，可以同时成立吗？";
        let a = "一家借粮和全县丰收能同时成立，范围不同。";
        assert!(plan(q, a, Level::Core).is_some());
        assert!(plan(q, &a.replace("能同时", "不能同时"), Level::Core).is_none());
        let q = "丝绸之路只有一条路吗？";
        assert!(
            plan(
                q,
                "有许多道路连起来的网，商队在沿途的集市交换货物。",
                Level::Simple
            )
            .is_some()
        );
        let a = "丝绸之路是一组路线，商人有的穿过草原，还有的走海路。";
        assert!(plan(q, a, Level::Simple).is_some());
        assert!(plan(q, &a.replace("穿过草原", "走海路"), Level::Simple).is_none());
    }
    #[test]
    fn grounded_in_the_released_explanation() {
        for (q, a, id) in [
            (WOOD, LEAF, "plant"),
            ("植物怎样进行光合作用？", LEAF, "plant"),
            (SUGAR, MIX, "dissolve"),
            (
                "搅动会使食盐溶解更快吗？",
                "搅动通常能让盐溶解得更快。",
                "dissolve",
            ),
            (ROAD, HUB, "silk-road"),
            (
                "县志写着丰收，一户账本说借粮，矛盾吗？",
                "全县丰收与一户借粮可以同时为真。",
                "sources",
            ),
        ] {
            for level in [Level::Simple, Level::Core, Level::Deep] {
                let d = plan(q, a, level).unwrap();
                assert_eq!(d.id, id, "{q}");
                assert!(d.valid());
                assert!(plan(q, "缺少条件。", level).is_none());
            }
        }
    }

    #[test]
    fn a_mixed_network_can_use_a_labeled_land_example() {
        let q = "丝绸之路只有一条路吗？商人怎样交换货物？";
        let a = "不是只有一条路。丝绸之路是一大片互相连通的商路，有陆路，也有海路，还分出许多支线。商人常在中途的集市把货物卖给下一段路的商人，再由他们继续往前运，所以一件货可能经过很多人的手。";
        for level in [Level::Simple, Level::Core, Level::Deep] {
            let d = plan(q, a, level).unwrap();
            assert_eq!(d.id, "silk-road");
            assert!(d.title.contains("陆上") && d.valid());
            assert!(plan(q, "海上丝绸之路有多条航线，商人往来频繁。", level).is_none());
        }
    }

    #[test]
    fn ties_each_fact_to_its_own_source_even_in_reverse_order() {
        let q = "一户人家的账本说借粮度日，县志却写全县丰收，矛盾吗？";
        let a = "全县丰收与一户借粮并不矛盾。";
        let reversed = "一户丰收与全县缺粮并不矛盾。";
        assert_eq!(plan(q, a, Level::Core).unwrap().id, "sources");
        assert!(plan(q, reversed, Level::Core).is_none());
        for question in [
            "县志说全县缺粮，一户账本却说自家丰收，矛盾吗？",
            "一户丰收而全县借粮，这两件事矛盾吗？",
        ] {
            assert!(plan(question, reversed, Level::Core).is_none());
            assert!(plan(question, a, Level::Core).is_none());
        }
    }

    #[test]
    fn finite_time_difference_is_not_a_higher_plateau() {
        let answer = "搅拌使糖溶解更快。相同温度和水量下上限相同。短时间内能溶更多。";
        assert!(plan(SUGAR, answer, Level::Core).is_some());
        for wrong in [
            "最后能溶更多",
            "短时间内提高溶解度",
            "短时间内能溶更多，最终也能溶更多",
        ] {
            assert!(plan(SUGAR, &format!("{answer}{wrong}"), Level::Core).is_none());
        }
    }

    #[test]
    fn same_capacity_but_a_shorter_wait_and_two_way_exchange() {
        let simple = dissolve(Level::Simple, true);
        let bars: Vec<_> = simple
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Rect { width, fill, .. } if *fill != SKY => Some(*width),
                _ => None,
            })
            .collect();
        assert!(bars[0] > bars[1] && bars[2] == bars[3] && bars[2] > bars[0]);
        let deep = dissolve(Level::Deep, true);
        let (mut plateaus, mut arrows) = (Vec::new(), Vec::new());
        for s in deep.shapes {
            match s {
                Shape::Circle { center, .. } => plateaus.push(center),
                Shape::Line {
                    from,
                    to,
                    arrow: true,
                    stroke: TEAL,
                    ..
                } => arrows.push(to.0 - from.0),
                _ => {}
            }
        }
        assert_eq!(plateaus[0].1, plateaus[1].1);
        assert!(plateaus[0].0 > plateaus[1].0);
        assert_eq!(arrows.len(), 2);
        assert_eq!(arrows[0], -arrows[1]);
    }
    #[test]
    fn declines_competing_assumptions_and_conflicting_answers() {
        for (q, a) in [
            (
                "县志说收成不好，一户账本写借粮，有矛盾吗？",
                "一户借粮和全县收成差并不矛盾。",
            ),
            (SUGAR, LEAF),
            (WOOD, MIX),
            (ROAD, MIX),
            (SUGAR, "搅拌让糖溶解更快，还会提高溶解度。"),
            (SUGAR, "搅拌不会加快糖溶解。"),
            (WOOD, "阳光下叶片不需要二氧化碳和水就能制造糖。"),
            ("夜里植物会进行光合作用吗？", LEAF),
            (
                "仙人掌没有普通叶片，怎么进行光合作用？",
                "仙人掌主要靠绿色茎进行光合作用，叶片变成刺，茎借光能用二氧化碳和水合成糖。",
            ),
            ("水草怎样进行光合作用？", LEAF),
            (
                "这杯糖水已经饱和，再加糖搅拌，溶解会更快吗？",
                "未饱和时搅拌能让糖溶解得更快，但这杯已经饱和，不能再净溶解。",
            ),
            ("把白糖放在油里搅拌能加快溶解吗？", MIX),
            ("饱和盐水里搅拌能让盐溶得更多吗？", "搅拌通常加快盐的溶解。"),
            ("比较冷水和热水里糖的溶解，搅动有什么作用？", MIX),
            ("食盐和糖搅动后哪个溶得更多？", MIX),
            ("海上丝绸之路交流的路线？", HUB),
            ("丝绸之路这个比喻用了什么修辞？", HUB),
            (
                "县志写丰收，账本写一户借粮，能共存吗？",
                "全县丰收和一户借粮必然矛盾。",
            ),
        ] {
            assert!(plan(q, a, Level::Core).is_none(), "{q}");
        }
    }
}
