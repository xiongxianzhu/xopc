use super::{Path, Result};
use std::{
    env, fs,
    io::{Read, Seek, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const ERROR: &str = "Git 操作失败。请检查仓库状态、远端地址和本机 Git 登录权限。";
const TEMP: &str = "无法准备 Git 临时文件。";
pub(super) struct Git<'a> {
    pub root: &'a Path,
    exe: PathBuf,
    empty: tempfile::TempDir,
}
impl<'a> Git<'a> {
    pub fn new(root: &'a Path) -> Result<Self> {
        let exe = env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .chain([
                PathBuf::from("/usr/bin"),
                PathBuf::from("/opt/homebrew/bin"),
            ])
            .filter(|p| p.is_absolute())
            .map(|p| p.join(if cfg!(windows) { "git.exe" } else { "git" }))
            .find(|p| p.is_file())
            .ok_or("未找到 Git，请先安装 Git。")?;
        Ok(Self {
            root,
            exe,
            empty: tempfile::tempdir().map_err(|_| TEMP)?,
        })
    }
    pub fn call(&self, args: &[&str]) -> Result<String> {
        self.command(args, None, None, false)
    }
    pub fn remote(&self, args: &[&str], local: bool) -> Result<String> {
        self.command(args, None, None, local)
    }
    pub fn command(
        &self,
        args: &[&str],
        index: Option<&Path>,
        input: Option<&[u8]>,
        local: bool,
    ) -> Result<String> {
        let mut cmd = Command::new(&self.exe);
        for (name, _) in env::vars_os() {
            if name
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                cmd.env_remove(name);
            }
        }
        let blank = self.empty.path();
        // Never inherit repository overrides, executable helpers or rewrite rules.
        cmd.current_dir(self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", blank.join("empty"))
            .env("GIT_TEMPLATE_DIR", blank)
            .env(
                "GIT_ALLOW_PROTOCOL",
                if local { "file" } else { "https:ssh" },
            )
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -oBatchMode=yes -oStrictHostKeyChecking=yes",
            )
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_LITERAL_PATHSPECS", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .args([
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.attributesFile=",
                "-c",
                "core.excludesFile=",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
                "-c",
                "push.followTags=false",
            ])
            .arg("--no-pager");
        // Force an absolute empty hook directory for the local client.
        cmd.args(["-c", &format!("core.hooksPath={}", blank.display())]);
        #[cfg(target_os = "macos")]
        cmd.args(["-c", "credential.helper=osxkeychain"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000)
                .args(["-c", "credential.helper=manager"]);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        if let Some(file) = index {
            cmd.env("GIT_INDEX_FILE", file);
        }
        let stdin = if let Some(bytes) = input {
            let mut data = tempfile::tempfile().map_err(|_| TEMP)?;
            data.write_all(bytes)
                .and_then(|_| data.rewind())
                .map_err(|_| TEMP)?;
            Stdio::from(data)
        } else {
            Stdio::null()
        };
        let mut output = tempfile::tempfile().map_err(|_| TEMP)?;
        let mut child = cmd
            .args(args)
            .stdin(stdin)
            .stdout(output.try_clone().map_err(|_| TEMP)?)
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "无法运行 Git，请检查安装。")?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return Err(ERROR.into()),
                Ok(None) if start.elapsed() < Duration::from_secs(60) => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                _ => {
                    #[cfg(unix)]
                    // SAFETY: the child leads a private process group and has not been reaped.
                    unsafe {
                        libc::kill(-(child.id() as i32), libc::SIGKILL);
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Git 操作超时，请检查网络并刷新状态。".into());
                }
            }
        }
        let mut out = String::new();
        output
            .rewind()
            .and_then(|_| output.take(16 * 1024 * 1024 + 1).read_to_string(&mut out))
            .map_err(|_| "仓库含无法读取的路径。")?;
        if out.len() > 16 * 1024 * 1024 {
            return Err("Git 输出过大，请缩小记忆库范围。".into());
        }
        Ok(out)
    }
    pub fn config(&self, dir: &Path) -> Result<()> {
        let path = dir.join("config");
        let meta = fs::symlink_metadata(&path).map_err(|_| "Git 配置不可用。")?;
        if !meta.is_file() || crate::redirected(&meta) {
            return Err("Git 配置不是普通文件。".into());
        }
        let fields = self.call(&[
            "config",
            "--file",
            path.to_str().ok_or(ERROR)?,
            "--no-includes",
            "--name-only",
            "--list",
            "-z",
        ])?;
        let mut origin = false;
        for key in fields.split_terminator('\0') {
            match key {
                "core.repositoryformatversion"
                | "core.filemode"
                | "core.bare"
                | "core.logallrefupdates"
                | "core.ignorecase"
                | "core.precomposeunicode"
                | "core.symlinks"
                | "core.autocrlf"
                | "user.name"
                | "user.email"
                | "remote.origin.fetch"
                | "extensions.objectformat" => {}
                "core.hookspath" if dir == self.root.join(".git") => {}
                "remote.origin.url" if !origin => origin = true,
                k if k.starts_with("branch.")
                    && (k.ends_with(".remote") || k.ends_with(".merge")) => {}
                _ => {
                    return Err(
                        "仅支持专用记忆仓库，请移除额外远端、自定义脚本或特殊 Git 配置。".into(),
                    );
                }
            }
        }
        Ok(())
    }
}
