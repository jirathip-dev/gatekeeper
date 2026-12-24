use crate::baseline::Written;
use crate::ratchet::{folder, judge};
use crate::repo::Files;
use crate::run::CheckCx as Cx;
use crate::{Error, Result, arch, config, fs, runner};
use gatekeeper_model::{CountName, Counted, ShrinkCount, ShrinkList};
use std::collections::BTreeSet;
use std::fs::DirEntry;
use std::path::Path;

const NONE: &str = "no [shrink]: nothing is listed";
const SKIPPED: [&str; 3] = [".git", "target", "node_modules"];

fn repo_files(cx: &Cx) -> Vec<String> {
    let root = cx.root;
    if cx.repo.is_top()
        && let Ok(mut files) = cx.repo.files(Files::Both)
    {
        files.retain(|f| root.join(f).is_file());
        files.sort();
        return files;
    }
    let keep = |e: &DirEntry, _: &str| {
        let skipped = SKIPPED.iter().any(|s| e.file_name() == *s);
        e.path().is_file() || fs::is_dir(e) && !skipped
    };
    fs::walk(root, "", &keep)
}

fn matched(files: &[String], l: &ShrinkList) -> BTreeSet<String> {
    let mine = files.iter();
    let mine = mine.filter(|f| arch::any(&l.globs, f) && !arch::any(&l.exclude, f));
    mine.cloned().collect()
}

fn check_list(root: &Path, files: &[String], l: &ShrinkList) -> Result<(Vec<String>, String)> {
    let now = matched(files, l);
    let (name, list, n) = (&l.name, &l.list, now.len());
    let Some(text) = fs::read_opt(&root.join(list))? else {
        let missing = format!(
            "{name}: missing list file {list}: run ./.gatekeeper/run baseline core/shrink-list"
        );
        return Ok((vec![missing], format!("{name} {n} files / missing {list}")));
    };
    let old = judge::parse_shrink_list(&text);
    let invalid = old
        .invalid
        .iter()
        .map(|p| format!("{name}: invalid path in {list}: {p} (use a repo-relative path)"));
    let dupes = old.dupes.iter();
    let dupes = dupes.map(|d| format!("{name}: duplicate entry in {list}: {d}"));
    let new = now
        .difference(&old.entries)
        .map(|p| format!("{name}: {p} is not on {list} (new file in a shrink-only list)"));
    let stale = old.entries.difference(&now).map(|p| {
        format!("{name}: stale entry in {list}: {p} (remove it, or run ./.gatekeeper/run baseline core/shrink-list)")
    });
    let bad = invalid.chain(dupes).chain(new).chain(stale).collect();
    Ok((bad, format!("{name} {n} files")))
}

fn measure_count(cx: &Cx, c: &ShrinkCount) -> Result<std::result::Result<Counted, String>> {
    let out = cx.programs.sh(&c.run, cx.root)?;
    let at = format!("shrink-{}: `{}`", c.name, c.run);
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        let err = runner::stderr(&out);
        let end = runner::last_line(&err).unwrap_or_default();
        return Ok(Err(format!("{at} exited {code}: {end}")));
    }
    let said = runner::stdout(&out);
    let said = said.trim();
    let counted = said.parse().map(|n| Counted {
        name: CountName::shrink(&c.name),
        n,
        step: 1,
        unit: "items",
        gate: "core/shrink-list",
    });
    Ok(counted.map_err(|_| format!("{at} printed `{said}`, expected a non-negative integer")))
}

/// Each `[[shrink.list]]` file matches its checked-in list (no new file, no stale entry), and each `[[shrink.count]]` stays under `ci/ratchet/shrink-<name>.d`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let shrink = &cx.config.shrink;
    if shrink.list.is_empty() && shrink.count.is_empty() {
        cx.say(NONE);
        return Ok(Vec::new());
    }
    let (mut bad, mut notes) = (Vec::new(), Vec::new());
    let files = repo_files(cx);
    for l in &shrink.list {
        let (found, note) = check_list(cx.root, &files, l)?;
        bad.extend(found);
        notes.push(note);
    }
    for c in &shrink.count {
        match measure_count(cx, c)? {
            Ok(counted) => {
                let (found, note) = folder::held(cx.root, &[counted])?;
                bad.extend(found);
                notes.extend(note);
            }
            Err(msg) => bad.push(msg),
        }
    }
    cx.say(notes.join(", "));
    Ok(bad)
}

fn plan_list(root: &Path, files: &[String], l: &ShrinkList) -> Result<(Written, Option<String>)> {
    let path = root.join(&l.list);
    let now = matched(files, l);
    let text = |keep: &BTreeSet<String>| keep.iter().flat_map(|l| [l.as_str(), "\n"]).collect();
    let Some(old) = fs::read_opt(&path)? else {
        let note = format!("{} files (the first)", now.len());
        let lines = now.len();
        let first = Written {
            lines,
            ..Written::note(path, note)
        };
        return Ok((first, Some(text(&now))));
    };
    let old = judge::parse_shrink_list(&old);
    if !old.invalid.is_empty() {
        let (name, list, bad) = (&l.name, &l.list, old.invalid.join(", "));
        return Err(Error(format!(
            "{name}: invalid path in {list}: {bad} (use a repo-relative path)"
        )));
    }
    let keep: BTreeSet<String> = old.entries.intersection(&now).cloned().collect();
    let (lines, was) = (keep.len(), old.entries.len());
    let changed = lines != was || !old.dupes.is_empty();
    let note = if changed {
        format!("{lines} files (was {was})")
    } else {
        format!("{lines} files: nothing written")
    };
    let unlisted = now.difference(&old.entries);
    let written = Written {
        lines,
        unlisted: unlisted.map(|p| format!("{}: {p}", l.name)).collect(),
        ..Written::note(path, note)
    };
    Ok((written, changed.then(|| text(&keep))))
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    let shrink = &cx.config.shrink;
    let files = repo_files(cx);
    let plans = shrink.list.iter().map(|l| plan_list(cx.root, &files, l));
    let plans: Vec<_> = plans.collect::<Result<_>>()?;
    let counts = shrink.count.iter();
    let counts = counts.map(|c| Ok(measure_count(cx, c)??));
    let counts: Vec<Counted> = counts.collect::<Result<_>>()?;
    let mut each = Vec::new();
    for (written, text) in plans {
        if let Some(text) = text {
            fs::write(&written.path, text)?;
        }
        each.push(written);
    }
    for c in counts {
        let named = (&*c.name.dir(), &*c.name.to_string());
        each.push(folder::write(cx.root, named, cx.facts.today, (c.n, c.n))?);
    }
    Ok(Written::join(cx.root, config::PATH, each, NONE))
}
