//! Local Codex thread links, independent of company revisions and run retention.
use super::*;
use crate::{runtime::valid_thread, workspace_tag};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Task,
    Employee,
    Summary,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Link {
    thread_id: String,
    title: String,
    employee_id: String,
    kind: Kind,
}

pub(crate) struct Index {
    root: PathBuf,
    id: String,
    path: String,
}

fn task(root: &Path, id: &str) -> Result<Task, String> {
    let data = read(root)?.ok_or("公司工作区不存在。")?;
    let state: State = serde_json::from_str(&data).map_err(|_| "公司资料无效。")?;
    state.validate()?;
    state
        .tasks
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| "任务不存在。".into())
}

impl Index {
    pub(super) fn new(root: &Path, task: &Task) -> Result<Self, String> {
        // Exclude mutable results and status so adoption and acceptance keep the links.
        let identity = serde_json::to_vec(&(
            workspace_tag(root)?,
            workspace_tag(&root.join(".xopc"))?,
            &task.dispatch_key,
            &task.title,
            &task.brief,
            &task.instructions,
            &task.target_type,
            &task.target_id,
            &task.mode,
            &task.lead,
            &task.reference_ids,
            task.handoffs
                .iter()
                .map(|h| (&h.employee_id, &h.name, &h.instructions, &h.model))
                .collect::<Vec<_>>(),
        ))
        .map_err(|_| "会话身份编码失败。")?;
        let hash = Sha256::digest(identity);
        let key = u128::from_le_bytes(hash[..16].try_into().unwrap());
        Ok(Self {
            root: root.into(),
            id: task.id.clone(),
            path: format!(".xopc/sessions/{}-{key:032x}.json", task.id),
        })
    }

    pub(crate) fn load(root: &Path, id: &str) -> Result<Self, String> {
        Self::new(root, &task(root, id)?)
    }

    pub(crate) fn dispatch(
        root: &Path,
        id: &str,
        employee: &str,
        instructions: &str,
    ) -> Result<Self, String> {
        let t = task(root, id)?;
        let expected = if employee.is_empty() {
            &t.instructions
        } else {
            &t.handoffs
                .iter()
                .find(|h| h.employee_id == employee)
                .ok_or("找不到任务岗位。")?
                .instructions
        };
        if t.status != "assigned" || instructions != expected {
            return Err("任务已变化，请刷新并核对执行指令。".into());
        }
        Self::new(root, &t)
    }

    fn links(&self) -> Result<(Option<String>, Vec<Link>), String> {
        let directory = self.root.join(".xopc/sessions");
        match directory.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((None, vec![])),
            _ => check_dir(&directory)?,
        }
        let path = self.root.join(&self.path);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((None, vec![])),
            Ok(m) if m.is_file() && !redirected(&m) && m.len() <= 8 * 1024 * 1024 => (),
            _ => return Err("会话索引类型或大小异常。".into()),
        }
        let data = fs::read_to_string(path).map_err(failure)?;
        let links: Vec<Link> = serde_json::from_str(&data).map_err(|_| "会话索引损坏。")?;
        if links.iter().any(|l| !valid_thread(&l.thread_id)) {
            return Err("会话编号无效。".into());
        }
        Ok((Some(data), links))
    }

    pub(crate) fn record(&self, thread_id: &str, kind: Kind, employee: &str) -> Result<(), String> {
        if let Some(title) = self.append(thread_id, kind, employee)? {
            crate::thread_name::set(thread_id, &title);
        }
        Ok(())
    }

    fn append(
        &self,
        thread_id: &str,
        kind: Kind,
        employee: &str,
    ) -> Result<Option<String>, String> {
        if !valid_thread(thread_id) {
            return Err("会话编号无效。".into());
        }
        let _guard = WRITER.lock().map_err(|_| "工作区锁异常。")?;
        let _lock = writer_lock()?;
        let t = task(&self.root, &self.id)?;
        if Self::new(&self.root, &t)?.path != self.path {
            return Err("任务已变化，未关联会话。".into());
        }
        let suffix = match kind {
            Kind::Summary => "总结经验",
            Kind::Task => "整单执行",
            Kind::Employee => t
                .handoffs
                .iter()
                .find(|h| h.employee_id == employee)
                .ok_or("任务岗位已变化。")?
                .name
                .as_str(),
        };
        let clean = |s: &str, max| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .filter(|c| !c.is_control())
                .take(max)
                .collect::<String>()
        };
        let title = format!(
            "xopc · {} · {} · {}",
            t.id.to_ascii_uppercase(),
            clean(&t.title, 80),
            clean(suffix, 40)
        );
        let (original, mut links) = self.links()?;
        if links.iter().any(|l| l.thread_id == thread_id) {
            return Ok(None);
        }
        links.insert(
            0,
            Link {
                thread_id: thread_id.into(),
                title: title.clone(),
                employee_id: employee.into(),
                kind,
            },
        );
        let data = serde_json::to_string(&links).map_err(|_| "会话索引编码失败。")?;
        if data.len() > 8 * 1024 * 1024 {
            return Err("会话索引已满。".into());
        }
        write_relative(&self.root, &self.path, &data, original.as_deref(), false)?;
        Ok(Some(title))
    }
}

pub(crate) fn history(root: &Path, id: &str) -> Result<Value, String> {
    let (_, links) = Index::load(root, id)?.links()?;
    Ok(json!({"sessions":links}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIRST: &str = "01234567-1234-1234-1234-0123456789ab";
    const LAST: &str = "01234567-1234-1234-1234-0123456789ac";

    fn setup(root: &Path) -> Index {
        run(root,&json!({"action":"employee","id":"","version":0,"name":"甲","role":"编辑","prompt":"测试"})).unwrap();
        run(root,&json!({"action":"assign","version":1,"title":"整理资料","brief":"汇总","targetType":"employee","targetId":"e1"})).unwrap();
        Index::load(root, "t2").unwrap()
    }

    #[test]
    fn links_survive_submission_but_not_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let index = setup(root);
        let before = read(root).unwrap();
        assert!(Index::dispatch(root, "t2", "e1", "其他任务").is_err());
        assert!(index.append("bad", Kind::Task, "").is_err());
        assert!(index.append(FIRST, Kind::Employee, "e3").is_err());
        assert!(!root.join(".xopc/sessions").exists());
        assert_eq!(
            index.append(FIRST, Kind::Employee, "e1").unwrap().unwrap(),
            "xopc · T2 · 整理资料 · 甲"
        );
        assert!(index.append(FIRST, Kind::Employee, "e1").unwrap().is_none());
        assert_eq!(before, read(root).unwrap());
        run(
            root,
            &json!({"action":"submit","id":"t2","version":2,"result":"交付"}),
        )
        .unwrap();
        index.append(LAST, Kind::Summary, "").unwrap();
        let links = history(root, "t2").unwrap();
        assert_eq!(links["sessions"].as_array().unwrap().len(), 2);
        assert_eq!(links["sessions"][0]["threadId"], LAST);
        assert_eq!(links["sessions"][0]["kind"], "summary");
        assert_eq!(links["sessions"][1]["employeeId"], "e1");
        let mut state: Value = serde_json::from_str(&read(root).unwrap().unwrap()).unwrap();
        state["tasks"][0]["dispatchKey"] = json!("new");
        fs::write(root.join(FILE), state.to_string()).unwrap();
        assert_eq!(history(root, "t2").unwrap()["sessions"], json!([]));
        assert!(index.append(FIRST, Kind::Task, "").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_redirected_session_folder() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let index = setup(dir.path());
        std::os::unix::fs::symlink(outside.path(), dir.path().join(".xopc/sessions")).unwrap();
        assert!(index.append(FIRST, Kind::Task, "").is_err());
        assert!(history(dir.path(), "t2").is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }
}
