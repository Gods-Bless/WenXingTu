//! Regressions from independent 0.2.0 classroom scenarios, with synthetic variants.
use wxt_learning::*;

fn student(text: &str, key: &str) -> Evidence {
    extract(text, "", false)
        .into_iter()
        .find(|e| e.key == key)
        .unwrap_or_else(|| panic!("{key} missing for {text}"))
}
fn rows(id: i64, text: &str) -> Vec<(i64, Evidence)> {
    extract(text, "", false)
        .into_iter()
        .map(|e| (id, e))
        .collect()
}
const BOAT: &str = "浮得更高！因为海水的浮力比河水大，把船托起来了。";
const GLASSES: &str =
    "冬天戴眼镜进暖气房，屋里空气中的水蒸气遇到冷镜片凝结成小水珠，就像冷瓶外的水珠一样。";
const DEW: &str =
    "等等，清晨的露珠不就跟我上次问的冰饮料瓶外面长水珠一回事嘛！都是空气里水蒸气遇冷凝结成的！";

#[test]
fn correct_draft_with_wrong_reason_is_not_a_success() {
    for s in [BOAT, "同一艘船从河水开到海水里吃水更浅，因为浮力更大了。"] {
        let e = student(s, "float_volume");
        assert_eq!(
            (e.action, e.conclusion, e.reasoning),
            (Action::Claimed, Check::Consistent, Check::Conflicting)
        );
        let state = project(&[(1, e)]).pop().unwrap();
        assert!(state.has_conflict);
        assert_eq!(state.independent, Performance::Encounter);
        assert_eq!(state.last_consistent_id, None);
    }
}
#[test]
fn window_or_lens_is_a_new_application() {
    for s in [
        "暖屋空气中的水蒸气遇到冷窗户玻璃凝结成小水珠，所以窗户会起雾。",
        "空气里的水蒸气在冷玻璃上凝结，窗户上蒙上了雾气。",
        "冬天进屋，空气中的水蒸气碰到冷镜片凝结成小水滴。",
        "窗玻璃会起雾，是因为空气里的水蒸气遇冷凝结。",
    ] {
        assert_eq!(student(s, "condense_water").action, Action::Applied, "{s}");
    }
}
#[test]
fn oral_comparison_with_the_same_mechanism_counts_as_transfer() {
    for s in [
        GLASSES,
        DEW,
        "窗外的晨露与冷玻璃上的水珠一样，都是空气中的水蒸气碰上冷表面凝结成的。",
    ] {
        assert_eq!(
            student(s, "condense_water").action,
            Action::Transferred,
            "{s}"
        );
    }
}
#[test]
fn dew_accepts_oral_variations() {
    for word in ["遇冷", "遇到冷", "碰上冷", "碰到冷", "遇上冷"] {
        let s = format!("因为空气里的水蒸气{word}草叶凝结，所以清晨草叶上有露珠。");
        assert_eq!(student(&s, "condense_water").action, Action::Applied, "{s}");
    }
}
#[test]
fn oxidation_analogy_keeps_a_partial_statement_and_no_unstated_conditions() {
    let s = "切开的苹果变褐和铁生锈都涉及氧化，不过它们是不同的过程。";
    let e = student(s, "two_oxidations");
    assert_eq!(
        (e.action, e.conclusion, e.reasoning),
        (Action::Claimed, Check::Consistent, Check::Unchecked)
    );
    assert!(
        extract(s, "", false)
            .iter()
            .all(|e| !matches!(e.key.as_str(), "brown_enzyme" | "rust_air"))
    );
}
#[test]
fn xiaocheng_day_28_nuts_link_requires_both_sources_and_an_oxygen_explanation() {
    let mut h = rows(1, "果肉褐变与酶有关。");
    let mut r = rows(10, "铁生锈是铁和氧气、水发生反应的结果。");
    let q = "为什么真空包装里的坚果不容易有哈喇味？";
    let a = "真空包装减少了坚果与氧气的接触，减慢了油脂氧化的速度。";
    let trigger = Trigger::Automatic {
        question: q,
        answer: a,
    };
    assert!(discover(&h, trigger, &[]).is_none());
    h.append(&mut r);
    assert_eq!(
        discover(&h, Trigger::Manual, &[]).unwrap().key,
        "rust_browning"
    );
    assert_eq!(
        discover(&h, trigger, &[]).map(|o| o.key),
        Some("rust_browning")
    );
    assert!(discover(&h, trigger, &["rust_browning".into()]).is_none());
    for (question, answer) in [
        ("真空包装的坚果是什么品牌？", a),
        ("真空包装的坚果变味了还能吃吗？", a),
        ("坚果为什么变味？只要一句话，别追问。", a),
        (q, "真空包装把空气抽走了一部分。"),
        (q, "氧化完全无关，只是阻挡湿气。"),
    ] {
        assert!(
            discover(&h, Trigger::Automatic { question, answer }, &[]).is_none(),
            "{question} {answer}"
        );
    }
    for (_, e) in h.iter_mut().filter(|(id, _)| *id == 10) {
        mark_quoted(e)
    }
    assert!(discover(&h, trigger, &[]).is_none());
}
#[test]
fn inertial_law_aliases_and_balloon_are_real_objects() {
    let s = "牛顿第一定律也叫惯性定律。";
    let law = student(s, "inertia_law");
    assert_eq!(law.kind, Kind::Concept);
    assert_eq!(student("什么是惯性定律？", "inertia_law").label, law.label);
    let h = rows(1, s);
    assert_eq!(h.iter().filter(|(_, e)| e.key == "inertia_law").count(), 1);
    for q in ["惯性定律", "牛顿第一定律"] {
        assert!(render(&h, q).contains("inertia_law"))
    }
    assert_eq!(
        student("热气球为什么能升空？", "hot_air_balloon").action,
        Action::Asked
    );
}

#[test]
fn partial_comparison_is_not_a_full_explanation_and_retries_are_idempotent() {
    let s = "苹果切面褐变和铁生锈都涉及氧化。";
    let a = "一种涉及酶和氧，另一种常见于潮湿空气里的铁。";
    let mut h: Vec<_> = extract(s, a, false).into_iter().map(|e| (1, e)).collect();
    assert_eq!(student(s, "oxidation").action, Action::Claimed);
    let fruit = "因为水果褐变和铁生锈都涉及氧化，水果有酶和氧气参与，但是过程不同。";
    assert!(
        !extract(fruit, "", false)
            .iter()
            .any(|e| e.key == "rust_air")
    );
    assert_eq!(student(s, "two_oxidations").action, Action::Mentioned);
    let first = project(&h);
    h.extend(h.clone());
    assert_eq!(project(&h), first);
    assert!(discover(&h, Trigger::Manual, &[]).is_none());
}

#[test]
fn boat_counterexamples_do_not_invent_a_conflict() {
    for s in [
        "船吃水更浅是因为海水的浮力比河水大吗？",
        "船在海水里浮得更高，不是因为海水的浮力比河水大。",
        "这两艘船的载重不同，一艘在海水里浮得更高，因为海水的浮力比河水大。",
        "船从河水进入海水，装货后浮得更高，因为浮力更大。",
        "船从海水开到河水里会浮得更高，因为浮力更大。",
        "船从海水里开到河水里会浮得更高，因为浮力更大。",
        "船被绳子拉住，在海水里浮得更高，因为海水的浮力比河水大。",
        "我猜船在海水里浮得更高，因为海水的浮力比河水大。",
    ] {
        assert!(
            !project(&rows(1, s))
                .iter()
                .any(|e| e.key == "float_volume" && e.has_conflict),
            "{s}"
        );
    }
    let mut observations = rows(1, BOAT);
    for (_, item) in &mut observations {
        mark_quoted(item);
    }
    assert!(
        project(&observations)
            .iter()
            .all(|s| !s.has_conflict && s.independent == Performance::Unknown)
    );
}

#[test]
fn repeated_single_scenes_and_hints_cannot_fake_independent_transfer() {
    let mut h = Vec::new();
    for (id, scene) in [(1, "冷饮瓶"), (2, "冷玻璃瓶"), (3, "玻璃水杯")] {
        let s =
            format!("空气里的水蒸气遇到冷表面凝结成小水珠，所以{scene}外壁也会有一样的小水珠。");
        let e = student(&s, "condense_water");
        assert_eq!((e.action, e.context), (Action::Applied, Context::Bottle));
        h.push((id, e));
    }
    assert_eq!(project(&h)[0].independent, Performance::Application);
    assert_eq!(
        discover(&h, Trigger::Manual, &[]).unwrap().key,
        "dew_bottle"
    );
    let lenses = student(GLASSES, "condense_water");
    assert_eq!(lenses.context, Context::BottleLens);
    h.push((4, lenses));
    assert_eq!(project(&h)[0].independent, Performance::Transfer);
    assert_eq!(
        discover(&h, Trigger::Manual, &[]).unwrap().key,
        "dew_bottle"
    );
    h.push((5, student(DEW, "condense_water")));
    assert!(discover(&h, Trigger::Manual, &[]).is_none());
    h.retain(|(id, _)| *id < 4);
    assert_eq!(project(&h)[0].independent, Performance::Application);
    assert!(extract(&format!("{SUGGESTED}{GLASSES}"), "", false).is_empty());
    for scenario in [
        extract(GLASSES, "", true),
        extract("", GLASSES, false),
        extract(&format!("课本写着，{GLASSES}"), "", false),
    ] {
        let view = project(&scenario.into_iter().map(|e| (1, e)).collect::<Vec<_>>());
        assert!(view.iter().all(|s| s.independent == Performance::Unknown));
    }
    for s in [
        "窗户和镜片上的水珠大小都一样。",
        "我关上窗户。空气里的水蒸气在冷瓶上凝结成了大小一样的水珠。",
        "窗户和镜片的水珠都是空气中的水蒸气遇冷凝结成的吗？",
        "空气中的水蒸气遇冷不凝结，镜片上的雾气和瓶上水珠是一样的。",
        "只要空气里的水蒸气遇到冷镜片就一定凝结成像瓶子外面一样的水珠。",
    ] {
        assert!(
            !extract(s, "", false)
                .iter()
                .any(|e| e.action == Action::Transferred),
            "{s}"
        );
    }
}
#[test]
fn catalog_extensions_keep_conditions_visible_and_reject_unjustified_links() {
    for (key, s) in [
        (
            "inertia_motion",
            "牛顿第一定律说，在惯性参考系中，合外力为零时物体保持静止或匀速直线运动。",
        ),
        (
            "balloon_lift",
            "热气球里的空气受热后密度减小，起升时浮力大于总重，所以热气球能从静止开始上升。",
        ),
        ("sync_period", "地球同步卫星的公转周期等于地球自转周期。"),
        ("sync_period", "地球同步轨道的轨道周期是一个恒星日。"),
    ] {
        assert_eq!(student(s, key).action, Action::Explained);
        assert_eq!(
            student(&format!("{s}是这样吗？"), key).action,
            Action::Asked
        );
        assert!(render(&rows(1, s), key).contains("条件"));
        assert_eq!(definition_at(2, key), None);
    }
    for (key, s) in [
        ("inertia_motion", "惯性定律说，合外力为零时物体必须静止。"),
        ("balloon_lift", "热气球只要空气密度降低就一定能升空。"),
        ("balloon_lift", "热气球匀速上升时浮力始终大于总重。"),
        (
            "sync_period",
            "地球同步卫星的公转周期与地球自转周期相等，所以一定静止。",
        ),
        ("sync_period", "地球同步卫星的公转周期等于地球公转周期。"),
        ("sync_period", "地球同步卫星的公转周期不等于地球自转周期。"),
    ] {
        assert_eq!(student(s, key).conclusion, Check::Unchecked, "{s}");
    }
    assert!(
        extract("太阳同步轨道和当地太阳时有什么关系？", "", false)
            .iter()
            .all(|e| e.key != "geosynchronous")
    );
    assert!(
        definition("sync_period")
            .unwrap()
            .condition
            .contains("赤道")
    );
}
#[test]
fn old_observations_stay_reproducible_and_never_project() {
    for s in [
        GLASSES,
        BOAT,
        "因为空气里的水蒸气遇到冷草叶凝结，所以清晨草叶上有露珠。",
    ] {
        let old = extract_v2(s, "", false);
        assert!(
            old.iter()
                .any(|e| matches!(e.key.as_str(), "condense_water" | "float_volume"))
        );
        assert!(old.iter().all(|e| e.action == Action::Mentioned
            && e.catalog_version == 2
            && e.extractor_version == 4
            && !e.is_valid()));
    }
    assert!(extract_v2("热气球与惯性定律。", "", false).is_empty());
    assert_eq!(definition_at(2, "sun_colors"), definition("sun_colors"));
    assert!(definition_at(2, "inertia_law").is_none());
}
