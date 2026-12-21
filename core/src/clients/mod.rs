//! User-initiated integrations. Client IDs select fixed destinations. A vault
//! must never supply a config file, helper binary, role path, or shell command.
mod config;
mod detect;
mod files;
mod guide;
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

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum DelegationMode {
    Manual,
    Smart,
    Preferred,
    Full,
}

impl DelegationMode {
    fn requested(req: &Value) -> Result<Self> {
        if let Some(mode) = req.get("delegationMode") {
            return serde_json::from_value(mode.clone()).map_err(|_| "无效的委派模式。".into());
        }
        match req.get("autoDelegate") {
            Some(Value::Bool(false)) => Ok(Self::Manual),
            Some(Value::Bool(true)) => Ok(Self::Smart),
            None => Ok(Self::Preferred),
            _ => Err("无效的自动委派选项。".into()),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    tag: String,
    entry: String,
    roles: BTreeMap<String, String>,
    #[serde(rename = "rolePrefix", skip_serializing_if = "Option::is_none")]
    role_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guide: Option<guide::Record>,
    #[serde(rename = "delegationMode", skip_serializing_if = "Option::is_none")]
    delegation_mode: Option<DelegationMode>,
}
fn receipt(c: &Client) -> Result<Option<Receipt>> {
    parse_receipt(read(&c.receipt)?.as_deref())
}

fn parse_receipt(text: Option<&str>) -> Result<Option<Receipt>> {
    text.map(|s| serde_json::from_str(s).map_err(|_| "接入记录损坏，已停止修改。".to_owned()))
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
        let mode = c.agents.as_ref().map(|_| match owned {
            None => DelegationMode::Preferred,
            Some(r) if r.guide.is_none() => DelegationMode::Manual,
            Some(r) => r.delegation_mode.unwrap_or(DelegationMode::Smart),
        });
        let token=owned.filter(|r|Some(&r.tag)==current.as_ref()).map(|r|disconnect_token(c,r)).unwrap_or_default();
        // Only trust permissions from the exact config previously written for this workspace.
        let entry = owned.filter(|r| Some(&r.tag) == current.as_ref()).and_then(|r| {
            let raw = read(c.path.as_ref()?).ok()??;
            let value = if c.id == "zcode" { config::zget(&raw) } else { config::get(&raw, c.id == "codex") }.ok()??;
            (digest(value.to_string()) == r.entry).then_some(value)
        });
        let args = entry.as_ref().and_then(|v| v["args"].as_array()).map_or(&[][..], Vec::as_slice);
        let project = args.windows(2).find(|pair| pair[0] == "--project").and_then(|pair| pair[1].as_str()).unwrap_or_default();
        let editable = args.iter().any(|arg| arg == "--allow-edit");
        let recording = args.iter().any(|arg| arg == "--allow-record-delegation");
        let status=if record.is_err(){"接入记录不可用"}
          else if let Some(link)=owned{
            if current.as_ref()!=Some(&link.tag){"已配置其他工作区，请先在原工作区断开"}
            else if entry.is_some() {"已配置 · 客户端加载状态待核对"}else{"配置有变动，请核对"}
          }else if c.evidence.is_none(){"未检测到"}
          else if c.path.is_none(){"请使用手动导入"}
          else if c.id=="qoder"{"可接入用户配置 · CLI 兼容"}
          else if c.agents.is_some(){"支持 MCP 和原生员工"}
          else{"支持本地 MCP"};
        let evidence=if c.evidence.is_some(){"已发现本机应用或命令"}else{""};
        json!({"id":c.id,"name":c.name,"installed":c.evidence.is_some(),"evidence":evidence,
        "path":c.path.as_deref().and_then(Path::to_str).unwrap_or_default(),"automatic":c.path.is_some(),"native":c.agents.is_some(),"managed":owned.is_some(),"project":project,"editable":editable,"recordDelegation":recording,"delegationMode":mode,"autoDelegate":owned.is_some_and(|r| r.guide.is_some()),"status":status,"disconnectToken":token})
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
        "--client".into(),
        req["client"].as_str().ok_or("未知客户端")?.into(),
    ];
    if !project.is_empty() {
        a.extend(["--project".into(), project.into()]);
    }
    if req["writable"] == true {
        return Err("旧版新建权限已停用，请重新选择记忆权限。".into());
    }
    if req["editable"] == true {
        a.push("--allow-edit".into());
    }
    if req["recordDelegation"] == true {
        if !matches!(req["client"].as_str(), Some("codex" | "claude")) {
            return Err("仅 ChatGPT 和 Claude Code 支持自动记录委派成果。".into());
        }
        a.push("--allow-record-delegation".into());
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
    // Commit must check the exact receipt used to authorize this operation.
    let original_receipt = read(&c.receipt)?;
    let old = parse_receipt(original_receipt.as_deref())?;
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
        (Some(_), None) if disconnect => (),
        (Some(_), Some(_)) if disconnect => {
            return Err("xopc 服务配置已被修改，未执行断开。请核对配置后重试。".into());
        }
        (None, None) => (),
        _ => return Err("同名服务已存在或受管配置被修改，已停止操作。请手动核对。".into()),
    }
    let mut role_files = BTreeMap::new();
    let mut prefix = "xopc";
    let mut entry_new = None;
    let mut new_receipt = None;
    let mut guide_body = None;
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
        let mut delegation_mode = None;
        if req["native"] == true && c.agents.is_some() {
            if let Some(value) = req.get("rolePrefix") {
                prefix = value.as_str().ok_or("员工前缀必须是文本。")?;
            }
            let mode = DelegationMode::requested(req)?;
            role_files = roles::render(
                c.id,
                &workspace,
                prefix,
                &company,
                mode != DelegationMode::Manual,
            )?;
            if !role_files.is_empty() && mode != DelegationMode::Manual {
                delegation_mode = Some(mode);
                let mut body = roles::guide(&workspace, prefix, &company, mode)?;
                if req["recordDelegation"] == true {
                    body.push_str("\n\n仅主会话在本次实际委派的工作完成、已核实交付后，最终答复前调用一次 xopc_record_delegation，让系统自动判断并吸收有价值的经验。生成本次交付唯一的 requestId（如 UUID），提交简短标题 title、需求摘要 brief、交付与验证摘要 result、实际参与者 participants（每项含 employeeId 和个人贡献 result，主责在前）。只填必要摘要，不含对话原文、敏感信息或凭据。未委派、未完成、用户明确要求不记录时不写入。失败时如实说明，重试必须沿用相同 requestId 与内容。工具成功后只报告 taskId，不要求用户验收。");
                }
                if req["editable"] == true {
                    body.push_str("\n\n");
                    body.push_str(crate::MEMORY_INSTRUCTIONS);
                }
                guide_body = Some(body);
            }
        }
        if req["recordDelegation"] == true && guide_body.is_none() {
            return Err("自动记录委派成果需要在职员工、原生同步和自动委派模式。".into());
        }
        new_receipt = Some(Receipt {
            guide: None,
            delegation_mode,
            tag: workspace.clone(),
            role_prefix: (prefix != "xopc").then(|| prefix.to_owned()),
            entry: digest(value.to_string()),
            roles: role_files
                .iter()
                .map(|(k, v)| (k.clone(), digest(v)))
                .collect(),
        });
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
            if req["editable"] == true {
                "可整理已读取的记忆，不提供新建或删除工具"
            } else {
                "只读"
            },
            role_files.len(),
            value
        );
        if req["recordDelegation"] == true {
            summary
                .push_str("\n允许客户端自动判断委派成果并吸收有价值的经验，不创建待验收任务，不增加用户操作。");
        }
        if let Some(dir) = &c.agents
            && !role_files.is_empty()
        {
            if delegation_mode.is_none() {
                summary.push_str("\n手动委派：仅在用户明确指定员工或岗位时调用。");
            }
            summary.push_str(&format!(
                "\n写入目录：{}\n{}",
                dir.display(),
                role_files.keys().cloned().collect::<Vec<_>>().join("、")
            ))
        }
        if let Some(staff) = company["employees"].as_array().filter(|s| !s.is_empty()) {
            summary.push_str(if role_files.is_empty() {
                "\n模型偏好仅通过 MCP 提供。客户端不支持指定模型时，沿用主智能体或客户端默认设置。"
            } else {
                "\n原生员工模型（实际可用性由客户端和账号决定）"
            });
            for person in staff {
                let model = crate::employee_model(person, c.id)?;
                let display = if model.is_empty() {
                    "跟随主智能体"
                } else {
                    &model
                };
                let name = person["name"]
                    .as_str()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                summary.push_str(&format!(
                    "\n{name}（{}） · {display}",
                    person["id"].as_str().unwrap_or_default()
                ));
            }
        }
        entry_new = Some(value);
    }
    let mut changes = Vec::new();
    // Missing entries still participate in commit's preflight checks.
    let next = if disconnect && entry.is_none() {
        original.clone()
    } else if c.id == "zcode" {
        Some(config::zedit(text, entry_new.as_ref())?)
    } else {
        Some(config::edit(text, toml, entry_new.as_ref())?)
    };
    changes.push(Change::new(path.clone(), original, next));
    if !disconnect && req["editable"] == true {
        let directory = match req["project"].as_str().filter(|s| !s.is_empty()) {
            Some(project) if crate::valid_part(project) => format!("20-项目/{project}/xopc"),
            Some(_) => return Err("项目名称无法用于记忆目录。".into()),
            None => "40-共享资源/xopc".to_owned(),
        };
        let base = root.canonicalize().map_err(crate::failure)?;
        summary.push_str("\n由 xopc 补建缺失的主题笔记。断开连接时保留笔记。");
        for topic in ["用户偏好", "项目决策", "员工经验", "团队经验"] {
            let relative = format!("{directory}/{topic}.md");
            let path = base.join(&relative);
            if read(&path)?.is_none() {
                changes.push(Change::new(path, None, Some(format!("# {topic}\n"))));
                summary.push_str(&format!("\n新建 {relative}"));
            } else {
                summary.push_str(&format!("\n保留 {relative}"));
            }
        }
    }
    let prior = old.as_ref().map(|r| r.roles.clone()).unwrap_or_default();
    let mut missing = 0;
    let mut keys = prior.keys().chain(role_files.keys()).collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    for k in keys {
        if !roles::valid_filename(k, toml) {
            return Err("接入记录中的角色文件名无效".into());
        }
        let f = c.agents.as_ref().ok_or("不支持原生员工")?.join(k);
        let data = read(&f)?;
        if disconnect && data.is_none() {
            missing += 1;
        } else if data.as_ref().map(digest).as_ref() != prior.get(k) {
            if disconnect {
                return Err(format!(
                    "原生员工文件 {k} 已被修改，未执行断开。请先备份改动并恢复原文件后重试。"
                ));
            }
            return Err(format!("角色文件 {k} 已存在或被修改，请手动核对。"));
        }
        if !role_files.contains_key(k) {
            summary.push_str(&format!("\n将移除旧入口：{k}"));
        }
        changes.push(Change::new(f, data, role_files.get(k).cloned()));
    }
    let record = guide::plan(
        &c,
        old.as_ref().and_then(|r| r.guide.as_ref()),
        guide_body.as_deref(),
        &mut changes,
        &mut summary,
    )?;
    if let Some(r) = &mut new_receipt {
        r.guide = record;
    }
    let encoded = new_receipt
        .as_ref()
        .map(serde_json::to_string_pretty)
        .transpose()
        .map_err(|_| "无法生成接入记录")?;
    changes.push(Change::new(c.receipt.clone(), original_receipt, encoded));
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
    let _notes_lock = if !disconnect && req["editable"] == true {
        Some(crate::local_lock("writer.lock", false)?)
    } else {
        None
    };
    files::commit(changes)?;
    let message = if disconnect {
        let removed = prior.len() - missing;
        format!(
            "已断开连接。已移除 {removed} 个原生员工入口，另有 {missing} 个已缺失。请重新加载客户端以停止旧连接。"
        )
    } else {
        "配置已保存，本地助手握手通过。请在客户端重载 MCP 和岗位。".to_owned()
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
    #[test]
    fn recording_is_opt_in_and_independent_of_memory_access() {
        let (_d, home, root, exe) = setup();
        let original = fs::read_to_string(&exe).unwrap();
        let send = |r: &Value| transact(&home, &root, r, &exe);
        for (id, editable) in [("codex", true), ("claude", false)] {
            let mut req = json!({"action":"preview","client":id,"native":true,"project":"示例","editable":editable,"recordDelegation":true});
            let preview = send(&req).unwrap();
            assert!(
                preview["summary"]
                    .as_str()
                    .unwrap()
                    .contains("xopc_record_delegation")
            );
            req["token"] = preview["token"].clone();
            req["action"] = json!("apply");
            let helper = if editable {
                original.replace(
                    r#"{"name":"xopc_search_memory"}"#,
                    r#"{"name":"xopc_search_memory"},{"name":"xopc_update_memory"}"#,
                )
            } else {
                original.clone()
            };
            fs::write(&exe, &helper).unwrap();
            assert!(send(&req).unwrap_err().contains("握手"));
            fs::write(
                &exe,
                helper.replace(
                    r#"{"name":"xopc_search_memory"}"#,
                    r#"{"name":"xopc_search_memory"},{"name":"xopc_record_delegation"}"#,
                ),
            )
            .unwrap();
            send(&req).unwrap();
            let check = |expected| {
                let result = scan(&home, &root);
                let client = result["clients"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| r["id"] == id)
                    .unwrap();
                assert_eq!(client["recordDelegation"], Value::Bool(expected));
                assert_eq!(client["editable"], editable);
                assert_eq!(client["project"], "示例");
            };
            check(true);
            req["recordDelegation"] = json!(false);
            assert!(send(&req).is_err());
            req["action"] = json!("preview");
            let off = send(&req).unwrap();
            assert!(
                !off["summary"]
                    .as_str()
                    .unwrap()
                    .contains("xopc_record_delegation")
            );
            req["token"] = off["token"].clone();
            req["action"] = json!("apply");
            fs::write(&exe, &helper).unwrap();
            send(&req).unwrap();
            check(false);
        }
        for (client, native, mode) in [
            ("codex", true, "manual"),
            ("claude", false, "full"),
            ("gemini", true, "preferred"),
        ] {
            assert!(send(&json!({"action":"preview","client":client,"native":native,"delegationMode":mode,"recordDelegation":true})).is_err());
        }
    }
    #[test]
    fn editable_setup_seeds_missing_topics_only_on_confirm_and_keeps_them_on_disconnect() {
        let (_d, home, root, exe) = setup();
        let original = fs::read_to_string(&exe).unwrap();
        fs::write(
            &exe,
            original.replace(
                r#"{"name":"xopc_search_memory"}"#,
                r#"{"name":"xopc_search_memory"},{"name":"xopc_update_memory"}"#,
            ),
        )
        .unwrap();
        let c = catalog(&home)
            .into_iter()
            .find(|c| c.id == "codex")
            .unwrap();
        let send = |req: &Value| transact(&home, &root, req, &exe);
        for (project, folder) in [("", "40-共享资源/xopc"), ("甲", "20-项目/甲/xopc")] {
            let base = root.join(folder);
            let preview = json!({"action":"preview","client":"codex","project":project,"editable":true,"native":true,"autoDelegate":true});
            let plan = send(&preview).unwrap();
            assert!(!base.exists());
            assert!(
                plan["summary"]
                    .as_str()
                    .unwrap()
                    .contains("xopc_update_memory")
            );
            let mut apply = preview.clone();
            apply["action"] = json!("apply");
            apply["token"] = plan["token"].clone();
            fs::create_dir_all(&base).unwrap();
            let note = base.join("员工经验.md");
            fs::write(&note, "手写记录").unwrap();
            assert!(send(&apply).is_err());
            assert!(!base.join("用户偏好.md").exists());
            apply["token"] = send(&preview).unwrap()["token"].clone();
            send(&apply).unwrap();
            assert_eq!(fs::read_dir(&base).unwrap().count(), 4);
            assert_eq!(fs::read_to_string(&note).unwrap(), "手写记录");
            let token = disconnect_token(&c, &receipt(&c).unwrap().unwrap());
            send(&json!({"action":"disconnect","client":"codex","token":token})).unwrap();
            assert_eq!(fs::read_dir(&base).unwrap().count(), 4);
            assert_eq!(fs::read_to_string(&note).unwrap(), "手写记录");
        }
    }
    fn prepare(home: &Path, root: &Path, exe: &Path, client: &str) -> Value {
        let mut req = json!({"action":"preview","client":client,"native":true});
        let response = transact(home, root, &req, exe).unwrap();
        assert!(!response.to_string().contains("PRIVATE_MARKER"));
        req["token"] = response["token"].clone();
        req["action"] = json!("apply");
        req
    }
    fn architect() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf, Client) {
        let (d, home, root, exe) = setup();
        let employee = json!({
            "action":"employee", "id":"e1", "version":1, "name":"架构师",
            "role":"架构师", "prompt":"PRIVATE_MARKER"
        });
        super::super::opc::run(&root, &employee).unwrap();
        let c = catalog(&home)
            .into_iter()
            .find(|c| c.id == "codex")
            .unwrap();
        (d, home, root, exe, c)
    }
    #[test]
    fn delegation_modes_bind_preview_and_round_trip_without_changing_user_rules() {
        let (_d, home, root, exe) = setup();
        for (id, file) in [
            ("codex", "AGENTS.md"),
            ("claude", "CLAUDE.md"),
            ("gemini", "GEMINI.md"),
        ] {
            let c = catalog(&home).into_iter().find(|c| c.id == id).unwrap();
            let dir = c.agents.as_ref().unwrap().parent().unwrap();
            fs::create_dir_all(dir).unwrap();
            let path = dir.join(file);
            let user = "用户指令";
            fs::write(&path, user).unwrap();
            let send = |r: &Value| transact(&home, &root, r, &exe);
            let scanned = || {
                scan(&home, &root)["clients"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|row| row["id"] == id)
                    .unwrap()["delegationMode"]
                    .clone()
            };
            assert_eq!(scanned(), "preferred");
            let mut req = json!({"client":id,"action":"preview","native":true});
            let default = send(&req).unwrap();
            req["delegationMode"] = json!("unknown");
            assert!(send(&req).is_err());
            for (mode, label) in [
                ("preferred", "优先委派"),
                ("smart", "智能委派"),
                ("full", "全面委派"),
                ("manual", "手动委派"),
            ] {
                req["delegationMode"] = json!(mode);
                let plan = send(&req).unwrap();
                assert!(plan["summary"].as_str().unwrap().contains(label));
                if mode == "preferred" {
                    assert_eq!(plan["token"], default["token"]);
                }
                let mut apply = req.clone();
                apply["action"] = json!("apply");
                apply["token"] = plan["token"].clone();
                apply["delegationMode"] = json!(if mode == "full" { "smart" } else { "full" });
                assert!(send(&apply).is_err());
                apply["delegationMode"] = json!(mode);
                send(&apply).unwrap();
                assert_eq!(scanned(), mode);
                let text = fs::read_to_string(&path).unwrap();
                assert!(text.starts_with(user));
                if mode == "manual" {
                    assert_eq!(text, user);
                } else {
                    assert!(text.contains(label));
                }
                if mode == "smart" {
                    let mut old = receipt(&c).unwrap().unwrap();
                    old.delegation_mode = None;
                    fs::write(&c.receipt, serde_json::to_string_pretty(&old).unwrap()).unwrap();
                    assert_eq!(scanned(), "smart");
                }
            }
        }
    }

    #[test]
    fn delegation_round_trip_is_previewed_for_each_native_client() {
        let (_d, home, root, exe) = setup();
        for (id, file) in [
            ("codex", "AGENTS.md"),
            ("claude", "CLAUDE.md"),
            ("gemini", "GEMINI.md"),
        ] {
            let c = catalog(&home).into_iter().find(|c| c.id == id).unwrap();
            let dir = c.agents.as_ref().unwrap().parent().unwrap();
            fs::create_dir_all(dir).unwrap();
            let path = dir.join(file);
            let previous = "用户自有规则\r\n下一行";
            fs::write(&path, previous).unwrap();
            let send = |r: &Value| transact(&home, &root, r, &exe);
            let preview = json!({"client":id,"action":"preview","native":true,"autoDelegate":true});
            let plan = send(&preview).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), previous);
            let summary = plan["summary"].as_str().unwrap();
            assert!(
                summary.contains(path.to_str().unwrap())
                    && summary.contains("<!-- xopc:start -->")
                    && summary.contains("<!-- xopc:end -->")
            );
            let mut apply = preview.clone();
            apply["action"] = json!("apply");
            apply["token"] = plan["token"].clone();
            fs::write(&path, "concurrent").unwrap();
            assert!(send(&apply).is_err());
            fs::write(&path, previous).unwrap();
            send(&apply).unwrap();
            let installed = fs::read_to_string(&path).unwrap();
            assert!(
                installed.starts_with(previous) && summary.contains(&installed[previous.len()..])
            );
            let listed = scan(&home, &root);
            let row = listed["clients"]
                .as_array()
                .unwrap()
                .iter()
                .find(|client| client["id"] == id)
                .unwrap();
            assert_eq!(row["autoDelegate"], true);
            assert_eq!(row["delegationMode"], "smart");
            let disconnect =
                json!({"action":"disconnect","client":id,"token":row["disconnectToken"]});
            fs::write(
                &path,
                installed.replace("<!-- xopc:start -->", "<!-- xopc:start -->modified"),
            )
            .unwrap();
            assert!(send(&disconnect).is_err());
            fs::write(&path, &installed).unwrap();
            send(&disconnect).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), previous);
        }
    }

    #[test]
    fn codex_override_blocks_enable_but_not_disabling_or_cleanup() {
        let (_d, home, root, exe, c) = architect();
        let dir = c.agents.as_ref().unwrap().parent().unwrap();
        fs::create_dir_all(dir).unwrap();
        let path = dir.join("AGENTS.md");
        let over = dir.join("AGENTS.override.md");
        let send = |r: &Value| transact(&home, &root, r, &exe);
        let preview =
            json!({"client":"codex","action":"preview","native":true,"autoDelegate":true});
        fs::write(&over, "custom").unwrap();
        assert!(send(&preview).unwrap_err().contains("AGENTS.override.md"));
        fs::remove_file(&over).unwrap();
        symlink(root.join("missing"), &path).unwrap();
        assert!(send(&preview).is_err());
        fs::remove_file(&path).unwrap();
        for (native, auto) in [(true, false), (false, true), (true, true)] {
            let mut apply = preview.clone();
            apply["action"] = json!("apply");
            apply["token"] = send(&preview).unwrap()["token"].clone();
            send(&apply).unwrap();
            assert!(path.is_file());
            fs::write(&over, "custom").unwrap();
            if native && auto {
                super::super::opc::run(&root, &json!({"action":"dismiss","id":"e1","version":2}))
                    .unwrap();
            }
            let mut off =
                json!({"client":"codex","action":"preview","native":native,"autoDelegate":auto});
            let planned = send(&off).unwrap();
            assert!(
                planned["summary"]
                    .as_str()
                    .unwrap()
                    .contains("关闭自动委派")
            );
            off["action"] = json!("apply");
            off["token"] = planned["token"].clone();
            send(&off).unwrap();
            assert!(!path.exists());
            assert!(receipt(&c).unwrap().unwrap().guide.is_none());
            assert_eq!(fs::read_to_string(&over).unwrap(), "custom");
            fs::remove_file(&over).unwrap();
        }
    }

    #[test]
    fn codex_role_prefix_changes_require_a_fresh_preview() {
        let (_d, home, root, exe, c) = architect();
        let send = |req: &Value| transact(&home, &root, req, &exe);
        send(&prepare(&home, &root, &exe, c.id)).unwrap();
        let dir = c.agents.as_ref().unwrap();
        let default = dir.join("xopc-architect.toml");
        let studio = dir.join("studio-architect.toml");
        let renamed = dir.join("team-architect.toml");
        let preview = |prefix: &str| json!({"client":"codex","action":"preview","native":true,"rolePrefix":prefix});
        let apply = |prefix: &str, plan: &Value| {
            let mut req = preview(prefix);
            req["action"] = json!("apply");
            req["token"] = plan["token"].clone();
            send(&req)
        };
        let plan = send(&preview("studio")).unwrap();
        assert!(
            plan["summary"]
                .as_str()
                .unwrap()
                .contains("studio-architect.toml")
        );
        assert!(apply("team", &plan).is_err());
        assert!(default.exists() && !studio.exists() && !renamed.exists());
        apply("studio", &plan).unwrap();
        assert!(!default.exists());
        let body = fs::read_to_string(&studio).unwrap();
        let doc = body.parse::<toml_edit::DocumentMut>().unwrap();
        assert_eq!(doc["name"].as_str(), Some("studio-architect"));

        let rename = send(&preview("team")).unwrap();
        fs::write(&renamed, "foreign").unwrap();
        assert!(send(&preview("team")).is_err());
        assert!(apply("team", &rename).is_err());
        assert_eq!(fs::read_to_string(&renamed).unwrap(), "foreign");
        assert_eq!(fs::read_to_string(&studio).unwrap(), body);
        fs::remove_file(&renamed).unwrap();
        apply("team", &rename).unwrap();
        assert!(!studio.exists() && renamed.exists());
        assert!(apply("studio", &plan).is_err());
        let token = disconnect_token(&c, &receipt(&c).unwrap().unwrap());
        send(&json!({"client":"codex","action":"disconnect","token":token})).unwrap();
        assert!(!renamed.exists() && !studio.exists() && !c.receipt.exists());
    }
    #[test]
    fn codex_bare_agent_name_preserves_unmanaged_files() {
        let (_d, home, root, exe, c) = architect();
        let dir = c.agents.as_ref().unwrap();
        let send = |req: &Value| transact(&home, &root, req, &exe);
        let sync = || send(&prepare(&home, &root, &exe, c.id)).unwrap();
        let mut employee = json!({
            "action":"employee", "id":"e1", "version":2, "name":"架构师",
            "role":"架构师", "prompt":"PRIVATE_MARKER", "agentName":"chief"
        });
        super::super::opc::run(&root, &employee).unwrap();
        sync();
        let prefixed = dir.join("xopc-chief.toml");
        let original = fs::read(&prefixed).unwrap();
        let foreign = dir.join("xteam-architect.toml");
        fs::write(&foreign, "unmanaged").unwrap();
        employee["version"] = json!(3);
        employee["agentName"] = json!("xteam-architect");
        employee["usePrefix"] = json!(false);
        super::super::opc::run(&root, &employee).unwrap();
        let preview = json!({"client":"codex","action":"preview","native":true});
        assert!(send(&preview).unwrap_err().contains("xteam-architect.toml"));
        assert_eq!(fs::read(&prefixed).unwrap(), original);
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "unmanaged");

        employee["version"] = json!(4);
        employee["agentName"] = json!("chief");
        super::super::opc::run(&root, &employee).unwrap();
        sync();
        let bare = dir.join("chief.toml");
        assert!(!prefixed.exists());
        let body = fs::read_to_string(&bare).unwrap();
        let doc = body.parse::<toml_edit::DocumentMut>().unwrap();
        assert_eq!(doc["name"].as_str(), Some("chief"));
        sync();
        assert_eq!(fs::read_to_string(&bare).unwrap(), body);
        let token = disconnect_token(&c, &receipt(&c).unwrap().unwrap());
        send(&json!({"client":"codex","action":"disconnect","token":token})).unwrap();
        assert!(!bare.exists() && !prefixed.exists() && !c.receipt.exists());
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "unmanaged");
    }
    #[test]
    fn codex_migrates_legacy_role_without_overwriting_edits() {
        let (_d, home, root, exe, c) = architect();
        let dir = c.agents.as_ref().unwrap();
        fs::create_dir_all(dir).unwrap();
        let send = |req: &Value| transact(&home, &root, req, &exe);
        let mut req = json!({"client":"codex","action":"preview","native":false});
        req["token"] = send(&req).unwrap()["token"].clone();
        req["action"] = json!("apply");
        send(&req).unwrap();

        // Seed the previous filename and receipt independently of the current renderer.
        let mut old = receipt(&c).unwrap().unwrap();
        let stem = format!("xopc-{}-e1", old.tag);
        let key = format!("{stem}.toml");
        let legacy = dir.join(&key);
        let target = dir.join("xopc-architect.toml");
        let original = format!(
            "name = \"{stem}\"\ndescription = \"架构师\"\ndeveloper_instructions = \"xopc_get_employee e1\"\n"
        );
        fs::write(&legacy, &original).unwrap();
        old.roles.insert(key.clone(), digest(&original));
        let record = json!({"tag":old.tag,"entry":old.entry,"roles":old.roles}).to_string();
        fs::write(&c.receipt, &record).unwrap();

        let preview = json!({"client":"codex","action":"preview","native":true});
        let plan = send(&preview).unwrap();
        let summary = plan["summary"].as_str().unwrap();
        assert!(summary.contains("xopc-architect.toml"), "{summary}");
        assert!(summary.contains(&key));
        let apply = json!({"client":"codex","action":"apply","native":true,"token":plan["token"]});
        for (path, edited) in [(&target, "foreign"), (&legacy, "manual edit")] {
            fs::write(path, edited).unwrap();
            assert!(send(&preview).is_err());
            assert!(send(&apply).is_err());
            assert_eq!(fs::read_to_string(path).unwrap(), edited);
            assert_eq!(fs::read_to_string(&c.receipt).unwrap(), record);
            if path == &target {
                assert_eq!(fs::read_to_string(&legacy).unwrap(), original);
                fs::remove_file(&target).unwrap();
            } else {
                assert!(!target.exists());
                fs::write(&legacy, &original).unwrap();
            }
        }

        send(&apply).unwrap();
        assert!(!legacy.exists());
        let body = fs::read_to_string(&target).unwrap();
        let doc = body.parse::<toml_edit::DocumentMut>().unwrap();
        assert_eq!(doc["name"].as_str(), Some("xopc-architect"));
        let current = receipt(&c).unwrap().unwrap();
        assert_eq!(
            current.roles,
            BTreeMap::from([("xopc-architect.toml".into(), digest(body))])
        );
        let token = disconnect_token(&c, &current);
        send(&json!({"client":"codex","action":"disconnect","token":token})).unwrap();
        assert!(!target.exists() && !legacy.exists() && !c.receipt.exists());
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
    fn disconnect_cleans_remaining_files_after_partial_removal() {
        for missing in ["role", "service", "config", "all"] {
            let (_d, home, root, exe, c) = architect();
            let path = c.path.as_ref().unwrap();
            let dir = c.agents.as_ref().unwrap();
            fs::create_dir_all(dir).unwrap();
            let kept = "# preserve\n[mcp_servers.other]\ncommand = 'other'\n";
            fs::write(path, kept).unwrap();
            let foreign = dir.join("xteam-architect.toml");
            fs::write(&foreign, "unmanaged").unwrap();
            let send = |req: &Value| transact(&home, &root, req, &exe);
            send(&prepare(&home, &root, &exe, c.id)).unwrap();
            let role = dir.join("xopc-architect.toml");
            let token = disconnect_token(&c, &receipt(&c).unwrap().unwrap());
            if matches!(missing, "role" | "all") {
                fs::remove_file(&role).unwrap();
            }
            if matches!(missing, "config" | "all") {
                fs::remove_file(path).unwrap();
            } else if missing == "service" {
                fs::write(path, kept).unwrap();
            }
            let result = send(&json!({"client":"codex","action":"disconnect","token":token}))
                .unwrap_or_else(|e| panic!("missing {missing}: {e}"));
            let absent = usize::from(matches!(missing, "role" | "all"));
            let message = result["message"].as_str().unwrap();
            assert!(message.contains(&format!("已移除 {} 个", 1 - absent)));
            assert!(message.contains(&format!("{absent} 个已缺失")));
            assert!(!role.exists() && !c.receipt.exists());
            assert_eq!(fs::read_to_string(&foreign).unwrap(), "unmanaged");
            if matches!(missing, "config" | "all") {
                assert!(!path.exists());
            } else {
                let config = fs::read_to_string(path).unwrap();
                assert!(config.contains(kept) && !config.contains("xopc"));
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
        let token = disconnect_token(&c, &receipt(&c).unwrap().unwrap());
        let disconnect = json!({"client":c.id,"action":"disconnect","token":token});
        let conflict = r#"{"mcpServers":{"xopc":{"command":"other"}}}"#;
        fs::write(f, conflict).unwrap();
        assert!(transact(&h, &r, &disconnect, &b).is_err());
        assert_eq!(fs::read_to_string(f).unwrap(), conflict);
        assert!(c.receipt.exists() && role.exists());
        fs::write(f, &original).unwrap();
        fs::write(&role, "manual change").unwrap();
        assert!(transact(&h, &r, &disconnect, &b).is_err());
        assert!(c.receipt.exists());
        assert_eq!(fs::read(f).unwrap(), original);
        assert_eq!(fs::read_to_string(role).unwrap(), "manual change");
        symlink(&r, h.join(".cursor")).unwrap();
        assert!(transact(&h, &r, &json!({"client":"cursor","action":"preview"}), &b).is_err());
        assert!(!r.join("mcp.json").exists());
    }
}
