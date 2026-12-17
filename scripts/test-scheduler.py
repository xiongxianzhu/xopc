"""Offline end-to-end tests with synthetic JSONL. No model calls or user data."""
import json
import os
from pathlib import Path
import runpy
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

call = runpy.run_path(str(Path(__file__).with_name("test-abi.py")))["call"]
ACTIVE = {"queued", "running"}
STANDIN = r'''
import json, os, pathlib, re, sys, time, uuid
P = pathlib.Path
args = sys.argv[1:]
if args[0] == "app-server":
    for line in sys.stdin:
        msg=json.loads(line)
        if msg.get("method")=="thread/name/set":
            assert msg["params"]["name"].startswith("xopc · T")
            print(json.dumps({"id":msg["id"],"result":{}}),flush=True)
            break
    sys.exit(0)
assert args[0] == "exec" and "--json" in args
assert ("--ephemeral" in args) == (P(__file__).parent/"temporary").exists()
assert "--ignore-user-config" in args
assert args[args.index("--sandbox")+1] == "read-only"
output = P(args[args.index("--output-last-message")+1])
prompt = sys.stdin.read()
idx, = re.findall(r"EMPLOYEE_(\d)", prompt)
base = P(__file__).parent
def event(kind, **extra):
    print(json.dumps(dict(type=kind, **extra)), flush=True)
event("thread.started", thread_id=str(uuid.uuid4()))
event("turn.started")
event("item.started", item={"type":"agent_message","text":"PRIVATE_MARKER"})
(base/f"input-{idx}").write_text(prompt)
(base/f"cwd-{idx}").write_text(str(P.cwd()))
if (base/"hold").exists():
    deadline = time.monotonic()+10
    while (base/"hold").exists() and time.monotonic()<deadline:
        time.sleep(.02)
if (base/"partial").exists():
    event("turn.failed", error={"message":"PRIVATE_MARKER"})
    output.write_text("partial")
    sys.exit(0)
if (base/f"fail-{idx}").exists():
    event("turn.failed", error={"message":"PRIVATE_MARKER"})
    sys.exit(8)
time.sleep(.15)
output.write_text("OUTPUT_"+idx)
event("item.completed", item={"type":"agent_message","text":"PRIVATE_MARKER"})
event("turn.completed")
'''

@unittest.skipUnless(os.name == "posix", "stand-in uses a POSIX interpreter")
class Scheduler(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name).resolve()
        self.root = self.base/"vault"
        self.root.mkdir()
        exe = self.base/"test worker"
        exe.write_text("#!" + sys.executable + "\n" + STANDIN)
        exe.chmod(0o700)
        env = patch.dict(os.environ, {"XOPC_CODEX": str(exe)})
        env.start()
        self.addCleanup(env.stop)
        self.version = 0
        self.members = [self.write("employee", id="", name="角色"+str(i),
                         role="编辑", prompt=f"EMPLOYEE_{i}")["employees"][-1]["id"]
                        for i in range(4)]

    def write(self, action, **fields):
        res = call(op="opc", action=action, root=str(self.root),
                   version=self.version, **fields)
        self.assertIn("state", res, res.get("error"))
        self.version = res["state"]["version"]
        return res["state"]

    def assign(self, mode):
        team = self.write("team", id="", name="协作组", members=self.members,
                          mode=mode, workflow="按分工交接", lead=self.members[1])["teams"][-1]
        self.task = self.write("assign", title="校稿", brief="PRIVATE_MARKER",
                               targetType="team", targetId=team["id"])["tasks"][-1]["id"]

        task=self.write_snapshot()
        self.approved = dict(mode=task["mode"],lead=task["lead"],staff=[
            {k:h[k] for k in ("employeeId","name","instructions")} for h in task["handoffs"]])

    def write_snapshot(self):
        return call(op="opc",root=str(self.root),action="load")["state"]["tasks"][-1]

    def request(self, action, **fields):
        if action in ("start","retry"):
            fields.setdefault("approved",self.approved)
        return call(op="run", root=str(self.root), id=self.task, action=action,
                    version=fields.pop("version", self.version), **fields)

    def wait(self, condition=lambda r: r["status"] not in ACTIVE):
        deadline = time.monotonic()+12
        while time.monotonic()<deadline:
            state = self.request("poll")["run"]
            self.assertNotIn("PRIVATE_MARKER", str(state["events"]))
            self.assertLessEqual(sum(w["status"]=="running" for w in state["workers"]), 3)
            if condition(state):
                return state
            time.sleep(.025)
        self.fail("timeout")

    def sessions(self):
        return call(op="sessions", root=str(self.root), id=self.task)["sessions"]

    def test_temporary_retry_does_not_index_or_erase_threads(self):
        self.assign("sequence")
        self.assertIn("error", self.request("start", ephemeral="false"))
        fail = self.base/"fail-1"
        fail.touch()
        self.request("start")
        first = self.wait()
        links = self.sessions()
        self.assertEqual(len(links), 2)
        self.assertEqual({x["employeeId"] for x in links}, set(self.members[:2]))
        fail.unlink()
        (self.base/"temporary").touch()
        self.request("retry", runId=first["runId"], ephemeral=True)
        after = self.wait()
        self.assertEqual(after["status"], "succeeded")
        self.assertEqual(self.sessions(), links)
        self.assertFalse(any(w["threadId"] for w in after["workers"][1:]))

    def test_failed_event_wins_over_zero_exit(self):
        self.assign("sequence")
        (self.base/"partial").touch()
        self.request("start")
        done=self.wait()
        self.assertEqual([w["status"] for w in done["workers"]],["failed","blocked","blocked","blocked"])
        self.assertFalse(any(w["result"] for w in done["workers"]))

    def test_snapshot_changed_before_launch(self):
        self.assign("parallel")
        self.assertIn("error",self.request("start",approved=None))
        f=self.root/".xopc/company.json"
        data=json.loads(f.read_bytes())
        data["tasks"][-1]["handoffs"][0]["instructions"]+=" changed"
        f.write_text(json.dumps(data))
        self.assertIn("error",self.request("start"))
        self.assertIsNone(self.request("poll")["run"])

    def test_parallel_live_and_cancel(self):
        self.assign("parallel")
        hold = self.base/"hold"
        hold.touch()
        self.assertIn("error", self.request("start", version=self.version-1))
        key = self.request("start")["run"]["runId"]
        self.assertIn("error", self.request("start"))
        self.assertIn("error", self.request("cancel", runId="stale"))
        live = self.wait(lambda r: sum(bool(w["threadId"]) for w in r["workers"]) == 3)
        self.assertEqual(live["status"],"running")
        self.assertTrue(any("会话" in e["message"] for e in live["events"]))
        self.request("cancel",runId=key)
        stopped = self.wait()
        self.assertEqual(stopped["status"],"cancelled")
        self.assertEqual(sum(w["attempt"] for w in stopped["workers"]),3)
        for worker in stopped["workers"]:
            if worker["pid"]:
                with self.assertRaises(ProcessLookupError):
                    os.kill(worker["pid"],0)
        hold.unlink()
        self.assertIn("run", self.request("retry",runId=key))
        self.assertEqual(self.wait()["status"],"succeeded")

    def test_sequence_block_retry(self):
        self.assign("sequence")
        fail = self.base/"fail-1"
        fail.touch()
        self.request("start")
        first = self.wait()
        self.assertEqual([w["status"] for w in first["workers"]],
                         ["succeeded","failed","blocked","blocked"])
        fail.unlink()
        second = self.request("retry",runId=first["runId"])["run"]
        self.assertNotEqual(second["runId"],first["runId"])
        self.assertIn("error", self.request("cancel",runId=first["runId"]))
        done = self.wait()
        self.assertEqual(done["status"],"succeeded")
        self.assertEqual([w["attempt"] for w in done["workers"]],[1,2,1,1])
        self.assertEqual(first["workers"][0],done["workers"][0])
        self.assertIn("error", self.request("retry",runId=done["runId"]))

    def test_independent_processes_and_handoff(self):
        for mode in ("lead","review","custom","sequence","parallel"):
            with self.subTest(mode=mode):
                self.assign(mode)
                file = self.root/".xopc/company.json"
                before = file.read_bytes()
                self.assertIsNone(self.request("poll")["run"])
                self.assertIn("run", self.request("start"))
                done = self.wait()
                self.assertEqual(done["status"],"succeeded")
                self.assertEqual(file.read_bytes(),before)
                links = self.sessions()
                self.assertEqual(len(links), 4)
                self.assertEqual({x["threadId"] for x in links}, {w["threadId"] for w in done["workers"]})
                self.assertTrue(all(x["kind"] == "employee" for x in links))
                for key in ("pid","threadId"):
                    values = {w[key] for w in done["workers"]}
                    self.assertTrue(all(values))
                    self.assertEqual(len(values),4)
                self.assertEqual(len({(self.base/f"cwd-{i}").read_text() for i in range(4)}),4)
                for i in range(4):
                    text = (self.base/f"input-{i}").read_text()
                    self.assertIn(f"EMPLOYEE_{i}",text)
                    previous = {"lead":1,"review":0,"custom":i-1,"sequence":i-1}.get(mode)
                    for j in range(4):
                        self.assertEqual(f"OUTPUT_{j}" in text, previous==j and j!=i)
                    self.assertEqual(done["workers"][i]["result"],f"OUTPUT_{i}")

if __name__ == "__main__":
    unittest.main()
