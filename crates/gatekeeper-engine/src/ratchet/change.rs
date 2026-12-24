use crate::arch::any;
use crate::ratchet::{folder, judge};
use crate::{Error, Result, config, fs, runner};
use gatekeeper_model::{Glob, ShrinkConfig, ShrinkCount, ShrinkList};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const LISTS: &str = ".gatekeeper/baseline";

pub(crate) struct Grown {
    pub(crate) list: String,
    pub(crate) gate: String,
    pub(crate) added: usize,
}

fn blob_at(root: &Path, rev: &str, path: &str) -> Result<Option<String>> {
    let listed = runner::git(root, &["ls-tree", "-z", rev, "--", path])?;
    let exists = listed.split('\0').any(|entry| {
        entry.split_once('\t').is_some_and(|(meta, name)| {
            name == path && meta.split_whitespace().nth(1) == Some("blob")
        })
    });
    let show = || runner::git(root, &["show", &format!("{rev}:{path}")]);
    exists.then(show).transpose()
}

fn shrink_at(root: &Path, rev: &str) -> Result<ShrinkConfig> {
    let text = blob_at(root, rev, config::PATH)?.unwrap_or_default();
    let at = format!("{rev}:{}", config::PATH);
    let table: toml::Table = toml::from_str(&text).map_err(|e| Error(format!("{at}: {e}")))?;
    let shrink = table.get("shrink").cloned().map(toml::Value::try_into);
    let shrink = shrink.transpose();
    Ok(shrink
        .map_err(|e| Error(format!("{at} [shrink]: {e}")))?
        .unwrap_or_default())
}

fn loosened(was: &[Glob], now: &[Glob]) -> bool {
    let set =
        |globs: &[Glob]| -> BTreeSet<String> { globs.iter().map(ToString::to_string).collect() };
    !set(was).is_subset(&set(now))
}

fn shrink_list_touched(
    root: &Path,
    base: &str,
    was: &ShrinkList,
    head: &[ShrinkList],
) -> Result<Vec<Touched>> {
    let touched = |file: &str, why: String| Touched {
        file: file.to_owned(),
        count: format!("shrink-{}", was.name),
        why: format!("{why}; a list only shrinks"),
    };
    let named = |what: &str| {
        let why = format!("[[shrink.list]] `{}` {what}", was.name);
        touched(config::PATH, why)
    };
    let Some(now) = head.iter().find(|l| l.name == was.name) else {
        return Ok(vec![named("was removed or renamed")]);
    };
    let mut out = Vec::new();
    if loosened(&was.globs, &now.globs) {
        out.push(named("narrowed globs"));
    }
    if loosened(&now.exclude, &was.exclude) {
        out.push(named("widened exclude"));
    }
    if let Some(before) = blob_at(root, base, &was.list)? {
        let after = fs::read_opt(&root.join(&now.list))?.unwrap_or_default();
        let entries = |text: &str| judge::parse_shrink_list(text).entries;
        let added = entries(&after).difference(&entries(&before)).count();
        if added > 0 {
            let s = if added == 1 { "" } else { "s" };
            out.push(touched(&now.list, format!("{added} line{s} added")));
        }
    }
    Ok(out)
}

fn shrink_count_touched(was: &ShrinkCount, head: &[ShrinkCount]) -> Option<Touched> {
    let how = match head.iter().find(|c| c.name == was.name) {
        None => "was removed or renamed",
        Some(now) if now.run.trim() != was.run.trim() => "changed its command",
        Some(_) => return None,
    };
    Some(Touched {
        file: config::PATH.to_owned(),
        count: format!("shrink-{}", was.name),
        why: format!("[[shrink.count]] `{}` {how}; a count only falls", was.name),
    })
}

pub(crate) fn shrink_touched(root: &Path, base: &str, head: &ShrinkConfig) -> Result<Vec<Touched>> {
    let was = shrink_at(root, base)?;
    let mut out = Vec::new();
    for list in &was.list {
        out.extend(shrink_list_touched(root, base, list, &head.list)?);
    }
    let counts = was.count.iter();
    out.extend(counts.filter_map(|c| shrink_count_touched(c, &head.count)));
    Ok(out)
}

pub(crate) fn grown(root: &Path, base: &str) -> Result<Vec<Grown>> {
    let args = ["diff", "--numstat", "--no-renames", base, "--", LISTS];
    let out = runner::git(root, &args)?;
    let each = out.lines().filter_map(|l| {
        let mut cols = l.splitn(3, '\t');
        let added: usize = cols.next()?.parse().ok()?;
        let list = cols.nth(1)?;
        let stem = Path::new(list).file_stem()?.to_str()?;
        let (pack, name) = stem.split_once('-')?;
        let gate = format!("{pack}/{name}");
        let held = added > 0 && pack != "local" && fs::has_ext(Path::new(list), "txt");
        held.then(|| Grown {
            list: list.to_owned(),
            gate,
            added,
        })
    });
    let new = |mut g: Grown| {
        let before = runner::show(root, base, &g.list).unwrap_or_default();
        let after = fs::text(&root.join(&g.list));
        g.added = judge::added(&before, &after).len();
        (g.added > 0).then_some(g)
    };
    Ok(each.filter_map(new).collect())
}

pub(crate) fn pin_moved(root: &Path, base: &str) -> bool {
    let pin = |t: &str| toml::from_str::<Value>(t).ok()?.get("pin").cloned();
    let before = runner::show(root, base, config::PATH).unwrap_or_default();
    pin(&before) != pin(&fs::text(&root.join(config::PATH)))
}

pub(crate) fn bodies(root: &Path, base: &str) -> Result<String> {
    let range = format!("{base}..HEAD");
    runner::git(root, &["log", "--no-merges", "--format=%B", &range])
}

const CEILINGS: &str = "ci/ratchet/";

pub(crate) struct Touched {
    pub(crate) file: String,
    pub(crate) count: String,
    pub(crate) why: String,
}

pub(crate) fn touched(root: &Path, base: &str) -> Result<Vec<Touched>> {
    let changes = runner::changes(root, &[base, "HEAD", "--", CEILINGS])?;
    let dirs = changes
        .iter()
        .filter_map(|(_, f)| Some(f.rsplit_once('/')?.0));
    let mut out = Vec::new();
    for dir in dirs.collect::<BTreeSet<_>>() {
        let count = dir
            .strip_prefix(CEILINGS)
            .and_then(|d| d.strip_suffix(".d"));
        let Some(count) = count else {
            continue;
        };
        let mut mine = changes.clone();
        mine.retain(|(_, f)| f.rsplit_once('/').is_some_and(|(d, _)| d == dir));
        let broken = folder::broken(&folder::read::<u32>(root, dir)?, &mine, "");
        out.extend(broken.into_iter().map(|(file, why)| Touched {
            file,
            count: count.to_owned(),
            why,
        }));
    }
    Ok(out)
}

const GATES: &str = ".gatekeeper/gates/";

pub(crate) struct Changed {
    pub(crate) file: String,
    pub(crate) why: String,
    pub(crate) law: String,
}

fn show(root: &Path, rev: &str, path: &str) -> Option<Value> {
    toml::from_str(&runner::show(root, rev, path)?).ok()
}

fn laws_at(root: &Path, rev: &str, laws: &mut BTreeMap<String, (String, Vec<Glob>)>) -> Result<()> {
    let files = runner::git(root, &["ls-tree", "--name-only", rev, GATES])?;
    for file in files.lines() {
        let name = file
            .strip_prefix(GATES)
            .and_then(|f| f.strip_suffix(".toml"));
        let gate = show(root, rev, file);
        let (Some(name), Some(law)) = (name, gate.as_ref().and_then(|g| g.get("law"))) else {
            continue;
        };
        let entry = laws.entry(format!("local/{name}"));
        let (_, held) = entry.or_insert_with(|| (file.to_owned(), Vec::new()));
        let globs = fs::strings(law.get("holds"));
        held.extend(globs.filter_map(|g| Glob::try_from(g.to_owned()).ok()));
    }
    Ok(())
}

fn off(root: &Path, rev: &str) -> BTreeSet<String> {
    let config = show(root, rev, config::PATH).unwrap_or_default();
    let off = config.get("off").and_then(Value::as_object);
    off.into_iter().flat_map(|t| t.keys().cloned()).collect()
}

pub(crate) fn laws(root: &Path, base: &str) -> Result<Vec<Changed>> {
    let mut laws = BTreeMap::new();
    laws_at(root, base, &mut laws)?;
    laws_at(root, "HEAD", &mut laws)?;
    if laws.is_empty() {
        return Ok(Vec::new());
    }
    let entries = runner::changes(root, &[base, "HEAD"])?;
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
        let edited = entries.iter().filter(|(s, _)| s != "A").map(|(_, f)| f);
        for file in edited.filter(|f| any(holds, f)) {
            push(file, format!("held by law {law}"), law);
        }
        if now.contains(law) && !before.contains(law) {
            push(config::PATH, format!("[off] names law {law}"), law);
        }
    }
    Ok(out)
}
