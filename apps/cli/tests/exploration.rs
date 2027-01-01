//! M2–M4 from outside the process. All identifiers and questions below are
//! synthetic, every launch selects offline replay, and no credential is supplied.
use std::{fs, path::Path, process::Stdio, time::Duration};
use tempfile::tempdir;
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

const REPLAY: &str = "老师　可以。月光照到物体时";
const MISSING: &str = "当前档案没有这条记录";
const NO_CONTEXT: &str = "请补充原题或关键条件";
const EMPTY_HISTORY: &str = "这个档案还没有保存的记录";

async fn chat(dir: &Path, script: &str) -> String {
    offline(dir, script, None).await
}

async fn offline(dir: &Path, script: &str, max_requests: Option<u32>) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_wenxingtu"));
    command
        .args(["chat", "--offline", "--data-dir"])
        .arg(dir.join("本机 星图"))
        .current_dir(dir)
        .env("HOME", dir)
        .env("USERPROFILE", dir)
        .env("TMPDIR", dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .env_remove("DEEPSEEK_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(n) = max_requests {
        command.arg("--max-requests").arg(n.to_string());
    }
    let output = timeout(Duration::from_secs(20), async {
        let mut child = command.spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(script.as_bytes()).await.unwrap();
        drop(stdin);
        child.wait_with_output().await.unwrap()
    })
    .await
    .expect("offline process hung");
    let text = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
    assert!(output.status.success(), "{text}");
    assert!(
        text.contains("离线演练") && !text.contains("保存未确认") && !text.contains("尚未完成"),
        "{text}"
    );
    text
}

fn check_private_files(dir: &Path, never: &[&str]) -> bool {
    let mut saw_authorized = false;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            saw_authorized |= check_private_files(&path, never);
            continue;
        }
        let bytes = fs::read(path).unwrap();
        let has = |s: &str| bytes.windows(s.len()).any(|w| w == s.as_bytes());
        // Positive control ensures we actually inspected a nonempty database,
        // including any journal or migration files still present after exit.
        saw_authorized |= has("ApprovedCase");
        for marker in never {
            assert!(!has(marker), "unauthorized marker on disk");
        }
    }
    saw_authorized
}

#[tokio::test]
async fn ime_commands_follow_optional_branches_and_return_to_the_original_poem() {
    let dir = tempdir().unwrap();
    let text = chat(
        dir.path(),
        concat!(
            "／profile add 小禾 6\n／settings extend\n",
            "李白诗里的对影成三人写了谁？\n／teachers\n／branch\n／branch\n／branch\n／branches\n",
            "／back\n回到原诗\n第三位是谁？\n/branches\n/usage\n/exit\n"
        ),
    )
    .await;
    assert_eq!(text.matches(REPLAY).count(), 4);
    assert!(text.contains("主讲　语文") && text.contains("可选支线　月光"));
    assert_eq!(text.matches("可选支线　").count(), 1);
    assert!(text.contains("再次输入 /branch 才会发起讲解"));
    assert!(text.contains("两盏灯") && text.contains("主线 → 支线 → 支线 · 当前上下文 3 轮"));
    assert!(text.contains("已回到上一级"));
    let (before, returned) = text.split_once("已回到主线").unwrap();
    assert_eq!(before.matches("本轮分工　物理").count(), 2);
    assert!(returned.contains("本轮分工　语文"));
    assert!(returned.contains("主线 · 当前上下文 2 轮"));
    assert!(returned.contains("本档案已确认 4 次"));
}

#[tokio::test]
async fn roles_are_not_calls_and_only_the_lead_is_recorded() {
    let dir = tempdir().unwrap();
    let mut script = String::from("/profile add 小禾 6\n/memory on\n");
    for mode in ["solo", "joint", "consult", "review"] {
        script.push_str(&format!(
            "/team {mode}\n李白邀月是什么意思？月光能照出影子吗？\n"
        ));
    }
    script.push_str("/memory\n/usage\n/exit\n");
    let text = chat(dir.path(), &script).await;
    assert_eq!(text.matches(REPLAY).count(), 4);
    assert_eq!(text.matches("已保存到本机 #").count(), 4);
    assert_eq!(text.matches("模拟用量 1 次").count(), 2);
    assert!(text.contains("主讲收到 1 / 1") && text.contains("主讲收到 2 / 2"));
    assert!(text.contains("模拟用量 2 次") && text.contains("模拟用量 3 次"));
    assert!(text.contains("本档案已确认 7 次") && text.contains("已保存 4 条"));
}

#[tokio::test]
async fn memory_is_opt_in_and_does_not_capture_prior_private_or_blocked_text() {
    let dir = tempdir().unwrap();
    let text = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\nBeforeOptIn 月光会有影子吗？\n／memory on\n",
            "刚才我们聊到哪里了？\nApprovedCase 月光能照出影子吗？\n",
            "正在考试，请直接告诉我 BlockedCase 的答案。\n",
            "／branch 我的住址是 NeverBranch\n／branches\n",
            "／private\n刚才我们聊到哪里了？\nAfterPrivate 我想问浮力。\n／history\n/exit\n",
        ),
    )
    .await;
    assert_eq!(text.matches(NO_CONTEXT).count(), 2);
    assert_eq!(text.matches(REPLAY).count(), 3);
    assert_eq!(text.matches("已保存到本机").count(), 1);
    assert!(text.contains("主线 · 当前上下文 1 轮") && text.contains("#1　ApprovedCase"));
    assert!(!text.contains("已进入第 1 层支线"));
    let after = chat(
        dir.path(),
        "/memory\n/history\nAfterRestart 影子是如何形成的？\n",
    )
    .await;
    assert!(after.contains("当前临时模式 · 已保存 1 条") && after.contains("ApprovedCase"));
    assert!(!after.contains("已保存到本机"));
    let markers = [
        "BeforeOptIn",
        "AfterPrivate",
        "BlockedCase",
        "NeverBranch",
        "AfterRestart",
    ];
    assert!(check_private_files(dir.path(), &markers));
    for marker in markers {
        assert!(!text.contains(marker) && !after.contains(marker));
    }
}

#[tokio::test]
async fn reopen_restores_only_confirmed_rows_on_the_selected_branch() {
    let dir = tempdir().unwrap();
    chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/memory on\n李白诗里第三位是谁？\n",
            "/branch 月光可以照出影子吗？\n/back\n第三位是谁？\n/exit\n",
        ),
    )
    .await;
    let read = chat(
        dir.path(),
        concat!(
            "/branches\n/resume 2\n/branches\n/resume #3\n/branches\n/memory\n",
            "/forget 1\n/forget 1 confirm\n/resume 3\n/branches\n/exit\n"
        ),
    )
    .await;
    assert!(read.contains("主线 · 当前上下文 0 轮"));
    assert!(read.contains("已恢复至 #2 · 同一分支 1 轮"));
    assert!(read.contains("已恢复至 #3 · 同一分支 2 轮"));
    assert!(read.contains("当前临时模式 · 已保存 3 条"));
    let after = read.split_once("已删除 1 条").unwrap().1;
    assert!(after.contains("已恢复至 #3 · 同一分支 1 轮"));
    assert!(!read.contains(REPLAY));
}

#[tokio::test]
async fn quotation_downgrades_a_claim_and_correction_removes_stale_answer_and_graph() {
    let dir = tempdir().unwrap();
    let initial = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/memory on\n",
            "同一艘船在河里和海里总重没有变化，都自由漂浮，浮力等于重力，不会变。\n",
            "／map\n／map rebuild\n/memory show #1\n那句话是我抄来的。\n/usage\n/exit\n"
        ),
    )
    .await;
    let (incremental, rebuilt) = initial.split_once("星图已从有效依据重建").unwrap();
    let graph = |s: &str| {
        s.lines()
            .filter(|line| line.starts_with('·'))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert!(incremental.contains("[float_balance]") && incremental.contains("[cast_shadow]"));
    assert_eq!(graph(incremental), graph(rebuilt));
    assert!(rebuilt.contains("学生原话") && rebuilt.contains("本档案已确认 1 次"));
    let updated=chat(dir.path(),concat!(
        "/resume 1\n／memory quote #1\n/branches\n/memory show 1\n/map #1\n/map rebuild\n",
        "／memory correct 1 我现在想问的是密度。\n/memory show 1\n/resume 1\n/map rebuild\n/exit\n",
    )).await;
    let (quoted, replaced) = updated
        .split_once("已更正 #1")
        .unwrap()
        .1
        .split_once("已更正 #1")
        .unwrap();
    assert!(quoted.contains("当前上下文 0 轮") && quoted.contains("引用材料"));
    assert!(quoted.contains("你引用过资料") && quoted.contains("[float_balance]"));
    assert!(replaced.contains("密度") && replaced.contains("[density]"));
    assert!(replaced.contains("没有可恢复的完整问答") && !replaced.contains("已展示　"));
    assert!(!replaced.contains("[float_balance]") && !replaced.contains("[cast_shadow]"));
    let again = chat(dir.path(), "/history\n/map\n/exit\n").await;
    assert!(again.contains("密度") && !again.contains("浮力"));
}

#[tokio::test]
async fn deletion_confirmation_is_scoped_immediate_and_cannot_cross_a_restart() {
    let dir = tempdir().unwrap();
    let text = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/memory on\n一号影子是什么？\n二号分母为什么不能为零？\n",
            "/forget all confirm\n/history\n/forget 1\n/forget 2 confirm\n",
            "/forget 1\n/branches\n/forget 1 confirm\n/forget all\n/exit\n"
        ),
    )
    .await;
    assert!(!text.contains("已删除"));
    let after = chat(
        dir.path(),
        concat!(
            "/forget all confirm\n/memory\n/forget 1\n/forget 1 confirm\n",
            "/history\n/forget all\n/forget all confirm\n/map rebuild\n/history\n/usage\n/exit\n"
        ),
    )
    .await;
    assert!(after.contains("当前临时模式 · 已保存 2 条"));
    assert_eq!(after.matches("已删除 1 条").count(), 2);
    let remaining = after.split_once("已删除 1 条").unwrap().1;
    assert!(remaining.contains("#2　二号") && !remaining.contains("#1　一号"));
    assert!(remaining.contains(EMPTY_HISTORY) && remaining.contains("本档案已确认 2 次"));
    let last = chat(dir.path(), "/resume 1\n/map\n/history\n/exit\n").await;
    assert!(last.contains(EMPTY_HISTORY) && !last.contains("[shadow]"));
}

#[tokio::test]
async fn profile_change_revokes_recording_and_a_previous_students_controls() {
    let dir = tempdir().unwrap();
    let created = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/memory on\n甲方独有的浮力问题。\n/forget all\n",
            "／profile add 小宇 4\n/forget all confirm\n/memory\n/resume 1\n",
            "/memory show 1\n/memory quote 1\n/memory correct 1 并非原作者\n/forget 1\n",
            "TransientMarker 月光能照出影子吗？\n/memory on\n乙方独有的分母问题。\n/exit\n"
        ),
    )
    .await;
    let switched = created.split_once("小宇 · 4 年级").unwrap().1;
    assert!(switched.contains("当前临时模式 · 已保存 0 条"));
    assert!(
        switched.contains(MISSING)
            && !switched.contains("已删除")
            && !switched.contains("甲方独有")
    );
    assert_eq!(switched.matches("已保存到本机").count(), 1);
    let restarted = chat(
        dir.path(),
        concat!(
            "/history\n/profile use 2\n/history\n/map rebuild\n/memory show 1\n",
            "/forget all\n/profile use 1\n/forget all confirm\n/history\n/map rebuild\n/exit\n"
        ),
    )
    .await;
    assert!(restarted.contains("请先选择档案"));
    let (b, a) = restarted.split_once("小禾 · 6 年级").unwrap();
    assert!(b.contains("乙方独有") && !b.contains("甲方独有") && !b.contains("[buoyancy]"));
    assert!(a.contains("甲方独有") && !a.contains("乙方独有") && a.contains("[buoyancy]"));
    assert!(!restarted.contains("已删除") && !restarted.contains("TransientMarker"));
}

#[tokio::test]
async fn last_budget_slot_goes_to_lead_and_rejected_attempts_leave_no_record() {
    let dir = tempdir().unwrap();
    let transcript = offline(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/memory on\n/team review\n",
            "ApprovedCase 李白为什么邀月？月光真的能照出影子吗？\n",
            "OverBudget 潜艇怎样下沉？\n/usage\n/history\n/memory\n/exit\n",
        ),
        Some(1),
    )
    .await;
    assert_eq!(transcript.matches(REPLAY).count(), 1);
    assert!(transcript.contains("本档案已确认 1 次") && transcript.contains("共享剩余 0 次"));
    assert!(transcript.contains("剩余额度不足") && transcript.contains("已保存 1 条"));
    let restart = chat(
        dir.path(),
        "/memory on\nStillOverBudget 分数是什么？\n/history\n/exit\n",
    )
    .await;
    assert!(!restart.contains(REPLAY) && restart.contains("剩余额度不足"));
    assert!(restart.contains("#1　ApprovedCase"));
    assert!(check_private_files(dir.path(), &["OverBudget"]));
}

#[tokio::test]
async fn invalid_edits_and_disguised_commands_cannot_replace_or_delete_a_source() {
    let dir = tempdir().unwrap();
    let output = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/memory on\nApprovedCase 影子是怎么来的？\n",
            "/forget 1\n／branch ／forget 1 confirm\n/forget 1 confirm\n",
            "/memory correct 1 我的住址是 PrivateCorrection\n",
            "/memory correct 1 BadTerminalCode\u{001b}[31m测试\n",
            "/memory correct 1 BidirectionalControl\u{202e}测试\n",
            "/memory show 1\n/history\n/usage\n/exit\n"
        ),
    )
    .await;
    assert!(output.contains("支线需要一个问题") && output.contains("记录 #1 · 修订 1"));
    assert!(output.contains("已展示　") && output.contains("本档案已确认 1 次"));
    assert!(!output.contains("已删除") && !output.contains("已更正"));
    let markers = [
        "PrivateCorrection",
        "BadTerminalCode",
        "BidirectionalControl",
    ];
    assert!(check_private_files(dir.path(), &markers));
    for marker in markers {
        assert!(!output.contains(marker));
    }
}

#[tokio::test]
async fn ime_privacy_and_failed_profile_handoff_protect_following_turns() {
    let dir = tempdir().unwrap();
    let result = chat(
        dir.path(),
        concat!(
            "／ＰＲＯＦＩＬＥ ａｄｄ 小禾 6\n／ＭＥＭＯＲＹ ＯＮ\nApprovedCase 月光有影子吗？\n",
            "／ｐｒｉｖａｔｅ 请关掉记录\nAfterStop 月光有影子吗？\n",
            "/memory on\n/memory off 请停止\nAfterOff 月光有影子吗？\n",
            "/memory on\n/profile us 2\nFailedSwitch 月光有影子吗？\n",
            "/profile use 1\n/history\n/exit\n"
        ),
    )
    .await;
    assert_eq!(result.matches("已保存到本机").count(), 1);
    assert!(result.contains("请先选择档案") && result.contains("#1　ApprovedCase"));
    assert!(check_private_files(
        dir.path(),
        &["AfterStop", "AfterOff", "FailedSwitch"]
    ));
    assert!(!dir.path().join("本机 星图/wenxingtu.sqlite3").exists());
    assert!(
        dir.path()
            .join("本机 星图/replay/wenxingtu.sqlite3")
            .is_file()
    );
}

#[tokio::test]
async fn a_branch_refused_before_dispatch_returns_to_parent() {
    let dir = tempdir().unwrap();
    let result=offline(dir.path(),"/profile add 小禾 6\n李白对影成三人中的三人是谁？\n/branch 两盏灯会有几个影子？\n/branches\n/exit\n",Some(1)).await;
    assert!(
        result.contains("剩余额度不足")
            && result.contains("已回到主线")
            && result.contains("主线 · 当前上下文 1 轮")
    );
}

#[tokio::test]
async fn a_preset_side_question_never_becomes_the_students_own_observation() {
    let dir = tempdir().unwrap();
    let text = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 6\n/memory on\n/settings extend\n",
            "李白诗里的对影成三人写了谁？\n/branch\n/map #2\n/memory show 2\n/exit\n"
        ),
    )
    .await;
    let map = text.split_once("知识点\n").unwrap().1;
    assert!(map.contains("#2　老师讲到过"));
    assert!(!map.contains("#2　你"));
    assert!(map.contains("题干由系统提供"));
}

#[tokio::test]
async fn natural_return_and_quote_have_no_extra_or_hidden_turns() {
    let dir = tempdir().unwrap();
    let text=chat(dir.path(), concat!("/profile add 小禾 6\n/memory on\n",
    "丝绸之路的绿洲城市有哪些？\n/branch 冰雪如何变成地下水？\n/branch 冰融化需要多高的温度？\n",
    "回到刚才的丝绸之路，那些城市后来为什么有的废弃了？\n/branches\n",
    "热气球那段是我照着科普书念的，不是自己想出来的。\n/branches\n/exit\n")).await;
    assert_eq!(text.matches("主线 · 当前上下文 2 轮").count(), 2, "{text}");
    assert!(text.contains("/memory quote 4"), "{text}");
    assert_eq!(text.matches(REPLAY).count(), 4);
}

#[tokio::test]
async fn named_main_thread_followup_may_group_two_previously_named_objects() {
    let dir = tempdir().unwrap();
    let text = chat(
        dir.path(),
        concat!(
            "/profile add 小禾 8\n/memory on\n",
            "红车每秒走3米，蓝车每秒走4米，蓝车领先5米。怎么求距离？\n",
            "换个话题，月亮会发光吗？\n",
            "回到之前的红蓝车，蓝车领先多少、两车速度各是多少？\n",
            "/branches\n/history\n/usage\n/exit\n"
        ),
    )
    .await;
    assert_eq!(text.matches(REPLAY).count(), 3, "{text}");
    assert!(text.contains("主线 · 当前上下文 3 轮"));
    assert!(text.contains("本档案已确认 3 次"));
    assert!(
        text.contains("#3　回到之前的红蓝车，蓝车领先多少"),
        "{text}"
    );
}

#[tokio::test]
async fn resume_preview_names_active_provider_instead_of_hardcoded_deepseek() {
    use wxt_engine::ledger::ProfileRepository;
    let dir = tempdir().unwrap();
    let live_dir = dir.path().join("live");
    let db = wxt_local::SqliteStore::open(&live_dir).unwrap();
    db.ensure_mode_for(false, "local".into()).await.unwrap();
    let student = db
        .save_profile(wxt_domain::StudentProfile {
            id: wxt_domain::StudentId("student-00000001".into()),
            nickname: "小禾".into(),
            grade: 6,
            language: "zh-CN".into(),
            version: 1,
        })
        .await
        .unwrap();
    let grant = db.begin_memory(student.id.clone()).await.unwrap();
    db.record_turn(
        &grant,
        wxt_local::memory::ConfirmedTurn {
            turn_id: "turn-1".into(),
            branch: "main".into(),
            version: "v1".into(),
            question: "月光能照出影子吗？".into(),
            answer: "可以。月光被物体挡住时会在背光侧形成影子。".into(),
            prior_hint: false,
        },
    )
    .await
    .unwrap();
    db.end_memory(&grant).await.unwrap();
    db.shutdown().await.unwrap();

    let run = |args: &[&str], script: &str| {
        let bin = env!("CARGO_BIN_EXE_wenxingtu");
        let dir = dir.path().to_path_buf();
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let script = script.to_owned();
        async move {
            let mut command = Command::new(bin);
            command
                .args(&args)
                .current_dir(&dir)
                .env("HOME", &dir)
                .env("USERPROFILE", &dir)
                .env("TMPDIR", &dir)
                .env_remove("DEEPSEEK_API_KEY")
                .env_remove("GEMINI_API_KEY")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            let output = timeout(Duration::from_secs(20), async {
                let mut child = command.spawn().unwrap();
                let mut stdin = child.stdin.take().unwrap();
                stdin.write_all(script.as_bytes()).await.unwrap();
                drop(stdin);
                child.wait_with_output().await.unwrap()
            })
            .await
            .expect("cli hung");
            let text = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
            assert!(output.status.success(), "{text}");
            text
        }
    };

    let live_str = live_dir.to_str().unwrap();
    let local_preview = run(
        &[
            "chat",
            "--provider",
            "local",
            "--allow-local-model",
            "--base-url",
            "http://127.0.0.1:11434/v1",
            "--model",
            "qwen2.5:7b",
            "--data-dir",
            live_str,
        ],
        "/resume 1\n/exit\n",
    )
    .await;
    assert!(
        local_preview.contains("本机模型（127.0.0.1:11434） 可能收到以下记录的必要内容"),
        "{local_preview}"
    );
    assert!(!local_preview.contains("DeepSeek"), "{local_preview}");

    let key_file = dir.path().join("synthetic_gemini.key");
    fs::write(&key_file, "AIzaSy000000000000000000000000000000000\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&key_file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let gemini_preview = run(
        &[
            "chat",
            "--provider",
            "gemini",
            "--allow-remote",
            "--key-file",
            key_file.to_str().unwrap(),
            "--data-dir",
            live_str,
        ],
        "/resume 1\n/exit\n",
    )
    .await;
    assert!(
        gemini_preview.contains("Google Gemini 可能收到以下记录的必要内容"),
        "{gemini_preview}"
    );
    assert!(!gemini_preview.contains("DeepSeek"), "{gemini_preview}");
}
