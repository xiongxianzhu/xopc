"""Exercise Skill import and employee snapshots in an isolated user home."""
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
import zipfile

call = runpy.run_path(str(Path(__file__).with_name("test-abi.py")))["call"]


class LocalSkills(unittest.TestCase):
    def setUp(self):
        home = Path.home().resolve()
        self.assertEqual(home, Path(os.environ["XOPC_TEST_HOME"]).resolve())
        self.skills = home / ".agents" / "skills"
        listing = call(op="skills", action="list")
        self.assertEqual(Path(listing["directory"]).resolve(), self.skills)
        self.root = home / self._testMethodName
        self.root.mkdir()
        self.version = 0

    def package(self, name, body):
        path = self.root / name
        (path / "references").mkdir(parents=True)
        (path / "references" / "guide.md").write_text("Reference", encoding="utf-8")
        (path / "SKILL.md").write_text(
            f"---\nname: {name}\ndescription: 示例技能\n---\n# 操作\n{body}\n", encoding="utf-8")
        return path

    def opc(self, action, **fields):
        reply = call(op="opc", action=action, root=str(self.root), version=self.version, **fields)
        self.assertIn("state", reply, reply.get("error"))
        self.version = reply["state"]["version"]
        return reply["state"]

    def install(self, path):
        result = call(op="skills", action="import", path=str(path))
        self.assertIn("imported", result, result.get("error"))
        self.assertEqual(Path(result["directory"]).resolve(), self.skills)
        return result

    def test_directory_snapshot_and_binding_lifecycle(self):
        package = self.package("qa-local", "Initial instructions")
        local = "local:qa-local"
        listing = self.install(package)["skills"]
        skill = next(s for s in listing if s["id"] == local)
        self.assertEqual((skill["name"], skill["description"]), ("qa-local", "示例技能"))
        self.assertNotIn("prompt", skill)
        installed = self.skills / "qa-local"
        self.assertFalse(installed.is_symlink())
        self.assertTrue((installed / "references" / "guide.md").is_file())
        self.assertIn("error", call(op="skills", action="import", path=str(package)))
        self.assertEqual(self.opc("load")["skills"], [])
        fields = dict(name="甲", role="审稿", prompt="核查", skillIds=[local], localSkillIds=[local])
        state = self.opc("employee", id="", **fields)
        first = state["employees"][0]["id"]
        self.assertEqual(len(state["skills"]), 1)
        state = self.opc("assign", title="核对", brief="检查稿件", targetType="employee", targetId=first)
        original = state["tasks"][0]["instructions"]
        self.assertIn("Initial instructions", original)
        path = installed / "SKILL.md"
        path.write_text(path.read_text(encoding="utf-8").replace("Initial", "Updated"), encoding="utf-8")
        self.assertIn("Initial instructions", self.opc("load")["skills"][0]["prompt"])
        state = self.opc("employee", id=first, **fields)
        self.assertIn("Updated instructions", state["skills"][0]["prompt"])
        self.assertEqual(original, state["tasks"][0]["instructions"])
        state = self.opc("employee", id="", **dict(fields, name="乙"))
        second = state["employees"][1]["id"]
        installed.rename(self.root / "removed")
        self.assertNotIn(local, [s["id"] for s in call(op="skills", action="list")["skills"]])
        self.assertEqual(len(self.opc("load")["skills"]), 1)
        unbind = dict(fields, skillIds=[], localSkillIds=[])
        self.assertEqual(len(self.opc("employee", id=first, **unbind)["skills"]), 1)
        self.assertEqual(self.opc("employee", id=second, **unbind)["skills"], [])

    def test_zip_and_invalid_requests(self):
        package = self.package("qa-zip", "Zip instructions")
        archive = self.root / "skill.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            for source in package.rglob("*"):
                if source.is_file():
                    z.write(source, source.relative_to(self.root))
        self.install(archive)
        self.assertTrue((self.skills / "qa-zip" / "references" / "guide.md").is_file())
        self.assertIn("error", call(op="skills", action="import", path=str(archive)))
        for ids, selected in [([], ["local:qa-zip"]), (["local:../qa-zip"], ["local:../qa-zip"]),
                              (["local:missing"], ["local:missing"]), (["local:qa-zip"], ["local:qa-zip"] * 2)]:
            result = call(op="opc", root=str(self.root), version=0, action="employee", id="",
                          name="甲", role="编辑", prompt="审稿", skillIds=ids, localSkillIds=selected)
            self.assertIn("error", result)
            self.assertFalse((self.root / ".xopc/company.json").exists())


if __name__ == "__main__":
    if sys.argv[1:] == ["--isolated"]:
        sys.argv.pop()
        unittest.main()
    else:
        with tempfile.TemporaryDirectory() as temp:
            home = str(Path(temp).resolve())
            env = dict(os.environ, HOME=home, USERPROFILE=home, LOCALAPPDATA=home, XOPC_TEST_HOME=home)
            subprocess.run([sys.executable, __file__, "--isolated"], env=env, check=True)
