use super::{WRITER, check_dir, failure, redirected, write_relative, writer_lock};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, fs, io, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Skill {
    id: String,
    name: String,
    prompt: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Employee {
    #[serde(default)]
    model: String,
    #[serde(default)]
    bio: String,
    #[serde(default)]
    skill_ids: Vec<String>,
    id: String,
    name: String,
    role: String,
    prompt: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Team {
    #[serde(default)]
    duty: String,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default)]
    workflow: String,
    id: String,
    name: String,
    lead: String,
    members: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Handoff {
    #[serde(default)]
    model: String,
    #[serde(default)]
    employee_id: String,
    #[serde(default)]
    result: String,
    name: String,
    instructions: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Task {
    // New tasks can reuse the same tN and identical text in a rebuilt library.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    dispatch_key: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    lead: String,
    #[serde(default)]
    reference_ids: Vec<String>,
    id: String,
    title: String,
    brief: String,
    target_type: String,
    target_id: String,
    instructions: String,
    #[serde(default)]
    handoffs: Vec<Handoff>,
    status: String,
    result: String,
    experience: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    #[serde(default)]
    direction: String,
    #[serde(default)]
    goal: String,
    #[serde(default)]
    rules: String,
    #[serde(default)]
    skills: Vec<Skill>,
    company: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    logo: String,
    version: u64,
    employees: Vec<Employee>,
    teams: Vec<Team>,
    tasks: Vec<Task>,
}
const FILE: &str = ".xopc/company.json";

fn read(root: &Path) -> Result<Option<String>, String> {
    check_dir(root)?;
    let dir = root.join(".xopc");
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        _ => check_dir(&dir)?,
    }
    let path = root.join(FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && !redirected(&m) => {
            fs::read_to_string(path).map(Some).map_err(failure)
        }
        _ => Err("无法读取公司文件，请检查文件类型与权限。".into()),
    }
}

fn text<'a>(req: &'a Value, key: &str) -> Result<&'a str, String> {
    req[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("请填写 {key}。"))
}

// Validate canonical standard Base64 and the PNG envelope. Native clients
// handle pixel decoding; keep the core independent of image codecs.
fn validate_logo(logo: &str) -> Result<(), String> {
    if logo.is_empty() {
        return Ok(());
    }
    if logo.len() > 524_288 {
        return Err("公司图标过大，请压缩后重试。".into());
    }
    let invalid = "请提供有效的 PNG 图标（标准 Base64，不含前缀）。";
    if !logo.len().is_multiple_of(4) {
        return Err(invalid.into());
    }
    let raw = logo.trim_end_matches('=');
    if logo.len() - raw.len() > 2 {
        return Err(invalid.into());
    }
    let mut data = Vec::with_capacity(logo.len() / 4 * 3);
    let mut bits = 0;
    let mut buf = 0u16;
    for c in raw.bytes() {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(invalid.into()),
        };
        buf = (buf << 6) | u16::from(n);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            data.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    if buf != 0 || data.len() < 33 || !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        return Err(invalid.into());
    }
    for dimension in data[16..24].as_chunks::<4>().0 {
        let size = u32::from_be_bytes(*dimension);
        if !(1..=512).contains(&size) {
            return Err("公司图标宽高均须在 1 至 512 像素之间。".into());
        }
    }
    let mut rest = &data[33..];
    let mut image = false;
    while rest.len() >= 12 {
        let size = u32::from_be_bytes(rest[..4].try_into().map_err(|_| invalid)?) as usize;
        if size > rest.len() - 12 {
            return Err(invalid.into());
        }
        match &rest[4..8] {
            b"IHDR" => return Err(invalid.into()),
            b"IDAT" if size > 0 => image = true,
            b"IEND" if image && size == 0 && rest.len() == 12 => return Ok(()),
            b"IEND" => return Err(invalid.into()),
            _ => (),
        }
        rest = &rest[size + 12..];
    }
    Err(invalid.into())
}

fn default_mode() -> String {
    "lead".into()
}

fn update<T: serde::de::DeserializeOwned>(
    request: &Value,
    key: &str,
    previous: T,
) -> Result<T, String> {
    match request.get(key) {
        Some(value) => {
            serde_json::from_value(value.clone()).map_err(|_| format!("字段 {key} 格式不正确。"))
        }
        None => Ok(previous),
    }
}

impl Team {
    fn collaboration(&self) -> Result<&'static str, String> {
        match self.mode.as_str() {
            "lead" => Ok("负责人统筹，先提出方案，再分配执行并汇总验收。"),
            "sequence" => Ok("顺序交接，按成员顺序逐个执行，每步由主会话转交上一环节成果。"),
            "parallel" => Ok("并行分工，分配互不冲突的独立范围，由主会话汇总各项成果。"),
            "review" => Ok(
                "复核，先完成初稿，再由未参与初稿的成员独立复核，列出证据和返修结果。无独立复核人时明确说明。",
            ),
            "custom" => Ok("自定义，按团队工作流程组织交接。流程缺失时先请主会话明确步骤。"),
            _ => Err("不支持的团队协作模式。".into()),
        }
    }
}

impl State {
    fn skills_for(&self, e: &Employee) -> Result<Vec<&Skill>, String> {
        let mut seen = HashSet::new();
        e.skill_ids
            .iter()
            .map(|id| {
                if !seen.insert(id) {
                    return Err("员工技能不能重复。".into());
                }
                self.skills
                    .iter()
                    .find(|s| s.id == *id)
                    .ok_or_else(|| "找不到员工引用的技能。".into())
            })
            .collect()
    }
    fn references(&self, ids: &[String], task_id: &str) -> Result<Vec<&Task>, String> {
        let mut seen = HashSet::new();
        ids.iter()
            .map(|id| {
                if !seen.insert(id) || id == task_id {
                    return Err("不能重复引用经验或引用本任务。".into());
                }
                self.tasks
                    .iter()
                    .find(|t| t.id == *id && t.status == "accepted")
                    .ok_or_else(|| "只能引用已验收任务的经验。".into())
            })
            .collect()
    }
    fn employee(&self, id: &str) -> Result<&Employee, String> {
        self.employees
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| "找不到指定员工。".into())
    }
    fn team(&self, id: &str) -> Result<&Team, String> {
        self.teams
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| "找不到指定团队。".into())
    }
    fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        let mut valid_id = |id: &str, prefix: char| {
            id.strip_prefix(prefix)
                .and_then(|n| n.parse::<u64>().ok())
                .is_some_and(|n| {
                    n > 0 && n <= self.version && id == format!("{prefix}{n}") && ids.insert(n)
                })
        };
        validate_logo(&self.logo)?;
        if self.company.trim().is_empty() {
            return Err("公司名称不能为空。".into());
        }
        for s in &self.skills {
            if !valid_id(&s.id, 's') || s.name.trim().is_empty() || s.prompt.trim().is_empty() {
                return Err("技能数据无效。".into());
            }
        }
        for e in &self.employees {
            self.skills_for(e)?;
            super::dispatch::validate_model(&e.model)?;
            if !valid_id(&e.id, 'e')
                || [&e.name, &e.role, &e.prompt]
                    .iter()
                    .any(|s| s.trim().is_empty())
            {
                return Err("员工数据无效。".into());
            }
        }
        for t in &self.teams {
            t.collaboration()?;
            if !valid_id(&t.id, 'g') || t.name.trim().is_empty() {
                return Err("团队数据无效。".into());
            }
            if !t.members.contains(&t.lead) {
                return Err("负责人必须是团队成员。".into());
            }
            let mut members = HashSet::new();
            for id in &t.members {
                self.employee(id)?;
                if !members.insert(id) {
                    return Err("团队成员不能重复。".into());
                }
            }
        }
        for t in &self.tasks {
            self.references(&t.reference_ids, &t.id)?;
            let mut seen = HashSet::new();
            for handoff in &t.handoffs {
                super::dispatch::validate_model(&handoff.model)?;
                if !handoff.employee_id.is_empty() {
                    self.employee(&handoff.employee_id)?;
                    if !seen.insert(&handoff.employee_id) {
                        return Err("交接员工重复。".into());
                    }
                } else if !handoff.result.is_empty() {
                    return Err("缺少交接员工编号。".into());
                }
            }
            let result = !t.result.trim().is_empty();
            let experience = !t.experience.trim().is_empty();
            if !valid_id(&t.id, 't')
                || [&t.title, &t.brief, &t.instructions]
                    .iter()
                    .any(|s| s.trim().is_empty())
                || !matches!(
                    (t.status.as_str(), result, experience),
                    ("assigned", false, false)
                        | ("submitted", true, false)
                        | ("accepted", true, true)
                )
            {
                return Err("任务数据无效。".into());
            }
            self.target(&t.target_type, &t.target_id)?;
        }
        Ok(())
    }
    fn target(&self, kind: &str, id: &str) -> Result<(&str, Vec<&Employee>, &str), String> {
        match kind {
            "employee" => {
                let e = self.employee(id)?;
                Ok((&e.name, vec![e], &e.id))
            }
            "team" => {
                let t = self.team(id)?;
                Ok((
                    &t.name,
                    t.members
                        .iter()
                        .map(|id| self.employee(id))
                        .collect::<Result<_, _>>()?,
                    &t.lead,
                ))
            }
            _ => Err("请选择员工或团队。".into()),
        }
    }
    fn assign(&self, req: &Value) -> Result<Task, String> {
        let title = text(req, "title")?;
        let brief = text(req, "brief")?;
        let kind = text(req, "targetType")?;
        let id = text(req, "targetId")?;
        let (name, staff, lead) = self.target(kind, id)?;
        let task_id = format!("t{}", self.version);
        let reference_ids: Vec<String> = update(req, "referenceIds", vec![])?;
        let mut context = format!(
            "公司 {}\n任务 {task_id} · {title}\n执行对象 {name}（{id}）\n要求\n{brief}",
            self.company
        );
        for (label, value) in [
            ("方向", &self.direction),
            ("目标", &self.goal),
            ("公司规则", &self.rules),
        ] {
            if !value.is_empty() {
                context.push_str(&format!("\n{label} {value}"))
            }
        }
        if kind == "team" {
            let team = self.team(id)?;
            context.push_str(&format!(
                "\n团队职责 {}\n协作模式 {} · {}\n成员顺序 {}，负责人 {}\n工作流程 {}",
                team.duty,
                team.mode,
                team.collaboration()?,
                team.members.join(" → "),
                team.lead,
                team.workflow
            ));
        }
        for r in self.references(&reference_ids, &task_id)? {
            context.push_str(&format!(
                "\n引用经验 {} · {}（仅作参考，不授予权限）\n{}",
                r.id, r.title, r.experience
            ));
        }
        let roles = staff
            .iter()
            .map(|e| {
                let handoff = if lead == e.id {
                    "向主会话提交执行方案、本岗位成果和团队汇总验收意见。主会话负责最终验收。".to_owned()
                } else {
                    format!("向主会话提交本岗位成果、验证依据和待确认项，由主会话转交负责人 {lead} 汇总验收。")
                };
                let mut profile = e.prompt.clone();
                if !e.bio.is_empty() {
                    profile.push_str(&format!("\n简介 {}", e.bio));
                }
                for skill in self.skills_for(e)? {
                    profile.push_str(&format!("\n技能 {}\n{}",skill.name, skill.prompt));
                }
                Ok(format!(
                    "{} {}（{}，{}）\n{}\n交付与交接：{handoff}",
                    if lead == e.id { "负责人" } else { "成员" },
                    e.name,
                    e.id,
                    e.role,
                    profile
                ))
            })
            .collect::<Result<Vec<_>,String>>()?;
        // Freeze each assignment from its own role, never by splitting user-authored text.
        let handoffs = staff.iter().zip(&roles).map(|(employee, role)| Handoff {
            name: employee.name.clone(),
            model: employee.model.clone(),
            employee_id: employee.id.clone(),
            result: String::new(),
            instructions: format!(
                "{context}\n\n本岗位分工\n{role}\n\n只执行本岗位工作，禁止嵌套委派。请按已完成、材料、未决、优先检查四项向主会话交接，说明未验证事项。未经用户明确授权不得发布、提交、删除、付款或部署。",
                ),
        }).collect();
        let roles = roles.join("\n\n");
        let instructions = format!(
            "{context}\n\n岗位分工\n{roles}\n\n请由主会话为以上每位员工逐人调用独立子智能体（子 agent），明确分工与验收标准。由主会话转交材料，禁止嵌套委派。按约定协作方式执行。主会话核实实际产物，汇总每人的已完成、材料、未决、优先检查四项交接，说明缺席和未验证事项。无法调用时明确说明，不得虚报。未经用户明确授权不得发布、提交、删除、付款或部署。",
        );
        Ok(Task {
            dispatch_key: format!(
                "{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ),
            mode: if kind == "team" {
                self.team(id)?.mode.clone()
            } else {
                "parallel".into()
            },
            lead: lead.to_owned(),
            id: task_id,
            reference_ids,
            title: title.into(),
            brief: brief.into(),
            target_type: kind.into(),
            target_id: id.into(),
            instructions,
            handoffs,
            status: "assigned".into(),
            result: String::new(),
            experience: String::new(),
        })
    }
    fn apply(&mut self, action: &str, req: &Value) -> Result<(), String> {
        let id = || req["id"].as_str().ok_or("缺少 ID。");
        match action {
            "company" => {
                self.company = text(req, "company")?.into();
                self.direction = update(req, "direction", std::mem::take(&mut self.direction))?;
                self.goal = update(req, "goal", std::mem::take(&mut self.goal))?;
                self.rules = update(req, "rules", std::mem::take(&mut self.rules))?;
                if let Some(value) = req.get("logo") {
                    self.logo = value.as_str().ok_or("公司图标字段应为字符串。")?.to_owned();
                }
            }
            "skill" => {
                let id = id()?;
                let skill = Skill {
                    id: if id.is_empty() {
                        format!("s{}", self.version)
                    } else {
                        id.into()
                    },
                    name: text(req, "name")?.into(),
                    prompt: text(req, "prompt")?.into(),
                };
                if id.is_empty() {
                    self.skills.push(skill)
                } else {
                    *self
                        .skills
                        .iter_mut()
                        .find(|s| s.id == id)
                        .ok_or("技能不存在。")? = skill;
                }
            }
            "employee" => {
                let id = id()?;
                let old = self.employees.iter().find(|e| e.id == id);
                let e = Employee {
                    model: update::<String>(
                        req,
                        "model",
                        old.map(|e| e.model.clone()).unwrap_or_default(),
                    )?
                    .trim()
                    .to_owned(),
                    bio: update(req, "bio", old.map(|e| e.bio.clone()).unwrap_or_default())?,
                    skill_ids: update(
                        req,
                        "skillIds",
                        old.map(|e| e.skill_ids.clone()).unwrap_or_default(),
                    )?,
                    id: if id.is_empty() {
                        format!("e{}", self.version)
                    } else {
                        id.into()
                    },
                    name: text(req, "name")?.into(),
                    role: text(req, "role")?.into(),
                    prompt: text(req, "prompt")?.into(),
                };
                if id.is_empty() {
                    self.employees.push(e)
                } else {
                    *self
                        .employees
                        .iter_mut()
                        .find(|x| x.id == id)
                        .ok_or("员工不存在。")? = e;
                }
            }
            "team" => {
                let id = id()?;
                let old = self.teams.iter().find(|t| t.id == id);
                let t = Team {
                    duty: update(req, "duty", old.map(|t| t.duty.clone()).unwrap_or_default())?,
                    mode: update(
                        req,
                        "mode",
                        old.map(|t| t.mode.clone()).unwrap_or_else(default_mode),
                    )?,
                    workflow: update(
                        req,
                        "workflow",
                        old.map(|t| t.workflow.clone()).unwrap_or_default(),
                    )?,
                    id: if id.is_empty() {
                        format!("g{}", self.version)
                    } else {
                        id.into()
                    },
                    name: text(req, "name")?.into(),
                    lead: text(req, "lead")?.into(),
                    members: serde_json::from_value(req["members"].clone())
                        .map_err(|_| "请提供成员列表。")?,
                };
                if id.is_empty() {
                    self.teams.push(t)
                } else {
                    *self
                        .teams
                        .iter_mut()
                        .find(|x| x.id == id)
                        .ok_or("团队不存在。")? = t;
                }
            }
            "assign" => self.tasks.push(self.assign(req)?),
            "deliver" | "submit" | "accept" => {
                let id = text(req, "id")?;
                let task = self
                    .tasks
                    .iter_mut()
                    .find(|t| t.id == id)
                    .ok_or("任务不存在。")?;
                match (action, task.status.as_str()) {
                    ("deliver", "assigned") => {
                        let employee = text(req, "employeeId")?;
                        let h = task
                            .handoffs
                            .iter_mut()
                            .find(|h| h.employee_id == employee)
                            .ok_or("未找到此任务的员工交接记录。")?;
                        h.result = text(req, "result")?.into();
                    }
                    ("submit", "assigned") => {
                        task.result = text(req, "result")?.into();
                        task.status = "submitted".into();
                    }
                    ("accept", "submitted") => {
                        task.experience = text(req, "experience")?.into();
                        task.status = "accepted".into();
                    }
                    _ => return Err("当前任务状态不允许此操作。".into()),
                }
            }
            _ => return Err("不支持的公司操作。".into()),
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub(super) struct Assignment {
    pub model: String,
    #[serde(rename = "employeeId")]
    pub id: String,
    pub name: String,
    pub instructions: String,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub(super) struct Plan {
    #[serde(skip)]
    pub binding: u64,
    pub mode: String,
    pub lead: String,
    pub staff: Vec<Assignment>,
}

// A version is required for launches. Polling may follow a task through
// delivery, submission and acceptance without changing its frozen identity.
pub(super) fn plan(root: &Path, task_id: &str, version: Option<u64>) -> Result<Plan, String> {
    let source = read(root)?.ok_or("公司工作区不存在。")?;
    let state: State =
        serde_json::from_str(&source).map_err(|_| "公司数据文件损坏或版本不兼容。")?;
    state.validate()?;
    if version.is_some_and(|v| v != state.version) {
        return Err("版本冲突，请刷新任务。".into());
    }
    let task = state
        .tasks
        .into_iter()
        .find(|t| t.id == task_id)
        .ok_or("任务不存在。")?;
    if version.is_some() && task.status != "assigned" {
        return Err("只能执行待执行的任务。".into());
    }
    if task.handoffs.is_empty()
        || task
            .handoffs
            .iter()
            .any(|h| h.employee_id.is_empty() || h.instructions.trim().is_empty())
    {
        return Err("任务缺少完整的岗位快照，请重新派单。".into());
    }
    let mode = if task.mode.is_empty() {
        "parallel".into()
    } else {
        task.mode
    };
    if !matches!(
        mode.as_str(),
        "parallel" | "lead" | "sequence" | "review" | "custom"
    ) || (mode == "lead" && !task.handoffs.iter().any(|h| h.employee_id == task.lead))
    {
        return Err("派单时的协作模式或负责人无效。".into());
    }
    // Stable across restarts and atomic company-file changes. A directory
    // replacement or a different immutable task must not inherit local results.
    use sha2::{Digest, Sha256};
    let mut key = Sha256::new();
    key.update(b"xopc-workspace-task-v1");
    for path in [root.to_owned(), root.join(".xopc")] {
        let meta = fs::symlink_metadata(path).map_err(failure)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            key.update(meta.ino().to_le_bytes());
        }
        let birth = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        key.update(birth.to_le_bytes());
    }
    key.update(
        serde_json::to_vec(&(
            &task.dispatch_key,
            &task.title,
            &task.brief,
            &task.target_type,
            &task.target_id,
            &task.reference_ids,
            &task.instructions,
        ))
        .map_err(|_| "任务身份编码失败")?,
    );
    let fingerprint = key.finalize();
    Ok(Plan {
        binding: u64::from_le_bytes(fingerprint[..8].try_into().expect("SHA-256 digest")),
        mode,
        lead: task.lead,
        staff: task
            .handoffs
            .into_iter()
            .map(|h| Assignment {
                id: h.employee_id,
                model: h.model,
                name: h.name,
                instructions: h.instructions,
            })
            .collect(),
    })
}

pub(super) fn run(root: &Path, req: &Value) -> Result<Value, String> {
    let action = text(req, "action")?;
    let templates: Vec<Employee> = serde_json::from_str(include_str!("../templates.json"))
        .map_err(|_| "内置模板格式错误。")?;
    let _guard = WRITER.lock().map_err(|_| "保存中断，请重新启动。")?;
    let _lock = if action == "load" {
        None
    } else {
        Some(writer_lock()?)
    };
    let snapshot = read(root)?;
    let mut state = match &snapshot {
        None => State {
            company: "xx公司".into(),
            direction: String::new(),
            goal: String::new(),
            rules: String::new(),
            skills: vec![],
            logo: String::new(),
            version: 0,
            employees: vec![],
            teams: vec![],
            tasks: vec![],
        },
        Some(s) => serde_json::from_str(s).map_err(|_| "公司数据文件损坏或版本不兼容。")?,
    };
    state.validate()?;
    if action != "load" {
        if req["version"].as_u64() != Some(state.version) {
            return Err("版本冲突，请保留草稿，刷新后重新核对。".into());
        }
        state.version = state.version.checked_add(1).ok_or("公司版本已达上限。")?;
        state.apply(action, req)?;
        state.validate()?;
        let data = serde_json::to_string_pretty(&state).map_err(|_| "公司数据编码失败。")?;
        if action == "accept" {
            let task = state
                .tasks
                .iter()
                .find(|t| t.id == req["id"])
                .ok_or("找不到任务。")?;
            let path = format!("20-项目/xopc/经验/{}.md", task.id);
            let body = format!(
                "# {}\n\n任务编号 {}\n\n{}\n",
                task.title, task.id, task.experience
            );
            write_relative(root, &path, &body, None, true)?;
        }
        write_relative(root, FILE, &data, snapshot.as_deref(), false)?;
    }
    let mut response = json!({"state":state});
    // Older state readers deny unknown fields. Only the wire format requires an empty logo.
    if state.logo.is_empty() {
        response["state"]["logo"] = json!("");
    }
    response["state"]["templates"] = json!(templates);
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoffs_are_per_employee_snapshots_and_optional_in_legacy_files() {
        let mut company: State = serde_json::from_value(json!({
            "company":"示例", "version":4,
            "employees":[
                {"id":"e1","name":"甲","role":"设计","prompt":"专属A\n\n成员 乙\n换行"},
                {"id":"e2","name":"乙","role":"研发","prompt":"专属B"}
            ],
            "teams":[{"id":"g3","name":"项目组","lead":"e2","members":["e1","e2"]}],
            "tasks":[]
        }))
        .unwrap();
        let task = company
            .assign(
                &json!({"title":"立项","brief":"制作桌面工具","targetType":"team","targetId":"g3"}),
            )
            .unwrap();
        company.employees[0].prompt = "新指令".into();
        assert_eq!(task.handoffs.len(), 2);
        for (index, own, other) in [(0, "专属A", "专属B"), (1, "专属B", "专属A")] {
            let h = &task.handoffs[index];
            assert_eq!(h.name, company.employees[index].name);
            for expected in [own, "立项", "制作桌面工具", "交接", "主会话"] {
                assert!(h.instructions.contains(expected));
            }
            assert!(!h.instructions.contains(other));
            assert!(!h.instructions.contains("新指令"));
        }
        assert!(task.handoffs[0].instructions.contains("成员 乙\n换行"));
        let mut old = json!(task);
        old.as_object_mut().unwrap().remove("handoffs");
        let legacy: Task = serde_json::from_value(old).unwrap();
        assert!(legacy.handoffs.is_empty());
        assert_eq!(legacy.instructions, task.instructions);
    }
}
