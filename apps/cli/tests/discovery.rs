//! End-to-end student controls. Replay is an intentionally unrelated answer,
//! so a candidate must be based on student expressions, never teacher text.
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::tempdir;

fn run(dir: &Path, mode: &str, input: &str) -> String {
    let mut proc = Command::new(env!("CARGO_BIN_EXE_wenxingtu"))
        .args(["chat", mode, "--data-dir"])
        .arg(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = proc.wait_with_output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    String::from_utf8(output.stdout).unwrap()
}

const SEED: &str = "/profile add 小禾 6\n/memory on\n我认为浮力不变，因为船的总重量没变，漂浮时浮力等于重力。\n/new\n密度就是单位体积的质量。\n";
const SHIP: &str = "船身上的水线是用来做什么的？";
const INVITE: &str = "星图发现　同一艘船";

#[test]
fn invitation_after_waterline_not_salt_and_explicit_branch_return() {
    let dir = tempdir().unwrap();
    let chat = |s: &str| run(dir.path(), "--offline", s);
    let initial = chat(&format!(
        "{SEED}/settings extend\n海水里的盐来自哪里？\n/exit\n"
    ));
    assert!(!initial.contains(INVITE));
    let result = chat(&format!(
        "/memory on\n{SHIP}\n/discover open\n/back\n/branches\n/usage\n/exit\n"
    ));
    assert_eq!(result.matches(INVITE).count(), 1, "{result}");
    assert!(result.contains("#1、#2"));
    assert!(result.contains("已回到主线") && result.contains("当前上下文 1 轮"));
    assert!(result.contains("本档案已确认 5 次"));
    assert!(!result.contains("可选支线"));
    assert!(!chat(&format!("/memory on\n{SHIP}\n")).contains(INVITE));
}

#[test]
fn manual_skip_reset_off_reboot_and_student_separation() {
    let dir = tempdir().unwrap();
    let chat = |s: &str| run(dir.path(), "--offline", s);
    let first = chat(&format!(
        "{SEED}/discover\n/discover skip\n/discover\n/usage\n"
    ));
    assert_eq!(first.matches(INVITE).count(), 1);
    assert!(first.contains("本档案已确认 2 次"));
    assert!(!chat("/discover\n").contains(INVITE));
    assert!(!chat("/discover reset\n/discover off\n").contains(INVITE));
    assert!(!chat("/discover\n").contains(INVITE));
    assert!(chat("/discover on\n/discover\n").contains(INVITE));
    assert!(!chat("/profile add 小安 7\n/discover\n/discover open\n").contains(INVITE));
    assert!(chat("/profile use 1\n/discover\n").contains(INVITE));
}

#[test]
fn stale_after_delete_and_correction_and_private_no_automatic_lookback() {
    for change in [
        "/forget 2\n/forget 2 confirm",
        "/memory quote 2",
        "/memory correct 2 我还不懂。",
    ] {
        let dir = tempdir().unwrap();
        let chat = |s: &str| run(dir.path(), "--offline", s);
        chat(&format!("{SEED}/settings extend\n"));
        assert!(!chat(&format!("{SHIP}\n")).contains(INVITE));
        let after = chat(&format!(
            "/discover\n{change}\n/discover open\n/map rebuild\n/discover\n/usage\n"
        ));
        assert_eq!(after.matches(INVITE).count(), 1, "{after}");
        assert!(!after.contains("老师　"));
        assert!(after.contains("本档案已确认 3 次"));
    }
}

#[test]
fn opt_in_and_timing_no_unoffered_branch() {
    let dir = tempdir().unwrap();
    let result = run(
        dir.path(),
        "--offline",
        &format!(
            "{SEED}{SHIP}\n/settings extend\n/settings brief\n{SHIP}\n/settings normal\n我想自己推理船的浮力，只要一句提示。\n/branch\n/usage\n"
        ),
    );
    assert!(!result.contains(INVITE) && !result.contains("可选支线"));
    assert!(result.contains("本档案已确认 5 次"));
}

#[test]
fn management_mode_cannot_issue_or_simulate_charges() {
    let dir = tempdir().unwrap();
    let result = run(
        dir.path(),
        "--local",
        "/profile add 小环 6\n/memory on\n/model use pro\n/discover open\n月光能照出影子吗？\n/branch 月相？\n/retry\n/usage\n/history\n",
    );
    assert!(result.contains("本档案已确认 0 次"));
    assert!(result.contains("没有保存的记录"));
    assert!(!result.contains("老师　") && !result.contains("已开启本机明文记录"));
    for option in ["--allow-deepseek", "--offline", "--keychain"] {
        let status = Command::new(env!("CARGO_BIN_EXE_wenxingtu"))
            .args(["chat", "--local", option])
            .output()
            .unwrap()
            .status;
        assert!(!status.success());
    }
}

#[test]
fn changing_the_base_directory_cannot_relabel_a_replay() {
    let dir = tempdir().unwrap();
    run(dir.path(), "--offline", SEED);
    let output = Command::new(env!("CARGO_BIN_EXE_wenxingtu"))
        .args(["chat", "--local", "--data-dir"])
        .arg(dir.path().join("replay"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("用途不匹配")
    );
    assert!(!String::from_utf8(output.stdout).unwrap().contains("小禾"));
    assert!(run(dir.path(), "--offline", "/history\n").contains("密度就是"));
}
