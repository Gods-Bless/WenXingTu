# 问星图模型适配器

核心接口在 [wxt-engine 的 provider 模块](../wxt-engine/src/provider.rs)。引擎负责授权、上下文裁剪、预算、终态及展示检查。适配器只执行已准入的一次尝试。重试必须获得新的授权。

## M1 的 DeepSeek 接入

只向 `https://api.deepseek.com/chat/completions` 发起一次文本请求。模型明确指定为 `deepseek-flash` 或 `deepseek-v4-pro`。请求包含本轮必要的教学说明、已确认的相关上下文、当前问题和生成参数。禁用思考，不启用工具或搜索。协议依据见 [DeepSeek Chat Completions](https://api-docs.deepseek.com/api/create-chat-completion/)。

- 桌面版调用固定路径的系统 curl，Unix 使用 `/usr/bin/curl`，Windows 使用 `C:\Windows\System32\curl.exe`。默认配置文件、代理、重定向和自动重试均禁用。凭据由宿主传入。认证头与 JSON 经进程标准输入传递，命令行参数、日志和临时文件中不包含这些数据。无法使用系统 curl 时停止此次调用。
- 流式传输使用 `stream_options.include_usage`。在接收端限制总字节数，响应结束后解析 SSE 或完整 JSON。流必须有同一响应标识、单个候选、明确停止原因和 `[DONE]`。只提取可见文本，不转发推理字段。工具请求、内容过滤、截断、异常结束、协议冲突和凭据回显都不能成为可展示的正文。
- `DeepSeek::diagnostics` 按尝试标识查询最近 64 次调用的内存元数据。首块耗时从进入适配器起算，到首个非心跳 JSON 数据块。时间不包含后续的教学审核和终端输出。返回的服务端请求标识仅允许 UUID 格式。内部诊断不写入问答或凭据。
- 检查完成标记和核对用量是两件独立的事。传输中断时即使收到了文字也不能展示。已收到且可验证的完整报告可单独结算，未知用量由账本保留待核对。

### 预算与用量

M1 客户端将输入输出窗口限制在 32,768 Token，单次输出最多 4,096 Token。预留输入按最终 JSON 的 UTF-8 字节数保守估算，预留输出取本轮上限。Token 实耗使用响应报告，核验输入、输出、合计和缓存拆分。未给出缓存命中数时按全部未命中估算。费用使用整数微元，按[官方人民币价格](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/)的峰值单价计算，每次尝试向上取整一次。

| 模型 | 缓存命中输入 | 未命中输入 | 输出 |
| --- | --- | --- | --- |
| Flash | 0.04 元/百万 Token | 2 元/百万 Token | 8 元/百万 Token |
| Pro | 0.30 元/百万 Token | 9 元/百万 Token | 27 元/百万 Token |

实际扣费受服务商调价、时段和优惠影响，以服务商账单为准。变更单价时同步更新实现和测试，并核对已有账本单位。

## 多模型与多协议适配

除 DeepSeek 外，适配器层支持以下协议（桌面端经系统 curl、移动端经 Dart `ProviderTransfer`，密钥均不进入日志、URL 或底层账本）：

| 服务商 (`--provider`) | 协议与默认端点 | 鉴权方式 | 计费与预算模式 |
| --- | --- | --- | --- |
| `deepseek`（默认） | `https://api.deepseek.com/chat/completions` | `Authorization: Bearer <key>` | 内置人民币峰值参考价表（`Estimated`） |
| `openai` | `https://api.openai.com/v1/chat/completions` | `Authorization: Bearer <key>` | 主流官方模型内置参考价表；未知模型退化为次数 + Token 上限（`ProviderBilled`） |
| `anthropic` / `claude` | `https://api.anthropic.com/v1/messages`（原生 Messages API） | `x-api-key` + `anthropic-version: 2023-06-01` | 主流官方模型内置参考价表；未知模型退化为次数 + Token 上限（`ProviderBilled`） |
| `gemini` / `google` | `https://generativelanguage.googleapis.com/v1beta/models/<model>:streamGenerateContent?alt=sse` | `x-goog-api-key` 请求头（禁止写入 URL） | 主流官方模型内置参考价表；未知模型退化为次数 + Token 上限（`ProviderBilled`） |
| `openai-compat` | 自定义 HTTPS `--base-url`（通义千问、智谱 GLM、Kimi、SiliconFlow 等） | `Authorization: Bearer <key>` | 官方直连域名匹配内置参考价表，其余退化为次数 + Token 上限（`ProviderBilled`） |
| `ollama` / `lmstudio` / `local` | 仅限本机回环地址（`127.0.0.1` / `localhost` / `[::1]`） | 无需密钥（可选令牌） | 0 API 费用（`LocalFree`），按次数 + Token 上限控制，禁止静默回退云端 |

## 离线测试

运行 `cargo test --frozen -p wxt-model` 验证合成请求、SSE、整包、诊断、耗时记录、费用和错误分支，无需真实密钥。以下两种替身不会访问网络。

- MockModel 为每次实际执行的尝试取出一个指定剧本。可以控制返回时间、在命中暂停点后取消，或让模型无视已发出的取消信号并在稍后返回计费结果。剧本耗尽时报错。它仅记录总调用次数，不保存学生问题。暂停点仅供一个测试控制方等待一次。
- ReplayModel 从合成夹具重放固定的响应帧。每次调用都从头遍历，不依赖系统时间。样例见 [月光回放](../../evals/fixtures/moon.json)。数据按 JSON 数组解码，每个对象的 event 字段标识类型。单份夹具最大 256 KiB。

### 离线回放的帧与终态

| 类型 | 约束 |
| --- | --- |
| start | 必须位于首帧且只出现一次 |
| text | value 为一段文字。每轮聚合正文最多 64 KiB，并受合成输出 Token 上限限制 |
| usage | input_tokens、output_tokens、cost_micros 均是当前尝试的累计整数，不能降低。只有 final_report 为 true 才能确认。相同报告重复到达只计一次 |
| complete | 明确正常结束且正文非空才交给引擎继续审核 |
| structured | 结构片段由协议识别。M0 文本任务不接受结构化片段，不允许拼接进教学正文 |
| refused、truncated、interrupted、error | 拒绝、截断、中断、模型错误均丢弃草稿，仍可上报此前确认的用量 |

终态后不得追加新帧。缺终止帧视为断流。用量缺失、尚未确认或自相矛盾时，调用账本需按待核对处理。合成 Token 估算按每个 Unicode 标量 1，加每条消息 4 和整次请求 2 的协议开销，绝不代替真实服务商计费。

原始模型流中的正文、诊断和内部推理没有展示权。只有 Session Actor 可以授权客户端领取检查后的版本。
