use std::collections::BTreeSet;
use wxt_learning::*;

const SHIP: &str = "我认为浮力不变，因为船的总重量没变，漂浮时浮力等于重力。";
const FLOAT_Q: &str =
    "同一艘船从河里开到海里，没有装卸货，两边都已自由浮稳。浮力会变大吗？请用两句回答。";

fn rows(id: i64, q: &str, a: &str, hint: bool) -> Vec<(i64, Evidence)> {
    extract(q, a, hint).into_iter().map(|e| (id, e)).collect()
}
fn object(states: &[State], key: &str) -> State {
    states
        .iter()
        .find(|s| s.key == key)
        .unwrap_or_else(|| panic!("missing object {key}"))
        .clone()
}
fn evidence(text: &str, key: &str) -> Evidence {
    extract(text, "", false)
        .into_iter()
        .find(|e| e.key == key)
        .unwrap_or_else(|| panic!("missing evidence {key}"))
}

#[test]
fn db17_db18_db19_deliveries_are_idempotent_and_provenance_is_preserved() {
    let original = rows(8, SHIP, SHIP, false);
    let once = project(&original);
    let mut copies = original.clone();
    copies.extend(original.clone());
    copies.reverse();
    assert_eq!(once, project(&copies));
    let s = object(&once, "float_balance");
    assert_eq!(s.traces.len(), 2);
    assert_eq!(s.independent, Performance::Explanation);
    assert_eq!(s.traces[0].evidence.source, Source::Student);
    assert_eq!(s.traces[1].evidence.source, Source::Teacher);
    assert_eq!(s.traces[1].evidence.conclusion, Check::Unchecked);
    let mut malformed = original.clone();
    for (_, e) in &mut malformed {
        e.extractor_version += 1;
    }
    assert!(project(&malformed).is_empty());
    // Replacement, not addition: obsolete revisions may never raise totals.
    let recovered = serde_json::from_str(&serde_json::to_string(&original).unwrap())
        .unwrap_or_else(|_| Vec::<(i64, Evidence)>::new());
    assert_eq!(project(&recovered), once);
}

#[test]
fn db22_db23_one_withdrawal_removes_only_that_contribution() {
    let independent = rows(1, SHIP, "", false);
    let mut items = independent.clone();
    items.extend(rows(2, SHIP, "", true));
    let state = object(&project(&items), "float_balance");
    assert_eq!(
        (state.independent, state.prompted),
        (Performance::Explanation, Performance::Explanation)
    );
    for (id, e) in &mut items {
        if *id == 1 {
            mark_quoted(e);
            mark_quoted(e);
        }
    }
    let s = object(&project(&items), "float_balance");
    assert_eq!(s.independent, Performance::Unknown);
    assert_eq!(s.prompted, Performance::Explanation);
    assert!(render(&items, "#1").contains("引用"));
    assert!(render(&items, "2").contains("有提示"));
    items.retain(|(id, _)| *id != 2);
    assert_eq!(
        object(&project(&items), "float_balance").last_consistent_id,
        None
    );
    assert!(!render(&items, "1").contains("有提示"));
    items.clear();
    assert!(project(&items).is_empty());
    assert!(render(&items, "").contains("未知不代表不会"));
    assert!(!render(&items, "浮力").contains("float_balance"));
}

#[test]
fn db25_db26_projection_depends_only_on_input_records_of_one_owner() {
    let a = rows(1, SHIP, "", false);
    let b = rows(1, FLOAT_Q, SHIP, false);
    assert_eq!(
        object(&project(&a), "float_balance").independent,
        Performance::Explanation
    );
    assert_eq!(
        object(&project(&b), "float_balance").independent,
        Performance::Encounter
    );
    assert_eq!(
        object(&project(&rows(1, "", SHIP, false)), "float_balance").independent,
        Performance::Unknown
    );
    let mut live = Vec::new();
    let mut replay = Vec::new();
    for id in 1..=12 {
        let next = rows(id, if id % 2 == 0 { SHIP } else { FLOAT_Q }, SHIP, false);
        live.extend(next.clone());
        replay.splice(0..0, next);
        assert_eq!(project(&live), project(&replay));
    }
    for id in [5, 11, 2, 4] {
        live.retain(|(n, _)| *n != id);
        replay.retain(|(n, _)| *n != id);
        assert_eq!(project(&live), project(&replay));
    }
}

#[test]
fn conflicting_duplicates_fail_closed_even_if_order_changes() {
    let mut row = rows(7, SHIP, "", false);
    let mut other = row.clone();
    for (_, e) in &mut other {
        mark_quoted(e);
    }
    row.extend(other);
    assert!(project(&row).is_empty());
    row.reverse();
    assert!(project(&row).is_empty());
}

#[test]
fn concepts_cannot_establish_a_relation_and_words_have_multiple_senses() {
    let mut items = rows(4, "浮力是液体对物体竖直向上的力。", "", false);
    items.extend(rows(5, "密度就是单位体积的质量。", "", false));
    let map = project(&items);
    assert_eq!(
        object(&map, "density").independent,
        Performance::Recognition
    );
    assert_eq!(
        object(&map, "buoyancy").independent,
        Performance::Recognition
    );
    for key in [
        "fixed_volume",
        "buoyancy_law",
        "float_balance",
        "float_volume",
    ] {
        assert!(map.iter().all(|s| s.key != key));
    }
    for q in [
        "浮力和密度我都会了。",
        "浮力、重力和漂浮三个词都听过。",
        "三角形和面积是两个关键词。",
        "今天学了二氧化碳和光合作用。",
        "影子和月光是两个词。",
    ] {
        assert!(
            extract(q, "", false)
                .iter()
                .all(|e| e.kind == Kind::Concept),
            "{q}"
        );
    }
    for q in [
        "这件商品质量怎么样？",
        "我的考试分数是九十。",
        "人口密度是什么？",
        "这个月的盈亏怎么算？",
        "你好！",
        "我已经懂了，先不聊了。",
        "换个比喻，只要两句。",
        "能不能换种讲法？",
        "我爱阅读。",
        "刚才我们聊到哪里了？",
    ] {
        assert!(extract(q, "", false).is_empty(), "{q}");
    }
}

#[test]
fn different_hydrostatic_conditions_must_not_share_a_judgment() {
    let fixed = "同一地点，体积不变的球完全浸没。根据阿基米德原理，液体密度越大，浮力就越大。";
    let load = "装货后总重增加，船重新浮稳。因为浮力等于重力，所以浮力也增加。";
    let volume = "船的总重不变，漂浮时浮力等于重力，所以浮力不变。海水密度更大，排水体积更小。";
    let cases = [
        (SHIP, "float_balance", Action::Explained),
        (fixed, "fixed_volume", Action::Applied),
        (load, "float_load", Action::Explained),
        (volume, "float_volume", Action::Applied),
    ];
    for (q, key, action) in cases {
        let e = evidence(q, key);
        assert_eq!(e.action, action, "{key}");
        assert_eq!(e.conclusion, Check::Consistent);
        assert_eq!(e.reasoning, Check::Consistent);
    }
    let d = definition("fixed_volume").unwrap();
    assert_eq!(d.members.len(), 4);
    assert!(d.condition.contains("重力加速度"));
    for m in d.members {
        assert_eq!(definition(m.key).unwrap().kind, Kind::Concept);
    }
    let result = render(&rows(4, fixed, "", false), "浮力");
    assert!(result.contains("重力加速度") && result.contains("排开液体的体积"));
    assert!(!result.contains("float_balance"));
    let incomplete = evidence(
        "球完全浸没，体积不变，液体密度越大浮力越大。",
        "fixed_volume",
    );
    assert_eq!(incomplete.conclusion, Check::Unchecked);
    assert!(
        !extract("液体密度越大，浮力就越大。", "", false)
            .iter()
            .any(|e| e.kind == Kind::Relation)
    );
}

#[test]
fn question_guess_conflict_and_wrong_reason_do_not_become_proof() {
    let guess = evidence("我猜船漂浮时浮力等于重力。", "float_balance");
    assert_eq!(
        (guess.action, guess.conclusion, guess.reasoning),
        (Action::Guessed, Check::Consistent, Check::Unchecked)
    );
    let claim = evidence(
        "船重不变，漂浮时浮力不变，只因为海水密度更大。",
        "float_balance",
    );
    assert_eq!(
        (claim.conclusion, claim.reasoning),
        (Check::Consistent, Check::Conflicting)
    );
    let mut items = rows(10, SHIP, "", false);
    items.extend(rows(11, "总重不变，船浮稳后浮力会变大。", "", false));
    let state = object(&project(&items), "float_balance");
    assert!(state.has_conflict);
    assert_eq!(state.last_consistent_id, Some(10));
    assert!(render(&items, "float_balance").contains("核对"));
    items.retain(|(n, _)| *n != 11);
    assert!(!object(&project(&items), "float_balance").has_conflict);
    for q in [
        "书上说漂浮时浮力等于重力。",
        "我抄的，船漂浮时浮力等于重力。",
        "“船漂浮时浮力等于重力。”",
    ] {
        assert_eq!(evidence(q, "float_balance").support, Support::Quoted);
        assert_eq!(
            object(&project(&rows(2, q, "", false)), "float_balance").independent,
            Performance::Unknown
        );
    }
}

#[test]
fn transfer_requires_a_stated_common_mechanism() {
    let q = "因为空气中的水蒸气遇冷凝结成水珠，所以冷瓶上的水珠和清晨露珠都是这样来的。";
    assert_eq!(evidence(q, "condense_water").action, Action::Transferred);
    let simple = "我看到瓶子上的水珠和草叶上的露珠都很小。";
    assert!(
        extract(simple, "", false)
            .iter()
            .all(|e| e.action != Action::Transferred)
    );
    let hinted = object(&project(&rows(3, q, "", true)), "condense_water");
    assert_eq!(
        (hinted.independent, hinted.prompted),
        (Performance::Unknown, Performance::Transfer)
    );
}

#[test]
fn cross_subject_route_and_source_filters_are_independent() {
    let mut evidence = rows(
        1,
        "李白的‘对影成三人’，第三位是谁？月光真的能照出影子吗？",
        "第三位是影子，三位是诗人、明月和自己的影子。",
        false,
    );
    evidence.extend(rows(
        2,
        "如果换成两盏灯，会有几个影子？",
        "不同位置的两盏灯照过来，可以形成重叠的影区。",
        true,
    ));
    let first = render(&evidence, "#1");
    assert!(first.contains("poem_three") && first.contains("cast_shadow"));
    assert!(!first.contains("two_lights"));
    let second = render(&evidence, "#2");
    assert!(!second.contains("poem_three"));
    assert!(second.contains("two_lights"));
    assert!(render(&evidence, "影子").contains("two_lights"));
}

#[test]
fn no_raw_question_or_unsafe_database_text_can_be_rendered() {
    let token = "REDACT-0001";
    let mut data = rows(1, &format!("{token} {SHIP}"), "另一个不可见的标记", false);
    let encoded = serde_json::to_string(&data).unwrap();
    assert!(!encoded.contains(token) && !encoded.contains("不可见的标记"));
    for (_, e) in &mut data {
        e.label = "\x1b[31m".to_owned();
    }
    assert!(project(&data).is_empty());
    assert!(!render(&data, "\x1b[31m").contains('\x1b'));
    let ids: BTreeSet<_> = extract(SHIP, SHIP, false)
        .into_iter()
        .map(|e| (e.source, e.key))
        .collect();
    assert_eq!(ids.len(), extract(SHIP, SHIP, false).len());
}

#[test]
fn a_separate_feedback_request_keeps_the_learners_reasoning() {
    let real_case =
        "我认为浮力不变，因为船的总重量没变，漂浮时浮力等于重力。我的理由对吗？只讲两句。";
    for input in [
        real_case,
        "我认为浮力不变，因为船的总重量没变，漂浮时浮力等于重力，我说得对吗？",
    ] {
        let e = evidence(input, "float_balance");
        assert_eq!(e.action, Action::Explained);
        assert_eq!(e.reasoning, Check::Consistent);
        let s = object(&project(&rows(9, input, "", true)), "float_balance");
        assert_eq!(
            (s.independent, s.prompted),
            (Performance::Unknown, Performance::Explanation)
        );
    }
    for input in [
        FLOAT_Q,
        "因为船重不变，漂浮时浮力等于重力，所以浮力不变吗？",
        "漂浮时浮力等于重力。对吗？",
        "浮力不变，是不是因为船的总重量没变，漂浮时浮力等于重力。我的理由对吗？",
        "请判断，船重不变，因为漂浮时浮力等于重力，所以浮力不变。对吗？",
        "我认为浮力不变，因为船的总重量没变，漂浮时浮力等于重力。我的理由对吗？那固定在水里的球呢？",
    ] {
        assert_eq!(
            evidence(input, "float_balance").action,
            Action::Asked,
            "{input}"
        );
    }
    assert_eq!(
        evidence(&format!("我猜{real_case}"), "float_balance").action,
        Action::Guessed
    );
    assert_eq!(
        evidence(&format!("书上说{real_case}"), "float_balance").support,
        Support::Quoted
    );
}

#[test]
fn reported_examples_are_neither_learner_explanations_nor_misconceptions() {
    for (q, key) in [
        (
            "你举的例子里，月亮本身不发光，因为它反射太阳光。",
            "moon_light",
        ),
        ("你刚才说，月相是地球的影子。", "moon_phase"),
        ("你之前举过例子，月相是地球的影子。", "moon_phase"),
        (
            "你说，‘月相是地球的影子。我认为月相是地球的影子。’",
            "moon_phase",
        ),
        ("老师刚才说，月相是地球的影子。", "moon_phase"),
        ("有人说月相是地球的影子。", "moon_phase"),
        ("她说月相是地球的影子。", "moon_phase"),
        ("月相是地球的影子。这是你说的。", "moon_phase"),
        (
            "你刚才的例子是，月亮本身不发光，因为它反射太阳光。我的理由对吗？",
            "moon_light",
        ),
    ] {
        for hint in [false, true] {
            let entries = rows(1, q, q, hint);
            assert!(entries.iter().all(|(_, e)| e.is_valid()));
            let s = object(&project(&entries), key);
            assert_eq!(s.traces.len(), 2, "{q}");
            assert_eq!(s.traces[0].evidence.support, Support::Quoted, "{q}");
            assert_eq!(s.traces[0].evidence.describe(), "按引用或转述保留");
            assert_eq!(s.traces[1].evidence.support, Support::Displayed, "{q}");
            assert!(!s.has_conflict, "{q}");
            assert_eq!(s.independent, Performance::Unknown, "{q}");
            assert_eq!(s.prompted, Performance::Unknown, "{q}");
            assert_eq!(s.last_consistent_id, None, "{q}");
        }
    }
    let own = rows(1, "我认为月相是地球的影子。", "", false);
    assert!(object(&project(&own), "moon_phase").has_conflict);
    let quoted = "你刚才说，月相是地球的影子。";
    let old = extract_v3(quoted, "", false);
    assert!(
        old.iter()
            .all(|e| e.extractor_version == 5 && !e.is_valid())
    );
    assert!(old.iter().any(|e| e.support == Support::Independent
        && e.key == "moon_phase"
        && e.conclusion == Check::Conflicting));
}

#[test]
fn reported_material_cannot_supply_the_students_missing_steps() {
    let q = "你说，月亮本身不发光，因为它反射太阳光。我认为月亮反射太阳光。";
    let e = evidence(q, "moon_light");
    assert_eq!(
        (e.support, e.action, e.reasoning),
        (Support::Prompted, Action::Claimed, Check::Unchecked)
    );
    let q = "你说，月亮本身不发光。我认为太阳光会被反射。";
    assert!(!extract(q, "", false).iter().any(|e| e.key == "moon_light"));
    let q = "你举的例子是月相是地球的影子。我的想法是月球绕地球公转，所以我们看到的受光部分不同，形成了月相。";
    let s = object(&project(&rows(1, q, "", false)), "moon_phase");
    assert_eq!(s.prompted, Performance::Explanation);
    assert_eq!(s.independent, Performance::Unknown);
    assert!(!s.has_conflict);
    let q = "我认为月亮本身不发光，因为它反射太阳光。我的解释对吗？";
    let e = evidence(q, "moon_light");
    assert_eq!(
        (e.support, e.action),
        (Support::Independent, Action::Explained)
    );
}

#[test]
fn tentative_answers_and_unwritten_reasons_are_not_explanations() {
    for q in [
        "我只是试一种可能，月相是地球的影子。",
        "我没把握，月相是地球的影子。",
    ] {
        let s = object(&project(&rows(1, q, "", false)), "moon_phase");
        assert_eq!(s.traces[0].evidence.action, Action::Guessed, "{q}");
        assert!(!s.has_conflict);
        assert_eq!(s.independent, Performance::Encounter);
    }
    for q in [
        "假设一下，月相是地球的影子。",
        "我没说月相是地球的影子。",
        "月相是地球的影子。这不是我的判断。",
        "我不认同月相是地球的影子。",
    ] {
        let e = evidence(q, "moon_phase");
        assert_eq!(
            (e.action, e.conclusion, e.reasoning),
            (Action::Mentioned, Check::Unchecked, Check::Unchecked),
            "{q}"
        );
    }
    assert_eq!(
        evidence("我想跟你说的是，月相是地球的影子。", "moon_phase").support,
        Support::Independent
    );
    for q in [
        "因为快上课了，我只写了结论。月亮本身不发光，反射太阳光。",
        "月亮本身不发光，反射太阳光。这是我写下的两句。",
    ] {
        let e = evidence(q, "moon_light");
        assert_eq!(
            (e.action, e.reasoning),
            (Action::Claimed, Check::Unchecked),
            "{q}"
        );
        assert!(e.is_valid());
    }
    let q = "船重不变，漂浮时浮力不变，只因为海水密度更大。我没写理由。";
    let s = object(&project(&rows(1, q, "", false)), "float_balance");
    assert_eq!(s.independent, Performance::Encounter);
    assert!(!s.has_conflict);
    assert_eq!(
        evidence("月相是不是地球的影子？", "moon_phase").action,
        Action::Asked
    );
}
