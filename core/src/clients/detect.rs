//! Presence hints only. Never run a discovered binary or infer installation
//! from leftover settings. The caller owns the client ID and display label.
use std::{
    env,
    path::{Path, PathBuf},
};

struct Client {
    apps: &'static [&'static str],
    commands: &'static [&'static str],
}

fn client(id: &str) -> Option<Client> {
    let (apps, commands): (&'static [&str], &'static [&str]) = match id {
        "codex" => (&["ChatGPT", "Codex"], &["codex"]),
        "claude" => (&["Claude Code"], &["claude"]),
        "gemini" => (&[], &["gemini"]),
        "trae_cn" => (&["Trae CN", "TraeCN"], &["trae-cn", "traecn"]),
        "trae" => (&["Trae"], &["trae"]),
        "workbuddy" => (&["WorkBuddy"], &["workbuddy"]),
        "zcode" => (&["ZCode"], &["zcode"]),
        "qoder" => (&["Qoder"], &["qoder", "qodercli"]),
        "antigravity" => (&["Antigravity"], &["agy", "antigravity"]),
        "cursor" => (
            &["Grok Build", "GrokBuild", "Cursor"],
            &["grok", "grok-build", "cursor"],
        ),
        _ => return None,
    };
    Some(Client { apps, commands })
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn known_app(folders: &[PathBuf], apps: &[&str]) -> Option<PathBuf> {
    for name in apps {
        for base in folders.iter().filter(|p| p.is_absolute()) {
            #[cfg(not(windows))]
            {
                let bundle = base.join(format!("{name}.app"));
                let mac = bundle.join("Contents/MacOS");
                if executable(&mac.join(name))
                    || executable(&mac.join("Electron"))
                    || (*name == "ChatGPT"
                        && executable(&bundle.join(
                            "Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex",
                        )))
                    || (*name == "Codex" && executable(&bundle.join("Contents/Resources/codex")))
                {
                    return Some(bundle);
                }
            }
            #[cfg(windows)]
            {
                let app = base.join(name);
                for stem in [name.to_string(), name.replace(' ', "")] {
                    let exe = app.join(format!("{stem}.exe"));
                    if executable(&exe) {
                        return Some(exe);
                    }
                }
            }
        }
    }
    None
}

fn known_bin(folders: &[PathBuf], commands: &[&str]) -> Option<PathBuf> {
    #[cfg(windows)]
    let suffixes = [".exe", ".cmd", ".bat", ".com", ".ps1"];
    #[cfg(not(windows))]
    let suffixes = [""];
    for command in commands {
        for base in folders.iter().filter(|p| p.is_absolute()) {
            for suffix in suffixes {
                let exe = base.join(format!("{command}{suffix}"));
                if executable(&exe) {
                    return Some(exe);
                }
            }
        }
    }
    None
}

pub(super) fn installed(home: &Path, id: &str) -> Option<String> {
    let c = client(id)?;
    let mut bins = vec![
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join("bin"),
    ];
    #[cfg(not(windows))]
    let apps = {
        bins.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
        [PathBuf::from("/Applications"), home.join("Applications")]
    };
    #[cfg(windows)]
    let apps = {
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Local"));
        let roaming = env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Roaming"));
        bins.extend([
            roaming.join("npm"),
            local.join("Microsoft/WindowsApps"),
            home.join("scoop/shims"),
        ]);
        let mut folders = vec![local.join("Programs"), local, roaming];
        folders.extend(
            ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
                .into_iter()
                .filter_map(env::var_os)
                .map(PathBuf::from),
        );
        folders
    };
    if let Some(raw) = env::var_os("PATH") {
        bins.extend(env::split_paths(&raw));
    }
    // Prefer the new name even when only its CLI is present alongside an older app.
    let found = if id == "cursor" {
        known_app(&apps, &c.apps[..2])
            .or_else(|| known_bin(&bins, &c.commands[..2]))
            .or_else(|| known_app(&apps, &c.apps[2..]))
            .or_else(|| known_bin(&bins, &c.commands[2..]))
    } else {
        known_app(&apps, c.apps).or_else(|| known_bin(&bins, c.commands))
    };
    found.map(|path| path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn fixture(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"never execute this marker").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    #[test]
    fn strict_cli_probe() {
        let tmp = tempfile::tempdir().unwrap();
        let folders = [PathBuf::from("."), tmp.path().to_owned()];
        let name = if cfg!(windows) {
            "gemini.cmd"
        } else {
            "gemini"
        };
        fixture(&tmp.path().join("nested").join(name));
        assert_eq!(known_bin(&folders, &["gemini"]), None);
        let path = tmp.path().join(name);
        fixture(&path);
        assert_eq!(known_bin(&folders, &["gemini"]), Some(path.clone()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(known_bin(&folders, &["gemini"]), None);
        }
        assert!(installed(tmp.path(), "../unknown").is_none());
    }
    #[test]
    fn prefer_new_app_and_accept_bundled_cli() {
        let tmp = tempfile::tempdir().unwrap();
        let folders = [tmp.path().to_owned()];
        let create = |name: &str| {
            if cfg!(windows) {
                let exe = tmp.path().join(name).join(format!("{name}.exe"));
                fixture(&exe);
                exe
            } else {
                let bundle = tmp.path().join(format!("{name}.app"));
                fixture(&bundle.join("Contents/MacOS/Electron"));
                bundle
            }
        };
        let names = client("cursor").unwrap().apps;
        let old = create("Cursor");
        assert_eq!(known_app(&folders, names), Some(old));
        let new = create("Grok Build");
        assert_eq!(known_app(&folders, names), Some(new));
        #[cfg(not(windows))]
        {
            let chat = tmp.path().join("ChatGPT.app");
            fixture(&chat.join("Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex"));
            assert_eq!(
                known_app(&folders, client("codex").unwrap().apps),
                Some(chat)
            );
        }
    }
}
