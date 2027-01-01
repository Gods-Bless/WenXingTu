//! A change of frame affects the trajectory. Direction alone does not fix its shape.
use crate::provider::Exchange;

fn has(q: &str, terms: &str) -> bool {
    terms.split('|').any(|t| q.contains(t))
}

fn trajectory(q: &str) -> bool {
    has(
        q,
        "轨迹|相对车|往哪偏|偏向|偏到|曲线|斜线|竖线|正下方|直线下落|抛物线",
    )
}

fn follow_up(q: &str) -> bool {
    let mut short = q.trim_start();
    for prefix in ["那", "如果", "改成", "换成", "是"] {
        short = short.strip_prefix(prefix).unwrap_or(short);
    }
    [
        "匀速",
        "刹车",
        "制动",
        "减速",
        "加速",
        "提速",
        "轨迹",
        "直线吗",
        "曲线吗",
    ]
    .iter()
    .any(|word| short.starts_with(word))
}

// Only continue a recent drop through adjacent questions about its motion.
// Never promote a previous explanation (possibly wrong) to a premise.
fn relevant(q: &str, history: &[Exchange]) -> bool {
    for turn in std::iter::once(q).chain(history.iter().rev().take(2).map(|e| e.question.as_str()))
    {
        if has(
            turn,
            "转弯|转向|倒车|倒退|上坡|下坡|抛起|抛出|投掷|扔|风力|推力|跳起|修辞|比喻|拟人|造句|翻译|改写|诗句|故事",
        ) {
            return false;
        }
        let vehicle = has(turn, "车厢|车内|车里|车上|汽车|列车|火车|高铁|地铁|公交车");
        let release = has(turn, "松手|松开|放手|掉下|掉落|下落|落下|释放");
        if vehicle && release && trajectory(turn) {
            return true;
        }
        let related = vehicle || release || has(turn, "小球|球相对|车头|车尾|车外");
        let motion = trajectory(turn) || has(turn, "匀速|刹车|制动|减速|加速|提速");
        if super::changes_topic(turn) || !(follow_up(turn) || related && motion) {
            return false;
        }
    }
    false
}

// Select a fixed check from the student's setup and edits. Neither a model
// answer nor a previously computed distance is a premise for a new leg.
fn pursuit(q: &str, history: &[Exchange]) -> bool {
    let relevant = |s: &str| {
        has(s, "车|船|跑步|两人")
            && has(s, "追上|追赶|追及|赶上")
            && has(s, "匀速|同向|每秒|每小时|一样快|速度|同速|间隔")
    };
    let excluded = |s: &str| {
        has(
            s,
            "相向|反向|迎面|折返|掉头|调头|转弯|倒车|加速|减速|刹车|变速|往返|超车用时|车长|追尾|环形|修辞|诗意|诗里|比喻|造句",
        )
    };
    if excluded(q) {
        return false;
    }
    if relevant(q) {
        return true;
    }
    if super::changes_topic(q)
        || !(has(q, "追上|追及|船速|车速|车头指的方向")
            || has(q, "车|船|后面那条")
                && has(
                    q,
                    "远离|靠近|一样快|相对|参照物|追|走了多远|每秒|每小时|更长",
                ))
    {
        return false;
    }
    for turn in history.iter().rev().map(|e| e.question.as_str()) {
        if excluded(turn) {
            break;
        }
        if relevant(turn) {
            return true;
        }
        if super::changes_topic(turn) {
            break;
        }
    }
    false
}

// Only check a replacement of the initial gap with the faster object's
// origin fixed. Both speeds and the original gap must come from the same
// student question. Never parse equations or distances out of a reply.
fn displacement(q: &str, history: &[Exchange]) -> Option<Shift> {
    fn metres(s: &str) -> Option<i64> {
        let (digits, _) = s.split_once('米')?;
        let n = digits.parse::<u32>().ok()?;
        (n > 0 && n <= 1_000_000 && digits.bytes().all(|b| b.is_ascii_digit()))
            .then_some(i64::from(n))
    }
    let (first, rest) = history.split_first()?;
    let start = first.question.replace(' ', "");
    let q = q.replace(' ', "").replace("每秒缩短", "缩短");
    if !has(&q, "间距|间隔|距离|式子|领先")
        || !has(&q, "只把|只改|仅把|其他不变|其余不变")
        || !has(&start, "同向|同一方向")
        || !start.contains("匀速")
        || has(
            &start,
            "延迟|晚出发|先出发|先走|早出发|千米|厘米|每小时|分钟|加速|减速|掉头|相向|往返|车长|假如没|第三辆",
        )
        || has(
            &q,
            "车速|速度|每秒|起点也|千米|厘米|小数|负|.|．|/|%|倍|先走",
        )
        || rest.iter().any(|e| {
            super::topic::updates(&e.question)
                || has(&e.question, "每秒|改|换|提速|减速|加速|改动|假设|如果")
        })
    {
        return None;
    }
    let (before, after) = start.split_once("前面")?;
    let (leader, chaser) = before.rsplit_once('在')?;
    // The clause may start with a setting such as “动画里”. Match the
    // longest unambiguous name also used immediately before 每秒.
    let leader = leader
        .char_indices()
        .rev()
        .take(6)
        .map(|(i, _)| &leader[i..])
        .filter(|name| start.contains(&format!("{name}每秒")))
        .last()?;
    if !(2..=6).contains(&leader.chars().count())
        || !(2..=6).contains(&chaser.chars().count())
        || leader == chaser
        || start.matches("每秒").count() != 2
    {
        return None;
    }
    let speed = |name: &str| metres(start.split_once(&format!("{name}每秒"))?.1);
    let slow = speed(leader)?;
    let fast = speed(chaser)?;
    let gap = metres(after)?;
    let relative = fast - slow;
    if relative <= 0 || gap == fast || gap == slow {
        return None;
    }
    let (before, after) = ["换成", "改为", "改成"]
        .iter()
        .find_map(|word| q.split_once(word))?;
    let old = before
        .trim_end_matches('米')
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()?;
    if old.parse::<i64>().ok()? != gap {
        return None;
    }
    let new = after
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse::<i64>()
        .ok()?;
    if !(1..=1_000_000).contains(&new) || new == gap || new % relative != 0 || gap % relative != 0 {
        return None;
    }
    let from = gap / relative * fast;
    let to = new / relative * fast;
    Some(Shift {
        from,
        to,
        change: (gap - new).abs(),
        fast,
        relative,
    })
}

struct Shift {
    from: i64,
    to: i64,
    change: i64,
    fast: i64,
    relative: i64,
}
impl Shift {
    fn direction(&self) -> &'static str {
        if self.to > self.from {
            "前移"
        } else {
            "后移"
        }
    }
    fn delta(&self) -> i64 {
        (self.to - self.from).abs()
    }
    fn note(&self) -> String {
        format!(
            "\n核算结果（两者同时出发、追赶者起点固定）：相遇点{}{}米。首句直接给此结果。原相遇坐标{}米，新坐标{}米。初始间距变化的{}米和相遇点的位移要分开比较。",
            self.direction(),
            self.delta(),
            self.from,
            self.to,
            self.change
        )
    }
}

// A correct calculation later in the answer cannot undo a false first
// sentence. Use verified numbers for direct, single displacement questions.
// Do not intercept hints, role play, diagrams or requests for another method.
pub(crate) fn checked_shift(q: &str, history: &[Exchange]) -> Option<String> {
    if !has(q, "追上|追及|相遇")
        || !has(q, "往前|往后|前移|后移|挪")
        || !has(q, "地方|位置|相遇点|追上点|地点")
        || !has(q, "会不会|吗|多少|多远")
        || !history
            .first()
            .is_some_and(|e| has(&e.question, "两车|辆车"))
        || has(
            q,
            "方程|为什么|列式|画图|图示|解释|只说|只答|只写|一句|只用|提示|思路|猜猜|别说|不要|举例|安慰|诗|故事|比喻|再问|另外|同时还|如果还",
        )
        || has(
            q,
            "后车起点|追赶者起点|改起点|多大|第几秒|几秒钟|写成|改写|倒退|倒着|以及|顺便|分别|换算|只要|只告诉|几句话|公里|公尺",
        )
        || q.matches(['？', '?']).count() > 1
        || !pursuit(q, history)
        || super::guidance::Guidance::for_turn(q).quiet()
    {
        return None;
    }
    let shift = displacement(q, history)?;
    let seconds = shift.change / shift.relative;
    Some(format!(
        "相遇点{}{}米。两车同时出发，追赶者的起点不变。间距变了{}米，每秒缩短{}米，所以追上用时相差{}秒。追赶者每秒走{}米，这{}秒就相差{}米。相遇点离追赶者起点的距离从{}米变为{}米。",
        shift.direction(),
        shift.delta(),
        shift.change,
        shift.relative,
        seconds,
        shift.fast,
        seconds,
        shift.delta(),
        shift.from,
        shift.to
    ))
}

// Check integer route lengths for a simultaneous same-direction pursuit.
// Scope is deliberately narrow. Only accept a pair of explicitly named
// objects, two km/h readings and a matching statement of who is ahead.
// Optional edits must name the speed or explicitly replace the gap.
fn distances(q: &str, history: &[Exchange]) -> Option<String> {
    fn km(s: &str) -> Option<i64> {
        let (digits, _) = s.split_once("千米")?;
        let n = digits.parse::<u32>().ok()?;
        (n > 0 && n <= 1_000_000 && digits.bytes().all(|b| b.is_ascii_digit()))
            .then_some(i64::from(n))
    }
    if !has(q, "追上|走多远|走了多远|两条线|追赶|画多长") || !has(q, "路程|走|多远|两条线|画多长")
    {
        return None;
    }
    let (first, later) = history.split_first()?;
    let initial = first.question.replace(' ', "");
    if !initial.contains("同时")
        || !initial.contains("匀速")
        || initial.matches("每小时").count() != 2
    {
        return None;
    }
    let mut speeds = initial.match_indices("每小时");
    let mut reading = || {
        let (i, unit) = speeds.next()?;
        let name = initial[..i]
            .rsplit(['，', ',', '。', '：', ':', '、'])
            .next()?
            .trim_start_matches('小');
        (2..=6)
            .contains(&name.chars().count())
            .then_some((name, km(&initial[i + unit.len()..])?))
    };
    let (front, mut ahead) = reading()?;
    let (rear, mut behind) = reading()?;
    if front.contains(rear) || rear.contains(front) {
        return None;
    }
    let (setup, numbers) = ["前面", "靠东", "靠西", "靠南", "靠北"]
        .iter()
        .find_map(|cue| {
            let (left, right) = initial.split_once(cue)?;
            let direction = cue.trim_start_matches('靠');
            let consistent = if *cue == "前面" {
                initial.contains("同向")
            } else {
                initial.contains(&format!("往{direction}"))
                    || initial.contains(&format!("向{direction}"))
            };
            consistent.then_some((left, right))
        })?;
    let (a, b) = setup.rsplit_once(['比', '在'])?;
    if !a.ends_with(front) || b.trim_start_matches('小') != rear {
        return None;
    }
    let mut gap = km(numbers)?;
    for text in later.iter().map(|e| e.question.as_str()).chain([q]) {
        if has(
            text,
            "相向|折返|反向|转弯|变速|加速|减速|晚出发|提早|改回|半|翻倍|两倍|换成|恢复|假设|如果|撤销|调换|互换|增加到|减少到",
        ) {
            return None;
        }
        let changes = ["改成", "改为", "改到"];
        let mut edits = changes.iter().filter_map(|w| text.split_once(w));
        let Some((before, after)) = edits.next() else {
            if has(text, "修改|改了|调快|调慢|变为|变成|降到|升到") {
                return None;
            }
            continue;
        };
        if edits.next().is_some() || has(after, "改成|改为|改到") {
            return None;
        }
        if let Some(value) = after.strip_prefix("每小时") {
            let object = before
                .trim_end_matches(['，', ','])
                .rsplit(['，', ',', '。', '！', '？'])
                .next()?;
            match (object.contains(front), object.contains(rear)) {
                (true, false) => ahead = km(value)?,
                (false, true) => behind = km(value)?,
                _ => return None,
            }
        } else if has(before, "间隔|间距|初始距离|起始距离") {
            gap = km(after)?;
        } else {
            return None;
        }
    }
    let gain = behind - ahead;
    if gain <= 0 || gap % gain != 0 {
        return None;
    }
    let t = gap / gain;
    Some(format!(
        "\n按已给同向匀速条件验算：初始间距{gap}千米，速度差{gain}千米/时，共{t}小时。前方行程{ahead}×{t}＝{}千米，后方行程{behind}×{t}＝{}千米。按名字核对，只答所问，不沿用旧时间或旧路程。",
        ahead * t,
        behind * t
    ))
}

// Independently check two explicitly timed legs. Only accept a closed
// grammar and fixed unit pairs. Never read a proposed result or a teacher's
// explanation as an operand. This note does not replace an answer.
fn rate_check(question: &str) -> Option<String> {
    fn number(s: &str) -> Option<u64> {
        let value = s.parse().ok()?;
        (value <= 1_000_000 && s.bytes().all(|c| c.is_ascii_digit())).then_some(value)
    }
    let plain = super::guidance::outside_quotes(question).replace(' ', "");
    if !plain.contains("平均速率")
        || has(
            &plain,
            "假如|如果|加速|减速|停|休息|另有|中间|改为|改成|第三段|不算|忽略|仅求|只求|只算|只看|换成|更正|转述",
        )
    {
        return None;
    }
    let (setup, _) = plain.split_once("平均速率")?;
    let (_, legs) = setup.rsplit_once('前')?;
    let (first, second) = legs.split_once(['，', ','])?;
    let second = second.strip_prefix('后')?;
    let end = second
        .find(['，', ',', '。', '？', '?'])
        .unwrap_or(second.len());
    let tail = &second[end..];
    if tail.chars().any(char::is_numeric) || has(tail, "再|又|接着|停|每|最后") {
        return None;
    }
    let (time, length) = [
        ("秒", "米"),
        ("分钟", "米"),
        ("小时", "千米"),
        ("小时", "公里"),
    ]
    .into_iter()
    .find(|(time, length)| first.contains(time) && first.ends_with(length))?;
    let leg = |s: &str| {
        let (duration, speed) = s.split_once(time)?;
        let duration = number(duration)?;
        let speed = speed
            .strip_prefix('每')?
            .strip_prefix(time)?
            .strip_suffix(length)?;
        let speed = speed.strip_prefix(['走', '行', '跑']).unwrap_or(speed);
        (duration > 0).then_some((duration, number(speed)?))
    };
    let (a, x) = leg(first)?;
    let (b, y) = leg(&second[..end])?;
    // Quantities are capped above. Keep a non-terminating quotient exact.
    let total = a * x + b * y;
    let duration = a + b;
    let value = if total.is_multiple_of(duration) {
        (total / duration).to_string()
    } else {
        format!("{total}/{duration}")
    };
    Some(format!(
        "\n独立算术核对，仅适用题中这两段。路程 {a}×{x}＋{b}×{y}＝{total}{length}，总时间 {duration}{time}，平均速率为 {value}{length}每{time}。用总时间乘回去核验学生给出的候选值。不要把核算过程归给学生。"
    ))
}

pub(super) fn append(system: &mut String, question: &str, history: &[Exchange]) {
    if let Some(note) = rate_check(question) {
        system.push_str(&note);
    }
    // "The distance equals the gap" can be a follow-up with no vehicle
    // names. Compare the two distances over the SAME elapsed time.
    if has(question, "间距|间隔|起始距离|初始距离")
        && has(question, "相等|等于|一样|巧合|碰巧|正好")
        && std::iter::once(question)
            .chain(history.iter().map(|e| e.question.as_str()))
            .any(|q| has(q, "追上|追及|追赶|赶上") && has(q, "同向|同一方向") && q.contains("匀速"))
        && !super::guidance::Guidance::for_turn(question).quiet()
    {
        system.push_str("\n先检查适用条件。仅对同时出发、初始间距为正、同向匀速且后车较快的追及：初始间距＝速度差×追上用时，前车路程＝前车速度×同一用时。两段距离相等当且仅当前车速度等于速度差，即后车速度为前车两倍，与具体数值无关。间距除以速度差是时间，不能说它等于路程。若已有数值，首句从速度差的算式开始，算出前车路程后再下结论，开头不要先答会或不会。若两倍关系成立，相等是必然结果，不能又说是数值巧合。若条件改变，先重新检查倍数关系。速度差保留速率单位。比较两段路程用同一时长的乘法，不说间距被约掉。");
    }
    if pursuit(question, history) && !super::guidance::Guidance::for_turn(question).quiet() {
        system.push_str("\n若同向匀速且初始有间距，以行进方向为正。按最新条件核对谁在前、谁在后。后方较快才追得上，每单位时间缩短后速减前速；速度相同时间距不变，后方更慢则间距增大。同时出发、追上时位置相同，分别从各自起点计算，后方路程比前方多初始间距，勿互换对象。只答所问。若问追赶用时且需要讲解，必须先写出题中实际间距和速度差的计算，再在末句给用时。严禁开头先猜时间，禁止用两种写法重复宣布用时。");
        if has(question, "往前|往后|前移|后移|挪|车头") {
            system.push_str(
                "比较追上地点时用同一起点，新坐标更大就是前移，不能把时间推迟说成位置后移。方向正确也要核对具体数值。直接先说移动的方向和实际差值，不以笼统的会或不会开头。",
            );
        }
        if let Some(check) = distances(question, history) {
            system.push_str(&check);
        }
        if let Some(check) = displacement(question, history) {
            system.push_str(&check.note());
        }
        if has(question, "相对|参照|车里|船里|远离|靠近") {
            system.push_str("在后方较快且还没追上时，前方看后方是向前靠近，后方看前方是向后靠近。双方间距都在缩小。向后不等于远离，别把追上后的分开混入追上前。");
        }
        if has(question, "地图|比例尺|厘米|画多长|两条线") {
            system.push_str("若画各自路线，先按名字分别核对两段实际路程，再按同一比例尺换算，图上长度差应对应初始间距。没有给出比例尺时不猜。");
        }
    }
    if !relevant(question, history) {
        return;
    }
    if has(question, "正下方|竖线")
        && question.contains("匀速")
        && !has(
            question,
            "加速|减速|刹车|制动|急停|变速|不匀速|非匀速|推了|推开|抛球|抛向|抛了",
        )
    {
        system.push_str("\n若车水平匀速前进、球相对车静止松手且只受重力，开头先分别说明：相对车内随车移动的松手点，会落在正下方；相对松手瞬间的地面固定位置，不会，落点沿车前进方向偏移。不能笼统回答会或不会，也不能说在整辆车的正下方。");
    }
    system.push_str("\n按本轮条件分别核对车内、对地结论，首句与推导一致。水平直线行车、相对车静止松手、离手后仅受重力时，车随后变速不改变物体对地轨迹（初始车速非零时为抛物线）。车匀速则车内看竖直下落，持续向前提速则偏后，持续刹车则偏前。只知车加速或减速时，偏向不能确定曲直，勿断言轨迹形状。若从松手起车的加速度恒定且非零，车内看水平偏移与下落距离都正比于时间的平方，轨迹为斜直线。只答所问情形。");
}

// A bare yes/no token can contradict the very next sentence. Remove
// only that token when the same named traveller, distance, and gap are
// explicitly compared in a worked answer. Never create a new verdict.
pub(super) fn contradictory_opening<'a>(q: &str, answer: &'a str) -> Option<&'a str> {
    let body = answer.trim().strip_prefix("不会。")?.trim_start();
    let worked = body.split_once('。')?.0.replace(' ', "");
    let (question, tail) = q.split_once(['？', '?'])?;
    if !(tail.trim().is_empty()
        || has(tail, "一般条件|一般的条件") && !has(tail, "会不会|是不是|等于"))
    {
        return None;
    }
    if has(
        question,
        "不|没|总是|一定|必然|永远|任何|假设|如果|反而|能否|是否|还是|或者|也许|“|「|‘",
    ) || has(
        &worked,
        "不|没|若|假设|如果|比如|可能|原来|先前|例如|之前|上次|前一个|过去|前面|另一个|“|「|‘",
    ) || !worked.contains(['×', '乘'])
        || !worked.contains(['=', '＝'])
    {
        return None;
    }
    let query = question.rsplit(['，', ',', '。']).next()?;
    let (who, claim) = query.split_once("走的")?;
    let subject = who.trim();
    if !(2..=8).contains(&subject.chars().count()) || !worked.contains(&format!("{subject}走")) {
        return None;
    }
    let (quantity, object) = claim.strip_suffix('吗')?.split_once("会等于")?;
    if !matches!(quantity, "距离" | "路程" | "距离还" | "路程还")
        || !matches!(object, "间距" | "起始间距" | "初始间距" | "间隔")
    {
        return None;
    }
    let statement = worked.strip_suffix(object)?;
    ["，确实等于", "，恰好等于", "，正好等于", "，等于"]
        .iter()
        .any(|ending| statement.ends_with(ending))
        .then_some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_a_reference_without_using_the_proposed_solution() {
        let setup = "前2秒每秒走3米，后4秒每秒走6米，同向。平均速率";
        let correct = rate_check(&format!("{setup}是不是5？")).unwrap();
        assert!(correct.contains("5米每秒"));
        assert_eq!(rate_check(&format!("{setup}是不是4.5？")).unwrap(), correct);
        assert!(
            rate_check("前1小时每小时行40千米，后2小时每小时行60千米，平均速率多少？")
                .unwrap()
                .contains("160/3千米")
        );
        for q in [
            "前2秒每秒3米，后4分钟每分钟6米，平均速率？",
            "前2秒每秒3米，后4秒每秒6米，再停5秒，平均速率？",
            "前0秒每秒3米，后4秒每秒6米，平均速率？",
            "前2秒每秒3米，后4秒每秒6米，平均速度？",
            "前2秒每秒3米，后4秒每秒6米，只求第二段的平均速率？",
            "“前2秒每秒3米，后4秒每秒6米”，平均速率这个词是什么？",
            "前2秒每秒3米，后4秒每秒6米，平均速率改成什么了？",
        ] {
            assert!(rate_check(q).is_none(), "{q}");
        }
    }

    #[test]
    fn compare_distances_without_equating_a_duration_to_a_length() {
        let q = "这个路程正好和初始间距一样，有一般条件吗？";
        let start = "两辆车同向匀速，多久追上？";
        let reference = note(q, &[start]);
        assert!(reference.contains("同一用时") && reference.contains("前车两倍"));
        assert!(reference.contains("算出前车路程后再下结论"));
        assert!(!note(q, &["两辆车相向匀速。"]).contains("前车两倍"));
        assert!(!note("路程正好等于间距吗？只给提示。", &[start]).contains("前车两倍"));
    }

    #[test]
    fn discard_only_a_contradiction_confirmed_in_the_same_calculation() {
        let q = "白车每秒6米，青车每秒3米，间距仍是132米。青车走的距离还会等于间距吗？能说出一般的条件吗？";
        let answer = "现在速度差是 6−3＝3 米/秒，青车速度也是 3 米/秒，两者相等，所以青车走的路程等于速度差乘时间，也就是 132 米，正好等于间距。";
        let policy = super::super::TeachingPolicy::bundled().unwrap();
        let shown = policy
            .review_with_reference(q, None, format!("不会。{answer}"))
            .unwrap();
        assert_eq!(shown, answer);
        assert!(
            policy
                .review_with_reference(q, None, format!("不会。{answer}\0"))
                .is_err()
        );
        let check = "现在速度差是 6－3＝3 米/秒，追上用时 132÷3＝44 秒，青车走了 3×44＝132 米，确实等于间距。但须满足条件。";
        assert_eq!(
            contradictory_opening(
                "两车减慢，间距仍是132米。青车走的距离还会等于间距吗？能说出一般的条件吗？",
                &format!("不会。{check}")
            ),
            Some(check)
        );
        let q = "甲船走的路程还会等于间距吗？能说出一般条件吗？";
        let body = "甲船走了3×5＝15米，确实等于间距。两倍时成立。";
        let a = format!("不会。{body}");
        assert_eq!(contradictory_opening(q, &a), Some(body));
        for alt in [
            "甲船走的路程不会等于间距吗？",
            "甲船走的路程总是会等于间距吗？",
            "乙船走的路程还会等于间距吗？",
            "甲船走的路程会等于间距吗？换船呢？",
        ] {
            assert!(contradictory_opening(alt, &a).is_none());
        }
        for alt in [
            "不会。甲船走了3×5＝15米，不等于间距。",
            "不会。如果甲船走了3×5＝15米，确实等于间距。",
            "不会。前一个例子中甲船走了3×5＝15米，等于间隔。",
            "不会。甲船走了3×5＝15米，恰好等于间距的两倍。",
        ] {
            assert!(contradictory_opening(q, alt).is_none());
        }
    }

    const START: &str = "列车匀速直线前进，车里松手让小球掉下，车内外看轨迹一样吗？";
    const BRAKE: &str = "如果松手的同时汽车开始刹车呢？忽略空气阻力。";

    fn note(q: &str, past: &[&str]) -> String {
        let history: Vec<_> = past
            .iter()
            .map(|s| Exchange {
                question: (*s).into(),
                answer: "上次误说曲线".into(),
            })
            .collect();
        let mut result = String::new();
        append(&mut result, q, &history);
        result
    }

    const CARS: &str = "同向匀速，前面蓝车每秒12米，红车每秒18米，多久追上？";
    const BOATS: &str = "蓝船和橙船同时往东匀速航行，橙船多久追上蓝船？";

    #[test]
    fn recompute_both_distances_after_two_independent_edits() {
        let first =
            "甲船比乙船靠西25千米，两船同时向西匀速，甲船每小时8千米，乙船每小时13千米，多久追上？";
        let speed = "我把甲船调快，改成每小时9千米，其他不变。";
        let change = "间隔改为32千米，追上时甲船走了多远？";
        let result = note(change, &[first, speed]);
        assert!(result.contains("9×8＝72") && result.contains("13×8＝104"));
        for prior in [
            "只把间隔减半",
            "甲船改成每小时15千米",
            "如果改为11千米",
            "两船调换速度",
        ] {
            assert!(!note(change, &[first, speed, prior]).contains("前方行程"));
        }
        let opposite = first.replace("向西", "向东");
        assert!(!note(change, &[&opposite, speed]).contains("前方行程"));
        assert!(
            !note(
                "间隔改为32千米，追上时甲船走了多远？只给提示。",
                &[first, speed]
            )
            .contains("前方行程")
        );
    }

    #[test]
    fn explicit_position_checks_keep_their_verified_result() {
        let history = [Exchange {
            question:
                "动画里青车在白车前面96米，两车同向匀速，青车每秒4米，白车每秒10米，白车多久追上？"
                    .into(),
            answer: "无关示例".into(),
        }];
        let q = "你说每秒缩短6米，那重播动画，只把间距96米改为132米，追上的地方会不会往前挪36米？";
        assert!(
            checked_shift(q, &history)
                .unwrap()
                .starts_with("相遇点前移60米。")
        );
        for suffix in ["只给提示", "用方程解释", "还要多久？"] {
            assert!(checked_shift(&format!("{q}{suffix}"), &history).is_none());
        }
    }
    #[test]
    fn check_changed_gap_against_two_named_speeds_only() {
        let origin = "甲车在乙车前面120米，两车同向匀速，乙车每秒15米，甲车每秒10米，何时追上？";
        let q = "只把间距120米改为160米，追上地点往前挪40米吗？";
        let test = note(
            "只把式子里的150换成250，追上的地方往前挪100米吗？",
            &[
                "动画里青车在白车前面150米，同向匀速，青车每秒10米，白车每秒15米，何时追上？",
                "用方程写位置好吗？",
            ],
        );
        assert!(test.contains("前移300米"));
        assert!(note(q, &[origin]).contains("前移120米"));
        assert!(note("只把式子里的120换成80，追上的地点呢？", &[origin]).contains("后移120米"));
        for h in [
            vec![origin, "乙车改成了每秒14米"],
            vec![CARS],
            vec!["甲车在乙车前面120米，同向匀速，甲车每秒20米，乙车每秒15米，能追上吗？"],
        ] {
            assert!(!note(q, &h).contains("核算结果"));
        }
        for text in [
            "只把间距120米改为160.1米，何时追上？",
            "只把间距120米改为160千米，追上位置呢？",
            "只把间距120米改为160米，追上地点怎么找？只给提示。",
        ] {
            assert!(!note(text, &[origin]).contains("核算结果"));
        }
    }

    #[test]
    fn distinguish_position_and_separation_when_pursuing() {
        let rule = note(CARS, &[]);
        assert!(rule.contains("速度相同时间距不变"));
        assert!(!rule.contains("12"));
        let moved = note(
            "式子里的180换成240，追上的地方会不会就往前挪60米？",
            &[CARS],
        );
        assert!(moved.contains("新坐标更大就是前移"));
        let frame = note("没学过参照物，从蓝车里看呢？", &[CARS]);
        assert!(frame.contains("向后靠近"));
        assert!(frame.contains("双方间距都在缩小"));
        assert!(
            note("第五问，蓝车和红车一样快，还能追上吗？", &[CARS]).contains("速度相同时间距不变")
        );
        for q in [
            "船速沿用刚才的，追上时蓝船走了多远？",
            "我想知道橙船在这次追赶中画多长？",
            "咦，后面那条不是应该画得更长吗？帮我重新核对两条线。",
        ] {
            assert!(
                note(q, &[BOATS]).contains("后方路程比前方多初始间距"),
                "{q}"
            );
        }
    }

    #[test]
    fn avoid_importing_unrelated_pursuit_conditions() {
        for q in [
            "换个话题，船在诗里有什么寓意？",
            "红车掉头改成相向行驶呢？",
            "蓝车刹车，红车能追上吗？",
            "我想读追赶梦想的故事",
            "月亮为什么远离地球？",
            "我只要一句提示，红车多久能追上？",
        ] {
            assert!(note(q, &[CARS]).is_empty(), "{q}");
        }
        assert!(note("追上的地方会往前挪吗？", &[CARS, "换个话题，读古诗"]).is_empty());
    }

    #[test]
    fn distinguish_deflection_from_shape_across_condition_changes() {
        assert!(note(START, &[]).contains("竖直下落"));
        let brake = note(BRAKE, &[START]);
        assert!(brake.contains("刹车则偏前"));
        assert!(brake.contains("不改变物体对地轨迹"));
        let next = note(
            "我换个条件，改成直线向前加速，球相对车到底往哪偏？",
            &[START, BRAKE],
        );
        assert!(next.contains("提速则偏后"));
        assert!(next.contains("勿断言轨迹形状"));
        assert!(next.contains("斜直线"));
        assert_eq!(
            next,
            note("汽车匀加速，松手后球的轨迹是什么？附加字样", &[])
        );
    }

    #[test]
    fn name_the_two_release_points_before_answering_yes_or_no() {
        let start = "动画里一辆车向右匀速直线行驶，车内的人把手里的小球松开，没推它。忽略空气影响，球会落在松手处正下方吗？车外的人看到的也是一条竖线吗？";
        for q in [
            start,
            "火车匀速前进，松开小球，会落在手的正下方吗？",
            "列车匀速前进，松手的球落在正下方，车外看是抛物线吗？",
        ] {
            let rule = note(q, &[]);
            assert!(rule.contains("相对车内随车移动的松手点，会落在正下方"));
            assert!(rule.contains("相对松手瞬间的地面固定位置，不会"));
            assert!(rule.contains("不能笼统"));
        }
        let brake = note(
            "球离手后车马上开始刹车，站在车内看会落在正下方吗？",
            &[start],
        );
        assert!(brake.contains("刹车则偏前"));
        assert!(!brake.contains("会落在正下方"));
    }

    #[test]
    fn do_not_borrow_a_drop_from_another_question() {
        assert!(note(BRAKE, &[]).is_empty());
        assert!(note("那加速呢？", &[START, "月相如何变化？"]).is_empty());
        for q in [
            "公交车转弯时松手，小球轨迹如何？",
            "汽车匀速时向上抛出小球，轨迹如何？",
            "把车里小球下落轨迹比喻成丝线好吗？",
            "换个话题，那汽车加速呢？",
            "那电脑加速呢？",
            "月亮绕地球的轨迹是什么？",
        ] {
            assert!(note(q, &[START]).is_empty(), "{q}");
        }
    }
}
