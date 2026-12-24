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

impl Grown {
    pub(crate) fn touched(&self) -> Touched {
        let s = if self.added == 1 { "" } else { "s" };
        let why = format!("{} line{s} added; a list only shrinks", self.added);
        Touched::new(&self.list, &*self.gate, why)
    }
}

pub(crate) struct Touched {
    pub(crate) file: String,
    pub(crate) count: String,
    pub(crate) why: String,
}

impl Touched {
    fn new(file: &str, count: impl Into<String>, why: impl Into<String>) -> Touched {
        Touched {
            file: file.to_owned(),
            count: count.into(),
            why: why.into(),
        }
    }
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
    let record = format!("shrink-{}", was.name);
    let named = |what: &str| {
        let why = format!("[[shrink.list]] `{}` {what}; a list only shrinks", was.name);
        Touched::new(config::PATH, &*record, why)
    };
    let Some(now) = head.iter().find(|l| l.name == was.name) else {
        return Ok(vec![named("was removed or renamed")]);
    };
    let narrowed = loosened(&was.globs, &now.globs).then(|| named("narrowed globs"));
    let widened = loosened(&now.exclude, &was.exclude).then(|| named("widened exclude"));
    let mut out: Vec<Touched> = narrowed.into_iter().chain(widened).collect();
    if let Some(before) = blob_at(root, base, &was.list)? {
        let after = fs::read_opt(&root.join(&now.list))?.unwrap_or_default();
        let entries = |text: &str| judge::parse_shrink_list(text).entries;
        let added = entries(&after).difference(&entries(&before)).count();
        let (list, gate) = (now.list.clone(), record);
        out.extend((added > 0).then(|| Grown { list, gate, added }.touched()));
    }
    Ok(out)
}

pub(crate) fn shrink_count_touched(was: &ShrinkCount, head: &[ShrinkCount]) -> Option<Touched> {
    let how = match head.iter().find(|c| c.name == was.name) {
        None => "was removed or renamed",
        Some(now) if now.run.trim() != was.run.trim() => "changed its command",
        Some(_) => return None,
    };
    let name = &was.name;
    let why = format!("[[shrink.count]] `{name}` {how}; a count only falls");
    Some(Touched::new(config::PATH, format!("shrink-{name}"), why))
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
        if added == 0 || pack == "local" || !fs::has_ext(Path::new(list), "txt") {
            return None;
        }
        let before = runner::show(root, base, list).unwrap_or_default();
        let after = fs::text(&root.join(list));
        let added = judge::added(&before, &after).len();
        let (list, gate) = (list.to_owned(), format!("{pack}/{name}"));
        (added > 0).then_some(Grown { list, gate, added })
    });
    Ok(each.collect())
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

pub(crate) fn touched(root: &Path, base: &str) -> Result<Vec<Touched>> {
    let mut dirs: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (status, file) in runner::changes(root, &[base, "HEAD", "--", CEILINGS])? {
        if let Some((dir, _)) = file.rsplit_once('/') {
            dirs.entry(dir.to_owned()).or_default().push((status, file));
        }
    }
    let mut out = Vec::new();
    for (dir, changes) in dirs {
        let count = dir.strip_prefix(CEILINGS);
        let Some(count) = count.and_then(|d| d.strip_suffix(".d")) else {
            continue;
        };
        let broken = folder::broken(&folder::read::<u32>(root, &dir)?, &changes, "").into_iter();
        out.extend(broken.map(|(file, why)| Touched::new(&file, count, why)));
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

pub(crate) type Laws = BTreeMap<String, (String, Vec<Glob>)>;

fn laws_at(root: &Path, rev: &str, laws: &mut Laws) -> Result<()> {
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
    let mut laws = Laws::new();
    laws_at(root, base, &mut laws)?;
    laws_at(root, "HEAD", &mut laws)?;
    if laws.is_empty() {
        return Ok(Vec::new());
    }
    let entries = runner::changes(root, &[base, "HEAD"])?;
    let off = (&off(root, base), &off(root, "HEAD"));
    Ok(law_changes(&laws, &entries, off))
}

pub(crate) fn law_changes(
    laws: &Laws,
    entries: &[(String, String)],
    (before, now): (&BTreeSet<String>, &BTreeSet<String>),
) -> Vec<Changed> {
    let mut out = Vec::new();
    for (law, (gate, holds)) in laws {
        let changed = |file: &str, why: String| {
            let (file, law) = (file.to_owned(), law.clone());
            Changed { file, why, law }
        };
        if entries.iter().any(|(_, f)| f == gate) {
            out.push(changed(gate, "a law changed".into()));
        }
        let edited = entries.iter().filter(|(s, f)| s != "A" && any(holds, f));
        out.extend(edited.map(|(_, f)| changed(f, format!("held by law {law}"))));
        if now.contains(law) && !before.contains(law) {
            out.push(changed(config::PATH, format!("[off] names law {law}")));
        }
    }
    out
}
