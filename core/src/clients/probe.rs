use super::Result;
use serde_json::{Value, json};
use std::{
    io::{Read, Seek, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
pub(super) fn check(helper: &Path, args: &[String]) -> Result<usize> {
    let mut process = Command::new(helper);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x08000000);
    }
    const ERR: &str = "本地 MCP 助手握手失败，请检查安装和工作区。";
    let mut output = tempfile::tempfile().map_err(|_| ERR)?;
    let mut child = process
        .args(args)
        .stdin(Stdio::piped())
        .stdout(output.try_clone().map_err(|_| ERR)?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ERR)?;
    let send = || -> Result<()> {
        let mut input = child.stdin.take().ok_or(ERR)?;
        for request in [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"xopc","version":env!("CARGO_PKG_VERSION")}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        ] {
            writeln!(input, "{request}").map_err(|_| ERR)?;
        }
        Ok(())
    };
    let mut send = send;
    let start = Instant::now();
    if send().is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(ERR.into());
    }
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                thread::sleep(Duration::from_millis(25))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ERR.into());
            }
        }
    }
    output.rewind().map_err(|_| ERR)?;
    let mut body = String::new();
    output
        .take(128 * 1024)
        .read_to_string(&mut body)
        .map_err(|_| ERR)?;
    let mut lines = body.lines();
    let init: Value = serde_json::from_str(lines.next().ok_or(ERR)?).map_err(|_| ERR)?;
    let catalog: Value = serde_json::from_str(lines.next().ok_or(ERR)?).map_err(|_| ERR)?;
    let tools = catalog["result"]["tools"].as_array().ok_or(ERR)?;
    if init["result"]["serverInfo"]["name"] != "xopc-mcp"
        || !tools.iter().any(|t| t["name"] == "xopc_get_employee")
        || !tools.iter().any(|t| t["name"] == "xopc_search_memory")
        || tools.iter().any(|t| t["name"] == "xopc_update_memory")
            != args.iter().any(|s| s == "--allow-edit")
        || tools.iter().any(|t| t["name"] == "xopc_record_delegation")
            != args.iter().any(|s| s == "--allow-record-delegation")
    {
        return Err(ERR.into());
    }
    Ok(tools.len())
}
