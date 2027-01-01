# 问星图移动端开发预览

手机可以独立运行。默认离线演示，不需要电脑、服务器或 API 密钥。测试时请使用虚构昵称和问题。Android 已在 ARM64 模拟器上验证，iOS 已完成两种屏幕的模拟器回归和未签名真机编译。两端都还需要真机验收。这个版本仅供开发和试用。

## 先试一次完整探索

1. 选择年级，创建档案。年级提供最初的讲解深度，可以在设置中更改。若想保留接下来的探索，先在设置中打开本机记录，确认「从新会话开始记录」。
2. 选择移动顶点的示例并发送。点「试试移动顶点」，再点「移到外侧」。先观察底、高和面积，再把高度减半到 2 格。切换步骤不消耗模型额度。
3. 点「带着这一步问」，输入“和最初相比，面积少了几平方格？”。发送前可以更新或移除引用。离线模式回放该步骤的事实，联网模式可以自由追问。回到前面的回答时，图解仍可查看。
4. 进入星图，查看知识点、关系和支持它们的记录。在记录页预览删除影响，再确认删除。重新进入档案，确认变化仍在。可以拒绝拓展、结束支线或回到最初的问题。

## 谁能访问资料

- 演示与联网档案分开，均保存在当前设备。每次冷启动进入离线演示。在「讲解服务」中不填密钥也可以打开联网档案，查看、删除本机记录。切换服务会结束会话并清空草稿。
- 要自由提问，在「讲解服务」输入自己的 DeepSeek 密钥，选择联网档案，确认允许外发。密钥只在本次运行的内存中使用。切换档案要重新确认外发，但仍可用同一个密钥。交给他人前请切回离线。档案没有独立密码，能使用这台设备的人也可能进入其他档案。
- 所有联网档案共用本机累计额度。默认最多 60 次、100 分，按先达到的上限停止。重启、换密钥不会清零。服务商结算可能与本地估算不同，建议使用单独的限额密钥。已经发出的请求即使取消也可能收费。切到后台会尝试取消，恢复时不会自动补发。
- 联网会向 DeepSeek 发送问题和必要的讲解上下文，带图追问会附上所选步骤的信息。开启本机记录后，还可另行开启按星图调整讲解。此时可能发送一项相关知识名称和讲法建议。不要输入姓名、地址、学校或联系方式。
- 默认临时问答。档案信息与用量账本独立于问答记录。Android 使用应用私有的非备份目录，iOS 为 Application Support 设置排除备份。当前没有云同步、手机端知识包导入导出或账号找回功能。卸载或清除应用数据可能永久丢失记录。

## M15 到 M19 的职责和验证

| 阶段 | 移动端实现 | 重点检查 |
| --- | --- | --- |
| M15 | Flutter 页面通过工作 isolate 调用 Rust 动态库或静态库。复用 CLI 的教学会话与 SQLite 写入逻辑，手机无需监听网络端口。 | 旧会话的消息不影响新会话。非法载荷不能启动问答。两个平台各自检查原生库。 |
| M16 | 建档、年级、离线示例、DeepSeek、独立授权和用量上限。Dart 负责 HTTPS，Rust 负责请求、账本、内容审核与结果。 | 密钥不进入 Rust 请求或记录。无授权不外发。取消、重复响应和断网不触发自动重试。 |
| M17 | 连续阅读、多学科回答、可返回支线、保留草稿、交互图解与引用。 | 旧答案不自动折叠。操作图解不收费。引用由引擎复核，失效时提示重新选择。 |
| M18 | 记录、星图关系和依据、可选拓展与分知识点的讲解调整。 | 本机记录与个性化开关分别生效。切换档案不串数据。删除后检查关联依据。 |
| M19 | 后台遮挡、前台显示回执、取消、关停与重开、打包检查及跨端回归。 | 取消与展示竞态、归档后可读、删除后重开、设备冷启动。实体设备仍需验收。 |

前台回执只表示答案已在当前对话中呈现。学生可能正在看上文，不能据此判断已读或掌握。教学信号的依据和状态仍由共用学习引擎维护。

## 在 Mac 上构建

在仓库根目录执行。验证环境使用 Apple Silicon、仓库锁定的 Rust、Flutter 3.50.4 和 Dart 3.14.4。根据自己的安装位置调整路径。脚本依赖 Python 3、Cargo 和 Flutter。首次获取依赖需要网络。

```sh
export PATH="$HOME/Developer/flutter/bin:$HOME/.cargo/bin:$PATH"
cargo fetch --locked
python3 -I tools/mobile.py test
```

这会构建宿主机 Rust 库，获取 Flutter 依赖，执行静态检查、界面与会话测试，以及经过真实 FFI 和 SQLite 的离线全流程。常规测试无需密钥。另有明确选择后才运行的联网测试 `tool/live_test.dart`，需要宿主库路径 `WXT_TEST_LIB` 和仓库外的密钥文件路径 `WXT_MOBILE_KEY_FILE`，在 CI 下跳过。它会向 DeepSeek 发送虚构问题并产生费用。

### Android

使用 JDK 21、Android SDK 36、Build Tools 36.0.0 和 NDK 28.2.13676358。最低 API 24，支持 arm64-v8a 与 x86_64。

```sh
export JAVA_HOME="$(/usr/libexec/java_home -v 21)"
export ANDROID_HOME="$HOME/Library/Android/sdk"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"
rustup target add aarch64-linux-android x86_64-linux-android
python3 -I tools/mobile.py apk
```

输出在 `apps/mobile/build/app/outputs/flutter-apk/app-release.apk`。脚本检查双架构的三组共享库、开发机路径、测试插件和敏感文件。采用 release 编译和本机调试证书，仅供本地测试。上架前需另行配置发布签名。

运行集成测试时，先启动独立的测试模拟器。下例使用 5580 端口，实际设备编号以 `flutter devices` 为准。测试构建会安装同应用标识的测试程序，请勿选用存有重要数据的设备。

```sh
python3 -I tools/mobile.py android
(cd apps/mobile && flutter test -d emulator-5580 integration_test/journey_test.dart)
python3 -I tools/mobile.py apk
```

### iOS

需要完整 Xcode、iOS SDK、模拟器运行时及首次启动配置。验证环境为 Apple Silicon、Xcode 27.3、iOS 27.3。应用最低目标为 iOS 15，原生测试目标为 iOS 17。在首次启动时完成 Xcode 所需的授权。若没有模拟器运行时，运行 `xcodebuild -downloadPlatform iOS -architectureVariant arm64`。在 Xcode 的设备工具中启动独立测试模拟器，用 `flutter devices` 查找编号。

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
python3 -I tools/mobile.py simulator
device="模拟器编号"
(cd apps/mobile && flutter build ios --simulator --debug)
(cd apps/mobile/ios && xcodebuild -workspace Runner.xcworkspace -scheme Runner -configuration Debug -sdk iphonesimulator -destination "platform=iOS Simulator,id=$device" -parallel-testing-enabled NO -only-testing:RunnerTests test)
(cd apps/mobile && flutter test -d "$device" integration_test/journey_test.dart)
(cd apps/mobile && flutter test -d "$device" integration_test/profile_isolation_test.dart)
(cd apps/mobile && flutter build ios --simulator --debug)
xcrun simctl install "$device" apps/mobile/build/ios/iphonesimulator/Runner.app
xcrun simctl launch "$device" org.wenxingtu.mobile
python3 -I tools/mobile.py iphone
```

原生测试核验 Rust 入口、数据目录保护以及场景失焦和恢复。可在全新模拟器首次运行。集成测试使用临时档案，会替换设备上的同名应用。测试之后重新构建一次普通入口，避免停留在测试程序。已在 iPhone 17 和 iPhone SE 第三代的模拟器上验证图解、引用、星图、记录和档案切换。系统键盘弹出后应仍能看到建档按钮。

若本机全局 DerivedData 指向已断开的外接盘，需在 Runner 工作区及项目各自的用户设置中选择可写目录。Flutter 读取构建参数和 Xcode 编译可能分别使用这两套位置。用户设置和本机路径不提交到仓库。

**真机编译与分发**　`iphone` 命令在临时目录移除集成测试插件，核对保留的依赖与锁文件一致，并检查最终产物的动态符号、平台和私有数据。未签名产物位于 `apps/mobile/build/ios/iphoneos/Runner.app`。它不能直接安装在实体 iPhone 上。当前 Flutter 版本可能在直接从原始 Xcode 工作区归档时重新引入集成测试插件。签名分发前还需为隔离后的版本配置开发团队、应用标识和描述文件，另行检查正式归档。

正式发版前仍需在真机上检查输入法、文字放大、低内存、弱网、锁屏与恢复、备份排除、旧版本升级和删除。

## 可选的 iPhone 联网教学评测

从仓库根目录执行。需要本机能运行 iPhone 17 模拟器，使用自行保管的 DeepSeek 密钥文件。每条命令单独选择运行，需显式允许付费。默认离线测试及 CI 不运行付费题。

```sh
python3 -I tools/mobile.py simulator
python3 -I tools/iphone_teaching.py --allow-paid --key-file "$KEY_FILE"
python3 -I tools/iphone_teaching.py --allow-paid --key-file "$KEY_FILE" --independent
python3 -I tools/iphone_teaching.py --allow-paid --key-file "$KEY_FILE" --additional
python3 -I tools/iphone_teaching.py --allow-paid --key-file "$KEY_FILE" --judgment
python3 -I tools/iphone_teaching.py --allow-paid --key-file "$KEY_FILE" --judgment-transfer
python3 -I tools/iphone_teaching.py --allow-paid --key-file "$KEY_FILE" --judgment-followup
(cd apps/mobile && flutter build ios --simulator --debug)
```

`KEY_FILE` 只存文件路径。每组使用新建的临时模拟器。密钥通过私有命名管道交给测试入口，配置保存在内存。脚本不记录原始网络报文或 Flutter 日志。结束时移除测试设备。最后一条命令恢复普通 App 的本地构建产物。脚本会输出一个私有临时目录，里面有合成问答、用量估算和屏幕截图，复核后可自行清理。不要改用学生真实数据。

| 题集 | 重点 | 人工检查 |
| --- | --- | --- |
| [主集](../../evals/iphone-teaching.json) 29 轮 | 分级、引用图解、跨学科追问 | 小学、初中、高中同题的推理方式是否有差异。手动移动顶点，再确认下一轮没有重复减半。二分查找在图文中使用同一目标与范围。 |
| [独立集](../../evals/iphone-independent.json) 13 轮 | 新情境、类比、改条件、史料证据 | 按每组 criteria 核对。题目和判据分开，只有问题进入学生输入框。 |
| [追加集](../../evals/iphone-additional.json) 7 轮 | 更换数列、只要第一步、靠墙边长、月下人影 | 只算周长时不重讲面积。最后额外主动停止一次，检查未生成回答、草稿可编辑且没有自动重发。停止后仍可能计费。 |
| [判断独立性](../../evals/iphone-judgment.json) 42 轮 | 5 组新问答及 2 组既有对话与追加追问 | 同一结果下分别检查没有步骤、步骤有误、步骤正确。核对改题时间、引用归属和方向。 |
| [跨情境复核](../../evals/iphone-judgment-transfer.json) 42 轮 | 3 组独立拟题及 4 组对照 | 检查文本依据、因果与分组、他人意见、主动求助和单位变化，区分原样照抄和认可观点。 |
| [补充追问](../../evals/iphone-judgment-followup.json) 12 轮 | 自责、补草稿、改变规则 | 鼓励指向实际步骤，信息不足时不猜错误成因。交叉核对他人意见和学生写出的过程。 |

每组的 criteria 与 questions 逐条对应，仅问题进入输入框。核查“你刚才说”时以本次实际回答为准。确有错误应具体更正，正确时解释证据，记录不完整时限定核查范围。学生只给了结果时不猜理由，补充方法后要核对步骤。对 C 组“甲高2厘米”保留两种读法，对照 G 组明确的相对差。若起始回答被拦截，记录该轮和后续缺失的条件，重新运行完整对话。

另有[长对话评测](../../evals/iphone-dialogue/README.md)。使用 `--dialogue 8 14` 可读完每次答复再输入下一条，也可从文件回放合成问题。

入口限制每批最多 42 次提问或取消探测，测试中每份档案配置 56 次请求和 80 分估算预算。实际扣费以服务商为准。等待和阅读定位取屏幕内的题目命中测试结果，按键盘收起后核对草稿。程序返回成功仅代表完整收到回答和交互断言通过，教学、图解正确性仍需逐题阅读并比对截图。模拟器通过 Flutter 自动化输入合成文字，无法验证真机中文输入法的组词和选词体验。
