"""Compare two local CLIs using synthetic questions. Live mode requires explicit opt-in."""
import argparse
import concurrent.futures
import csv
import json
import os
from pathlib import Path
import random
import re
import sqlite3
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def compare(args):
    os.umask(0o077)
    out = args.output.resolve()
    if out == ROOT or ROOT in out.parents:
        raise ValueError("Keep evaluation outputs outside the repository")
    if bool(args.key_file) != args.allow_deepseek:
        raise ValueError("A test key file and explicit consent are both required")
    out.mkdir(mode=0o700, exist_ok=False)
    with (ROOT / "crates/wxt-learning/tests/m9.tsv").open(encoding="utf8") as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    if len(rows) != 12:
        raise ValueError("Expected 12 synthetic topics")
    rng = random.SystemRandom()
    jobs = []
    mapping = {}
    for i, row in enumerate(rows):
        pair = [args.baseline, args.candidate]
        rng.shuffle(pair)
        for arm, binary in zip("AB", pair):
            label = f"{i+1:02}{arm}"
            mapping[label] = "candidate" if binary == args.candidate else "baseline"
            jobs.append((label, binary, row))
    (out / "labels.json").write_text(json.dumps(mapping))

    def one(job):
        label, binary, row = job
        data = out / label
        cmd = [str(binary.resolve()), "chat", "--data-dir", str(data)]
        if args.allow_deepseek:
            cmd += ["--allow-deepseek", "--key-file", str(args.key_file),
                    "--max-requests", "5", "--budget-fen", "5"]
        else:
            cmd += ["--offline"]
        # Use unrelated turns with a context boundary, as with different sessions.
        # First test an explicit focus request, then an eligible invitation.
        for key in ("first", "second", "question", "alternate"):
            q = row[key]
            if not q.strip() or q.strip().startswith(("/", "／")) or "\n" in q or "\r" in q:
                raise ValueError("Unexpected test input")
        turns = ["/profile add 小禾 6", "/memory on", "/settings focus",
                 row["first"], "/new", row["second"], "/new", "/settings extend",
                 row["alternate"] + "只讲一句，不要拓展。", "/new", row["question"],
                 "/discover open", "/usage", "/exit"]
        result = subprocess.run(cmd, input="\n".join(turns) + "\n", text=True, encoding="utf8",
                                capture_output=True, timeout=150)
        body = result.stdout
        if result.returncode or any(x in body for x in ["凭据", "余额不足", "限流", "连接未完成", "暂时不可用", "剩余额度不足"]):
            raise RuntimeError("Run interrupted at " + label)
        parts = body.split("老师　")[1:]
        answers = [a.split("主讲首片")[0].split("审核就绪")[0].strip() for a in parts]
        invitations = ["星图发现　" in a for a in parts]
        with sqlite3.connect((data / "wenxingtu.sqlite3" if args.allow_deepseek else
                              data / "replay/wenxingtu.sqlite3").as_uri() + "?mode=ro&immutable=1",
                             uri=True) as db:
            stats = db.execute("SELECT state,count(*),sum(actual_in),sum(actual_out),sum(actual_cost) "
                               "FROM model_attempts GROUP BY state").fetchall()
        if any(s[0] != "settled" for s in stats):
            raise RuntimeError("Unsettled call in " + label)
        report = dict(id=label, topic=row["topic"], answers=answers, offered=invitations, bill=stats,
                      protected=body.count("本地提示　")+body.count("内容未通过"))
        (out / (label + ".json")).write_text(re.sub(r"(?i)sk-[a-z0-9_-]+","[removed]",
                                                    json.dumps(report, ensure_ascii=False)),encoding="utf8")
        return report
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        runs = list(pool.map(one, jobs))
    print("completed",len(runs),"shown",sum(len(r["answers"]) for r in runs),
          "protected",sum(r["protected"] for r in runs),
          "micro_yuan",sum(s[4] for r in runs for s in r["bill"]))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--baseline", required=True, type=Path)
    p.add_argument("--candidate", required=True, type=Path)
    p.add_argument("--output", required=True, type=Path)
    p.add_argument("--key-file", type=Path)
    p.add_argument("--allow-deepseek",action="store_true")
    compare(p.parse_args())
