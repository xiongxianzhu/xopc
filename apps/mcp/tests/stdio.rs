use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::tempdir;

fn request(id: usize, name: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","method":"tools/call","id":id,"params":{"name":name,"arguments":args}})
}

fn run(dir: &Path, args: &[&str], lines: Vec<Value>) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_xopc-mcp"))
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for line in lines {
        writeln!(input, "{line}").unwrap()
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}
fn result(resp: &Value) -> Value {
    assert_eq!(resp["result"]["isError"], false, "{resp}");
    serde_json::from_str(resp["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}
#[test]
fn initialize_and_readonly() {
    let tmp = tempdir().unwrap();
    let out = run(
        tmp.path(),
        &[],
        vec![
            json!({"jsonrpc":"2.0","id":"test","method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            request(
                3,
                "xopc_save_memory",
                json!({"title":"记录","content":"原文"}),
            ),
            request(4, "xopc_list_employees", json!({})),
            request(5, "xopc_get_employee", json!({"id":"xteam-backend"})),
        ],
    );
    assert_eq!(out.len(), 6);
    assert_eq!(out[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(out[0]["id"], "test");
    assert_eq!(out[1]["result"], json!({}));
    assert_eq!(out[2]["result"]["tools"].as_array().unwrap().len(), 7);
    assert!(out[3].get("error").is_some());
    assert_eq!(result(&out[4])["templates"].as_array().unwrap().len(), 26);
    assert_eq!(result(&out[5])["employee"]["id"], "xteam-backend");
    assert_eq!(result(&out[5])["employee"]["category"], "xdev");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}
#[test]
fn discover_read_merge_and_refuse_stale_or_out_of_scope_edits() {
    use std::io::{BufRead, BufReader};
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("20-项目/演示");
    fs::create_dir_all(&project).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_xopc-mcp"))
        .arg("--workspace")
        .arg(root)
        .args(["--client", "workbuddy", "--allow-edit", "--project", "演示"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut send = |req: Value| {
        writeln!(input, "{req}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let init = send(
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
    );
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("记住")
    );
    let list = request(1, "xopc_list_memory", json!({}));
    assert_eq!(result(&send(list.clone()))["total"], 0);
    let relative = "20-项目/演示/发布偏好.md";
    let path = root.join(relative);
    fs::write(&path, "# 发布偏好\n保留原文").unwrap();
    fs::write(root.join("其他.md"), "范围外").unwrap();
    assert_eq!(result(&send(list))["notes"][0]["path"], relative);
    let read = request(2, "xopc_read_memory", json!({"path":relative}));
    let edit = |name: &str, rev: Value| {
        request(
            3,
            "xopc_update_memory",
            json!({"path":name,"revision":rev,"content":"# 发布偏好\n保留原文\n用中文写说明"}),
        )
    };
    let token = result(&send(read.clone()))["revision"].clone();
    assert!(token.is_string());
    for other in ["其他.md", "20-项目/演示/不存在.md", "../发布偏好.md"] {
        assert_eq!(send(edit(other, token.clone()))["result"]["isError"], true);
    }
    fs::write(&path, "# 发布偏好\n保留原文\n并发修改").unwrap();
    assert_eq!(send(edit(relative, token))["result"]["isError"], true);
    assert!(fs::read_to_string(&path).unwrap().contains("并发修改"));
    let latest = result(&send(read));
    let mut req = edit(relative, latest["revision"].clone());
    req["params"]["arguments"]["content"] = json!("# 发布偏好\n保留原文\n并发修改\n用中文写说明");
    assert_eq!(result(&send(req.clone()))["updated"], true);
    assert_eq!(send(req)["result"]["isError"], true);
    assert_eq!(fs::read_dir(&project).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(root.join("其他.md")).unwrap(), "范围外");
    drop(input);
    assert!(child.wait().unwrap().success());
    let next = run(
        root,
        &["--client", "claude"],
        vec![request(
            4,
            "xopc_search_memory",
            json!({"query":"用中文写说明"}),
        )],
    );
    assert_eq!(result(&next[0])["total"], 1);
}

#[test]
fn employee_models_are_resolved_for_each_client_without_leaking_avatars() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".xopc")).unwrap();
    let avatar = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=";
    let state = json!({"company":"示例","version":2,"employees":[{"id":"e1","role":"设计","name":"甲","prompt":"整理","model":"base","avatar":avatar,
        "toolModels":{"codex":"chat-model","claude":"inherit","gemini":"gem-model","trae":"ide-model","qoder":"q-model","workbuddy":"w-model","zcode":"z-model","antigravity":"a-model","cursor":"g-model"}}],
        "teams":[{"id":"g2","name":"设计组","lead":"e1","members":["e1"]}],"tasks":[]});
    fs::write(root.join(".xopc/company.json"), state.to_string()).unwrap();
    for (client, model) in [
        ("codex", "chat-model"),
        ("claude", ""),
        ("gemini", "gem-model"),
        ("trae", "ide-model"),
        ("trae_cn", "ide-model"),
        ("qoder", "q-model"),
        ("workbuddy", "w-model"),
        ("zcode", "z-model"),
        ("antigravity", "a-model"),
        ("cursor", "g-model"),
        ("", "base"),
    ] {
        let flags = ["--client", client];
        let out = run(
            root,
            if client.is_empty() { &[] } else { &flags },
            vec![
                request(1, "xopc_list_employees", json!({})),
                request(2, "xopc_get_employee", json!({"id":"e1"})),
                request(3, "xopc_get_team", json!({"id":"g2"})),
            ],
        );
        assert_eq!(result(&out[0])["employees"][0]["model"], model);
        assert_eq!(result(&out[1])["employee"]["model"], model);
        assert_eq!(result(&out[2])["members"][0]["model"], model);
        let raw = json!(out).to_string();
        assert!(!raw.contains("toolModels") && !raw.contains("avatar") && !raw.contains(avatar));
    }
}

#[test]
fn project_and_path_isolation() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for path in ["20-项目/A/sub", "A", "B", ".hidden"] {
        fs::create_dir_all(root.join(path)).unwrap()
    }
    fs::write(root.join("20-项目/A/sub/n.md"), "正文").unwrap();
    fs::write(root.join("A/title.md"), "正文").unwrap();
    fs::write(root.join("B/private.md"), "正文秘密").unwrap();
    fs::write(root.join("B/broken.md"), [0xff]).unwrap();
    fs::write(root.join(".hidden/n.md"), "正文秘密").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("B"), root.join("A/link")).unwrap();
    let mut reqs = vec![
        request(1, "xopc_search_memory", json!({"query":"正文"})),
        request(2, "xopc_read_memory", json!({"path":"20-项目/A/sub/n.md"})),
        request(
            3,
            "xopc_search_memory",
            json!({"query":"正文","project":"B"}),
        ),
    ];
    for path in [
        ".hidden/n.md",
        "A/../B/private.md",
        "B/private.md",
        "A/link/private.md",
        "/outside.md",
    ] {
        reqs.push(request(4, "xopc_read_memory", json!({"path":path})));
    }
    let out = run(root, &["--project", "A"], reqs);
    assert_eq!(result(&out[0])["total"], 2);
    assert_eq!(result(&out[1])["note"]["content"], "正文");
    assert!(out[2..].iter().all(|v| v["result"]["isError"] == true));
    assert!(!json!(out).to_string().contains("秘密"));
}
#[test]
fn memory_never_creates_deletes_or_follows_links() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let other = tempdir().unwrap();
    fs::write(other.path().join("secret.md"), "private").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(other.path(), root.join("linked")).unwrap();
    fs::write(root.join("AGENTS.md"), "规则").unwrap();
    for flags in [vec![], vec!["--allow-write"], vec!["--allow-edit"]] {
        let out = run(
            root,
            &flags,
            vec![
                json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
                request(
                    2,
                    "xopc_save_memory",
                    json!({"title":"不应新建","content":"test"}),
                ),
                request(3, "xopc_delete_memory", json!({"path":"AGENTS.md"})),
                request(
                    4,
                    "xopc_update_memory",
                    json!({"path":"linked/secret.md","revision":"fake","content":"blocked"}),
                ),
                request(5, "xopc_read_memory", json!({"path":"AGENTS.md"})),
            ],
        );
        let tools = out[0]["result"]["tools"].as_array().unwrap();
        assert_eq!(
            tools.iter().any(|t| t["name"] == "xopc_update_memory"),
            flags.contains(&"--allow-edit")
        );
        assert!(out[1].get("error").is_some() && out[2].get("error").is_some());
        assert!(out[3].get("error").is_some() || out[3]["result"]["isError"] == true);
        assert!(result(&out[4]).get("revision").is_none());
    }
    assert!(!root.join("00-收件箱").exists());
    assert_eq!(
        fs::read_to_string(other.path().join("secret.md")).unwrap(),
        "private"
    );
}

#[test]
fn staff_tools_only_report_selected_employee_skills_and_team() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".xopc")).unwrap();
    let company = json!({
        "company":"示例","version":6,"rules":"禁止对外发布",
        "skills":[{"id":"s1","name":"审阅","prompt":"核实来源"},{"id":"s2","name":"隐藏技能","prompt":"无关资料"}],
        "employees":[
            {"id":"e3","name":"员工甲","role":"审查","prompt":"岗位职责","skillIds":["s1"]},
            {"id":"e4","name":"员工乙","role":"营销","prompt":"无关资料","skillIds":["s2"]}
        ],
        "teams":[{"id":"g5","name":"审查组","lead":"e3","members":["e3"],"mode":"custom","workflow":"先复现再分析"}],
        "tasks":[{"id":"t6","title":"任务","brief":"简述","targetType":"employee","targetId":"e3","instructions":"内部指令","status":"submitted","result":"非公开成果","experience":""}]
    });
    fs::write(root.join(".xopc/company.json"), company.to_string()).unwrap();
    let out = run(
        root,
        &[],
        vec![
            request(1, "xopc_get_employee", json!({"id":"e3"})),
            request(2, "xopc_list_teams", json!({})),
            request(3, "xopc_get_team", json!({"id":"g5"})),
            request(4, "xopc_list_employees", json!({})),
        ],
    );
    assert_eq!(
        result(&out[0])["employee"]["skills"][0]["prompt"],
        "核实来源"
    );
    assert_eq!(result(&out[0])["employee"]["category"], "general");
    assert_eq!(result(&out[3])["employees"][0]["category"], "general");
    assert_eq!(result(&out[1])["teams"][0]["id"], "g5");
    assert_eq!(result(&out[2])["team"]["workflow"], "先复现再分析");
    assert_eq!(result(&out[2])["members"][0]["prompt"], "岗位职责");
    assert_eq!(result(&out[2])["rules"], "禁止对外发布");
    for private in ["无关资料", "内部指令", "非公开成果"] {
        assert!(!json!(out).to_string().contains(private));
    }
}

#[test]
fn project_option_rejects_path_fragments() {
    let tmp = tempdir().unwrap();
    for invalid in ["..", ".xopc", "A/../B", "A\\B", "/absolute"] {
        let out = Command::new(env!("CARGO_BIN_EXE_xopc-mcp"))
            .arg("--workspace")
            .arg(tmp.path())
            .args(["--project", invalid])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn optional_workspace_tag_is_pinned_across_relaunch() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("company");
    fs::create_dir(&root).unwrap();
    let tag = xopc_core::workspace_tag(&root).unwrap();
    let config = ["--workspace-tag", tag.as_str()];
    let query = request(1, "xopc_list_employees", json!({}));
    let first = run(&root, &config, vec![query.clone()]);
    assert_eq!(result(&first[0])["workspaceTag"], tag);
    fs::rename(&root, tmp.path().join("previous")).unwrap();
    fs::create_dir(&root).unwrap();
    assert_ne!(xopc_core::workspace_tag(&root).unwrap(), tag);
    for args in [
        config.to_vec(),
        vec!["--workspace-tag", "not-a-tag"],
        vec!["--workspace-tag", "abcdefghijkl"],
        vec!["--workspace-tag"],
        vec!["--workspace-tag", &tag, "--workspace-tag", &tag],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_xopc-mcp"))
            .arg("--workspace")
            .arg(&root)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
    assert_ne!(
        result(&run(&root, &[], vec![query])[0])["workspaceTag"],
        tag
    );
}

#[test]
fn running_service_rejects_swapped_directory() {
    use std::io::{BufRead, BufReader};
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("company");
    fs::create_dir(&root).unwrap();
    let tag = xopc_core::workspace_tag(&root).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_xopc-mcp"))
        .arg("--workspace")
        .arg(&root)
        .args(["--workspace-tag", &tag, "--allow-edit"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut send = |request: Value| {
        writeln!(input, "{request}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let list = request(1, "xopc_list_employees", json!({}));
    assert_eq!(result(&send(list.clone()))["workspaceTag"], tag);
    fs::rename(&root, tmp.path().join("previous")).unwrap();
    fs::create_dir(&root).unwrap();
    assert_eq!(send(list)["result"]["isError"], true);
    let save = request(
        2,
        "xopc_update_memory",
        json!({"path":"test.md","revision":"fake","content":"test"}),
    );
    assert_eq!(send(save)["result"]["isError"], true);
    assert!(!root.join("00-收件箱").exists());
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn delegation_requires_a_pinned_supported_client() {
    let tmp = tempdir().unwrap();
    let tag = xopc_core::workspace_tag(tmp.path()).unwrap();
    let enable = "--allow-record-delegation";
    for args in [
        vec![enable, "--client", "codex"],
        vec![enable, "--workspace-tag", &tag],
        vec![enable, "--workspace-tag", &tag, "--client", "gemini"],
        vec![
            enable,
            "--workspace-tag",
            &tag,
            "--client",
            "claude",
            enable,
        ],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_xopc-mcp"))
            .arg("--workspace")
            .arg(tmp.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn delegation_is_additive_and_independent_of_memory_access() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let tag = xopc_core::workspace_tag(root).unwrap();
    fs::create_dir(root.join(".xopc")).unwrap();
    let path = root.join(".xopc/company.json");
    let state = json!({"company":"公司","version":1,"teams":[],"tasks":[],
        "employees":[{"id":"e1","name":"甲","role":"审查","prompt":"核实"}]});
    fs::write(&path, state.to_string()).unwrap();
    let name = "xopc_record_delegation";
    let args = json!({"requestId":"job-1","title":"校对","brief":"核实拼写","result":"已核实",
        "participants":[{"employeeId":"e1","result":"无误"}]});
    let init = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
    let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
    for (client, editable) in [("codex", true), ("claude", false)] {
        let mut flags = vec!["--workspace-tag", tag.as_str(), "--client", client];
        if editable {
            flags.push("--allow-edit");
        }
        let before = fs::read(&path).unwrap();
        let off = run(
            root,
            &flags,
            vec![list.clone(), request(2, name, args.clone())],
        );
        assert!(!off[0].to_string().contains(name));
        assert_eq!(off[1]["error"]["code"], -32602);
        assert_eq!(fs::read(&path).unwrap(), before);
        flags.push("--allow-record-delegation");
        let mut invalid = args.clone();
        invalid["status"] = json!("accepted");
        let out = run(
            root,
            &flags,
            vec![
                init.clone(),
                list.clone(),
                request(2, name, invalid),
                request(3, name, args.clone()),
                request(4, name, args.clone()),
            ],
        );
        assert!(
            out[0]["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("待验收")
        );
        let tools = out[1]["result"]["tools"].as_array().unwrap();
        let record = tools.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(record["annotations"]["readOnlyHint"], false);
        assert_eq!(record["annotations"]["destructiveHint"], false);
        assert_eq!(
            tools.iter().any(|t| t["name"] == "xopc_update_memory"),
            editable
        );
        assert_eq!(out[2]["result"]["isError"], true);
        assert_eq!(result(&out[3])["created"], true);
        assert_eq!(result(&out[3])["status"], "submitted");
        assert_eq!(result(&out[4])["created"], false);
        assert_eq!(result(&out[3])["taskId"], result(&out[4])["taskId"]);
    }
    let company: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(company["version"], 3);
    assert_eq!(company["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}
