"""Independent local company ABI tests. No CLI or model calls."""
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
import unittest

call = runpy.run_path(str(Path(__file__).with_name("test-abi.py")))["call"]


class CompanyABI(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve() / "测试公司"
        self.root.mkdir()
        self.file = self.root / ".xopc/company.json"
        self.state = self.request("load")["state"]

    def request(self, action, **fields):
        return call(op="opc", root=str(self.root), action=action,
                    version=fields.pop("version", getattr(self, "state", {}).get("version", 0)),
                    **fields)

    def write(self, action, **fields):
        response = self.request(action, **fields)
        self.assertIn("state", response)
        state = response["state"]
        self.assertEqual(self.state["version"] + 1, state["version"])
        self.assertEqual(self.request("load")["state"], state)
        self.state = state

    def reject(self, action, **fields):
        self.assertTrue(self.request(action, **fields)["error"])
        self.assertEqual(self.request("load")["state"], self.state)

    def assign(self):
        self.write("company", company="测试公司")
        templates = self.state["templates"]
        self.assertEqual(len({t["id"] for t in templates}), 26)
        writer = next(t for t in templates if "主笔" in t["role"])
        self.write("employee", **dict(writer, id=""))
        self.write("employee", id="", name="小吴", role="审稿员", prompt="核验标题")
        a, b = [e["id"] for e in self.state["employees"]]
        for members in [[], [a, a], [b], [a, "unknown"]]:
            self.reject("team", id="", name="编辑部", members=members, lead=a)
        self.write("team", id="", name="编辑部", members=[a, b], lead=a)
        self.write("assign", title="文案复核", brief="审阅介绍", targetType="team",
                   targetId=self.state["teams"][0]["id"])
        task = self.state["tasks"][0]
        self.assertEqual(task["status"], "assigned")
        for token in ["主笔", "小吴", "核验标题", "审阅介绍"]:
            self.assertIn(token, task["instructions"])
        self.write("employee", id=b, name="新名称", role="审稿员", prompt="新职责")
        self.assertEqual(task, self.state["tasks"][0])
        return task["id"]

    def test_employee_category_defaults_for_legacy_records(self):
        groups = {
            "xdev": "pm architect designer frontend backend qa reviewer",
            "xdrama": ("producer novelist screenwriter director character-designer scene-designer "
                       "storyboard video-prompter composer editor film-reviewer"),
            "general": "analyst artist automation growth ops researcher strategy writer",
        }
        expected = {f"xteam-{slug}": group for group, members in groups.items()
                    for slug in members.split()}
        self.assertEqual({t["id"]: t["category"] for t in self.state["templates"]}, expected)
        for role in ["架构师", "编剧", "品牌美术", "自定义岗位"]:
            self.write("employee", id="", name="同名员工", role=role, prompt="核对分类")
        before = self.file.read_bytes()
        self.assertTrue(all("category" not in e for e in json.loads(before)["employees"]))
        employees = self.request("load")["state"]["employees"]
        self.assertEqual([e["category"] for e in employees],
                         ["xdev", "xdrama", "general", "general"])
        self.assertEqual(self.file.read_bytes(), before)

    def test_employee_category_changes_are_scoped_to_id(self):
        profile = dict(name="小林", role="架构师", prompt="复核架构")
        self.write("employee", id="", **profile)
        self.write("employee", id="", **profile, category="general")
        first, second = self.state["employees"]
        self.assertEqual((first["category"], second["category"]), ("xdev", "general"))
        for invalid in ["", "XDEV", "other", None, 1]:
            self.reject("employee", id=second["id"], **profile, category=invalid)
        self.write("employee", id=second["id"], **profile, category="xdrama")
        self.write("employee", id=second["id"], **dict(profile, name="新名称"))
        self.assertEqual(self.state["employees"][0], first)
        edited = self.state["employees"][1]
        self.assertEqual((edited["id"], edited["name"], edited["category"]),
                         (second["id"], "新名称", "xdrama"))
        self.write("dismiss", id=first["id"])
        self.assertEqual(self.state["employees"], [edited])

    def test_hire_dismiss_and_rehire(self):
        profile = dict(id="", name="小陈", role="架构师", prompt="复核接口契约")
        self.write("employee", **profile)
        employee = self.state["employees"][0]["id"]
        self.reject("dismiss", id=employee, version=0)
        self.write("dismiss", id=employee)
        self.assertEqual(self.state["employees"], [])
        self.assertNotIn(employee, self.state.get("dismissedEmployees", {}))
        self.reject("dismiss", id=employee)
        self.write("employee", **profile)
        replacement = self.state["employees"][0]["id"]
        self.assertNotEqual(replacement, employee)
        self.write("assign", title="检查接口", brief="核对请求参数",
                   targetType="employee", targetId=replacement)
        self.reject("dismiss", id=replacement)
        self.write("submit", id=self.state["tasks"][0]["id"], result="已核对")
        submitted = self.state["tasks"][0]
        self.write("dismiss", id=replacement)
        self.assertEqual(self.state["employees"], [])
        self.assertEqual(self.state["dismissedEmployees"][replacement], profile["name"])
        self.assertEqual(self.state["tasks"][0], submitted)
        self.write("accept", id=submitted["id"], experience="优先核对必填字段")
        self.assertEqual(self.state["tasks"][0]["status"], "accepted")
        self.write("employee", **profile)
        self.assertNotIn(self.state["employees"][0]["id"], {employee, replacement})
        self.assertEqual(self.state["tasks"][0]["targetId"], replacement)

    def test_dismiss_respects_team_and_pending_handoffs(self):
        key = self.assign()
        team = self.state["teams"][0]
        lead, member = team["members"]
        self.write("team", id=team["id"], name=team["name"], lead=lead, members=[lead])
        self.reject("dismiss", id=member)
        self.write("submit", id=key, result="审校完成")
        self.reject("dismiss", id=lead)
        self.write("dismiss", id=member)
        self.assertEqual([person["id"] for person in self.state["employees"]], [lead])
        self.write("accept", id=key, experience="核实标题")
        self.assertIn(member, [row["employeeId"] for row in self.state["tasks"][0]["handoffs"]])

    def test_skills_modes_references_and_delivery(self):
        previous = self.assign()
        team = self.state["teams"][0]
        a, b = team["members"]
        self.write("company", company="工作室", direction="产品审校", goal="短句清晰", rules="保留证据")
        self.reject("skill", id="", name="核验", prompt=" ")
        self.write("skill", id="", name="核验", prompt="独立核验事实")
        skill = self.state["skills"][0]["id"]
        profile = dict(id=a, name="甲", role="撰稿人", prompt="整理内容", bio="采访经验")
        self.reject("employee", **profile, skillIds=["missing"])
        self.write("employee", **profile, skillIds=[skill])
        options = dict(id=team["id"], name="编辑部", lead=a, members=[a, b],
                       duty="核对原稿", workflow="先撰稿后校审")
        self.reject("team", **options, mode="unknown")
        job = dict(title="成稿", brief="更新描述", targetType="team", targetId=team["id"],
                   referenceIds=[previous])
        self.reject("assign", **job)
        self.write("submit", id=previous, result="校对完成")
        self.reject("assign", **job)
        self.write("accept", id=previous, experience="先查原始资料")
        for mode in ["lead", "sequence", "parallel", "review", "custom"]:
            self.write("team", **options, mode=mode)
            self.write("assign", **job)
            task = self.state["tasks"][-1]
            self.assertEqual(task["referenceIds"], [previous])
            for token in ["产品审校", "短句清晰", "保留证据", "核对原稿", "先撰稿后校审",
                          "先查原始资料", "采访经验", "独立核验事实"]:
                self.assertIn(token, task["instructions"])
            rows = {h["employeeId"]: h for h in task["handoffs"]}
            self.assertEqual(set(rows), {a, b})
            self.assertIn("独立核验事实", rows[a]["instructions"])
            self.assertNotIn("独立核验事实", rows[b]["instructions"])
        self.write("skill", id=skill, name="核验", prompt="更新后的要求")
        self.assertEqual(self.state["tasks"][-1], task)
        key = task["id"]
        self.reject("deliver", id=key, employeeId="unknown", result="错误")
        self.reject("deliver", id=key, employeeId=a, result=" ")
        self.write("deliver", id=key, employeeId=a, result="甲的成果")
        pending = self.state["tasks"][-1]
        self.assertEqual(pending["status"], "assigned")
        self.assertEqual({h["employeeId"]: h["result"] for h in pending["handoffs"]},
                         {a: "甲的成果", b: ""})
        self.reject("accept", id=key, experience="提前")
        self.write("submit", id=key, result="汇总完成")
        self.reject("deliver", id=key, employeeId=b, result="迟交")
        self.write("accept", id=key, experience="校对经验")
        self.reject("deliver", id=key, employeeId=a, result="改写")
        self.assertEqual(self.state["tasks"][-1]["handoffs"], pending["handoffs"])
        other = self.root.parent / "空白工作区"
        other.mkdir()
        blank = call(op="opc", root=str(other), action="load", version=0)["state"]
        self.assertEqual(blank["skills"], [])
        self.assertEqual(blank["tasks"], [])

    def test_legacy_company_reopen(self):
        key = self.assign()
        old = json.loads(self.file.read_bytes())
        for row, fields in [(old, ["direction", "goal", "rules", "skills"]),
                            (old["teams"][0], ["mode", "duty", "workflow"]),
                            (old["tasks"][0], ["referenceIds", "handoffs"])]:
            for field in fields:
                row.pop(field, None)
        for person in old["employees"]:
            person.pop("bio", None)
            person.pop("skillIds", None)
        data = json.dumps(old).encode()
        self.file.write_bytes(data)
        self.state = self.request("load")["state"]
        self.assertEqual(self.file.read_bytes(), data)
        self.assertEqual(self.state["teams"][0]["mode"], "lead")
        self.assertEqual(self.state["skills"], [])
        self.assertEqual(self.state["tasks"][0]["handoffs"], [])
        self.write("submit", id=key, result="旧任务汇总")
        self.write("accept", id=key, experience="旧任务经验")

    def test_company_default_and_persisted_names(self):
        self.assertEqual(self.state["company"], "xx公司")
        self.assertEqual(self.state["version"], 0)
        self.reject("company", company="  \t　")
        for name in ["新名称工作室", "我的公司"]:
            with self.subTest(name=name):
                self.write("company", company=name)
                self.assertEqual(self.request("load")["state"]["company"], name)
                self.reject("company", company="　 ")
                self.assertEqual(self.request("load")["state"]["company"], name)

    def test_accept_and_recover(self):
        key = self.assign()
        self.reject("accept", id=key, experience="提前验收")
        self.reject("submit", id=key, result=" ")
        self.write("submit", id=key, result="交付内容")
        self.assertEqual(self.state["tasks"][0]["status"], "submitted")
        self.assertEqual(call(op="load", root=str(self.root))["notes"], [])
        before = self.file.read_bytes()
        note = self.root / f"20-项目/xopc/经验/{key}.md"
        note.parent.mkdir(parents=True, exist_ok=True)
        note.write_bytes(b"unrelated")
        data = dict(id=key, experience="核对标点")
        self.reject("accept", **data)
        self.assertEqual(note.read_bytes(), b"unrelated")
        note.rename(note.with_suffix(".bak"))
        self.write("accept", **data)
        accepted = self.state
        self.assertEqual(accepted["tasks"][0]["status"], "accepted")
        # Simulate interruption after Markdown persisted but before state commit.
        self.file.write_bytes(before)
        self.state = self.request("load")["state"]
        self.write("accept", **data)
        self.assertEqual(self.state, accepted)
        self.reject("accept", **data)
        self.reject("submit", id=key, result="回退")
        notes = call(op="load", root=str(self.root))["notes"]
        self.assertEqual(1, len(notes))
        hits = call(op="search", notes=notes, query="核对标点", project="xopc")["notes"]
        self.assertEqual(hits, notes)
        self.assertIn(key, hits[0]["content"])

    def test_validation_isolation_and_corrupt_state(self):
        self.reject("company", company=" ")
        self.reject("employee", id="", name="甲", role="编辑", prompt="")
        self.assign()
        self.reject("company", version=0, company="不应写入")
        other = self.root.parent / "第二家公司"
        other.mkdir()
        state = call(op="opc", root=str(other), action="load", version=0)["state"]
        self.assertEqual(state["version"], 0)
        for field in ["employees", "tasks", "teams"]:
            self.assertEqual(state[field], [])
        self.file.write_bytes(b"{")
        self.assertIn("error", self.request("load"))
        self.assertIn("error", self.request("company", company="覆盖", version=0))
        self.assertEqual(self.file.read_bytes(), b"{")


if __name__ == "__main__":
    unittest.main()
