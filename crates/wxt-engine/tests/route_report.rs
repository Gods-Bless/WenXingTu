//! Public, synthetic paraphrases of multi-subject and choice regressions.
use wxt_engine::{provider::Exchange, teachers::plan};

fn subjects(q: &str) -> Vec<&'static str> {
    plan(q, &[]).guides.iter().map(|g| g.subject()).collect()
}

fn said(question: &str) -> Exchange {
    Exchange {
        question: question.into(),
        answer: "无关的教师用语，先不看光学了。".into(),
    }
}

#[test]
fn separate_tasks_receive_guides_while_incidental_numbers_stay_literary() {
    let mut mismatches = Vec::new();
    for (q, expected) in [
        (
            "‘一去二三里，烟村四五家’里为什么连着写这么多数字？读起来有什么感觉？",
            &["语文"][..],
        ),
        (
            "古人说‘水能载舟，亦能覆舟’，原本是在比喻什么？从物理上看，什么情况下船真的会翻？",
            &["历史", "物理"],
        ),
        ("从物理来说，这是什么现象？", &["物理"]),
        (
            "‘横看成岭侧成峰’用了什么写法？从地理角度看，山脉是怎样形成的？",
            &["语文", "地理"],
        ),
        ("地球离太阳远一倍，阳光会少一半吗？", &["天文", "物理"]),
        ("先跳过面积平方的补充，火星上看到的太阳有多大？", &["天文"]),
        ("声音在空气里传得快，还是在水里传得快？那光呢？", &["物理"]),
        (
            "敦煌莫高窟的壁画为什么能在沙漠里保存上千年？那些颜料是用什么做的？",
            &["地理", "历史", "化学"],
        ),
        (
            "‘大漠孤烟直，长河落日圆’里的落日为什么看起来又大又圆，而且诗人为什么只用‘直’和‘圆’两个字？",
            &["语文", "物理"],
        ),
        (
            "为什么切开的苹果放一会儿会变褐色？家里能涂柠檬汁防止变黑吗？",
            &["生物", "化学"],
        ),
        ("如果把一艘船上的货物堆在一边，船为什么会翻？", &["物理"]),
        (
            "太阳离地球的距离变成两倍，到达地面的阳光强度会怎样？",
            &["天文", "物理"],
        ),
        (
            "古诗中的落日为什么看上去特别大？诗里写红色的落日有什么用意？",
            &["语文", "物理"],
        ),
        (
            "古诗中的落日有什么含义，傍晚阳光穿越大气的光程为什么更长？",
            &["语文", "物理"],
        ),
        ("先不看光学，月光在诗中象征什么？", &["语文"]),
        ("请别跳过物理，月光真的能照出影子吗？", &["物理"]),
        ("诗中落日的红色表达了什么感情？", &["语文"]),
        ("‘大漠孤烟直，长河落日圆’的圆字有何妙处？", &["语文"]),
        ("苹果切面为什么变褐色？", &["生物"]),
        ("我买了颜料和柠檬汁。", &[]),
        ("这篇短文里的翻船是个比喻吗？", &["语文"]),
    ] {
        let actual = subjects(q);
        if actual != expected {
            mismatches.push(format!("{q}: {actual:?} expected {expected:?}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn an_ignored_or_declined_invitation_does_not_return_under_another_teacher() {
    let initial = "李白说‘对影成三人’，第三位是谁？";
    let decline = "先不看光学了，继续讲李白这首诗的下一句‘我歌月徘徊’。";
    let again = "李白在《月下独酌》里为什么说举杯邀明月？";
    assert!(plan(initial, &[]).suggestion().is_some());
    assert!(
        plan(again, &[said(initial), said(decline)])
            .suggestion()
            .is_none()
    );
    assert!(plan(again, &[said(decline)]).suggestion().is_none());
    assert!(plan(again, &[said(initial)]).suggestion().is_none());
    assert!(
        plan(again, &[said("请先跳过物理。")])
            .suggestion()
            .is_none()
    );
    assert!(
        plan(again, &[said("请讲诗人身世。")])
            .suggestion()
            .is_some()
    );
    let explicit = plan("月光真的能照出影子吗？", &[said(decline)]);
    assert_eq!(explicit.guides[0].subject(), "物理");
    assert!(explicit.suggestion().is_none());
    assert!(plan("潜艇是怎么改变浮力的？", &[said(decline)]).guides[0].subject() == "物理");
    assert!(
        plan("轮船的浮力从哪里来？", &[said(decline)])
            .suggestion()
            .is_some()
    );
    assert!(
        plan("月相怎样变化？", &[said("先不聊天文。")])
            .suggestion()
            .is_none()
    );
    assert!(
        plan("月相怎样变化？", &[said("不想听历法。")])
            .suggestion()
            .is_none()
    );
}

#[test]
fn graph_offers_also_respect_declines_but_subject_mentions_do_not_count() {
    let prompt = "李白《月下独酌》里说“对影成三人”。假设云遮住了月亮，影子会怎样？请区分有无其他光源，先说光照，再说诗意，不把假设当作诗人的真实经历。";
    let float = "同一艘船在河水和海水中静止漂浮，受的浮力一样吗？";
    let q = "为什么李白要和月亮喝酒？";
    let p = plan(q, &[said("先不看光学了。")]);
    assert!(!p.allows_link(prompt));
    assert!(p.allows_link(float));
    assert!(!plan("先跳过物理，继续讲这首诗。", &[]).allows_link(float));
    assert!(!plan(q, &[said("先不讲物理。")]).allows_link(float));
    for h in [
        "阳光的传播是光学的内容吗？",
        "李白说对影成三人，第三位是谁？",
    ] {
        let p = plan(q, &[said(h)]);
        assert!(p.allows_link(prompt));
        assert!(p.allows_link(float));
    }
    assert_eq!(plan(float, &[said("不看物理")]).guides[0].subject(), "物理");
}

#[test]
fn paraphrases_from_followup_review_keep_the_specific_missing_task() {
    let mut misses = vec![];
    for (q, expected) in [
        (
            "“水能载舟，亦能覆舟”比喻什么？从物理上看，船为什么会翻？",
            &["历史", "物理"][..],
        ),
        ("不补面积的内容了，在火星上看太阳会有多大？", &["天文"]),
        ("面积的部分先不讲，从火星看太阳是什么样子？", &["天文"]),
        (
            "敦煌莫高窟的壁画为什么能保存很久？古人用什么做颜料？",
            &["历史", "化学"],
        ),
        ("敦煌壁画里佛像的服饰体现了怎样的历史交流？", &["历史"]),
        (
            "如果有人说鲸鱼是鱼，哪里说错了？鲸到底属于什么？",
            &["生物"],
        ),
        ("蓝鲸和海豚都属于哺乳类吗？", &["生物"]),
        (
            "为什么切开的苹果会变褐色？柠檬汁为什么能延缓这一现象？",
            &["生物", "化学"],
        ),
        ("真空包装的坚果为什么不容易有哈喇味？", &["化学"]),
        ("核桃放久了为何有股哈啦味？", &["化学"]),
        ("我想写一个鲸鱼的童话。", &[]),
        ("如何求这个三角形的面积？", &["数学"]),
        ("古人用颜料画了什么？", &["历史"]),
        ("诗里翻船代表什么？", &["语文"]),
        ("柠檬汁为什么能延缓这一现象？", &[]),
        ("我喜欢吃坚果。", &[]),
        ("热气球为何能上升？", &["物理"]),
        ("牛顿第一定律说的是什么？", &["物理"]),
        ("地球同步轨道离地多高？", &["天文"]),
        (
            "苹果切开后为什么会变褐？柠檬汁能延缓变色吗？",
            &["生物", "化学"],
        ),
        ("地球上的沙漠从地图上看有多大？", &["地理"]),
        ("真空包装上写了几个字？", &[]),
    ] {
        let actual = subjects(q);
        if actual != expected {
            misses.push(format!("{q} got {actual:?}, expected {expected:?}"));
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    let q = "为什么切开的苹果会变褐色？柠檬汁为什么能延缓这一现象？";
    let p = plan(q, &[]);
    assert!(p.guides[1].focus(q).contains("苹果"));
}

#[test]
fn spoken_variants_reach_the_relevant_subject() {
    for (q, subject) in [
        ("月亮有时候圆有时候像小船，这是为什么？", "天文"),
        ("海边为什么白天吹海风，晚上会吹陆风？", "地理"),
        ("搅拌能让糖溶得更多吗？", "化学"),
        ("糖水是不是甜两倍？请从质量分数解释。", "化学"),
        ("汽车匀速直行，从车厢里松手，小球的轨迹一样吗？", "物理"),
        ("1/2 加 1/3 怎样算？", "数学"),
    ] {
        assert!(subjects(q).contains(&subject), "{q}");
    }
    assert!(!subjects("云有时候圆，有时候像小船，这是什么修辞？").contains(&"天文"));
}

#[test]
fn relative_motion_requires_a_physical_task() {
    for q in [
        "我会列方程，两车同向匀速，红车多久追上蓝车？",
        "没学过参照物，从蓝车里面看相对运动呢？",
        "近大远小和帆船的船身先消失是同一回事吗？",
        "两船同时向东匀速行驶，橙船多久能追上？",
    ] {
        assert!(subjects(q).contains(&"物理"), "{q}");
    }
    assert!(!subjects("在诗里追上小船用了什么修辞？").contains(&"物理"));
}

#[test]
fn opting_out_of_poetry_keeps_the_optics_question() {
    let topic = subjects("瀑布边的小水滴为什么能形成彩虹？请讲光，不讲诗和算术。");
    assert!(topic.contains(&"物理"));
    assert!(!topic.contains(&"语文"));
}

#[test]
fn distinguish_arithmetic_methods_from_programming() {
    let history = [said("长方形的面积和周长如何计算？")];
    let q = plan("我算出了20，能知道我用的哪种算法吗？", &history);
    assert!(q.guides.iter().any(|g| g.subject() == "数学"));
    assert!(!q.guides.iter().any(|g| g.subject() == "工程与计算机"));
    let q = plan("这种算法能用 Python 编程实现吗？", &history);
    assert!(q.guides.iter().any(|g| g.subject() == "工程与计算机"));
}

#[test]
fn edits_to_a_story_do_not_call_a_kinetic_energy_expert() {
    let q = "小说里保留末尾那句，这个改动能证明人物难过吗？";
    assert!(subjects(q).contains(&"语文"));
    assert!(!subjects(q).contains(&"物理"));
    assert!(subjects("这个改动能使小车的动能增大吗？").contains(&"物理"));
    assert!(subjects("为什么动能总是非负的？").contains(&"物理"));
}

#[test]
fn oasis_trade_and_paired_subject_angles_route_both_disciplines() {
    let oasis = subjects("为什么古代丝绸之路多沿绿洲分布，这对当时的贸易和文化交流有什么影响？");
    assert!(oasis.contains(&"地理"), "got {oasis:?}");
    assert!(oasis.contains(&"历史"), "got {oasis:?}");
    assert!(!subjects("文章把书本比喻成心灵的绿洲，用了什么修辞？").contains(&"地理"));

    let bsearch =
        subjects("二分查找为什么比挨个查找快？用数学和计算机的角度讲讲，数据多一倍会多查几次？");
    assert!(bsearch.contains(&"数学"), "got {bsearch:?}");
    assert!(bsearch.contains(&"工程与计算机"), "got {bsearch:?}");
}
