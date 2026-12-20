use crate::arch;
use crate::baseline::Written;
use crate::ratchet::{folder, judge};
use crate::run::CheckCx as Cx;
use crate::{Error, Result, config, runner};
use gatekeeper_model::{CountName, Counted, ShrinkCount, ShrinkList};
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

fn walk_plain(root: &Path, dir: &str, out: &mut Vec<String>) {
    for e in fs::read_dir(root.join(dir)).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = if dir.is_empty() {
            name.clone()
        } else {
            format!("{dir}/{name}")
        };
        match e.file_type() {
            Ok(t) if t.is_dir() => {
                if name != ".git" && name != "target" && name != "node_modules" {
                    walk_plain(root, &rel, out);
                }
            }
            Ok(_) if e.path().is_file() => out.push(rel),
            _ => {}
        }
    }
}

fn repo_files(root: &Path) -> Vec<String> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    if root.join(".git").exists()
        && let Ok(out) = runner::capture("git", &args, root)
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        let kept: BTreeSet<String> = text
            .split('\0')
            .filter(|f| !f.is_empty() && root.join(f).is_file())
            .map(str::to_owned)
            .collect();
        return kept.into_iter().collect();
    }
    let mut files = Vec::new();
    walk_plain(root, "", &mut files);
    files.sort();
    files
}

fn matched(files: &[String], l: &ShrinkList) -> BTreeSet<String> {
    files
        .iter()
        .filter(|f| arch::any(&l.globs, f) && !arch::any(&l.exclude, f))
        .cloned()
        .collect()
}

fn check_list(root: &Path, files: &[String], l: &ShrinkList) -> Result<(Vec<String>, String)> {
    let now = matched(files, l);
    let path = root.join(&l.list);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Ok((
                vec![format!(
                    "{}: missing list file {}: run ./.gatekeeper/run baseline core/shrink-list",
                    l.name, l.list
                )],
                format!("{} {} files / missing {}", l.name, now.len(), l.list),
            ));
        }
        Err(e) => return Err(Error::at(&path, e)),
    };
    let parsed = judge::parse_shrink_list(&text);
    let mut bad = Vec::new();
    for p in parsed.invalid {
        bad.push(format!(
            "{}: invalid path in {}: {p} (use a repo-relative path)",
            l.name, l.list
        ));
    }
    for d in parsed.dupes {
        bad.push(format!("{}: duplicate entry in {}: {d}", l.name, l.list));
    }
    for p in now.difference(&parsed.entries) {
        bad.push(format!(
            "{}: {p} is not on {} (new file in a shrink-only list)",
            l.name, l.list
        ));
    }
    for p in parsed.entries.difference(&now) {
        bad.push(format!(
            "{}: stale entry in {}: {p} (remove it, or run ./.gatekeeper/run baseline core/shrink-list)",
            l.name, l.list
        ));
    }
    Ok((bad, format!("{} {} files", l.name, now.len())))
}

fn measure_count(root: &Path, c: &ShrinkCount) -> Result<std::result::Result<Counted, String>> {
    let out = runner::capture("sh", &["-c", &c.run], root)?;
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        let err = String::from_utf8_lossy(&out.stderr);
        let end = err.trim().lines().last().unwrap_or_default();
        return Ok(Err(format!(
            "shrink-{}: `{}` exited {code}: {end}",
            c.name, c.run
        )));
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let trimmed = raw.trim();
    match trimmed.parse::<u32>() {
        Ok(n) => Ok(Ok(Counted {
            name: CountName::shrink(&c.name),
            n,
            step: 1,
            unit: "items",
            gate: "core/shrink-list",
        })),
        Err(_) => Ok(Err(format!(
            "shrink-{}: `{}` printed `{trimmed}`, expected a non-negative integer",
            c.name, c.run
        ))),
    }
}

/// Each `[[shrink.list]]` file matches its checked-in list (no new file, no stale entry), and each `[[shrink.count]]` stays under `ci/ratchet/shrink-<name>.d`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let shrink = &cx.config.shrink;
    if shrink.list.is_empty() && shrink.count.is_empty() {
        cx.note.set("no [shrink]: nothing is listed".into()).ok();
        return Ok(Vec::new());
    }
    let mut bad = Vec::new();
    let mut notes = Vec::new();
    if !shrink.list.is_empty() {
        let files = repo_files(cx.root);
        for l in &shrink.list {
            let (found, note) = check_list(cx.root, &files, l)?;
            bad.extend(found);
            notes.push(note);
        }
    }
    for c in &shrink.count {
        match measure_count(cx.root, c)? {
            Ok(counted) => {
                let files = folder::read::<u32>(cx.root, &counted.name.dir())?;
                let lowest = folder::lowest(&files).map(|(_, n)| *n);
                bad.extend(judge::ceiling(&counted, lowest));
                let top = lowest.map_or_else(|| "none".to_owned(), |n| n.to_string());
                notes.push(format!(
                    "{} {} {} / ceiling {top}",
                    counted.name, counted.n, counted.unit
                ));
            }
            Err(msg) => bad.push(msg),
        }
    }
    cx.note.set(notes.join(", ")).ok();
    Ok(bad)
}

struct PlannedList {
    path: PathBuf,
    keep: BTreeSet<String>,
    unlisted: Vec<String>,
    note: String,
    write: bool,
}

fn plan_list(root: &Path, files: &[String], l: &ShrinkList) -> Result<PlannedList> {
    let path = root.join(&l.list);
    let now = matched(files, l);
    let (keep, unlisted, note, write) = match fs::read_to_string(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let n = now.len();
            (now, Vec::new(), format!("{n} files (the first)"), true)
        }
        Err(e) => return Err(Error::at(&path, e)),
        Ok(text) => {
            let parsed = judge::parse_shrink_list(&text);
            if !parsed.invalid.is_empty() {
                return Err(Error(format!(
                    "{}: invalid path in {}: {} (use a repo-relative path)",
                    l.name,
                    l.list,
                    parsed.invalid.join(", ")
                )));
            }
            let old = parsed.entries;
            let keep: BTreeSet<String> = old.intersection(&now).cloned().collect();
            let unlisted: Vec<String> = now
                .difference(&old)
                .map(|p| format!("{}: {p}", l.name))
                .collect();
            let changed = keep.len() != old.len() || !parsed.dupes.is_empty();
            let note = if changed {
                format!("{} files (was {})", keep.len(), old.len())
            } else {
                format!("{} files: nothing written", keep.len())
            };
            (keep, unlisted, note, changed)
        }
    };
    Ok(PlannedList {
        path,
        keep,
        unlisted,
        note,
        write,
    })
}

fn write_list(plan: PlannedList) -> Result<Written> {
    if plan.write {
        if let Some(dir) = plan.path.parent() {
            fs::create_dir_all(dir).map_err(|e| Error::at(dir, e))?;
        }
        let body = plan
            .keep
            .iter()
            .fold(String::new(), |t, line| t + line + "\n");
        fs::write(&plan.path, body).map_err(|e| Error::at(&plan.path, e))?;
    }
    Ok(Written {
        path: plan.path,
        lines: plan.keep.len(),
        unlisted: plan.unlisted,
        note: Some(plan.note),
    })
}

fn join_written(root: &Path, mut each: Vec<Written>) -> Written {
    if each.len() == 1 {
        return each.remove(0);
    }
    let notes: Vec<String> = each
        .iter()
        .map(|w| {
            let rel = w.path.strip_prefix(root).unwrap_or(&w.path);
            format!(
                "{}: {}",
                rel.display(),
                w.note.as_deref().unwrap_or_default()
            )
        })
        .collect();
    let lines = each.iter().map(|w| w.lines).sum();
    let unlisted = each.into_iter().flat_map(|w| w.unlisted).collect();
    Written {
        path: root.join(config::PATH),
        lines,
        unlisted,
        note: Some(notes.join("; ")),
    }
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    let shrink = &cx.config.shrink;
    if shrink.list.is_empty() && shrink.count.is_empty() {
        return Ok(Written {
            path: cx.root.join(config::PATH),
            lines: 0,
            unlisted: Vec::new(),
            note: Some("no [shrink]: nothing is listed".into()),
        });
    }
    let mut plans = Vec::new();
    if !shrink.list.is_empty() {
        let files = repo_files(cx.root);
        for l in &shrink.list {
            plans.push(plan_list(cx.root, &files, l)?);
        }
    }
    let mut counts = Vec::new();
    for c in &shrink.count {
        counts.push(measure_count(cx.root, c)?.map_err(Error)?);
    }
    let mut each = Vec::new();
    for plan in plans {
        each.push(write_list(plan)?);
    }
    for counted in counts {
        let (dir, what) = (counted.name.dir(), counted.name.to_string());
        each.push(folder::write(
            cx.root,
            (&dir, &what),
            cx.facts.today,
            (counted.n, counted.n),
        )?);
    }
    Ok(join_written(cx.root, each))
}
