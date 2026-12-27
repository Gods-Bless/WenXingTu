//! Keep the public bridge wording, concept evidence and local subject router
//! aligned. Exercise the real extracted records and the chosen branch prompt.
use wxt_engine::teachers::plan;
use wxt_learning::{SUGGESTED, Trigger, discover, extract};

fn route(q: &str) -> Vec<&'static str> {
    plan(q, &[]).guides.iter().map(|g| g.subject()).collect()
}
const PRIORITIES: &[(&str, &str, &[&str])] = &[
    ("sky_twilight", "物理", &["物理"]),
    ("shadow_similarity", "物理", &["物理", "数学"]),
    ("phase_eclipse", "天文", &["天文"]),
    ("lake_salinity", "地理", &["地理", "物理", "化学"]),
    ("fresh_dry_mass", "生物", &["生物"]),
    ("rust_browning", "生物", &["化学", "生物"]),
    ("heart_transport", "生物", &["生物"]),
    ("map_distance", "地理", &["数学", "地理"]),
    ("poem_history", "语文", &["语文", "历史"]),
    ("dunhuang_exchange", "地理", &["地理", "历史"]),
    ("binary_halving", "工程与计算机", &["工程与计算机"]),
    ("text_font", "工程与计算机", &["工程与计算机"]),
];

#[test]
fn discovery_main_questions_and_reviewed_branch_prompts_have_guides() {
    let mut misses = vec![];
    let mut count = 0;
    for row in include_str!("../../wxt-learning/tests/m9.tsv")
        .lines()
        .skip(1)
    {
        let [key, first, second, q, q2, q3, _a, direct, ..]: [&str; 11] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let (_, subject, branch) = *PRIORITIES.iter().find(|r| r.0 == key).unwrap();
        let mut h = vec![];
        for (i, text) in [first, second].into_iter().enumerate() {
            let student = plan(text, &[]);
            if student.guides.is_empty() || student.suggestion().is_some() {
                misses.push(format!("{key} prior {i}"));
            }
            h.extend(
                extract(text, "", false)
                    .into_iter()
                    .map(|e| (i as i64 + 1, e)),
            );
        }
        let choice = discover(&h, Trigger::Manual, &[]).unwrap();
        assert_eq!(choice.key, key);
        let prompt = format!("{SUGGESTED}{}", choice.prompt);
        for (i, question) in [q, q2, q3].into_iter().enumerate() {
            let r = route(question);
            if r != [subject] {
                misses.push(format!("{key} #{i} {r:?}"));
            }
        }
        let lesson = route(&prompt);
        assert!(plan(&prompt, &[]).suggestion().is_none());
        if lesson != branch {
            misses.push(format!("{key} branch {lesson:?}"));
        }
        let direct_route = route(direct);
        if direct_route.is_empty() || !direct_route.iter().all(|s| branch.contains(s)) {
            misses.push(format!("{key} direct {direct_route:?}"));
        }
        count += 1;
    }
    assert_eq!(count, 12);
    assert!(misses.is_empty(), "{misses:?}");
}

#[test]
fn sunset_physics_stops_at_literary_and_student_boundaries() {
    for question in [
        "太阳快落山时，阳光穿过空气的路为什么变长？",
        "蓝光更容易被空气分子散射，跑到不同方向。",
        "阳光看上去是白的，里面有很多颜色的光。",
        "快日落时，到地面的太阳光为什么要经过更多空气呀？",
        "傍晚的阳光，要走得更远吗？",
    ] {
        let p = plan(question, &[]);
        assert_eq!(
            p.guides.first().map(|g| g.name()),
            Some("物理·明澈"),
            "{question}"
        );
        assert!(p.suggestion().is_none());
    }
    for question in [
        "落日这句诗写的是什么心情？",
        "诗中的阳光斜照是什么意思？",
        "满月在诗中有什么象征意义？",
    ] {
        assert_eq!(route(question), ["语文"]);
        assert!(plan(question, &[]).suggestion().is_none());
    }
    for question in [
        "一幅落日。",
        "我有一本画册。",
        "一个字体。",
        "为了写日记，我在傍晚走得更远。",
        "今日日落时分。",
        "想听一个苹果的笑话。",
        "叶片。",
        "他说自己是有序的。",
        "我很沮丧，光散射真难懂。",
        "不讲物理，阳光穿过大气的路径有多长？",
    ] {
        assert!(route(question).is_empty(), "{question}");
        assert!(plan(question, &[]).suggestion().is_none());
    }
}

#[test]
fn alternative_wording_keeps_the_explanation_in_scope() {
    let mut count = 0;
    for row in include_str!("../../wxt-learning/tests/m9-paraphrases.tsv")
        .lines()
        .skip(1)
    {
        let [key, question, _]: [&str; 3] = row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let (_, subject, _) = *PRIORITIES.iter().find(|r| r.0 == key).unwrap();
        let teachers = route(question);
        if key == "dunhuang_exchange" {
            // The question asks about the site's significance in the corridor.
            assert!(teachers.contains(&"历史"));
        } else {
            assert!(teachers.contains(&subject), "{key} {teachers:?}");
        }
        count += 1;
    }
    assert_eq!(count, 12);
}
