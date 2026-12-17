use super::{component, failure, library, read_skill, redirected, valid_dir};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

const LIMIT: u64 = 128 * 1024 * 1024;
const COUNT: usize = 4096;
const DEPTH: usize = 32;
const TOO_LARGE: &str = "技能包不能超过 128 MiB、4096 个项目或 32 层目录。";
const UNSAFE: &str = "技能包包含链接、特殊文件或无效路径。";
const ZIP_ERR: &str = "无法读取 ZIP，请检查文件是否损坏、加密或压缩方式不受支持。";

fn copy_file(
    input: impl Read,
    path: &Path,
    left: &mut u64,
    executable: bool,
) -> Result<(), String> {
    let mut out = fs::File::create_new(path).map_err(failure)?;
    let n = io::copy(&mut input.take(*left + 1), &mut out).map_err(failure)?;
    *left = left.checked_sub(n).ok_or(TOO_LARGE)?;
    #[cfg(unix)]
    if executable {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(failure)?;
    }
    #[cfg(not(unix))]
    let _ = executable;
    Ok(())
}

fn folder(src: &Path, dst: &Path) -> Result<(), String> {
    let mut pending = vec![(src.to_owned(), dst.to_owned(), 0)];
    let mut count = 0;
    let mut left = LIMIT;
    while let Some((dir, out, depth)) = pending.pop() {
        for item in fs::read_dir(dir).map_err(failure)? {
            count += 1;
            if count > COUNT || depth >= DEPTH {
                return Err(TOO_LARGE.into());
            }
            let item = item.map_err(failure)?;
            let name = item.file_name().into_string().map_err(|_| UNSAFE)?;
            let meta = fs::symlink_metadata(item.path()).map_err(failure)?;
            if !component(&name) || redirected(&meta) {
                return Err(UNSAFE.into());
            }
            let dest = out.join(name);
            if meta.is_dir() {
                fs::create_dir(&dest).map_err(failure)?;
                pending.push((item.path(), dest, depth + 1));
            } else if meta.is_file() {
                #[cfg(unix)]
                let executable = {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() != 1 {
                        return Err(UNSAFE.into());
                    }
                    meta.mode() & 0o100 != 0
                };
                #[cfg(not(unix))]
                let executable = false;
                copy_file(
                    fs::File::open(item.path()).map_err(failure)?,
                    &dest,
                    &mut left,
                    executable,
                )?;
            } else {
                return Err(UNSAFE.into());
            }
        }
    }
    Ok(())
}

fn unzip(src: &Path, dst: &Path) -> Result<(), String> {
    let mut zip =
        zip::ZipArchive::new(fs::File::open(src).map_err(failure)?).map_err(|_| ZIP_ERR)?;
    if zip.len() > COUNT {
        return Err(TOO_LARGE.into());
    }
    // ZIPs commonly omit directory entries. Count the complete output tree
    // before writing any files, including parents shared by several members.
    let mut paths = HashSet::new();
    let mut plan = Vec::new();
    let mut declared = LIMIT;
    for i in 0..zip.len() {
        let item = zip.by_index_data(i).map_err(|_| ZIP_ERR)?;
        declared = declared.checked_sub(item.size()).ok_or(TOO_LARGE)?;
        let mode = item.unix_mode().unwrap_or(0);
        if item.is_symlink() || !matches!(mode & 0o170000, 0 | 0o100000 | 0o040000) {
            return Err(UNSAFE.into());
        }
        let name = item.name().map_err(|_| UNSAFE)?;
        let relative = name.strip_suffix('/').unwrap_or(&name);
        if !relative.split('/').all(component) {
            return Err(UNSAFE.into());
        }
        if relative.len() > 4096 || relative.split('/').count() > DEPTH {
            return Err(TOO_LARGE.into());
        }
        if relative.starts_with("__MACOSX/") || relative == "__MACOSX" {
            continue;
        }
        for part in Path::new(relative).ancestors() {
            if part.as_os_str().is_empty() || !paths.insert(part.to_owned()) {
                break;
            }
            if paths.len() > COUNT {
                return Err(TOO_LARGE.into());
            }
        }
        plan.push((i, dst.join(relative), mode));
    }
    let mut left = LIMIT;
    for (i, path, mode) in plan {
        let item = zip.by_index(i).map_err(|_| ZIP_ERR)?;
        if item.is_dir() {
            fs::create_dir_all(path).map_err(failure)?;
        } else {
            fs::create_dir_all(path.parent().ok_or(UNSAFE)?).map_err(failure)?;
            let size = item.size();
            let before = left;
            copy_file(item, &path, &mut left, mode & 0o100 != 0)?;
            if before - left != size {
                return Err(ZIP_ERR.into());
            }
        }
    }
    Ok(())
}

// Both paths are under the same private library. Never replace even an empty directory.
fn publish(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let src = CString::new(src.as_os_str().as_bytes())?;
        let dst = CString::new(dst.as_os_str().as_bytes())?;
        // SAFETY: both paths remain NUL-terminated and alive through the call.
        #[cfg(target_os = "macos")]
        let code = unsafe { libc::renamex_np(src.as_ptr(), dst.as_ptr(), libc::RENAME_EXCL) };
        #[cfg(target_os = "linux")]
        let code = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                src.as_ptr(),
                libc::AT_FDCWD,
                dst.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if code == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fs::rename(src, dst)
}

pub(super) fn install(dir: &Path, src: &Path) -> Result<Vec<String>, String> {
    if !src.is_absolute() || src.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("请选择绝对路径。".into());
    }
    let m = fs::symlink_metadata(src).map_err(failure)?;
    if redirected(&m) {
        return Err(UNSAFE.into());
    }
    let root_name = if m.is_dir() {
        src.file_name()
    } else if m.is_file()
        && src
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        if m.len() > LIMIT {
            return Err(TOO_LARGE.into());
        }
        src.file_stem()
    } else {
        return Err("请选择技能文件夹或 ZIP 文件。".into());
    };
    library(dir, true)?;
    if dir
        .canonicalize()
        .map_err(failure)?
        .starts_with(src.canonicalize().map_err(failure)?)
    {
        return Err(UNSAFE.into());
    }
    let stage = tempfile::tempdir_in(dir).map_err(failure)?;
    if m.is_dir() {
        folder(src, stage.path())?;
    } else {
        unzip(src, stage.path())?;
    }
    let mut pending = vec![stage.path().to_owned()];
    let mut names = Vec::new();
    let mut planned: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut unique = HashSet::new();
    while let Some(package) = pending.pop() {
        if !package.join("SKILL.md").is_file() {
            for item in fs::read_dir(&package).map_err(failure)? {
                let item = item.map_err(failure)?;
                if item.path().is_dir() && !item.file_name().to_string_lossy().starts_with('.') {
                    pending.push(item.path());
                }
            }
            continue;
        }
        let key = if package == stage.path() {
            root_name
        } else {
            package.file_name()
        }
        .and_then(|v| v.to_str())
        .filter(|n| valid_dir(n))
        .ok_or(UNSAFE)?;
        let dest = dir.join(key);
        if !unique.insert(key.to_lowercase())
            || !matches!(fs::symlink_metadata(&dest),Err(e) if e.kind()==io::ErrorKind::NotFound)
        {
            return Err(format!("技能目录「{key}」已存在或重复，未覆盖。"));
        }
        let (info, _) = read_skill(&package)?;
        names.push(info.name);
        planned.push((package, dest));
    }
    if planned.is_empty() {
        return Err("未找到包含 SKILL.md 的技能目录。".into());
    }
    for (index, (package, dest)) in planned.iter().enumerate() {
        if let Err(e) = publish(package, dest) {
            for (old, new) in planned[..index].iter().rev() {
                publish(new, old).map_err(|_| "导入未完成，部分技能已保存，请检查技能目录。")?;
            }
            return Err(failure(e));
        }
    }
    names.sort();
    Ok(names)
}
