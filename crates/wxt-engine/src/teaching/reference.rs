//! Small reviewed public propositions, never student evidence. Selection is
//! lexical and local. No excerpt of the user or model enters system text.
use wxt_learning::definition;

use crate::provider::Exchange;

pub(crate) fn append(system: &mut String, question: &str, history: &[Exchange]) {
    let has = |terms: &str| terms.split('|').any(|t| question.contains(t));
    let mut keys = vec![];
    // Follow-ups like “那第三位呢” can lose a reference present on
    // the main branch. Select a trusted proposition, never paste history.
    let poem = |q: &str| {
        [
            "对影成三人",
            "對影成三人",
            "月下独酌",
            "月下獨酌",
            "举杯邀明月",
            "舉杯邀明月",
        ]
        .iter()
        .any(|name| q.contains(name))
    };
    let ordinal = has("第三位|第三个|第三個|三人|第三人");
    let relevant = history.iter().rev().take(3).any(|e| poem(&e.question));
    if poem(question) || (ordinal && relevant) || (has("李白") && has("邀月")) {
        keys.push("poem_three");
    } else if ordinal && has("李白") && has("月光|影子|明月") {
        system.push_str("\n诗名尚未确定。根据月影线索可以先用“如果你指的是《月下独酌》”作有条件的解释，明确是假设。");
        keys.push("poem_three");
    }
    if has("月光|月亮的光|白天看到月亮|月亮白天|白天见到月亮") {
        keys.push("moon_light");
    }
    if has("影子|投影|遮光|背光") {
        keys.push("cast_shadow");
        system.push_str("\n说明影子形成时，要说清遮挡光的是物体。");
    }
    if has("两盏灯|兩盞燈|两个光源|两束光") {
        keys.push("two_lights");
    }
    if has("月相|月亮的形状|阴晴圆缺") {
        keys.push("moon_phase");
    }
    if has("浮力|漂浮|浮稳|吃水|钢船|铁船|船体|排水体积|排开水") {
        if has("我认为|我觉得|我以为|我的理由|我想|我的推理") && !has("体积|密度|吃水|海水")
        {
            system.push_str("\n只核对学生实际提出的观点和必要前提。只谈浮力时，用两句说明总重、静止漂浮和受力平衡就停，不引入额外例子。");
        } else {
            keys.push("buoyancy_law");
            system.push_str("\n浮力相等只能直接推出排开液体的重量相等。若液体密度或重力加速度改变，不要断定排水体积不变。同一液体同一地点，重心变化可改变船姿，不能单凭这一点断言总重相同的自由静止漂浮物排水体积改变。");
        }
        if has("船|浮稳|漂浮") {
            keys.push("float_balance");
        }
        if has("空心|钢船|铁船|船体") {
            keys.push("hull_volume");
        }
        if has("海水|密度|河|海里|吃水") {
            keys.push("float_volume");
        }
        if has("装货|装上|加重|增重|载重") {
            keys.push("float_load");
        }
        if has("浸没|固定|浸入|淹没") {
            keys.push("fixed_volume");
        }
    }
    if has("露水|凝结|水珠|结露") {
        keys.push("condense_water");
    }
    if has("蒸发|蒸發") {
        keys.push("evaporation_heat");
    }
    if has("海水|河水|湖水|河里|海里") && has("盐|咸") && !has("浮力|密度|漂浮|溶解")
    {
        system.push_str("\n盐分随水流入也能随水流出，蒸发通常留下溶解的盐分。浓度还取决于补给、排出与蒸发，不要说所有河流都淡，或盐分只增不减。");
    }
    if has("满月|月亮白天|白天见到月亮") {
        system.push_str("\n解释几何位置和可见的原因，月亮反射太阳光，要看它和明亮天空的亮度差。不安排观测。满月时月球与太阳在天空中方向大致相反，通常日落前后升起，日出前后落下。");
    }
    if has("生锈|铁锈") {
        keys.push("iron_rust");
    }
    if has("同步轨道|同步卫星|地球静止轨道|地球静止卫星") && !has("太阳同步|月球同步|火星同步")
    {
        keys.push("sync_period");
        system.push_str("\n地球同步只要求轨道周期为一个恒星日，约86164秒。圆形同步轨道半径约42164千米，离地约35786千米。周期和高度一一对应仅限同一天体的圆轨道，对同一条椭圆轨道，周期由半长轴决定，不随卫星所在位置改变。半长轴是近地点与远地点到地心的距离的平均值。若用两处离地高度的平均值，须再加地球半径（视为球体）。椭圆也可以同步，保留题设的同步条件。只问半长轴的计算时，讲清距离从哪里量就停，不引申到其他轨道。解释为何这么高时，先说圆轨道越高路程越长而速度越慢，周期越长。除非要求推导，不列万有引力公式或科学记数法。");
    }
    if has("斜边|勾股|直角边") {
        system.push_str("\n两条直角边夹出直角，直角正对的最长边是斜边。若用面积说明勾股定理，指以三边分别为边长的三个正方形。");
    }
    if has("蒸发|杯子|水面|重量|风速|室温|水位|失水|称重|总重|称量|放秤")
        && (has("加盖|无盖|杯盖|盖子")
            || history
                .iter()
                .any(|p| p.question.contains('杯') && p.question.contains("盖")))
    {
        system.push_str("\n只沿用当前有效的杯子条件。区分空杯质量、液态水量与含盖整个系统质量。加盖不等于密封，不能假设两杯初始条件相同。只知道最终总重无法判断谁失水更多。若只有水进出，比较各自前后的总质量差，每杯前后计入同一套杯、盖和内容物，两套容器无需等重。若密封且无物质交换，整体质量不变。比较水位先说明杯口相同不能保证实际水面及各高度截面积相同，若杯型和环境都相同才能作通常比较。只解释不同假设下的结果，不要求学生动手称量或验证。加盖通常减少净失水，不能保证短时间已达饱和。只回答当前所问。");
    }
    if has("冰") && has("融化|熔化|熔点|融点") {
        system.push_str("\n纯水的普通冰在标准大气压下熔点约0℃，若未问压力不要引入高山例子。常压附近升压会令熔点略降，降压会令熔点略升，这和沸点不同。");
    }
    if has("声音|声速|声波") && has("水|介质") {
        system.push_str("\n普通条件下，水中声速比空气中大，液体和气体中声速由抗压缩能力和密度共同决定。涉及光时，通常可见光在水中比在空气中慢。不要用分子间距单独解释声速。");
    }
    if has("翻船|船会翻|船真的会翻|船为什么会翻|覆舟|倾覆|船体稳性") {
        system.push_str("\n船倾斜时，浸入水中的形状改变，向上的浮力作用线随之移动。注意与重力作用线的相对位置、能否产生回正作用，外界倾覆作用过大或失去回正能力才可能翻船。不能断言浮力方向倾斜或只凭总浮力大小判断。");
    }
    if has("敦煌|莫高窟") && has("服饰|衣纹|衣服|穿着") {
        system.push_str("\n服饰交流可从不同衣纹与样式的共存和融合解释，具体年代与来源要看洞窟资料。避免跑题讲保存或颜料。");
    } else if has("敦煌|莫高窟") && has("颜色|颜料|壁画|材质|保存") {
        system.push_str("\n莫高窟通常开凿于崖壁，岩壁上有由黏土、砂和植物纤维等制成的泥质地仗层。材料因窟而异，举少数可靠例子，别推断具体配方。部分矿物颜料也会变色，湿度变化及盐害会影响保存。");
    }
    if has("柠檬|维生素C") && has("果肉|苹果|褐变|变褐") {
        system.push_str("\n维生素C可还原生成褐色色素前的醌类中间产物，酸性也可降低相关酶的活性。避免暗示能消除已形成的褐色色素。只讲原理。");
    }
    if has("鲸") && has("鱼|哺乳|种类|动物") {
        system.push_str("\n鲸是哺乳动物，用肺呼吸，母鲸哺乳。若提及胸鳍，应指由前肢演化而来。");
    }
    if ["面积", "平方关系", "面积平方"]
        .iter()
        .any(|s| crate::teachers::declined(question, s))
    {
        system.push_str("\n已明确跳过面积知识，整段避开面积和平方关系。若问天体大小，只比较视直径，讲到这里就停。");
    }
    if has("大漠孤烟|长河落日") && has("诗|直|圆") {
        system
            .push_str("\n直写孤烟直上，圆写落日轮廓，两字对应直线与圆形。若说横向延伸，应指长河。");
    }
    if has("沉底|沉在底|沉到水底") && has("浮力|浮起|漂浮") {
        system.push_str("\n若物体沉底静止、底下有水且受到向上支持力，则浮力小于重力，合力为零。勿将浮力简称为受力。");
    }
    if has("牛顿第一定律|惯性定律") {
        keys.push("inertia_motion");
    }
    if has("热气球") {
        keys.push("balloon_lift");
    }
    if has("落日|夕阳|太阳") && has("看起来|看上去|显得") && has("大|圆|扁") {
        system.push_str("\n把地平线附近看起来较大的知觉效应与太阳真实视角区分。大气折射通常会把近地平线的日面略微压扁，不能把它解释为放大镜。不要建议直视或实测太阳。");
    }
    if has("太阳") && has("距离|远一倍|两倍|二倍") && has("阳光|光照|辐照|能量")
    {
        system.push_str("\n先明确距离倍数，若指日地距离变为原来的两倍，太阳光度不变，大气外正对阳光的单位面积接收功率约为原来的四分之一。");
    }
    if has("二分查找|二分搜索") {
        keys.push("binary_order");
    }
    if has("露珠|露水") && has("小草|草叶|流汗") {
        system.push_str("\n区分草叶蒸腾、吐水和凝结成露。不能把所有叶面水珠都认定为露或植物吐水。");
    }
    if has("光合作用") || has("植物|树木") && has("增重|质量|土壤") {
        keys.push("plant_carbon");
    }
    if has("影长|影子|人影|杆影|月影|灯影") && has("三角形|比例|多长|计算|算长度|求长度")
    {
        system.push_str("\n求影长先确定光源。远处太阳或月亮的光可近似平行。光线斜射、同一时地、水平地面、直立物体时，相似三角形给出人影长＝人高×杆影长÷杆高。路灯是近处点光源，须另用灯高、人与灯底的距离等条件。两种模型不能混用。题目没指定近处灯就只讲平行光的简短例子。光也能照到物体向光的一侧。");
    }
    if has("人影|杆影|影长|影子") && has("长|短|灯高|远近") {
        system.push_str("\n只问日影时讲清太阳高度与影长，别追加路灯。若没说明光源，先以阳光为例并明确假设。同一水平地面、竖直人和固定且高于人的点状路灯下，影长与人到灯底的水平距离成正比，离灯底越远影子才越长。");
    }
    if has("血液循环|心脏|血液|动脉|静脉|心房|泵血|心率") {
        system.push_str("\n人体正常循环中，体循环的缺氧血经上、下腔静脉回右心房。富氧血经肺静脉回左心房，是动脉血。静脉指回心方向，不能把所有静脉内的血都叫静脉血。只谈人体，不泛化到所有动物。仅解释题目涉及的部分。");
    }
    if has("果肉|苹果") && has("褐变|变色|变褐|氧化") {
        system.push_str("\n常见苹果酶促褐变也包含氧化反应，酶是促成变化的帮手，不要把酶促和氧化说成互斥分类。不给加热、涂抹等验证方法。");
    }
    if has("河西走廊") && !has("地图|图例|比例尺") {
        system.push_str("\n河西走廊的位置问题用省份、方向或地形解释即可，不引入比例尺与地图操作。");
    }
    if has("图例") {
        system.push_str("\n图例是地图符号和对应含义的说明。不要把某个符号本身说成图例，不把方向标或比例尺统称为图例。举例只举一个假想符号。");
    }
    if has("盐溶解|盐在水|盐溶于|盐水|食盐") {
        system.push_str("\n只用粒子分散解释盐溶解。不能建议尝味、加热、蒸发验证或任何操作。封闭的盐和水整体质量守恒，不能说加盐后与原来水的质量相同，也不能断言溶液体积不变。");
    }
    if has("受光部分|月相|月球公转|月球绕地球") {
        system.push_str("\n通常月球表面约一半受太阳照亮，具体哪部分受光会变化，不是固定的同一个半球。除非问题需要，不提前引入月食。");
    }
    if has("编码|存储|保存|字体|显示|屏幕|字形|Unicode|unicode") && has("汉字|字符|字节|文字|字体")
    {
        system.push_str(
            "\n区分字符编号、字节编码和字体显示。Unicode 给抽象字符分配码点，UTF-8 等编码形式决定如何表示，不能说编码规定文字怎样显示。编码负责字符与字节的转换，通常由字体提供字形，渲染器绘成像素。不要说字符编码表保存字形。只讲原题。用文字示意，不列出二进制数字串或码表，不给个人资料的例子。",
        );
    }
    if has("植物|树木|小树") && has("增重|质量|重量|干重|鲜重|土壤") {
        system.push_str("\n先区分鲜重和干重。鲜重常有大量水分，不能笼统说整株增重主要来自二氧化碳。干物质中有机物的碳主要来自光合作用固定的二氧化碳，水也提供原料，根还吸收矿物质。避免实验步骤。");
    }
    if has("水线|载重线") && has("船|艇|货轮") {
        system.push_str("\n区分实际水面与船壳交线、吃水刻度和载重线标志。水线不能单独判定稳性。只回答提问的用途。");
    }
    if has("二分查找|二分搜索") {
        system.push_str("\n每步比较一个中间元素时，必须先说明序列有序。举向左向右找的例子前必须说明按从小到大排列，降序的比较方向相反。数组可快速定位中点。链表也可以二分但定位中点需要遍历，勿断言不能用。没问数据结构就不讲链表，没问成本就不引入次数或翻倍。若问成本，区分最坏次数和实际次数，数据量变为原来的两倍，不要写成增加两倍。");
    }
    if has("三千尺") && has("瀑布|李白|诗|夸张") {
        system.push_str("\n《望庐山瀑布》中“三千尺”的数字有夸张效果，“飞流直下”写速度和方向，不要把整句每部分都说成夸张。只解释被问到的诗句，不杜撰具体实测数据或断言作者内心。");
    }
    if has("内流湖|内陆湖|封闭湖") {
        system.push_str("\n区分蒸发、补给及地下水交换。未问盐度就只解释水的去向。涉及盐度时要交代水量和溶解盐量各自的条件。");
    }
    if has("光路|穿过空气|斜穿大气|穿过大气")
        && has("太阳|傍晚|落日|日落")
        && !has("颜色|晚霞|红|蓝|色彩")
    {
        system.push_str("\n只解释穿过大气的路径，太阳较低时光斜穿大气。没有问颜色就停在光路，不追加颜色的讨论或观察任务。");
    }
    if question.starts_with(wxt_learning::SUGGESTED) {
        system.push_str("\n这是学生已选择的支线。直接指出新联系和必要限制，最多简要回顾一句，不复述前文。小学先用常用词解释，避免连续堆叠术语。");
    }
    if has("不要拓展|不拓展|只讲一句|只说一句|只讲原题") {
        system.push_str(
            "\n本轮不要举例、对比、延伸、引入旁支或追加问题，只用最短的完整句子解释当前问题。",
        );
    }
    if keys.is_empty() {
        return;
    }
    system.push_str(
        "\n以下是本地核对资料，仅在条件相符且与原问题相关时使用。不要补造背景、争议或实验建议。",
    );
    for item in keys.into_iter().take(6).filter_map(definition) {
        system.push_str(&format!("\n{}。{}。", item.label, item.condition));
        match item.key{
            "poem_three"=>system.push_str("原诗为“举杯邀明月，对影成三人”。按出场顺序先是举杯的诗人，再邀明月，最后对影。故按这个顺序第三位指诗人的影子。诗句本身没有给三位编号。诗中有“花间一壶酒，独酌无相亲”。区分诗中场景与真实写作环境，不凭此推断节日、姿势或创作地点。"),
            "hull_volume"=>system.push_str("区分最大排水体积和实际排水体积。与总重比较的是排开水的重力，不能把体积或含混的水量说成等于重量。"),
            _=>{}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reviewed_conditions_do_not_drift_into_other_topics() {
        let mut sun = String::new();
        append(&mut sun, "太阳同步轨道为什么适合对地观测？", &[]);
        assert!(!sun.contains("35786"));
        let mut out = String::new();
        append(
            &mut out,
            "如果把盖子也放秤上称总重呢？",
            &[Exchange {
                question: "杯子加了盖子。".into(),
                answer: "知道了。".into(),
            }],
        );
        assert!(out.contains("若密封") && out.contains("不要求学生动手"));
        assert!(out.contains("各自前后") && out.contains("无需等重"));
        for (q, marker) in [
            ("地球同步卫星有多高？", "35786千米"),
            ("椭圆同步轨道的周期怎么算？", "到地心的距离"),
            ("椭圆同步轨道的半长轴呢？", "椭圆也可以同步"),
            ("同步卫星离地高度的平均值呢？", "再加地球半径"),
            ("直角边与斜边有区别吗？", "直角正对"),
            ("冰的熔点是多少？", "升压"),
            ("水杯加盖后水位呢？", "截面积"),
            ("敦煌壁画的颜料从哪里来？", "泥质地仗层"),
            ("敦煌佛像服饰有什么特点？", "不同衣纹"),
            ("沉底受到的浮力？", "合力为零"),
            ("水中声速呢？", "抗压缩"),
            ("船为什么会翻？", "回正"),
            ("不要补面积的内容了，火星上太阳看起来多大？", "只比较视直径"),
        ] {
            let mut s = String::new();
            append(&mut s, q, &[]);
            assert!(s.contains(marker), "{q}");
        }
    }
    #[test]
    fn paired_reviews_add_conditions_without_copying_student_text() {
        for (topic, condition) in [
            ("人影为什么有时特别长？", "离灯底越远影子才越长"),
            ("图例有什么用？", "对应含义"),
            ("血液从哪里回到心脏？", "富氧血经肺静脉回左心房"),
            ("苹果切面为什么会发生褐变？", "也包含氧化反应"),
            ("二分查找是什么？", "链表也可以二分"),
            ("盐溶解后仍在水里。", "不能建议尝味"),
            ("Unicode给字符分配编号。", "码点"),
            ("月相是怎么回事？", "不是固定的同一个半球"),
        ] {
            let mut text = String::new();
            append(&mut text, &format!("合成标记{topic}"), &[]);
            assert!(text.contains(condition) && !text.contains("合成标记"));
        }
    }
    #[test]
    fn geometry_also_applies_to_indirect_and_multi_part_questions() {
        for query in [
            "人影长度怎么用比例求？",
            "月影可以用相似三角形算长度吗？",
            "为什么出现影子？可以用相似三角形算长度吗？",
        ] {
            let mut system = String::new();
            append(&mut system, query, &[]);
            assert!(system.contains("近似平行") && system.contains("杆影长÷杆高"));
        }
        let mut system = String::new();
        append(&mut system, "诗里的影子是什么意象？", &[]);
        assert!(!system.contains("杆影长"));
    }

    #[test]
    fn authorized_branch_supplies_only_a_topic_not_free_form_text() {
        let poem = Exchange {
            question: "《月下独酌》的作者？不可复制".into(),
            answer: "某位诗人".into(),
        };
        let mut out = String::new();
        append(&mut out, "那第三位呢？", &[]);
        assert!(out.is_empty());
        append(&mut out, "第三位是谁？", &[poem]);
        assert!(out.contains("第三位指诗人的影子") && !out.contains("不可复制"));
        let mut guess = String::new();
        append(&mut guess, "李白诗里的第三位是谁，月光能照出影子吗？", &[]);
        assert!(guess.contains("如果你指的是"));
    }
}
