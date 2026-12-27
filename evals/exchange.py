"""Offline portability check using only freshly generated synthetic profiles.

After cargo build --frozen -p wxt-cli, run python3 -I evals/exchange.py self-test.
CI uses create to emit two files and consume to test both foreign platforms.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "target" / "debug" / ("wenxingtu.exe" if os.name == "nt" else "wenxingtu")
# Match GitHub runner.os so image labels and CPU choices can change independently.
PLATFORMS = {
    "linux": ("Linux", "演练小林"),
    "darwin": ("macOS", "演练小安"),
    "win32": ("Windows", "演练小舟"),
}
HERE = PLATFORMS[sys.platform][0]
NAMES = dict(PLATFORMS.values())
BEFORE = "initial.wxt.json"
AFTER = "revised.wxt.json"
Q1 = "为什么古诗里的明月常常象征思乡？"
Q2 = "月光也能照出影子吗？"
Q3 = "同一艘船总重不变，自由漂浮时浮力等于重力。"
CORRECTION = "我想问的是密度。"
REPLAY = "可以。月光照到物体时，背后有些地方接收到的光较少，就会出现影子。"


def require(ok, check):
    if not ok:
        raise RuntimeError(check)


def session(home, commands):
    # No inherited profile, credentials, network consent or provider override.
    env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
    env.update({k: str(home) for k in ("HOME", "USERPROFILE", "TMPDIR", "TMP", "TEMP")})
    result = subprocess.run(
        [str(CLI), "chat", "--offline", "--data-dir", str(home / "临时 数据")],
        cwd=home, env=env, encoding="utf-8", input="\n".join([*commands, "/exit", ""]),
        capture_output=True, timeout=45, check=True,
    )
    require("离线演练" in result.stdout and not result.stderr, "offline launch")
    return result.stdout


def load(path, platform, revised):
    require(not path.is_symlink() and path.is_file(), "expected a regular archive")
    require(0 < path.stat().st_size <= 128 * 1024, "unexpected synthetic archive size")
    raw = path.read_bytes()
    packet = json.loads(raw)
    # Never publish a database, CLI log, personal archive or arbitrary source text.
    require(set(packet) == {
        "format", "version", "generator", "exported_at", "extractor_version",
        "catalog_version", "projector_version", "replay", "student", "preferences",
        "discovery", "branches", "records", "knowledge", "deletions",
    }, "unexpected packet fields")
    require(packet["format"] == "wenxingtu.student" and packet["version"] == 1
            and packet["replay"] is True, "replay archive required")
    uid = packet["student"]["uid"]
    require(re.fullmatch("[0-9a-f]{32}", uid), "student uid")
    require(packet["student"] == {
        "uid": uid, "nickname": NAMES[platform], "grade": 6, "language": "zh-CN",
    }, "synthetic student required")
    require(packet["preferences"] == {"brief": True, "allow_extension": False},
            "preferences")
    require(packet["discovery"] == {"off": True, "seen": [], "skipped": []},
            "discovery settings")
    require(len(packet["branches"]) == 2 and len(packet["deletions"]) == int(revised),
            "branch and deletion counts")
    expected = [(CORRECTION, "", False), (Q3, REPLAY, True)] if revised else [
        (Q1, REPLAY, False), (Q2, REPLAY, False), (Q3, REPLAY, False)
    ]
    require(sorted((r["question"], r["answer"], r["quoted"]) for r in packet["records"])
            == sorted(expected), "only the exact synthetic transcript may leave this job")
    require(all(r["revision"] == (2 if revised else 1)
                and r["displayed_bytes"] == len(r["answer"].encode("utf-8"))
                and r["evidence"] for r in packet["records"]), "revisions and evidence")
    require(all(marker not in raw for marker in (
        b"private-control", b"model_attempts", b"credential", b"sk-", b"/Users/",
        b"/home/", b"\\\\Users\\\\", b"://",
    )), "unexpected private or machine-specific text")
    return packet, raw


def create(out):
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp)
        text = session(source, [
            f"/profile add {NAMES[HERE]} 6", "/settings brief", "/discover off",
            "private-control", "/memory on", Q1, f"/branch {Q2}", "/back", Q3, "/private",
            f"/export {BEFORE}", "/export confirm",
            "/memory quote 3", f"/memory correct 2 {CORRECTION}",
            "/forget 1", "/forget 1 confirm", f"/export {AFTER}", "/export confirm",
        ])
        require(text.count("已导出本机明文知识包") == 2, "two exports")
        original, before = load(source / BEFORE, HERE, False)
        revision, after = load(source / AFTER, HERE, True)
        require(original["student"] == revision["student"], "stable identity")
        # This fresh, private, dedicated directory is the only upload source.
        out.mkdir(mode=0o700)
        for name, raw in ((BEFORE, before), (AFTER, after)):
            with (out / name).open("xb") as stream:
                stream.write(raw)
    print(f"Created synthetic replay pair on {HERE}")


def check_pair(inbox, sender):
    initial, before = load(inbox / BEFORE, sender, False)
    revised, after = load(inbox / AFTER, sender, True)
    require(initial["student"] == revised["student"], "archive pair identity")
    removed = next(r for r in initial["records"] if r["question"] == Q1)
    require(revised["deletions"] == [removed["turn_id"]], "deletion identity")
    with tempfile.TemporaryDirectory() as tmp:
        target = Path(tmp)
        # Artifact downloads need not preserve POSIX modes. Copy only the
        # validated bytes into a new private directory and protect local files.
        for name, raw in ((BEFORE, before), (AFTER, after)):
            path = target / name
            path.write_bytes(raw)
            if os.name == "posix":
                path.chmod(0o600)

        def merge(name):
            return session(target, [f"/import {name}", "/import confirm", "/history",
                                    "/memory", "/settings", "/usage"])

        first = merge(BEFORE)
        require("已导入 · 新增 3" in first and Q1 in first and Q2 in first and Q3 in first,
                "empty destination import")
        changed = merge(AFTER)
        require("已导入 · 新增 0 · 更新 2 · 删除 1" in changed, "correction and deletion")
        for index, result in enumerate((changed, merge(AFTER), merge(BEFORE))):
            require("当前临时模式 · 已保存 2 条" in result and "本档案已确认 0 次" in result,
                    "import must not restore consent or billing")
            require(CORRECTION in result and Q3 in result and Q1 not in result
                    and Q2 not in result and "[引用]" in result and "简答 ·" in result,
                    "reimport altered a correction, quotation, preference or deletion")
            if index:
                require("已导入 · 新增 0 · 更新 0 · 删除 0" in result, "idempotent import")
        # Restart once more and verify the actual graph, not just archive bytes.
        graph = session(target, ["/map rebuild", "/export return.wxt.json", "/export confirm"])
        require("[density]" in graph and "[float_balance]" in graph and "你引用过资料" in graph,
                "rebuilt concepts and relations")
        restored, _ = load(target / "return.wxt.json", sender, True)
        for packet in (restored, revised):
            packet.pop("exported_at")
            packet["records"].sort(key=lambda record: record["turn_id"])
        require(restored == revised, "re-export changed portable facts or provenance")
    print(f"Verified replay migration {sender} -> {HERE}")


def consume(inbox):
    for sender in NAMES:
        if sender != HERE:
            check_pair(inbox / f"wxt-replay-{sender}", sender)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("self-test", "create", "consume"))
    args = parser.parse_args()
    if args.mode == "self-test":
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "synthetic"
            create(out)
            check_pair(out, HERE)
    elif args.mode == "create":
        create(Path(os.environ["RUNNER_TEMP"]) / "wxt-export")
    else:
        consume(Path(os.environ["RUNNER_TEMP"]) / "wxt-inbox")


if __name__ == "__main__":
    main()
