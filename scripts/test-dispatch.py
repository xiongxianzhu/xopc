"""Exercise both native CLI paths without credentials, network or a real model."""
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

call = runpy.run_path(str(Path(__file__).with_name("test-abi.py")))["call"]


@unittest.skipUnless(os.name == "posix", "the local stand-in uses /bin/sh")
class Dispatch(unittest.TestCase):
    def test_separate_employees_and_context(self):
        with tempfile.TemporaryDirectory() as folder:
            vault = Path(folder) / "示例"
            vault.mkdir()
            fake = Path(folder) / "local stand-in"
            fake.write_text("""#!/bin/sh
set -eu
[ "$1" = exec ]
while [ "$#" -gt 1 ]; do
  if [ "$1" = --output-last-message ]; then
    cat > "$2"
    exit 0
  fi
  shift
done
exit 5
""")
            fake.chmod(0o700)
            with patch.dict(os.environ, {"XOPC_CODEX": str(fake)}):
                self.scenario(vault)

    def scenario(self, vault):
        state = call(op="opc", action="load", root=str(vault))["state"]

        def write(action, **fields):
            response = call(op="opc", root=str(vault), action=action,
                            version=state["version"], **fields)
            self.assertIn("state", response, response.get("error"))
            state.update(response["state"])

        write("company", company="春山", rules="保留事实依据")
        for code in ("ALPHA", "BETA"):
            write("skill", id="", name=code, prompt="私人指令-" + code)
            write("employee", id="", name=code, role="编辑", prompt="校对原文",
                  skillIds=[state["skills"][-1]["id"]])
        ids = [e["id"] for e in state["employees"]]
        write("team", id="", name="编辑部", lead=ids[0], members=ids, mode="review")
        write("assign", targetType="team", targetId=state["teams"][0]["id"],
              title="测试", brief="检查用词")
        task_id = state["tasks"][0]["id"]
        for i, name in enumerate(("ALPHA", "BETA")):
            task = state["tasks"][0]
            member = next(h for h in task["handoffs"] if h["employeeId"] == ids[i])
            before = (vault / ".xopc/company.json").read_bytes()
            response = call(op="dispatch", single=True, instructions=member["instructions"])
            self.assertEqual((vault / ".xopc/company.json").read_bytes(), before)
            draft = response["result"]
            self.assertIn("禁止委派", draft)
            self.assertIn("保留事实依据", draft)
            self.assertIn("私人指令-" + name, draft)
            self.assertNotIn("私人指令-" + ("ALPHA" if i else "BETA"), draft)
            self.assertNotIn("成员成果", draft)
            write("deliver", id=task_id, employeeId=ids[i], result=f"成员成果-{name}")

        data = call(op="opc", action="load", root=str(vault))["state"]["tasks"][0]
        self.assertEqual(data["status"], "assigned")
        self.assertEqual({h["result"] for h in data["handoffs"]},
                         {"成员成果-ALPHA", "成员成果-BETA"})
        team = call(op="dispatch", instructions=data["instructions"])["result"]
        self.assertIn("任务协调者", team)
        self.assertIn("私人指令-ALPHA", team)
        self.assertIn("私人指令-BETA", team)
        self.assertIn("error", call(op="dispatch", single="true", instructions="invalid"))


if __name__ == "__main__":
    unittest.main()
