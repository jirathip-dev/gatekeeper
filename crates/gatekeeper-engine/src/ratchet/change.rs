use crate::ratchet::{folder, judge};
use crate::{Error, Result, config, runner};
use gatekeeper_model::{Glob, ShrinkConfig, ShrinkCount, ShrinkList};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;

const LISTS: &str = ".gatekeeper/baseline";

pub(crate) struct Grown {
    pub(crate) list: String,
    pub(crate) gate: String,
    pub(crate) added: usize,
}

fn blob_at(root: &Path, rev: &str, path: &str) -> Result<Option<String>> {
    let listed = runner::ok("git", &["ls-tree", "-z", rev, "--", path], root)?;
    let exists = listed.split('\0').any(|entry| {
        entry.split_once('\t').is_some_and(|(meta, name)| {
            name == path && meta.split_whitespace().nth(1) == Some("blob")
        })
    });
    if !exists {
        return Ok(None);
    }
    runner::ok("git", &["show", &format!("{rev}:{path}")], root).map(Some)
}

fn shrink_at(root: &Path, rev: &str) -> Result<ShrinkConfig> {
    let Some(text) = blob_at(root, rev, config::PATH)? else {
        return Ok(ShrinkConfig::default());
    };
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| Error(format!("{rev}:{}: {e}", config::PATH)))?;
    let Some(shrink) = table.get("shrink").cloned() else {
        return Ok(ShrinkConfig::default());
    };
    shrink
        .try_into()
        .map_err(|e| Error(format!("{rev}:{} [shrink]: {e}", config::PATH)))
}

fn read_opt(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(Error::at(path, e)),
    }
}

fn glob_set(globs: &[Glob]) -> BTreeSet<String> {
    globs.iter().map(ToString::to_string).collect()
}

fn shrink_list_touched(
    root: &Path,
    base: &str,
    base_list: &ShrinkList,
    head_lists: &[ShrinkList],
) -> Result<Vec<Touched>> {
    let record = format!("shrink-{}", base_list.name);
    let Some(now_list) = head_lists.iter().find(|l| l.name == base_list.name) else {
        return Ok(vec![Touched {
            file: config::PATH.to_owned(),
            count: record,
            why: format!(
                "[[shrink.list]] `{}` was removed or renamed; a list only shrinks",
                base_list.name
            ),
        }]);
    };
    let mut out = Vec::new();
    if !glob_set(&base_list.globs).is_subset(&glob_set(&now_list.globs)) {
        out.push(Touched {
            file: config::PATH.to_owned(),
            count: record.clone(),
            why: format!(
                "[[shrink.list]] `{}` narrowed globs; a list only shrinks",
                base_list.name
            ),
        });
    }
    if !glob_set(&now_list.exclude).is_subset(&glob_set(&base_list.exclude)) {
        out.push(Touched {
            file: config::PATH.to_owned(),
            count: record.clone(),
            why: format!(
                "[[shrink.list]] `{}` widened exclude; a list only shrinks",
                base_list.name
            ),
        });
    }
    if let Some(before) = blob_at(root, base, &base_list.list)? {
        let after = read_opt(&root.join(&now_list.list))?;
        let old = judge::parse_shrink_list(&before).entries;
        let now = judge::parse_shrink_list(&after).entries;
        let added = now.difference(&old).count();
        if added > 0 {
            let s = if added == 1 { "" } else { "s" };
            out.push(Touched {
                file: now_list.list.clone(),
                count: record,
                why: format!("{added} line{s} added; a list only shrinks"),
            });
        }
    }
    Ok(out)
}

fn shrink_count_touched(base_count: &ShrinkCount, head_counts: &[ShrinkCount]) -> Option<Touched> {
    let record = format!("shrink-{}", base_count.name);
    let Some(now_count) = head_counts.iter().find(|c| c.name == base_count.name) else {
        return Some(Touched {
            file: config::PATH.to_owned(),
            count: record,
            why: format!(
                "[[shrink.count]] `{}` was removed or renamed; a count only falls",
                base_count.name
            ),
        });
    };
    (now_count.run.trim() != base_count.run.trim()).then(|| Touched {
        file: config::PATH.to_owned(),
        count: record,
        why: format!(
            "[[shrink.count]] `{}` changed its command; a count only falls",
            base_count.name
        ),
    })
}

pub(crate) fn shrink_touched(root: &Path, base: &str, head: &ShrinkConfig) -> Result<Vec<Touched>> {
    let base_cfg = shrink_at(root, base)?;
    let mut out = Vec::new();
    for base_list in &base_cfg.list {
        out.extend(shrink_list_touched(root, base, base_list, &head.list)?);
    }
    for base_count in &base_cfg.count {
        out.extend(shrink_count_touched(base_count, &head.count));
    }
    Ok(out)
}

pub(crate) fn grown(root: &Path, base: &str) -> Result<Vec<Grown>> {
    let args = ["diff", "--numstat", "--no-renames", base, "--", LISTS];
    let out = runner::ok("git", &args, root)?;
    let each = out.lines().filter_map(|l| {
        let mut cols = l.splitn(3, '\t');
        let added: usize = cols.next()?.parse().ok()?;
        let list = cols.nth(1)?;
        let stem = Path::new(list).file_stem()?.to_str()?;
        let (pack, name) = stem.split_once('-')?;
        let gate = format!("{pack}/{name}");
        let held =
            added > 0 && pack != "local" && Path::new(list).extension().is_some_and(|x| x == "txt");
        held.then(|| Grown {
            list: list.to_owned(),
            gate,
            added,
        })
    });
    let new = |mut g: Grown| {
        let at = format!("{base}:{}", g.list);
        let before = runner::ok("git", &["show", &at], root).unwrap_or_default();
        let after = std::fs::read_to_string(root.join(&g.list)).unwrap_or_default();
        g.added = judge::added(&before, &after).len();
        (g.added > 0).then_some(g)
    };
    Ok(each.filter_map(new).collect())
}

pub(crate) fn pin_moved(root: &Path, base: &str) -> bool {
    let at = format!("{base}:{}", config::PATH);
    let before = runner::ok("git", &["show", &at], root).unwrap_or_default();
    let pin = |t: &str| toml::from_str::<toml::Table>(t).ok()?.get("pin").cloned();
    let now = std::fs::read_to_string(root.join(config::PATH)).unwrap_or_default();
    pin(&before) != pin(&now)
}

pub(crate) fn bodies(root: &Path, base: &str) -> Result<String> {
    let range = format!("{base}..HEAD");
    runner::ok("git", &["log", "--no-merges", "--format=%B", &range], root)
}

const CEILINGS: &str = "ci/ratchet";

pub(crate) struct Touched {
    pub(crate) file: String,
    pub(crate) count: String,
    pub(crate) why: String,
}

pub(crate) fn touched(root: &Path, base: &str) -> Result<Vec<Touched>> {
    let args = [
        "diff",
        "--name-status",
        "--no-renames",
        base,
        "HEAD",
        "--",
        CEILINGS,
    ];
    let diff = runner::ok("git", &args, root)?;
    let mut out = Vec::new();
    for (status, file) in diff.lines().filter_map(|l| l.split_once('\t')) {
        let Some(dir) = file.rsplit_once('/').map(|(d, _)| d) else {
            continue;
        };
        let Some(count) = dir
            .strip_prefix("ci/ratchet/")
            .and_then(|d| d.strip_suffix(".d"))
        else {
            continue;
        };
        let why = if status == "A" {
            let files = folder::read::<u32>(root, dir)?;
            let new = |p: &str| diff.lines().any(|l| l == format!("A\t{p}"));
            let base_lowest = files.iter().filter(|(p, _)| !new(p)).map(|(_, c)| *c).min();
            let mine = files.iter().find(|(p, _)| p == file).map(|(_, c)| *c);
            match (mine, base_lowest) {
                (Some(c), Some(b)) if c >= b => {
                    format!("ceiling {c} is not under the base's ceiling {b}: a ceiling only falls")
                }
                _ => continue,
            }
        } else {
            "a ceiling file is never edited or deleted; lower it with a new file".to_owned()
        };
        out.push(Touched {
            file: file.to_owned(),
            count: count.to_owned(),
            why,
        });
    }
    Ok(out)
}

const GATES: &str = ".gatekeeper/gates/";

pub(crate) struct Changed {
    pub(crate) file: String,
    pub(crate) why: String,
    pub(crate) law: String,
}

fn show(root: &Path, rev: &str, path: &str) -> Option<toml::Table> {
    let text = runner::ok("git", &["show", &format!("{rev}:{path}")], root).ok()?;
    toml::from_str(&text).ok()
}

fn laws_at(root: &Path, rev: &str, laws: &mut BTreeMap<String, (String, Vec<Glob>)>) -> Result<()> {
    let files = runner::ok("git", &["ls-tree", "--name-only", rev, GATES], root)?;
    for file in files.lines() {
        let Some(name) = file
            .strip_prefix(GATES)
            .and_then(|f| f.strip_suffix(".toml"))
        else {
            continue;
        };
        let Some(law) = show(root, rev, file).and_then(|t| t.get("law").cloned()) else {
            continue;
        };
        let holds = law.get("holds").and_then(toml::Value::as_array);
        let globs = holds.into_iter().flatten().filter_map(|v| v.as_str());
        let entry = laws.entry(format!("local/{name}"));
        let (_, held) = entry.or_insert_with(|| (file.to_owned(), Vec::new()));
        held.extend(globs.filter_map(|g| Glob::try_from(g.to_owned()).ok()));
    }
    Ok(())
}

fn off(root: &Path, rev: &str) -> BTreeSet<String> {
    let config = show(root, rev, config::PATH).unwrap_or_default();
    let off = config.get("off").and_then(toml::Value::as_table);
    off.into_iter().flat_map(|t| t.keys().cloned()).collect()
}

pub(crate) fn laws(root: &Path, base: &str) -> Result<Vec<Changed>> {
    let mut laws = BTreeMap::new();
    laws_at(root, base, &mut laws)?;
    laws_at(root, "HEAD", &mut laws)?;
    if laws.is_empty() {
        return Ok(Vec::new());
    }
    let args = ["diff", "--name-status", "--no-renames", base, "HEAD"];
    let diff = runner::ok("git", &args, root)?;
    let entries: Vec<(&str, &str)> = diff.lines().filter_map(|l| l.split_once('\t')).collect();
    let (before, now) = (off(root, base), off(root, "HEAD"));
    let mut out = Vec::new();
    let mut push = |file: &str, why: String, law: &str| {
        out.push(Changed {
            file: file.to_owned(),
            why,
            law: law.to_owned(),
        });
    };
    for (law, (gate, holds)) in &laws {
        if entries.iter().any(|(_, f)| f == gate) {
            push(gate, "a law changed".into(), law);
        }
        let edited = entries.iter().filter(|(s, _)| *s != "A").map(|(_, f)| *f);
        for file in edited.filter(|f| holds.iter().any(|g| g.matches(f))) {
            push(file, format!("held by law {law}"), law);
        }
        if now.contains(law) && !before.contains(law) {
            push(config::PATH, format!("[off] names law {law}"), law);
        }
    }
    Ok(out)
}
