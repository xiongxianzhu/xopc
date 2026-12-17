//! Maintain only the explicitly approved xopc section of the user instruction file.
use super::{Change, Client, Result, digest, read};
use serde::{Deserialize, Serialize};

const START: &str = "<!-- xopc:start -->";
const END: &str = "<!-- xopc:end -->";
const CONFLICT: &str = "用户指令中的 xopc 标记冲突、缺失或内容已被修改。请核对文件后再试。";

#[derive(Serialize, Deserialize)]
pub(super) struct Record {
    hash: String,
    existed: bool,
    separator: bool,
}

pub(super) fn plan(
    client: &Client,
    old: Option<&Record>,
    body: Option<&str>,
    changes: &mut Vec<Change>,
    summary: &mut String,
) -> Result<Option<Record>> {
    if old.is_none() && body.is_none() {
        return Ok(None);
    }
    let dir = client
        .agents
        .as_ref()
        .and_then(|p| p.parent())
        .ok_or("该客户端不支持自动委派。")?;
    let path = dir.join(match client.id {
        "codex" => "AGENTS.md",
        "claude" => "CLAUDE.md",
        "gemini" => "GEMINI.md",
        _ => return Err("该客户端不支持自动委派。".into()),
    });
    if client.id == "codex" && body.is_some() {
        let override_path = dir.join("AGENTS.override.md");
        let current = read(&override_path)?;
        if current.as_ref().is_some_and(|s| !s.trim().is_empty()) {
            return Err(format!(
                "{} 会优先于 AGENTS.md 生效。请先核对覆盖文件，或关闭自动委派。",
                override_path.display()
            ));
        }
        // Also check for an override introduced between preview and commit.
        changes.push(Change::new(override_path, current.clone(), current));
    }
    let original = read(&path)?;
    let (next, record, block) =
        edit(original.as_deref(), old, body).map_err(|e| format!("{}\n{e}", path.display()))?;
    if let Some(block) = block {
        summary.push_str(&format!(
            "\n自动委派将影响此客户端的所有项目。仅更新以下指令段：\n{}\n{block}",
            path.display()
        ));
    } else {
        summary.push_str(&format!(
            "\n关闭自动委派，仅移除 {} 中由 xopc 管理的指令段。",
            path.display()
        ));
    }
    changes.push(Change::new(path, original, next));
    Ok(record)
}

fn edit(
    original: Option<&str>,
    old: Option<&Record>,
    body: Option<&str>,
) -> Result<(Option<String>, Option<Record>, Option<String>)> {
    let text = original.unwrap_or_default();
    let mut content = text.to_owned();
    let mut existed = original.is_some();
    let mut separator = !text.is_empty() && !text.ends_with('\n');
    let mut insert = text.len();
    if text.contains("<!-- xopc:") {
        let record = old.ok_or(CONFLICT)?;
        if text.matches("<!-- xopc:").count() != 2 {
            return Err(CONFLICT.into());
        }
        let start = text.find(START).ok_or(CONFLICT)?;
        let end = text.find(END).ok_or(CONFLICT)? + END.len();
        let from = start
            .checked_sub(usize::from(record.separator))
            .ok_or(CONFLICT)?;
        let range = from..end + 1;
        let section = text.get(range.clone()).ok_or(CONFLICT)?;
        if digest(section) != record.hash {
            return Err(CONFLICT.into());
        }
        content.replace_range(range, "");
        insert = from;
        existed = record.existed;
        separator = record.separator;
    } else if old.is_some() && body.is_some() {
        return Err(CONFLICT.into());
    }
    let Some(body) = body else {
        return Ok((
            (existed || !content.is_empty()).then_some(content),
            None,
            None,
        ));
    };
    if body.contains("<!-- xopc:") || body.trim().is_empty() {
        return Err(CONFLICT.into());
    }
    let sep = if separator { "\n" } else { "" };
    let block = format!("{sep}{START}\n{body}\n{END}\n");
    content.insert_str(insert, &block);
    if content.len() > 16 * 1024 * 1024 {
        return Err("用户指令文件更新后超过 16 MiB，已停止写入。".into());
    }
    let record = Record {
        hash: digest(&block),
        existed,
        separator,
    };
    Ok((Some(content), Some(record), Some(block)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_exact_original_and_unchanged_surrounding_content() {
        for original in [
            None,
            Some(""),
            Some("个人规则"),
            Some("个人规则\r\n"),
            Some("<!-- xteam:start -->\n文本\n<!-- xteam:end -->\n"),
        ] {
            let (added, record, _) = edit(original, None, Some("first")).unwrap();
            let (updated, record, _) =
                edit(added.as_deref(), record.as_ref(), Some("second")).unwrap();
            let text = updated.as_deref().unwrap();
            assert!(text.contains("second") && !text.contains("first"));
            assert_eq!(text.matches(START).count(), 1);
            let (removed, _, _) = edit(Some(text), record.as_ref(), None).unwrap();
            assert_eq!(removed.as_deref(), original);
            let changed = format!("新增\n{text}结尾");
            let (kept, _, _) = edit(Some(&changed), record.as_ref(), None).unwrap();
            assert_eq!(
                kept.unwrap(),
                format!("新增\n{}结尾", original.unwrap_or_default())
            );
        }
    }

    #[test]
    fn refuses_unowned_modified_partial_or_duplicate_sections() {
        let (added, record, _) = edit(None, None, Some("initial")).unwrap();
        let text = added.unwrap();
        assert!(edit(Some(&text), None, Some("overwrite")).is_err());
        for bad in [
            text.replace("initial", "changed"),
            text.replace(END, ""),
            text.replace(START, ""),
            text.repeat(2),
            format!("{text}<!-- xopc:start"),
        ] {
            assert!(edit(Some(&bad), record.as_ref(), None).is_err());
            assert!(edit(Some(&bad), record.as_ref(), Some("new")).is_err());
        }
        assert!(edit(None, record.as_ref(), Some("new")).is_err());
        assert!(edit(None, record.as_ref(), None).unwrap().0.is_none());
    }
}
