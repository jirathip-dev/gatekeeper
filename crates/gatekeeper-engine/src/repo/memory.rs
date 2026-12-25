use super::ignore::Rules;
use super::state::{Blob, HEADS, Made, State, Tree, differing, moved, sha};
use super::{Checkout, Commit, Files, Repo, Side, diff};
use crate::{Error, Result, fs};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The files at a root with their commits, branches and index in memory; it starts as a plain folder.
pub struct Memory {
    root: PathBuf,
    state: Mutex<Option<State>>,
}

fn read(path: &Path) -> Option<Blob> {
    let meta = path.symlink_metadata().ok()?;
    if meta.is_symlink() {
        let to = std::fs::read_link(path).ok()?;
        return Some(Blob {
            mode: "120000",
            bytes: to.as_os_str().as_bytes().into(),
        });
    }
    let mode = if meta.permissions().mode() & 0o100 == 0 {
        "100644"
    } else {
        "100755"
    };
    let bytes = std::fs::read(path).ok()?.into();
    Some(Blob { mode, bytes })
}

fn plain(path: &str) -> String {
    let mut parts = Vec::new();
    for part in path.split('/').filter(|p| !matches!(*p, "" | ".")) {
        if part == ".." {
            parts.pop();
        } else {
            parts.push(part);
        }
    }
    parts.join("/")
}

fn under(path: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    let rest = path.strip_prefix(dir);
    dir.is_empty() || rest.is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

impl Memory {
    #[must_use]
    pub fn at(root: &Path) -> Memory {
        Memory {
            root: root.to_path_buf(),
            state: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<State>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask<T>(&self, f: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let mut state = self.lock();
        let state = state.as_mut();
        f(state.ok_or_else(|| Error("fatal: not a git repository".into()))?)
    }

    fn walk(&self, dir: &str, rules: &mut Rules, seen: &mut dyn FnMut(String)) -> Result<()> {
        if let Some(text) = fs::read_opt(&self.root.join(dir).join(".gitignore"))? {
            rules.read(dir, &text)?;
        }
        let entries = std::fs::read_dir(self.root.join(dir));
        let mut names = Vec::new();
        for e in entries.into_iter().flatten().flatten() {
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            names.push((e.file_name().to_string_lossy().into_owned(), is_dir));
        }
        names.sort();
        for (name, is_dir) in names.into_iter().filter(|(n, _)| n != ".git") {
            let path = fs::join(dir, &name);
            if rules.ignores(&path, is_dir) {
                continue;
            }
            if is_dir {
                self.walk(&path, rules, seen)?;
            } else {
                seen(path);
            }
        }
        Ok(())
    }

    fn others(&self, index: &Tree) -> Result<Vec<String>> {
        let mut found = Vec::new();
        self.walk("", &mut Rules::default(), &mut |p| found.push(p))?;
        found.retain(|p| !index.contains_key(p));
        found.sort();
        Ok(found)
    }

    fn worktree(&self, index: &Tree) -> Tree {
        let paths = index.keys();
        let files = paths.filter_map(|p| Some((p.clone(), read(&self.root.join(p))?)));
        Arc::new(files.collect())
    }

    fn sides(&self, s: &State, base: &str, side: Side) -> Result<(Tree, Tree)> {
        let new = match side {
            Side::Head => Tree::clone(&s.at("HEAD")?.tree),
            Side::Worktree => self.worktree(&s.index),
        };
        Ok((Tree::clone(&s.at(base)?.tree), new))
    }
}

impl Repo for Memory {
    fn is_top(&self) -> bool {
        self.lock().is_some()
    }

    fn files(&self, which: Files) -> Result<Vec<String>> {
        self.ask(|s| {
            let mut files = match which {
                Files::Tracked => Vec::new(),
                Files::Untracked | Files::Both => self.others(&s.index)?,
            };
            if which != Files::Untracked {
                files.extend(s.index.keys().cloned());
            }
            Ok(files)
        })
    }

    fn entries(&self) -> Result<Vec<(String, String)>> {
        let id = |b: &Blob| format!("{} {}", b.mode, sha(&[b"blob", &b.bytes]));
        self.ask(|s| Ok(s.index.iter().map(|(p, b)| (p.clone(), id(b))).collect()))
    }

    fn status(&self) -> Result<Vec<(String, String)>> {
        self.ask(|s| {
            let head = s.tip().map_or_else(Tree::default, |m| Tree::clone(&m.tree));
            let staged = differing(&head, &s.index);
            let mut found: BTreeMap<String, String> =
                staged.into_iter().map(|(x, p)| (p, x + " ")).collect();
            for (to, from) in moved(&head, &s.index) {
                found.remove(&from);
                found.insert(to, "R ".into());
            }
            for (y, path) in differing(&s.index, &self.worktree(&s.index)) {
                let xy = found.entry(path).or_insert_with(|| "  ".into());
                *xy = format!("{}{y}", xy.get(..1).unwrap_or(" "));
            }
            let new = self.others(&s.index)?;
            let known = found.into_iter().map(|(p, xy)| (xy, p));
            Ok(known
                .chain(new.into_iter().map(|p| ("??".into(), p)))
                .collect())
        })
    }

    fn clean_head(&self) -> Option<String> {
        let clean = self.status().is_ok_and(|s| s.is_empty());
        self.head().ok().filter(|_| clean)
    }

    fn head(&self) -> Result<String> {
        self.ask(|s| Ok(s.at("HEAD")?.commit.sha.clone()))
    }

    fn branch(&self) -> Option<String> {
        let branch = self.ask(|s| Ok(s.head.strip_prefix(HEADS).map(str::to_owned)));
        branch.ok().flatten()
    }

    fn merge_base(&self, revs: &[&str]) -> Result<String> {
        self.ask(|s| {
            let mut sides = Vec::new();
            for rev in revs {
                sides.push(s.history(s.at(rev)?));
            }
            let (one, others) = sides
                .split_first()
                .ok_or_else(|| Error("no revision".into()))?;
            let shared = one.iter().filter(|c| others.iter().any(|o| o.contains(*c)));
            let best = shared.filter_map(|c| s.commits.get(c)).max_by_key(|m| m.at);
            let best = best.ok_or_else(|| Error(format!("no merge base of {}", revs.join(" "))))?;
            Ok(best.commit.sha.clone())
        })
    }

    fn changes(&self, base: &str, side: Side, dir: &str) -> Result<Vec<(String, String)>> {
        self.ask(|s| {
            let (old, new) = self.sides(s, base, side)?;
            let mut all = differing(&old, &new);
            all.retain(|(_, p)| under(p, dir));
            Ok(all)
        })
    }

    fn diff(&self, base: &str, _renames: bool) -> Result<String> {
        self.ask(|s| {
            let (old, new) = self.sides(s, base, Side::Worktree)?;
            let moved = moved(&old, &new);
            let mut changed = differing(&old, &new);
            changed.retain(|(_, p)| !moved.values().any(|from| from == p));
            let each = changed.iter().map(|(_, p)| {
                let from = moved.get(p).unwrap_or(p);
                let file = |t: &Tree, p| t.get(p).map(|b: &Blob| (b.mode, Arc::clone(&b.bytes)));
                let (old, new) = (file(&old, from), file(&new, p));
                let (old, new) = (old.as_ref(), new.as_ref());
                diff::file(
                    (from, p),
                    old.map(|(m, b)| (*m, &**b)),
                    new.map(|(m, b)| (*m, &**b)),
                )
            });
            Ok(each.collect())
        })
    }

    fn blob(&self, rev: &str, path: &str) -> Result<Option<String>> {
        let path = &plain(path);
        self.ask(|s| {
            let tree = if rev.is_empty() {
                &s.index
            } else {
                &s.at(rev)?.tree
            };
            let blob = tree.get(path);
            Ok(blob.map(|b| String::from_utf8_lossy(&b.bytes).into_owned()))
        })
    }

    fn show(&self, rev: &str, path: &str) -> Option<String> {
        self.blob(rev, path).ok().flatten()
    }

    fn dir(&self, rev: &str, dir: &str) -> Result<Vec<String>> {
        self.ask(|s| {
            let tree = &s.at(rev)?.tree;
            let inside = tree.keys().filter_map(|p| p.strip_prefix(dir));
            let names: BTreeSet<&str> = inside.filter_map(|p| p.split('/').next()).collect();
            Ok(names.into_iter().map(|n| format!("{dir}{n}")).collect())
        })
    }

    fn commit(&self, rev: &str) -> Option<Commit> {
        self.ask(|s| Ok(s.at(rev)?.commit.clone())).ok()
    }

    fn log(&self, base: &str) -> Result<Vec<Commit>> {
        self.ask(|s| {
            Ok(s.since(base)?
                .into_iter()
                .map(|m| m.commit.clone())
                .collect())
        })
    }

    fn added(&self, base: &str, dir: &str) -> Result<Vec<(String, String, String)>> {
        let dir = &plain(dir);
        self.ask(|s| {
            let mut found = Vec::new();
            for made in s.since(base)?.into_iter().filter(|m| !m.commit.merge()) {
                let parent = made.commit.parents.first();
                let parent = parent.and_then(|p| s.commits.get(p));
                let old = parent.map_or_else(Tree::default, |m| Tree::clone(&m.tree));
                let [old, new] = [&old, &made.tree].map(|t| {
                    let inside = t.iter().filter(|(p, _)| under(p, dir));
                    Tree::new(inside.map(|(p, b)| (p.clone(), b.clone())).collect())
                });
                let moved = moved(&old, &new);
                let made_here = differing(&old, &new).into_iter().filter(|(l, _)| l == "A");
                for (_, path) in made_here.filter(|(_, p)| !moved.contains_key(p)) {
                    let short = made.commit.sha.chars().take(7).collect();
                    found.push((path, short, made.commit.body.clone()));
                }
            }
            Ok(found)
        })
    }

    fn ignored(&self, path: &str) -> bool {
        let path = &plain(path);
        let read = || {
            let mut rules = Rules::default();
            let mut parts = Vec::new();
            for part in path.split('/') {
                let dir = parts.join("/");
                let text = fs::read_opt(&self.root.join(&dir).join(".gitignore")).ok()?;
                rules.read(&dir, &text.unwrap_or_default()).ok()?;
                parts.push(part);
                let at = parts.join("/");
                let is_dir = at.len() < path.len() || self.root.join(&at).is_dir();
                if rules.ignores(&at, is_dir) {
                    return Some(());
                }
            }
            None
        };
        let tracked = self.ask(|s| Ok(s.index.contains_key(path)));
        tracked.is_ok_and(|t| !t) && read().is_some()
    }
}

impl Checkout for Memory {
    fn init(&self, branch: &str) -> Result<()> {
        self.lock().get_or_insert_with(|| State {
            commits: BTreeMap::new(),
            refs: BTreeMap::new(),
            head: format!("{HEADS}{branch}"),
            index: Tree::default(),
        });
        Ok(())
    }

    fn add(&self, dir: &str) -> Result<()> {
        self.ask(|s| {
            let mut index = BTreeMap::clone(&s.index);
            index.retain(|p, _| !under(p, dir) || self.root.join(p).symlink_metadata().is_ok());
            let staged = index.keys().cloned().collect::<Vec<_>>();
            let new = self.others(&s.index)?;
            for path in staged.into_iter().chain(new).filter(|p| under(p, dir)) {
                if let Some(blob) = read(&self.root.join(&path)) {
                    index.insert(path, blob);
                }
            }
            s.index = Arc::new(index);
            Ok(())
        })
    }

    fn save(&self, message: &str, amend: bool) -> Result<String> {
        self.ask(|s| {
            let tip = s.tip().map(|m| m.commit.clone());
            let parents = match tip {
                Some(tip) if amend => tip.parents,
                tip => tip.into_iter().map(|t| t.sha).collect(),
            };
            let at = s.commits.len();
            let mut parts = [message.as_bytes(), at.to_be_bytes().as_slice()].concat();
            for (path, blob) in s.index.iter() {
                parts.extend([path.as_bytes(), &blob.bytes].concat());
            }
            let sha = sha(&[parents.concat().as_bytes(), &parts]);
            let commit = Commit {
                sha: sha.clone(),
                parents,
                body: message.trim_end().to_owned(),
            };
            let tree = Tree::clone(&s.index);
            s.commits.insert(sha.clone(), Made { commit, tree, at });
            if s.head.starts_with(HEADS) {
                s.refs.insert(s.head.clone(), sha.clone());
            } else {
                s.head.clone_from(&sha);
            }
            Ok(sha)
        })
    }

    fn point(&self, name: &str, rev: Option<&str>) -> Result<()> {
        self.ask(|s| {
            match rev {
                Some(rev) => {
                    let sha = s.at(rev)?.commit.sha.clone();
                    s.refs.insert(name.to_owned(), sha);
                }
                None => drop(s.refs.remove(name)),
            }
            Ok(())
        })
    }

    fn switch(&self, branch: &str) -> Result<()> {
        self.ask(|s| {
            let head = format!("{HEADS}{branch}");
            if let Some(sha) = s.tip().map(|m| m.commit.sha.clone()) {
                s.refs.insert(head.clone(), sha);
            }
            s.head = head;
            Ok(())
        })
    }

    fn copied(&self, to: &Path) -> Arc<dyn Checkout> {
        Arc::new(Memory {
            root: to.to_path_buf(),
            state: Mutex::new(self.lock().clone()),
        })
    }
}
