use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString},
    fs,
    path::Path,
};
use xopc_core::{xm_call, xm_free};

fn call(root: &Path, mut req: Value) -> Value {
    req["root"] = json!(root);
    req["op"] = json!("opc");
    let text = CString::new(req.to_string()).unwrap();
    unsafe {
        let response = xm_call(text.as_ptr());
        assert!(!response.is_null());
        let data = serde_json::from_slice(CStr::from_ptr(response).to_bytes()).unwrap();
        xm_free(response);
        data
    }
}
fn ok(root: &Path, request: Value, version: u64) -> Value {
    let value = call(root, request);
    assert_eq!(value["state"]["version"], version, "{value}");
    value["state"].clone()
}
#[test]
fn lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let initial = ok(d, json!({"action":"load"}), 0);
    assert_eq!(initial["templates"].as_array().unwrap().len(), 26);
    assert_eq!(initial["company"], "xx公司");
    assert!(!d.join(".xopc").exists());
    ok(
        d,
        json!({"action":"company","version":0,"company":"示例"}),
        1,
    );
    assert_eq!(ok(d, json!({"action":"load"}), 1)["company"], "示例");
    let add =
        json!({"action":"employee","id":"","name":"林","role":"写作","prompt":"编写","version":1});
    ok(d, add.clone(), 2);
    assert!(call(d, add)["error"].is_string());
    ok(
        d,
        json!({"action":"employee","version":2,"id":"","name":"杜","role":"复核","prompt":"检查"}),
        3,
    );
    for members in [vec![], vec!["e2", "e2"], vec!["e3"], vec!["e2", "missing"]] {
        assert!(call(d,json!({"action":"team","version":3,"id":"","name":"小组","lead":"e2","members":members}))["error"].is_string());
    }
    ok(
        d,
        json!({"action":"team","version":3,"id":"","name":"小组","lead":"e2","members":["e3","e2"]}),
        4,
    );
    let assigned = ok(
        d,
        json!({"action":"assign","version":4,"title":"写稿","brief":"要求","targetType":"team","targetId":"g4"}),
        5,
    );
    let frozen = assigned["tasks"][0]["instructions"].as_str().unwrap();
    for expected in [
        "林",
        "杜",
        "写作",
        "复核",
        "小组",
        "要求",
        "检查",
        "编写",
        "子智能体",
        "主会话",
        "负责人",
    ] {
        assert!(frozen.contains(expected))
    }
    let updated = ok(
        d,
        json!({"action":"employee","version":5,"id":"e2","name":"新","role":"写作","prompt":"改写"}),
        6,
    );
    assert_eq!(updated["tasks"][0]["instructions"], frozen);
    assert!(
        call(
            d,
            json!({"action":"accept","version":6,"id":"t5","experience":"先验收"})
        )["error"]
            .is_string()
    );
    ok(
        d,
        json!({"action":"submit","version":6,"id":"t5","result":"稿件"}),
        7,
    );
    let file = d.join(".xopc/company.json");
    let before = fs::read(&file).unwrap();
    let accept = json!({"action":"accept","version":7,"id":"t5","experience":"重要经验"});
    let accepted = ok(d, accept.clone(), 8);
    let note = d.join("20-项目/xopc/经验/t5.md");
    assert!(fs::read_to_string(&note).unwrap().contains("重要经验"));
    assert_eq!(accepted["tasks"][0]["status"], "accepted");
    assert!(
        call(
            d,
            json!({"action":"submit","version":8,"id":"t5","result":"再提交"})
        )["error"]
            .is_string()
    );
    // Simulate interruption after the note was written, before the state replacement.
    fs::write(&file, &before).unwrap();
    assert_eq!(ok(d, accept.clone(), 8), accepted);
    fs::write(&file, &before).unwrap();
    fs::write(&note, "用户修改").unwrap();
    assert!(call(d, accept)["error"].is_string());
    assert_eq!(fs::read(file).unwrap(), before);
    assert_eq!(fs::read_to_string(note).unwrap(), "用户修改");
}
#[test]
fn invalid_state_and_link() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let dir = d.join(".xopc");
    fs::create_dir(&dir).unwrap();
    let req = json!({"action":"company","version":0,"company":"新"});
    let path = dir.join("company.json");
    fs::write(&path, "{").unwrap();
    assert!(call(d, req.clone())["error"].is_string());
    assert_eq!(fs::read_to_string(&path).unwrap(), "{");
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), other.path().join(".xopc")).unwrap();
        assert!(call(other.path(), req)["error"].is_string());
        assert!(!outside.path().join("company.json").exists());
    }
}
#[test]
fn simultaneous_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|i| {
                scope.spawn(move || {
                    call(
                        d,
                        json!({"action":"company","version":0,"company":format!("案例{i}")}),
                    )
                })
            })
            .collect();
        let count = handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .filter(|r| r["state"]["version"] == 1)
            .count();
        assert_eq!(count, 1);
    });
}

#[test]
fn preserves_existing_company_name() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let file = d.join(".xopc/company.json");
    fs::create_dir(d.join(".xopc")).unwrap();
    let existing =
        json!({"company":"我的公司","version":1,"employees":[],"teams":[],"tasks":[]}).to_string();
    fs::write(&file, &existing).unwrap();
    let existing_state = ok(d, json!({"action":"load"}), 1);
    assert_eq!(existing_state["company"], "我的公司");
    assert_eq!(existing_state["logo"], "");
    assert_eq!(fs::read_to_string(file).unwrap(), existing);
}

#[test]
fn company_logo_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let small = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==";
    let other = "iVBORw0KGgoAAAANSUhEUgAAAgAAAAABCAAAAACN0EmqAAAADklEQVR4nGNgGAUjGgAAAgEAAcGkDAgAAAAASUVORK5CYII=";
    let wide = "iVBORw0KGgoAAAANSUhEUgAAAgEAAAABCAAAAABiEiKUAAAADklEQVR4nGNgGAUjGwAAAgIAAWWVueUAAAAASUVORK5CYII=";
    let request = |version: u64, name: &str, logo: Value| json!({"action":"company","version":version,"company":name,"logo":logo});
    assert_eq!(ok(d, json!({"action":"load"}), 0)["logo"], "");
    ok(d, request(0, "示例", json!(small)), 1);
    assert_eq!(ok(d, json!({"action":"load"}), 1)["logo"], small);
    let renamed = ok(
        d,
        json!({"action":"company","version":1,"company":"新名字"}),
        2,
    );
    assert_eq!(renamed["logo"], small);
    let file = d.join(".xopc/company.json");
    let snapshot = fs::read(&file).unwrap();
    assert!(
        call(d, request(1, "过期", json!("")))["error"]
            .as_str()
            .unwrap()
            .contains("版本冲突")
    );
    assert_eq!(fs::read(&file).unwrap(), snapshot);
    for bad in [
        json!(null),
        json!(wide),
        json!("a".repeat(524292)),
        json!("aGVsbG8="),
        json!(format!("data:image/png;base64,{small}")),
        json!(format!("{small}!!!!")),
        json!(&small[..44]),
        json!(small.replace('G', "!")),
    ] {
        assert!(call(d, request(2, "无效", bad))["error"].is_string());
    }
    let after = ok(d, json!({"action":"load"}), 2);
    assert_eq!(after["company"], "新名字");
    assert_eq!(after["logo"], small);
    ok(d, request(2, "替换", json!(other)), 3);
    assert_eq!(ok(d, json!({"action":"load"}), 3)["logo"], other);
    ok(d, request(3, "重置", json!("")), 4);
    assert_eq!(ok(d, json!({"action":"load"}), 4)["logo"], "");
    let disk: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert!(disk.get("logo").is_none());
}

#[test]
fn skills_references_and_delivery() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let write = |version: u64, mut req: Value| {
        req["version"] = json!(version);
        ok(root, req, version + 1)
    };
    let reject = |version: u64, mut req: Value| {
        req["version"] = json!(version);
        assert!(call(root, req)["error"].is_string());
        ok(root, json!({"action":"load"}), version);
    };
    write(
        0,
        json!({"action":"company","company":"公司","direction":"业务方向","goal":"季度目标","rules":"必须保密"}),
    );
    write(
        1,
        json!({"action":"skill","id":"","name":"技能甲","prompt":"专属能力甲"}),
    );
    let employee = json!({"action":"employee","id":"","name":"张","role":"角色甲","prompt":"专属甲","bio":"简介甲","skillIds":["s2"]});
    for ids in [json!(["missing"]), json!(["s2", "s2"]), json!(null)] {
        let mut bad = employee.clone();
        bad["skillIds"] = ids;
        reject(2, bad);
    }
    write(2, employee);
    write(
        3,
        json!({"action":"employee","id":"","name":"张","role":"角色乙","prompt":"专属乙"}),
    );
    let team = json!({"action":"team","id":"","name":"团队","lead":"e3","members":["e3","e4"],"duty":"团队职责甲","mode":"sequence","workflow":"流程甲"});
    let mut invalid = team.clone();
    invalid["mode"] = json!("unknown");
    reject(4, invalid);
    write(4, team);
    let assign = json!({"action":"assign","targetType":"team","targetId":"g5","title":"新任务","brief":"新要求"});
    write(5, assign.clone());
    let mut with_refs = assign.clone();
    with_refs["referenceIds"] = json!(["t6"]);
    reject(6, with_refs.clone());
    write(6, json!({"action":"submit","id":"t6","result":"敏感成果"}));
    reject(7, with_refs.clone());
    write(
        7,
        json!({"action":"accept","id":"t6","experience":"引用经验甲"}),
    );
    let mut duplicate = with_refs.clone();
    duplicate["referenceIds"] = json!(["t6", "t6"]);
    reject(8, duplicate);
    write(
        8,
        json!({"action":"employee","id":"e3","name":"张","role":"角色甲","prompt":"新版甲"}),
    );
    write(
        9,
        json!({"action":"team","id":"g5","name":"团队","lead":"e3","members":["e3","e4"]}),
    );
    write(10, json!({"action":"company","company":"改名"}));
    let state = write(11, with_refs);
    let task = &state["tasks"][1];
    assert_eq!(task["referenceIds"], json!(["t6"]));
    let first = &task["handoffs"][0];
    let second = &task["handoffs"][1];
    assert_eq!(first["employeeId"], "e3");
    assert_eq!(second["employeeId"], "e4");
    for field in [
        &task["instructions"],
        &first["instructions"],
        &second["instructions"],
    ] {
        let prompt = field.as_str().unwrap();
        for expected in [
            "业务方向",
            "季度目标",
            "必须保密",
            "团队职责甲",
            "sequence",
            "流程甲",
            "引用经验甲",
        ] {
            assert!(prompt.contains(expected), "{expected}");
        }
        assert!(!prompt.contains("敏感成果"));
    }
    for expected in ["新版甲", "简介甲", "专属能力甲"] {
        assert!(first["instructions"].as_str().unwrap().contains(expected));
        assert!(!second["instructions"].as_str().unwrap().contains(expected));
    }
    assert!(!first["instructions"].as_str().unwrap().contains("专属乙"));
    write(
        12,
        json!({"action":"skill","id":"s2","name":"改名","prompt":"改变能力"}),
    );
    let latest = write(13, assign);
    assert_eq!(latest["tasks"][1], *task);
    let prompt = latest["tasks"][2]["instructions"].as_str().unwrap();
    assert!(!prompt.contains("引用经验甲"));
    assert!(prompt.contains("改变能力"));
    let mut deliver = json!({"action":"deliver","id":"t12","employeeId":"unknown","result":"初稿"});
    reject(14, deliver.clone());
    deliver["employeeId"] = json!("e4");
    write(14, deliver.clone());
    deliver["result"] = json!("定稿");
    write(15, deliver.clone());
    let refreshed = ok(root, json!({"action":"load"}), 16);
    let updated = &refreshed["tasks"][1];
    assert_eq!(updated["status"], "assigned");
    assert_eq!(updated["handoffs"][1]["result"], "定稿");
    assert_eq!(updated["handoffs"][0]["result"], "");
    write(16, json!({"action":"submit","id":"t12","result":"汇总"}));
    reject(17, deliver);
}

#[test]
fn legacy_handoff_cannot_be_inferred_from_name() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".xopc")).unwrap();
    let old = json!({"company":"旧公司","version":2,"employees":[{"id":"e1","name":"员工","role":"岗位","prompt":"提示"}],
        "teams":[],"tasks":[{"id":"t2","title":"任务","brief":"简述","targetType":"employee","targetId":"e1","instructions":"历史指令","handoffs":[{"name":"员工","instructions":"历史交接"}],"status":"assigned","result":"","experience":""}]});
    fs::write(root.join(".xopc/company.json"), old.to_string()).unwrap();
    let state = ok(root, json!({"action":"load"}), 2);
    assert_eq!(state["tasks"][0]["handoffs"][0]["employeeId"], "");
    assert_eq!(state["skills"], json!([]));
    assert!(
        call(
            root,
            json!({"action":"deliver","id":"t2","version":2,"employeeId":"e1","result":"试图匹配"})
        )["error"]
            .is_string()
    );
    let submitted = ok(
        root,
        json!({"action":"submit","id":"t2","version":2,"result":"汇总"}),
        3,
    );
    assert_eq!(
        submitted["tasks"][0]["handoffs"][0]["instructions"],
        "历史交接"
    );
}
