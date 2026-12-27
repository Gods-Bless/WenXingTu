//! Locked local annotations. An incorrect source, assistance, conclusion or
//! reason loses the hit. Additional objects count against precision.
use std::collections::BTreeSet;
use wxt_learning::*;

fn signature(e: &Evidence) -> &'static str {
    use Action::*;
    use Check::*;
    match (e.action, e.conclusion, e.reasoning) {
        (Asked, Unchecked, Unchecked) => "A",
        (Shown, Unchecked, Unchecked) => "T",
        (Mentioned, Unchecked, Unchecked) => "M",
        (Guessed, Unchecked, Unchecked) => "G",
        (Guessed, Consistent, Unchecked) => "GC",
        (Claimed, Consistent, Unchecked) => "C",
        (Claimed, Conflicting, Unchecked) => "X",
        (Claimed, Consistent, Conflicting) => "W",
        (Explained, Consistent, Consistent) => "E",
        (Applied, Consistent, Consistent) => "P",
        (Transferred, Consistent, Consistent) => "F",
        _ => panic!("unrecognized classification"),
    }
}

#[test]
fn annotated_events() {
    evaluate(include_str!("events.tsv"), 50)
}

#[test]
fn independently_worded_v2_events() {
    evaluate(include_str!("m9-events.tsv"), 36)
}

fn evaluate(raw: &str, count: usize) {
    let mut per_kind = [[0usize; 3]; 2];
    let mut ids = BTreeSet::new();
    let (mut found, mut expected, mut matched) = (0usize, 0usize, 0usize);
    for line in raw.lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, source, hint, text, gold] = fields.as_slice() else {
            panic!("malformed case")
        };
        assert!(ids.insert(*id));
        let (role, support) = match (*source, *hint) {
            ("S", "0") => (Source::Student, Support::Independent),
            ("S", "1") => (Source::Student, Support::Prompted),
            ("T", "0") => (Source::Teacher, Support::Displayed),
            ("Q", "0") => (Source::Student, Support::Quoted),
            _ => panic!("unknown annotation"),
        };
        let events = if role == Source::Teacher {
            extract("", text, false)
        } else {
            extract(text, "", *hint == "1")
        };
        let want: BTreeSet<_> = gold
            .split_whitespace()
            .filter(|s| *s != "-")
            .map(str::to_owned)
            .collect();
        let got: BTreeSet<_> = events
            .iter()
            .map(|e| {
                assert_eq!(e.source, role, "{id}");
                assert_eq!(e.support, support, "{id}");
                format!("{}:{}", e.key, signature(e))
            })
            .collect();
        assert_eq!(events.len(), got.len());
        if got != want {
            println!(
                "{id} missed {:?}, extra {:?}",
                want.difference(&got).collect::<Vec<_>>(),
                got.difference(&want).collect::<Vec<_>>()
            );
        }
        for (i, kind) in [Kind::Concept, Kind::Relation].into_iter().enumerate() {
            let is_kind =
                |s: &&String| definition(s.split_once(':').unwrap().0).unwrap().kind == kind;
            let scores = &mut per_kind[i];
            scores[0] += want.intersection(&got).filter(is_kind).count();
            scores[1] += got.iter().filter(is_kind).count();
            scores[2] += want.iter().filter(is_kind).count();
        }
        matched += want.intersection(&got).count();
        expected += want.len();
        found += events.len();
    }
    assert_eq!(ids.len(), count);
    for (kind, [hits, found, expected]) in [Kind::Concept, Kind::Relation].into_iter().zip(per_kind)
    {
        println!("{count} rows, {kind:?}: matched {hits}, extracted {found}, expected {expected}");
        assert!(
            found > 0 && expected > 0 && hits * 100 >= 95 * found && hits * 100 >= 80 * expected
        );
    }
    println!(
        "matched {matched}, extracted {found}, expected {expected}; precision {:.2}%, recall {:.2}%",
        100.0 * matched as f64 / found as f64,
        100.0 * matched as f64 / expected as f64
    );
    assert!(100 * matched >= 95 * found);
    assert!(100 * matched >= 80 * expected);
}
