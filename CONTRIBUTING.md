# 参与问星图开发

请使用虚构学生、合成问题与离线模型重现问题。公开测试、构建日志和问题报告中都不要包含学生个人信息、密钥或真实服务的完整响应。

## 本地检查

安装 Rust stable、rustfmt、Clippy 与目标平台 C 编译工具。macOS 使用 Command Line Tools，Windows 使用 MSVC 工具，Linux 使用系统 C 构建工具。先获取依赖，再断网复测。

```sh
cargo fetch --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --frozen -- -D warnings
cargo build --workspace --frozen
cargo test --workspace --all-targets --frozen --no-fail-fast
cargo test --workspace --doc --frozen
cargo doc --workspace --no-deps --frozen
cargo run --frozen -p wxt-cli -- demo
cargo run --frozen -p wxt-cli -- demo cancel
python3 -I evals/browser.py
python3 -I evals/independent.py
python3 -I tools/release.py
python3 -I evals/exchange.py self-test
```

`--frozen` 同时要求不更新依赖锁和不访问 Cargo 网络源。它不限制程序自身的网络行为。CI 只使用合成样例和离线适配器，禁止传入密钥。真实服务检查、费用口径和剩余验收项见 [M1 验收记录](docs/development/M1.md)。只调试内核时运行 `cargo test --frozen -p wxt-domain -p wxt-engine`。

浏览器回归只在回环地址启动隔离服务，默认不访问模型。新增知识联系前请阅读[资料与使用边界](docs/development/knowledge-v2.md)。涉及规则调整时保留第一次未命中的情况和输入输出的独立分母。新增误判报告用自写的合成例子，不贴真实学生原话。

### 可选的网页交互回归

修改 Web UI 时，可在已配备 Node.js、可由 Node 加载的 `playwright-core` 和 Chromium 的开发环境中运行下列检查。使用系统 Chrome 时，将环境变量 `CHROME` 指向浏览器可执行文件。脚本不会下载浏览器或安装依赖。

```sh
cargo build --frozen -p wxt-cli
node evals/web_ui.js
```

脚本启动独立的离线回放进程和临时浏览器，验证连续阅读、支线、草稿、焦点、窄屏和第 21 轮的显示。长回答、延迟送达与空支线通过测试页面里的合成响应模拟。协议层的回执、取消和档案隔离另由 `python3 -I evals/browser.py` 检查。

## 变更要求

1. 对并发故障，先写出触发顺序，使用暂停点、虚拟时钟和确定标识。断言旧正文无法领取、各次用量归属、最后状态与任务数量。
2. 对存储变更，在真实临时目录复现。新建顺序迁移，保留已发布脚本。覆盖丢失回执、重复投递、不同内容冲突、进程异常退出和再次打开。测试只操作自己的临时目录。
3. 对教学变更，同时更新版本化资源、合成场景与评判标准。明确哪些检查自动执行，哪些要在 M1 以后的人工盲评中验证。
4. 对依赖变更，说明引入理由、跨平台影响和替代方案。不要随意引入大型依赖。保持适配器依赖内核，避免把提供商 SDK、终端或 SQL 类型带入领域层。
5. 在评审说明中列出实测平台、Rust 与 SQLite 版本、复现命令、失败风险和仍未覆盖的情况。区分交叉编译检查和目标系统原生测试。

项目目标是公益、免费和开源。采用 [MIT 许可证](LICENSE)。所有 Cargo 成员关闭包发布。

## 多学科、记忆与星图的专项复验

在本机用离线测试重放下列路径。新增场景应同时覆盖正确命中、沉默或退出、拒绝与撤回。每次调整提取行为都要考虑旧证据重建和版本兼容。

```sh
cargo test --frozen -p wxt-engine --test m2_teachers -- --nocapture
cargo test --frozen -p wxt-engine --test panel
cargo test --frozen -p wxt-cli --test exploration
cargo test --frozen -p wxt-local --test memory
cargo test --frozen -p wxt-learning -- --nocapture
```

真实模型实验方法及限制见 [M2～M4 验证记录](docs/development/M2-M4.md)。真实服务、真实密钥、个人学习记录和账本都不得出现在公开 CI 中。

## 发布前独立评测

每次重要版本和公开标签发布都要经过[独立评测流程](docs/RELEASE.md)。已入库的独立回归在日常 CI 运行。另请未参与对应功能实现的评测者用新题复核候选版本，在修复后复测，并为当前源码留下不含个人资料的评测记录。不要把开发者自测填作独立评审。报告隐私相关问题前请看[私密报告说明](SECURITY.md)。

## 本机交付检查

```sh
python3 -I evals/exchange.py self-test
python3 -I tools/bundle.py
python3 -I evals/large.py
```

交换检查只生成临时合成包。三平台构建与六个互导方向由 [CI](.github/workflows/ci.yml) 承担。打包脚本仅使用本机目标、锁定依赖和文件白名单，第三方许可缺失时停止，产物在 `target/dist`。不会上传或签名。大包回归验证合并后的限制。使用 Python 3.9 及以上版本，无额外 pip 依赖。

[实测说明](docs/development/M5-M6.md)区分离线回归、真实模型调用和独立教学评审。请勿将付费测试加入默认 CI。发现隐私或授权问题时只提供不含真实资料的最小复现，不在公开讨论中附上数据文件。
