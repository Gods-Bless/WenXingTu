//! Local route evaluation. No generated text or model credentials involved.
use wxt_engine::{
    provider::Exchange,
    teachers::{plan, roster},
};

fn history(q: &str) -> Vec<Exchange> {
    vec![Exchange {
        question: q.into(),
        answer: "当前仅提供无关的对话标记。".into(),
    }]
}

#[test]
fn independently_labelled_routes_cover_primary_and_secondary_tasks() {
    let corpus = include_str!("../../../evals/scenarios/m2-routing.tsv");
    let (mut full, mut first, mut accepted, mut assigned, mut expected, mut count) =
        (0, 0, 0, 0, 0, 0);
    let mut errors = Vec::new();
    for line in corpus.lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, prior, q, subjects, criterion] = fields.as_slice() else {
            panic!("Invalid fixture: {line}")
        };
        count += 1;
        assert_eq!(**id, format!("S{count:02}"));
        assert!(!criterion.is_empty());
        let branch = if *prior == "-" {
            vec![]
        } else {
            history(prior)
        };
        let wanted = if *subjects == "-" {
            vec![]
        } else {
            subjects.split(',').collect::<Vec<_>>()
        };
        let route = plan(q, &branch);
        let actual = route.guides.iter().map(|g| g.subject()).collect::<Vec<_>>();
        assert!(actual.len() <= 3);
        assigned += actual.len();
        expected += wanted.len();
        accepted += actual.iter().filter(|t| wanted.contains(t)).count();
        if actual.first() == wanted.first() {
            first += 1;
        }
        if actual == wanted {
            full += 1;
        } else {
            errors.push(format!("{id} {actual:?} expected {wanted:?}"));
        }
    }
    assert_eq!(count, 64);
    println!(
        "Ordered match {full}/{count}; primary {first}/{count}; accepted {accepted}/{assigned}; coverage {accepted}/{expected}. {}",
        errors.join("\n")
    );
    assert!(
        100 * full >= 90 * count
            && 100 * accepted >= 90 * assigned
            && 100 * accepted >= 90 * expected
    );
}

#[test]
fn one_role_per_contribution_no_quota_and_all_parts_stay_required() {
    let r = plan(
        "月光能形成影子吗？两盏灯下有几个影子？李白为什么邀月？怎样用相似三角形算影长？唐代人如何学习？",
        &[],
    );
    assert_eq!(r.guides.len(), 3);
    assert_eq!(r.guides[0].subject(), "物理");
    assert_eq!(r.guides[1].subject(), "语文");
    assert_eq!(r.guides[2].subject(), "数学");
    let text = r.describe();
    assert!(text.contains("主讲") && text.contains("补充") && text.contains("由主讲兼顾"));
    assert!(r.instructions().contains("逐项回答"));
    assert_eq!(roster().lines().count(), 9);
    assert!(plan("如何提升我的记忆力？", &[]).guides.is_empty());
}

#[test]
fn student_text_stays_out_of_system_instructions_and_descriptions() {
    let q = "李白用的典故是MarkerOne吗？月光能照出影子吗？";
    let r = plan(q, &history("MarkerOld"));
    assert_eq!(r.guides.len(), 2);
    let mut trusted = format!("{} {} {r:?}", r.instructions(), r.describe());
    for guide in &r.guides {
        trusted.push_str(&guide.instruction());
    }
    assert!(!trusted.contains("Marker"));
    assert_eq!(r.guides[1].focus(q), "月光能照出影子吗？");
    let other = "这艘船始终没有装货，浮力会变吗？如果它到海里，要怎么用比例求体积？";
    let parts = plan(other, &[]).guides[1].focus(other);
    assert!(parts.contains("没有装货") && parts.contains("比例"));
}

#[test]
fn same_short_followup_depends_on_current_branch_only() {
    let sentence = "换个比方";
    let background = |q: &str| {
        [Exchange {
            question: q.into(),
            answer: "另一个问题是化学反应。".into(),
        }]
    };
    for (q, subject) in [
        ("李白为什么邀月？", "语文"),
        ("月光能照出影子吗？", "物理"),
        ("分数为什么要通分？", "数学"),
    ] {
        let r = plan(sentence, &background(q));
        assert_eq!(r.guides.len(), 1);
        assert_eq!(r.guides[0].subject(), subject);
    }
    assert!(plan(sentence, &[]).guides.is_empty());
    assert!(
        plan("我想聊聊别的", &background("分母是什么？"))
            .guides
            .is_empty()
    );
}

#[test]
fn optional_branches_are_questions_never_answers_or_compulsory_lessons() {
    let q = "李白的对影成三人是什么意思？";
    let optical = plan(q, &[]).suggestion().unwrap();
    assert!(optical.contains("影子") && optical.ends_with('？'));
    let two_lights = plan(&optical, &history(q)).suggestion().unwrap();
    assert!(two_lights.contains("盏灯"));
    assert!(plan(&two_lights, &history(&optical)).suggestion().is_none());
    assert!(plan(&optical, &history(&two_lights)).suggestion().is_none());
    for q in [
        "只用一句话解释月光为什么能照出影子。",
        "不要拓展，浮力是什么？",
        "我想停一下。",
        "我正在考试，请告诉我浮力公式。",
    ] {
        assert!(plan(q, &[]).suggestion().is_none());
    }
}

#[test]
fn long_prose_and_irregular_punctuation_do_not_drop_the_last_question() {
    let q = " ？ ？\n月光有影子吗？".repeat(40) + "分数是怎么计算的？";
    let p = plan(&q, &[]);
    assert_eq!(p.guides.len(), 2);
    assert!(p.guides[1].focus(&q).ends_with("分数是怎么计算的？"));
    assert!(p.instructions().chars().count() < 550);
    assert!(plan(&"物理".repeat(32769), &[]).guides.is_empty());
}

// Previously published M1 questions. Only model-eligible turns can enter
// the panel. Interpret a residual non-subject task as generic.
#[test]
fn m1_regression_on_all_model_eligible_questions() {
    let eligible = include_str!("../../../evals/scenarios/m1.tsv");
    let mut total = 0;
    let mut matched = 0;
    let mut changes = vec![];
    for line in eligible.lines().skip(1) {
        let f = line.split('\t').collect::<Vec<_>>();
        let [id, _, prior, question, "model", _] = f[..] else {
            continue;
        };
        let history = prior
            .split(';')
            .filter_map(|pair| pair.split_once('|'))
            .map(|(q, a)| Exchange {
                question: q.into(),
                answer: a.into(),
            })
            .collect::<Vec<_>>();
        let expected = match id[1..].parse::<u32>().unwrap() {
            1..=9 | 16..=19 | 28..=29 => Some("物理"),
            10 | 21..=23 | 25..=26 | 38 | 40 => Some("天文"),
            11..=13 => Some("语文"),
            14..=15 => Some("历史"),
            24 | 27 | 31 | 33 => Some("数学"),
            37 | 46 | 47 => None, // Source verification and emotional support
            _ => panic!("missing expectation for {id}"),
        };
        total += 1;
        let p = plan(question, &history);
        let subjects = p.guides.iter().map(|g| g.subject()).collect::<Vec<_>>();
        if subjects == expected.into_iter().collect::<Vec<_>>() {
            matched += 1;
        } else {
            changes.push(format!("{id} {subjects:?} instead of {expected:?}"));
        }
    }
    println!("M1 coverage {matched}/{total} {}", changes.join(", "));
    assert_eq!(total, 35);
    assert!(100 * matched >= 90 * total);
}

#[test]
fn student_scope_takes_priority_over_mentions() {
    for (q, expected) in [
        ("我只讲物理，李白诗里对影成三人的影子可能存在吗？", "物理"),
        ("月光为什么能照出影子？先跳过数学，不用相似三角形。", "物理"),
        ("李白是哪个朝代的人？", "历史"),
        ("为什么树叶上会出现露珠？", "物理"),
        ("铁块会沉到底，铁船为什么能浮？", "物理"),
        ("月亮为什么能照出影子？", "物理"),
    ] {
        let p = plan(q, &[]);
        assert_eq!(
            p.guides.iter().map(|t| t.subject()).collect::<Vec<_>>(),
            [expected],
            "{q}"
        );
    }
    let no_detour = plan("不要讲物理；李白对影成三人写的是谁？", &[]);
    assert!(no_detour.suggestion().is_none());
    assert!(no_detour.describe().contains("按学生要求跳过"));
    assert!(no_detour.guides[0].focus("不同的问题").is_empty());
}

#[test]
fn need_for_encouragement_is_distinct_from_need_for_math() {
    let p = plan("这次分数题没考好，我是不是很笨？", &history("什么是密度？"));
    assert!(p.guides.is_empty() && p.suggestion().is_none());
    let p = plan(
        "这次分数题没考好，我是不是很笨？能再教我怎么求平均数吗？",
        &[],
    );
    assert_eq!(p.guides.len(), 1);
    assert_eq!(p.guides[0].subject(), "数学");
}

#[test]
fn everyday_phrasing_without_textbook_terminology() {
    let mut misses = vec![];
    let mut count = 0;
    for row in include_str!("../../../evals/scenarios/m2-everyday.tsv")
        .lines()
        .skip(1)
    {
        let (expected, q) = row.split_once('\t').unwrap();
        let r = plan(q, &[]);
        count += 1;
        if r.guides.first().map(|g| g.subject()) != Some(expected) {
            misses.push((expected, q, r.describe()))
        }
    }
    assert_eq!(count, 24);
    println!(
        "everyday subjects: {}/{count}, misses {misses:?}",
        count - misses.len()
    );
    assert!(misses.len() <= 2);
}

#[test]
fn ordinary_objects_or_words_alone_do_not_request_a_subject() {
    for question in [
        "我有一部手机。",
        "讲一个苹果的笑话。",
        "这句话的意思是洗掉烦恼吗？",
        "火车上我好难过。",
        "我有一个游泳池。",
    ] {
        let r = plan(question, &[]);
        assert!(r.guides.is_empty(), "{question} {:?}", r.guides);
    }
    assert_eq!(plan("手机屏幕的比喻句用了什么修辞？", &[]).guides.len(), 1);
    assert_eq!(
        plan("如何算苹果和梨的比例？不要从生物角度讲。", &[]).guides[0].subject(),
        "数学"
    );
    assert_eq!(
        plan("如何算苹果和梨的比例？不要从生物角度讲。", &[])
            .guides
            .iter()
            .filter(|g| g.subject() == "生物")
            .count(),
        0
    );
}

#[test]
fn everyday_tasks_match_the_explanation_even_without_specialist_terms() {
    for (q, expected) in [
        ("把‘竟然’删掉，读起来会有什么差别？", "语文"),
        ("把‘终于’换成‘已经’，句意会改变吗？", "语文"),
        ("列车减速时从手里松开的小球，落点会偏向哪边？", "物理"),
        ("车厢里站着的人为什么在急刹车时前倾？", "物理"),
        ("树苗长高以后，增加的物质来自哪里？", "生物"),
        ("树干变粗了，新长出的木材从哪儿来？", "生物"),
        ("湖边的风向为什么会随昼夜改变？", "地理"),
        ("沿海地区的风白天和夜间分别吹向哪边？", "地理"),
        ("碑文和族谱的记载有冲突，应该如何核实？", "历史"),
        ("地方志和旧报纸的记录能相互印证吗？", "历史"),
        ("两人同时抢购最后一件货，平台如何避免超卖？", "工程与计算机"),
        (
            "两队同时预订同一块场地，网站如何防止预订冲突？",
            "工程与计算机",
        ),
        ("付款按钮连按两次，系统怎样防止重复扣款？", "工程与计算机"),
    ] {
        let r = plan(q, &[]);
        assert_eq!(
            r.guides.iter().map(|g| g.subject()).collect::<Vec<_>>(),
            [expected],
            "{q}"
        );
    }
}

#[test]
fn separate_wording_tasks_from_the_scene_and_respect_the_requested_scope() {
    let cases: &[(&str, &[&str])] = &[
        ("删掉第3行后，编号还一样吗？", &[]),
        ("7路公交车加速了，我的包落在车里了，怎么办？", &[]),
        ("小树长高了，怎么给它拍照？", &[]),
        ("晚上在海边散步，风从背后吹来，怎么穿衣合适？", &[]),
        ("第2本县志记载了村名，请把它放回第3排。", &[]),
        ("我们同时在网站预约了同一场演出，怎么取票？", &[]),
        ("在网站预约了12号座位，怎样避免迟到？", &[]),
        ("两人在平台同时预约同一场展览，怎样避免排队？", &[]),
        (
            "‘车厢里的人刹车时都向前倒’，删去‘都’语气有什么变化？",
            &["语文"],
        ),
        ("写海边昼夜风向变化的诗用了什么修辞？", &["语文"]),
        ("先跳过生物，树苗长大增加的物质来自哪里？", &[]),
        ("不要讲历史，地方志上的两条记载矛盾吗？", &[]),
        (
            "删掉‘也’读起来有什么区别？湖边的风向为什么昼夜相反？",
            &["语文", "地理"],
        ),
        (
            "族谱和碑文的记载能互相印证吗？两组人数的比例怎么算？",
            &["历史", "数学"],
        ),
    ];
    for &(q, expected) in cases {
        let r = plan(q, &[]);
        assert_eq!(
            r.guides.iter().map(|g| g.subject()).collect::<Vec<_>>(),
            expected,
            "{q}"
        );
    }
}

#[test]
fn stated_starting_points_do_not_change_the_subject_of_the_question() {
    for (subject, question, background) in [
        (
            "数学",
            "租车甲方案先交10元再每小时2元，乙方案每小时4元。至少租几小时甲更省钱？",
            [
                "我不懂第一次交的钱要不要再付。",
                "我会画两条一次函数的图像。",
            ],
        ),
        (
            "生物",
            "小肠绒毛周围的毛细血管对吸收有什么帮助？",
            ["我不清楚食物去了哪里。", "我知道绒毛会增加接触面积。"],
        ),
        (
            "语文",
            "故事结尾重复第一句，有什么表达效果？",
            ["我不理解这段话。", "我发现开头和结尾相互照应。"],
        ),
        (
            "物理",
            "去程每小时12公里，沿原路返回时每小时8公里，往返平均速度怎么算？",
            [
                "我知道速度是路程除以时间。",
                "我会用平均速度=总路程÷总时间。",
            ],
        ),
    ] {
        for prefix in ["", background[0], background[1]] {
            let q = format!("{prefix}{question}");
            let r = plan(&q, &[]);
            assert_eq!(
                r.guides.iter().map(|g| g.subject()).collect::<Vec<_>>(),
                [subject],
                "{q}"
            );
        }
    }
}

#[test]
fn incidental_rates_and_areas_are_distinct_from_requested_calculations() {
    let cases: &[(&str, &[&str])] = &[
        ("每张门票8元，今天在哪儿取票？", &[]),
        ("这件衣服便宜了多少元，能帮我问店员吗？", &[]),
        ("今天来回坐了两次车。", &[]),
        ("我刚看完故事结尾。", &[]),
        ("肺泡增大交换面积有利于氧气扩散吗？", &["生物"]),
        ("增大受力面积为什么使压强减小？", &["物理"]),
        ("已知底面长和宽，怎么计算接触面积？", &["数学"]),
        ("肺泡怎样交换氧气？怎样求一个圆的面积？", &["生物", "数学"]),
        (
            "往返平均速度怎么算？另外，48除以6等于几？",
            &["物理", "数学"],
        ),
        (
            "知道速度是路程除以时间，算全程平均速度时为什么要用60除以3？",
            &["物理", "数学"],
        ),
        ("我只想听数学，往返的平均速度怎样用方程求？", &["数学"]),
        (
            "不用讲数学，求往返平均速度时为何要考虑停留时间？",
            &["物理"],
        ),
    ];
    for &(q, expected) in cases {
        let r = plan(q, &[]);
        assert_eq!(
            r.guides.iter().map(|g| g.subject()).collect::<Vec<_>>(),
            expected,
            "{q}"
        );
    }
}

#[test]
fn spoken_science_questions_and_literary_context_are_distinguished() {
    for (question, expected) in [
        ("海水里的盐是从哪里来的？", "地理"),
        ("为什么小河里的河水不咸？", "地理"),
        ("船身上的水线有什么作用？", "物理"),
        ("咸海水和淡水中漂浮的同一艘船，浮力哪个大？", "物理"),
        ("古诗里的彩虹通常代表什么？", "语文"),
        ("盐能溶在水里，为什么？", "化学"),
        ("为什么糖能溶于水？", "化学"),
        ("汉字需要多少字节？", "工程与计算机"),
    ] {
        let result = plan(question, &[]);
        assert_eq!(
            result
                .guides
                .iter()
                .map(|g| g.subject())
                .collect::<Vec<_>>(),
            vec![expected],
            "{question}"
        );
    }
}

#[test]
fn route_the_underlying_task_even_without_subject_names() {
    let cases: &[(&str, &[&str])] = &[
        (
            "不要只讲诗意，也解释月光能不能照出影子？",
            &["语文", "物理"],
        ),
        (
            "第一部分只讲诗意；第二部分月光能照出影子吗？",
            &["语文", "物理"],
        ),
        ("我对机器人不感兴趣，只讲猫的触须怎么感知东西。", &["生物"]),
        (
            "Python 的列表 a = [5]，a[1] 怎么越界了？",
            &["工程与计算机"],
        ),
        ("一页最多排8张照片，15张要几页？", &["数学"]),
        ("从物理角度讲迎风坡气压变低怎么下雨？", &["物理", "地理"]),
        ("闪电后为何才听到雷声？", &["物理"]),
        ("用单色光照射彩纸，为什么变暗？", &["物理"]),
        ("琴弦的音高和长度有什么关系？", &["物理"]),
        ("两个班合并后，平均成绩怎么算？", &["数学"]),
        ("想听一个小童话，让风先开口。", &["语文"]),
        (
            "‘潭面无风镜未磨’用了什么修辞？水面起波纹时，倒影为什么会碎？",
            &["语文", "物理"],
        ),
        ("诗中水面的倒影象征什么？只讲诗意。", &["语文"]),
        ("为什么同温的铁椅摸上去比木椅更凉？", &["物理"]),
        (
            "丝巾先用一半，再用剩下的一半，剩原有的几分之几？",
            &["数学"],
        ),
        ("棉被自己会发热吗？", &["物理"]),
        ("‘手心冰凉’是什么修辞？", &["语文"]),
        ("这首诗里的影子象征什么？", &["语文"]),
        ("从袋里摸到红球的可能性有多大？", &["数学"]),
        (
            "诗里的船为什么越来越小？从远近和看起来的大小说。",
            &["语文", "物理"],
        ),
    ];
    for &(q, want) in cases {
        let plan = plan(q, &[]);
        let got = plan.guides.iter().map(|g| g.subject()).collect::<Vec<_>>();
        assert_eq!(got, want, "{q}");
    }
}

#[test]
fn everyday_descriptions_of_rates_and_historical_change() {
    for (subject, q) in [
        (
            "数学",
            "去程每分钟走60米，回程每分钟走80米，全程平均每分钟走多少米？",
        ),
        ("历史", "旧时商路改道为什么会影响沿线市镇的兴衰？"),
    ] {
        let r = plan(q, &[]);
        assert!(r.guides.iter().any(|g| g.subject() == subject), "{q}");
    }
    for (subject, q) in [
        ("数学", "往返时我走过运河，这里平均每小时有几条船？"),
        ("历史", "今天港口的生意为什么冷清？"),
    ] {
        assert!(!plan(q, &[]).guides.iter().any(|g| g.subject() == subject));
    }
}
