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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dir;

    #[test]
    fn a_walk_skips_builds_installs_and_dot_folders_no_rule_names() {
        let files = [
            "a.rs",
            "b/c.rs",
            ".hidden/d.rs",
            ".named/e.rs",
            ".named/f/g.rs",
            "target/h.rs",
            "target-x/i.rs",
            "b/node_modules/j.rs",
        ];
        let dir = Dir::of("arch-walk", &files.map(|f| (f, "")));
        let found = walk(dir.path(), &[".named/**".to_owned()]);
        assert_eq!(found, [".named/e.rs", ".named/f/g.rs", "a.rs", "b/c.rs"]);
    }
}
