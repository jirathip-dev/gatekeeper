use gatekeeper_engine::repo::{Checkout, Memory};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A test's folder and the checkout in memory over it.
#[derive(Clone)]
pub struct Root {
    dir: PathBuf,
    pub repo: Arc<dyn Checkout>,
}

impl Root {
    pub fn at(dir: &Path) -> Root {
        Root {
            dir: dir.to_path_buf(),
            repo: Arc::new(Memory::at(dir)),
        }
    }
}

impl Deref for Root {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.dir
    }
}

impl AsRef<Path> for Root {
    fn as_ref(&self) -> &Path {
        &self.dir
    }
}

fn commit(repo: &dyn Checkout, args: &[&str]) {
    let has = |long: &str, short: char| {
        let short = |a: &&str| a.starts_with('-') && !a.starts_with("--") && a.contains(short);
        args.iter().any(|a| *a == long || short(a))
    };
    if has("--all", 'a') {
        for (path, _) in repo.entries().expect("entries") {
            repo.add(&path).expect("add");
        }
    }
    let amend = args.contains(&"--amend");
    let staged = repo.status().expect("status");
    let staged = staged.iter().any(|(xy, _)| !xy.starts_with([' ', '?']));
    let empty = has("--allow-empty", '\0');
    assert!(staged || empty || amend, "git {args:?}: nothing to commit");
    let message = args.last().expect("a message");
    repo.save(message, amend).expect("commit");
}

fn restore(root: &Root) {
    for (path, _) in root.repo.entries().expect("entries") {
        let text = root.repo.show("", &path).expect("staged");
        if std::fs::read_to_string(root.join(&path)).ok().as_ref() != Some(&text) {
            std::fs::write(root.join(&path), text).expect("restored");
        }
    }
}

/// Runs a git command on the checkout in memory and returns what git prints for it.
pub fn git(root: &Root, args: &[&str]) -> String {
    let repo = &*root.repo;
    let said = match args {
        ["init", "-q"] => repo.init("main").map(|()| String::new()),
        ["init", "-q", "-b", branch] => repo.init(branch).map(|()| String::new()),
        ["add", "-A" | "."] => repo.add("").map(|()| String::new()),
        ["add", path] => repo.add(path).map(|()| String::new()),
        ["commit", rest @ ..] => {
            commit(repo, rest);
            Ok(String::new())
        }
        ["rev-parse", "HEAD"] => repo.head(),
        ["update-ref", "-d", name] => repo.point(name, None).map(|()| String::new()),
        ["update-ref", name, rev] => repo.point(name, Some(rev)).map(|()| String::new()),
        ["checkout", "-q", "."] => {
            restore(root);
            Ok(String::new())
        }
        ["status", "--porcelain"] => repo.status().map(|s| {
            let lines: Vec<String> = s.iter().map(|(xy, p)| format!("{xy} {p}")).collect();
            lines.join("\n")
        }),
        _ => panic!("git {args:?}: not kept in memory"),
    };
    said.unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}
