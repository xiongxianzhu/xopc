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
    assert_eq!(out[2]["result"]["tools"].as_array().unwrap().len(), 6);
    assert!(out[3].get("error").is_some());
    assert_eq!(result(&out[4])["templates"].as_array().unwrap().len(), 26);
    assert_eq!(result(&out[5])["employee"]["id"], "xteam-backend");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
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
fn only_create_inbox() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let mut notification = request(
        1,
        "xopc_save_memory",
        json!({"title":"通知","content":"不应写入"}),
    );
    notification.as_object_mut().unwrap().remove("id");
    let out = run(
        root,
        &["--allow-write"],
        vec![
            notification,
            request(
                1,
                "xopc_save_memory",
                json!({"title":"记录","content":"版本一"}),
            ),
            request(
                2,
                "xopc_save_memory",
                json!({"title":"记录.md","content":"版本二"}),
            ),
            request(
                3,
                "xopc_save_memory",
                json!({"title":"../记录","content":"越界"}),
            ),
            request(
                4,
                "xopc_save_memory",
                json!({"title":".隐藏","content":"越界"}),
            ),
            request(
                5,
                "xopc_save_memory",
                json!({"title":"新建","content":"越界","root":"other"}),
            ),
        ],
    );
    assert_eq!(out.len(), 5);
    assert_eq!(result(&out[0])["created"], true);
    assert!(out[1..].iter().all(|v| v["result"]["isError"] == true));
    assert_eq!(
        fs::read_to_string(root.join("00-收件箱/记录.md")).unwrap(),
        "版本一"
    );
    assert_eq!(fs::read_dir(root.join("00-收件箱")).unwrap().count(), 1);
}
#[cfg(unix)]
#[test]
fn inbox_link_blocked() {
    let tmp = tempdir().unwrap();
    let other = tempdir().unwrap();
    std::os::unix::fs::symlink(other.path(), tmp.path().join("00-收件箱")).unwrap();
    let out = run(
        tmp.path(),
        &["--allow-write"],
        vec![request(
            1,
            "xopc_save_memory",
            json!({"title":"错误","content":"越界"}),
        )],
    );
    assert_eq!(out[0]["result"]["isError"], true);
    assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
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
        ],
    );
    assert_eq!(
        result(&out[0])["employee"]["skills"][0]["prompt"],
        "核实来源"
    );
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
        .args(["--workspace-tag", &tag, "--allow-write"])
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
        "xopc_save_memory",
        json!({"title":"test","content":"test"}),
    );
    assert_eq!(send(save)["result"]["isError"], true);
    assert!(!root.join("00-收件箱").exists());
    drop(input);
    assert!(child.wait().unwrap().success());
}
