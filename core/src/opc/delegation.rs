//! Append a completed client delegation without exposing general company mutations.
use super::*;
use sha2::{Digest, Sha256};
use std::fmt::Write;

fn field<'a>(object: &'a Value, key: &str, max: usize) -> Result<&'a str, String> {
    let value = text(object, key)?;
    if value.chars().count() > max || value.contains('\0') {
        return Err(format!("{key} 超过 {max} 个字符或包含无效字符。"));
    }
    Ok(value)
}

pub fn record_delegation(
    root: &Path,
    workspace_tag: &str,
    client: &str,
    args: &Value,
) -> Result<Value, String> {
    // Exact object sizes plus required typed fields reject all extra keys.
    if !matches!(client, "codex" | "claude") || args.as_object().is_none_or(|o| o.len() != 5) {
        return Err("无效的委派来源或参数。".into());
    }
    let request = field(args, "requestId", 128)?;
    if !request
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
    {
        return Err("无效的委派请求编号。".into());
    }
    let title = field(args, "title", 160)?.trim();
    let brief = field(args, "brief", 4000)?.trim();
    let result = field(args, "result", 16000)?.trim();
    let rows = args["participants"]
        .as_array()
        .filter(|p| (1..=32).contains(&p.len()))
        .ok_or("请提供 1 至 32 位实际参与员工的成果。")?;
    let mut participants = Vec::new();
    let mut seen = HashSet::new();
    for p in rows {
        let id = field(p, "employeeId", 128)?;
        if p.as_object().is_none_or(|o| o.len() != 2) || !seen.insert(id) {
            return Err("参与员工重复或包含无效字段。".into());
        }
        participants.push((id, field(p, "result", 4000)?.trim()));
    }

    let _guard = WRITER.lock().map_err(|_| "保存中断，请重新启动。")?;
    let _lock = writer_lock()?;
    if crate::workspace_tag(root)? != workspace_tag {
        return Err("工作区标识不匹配，无法记录委派。".into());
    }
    let snapshot = read(root)?.ok_or("请先在 xopc 创建公司。")?;
    let mut state: State = serde_json::from_str(&snapshot).map_err(|_| "无法读取公司资料。")?;
    state.validate()?;
    let mut key = format!("delegation:{client}:");
    for byte in Sha256::digest(format!("{workspace_tag}:{client}:{request}")) {
        write!(key, "{byte:02x}").expect("string formatting");
    }
    // A retry after automatic absorption or staff dismissal must never reopen the task.
    if let Some(task) = state.tasks.iter().find(|t| t.dispatch_key == key) {
        if task.title != title
            || task.brief != brief
            || task.result != result
            || !task
                .handoffs
                .iter()
                .map(|h| (h.employee_id.as_str(), h.result.as_str()))
                .eq(participants)
        {
            return Err("该请求编号已用于不同的委派成果。".into());
        }
        return Ok(json!({"taskId":task.id,"status":task.status,"created":false}));
    }
    let lead = participants[0].0;
    let mut handoffs = Vec::new();
    for (id, outcome) in participants {
        let employee = state.employee(id)?;
        handoffs.push(Handoff {
            model: String::new(),
            employee_id: id.into(),
            name: employee.name.clone(),
            instructions: format!("{client} 委派 · {}", employee.role),
            result: outcome.into(),
        });
    }
    state.version = state.version.checked_add(1).ok_or("公司版本已达上限。")?;
    let id = format!("t{}", state.version);
    state.tasks.push(Task {
        dispatch_key: key,
        mode: "lead".into(),
        lead: lead.into(),
        reference_ids: Vec::new(),
        id: id.clone(),
        title: title.into(),
        brief: brief.into(),
        target_type: "employee".into(),
        target_id: lead.into(),
        instructions: format!("{client} 委派成果\n{brief}"),
        handoffs,
        // Delegation recording is already the agent's own value judgment. Store
        // the completed result immediately so the user never receives an
        // acceptance task for routine work.
        status: "accepted".into(),
        result: result.into(),
        experience: result.into(),
    });
    state.validate()?;
    let task = state.tasks.last().ok_or("任务写入失败。")?;
    let shared = root.join(".git").is_dir();
    let path = super::experience_path(task, shared);
    let body = format!("# {}\n\n任务编号 {}\n\n{}\n", task.title, task.id, task.experience);
    write_relative(root, &path, &body, None, true)?;
    let data = serde_json::to_string_pretty(&state).map_err(|_| "公司数据编码失败。")?;
    write_relative(root, FILE, &data, Some(&snapshot), false)?;
    Ok(json!({"taskId":id,"status":"accepted","created":true}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Value {
        json!({"requestId":"run-123","title":"开发","brief":"实现与校验","result":"完成",
               "participants":[{"employeeId":"e2","result":"实现"},{"employeeId":"e1","result":"校验"}]})
    }

    fn staff(root: &Path) {
        for (version, name) in ["甲", "乙"].iter().enumerate() {
            run(
                root,
                &json!({"action":"employee","id":"","version":version,"name":name,
                "role":"工程师","prompt":"不应复制的岗位提示"}),
            )
            .unwrap();
        }
    }

    #[test]
    fn concurrent_retries_append_once_and_preserve_acceptance() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let tag = crate::workspace_tag(root).unwrap();
        staff(root);
        let record = || record_delegation(root, &tag, "codex", &request()).unwrap();
        std::thread::scope(|scope| {
            let one = scope.spawn(record);
            let two = record();
            assert_ne!(one.join().unwrap()["created"], two["created"]);
        });
        let state = run(root, &json!({"action":"load"})).unwrap();
        let task = &state["state"]["tasks"][0];
        assert_eq!(state["state"]["version"], 3);
        assert_eq!(task["lead"], "e2");
        assert_eq!(task["targetId"], "e2");
        assert_eq!(task["handoffs"][1]["name"], "甲");
        assert_eq!(task["handoffs"][1]["result"], "校验");
        assert!(!task.to_string().contains("不应复制"));
        assert!(!task.to_string().contains("run-123"));
        assert_eq!(
            record(),
            json!({"taskId":"t3","status":"accepted","created":false})
        );
        assert!(!crate::load(root).unwrap().is_empty());
        let snapshot = read(root).unwrap();
        assert_eq!(
            record(),
            json!({"taskId":"t3","status":"accepted","created":false})
        );
        let mut padded = request();
        padded["title"] = json!(" 开发 ");
        padded["participants"][0]["result"] = json!(" 实现\n");
        assert_eq!(
            record_delegation(root, &tag, "codex", &padded).unwrap(),
            record()
        );
        let mut conflict = request();
        conflict["participants"][0]["result"] = json!("篡改");
        assert!(record_delegation(root, &tag, "codex", &conflict).is_err());
        assert_eq!(snapshot, read(root).unwrap());
        assert_eq!(
            record_delegation(root, &tag, "claude", &request()).unwrap()["taskId"],
            "t4"
        );
    }

    #[test]
    fn invalid_delegation_never_creates_or_changes_company() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let tag = crate::workspace_tag(root).unwrap();
        let send = |args: &Value| record_delegation(root, &tag, "codex", args);
        assert!(send(&request()).is_err());
        assert!(read(root).unwrap().is_none());
        staff(root);
        let snapshot = read(root).unwrap();
        assert!(record_delegation(root, "wrong", "codex", &request()).is_err());
        assert!(record_delegation(root, &tag, "unknown", &request()).is_err());
        assert!(record_delegation(root, &tag, "gemini", &request()).is_err());
        let mut extra = request();
        extra["action"] = json!("accept");
        assert!(send(&extra).is_err());
        for (key, value) in [
            ("title", json!("长".repeat(161))),
            ("result", json!("  ")),
            ("requestId", json!("a/b")),
            ("requestId", json!(" id ")),
            ("participants", json!([])),
            ("participants", json!([{"employeeId":"e3","result":"未知"}])),
            (
                "participants",
                json!([{"employeeId":"e1","result":"a"},{"employeeId":"e1","result":"b"}]),
            ),
            (
                "participants",
                json!([{"employeeId":"e1","result":"a","model":"override"}]),
            ),
        ] {
            let mut invalid = request();
            invalid[key] = value;
            assert!(send(&invalid).is_err());
        }
        assert_eq!(read(root).unwrap(), snapshot);
    }
}
