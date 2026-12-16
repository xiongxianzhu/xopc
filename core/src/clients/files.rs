//! Transaction-like edits: retain originals in memory only (client configs can
//! contain unrelated credentials). Roll back our own changes on reported errors.
use super::{Result, digest};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};
const MAX: u64 = 16 * 1024 * 1024;
const CHANGED: &str = "文件已变化或存在链接，请关闭客户端后重新预览。";
const IO: &str = "无法读写客户端设置，请检查文件权限和剩余空间。";
fn parents(path: &Path, create: bool) -> Result<()> {
    if !path.is_absolute() || path.components().any(|p| matches!(p, Component::ParentDir)) {
        return Err(CHANGED.into());
    }
    let parent = path.parent().ok_or(CHANGED)?;
    for d in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match d.symlink_metadata() {
            Ok(m) if !super::super::redirected(&m) && m.is_dir() => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !create {
                    return Ok(());
                }
                fs::create_dir(d).map_err(|_| IO)?;
                super::super::check_dir(d).map_err(|_| CHANGED)?;
            }
            _ => return Err(CHANGED.into()),
        }
    }
    Ok(())
}
pub(super) fn read(path: &Path) -> Result<Option<String>> {
    parents(path, false)?;
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(m) if !super::super::redirected(&m) && m.is_file() && m.len() <= MAX => {
            let mut s = String::new();
            fs::File::open(path)
                .and_then(|f| f.take(MAX + 1).read_to_string(&mut s))
                .map_err(|_| IO)?;
            if s.len() as u64 > MAX {
                return Err(IO.into());
            }
            Ok(Some(s))
        }
        _ => Err("配置不可读、是链接或超过 16 MiB。".into()),
    }
}
pub(super) struct Change {
    path: PathBuf,
    old: Option<String>,
    new: Option<String>,
}
impl Change {
    pub(super) fn new(path: PathBuf, old: Option<String>, new: Option<String>) -> Self {
        Self { path, old, new }
    }
    fn write(&self, rollback: bool) -> Result<()> {
        let (old, new) = if rollback {
            (&self.new, &self.old)
        } else {
            (&self.old, &self.new)
        };
        if old == new {
            return Ok(());
        }
        if read(&self.path)? != *old {
            return Err(CHANGED.into());
        }
        let Some(text) = new else {
            return fs::remove_file(&self.path).map_err(|_| IO.into());
        };
        if text.len() as u64 > MAX {
            return Err(IO.into());
        }
        parents(&self.path, true)?;
        let mut staged =
            tempfile::NamedTempFile::new_in(self.path.parent().ok_or(IO)?).map_err(|_| IO)?;
        staged.write_all(text.as_bytes()).map_err(|_| IO)?;
        staged.as_file().sync_all().map_err(|_| IO)?;
        if old.is_some() {
            let meta = self.path.symlink_metadata().map_err(|_| IO)?;
            if meta.permissions().readonly() || super::super::redirected(&meta) {
                return Err(IO.into());
            }
            staged
                .as_file()
                .set_permissions(meta.permissions())
                .map_err(|_| IO)?;
        }
        if read(&self.path)? != *old {
            return Err(CHANGED.into());
        }
        if old.is_some() {
            staged.persist(&self.path).map_err(|_| IO)?;
        } else {
            staged.persist_noclobber(&self.path).map_err(|_| CHANGED)?;
        }
        Ok(())
    }
}
pub(super) fn token(changes: &[Change], summary: &str) -> String {
    let inputs: Vec<_> = changes
        .iter()
        .map(|c| {
            (
                &c.path,
                c.old.as_ref().map(digest),
                c.new.as_ref().map(digest),
            )
        })
        .collect();
    digest(format!("{summary}\n{inputs:?}"))
}
pub(super) fn commit(changes: Vec<Change>) -> Result<()> {
    for c in &changes {
        if read(&c.path)? != c.old {
            return Err(CHANGED.into());
        }
    }
    for (i, c) in changes.iter().enumerate() {
        if let Err(err) = c.write(false) {
            let mut failed = false;
            for prev in changes[..i].iter().rev() {
                failed |= prev.write(true).is_err();
            }
            if failed {
                return Err(
                    "写入中断，部分文件发生并发变化，无法全部回滚，请核对客户端设置。".into(),
                );
            }
            return Err(err);
        }
    }
    Ok(())
}
