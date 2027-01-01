//! Synthetic, deterministic M9 regression. Each row is a full scenario. The
//! current turn is extracted too. No fixture supplies a prebuilt graph state.
use std::collections::BTreeSet;
use wxt_learning::*;

fn add(history: &mut Vec<(i64, Evidence)>, id: i64, q: &str, a: &str, hint: bool) {
    history.extend(extract(q, a, hint).into_iter().map(|e| (id, e)));
}
fn pair(a: &str, b: &str) -> Vec<(i64, Evidence)> {
    let mut h = vec![];
    add(&mut h, 7, a, "", false);
    add(&mut h, 12, b, "", false);
    h
}
fn ask(history: &[(i64, Evidence)], q: &str, a: &str, skip: &[String]) -> Option<Opportunity> {
    let mut h = history.to_vec();
    add(&mut h, 15, q, a, false);
    discover(
        &h,
        Trigger::Automatic {
            question: q,
            answer: a,
        },
        skip,
    )
}
fn topic(o: Option<Opportunity>) -> Option<&'static str> {
    o.map(|o| o.key)
}
const CASES: &str = include_str!("m9.tsv");

#[test]
fn twelve_invitations_from_real_records() {
    let mut keys = BTreeSet::new();
    for row in CASES.lines().skip(1) {
        let cols: Vec<_> = row.split('\t').collect();
        let [
            key,
            first,
            second,
            q,
            q2,
            q3,
            a,
            direct,
            other,
            covered,
            target,
        ] = cols[..]
        else {
            panic!("malformed case")
        };
        assert!(keys.insert(key));
        let h = pair(first, second);
        // Positive: original request, reworded request, another visit, manual.
        for question in [q, q2, q3] {
            let offered = ask(&h, question, a, &[]);
            assert_eq!(
                offered.as_ref().map(|o| o.key),
                Some(key),
                "{question} {h:?}"
            );
            assert_eq!(offered.unwrap().sources, [7, 12]);
        }
        let choice = discover(&h, Trigger::Manual, &[]).unwrap();
        assert_eq!(choice.key, key);
        assert!(is_current(&h, &choice, &[]));
        // Negative: directly asked, shown by teacher, quoted, thinking,
        // skipped, covered by student, withdrawn, unrelated same vocabulary.
        assert_eq!(ask(&h, direct, a, &[]), None, "{key} direct");
        let mut teacher = vec![];
        add(&mut teacher, 7, first, "", false);
        add(&mut teacher, 12, "", second, false);
        assert_eq!(ask(&teacher, q, a, &[]), None, "{key} teacher");
        let mut quote = h.clone();
        for (_, e) in quote.iter_mut().filter(|(id, _)| *id == 7) {
            mark_quoted(e)
        }
        assert_eq!(ask(&quote, q, a, &[]), None, "{key} quotation");
        assert!(!is_current(&quote, &choice, &[]));
        assert_eq!(ask(&h, &format!("先让我自己想，别提示。{q}"), a, &[]), None);
        assert_eq!(ask(&h, q2, a, &[key.to_owned()]), None);
        let mut learned = h.clone();
        add(&mut learned, 14, covered, "", false);
        assert!(
            learned
                .iter()
                .any(|(id, e)| *id == 14 && e.key == target && e.action == Action::Explained),
            "{key} target {:?}",
            extract(covered, "", false)
        );
        assert_eq!(ask(&learned, q, a, &[]), None, "{key} covered");
        let mut deleted = h.clone();
        deleted.retain(|(id, _)| *id != 12);
        assert!(!is_current(&deleted, &choice, &[]));
        assert_eq!(ask(&h, other, a, &[]), None, "{key} unrelated");
        // Additional provenance and idempotency regressions.
        assert_eq!(
            discover(&pair(&format!("我猜{first}"), second), Trigger::Manual, &[]),
            None,
            "{key} guessed"
        );
        assert_eq!(
            discover(
                &pair(&format!("书上说{first}"), second),
                Trigger::Manual,
                &[]
            ),
            None,
            "{key} quote"
        );
        assert_eq!(
            discover(&pair(&format!("{first}吗？"), second), Trigger::Manual, &[]),
            None,
            "{key} asking"
        );
        let mut shared = vec![];
        add(&mut shared, 2, &format!("{first}{second}"), "", false);
        assert_eq!(
            discover(&shared, Trigger::Manual, &[]),
            None,
            "{key} same source"
        );
        let mut prompts = vec![];
        add(&mut prompts, 7, first, "", true);
        add(&mut prompts, 12, second, "", true);
        assert_eq!(
            discover(&prompts, Trigger::Manual, &[]),
            None,
            "{key} all prompted"
        );
        let mut seen = h.clone();
        add(
            &mut seen,
            14,
            &format!("{SUGGESTED}{}", choice.prompt),
            covered,
            false,
        );
        assert!(
            seen.iter()
                .filter(|(id, _)| *id == 14)
                .all(|(_, e)| e.source == Source::Teacher && e.action == Action::Shown)
        );
        assert_eq!(discover(&seen, Trigger::Manual, &[]), None, "{key} shown");
        let mut replay = h.clone();
        replay.extend(h);
        replay.reverse();
        assert!(is_current(&replay, &choice, &[]));
    }
    assert_eq!(keys.len(), 12);
    println!("M9 12 topics × (4 positive + 8 negative) with provenance and replay checks");
}

#[test]
fn historical_keys_and_rebuild() {
    let mut cols = CASES.lines().nth(1).unwrap().split('\t');
    let first = cols.nth(1).unwrap();
    let second = cols.next().unwrap();
    assert!(definition_at(1, "blue_scatter").is_none());
    assert_eq!(definition_at(1, "float_volume"), definition("float_volume"));
    assert!(definition_at(CATALOG_VERSION + 1, "light").is_none());
    let old = extract_v1(first, second, false);
    assert!(
        old.iter()
            .all(|e| e.catalog_version == 1 && e.extractor_version == 3 && !e.is_valid())
    );
    let mut combined = pair(first, second);
    add(&mut combined, 14, &format!("{first}{second}"), "", false);
    assert_eq!(
        topic(discover(&combined, Trigger::Manual, &[])),
        Some("sky_twilight")
    );
    add(&mut combined, 16, "蓝光更难被空气分子散射。", "", false);
    assert_eq!(discover(&combined, Trigger::Manual, &[]), None);
}

#[test]
fn automatic_paraphrases() {
    score_paraphrases(include_str!("m9-paraphrases.tsv"))
}

#[test]
fn another_writer() {
    score_paraphrases(include_str!("m9-fresh.tsv"))
}

#[test]
fn reserve_writer() {
    score_paraphrases(include_str!("m9-reserve.tsv"))
}

#[test]
fn pair_writer() {
    score_paraphrases(include_str!("m9-pairs.tsv"))
}

fn score_paraphrases(dataset: &str) {
    score_rewordings(dataset, 1)
}

fn score_rewordings(dataset: &str, per_topic: usize) {
    let mut ids = std::collections::BTreeMap::new();
    let mut unique_questions = BTreeSet::new();
    let count = 12 * per_topic;
    let (mut hits, mut offered, mut vetoes) = (0, 0, 0);
    for line in dataset.lines().skip(1) {
        let cols: Vec<_> = line.split('\t').collect();
        let [id, q, a, ref denied @ ..] = cols[..] else {
            panic!("invalid paraphrase")
        };
        let mut input = CASES
            .lines()
            .skip(1)
            .find(|l| l.split('\t').next() == Some(id))
            .unwrap()
            .split('\t');
        *ids.entry(id).or_insert(0usize) += 1;
        assert!(unique_questions.insert(q));
        let data = pair(input.nth(1).unwrap(), input.next().unwrap());
        assert!(matches!(denied.len(), 0 | 2));
        if let [quiet, reply] = denied {
            assert_eq!(ask(&data, quiet, reply, &[]), None, "{id} unsolicited");
            vetoes += 1;
        }
        let result = topic(ask(&data, q, a, &[]));
        if result != Some(id) {
            println!("missed {id}, got {result:?}")
        }
        hits += usize::from(result == Some(id));
        offered += usize::from(result.is_some());
        for veto in ["请简答。", "我还在推理。", "我感到沮丧。", "不要补充。"]
        {
            assert_eq!(
                ask(&data, &format!("{veto}{q}"), a, &[]),
                None,
                "{id} {veto}"
            );
            vetoes += 1;
        }
    }
    println!(
        "M9 automatic paraphrases: relevant {hits}/{offered}, opportunities {hits}/{}, interruptions 0/{vetoes}",
        count
    );
    assert_eq!(ids.len(), 12);
    assert!(ids.values().all(|n| *n == per_topic));
    assert!(100 * hits >= 90 * offered && 100 * hits >= 80 * count);
}

#[test]
fn distinguish_a_new_transfer_from_repeating_a_ready_made_explanation() {
    let new_context = "蓝天让我想到同样的原理，因为日落时光在大气里经过的路更长，更多蓝光被散射，所以直射光相对偏红。";
    let status = |text: &str, prior_hint| {
        let mut h = Vec::new();
        add(&mut h, 1, text, "", prior_hint);
        project(&h)
            .into_iter()
            .find(|s| s.key == "red_sunset")
            .unwrap()
    };
    assert_eq!(
        status(new_context, false).independent,
        Performance::Transfer
    );
    assert_eq!(status(new_context, true).independent, Performance::Unknown);
    for opening in [
        "我照着念，",
        "书上说，",
        "课本里这样写，",
        "老师告诉我，",
        "我复述一下，",
    ] {
        assert_eq!(
            status(&format!("{opening}{new_context}"), false).independent,
            Performance::Unknown
        );
    }
    let mut h = Vec::new();
    add(&mut h, 8, "", new_context, false);
    assert!(
        project(&h)
            .iter()
            .all(|s| s.independent == Performance::Unknown)
    );
}

#[test]
fn unsupported_or_negated_conditions_never_turn_into_proof() {
    for (id, claim) in [
        ("length_units", "11米=100厘米。"),
        ("length_units", "1米=100厘米²。"),
        ("sun_colors", "阳光照在花园里有很多颜色的花。"),
        ("sun_colors", "太阳光只有一种颜色。"),
        ("blue_scatter", "在空气里红光比蓝光更容易被散射到不同方向。"),
        ("blue_scatter", "在空气里红光更容易被散射到不同方向。"),
        ("blue_scatter", "蓝光波长更长，所以更难被空气分子散射。"),
        ("shadow_ratio", "台灯下面的影长与物高成比例。"),
        ("moon_phase", "月相是地球的影子。"),
        ("salt_solution", "食盐溶解后就消失了。"),
        ("plant_carbon", "光合作用不消耗二氧化碳。"),
        ("rust_air", "铁生锈不需要水。"),
        ("blood_oxygen", "红细胞不能携带氧气。"),
        ("heart_flow", "心输出量只取决于心率。"),
        ("map_length", "地图上比例尺就是实际距离。"),
        ("source_purpose", "史料的写作目的不影响作者的取舍。"),
        ("binary_order", "二分查找不需要有序。"),
        ("font_shape", "同一个汉字在所有字体里的字形完全相同。"),
    ] {
        assert!(
            extract(claim, "", false)
                .iter()
                .all(|e| e.key != id || e.conclusion != Check::Consistent),
            "{id} {claim}"
        );
    }
}

#[test]
fn exercise_private_decline_and_independent_work_across_all_topics() {
    for line in CASES.lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let data = pair(fields[1], fields[2]);
        let choice = discover(&data, Trigger::Manual, &[]).unwrap();
        assert_eq!(discover(&data, Trigger::Manual, &[choice.key.into()]), None);
        assert!(!is_current(&data, &choice, &[choice.key.into()]));
        for no in [
            "我正尝试自己的推理。",
            "先不拓展。",
            "我觉得是因为这个。",
            "不想讨论别的。",
        ] {
            assert_eq!(
                ask(&data, &format!("{no}{}", fields[3]), fields[6], &[]),
                None
            );
        }
        let prompt = format!("{SUGGESTED}{}", choice.prompt);
        assert!(extract(&prompt, "", false).is_empty());
    }
}

#[test]
fn do_not_treat_any_reference_to_the_subject_as_the_whole_connection() {
    let history = |topic: &str| {
        let mut fields = CASES
            .lines()
            .skip(1)
            .find(|l| l.split('\t').next() == Some(topic))
            .unwrap()
            .split('\t');
        pair(fields.nth(1).unwrap(), fields.next().unwrap())
    };
    let mut moon = history("phase_eclipse");
    let q = "满月时月亮在哪边？";
    let a = "满月时从地球看，太阳和月亮几乎相对。";
    add(
        &mut moon,
        14,
        "",
        "月相随受光面变化，月食则与进入地影有关。",
        false,
    );
    assert_eq!(topic(ask(&moon, q, a, &[])), Some("phase_eclipse"));
    add(
        &mut moon,
        16,
        "",
        "月球轨道有倾角，所以满月未必进入地影发生月食。",
        false,
    );
    assert!(ask(&moon, q, a, &[]).is_none());

    let map = history("map_distance");
    let q = "图例有什么用？";
    assert_eq!(
        topic(ask(
            &map,
            q,
            "图例说明符号代表什么，有时还会把比例尺列在旁边。",
            &[]
        )),
        Some("map_distance")
    );
    assert!(
        ask(
            &map,
            q,
            "地图上有符号和比例尺。比例尺把图上距离与实际距离联系起来。",
            &[]
        )
        .is_none()
    );
    assert!(
        ask(
            &map,
            "图例里的比例尺是什么意思？",
            "图例说明各种符号。",
            &[]
        )
        .is_none()
    );

    let sky = history("sky_twilight");
    assert!(
        ask(
            &sky,
            "落日的光要走多远？",
            "傍晚斜穿大气的路径更长，所以阳光常偏红。",
            &[]
        )
        .is_none()
    );
    let poem = history("poem_history");
    assert!(
        ask(
            &poem,
            "李白为什么用三千尺？",
            "夸张能突出气势，三千尺不能当测量数据。",
            &[]
        )
        .is_none()
    );
}

#[test]
fn technical_subject_questions() {
    score_paraphrases(include_str!("m9-final.tsv"))
}

#[test]
fn held_out_questions() {
    score_rewordings(include_str!("m9-blind.tsv"), 2)
}

#[test]
fn legitimate_route_requests_never_become_a_scale_lesson() {
    let map = pair(
        "1米等于100厘米。",
        "等比例缩放时各边按相同倍数改变，所以形状不变。",
    );
    let q = "地图的图例有什么用？";
    let legend = "看图例的符号，再去找图上的红色实线，就看得出这条路怎么走、连接哪些地方。";
    assert_eq!(topic(ask(&map, q, legend, &[])), Some("map_distance"));
    for route in [
        "地图上的公园怎么走？",
        "你能帮我看图例规划步行路线吗？",
        "地图上哪个符号代表我家附近的地铁站？",
        "地图上哪条路最快？",
        "地图上的小人图标能导航吗？",
    ] {
        assert!(ask(&map, route, legend, &[]).is_none(), "{route}");
    }
    for reply in [
        "图例里的实线告诉你去车站怎么走。",
        "图例里的红线表示步行路线。",
        "符号标出从学校到公园怎么走。",
        "图例还说明比例尺和实际距离。",
    ] {
        assert!(ask(&map, q, reply, &[]).is_none(), "{reply}");
    }
    let plant = pair(
        "植物的根从土壤里吸收水分。",
        "植物利用二氧化碳和水进行光合作用。",
    );
    let q = "叶片里的水来自哪里？";
    assert_eq!(
        topic(ask(
            &plant,
            q,
            "叶片里的水主要来自根从土壤中吸收的水。",
            &[]
        )),
        Some("fresh_dry_mass")
    );
    assert!(
        ask(
            &plant,
            q,
            "根吸收的水会影响植物的鲜重，除去水分后才是干重。",
            &[]
        )
        .is_none()
    );
}

#[test]
fn colloquial_blue_vs_red_scattering_and_white_light_extract_and_discover() {
    // Teacher phrasing from live models must extract both sun_colors and blue_scatter.
    let teacher_sky = "阳光里混着各种颜色的光。空气里的小颗粒会把光向四面八方散开，其中蓝光比红光更容易被散开。于是抬头看天空时，从各个方向散过来的蓝光特别多，天空就显出蓝色。";
    let teacher_sun = "太阳光本身是白色的，但白色不是一种单独的光，而是各种颜色的光混在一起。用三棱镜把阳光分开，就能看到红、橙、黄、绿、蓝、靛、紫连成一条彩带。";
    let t1 = extract("天空为什么是蓝色的？", teacher_sky, false);
    assert!(
        t1.iter()
            .any(|e| e.key == "blue_scatter" && e.source == Source::Teacher),
        "expected teacher blue_scatter in {t1:?}"
    );
    let t2 = extract("太阳光本身是什么颜色的？", teacher_sun, false);
    assert!(
        t2.iter()
            .any(|e| e.key == "sun_colors" && e.source == Source::Teacher),
        "expected teacher sun_colors in {t2:?}"
    );

    // Student independent colloquial explanations unlock sky_twilight (red_sunset).
    let data = pair(
        "太阳光不是单色光，而是由各种颜色的光混合组成的。",
        "空气里的小颗粒会把光向四面八方散开，蓝光比红光更容易被散开。",
    );
    let found = discover(&data, Trigger::Manual, &[]).expect("sky_twilight opportunity");
    assert_eq!(found.key, "sky_twilight");
}
