//! Set the native thread title through Codex's local app-server, without
//! starting another turn or editing the client's history files.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

pub(super) fn set(thread_id: &str, title: &str) {
    // Older CLI versions may not support renaming. The task's local link and
    // title remain usable even if the native name cannot be updated.
    if rename(thread_id, title).is_err() {
        eprintln!("无法更新 Codex 会话标题，仍可使用 xopc 任务中的关联会话。");
    }
}

fn rename(thread_id: &str, title: &str) -> Result<(), ()> {
    let dir = tempfile::tempdir().map_err(|_| ())?;
    let mut cmd = Command::new(super::dispatch::executable().ok_or(())?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .current_dir(dir.path())
        .args(["app-server", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ())?;
    let (tx, rx) = mpsc::channel();
    let output = child.stdout.take().unwrap();
    let stdin = child.stdin.take().unwrap();
    // Closing stdin before the response can cancel the queued rename. Bound
    // both the IPC wait and the bytes consumed from unsolicited notifications.
    let thread_id = thread_id.to_owned();
    let title = title.to_owned();
    std::thread::spawn(move || {
        let mut input = stdin;
        for message in [
            json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"xopc","version":env!("CARGO_PKG_VERSION")}}}),
            json!({"method":"initialized","params":{}}),
            json!({"id":2,"method":"thread/name/set","params":{"threadId":thread_id,"name":title}}),
        ] {
            if writeln!(input, "{message}").is_err() {
                return;
            }
        }
        for line in BufReader::new(output.take(256 * 1024))
            .lines()
            .map_while(Result::ok)
        {
            let Ok(reply) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if reply["id"] == 2 {
                let _ = tx.send(reply["result"].is_object());
                break;
            }
        }
    });
    let ok = rx.recv_timeout(Duration::from_secs(4)) == Ok(true);
    let _ = child.kill();
    let _ = child.wait();
    ok.then_some(()).ok_or(())
}
