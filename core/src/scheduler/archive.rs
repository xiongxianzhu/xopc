//! Immutable terminal snapshots. Checksums detect inconsistencies, not
//! intentional edits by someone who controls the entire local library.
use super::{LIMIT, MAX_EVENTS, Plan, Snapshot};
use crate::{WRITER, check_dir, failure, opc, redirected, write_relative, writer_lock};
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

pub(super) fn status<'de, D: Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
    match String::deserialize(d)?.as_str() {
        "succeeded" => Ok("succeeded"),
        "failed" => Ok("failed"),
        "cancelled" => Ok("cancelled"),
        "blocked" => Ok("blocked"),
        _ => Err(serde::de::Error::custom("归档包含非终态")),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    fingerprint: String,
    checksum: String,
    #[serde(flatten)]
    run: Snapshot,
}
fn digest<T: Serialize>(value: &T) -> Result<String, String> {
    let data = serde_json::to_vec(value).map_err(|_| "归档编码失败。")?;
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        write!(&mut hex, "{byte:02x}").expect("write string");
    }
    Ok(hex)
}
fn fingerprint(plan: &Plan) -> Result<String, String> {
    digest(&(plan.binding, plan))
}

pub(super) fn save(root: &Path, plan: &Plan, run: &Snapshot) -> Result<(), String> {
    check_dir(root)?;
    let _guard = WRITER.lock().map_err(|_| "工作区锁异常。")?;
    let _lock = writer_lock()?;
    if opc::plan(root, &run.task_id, None)? != *plan {
        return Err("原任务或工作区已改变。".into());
    }
    let fingerprint = fingerprint(plan)?;
    let data = serde_json::to_string(&Record {
        checksum: digest(&(&fingerprint, run))?,
        fingerprint,
        run: run.clone(),
    })
    .map_err(|_| "无法编码运行归档。")?;
    let path = format!(".xopc/runs/{}/{}.json", run.task_id, run.run_id);
    write_relative(root, &path, &data, None, false)
}

const INVALID: &str = "运行归档损坏、超出限制或与文件名不一致。";
fn valid(record: &Record, plan: &Plan, id: &str, filename: &str) -> Result<bool, String> {
    let run = &record.run;
    if run.task_id != id
        || run.run_id != filename
        || run.finished_at == 0
        || !run.archive_error.is_empty()
        || run.workers.len() != plan.staff.len()
        || run.mode != plan.mode
        || run.events.len() > MAX_EVENTS
        || run
            .events
            .iter()
            .any(|e| e.seq >= i64::MAX as u64 || e.message.len() > 1024)
        || (run.status == "succeeded") != run.workers.iter().all(|w| w.status == "succeeded")
    {
        return Ok(false);
    }
    Ok(run.workers.iter().zip(&plan.staff).all(|(w, s)| {
        w.employee_id == s.id
            && w.name == s.name
            && w.model == s.model
            && w.attempt < i64::MAX as u64
            && w.result.len() <= LIMIT
            && ((w.status == "succeeded" && !w.result.trim().is_empty())
                || (w.status != "succeeded" && w.result.is_empty()))
    }))
}

// Read only regular files, newest first. Every directory component is checked
// before descending, including the final task directory. No folders on read.
pub(super) fn history(
    root: &Path,
    id: &str,
    plan: &Plan,
    limit: usize,
) -> Result<Vec<Snapshot>, String> {
    if !id
        .strip_prefix('t')
        .is_some_and(|v| v.parse::<u64>().is_ok() && v.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("任务编号无效。".into());
    }
    check_dir(root)?;
    let mut directory = root.to_owned();
    for part in [".xopc", "runs", id] {
        directory.push(part);
        match directory.symlink_metadata() {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            _ => check_dir(&directory)?,
        }
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(&directory).map_err(failure)? {
        let file = entry.map_err(failure)?.path();
        if file.extension().is_some_and(|v| v == "json") {
            files.push(file);
        }
    }
    // The first run ID component is a fixed-width Unix nanosecond timestamp.
    files.sort_unstable_by(|a, b| b.cmp(a));
    let mut result = Vec::new();
    let expected = fingerprint(plan)?;
    for path in files {
        let m = path.symlink_metadata().map_err(failure)?;
        if redirected(&m) || !m.is_file() || m.len() > 32 * 1024 * 1024 {
            return Err(INVALID.into());
        }
        let record: Record =
            serde_json::from_reader(io::BufReader::new(fs::File::open(&path).map_err(failure)?))
                .map_err(|_| INVALID)?;
        if record.checksum != digest(&(&record.fingerprint, &record.run))? {
            return Err(INVALID.into());
        }
        if record.fingerprint != expected {
            continue;
        }
        let filename = path.file_stem().and_then(|s| s.to_str()).ok_or(INVALID)?;
        if !valid(&record, plan, id, filename)? {
            return Err(INVALID.into());
        }
        result.push(record.run);
        if result.len() >= limit {
            break;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{Job, run};
    use serde_json::json;

    fn setup(root: &Path) -> Plan {
        let act = |req| opc::run(root, &req).unwrap();
        act(
            json!({"action":"employee","version":0,"id":"","name":"甲","role":"研发","prompt":"岗位甲私有内容"}),
        );
        act(
            json!({"action":"employee","version":1,"id":"","name":"乙","role":"测试","prompt":"岗位乙私有内容"}),
        );
        act(
            json!({"action":"team","version":2,"id":"","name":"示例","members":["e1","e2"],"lead":"e2"}),
        );
        act(
            json!({"action":"assign","version":3,"targetType":"team","targetId":"g3","title":"演示","brief":"仅用于独立测试"}),
        );
        opc::plan(root, "t4", Some(4)).unwrap()
    }
    fn complete(root: &Path, plan: Plan) -> Job {
        let job = Job::prepare(root.into(), "t4", plan, None).unwrap();
        {
            let mut state = job.state();
            let a = &mut state.workers[0];
            a.status = "succeeded";
            a.attempt = 1;
            a.input_tokens = Some(32);
            a.result = "成果甲".into();
            let b = &mut state.workers[1];
            b.status = "failed";
            b.attempt = 2;
            b.output_tokens = Some(16);
            b.error = "执行失败".into();
        }
        job.finish();
        job
    }
    #[test]
    fn restore_terminal_and_retry() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let plan = setup(&root);
        let history_request = json!({"action":"history","id":"t4"});
        assert_eq!(run(&root, &history_request).unwrap(), json!({"history":[]}));
        assert!(!root.join(".xopc/runs").exists());
        let old = complete(&root, plan.clone());
        assert_eq!(old.state().archive_error, "");
        let restored = run(&root, &json!({"action":"poll","id":"t4"})).unwrap();
        assert_eq!(restored, old.response());
        let archive_file = root.join(format!(".xopc/runs/t4/{}.json", old.state().run_id));
        let raw = fs::read_to_string(&archive_file).unwrap();
        assert!(!raw.contains("岗位甲私有内容"));
        let mut state = history(&root, "t4", &plan, 1).unwrap();
        *old.state() = state.pop().unwrap();
        let retry = Job::prepare(root.clone(), "t4", plan.clone(), Some(&old)).unwrap();
        assert_eq!(retry.state().finished_at, 0);
        assert_eq!(retry.state().workers[0].input_tokens, Some(32));
        assert_eq!(retry.state().workers[1].output_tokens, None);
        assert_eq!(retry.state().workers[1].attempt, 2);
        let mut other = plan.clone();
        other.staff[1].instructions.push('变');
        assert!(history(&root, "t4", &other, 10).unwrap().is_empty());
        let mut corrupted: serde_json::Value = serde_json::from_str(&raw).unwrap();
        corrupted["fingerprint"] = json!("corrupt");
        fs::write(&archive_file, corrupted.to_string()).unwrap();
        assert!(history(&root, "t4", &plan, 1).is_err());
        fs::write(archive_file, raw.replace("成果甲", "成果乙")).unwrap();
        assert!(history(&root, "t4", &plan, 1).is_err());
    }
    #[test]
    fn ten_newest_without_removal() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let plan = setup(&root);
        let mut ids = vec![];
        for _ in 0..11 {
            let job = complete(&root, plan.clone());
            assert_eq!(job.state().archive_error, "");
            ids.push(job.state().run_id.clone());
        }
        let snapshots = run(&root, &json!({"action":"history","id":"t4"})).unwrap();
        let actual: Vec<_> = snapshots["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["runId"].as_str().unwrap())
            .collect();
        assert_eq!(actual, ids.iter().rev().take(10).collect::<Vec<_>>());
        assert_eq!(
            fs::read_dir(root.join(".xopc/runs/t4")).unwrap().count(),
            11
        );
    }
    #[cfg(unix)]
    #[test]
    fn rejects_redirected_directories() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let plan = setup(&root);
        std::os::unix::fs::symlink(outside.path(), root.join(".xopc/runs")).unwrap();
        let job = complete(&root, plan.clone());
        assert!(!job.state().archive_error.is_empty());
        assert_eq!(job.state().workers[0].result, "成果甲");
        assert!(history(&root, "t4", &plan, 1).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    fn unpinned_poll_follows_other_instance() {
        use crate::scheduler::registry;
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let plan = setup(&root);
        let first = Arc::new(complete(&root, plan.clone()));
        registry().push_front(Arc::clone(&first));
        let later = complete(&root, plan);
        let poll = || run(&root, &json!({"action":"poll","id":"t4"})).unwrap();
        assert_eq!(poll(), later.response());
        first.state().archive_error = "模拟写入失败".into();
        assert_eq!(poll(), first.response());
        registry().retain(|j| !Arc::ptr_eq(j, &first));
    }
}
