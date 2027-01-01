//! A diagram has to agree with both the question and the approved answer.
//! Never infer a unique direction from a word like "车" or "风" alone.
use super::*;

pub(super) fn plan(q: &str, a: &str, level: Level) -> Option<Diagram> {
    if has(
        q,
        "童话|比喻|修辞|意象|象征|拟人|诗句|续写|画家|摄影|外星球|火星上",
    ) {
        return None;
    }
    let vehicle = has(q, "公交|火车|汽车|列车|车厢|车内|车顶|高铁|地铁|车上|车里")
        && has(q, "掉|落|偏|松手|脱离")
        && has(q, "落点|落在|落到|落哪|偏|正下方|落下");
    let wind = has(q, "海边|沿海|海陆|陆风|海风|海岸|海面|海上") && has(q, "风");
    let lunar = has(q, "月相|阴晴圆缺|月亮|月球|月儿|满月|新月|弦月");
    let sun = has(
        q,
        "日落|落日|夕阳|晚霞|傍晚|落山|太阳低|日出|朝霞|清晨|太阳快下山",
    ) && has(q, "红|橙|阳光|光路|光线|空气|大气|光程|太阳光");
    if [vehicle, wind, lunar, sun]
        .into_iter()
        .filter(|x| *x)
        .count()
        != 1
    {
        return None;
    }
    if vehicle {
        return landing(q, a, level);
    }
    if wind && has(a, "风") && has(a, "陆|岸") {
        return breeze(q, a, level);
    }
    if lunar
        && has(
            q,
            "月相|阴晴圆缺|有时圆|有时弯|有时候圆|有时候弯|像小船|变圆|变弯|一会儿圆|形状|圆缺|又圆|时圆|满月和新月|新月和满月|上弦月|下弦月|月盘|亮区|亮面|月牙",
        )
        && !has(q, "白天|下午|上午|日间|中午|时间|升起|没落山|月食|日食")
        && (has(a, "绕地|绕着地|围着地|围绕地|公转")
            || has(a, "地球|我们") && has(a, "轨道|角距|相对位置|视角|朝向|正对|背对|投影"))
        && has(a, "阳光|太阳")
        && has(a, "半|亮面|受光|照亮")
        && !has(a, "月相是地球|月相是因为地球|月亮自己发光|月球自己发光")
    {
        return Some(phases(level));
    }
    if lunar
        && !has(q, "新月|月牙|眉月|残月|凸月|朔月|盈亏|阴晴圆缺")
        && has(q, "白天|下午|日间|上午|太阳还|没落山|升起|日落前|中午")
        && !has(q, "月食|日食|极昼|极夜|月光下|具体时间|几点几分")
        && has(a, "月亮|月球|月相|弦月|满月")
        && has(a, "地平线|升起|升落|在天上|天空中|在空中|挂在|反射")
        && !has(
            a,
            "白天看不到月亮|白天不可能|满月白天最|满月在中午升起|满月最容易|月亮自己发光",
        )
    {
        return Some(moon(level, has(q, "上午|满月|下弦月")));
    }
    if sun
        && has(a, "大气|空气")
        && has(a, "更长|变长|较长|更远|走得远|长得多|斜穿|斜着穿|穿过更多")
        && !has(
            a,
            "光路更短|路程更短|路程变短|光路变短|红光更容易散射|大气层本身变厚",
        )
    {
        return Some(sunlight(
            level,
            has(a, "散射|散开") && has(a, "蓝|短波"),
            has(a, "cos|余弦|天顶角|竖直方向的夹角|与竖直"),
        ));
    }
    None
}

fn sunlight(level: Level, scatter: bool, zenith: bool) -> Diagram {
    let caption = match level {
        Level::Simple if scatter => {
            "太阳低时，阳光斜着穿过更多空气，更多蓝光被散到别处，直射光就偏红。"
        }
        Level::Simple => "同一地点，阳光斜着穿过空气，要走的路更长。",
        Level::Core if scatter => "斜穿大气的路更长，更多蓝光被散射到别处，直射光偏红。",
        Level::Core => "两条光路穿过同样厚的大气，斜着走的那条更长。",
        Level::Deep if zenith => {
            "θ 是光线与竖直方向的夹角。平行层近似下，层内路程 L = H / cos θ。近地平线时须考虑地球曲率。"
        }
        Level::Deep => {
            "太阳高度角 α 从水平面量起。平行层近似下，层内路程 L = H / sin α。近地平线时须考虑地球曲率。"
        }
    };
    let mut d = Diagram::new("sunlight", "同一地点的两条光路", caption, level, 218);
    // The oblique ray has slope -1/2 from its source through both boundaries.
    let ground = (62, 178);
    d.rect((12, 78), 336, 100, SKY, NONE);
    d.line((12, 78), (348, 78), BLUE);
    d.rect((12, 178), 336, 12, MINT, NONE);
    d.line((12, 178), (348, 178), TEAL);
    for ((x, y), entry, tip, ink) in [
        ((62, 34), (62, 78), (62, 157), TEAL),
        ((318, 50), (262, 78), (86, 166), GOLD),
    ] {
        d.dash((x, y), entry, ink);
        d.circle((x, y), 15, SAND, GOLD);
        d.circle((x, y), 9, GOLD, NONE);
        d.line(tip, ground, ink);
        d.arrow(entry, tip, ink);
    }
    d.circle(ground, 4, INK, NONE);
    d.text((124, 34), "太阳高", INK);
    d.text((254, 27), "太阳低", INK);
    d.small((62, 204), "同一地点", INK);
    d.small((314, 99), "大气层", BLUE);
    let deep = level == Level::Deep;
    d.text((36, 128), if deep { "H" } else { "短" }, TEAL);
    match level {
        Level::Simple => d.text((194, 93), "长", GOLD),
        Level::Core => d.text((151, 103), "斜穿更长", GOLD),
        Level::Deep => d.text((194, 93), "L", GOLD),
    }
    if scatter {
        d.arrow((218, 100), (255, 135), BLUE);
        if level != Level::Simple {
            d.arrow((238, 90), (213, 56), BLUE);
        }
        d.small(
            (286, 151),
            if level == Level::Simple {
                "散开的蓝光"
            } else {
                "蓝光散射"
            },
            BLUE,
        );
    }
    if deep {
        if zenith {
            d.text((89, 139), "θ", INK);
        } else {
            d.text((124, 163), "α", INK);
        }
    }
    d
}

// Orbital view from the north, with the Sun to the left. These are
// illuminated hemispheres in space, not the discs seen from Earth.
fn phases(level: Level) -> Diagram {
    let mut d = Diagram::new(
        "moon-phase",
        "月相 · 两个视角",
        match level {
            Level::Simple => {
                "上图是从太空看，黄色的半边总朝着太阳。下图是从地球看，能看见的亮面有时多、有时少。"
            }
            Level::Core => {
                "上图从北侧俯视，黄半圆始终向着太阳。下图只表示亮面占比。实际轨道倾斜，满月时通常不会发生月食。"
            }
            Level::Deep => {
                "从北侧俯视，黄半圆向着太阳。从月球看，日、地两方向夹角为 i 时，地球所见月面圆盘亮区约占 (1 + cos i) / 2。忽略月食。"
            }
        },
        level,
        343,
    );
    d.text((43, 34), "阳光", GOLD);
    for y in [66, 126, 215] {
        d.arrow((17, y), (62, y), GOLD);
    }
    let earth = (186, 126);
    d.circle(earth, 88, NONE, GRAY);
    if level == Level::Deep {
        d.dash((111, 214), (186, 214), GOLD);
        d.line((161, 214), (161, 189), GOLD);
        d.line((161, 189), (186, 189), GOLD);
        d.text((145, 180), "i", GOLD);
    }
    if level != Level::Simple {
        d.dash((98, 126), (274, 126), GRAY);
        d.dash((186, 38), (186, 214), GRAY);
    }
    d.circle(earth, 26, SKY, BLUE);
    d.text(earth, "地球", INK);
    for ((x, y), (tx, ty), title) in [
        ((98, 126), (69, 158), "新月"),
        ((186, 214), (260, 210), "上弦月"),
        ((274, 126), (307, 158), "满月"),
        ((186, 38), (260, 28), "下弦月"),
    ] {
        d.circle((x, y), 15, INK, NONE);
        d.poly(
            &[
                (x, y - 15),
                (x - 8, y - 13),
                (x - 13, y - 8),
                (x - 15, y),
                (x - 13, y + 8),
                (x - 8, y + 13),
                (x, y + 15),
            ],
            SAND,
            NONE,
        );
        d.circle((x, y), 15, NONE, GOLD);
        d.text((tx, ty), title, INK);
    }
    // Separate the observer's projected bright fraction from the fixed
    // sunward hemisphere. The limb orientation on the sky is not encoded.
    d.line((16, 244), (344, 244), GRAY);
    d.small((180, 262), "从地球看 · 月面亮了多少", INK);
    for (x, label, fraction) in [
        (51, "新月", 0),
        (137, "上弦月", 1),
        (223, "满月", 2),
        (309, "下弦月", 1),
    ] {
        d.rect((x - 32, 282), 64, 14, INK, NONE);
        if fraction > 0 {
            d.rect((x - 32, 282), fraction * 32, 14, SAND, NONE);
        }
        d.rect((x - 32, 282), 64, 14, NONE, GRAY);
        d.small((x, 319), label, INK);
    }
    d
}

// Idealized 24-hour clock. All bars use the same time scale, including
// the full Moon's two intervals on either side of midnight.
fn moon(level: Level, compare: bool) -> Diagram {
    let deep = level == Level::Deep;
    let simple = level == Level::Simple && !compare;
    let caption = match level {
        Level::Simple if compare => {
            "色条表示它们大约什么时候在天上。上弦月常在下午露面，下弦月常在上午露面。"
        }
        Level::Simple => {
            "以上弦月为例，太阳还没落下，月亮就可能在天上了。月亮反射阳光，够亮才看得清。"
        }
        Level::Core => {
            "色条表示在地平线上方的大致时段。与白天重叠还不够，月面还要能从明亮的天空中分辨出来。"
        }
        Level::Deep => {
            "月球绕地球运行。上弦月在太阳以东约 90°，约晚升 6 小时。满月与太阳方向约差 180°，常在日落前后升起。"
        }
    };
    let h = if simple { 166 } else { 244 };
    let mut d = Diagram::new("moon-time", "月亮什么时候在天上", caption, level, h);
    let x = |hour| 84 + hour * 10;
    d.rect((x(6), 34), 120, h - 78, SAND, NONE);
    for (hour, label) in [
        (0, "夜半"),
        (6, "日出"),
        (12, "正午"),
        (18, "日落"),
        (24, "夜半"),
    ] {
        d.small((x(hour), 20), label, INK);
        d.dash((x(hour), 34), (x(hour), h - 44), GRAY);
    }
    for (i, (title, start, end)) in [
        ("太阳", 6, 18),
        ("上弦月", 12, 24),
        ("满月", 18, 6),
        ("下弦月", 0, 12),
    ]
    .into_iter()
    .enumerate()
    .take(if simple { 2 } else { 4 })
    {
        let y = 55 + 41 * i as i32;
        d.text((42, y), title, INK);
        let fill = if i == 0 { GOLD } else { TEAL };
        if start < end {
            d.rect((x(start), y - 7), x(end) - x(start), 14, fill, NONE);
        } else {
            d.rect((x(0), y - 7), x(end) - x(0), 14, fill, NONE);
            d.rect((x(start), y - 7), x(24) - x(start), 14, fill, NONE);
        }
    }
    if deep {
        d.arrow((x(6), 76), (x(12), 76), INK);
        d.small((301, 76), "约6小时", INK);
    }
    if simple {
        d.rect((x(12), 40), 60, 73, NONE, RED);
        d.small((229, 140), "下午这段时间重叠", RED);
    } else {
        d.small(
            (180, 222),
            if deep {
                "中低纬度简图 · 金色底纹为白天"
            } else {
                "金色底纹为白天 · 实际时刻随季节和地点变化"
            },
            GRAY,
        );
    }
    d
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Travel {
    Faster,
    Steady,
    Slower,
}

fn motion(q: &str, a: &str) -> Option<Travel> {
    if has(
        q,
        "起步|从静止|零初速|初速为零|倒着|停着|原地|相对地面静止|刚启动|刚开动",
    ) || has(
        a,
        "初速度为零|初速为零|初速度是零|从静止|没有水平初速|水平位移为零",
    ) || !has(q, "水滴|滴水|小球|球|松手|脱离|掉下|掉落")
        || has(
            q,
            "转弯|转向|弯道|倒车|倒退|后退|上坡|下坡|抛|扔|跳|推|风|加速度|不加速|不减速|停止加速|改为|向前飞|不忽略|阻力很大|向后飞",
        )
        || has(q, "考虑空气|考虑阻力|计入空气|计入阻力") && !has(q, "不考虑|不计入|无需考虑")
        || !has(a, "速度|车速|惯性|同速|前进|向前运动")
    {
        return None;
    }
    // A mixed or contradictory account should not be illustrated.
    let ahead = has(
        a,
        "前侧|偏前|前面|前方|靠前|偏车头|偏向车头|往车头|向车头偏",
    );
    let behind = has(
        a,
        "后侧|偏后|后面|后方|靠后|偏车尾|偏向车尾|往车尾|向车尾偏",
    );
    match (
        has(q, "加速|提速"),
        has(q, "减速|刹车|急停"),
        has(q, "匀速|等速|车速不变"),
    ) {
        (true, false, false) if behind && !ahead => Some(Travel::Faster),
        (false, true, false) if ahead && !behind => Some(Travel::Slower),
        (false, false, true)
            if has(a, "正下方|没有偏移|不会偏|不偏|没有水平偏移")
                && ((!ahead && !behind)
                    || has(
                        a,
                        "不偏前也不偏后|不靠前也不靠后|不会偏前也不会偏后|不在前面也不在后面",
                    ))
                && !has(a, "不在正下方|不会落在正下方") =>
        {
            Some(Travel::Steady)
        }
        _ => None,
    }
}

// The same comparison drives the floor marker and both ground displacements.
// The illustrative distances do not encode a measured speed or acceleration.
fn displacements(m: Travel) -> (i32, i32) {
    let vehicle = match m {
        Travel::Faster => 204,
        Travel::Steady => 140,
        Travel::Slower => 76,
    };
    (140, vehicle)
}

fn landing(q: &str, a: &str, level: Level) -> Option<Diagram> {
    let m = motion(q, a)?;
    let (object, vehicle) = displacements(m);
    let offset = object - vehicle;
    let label = match m {
        Travel::Faster => "偏车尾",
        Travel::Steady => "正下方",
        Travel::Slower => "偏车头",
    };
    let caption = match level {
        Level::Simple => match m {
            Travel::Faster => "物体离开时也在往前走。车越走越快，物体就落在车上原位置的后方。",
            Travel::Steady => "车和物体往前走得一样远，所以物体落在车上原位置的正下方。",
            Travel::Slower => "车慢了下来，物体还按原来的速度往前走，所以落在车上原位置的前方。",
        },
        Level::Core => {
            "松开时物体与车水平同速。忽略空气影响，物体保持水平速度。下图从地面比较同一时间里两者前进的距离。"
        }
        Level::Deep => match m {
            Travel::Faster => {
                "以前进为正。水平初速相同、忽略阻力，物体水平位移减车的位移为负。若车恒加速 a > 0，相对位移为 −at²/2。"
            }
            Travel::Steady => {
                "忽略阻力，物体和车对地水平位移均为 vt，差为零。物体对地走抛物线，在车厢里竖直下落。"
            }
            Travel::Slower => {
                "以前进为正。水平初速相同、忽略阻力，物体水平位移减车的位移为正。若车以大小 a 匀减速，停车前相对位移为 at²/2。"
            }
        },
    };
    let mut d = Diagram::new(
        "vehicle",
        "从车里看落点",
        caption,
        level,
        if level == Level::Simple { 191 } else { 296 },
    );
    d.text(
        (86, 23),
        match m {
            Travel::Faster => "车在加速",
            Travel::Steady => "车速不变",
            Travel::Slower => "车在减速",
        },
        INK,
    );
    d.small((241, 23), "车头方向", TEAL);
    d.arrow((280, 23), (331, 23), TEAL);
    d.poly(
        &[(21, 50), (309, 50), (339, 96), (339, 157), (21, 157)],
        SKY,
        BLUE,
    );
    d.poly(&[(282, 62), (301, 62), (322, 96), (282, 96)], WHITE, BLUE);
    for x in [72, 285] {
        d.circle((x, 162), 16, INK, NONE);
        d.circle((x, 162), 7, WHITE, NONE);
    }
    d.dash((180, 66), (180, 149), GRAY);
    if offset == 0 {
        d.rect((143, 98), 74, 26, SKY, NONE);
    }
    d.circle((180, 66), 6, GOLD, NONE);
    d.small((132, 66), "松开处", INK);
    d.text((180 + offset, 111), label, TEAL);
    if offset != 0 {
        d.circle((180, 149), 4, WHITE, GRAY);
        d.arrow((180, 131), (180 + offset, 131), TEAL);
    }
    d.circle((180 + offset, 149), 7, TEAL, NONE);
    if level != Level::Simple {
        d.small(
            (180, 205),
            if level == Level::Deep {
                "对地水平位移 · 物体减车"
            } else {
                "从地面看 · 同一段时间"
            },
            GRAY,
        );
        d.line((89, 221), (89, 281), GRAY);
        for (i, (name, dist, color)) in [("物体", object, TEAL), ("车", vehicle, BLUE)]
            .into_iter()
            .enumerate()
        {
            let y = 234 + 34 * i as i32;
            d.text((48, y), name, INK);
            d.arrow((89, y), (89 + dist, y), color);
        }
        if level == Level::Deep {
            if offset != 0 {
                d.dash((89 + object, 234), (89 + object, 268), GRAY);
            }
            d.text(
                (322, 251),
                if offset < 0 {
                    "< 0"
                } else if offset > 0 {
                    "> 0"
                } else {
                    "= 0"
                },
                INK,
            );
        }
    }
    Some(d)
}

// Check explicit descriptions of air flow. In the same half of the
// cycle the near-surface and return flows must have opposite directions.
fn consistent_flow(a: &str) -> bool {
    let mut day = None;
    for part in a.split(['，', '。', '\n', '；', '：', ',']) {
        if has(part, "白天|日间|午后|中午") {
            day = Some(true)
        }
        if has(part, "夜里|夜间|夜晚|晚上|入夜") {
            day = Some(false)
        }
        let Some(daytime) = day else { continue };
        if daytime && has(part, "海面更热|陆地更冷|海水更暖|陆地的风会往海|陆风吹向海")
            || !daytime && has(part, "海面更冷|陆地更热|陆地更暖|海风吹向陆")
        {
            return false;
        }
        if let Some((_, tail)) = part.split_once(['从', '由']) {
            let (Some(sea), Some(land)) = (tail.find('海'), tail.find(['陆', '岸'])) else {
                continue;
            };
            if !has(tail, "向|往|流到|吹到") {
                continue;
            }
            let above = has(part, "高空|上空|上层|回流") && !has(part, "地面|地表|低空|底层");
            if (sea < land) != (daytime != above) {
                return false;
            }
        }
    }
    true
}

fn breeze(q: &str, a: &str, level: Level) -> Option<Diagram> {
    if !has(q, "白天|夜晚|晚上|夜里|夜间|海陆风|海风|陆风|昼夜|日夜")
        || has(
            q,
            "台风|季风|强风|龙卷风|天气预报|反常|如果|假设|假如|偏偏|反而|海面比陆地热|海水比陆地热|异常|比海面凉",
        )
        || !has(a, "海|水面")
        || !has(a, "升温|降温|热|冷|温差|变暖")
        || !has(a, "上升|升起|气压|往上|升高|流向|吹向|吹到")
        || !consistent_flow(a)
    {
        return None;
    }
    let day = has(a, "白天|午后|中午|日间|海风|海陆风");
    let night = has(a, "夜里|夜间|夜晚|晚上|入夜|陆风");
    if !day && !night {
        return None;
    }
    let deep = level == Level::Deep;
    let simple = level == Level::Simple;
    let mut d = Diagram::new(
        "sea-breeze",
        "海岸边的局地风",
        match level {
            Level::Simple => {
                "陆地升温、降温都比海水快。较暖一侧的空气上升，较凉一侧的空气从近地面补过来。"
            }
            Level::Core => {
                "这里的高、低是同一时段两地的相对气压。近地面风由高压一侧吹向低压一侧，水陆温差反转时风向可能反转。"
            }
            Level::Deep => {
                "暖侧空气上升，高空流出使整根空气柱质量减少，地面气压相对较低。高空回流与近地面风相反。背景风强时局地环流可能不明显。"
            }
        },
        level,
        if simple { 194 } else { 226 },
    );
    for daylight in [true, false] {
        if (daylight && !day) || (!daylight && !night) {
            continue;
        }
        let (cx, span) = if day && night {
            (if daylight { 94 } else { 266 }, 40)
        } else {
            (180, 84)
        };
        let sea = cx - span;
        let land = cx + span;
        let (warm, cool) = if daylight { (land, sea) } else { (sea, land) };
        d.text((cx, 23), if daylight { "白天" } else { "夜里" }, INK);
        d.rect((sea - span, 139), 2 * span, 44, SKY, NONE);
        d.rect((cx, 139), 2 * span, 44, MINT, NONE);
        d.line((sea - span, 139), (cx, 139), BLUE);
        d.line((cx, 139), (land + span, 139), TEAL);
        d.text((sea, 161), "海面", BLUE);
        d.text((land, 161), "陆地", TEAL);
        d.small((warm, 122), "较暖", RED);
        d.small((cool, 122), "较凉", BLUE);
        d.arrow((cool, 100), (warm, 100), TEAL);
        d.arrow((warm, 91), (warm, 54), RED);
        if level != Level::Simple {
            d.arrow((cool, 54), (cool, 91), BLUE);
            d.small((warm, 202), "低压", RED);
            d.small((cool, 202), "高压", BLUE);
        }
        if deep {
            d.arrow((warm, 46), (cool, 46), BLUE);
        }
    }
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIND: &str = "白天海边风从哪吹？为什么夜里会反过来？";
    const CYCLE: &str = "白天陆地升温快，空气上升，地面风从海面吹向陆地。夜晚高空回流从海面上空流向陆地上空，地面风从陆地吹向海面。";
    const FASTER: &str = "车顶一滴水恰好在公交车开始加速时脱离，落点在哪里？";
    const STEADY: &str = "匀速直行的列车里小球落在哪里？";
    const BRAKE: &str = "火车刹车时小球松手，落点在哪里？";

    #[test]
    fn levels_are_bounded_with_distinct_explanations() {
        for (q, a, id) in [
            (
                "太阳快落山时，阳光穿过空气的路为什么变长？",
                "傍晚阳光会斜着穿过大气，路径更长。",
                "sunlight",
            ),
            (
                "为什么晚霞偏红？",
                "斜穿空气时更多蓝光被散射到别处。",
                "sunlight",
            ),
            (
                "月球为什么有阴晴圆缺？",
                "月球绕地球公转，太阳照亮的一半中我们看到的比例不同。",
                "moon-phase",
            ),
            (
                "为什么从地球上看，新月到上弦月的轨道角度中点，月盘亮区不是四分之一？",
                "太阳照亮月球的一半，从地球视角看晨昏圈投影到月盘上是半椭圆，45°角距对应亮区约14.6%。",
                "moon-phase",
            ),
            (
                "为什么从地球上看，新月到上弦月的轨道角度中点，月盘亮区不是四分之一？",
                "因为月亮被太阳照亮的永远是半个球，但我们看到多少，取决于这半个球有多少正对着我们。新月到上弦的轨道角度中点，亮的那半个球大多背对我们，这时月盘上大约只有14.6%是亮的。",
                "moon-phase",
            ),
            (
                "太阳还没落山为什么能看到月亮？",
                "月球有时在地平线上方，月面反射太阳光。",
                "moon-time",
            ),
            (WIND, CYCLE, "sea-breeze"),
            (FASTER, "由于惯性，水滴偏车尾。", "vehicle"),
            (STEADY, "速度没变，就落在正下方。", "vehicle"),
            (BRAKE, "小球保持原来的速度，落点偏前。", "vehicle"),
        ] {
            let mut seen = vec![];
            for level in [Level::Simple, Level::Core, Level::Deep] {
                let d = plan(q, a, level).unwrap_or_else(|| panic!("{q}"));
                assert_eq!(d.id, id);
                assert!(d.valid());
                assert!(!seen.contains(&d.caption));
                seen.push(d.caption);
            }
        }
    }

    #[test]
    fn unsupported_motion_or_wrong_direction_does_not_draw() {
        for (q, a) in [
            (
                "公交车从静止起步，一滴水从车顶掉落，落点在哪？",
                "车向前运动，水滴落点偏后。",
            ),
            (
                "白天海边如果海面比陆地热，风怎么吹？",
                "白天海面更热，空气上升，陆地的风会往海面吹。",
            ),
            (
                "新月时白天看得见月亮吗？",
                "新月时月亮和太阳一起升起，难以看见。",
            ),
            (
                "白天看得见月亮，傍晚阳光穿过大气的路为什么更长？",
                "月亮反射阳光。傍晚斜穿大气，光路变长。",
            ),
            (FASTER, "因为惯性落点偏前。"),
            (FASTER, "保持速度，落点偏车尾，所以在漏点前面。"),
            (BRAKE, "因为惯性落在后面。"),
            (STEADY, "匀速小球落在正下方的后面，取决于车速。"),
            ("公交车先加速后减速，水滴落在哪？", "惯性使落点偏后。"),
            ("车顶的小球向后抛出，刹车后落点在哪？", "惯性使落点偏前。"),
            (WIND, "白天海边温差大，地面风从陆地吹向海面，暖流上升。"),
            (
                WIND,
                "夜晚高空回流从陆地上空流向海面上空，海边冷热和气压决定风向。",
            ),
            ("白天能看到月球吗？", "满月在中午升起，月亮自己发光。"),
            ("傍晚的阳光为何偏红？", "傍晚阳光经过大气的路程更短。"),
            ("晚霞红是用了什么修辞？", "斜穿大气，蓝光散射。"),
        ] {
            assert!(plan(q, a, Level::Deep).is_none(), "{q}");
        }
    }

    #[test]
    fn the_angle_in_the_ray_diagram_matches_the_definition() {
        for (extra, expected) in [
            ("与竖直方向的夹角增大，按余弦计算。", "cos θ"),
            ("太阳高度角变小。", "sin α"),
        ] {
            let a = format!("阳光斜穿空气，穿过大气的路程更长。{extra}");
            let d = plan("日落时的阳光穿过空气为什么更远？", &a, Level::Deep).unwrap();
            assert!(d.caption.contains(expected));
        }
    }

    #[test]
    fn all_moon_positions_have_the_same_sunward_side() {
        let phase = phases(Level::Deep);
        let disks: Vec<_> = phase
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Polygon {
                    points, fill: SAND, ..
                } => Some(points),
                _ => None,
            })
            .collect();
        assert_eq!(disks.len(), 4);
        for half in disks {
            assert!(half.iter().all(|p| p.0 <= half[0].0));
            assert_eq!(half[0].0 - half[3].0, 15);
        }
    }
    #[test]
    fn diagram_directions_follow_the_selected_frame() {
        for (travel, side) in [
            (Travel::Faster, -1),
            (Travel::Slower, 1),
            (Travel::Steady, 0),
        ] {
            let (object, vehicle) = displacements(travel);
            assert_eq!((object - vehicle).signum(), side);
        }
        let d = plan(WIND, CYCLE, Level::Deep).unwrap();
        let arrows = d
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line {
                    from: (x, y),
                    to: (xx, yy),
                    arrow: true,
                    ..
                } if y == yy => Some((*y, (xx - x).signum())),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(arrows, [(100, 1), (46, -1), (100, -1), (46, 1)]);
    }
}
