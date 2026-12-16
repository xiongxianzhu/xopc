use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString},
    fs,
};
use tempfile::tempdir;
use xopc_core::{load, save, search, xm_call, xm_free};

#[test]
fn project_search_and_nested_save() {
    let root = tempdir().unwrap();
    let dir = root.path();
    for path in ["20-项目/A/sub/a.MD", "20-项目/B/a.md", "C/a.md", "a.md"] {
        save(dir, path, "X中文", None).unwrap();
    }
    fs::write(dir.join("ignore.txt"), "").unwrap();
    fs::write(dir.join(".ignore.md"), "").unwrap();
    let notes = load(dir).unwrap();
    assert_eq!(notes.len(), 4);
    assert_eq!(
        search(&notes, "x中文", Some("A"))[0].path,
        "20-项目/A/sub/a.MD"
    );
    assert_eq!(search(&notes, "A.md", Some(""))[0].path, "a.md");
    assert_eq!(search(&notes, "", Some("C")).len(), 1);
    assert_eq!(search(&notes, "a.md", None).len(), 4);
}

#[test]
fn conflict_and_deleted_file() {
    let root = tempdir().unwrap();
    let dir = root.path();
    save(dir, "a.md", "", None).unwrap();
    assert!(save(dir, "a.md", "x", None).is_err());
    save(dir, "a.md", "外部\r\n", Some("")).unwrap();
    assert!(save(dir, "a.md", "x", Some("外部\n")).is_err());
    assert_eq!(fs::read(dir.join("a.md")).unwrap(), "外部\r\n".as_bytes());
    fs::remove_file(dir.join("a.md")).unwrap();
    assert!(save(dir, "a.md", "x", Some("外部\r\n")).is_err());
    assert!(!dir.join("a.md").exists());
}

#[test]
fn invalid_paths() {
    let root = tempdir().unwrap();
    for path in [
        "",
        ".md",
        "../x.md",
        "x.txt",
        "C:/x.md",
        "/x.md",
        "a//b.md",
        ".git/x.md",
        "dir/../x.md",
        "a\\b.md",
        "NUL.md",
        "  .md",
        "x.md:y.md",
    ] {
        assert!(save(root.path(), path, "x", None).is_err(), "{path}");
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}
#[cfg(unix)]
#[test]
fn no_symlink() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    let dir = root.path();
    let outside = tempdir().unwrap();
    let file = outside.path().join("x.md");
    fs::write(&file, "x").unwrap();
    symlink(outside.path(), dir.join("other")).unwrap();
    symlink(&file, dir.join("link.md")).unwrap();
    assert!(load(dir).unwrap().is_empty());
    assert!(save(dir, "link.md", "changed", Some("x")).is_err());
    assert!(save(dir, "other/sub/x.md", "changed", None).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "x");
    assert!(!outside.path().join("sub").exists());
}
fn request(data: Value) -> Value {
    let input = CString::new(data.to_string()).unwrap();
    unsafe {
        let out = xm_call(input.as_ptr());
        assert!(!out.is_null());
        let value = serde_json::from_slice(CStr::from_ptr(out).to_bytes()).unwrap();
        xm_free(out);
        value
    }
}
#[test]
fn ffi_contract() {
    let dir = tempdir().unwrap();
    let mut create = json!({"op":"save","root":dir.path(),"path":"a.md","content":"测试"});
    assert!(request(create.clone())["error"].is_string());
    create["original"] = Value::Null;
    let result = request(create);
    assert_eq!(result["note"]["project"], "");
    let all = request(json!({"op":"load","root":dir.path()}));
    let found = request(json!({"op":"search","notes":all["notes"],"query":"测","project":null}));
    assert_eq!(found["notes"][0], result["note"]);
}

#[test]
fn independent_writers() {
    use std::{env, process::Command, thread, time::Duration};
    if let Some(root) = env::var_os("XM_TEST_WRITER_ROOT") {
        let path = std::path::Path::new(&root);
        let id = env::var("XM_TEST_WRITER_ID").unwrap();
        fs::write(path.join(format!("ready{id}")), "").unwrap();
        for _ in 0..500 {
            if path.join("start").exists() {
                let result = save(path, "note.md", &id, Some("initial"));
                if let Err(message) = &result {
                    assert!(message.contains("外部修改"), "{message}");
                }
                fs::write(
                    path.join(format!("result{id}")),
                    if result.is_ok() { "won" } else { "conflict" },
                )
                .unwrap();
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("writer timed out");
    }
    let root = tempdir().unwrap();
    let path = root.path();
    fs::write(path.join("note.md"), "initial").unwrap();
    let mut children: Vec<_> = (0..4)
        .map(|id| {
            Command::new(env::current_exe().unwrap())
                .args(["--exact", "independent_writers"])
                .env("XM_TEST_WRITER_ROOT", path)
                .env("XM_TEST_WRITER_ID", id.to_string())
                .env("HOME", path)
                .env("LOCALAPPDATA", path)
                .spawn()
                .unwrap()
        })
        .collect();
    for _ in 0..500 {
        if (0..4).all(|i| path.join(format!("ready{i}")).exists()) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    fs::write(path.join("start"), "").unwrap();
    for child in &mut children {
        assert!(child.wait().unwrap().success());
    }
    let winners: Vec<_> = (0..4)
        .filter(|i| fs::read_to_string(path.join(format!("result{i}"))).unwrap() == "won")
        .collect();
    assert_eq!(winners.len(), 1);
    assert_eq!(
        fs::read_to_string(path.join("note.md")).unwrap(),
        winners[0].to_string()
    );
}
