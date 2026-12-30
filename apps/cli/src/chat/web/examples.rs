//! Synthetic browser walkthrough, always in the isolated replay store.
use super::*;
use wxt_engine::provider::{Generation, ModelCapabilities, ModelRequest, ModelResponse};
use wxt_model::ReplayModel;
pub(in crate::chat) const QUESTIONS: [&str; 7] = [
    "蓝光更容易被空气分子散射，跑到不同方向。",
    "阳光看上去是白的，里面有很多颜色的光。",
    "太阳快落山时，阳光穿过空气的路为什么变长？",
    "月光也能照出影子吗？",
    "为什么三角形面积要除以二，歪一点的三角形也一样吗？",
    "二分查找为什么会比挨个找省事，数据多一倍会怎样？",
    "搅拌能让水里的白糖溶得更快，那最后能多溶一些糖吗？",
];
struct Example(ReplayModel);
pub(in crate::chat) fn provider() -> AppResult<Arc<dyn ModelProvider>> {
    Ok(Arc::new(Example(
        ReplayModel::from_json(include_str!("../../../../../evals/fixtures/moon.json"))
            .map_err(|_| "回放不可用")?,
    )))
}
impl ModelProvider for Example {
    fn capabilities(&self) -> ModelCapabilities {
        self.0.capabilities()
    }
    fn estimate_tokens(&self, r: &ModelRequest) -> u64 {
        self.0.estimate_tokens(r)
    }
    fn generate(&self, r: ModelRequest, c: CancellationToken) -> Generation<'_> {
        let q = &r.question;
        // Only replay a checked observation from the teaching policy. Offline
        // examples never infer the answer to a free-form follow-up.
        let reply = if r.system.contains("\n本轮图解引用，") {
            r.system.lines().find_map(|s| s.strip_prefix("本步核对　").or_else(||s.strip_prefix("变更核对　")))
                .unwrap_or("离线提示：先看看图里哪个条件变了，哪个条件保持不变。")
        } else if q == QUESTIONS[4] {
            "把两个一样的三角形拼成平行四边形，底和高都与原来的三角形相同。三角形只占一半，所以面积是底乘高再除以二。即使顶点偏到一边，也要垂直量出高。"
        } else if q == QUESTIONS[5] {
            "先把数从小到大排好，比较中间的数。相等就找到了，目标更大就只在右边找，更小就只在左边找。每次没找到，都能排除至少一半。数据翻倍时，最坏情况下只多比较一次，也可能第一步就找到。"
        } else if q == QUESTIONS[6] {
            "搅拌能让糖更快溶解。水量、温度相同时，两杯都放了足够多的白糖，等到都溶不下更多时，溶进去的糖一样多。"
        } else if q.contains("晚霞")
            || q.contains("偏红")
            || q.contains("日落时的红")
            || q.contains("红色")
        {
            "傍晚，阳光斜穿大气，蓝光更容易被空气分子散射到其他方向。于是直射光中，红光和橙光的比例更高。云和微粒也影响晚霞的颜色。"
        } else if q.contains("落山") || q.contains("傍晚") || q.contains("光路") {
            "太阳高挂时，阳光比较直地穿过大气。到了傍晚，太阳靠近地平线，光就斜着穿过来。穿过大气的路径更长，变化的是角度，大气层本身没有因此变厚。"
        } else if q.contains("蓝光") || q.contains("蓝天") {
            "在可见光里，蓝光比红光的波长短，更容易被空气分子散射。来自天空各个方向的散射光中，蓝光占比较高。"
        } else if q.contains("白光") || q.contains("很多颜色") {
            "看上去是白色的太阳光中包含许多不同颜色的光。彩虹里的色带，正是太阳光中的不同颜色分开后形成的。"
        } else if q.contains("月光") || q.contains("影子") {
            "可以。月光照到物体时，背后有些地方接收到的光较少，就会出现影子。"
        } else {
            "这里是离线演示，只能回放示例。可以选择预设问题，或引用图中的一步查看讲解。"
        }.to_owned();
        Box::pin(async move {
            let ModelResponse { result, usage } = self.0.generate(r, c).await;
            ModelResponse {
                result: result.map(|_| reply),
                usage,
            }
        })
    }
}
