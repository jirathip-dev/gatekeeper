use crate::{Error, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fs::{self, DirEntry, File};
use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

pub(crate) fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Error::at(path, e))
}

pub(crate) fn read_opt(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        text => text.map(Some).map_err(|e| Error::at(path, e)),
    }
}

pub(crate) fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

pub(crate) fn lossy(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::at(path, e))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(crate) fn toml(path: &Path) -> Result<Value> {
    toml::from_str(&read(path)?).map_err(|e| Error::at(path, e))
}

pub(crate) fn strings(list: Option<&Value>) -> impl Iterator<Item = &str> {
    let items = list.and_then(Value::as_array);
    items.into_iter().flatten().filter_map(Value::as_str)
}

pub(crate) fn json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_str(&read(path)?).map_err(|e| Error::at(path, e))
}

pub(crate) fn dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|e| Error::at(path, e))
}

pub(crate) fn new_dir(path: &Path) -> Result<()> {
    path.parent().map_or(Ok(()), dir)?;
    fs::create_dir(path).map_err(|e| Error::at(path, e))
}

/// # Errors
pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    path.parent().map_or(Ok(()), dir)?;
    fs::write(path, bytes).map_err(|e| Error::at(path, e))
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    write(path, serde_json::to_string_pretty(value)?)
}

pub(crate) fn copy(from: &Path, to: &Path) -> Result<()> {
    to.parent().map_or(Ok(()), dir)?;
    fs::copy(from, to).map(drop).map_err(|e| Error::at(from, e))
}

pub(crate) fn rename(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).map_err(|e| Error::at(to, e))
}

pub(crate) fn remove(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(_) => Ok(()),
    }
    .map_err(|e| Error::at(path, e))
}

fn gone(path: &Path, removed: std::io::Result<()>) -> Result<()> {
    match removed {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        removed => removed.map_err(|e| Error::at(path, e)),
    }
}

pub(crate) fn remove_file(path: &Path) -> Result<()> {
    gone(path, fs::remove_file(path))
}

pub(crate) fn remove_dir(path: &Path) -> Result<()> {
    gone(path, fs::remove_dir_all(path))
}

pub(crate) fn fresh(path: &Path) -> Result<()> {
    remove_dir(path)?;
    dir(path)
}

pub(crate) fn lock(path: &Path) -> Result<File> {
    let file = File::open(path).map_err(|e| Error::at(path, e))?;
    file.lock().map_err(|e| Error::at(path, e))?;
    Ok(file)
}

pub(crate) fn new_file(path: &Path) -> Result<File> {
    loop {
        remove_file(path)?;
        match File::create_new(path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            file => return file.map_err(|e| Error::at(path, e)),
        }
    }
}

pub(crate) fn token() -> String {
    format!("{:016x}", RandomState::new().build_hasher().finish())
}

pub(crate) fn unheld(path: &Path) -> Option<File> {
    let file = File::open(path).ok()?;
    file.try_lock().is_ok().then_some(file)
}

pub(crate) fn executable(path: &Path) -> Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| Error::at(path, e))
}

pub(crate) fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|x| x == ext)
}

fn listed(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut paths: Vec<_> = entries.map(|e| e.path()).filter(|p| keep(p)).collect();
    paths.sort();
    paths
}

pub(crate) fn files(dir: &Path) -> Vec<PathBuf> {
    listed(dir, Path::is_file)
}

pub(crate) fn dirs(dir: &Path) -> Vec<PathBuf> {
    listed(dir, Path::is_dir)
}

pub(crate) fn named(dir: &Path, ext: &str) -> Vec<PathBuf> {
    listed(dir, |p| has_ext(p, ext))
}

pub(crate) fn find(dir: &Path, ext: &str, skip: fn(&str) -> bool) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| Error::at(dir, e))? {
        let entry = entry.map_err(|e| Error::at(dir, e))?;
        let path = entry.path();
        if skip(&entry.file_name().to_string_lossy()) {
            continue;
        }
        if path.is_dir() {
            found.extend(find(&path, ext, skip)?);
        } else if has_ext(&path, ext) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

pub(crate) fn is_dir(e: &DirEntry) -> bool {
    e.file_type().is_ok_and(|t| t.is_dir())
}

pub(crate) fn walk(root: &Path, dir: &str, keep: &dyn Fn(&DirEntry, &str) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    for e in fs::read_dir(root.join(dir)).into_iter().flatten().flatten() {
        let rel = join(dir, &e.file_name().to_string_lossy());
        if !keep(&e, &rel) {
            continue;
        }
        if is_dir(&e) {
            found.extend(walk(root, &rel, keep));
        } else {
            found.push(rel);
        }
    }
    found.sort();
    found
}

pub(crate) fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}
