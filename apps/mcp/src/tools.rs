use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use xopc_core::{load, save, search};

type Reply<T> = Result<T, &'static str>;
const INVALID: &str = "参数错误，请按工具定义提供必填字段，不要添加其他字段。";
const ROOT_ERROR: &str = "请提供有效的本地工作区绝对路径，不支持链接或已更换的目录。";
const SAVE: &str = "xopc_save_memory";
const TOOLS: [(&str, &str); 7] = [
    (
        "xopc_list_employees",
        "列出工作区员工与内置岗位模板的 ID、姓名和岗位。",
    ),
    (
        "xopc_get_employee",
        "按员工或模板 ID 读取岗位、已绑定技能和公司规则。",
    ),
    (
        "xopc_list_teams",
        "列出工作区团队、负责人、成员 ID 和协作模式。",
    ),
    (
        "xopc_get_team",
        "按团队 ID 读取成员岗位、技能及协作指令，不执行任务。",
    ),
    (
        "xopc_search_memory",
        "按路径或正文关键词搜索授权范围内的 Markdown 笔记，返回摘要，默认 10 条。",
    ),
    (
        "xopc_read_memory",
        "按检索返回的库内相对路径读取一篇 Markdown 笔记。",
    ),
    (
        SAVE,
        "将一篇新 Markdown 笔记写入 00-收件箱。title 只填文件名，不可传目录或覆盖已有文件。",
    ),
];

#[derive(PartialEq, Eq)]
struct Location {
    root: PathBuf,
    created: Option<SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64),
}
impl Location {
    fn resolve(root: &Path) -> Reply<Self> {
        if !root.is_absolute() {
            return Err(ROOT_ERROR);
        }
        let meta = fs::symlink_metadata(root).map_err(|_| ROOT_ERROR)?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(ROOT_ERROR);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(ROOT_ERROR);
            }
        }
        Ok(Self {
            root: root.canonicalize().map_err(|_| ROOT_ERROR)?,
            created: meta.created().ok(),
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (meta.dev(), meta.ino())
            },
        })
    }
}
pub struct Server {
    location: Location,
    workspace_tag: Option<String>,
    project: Option<String>,
    writable: bool,
}

fn leaf(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && !s.starts_with('.')
        && !s.ends_with('.')
        && !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
}
fn string(value: &Value, max: usize) -> Reply<&str> {
    value
        .as_str()
        .filter(|s| s.len() <= max && !s.trim().is_empty() && !s.contains('\0'))
        .ok_or(INVALID)
}
fn schema(name: &str) -> Value {
    let text = |max: usize| json!({"type":"string","minLength":1,"maxLength":max});
    let (props, keys) = match name {
        "xopc_get_team" | "xopc_get_employee" => (json!({"id":text(128)}), vec!["id"]),
        "xopc_search_memory" => (
            json!({"query":text(512),"limit":{"type":"integer","minimum":1,"maximum":20}}),
            vec!["query"],
        ),
        "xopc_read_memory" => (json!({"path":text(2048)}), vec!["path"]),
        SAVE => (
            json!({"title":text(180),"content":text(65536)}),
            vec!["title", "content"],
        ),
        _ => (json!({}), vec![]),
    };
    json!({"type":"object","additionalProperties":false,"properties":props,"required":keys})
}
impl Server {
    pub fn parse(args: Vec<OsString>) -> Reply<Self> {
        let mut root = None;
        let mut workspace_tag = None;
        let mut project = None;
        let mut writable = false;
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            match arg.to_str() {
                Some("--workspace") if root.is_none() => {
                    root = Some(PathBuf::from(iter.next().ok_or(ROOT_ERROR)?))
                }
                Some("--workspace-tag") if workspace_tag.is_none() => {
                    let raw = iter
                        .next()
                        .and_then(|v| v.into_string().ok())
                        .filter(|v| v.len() == 12 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                        .ok_or("工作区标识必须为 12 位十六进制字符。")?;
                    workspace_tag = Some(raw.to_ascii_lowercase());
                }
                Some("--project") if project.is_none() => {
                    let name = iter
                        .next()
                        .and_then(|s| s.into_string().ok())
                        .filter(|s| leaf(s) && s.len() <= 255 && !s.starts_with("--"))
                        .ok_or("请指定单个有效项目名。")?;
                    project = Some(name);
                }
                Some("--allow-write") if !writable => writable = true,
                _ => return Err("未知或重复参数，使用 --help 查看用法。"),
            }
        }
        let location = Location::resolve(&root.ok_or(ROOT_ERROR)?)?;
        let server = Self {
            location,
            workspace_tag,
            project,
            writable,
        };
        server.check_workspace()?;
        Ok(server)
    }
    fn check_workspace(&self) -> Reply<()> {
        let root = &self.location.root;
        if Location::resolve(root)? != self.location {
            return Err(ROOT_ERROR);
        }
        if let Some(expected) = &self.workspace_tag {
            let current = xopc_core::workspace_tag(root).map_err(|_| ROOT_ERROR)?;
            if &current != expected {
                return Err("工作区标识不匹配，已拒绝访问，请在 xopc 重新连接客户端。");
            }
        }
        Ok(())
    }
    pub fn available(&self, name: &str) -> bool {
        (self.writable || name != SAVE) && TOOLS.iter().any(|(n, _)| name == *n)
    }
    pub fn catalog(&self) -> Vec<Value> {
        TOOLS.iter().filter(|(name,_)|self.available(name)).map(|&(name,description)|json!({
            "name":name,"description":description,"inputSchema":schema(name),
            "annotations":{"readOnlyHint":name!=SAVE,"destructiveHint":false,"openWorldHint":false}
        })).collect()
    }
    fn notes(&self) -> Reply<Vec<xopc_core::Note>> {
        const SCAN: &str = "读取笔记失败，请检查工作区权限和 UTF-8 编码。";
        let root = &self.location.root;
        let Some(project) = self.project.as_deref() else {
            return load(root).map_err(|_| SCAN);
        };
        // Match actual directory entries, not path fragments supplied by an MCP caller.
        // Inspect each intermediate directory before recursing into it.
        fn directory(base: &Path, name: &str) -> Reply<Option<PathBuf>> {
            for item in fs::read_dir(base).map_err(|_| SCAN)? {
                let entry = item.map_err(|_| SCAN)?;
                if entry.file_name() != name {
                    continue;
                }
                if !entry.file_type().map_err(|_| SCAN)?.is_dir() {
                    return Ok(None);
                }
                return Location::resolve(&entry.path()).map(|loc| Some(loc.root));
            }
            Ok(None)
        }
        let mut notes = vec![];
        let mut append = |parent: &Path, prefix: &str| -> Reply<()> {
            if let Some(dir) = directory(parent, project)? {
                for mut note in load(&dir).map_err(|_| SCAN)? {
                    if prefix.is_empty() && project == "20-项目" && note.path.contains('/') {
                        continue;
                    }
                    note.path = format!("{prefix}{project}/{}", note.path);
                    note.project = project.into();
                    notes.push(note);
                }
            }
            Ok(())
        };
        append(root, "")?;
        if let Some(parent) = directory(root, "20-项目")? {
            append(&parent, "20-项目/")?;
        }
        notes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(notes)
    }
    pub fn call(&self, name: &str, args: &Value) -> Reply<Value> {
        let spec = schema(name);
        if !self.available(name)
            || args
                .as_object()
                .ok_or(INVALID)?
                .keys()
                .any(|k| spec["properties"].get(k).is_none())
        {
            return Err(INVALID);
        }
        let root = &self.location.root;
        self.check_workspace()?;
        match name {
            SAVE => {
                let title = string(&args["title"], 180)?;
                if !leaf(title) {
                    return Err(INVALID);
                }
                let stem = if title.to_ascii_lowercase().ends_with(".md") {
                    &title[..title.len() - 3]
                } else {
                    title
                };
                if !leaf(stem) {
                    return Err(INVALID);
                }
                let path = format!("00-收件箱/{stem}.md");
                save(root, &path, string(&args["content"], 65536)?, None)
                    .map_err(|_| "新建失败，请检查标题、同名文件或目录权限。")?;
                Ok(json!({"path":path,"created":true}))
            }
            "xopc_search_memory" | "xopc_read_memory" => {
                // Only return exact paths from the trusted scanner. Never join user paths.
                let notes = self.notes()?;
                if name == "xopc_read_memory" {
                    let path = string(&args["path"], 2048)?;
                    if !path.split('/').all(leaf) {
                        return Err(INVALID);
                    }
                    let note = notes
                        .iter()
                        .find(|n| n.path == path)
                        .ok_or("未找到可访问的笔记。")?;
                    if note.content.len() > 128 * 1024 {
                        return Err("笔记超过 128 KiB，请在桌面端查看。");
                    }
                    return Ok(json!({"note":note}));
                }
                let query = string(&args["query"], 512)?;
                let limit = match args.get("limit") {
                    None => 10,
                    Some(v) => v.as_u64().filter(|n| (1..=20).contains(n)).ok_or(INVALID)? as usize,
                };
                let matches = search(&notes, query, None);
                let results=matches.iter().take(limit).map(|note|json!({
                    "path":note.path,"project":note.project,"excerpt":note.content.chars().take(180).collect::<String>()
                })).collect::<Vec<_>>();
                Ok(json!({"results":results,"total":matches.len()}))
            }
            _ => {
                let state = xopc_core::company_snapshot(root)
                    .map_err(|_| "无法读取公司数据，请检查文件与权限。")?;
                company(&state, name, args)
            }
        }
    }
}

fn rows<'a>(state: &'a Value, key: &str) -> Reply<&'a [Value]> {
    state[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or("公司数据格式异常。")
}
fn details(state: &Value, person: &Value) -> Reply<Value> {
    let mut person = person.clone();
    let skills = rows(state, "skills")?;
    let mut bound = Vec::new();
    if let Some(ids) = person["skillIds"].as_array() {
        for id in ids {
            bound.push(
                skills
                    .iter()
                    .find(|s| s["id"] == *id)
                    .ok_or("无效的技能引用。")?,
            );
        }
    }
    person["skills"] = json!(bound);
    Ok(person)
}
fn company(state: &Value, name: &str, args: &Value) -> Reply<Value> {
    let mut out = json!({"company":state["company"],"workspaceTag":state["workspaceTag"]});
    match name{
        "xopc_list_employees"=>{
            for key in ["employees","templates"]{
                out[key]=Value::Array(rows(state,key)?.iter().map(|e|json!({"id":e["id"],"name":e["name"],"role":e["role"]})).collect());
            }
        }
        "xopc_list_teams"=>out["teams"]=Value::Array(rows(state,"teams")?.iter().map(|t|json!({"id":t["id"],"name":t["name"],"lead":t["lead"],"members":t["members"],"mode":t["mode"]})).collect()),
        "xopc_get_employee"|"xopc_get_team"=>{
            let id=string(&args["id"],128)?;
            for key in ["direction","goal","rules"]{out[key]=state[key].clone();}
            let employees=rows(state,"employees")?;
            if name=="xopc_get_employee"{
                let person=employees.iter().chain(rows(state,"templates")?).find(|e|e["id"]==id).ok_or("找不到员工或模板。")?;
                out["employee"]=details(state,person)?;
            }else{
                let team=rows(state,"teams")?.iter().find(|t|t["id"]==id).ok_or("找不到团队。")?;
                let instructions=match team["mode"].as_str(){
                    Some("sequence")=>"按成员顺序交接，每次将上一岗位的成果交给下一岗位。",
                    Some("parallel")=>"分配互不冲突的独立工作，并行完成后汇总。",
                    Some("review")=>"首位成员先完成初稿，其他成员独立复核。",
                    Some("custom")=>"遵循团队 workflow 字段，流程缺失时先确认。",
                    _=>"负责人先制定方案，然后分工执行并汇总验收。"
                };
                let mut members=Vec::new();
                for member in rows(team,"members")?{
                    let person=employees.iter().find(|e|e["id"]==*member).ok_or("团队存在无效成员。")?;
                    members.push(details(state,person)?);
                }
                out["instructions"]=json!(instructions);
                out["team"]=team.clone();
                out["members"]=Value::Array(members);
            }
        }
        _=>return Err(INVALID)
    }
    Ok(out)
}
