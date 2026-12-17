"""Release ABI test for reviewed experience shared via a local bare repository."""
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch

call = runpy.run_path(str(Path(__file__).with_name("test-abi.py")))["call"]


@unittest.skipUnless(os.name == "posix", "the fake executor uses /bin/sh")
class Experience(unittest.TestCase):
    def setUp(self):
        # Keep Git worktrees outside the source checkout even when TMPDIR points inside it.
        temp = tempfile.TemporaryDirectory(dir="/tmp")
        self.addCleanup(temp.cleanup)
        base = Path(temp.name).resolve()
        self.a, self.b, self.remote = base / "甲", base / "乙", base / "经验.git"
        self.a.mkdir()
        self.b.mkdir()
        fake = base / "fake codex"
        fake.write_text("""#!/bin/sh
set -eu
[ "$1" = exec ]
while [ "$#" -gt 1 ]; do
    if [ "$1" = --output-last-message ]; then
        cat > "$0.input"
        echo '对照原文复核' > "$2"
        exit 0
    fi
    shift
done
exit 1
""", encoding="utf-8")
        fake.chmod(0o700)
        self.prompt = base / "fake codex.input"
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        env.update(HOME=str(base), TMPDIR=str(base), XOPC_CODEX=str(fake),
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                   GIT_ALLOW_PROTOCOL="file", GIT_TERMINAL_PROMPT="0")
        isolated = patch.dict(os.environ, env, clear=True)
        isolated.start()
        self.addCleanup(isolated.stop)
        subprocess.run(["git", "init", "-q", "--bare", "--template=", "-b", "main",
                        str(self.remote)], cwd=base, check=True, timeout=15)
        for root in (self.a, self.b):
            self.git(root, "init", remoteUrl=str(self.remote))

    def git(self, root, action, **fields):
        status = call(op="memoryGit", action="status", root=str(root))
        self.assertIn("token", status)
        reply = call(op="memoryGit", root=str(root), action=action, token=status["token"], **fields)
        self.assertIn("message", reply)

    def write(self, root, action, **fields):
        state = call(op="opc", root=str(root), action="load")["state"]
        reply = call(op="opc", root=str(root), action=action, version=state["version"], **fields)
        self.assertIn("state", reply)
        return reply["state"]

    def test_review_sync_and_reuse(self):
        for name in ("甲", "乙"):
            state = self.write(self.a, "employee", id="", name=name, role="编辑", prompt="PRIVATE_ROLE")
        ids = [e["id"] for e in state["employees"]]
        state = self.write(self.a, "team", id="", name="校对", members=ids, lead=ids[0], mode="review")
        state = self.write(self.a, "assign", targetType="team", targetId=state["teams"][0]["id"],
                           title="校对报告", brief="复核来源")
        task = state["tasks"][0]["id"]
        summary = dict(op="opc", action="summarize", root=str(self.a), id=task)
        self.assertIn("error", call(**summary, version=state["version"]))
        for employee in ids:
            self.write(self.a, "deliver", id=task, employeeId=employee, result="依据-" + employee)
        state = self.write(self.a, "submit", id=task, result="汇总结果")
        version = state["version"]
        self.assertIn("error", call(**summary, version=version - 1))
        self.assertFalse(self.prompt.exists())
        company = self.a / ".xopc/company.json"
        before = company.read_bytes()
        draft = call(**summary, version=version)["result"]
        self.assertEqual(draft.strip(), "对照原文复核")
        prompt = self.prompt.read_text(encoding="utf-8")
        for marker in ["汇总结果", *["依据-" + employee for employee in ids]]:
            self.assertIn(marker, prompt)
        self.assertNotIn("PRIVATE_ROLE", prompt)
        self.assertEqual(company.read_bytes(), before)
        self.assertEqual(call(op="load", root=str(self.a))["notes"], [])

        reviewed = draft.strip() + "，记录核验日期"
        state = self.write(self.a, "accept", id=task, experience=reviewed)
        path = state["tasks"][0]["experiencePath"]
        note = (self.a / path).read_text(encoding="utf-8")
        self.assertIn(reviewed, note)
        self.assertNotIn("汇总结果", note)
        self.assertIn("error", call(**summary, version=state["version"]))
        self.git(self.a, "push")
        self.git(self.b, "pull")
        self.assertFalse((self.b / ".xopc/company.json").exists())
        self.assertEqual((self.b / path).read_text(encoding="utf-8"), note)
        other = self.write(self.b, "employee", id="", name="丙", role="主笔", prompt="起草")
        job = dict(targetType="employee", targetId=other["employees"][0]["id"],
                   title="引用已验收经验", brief="整理资料")
        for paths in [[path, path], ["../甲/.xopc/company.json"], ["missing.md"]]:
            self.assertIn("error", call(op="opc", root=str(self.b), action="assign",
                                        version=other["version"], memoryPaths=paths, **job))
        result = self.write(self.b, "assign", memoryPaths=[path], **job)["tasks"][0]
        for text in [result["instructions"], result["handoffs"][0]["instructions"]]:
            self.assertIn(reviewed, text)
            self.assertIn(path, text)
            self.assertNotIn("PRIVATE_ROLE", text)


if __name__ == "__main__":
    unittest.main()
