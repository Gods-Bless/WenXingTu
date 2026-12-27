# 个人知识包 · 迁移与公开格式 v1

每个知识包只对应一名学生。公开的是数据格式，包里的问答和学习依据属于学生本人。知识包是**未经加密或签名的 UTF-8 JSON 文件**。请把它保存在个人私有目录，避免共享文件夹、同步盘、代码仓库和公开工单。只导入自己信任的副本。文件中的学生标识用于合并，不能验证包的真实来源。

## 把档案带到另一台设备

在项目根目录启动本地管理模式，无需密钥。使用指定数据目录时，请在两台机器上分别选对各自的目录。

```sh
cargo run --frozen -p wxt-cli -- chat --local
```

1. 在原设备用 `/profile` 确认当前档案。若有多个档案，用 `/profile use 1` 选择对应编号。
2. 输入 `/export /你的私有目录/小禾 星图.wxt.json`。核对档案、目的地和明文提示，下一条输入 `/export confirm` 才会写入文件。已存在的文件不会覆盖。
3. 通过自己信任的方式将副本移至新设备的私有目录。文件名可自行更换。Windows 请在本机使用仅当前账户可以访问的目录。macOS 和 Linux 上如需调整权限，请确认文件归属后使用 `chmod 600 "实际路径"`。
4. 在新设备的空库直接输入 `/import /你的私有目录/小禾 星图.wxt.json`。查看新增、更正、删除和跳过的数量，紧接着输入 `/import confirm` 才会应用。输入其他命令或退出会取消预览。
5. 用 `/history`、`/memory show 编号`、`/map` 核对内容。导入后处于临时模式，空白会话不会自动带入过去的问答。需要继续某一条时使用 `/resume 编号`，联网模式还有单独的外发确认。

已经选中本机档案时，`/import 路径` 只尝试与这个档案合并。另一个学生可使用 `/import new 路径` 新建独立档案。重名时用 `/import as 新昵称 路径`。已有同一学生标识时，必须选中原档案。不会通过另建同名或改名档案绕过删除决定。合并已有档案时保留本机昵称、年级和偏好。

路径按命令后面的原始文本解释，中间的连续空格不合并，可用半角双引号包住整个路径。支持绝对路径和相对当前工作目录的路径。若文件名以命令词 new、as 或 confirm 开头，请用 `./` 或双引号消除歧义。终端不展开波浪线、环境变量和 shell 命令。

`chat --offline` 的模拟记录独立保存在 replay 子目录，模拟包只能在离线回放模式间迁移。个人包用于 `chat --local` 或选用真实服务的模式。导入、导出及星图重建均在本机完成，操作本身不调用模型。

## 内容与边界

- 导出档案、讲解偏好、关联发现选择、已授权保存在本机的问答及修订信息、所用知识定义、证据和删除标记。密钥、服务配置、调用账本、预算、未展示草稿、临时会话和继续记录的授权都不随包迁移。
- 档案按本机创建顺序排列，跨设备时顺序可能不同。切换前请用 `/profile` 核对昵称和当前编号。问答编号如 `#7` 只在本机有意义。跨设备对齐使用学生标识、轮次标识和修订链。导入相同内容不会增加独立学习次数。版本冲突或不同设备产生分叉时拒绝合并，以免静默覆盖。
- 删除标记只含被删轮次的标识。与旧包合并时，任一方的删除决定优先，已删记录不会重现。本机无法抹去之前导出的独立副本、终端滚屏和服务商留存。只有旧包的新设备也无法得知后来发生的删除，请迁移最新版本并妥善处置旧副本。
- 预览在进程内暂存。确认时重新读取并逐字节比较，连空白变化也须重新预览。导出使用同目录私有临时文件，同步后发布，目标不存在才可写入。请使用已有、可信、仅自己能修改的本机目录。
- 文件和直接父目录不接受符号链接。Unix 还拒绝多硬链接和其他用户有权限的文件，导出使用 0600 权限。Windows 拒绝重解析点、UNC 和设备路径，文件访问范围继承所在目录的 ACL，请自行确认目录权限。进程遭强制终止后如发现 `.wxt-*.partial`，请按敏感数据保管。
- 每包不超过 32 MiB。有效记录、删除标记、关联发现选择三类各不超过一万项。超过上限会拒绝整包，不能视为已有可用备份。

## 从旧版升级

0.2.2 可直接打开 0.1、0.2.0 或 0.2.1 的本机数据库，也可以读取这些版本导出的知识包。重建先应用删除、引用和修订，旧的推断不会作为新证据再累计。有效记录会按新目录重算，占用空间可能增加。导入预览若会使合并后无法再导出，拒绝整包。旧程序不保证能读取新版包。请在升级前导出备份，避免在同一目录交替使用新旧程序。

如果数据库意外为空、主文件丢失但有残留日志、或已删除的轮次仍出现在有效记录中，程序会停止打开。请先退出程序并完整保留该目录，不要手动删除日志或往里写空库。要继续试用，请用 `--data-dir` 指定新的独立目录。需要恢复时请核对最近的可信导出包，旧副本可能不包含后续的删除决定。

现行规则不允许展示的历史内容会在 CLI 和 Web 隐去，也不再作为关联依据。学生仍可删除它。**导出的明文包仍含未删除的原始内容，包括这些已隐藏的记录。** 请妥善保管。Web 不直接接受文件路径，导入导出前请先退出 Web 服务，再运行 CLI。

## 字段约定

一个 UTF-8 JSON 对象，无压缩、附件或可执行脚本。字段名和枚举大小写敏感。下面是一个不含问答的虚构回放档案。新建档案的工具应分配唯一标识，避免复用示例值。

```json
{
  "format": "wenxingtu.student",
  "version": 1,
  "exported_at": 1767225600,
  "generator": "0.2.2",
  "extractor_version": 5,
  "catalog_version": 3,
  "projector_version": 1,
  "replay": true,
  "student": {
    "uid": "1029384756abcdef1029384756abcdef",
    "nickname": "小禾",
    "grade": 6,
    "language": "zh-CN"
  },
  "preferences": { "brief": false, "allow_extension": false },
  "discovery": { "off": false, "seen": [], "skipped": [] },
  "branches": [],
  "records": [],
  "knowledge": [],
  "deletions": []
}
```

| 字段 | 含义与约束 |
| --- | --- |
| format、version、generator | 固定格式名、交换格式整数版本、生成程序版本字符串。生成程序版本与数据库版本分别演进 |
| extractor_version、catalog_version、projector_version | 正整数，依次表示证据提取、知识定义和认知投影规则版本。拒绝未知未来版本。当前目录 3 与提取器 5 配对。0.2.0 的目录 2 与提取器 4 以及 0.1 的目录 1 与提取器 3 使用冻结的旧定义和旧提取规则核验。更早的实验版提取器 1、2 只校验结构与旧定义，再以当前规则重新提取 |
| exported_at | 导出预览时冻结的 UTC Unix 秒数。确认时使用同一时间重新校验内容。时间只用于辨识副本，合并取舍依据修订链和删除决定 |
| replay | 布尔值，区分模拟与个人数据 |
| student | uid 为 32 位小写十六进制字符串，nickname 为 1 至 12 个汉字或字母，grade 为 1 至 12，language 可用 zh、zh-CN、zh-TW、en |
| preferences | brief、allow_extension 两个布尔值，分别决定默认简答和可选拓展 |
| discovery | off 表示停用，seen 和 skipped 为不重叠、无重复的主题标识数组 |
| branches | 当前所有有效记录使用的分支标识数组，无重复。分支标识是不透明字符串 |
| records | 按来源排列的记录数组。每个 turn_id 唯一，同一分支内的 branch_position 唯一 |
| knowledge | 知识定义数组。每项有 key、kind、label、condition、provenance 及 members 数组。成员用 key 和 role 指向参与概念及其角色。参加一条关系不等于学生已理解它 |
| deletions | 已撤销的 turn_id 数组，无重复，不与有效记录重叠 |

### 单条记录

| 字段 | 含义与约束 |
| --- | --- |
| turn_id、branch、branch_position | 轮次、所属分支及分支内正整数位置。删除后保留间隔 |
| version、question、answer、displayed_bytes | 实际展示的答案版本、学生原话、已展示回答及回答的 UTF-8 字节数。更正原话后清空旧答案和版本并将字节数归零 |
| prior_hint、quoted | 学生此前可能得到提示、此段为引用材料。两者均为布尔值 |
| created_at、revision | 记录发生时的 Unix 秒数和当前正整数修订号 |
| lineage | 修订数组，每项含连续的 revision 和独立的 uid，末项版本对应当前 revision。不包含更正前的正文 |
| evidence | 由本轮有效内容提取的依据。同一轮同一对象的同一来源角色最多一项 |

轮次、分支和非空版本标识使用 1 至 256 个 ASCII 字母、数字及 `-_:.`。每段正文上限 64 KiB。空白正文、非法控制字符、重复标识、无效引用和不支持的字段会导致包校验失败。

### 学习依据

每项含对象 key、kind、label、source、context、support、action、conclusion、reasoning、extractor_version 和 catalog_version。对象类型为 Concept 或 Relation，来源为 Student 或 Teacher。context 默认 Unspecified，还可为 Bottle、Dew、Window、Lens 及它们的双情境组合 Both（瓶与露）、BottleWindow、BottleLens、DewWindow、DewLens、WindowLens。support 为 Independent、Prompted、Quoted 或 Displayed。action 为 Asked、Mentioned、Guessed、Claimed、Explained、Applied、Transferred 或 Shown。结论和理由分别取 Unchecked、Consistent 或 Conflicting。

导入时依据有效来源重新计算。对于同版规则，包内证据必须和本机重算一致。个人星图由有效证据重建，防止导入一份包就凭空增加掌握判断。源码中的 `crates/wxt-local/src/archive/wire.rs`、`crates/wxt-learning/src/lib.rs` 与 `apps/cli/tests/transfer.rs` 分别说明交换模型、学习依据和进程测试。
