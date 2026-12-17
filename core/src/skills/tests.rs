use super::*;
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

#[test]
#[ignore = "Read-only local skill inventory diagnostic"]
fn inventory() {
    let dir = root().unwrap();
    let output = run(&json!({"action":"list"})).unwrap();
    let skills = output["skills"].as_array().unwrap();
    println!("valid skills: {}", skills.len());
    for entry in fs::read_dir(dir).unwrap().flatten() {
        if entry.path().join("SKILL.md").is_file()
            && let Err(e) = read_skill(&entry.path())
        {
            println!("{:?}: {e}", entry.file_name());
        }
    }
    for skill in skills {
        let (name, prompt) = read_bound(skill["id"].as_str().unwrap()).unwrap();
        assert_eq!(name, skill["name"]);
        assert!(prompt.starts_with("技能中的相对路径以 ~/.agents/skills/"));
    }
}

const SKILL: &str =
    "---\r\nname: \"示例\"\r\ndescription: >-\r\n  line 1\r\n  line 2\r\n---\r\n根据资料写作。";

fn archive(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    for (name, body) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn imports_unicode_folders_without_overwriting_or_executing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join(".agents/skills");
    let source = root.join("本机 包");
    fs::create_dir_all(source.join("scripts")).unwrap();
    fs::write(source.join("SKILL.md"), SKILL).unwrap();
    fs::write(source.join("scripts/start.sh"), "exit 1").unwrap();
    assert!(list(&dir).unwrap()["skills"].as_array().unwrap().is_empty());
    assert!(!dir.exists());
    assert_eq!(import::install(&dir, &source).unwrap(), vec!["示例"]);
    assert_eq!(
        fs::read_to_string(dir.join("本机 包/scripts/start.sh")).unwrap(),
        "exit 1"
    );
    fs::create_dir(dir.join("invalid")).unwrap();
    fs::write(dir.join("invalid/SKILL.md"), "---\n:broken\n---\nabc").unwrap();
    assert_eq!(
        list(&dir).unwrap()["skills"],
        json!([{"id":"local:本机 包","name":"示例","description":"line 1 line 2"}])
    );
    assert!(import::install(&dir, &source).is_err());
    assert!(valid_id("local:本机 包"));
    for invalid in [
        "local:..",
        "local:",
        "local:.hidden",
        "local:../../a",
        "local:C:\\a",
        "local:NUL",
        "local:x/a",
        "x",
    ] {
        assert!(!valid_id(invalid));
    }
}

#[test]
fn zip_root_multi_package_and_conflicts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join(".agents/skills");
    let zip = root.join("甲.zip");
    archive(
        &zip,
        &[("SKILL.md", SKILL), ("references/test.txt", "alpha")],
    );
    import::install(&dir, &zip).unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("甲/references/test.txt")).unwrap(),
        "alpha"
    );
    archive(
        &zip,
        &[("outer/乙/SKILL.md", SKILL), ("outer/甲/SKILL.md", SKILL)],
    );
    assert!(import::install(&dir, &zip).is_err());
    assert!(!dir.join("乙").exists());
    archive(
        &zip,
        &[("outer/乙/SKILL.md", SKILL), ("outer/丙/SKILL.md", SKILL)],
    );
    assert_eq!(import::install(&dir, &zip).unwrap().len(), 2);
    assert_eq!(list(&dir).unwrap()["skills"].as_array().unwrap().len(), 3);
}

#[test]
fn zip_rejects_unsafe_paths_and_links() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join(".agents/skills");
    let path = root.join("demo.zip");
    for invalid in [
        "../escape",
        "/absolute",
        "a/../../escape",
        "C:/test",
        "a\\b",
        "a/./b",
        "a:stream",
    ] {
        archive(&path, &[("SKILL.md", SKILL), (invalid, "bad")]);
        assert!(import::install(&dir, &path).is_err(), "{invalid}");
        assert!(!dir.join("demo").exists());
    }
    let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
    zip.start_file("SKILL.md", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(SKILL.as_bytes()).unwrap();
    zip.add_symlink("link", "outside", SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    assert!(import::install(&dir, &path).is_err());
    #[cfg(unix)]
    {
        let src = root.join("raw");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("SKILL.md"), SKILL).unwrap();
        std::os::unix::fs::symlink(&path, src.join("link")).unwrap();
        assert!(import::install(&dir, &src).is_err());
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn zip_counts_implicit_directories_before_extracting() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join(".agents/skills");
    let path = root.join("demo.zip");
    // 129 ZIP records become 4097 files and directories on disk.
    let names: Vec<_> = (0..128)
        .map(|i| format!("d{i}/{}f", "d/".repeat(30)))
        .collect();
    let mut entries = vec![("SKILL.md", SKILL)];
    entries.extend(names.iter().map(|name| (name.as_str(), "")));
    archive(&path, &entries);
    assert!(import::install(&dir, &path).unwrap_err().contains("4096"));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
}
