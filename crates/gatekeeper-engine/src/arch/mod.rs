pub(crate) mod baseline;
pub(crate) mod comments;
pub(crate) mod config;
pub(crate) mod frozen;
pub(crate) mod generated;
pub(crate) mod pattern;
pub(crate) mod scan;
pub(crate) mod seam;

use crate::fs;
use gatekeeper_model::Glob;
use std::fs::DirEntry;
use std::path::Path;

pub(crate) fn any(globs: &[Glob], path: &str) -> bool {
    globs.iter().any(|g| g.matches(path))
}

pub(crate) fn covers(globs: &[Glob], except: &[Glob], path: &str) -> bool {
    any(globs, path) && !any(except, path)
}

pub(crate) fn walk(root: &Path, named: &[String]) -> Vec<String> {
    let keep = |e: &DirEntry, rel: &str| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        let listed = || named.iter().any(|b| b.starts_with(&format!("{rel}/")));
        let hidden = name.starts_with('.') && !listed();
        !hidden && !name.starts_with("target") && name != "node_modules"
    };
    fs::walk(root, "", &keep)
}
