# 问星图 · WenXingTu

学生问“李白的‘对影成三人’里，第三位是谁？月光真的能照出影子吗？”语文老师从诗句解释，物理老师补上光影原理。学生可以沿着两盏灯的影子继续问，也可以回到原诗。

> 大模型承担思考和讲解的职责，问星图负责了解学生、组织知识、保存成长经历以及守护教育边界。

**0.2.2 本地 Web 与 CLI 开发者预览版**支持多学科文字讲解、Web 本地教学配图、可返回的支线、可选择的本地学习记录、带依据的个人星图、可跳过的知识关联和单档案迁移。默认临时问答、一次模型调用。首个真实服务商为 DeepSeek。适合开发者使用虚构资料验证，尚未完成面向未成年人的安全及教学质量验收。

[快速上手](docs/START.md) · [个人知识包](docs/portability.md) · [发布前独立评测](docs/RELEASE.md) · [0.2.2 审查记录](docs/development/0.2.2.md) · [0.2.1 修复与回归](docs/development/0.2.1.md) · [0.2.0 实测](docs/development/M7-M10.md) · [知识资料](docs/development/knowledge-v2.md) · [MIT 许可证](LICENSE)

![问星图的离线示例，先回答傍晚光路问题，再邀请了解日落的颜色](docs/images/exploration.png)

**试试图解**　离线演示可选「傍晚的光路」。联网后也可以问“为什么三角形面积要除以二，歪一点的三角形也一样吗？”在「偏好设置 → 教学配图」中选择智能配图、按需配图或纯文字。图解在本机绘制，不额外调用模型。当前支持[12 类教学示意图](docs/development/M11-M13.md)，条件不匹配时只显示讲解。终端 CLI 仍为文字。

**带着图继续问**　离线选「移动顶点」或「二分查找」，提问后点「看图解」。把顶点移到外侧再把高度减半，或试着在同一列数字中找 8、10 和 9。切换步骤在本机完成。点「带着这一步问」后可检查、更新或移除引用。联网提问会随问题发出所选条件与相关事实。离线只演示选中步骤。详见 [M14 交互图解](docs/development/M14.md)。

## 移动端开发预览

[Android 与 iOS 工程及试用步骤](apps/mobile/README.md)沿用同一套 Rust 教学引擎。手机上可离线体验移动顶点、带着图中一步追问，再查看自己的星图。Android 与 iOS 均已在模拟器验证，尚待真机验收。测试请使用虚构资料。

## 开始体验

安装 Rust、Cargo 和系统 C 编译工具，SQLite 随项目编译。新机器先获取锁定依赖。已有 Release 程序时可跳过构建。

```sh
cargo fetch --locked
cargo build --release --frozen -p wxt-cli
```

### 本地 Web

```sh
./target/release/wenxingtu web
```

在这台电脑的浏览器中打开终端打印的地址，输入一次性配对码。默认使用隔离的离线示例，按[上手指南](docs/START.md)用三轮问答体验日落与光路。启用真实问答时，使用下方密钥配置并将 `chat` 换成 `web`。指定演示数据目录可用 `web --data-dir 目录`。用 `web --local` 离线管理正式资料时仍可更正和删除记录。同目录只启动一个实例。终端 Ctrl+C 关闭服务。

问星图没有账号服务器或后台推送。网页使用内嵌资源，配对密钥只在内存中有效。它不能阻止共享同一个系统账户的人读取本机档案。试用前请了解[外发、费用与隐私](#外发费用与隐私)。

### 连接 DeepSeek

请使用本机系统 curl 和项目外、仅自己可读写的单行密钥文件。Unix 文件权限须为 600。下面的示例需要替换为自己的文件路径。请勿将密钥值写进命令、环境变量或工单。

```sh
./target/release/wenxingtu chat --key-file "$HOME/.config/wenxingtu/deepseek.key" --allow-deepseek
```

Windows 使用 `target\release\wenxingtu.exe`。也可以用 `--keychain` 替代 `--key-file 文件路径`，仅读固定的系统凭据项。配置见[本地数据与凭据](crates/wxt-local/README.md)。

### 五分钟走一遍

仅在首次使用时创建虚构档案。年级为 1～12，可在末尾指定 zh-CN、zh-TW 或 en 作为讲解语言。已有一个档案时自动选中，多档案时先用 `/profile` 查看编号。输入下列内容，观察返回主线后的“他”指向谁。

```text
/profile add 小禾 6
李白的“对影成三人”里第三位是谁？月光真的能照出影子吗？
/teachers
/branch 如果换成两盏灯，会有几个影子？
/back
他为什么要邀请明月？请用两句话讲。
```

**下一段会在本机明文保存问答。** 只想临时体验可以跳过。开启或停止记录都会切断之前的临时上文。已有的保存内容可以在本机查看。

```text
/memory on
我认为浮力不变，因为船的总重量没变，漂浮时浮力等于重力。我的理由对吗？
/map 浮力
/map float_balance
/history
/private
/usage
```

假如来源编号为 1，输入 `/memory quote 1` 标明这段话来自引用，再次输入 `/map float_balance`。这份记录应退出独立解释判断。可用 `/forget 1` 预览删除范围，再按终端提示确认。其他记录和已发生的费用保留。

### 看看两条线索怎样连在一起

[浏览器版星图示例](docs/images/graph.png)中，选择金色的知识联系可以逐条追溯学生的解释和老师的讲解。

[完整体验步骤](docs/START.md)包含一组关于浮力和密度的例子。在不同会话中分别说出自己的解释，允许本机记录并用 `/settings extend` 开启可选拓展。学生问海盐的来源时先讲盐，问船身水线时才可能看到“同一艘船从河里开到海里，水线会挪动吗？”。

每次进入档案，星图关联和普通支线合计至多自动邀请一次。若已经谈过这条关系、学生在自己推理、依据有疑点或学生选择跳过，系统会保持安静。任何时候都可以直接继续自己的问题。选择 `/discover open` 才会把对应公共题干交给当前讲解模式，可能包含当前会话的必要上文。依据编号、旧问答和整张星图都不会随推荐附上。推荐题干不记作学生独立表达。

### 调整讲解起点

联网讲解时，年级只决定默认起点。小学侧重具体画面和直观原因，初中讲清中间机制，高中侧重一般推理和成立条件。可以随时说「这里我不太懂，换个例子」或「我会算了，想看推导」。同一次提问中，各部分也可以有不同起点。

跨对话使用星图默认关闭。选择本机记录后，可在「偏好设置」中单独确认「按星图调整讲解」。主讲可以从已有原理再讲一步，或先用直观例子解释，推理有分歧时先区分条件。只根据本题相关的有效证据选择讲法。仅仅提问、听过讲解或引用一段话，都不会用来判断某个知识点是否已经掌握。联网时最多额外发送一个相关知识名称和一条固定讲法建议，不附加记录原话、编号或整张星图，不向顾问提供这条建议。停止记录、删除后进入临时模式、切换档案或退出即关闭。原有会话中已发送的内容无法收回。

### 不联网的演练

```sh
cargo run --frozen -p wxt-cli -- chat --offline
cargo run --frozen -p wxt-cli -- demo
cargo run --frozen -p wxt-cli -- demo cancel
```

正式档案可以使用 `./target/release/wenxingtu chat --local` 无密钥查看、纠正、删除、迁移。演练库和正式库不允许互换用途。

CLI 的 `chat --offline` 对所有普通问题都回放同一份月光样例，仅用于操作和故障演练。它在数据目录下使用独立的 `replay` 子目录，模拟档案、记录、星图和用量不进入同目录的真实问答库。

## 常用命令

| 命令 | 效果 |
| --- | --- |
| `/help`、`/profile use 2`、`/profile grade 5` | 查看帮助、切换档案、调整年级。切档或改年级会开启新的临时会话 |
| `/teachers` | 查看九个方向、上次讲解怎样分工、哪些方向没有单独参与 |
| `/team solo`、`/team joint` | 通用老师或默认联合讲解，两种均只需一次主要请求 |
| `/team consult`、`/team review` | 显式选择额外咨询或独立评议。多科时最多 2 次或 4 次请求，单科不追加。额外调用可能增加费用和延迟 |
| `/settings brief`、`/settings normal` | 简答、恢复常规篇幅。学生本轮要求优先 |
| `/settings extend`、`/settings focus` | 允许可选拓展、只答当前问题 |
| `/branch 问题`、`/branches`、`/back` | 进入支线、查看位置、返回。若已看到一条可选支线，可直接输入 `/branch` |
| `/memory`、`/memory on`、`/private` | 说明、开启本机记录、停止记录。每次启动都从临时模式开始 |
| `/memory adapt on`、`/memory adapt off` | 本次本机记录期间，单独允许或停止按星图调整主讲讲法 |
| `/history`、`/memory show 1` | 最近记录和指定记录的文字。编号以本机输出为准 |
| `/resume 1` | 预览同一分支至指定编号的至多 8 条完整问答。联网模式须紧接着输入 `/resume 1 share`，下次提问才可能发送必要背景。恢复不会自动开启保存 |
| `/memory quote 1`、`/memory correct 1 新说法` | 说明引用或更正自己的话。更正时移除原回答和旧推断。已标记的引用不会自动变成独立表现 |
| `/forget 1`、`/forget all` | 预览删除单条或当前档案的全部问答及其学习依据，紧接着确认才执行 |
| `/map`、`/map 密度`、`/map #1`、`/map rebuild` | 查看有证据的对象、条件和来源，或从有效事件重建。完全本地运行 |
| `/discover`、`/discover open`、`/discover skip` | 在本机选一条关联并解释依据、请求讲解、跳过这个主题 |
| `/discover off`、`/discover on`、`/discover reset` | 关闭、恢复，或清空已看和跳过记录。复位不改变开关 |
| `/export 路径`、`/import 路径` | 先预览，紧接着明确确认。不会覆盖文件。知识包为明文，详见[迁移说明](docs/portability.md) |
| `/details on`、`/details off` | 交互终端默认收起每轮的技术详情，可切换显示 |
| `/model`、`/model use pro`、`/model use flash` | 查看接收方或切换同一服务内的模型。保留当前必要上文，Pro 预估单价较高 |
| Ctrl+C、`/retry`、`/usage` | 停止当前回答、明确重试暂时失败的轮次、查看档案用量和共享额度 |
| `/clear` 或 `/new`、`/exit` | 清空上文和支线或退出。清空上下文不会关闭已经开启的记录模式 |

## 外发、费用与隐私

- 每次联网启动都需明确选择凭据和 `--allow-deepseek`。默认 Flash，启动时可用 `--model pro`。向 api.deepseek.com 发送鉴权、问题、必要的本轮或已同意恢复的上文、教学要求（含年级、语言和偏好）及生成参数。辅助老师可能接收相关子问题，经过本地检查的参考意见可能再交给同一服务的主讲。没有搜索、工具调用或自动重发。请勿输入真实身份、联系方式或其他敏感数据。
- `check` 代替 `chat` 可明确发起一次付费合成检查。新目录累计上限默认为 `--budget-fen 100`、`--max-requests 60`，显式调整会保存，重启沿用。每个目录内 DeepSeek 各模型、档案和密钥共享额度，多个目录独立。用量计费按[本地价表](crates/wxt-model/README.md)估算，最终扣费以服务商为准。取消或断线仍可能计费。
- 默认目录为 `~/.wenxingtu`。可用 `--data-dir` 指定私有本地目录。数据库、WAL 和迁移备份均为明文。默认只保存档案、偏好、限额、必要凭据槽和调用元数据。开启记录后仅在完整展示确认后写入本机问答。终端滚屏、外部备份和第三方副本不受应用删除操作控制。档案切换没有身份认证，共用设备需用独立系统账户。
- 事实提示、文本保护和本地学习规则都有覆盖边界。系统不会从老师讲解直接推断学生掌握程度。当前星图只识别有限种子目录，空白不表示学生不会。[识别目录](crates/wxt-learning/README.md)现有 83 个概念、57 条条件关系和 16 组关联，涵盖九个方向的部分知识。目录以外仍可提问。跨设备须由学生手动带走个人包，暂不提供自动同步。

## 开发与审查

- [设计原则](docs/principles/README.md) · [M2～M4 计划](docs/development/M2-M4-plan.md) · [交付与实测报告](docs/development/M2-M4.md) · [贡献指南](CONTRIBUTING.md)
- [交互终端](apps/cli/src/chat.rs) · [会话引擎](crates/wxt-engine/src/lib.rs) · [领域对象](crates/wxt-domain/src/lib.rs) · [学科判断](crates/wxt-engine/src/teachers.rs) · [协作调度](crates/wxt-engine/src/supervisor/panel.rs)
- [学习事件与认知状态](crates/wxt-learning/README.md) · [本地数据与凭据](crates/wxt-local/README.md) · [模型适配器](crates/wxt-model/README.md) · [学科评测](evals/rubrics/m2-routing.md)
- [M0 工程基线](docs/development/M0.md) · [M1 接入实测](docs/development/M1.md) · [初版架构](docs/architecture/M0.md) · [初版取舍](docs/decisions/0001-m0.md)
