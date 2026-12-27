//! Every positive example enters through the same public extractor that handles
//! an authorized exchange. No synthetic mastery states or direct graph edits.
use std::collections::BTreeSet;
use wxt_learning::*;

const SHIP: &str = "我认为浮力不变，因为船的总重量没变，漂浮时浮力等于重力。";
const DENSITY: &str = "密度就是单位体积的质量。";
const WATERLINE: &str = "船身上的水线是用来做什么的？";
const ANSWER: &str = "水线表示船体和水面相交的位置。";

fn turns(code: &str) -> Vec<(i64, Evidence)> {
    let mut rows = Vec::new();
    for (i, token) in code.split(',').enumerate() {
        let (q, a, hinted) = match token {
            "F" => (SHIP, "", false),
            "D" => (DENSITY, "", false),
            "B" => ("浮力是液体对物体竖直向上的力。", "", false),
            "H" => (DENSITY, "", true),
            "T" => ("船浮起来是怎么回事？", SHIP, false),
            "G" => ("我猜漂浮时浮力等于重力。", "", false),
            "Q" => ("老师说，漂浮时浮力等于重力。", "", false),
            "X" => ("船重不变，船浮稳后浮力变大了。", "", false),
            "K" => (
                "船的总重不变，漂浮时浮力等于重力，所以浮力不变。海水密度更大，排水体积更小。",
                "",
                false,
            ),
            "C" => (
                "因为空气中的水蒸气遇冷凝结成水珠，所以冷瓶外面有小水珠。",
                "",
                false,
            ),
            "L" => (
                "因为空气中的水蒸气遇冷凝结成水珠，所以清晨草叶上有了露珠。",
                "",
                false,
            ),
            "J" => (
                "冷瓶上的水珠和草叶的露珠都是空气中的水蒸气遇冷凝结成的水滴。",
                "",
                false,
            ),
            "V" => ("空气中的水蒸气遇冷凝结成水珠。", "", false),
            "E" => ("因为汗水蒸发吸热，所以皮肤变凉。", "", false),
            "U" => ("蒸发放热。", "", false),
            "R" => ("蒸发和凝结是一对相反的过程。", "", false),
            "P" => ("李白《月下独酌》的三位是诗人、明月和影子。", "", false),
            "S" => ("因为光沿直线传播，挡住月光就会形成影子。", "", false),
            "A" => (
                "李白《月下独酌》里，光沿直线传播，所以人挡住月光就会形成影子。",
                "",
                false,
            ),
            _ => panic!("unknown case tag {token}"),
        };
        rows.extend(extract(q, a, hinted).into_iter().map(|e| (i as i64 + 1, e)));
    }
    rows
}

#[derive(Default)]
struct Report {
    count: usize,
    opportunities: usize,
    offered: usize,
    correct: usize,
    quiet: usize,
    intrusions: usize,
}
impl Report {
    fn register(&mut self, expected: &str, actual: &str) {
        self.count += 1;
        self.opportunities += usize::from(expected != "-");
        self.offered += usize::from(actual != "-");
        self.correct += usize::from(actual == expected && actual != "-");
        self.quiet += usize::from(expected == "-");
        self.intrusions += usize::from(expected == "-" && actual != "-");
    }
    fn report(&self, mode: &str) {
        let pct = |n: usize, d: usize| 100.0 * n as f64 / d.max(1) as f64;
        println!(
            "{mode}: {} cases. Relevant {}/{} ({:.2}%), opportunities {}/{} ({:.2}%), unwanted {}/{} ({:.2}%)",
            self.count,
            self.correct,
            self.offered,
            pct(self.correct, self.offered),
            self.correct,
            self.opportunities,
            pct(self.correct, self.opportunities),
            self.intrusions,
            self.quiet,
            pct(self.intrusions, self.quiet)
        );
    }
}

#[test]
fn annotated_selection_and_timing() {
    let (mut total, mut automatic, mut manual) =
        (Report::default(), Report::default(), Report::default());
    let mut ids = BTreeSet::new();
    for line in include_str!("discovery.tsv").lines().skip(1) {
        let v = line.split('\t').collect::<Vec<_>>();
        let [id, prior, mode, question, answer, expected] = v.as_slice() else {
            panic!("malformed annotation")
        };
        assert!(ids.insert(*id));
        let mut rows = turns(prior);
        let mut skipped = Vec::new();
        let trigger = if *mode == "manual" {
            Trigger::Manual
        } else {
            if *mode != "auto" {
                skipped.push((*mode).to_owned());
            }
            rows.extend(
                extract(question, answer, true)
                    .into_iter()
                    .map(|e| (100, e)),
            );
            Trigger::Automatic { question, answer }
        };
        let actual = discover(&rows, trigger, &skipped).map_or("-", |o| {
            assert!(is_current(&rows, &o, &skipped), "{id}");
            assert!(!o.sources.is_empty());
            o.key
        });
        total.register(expected, actual);
        let group = if *mode == "manual" {
            &mut manual
        } else {
            &mut automatic
        };
        group.register(expected, actual);
        if actual != *expected {
            println!("{id} expected {expected}, got {actual}");
        }
    }
    total.report("all");
    automatic.report("automatic");
    manual.report("manual");
    assert!(ids.len() >= 50 && automatic.opportunities >= 10 && automatic.quiet >= 20);
    for group in [total, automatic, manual] {
        assert!(group.correct * 100 >= group.offered * 90);
        assert!(group.correct * 100 >= group.opportunities * 80);
        assert_eq!(group.intrusions, 0);
    }
}

#[test]
fn authorization_refresh_cannot_fall_back_to_invalid_or_deleted_foundations() {
    let mut data = turns("F,D");
    let original = discover(&data, Trigger::Manual, &[]).unwrap();
    assert_eq!(original.sources, [1, 2]);
    data.reverse();
    data.extend(data.clone());
    assert!(is_current(&data, &original, &[]));
    let skip = vec![original.key.to_owned()];
    assert!(discover(&data, Trigger::Manual, &skip).is_none());
    assert!(!is_current(&data, &original, &skip));
    data.retain(|(id, _)| *id != 1);
    assert!(!is_current(&data, &original, &[]));
    assert!(discover(&data, Trigger::Manual, &[]).is_none());
    let mut quoted = turns("F,D");
    for (_, e) in quoted.iter_mut().filter(|(id, _)| *id == 2) {
        mark_quoted(e);
    }
    assert!(!is_current(&quoted, &original, &[]));
    assert!(discover(&quoted, Trigger::Manual, &[]).is_none());
    for code in ["F,D,K", "F,D,X"] {
        assert!(!is_current(&turns(code), &original, &[]));
    }
    let mut other = turns("F,D");
    for (id, _) in &mut other {
        *id += 300;
    }
    assert!(!is_current(&other, &original, &[]));
}

#[test]
fn all_links_have_safe_opaque_shortcuts_and_teaching_is_not_student_speech() {
    let mut keys = BTreeSet::new();
    for prior in ["F,D", "C", "C,E", "P,S"] {
        let source = turns(prior);
        let mut opportunity = discover(&source, Trigger::Manual, &[]).unwrap();
        assert!(keys.insert(opportunity.key));
        assert!(
            opportunity
                .key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '_')
        );
        assert!(opportunity.title.ends_with('？'));
        for word in [
            "浮力不变",
            "吃水变浅",
            "凝结",
            "相反",
            "都来自",
            "会消失",
            "得分",
            "掌握",
            "等级",
        ] {
            assert!(!opportunity.title.contains(word));
        }
        assert!(!opportunity.prompt.contains('#') && !opportunity.prompt.contains(SHIP));
        let q = format!("{SUGGESTED}{}", opportunity.prompt);
        let response = extract(&q, SHIP, true);
        assert!(!response.is_empty());
        assert!(
            response
                .iter()
                .all(|e| e.source == Source::Teacher && e.action == Action::Shown)
        );
        assert!(extract(&q, "", false).is_empty());
        assert!(!allow_extension(&q, ANSWER));
        opportunity.prompt = "arbitrary replacement";
        assert!(!is_current(&source, &opportunity, &[]));
    }
}

#[test]
fn no_automatic_invitation_during_independent_work_or_uncertainty() {
    let rows = turns("F,D");
    assert!(allow_extension(WATERLINE, ANSWER));
    for (q, a) in [
        ("我自己想一下水线的题目。", ANSWER),
        ("只给我吃水的结论。", ANSWER),
        ("我认为船的吃水和浮力有关。", ANSWER),
        ("船的吃水我还没想明白。", ANSWER),
        ("让我先算算吃水。", ANSWER),
        ("我很沮丧，水线怎么看？", ANSWER),
        (WATERLINE, "请补充一下船的类型。"),
        (WATERLINE, ""),
        (WATERLINE, "你说的是什么水线？"),
    ] {
        assert!(!allow_extension(q, a), "{q}");
        assert!(
            discover(
                &rows,
                Trigger::Automatic {
                    question: q,
                    answer: a
                },
                &[]
            )
            .is_none()
        );
    }
}

#[test]
fn data_integrity_and_consent_are_not_inferred_from_missing_rows() {
    let mut data = turns("F,D");
    let mut broken = data[0].clone();
    broken.1.extractor_version -= 1;
    data.push(broken);
    assert!(discover(&data, Trigger::Manual, &[]).is_none());
    let mut duplicate = data[0].clone();
    mark_quoted(&mut duplicate.1);
    data.pop();
    data.push(duplicate);
    assert!(discover(&data, Trigger::Manual, &[]).is_none());
    let mut json = serde_json::to_value(&data[0].1).unwrap();
    json.as_object_mut().unwrap().remove("context");
    let old: Evidence = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(old.context, Context::Unspecified);
    json["unknown"] = serde_json::json!("do not trust");
    assert!(serde_json::from_value::<Evidence>(json).is_err());
}

#[test]
fn average_density_of_the_hull_does_not_reveal_the_waterline_connection() {
    let steel = "钢船能浮起来，不是钢变轻了，而是船做成中空后，整体‘平均密度’变小了。浮力等于排开水的重力，船越往下沉，排开的水越多，浮力越大。当浮力增大到等于船和船内货物的总重时，就浮稳了。";
    let rows = |id, q: &str, a: &str| extract(q, a, false).into_iter().map(move |e| (id, e));
    let mut history = rows(1, "为什么钢船能浮起来？", steel).collect::<Vec<_>>();
    let after = Trigger::Automatic {
        question: WATERLINE,
        answer: ANSWER,
    };
    assert!(discover(&history, after, &[]).is_none());
    history.extend(rows(6, SHIP, ""));
    history.extend(rows(7, DENSITY, ""));
    history.extend(rows(11, WATERLINE, ANSWER));
    assert_eq!(discover(&history, after, &[]).unwrap().sources, [6, 7]);
    for answer in [
        "同一艘船在海水里吃水更浅。因为海水比淡水密度更大。",
        "海水密度更大，需要排开更少的水，船的浮力不变。",
        "同一艘船总重不变，浮力不变。海水密度更大，船浮得更高。",
    ] {
        let mut revealed = history.clone();
        revealed.extend(rows(12, "多说一点。", answer));
        assert!(
            discover(&revealed, Trigger::Manual, &[]).is_none(),
            "{answer}"
        );
        let target = project(&revealed)
            .into_iter()
            .find(|s| s.key == "float_volume")
            .unwrap();
        assert_eq!(target.independent, Performance::Unknown);
    }
}

#[test]
fn matching_words_do_not_override_the_topic_or_interrupt_a_statement() {
    let rows = turns("F,D");
    for q in [
        "《吃水不忘挖井人》的中心思想是什么？",
        "吃水果为什么能补充水分？",
        "工厂流水线是怎么运转的？",
        "我来算一算这艘船的吃水。",
    ] {
        assert!(
            discover(
                &rows,
                Trigger::Automatic {
                    question: q,
                    answer: ANSWER
                },
                &[]
            )
            .is_none(),
            "{q}"
        );
    }
    assert!(
        discover(
            &rows,
            Trigger::Automatic {
                question: "我看到船身上有条水线，是什么意思？",
                answer: ANSWER
            },
            &[]
        )
        .is_some()
    );
}
