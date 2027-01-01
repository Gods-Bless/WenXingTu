"""Opt-in paid teaching review. First run python3 -I tools/mobile.py simulator."""
import argparse
import errno
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
from uuid import UUID

ROOT = Path(__file__).resolve().parents[1]
MOBILE = ROOT / "apps/mobile"
CREDENTIAL = re.compile(rb"sk-[a-zA-Z0-9_-]{16,509}")


def sim(*args, check=True, timeout=30):
    return subprocess.run(["xcrun", "simctl", *args], text=True, check=check,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                          timeout=timeout).stdout.strip()


def fixture(group):
    filename = {"core": "iphone-teaching.json", "independent": "iphone-independent.json",
                "additional": "iphone-additional.json",
                "judgment": "iphone-judgment.json",
                "transfer": "iphone-judgment-transfer.json",
                "followup": "iphone-judgment-followup.json"}[group]
    source = ROOT / "evals" / filename
    if source.resolve() != source:
        raise ValueError("Expected a repository fixture, not a symlink.")
    groups = json.loads(source.read_bytes())
    tags = []
    for group in groups:
        questions = group["questions"]
        if (not re.fullmatch(r"[A-Za-z0-9_-]{1,30}", group["id"])
                or group["grade"] not in range(1, 13)
                or not isinstance(questions, list) or not questions
                or not all(isinstance(q, str) and q.strip() for q in questions)):
            raise ValueError("Invalid teaching group.")
        tags.extend(f"{group['id']}-{i+1}" for i in range(len(questions)))
    # Review criteria and titles stay with the evaluator on the host.
    fields = ("id", "grade", "questions", "quote", "cancelProbe")
    plan = [{k: item[k] for k in fields if k in item} for item in groups]
    payload = json.dumps(plan, ensure_ascii=False).encode()
    probes = sum(group.get("cancelProbe") is True for group in groups)
    if not tags or len(tags) + probes > 42 or len(set(tags)) != len(tags) or CREDENTIAL.search(payload):
        raise ValueError("Expected 1–42 unique synthetic turns without credentials.")
    return payload, tags


def credential(path):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW), "rb") as src:
        info = os.fstat(src.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > 1024:
            raise ValueError("Expected a small regular key file.")
        key = src.read().strip()
    if not CREDENTIAL.fullmatch(key):
        raise ValueError("Invalid DeepSeek key format.")
    return key


def provide(directory, payload, key):
    # Publish the cases only when the FIFO exists. The app opens the reader next.
    pipe = directory / "pipe"
    os.mkfifo(pipe, 0o600)
    try:
        expected = pipe.lstat()
        (directory / "input").write_bytes(payload)
        (directory / "input").rename(directory / "cases")
        for _ in range(200):
            try:
                fd = os.open(pipe, os.O_WRONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
                break
            except OSError as error:
                if error.errno != errno.ENXIO:
                    raise
                time.sleep(0.05)
        else:
            raise TimeoutError("Missing simulator reader.")
        with os.fdopen(fd, "wb") as out:
            actual = os.fstat(fd)
            if (not stat.S_ISFIFO(actual.st_mode) or not os.path.samestat(expected, actual)
                    or actual.st_uid != os.getuid() or actual.st_mode & 0o077):
                raise ValueError("Unsafe simulator pipe.")
            out.write(key)
    finally:
        pipe.unlink(missing_ok=True)


def handshake(device, token):
    location = sim("get_app_container", device, "org.wenxingtu.mobile", "data", check=False)
    if not location:
        return None
    base = Path.home() / "Library/Developer/CoreSimulator/Devices" / device / "data"
    directory = Path(location) / "Library/Application Support/WenXingTu" / ("qa-" + token)
    if not directory.is_relative_to(base) or directory.resolve() != directory:
        raise ValueError("Unexpected simulator container.")
    if (directory / "ready").is_file():
        return directory
    return None


def dialogue_plan(grade, turns):
    if grade not in range(1, 13) or turns not in range(1, 43):
        raise ValueError("Expected grade 1–12 and 1–42 dialogue turns.")
    group = {"id": "live", "grade": grade, "dialogue": True, "questions": [None] * turns}
    return json.dumps([group]).encode(), [f"live-{i + 1}" for i in range(turns)]


def next_question(directory, tag):
    def timeout(signum, frame):
        raise TimeoutError("No question received within three minutes.")

    # Leave margin for the app's 210 s waiting loop. Also bound a stalled stdin pipe.
    previous = signal.signal(signal.SIGALRM, timeout)
    signal.alarm(180)
    try:
        print(f"{tag} > ", end="", flush=True)
        line = sys.stdin.readline()
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous)
    if not line:
        raise RuntimeError("Dialogue stopped at end of input.")
    question = line.strip()
    data = question.encode()
    if not question or len(question) > 4000 or CREDENTIAL.search(data):
        raise ValueError("Expected a synthetic question of 1–4000 characters without credentials.")
    # The simulator reads immediately upon seeing next-<tag>.
    pending = directory / "question"
    pending.write_bytes(data)
    pending.replace(directory / ("next-" + tag))


def save_answers(directory, output, display=False):
    data = (directory / "answers").read_bytes()
    if CREDENTIAL.search(data):
        raise ValueError("Refusing to export credential-like text.")
    rows = [json.loads(line) for line in data.splitlines()]
    # Save completed turns before prompting. EOF, timeout or Ctrl-C may follow.
    pending = output / "partial"
    pending.write_bytes(data)
    pending.replace(output / "answers")
    if display and rows:
        row = rows[-1]
        response = row["answer"] or row.get("notice") or "No answer."
        # Do not execute escape sequences from provider text in the terminal.
        print("".join(c for c in response if c.isprintable() or c in "\n\t"), flush=True)
    return rows


def review(test, device, token, output, payload, tags, key, *, dialogue=False):
    directory = None
    sent = 0
    deadline = time.monotonic() + 1500
    while test.poll() is None and time.monotonic() < deadline:
        if directory is None:
            directory = handshake(device, token)
            if directory is None:
                time.sleep(0.7)
                continue
            provide(directory, payload, key)
            print("Running", len(tags), "synthetic turns.", flush=True)
        snap = directory / "snap"
        if snap.is_file():
            label = snap.read_text()
            if label:
                if not re.fullmatch(r"[A-Za-z0-9_-]{1,48}", label):
                    raise ValueError("Invalid screenshot label.")
                sim("io", device, "screenshot", str(output / (label + ".png")))
                snap.unlink(missing_ok=True)
        if dialogue and sent < len(tags) and (directory / ("waiting-" + tags[sent])).is_file():
            if sent:
                save_answers(directory, output, display=True)
            next_question(directory, tags[sent])
            sent += 1
        if (directory / "done").is_file():
            rows = save_answers(directory, output, display=dialogue)
            (directory / "saved").write_text("ok")
            if (test.wait(timeout=45) or [r["tag"] for r in rows] != tags
                    or any(not row["answer"] or not row["http"] or not row["topVisible"]
                           or (row["pending"] and not row["questionVisible"])
                           or any(code != 200 for code in row["http"]) for row in rows)):
                raise RuntimeError("Incomplete run. Check the saved answers and provider status.")
            print("Collected", len(rows), "turns. Review the answers and images manually.")
            return
        time.sleep(0.075)
    raise RuntimeError("Test exited early or timed out. Check the simulator build and provider.")


def cancelled(signum, frame):
    raise SystemExit(128 + signum)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--allow-paid", action="store_true", required=True,
                        help="Send synthetic questions to DeepSeek at your expense.")
    parser.add_argument("--key-file", type=Path, required=True)
    choice = parser.add_mutually_exclusive_group()
    choice.add_argument("--independent", dest="group", action="store_const", const="independent")
    choice.add_argument("--additional", dest="group", action="store_const", const="additional",
                        help="Includes an additional potentially billed cancellation.")
    choice.add_argument("--judgment", dest="group", action="store_const", const="judgment",
                        help="Review independent judgment and two previous regressions (42 turns).")
    choice.add_argument("--judgment-transfer", dest="group", action="store_const", const="transfer",
                        help="Check evidence and attribution in other situations (42 turns).")
    choice.add_argument("--judgment-followup", dest="group", action="store_const", const="followup",
                        help="Review attribution and responding to self-doubt (12 turns).")
    choice.add_argument("--dialogue", type=int, nargs=2, metavar=("GRADE", "TURNS"),
                        help="Example: --dialogue 8 12. Grade 1–12, 1–42 turns. Type one synthetic "
                             "question per line after each reply (3 min each, 22 min total). "
                             "Do not enter personal data. Ctrl-C stops and keeps saved replies.")
    parser.set_defaults(group="core")
    args = parser.parse_args()
    payload, tags = dialogue_plan(*args.dialogue) if args.dialogue else fixture(args.group)
    if not (MOBILE / "ios/Native/iphonesimulator/libwxt_mobile.a").is_file():
        raise RuntimeError("Run python3 -I tools/mobile.py simulator first.")
    flutter = shutil.which("flutter") or str(Path.home() / "Developer/flutter/bin/flutter")
    key = credential(args.key_file)
    os.umask(0o077)
    output = Path(tempfile.mkdtemp(prefix="wxt-iphone-"))
    print("Private review directory", output, flush=True)
    token = secrets.token_hex(12)
    name = "WenXingTu_QA_" + token
    device = str(UUID(sim("create", name, "com.apple.CoreSimulator.SimDeviceType.iPhone-17"))).upper()
    try:
        sim("bootstatus", device, "-b", timeout=240)
        # No credential in flags, inherited variables, build artifacts or Flutter logs.
        command = [flutter, "test", "--dart-define=WXT_DEVICE_EVAL=" + token, "-d", device,
                   "integration_test/live_teaching_test.dart"]
        with subprocess.Popen(command, cwd=MOBILE, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL, start_new_session=True) as test:
            try:
                review(test, device, token, output, payload, tags, key,
                       dialogue=args.dialogue is not None)
            finally:
                if test.poll() is None:
                    os.killpg(test.pid, signal.SIGTERM)
                    try:
                        test.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        os.killpg(test.pid, signal.SIGKILL)
    finally:
        try:
            sim("shutdown", device, check=False)
        finally:
            sim("delete", device)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, cancelled)
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(str(error))
