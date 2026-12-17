//! Explicit, user-confirmed Git operations for a dedicated Markdown workspace.
mod command;
use command::Git;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Component, Path},
};
type Result<T> = std::result::Result<T, String>;
const MIXED: &str =
    "只支持专用 Markdown 记忆仓库。请检查隐藏文件、非 Markdown 历史、链接和子模块。";
const CHANGED: &str = "工作区内容已变化，请刷新后重新确认。";
const URL_ERR: &str = "请提供不含密码、令牌或参数的 HTTPS、SSH 地址，或本地裸仓库的绝对路径。";
const DIVERGED: &str = "本地和远端历史已分叉，请在 Git 中核对并手动合并。";
const INDEX: &str = "检测到已暂存内容、冲突或未完成的 Git 操作，请先在 Git 中处理。";

fn present(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if !crate::redirected(&m) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(MIXED.into()),
    }
}
fn visible(name: &str) -> bool {
    crate::markdown(Path::new(name)) && name.split('/').all(crate::valid_part)
}
fn location(g: &Git, url: &str) -> Result<String> {
    if url.is_empty() {
        return Ok(String::new());
    }
    if url.chars().any(char::is_control) {
        return Err(URL_ERR.into());
    }
    let path = Path::new(url);
    if path.is_absolute() {
        if path.components().any(|c| matches!(c, Component::ParentDir))
            || !present(path)?
            || !present(&path.join("HEAD"))?
            || !present(&path.join("objects"))?
        {
            return Err(URL_ERR.into());
        }
        g.config(path)?;
        // A file transport runs receive-pack as a separate local Git server.
        // Its hooks are not governed by the caller's command-line settings.
        let hooks = path.join("hooks");
        if present(&hooks)? {
            for entry in fs::read_dir(&hooks).map_err(|_| URL_ERR)? {
                if !entry
                    .map_err(|_| URL_ERR)?
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".sample")
                {
                    return Err("本地裸仓库含自定义钩子，请使用无钩子的专用仓库。".into());
                }
            }
        }
        if g.call(&[
            "config",
            "--file",
            path.join("config").to_str().ok_or(URL_ERR)?,
            "--get",
            "core.bare",
        ])?
        .trim()
            != "true"
        {
            return Err(URL_ERR.into());
        }
        return Ok(format!(
            "本地裸仓库 · {}",
            path.file_name().and_then(|v| v.to_str()).ok_or(URL_ERR)?
        ));
    }
    if url.chars().any(char::is_whitespace)
        || url.contains(['?', '#', '\\', '%', '\'', '"', '`', '$', ';', '|', '&'])
    {
        return Err(URL_ERR.into());
    }
    let (scheme, authority, repo) = if let Some((protocol, rest)) = url.split_once("://") {
        if !matches!(protocol, "https" | "ssh") {
            return Err(URL_ERR.into());
        }
        let (host, repo) = rest.split_once('/').ok_or(URL_ERR)?;
        (protocol, host, repo)
    } else {
        let (host, repo) = url.split_once(':').ok_or(URL_ERR)?;
        if !host.contains('@') {
            return Err(URL_ERR.into());
        }
        ("ssh", host, repo)
    };
    let host = if let Some((user, host)) = authority.split_once('@') {
        if scheme != "ssh"
            || user.is_empty()
            || user.starts_with('-')
            || !user
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return Err(URL_ERR.into());
        }
        host
    } else {
        authority
    };
    let server = if let Some((server, port)) = host.split_once(':') {
        port.parse::<u16>().map_err(|_| URL_ERR)?;
        server
    } else {
        host
    };
    if server.is_empty()
        || server.starts_with('-')
        || !server
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
        || repo.is_empty()
        || repo.starts_with(['-', ':'])
    {
        return Err(URL_ERR.into());
    }
    Ok(format!(
        "{scheme}://{host}/{}",
        repo.trim_start_matches('/')
    ))
}
fn history(g: &Git, head: &str, allow_ignore: bool) -> Result<()> {
    if head.is_empty() {
        return Ok(());
    }
    let raw = g.call(&[
        "log",
        "--raw",
        "--root",
        "-m",
        "--no-ext-diff",
        "--no-renames",
        "--format=",
        "-z",
        head,
        "--",
    ])?;
    let mut entries = raw.split_terminator('\0');
    while let Some(header) = entries.next() {
        let mut fields = header.trim_start_matches(':').split_whitespace();
        for _ in 0..2 {
            if !matches!(fields.next(), Some("100644" | "000000")) {
                return Err(MIXED.into());
            }
        }
        if !entries
            .next()
            .is_some_and(|p| visible(p) || (allow_ignore && p == ".gitignore"))
        {
            return Err(MIXED.into());
        }
    }
    Ok(())
}
// Only the redacted state crosses the API. Sensitive values and exact commit IDs
// are bound to its token and retained for the entire approved operation.
struct Snapshot {
    state: Value,
    url: String,
    head: String,
    tracking: String,
}

impl Snapshot {
    fn verify(&self, g: &Git, branch: &str, expected: &str) -> Result<()> {
        g.config(&g.root.join(".git"))?;
        if origin(g)? != self.url
            || g.call(&["branch", "--show-current"])?.trim() != branch
            || head(g, branch)? != expected
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

fn snapshot(g: &Git) -> Result<Snapshot> {
    let root = g.root;
    let meta = root.join(".git");
    let initialized = present(&meta)?;
    let mut branch = "main".to_owned();
    let mut remote = String::new();
    let mut url = String::new();
    let mut current = String::new();
    let mut tracked = String::new();
    let mut ahead = 0u64;
    let mut behind = 0u64;
    let mut files = vec![];
    let mut hasher = Sha256::new();
    hasher.update(root.to_string_lossy().as_bytes());
    if initialized {
        crate::check_dir(&meta)?;
        g.config(&meta)?;
        for name in ["HEAD", "index", "refs", "objects", "packed-refs"] {
            present(&meta.join(name))?;
        }
        for name in [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
            "index.lock",
            "shallow",
            "commondir",
            "info/grafts",
            "objects/info/alternates",
        ] {
            if present(&meta.join(name))? {
                return Err(INDEX.into());
            }
        }
        let top = g.call(&["rev-parse", "--show-toplevel"])?;
        if Path::new(top.trim_end())
            .canonicalize()
            .map_err(|_| MIXED)?
            != root
        {
            return Err(MIXED.into());
        }
        branch = g.call(&["branch", "--show-current"])?.trim_end().to_owned();
        if branch.is_empty() || branch.starts_with('-') || branch.chars().any(char::is_control) {
            return Err("请先切换到有效的本地分支。".into());
        }
        url = origin(g)?;
        remote = location(g, &url)?;
        hasher.update(digest(&url));
        let local = format!("refs/heads/{branch}");
        let tracking = format!("refs/remotes/origin/{branch}");
        let refs = g.call(&[
            "for-each-ref",
            "--format=%(objectname) %(refname)",
            &local,
            &tracking,
        ])?;
        hasher.update(digest(&refs));
        let oid = |r: &str| {
            refs.lines()
                .filter_map(|l| l.split_once(' '))
                .find(|(_, name)| *name == r)
                .map_or("", |(id, _)| id)
        };
        let head = oid(&local);
        let upstream = oid(&tracking);
        current = head.to_owned();
        tracked = upstream.to_owned();
        history(g, head, true)?;
        if !head.is_empty() || !upstream.is_empty() {
            if !head.is_empty() {
                ahead = count(g, head, upstream)?;
            }
            if !upstream.is_empty() {
                behind = count(g, upstream, head)?;
            }
        }
        let raw = g.call(&[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--ignore-submodules=none",
        ])?;
        for line in raw.split_terminator('\0') {
            let name = line.get(3..).ok_or(MIXED)?;
            let untracked = line.starts_with("?? ");
            if !untracked && !line.starts_with(" M ") && !line.starts_with(" D ") {
                return Err(INDEX.into());
            }
            if !visible(name) {
                if untracked {
                    continue;
                }
                return Err(MIXED.into());
            }
            let path = root.join(name);
            if present(&path)? {
                if !path.is_file() || !path.canonicalize().map_err(|_| MIXED)?.starts_with(root) {
                    return Err(MIXED.into());
                }
                let text =
                    fs::read_to_string(&path).map_err(|_| "记忆文件必须是可读取的 UTF-8 文本。")?;
                hasher.update(digest(&text));
            }
            hasher.update(digest(line));
            files.push(name.to_owned());
        }
    } else {
        for parent in root.ancestors().skip(1) {
            if present(&parent.join(".git"))? {
                return Err("当前工作区位于其他 Git 仓库中，请选择独立的记忆库根目录。".into());
            }
        }
    }
    files.sort();
    let message = if !initialized {
        "请先为当前记忆库设置远端仓库。"
    } else if remote.is_empty() {
        "请设置 origin 远端仓库。"
    } else {
        "仅显示本地及上次获取的远端状态。"
    };
    let mut out = json!({"initialized":initialized,"branch":branch,"remote":remote,"files":files,"ahead":ahead,"behind":behind,"message":message});
    hasher.update(out.to_string());
    out["token"] = json!(
        hasher
            .finalize()
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect::<String>()
    );
    Ok(Snapshot {
        state: out,
        url,
        head: current,
        tracking: tracked,
    })
}
fn digest(s: &str) -> impl AsRef<[u8]> {
    Sha256::digest(s.as_bytes())
}
fn origin(g: &Git) -> Result<String> {
    if !g.call(&["remote"])?.lines().any(|v| v == "origin") {
        return Ok(String::new());
    }
    Ok(g.call(&["remote", "get-url", "origin"])?
        .trim_end_matches('\n')
        .to_owned())
}
fn count(g: &Git, head: &str, exclude: &str) -> Result<u64> {
    let range = if exclude.is_empty() {
        head.to_owned()
    } else {
        format!("{exclude}..{head}")
    };
    g.call(&["rev-list", "--count", &range])?
        .trim()
        .parse()
        .map_err(|_| MIXED.into())
}

fn head(g: &Git, branch: &str) -> Result<String> {
    let target = format!("refs/heads/{branch}");
    let refs = g.call(&["for-each-ref", "--format=%(objectname) %(refname)", &target])?;
    Ok(refs
        .lines()
        .filter_map(|l| l.split_once(' '))
        .find(|(_, name)| *name == target)
        .map_or("", |(id, _)| id)
        .to_owned())
}

fn commit(g: &Git, approved: &Snapshot, branch: &str) -> Result<String> {
    let state = &approved.state;
    let previous = approved.head.as_str();
    let meta = g.root.join(".git");
    let stage = tempfile::tempdir_in(&meta).map_err(|_| INDEX)?;
    let temporary = stage.path().join("index");
    let index = Some(temporary.as_path());
    let args = if previous.is_empty() {
        ["read-tree", "--empty"]
    } else {
        ["read-tree", previous]
    };
    g.command(&args, index, None, false)?;
    let files = state["files"].as_array().ok_or(CHANGED)?;
    let mut paths = String::new();
    for name in files {
        paths.push_str(name.as_str().ok_or(CHANGED)?);
        paths.push('\0');
    }
    g.command(
        &["add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"],
        index,
        Some(paths.as_bytes()),
        false,
    )?;
    let staged = g.command(
        &["diff", "--cached", "--no-renames", "--name-only", "-z"],
        index,
        None,
        false,
    )?;
    let mut ordered: Vec<_> = staged.split_terminator('\0').collect();
    ordered.sort_unstable();
    if !ordered.into_iter().eq(paths.split_terminator('\0'))
        || snapshot(g)?.state["token"] != state["token"]
    {
        return Err(CHANGED.into());
    }
    let tree = g.command(&["write-tree"], index, None, false)?;
    let mut args = vec![
        "-c",
        "user.name=xopc",
        "-c",
        "user.email=xopc@localhost",
        "commit-tree",
        tree.trim(),
        "-m",
        "docs: 同步 Markdown 记忆",
    ];
    if !previous.is_empty() {
        args.extend(["-p", previous]);
    }
    let next = g.call(&args)?.trim().to_owned();
    history(g, &next, true)?;
    // The real index stays untouched until both the branch and the preview match.
    let lock = meta.join("index.lock");
    fs::hard_link(&temporary, &lock).map_err(|_| INDEX)?;
    let publish = (|| {
        if !g
            .call(&["diff", "--cached", "--name-only", "-z"])?
            .is_empty()
        {
            return Err(CHANGED.into());
        }
        approved.verify(g, branch, previous)?;
        g.call(&[
            "update-ref",
            &format!("refs/heads/{branch}"),
            &next,
            previous,
        ])?;
        fs::rename(&lock, meta.join("index"))
            .map_err(|_| "本地提交已创建，但索引更新失败，未推送。请检查 Git 状态。")?;
        Ok(next)
    })();
    if publish.is_err() {
        let _ = fs::remove_file(lock);
    }
    publish
}

fn sync(g: &Git, approved: &Snapshot, push: bool) -> Result<String> {
    let state = &approved.state;
    let url = approved.url.as_str();
    if url.is_empty() {
        return Err("请先设置远端仓库。".into());
    }
    location(g, url)?;
    let local = Path::new(url).is_absolute();
    let mut branch = state["branch"].as_str().ok_or(CHANGED)?.to_owned();
    let previous = &approved.head;
    approved.verify(g, &branch, previous)?;
    let dirty = !state["files"].as_array().ok_or(CHANGED)?.is_empty();
    if push {
        if state["behind"] != 0 {
            return Err("本地存在未拉取的远端提交，请先核对并拉取。".into());
        }
        if !dirty && previous.is_empty() {
            return Err("没有可推送的 Markdown 记忆。".into());
        }
        let tip = if dirty {
            commit(g, approved, &branch)?
        } else {
            previous.clone()
        };
        approved.verify(g, &branch, &tip)?;
        let remote_ref = format!("refs/heads/{branch}");
        let remote_id = g
            .remote(&["ls-remote", url, &remote_ref], local)
            .map_err(|_| "本地提交已保留，无法核对远端分支，未推送。")?;
        let range = if let Some((sha, _)) = remote_id.split_once('\t') {
            if !sha.bytes().all(|b| b.is_ascii_hexdigit())
                || !matches!(sha.len(), 40 | 64)
                || g.call(&["merge-base", "--is-ancestor", sha, &tip]).is_err()
            {
                return Err("本地提交已保留，远端有新提交，请先拉取。".into());
            }
            format!("{sha}..{tip}")
        } else {
            tip.clone()
        };
        history(g, &range, false).map_err(|_| format!("本地提交已保留，未推送。{MIXED}"))?;
        approved.verify(g, &branch, &tip)?;
        let target = format!("{tip}:refs/heads/{branch}");
        g.remote(
            &[
                "push",
                "--no-follow-tags",
                "--recurse-submodules=no",
                url,
                &target,
            ],
            local,
        )
        .map_err(
            |_| "本地提交已保留，远端推送未确认。请检查远端更新、网络和登录权限，再刷新重试。",
        )?;
        approved
            .verify(g, &branch, &tip)
            .map_err(|_| "已推送，但本地仓库发生变化，请刷新。")?;
        g.call(&[
            "update-ref",
            &format!("refs/remotes/origin/{branch}"),
            &tip,
            &approved.tracking,
        ])
        .map_err(|_| "已推送，更新本地跟踪记录失败，请重新拉取。")?;
        return Ok("已推送 Markdown 记忆。".into());
    }
    if dirty {
        return Err("存在未提交的 Markdown 变更，请先推送或在 Git 中处理。".into());
    }
    if previous.is_empty() {
        let refs = g.remote(&["ls-remote", "--symref", url, "HEAD"], local)?;
        if refs.is_empty() {
            return Ok("远端尚无提交。".into());
        }
        branch = refs
            .lines()
            .find_map(|l| l.strip_prefix("ref: refs/heads/")?.strip_suffix("\tHEAD"))
            .ok_or("远端默认分支不可用。")?
            .to_owned();
        g.call(&["check-ref-format", &format!("refs/heads/{branch}")])?;
        if !head(g, &branch)?.is_empty() {
            return Err(DIVERGED.into());
        }
    }
    let tracking = format!("refs/remotes/origin/{branch}");
    approved.verify(g, state["branch"].as_str().ok_or(CHANGED)?, previous)?;
    g.remote(
        &[
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            url,
            &format!("refs/heads/{branch}:{tracking}"),
        ],
        local,
    )?;
    let tip = g
        .call(&["rev-parse", "--verify", &format!("{tracking}^{{commit}}")])?
        .trim()
        .to_owned();
    history(g, &tip, true)?;
    // Validate every new/changed Markdown blob before touching the working tree.
    let changes = if previous.is_empty() {
        g.call(&["ls-tree", "-r", "--name-only", "-z", &tip])?
    } else {
        g.call(&[
            "diff",
            "--no-renames",
            "--diff-filter=AM",
            "--name-status",
            "-z",
            previous,
            &tip,
            "--",
        ])?
    };
    let mut entries = changes.split_terminator('\0');
    while let Some(first) = entries.next() {
        let (added, name) = if previous.is_empty() {
            (true, first)
        } else {
            (first == "A", entries.next().ok_or(MIXED)?)
        };
        if added && present(&g.root.join(name))? {
            return Err("远端新增文件与本地已有文件重名，未覆盖。请先核对。".into());
        }
        if visible(name) {
            g.call(&["cat-file", "blob", &format!("{tip}:{name}")])
                .map_err(|_| "远端 Markdown 无法读取，请确认文件为 UTF-8 且不超过 16 MiB。")?;
        }
    }
    if !previous.is_empty() {
        if count(g, previous, &tip)? > 0 {
            if count(g, &tip, previous)? == 0 {
                return Ok("本地已包含远端全部记忆。".into());
            }
            return Err(DIVERGED.into());
        }
    } else if state["branch"] != branch {
        approved.verify(g, state["branch"].as_str().ok_or(CHANGED)?, previous)?;
        g.call(&["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")])?;
    }
    let latest = snapshot(g)?;
    if latest.state["branch"] != branch
        || latest.url != approved.url
        || latest.tracking != tip
        || !latest.state["files"].as_array().ok_or(CHANGED)?.is_empty()
        || latest.head != approved.head
    {
        return Err(CHANGED.into());
    }
    g.call(&[
        "merge",
        "--ff-only",
        "--no-edit",
        "--no-overwrite-ignore",
        &tip,
    ])
    .map_err(|_| "无法安全快进，请检查本地文件和远端分支。")?;
    Ok("已拉取 Markdown 记忆。".into())
}

pub(super) fn run(req: &Value) -> Result<Value> {
    let root = Path::new(req["root"].as_str().ok_or("请先选择工作区。")?);
    crate::check_dir(root)?;
    let root = root.canonicalize().map_err(|_| MIXED)?;
    let git = Git::new(&root)?;
    let action = req["action"].as_str().ok_or("缺少 Git 操作。")?;
    if action == "status" {
        return Ok(snapshot(&git)?.state);
    }
    let _lock = super::local_lock("writer.lock", false)?;
    transact(git, action, req)
}

fn transact(git: Git<'_>, action: &str, req: &Value) -> Result<Value> {
    let approved = snapshot(&git)?;
    let state = &approved.state;
    if req["token"] != state["token"] {
        return Err(CHANGED.into());
    }
    let message = match action {
        "init" => {
            if state["remote"] != "" {
                return Err("已有 origin 远端，未修改。".into());
            }
            let url = req["remoteUrl"]
                .as_str()
                .filter(|u| !u.is_empty())
                .ok_or(URL_ERR)?;
            location(&git, url)?;
            if state["initialized"] != true {
                git.call(&["init", "--initial-branch=main", "."])?;
            }
            git.call(&["remote", "add", "origin", url])?;
            "已设置记忆仓库，请先拉取已有远端内容。".to_owned()
        }
        "pull" | "push" if state["initialized"] == true => sync(&git, &approved, action == "push")?,
        _ => return Err("请先设置记忆仓库。".into()),
    };
    Ok(json!({"message":message}))
}

#[cfg(test)]
mod tests;
