use super::*;
fn call(root: &Path, action: &str, extra: &str) -> Result<Value> {
    let status = run(&json!({"root":root,"action":"status"}))?;
    transact(
        Git::new(root)?,
        action,
        &json!({"remoteUrl":extra,"token":status["token"]}),
    )
}
fn setup() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    std::path::PathBuf,
    String,
) {
    #[cfg(target_os = "macos")]
    let tmp = tempfile::tempdir_in("/private/tmp").unwrap();
    #[cfg(not(target_os = "macos"))]
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let remote = base.join("远端.git");
    let a = base.join("甲");
    let b = base.join("乙");
    for path in [&remote, &a, &b] {
        fs::create_dir(path).unwrap();
    }
    Git::new(&remote)
        .unwrap()
        .call(&["init", "--bare", "-b", "main", "."])
        .unwrap();
    let url = remote.to_str().unwrap().to_owned();
    call(&a, "init", &url).unwrap();
    call(&b, "init", &url).unwrap();
    (tmp, a, b, url)
}
#[test]
fn round_trip() {
    let (_tmp, a, b, url) = setup();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for hook in [
            a.join(".git/hooks/reference-transaction"),
            Path::new(&url).join("hooks/pre-receive"),
        ] {
            fs::create_dir_all(hook.parent().unwrap()).unwrap();
            fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
            fs::set_permissions(hook, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    #[cfg(unix)]
    {
        assert!(call(&a, "push", "").unwrap_err().contains("钩子"));
        fs::remove_file(Path::new(&url).join("hooks/pre-receive")).unwrap();
    }
    #[cfg(not(unix))]
    let _ = url;
    fs::create_dir(a.join(".xopc")).unwrap();
    fs::write(a.join(".xopc/private.md"), "hidden").unwrap();
    fs::write(a.join("data.txt"), "private").unwrap();
    fs::write(a.join("笔记.md"), "one").unwrap();
    let status = run(&json!({"root":a,"action":"status"})).unwrap();
    assert_eq!(status["files"], json!(["笔记.md"]));
    fs::write(a.join("笔记.md"), "two").unwrap();
    assert!(transact(Git::new(&a).unwrap(), "push", &status).is_err());
    call(&a, "push", "").unwrap();
    call(&b, "pull", "").unwrap();
    assert_eq!(fs::read_to_string(b.join("笔记.md")).unwrap(), "two");
    assert!(!b.join("data.txt").exists() && !b.join(".xopc").exists());
    fs::write(b.join("笔记.md"), "three").unwrap();
    fs::create_dir(b.join("x")).unwrap();
    fs::write(b.join("x/alpha.md"), "three").unwrap();
    call(&b, "push", "").unwrap();
    call(&a, "pull", "").unwrap();
    assert_eq!(fs::read_to_string(a.join("笔记.md")).unwrap(), "three");
}

#[test]
fn protects_index_and_rejects_unsafe_paths_or_history() {
    let (_tmp, a, b, _url) = setup();
    let git = Git::new(&a).unwrap();
    for bad in [
        "ext::bad",
        "http://example.com/a",
        "ssh://-x/a",
        "https://user:password@host/repo",
        "file:///etc",
        "https://host/repo?secret",
    ] {
        assert!(location(&git, bad).is_err(), "{bad}");
    }
    assert_eq!(
        location(&git, "git@github.com:team/memory.git").unwrap(),
        "ssh://github.com/team/memory.git"
    );
    let nested = a.join("nested");
    fs::create_dir(&nested).unwrap();
    assert!(run(&json!({"action":"status","root":nested})).is_err());
    fs::write(a.join("secret.txt"), "hidden").unwrap();
    git.call(&["add", "secret.txt"]).unwrap();
    let index = fs::read(a.join(".git/index")).unwrap();
    assert!(snapshot(&git).is_err());
    assert_eq!(fs::read(a.join(".git/index")).unwrap(), index);
    git.call(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@invalid",
        "commit",
        "-m",
        "mixed",
    ])
    .unwrap();
    assert!(snapshot(&git).is_err());
    let malicious = Git::new(&b).unwrap();
    malicious
        .call(&["config", "filter.test.clean", "echo do-not-run"])
        .unwrap();
    assert!(snapshot(&malicious).is_err());
}

#[test]
fn ignored_conflict_unsafe_remote_and_divergence_are_not_overwritten() {
    let (_tmp, a, b, url) = setup();
    fs::write(a.join("note.md"), "incoming").unwrap();
    call(&a, "push", "").unwrap();
    fs::write(b.join(".gitignore"), "note.md\n").unwrap();
    fs::write(b.join("note.md"), "ignored").unwrap();
    assert!(call(&b, "pull", "").is_err());
    assert_eq!(fs::read_to_string(b.join("note.md")).unwrap(), "ignored");
    fs::remove_file(b.join("note.md")).unwrap();
    call(&b, "pull", "").unwrap();
    fs::write(a.join("note.md"), "new").unwrap();
    call(&a, "push", "").unwrap();
    fs::write(b.join("note.md"), "local").unwrap();
    assert!(call(&b, "push", "").unwrap_err().contains("本地提交已保留"));
    assert!(call(&b, "pull", "").is_err());
    assert_eq!(fs::read_to_string(b.join("note.md")).unwrap(), "local");
    let git = Git::new(&a).unwrap();
    fs::write(a.join("private.txt"), "do not pull").unwrap();
    git.call(&["add", "private.txt"]).unwrap();
    git.call(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@invalid",
        "commit",
        "-m",
        "mixed",
    ])
    .unwrap();
    git.remote(&["push", &url, "HEAD:refs/heads/main"], true)
        .unwrap();
    assert!(call(&b, "pull", "").unwrap_err().contains("Markdown"));
    assert!(!b.join("private.txt").exists());
}

#[test]
fn allows_remote_gitignore_and_attaching_origin_to_an_existing_repo() {
    let (tmp, a, b, url) = setup();
    fs::write(a.join(".gitignore"), "private.md\n").unwrap();
    fs::write(a.join("README.md"), "hello").unwrap();
    let git = Git::new(&a).unwrap();
    git.call(&["add", "README.md", ".gitignore"]).unwrap();
    git.call(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@invalid",
        "commit",
        "-m",
        "initial",
    ])
    .unwrap();
    assert!(call(&a, "push", "").is_err());
    git.remote(&["push", &url, "HEAD:refs/heads/main"], true)
        .unwrap();
    call(&b, "pull", "").unwrap();
    assert_eq!(
        fs::read_to_string(b.join(".gitignore")).unwrap(),
        "private.md\n"
    );
    fs::write(b.join("private.md"), "do not push").unwrap();
    fs::write(b.join("README.md"), "hello again").unwrap();
    call(&b, "push", "").unwrap();
    let third = tmp.path().join("third");
    fs::create_dir(&third).unwrap();
    let third = third.canonicalize().unwrap();
    Git::new(&third)
        .unwrap()
        .call(&["init", "-b", "main", "."])
        .unwrap();
    call(&third, "init", &url).unwrap();
    call(&third, "pull", "").unwrap();
    assert_eq!(
        fs::read_to_string(third.join("README.md")).unwrap(),
        "hello again"
    );
    assert!(!third.join("private.md").exists());
}

#[test]
fn cannot_substitute_destination_or_tip_after_preview() {
    let (tmp, a, _b, url) = setup();
    fs::write(a.join("first.md"), "one").unwrap();
    call(&a, "push", "").unwrap();
    let git = Git::new(&a).unwrap();
    let approved = snapshot(&git).unwrap();
    let other = tmp.path().join("other.git");
    fs::create_dir(&other).unwrap();
    let alternate = Git::new(&other).unwrap();
    alternate
        .call(&["init", "--bare", "-b", "main", "."])
        .unwrap();
    git.call(&["remote", "set-url", "origin", other.to_str().unwrap()])
        .unwrap();
    assert!(sync(&git, &approved, true).is_err());
    assert!(head(&alternate, "main").unwrap().is_empty());
    git.call(&["remote", "set-url", "origin", &url]).unwrap();
    fs::write(a.join("first.md"), "new").unwrap();
    git.call(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@invalid",
        "commit",
        "-am",
        "changed",
    ])
    .unwrap();
    assert!(sync(&git, &approved, true).is_err());
    assert_eq!(
        head(&Git::new(Path::new(&url)).unwrap(), "main").unwrap(),
        approved.head
    );
}

#[test]
fn rejects_non_utf8_before_first_checkout_and_update() {
    let (_tmp, a, b, url) = setup();
    let git = Git::new(&a).unwrap();
    let update = |bytes: &[u8]| {
        fs::write(a.join("bad.md"), bytes).unwrap();
        git.call(&["add", "bad.md"]).unwrap();
        git.call(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@invalid",
            "commit",
            "-m",
            "updated",
        ])
        .unwrap();
        git.remote(&["push", &url, "HEAD:refs/heads/main"], true)
            .unwrap();
    };
    update(&[255]);
    assert!(call(&b, "pull", "").unwrap_err().contains("UTF-8"));
    assert!(!b.join("bad.md").exists());
    update(b"valid");
    call(&b, "pull", "").unwrap();
    update(&[254]);
    assert!(call(&b, "pull", "").unwrap_err().contains("UTF-8"));
    assert_eq!(fs::read_to_string(b.join("bad.md")).unwrap(), "valid");
}
