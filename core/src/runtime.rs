//! One isolated ChatGPT process per attempt. The event boundary is
//! an allow-list: neither stdout text nor stderr is ever copied into the timeline.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Seek, Write},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const TURN_FAILED: &str = "本轮处理失败";
const LIMIT: usize = 128 * 1024;
const TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, PartialEq)]
pub(super) enum Event {
    Started(u32),
    Usage {
        input: u64,
        output: u64,
        cached: Option<u64>,
    },
    Thread(String),
    Log(String),
}

#[cfg(windows)]
struct Job(windows_sys::Win32::Foundation::HANDLE);
#[cfg(windows)]
impl Job {
    fn attach(child: &Child) -> Result<Self, String> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::*;
        // SAFETY: job is a fresh owned handle. The child handle is borrowed
        // during assignment and the OS copies the limit structure.
        unsafe {
            let job = Self(CreateJobObjectW(std::ptr::null(), std::ptr::null()));
            if job.0.is_null() {
                return Err("无法创建进程组".into());
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            ) == 0
                || AssignProcessToJobObject(job.0, child.as_raw_handle()) == 0
            {
                return Err("无法管理岗位进程，请检查系统限制".into());
            }
            // The child is created suspended. It cannot start descendants before
            // the job limits are installed. Resume only its initial thread.
            use windows_sys::Win32::{
                Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
                System::{
                    Diagnostics::ToolHelp::*,
                    Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME},
                },
            };
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return Err("无法初始化岗位线程".into());
            }
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = std::mem::size_of_val(&entry) as u32;
            let mut ok = Thread32First(snapshot, &mut entry);
            let mut resumed = false;
            while ok != 0 {
                if entry.th32OwnerProcessID == child.id() {
                    let handle = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                    if !handle.is_null() {
                        resumed = ResumeThread(handle) != u32::MAX;
                        CloseHandle(handle);
                    }
                    break;
                }
                ok = Thread32Next(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
            if !resumed {
                return Err("无法启动已隔离的岗位线程".into());
            }
            Ok(job)
        }
    }
}
#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: exactly one close of our own handle.
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

struct Running(Child, bool);
impl Running {
    #[cfg(unix)]
    fn stop_group(&self, force: bool) -> std::io::Result<bool> {
        // WNOWAIT keeps the group leader's PID reserved until its descendants
        // are stopped. Only this guard can reap this child.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            loop {
                let rc = libc::waitid(
                    libc::P_PID,
                    self.0.id() as _,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                );
                if rc == 0 {
                    break;
                }
                let err = std::io::Error::last_os_error();
                if err.kind() != std::io::ErrorKind::Interrupted {
                    return Err(err);
                }
            }
            if !force && info.si_pid() == 0 {
                return Ok(false);
            }
            libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            Ok(true)
        }
    }
    fn status(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        #[cfg(unix)]
        if !self.stop_group(false)? {
            return Ok(None);
        }
        let status = self.0.try_wait()?;
        self.1 = status.is_some();
        Ok(status)
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        if self.1 {
            return;
        }
        #[cfg(unix)]
        let _ = self.stop_group(true);
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(super) const NO_THREAD: &str = "未收到有效的 ChatGPT 会话编号，无法关联本次执行。";

pub(super) fn valid_thread(id: &str) -> bool {
    id != "00000000-0000-0000-0000-000000000000"
        && id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

pub(super) fn ephemeral(req: &Value) -> Result<bool, String> {
    match req.get("ephemeral") {
        None => Ok(false),
        Some(Value::Bool(v)) => Ok(*v),
        _ => Err("ephemeral 须为布尔值".into()),
    }
}

fn parse(line: &[u8]) -> Option<Event> {
    let v: Value = serde_json::from_slice(line).ok()?;
    let msg = match v.get("type")?.as_str()? {
        "thread.started" => {
            let id = v.get("thread_id")?.as_str()?;
            if valid_thread(id) {
                return Some(Event::Thread(id.into()));
            }
            "独立会话已启动"
        }
        "turn.started" => "模型已开始处理",
        "turn.completed" => {
            if let (Some(input), Some(output)) = (
                v.pointer("/usage/input_tokens").and_then(Value::as_u64),
                v.pointer("/usage/output_tokens").and_then(Value::as_u64),
            ) && input
                .checked_add(output)
                .is_some_and(|n| n <= i64::MAX as u64)
            {
                let cached = v
                    .pointer("/usage/cached_input_tokens")
                    .and_then(Value::as_u64)
                    .filter(|n| *n <= input);
                return Some(Event::Usage {
                    input,
                    output,
                    cached,
                });
            }
            "本轮处理完成"
        }
        "turn.failed" => TURN_FAILED,
        "error" => "模型服务报告异常",
        "item.started" => "开始处理工作项",
        "item.completed" => match v.pointer("/item/type").and_then(Value::as_str) {
            Some("agent_message") => "已收到岗位回复",
            Some("command_execution") => "工具调用已结束",
            _ => "工作项已完成",
        },
        _ => return None,
    };
    Some(Event::Log(msg.into()))
}

// Keep draining oversized or malformed lines, with a fixed memory ceiling.
fn events(stream: impl Read, tx: mpsc::SyncSender<Event>) {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    let mut discard = false;
    loop {
        line.clear();
        let mut chunk = (&mut reader).take(256 * 1024);
        let Ok(n) = chunk.read_until(b'\n', &mut line) else {
            break;
        };
        if n == 0 {
            break;
        }
        let complete = line.ends_with(b"\n") || n < 256 * 1024;
        if complete
            && !discard
            && let Some(e) = parse(&line)
            && tx.send(e).is_err()
        {
            break;
        }
        discard = !complete;
    }
}

pub(super) fn execute(
    path: &std::path::Path,
    role: &str,
    instructions: &str,
    model: &str,
    ephemeral: bool,
    cancelled: &AtomicBool,
    mut on_event: impl FnMut(Event),
) -> Result<String, String> {
    if instructions.trim().is_empty() || instructions.len() > LIMIT {
        return Err("岗位指令为空或连同交接内容超过 128 KiB，请精简任务。".into());
    }
    let dir = tempfile::tempdir().map_err(|_| "无法创建岗位临时目录")?;
    let output = dir.path().join("answer.txt");
    let mut input = tempfile::tempfile().map_err(|_| "无法创建岗位输入")?;
    writeln!(input, "{role}\n\n{instructions}")
        .and_then(|_| input.rewind())
        .map_err(|_| "无法准备岗位输入")?;
    let mut command = Command::new(path);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command
            .creation_flags(0x08000000 | windows_sys::Win32::System::Threading::CREATE_SUSPENDED);
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("已取消".into());
    }
    let mut child = Running(
        command
            .current_dir(dir.path())
            .args(["exec", "--json"])
            .args(ephemeral.then_some("--ephemeral"))
            .args([
                "--ignore-user-config",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "--output-last-message",
            ])
            .arg(&output)
            .args(super::dispatch::model_args(model)?)
            .arg("-")
            .stdin(Stdio::from(input))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "启动岗位进程失败，请检查 CLI 路径及执行权限。")?,
        false,
    );
    #[cfg(windows)]
    let _job = Job::attach(&child.0)?;
    on_event(Event::Started(child.0.id()));
    let stream = child.0.stdout.take().ok_or("未建立事件通道")?;
    let (tx, rx) = mpsc::sync_channel(64);
    thread::Builder::new()
        .name("xopc-jsonl".into())
        .spawn(move || events(stream, tx))
        .map_err(|_| "无法启动日志读取器")?;
    let start = Instant::now();
    let mut exited: Option<Instant> = None;
    let mut heartbeat = start;
    let mut ended = false;
    let mut linked = false;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("已取消".into());
        }
        if start.elapsed() >= TIMEOUT {
            return Err("岗位执行超过 10 分钟，已终止。".into());
        }
        if !ended {
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(Event::Log(s)) if s == TURN_FAILED => {
                    on_event(Event::Log(s));
                    return Err("ChatGPT 报告本轮失败，已丢弃不完整结果。".into());
                }
                Ok(Event::Thread(id)) => {
                    if !ephemeral && !linked {
                        linked = true;
                        on_event(Event::Thread(id));
                    }
                }
                Ok(e @ Event::Usage { .. }) => {
                    on_event(e);
                    on_event(Event::Log("本轮处理完成".into()));
                }
                Ok(e) => on_event(e),
                Err(mpsc::RecvTimeoutError::Disconnected) => ended = true,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        } else {
            thread::sleep(Duration::from_millis(40))
        }
        if heartbeat.elapsed() >= Duration::from_secs(15) {
            on_event(Event::Log(format!(
                "进程仍在运行，已等待 {} 秒",
                start.elapsed().as_secs()
            )));
            heartbeat = Instant::now();
        }
        if let Some(since) = exited {
            if ended {
                break;
            }
            if since.elapsed() >= Duration::from_secs(2) {
                return Err("岗位事件流未正常关闭".into());
            }
        } else if let Some(status) = child.status().map_err(|_| "无法读取岗位状态")? {
            if !status.success() {
                return Err(format!(
                    "岗位进程退出（{}），请检查登录、网络或 CLI 版本。",
                    status.code().unwrap_or(-1)
                ));
            }
            exited = Some(Instant::now());
            if ended {
                break;
            }
        }
    }
    let mut result = String::new();
    fs::File::open(output)
        .and_then(|file| file.take((LIMIT + 1) as u64).read_to_string(&mut result))
        .map_err(|_| "岗位未返回有效文本")?;
    if result.trim().is_empty() || result.len() > LIMIT {
        return Err("岗位结果为空或超过 128 KiB".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usage_is_optional_and_cache_is_a_subset() {
        let event=parse(br#"{"type":"turn.completed","usage":{"input_tokens":42,"output_tokens":17,"cached_input_tokens":23}}"#);
        assert_eq!(
            event,
            Some(Event::Usage {
                input: 42,
                output: 17,
                cached: Some(23)
            })
        );
        assert!(matches!(
            parse(br#"{"type":"turn.completed"}"#),
            Some(Event::Log(_))
        ));
        assert!(matches!(parse(br#"{"type":"turn.completed","usage":{"input_tokens":0,"output_tokens":0,"cached_input_tokens":9}}"#),Some(Event::Usage{input:0,output:0,cached:None})));
    }
    #[test]
    fn events_do_not_expose_content() {
        assert!(!valid_thread("00000000-0000-0000-0000-000000000000"));
        assert!(!valid_thread("01234567-1234-1234-1234-0123456789az"));
        assert!(!ephemeral(&serde_json::json!({})).unwrap());
        assert!(ephemeral(&serde_json::json!({"ephemeral":"true"})).is_err());
        let (tx, rx) = mpsc::sync_channel(5);
        let data = format!(
            "{}\n{}\n{}\n{}\n{}\n",
            "X".repeat(300000),
            r#"{"type":"thread.started","thread_id":"private"}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"private"}}"#,
            r#"{"type":"error","message":"private"}"#,
            r#"{"type":"thread.started","thread_id":"01234567-1234-1234-1234-0123456789ab"}"#
        );
        events(data.as_bytes(), tx);
        let list: Vec<_> = rx.iter().collect();
        assert_eq!(list.len(), 4);
        assert!(!format!("{list:?}").contains("private"));
        assert!(matches!(list.last(), Some(Event::Thread(_))));
    }
}
