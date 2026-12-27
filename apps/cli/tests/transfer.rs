//! Two isolated data directories and one private transfer directory per test.
//! No child can make paid requests, including while handling malformed inputs.
use std::{fs, path::Path, process::Stdio, time::Duration};
use tempfile::tempdir;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

const FIRST: &str = "星图  小禾.wxt.json";
const EXPORTED: &str = "已导出本机明文知识包";
const IMPORTED: &str = "已导入 · 新增";
const EMPTY: &str = "这个档案还没有保存的记录";
const LIMIT: Duration = Duration::from_secs(25);

fn launch(root: &Path, db: &str, local: bool) -> Child {
    Command::new(env!("CARGO_BIN_EXE_wenxingtu"))
        .arg("chat")
        .arg(if local { "--local" } else { "--offline" })
        .arg("--data-dir")
        .arg(root.join(db))
        .current_dir(root)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("TMPDIR", root)
        .env("TEMP", root)
        .env("TMP", root)
        .env_remove("DEEPSEEK_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap()
}

async fn chat(root: &Path, db: &str, local: bool, script: &str) -> String {
    let mut child = launch(root, db, local);
    let output = timeout(LIMIT, async {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(script.as_bytes()).await.unwrap();
        drop(stdin);
        child.wait_with_output().await.unwrap()
    })
    .await
    .expect("transfer command did not exit");
    let text = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
    assert!(output.status.success(), "{text}");
    text
}

async fn seed(root: &Path) {
    let text = chat(
        root,
        "source",
        false,
        &format!(
            concat!(
                "/profile add 小禾 6\n/settings brief\n",
                "PrivateBefore 月光能照出影子吗？\n/memory on\n",
                "AllowedTurn 浮力与重力有什么联系？\n/private\nPrivateAfter 为什么有月相？\n",
                "／ｅｘｐｏｒｔ {}\n／ｅｘｐｏｒｔ ｃｏｎｆｉｒｍ\n/exit\n"
            ),
            FIRST
        ),
    )
    .await;
    assert!(
        text.contains("明文 JSON") && text.contains(EXPORTED),
        "{text}"
    );
    let path = root.join(FIRST);
    assert!(!root.join("星图 小禾.wxt.json").exists());
    let bytes = fs::read_to_string(&path).unwrap();
    assert!(bytes.contains("wenxingtu.student") && bytes.contains("AllowedTurn"));
    assert!(text.contains("快照时间") && bytes.contains("exported_at"));
    for absent in [
        "PrivateBefore",
        "PrivateAfter",
        "model_attempts",
        "budget_fen",
        "credential",
    ] {
        assert!(!bytes.contains(absent));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
    }
}

#[tokio::test]
async fn export_restore_and_repeat_preserve_privacy_profile_evidence_and_billing_boundaries() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed(root).await;
    let text=chat(root,"target",false,&format!(
        "/import \"{FIRST}\"\n/import confirm\n/settings\n/memory\n/history\n/map rebuild\n/usage\n/branches\n/exit\n"
    )).await;
    assert!(
        text.contains("导入预览") && text.contains("新建档案") && text.contains("已导入 · 新增 1"),
        "{text}"
    );
    assert!(text.contains("小禾 · 6 年级") && text.contains("简答 ·"));
    assert!(text.contains("当前临时模式 · 已保存 1 条"));
    assert!(text.contains("AllowedTurn") && text.contains("[buoyancy]"));
    assert!(text.contains("本档案已确认 0 次") && text.contains("当前上下文 0 轮"));
    let repeat=chat(root,"target",false,&format!(
        "/settings normal\n/memory on\n/import {FIRST}\n/import confirm\n/memory\n/settings\n/resume 1\n/branches\n/usage\n/exit\n"
    )).await;
    assert!(
        repeat.contains("已导入 · 新增 0 · 更新 0 · 删除 0"),
        "{repeat}"
    );
    assert!(repeat.contains("当前临时模式 · 已保存 1 条"));
    assert!(repeat.split_once(IMPORTED).unwrap().1.contains("常规 ·"));
    assert!(repeat.contains("已恢复至 #1") && repeat.contains("本档案已确认 0 次"));
}

#[tokio::test]
async fn newer_corrections_and_deletions_win_over_old_packages() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed(root).await;
    let updated = chat(
        root,
        "source",
        false,
        concat!(
            "/memory correct 1 NewExplanation 想了解密度。\n",
            "/export revised.wxt.json\n/export confirm\n",
            "/forget 1\n/forget 1 confirm\n/export removed.wxt.json\n/export confirm\n/exit\n"
        ),
    )
    .await;
    assert_eq!(updated.matches(EXPORTED).count(), 2, "{updated}");
    let tombstone = fs::read_to_string(root.join("removed.wxt.json")).unwrap();
    assert!(!tombstone.contains("AllowedTurn") && !tombstone.contains("NewExplanation"));
    let out = chat(
        root,
        "other",
        false,
        &format!(
            concat!(
                "/import {}\n/import confirm\n/import revised.wxt.json\n/import confirm\n",
                "/import {}\n/import confirm\n/history\n/map rebuild\n/exit\n"
            ),
            FIRST, FIRST
        ),
    )
    .await;
    assert!(
        out.contains("更新 1") && out.contains("NewExplanation") && !out.contains("AllowedTurn"),
        "{out}"
    );
    let gone = chat(
        root,
        "other",
        false,
        &format!(
            concat!(
                "/import removed.wxt.json\n/import confirm\n/import {}\n/import confirm\n",
                "/history\n/map rebuild\n/exit\n"
            ),
            FIRST
        ),
    )
    .await;
    assert!(gone.contains("删除 1") && gone.contains(EMPTY), "{gone}");
    assert!(!gone.contains("[density]") && !gone.contains("NewExplanation"));
    let again = chat(
        root,
        "other",
        false,
        &format!("/import new {FIRST}\n/import confirm\n/history\n/exit\n"),
    )
    .await;
    assert!(
        !again.contains(IMPORTED) && again.contains(EMPTY),
        "{again}"
    );
}

#[tokio::test]
async fn same_nickname_is_not_an_identity_and_new_as_cannot_erase_existing_students() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed(root).await;
    let out = chat(
        root,
        "target",
        false,
        &format!(
            concat!(
                "/profile add 小禾 9\n/memory on\nMyOwnQuestion 分母为什么不为零？\n",
                "/import {}\n/import confirm\n/import new {}\n/import confirm\n/history\n",
                "/import as 小宇 {}\n/import confirm\n/history\n/profile\n/exit\n"
            ),
            FIRST, FIRST, FIRST
        ),
    )
    .await;
    assert_eq!(out.matches(IMPORTED).count(), 1, "{out}");
    let (older, imported) = out.split_once(IMPORTED).unwrap();
    assert!(older.contains("MyOwnQuestion") && !older.contains("AllowedTurn"));
    assert!(
        imported.contains("小宇")
            && imported.contains("AllowedTurn")
            && !imported.contains("MyOwnQuestion")
    );
    assert!(out.contains("档案编号只在本机有效"));
    let number = out
        .lines()
        .find_map(|s| {
            let mut words = s.split_whitespace();
            let n = words.next()?.parse::<usize>().ok()?;
            (words.next()? == "小禾").then_some(n)
        })
        .expect("missing original profile");
    let old = chat(
        root,
        "target",
        false,
        &format!("/profile use {number}\n/history\n/exit\n"),
    )
    .await;
    assert!(old.contains("MyOwnQuestion") && !old.contains("AllowedTurn"));
}

#[tokio::test]
async fn no_implicit_confirmations_or_overwrites_and_bad_inputs_never_create_records() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed(root).await;
    let original = fs::read(root.join(FIRST)).unwrap();
    let out=chat(root,"source",false,&format!(concat!(
        "/export {}\n/export confirm\n/export not-written.json\n/history\n/export confirm\n",
        "/export other.json\n/import confirm\n/export confirm\n/export last.json\n/exit\n"
    ),FIRST)).await;
    assert!(!out.contains(EXPORTED) && out.contains("不会覆盖"));
    assert_eq!(fs::read(root.join(FIRST)).unwrap(), original);
    for name in ["not-written.json", "other.json", "last.json"] {
        assert!(!root.join(name).exists());
    }
    let mut bad = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("bad.json"))
        .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        bad.set_permissions(fs::Permissions::from_mode(0o600))
            .unwrap();
    }
    std::io::Write::write_all(&mut bad, b"{\"BadPacketMarker\":").unwrap();
    drop(bad);
    let invalid=chat(root,"other",false,&format!(
        "/import {FIRST}\n/help\n/import confirm\n/import {FIRST}\n/import bad.json\n/import confirm\n/profile\n/exit\n"
    )).await;
    assert!(!invalid.contains(IMPORTED) && !invalid.contains("BadPacketMarker"));
    let restart = chat(
        root,
        "other",
        false,
        "/import confirm\n/profile\n/history\n/exit\n",
    )
    .await;
    assert!(restart.contains("请先选择档案") && !restart.contains("AllowedTurn"));
    let file = fs::OpenOptions::new()
        .write(true)
        .open(root.join("bad.json"))
        .unwrap();
    file.set_len(32 * 1024 * 1024 + 1).unwrap();
    drop(file);
    let limit = chat(
        root,
        "source",
        false,
        "/import bad.json\n/import confirm\n/history\n/exit\n",
    )
    .await;
    assert!(limit.contains("32 MiB") && limit.contains("AllowedTurn") && !limit.contains(IMPORTED));
}

#[tokio::test]
async fn preview_binds_exact_bytes_and_export_never_replaces_a_racing_file() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed(root).await;
    for (db, start, ready, finish) in [
        (
            "target",
            format!("/import {FIRST}\n"),
            "输入 /import confirm",
            "/import confirm\n/profile\n/exit\n",
        ),
        (
            "source",
            "/export race.json\n".to_owned(),
            "请输入 /export confirm",
            "/export confirm\n/exit\n",
        ),
    ] {
        let mut child = launch(root, db, false);
        timeout(LIMIT, async {
            let mut stdin = child.stdin.take().unwrap();
            let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
            stdin.write_all(start.as_bytes()).await.unwrap();
            loop {
                let line = lines.next_line().await.unwrap().expect("missing preview");
                assert!(!line.contains("未生成预览"), "{line}");
                if line.contains(ready) {
                    break;
                }
            }
            if db == "target" {
                // A whitespace change yields equivalent JSON but different bytes.
                let mut file = fs::OpenOptions::new()
                    .append(true)
                    .open(root.join(FIRST))
                    .unwrap();
                std::io::Write::write_all(&mut file, b" ").unwrap();
            } else {
                fs::write(root.join("race.json"), b"do not replace").unwrap();
            }
            stdin.write_all(finish.as_bytes()).await.unwrap();
            drop(stdin);
            let mut refused = false;
            while let Some(line) = lines.next_line().await.unwrap() {
                assert!(
                    !line.contains(EXPORTED) && !line.contains(IMPORTED),
                    "{line}"
                );
                refused |= line.contains("已变化") || line.contains("不会覆盖");
            }
            assert!(refused && child.wait().await.unwrap().success());
        })
        .await
        .expect("interactive preview timed out");
    }
    assert_eq!(fs::read(root.join("race.json")).unwrap(), b"do not replace");
}

#[tokio::test]
async fn keyless_local_management_is_separate_from_replay() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed(root).await;
    let out=chat(root,"source",true,&format!(
        "/import {FIRST}\n/import confirm\n/profile add 小舟 7\n/export real.wxt.json\n/export confirm\n/exit\n"
    )).await;
    assert!(
        out.contains("不能混用") && !out.contains(IMPORTED) && out.contains(EXPORTED),
        "{out}"
    );
    let local = chat(
        root,
        "other",
        true,
        "/import real.wxt.json\n/import confirm\n/history\n/exit\n",
    )
    .await;
    assert!(local.contains(IMPORTED) && local.contains("小舟 · 7 年级") && local.contains(EMPTY));
    let synthetic = chat(
        root,
        "other",
        false,
        "/import real.wxt.json\n/import confirm\n/exit\n",
    )
    .await;
    assert!(synthetic.contains("不能混用") && !synthetic.contains(IMPORTED));
}

#[cfg(unix)]
#[tokio::test]
async fn unix_rejects_public_permissions_and_linked_files_and_directories() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempdir().unwrap();
    let root = dir.path();
    seed(root).await;
    symlink(root.join(FIRST), root.join("link.json")).unwrap();
    symlink(root, root.join("linked-directory")).unwrap();
    let a=chat(root,"source",false,"/export linked-directory/child.json\n/export confirm\n/import link.json\n/import confirm\n/import /dev/null\n/import confirm\n/exit\n").await;
    assert!(!root.join("child.json").exists() && !a.contains(IMPORTED));
    fs::hard_link(root.join(FIRST), root.join("hard.json")).unwrap();
    fs::copy(root.join(FIRST), root.join("public.json")).unwrap();
    fs::set_permissions(root.join("public.json"), fs::Permissions::from_mode(0o644)).unwrap();
    let b = chat(
        root,
        "other",
        false,
        "/import hard.json\n/import confirm\n/import public.json\n/import confirm\n/exit\n",
    )
    .await;
    assert!(!b.contains(IMPORTED) && b.contains("600"));
}

#[tokio::test]
async fn skipped_or_rejected_line_breaks_pending_confirmations() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for (n, gap) in [" ".to_owned(), "x".repeat(16385)].iter().enumerate() {
        let text = chat(root, &format!("case{n}"), false, &format!(
            "/profile add 小禾 6\n/memory on\n为什么有风？\n/export test.wxt.json\n{gap}\n/export confirm\n/forget all\n{gap}\n/forget all confirm\n/history\n/exit\n"
        )).await;
        assert!(
            !root.join("test.wxt.json").exists(),
            "unexpected export {n}"
        );
        assert!(
            !text.contains("已删除 1 条") && text.contains("为什么有风"),
            "{text}"
        );
    }
}
