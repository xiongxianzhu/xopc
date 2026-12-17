//! The user library is independent of the workspace. Only explicit imports may write here.
mod import;
use super::{failure, redirected};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const MAX_MARKDOWN: u64 = 1024 * 1024;
const BAD_SKILL: &str = "请检查 SKILL.md 的 YAML 文件头、名称、说明及正文。";

#[derive(Deserialize, Serialize)]
struct Info {
    name: String,
    description: String,
}

fn component(s: &str) -> bool {
    !s.is_empty()
        && !s.ends_with(['.', ' '])
        && !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
        && !crate::opc::reserved_filename(
            &s.split('.')
                .next()
                .unwrap_or("")
                .trim_end()
                .to_ascii_lowercase(),
        )
}

fn valid_dir(name: &str) -> bool {
    component(name) && !name.starts_with('.') && name.trim() == name
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.strip_prefix("local:").is_some_and(valid_dir)
}

fn root() -> Result<PathBuf, String> {
    let home = std::env::home_dir()
        .filter(|p| p.is_absolute())
        .ok_or("找不到用户目录。")?;
    Ok(home.join(".agents").join("skills"))
}

// Check both levels, including dangling links, before creating or reading the library.
fn library(dir: &Path, create: bool) -> Result<bool, String> {
    for d in [dir.parent().ok_or("技能目录无效。")?, dir] {
        match fs::symlink_metadata(d) {
            Ok(m) if m.is_dir() && !redirected(&m) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !create {
                    return Ok(false);
                }
                fs::create_dir(d).map_err(failure)?;
            }
            _ => return Err("请使用实际技能目录，不能通过链接访问。".into()),
        }
    }
    Ok(true)
}

fn read_skill(dir: &Path) -> Result<(Info, String), String> {
    super::check_dir(dir)?;
    let path = dir.join("SKILL.md");
    let meta = fs::symlink_metadata(&path).map_err(|_| "缺少 SKILL.md。")?;
    if !meta.is_file() || redirected(&meta) || meta.len() > MAX_MARKDOWN {
        return Err("SKILL.md 必须是 1 MiB 以内的普通文件。".into());
    }
    let mut raw = String::new();
    fs::File::open(path)
        .map_err(failure)?
        .take(MAX_MARKDOWN + 1)
        .read_to_string(&mut raw)
        .map_err(failure)?;
    if raw.len() as u64 > MAX_MARKDOWN {
        return Err(BAD_SKILL.into());
    }
    let mut lines = raw.trim_start_matches('\u{feff}').split_inclusive('\n');
    if lines.next().map(str::trim) != Some("---") {
        return Err(BAD_SKILL.into());
    }
    let mut header = String::new();
    for line in lines.by_ref() {
        if line.trim_end() == "---" {
            break;
        }
        header.push_str(line);
    }
    let mut info: Info = serde_yaml_ng::from_str(&header).map_err(|_| BAD_SKILL)?;
    info.name = info.name.trim().into();
    info.description = info.description.trim().into();
    let body: String = lines.collect();
    if info.name.is_empty()
        || info.name.chars().any(char::is_control)
        || info.description.is_empty()
        || body.trim().is_empty()
    {
        return Err(BAD_SKILL.into());
    }
    Ok((info, body))
}

pub(crate) fn read_bound(id: &str) -> Result<(String, String), String> {
    let dir = root()?;
    if !valid_id(id) || !library(&dir, false)? {
        return Err("找不到绑定的本机技能，请重新选择。".into());
    }
    let folder = &id["local:".len()..];
    let (info, body) =
        read_skill(&dir.join(folder)).map_err(|e| format!("无法读取技能「{folder}」。{e}"))?;
    Ok((
        info.name,
        format!("技能中的相对路径以 ~/.agents/skills/{folder}/ 为基准。\n{body}"),
    ))
}

fn list(dir: &Path) -> Result<Value, String> {
    let mut skills = Vec::new();
    if library(dir, false)? {
        for entry in fs::read_dir(dir).map_err(failure)?.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !valid_dir(&name) {
                continue;
            }
            if let Ok((info, _)) = read_skill(&entry.path()) {
                skills.push(json!({"id":format!("local:{name}"),"name":info.name,"description":info.description}));
            }
        }
    }
    skills.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Ok(json!({"skills":skills,"directory":dir}))
}

pub(super) fn run(req: &Value) -> Result<Value, String> {
    let dir = root()?;
    match req["action"].as_str() {
        Some("list") => list(&dir),
        Some("import") => {
            let path = Path::new(
                req["path"]
                    .as_str()
                    .ok_or("请选择技能文件夹或 ZIP 文件。")?,
            );
            let _lock = super::local_lock("skills.lock", false)?;
            let names = import::install(&dir, path)?;
            let mut result = list(&dir)?;
            result["imported"] = json!(names);
            Ok(result)
        }
        _ => Err("未知技能操作。".into()),
    }
}
#[cfg(test)]
mod tests;
