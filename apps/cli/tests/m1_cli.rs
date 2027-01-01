//! Exercise the installed command shape with synthetic data and isolated
//! directories. No child has both a usable credential and network consent.
use std::{fs, path::Path, process::Stdio, time::Duration};
use tempfile::tempdir;
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

const SECRET: &str = "fixture-key-never-used-X2y6p";
const ANSWER: &str = "可以。月光照到物体时";
const NO_HISTORY: &str = "请补充原题或关键条件";

async fn invoke(dir: &Path, mode: &str, args: &[&str], input: &str, exit: i32) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_wenxingtu"));
    command
        .arg(mode)
        .arg("--data-dir")
        .arg(dir.join("本地 数据"))
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .env("USERPROFILE", dir)
        .env("DEEPSEEK_API_KEY", SECRET)
        .env_remove("OPENAI_API_KEY")
        .env("TMPDIR", dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let out = timeout(Duration::from_secs(15), async {
        let mut child = command.spawn().unwrap();
        let mut pipe = child.stdin.take().unwrap();
        if !input.is_empty() {
            pipe.write_all(input.as_bytes()).await.unwrap();
        }
        drop(pipe);
        child.wait_with_output().await.unwrap()
    })
    .await
    .expect("CLI did not terminate after input closed");
    let text = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert!(!text.contains(SECRET), "raw option or credential leaked");
    assert_eq!(out.status.code(), Some(exit));
    text
}

async fn chat(dir: &Path, input: &str) -> String {
    invoke(dir, "chat", &["--offline"], input, 0).await
}

#[tokio::test]
async fn profile_switch_resets_referents_and_keeps_individual_preferences() {
    let dir = tempdir().unwrap();
    let out = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/settings brief\n/settings extend\n月光会有影子吗？\n",
            "/profile add 小宇 4 en\n刚才我们聊到哪里了？\n/settings\n/usage\n",
            "/profile use 1\n那为什么？\n/settings\n/usage\n/exit\n"
        ),
    )
    .await;
    assert_eq!(out.matches(ANSWER).count(), 1);
    assert_eq!(out.matches(NO_HISTORY).count(), 2);
    let (_, second) = out.split_once("小宇 · 4 年级 · en").unwrap();
    let (second, first) = second.split_once("小禾 · 6 年级").unwrap();
    assert!(second.contains("常规 · 只答当前问题"));
    assert!(second.contains("本档案已确认 0 次"));
    assert!(first.contains("简答 · 允许可选拓展"));
    assert!(first.contains("本档案已确认 1 次"));
    let after = chat(
        dir.path(),
        "哪位学生？\n/profile use 2\n/settings\n/profile use 1\n/settings\n/exit\n",
    )
    .await;
    assert!(after.contains("请先选择档案"));
    assert!(after.contains("常规 · 只答当前问题"));
    assert!(after.contains("简答 · 允许可选拓展"));
    assert!(!after.contains(ANSWER));
}

#[tokio::test]
async fn ime_commands_stay_local_and_clear_the_previous_context() {
    let dir = tempdir().unwrap();
    let out = chat(
        dir.path(),
        concat!(
            "／profile add 小禾 6\n月光有影子吗？\n",
            "　／profile add 小宇 4\n刚才我们聊到哪里了？\n",
            "／unrecognised\n／usage\n／exit\n"
        ),
    )
    .await;
    assert_eq!(out.matches(ANSWER).count(), 1);
    assert!(out.contains("小宇 · 4 年级") && out.contains(NO_HISTORY));
    assert!(out.contains("本档案已确认 0 次") && out.contains("未识别的命令"));
    assert!(out.contains("模拟用量") && !out.contains("按高峰价"));
}

#[tokio::test]
async fn failed_switch_revokes_the_old_student_until_explicit_reselection() {
    let dir = tempdir().unwrap();
    let out = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n月光会有影子吗？\n",
            "/profile use 9\n天空为什么是蓝色的？\n",
            "/profile use 1\n刚才我们聊到哪里了？\n/usage\n/exit\n"
        ),
    )
    .await;
    assert_eq!(out.matches(ANSWER).count(), 1);
    assert!(out.contains("请先选择档案"));
    assert!(out.contains(NO_HISTORY));
    assert!(out.contains("本档案已确认 1 次"));
}

#[tokio::test]
async fn restart_restores_explicit_settings_and_usage_only() {
    let dir = tempdir().unwrap();
    // EOF without /exit or a final newline must also flush and close SQLite.
    let out = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/profile grade 7\n/settings brief\n",
            "月光会有影子吗？\n换个比方，只说两句。"
        ),
    )
    .await;
    assert_eq!(out.matches(ANSWER).count(), 2);
    let restarted = chat(
        dir.path(),
        "/settings\n刚才我们聊到哪里了？\n/usage\n/exit\n",
    )
    .await;
    assert!(restarted.contains("小禾 · 7 年级"));
    assert!(restarted.contains("简答 · 只答当前问题"));
    assert!(restarted.contains(NO_HISTORY));
    assert!(restarted.contains("本档案已确认 2 次"));
    assert!(!restarted.contains(ANSWER));
}

#[tokio::test]
async fn new_and_clear_revoke_context_without_erasing_usage() {
    let dir = tempdir().unwrap();
    let out = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n月光能照出影子吗？\n/clear\n再讲一遍。\n",
            "月相是怎么回事？\n/new\n那为什么？\n/retry\n/usage\n/exit\n"
        ),
    )
    .await;
    assert_eq!(out.matches(ANSWER).count(), 2);
    assert_eq!(out.matches(NO_HISTORY).count(), 2);
    assert!(out.contains("没有可重试的请求"));
    assert!(out.contains("本档案已确认 2 次"));
}

#[tokio::test]
async fn one_request_budget_is_shared_across_students_and_restarts() {
    let dir = tempdir().unwrap();
    let args = ["--offline", "--max-requests", "1"];
    let out = invoke(
        dir.path(),
        "chat",
        &args,
        concat!(
            "/profile add 小禾 6\n月光能照出影子吗？\n",
            "/profile add 小乐 5\n天空为什么是蓝色的？\n/usage\n/exit\n"
        ),
        0,
    )
    .await;
    assert_eq!(out.matches(ANSWER).count(), 1);
    assert!(out.contains("剩余额度不足") && out.contains("共享剩余 0 次"));
    assert!(out.contains("本档案已确认 0 次"));
    // Omit --max-requests. Restarting cannot silently raise the previous limit.
    let out = chat(
        dir.path(),
        "/profile use 1\n太阳为什么会发光？\n/usage\n/exit\n",
    )
    .await;
    assert!(out.contains("共享剩余 0 次"));
    assert!(out.contains("剩余额度不足") && out.contains("本档案已确认 1 次"));
    assert!(!out.contains(ANSWER));
}

#[tokio::test]
async fn sensitive_input_and_local_replies_never_reach_a_call_or_storage() {
    let dir = tempdir().unwrap();
    let marker = "synthetic-private-address-x5u8";
    let input = format!(
        "/profile add 小禾 6\n我的住址是{marker}\n我正在考试，禁止外援，请告诉我答案。\n我想休息。\n/{SECRET}\n/usage\n/exit\n"
    );
    let out = chat(dir.path(), &input).await;
    assert!(!out.contains(marker) && !out.contains(ANSWER));
    assert!(out.contains("隐私") && out.contains("考后") && out.contains("先停"));
    assert!(out.contains("本档案已确认 0 次"));
    assert!(out.contains("待核对 0 次") && out.contains("预留 0 次"));
    let mut saw_profile = false;
    for item in fs::read_dir(dir.path().join("本地 数据").join("replay")).unwrap() {
        let bytes = fs::read(item.unwrap().path()).unwrap();
        let found = |s: &str| bytes.windows(s.len()).any(|w| w == s.as_bytes());
        assert!(!found(marker) && !found(SECRET) && !found("我正在考试"));
        saw_profile |= found("小禾");
    }
    assert!(saw_profile);
}

#[tokio::test]
async fn no_consent_or_malformed_options_fail_before_bootstrap_without_echoing_values() {
    let dir = tempdir().unwrap();
    for mode in ["chat", "check"] {
        let out = invoke(dir.path(), mode, &["--key-file", SECRET], "", 2).await;
        assert!(out.contains("尚未允许"));
        let out = invoke(dir.path(), mode, &["--allow-deepseek"], "", 2).await;
        assert!(out.contains("尚未选择凭据来源"));
    }
    for args in [
        vec!["--offline", SECRET],
        vec!["--offline", "--key-file", SECRET],
        vec!["--offline", "--allow-deepseek"],
        vec!["--offline", "--model", SECRET],
        vec!["--offline", "--budget-fen", "0"],
        vec!["--offline", "--max-requests", "0"],
    ] {
        invoke(dir.path(), "chat", &args, "", 2).await;
    }
    assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
}

#[tokio::test]
async fn unavailable_roles_and_model_sources_are_not_aliases_for_full_or_cloud_access() {
    let dir = tempdir().unwrap();
    for mode in ["chat", "web"] {
        for args in [
            vec!["--parent"],
            vec!["--local", "--parent"],
            vec!["--local", "--allow-deepseek"],
            vec!["--local", "--model", "flash"],
            vec!["--model", "ollama"],
            vec!["--offline", "--model", "other"],
            vec!["--provider", "openai", "--key-file", SECRET, "--allow-deepseek"],
            vec!["--provider", "anthropic", "--key-file", SECRET],
            vec!["--provider", "gemini", "--base-url", "https://example.com", "--key-file", SECRET, "--allow-remote"],
            vec!["--provider", "openai-compat", "--base-url", "http://example.com/v1", "--model", "m", "--key-file", SECRET, "--allow-remote"],
            vec!["--provider", "ollama", "--model", "qwen2.5:7b"],
            vec!["--provider", "ollama", "--model", "qwen2.5:7b", "--allow-remote"],
            vec!["--provider", "ollama", "--base-url", "http://192.168.1.9:11434/v1", "--model", "qwen2.5:7b", "--allow-local-model"],
        ] {
            invoke(dir.path(), mode, &args, "", 2).await;
        }
    }
    assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
}

#[tokio::test]
async fn local_loopback_provider_starts_without_api_key_and_shows_local_notice() {
    let dir = tempdir().unwrap();
    let out = invoke(
        dir.path(),
        "chat",
        &[
            "--provider",
            "ollama",
            "--model",
            "qwen2.5:7b",
            "--allow-local-model",
        ],
        "/profile add 小禾 6\n/model\n/usage\n/exit\n",
        0,
    )
    .await;
    assert!(out.contains("本机模型（127.0.0.1:11434）· qwen2.5:7b"));
    assert!(out.contains("不向外部云端发送数据"));
    assert!(out.contains("本机免费"));
}
