//! User-initiated integrations. Client IDs select fixed destinations. A vault
//! must never supply a config file, helper binary, role path, or shell command.
mod config;
mod detect;
mod files;
mod probe;
mod roles;

use files::{Change, read};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, String>;
fn digest(bytes: impl AsRef<[u8]>) -> String {
    {
        use std::fmt::Write;
        let mut output = String::new();
        for b in Sha256::digest(bytes.as_ref()) {
            write!(output, "{b:02x}").unwrap()
        }
        output
    }
}
pub(super) fn tag(root: &Path) -> Result<String> {
    let normalized = root.canonicalize().map_err(|_| "无法定位工作区")?;
    let meta = normalized.metadata().map_err(|_| "无法读取工作区身份")?;
    let mut bytes = normalized.as_os_str().as_encoded_bytes().to_vec();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        bytes.extend(meta.ino().to_le_bytes());
    }
    if let Some(time) = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
    {
        bytes.extend(time.as_nanos().to_le_bytes());
    }
    Ok(digest(bytes)[..12].to_owned())
}

struct Client {
    id: &'static str,
    name: &'static str,
    path: Option<PathBuf>,
    agents: Option<PathBuf>,
    evidence: Option<String>,
    receipt: PathBuf,
}
fn catalog(home: &Path) -> Vec<Client> {
    #[cfg(target_os = "macos")]
    let data = home.join("Library/Application Support");
    #[cfg(windows)]
    let data = env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or(home.join("AppData/Roaming"));
    #[cfg(not(any(target_os = "macos", windows)))]
    let data = home.join(".config");
    let mut list = Vec::new();
    let mut add =
        |id: &'static str, name: &'static str, path: Option<PathBuf>, agents: Option<PathBuf>| {
            let evidence = detect::installed(home, id);
            list.push(Client {
                id,
                name,
                path,
                agents,
                evidence,
                receipt: home.join(".xopc/clients").join(format!("{id}.json")),
            });
        };
    let mut codex = home.join(".codex");
    if let Some(p) = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.starts_with(home))
    {
        codex = p;
    }
    add(
        "codex",
        "ChatGPT",
        Some(codex.join("config.toml")),
        Some(codex.join("agents")),
    );
    let claude = env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.starts_with(home));
    let cp = claude.clone().unwrap_or(home.join(".claude"));
    add(
        "claude",
        "Claude Code",
        Some(
            claude
                .map(|d| d.join(".claude.json"))
                .unwrap_or(home.join(".claude.json")),
        ),
        Some(cp.join("agents")),
    );
    add(
        "gemini",
        "Gemini CLI",
        Some(home.join(".gemini/settings.json")),
        Some(home.join(".gemini/agents")),
    );
    add(
        "cursor",
        "Grok Build",
        Some(home.join(".cursor/mcp.json")),
        None,
    );
    add(
        "antigravity",
        "Antigravity",
        Some(home.join(".gemini/config/mcp_config.json")),
        None,
    );
    add(
        "qoder",
        "Qoder",
        Some(home.join(".qoder/settings.json")),
        None,
    );
    for (id, name, dir) in [("trae_cn", "TRAE CN", "Trae CN"), ("trae", "TRAE", "Trae")] {
        let target = data.join(dir).join("User/mcp.json");
        add(id, name, target.is_file().then_some(target), None);
    }
    // Do not guess a path from an adjacent product or write a shared .agents file.
    add("workbuddy", "WorkBuddy", None, None);
    add(
        "zcode",
        "ZCode",
        Some(home.join(".zcode/cli/config.json")),
        None,
    );
    list
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    tag: String,
    entry: String,
    roles: BTreeMap<String, String>,
}
fn receipt(c: &Client) -> Result<Option<Receipt>> {
    read(&c.receipt)?
        .map(|s| serde_json::from_str(&s).map_err(|_| "接入记录损坏，已停止修改。".to_owned()))
        .transpose()
}

fn disconnect_token(c: &Client, r: &Receipt) -> String {
    digest(format!(
        "disconnect:{}:{:?}:{}",
        c.id,
        c.path,
        serde_json::to_string(r).unwrap_or_default()
    ))
}

fn scan(home: &Path, root: &Path) -> Value {
    let current = if root.is_absolute() {
        tag(root).ok()
    } else {
        None
    };
    let clients:Vec<_>=catalog(home).iter().map(|c|{
        let record=receipt(c);
        let owned=record.as_ref().ok().and_then(Option::as_ref);
        let token=owned.filter(|r|Some(&r.tag)==current.as_ref()).map(|r|disconnect_token(c,r)).unwrap_or_default();
        let status=if record.is_err(){"接入记录不可用"}
          else if let Some(link)=owned{
            if current.as_ref()!=Some(&link.tag){"已配置其他工作区，请先在原工作区断开"}
            else {
                let matches=c.path.as_ref().and_then(|p|read(p).ok().flatten())
                    .and_then(|s|(if c.id=="zcode"{config::zget(&s)}else{config::get(&s,c.id=="codex")}).ok().flatten())
                    .is_some_and(|v|digest(v.to_string())==link.entry);
                if matches {"已配置 · 客户端加载状态待核对"}else{"配置有变动，请核对"}
            }
          }else if c.evidence.is_none(){"未检测到"}
          else if c.path.is_none(){"请使用手动导入"}
          else if c.id=="qoder"{"可接入用户配置 · CLI 兼容"}
          else if c.agents.is_some(){"支持 MCP 和原生员工"}
          else{"支持本地 MCP"};
        let evidence=if c.evidence.is_some(){"已发现本机应用或命令"}else{""};
        json!({"id":c.id,"name":c.name,"installed":c.evidence.is_some(),"evidence":evidence,
        "path":c.path.as_deref().and_then(Path::to_str).unwrap_or_default(),"automatic":c.path.is_some(),"native":c.agents.is_some(),"managed":owned.is_some(),"status":status,"disconnectToken":token})
    }).collect();
    json!({"clients":clients,"message":"仅检测本机安装位置。已配置不代表客户端已加载。"})
}

fn helper() -> Result<PathBuf> {
    let exe = env::current_exe().map_err(|_| "无法定位应用")?;
    let dir = exe.parent().ok_or("无法定位应用目录")?;
    #[cfg(target_os = "macos")]
    let path = dir.join("../Helpers/xopc-mcp");
    #[cfg(not(target_os = "macos"))]
    let path = dir.join(format!("xopc-mcp{}", env::consts::EXE_SUFFIX));
    path.canonicalize()
        .map_err(|_| "未找到随应用打包的 MCP 助手，请安装完整版本。".into())
}

fn args(root: &Path, req: &Value) -> Result<Vec<String>> {
    let project = req["project"].as_str().unwrap_or_default();
    if !project.is_empty()
        && (project.trim() != project
            || project.len() > 255
            || project.starts_with('.')
            || project.starts_with("--")
            || project.ends_with('.')
            || project.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            || project.chars().any(char::is_control))
    {
        return Err("项目名称无效。".into());
    }
    let mut a = vec![
        "--workspace".to_owned(),
        root.to_str().ok_or("工作区路径无法编码")?.to_owned(),
        "--workspace-tag".into(),
        tag(root)?,
    ];
    if !project.is_empty() {
        a.extend(["--project".into(), project.into()]);
    }
    if req["writable"] == true {
        a.push("--allow-write".into());
    }
    Ok(a)
}

fn transact(home: &Path, root: &Path, req: &Value, helper: &Path) -> Result<Value> {
    let action = req["action"].as_str().ok_or("缺少操作")?;
    if !["preview", "apply", "disconnect", "check"].contains(&action) {
        return Err("未知接入操作".into());
    }
    let c = catalog(home)
        .into_iter()
        .find(|c| req["client"] == c.id)
        .ok_or("未知客户端")?;
    let disconnect = action == "disconnect";
    if action == "check" {
        let arguments = args(root, req)?;
        let count = probe::check(helper, &arguments)?;
        return Ok(
            json!({"message":format!("本地 MCP 助手握手通过，发现 {count} 个工具。请在 {} 内核实加载状态。",c.name)}),
        );
    }
    let path = c.path.as_ref().ok_or("此版本请使用手动配置")?;
    let old = receipt(&c)?;
    if disconnect && old.is_none() {
        return Err("没有由 xopc 管理的连接".into());
    }
    if disconnect
        && old
            .as_ref()
            .is_none_or(|r| req["token"] != disconnect_token(&c, r))
    {
        return Err("接入范围已变化，请重新扫描并确认断开。".into());
    }
    let workspace = tag(root)?;
    if old.as_ref().is_some_and(|r| r.tag != workspace) {
        return Err("该客户端连接了其他工作区。请在原工作区断开后再接入。".into());
    }
    let original = read(path)?;
    let text = original.as_deref().unwrap_or("");
    let toml = c.id == "codex";
    let entry = if c.id == "zcode" {
        config::zget(text)?
    } else {
        config::get(text, toml)?
    };
    match (&old, &entry) {
        (Some(r), Some(v)) if r.entry == digest(v.to_string()) => (),
        (None, None) => (),
        _ => return Err("同名服务已存在或受管配置被修改，已停止操作。请手动核对。".into()),
    }
    let mut role_files = BTreeMap::new();
    let mut entry_new = None;
    let mut new_receipt = None;
    let mut summary = String::new();
    if !disconnect {
        if !helper.is_absolute() || !helper.is_file() {
            return Err("本地助手不可用".into());
        }
        let arguments = args(root, req)?;
        if arguments
            .iter()
            .map(String::as_str)
            .chain(helper.to_str())
            .any(|s| s.contains("${") || s.chars().any(char::is_control))
        {
            return Err("路径或项目名含客户端可能展开的变量或控制符。".into());
        }
        let value = json!({"command":helper,"args":arguments});
        let company = super::company_snapshot(root)?;
        if req["native"] == true && c.agents.is_some() {
            role_files = roles::render(c.id, &workspace, &company)?;
        }
        let r = Receipt {
            tag: workspace.clone(),
            entry: digest(value.to_string()),
            roles: role_files
                .iter()
                .map(|(k, v)| (k.clone(), digest(v)))
                .collect(),
        };
        new_receipt = Some(serde_json::to_string_pretty(&r).map_err(|_| "无法生成接入记录")?);
        let project = req["project"]
            .as_str()
            .filter(|p| !p.is_empty())
            .unwrap_or("全部项目");
        summary = format!(
            "{} · 用户级 MCP 服务 xopc\n配置文件：{}\n工作区：{}\n笔记：{} · {}\n员工、团队、公司规则和绑定技能可读，不受项目筛选限制。使用时可能发送至模型服务。\n原生员工入口：{} 个。\n{}",
            c.name,
            path.display(),
            root.display(),
            project,
            if req["writable"] == true {
                "仅收件箱可新建"
            } else {
                "只读"
            },
            role_files.len(),
            value
        );
        if let Some(dir) = &c.agents
            && !role_files.is_empty()
        {
            summary.push_str(&format!(
                "\n写入目录：{}\n{}",
                dir.display(),
                role_files.keys().cloned().collect::<Vec<_>>().join("、")
            ))
        }
        entry_new = Some(value);
    }
    let mut changes = Vec::new();
    let next = if c.id == "zcode" {
        config::zedit(text, entry_new.as_ref())?
    } else {
        config::edit(text, toml, entry_new.as_ref())?
    };
    changes.push(Change::new(path.clone(), original, Some(next)));
    let prior = old.as_ref().map(|r| r.roles.clone()).unwrap_or_default();
    let mut keys = prior.keys().chain(role_files.keys()).collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    for k in keys {
        if !k.starts_with(&format!("xopc-{workspace}-"))
            || !k
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            || !k.ends_with(if toml { ".toml" } else { ".md" })
        {
            return Err("接入记录中的角色文件名无效".into());
        }
        let f = c.agents.as_ref().ok_or("不支持原生员工")?.join(k);
        let data = read(&f)?;
        if data.as_ref().map(digest).as_ref() != prior.get(k) {
            return Err(format!("角色文件 {k} 已存在或被修改，请手动核对。"));
        }
        if !role_files.contains_key(k) {
            summary.push_str(&format!("\n将移除旧入口：{k}"));
        }
        changes.push(Change::new(f, data, role_files.get(k).cloned()));
    }
    changes.push(Change::new(
        c.receipt.clone(),
        read(&c.receipt)?,
        new_receipt,
    ));
    let token = files::token(&changes, &summary);
    if action == "preview" {
        return Ok(json!({"token":token,"summary":summary}));
    }
    if !disconnect && req["token"] != token {
        return Err("配置或员工已变化，请重新预览后确认。".into());
    }
    if !disconnect {
        probe::check(helper, &args(root, req)?)?;
    }
    if tag(root)? != workspace {
        return Err("工作区已变化，请重新预览。".into());
    }
    // Enable the service only after installing role files and their ownership
    // receipt. On disconnect remove the capability first.
    if !disconnect {
        changes.rotate_left(1);
    }
    files::commit(changes)?;
    let message = if disconnect {
        "已移除受管入口，请重新加载客户端以停止旧连接。"
    } else {
        "配置已保存，本地助手握手通过。请在客户端重载 MCP 和岗位。"
    };
    Ok(json!({"message":message}))
}

pub(super) fn run(req: &Value) -> Result<Value> {
    let home = env::home_dir().ok_or("无法定位用户目录")?;
    let root = Path::new(req["root"].as_str().unwrap_or(""));
    if req["action"] == "scan" {
        return Ok(scan(&home, root));
    }
    if !root.is_absolute() {
        return Err("请先打开工作区。".into());
    }
    super::check_dir(root)?;
    let bin = if req["action"] == "disconnect" {
        PathBuf::new()
    } else {
        helper()?
    };
    let _lock = if req["action"] == "apply" || req["action"] == "disconnect" {
        Some(super::local_lock("clients.lock", false)?)
    } else {
        None
    };
    transact(&home, root, req, &bin)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().canonicalize().unwrap();
        let home = base.join("user");
        let root = base.join("公司 A");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&home).unwrap();
        super::super::opc::run(&root,&json!({"action":"employee","name":"甲","role":"编辑","prompt":"PRIVATE_MARKER","version":0,"id":""})).unwrap();
        let exe = base.join("test helper");
        fs::write(
            &exe,
            r#"#!/bin/sh
cat >/dev/null
echo '{"id":1,"result":{"serverInfo":{"name":"xopc-mcp"}}}'
echo '{"id":2,"result":{"tools":[{"name":"xopc_get_employee"},{"name":"xopc_search_memory"}]}}'
"#,
        )
        .unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
        (d, home, root, exe)
    }
    fn prepare(home: &Path, root: &Path, exe: &Path, client: &str) -> Value {
        let mut req = json!({"action":"preview","client":client,"native":true});
        let response = transact(home, root, &req, exe).unwrap();
        assert!(!response.to_string().contains("PRIVATE_MARKER"));
        req["token"] = response["token"].clone();
        req["action"] = json!("apply");
        req
    }
    #[test]
    fn isolated_cycle() {
        let (_d, home, root, exe) = setup();
        for c in catalog(&home) {
            let Some(path) = &c.path else { continue };
            assert!(path.starts_with(&home));
            let initial = if c.id == "codex" {
                "# keep me\n[other]\nvalue = 42\n"
            } else {
                r#"{"other":12345678901234567890123456789}"#
            };
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, initial).unwrap();
            let req = prepare(&home, &root, &exe, c.id);
            assert_eq!(read(path).unwrap().unwrap(), initial);
            let mut changed = req.clone();
            changed["writable"] = json!(true);
            assert!(transact(&home, &root, &changed, &exe).is_err());
            transact(&home, &root, &req, &exe).unwrap();
            let config = read(path).unwrap().unwrap();
            assert!(config.contains("xopc") && config.contains("other"));
            let files = receipt(&c).unwrap().unwrap().roles;
            if let Some(dir) = &c.agents {
                assert_eq!(files.len(), 1);
                let content = read(&dir.join(files.keys().next().unwrap()))
                    .unwrap()
                    .unwrap();
                assert!(
                    content.contains("xopc_get_employee") && !content.contains("PRIVATE_MARKER")
                );
            }
            let sync = prepare(&home, &root, &exe, c.id);
            transact(&home, &root, &sync, &exe).unwrap();
            assert_eq!(read(path).unwrap().unwrap(), config);
            let token = disconnect_token(&c, &receipt(&c).unwrap().unwrap());
            assert!(
                transact(
                    &home,
                    &root,
                    &json!({"client":c.id,"action":"disconnect","token":"stale"}),
                    &exe
                )
                .is_err()
            );
            transact(
                &home,
                &root,
                &json!({"client":c.id,"action":"disconnect","token":token}),
                &exe,
            )
            .unwrap();
            assert!(receipt(&c).unwrap().is_none());
            let kept = read(path).unwrap().unwrap();
            assert!(!kept.contains("xopc") && kept.contains("other"));
            for f in files.keys() {
                assert!(!c.agents.as_ref().unwrap().join(f).exists())
            }
        }
    }
    #[test]
    fn foreign_or_edited_files_do_not_get_overwritten() {
        let (_d, h, r, b) = setup();
        let c = catalog(&h).into_iter().find(|c| c.id == "claude").unwrap();
        let f = c.path.as_ref().unwrap();
        let req = prepare(&h, &r, &b, c.id);
        fs::write(f, r#"{"mcpServers":{"xopc":{"command":"other"}}}"#).unwrap();
        assert!(transact(&h, &r, &req, &b).is_err());
        fs::write(f, "{}").unwrap();
        assert!(transact(&h, &r, &req, &b).is_err());
        transact(&h, &r, &prepare(&h, &r, &b, c.id), &b).unwrap();
        let original = fs::read(f).unwrap();
        let role = c
            .agents
            .as_ref()
            .unwrap()
            .join(receipt(&c).unwrap().unwrap().roles.keys().next().unwrap());
        fs::write(&role, "manual change").unwrap();
        assert!(transact(&h, &r, &json!({"client":c.id,"action":"disconnect"}), &b).is_err());
        assert_eq!(fs::read(f).unwrap(), original);
        assert_eq!(fs::read_to_string(role).unwrap(), "manual change");
        symlink(&r, h.join(".cursor")).unwrap();
        assert!(transact(&h, &r, &json!({"client":"cursor","action":"preview"}), &b).is_err());
        assert!(!r.join("mcp.json").exists());
    }
}
