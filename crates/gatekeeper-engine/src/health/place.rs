use crate::run::{RunCtx, Vars};
use crate::{Error, Result, fs};
use gatekeeper_model::{Runner, Timed};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

pub(crate) const JUNIT: &str = "{junit}";

pub(crate) struct Place {
    pub(super) kept: PathBuf,
    own: Option<Own>,
}

struct Own {
    file: PathBuf,
    folder: PathBuf,
}

impl Drop for Own {
    fn drop(&mut self) {
        fs::remove_dir(&self.folder).ok();
    }
}

pub(super) fn own(cx: &RunCtx) -> String {
    let folder = cx.out.join(format!("timed-{}", fs::token()));
    folder.join("junit.xml").to_string_lossy().into_owned()
}

fn real(root: &Path, folder: &Path) -> Result<Option<PathBuf>> {
    let root = root.canonicalize().map_err(|e| Error::at(root, e))?;
    let folder = root.join(folder);
    let mut real = folder.ancestors().filter_map(|made| {
        let rest = folder.strip_prefix(made).ok()?;
        Some(made.canonicalize().ok()?.join(rest))
    });
    Ok(real.next().filter(|real| real.starts_with(&root)))
}

fn place(root: &Path, junit: &str) -> Result<PathBuf> {
    let refused = || {
        Error(format!(
            "`{junit}`: [timed] junit names no file in the repo"
        ))
    };
    let mut path = PathBuf::new();
    for part in Path::new(junit).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            _ => return Err(refused()),
        }
    }
    let name = path.file_name().ok_or_else(refused)?;
    if junit.rsplit('/').next().map(OsStr::new) != Some(name) {
        return Err(refused());
    }
    let folder = real(root, path.parent().unwrap_or(&path))?;
    Ok(folder.ok_or_else(refused)?.join(name))
}

impl Own {
    fn real(root: &Path, file: &Path) -> Result<PathBuf> {
        let folder = file.parent().unwrap_or(file);
        let real = real(root, folder)?;
        real.ok_or_else(|| Error(format!("{}: a link out of the repo", folder.display())))
    }

    fn made(root: &Path, file: &str) -> Result<Own> {
        let file = PathBuf::from(file);
        let folder = Own::real(root, &file)?;
        fs::new_dir(&folder)?;
        Ok(Own { file, folder })
    }
}

impl Place {
    pub(super) fn file(&self, cx: &RunCtx, timed: &Timed) -> Result<&Path> {
        let mut same = place(&cx.root, &timed.junit)? == self.kept;
        if let Some(own) = &self.own {
            same &= Own::real(&cx.root, &own.file)? == own.folder;
        }
        let file = self.own.as_ref().map_or(&self.kept, |own| &own.file);
        let swapped = "its folder is not the one cleared before the run";
        let swapped = || Error(format!("{}: {swapped}", timed.junit));
        same.then_some(&**file).ok_or_else(swapped)
    }
}

pub(crate) fn clear(cx: &RunCtx, timed: &Timed, vars: &Vars) -> Result<Place> {
    let kept = place(&cx.root, &timed.junit)?;
    let own = vars.iter().find(|(k, _)| *k == JUNIT);
    let own = own.filter(|_| timed.runner == Runner::Vitest);
    let own = own.map(|(_, file)| Own::made(&cx.root, file)).transpose()?;
    fs::remove_file(&kept)?;
    Ok(Place { kept, own })
}
