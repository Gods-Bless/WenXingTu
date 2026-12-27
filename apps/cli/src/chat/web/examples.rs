//! Synthetic browser walkthrough, always in the isolated replay store.
use super::*;
use wxt_engine::provider::{Generation, ModelCapabilities, ModelRequest, ModelResponse};
use wxt_model::ReplayModel;
pub(in crate::chat) const QUESTIONS: [&str; 4] = [
    "蓝光更容易被空气分子散射，跑到不同方向。",
    "阳光看上去是白的，里面有很多颜色的光。",
    "太阳快落山时，阳光穿过空气的路为什么变长？",
    "月光也能照出影子吗？",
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
        let reply = if q.contains("晚霞")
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
            "这里是离线演示，只能回放示例。可以选择阳光、蓝光、傍晚光路或月光的预设问题。"
        };
        Box::pin(async move {
            let ModelResponse { result, usage } = self.0.generate(r, c).await;
            ModelResponse {
                result: result.map(|_| reply.to_owned()),
                usage,
            }
        })
    }
}
