"""Offline ABI tests. Every scheduler request runs in a fresh Python process."""
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

ABI = Path(__file__).resolve().with_name("test-abi.py")
call = runpy.run_path(str(ABI))["call"]

WORKER = r'''
import json, pathlib, sys
base = pathlib.Path(__file__).parent
args = sys.argv
assert args[1] == "exec" and "--json" in args
assert args[args.index("--sandbox")+1] == "read-only"
prompt = sys.stdin.read()
name = "alpha" if "ROLE_ALPHA" in prompt else "beta"
if name == "alpha":
    assert args[args.index("--model")+1] == "offline/model-1"
else:
    assert "ROLE_BETA" in prompt and "--model" not in args
with (base / "calls").open("a") as stream:
    print(name, file=stream)
out = pathlib.Path(args[args.index("--output-last-message")+1])
if name == "beta" and (base / "fail").exists():
    out.write_text("PRIVATE_PARTIAL")
    print(json.dumps({"type":"turn.failed","error":{"message":"PRIVATE_MARKER"}}))
else:
    out.write_text("result-" + name)
    event = {"type":"turn.completed"}
    if name == "alpha":
        event["usage"] = dict(input_tokens=17, cached_input_tokens=5, output_tokens=7)
    print(json.dumps(event))
'''

PROCESS = r'''
import json, os, runpy, sys, time
from pathlib import Path
if not Path(os.environ["XOPC_CODEX"]).samefile(Path.cwd() / "stub"):
    raise RuntimeError("local stub required")
call = runpy.run_path(sys.argv[1])["call"]
request = json.load(sys.stdin)
response = call(**request)
deadline = time.monotonic() + 12
while (response.get("run") or {}).get("status") in ("running", "queued"):
    if time.monotonic() > deadline:
        raise TimeoutError("stand-in did not finish")
    time.sleep(.03)
    response = call(op="run", root=request["root"], id=request["id"], action="poll",
                    runId=response["run"]["runId"])
print(json.dumps(response))
'''


@unittest.skipUnless(os.name == "posix", "stand-in requires POSIX shebang")
class History(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name).resolve()
        self.root = self.base / "vault"
        self.root.mkdir()
        self.stub = self.base / "stub"
        self.stub.write_text("#!" + sys.executable + "\n" + WORKER)
        self.stub.chmod(0o700)
        self.version = 0
        ids = []
        for label, model in [("ALPHA", "offline/model-1"), ("BETA", "")]:
            state = self.write("employee", id="", name=label, role="模拟",
                               prompt="ROLE_" + label, model=model)
            ids.append(state["employees"][-1]["id"])
        team = self.write("team", id="", name="离线组", lead=ids[0],
                          mode="sequence", members=ids)["teams"][0]
        task = self.write("assign", targetType="team", targetId=team["id"],
                          title="测试", brief="PRIVATE_MARKER")["tasks"][0]
        self.task = task["id"]
        self.approved = dict(mode=task["mode"], lead=task["lead"], staff=[
            {k: h[k] for k in ("name", "employeeId", "instructions", "model")}
            for h in task["handoffs"]])
        self.write("employee", id=ids[0], name="ALPHA", role="模拟",
                   prompt="ROLE_ALPHA", model="different-model")

    def write(self, action, **fields):
        state = call(op="opc", root=str(self.root), action=action,
                     version=self.version, **fields)["state"]
        self.version = state["version"]
        return state

    def request(self, action, **fields):
        if action in ("start", "retry"):
            fields.setdefault("approved", self.approved)
        data = dict(op="run", root=str(fields.pop("root", self.root)), id=self.task,
                    action=action, version=self.version, **fields)
        child = subprocess.run(
            [sys.executable, "-B", "-c", PROCESS, str(ABI)],
            input=json.dumps(data), text=True, stdout=subprocess.PIPE, cwd=self.base,
            env=dict(os.environ, XOPC_CODEX=str(self.stub)), check=True, timeout=20)
        return json.loads(child.stdout)

    def test_restart_retry_usage(self):
        self.assertEqual(self.request("history")["history"], [])
        (self.base / "fail").touch()
        first = self.request("start")["run"]
        self.assertEqual(first["status"], "failed")
        self.assertGreater(first["finishedAt"], 0)
        self.assertEqual(first["archiveError"], "")
        self.assertNotIn("PRIVATE_", json.dumps(first))
        self.assertEqual(self.request("poll")["run"], first)
        self.assertEqual(self.request("history")["history"], [first])
        a, b = first["workers"]
        self.assertEqual((a["model"], b["model"]), ("offline/model-1", ""))
        self.assertEqual((a["inputTokens"], a["cachedInputTokens"], a["outputTokens"]),
                         (17, 5, 7))
        self.assertEqual((a["result"], b["result"]), ("result-alpha", ""))
        self.assertIn("error", self.request("retry", runId="stale"))
        (self.base / "fail").unlink()
        second = self.request("retry", runId=first["runId"])["run"]
        self.assertNotEqual(second["runId"], first["runId"])
        self.assertEqual(second["status"], "succeeded")
        self.assertEqual(second["workers"][0], a)
        retried = second["workers"][1]
        self.assertEqual((retried["attempt"], retried["result"]), (2, "result-beta"))
        for field in ["inputTokens", "cachedInputTokens", "outputTokens"]:
            self.assertIsNone(retried[field])
        self.assertEqual(self.request("history")["history"], [second, first])
        self.assertEqual(self.request("poll")["run"], second)
        self.assertIsNone(self.request("poll", runId=first["runId"])["run"])
        self.assertIn("error", self.request("retry", runId=second["runId"]))
        self.assertEqual((self.base / "calls").read_text().splitlines(),
                         ["alpha", "beta", "beta"])

    def test_model_approval_isolation_and_corrupt_archive(self):
        altered = json.loads(json.dumps(self.approved))
        altered["staff"][0]["model"] = "different-model"
        self.assertIn("error", self.request("start", approved=altered))
        self.assertFalse((self.base / "calls").exists())
        run = self.request("start")["run"]
        self.assertEqual(run["status"], "succeeded")
        copy = shutil.copytree(self.root, self.base / "copy")
        self.assertEqual(self.request("history", root=copy)["history"], [])
        self.assertIsNone(self.request("poll", root=copy)["run"])
        snapshot = self.root / ".xopc/runs" / self.task / (run["runId"] + ".json")
        record = json.loads(snapshot.read_bytes())
        record["workers"][0]["result"] = "changed"
        snapshot.write_text(json.dumps(record))
        self.assertIn("error", self.request("history"))
        self.assertIn("error", self.request("poll"))


if __name__ == "__main__":
    unittest.main()
