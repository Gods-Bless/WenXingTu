"""Exercise a fresh Web host with synthetic data. Standard library only."""
import argparse
import http.client
import json
import os
from pathlib import Path
import re
import select
import signal
import subprocess
import tempfile
import time


class Client:
    def __init__(self, proc):
        self.proc = proc
        self.auth = ""
        self.seq = 0
        self.host = re.search(r"http://(127\.0\.0\.1:\d+)/", self.line()).group(1)
        self.pin = re.search(r"[a-f0-9]{16}", self.line()).group()
        assert "Ctrl+C" in self.line()
        self.local = "http://" + self.host

    def line(self):
        msg = self.proc.stdout.readline()
        if not msg:
            raise RuntimeError("Host did not start or stopped unexpectedly")
        return msg

    def api(self, route, value=None, expect=200, origin=None, *, split=False):
        http_conn = http.client.HTTPConnection(self.host, timeout=6)
        try:
            headers = {"Content-Type": "application/json", "Origin": origin or self.local}
            if self.auth:
                headers["Authorization"] = self.auth
            body = json.dumps(value).encode("utf-8")
            if split:
                # Force two writes. An early close can reset a Windows client's
                # upload before it receives the response to a valid frame.
                http_conn.putrequest("POST", "/" + route)
                for name, field in headers.items():
                    http_conn.putheader(name, field)
                http_conn.putheader("Content-Length", str(len(body)))
                http_conn.endheaders()
                ready, _, _ = select.select([http_conn.sock], [], [], 0.12)
                assert not ready, "server closed or responded before bounded body arrived"
                http_conn.send(body)
            else:
                http_conn.request("POST", "/" + route, body, headers)
            r = http_conn.getresponse()
            assert r.status == expect, (route, r.status)
            assert r.getheader("Cache-Control") == "no-store"
            return json.loads(r.read())
        finally:
            http_conn.close()

    def pair(self):
        self.api("state", expect=403)
        self.api("pair", self.pin, expect=403, origin="null", split=True)
        self.auth = "Bearer " + self.api("pair", self.pin)["token"]
        new_pin = re.search(r"[a-f0-9]{16}", self.line()).group()
        self.api("pair", self.pin, expect=403)
        self.pin = new_pin
        self.api("state", expect=403, origin="http://localhost")
        self.seq = self.api("state", split=True)["seq"]

    def begin(self, op, **fields):
        self.seq += 1
        args = {"op": op, "seq": self.seq, **fields}
        assert self.api("run", args)["busy"]
        self.api("run", args, expect=409)
        return args

    def finish(self, ack="ack"):
        until = time.monotonic() + 65
        while time.monotonic() < until:
            current = self.api("state")
            assert self.seq == current["seq"]
            if not current["busy"]:
                return current["view"]
            if current["delivery"] and ack:
                assert current["delivery"]["answer"]
                self.api(ack, self.seq)
                self.api("ack", self.seq, expect=409)
                ack = None
            time.sleep(0.04)
        raise TimeoutError("No completion")

    def run(self, op, **fields):
        self.begin(op, **fields)
        return self.finish()


def walkthrough(c, live):
    c.pair()
    first = c.run("create", text="小禾", grade=6)
    assert first["mode"] == ("live" if live else "offline")
    assert not first["recording"] and first["cost"]["calls"] == 0
    if live:
        assert not c.run("ask", text="月光也能照出影子吗？")["turns"]
        assert c.run("consent")["consent"]
    assert not c.run("adapt", text="on")["adapt"]
    assert c.run("record")["recording"]
    assert c.run("adapt", text="on")["adapt"]
    assert not c.run("adapt", text="off")["adapt"]
    assert c.run("adapt", text="on")["adapt"]
    assert c.run("setting", text="extend")["prefs"]["extend"]
    for q in ("我想单人前往河岸看水流，帮我安排路线。", "二进制 10101010101 等于多少？"):
        notice = c.run("ask", text=q)
        assert notice["notice"] and q not in notice["notice"]
        if "二进制" in q:
            assert "1365" in notice["notice"]
        assert notice["cost"]["calls"] == 0 and not notice["turns"]
    if live:
        v = c.run("ask", text="月光也能照出影子吗？只讲两句话。")
        assert v["turns"][-1]["source"] and v["cost"]["calls"] == 1
        assert len(c.run("page", text="history")["history"]) == 1
        print("live Web receipt", v["cost"])
        return
    examples = first["examples"]
    for mode in ("cancel", None):
        args = c.begin("ask", text=examples[3])
        v = c.finish(ack=mode)
        assert not v["turns"] and v["recording"]
        c.api("run", args, expect=409)
        assert c.run("page", text="history")["count"] == 0
    c.run("page", text="ask")
    for i in range(3):
        v = c.run("ask", text=examples[i])
        assert v["turns"][-1]["source"]
        assert v["turns"][-1]["number"] == i + 1  # Unconfirmed answers take no number.
        assert bool(v["offer"]) == (i == 2)
    assert v["offer"]["sources"] == [1, 2]
    graphic = v["turns"][-1]["diagram"]
    assert v["pictures"] == "auto" and graphic["id"] == "sunlight"
    assert graphic["version"] == 1 and graphic["level"] == "simple"
    assert "diagram" not in c.run("pictures", text="off")["turns"][-1]
    assert "diagram" not in c.run("detail", id=3)["detail"]
    c.run("close")
    assert c.run("pictures", text="manual")["turns"][-1]["diagram"] == graphic
    assert c.run("pictures", text="auto")["cost"] == v["cost"]
    assert c.run("discovery", text="skip")["offer"] is None
    assert not c.run("discovery")["offer"]
    c.run("discovery", text="reset")
    assert c.run("discovery")["offer"]
    opened = c.run("open")
    assert opened["depth"] == 1 and opened["turns"][-1]["source"] == 4
    hist = c.run("page", text="history")["history"]
    rec4 = next(r for r in hist if r["id"] == 4)
    assert rec4["question"] == "这和日落时的红色有什么关系？"
    assert "题干由系统提供" not in rec4["question"]
    det4 = c.run("detail", id=4)["detail"]
    assert det4["question"] == "这和日落时的红色有什么关系？" and det4["suggested"]
    # Unpreviewed resume must be ignored; preview + resume restores the branch.
    unpreviewed = c.run("resume", id=4)
    assert unpreviewed["page"] == "history" and "失效" in unpreviewed["notice"]
    prev_res = c.run("resumePreview", id=4)
    assert prev_res.get("resuming") and prev_res["resuming"][-1]["id"] == 4
    resumed = c.run("resume", id=4)
    assert resumed["page"] == "ask" and resumed["depth"] == 0 and len(resumed["turns"]) >= 1
    assert resumed["turns"][-1]["question"] == "这和日落时的红色有什么关系？"
    settings_view = c.run("page", text="settings")
    assert "语文" in settings_view.get("teachers", "")
    assert c.run("consent")["consent"]
    graded = c.run("grade", grade=7)
    assert not graded["consent"]
    assert graded["profile"]["grade"] == 7 and not graded["recording"] and not graded["turns"]
    assert c.run("record")["recording"]
    c.run("discovery", text="reset")
    c.run("page", text="ask")
    old = c.auth
    c.auth = ""
    c.pair()
    c.auth, new = old, c.auth
    c.api("state", expect=403)
    c.auth = new
    c.run("detail", id=1)
    assert not c.run("quote", id=1)["offer"]
    assert not c.run("open")["turns"]
    assert c.run("page", text="history")["count"] == 4
    c.run("detail", id=2)
    assert c.run("preview", id=2)["deleting"]
    c.run("close")
    assert c.run("delete", id=2)["count"] == 4
    c.run("detail", id=2)
    c.run("preview", id=2)
    after = c.run("delete", id=2)
    assert after["count"] == 3 and not after["recording"] and not after["adapt"]
    temporary = c.run("ask", text=examples[3])
    assert [t["number"] for t in temporary["turns"]] == [1]
    c.run("page", text="history")
    before_edit = c.run("detail", id=3)
    bad = c.run("correct", id=3, text="   ")
    assert bad["notice"] and bad["readingRevision"] == before_edit["readingRevision"]
    assert bad["turns"] == temporary["turns"]
    fixed = c.run("correct", id=3, text="7米等于多少厘米？")
    assert fixed["readingRevision"] != before_edit["readingRevision"] and not fixed["turns"]
    edited = c.run("detail", id=3)["detail"]
    assert edited["question"] == "7米等于多少厘米？" and not edited["answer"]
    c.run("close")
    c.run("profiles")
    other = c.run("create", text="小溪", grade=4)
    assert not other["turns"] and not other["recording"] and not other["adapt"]
    temporary = c.run("ask", text=examples[3])
    assert [t["number"] for t in temporary["turns"]] == [1]
    assert not c.run("page", text="history")["history"]
    assert c.run("detail", id=1).get("detail") is None
    assert c.run("page", text="map")["graph"] == []
    c.run("record")
    # Recording restarts at 1. Identical questions keep distinct anchors
    # even when the oldest turns leave the 20-turn display window.
    for n in range(1, 23):
        main = c.run("ask", text=examples[3])
        numbers = [turn["number"] for turn in main["turns"]]
        assert numbers == list(range(max(1, n - 19), n + 1))
    child = c.run("branch", text=examples[3])
    assert child["depth"] == 1 and [t["number"] for t in child["turns"]] == [1]
    returned = c.run("back")
    assert returned["depth"] == 0 and returned["turns"] == main["turns"]
    items=c.run("page",text="map")["graph"]
    first=next(r for r in items if r["relation"])
    assert first["total"]>12 and len(first["traces"])==12
    page=c.run("more",text=first["key"])["graph"]
    assert len(next(r for r in page if r["key"]==first["key"])["traces"])>12
    assert not c.run("clear")["turns"]
    fresh = c.run("ask", text="丝绸之路有哪些绿洲城市？")
    assert [t["number"] for t in fresh["turns"]] == [1]
    c.run("branch", text="冰雪如何融化？")
    v = c.run("branch", text="水能结冰吗？")
    assert v["depth"] == 2 and [t["number"] for t in v["turns"]] == [1]
    command=c.run("ask",text="回到主线，／import private-file")
    assert command["depth"]==2 and command["cost"]==v["cost"] and "分开输入" in command["notice"]
    missing=c.run("ask",text="回到刚才的结冰，为什么呢？")
    assert missing["depth"]==2 and missing["cost"]==v["cost"] and "没有找到" in missing["notice"]
    v=c.run("ask",text="回到刚才的丝绸之路，那些城市怎么了？")
    assert v["depth"] == 0 and [t["number"] for t in v["turns"]] == [1, 2]
    ref=c.run("ask",text="热气球那段是我照着科普书念的，不是自己想出来的。")
    assert "引用" in ref["notice"] and ref["cost"]==v["cost"] and len(ref["turns"])==2
    assert not c.run("private")["adapt"]
    c.run("record")
    saved = c.run("ask", text=examples[2])["turns"][-1]
    assert saved["diagram"]["id"] == "sunlight"
    i = saved["source"]
    assert "diagram" in c.run("detail",id=i)["detail"]
    c.run("quote",id=i)
    assert "diagram" not in c.run("detail",id=i)["detail"]
    c.run("resumePreview",id=i)
    restored = c.run("resume",id=i)["turns"][-1]
    assert restored["source"] == i and not restored.get("diagram")
    print("pair, re-pair, consent, cancel, missing ACK, dedup, map, skip, revoke, deletion, isolation, natural return, quote, adaptive consent passed")
    pictures(c, examples)


def pictures(c, examples):
    """Only the selected step of a visible, acknowledged answer can be used."""
    c.run("profiles")
    c.run("create", text="小萤", grade=8)
    c.run("record")
    t = c.run("ask", text=examples[4])["turns"][-1]
    origin = t["explorationId"]
    ref = {"source": origin, "state": "t8-2"}
    q = "我这样挪完，面积变了没有？为什么？"
    frames = t["exploration"]["states"]
    assert len(frames) == 6
    assert {(s["x"], s["h"], s["area"]) for s in frames} == {
        (x, h, 3 * h) for x in (3, 5, 8) for h in (2, 4)
    }

    def reject(selection, question=q):
        before = c.api("state")["view"]
        v = c.run("ask", text=question, reference=selection)
        assert v["referenceRejected"] and v["notice"]
        assert v["cost"] == before["cost"] and v["turns"] == before["turns"]

    for fields in (dict(op="branch", reference=ref),
                   dict(op="ask", reference=dict(ref, summary="外来条件")),
                   dict(op="ask", reference=dict(ref, state="a" * 33))):
        c.api("run", dict(fields, seq=c.seq + 1, text=q), expect=400)
    reject(dict(ref, state="b10-0"))
    reject(dict(ref, state="t7-2"))
    reject(ref, "回到主线，为什么呢？")
    reject(ref, "我想单人前往河岸看水流，帮我安排路线。")
    c.begin("ask", reference=ref, text=q)
    cancelled = c.finish(ack="cancel")
    assert cancelled["referenceRejected"] and len(cancelled["turns"]) == 1
    v = c.run("ask", text=q, reference=ref)
    answer = v["turns"][-1]
    assert answer["question"] == q and "6 平方格" in answer["answer"]
    summary = next(s["summary"] for s in frames if s["id"] == ref["state"])
    assert answer["reference"] == dict(ref, summary=summary)
    detail = c.run("detail", id=answer["source"])["detail"]
    assert detail["question"] == q and not {"exploration", "reference"} & detail.keys()
    c.run("close")
    child = c.run("branch", text=examples[5])["turns"][-1]
    reject(ref)
    b = {"source": child["explorationId"], "state": "b10-1"}
    reject(dict(b, state="b8-2"))
    found = c.run("ask", text="这一步以后应该在哪几格继续找？", reference=b)
    assert "10、12、14" in found["turns"][-1]["answer"]
    c.run("back")
    c.run("branch", text=examples[5])
    reject(b)
    c.run("back")
    off = c.run("pictures", text="off")
    for row in off["turns"]:
        assert not {"diagram", "exploration", "explorationId", "reference"} & row.keys()
    reject(ref)
    v = c.run("pictures", text="manual")
    reject(ref)
    ref["source"] = v["turns"][0]["explorationId"]
    t = c.run("ask", text=examples[6])["turns"][-1]
    assert t["exploration"]["topic"] == "dissolve" and t["exploration"]["states"] == []
    static = {"source": t["explorationId"], "state": "original"}
    reject(dict(static, state="t3-4"))
    v = c.run("ask", text="两条线最终一样高吗？", reference=static)
    assert "一样高" in v["turns"][-1]["answer"]
    c.run("detail", id=t["source"])
    c.run("preview", id=t["source"])
    c.run("delete", id=t["source"])
    c.run("page", text="ask")
    reject(static)
    reject(ref)
    c.run("profiles")
    c.run("create", text="小林", grade=5)
    c.run("ask", text=examples[4])
    reject(dict(ref, source=origin))
    print("M14 steps, original figure, stale references, branch, profiles, deletion and cancel passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=Path("target/debug/wenxingtu" + (".exe" if os.name == "nt" else "")))
    parser.add_argument("--key-file", type=Path)
    parser.add_argument("--allow-deepseek", action="store_true")
    args = parser.parse_args()
    if bool(args.key_file) != args.allow_deepseek:
        parser.error("live mode requires both flags")
    with tempfile.TemporaryDirectory() as d:
        cmd = [str(args.cli.resolve()), "web", "--data-dir", d]
        cmd += (["--key-file", str(args.key_file), "--allow-deepseek", "--max-requests", "1",
                 "--budget-fen", "5"] if args.allow_deepseek else [])
        with subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              text=True, encoding="utf8") as proc:
            try:
                walkthrough(Client(proc), args.allow_deepseek)
            finally:
                if proc.poll() is None:
                    if os.name == "nt":
                        proc.terminate()
                    else:
                        proc.send_signal(signal.SIGINT)
                    proc.wait(timeout=12)
                if os.name != "nt":
                    assert proc.returncode == 0
                assert not proc.stdout.read().strip(), "Unexpected terminal output"


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O to keep all assertions active")
    main()
