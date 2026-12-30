use super::*;
use crate::visual::{life, math};

const GEOMETRY: (&str, &str) = (
    "为什么三角形面积要除以二？",
    "两个一样的三角形拼成同底等高的平行四边形，原来的一份占一半。",
);
const SEARCH: (&str, &str) = (
    "二分查找为什么会省事？",
    "按升序排列，每次比较中间那一格，没找到时可以排除一半。",
);
const LEVELS: [Level; 3] = [Level::Simple, Level::Core, Level::Deep];

fn example((q, a): (&str, &str), level: Level) -> Exploration {
    let d = math::plan(q, a, level)
        .or_else(|| life::plan(q, a, level))
        .unwrap();
    let e = exploration(&d).unwrap();
    assert_eq!(e.level, level);
    assert_eq!(e.reference("original").unwrap().summary(), e.summary);
    for step in &e.states {
        let r = e.reference(&step.id).unwrap();
        assert_eq!(r.summary(), step.summary);
        assert_eq!(r.topic(), d.topic());
        assert!(!r.conflicts(r.fallback()), "{}", r.fallback());
    }
    e
}

#[test]
fn six_shapes_have_the_same_base_and_their_own_perpendicular_height() {
    for level in LEVELS {
        let e = example(GEOMETRY, level);
        assert_eq!(e.states.len(), 6);
        for x in [3, 5, 8] {
            for (h, area) in [(4, 12), (2, 6)] {
                let id = format!("t{x}-{h}");
                let state = e.states.iter().find(|s| s.id == id).unwrap();
                let Frame::Triangle {
                    x: i,
                    h: j,
                    area: a,
                } = state.frame
                else {
                    panic!()
                };
                assert_eq!((i, j, a), (x, h, area));
                let r = e.reference(&id).unwrap();
                assert_eq!(r.summary().contains("延长线"), x == 8);
                assert!(!r.summary().contains("面积"));
                assert_eq!(r.facts().contains("灰色虚线"), (x, h) != (3, 4));
                assert!(r.facts().contains(&format!("= {area} 平方格")));
                assert_eq!(state.label.contains("S ="), level == Level::Deep && h == 4);
            }
        }
        for id in ["", "T3-4", "t03-4", "t7-2", "t8-3", "b10-1", "original "] {
            assert!(e.reference(id).is_none());
        }
    }
}

#[test]
fn all_search_paths_keep_exactly_the_reachable_range() {
    use Outcome::*;
    type Comparison = (usize, usize, usize, Outcome);
    let cases: &[(u8, &[Comparison])] = &[
        (10, &[(3, 4, 7, Right), (5, 4, 5, Left), (4, 4, 5, Found)]),
        (8, &[(3, 3, 4, Found)]),
        (2, &[(3, 0, 3, Left), (1, 0, 1, Left), (0, 0, 1, Found)]),
        (9, &[(3, 4, 7, Right), (5, 4, 5, Left), (4, 4, 4, Missing)]),
    ];
    for level in LEVELS {
        let e = example(SEARCH, level);
        assert_eq!(e.numbers, Some(&[2, 4, 6, 8, 10, 12, 14][..]));
        assert_eq!(e.states.len(), 14);
        assert!(e.summary.contains("未指定"));
        for &(target, trace) in cases {
            for step in 0..=trace.len() {
                let id = format!("b{target}-{step}");
                let state = e.states.iter().find(|s| s.id == id).unwrap();
                let Frame::Search {
                    target: n,
                    step: k,
                    mid,
                    lo,
                    hi,
                    result,
                } = state.frame
                else {
                    panic!()
                };
                assert_eq!((n, k), (target, step));
                if step == 0 {
                    assert_eq!((mid, lo, hi, result), (None, 0, 7, Start));
                } else {
                    assert_eq!((mid.unwrap(), lo, hi, result), trace[step - 1]);
                }
                assert!(!state.summary.contains(['左', '右']));
            }
            assert!(
                e.reference(&format!("b{target}-{}", trace.len() + 1))
                    .is_none()
            );
        }
        assert!(e.reference("b10-1").unwrap().facts().contains("10、12、14"));
        for id in ["b8-2", "b11-1", "b10--1", "b9-3x", "t3-2"] {
            assert!(e.reference(id).is_none());
        }
    }
}

#[test]
fn static_references_are_grounded_in_the_actual_drawing() {
    let e = example(
        (
            "钝角三角形的高怎么画？",
            "从顶点向底边所在的直线作垂线段，这条高的垂足可以在延长线上。",
        ),
        Level::Core,
    );
    let r = e.reference("original").unwrap();
    assert!(r.summary().contains("延长线"));
    assert!(!r.summary().contains("拼合"));
    for level in LEVELS {
        for material in ["糖", "食盐"] {
            let q = format!("搅动能溶解更多{material}吗？");
            let e = example((&q, "搅动可以加快溶解，但溶质的上限不变。"), level);
            let r = e.reference("original").unwrap();
            assert_eq!(r.summary().contains("盐"), material == "食盐");
            assert_eq!(r.summary().contains("糖"), material == "糖");
            assert_eq!(r.summary().contains("条长"), level == Level::Simple);
            assert!(r.facts().contains("绿色表示搅动"));
            assert_eq!(r.summary().contains("纵轴"), level != Level::Simple);
            assert!(!r.conflicts(r.facts()));
            assert!(e.states.is_empty() && e.reference("b10-1").is_none());
        }
    }
    let other = life::plan(
        "植物为什么能光合作用？",
        "植物利用阳光、水和二氧化碳制造糖。",
        Level::Simple,
    )
    .unwrap();
    assert!(exploration(&other).is_none());
    let mut bad = math::plan(GEOMETRY.0, GEOMETRY.1, Level::Simple).unwrap();
    bad.version = 2;
    assert!(exploration(&bad).is_none());
}

#[test]
fn comparisons_use_explicit_new_values_and_ignore_unmodelled_variations() {
    let t = example(GEOMETRY, Level::Simple).reference("t8-2").unwrap();
    assert!(t.summary().contains("初始高 4 格，现高 2 格"));
    assert!(t.facts().contains("只横移"));
    let value = t
        .comparison("我把高改成了3格，底照旧，面积还是图上这么大吗？")
        .unwrap();
    assert!(value.contains("9 平方格") && value.contains("比图中大"));
    for q in [
        "把高改成2格，底改成4格，面积呢？",
        "底不变，高改成3.5格，面积？",
        "底不变，高改成3格半，面积？",
        "底不变，高改成3格，别算面积。",
    ] {
        assert!(t.comparison(q).is_none());
    }
    let d = example(
        ("搅动会让糖溶解更多吗？", "搅动能加快糖的溶解，上限却不变。"),
        Level::Core,
    )
    .reference("original")
    .unwrap();
    assert!(
        d.comparison("两杯水都变成原来的两倍，图上两条线最后还是一样高吗？为什么？")
            .is_some_and(|a| a.contains("过量") && a.contains("未必加倍"))
    );
    for q in [
        "两杯水都加倍，但一杯升温，终点还一样高吗？",
        "两杯水都加倍，糖不够了，一样多吗？",
        "如果纵轴是速率，两杯水都翻倍后一样高吗？",
        "两杯水都增加两倍，上限呢？",
    ] {
        assert!(d.comparison(q).is_none());
    }
}

#[test]
fn reject_explicit_disagreements_without_rejecting_arithmetic_or_negation() {
    let triangle = example(GEOMETRY, Level::Simple);
    let r = triangle.reference("t8-4").unwrap();
    for s in [
        "面积是 6 平方格。",
        "**面积**变成了24平方格",
        "高为2格。",
        "垂足在底边上。",
        "面积减半。",
    ] {
        assert!(r.conflicts(s), "{s}");
    }
    for s in [
        "面积为 6 × 4 ÷ 2 = 12 平方格。",
        "面积不是 6 平方格。",
        "如果高变成 2 格，面积减半。",
        "垂足在底边的延长线上。",
    ] {
        assert!(!r.conflicts(s), "{s}");
    }
    let b = example(SEARCH, Level::Core);
    let r = b.reference("b10-1").unwrap();
    assert!(r.conflicts("这一步比较的是 12，目标是 10。"));
    assert!(!r.conflicts("这一步比较的是 8，下一次比较 12。"));
    assert!(
        b.reference("b9-3")
            .unwrap()
            .conflicts("10 后面没有更大的数。")
    );
    assert!(r.conflicts("应该向左找。"));
    assert!(r.conflicts("下一步比较 10。"));
    assert!(r.conflicts("剩下4格。"));
    assert!(!r.conflicts("只保留右侧三格，下一步比较 12。"));
    assert!(b.reference("b10-2").unwrap().conflicts("应该向右找。"));
    assert!(b.reference("b9-3").unwrap().conflicts("已经找到了。"));
    assert!(b.reference("b8-1").unwrap().conflicts("还要继续找。"));
    let e = example(
        ("搅动会让糖溶解更多吗？", "搅动能加快糖的溶解，上限却不变。"),
        Level::Deep,
    );
    let r = e.reference("original").unwrap();
    assert!(r.conflicts("纵轴表示溶解速率。"));
    assert!(r.conflicts("搅拌会提高溶解度。"));
    assert!(!r.conflicts("搅动不会提高溶解度。"));
}
