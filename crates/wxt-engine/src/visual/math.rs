//! Geometric constructions and search invariants. The prose selects a
//! construction, never its markup. Sketches use no made-up problem data.
use super::*;

pub(super) fn plan(q: &str, a: &str, level: Level) -> Option<Diagram> {
    let area = has(q, "三角形")
        && has(
            q,
            "面积|底和高|底边|垂足|三角形的高|高怎么|高在哪|高是|高在|高为什么|高画|画高",
        );
    let search = has(q, "二分查找|二分搜索|折半查找");
    let approaching = has(q, "长宽越接近|长和宽越接近|长与宽越接近")
        && has(q, "越大")
        && has(q, "四边|四条边|周长|四周|一圈")
        && !has(q, "梯形|菱形|平行四边形|三角形");
    let rectangle =
        has(q, "长方形|矩形") || (approaching && has(q, "围栏") && has(a, "长方形|矩形|正方形"));
    let maximum = rectangle && has(q, "面积") && (has(q, "最大|尽量大|最优") || approaching);
    match (area, search, maximum) {
        (true, false, false) => triangle(q, a, level),
        (false, true, false) => binary(q, a, level),
        (false, false, true) => perimeter(q, a, level),
        _ => None,
    }
}

fn numeric(s: &str) -> bool {
    s.chars().any(char::is_numeric)
}

fn adds_bases(a: &str) -> bool {
    ["两条底相加", "两条底边相加", "底合起来"]
        .iter()
        .any(|term| {
            a.match_indices(term).any(|(i, _)| {
                let before = a[..i].trim_end_matches('把');
                ![
                    "不是",
                    "不要",
                    "不能",
                    "并非",
                    "不应",
                    "不可",
                    "不能将",
                    "无需",
                ]
                .iter()
                .any(|negation| before.ends_with(negation))
            })
        })
}

fn triangle(q: &str, a: &str, level: Level) -> Option<Diagram> {
    // An unscaled construction would suggest the wrong shape for a
    // prescribed triangle. Only accept the divisor in the usual formula.
    let a = &a.replace([' ', '　', '*'], "");
    if numeric(
        &q.replace([' ', '　'], "")
            .replace("除以2", "")
            .replace("÷2", ""),
    ) || has(
        q,
        "直角三角形|等边|等腰|相似|三角形不等式|三角形的周长|立体|棱锥|分成|平方厘米|厘米|分米|最长边|最长的边|钝角顶点|钝角的顶点|三条高",
    ) || !has(a, "底")
        || !has(a, "高")
        || adds_bases(a)
        || has(
            a,
            "顶点落在延长线|高就是斜边|高一定在内部|不除以|不需要除以|不用除以|不必除以|不能除以|不是一半|不能拼成平行四边形|三角形面积等于底乘高的两倍|三角形面积是底乘高的两倍|三角形面积等于底加高",
        )
    {
        return None;
    }
    // Mentioning two copies alone is not permission to reveal the result.
    let half = has(a, "一半|除以二|除以2|÷2|二分之一|/2|½");
    if has(q, "面积") && !has(q, "高|底|垂足") && !half {
        return None;
    }
    let pair = has(q, "面积|拼") && has(a, "平行四边形") && half;
    if !pair && !has(a, "垂直|垂线|垂足|直角|延长线") {
        return None;
    }
    // An extension in a question may be a misconception. Do not infer
    // the position of the foot from it, or change geometry with grade.
    let acute = q.contains("锐角");
    let obtuse = q.contains("钝角");
    let inside = has(
        &a.replace("不在三角形内部", "")
            .replace("不在三角形里面", ""),
        "内部|里面|内侧|最长边|钝角顶点|钝角的顶点",
    );
    let extension = has(a, "延长线|垂足在外|外面|外边|外部");
    if (acute && obtuse)
        || (acute && extension)
        || (obtuse && inside)
        || (inside && extension)
        || (extension
            && a.split(['，', '。', '；', '\n']).any(|part| {
                has(part, "延长线|外边|外面|外部")
                    && has(part, "不会落在|不会在|不在|不能在|不可能在|不是在")
            }))
        || (has(q, "延长线|垂足在外|外面|外边|外部") && !extension && !inside)
    {
        return None;
    }
    let outside = obtuse || extension;
    let caption = match (pair, level, outside) {
        (true, Level::Simple, _) => {
            "两份一样大的三角形拼成一个平行四边形。原来的一份占一半。歪了也这样算，大小还要看底和高。"
        }
        (true, _, true) => "垂足可以落在底边的延长线上。公式始终成立，面积数值取决于底与高的乘积。",
        (true, Level::Deep, _) => "绕斜着的公共边的中点转半圈，两条底分别是平行四边形的一组对边。",
        (true, _, _) => {
            "绕两块图形的公共边中点转半圈。拼好后同底等高。若原三角形的高改变，底不变时面积也会变。"
        }
        (false, _, true) => "把底边所在的直线延长，顶点到这条直线的垂直距离仍然是高。",
        (false, Level::Simple, _) => "选好底边，从对面的顶点向底边所在的直线垂直量下去。",
        (false, _, _) => "选哪条边作底，就从对面的顶点向这条边所在直线作垂线。",
    };
    let formula = pair && level != Level::Simple;
    let mut d = Diagram::new(
        "triangle",
        if pair {
            "两个三角形的拼合"
        } else {
            "底与对应的高"
        },
        caption,
        level,
        if formula {
            258
        } else if pair {
            222
        } else {
            198
        },
    );
    d.source = Some(Source::Triangle { pair, outside });
    let (x0, x1, top) = match (pair, outside) {
        (true, true) => (34, 166, 196),
        (true, false) => (62, 206, 124),
        (false, true) => (54, 243, 304),
        (false, false) => (68, 280, 114),
    };
    let left = (x0, 149);
    let right = (x1, 149);
    let apex = (top, 39);
    let foot = (top, 149);
    d.poly(&[left, right, apex], MINT, TEAL);
    if pair {
        // Exactly the central reflection through the midpoint of BC.
        let opposite = (x1 + top - x0, 39);
        d.poly(&[apex, right, opposite], SAND, GOLD);
        d.line(apex, right, INK);
        d.text((if outside { 122 } else { 100 }, 122), "①", TEAL);
        d.text((if outside { 253 } else { 211 }, 67), "②", GOLD);
        d.small((90, 202), "① 原三角形", TEAL);
        d.small((243, 202), "② 转半圈的副本", GOLD);
    }
    if outside {
        d.dash(right, (top + 21, 149), GRAY);
    }
    d.dash(apex, foot, BLUE);
    d.line((top, 138), (top + 11, 138), BLUE);
    d.line((top + 11, 138), (top + 11, 149), BLUE);
    d.circle(apex, 4, INK, NONE);
    d.circle(foot, 3, BLUE, NONE);
    d.small((top, 19), "顶点", INK);
    let symbolic = level == Level::Deep;
    d.text(
        ((x0 + x1) / 2, 171),
        if symbolic { "底 b" } else { "底" },
        TEAL,
    );
    d.text(
        if outside {
            (top + 26, 84)
        } else {
            (top + 21, 108)
        },
        if symbolic { "高 h" } else { "高" },
        BLUE,
    );
    if !pair && (outside || level != Level::Simple) {
        d.small((top, 171), "垂足", BLUE);
    }
    if formula {
        d.text(
            (180, 237),
            if symbolic {
                "S = b × h ÷ 2"
            } else {
                "三角形面积 = 底 × 高 ÷ 2"
            },
            INK,
        );
    }
    Some(d)
}

fn binary(q: &str, a: &str, level: Level) -> Option<Diagram> {
    // One step, both possible continuations. Cards stand for positions
    // rather than sample values, so no invented sequence or target.
    let unsupported = "降序|递减|从大到小|由大到小|从高到低|由高到低|逆序|第一个出现|最后一个出现|左边界|右边界|旋转数组|偶数个|偶数项|长度为偶数|两个中间|中间两个";
    // A short contrast ("降序时方向相反") does not change a worked
    // ascending example. Do not silently reverse any other order.
    let contrast = if has(a, "从小到大|升序") {
        a.replace("，比较方向相反", "时比较方向相反")
            .replace("，方向相反", "时方向相反")
            .split(['，', '。', '；', ',', '\n'])
            .filter(|clause| {
                !(has(clause, "降序")
                    && has(clause, "相反|反过来|反过来的")
                    && !has(clause, "左|右|中间"))
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        a.to_owned()
    };
    if reversed_elimination(a)
        || numeric(q)
        || has(q, "第一个|最后一个|偶数|边界")
        || has(q, unsupported)
        || has(&contrast, unsupported)
        || !has(a, "有序|排序|排好|从小到大|按大小|按顺序|从低到高|升序")
        || !has(a, "中间|中点|正中|中位|中项")
        || !has(
            a,
            "一半|半边|半段|半区|折半|左边|右边|左侧|右侧|左右|左半|右半|减半",
        )
        || has(
            a,
            "不需要有序|不必有序|无需有序|随意排列也|不排序也可以|升序时往反方向|小于中间值就往右|大于中间值就往左|目标比中间值大时就向左|目标比中间值小时就向右|目标更大就往左|目标更小就往右|目标比中间值大时保留左|目标比中间值小时保留右",
        )
    {
        return None;
    }
    let deep = level == Level::Deep && has(q, "翻倍|一倍|效率|次数|省事|快|复杂度|规模|比较几次");
    let simple = level == Level::Simple;
    let mut d = Diagram::new(
        "binary-search",
        "有序查找 · 比较中间值",
        if simple {
            "每格代表一个排好序的数。先看中间，下一轮只在带点的格子里找。"
        } else if deep {
            "未命中时，保留的候选每轮至多剩一半。实际查找也可能第一轮就命中。"
        } else {
            "没有命中时，中间这格也能排除。图中原来有七格，下一轮只需查找带点的三格。"
        },
        level,
        if deep { 270 } else { 218 },
    );
    d.source = Some(Source::Search);
    d.small((180, 19), "另举七格为例 · 从小到大排列", GRAY);
    for (row, y) in [53, 108, 163].into_iter().enumerate() {
        d.small((49, y), ["先比较", "目标较小", "目标较大"][row], INK);
        for i in 0..7 {
            let x = 108 + 36 * i;
            let keep = (row == 1 && i < 3) || (row == 2 && i > 3);
            let (fill, edge) = if row == 0 && i == 3 {
                (SAND, GOLD)
            } else if keep {
                (MINT, TEAL)
            } else {
                (WHITE, GRAY)
            };
            d.rect((x - 15, y - 15), 30, 30, fill, edge);
            if keep {
                d.circle((x, y), 5, TEAL, NONE);
            }
            if row == 0 && i == 3 {
                d.small((x, y), "中", GOLD);
            } else if row != 0 && i == 3 && !simple {
                d.line((x - 6, y - 6), (x + 6, y + 6), RED);
                d.line((x + 6, y - 6), (x - 6, y + 6), RED);
            }
        }
    }
    d.small(
        (180, 201),
        if simple {
            "和中间一样大，就找到了"
        } else {
            "目标等于中间值时，本轮命中"
        },
        INK,
    );
    if deep {
        d.line((28, 220), (332, 220), GRAY);
        d.text((180, 246), "候选数上限    n → n/2 → n/4 → …", TEAL);
    }
    Some(d)
}

// An ascending worked example can contradict the general rule immediately
// above it. Only test direct, unnegated elimination claims in that example.
pub(crate) fn reversed_elimination(a: &str) -> bool {
    if !has(a, "升序|从小到大") {
        return false;
    }
    a.split(['。', '；', '\n', '!', '！']).any(|part| {
        if has(part, "降序|反例|不能|不是|不该|错误|不应|不要|不对") {
            return false;
        }
        for (size, side) in [("小", "左"), ("大", "右")] {
            for subject in [
                "目标比它",
                "目标比中间值",
                "目标比中间元素",
                "目标比中间的数",
                "目标更",
            ] {
                let Some((_, then)) = part.split_once(&format!("{subject}{size}")) else {
                    continue;
                };
                let Some((condition, rejected)) = then.split_once("排除") else {
                    continue;
                };
                if condition.chars().count() > 6 {
                    continue;
                }
                let rejected = rejected.split(['，', ',']).next().unwrap_or("");
                if rejected.contains(side) && !has(rejected, "不|还是|吗|？") {
                    return true;
                }
            }
        }
        false
    })
}

// Both side and area must be stated in the correct units. A worked
// comparison can contain other rectangles. Check these separately, so a
// true number in an example cannot substantiate a false optimum.
// Return the verified offset from the square, so the comparison in the
// diagram matches the one the learner just read.
fn square_measures(
    a: &str,
    unit: &str,
    side: i32,
    mut comparison_step: Option<i32>,
) -> Option<i32> {
    let mut has_side = false;
    let mut has_area = false;
    // Only strip formatting delimiters. Never interpret TeX, arbitrary
    // commands or HTML. Unknown measurements still invalidate the drawing.
    let mut clean = a.replace([' ', '　', '*', '$'], "");
    for delimiter in [r"\(", r"\)", r"\[", r"\]"] {
        clean = clean.replace(delimiter, "");
    }
    // Explicit examples can also start after a comma in the same sentence.
    let a = clean
        .replace("，比如", "。比如")
        .replace("，例如", "。例如")
        .replace("，比较", "。比较")
        .replace("，对比", "。对比")
        .replace(r"\times", "×")
        .replace('＝', "=")
        .replace('＋', "+");
    if has(
        &a,
        "不是正方形|非正方形|正方形不可行|不满足|无法取到|不能取到|不可能|不成立|错误|不对|不等于|米²|米³|米的平方|米/|cm|毫米|千米|分米",
    ) || a.match_indices('m').any(|(i, _)| {
        a[..i].ends_with(|c: char| c.is_ascii_digit()) && !a[i + 1..].starts_with('=')
    }) || (unit == "米" && a.contains("厘米"))
    {
        return None;
    }
    let mut square = has(
        &a,
        "正方形|长宽相等|长和宽相等|长等于宽|长宽各|长和宽都|长与宽相等|两边相等|长和宽各|长与宽都|长宽都",
    );
    for sentence in a.split(['。', '；', ';', '\n']) {
        let mut length = false;
        let mut width = false;
        let mut comparison = Vec::new();
        let optimum = has(sentence, "最大|最优|最多|上限|最合算|最划算");
        for (i, _) in sentence.match_indices('米') {
            let before_unit = sentence[..i + '米'.len_utf8()].strip_suffix(unit)?;
            let area = before_unit.strip_suffix("平方");
            let before = area.unwrap_or(before_unit);
            let prefix = before.trim_end_matches(|c: char| c.is_ascii_digit());
            let digits = &before[prefix.len()..];
            // Letters such as "x 厘米" express a variable, not a measurement.
            if digits.is_empty() {
                if before.ends_with(['x', 'y', 'd', 'a', 'b', '几', '少', '数', '整', '的'])
                    || (area.is_some() && before.ends_with("的是"))
                    || before
                        .trim_end_matches(['都', '均', '是', '为', '取', '用', '按', ':', '：'])
                        .ends_with("单位")
                {
                    continue;
                }
                return None;
            }
            let Ok(value) = digits.parse::<i32>() else {
                return None;
            };
            if digits.starts_with('0')
                || value > 10000
                || prefix.ends_with(['.', '．', '/', '负', '-', '−', '点', '约', '余', '非', '≠'])
                || ["不是", "并非", "不到", "分之", "约为"]
                    .iter()
                    .any(|term| prefix.ends_with(term))
                || (prefix.ends_with("大于") || prefix.ends_with("超过"))
                    && !prefix.ends_with("不超过")
                    && !prefix.ends_with("不大于")
            {
                return None;
            }
            let clause = prefix.rsplit(['，', ',']).next().unwrap_or_default();
            // Do not use a correct result to bless a contradictory product.
            // This also recognizes a comparison written as "6×4=24平方米".
            if area.is_some()
                && let Some(expr) = clause.strip_suffix('=')
                && let Some((left, right)) = expr.rsplit_once('×')
                && let Ok(y) = right.parse::<i32>()
                && let Some(digits) = left
                    .rsplit(|c: char| !c.is_ascii_digit())
                    .next()
                    .filter(|s| !s.is_empty())
            {
                let Ok(x) = digits.parse::<i32>() else {
                    return None;
                };
                if left[..left.len() - digits.len()].ends_with(['.', '．', '-', '−', '/'])
                    || x.checked_add(y) != Some(2 * side)
                    || x.checked_mul(y) != Some(value)
                {
                    return None;
                }
                if x == side && y == side {
                    square = true;
                    has_side = true;
                } else if comparison.is_empty() {
                    comparison.extend([(x, false), (y, false)]);
                }
            }
            let role = clause.trim_end_matches(['是', '为', '=', '：', ':']);
            if (!optimum || has(clause, "每多|就少|每增加|就减少|就缩短"))
                && [
                    "多",
                    "少",
                    "增加",
                    "减少",
                    "减少了",
                    "少了",
                    "多了",
                    "缩短",
                    "加长",
                    "向中间靠",
                    "向平均值靠近",
                    "相差",
                    "损失",
                    "损失了",
                    "小于",
                    "比",
                ]
                .iter()
                .any(|term| role.ends_with(term))
            {
                continue;
            }
            if area.is_some() && value == side * side && !role.ends_with(['宽', '长']) {
                if !comparison.is_empty() {
                    return None;
                }
                has_area = true;
            } else if area.is_none()
                && value == side
                && !role.ends_with("面积")
                && !role.ends_with("周长")
            {
                length |= role.ends_with('长');
                width |= role.ends_with('宽');
                has_side = true;
            } else if area.is_none()
                && ((value == side * 4
                    && (has(clause, "周长|总长|围栏|绳长|四边|长+宽)")
                        || ["围", "长的围栏", "的围栏"]
                            .iter()
                            .any(|term| sentence[i + '米'.len_utf8()..].starts_with(term))))
                    || (value == side * 2
                        && has(
                            clause,
                            "长宽和|之和|的和|半周长|周长的一半|加起来|长加宽|长+宽|a+b|x+y|÷2|一半",
                        )))
            {
                continue;
            } else if optimum || has(clause, "正方形|边长|周长|总长|最终|答案") {
                return None;
            } else {
                comparison.push((value, area.is_some()));
            }
        }
        // "长5米、宽5米" is also explicit when stated together in a sentence.
        square |= length && width;
        match comparison.as_slice() {
            [] => (),
            [(x, false), (y, false), (product, true)] if x + y == side * 2 && x * y == *product => {
            }
            [(x, false), (y, false)] if x + y == side * 2 => (),
            _ => return None,
        }
        if let [(x, false), ..] = comparison.as_slice() {
            let offset = (*x - side).abs();
            if comparison_step.is_some_and(|step| step != offset) {
                return None;
            }
            comparison_step = Some(offset);
        }
    }
    // Some explanations declare x and y in the original unit, then
    // solve for x without repeating the unit. Check the numeric token
    // boundary and require an explicit square conclusion and exact area.
    let named_solution = has(&a, "正方形|长宽相等|长和宽相等|两边相等")
        && a.contains(&format!("x{unit}"))
        && a.contains(&format!("y{unit}"))
        && a.match_indices(&format!("x={side}")).any(|(i, t)| {
            let after = &a[i + t.len()..];
            after.is_empty() || after.starts_with(['，', '。', '时', '；', ','])
        });
    (square && (has_side || named_solution) && has_area)
        .then_some(comparison_step.unwrap_or((side / 4).max(1)))
}

// "20米长的围栏围一个长方形" does not literally name a perimeter.
// Require both one complete rectangle and independent confirmation in the
// answer. A bare length, a side of a field or a perimeter in a prior turn
// is not enough.
fn closed_fence(after_unit: &str, a: &str, n: i32, unit: &str) -> bool {
    let fence = after_unit
        .strip_prefix("长的")
        .or_else(|| after_unit.strip_prefix('的'))
        .unwrap_or(after_unit);
    let Some(rest) = fence
        .strip_prefix("围栏")
        .and_then(|s| s.strip_prefix('围'))
    else {
        return false;
    };
    let rest = rest.strip_prefix('成').unwrap_or(rest);
    let shape = rest.strip_prefix("一个").unwrap_or(rest);
    if !shape.starts_with("长方形") && !shape.starts_with("矩形") {
        return false;
    }
    let a = a.replace([' ', '　', '*'], "");
    has(
        &a,
        "围四边|围四条边|四边都围|四边都要围|四条边都围|四条边都要围|四条边全围|围一圈",
    ) || ["周长", "周长是", "周长为", "周长="]
        .iter()
        .any(|prefix| a.contains(&format!("{prefix}{n}{unit}")))
}

// Exact integral examples only. Refuse extra constraints, ambiguous units,
// other numbers, and unverified optima rather than drawing an assumed square.
fn perimeter(q: &str, a: &str, level: Level) -> Option<Diagram> {
    let q = q.replace([' ', '　'], "");
    let implicit = !has(&q, "四边|四条边|周长|四周|一圈");
    let other_shape =
        "墙|门|三边|三条边|三面|三侧|河|边界|开口|缺口|共用|只围两|不用围|不围|不是围|不必围|┌|└";
    if has(&q, other_shape)
        || has(a, other_shape)
        || has(
            &q,
            "围栏不够|剩下|剩余|留|改为|改成|不要围|不许|不能|不是|不含|除外|至少|至多|整数|−|-|~|～|.|．|点|半米|/|分之|折叠|长比宽|宽比长|长宽比|比例|倍|相差|不等|不同|大于|小于|超过|拼接|隔开|米²|米³|毫米|分米|千米|立方|cm|m²",
        )
        || !has(a, "最大|上限|最多")
    {
        return None;
    }
    let mut numbers = q
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let raw = numbers.next()?;
    let n = raw.parse::<i32>().ok()?;
    if !(8..=400).contains(&n) || n % 4 != 0 || numbers.next().is_some() || raw.starts_with('0') {
        return None;
    }
    let (before, after) = q.split_once(raw)?;
    if before.ends_with(['.', '×', '÷']) {
        return None;
    }
    let unit = ["厘米", "米"].into_iter().find(|u| after.starts_with(u))?;
    let m = n / 4;
    if (implicit && !closed_fence(after.strip_prefix(unit)?, a, n, unit))
        || q.matches('米').count() != q.matches(unit).count()
        || (unit == "米" && q.contains("厘米"))
    {
        return None;
    }
    let step = square_measures(a, unit, m, implicit.then_some((m / 4).max(1)))?;
    // Both shapes have the same scale. Start at the square and transfer
    // an equal amount to one side so the perimeter stays fixed.
    // Keep even a long narrow example inside the left column.
    let side = 96.min(160 * m / (m + step));
    let delta = (side * step + m / 2) / m;
    if side - delta < 3 {
        return None;
    }
    let simple = level == Level::Simple;
    let mut d = Diagram::new(
        "perimeter",
        "同一圈围栏，两种围法",
        match level {
            Level::Simple => "两张图的周长一样。这组例子里，正方形围出的地方更大。",
            Level::Core => "把正方形一边加长、另一边缩短相同的长度，周长没变，面积却减少了。",
            Level::Deep => {
                "设边长的平均数为 m，偏离平均数的量为 d。面积最多是 m²，只有 d 为零时取到。"
            }
        },
        level,
        if simple { 224 } else { 264 },
    );
    d.small((180, 20), format!("周长都是 {n} {unit}"), INK);
    for (x, len, wide, pixels_w, pixels_h, fill, stroke) in [
        (
            86,
            m + step,
            m - step,
            side + delta,
            side - delta,
            SKY,
            BLUE,
        ),
        (270, m, m, side, side, MINT, TEAL),
    ] {
        d.rect(
            (x - pixels_w / 2, 142 - pixels_h),
            pixels_w,
            pixels_h,
            fill,
            stroke,
        );
        d.text((x, 166), format!("{len} × {wide}"), INK);
        d.small((x, 198), format!("{} 平方{unit}", len * wide), stroke);
    }
    if !simple {
        d.line((28, 222), (332, 222), GRAY);
        if level == Level::Deep {
            d.text((180, 243), "(m + d)(m − d) = m² − d²", INK);
        } else {
            d.small(
                (180, 243),
                format!("相差 {step} × {step} = {} 平方{unit}", step * step),
                INK,
            );
        }
    }
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_needs_compatible_shapes_and_reasons() {
        for level in [Level::Simple, Level::Core, Level::Deep] {
            for (q, a, id) in [
                (
                    "三角形的底和高是怎么量的？",
                    "高是顶点到底边所在直线的垂直距离。",
                    "triangle",
                ),
                (
                    "三角形面积为什么除以 2？",
                    "两个全等三角形能拼成平行四边形，底乘高的一半。",
                    "triangle",
                ),
                (
                    "钝角三角形的垂足在哪？",
                    "高的垂足可以在底边延长线上。",
                    "triangle",
                ),
                (
                    "二分查找为什么更快？",
                    "在有序的数据中，比较中间值后能排除一半。",
                    "binary-search",
                ),
                (
                    "用 24 米围四条边，长方形最大面积是多少？",
                    "正方形边长6米，最大面积 36 平方米。",
                    "perimeter",
                ),
            ] {
                let d = plan(q, a, level).unwrap();
                assert!(d.valid());
                assert_eq!(d.id, id);
            }
        }
        for (q, a) in [
            ("等边三角形的面积？", "底乘高的一半，由平行四边形得来。"),
            ("三角形的高怎么画？", "请把原题说清楚。"),
            (
                "三角形面积？",
                "把底合起来变成平行四边形的底，高相同，除以二。",
            ),
            ("三角形面积？", "平行四边形等于底乘高，三角形也不用除以二。"),
            ("二分查找？", "不需要有序，比较中间值就能减半。"),
            (
                "二分查找？",
                "有序，从小到大，目标更大就往左找中间值，排除一半。",
            ),
            ("三角形面积是多少？", "底乘高，垂直的高度。"),
            ("三角形面积与二分查找？", "平行四边形，底乘高的一半。"),
            ("二分查找和二分搜索？", "我还需要更多信息。"),
            ("降序二分查找为什么快？", "有序，中间，减半。"),
            ("在 5、7、9 中二分查找。", "有序，比较中间值排除一半。"),
        ] {
            assert!(plan(q, a, Level::Core).is_none(), "{q}");
        }
    }

    #[test]
    fn no_false_reveal_or_ill_matched_construction() {
        let ordered = "有序数组里，比较中间值后保留一半。";
        for (q, a) in [
            (
                "三角形面积题，先别给我答案，演示两份怎么拼就停。",
                "把两个一样的三角形拼成平行四边形，底和高不变。留意这两份的关系。",
            ),
            (
                "钝角三角形选最长边做底，高的垂足在哪？",
                "在底边内部。从钝角顶点作高，垂足在最长边上。",
            ),
            (
                "锐角和钝角三角形的垂足在哪？",
                "作高时垂足可能在底边的延长线上。",
            ),
            (
                "三角形面积为什么除以二？",
                "把两条底边相加成为平行四边形的底，乘高后取一半。",
            ),
            ("由大到小排好的一列数怎么用二分查找？", ordered),
            (
                "二分查找怎么做？",
                "降序有序数组里，目标比中间元素大时保留左半边。",
            ),
            ("二分查找偶数个元素如何取中间？", ordered),
            ("二分查找取哪边？", "有序数组里有两个中间位置，可以取左边。"),
        ] {
            assert!(plan(q, a, Level::Deep).is_none(), "{q}");
        }
    }

    #[test]
    fn contrast_and_negative_location_do_not_hide_matching_examples() {
        let t = plan("三角形面积为什么除以二？",
            "两个一样的三角形拼成平行四边形，原三角形是底乘高的一半。垂足可能落在底边的延长线上，这时它不在三角形内部。",Level::Deep).unwrap();
        assert!(t.caption().contains("延长线"));
        let q = "二分查找为什么更快？";
        let a = "有序数组从小到大排列，比较中间的值后排除一半。若序列是降序，比较方向相反。";
        assert!(plan(q, a, Level::Deep).is_some());
        assert!(
            plan(
                q,
                &a.replace("比较方向相反", "目标更大也向右找"),
                Level::Deep
            )
            .is_none()
        );
    }

    #[test]
    fn interior_height_and_its_label_stay_clear_of_edges() {
        for (pair, q, a) in [
            (
                false,
                "锐角三角形的高会落在底边的延长线上吗？",
                "不会。锐角三角形的高的垂足都在底边内部。",
            ),
            (
                true,
                "三角形面积为什么除以二？",
                "拼成平行四边形，不能把两条底边相加。原图面积是底乘高的一半。",
            ),
        ] {
            for level in [Level::Simple, Level::Core, Level::Deep] {
                let d = plan(q, a, level).unwrap();
                let Shape::Polygon { points, .. } = &d.shapes[0] else {
                    panic!()
                };
                let (left, right, apex) = (points[0], points[1], points[2]);
                assert!(left.0 < apex.0 && apex.0 < right.0);
                assert_eq!(matches!(&d.shapes[1], Shape::Polygon { .. }), pair);
                let (x, y) = d
                    .shapes
                    .iter()
                    .find_map(|s| match s {
                        Shape::Text { at, label, .. } if label.starts_with('高') => Some(*at),
                        _ => None,
                    })
                    .unwrap();
                // The full label box must fit between the height and right slope.
                assert!(x - 16 > apex.0 && y + 10 < right.1 - 11);
                assert!(
                    (x + 16 - apex.0) * (right.1 - apex.1) < (y - 10 - apex.1) * (right.0 - apex.0)
                );
                assert!(
                    d.shapes
                        .iter()
                        .all(|s| !matches!(s, Shape::Text{ at, label, .. }
                    if label == "①" && (x - at.0).abs() < 26 && (y - at.1).abs() < 20))
                );
            }
        }
    }

    #[test]
    fn distinguish_variables_bounds_and_order_from_contradictions() {
        let q = "周长24米的长方形最大面积是多少？";
        assert!(
            plan(
                q,
                "设平均数为m，2m=12，面积不超过36平方米。正方形边长6米时最大。长度单位是米，面积单位为平方米。",
                Level::Deep
            )
            .is_some()
        );
        assert!(plan(q, "正方形边长6米时最大，面积超过36平方米。", Level::Core).is_none());
        assert!(
            plan(
                q,
                "长为x米、宽为y米。x=6时正方形最大面积36平方米。",
                Level::Core
            )
            .is_some()
        );
        assert!(
            plan(
                q,
                "长为x米、宽为y米。x=60时正方形最大面积36平方米。",
                Level::Core
            )
            .is_none()
        );
        let ordered = "按从小到大排列，比较中间值后保留一半，降序时方向相反。";
        assert!(plan("二分查找为什么快？", ordered, Level::Core).is_some());
        assert!(plan("降序二分查找为什么快？", ordered, Level::Core).is_none());
    }

    #[test]
    fn typesetting_delimiters_are_not_part_of_a_measurement() {
        let q = "周长24米的长方形最大面积是多少？";
        for prose in ["单位都是米", "单位为米", "长度单位均为米", "单位取米"] {
            assert!(
                plan(
                    q,
                    &format!("设长宽为a、b，{prose}。长和宽都是6米时面积最大，为36平方米。"),
                    Level::Deep
                )
                .is_some()
            );
        }
        let a =
            r"设长为 \(x\) 米，宽为 \(y\) 米。正方形的边长为 $6$ 米，最大面积为 \(36\) 平方米。";
        assert!(plan(q, a, Level::Deep).is_some());
        assert!(plan(q, &a.replace("36", "35"), Level::Deep).is_none());
    }

    #[test]
    fn recognize_an_exact_product_and_width_in_a_comparison() {
        let q = "周长40厘米的长方形最大面积是多少？";
        let a = "最大面积是10×10＝100平方厘米，此时围成正方形。";
        assert!(plan(q, a, Level::Core).is_some());
        assert!(plan(q, &a.replace("10×", "110×"), Level::Core).is_none());
        assert!(plan("周长24米的长方形最大面积是多少？",
            "用24米围四边，长和宽都是6米，面积36平方米。长每多1米，宽就少1米，面积变小，所以两边相等时最大。",Level::Simple).is_some());
    }
    #[test]
    fn contrasting_rectangles_support_but_cannot_replace_the_claim() {
        let q = "围一圈，周长24米的长方形最大面积是多少？";
        let a = "长和宽都是6米，面积最大为36平方米。设平均数为m，面积为m²−d²。长乘宽得到的是平方米。长和宽加起来是12米。比如长7米宽5米，面积35平方米。两边各向中间靠1米，就成了正方形。多1米会少1平方米。";
        assert!(plan(q, a, Level::Core).is_some());
        assert!(plan(q, &a.replace("35平方米", "34平方米"), Level::Core).is_none());
        assert!(plan(q, &a.replace("面积35", "面积最大为35"), Level::Core).is_none());
        assert!(plan("周长40厘米的长方形面积最大是多少？","长与宽的和为20厘米。设长为x厘米，宽为20−x厘米。长和宽相等，各10厘米时面积最大，是100平方厘米。",Level::Core).is_some());
    }
    #[test]
    fn single_closed_fence_requires_agreement_with_both_rectangles() {
        let q = "20米长的围栏围一个长方形，长和宽怎么选面积会最大？请配图。";
        let a = "20米围栏围成长方形，四条边都要围，所以长加宽是10米。长和宽都是5米时面积最大，为25平方米。比如长6米、宽4米，面积6×4＝24平方米。";
        let d = super::super::plan(5, q, a).unwrap();
        assert_eq!(d.id, "perimeter");
        assert!(d.valid());
        for text in ["周长都是 20 米", "6 × 4", "24 平方米", "5 × 5", "25 平方米"] {
            assert!(
                d.shapes
                    .iter()
                    .any(|s| matches!(s, Shape::Text { label, .. } if label == text))
            );
        }
        assert!(
            plan(
                "用 24 米的围栏围成长方形，面积最大是多少？",
                "周长是24米。正方形边长6米时最大，面积36平方米。对比7×5=35平方米。",
                Level::Core
            )
            .is_some()
        );
        let separate = a.replace("长和宽都是5米", "长 5 米、宽 5 米");
        assert!(plan(q, &separate, Level::Simple).is_some());
        for bad in [
            separate.replace("宽 5 米", "宽 4 米"),
            a.replace("面积6×4＝24平方米", "面积25平方米"),
            a.replace("四条边都要围", "只围三条边"),
            a.replace("四条边都要围", "假设够用"),
            a.replace("5米时", "6米时"),
            a.replace("25平方米", "25平方厘米"),
            a.replace("6×4", "7×4"),
            a.replace("6×4＝24", "6×4＝25"),
            a.replace("长6米、宽4米，面积6×4＝24", "长7米、宽3米，面积21"),
        ] {
            assert!(plan(q, &bad, Level::Simple).is_none(), "{bad}");
        }
        for changed in [
            "一面靠墙",
            "只围三面",
            "有个缺口",
            "改成两段",
            "留一米",
            "不能围成正方形",
            "隔开",
            "长宽比固定",
            "多出2米",
        ] {
            assert!(
                plan(&format!("{q}{changed}"), a, Level::Simple).is_none(),
                "{changed}"
            );
        }
        assert!(plan("长20米的长方形围栏，面积怎样最大？", a, Level::Simple).is_none());
    }

    #[test]
    fn closer_sides_use_the_checked_comparison_not_a_default_example() {
        let q = "我给故事里的兔子设计长方形菜地。44米围栏正好围完整四边，为什么长宽越接近，面积反而会越大？能画出来吗？";
        let a = "四条边都要围，长加宽是22米。长和宽都是11米时，正方形面积最大，11×11=121平方米。比如长12米、宽10米，面积12×10=120平方米。";
        for answer in [
            a,
            "正方形面积最大，11×11=121平方米。对比12×10=120平方米。",
            "11×11=121平方米最大，比较12×10=120平方米。",
        ] {
            let d = super::super::plan(6, q, answer).unwrap();
            assert!(d.valid());
            let labels: Vec<_> = d
                .shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Text { label, .. } => Some(label.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                labels,
                [
                    "周长都是 44 米",
                    "12 × 10",
                    "120 平方米",
                    "11 × 11",
                    "121 平方米"
                ]
            );
        }
        assert!(super::super::plan(6, q.split_once('。').unwrap().1, a).is_some());
        let narrow = "如果长是20米、宽是2米，面积只有40平方米。如果长是11米、宽是11米，面积就是121平方米。正方形面积最大。";
        let d = super::super::plan(6, q, narrow).unwrap();
        assert!(
            d.shapes
                .iter()
                .any(|s| matches!(s, Shape::Text { label, .. } if label == "20 × 2"))
        );
        for invalid in [
            a.replace("12×10", "15×8"),
            a.replace("120平方米", "121平方米"),
            a.replace("长12米", "长13米"),
            a.replace("121平方米", "120平方米"),
            a.replace("121平方米", "121平方厘米"),
            a.replace("比如", "最大时"),
        ] {
            assert!(plan(q, &invalid, Level::Simple).is_none(), "{invalid}");
        }
        for altered in ["靠墙围三边", "围四边但留门", "围两块地", "只围三面"] {
            assert!(plan(&q.replace("围完整四边", altered), a, Level::Simple).is_none());
        }
    }

    #[test]
    fn no_inferred_length_or_rounded_solutions() {
        let answer = "最大面积是25平方米，正方形边长5米。";
        let q = "周长20米的长方形最大面积是多少？";
        for alt in [
            "20厘米",
            "20米靠墙",
            "20米，留1米的门",
            "20.5米",
            "20",
            "20米但不许是正方形",
            "20米且长比宽多两米",
            "20米且长宽比为三比二",
            "20米²",
            "2/20米",
            "120米",
            "12米",
            "24米",
        ] {
            assert!(
                plan(&q.replace("20米", alt), answer, Level::Core).is_none(),
                "{alt}"
            );
        }
        for alt in ["125平方米", "3.25平方米", "25平方厘米"] {
            assert!(plan(q, &answer.replace("25平方米", alt), Level::Core).is_none());
        }
        assert!(plan(q, &answer.replace("5米", "15米"), Level::Core).is_none());
        for a in [
            "最大面积不是25平方米，正方形边长5米。",
            "正方形边长5米，面积25平方米，最终最大面积是24平方米。",
            "正方形边长5米，面积25平方米，最大时边长6米。",
            "正方形边长5米²，最大面积25平方米。",
            "正方形边长25平方米，最大面积5米。",
            "正方形边长5米，最大面积25平方米，即25平方厘米。",
            "正方形边长5米，最大面积25平方厘米。",
        ] {
            assert!(plan(q, a, Level::Core).is_none(), "{a}");
        }
        assert!(
            plan(
                q,
                "周长20米，长宽之和10米，正方形边长 **5 米**，最大面积25平方米。",
                Level::Core
            )
            .is_some()
        );
        assert!(
            plan(
                "周长20米的长方形最大面积是多少平方厘米？",
                answer,
                Level::Core
            )
            .is_none()
        );
    }

    #[test]
    fn paired_polygons_are_half_turns_and_height_is_perpendicular() {
        for (q, outside) in [("锐角三角形面积？", false), ("钝角三角形面积？", true)]
        {
            let d = plan(q, "底乘高的一半，可以拼成平行四边形。", Level::Deep).unwrap();
            let [
                Shape::Polygon { points: first, .. },
                Shape::Polygon { points: copy, .. },
                ..,
            ] = d.shapes.as_slice()
            else {
                panic!("missing pair")
            };
            let (a, b, c) = (first[0], first[1], first[2]);
            assert_eq!(a.1, b.1);
            assert_eq!(copy, &[c, b, (b.0 + c.0 - a.0, c.1)]);
            assert_eq!(c.0 > b.0, outside);
            assert!(d.shapes.iter().any(
                |s| matches!(s,Shape::Line{from,to,dash:true,..} if *from==c && *to==(c.0,a.1))
            ));
        }
    }

    #[test]
    fn cards_left_of_middle_only_survive_the_smaller_case() {
        let d = plan(
            "二分查找为什么快？",
            "有序时比较中间项，便可排除一半。",
            Level::Deep,
        )
        .unwrap();
        let kept: Vec<_> = d
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Circle { center, .. } => Some(*center),
                _ => None,
            })
            .collect();
        assert_eq!(kept.len(), 6);
        assert!(kept[..3].iter().all(|&(x, y)| y == 108 && x < 216));
        assert!(kept[3..].iter().all(|&(x, y)| y == 163 && x > 216));
    }

    #[test]
    fn same_perimeter_and_strict_area_gain_across_accepted_range() {
        for m in 2..=100 {
            let q = format!("长方形周长{}厘米，面积最大是多少？", 4 * m);
            let a = format!("正方形边长{m}厘米，最大面积{}平方厘米。", m * m);
            let d = plan(&q, &a, Level::Core).unwrap();
            assert!(d.valid());
            let rects: Vec<_> = d
                .shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Rect { width, height, .. } => Some((*width, *height)),
                    _ => None,
                })
                .collect();
            let [(w, h), (x, y)] = rects[..] else {
                panic!("missing pair")
            };
            assert_eq!(w + h, x + y);
            assert_eq!(x, y);
            assert!(w * h < x * y);
        }
    }
}
