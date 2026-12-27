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
        assert bool(v["offer"]) == (i == 2)
    assert v["offer"]["sources"] == [1, 2]
    assert c.run("discovery", text="skip")["offer"] is None
    assert not c.run("discovery")["offer"]
    c.run("discovery", text="reset")
    assert c.run("discovery")["offer"]
    old = c.auth
    c.auth = ""
    c.pair()
    c.auth, new = old, c.auth
    c.api("state", expect=403)
    c.auth = new
    c.run("detail", id=1)
    assert not c.run("quote", id=1)["offer"]
    assert not c.run("open")["turns"]
    assert c.run("page", text="history")["count"] == 3
    c.run("detail", id=2)
    assert c.run("preview", id=2)["deleting"]
    c.run("close")
    assert c.run("delete", id=2)["count"] == 3
    c.run("detail", id=2)
    c.run("preview", id=2)
    after = c.run("delete", id=2)
    assert after["count"] == 2 and not after["recording"] and not after["adapt"]
    c.run("profiles")
    other = c.run("create", text="小溪", grade=4)
    assert not other["turns"] and not other["recording"] and not other["adapt"]
    assert not c.run("page", text="history")["history"]
    assert c.run("detail", id=1).get("detail") is None
    assert c.run("page", text="map")["graph"] == []
    c.run("record")
    for _ in range(14):
        c.run("ask", text=examples[3])
    items=c.run("page",text="map")["graph"]
    first=next(r for r in items if r["relation"])
    assert first["total"]>12 and len(first["traces"])==12
    page=c.run("more",text=first["key"])["graph"]
    assert len(next(r for r in page if r["key"]==first["key"])["traces"])>12
    c.run("clear")
    c.run("ask",text="丝绸之路有哪些绿洲城市？")
    c.run("branch",text="冰雪如何融化？")
    v=c.run("branch",text="水能结冰吗？")
    assert v["depth"] == 2
    command=c.run("ask",text="回到主线，／import private-file")
    assert command["depth"]==2 and command["cost"]==v["cost"] and "分开输入" in command["notice"]
    missing=c.run("ask",text="回到刚才的结冰，为什么呢？")
    assert missing["depth"]==2 and missing["cost"]==v["cost"] and "没有找到" in missing["notice"]
    v=c.run("ask",text="回到刚才的丝绸之路，那些城市怎么了？")
    assert v["depth"] == 0 and len(v["turns"])==2
    ref=c.run("ask",text="热气球那段是我照着科普书念的，不是自己想出来的。")
    assert "引用" in ref["notice"] and ref["cost"]==v["cost"] and len(ref["turns"])==2
    assert not c.run("private")["adapt"]
    print("pair, re-pair, consent, cancel, missing ACK, dedup, map, skip, revoke, deletion, isolation, natural return, quote, adaptive consent passed")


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
