use super::{Checkout, Commit, Files, Repo, Side};
use crate::{Result, runner};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The checkout at a root, asked through the host's git.
pub struct Git(PathBuf);

const AUTHOR: [&str; 8] = [
    "-c",
    "user.name=gatekeeper",
    "-c",
    "user.email=gatekeeper@localhost",
    "-c",
    "commit.gpgsign=false",
    "-c",
    "maintenance.auto=false",
];

const COMMIT: &str = "--format=%H%x1f%P%x1f%B";

fn parsed(entry: &str) -> Option<Commit> {
    let parts: Vec<&str> = entry.splitn(3, '\x1f').collect();
    let [sha, parents, body] = parts[..] else {
        return None;
    };
    Some(Commit {
        sha: sha.to_owned(),
        parents: parents.split_whitespace().map(str::to_owned).collect(),
        body: body.trim_end().to_owned(),
    })
}

fn commits(log: &str) -> Vec<Commit> {
    log.split('\0').filter_map(parsed).collect()
}

fn pairs(out: &str) -> Vec<(String, String)> {
    let mut fields = out.split('\0').map(str::to_owned);
    std::iter::from_fn(|| fields.next().zip(fields.next())).collect()
}

impl Git {
    #[must_use]
    pub fn at(root: &Path) -> Git {
        Git(root.to_path_buf())
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        runner::git(&self.0, args)
    }

    fn line(&self, args: &[&str]) -> Result<String> {
        Ok(self.git(args)?.trim().to_owned())
    }
}

impl Repo for Git {
    fn is_top(&self) -> bool {
        self.0.join(".git").exists()
    }

    fn files(&self, which: Files) -> Result<Vec<String>> {
        let args: &[&str] = match which {
            Files::Tracked => &["ls-files", "-z"],
            Files::Untracked => &["ls-files", "-z", "--others", "--exclude-standard"],
            Files::Both => &["ls-files", "-zco", "--exclude-standard"],
        };
        let out = self.git(args)?;
        let files = out.split('\0').filter(|f| !f.is_empty());
        Ok(files.map(str::to_owned).collect())
    }

    fn inside(&self, dir: &str) -> Result<Vec<String>> {
        Git(self.0.join(dir)).files(Files::Both)
    }

    fn entries(&self) -> Result<Vec<(String, String)>> {
        let out = self.git(&["ls-files", "-s", "-z"])?;
        let entries = out.split('\0').filter_map(|e| e.split_once('\t'));
        let id = |meta: &str| meta.rsplit_once(' ').map_or(meta, |(m, _)| m).to_owned();
        Ok(entries.map(|(m, path)| (path.to_owned(), id(m))).collect())
    }

    fn status(&self) -> Result<Vec<(String, String)>> {
        let out = self.git(&["status", "--porcelain", "-z", "--untracked-files=all"])?;
        let mut entries = out.split('\0');
        let mut found = Vec::new();
        while let Some(entry) = entries.next() {
            if let Some((xy, path)) = entry.split_at_checked(3) {
                if xy.starts_with(['R', 'C']) {
                    entries.next();
                }
                let xy = xy.get(..2).unwrap_or(xy);
                found.push((xy.to_owned(), path.to_owned()));
            }
        }
        Ok(found)
    }

    fn clean_head(&self) -> Option<String> {
        let prefix = self.git(&["rev-parse", "--show-prefix"]).ok()?;
        let args =
            "status --porcelain=v2 --branch --untracked-files=normal --ignore-submodules=none";
        let args: Vec<&str> = args.split(' ').collect();
        let status = self.git(&args).ok()?;
        let clean = status.lines().all(|l| l.starts_with("# "));
        let mut lines = status.lines();
        let oid = lines.find_map(|l| l.strip_prefix("# branch.oid "))?;
        let sha = oid.bytes().all(|b| b.is_ascii_hexdigit());
        (prefix.trim().is_empty() && clean && sha).then(|| oid.to_owned())
    }

    fn head(&self) -> Result<String> {
        self.line(&["rev-parse", "HEAD"])
    }

    fn branch(&self) -> Option<String> {
        let out = self.line(&["symbolic-ref", "--short", "-q", "HEAD"]).ok()?;
        Some(out).filter(|b| !b.is_empty())
    }

    fn merge_base(&self, revs: &[&str]) -> Result<String> {
        self.line(&[&["merge-base"], revs].concat())
    }

    fn changes(&self, base: &str, side: Side, under: &str) -> Result<Vec<(String, String)>> {
        let mut args = vec!["diff", "-z", "--name-status", "--no-renames", base];
        args.extend((side == Side::Head).then_some("HEAD"));
        args.push("--");
        args.extend(Some(under).filter(|u| !u.is_empty()));
        Ok(pairs(&self.git(&args)?))
    }

    fn diff(&self, base: &str, renames: bool) -> Result<String> {
        let mut args = vec!["diff", "-U0", "--no-color", "--no-ext-diff"];
        args.push("--diff-algorithm=myers");
        args.extend(renames.then_some("-M"));
        args.push(base);
        self.git(&args)
    }

    fn blob(&self, rev: &str, path: &str) -> Result<Option<String>> {
        let listed = self.git(&["ls-tree", "-z", rev, "--", path])?;
        let exists = listed.split('\0').any(|entry| {
            entry.split_once('\t').is_some_and(|(meta, name)| {
                name == path && meta.split_whitespace().nth(1) == Some("blob")
            })
        });
        let show = || self.git(&["show", &format!("{rev}:{path}")]);
        exists.then(show).transpose()
    }

    fn show(&self, rev: &str, path: &str) -> Option<String> {
        self.git(&["show", &format!("{rev}:{path}")]).ok()
    }

    fn dir(&self, rev: &str, dir: &str) -> Result<Vec<String>> {
        let out = self.git(&["ls-tree", "-z", "--name-only", rev, dir])?;
        let names = out.split('\0').filter(|n| !n.is_empty());
        Ok(names.map(str::to_owned).collect())
    }

    fn commit(&self, rev: &str) -> Option<Commit> {
        parsed(&self.git(&["log", "-1", COMMIT, rev, "--"]).ok()?)
    }

    fn log(&self, base: &str) -> Result<Vec<Commit>> {
        let range = format!("{base}..HEAD");
        Ok(commits(&self.git(&["log", "-z", COMMIT, &range])?))
    }

    fn added(&self, base: &str, dir: &str) -> Result<Vec<(String, String, String)>> {
        let range = format!("{base}..HEAD");
        let args = [
            "log",
            "-z",
            "--no-merges",
            "--diff-filter=A",
            "--name-only",
            "--format=%x1e%h%x1f%B%x1f",
            &range,
            "--",
            dir,
        ];
        let log = self.git(&args)?;
        let mut out = Vec::new();
        for commit in log.split('\x1e').skip(1) {
            let parts: Vec<&str> = commit.splitn(3, '\x1f').collect();
            let [sha, body, files] = parts[..] else {
                continue;
            };
            let files = files.trim_start_matches(['\0', '\n']).split('\0');
            for file in files.filter(|f| !f.is_empty()) {
                let body = body.trim_end().to_owned();
                out.push((file.to_owned(), sha.to_owned(), body));
            }
        }
        Ok(out)
    }

    fn ignored(&self, path: &str) -> bool {
        self.git(&["check-ignore", "-q", path]).is_ok()
    }
}

impl Checkout for Git {
    fn init(&self, branch: &str) -> Result<()> {
        self.git(&["init", "-q", "--template=", "-b", branch])
            .map(drop)
    }

    fn add(&self, dir: &str) -> Result<()> {
        let dir = if dir.is_empty() { "." } else { dir };
        self.git(&["add", "-A", "--", dir]).map(drop)
    }

    fn save(&self, message: &str, amend: bool) -> Result<String> {
        let mut args = AUTHOR.to_vec();
        args.extend(["commit", "-q", "--allow-empty", "-m", message]);
        args.extend(amend.then_some("--amend"));
        self.git(&args)?;
        self.head()
    }

    fn point(&self, name: &str, rev: Option<&str>) -> Result<()> {
        let args: &[&str] = match &rev {
            Some(rev) => &["update-ref", name, rev],
            None => &["update-ref", "-d", name],
        };
        self.git(args).map(drop)
    }

    fn switch(&self, branch: &str) -> Result<()> {
        self.git(&["checkout", "-q", "-B", branch]).map(drop)
    }

    fn copied(&self, to: &Path) -> Arc<dyn Checkout> {
        Arc::new(Git::at(to))
    }
}

#[cfg(test)]
mod tests;
